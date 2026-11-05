//! Node ids and symbol ids: the id of a node, and the id tables of a symbol
//! (`BinderSymbolIds`, `OwnSymbolIds`). The arenas that hand the ids out are
//! `ast/store.rs` and `SymbolArena`.

use crate::prelude::*;

// Atomic ids

// PORT: Go keeps `nextNodeId`/`nextSymbolId`/`nextSymbolBlockId` as
// process-wide atomics and stores the lazily assigned id on the node or
// symbol. Our AST and symbol arena entries have no id slot, so the lazily
// assigned ids live in tables of the owner: the node ids in `Ast`, the symbol
// ids in `SymbolArena` (`BinderSymbolIds`, `OwnSymbolIds`). Ids are still
// assigned on first request in request order, like Go. Go's
// `nextNodeBlockId` has no port: node link stores give no node ids (their
// ids reach no output).

/// A symbol id as an id table keeps it: 0 for no id yet (Go ids start at
/// 1), `BIG_ID` for an id that has no cell (in the table's `big` map),
/// `BLOCK_CELL | n` for the block id `BLOCK_ID_OFFSET + n`, else the id.
// PERF: 4 bytes per symbol. Each checker gives an id to most symbols that it
// reads, up to 2 million of its own on zod. Most are block ids (Go
// `symbolLinkStore` reads), the rest global ids (Go `GetSymbolId`). Both
// count per program from 0, so a CLI run stays far below `BIG_ID`.
type IdCell = u32;
const BIG_ID: IdCell = IdCell::MAX;
const BLOCK_CELL: IdCell = 1 << 31;

// Go: ast/utilities.go:49 BlockIdOffset
/// The first block id. A block id is always 15 digits long, and the text
/// of a late-bound name holds it (`__@k@<id>`): the node builder counts its
/// length, and `compare_symbols` compares names as text before ids.
pub const BLOCK_ID_OFFSET: u64 = 0x1_0000_0000_0000;
// Go: ast/utilities.go:50 BlockIdSize (core.LinkPageSize)
const BLOCK_ID_SIZE: u64 = 256;

/// The cell of `id` (not 0): `BIG_ID` when it has none.
#[inline]
fn id_cell(id: u64) -> IdCell {
    if let Ok(cell) = IdCell::try_from(id)
        && cell < BLOCK_CELL
    {
        return cell;
    }
    match id
        .checked_sub(BLOCK_ID_OFFSET)
        .and_then(|n| IdCell::try_from(n).ok())
    {
        Some(n) if n < BIG_ID - BLOCK_CELL => BLOCK_CELL | n,
        _ => BIG_ID,
    }
}

/// The id of a cell that is neither 0 nor `BIG_ID`: a global id below
/// `BLOCK_CELL`, or `BLOCK_CELL | n` for the block id `BLOCK_ID_OFFSET + n`.
// A block cell is `BLOCK_CELL | n`: no branch. The terms are below 2^31 and
// at most `BLOCK_ID_OFFSET`, so the sum does not wrap.
#[inline(always)]
fn small_cell_id(cell: IdCell) -> u64 {
    u64::from(cell & !BLOCK_CELL).wrapping_add(u64::from(cell >> 31).wrapping_mul(BLOCK_ID_OFFSET))
}

/// The id in `cell`, or None for an empty cell (`cell_id`).
#[inline(always)]
fn known_cell_id<K: Eq + std::hash::Hash>(
    cell: IdCell,
    big: &FxHashMap<K, u64>,
    place: K,
) -> Option<u64> {
    match cell {
        0 => None,
        // A `BIG_ID` cell is set with its entry (`cell_id`).
        BIG_ID => big.get(&place).copied(),
        id => Some(small_cell_id(id)),
    }
}

/// The id in `cell`, assigned now by `give` when it has none. `big` keeps
/// the ids that have no cell, by `place`.
#[inline(always)]
fn cell_id<K: Eq + std::hash::Hash>(
    cell: &mut IdCell,
    big: &mut FxHashMap<K, u64>,
    place: K,
    give: impl FnOnce() -> u64,
) -> u64 {
    match *cell {
        0 => {
            let id = give();
            *cell = id_cell(id);
            if *cell == BIG_ID {
                big.insert(place, id);
            }
            id
        }
        // A `BIG_ID` cell is set with its entry (the arm above). Without
        // one, the id is given again, as a first request gives it.
        BIG_ID => match big.get(&place) {
            Some(&id) => id,
            None => {
                let id = give();
                big.insert(place, id);
                id
            }
        },
        id => small_cell_id(id),
    }
}

/// The ids of the binder symbols of one program, by index, in chunks of the
/// symbol chunk size of `SymbolArena` (`BINDER_ID_CHUNK`), as `IdCell`s. A
/// chunk is made at the first id in it. A binder arena and its checker copies
/// share one (`SymbolArena::binder_symbol_ids`), as an index names one binder
/// symbol in each of them.
#[derive(Debug, Default)]
pub(crate) struct BinderSymbolIds {
    /// None: no id in this chunk yet.
    chunks: Vec<Option<Box<[IdCell; BINDER_ID_CHUNK]>>>,
    /// The ids that have no cell (`BIG_ID`), by index.
    big: FxHashMap<usize, u64>,
}

/// The symbols of one `SymbolArena` chunk (core.rs `COW_CHUNK_LEN`).
const BINDER_ID_SHIFT: usize = 8;
const BINDER_ID_CHUNK: usize = 1 << BINDER_ID_SHIFT;

impl BinderSymbolIds {
    /// The id of index `index`, assigned now when it has none.
    // PERF: the hot path of `get_symbol_id` is one more load and test than
    // a dense `Vec`; a new chunk is out of line.
    #[inline(always)]
    fn id(&mut self, index: usize, give: impl FnOnce() -> u64) -> u64 {
        if let Some(Some(chunk)) = self.chunks.get_mut(index >> BINDER_ID_SHIFT)
            && let Some(cell) = chunk.get_mut(index & (BINDER_ID_CHUNK - 1))
        {
            return cell_id(cell, &mut self.big, index, give);
        }
        self.id_in_new_chunk(index, give)
    }

    /// The id of index `index` when it has one.
    #[inline(always)]
    fn known(&self, index: usize) -> Option<u64> {
        let Some(Some(chunk)) = self.chunks.get(index >> BINDER_ID_SHIFT) else {
            return None;
        };
        known_cell_id(*chunk.get(index & (BINDER_ID_CHUNK - 1))?, &self.big, index)
    }

    /// `id` when the chunk of `index` has no ids: makes the chunk.
    #[cold]
    #[inline(never)]
    fn id_in_new_chunk(&mut self, index: usize, give: impl FnOnce() -> u64) -> u64 {
        let chunk = index >> BINDER_ID_SHIFT;
        if chunk >= self.chunks.len() {
            // An index of a symbol arena is far below `usize::MAX`.
            self.chunks.resize_with(chunk.saturating_add(1), || None);
        }
        let mut ids = Box::new([0; BINDER_ID_CHUNK]);
        // `index & (BINDER_ID_CHUNK - 1)` is below `BINDER_ID_CHUNK`.
        let id = match ids.get_mut(index & (BINDER_ID_CHUNK - 1)) {
            Some(cell) => cell_id(cell, &mut self.big, index, give),
            None => give(),
        };
        if let Some(entry) = self.chunks.get_mut(chunk) {
            *entry = Some(ids);
        }
        id
    }
}

/// The ids of the symbols that one checker arena made. Such a symbol has an
/// index that other arenas use for other symbols, so its id cannot live in
/// `BinderSymbolIds`.
#[derive(Debug, Default)]
pub(crate) struct OwnSymbolIds {
    /// By place among the arena's own symbols (`SymbolIds::own_place`), as
    /// `IdCell`s.
    ids: Vec<IdCell>,
    /// The ids that have no cell (`BIG_ID`), by place.
    big: FxHashMap<usize, u64>,
}

impl OwnSymbolIds {
    /// The id of the own symbol at `place`, assigned now when it has none.
    #[inline(always)]
    fn id(&mut self, place: usize, give: impl FnOnce() -> u64) -> u64 {
        match self.ids.get_mut(place) {
            Some(cell) => cell_id(cell, &mut self.big, place, give),
            None => self.id_past_end(place, give),
        }
    }

    /// The id of the own symbol at `place` when it has one.
    #[inline(always)]
    fn known(&self, place: usize) -> Option<u64> {
        known_cell_id(*self.ids.get(place)?, &self.big, place)
    }

    /// `id` for a place past the end of `ids`: grows it to twice its length
    /// or more (zero cells have no id), so a run of new symbols grows it
    /// rarely.
    #[cold]
    #[inline(never)]
    fn id_past_end(&mut self, place: usize, give: impl FnOnce() -> u64) -> u64 {
        let len = place
            .saturating_add(1)
            .max(self.ids.len().saturating_mul(2))
            .max(BINDER_ID_CHUNK);
        self.ids.resize(len, 0);
        match self.ids.get_mut(place) {
            Some(cell) => cell_id(cell, &mut self.big, place, give),
            None => give(),
        }
    }
}

// Go: ast/utilities.go:24 GetNodeId
// PORT: Go `ast.NodeId` is a `uint64`; returned here as `u64`.
pub fn get_node_id(ast: &Ast, node: Node) -> u64 {
    if let Some(id) = ast.caches.node_ids.get(node) {
        return id;
    }
    let id = ast.next_node_id();
    ast.caches.node_ids.insert(node, id);
    id
}

// Go: ast/utilities.go:36 GetSymbolId
// PORT: Go `ast.SymbolId` is a `uint64`; returned here as `u64`. A symbol
// handle is an index into `symbols`, which gives the slot where the id is
// kept (see `SymbolArena::id_slot`).
// PERF: a new id is given out of line (`give_symbol_id`), so its log call
// holds no register of this path (a log call between the read and the store
// of the id cell cost hono 0.007% instructions, a flag 0.004%).
pub fn get_symbol_id(symbols: &SymbolArena, symbol: SymbolId) -> u64 {
    match known_symbol_id(symbols, symbol) {
        Some(id) => id,
        None => give_symbol_id(symbols, symbol),
    }
}

/// The id of `symbol` when it has one.
// PERF: `try_borrow_mut`, as the give path: a shared borrow takes 3 more
// instructions. No borrow is held across a read or a give, so the borrows
// succeed; a failed one gives `None`.
#[inline(always)]
fn known_symbol_id(symbols: &SymbolArena, symbol: SymbolId) -> Option<u64> {
    match symbols.id_slot(symbol) {
        IdSlot::Binder(index) => symbols
            .binder_symbol_ids()
            .try_borrow_mut()
            .ok()?
            .known(index as usize),
        IdSlot::Own(place) => symbols
            .own_symbol_ids()
            .try_borrow_mut()
            .ok()?
            .known(place as usize),
    }
}

/// `get_symbol_id` of a symbol that `known_symbol_id` has no id for: gives
/// it one (Go `nextSymbolId.Add(1)`) unless it has one after all.
#[cold]
#[inline(never)]
fn give_symbol_id(symbols: &SymbolArena, symbol: SymbolId) -> u64 {
    symbol_id_or(symbols, symbol, || symbols.next_symbol_id())
}

/// The id of `symbol`, assigned now by `give` when it has none.
/// A table that another access holds (none does: `give` reads only the id
/// counters) gives a new id, as a first request does.
#[inline(always)]
fn symbol_id_or(symbols: &SymbolArena, symbol: SymbolId, give: impl FnOnce() -> u64) -> u64 {
    match symbols.id_slot(symbol) {
        IdSlot::Binder(index) => match symbols.binder_symbol_ids().try_borrow_mut() {
            Ok(mut ids) => ids.id(index as usize, give),
            Err(_) => give(),
        },
        IdSlot::Own(place) => match symbols.own_symbol_ids().try_borrow_mut() {
            Ok(mut ids) => ids.id(place as usize, give),
            Err(_) => give(),
        },
    }
}

// Go: ast/utilities.go:74 SymbolIdGenerator
/// The block ids of one link store (`checker::ValueSymbolLinkStore`). It
/// takes a block of `BLOCK_ID_SIZE` ids from its program's block counter
/// when it has given the last one, and gives them in order. The rest of a
/// block is lost with the store, as in Go.
// PORT: `Cell`s, as the store's `TryGet` reads take `&self`.
#[derive(Debug, Default)]
pub struct SymbolIdGenerator {
    next: std::cell::Cell<u64>,
    /// The end of the block of `next`.
    end: std::cell::Cell<u64>,
}

impl SymbolIdGenerator {
    // Go: ast/utilities.go:79 (*SymbolIdGenerator).GetSymbolId
    /// The id of `symbol`: a block id of this generator when it has no id.
    /// A symbol with an id (global or block) keeps it, and takes nothing.
    // PERF: one call with the id path inlined, as `get_symbol_id`. Inlined
    // into `ValueSymbolLinkStore::insert_new_by_id`, the path was split into
    // 3 calls (hono +0.6% instructions).
    #[inline(never)]
    pub fn get_symbol_id(&self, symbols: &SymbolArena, symbol: SymbolId) -> u64 {
        symbol_id_or(symbols, symbol, || self.next_id(symbols))
    }

    /// The next block id, from a new block when the last one is used up
    /// (Go `nextSymbolBlockId.Add(BlockIdSize) - BlockIdSize`).
    fn next_id(&self, symbols: &SymbolArena) -> u64 {
        let mut next = self.next.get();
        if next == self.end.get() {
            next = symbols.next_symbol_block(BLOCK_ID_SIZE);
            self.end.set(next.saturating_add(BLOCK_ID_SIZE));
        }
        // A program's block ids end far below 2^48.
        self.next.set(next.saturating_add(1));
        BLOCK_ID_OFFSET.saturating_add(next)
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod symbol_id_tests {
    use super::*;

    /// Two checker arenas made from one binder arena share the ids of the
    /// binder symbols. Their own symbols (`is_own_index`) get ids of their
    /// own, also at one index in both arenas.
    #[test]
    fn checker_symbols_have_ids_of_their_own() {
        let names = crate::core::Names::for_tests();
        let mut binder = SymbolArena::new(crate::core::TableKey::for_tests());
        let shared = binder.new_symbol(SymbolFlags::NONE, names.intern("shared"));
        let later = binder.new_symbol(SymbolFlags::NONE, names.intern("later"));
        let mut first = binder.for_checker();
        let mut second = binder.for_checker();
        let own_first = first.new_symbol(SymbolFlags::NONE, names.intern("own"));
        let own_second = second.new_symbol(SymbolFlags::NONE, names.intern("own"));
        assert_eq!(
            own_first, own_second,
            "the test needs one index for two symbols"
        );
        assert!(is_own_index(own_first.0) && !is_own_index(later.0));

        let id_later = get_symbol_id(&second, later);
        let id_own_first = get_symbol_id(&first, own_first);
        let id_own_second = get_symbol_id(&second, own_second);
        assert_ne!(id_own_first, id_later);
        assert_ne!(id_own_first, id_own_second);
        assert_ne!(id_own_second, id_later);
        assert_eq!(get_symbol_id(&binder, later), id_later);
        assert_eq!(
            get_symbol_id(&first, shared),
            get_symbol_id(&second, shared)
        );
        assert_eq!(get_symbol_id(&first, own_first), id_own_first);
        assert_eq!(get_symbol_id(&second, own_second), id_own_second);
    }

    /// linkids1: a block id lives in the 4-byte cell of a binder symbol
    /// and of a checker symbol. A second generator takes the next block of
    /// the program's block counter, not the block of an id that a cell
    /// already holds.
    #[test]
    fn block_ids_come_with_the_block_counter() {
        std::thread::spawn(|| {
            let names = crate::core::Names::for_tests();
            let mut binder = SymbolArena::new(crate::core::TableKey::for_tests());
            let [a, b] =
                ["a", "b"].map(|name| binder.new_symbol(SymbolFlags::NONE, names.intern(name)));
            let mut checker = binder.for_checker();
            let own = checker.new_symbol(SymbolFlags::NONE, names.intern("own"));
            let ids = SymbolIdGenerator::default();
            assert_eq!(ids.get_symbol_id(&checker, a), BLOCK_ID_OFFSET);
            assert_eq!(ids.get_symbol_id(&checker, own), BLOCK_ID_OFFSET + 1);
            assert_eq!(get_symbol_id(&checker, own), BLOCK_ID_OFFSET + 1);
            assert_eq!(get_symbol_id(&binder, a), BLOCK_ID_OFFSET);
            let ids = SymbolIdGenerator::default();
            assert_eq!(ids.get_symbol_id(&binder, b), BLOCK_ID_OFFSET + 256);
            assert_eq!(binder.id_counters().1, 512);
        })
        .join()
        .unwrap();
        // A global id and a block id past the cell range go to `big`.
        let mut big = FxHashMap::default();
        for id in [1, (1 << 31) - 1, 1 << 31, BLOCK_ID_OFFSET + (1 << 31)] {
            let mut cell = 0;
            assert_eq!(cell_id(&mut cell, &mut big, id, || id), id);
            assert_eq!(cell_id(&mut cell, &mut big, id, || 0), id);
        }
        assert_eq!(big.len(), 2);
    }

    /// A generator gives whole blocks of ids in order, and a global id
    /// between them comes from the global counter (Go `GetSymbolId`).
    #[test]
    fn block_ids_are_whole_blocks_in_order() {
        const O: u64 = BLOCK_ID_OFFSET;
        let given = std::thread::spawn(|| {
            let names = crate::core::Names::for_tests();
            let mut binder = SymbolArena::new(crate::core::TableKey::for_tests());
            let symbols: Vec<_> = (0..300)
                .map(|n| binder.new_symbol(SymbolFlags::NONE, names.intern(&format!("s{n}"))))
                .collect();
            let global = binder.new_symbol(SymbolFlags::NONE, names.intern("global"));
            let ids = SymbolIdGenerator::default();
            let mut given = Vec::new();
            for (n, &symbol) in symbols.iter().enumerate() {
                if n == 260 {
                    assert_eq!(get_symbol_id(&binder, global), 1);
                }
                given.push(ids.get_symbol_id(&binder, symbol));
            }
            given
        })
        .join()
        .unwrap();
        let ids: Vec<u64> = (0..300).map(|n| O + n).collect();
        assert_eq!(given, ids);
    }

    /// Two binder arenas have the same indexes for other symbols, so each
    /// has ids of its own, from a counter of its own.
    #[test]
    fn binder_arenas_of_two_programs_have_ids_of_their_own() {
        let names = crate::core::Names::for_tests();
        let mut first = SymbolArena::new(crate::core::TableKey::for_tests());
        let mut second = SymbolArena::new(crate::core::TableKey::for_tests());
        let in_first = first.new_symbol(SymbolFlags::NONE, names.intern("a"));
        let in_second = second.new_symbol(SymbolFlags::NONE, names.intern("b"));
        let later = first.new_symbol(SymbolFlags::NONE, names.intern("later"));
        let later_second = second.new_symbol(SymbolFlags::NONE, names.intern("later"));
        assert_eq!(in_first, in_second, "the test needs one index");
        let id_first = get_symbol_id(&first, in_first);
        assert_eq!(get_symbol_id(&first, later), id_first + 1);
        // The other order in the second: a table of both would answer with
        // the ids of the first.
        assert_eq!(
            get_symbol_id(&second, later_second),
            id_first,
            "each program counts from the start"
        );
        let id_second = get_symbol_id(&second, in_second);
        assert_eq!(id_second, id_first + 1);
        let [block_first, block_second] =
            [&first, &second].map(|arena| SymbolIdGenerator::default().next_id(arena));
        assert_eq!(
            (block_first, block_second),
            (BLOCK_ID_OFFSET, BLOCK_ID_OFFSET),
            "each program takes its own blocks"
        );
        assert_eq!(get_symbol_id(&first, in_first), id_first);
        assert_eq!(get_symbol_id(&second, in_second), id_second);
        assert_eq!(get_symbol_id(&first.for_checker(), in_first), id_first);
        drop(first);
        assert_eq!(get_symbol_id(&second, in_second), id_second);
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects
)]
mod node_id_tests {
    use super::*;

    /// A node id goes into a symbol name (`pattern@<id>`), so each program
    /// counts from the start, whatever else ran on the thread.
    #[test]
    fn each_ast_counts_its_node_ids() {
        let (first, second) = (Ast::for_tests(), Ast::for_tests());
        let id_of = |ast: &Ast| {
            let node = NodeFactory::new(ast).new_identifier("n");
            let id = get_node_id(ast, node);
            assert_eq!(get_node_id(ast, node), id, "an id stays");
            id
        };
        assert_eq!([id_of(&first), id_of(&first)], [1, 2]);
        assert_eq!(id_of(&second), 1);
    }
}
