//! Port of typescript-go `internal/ast/utilities.go` lines 1-905.

use crate::prelude::*;

// Atomic ids

// PORT: Go keeps `nextNodeId`/`nextSymbolId`/`nextSymbolBlockId` as
// process-wide atomics and stores the lazily assigned id on the node or
// symbol. Our AST and symbol arena entries have no id slot, so the lazily
// assigned ids live in thread-local maps keyed by handle. Ids are still
// assigned on first request in request order, like Go. Go's
// `nextNodeBlockId` has no port: node link stores give no node ids (their
// ids reach no output).
thread_local! {
    // Forgets the ids of dead file versions (`PerFileMap`, lsshells M3a).
    // Their nodes are not read again, and an id is never given twice: a
    // node of a dead version that has no id here panics (`get_node_id`).
    static NODE_IDS: RefCell<PerFileMap<u64>> = const { RefCell::new(PerFileMap::new()) };
    // By the binder arena of a program and the index of a binder symbol
    // (`BinderSymbolIds`): a binder arena and its checker copies give an
    // index the same binder symbol (`SymbolArena::id_slot`).
    static SYMBOL_IDS: RefCell<BinderSymbolIds> = const { RefCell::new(BinderSymbolIds::new()) };
    // The ids of the symbols that checker arenas add, by arena.
    static OWN_SYMBOL_IDS: RefCell<OwnSymbolIds> = const { RefCell::new(OwnSymbolIds::new()) };
}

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
    if id < u64::from(BLOCK_CELL) {
        return id as IdCell;
    }
    match id.checked_sub(BLOCK_ID_OFFSET) {
        Some(n) if n < u64::from(BIG_ID - BLOCK_CELL) => BLOCK_CELL | n as IdCell,
        _ => BIG_ID,
    }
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
        BIG_ID => Some(big[&place]),
        // A block cell is `BLOCK_CELL | n`: no branch.
        id => Some(u64::from(id & !BLOCK_CELL) + (u64::from(id >> 31) * BLOCK_ID_OFFSET)),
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
        BIG_ID => big[&place],
        // A block cell is `BLOCK_CELL | n`: no branch.
        id => u64::from(id & !BLOCK_CELL) + (u64::from(id >> 31) * BLOCK_ID_OFFSET),
    }
}

/// The ids of the binder symbols of one arena, by index, in chunks of the
/// symbol chunk size of `SymbolArena` (`BINDER_ID_CHUNK`), as `IdCell`s. A
/// chunk is made at the first id in it.
#[derive(Debug, Default)]
struct BinderIdChunks {
    /// None: no id in this chunk yet.
    chunks: Vec<Option<Box<[IdCell; BINDER_ID_CHUNK]>>>,
    /// The ids that have no cell (`BIG_ID`), by index.
    big: FxHashMap<usize, u64>,
}

/// The symbols of one `SymbolArena` chunk (core.rs `COW_CHUNK_LEN`).
const BINDER_ID_SHIFT: usize = 8;
const BINDER_ID_CHUNK: usize = 1 << BINDER_ID_SHIFT;

impl BinderIdChunks {
    const fn new() -> Self {
        Self {
            chunks: Vec::new(),
            big: FxHashMap::with_hasher(rustc_hash::FxBuildHasher),
        }
    }

    /// The id of index `index`, assigned now when it has none.
    // PERF: the hot path of `get_symbol_id` is one more load and test than
    // a dense `Vec`; a new chunk is out of line.
    #[inline(always)]
    fn id(&mut self, index: usize, give: impl FnOnce() -> u64) -> u64 {
        if let Some(Some(chunk)) = self.chunks.get_mut(index >> BINDER_ID_SHIFT) {
            return cell_id(
                &mut chunk[index & (BINDER_ID_CHUNK - 1)],
                &mut self.big,
                index,
                give,
            );
        }
        self.id_in_new_chunk(index, give)
    }

    /// The id of index `index` when it has one.
    #[inline(always)]
    fn known(&self, index: usize) -> Option<u64> {
        let Some(Some(chunk)) = self.chunks.get(index >> BINDER_ID_SHIFT) else {
            return None;
        };
        known_cell_id(chunk[index & (BINDER_ID_CHUNK - 1)], &self.big, index)
    }

    /// `id` when the chunk of `index` has no ids: makes the chunk.
    #[cold]
    #[inline(never)]
    fn id_in_new_chunk(&mut self, index: usize, give: impl FnOnce() -> u64) -> u64 {
        let chunk = index >> BINDER_ID_SHIFT;
        if chunk >= self.chunks.len() {
            self.chunks.resize_with(chunk + 1, || None);
        }
        let ids = self.chunks[chunk].insert(Box::new([0; BINDER_ID_CHUNK]));
        cell_id(
            &mut ids[index & (BINDER_ID_CHUNK - 1)],
            &mut self.big,
            index,
            give,
        )
    }
}

/// The ids of the binder symbols on one thread, by binder arena key. Each
/// program binds into an arena of its own, whose indexes start at 0, so an
/// index names a symbol of one arena only. One arena is in use at a time; a
/// thread that runs several programs switches between them, as with
/// `OwnSymbolIds`.
struct BinderSymbolIds {
    /// The arena whose ids are in `ids`.
    key: Option<u32>,
    ids: BinderIdChunks,
    /// The ids of the other arenas.
    others: FxHashMap<u32, BinderIdChunks>,
}

impl BinderSymbolIds {
    const fn new() -> Self {
        Self {
            key: None,
            ids: BinderIdChunks::new(),
            others: FxHashMap::with_hasher(rustc_hash::FxBuildHasher),
        }
    }

    /// The id of binder index `index` of arena `key`, assigned now when it
    /// has none.
    #[inline(always)]
    fn id(&mut self, key: u32, index: usize, give: impl FnOnce() -> u64) -> u64 {
        if self.key != Some(key) {
            self.switch_to(key);
        }
        self.ids.id(index, give)
    }

    /// The id of binder index `index` of arena `key` when it has one. None
    /// also when `key` is not the arena in `ids` (`id` switches).
    #[inline(always)]
    fn known(&self, key: u32, index: usize) -> Option<u64> {
        if self.key != Some(key) {
            return None;
        }
        self.ids.known(index)
    }

    /// Makes arena `key` the one in `ids`.
    #[cold]
    #[inline(never)]
    fn switch_to(&mut self, key: u32) {
        let ids = self.others.remove(&key).unwrap_or_default();
        let previous = std::mem::replace(&mut self.ids, ids);
        if let Some(key) = self.key {
            self.others.insert(key, previous);
        }
        self.key = Some(key);
    }
}

/// Frees this thread's ids of the binder symbols of the arena with key `key`.
/// The drop of its program calls it.
pub(crate) fn forget_binder_symbol_ids(key: u32) {
    // The thread may be ending, after its thread-locals.
    let _ = SYMBOL_IDS.try_with(|ids| {
        let mut ids = ids.borrow_mut();
        if ids.key == Some(key) {
            ids.key = None;
            ids.ids = BinderIdChunks::new();
        } else {
            ids.others.remove(&key);
        }
    });
}

/// True while this thread has a table for the binder arena with key `key`.
#[cfg(test)]
pub(crate) fn has_binder_symbol_ids(key: u32) -> bool {
    SYMBOL_IDS.with(|ids| {
        let ids = ids.borrow();
        ids.key == Some(key) || ids.others.contains_key(&key)
    })
}

/// The ids of the symbols that checker arenas add on one thread, by arena
/// key. Such a symbol has an index that other checkers use for other
/// symbols, so its id cannot live in `SYMBOL_IDS`. A checker
/// worker has one arena; a thread that runs checkers of several programs
/// (the language server's) switches between them.
struct OwnSymbolIds {
    /// The arena whose ids are in `ids`, or 0.
    key: u32,
    /// By place among the arena's own symbols (`SymbolIds::own_place`), as
    /// `IdCell`s.
    ids: Vec<IdCell>,
    /// The ids of the other arenas.
    others: FxHashMap<u32, Vec<IdCell>>,
    /// The ids that have no cell (`BIG_ID`), by arena and place.
    big: FxHashMap<(u32, usize), u64>,
    /// The arenas whose ids stay after the arena drops
    /// (`keep_own_symbol_ids`).
    kept: Vec<u32>,
}

impl OwnSymbolIds {
    const fn new() -> Self {
        Self {
            key: 0,
            ids: Vec::new(),
            others: FxHashMap::with_hasher(rustc_hash::FxBuildHasher),
            big: FxHashMap::with_hasher(rustc_hash::FxBuildHasher),
            kept: Vec::new(),
        }
    }

    /// The id of the own symbol at `place` of arena `key`, assigned now when
    /// it has none.
    #[inline(always)]
    fn id(&mut self, key: u32, place: usize, give: impl FnOnce() -> u64) -> u64 {
        if self.key != key {
            self.switch_to(key);
        }
        match self.ids.get_mut(place) {
            Some(cell) => cell_id(cell, &mut self.big, (key, place), give),
            None => self.id_past_end(key, place, give),
        }
    }

    /// The id of the own symbol at `place` of arena `key` when it has one.
    /// None also when `key` is not the arena in `ids` (`id` switches).
    #[inline(always)]
    fn known(&self, key: u32, place: usize) -> Option<u64> {
        if self.key != key {
            return None;
        }
        known_cell_id(*self.ids.get(place)?, &self.big, (key, place))
    }

    /// `id` for a place past the end of `ids`: grows it to twice its length
    /// or more (zero cells have no id), so a run of new symbols grows it
    /// rarely.
    #[cold]
    #[inline(never)]
    fn id_past_end(&mut self, key: u32, place: usize, give: impl FnOnce() -> u64) -> u64 {
        let len = (place + 1).max(self.ids.len() * 2).max(BINDER_ID_CHUNK);
        self.ids.resize(len, 0);
        cell_id(&mut self.ids[place], &mut self.big, (key, place), give)
    }

    /// Makes arena `key` the one in `ids`.
    #[cold]
    #[inline(never)]
    fn switch_to(&mut self, key: u32) {
        let ids = self.others.remove(&key).unwrap_or_default();
        let previous = std::mem::replace(&mut self.ids, ids);
        if self.key != 0 {
            self.others.insert(self.key, previous);
        }
        self.key = key;
    }
}

/// Frees this thread's ids of the own symbols of arena `key`. A checker
/// arena calls it when it drops. The ids of a kept arena stay.
pub(crate) fn forget_own_symbol_ids(key: u32) {
    // The thread may be ending, after its thread-locals.
    let _ = OWN_SYMBOL_IDS.try_with(|own| {
        let mut own = own.borrow_mut();
        if own.kept.contains(&key) {
            return;
        }
        if own.key == key {
            own.key = 0;
            own.ids = Vec::new();
        } else {
            own.others.remove(&key);
        }
        if !own.big.is_empty() {
            own.big.retain(|&(arena, _), _| arena != key);
        }
    });
}

/// Keeps this thread's ids of the own symbols of arena `key` after the
/// arena drops. A shadow of one of those symbols in another arena
/// (`SymbolArena::push_shadow`) keeps its id there, as Go keeps the id on
/// the symbol for as long as any checker holds it.
pub(crate) fn keep_own_symbol_ids(key: u32) {
    OWN_SYMBOL_IDS.with(|own| {
        let mut own = own.borrow_mut();
        if !own.kept.contains(&key) {
            own.kept.push(key);
        }
    });
}

// Go: ast/utilities.go:24 GetNodeId
// PORT: Go `ast.NodeId` is a `uint64`; returned here as `u64`.
pub fn get_node_id(ast: &Ast, node: Node) -> u64 {
    NODE_IDS.with(|ids| {
        let mut ids = ids.borrow_mut();
        if let Some(id) = ids.get(&node) {
            return *id;
        }
        ids.write();
        if ids.is_dead(node) {
            crate::ast::file_version::released(node.file_index());
        }
        let id = ast.next_node_id();
        ids.write().insert(node, id);
        id
    })
}

// Go: ast/utilities.go:36 GetSymbolId
// PORT: Go `ast.SymbolId` is a `uint64`; returned here as `u64`. A symbol
// handle is an index into `symbols`, which gives the slot where the id is
// kept (see `SymbolArena::id_slot`).
// PERF: an id that this thread has is read with no call and no test more
// than R229's; a new id is given out of line (`give_symbol_id`), so its
// log call holds no register of this path (a log call between the read and
// the store of the id cell cost hono 0.007% instructions, a flag 0.004%).
pub fn get_symbol_id(symbols: &SymbolArena, symbol: SymbolId) -> u64 {
    match known_symbol_id(symbols, symbol) {
        Some(id) => id,
        None => give_symbol_id(symbols, symbol),
    }
}

/// The id of `symbol` when this thread has one.
// PERF: `borrow_mut`, as the give path: a shared `borrow` takes 3 more
// instructions.
#[inline(always)]
fn known_symbol_id(symbols: &SymbolArena, symbol: SymbolId) -> Option<u64> {
    let slot = symbols.id_slot(symbol);
    let place = slot.place as usize;
    match slot.owner {
        IdOwner::Binder(key) => SYMBOL_IDS.with(|ids| ids.borrow_mut().known(key, place)),
        IdOwner::Checker(key) => OWN_SYMBOL_IDS.with(|own| own.borrow_mut().known(key, place)),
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
#[inline(always)]
fn symbol_id_or(symbols: &SymbolArena, symbol: SymbolId, give: impl FnOnce() -> u64) -> u64 {
    let slot = symbols.id_slot(symbol);
    let place = slot.place as usize;
    match slot.owner {
        IdOwner::Binder(key) => SYMBOL_IDS.with(|ids| ids.borrow_mut().id(key, place, give)),
        IdOwner::Checker(key) => OWN_SYMBOL_IDS.with(|own| own.borrow_mut().id(key, place, give)),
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
            self.end.set(next + BLOCK_ID_SIZE);
        }
        self.next.set(next + 1);
        BLOCK_ID_OFFSET + next
    }
}

// Go: ast/utilities.go:95 GetSymbolTable
// PORT: Go takes `*SymbolTable` and allocates the map in place. The arena
// must be mutable to allocate a table.
pub fn get_symbol_table(symbols: &mut SymbolArena, data: &mut SymbolTable) -> SymbolTable {
    if data.is_nil() {
        *data = symbols.new_table();
    }
    *data
}

// Go: ast/utilities.go:102 GetMembers
pub fn get_members(symbols: &mut SymbolArena, symbol: SymbolId) -> SymbolTable {
    let mut members = symbols.sym(symbol).members;
    let table = get_symbol_table(symbols, &mut members);
    symbols.sym_mut(symbol).members = members;
    table
}

// Go: ast/utilities.go:106 GetExports
pub fn get_exports(symbols: &mut SymbolArena, symbol: SymbolId) -> SymbolTable {
    let mut exports = symbols.sym(symbol).exports;
    let table = get_symbol_table(symbols, &mut exports);
    symbols.sym_mut(symbol).exports = exports;
    table
}

// Go: ast/utilities.go:110 GetLocals
// PORT: Go writes `container.LocalsContainerData().Locals`. Installed binder
// data (`Node::locals`) is not written again, so the binder passes the
// mutable per-node bind data of the file it is binding, indexed by
// `NodeId::index()`.
pub fn get_locals(
    symbols: &mut SymbolArena,
    node_bind: &mut [NodeBindData],
    container: Node,
) -> SymbolTable {
    let index = container.node_id().index();
    let mut locals = node_bind[index].locals;
    let table = get_symbol_table(symbols, &mut locals);
    node_bind[index].locals = locals;
    table
}

// Determines if a node is missing (either `nil` or empty)
// Go: ast/utilities.go:115 NodeIsMissing
// PERF: noderef1 G1. The loc and the kind are read through one view
// (`NodeRef`).
pub fn node_is_missing(ast: &Ast, node: Node) -> bool {
    if node.is_nil() {
        return true;
    }
    let node = NodeRef::new(ast, node);
    let loc = node.loc(ast);
    loc.pos() == loc.end() && loc.pos() >= 0 && node.kind(ast) != SyntaxKind::EndOfFile
}

// Determines if a node is present
// Go: ast/utilities.go:120 NodeIsPresent
pub fn node_is_present(ast: &Ast, node: Node) -> bool {
    !node_is_missing(ast, node)
}

// Determines if a node contains synthetic positions
// Go: ast/utilities.go:125 NodeIsSynthesized
pub fn node_is_synthesized(ast: &Ast, node: Node) -> bool {
    position_is_synthesized(node.loc(ast).pos()) || position_is_synthesized(node.loc(ast).end())
}

// Go: ast/utilities.go:129 RangeIsSynthesized
pub fn range_is_synthesized(loc: TextRange) -> bool {
    position_is_synthesized(loc.pos()) || position_is_synthesized(loc.end())
}

// Determines whether a position is synthetic
// Go: ast/utilities.go:134 PositionIsSynthesized
pub fn position_is_synthesized(pos: i32) -> bool {
    pos < 0
}

// Go: ast/utilities.go:149 NodeKindIs
pub fn node_kind_is(ast: &Ast, node: Node, kinds: &[SyntaxKind]) -> bool {
    kinds.contains(&node.kind(ast))
}

// Go: ast/utilities.go:153 IsModifier
pub fn is_modifier(ast: &Ast, node: Node) -> bool {
    is_modifier_kind(node.kind(ast))
}

// Go: ast/utilities.go:157 IsModifierLike
pub fn is_modifier_like(ast: &Ast, node: Node) -> bool {
    is_modifier(ast, node) || is_decorator(ast, node)
}

// Go: ast/utilities.go:161 IsCompoundAssignment
pub fn is_compound_assignment(token: SyntaxKind) -> bool {
    (token as u16) >= (SyntaxKind::FIRST_COMPOUND_ASSIGNMENT as u16)
        && (token as u16) <= (SyntaxKind::LAST_COMPOUND_ASSIGNMENT as u16)
}

/// The fields of a BinaryExpression, read once: Go `node.AsBinaryExpression()`
/// and its fields, plus `OperatorToken.Kind`. The binder reads them through
/// this view (`Binder::binary_view`) in `bind` and passes it on.
// PERF: binderview1 (cliperf1 rank 4a). Each accessor read (`left`,
// `operator_token`, `right`, `type_`) looks the node up again: about 45
// instructions and 2 file block lookups, and the binder made about 7
// `operator_token` reads per BinaryExpression. A view loads the node data
// once and resolves the child ids with no lookup (`FrozenIds`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BinaryView {
    pub left: Node,
    pub operator_token: Node,
    /// Go `OperatorToken.Kind`.
    pub operator: SyntaxKind,
    pub right: Node,
}

impl BinaryView {
    /// The view of BinaryExpression `node`. `ids` is `frozen_store_ids` of
    /// the file of `node` (a caller that reads many nodes of one file reads
    /// it once). A node with no published data (synthetic, unpublished or
    /// of a freeable file version), or no `ids`, reads each field with its
    /// accessor. Panics as the accessors do when `node` is no
    /// BinaryExpression.
    #[inline]
    #[must_use]
    pub fn with_ids(ast: &Ast, node: Node, ids: Option<FrozenIds>) -> Self {
        let view = match (frozen_store_ast_node(ast, node), ids) {
            (Some(crate::astdata::NodeData::BinaryExpression(d)), Some(ids)) => {
                let operator_token = ids.node(d.operator_token);
                BinaryView {
                    left: ids.node(d.left),
                    operator_token,
                    operator: operator_token.kind(ast),
                    right: ids.node(d.right),
                }
            }
            _ => Self::read(ast, node),
        };
        debug_assert_eq!(view, Self::read(ast, node), "binary view of {node:?}");
        view
    }

    /// `with_ids` with the ids of the file of `node`.
    #[inline]
    #[must_use]
    pub fn new(ast: &Ast, node: Node) -> Self {
        Self::with_ids(ast, node, frozen_store_ids(ast, node.file_index()))
    }

    /// The view from the field accessors.
    #[cold]
    #[inline(never)]
    fn read(ast: &Ast, node: Node) -> Self {
        let operator_token = node.operator_token(ast);
        BinaryView {
            left: node.left(ast),
            operator_token,
            operator: operator_token.kind(ast),
            right: node.right(ast),
        }
    }

    /// `is_destructuring_assignment` of the node of this view. An object or
    /// array literal is a left-hand side expression kind, so the kind test
    /// of `left` also gives Go `IsLeftHandSideExpression(Left)`.
    #[must_use]
    pub fn is_destructuring_assignment(&self, ast: &Ast) -> bool {
        self.operator == SyntaxKind::EqualsToken
            && matches!(
                self.left.kind(ast),
                SyntaxKind::ObjectLiteralExpression | SyntaxKind::ArrayLiteralExpression
            )
    }
}

// Go: ast/utilities.go:165 IsAssignmentExpression
pub fn is_assignment_expression(ast: &Ast, node: Node, exclude_compound_assignment: bool) -> bool {
    if node.kind(ast) == SyntaxKind::BinaryExpression {
        let operator = node.operator_token(ast).kind(ast);
        return (operator == SyntaxKind::EqualsToken
            || !exclude_compound_assignment && is_assignment_operator(operator))
            && is_left_hand_side_expression(ast, node.left(ast));
    }
    false
}

// Go: ast/utilities.go:181 IsDestructuringAssignment
pub fn is_destructuring_assignment(ast: &Ast, node: Node) -> bool {
    if is_assignment_expression(ast, node, true /*excludeCompoundAssignment*/) {
        let kind = node.left(ast).kind(ast);
        return kind == SyntaxKind::ObjectLiteralExpression
            || kind == SyntaxKind::ArrayLiteralExpression;
    }
    false
}

// Go: ast/utilities.go:189 IsObjectBindingOrAssignmentElement
pub fn is_object_binding_or_assignment_element(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::BindingElement
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::ShorthandPropertyAssignment
            | SyntaxKind::SpreadAssignment
    )
}

// Go: ast/utilities.go:200 IsArrayBindingOrAssignmentElement
pub fn is_array_binding_or_assignment_element(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::BindingElement
        | SyntaxKind::OmittedExpression
        | SyntaxKind::SpreadElement
        | SyntaxKind::ArrayLiteralExpression
        | SyntaxKind::ObjectLiteralExpression
        | SyntaxKind::Identifier
        | SyntaxKind::PropertyAccessExpression
        | SyntaxKind::ElementAccessExpression => return true,
        _ => {}
    }
    is_assignment_expression(ast, node, true /*excludeCompoundAssignment*/)
}

// Go: ast/utilities.go:215 IsBindingPattern
// PERF: noderef1 G3. One kind read, inline.
#[inline]
pub fn is_binding_pattern(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ObjectBindingPattern | SyntaxKind::ArrayBindingPattern
    )
}

// Go: ast/utilities.go:219 IsForInOrOfStatement
pub fn is_for_in_or_of_statement(ast: &Ast, node: Node) -> bool {
    node.is_some()
        && (node.kind(ast) == SyntaxKind::ForInStatement
            || node.kind(ast) == SyntaxKind::ForOfStatement)
}

// A node is an assignment target if it is on the left hand side of an '=' token, if it is parented by a property
// assignment in an object literal that is an assignment target, or if it is parented by an array literal that is
// an assignment target. Examples include 'a = xxx', '{ p: a } = xxx', '[{ a }] = xxx'.
// (Note that `p` is not a target in the above examples, only `a`.)
// Go: ast/utilities.go:227 IsAssignmentTarget
pub fn is_assignment_target(ast: &Ast, node: Node) -> bool {
    get_assignment_target(ast, node).is_some()
}

// Returns the BinaryExpression, PrefixUnaryExpression, PostfixUnaryExpression, or ForInOrOfStatement that references
// the given node as an assignment target
// Go: ast/utilities.go:233 GetAssignmentTarget
// PERF: U4 (CH7). A step inside a published store reads the parent and its
// kind with one store lookup (`frozen_store_parent_kind`).
// PERF: deferbody1. Most calls end at the first step, at a parent kind that
// the walk does not handle (a call, a property access, a statement). That
// step is inline at the caller; the walk is out of line.
#[inline(always)]
pub fn get_assignment_target(ast: &Ast, node: Node) -> Node {
    let (parent, parent_kind) = assignment_target_parent(ast, node);
    match parent_kind {
        SyntaxKind::BinaryExpression
        | SyntaxKind::PrefixUnaryExpression
        | SyntaxKind::PostfixUnaryExpression
        | SyntaxKind::ForInStatement
        | SyntaxKind::ForOfStatement
        | SyntaxKind::ParenthesizedExpression
        | SyntaxKind::ArrayLiteralExpression
        | SyntaxKind::SpreadElement
        | SyntaxKind::NonNullExpression
        | SyntaxKind::SpreadAssignment
        | SyntaxKind::ShorthandPropertyAssignment
        | SyntaxKind::PropertyAssignment => {
            get_assignment_target_from(ast, node, parent, parent_kind)
        }
        _ => Node::NIL,
    }
}

/// Go `node.Parent` and `node.Parent.Kind`: one store lookup for a parent in
/// the same published store (`frozen_store_parent_kind`).
#[inline(always)]
fn assignment_target_parent(ast: &Ast, node: Node) -> (Node, SyntaxKind) {
    match frozen_store_parent_kind(ast, node) {
        Some(parent_and_kind) => parent_and_kind,
        None => node_parent_and_kind_slow(ast, node),
    }
}

/// `node.Parent` and its kind, read one by one: a parent in another store,
/// a nil parent (its kind read panics, as Go does) or a node that is not in
/// a published store.
#[cold]
#[inline(never)]
fn node_parent_and_kind_slow(ast: &Ast, node: Node) -> (Node, SyntaxKind) {
    let parent = node.parent(ast);
    (parent, parent.kind(ast))
}

/// The walk of `get_assignment_target` from `node`, whose parent `parent`
/// of kind `parent_kind` the caller has read.
#[inline(never)]
fn get_assignment_target_from(
    ast: &Ast,
    node: Node,
    parent: Node,
    parent_kind: SyntaxKind,
) -> Node {
    let mut node = node;
    let (mut parent, mut parent_kind) = (parent, parent_kind);
    loop {
        match parent_kind {
            SyntaxKind::BinaryExpression => {
                if is_assignment_operator(parent.operator_token(ast).kind(ast))
                    && parent.left(ast) == node
                {
                    return parent;
                }
                return Node::NIL;
            }
            SyntaxKind::PrefixUnaryExpression => {
                if parent.operator(ast) == SyntaxKind::PlusPlusToken
                    || parent.operator(ast) == SyntaxKind::MinusMinusToken
                {
                    return parent;
                }
                return Node::NIL;
            }
            SyntaxKind::PostfixUnaryExpression => {
                if parent.operator(ast) == SyntaxKind::PlusPlusToken
                    || parent.operator(ast) == SyntaxKind::MinusMinusToken
                {
                    return parent;
                }
                return Node::NIL;
            }
            SyntaxKind::ForInStatement | SyntaxKind::ForOfStatement => {
                if parent.initializer(ast) == node {
                    return parent;
                }
                return Node::NIL;
            }
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::SpreadElement
            | SyntaxKind::NonNullExpression => {
                node = parent;
            }
            SyntaxKind::SpreadAssignment => {
                node = parent.parent(ast);
            }
            SyntaxKind::ShorthandPropertyAssignment => {
                if parent.name(ast) != node {
                    return Node::NIL;
                }
                node = parent.parent(ast);
            }
            SyntaxKind::PropertyAssignment => {
                if parent.name(ast) == node {
                    return Node::NIL;
                }
                node = parent.parent(ast);
            }
            _ => return Node::NIL,
        }
        (parent, parent_kind) = assignment_target_parent(ast, node);
    }
}

// Go: ast/utilities.go:277 IsLogicalBinaryOperator
pub fn is_logical_binary_operator(token: SyntaxKind) -> bool {
    token == SyntaxKind::BarBarToken || token == SyntaxKind::AmpersandAmpersandToken
}

// Go: ast/utilities.go:281 IsLogicalOrCoalescingBinaryOperator
pub fn is_logical_or_coalescing_binary_operator(token: SyntaxKind) -> bool {
    is_logical_binary_operator(token) || token == SyntaxKind::QuestionQuestionToken
}

// Go: ast/utilities.go:285 IsLogicalOrCoalescingBinaryExpression
pub fn is_logical_or_coalescing_binary_expression(ast: &Ast, expr: Node) -> bool {
    is_binary_expression(ast, expr)
        && is_logical_or_coalescing_binary_operator(expr.operator_token(ast).kind(ast))
}

// Go: ast/utilities.go:289 IsLogicalOrCoalescingAssignmentExpression
pub fn is_logical_or_coalescing_assignment_expression(ast: &Ast, expr: Node) -> bool {
    is_binary_expression(ast, expr)
        && is_logical_or_coalescing_assignment_operator(expr.operator_token(ast).kind(ast))
}

// Go: ast/utilities.go:293 IsLogicalExpression
pub fn is_logical_expression(ast: &Ast, node: Node) -> bool {
    let mut node = node;
    loop {
        if node.kind(ast) == SyntaxKind::ParenthesizedExpression {
            node = node.expression(ast);
        } else if node.kind(ast) == SyntaxKind::PrefixUnaryExpression
            && node.operator(ast) == SyntaxKind::ExclamationToken
        {
            node = node.operand(ast);
        } else {
            return is_logical_or_coalescing_binary_expression(ast, node);
        }
    }
}

// Go: ast/utilities.go:305 IsAccessor
pub fn is_accessor(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::GetAccessor || node.kind(ast) == SyntaxKind::SetAccessor
}

// Go: ast/utilities.go:309 IsPropertyNameLiteral
pub fn is_property_name_literal(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::Identifier
            | SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::NumericLiteral
    )
}

// Go: ast/utilities.go:320 IsMemberName
pub fn is_member_name(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::Identifier || node.kind(ast) == SyntaxKind::PrivateIdentifier
}

// Go: ast/utilities.go:324 IsEntityName
// PERF: noderef1 G3. One kind read, inline.
#[inline]
pub fn is_entity_name(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::Identifier | SyntaxKind::QualifiedName
    )
}

// Go: ast/utilities.go:328 IsPropertyName
pub fn is_property_name(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::Identifier
            | SyntaxKind::PrivateIdentifier
            | SyntaxKind::StringLiteral
            | SyntaxKind::NumericLiteral
            | SyntaxKind::ComputedPropertyName
    )
}

// Return true if the given identifier is classified as an IdentifierName by inspecting the parent of the node
// Go: ast/utilities.go:341 IsIdentifierName
pub fn is_identifier_name(ast: &Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    match parent.kind(ast) {
        SyntaxKind::PropertyDeclaration
        | SyntaxKind::PropertySignature
        | SyntaxKind::MethodDeclaration
        | SyntaxKind::MethodSignature
        | SyntaxKind::GetAccessor
        | SyntaxKind::SetAccessor
        | SyntaxKind::EnumMember
        | SyntaxKind::PropertyAssignment
        | SyntaxKind::PropertyAccessExpression => parent.name(ast) == node,
        SyntaxKind::QualifiedName => parent.right(ast) == node,
        SyntaxKind::BindingElement => parent.property_name(ast) == node,
        SyntaxKind::ImportSpecifier => parent.property_name(ast) == node,
        SyntaxKind::ExportSpecifier => true,
        _ => false,
    }
}

// Go: ast/utilities.go:359 IsPushOrUnshiftIdentifier
pub fn is_push_or_unshift_identifier(ast: &Ast, node: Node) -> bool {
    let text = node.text(ast);
    text == "push" || text == "unshift"
}

// Go: ast/utilities.go:364 IsBooleanLiteral
pub fn is_boolean_literal(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::TrueKeyword || node.kind(ast) == SyntaxKind::FalseKeyword
}

// Go: ast/utilities.go:368 IsLiteralExpression
pub fn is_literal_expression(ast: &Ast, node: Node) -> bool {
    is_literal_kind(node.kind(ast))
}

// Go: ast/utilities.go:372 IsStringLiteralLike
pub fn is_string_literal_like(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
    )
}

// Go: ast/utilities.go:380 IsStringOrNumericLiteralLike
// PERF: binderview1. The kind is read once (see `is_access_expression`).
pub fn is_string_or_numeric_literal_like(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::NumericLiteral
    )
}

// Go: ast/utilities.go:384 IsSignedNumericLiteral
pub fn is_signed_numeric_literal(ast: &Ast, node: Node) -> bool {
    if node.kind(ast) == SyntaxKind::PrefixUnaryExpression {
        return (node.operator(ast) == SyntaxKind::PlusToken
            || node.operator(ast) == SyntaxKind::MinusToken)
            && is_numeric_literal(ast, node.operand(ast));
    }
    false
}

// Determines if a node is part of an OptionalChain
// Go: ast/utilities.go:393 IsOptionalChain
// PERF: U4 (CH7). The kind test comes first (both tests are pure, so the
// result is the same) and `OPTIONAL_CHAIN` is a parser bit
// (`Node::parser_flags`), so most nodes load neither their flags nor their
// binder data.
// PERF: noderef1 G2. The kind and the flags through one view (`NodeRef`).
pub fn is_optional_chain(ast: &Ast, node: Node) -> bool {
    let node = NodeRef::new(ast, node);
    matches!(
        node.kind(ast),
        SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression
            | SyntaxKind::CallExpression
            | SyntaxKind::NonNullExpression
    ) && !node.parser_flags(ast, NodeFlags::OPTIONAL_CHAIN).is_empty()
}

// Go: ast/utilities.go:406 getQuestionDotToken
fn get_question_dot_token(ast: &Ast, node: Node) -> Node {
    node.question_dot_token(ast)
}

// Determines if node is the root expression of an OptionalChain
// Go: ast/utilities.go:411 IsOptionalChainRoot
pub fn is_optional_chain_root(ast: &Ast, node: Node) -> bool {
    is_optional_chain(ast, node)
        && !is_non_null_expression(ast, node)
        && get_question_dot_token(ast, node).is_some()
}

// Determines whether a node is the outermost `OptionalChain` in an ECMAScript `OptionalExpression`:
//
//  1. For `a?.b.c`, the outermost chain is `a?.b.c` (`c` is the end of the chain starting at `a?.`)
//  2. For `a?.b!`, the outermost chain is `a?.b` (`b` is the end of the chain starting at `a?.`)
//  3. For `(a?.b.c).d`, the outermost chain is `a?.b.c` (`c` is the end of the chain starting at `a?.` since parens end the chain)
//  4. For `a?.b.c?.d`, both `a?.b.c` and `a?.b.c?.d` are outermost (`c` is the end of the chain starting at `a?.`, and `d` is
//     the end of the chain starting at `c?.`)
//  5. For `a?.(b?.c).d`, both `b?.c` and `a?.(b?.c)d` are outermost (`c` is the end of the chain starting at `b`, and `d` is
//     the end of the chain starting at `a?.`)
// Go: ast/utilities.go:424 IsOutermostOptionalChain
pub fn is_outermost_optional_chain(ast: &Ast, node: Node) -> bool {
    let parent = node.parent(ast);
    !is_optional_chain(ast, parent) || // cases 1, 2, and 3
        is_optional_chain_root(ast, parent) || // case 4
        node != parent.expression(ast) // case 5
}

// Determines whether a node is the expression preceding an optional chain (i.e. `a` in `a?.b`).
// Go: ast/utilities.go:432 IsExpressionOfOptionalChainRoot
pub fn is_expression_of_optional_chain_root(ast: &Ast, node: Node) -> bool {
    is_optional_chain_root(ast, node.parent(ast)) && node.parent(ast).expression(ast) == node
}

// Go: ast/utilities.go:436 IsNullishCoalesce
pub fn is_nullish_coalesce(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::BinaryExpression
        && node.operator_token(ast).kind(ast) == SyntaxKind::QuestionQuestionToken
}

// Go: ast/utilities.go:440 IsAssertionExpression
pub fn is_assertion_expression(ast: &Ast, node: Node) -> bool {
    let kind = node.kind(ast);
    kind == SyntaxKind::TypeAssertionExpression || kind == SyntaxKind::AsExpression
}

// Go: ast/utilities.go:445 isLeftHandSideExpressionKind
fn is_left_hand_side_expression_kind(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression
            | SyntaxKind::NewExpression
            | SyntaxKind::CallExpression
            | SyntaxKind::TaggedTemplateExpression
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::ParenthesizedExpression
            | SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::ClassExpression
            | SyntaxKind::FunctionExpression
            | SyntaxKind::Identifier
            | SyntaxKind::PrivateIdentifier
            | SyntaxKind::RegularExpressionLiteral
            | SyntaxKind::NumericLiteral
            | SyntaxKind::BigIntLiteral
            | SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::TemplateExpression
            | SyntaxKind::FalseKeyword
            | SyntaxKind::NullKeyword
            | SyntaxKind::ThisKeyword
            | SyntaxKind::TrueKeyword
            | SyntaxKind::SuperKeyword
            | SyntaxKind::NonNullExpression
            | SyntaxKind::ExpressionWithTypeArguments
            | SyntaxKind::MetaProperty
            | SyntaxKind::ImportKeyword
            | SyntaxKind::MissingDeclaration
    )
}

// Determines whether a node is a LeftHandSideExpression based only on its kind.
// Go: ast/utilities.go:460 IsLeftHandSideExpression
// PERF: binderview1. The kind is read once. Only a PartiallyEmittedExpression
// is an outer expression of `OEK_PARTIALLY_EMITTED_EXPRESSIONS`, so any other
// node is its own `SkipPartiallyEmittedExpressions`.
pub fn is_left_hand_side_expression(ast: &Ast, node: Node) -> bool {
    let kind = node.kind(ast);
    if kind != SyntaxKind::PartiallyEmittedExpression {
        return is_left_hand_side_expression_kind(kind);
    }
    is_left_hand_side_expression_kind(skip_partially_emitted_expressions(ast, node).kind(ast))
}

// Go: ast/utilities.go:464 isUnaryExpressionKind
fn is_unary_expression_kind(kind: SyntaxKind) -> bool {
    match kind {
        SyntaxKind::PrefixUnaryExpression
        | SyntaxKind::PostfixUnaryExpression
        | SyntaxKind::DeleteExpression
        | SyntaxKind::TypeOfExpression
        | SyntaxKind::VoidExpression
        | SyntaxKind::AwaitExpression
        | SyntaxKind::TypeAssertionExpression => true,
        _ => is_left_hand_side_expression_kind(kind),
    }
}

// Determines whether a node is a UnaryExpression based only on its kind.
// Go: ast/utilities.go:479 IsUnaryExpression
pub fn is_unary_expression(ast: &Ast, node: Node) -> bool {
    is_unary_expression_kind(skip_partially_emitted_expressions(ast, node).kind(ast))
}

// Go: ast/utilities.go:483 isExpressionKind
fn is_expression_kind(kind: SyntaxKind) -> bool {
    match kind {
        SyntaxKind::ConditionalExpression
        | SyntaxKind::YieldExpression
        | SyntaxKind::ArrowFunction
        | SyntaxKind::BinaryExpression
        | SyntaxKind::SpreadElement
        | SyntaxKind::AsExpression
        | SyntaxKind::OmittedExpression
        | SyntaxKind::PartiallyEmittedExpression
        | SyntaxKind::SatisfiesExpression => true,
        _ => is_unary_expression_kind(kind),
    }
}

// Determines whether a node is an expression based only on its kind.
// Go: ast/utilities.go:500 IsExpression
pub fn is_expression(ast: &Ast, node: Node) -> bool {
    is_expression_kind(skip_partially_emitted_expressions(ast, node).kind(ast))
}

// Go: ast/utilities.go:512 IsIterationStatement
pub fn is_iteration_statement(ast: &Ast, node: Node, look_in_labeled_statements: bool) -> bool {
    match node.kind(ast) {
        SyntaxKind::ForStatement
        | SyntaxKind::ForInStatement
        | SyntaxKind::ForOfStatement
        | SyntaxKind::DoStatement
        | SyntaxKind::WhileStatement => true,
        SyntaxKind::LabeledStatement => {
            look_in_labeled_statements
                && is_iteration_statement(ast, node.statement(ast), look_in_labeled_statements)
        }
        _ => false,
    }
}

// Determines if a node is a property or element access expression
// Go: ast/utilities.go:528 IsAccessExpression
// PERF: binderview1. The kind is read once: a kind read is a store lookup
// that the compiler does not merge with a second one.
pub fn is_access_expression(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
    )
}

/// A fixed set of `SyntaxKind`s, one bit per kind, built at compile time.
// PERF: the hot kind tests below (`is_statement`, `is_function_like`,
// `is_private_identifier_class_element_declaration`) are one table load and
// one bit test, not a chain of compares. The answers are the same as the Go
// `switch` statements, whose kind lists are kept here in Go order.
#[derive(Clone, Copy)]
struct KindSet([u64; 8]);

// `KindSet::contains` masks the word index with `& 7`, so 8 words (512 bits)
// must cover every kind. The mask removes the bounds check.
const _: () = assert!(SyntaxKind::COUNT <= 512);

impl KindSet {
    const fn of(kinds: &[SyntaxKind]) -> Self {
        Self::EMPTY.with(kinds)
    }

    const EMPTY: Self = Self([0; 8]);

    /// This set plus `kinds`.
    const fn with(mut self, kinds: &[SyntaxKind]) -> Self {
        let mut i = 0;
        while i < kinds.len() {
            let k = kinds[i] as usize;
            self.0[k >> 6] |= 1 << (k & 63);
            i += 1;
        }
        self
    }

    #[inline]
    const fn contains(&self, kind: SyntaxKind) -> bool {
        let k = kind as usize;
        self.0[(k >> 6) & 7] & (1 << (k & 63)) != 0
    }
}

// The kinds of Go `isFunctionLikeDeclarationKind` (ast/utilities.go:483).
const FUNCTION_LIKE_DECLARATION_KIND_LIST: &[SyntaxKind] = &[
    SyntaxKind::FunctionDeclaration,
    SyntaxKind::MethodDeclaration,
    SyntaxKind::Constructor,
    SyntaxKind::GetAccessor,
    SyntaxKind::SetAccessor,
    SyntaxKind::FunctionExpression,
    SyntaxKind::ArrowFunction,
];

static FUNCTION_LIKE_DECLARATION_KINDS: KindSet = KindSet::of(FUNCTION_LIKE_DECLARATION_KIND_LIST);

// The kinds of Go `IsFunctionLikeKind` (ast/utilities.go:503): these kinds,
// then the function-like declaration kinds.
static FUNCTION_LIKE_KINDS: KindSet = KindSet::of(&[
    SyntaxKind::MethodSignature,
    SyntaxKind::CallSignature,
    SyntaxKind::JsDocSignature,
    SyntaxKind::ConstructSignature,
    SyntaxKind::IndexSignature,
    SyntaxKind::FunctionType,
    SyntaxKind::ConstructorType,
])
.with(FUNCTION_LIKE_DECLARATION_KIND_LIST);

// Go: ast/utilities.go:532 isFunctionLikeDeclarationKind
#[inline]
pub fn is_function_like_declaration_kind(kind: SyntaxKind) -> bool {
    FUNCTION_LIKE_DECLARATION_KINDS.contains(kind)
}

// Determines if a node is function-like (but is not a signature declaration)
// Go: ast/utilities.go:547 IsFunctionLikeDeclaration
pub fn is_function_like_declaration(ast: &Ast, node: Node) -> bool {
    // TODO(rbuckton): Move `node != nil` test to call sites
    node.is_some() && is_function_like_declaration_kind(node.kind(ast))
}

// Go: ast/utilities.go:552 IsFunctionLikeKind
#[inline]
pub fn is_function_like_kind(kind: SyntaxKind) -> bool {
    FUNCTION_LIKE_KINDS.contains(kind)
}

// Determines if a node is function- or signature-like.
// Go: ast/utilities.go:567 IsFunctionLike
#[inline]
pub fn is_function_like(ast: &Ast, node: Node) -> bool {
    // TODO(rbuckton): Move `node != nil` test to call sites
    node.is_some() && is_function_like_kind(node.kind(ast))
}

// Go: ast/utilities.go:572 IsFunctionLikeOrClassStaticBlockDeclaration
pub fn is_function_like_or_class_static_block_declaration(ast: &Ast, node: Node) -> bool {
    node.is_some() && (is_function_like(ast, node) || is_class_static_block_declaration(ast, node))
}

// Go: ast/utilities.go:576 IsFunctionOrSourceFile
pub fn is_function_or_source_file(ast: &Ast, node: Node) -> bool {
    is_function_like(ast, node) || is_source_file(ast, node)
}

// Go: ast/utilities.go:580 IsClassLike
pub fn is_class_like(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::ClassDeclaration || node.kind(ast) == SyntaxKind::ClassExpression
}

// Go: ast/utilities.go:584 IsClassOrInterfaceLike
pub fn is_class_or_interface_like(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::ClassDeclaration
        || node.kind(ast) == SyntaxKind::ClassExpression
        || node.kind(ast) == SyntaxKind::InterfaceDeclaration
}

// Go: ast/utilities.go:588 IsClassElement
pub fn is_class_element(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::Constructor
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::IndexSignature
            | SyntaxKind::ClassStaticBlockDeclaration
            | SyntaxKind::SemicolonClassElement
    )
}

// Go: ast/utilities.go:603 IsMethodOrAccessor
pub fn is_method_or_accessor(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::MethodDeclaration | SyntaxKind::GetAccessor | SyntaxKind::SetAccessor
    )
}

// The kinds of `IsPropertyDeclaration || IsMethodOrAccessor` in Go
// `IsPrivateIdentifierClassElementDeclaration` (ast/utilities.go:562).
static PRIVATE_IDENTIFIER_CLASS_ELEMENT_KINDS: KindSet = KindSet::of(&[
    SyntaxKind::PropertyDeclaration,
    SyntaxKind::MethodDeclaration,
    SyntaxKind::GetAccessor,
    SyntaxKind::SetAccessor,
]);

// Go: ast/utilities.go:611 IsPrivateIdentifierClassElementDeclaration
#[inline]
pub fn is_private_identifier_class_element_declaration(ast: &Ast, node: Node) -> bool {
    // PERF: one kind lookup for `IsPropertyDeclaration || IsMethodOrAccessor`.
    PRIVATE_IDENTIFIER_CLASS_ELEMENT_KINDS.contains(node.kind(ast))
        && is_private_identifier(ast, node.name(ast))
}

// Go: ast/utilities.go:615 IsObjectLiteralOrClassExpressionMethodOrAccessor
pub fn is_object_literal_or_class_expression_method_or_accessor(ast: &Ast, node: Node) -> bool {
    let kind = node.kind(ast);
    (kind == SyntaxKind::MethodDeclaration
        || kind == SyntaxKind::GetAccessor
        || kind == SyntaxKind::SetAccessor)
        && (node.parent(ast).kind(ast) == SyntaxKind::ObjectLiteralExpression
            || node.parent(ast).kind(ast) == SyntaxKind::ClassExpression)
}

// Go: ast/utilities.go:621 IsTypeElement
pub fn is_type_element(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ConstructSignature
            | SyntaxKind::CallSignature
            | SyntaxKind::PropertySignature
            | SyntaxKind::MethodSignature
            | SyntaxKind::IndexSignature
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::NotEmittedTypeElement
    )
}

// Go: ast/utilities.go:636 IsObjectLiteralElement
pub fn is_object_literal_element(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::PropertyAssignment
            | SyntaxKind::ShorthandPropertyAssignment
            | SyntaxKind::SpreadAssignment
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
    )
}

// Go: ast/utilities.go:649 IsObjectLiteralMethod
pub fn is_object_literal_method(ast: &Ast, node: Node) -> bool {
    node.is_some()
        && node.kind(ast) == SyntaxKind::MethodDeclaration
        && node.parent(ast).kind(ast) == SyntaxKind::ObjectLiteralExpression
}

// Go: ast/utilities.go:653 IsAutoAccessorPropertyDeclaration
pub fn is_auto_accessor_property_declaration(ast: &Ast, node: Node) -> bool {
    is_property_declaration(ast, node) && has_accessor_modifier(ast, node)
}

// Go: ast/utilities.go:657 IsParameterPropertyDeclaration
pub fn is_parameter_property_declaration(ast: &Ast, node: Node, parent: Node) -> bool {
    is_parameter_declaration(ast, node)
        && has_syntactic_modifier(ast, node, ModifierFlags::PARAMETER_PROPERTY_MODIFIER)
        && parent.kind(ast) == SyntaxKind::Constructor
}

// The kinds of Go `isDeclarationStatementKind` (ast/utilities.go:628).
const DECLARATION_STATEMENT_KIND_LIST: &[SyntaxKind] = &[
    SyntaxKind::FunctionDeclaration,
    SyntaxKind::MissingDeclaration,
    SyntaxKind::ClassDeclaration,
    SyntaxKind::InterfaceDeclaration,
    SyntaxKind::TypeAliasDeclaration,
    SyntaxKind::EnumDeclaration,
    SyntaxKind::ModuleDeclaration,
    SyntaxKind::ImportDeclaration,
    SyntaxKind::ImportEqualsDeclaration,
    SyntaxKind::ExportDeclaration,
    SyntaxKind::ExportAssignment,
    SyntaxKind::NamespaceExportDeclaration,
];

static DECLARATION_STATEMENT_KINDS: KindSet = KindSet::of(DECLARATION_STATEMENT_KIND_LIST);

// Go: ast/utilities.go:677 isDeclarationStatementKind
#[inline]
fn is_declaration_statement_kind(kind: SyntaxKind) -> bool {
    DECLARATION_STATEMENT_KINDS.contains(kind)
}

// Determines whether a node is a DeclarationStatement. Ideally this does not use Parent pointers, but it may use them
// to rule out a Block node that is part of `try` or `catch` or is the Block-like body of a function.
//
// NOTE: ECMA262 would just call this a Declaration
// Go: ast/utilities.go:702 IsDeclarationStatement
pub fn is_declaration_statement(ast: &Ast, node: Node) -> bool {
    is_declaration_statement_kind(node.kind(ast))
}

// The kinds of Go `isStatementKindButNotDeclarationKind` (ast/utilities.go:657).
const STATEMENT_BUT_NOT_DECLARATION_KIND_LIST: &[SyntaxKind] = &[
    SyntaxKind::BreakStatement,
    SyntaxKind::ContinueStatement,
    SyntaxKind::DebuggerStatement,
    SyntaxKind::DoStatement,
    SyntaxKind::ExpressionStatement,
    SyntaxKind::EmptyStatement,
    SyntaxKind::ForInStatement,
    SyntaxKind::ForOfStatement,
    SyntaxKind::ForStatement,
    SyntaxKind::IfStatement,
    SyntaxKind::LabeledStatement,
    SyntaxKind::ReturnStatement,
    SyntaxKind::SwitchStatement,
    SyntaxKind::ThrowStatement,
    SyntaxKind::TryStatement,
    SyntaxKind::VariableStatement,
    SyntaxKind::WhileStatement,
    SyntaxKind::WithStatement,
    SyntaxKind::NotEmittedStatement,
];

static STATEMENT_BUT_NOT_DECLARATION_KINDS: KindSet =
    KindSet::of(STATEMENT_BUT_NOT_DECLARATION_KIND_LIST);

// The two statement kind lists together, for `is_statement`.
static STATEMENT_KINDS: KindSet =
    KindSet::of(STATEMENT_BUT_NOT_DECLARATION_KIND_LIST).with(DECLARATION_STATEMENT_KIND_LIST);

// Go: ast/utilities.go:706 isStatementKindButNotDeclarationKind
#[inline]
fn is_statement_kind_but_not_declaration_kind(kind: SyntaxKind) -> bool {
    STATEMENT_BUT_NOT_DECLARATION_KINDS.contains(kind)
}

// Determines whether a node is a Statement that is not also a Declaration. Ideally this does not use Parent pointers,
// but it may use them to rule out a Block node that is part of `try` or `catch` or is the Block-like body of a function.
//
// NOTE: ECMA262 would just call this a Statement
// Go: ast/utilities.go:736 IsStatementButNotDeclaration
pub fn is_statement_but_not_declaration(ast: &Ast, node: Node) -> bool {
    is_statement_kind_but_not_declaration_kind(node.kind(ast))
}

// Determines whether a node is a Statement. Ideally this does not use Parent pointers, but it may use
// them to rule out a Block node that is part of `try` or `catch` or is the Block-like body of a function.
//
// NOTE: ECMA262 would call this either a StatementListItem or ModuleListItem
// Go: ast/utilities.go:744 IsStatement
#[inline]
pub fn is_statement(ast: &Ast, node: Node) -> bool {
    is_statement_ref(ast, NodeRef::new(ast, node))
}

/// `is_statement` on the view of the node.
// PERF: one lookup for `isStatementKindButNotDeclarationKind(kind) ||
// isDeclarationStatementKind(kind)`. Neither list holds `Block`. noderef1
// G2: the Block test reads the parent through the view (`NodeRef`).
#[inline]
pub fn is_statement_ref(ast: &Ast, node: NodeRef) -> bool {
    let kind = node.kind(ast);
    STATEMENT_KINDS.contains(kind) || kind == SyntaxKind::Block && is_block_statement_ref(ast, node)
}

// Determines whether a node is a BlockStatement. If parents are available, this ensures the Block is
// not part of a `try` statement, `catch` clause, or the Block-like body of a function
// Go: ast/utilities.go:751 isBlockStatement
// PERF: noderef1 G2. The node and its parent are read through one view
// (`NodeRef`): one registry lookup, where the Go reads made eight.
fn is_block_statement_ref(ast: &Ast, node: NodeRef) -> bool {
    if node.kind(ast) != SyntaxKind::Block {
        return false;
    }
    let parent = node.parent(ast);
    if parent.is_some()
        && matches!(
            parent.kind(ast),
            SyntaxKind::TryStatement | SyntaxKind::CatchClause
        )
    {
        return false;
    }
    // `!is_function_block(node)`: `node` is a Block.
    !(parent.is_some() && is_function_like_kind(parent.kind(ast)))
}

// Determines whether a node is the Block-like body of a function by walking the parent of the node
// Go: ast/utilities.go:762 IsFunctionBlock
// PERF: noderef1 G2. One view (`NodeRef`) for the node and its parent.
pub fn is_function_block(ast: &Ast, node: Node) -> bool {
    if node.is_nil() {
        return false;
    }
    let node = NodeRef::new(ast, node);
    node.kind(ast) == SyntaxKind::Block && {
        let parent = node.parent(ast);
        parent.is_some() && is_function_like_kind(parent.kind(ast))
    }
}

// Go: ast/utilities.go:766 IsBlockOrCatchScoped
// PERF: lsshells M3 repair. `BLOCK_SCOPED` has no binder bit, so the walk
// reads no binder data (`get_combined_parser_flags`).
pub fn is_block_or_catch_scoped(ast: &Ast, declaration: Node) -> bool {
    !get_combined_parser_flags(ast, declaration, NodeFlags::BLOCK_SCOPED).is_empty()
        || is_catch_clause_variable_declaration_or_binding_element(ast, declaration)
}

// Go: ast/utilities.go:770 IsCatchClauseVariableDeclarationOrBindingElement
pub fn is_catch_clause_variable_declaration_or_binding_element(
    ast: &Ast,
    declaration: Node,
) -> bool {
    let node = get_root_declaration(ast, declaration);
    node.kind(ast) == SyntaxKind::VariableDeclaration
        && node.parent(ast).kind(ast) == SyntaxKind::CatchClause
}

// Go: ast/utilities.go:775 IsTypeNodeKind
pub fn is_type_node_kind(kind: SyntaxKind) -> bool {
    match kind {
        SyntaxKind::AnyKeyword
        | SyntaxKind::UnknownKeyword
        | SyntaxKind::NumberKeyword
        | SyntaxKind::BigIntKeyword
        | SyntaxKind::ObjectKeyword
        | SyntaxKind::BooleanKeyword
        | SyntaxKind::StringKeyword
        | SyntaxKind::SymbolKeyword
        | SyntaxKind::VoidKeyword
        | SyntaxKind::UndefinedKeyword
        | SyntaxKind::NeverKeyword
        | SyntaxKind::IntrinsicKeyword
        | SyntaxKind::ExpressionWithTypeArguments
        | SyntaxKind::JsDocAllType
        | SyntaxKind::JsDocNullableType
        | SyntaxKind::JsDocNonNullableType
        | SyntaxKind::JsDocOptionalType
        | SyntaxKind::JsDocVariadicType => return true,
        _ => {}
    }
    (kind as u16) >= (SyntaxKind::FIRST_TYPE_NODE as u16)
        && (kind as u16) <= (SyntaxKind::LAST_TYPE_NODE as u16)
}

// Go: ast/utilities.go:800 IsTypeNode
pub fn is_type_node(ast: &Ast, node: Node) -> bool {
    is_type_node_kind(node.kind(ast))
}

// Go: ast/utilities.go:804 IsJSDocKind
pub fn is_js_doc_kind(kind: SyntaxKind) -> bool {
    (SyntaxKind::FIRST_JS_DOC_NODE as u16) <= (kind as u16)
        && (kind as u16) <= (SyntaxKind::LAST_JS_DOC_NODE as u16)
}

// Go: ast/utilities.go:816 IsPrologueDirective
pub fn is_prologue_directive(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::ExpressionStatement
        && node.expression(ast).kind(ast) == SyntaxKind::StringLiteral
}

// PORT: `crate::flags` defines the single-bit `OEK*` consts. The composite
// consts from the same Go const block are defined here.
impl OuterExpressionKinds {
    pub const OEK_ASSERTIONS: Self =
        Self(Self::OEK_TYPE_ASSERTIONS.0 | Self::OEK_NON_NULL_ASSERTIONS.0 | Self::OEK_SATISFIES.0);
    pub const OEK_ALL: Self = Self(
        Self::OEK_PARENTHESES.0
            | Self::OEK_ASSERTIONS.0
            | Self::OEK_PARTIALLY_EMITTED_EXPRESSIONS.0
            | Self::OEK_EXPRESSIONS_WITH_TYPE_ARGUMENTS.0,
    );
    pub const OEK_ALL_EXCEPT_ASSERTIONS_OR_EXPRESSIONS_WITH_TYPE_ARGUMENTS: Self = Self(
        Self::OEK_ALL.0 & !Self::OEK_ASSERTIONS.0 & !Self::OEK_EXPRESSIONS_WITH_TYPE_ARGUMENTS.0,
    );
    pub const OEK_EXPRESSION_TYPE_PASSTHROUGH: Self =
        Self(Self::OEK_PARENTHESES.0 | Self::OEK_ASSIGNMENTS.0 | Self::OEK_COMMA.0);
}

// Determines whether node is an "outer expression" of the provided kinds
// Go: ast/utilities.go:840 IsOuterExpression
pub fn is_outer_expression(ast: &Ast, node: Node, kinds: OuterExpressionKinds) -> bool {
    match node.kind(ast) {
        SyntaxKind::ParenthesizedExpression => {
            return kinds.intersects(OuterExpressionKinds::OEK_PARENTHESES);
        }
        SyntaxKind::TypeAssertionExpression | SyntaxKind::AsExpression => {
            return kinds.intersects(OuterExpressionKinds::OEK_TYPE_ASSERTIONS);
        }
        SyntaxKind::SatisfiesExpression => {
            return kinds.intersects(
                OuterExpressionKinds::OEK_EXPRESSIONS_WITH_TYPE_ARGUMENTS
                    | OuterExpressionKinds::OEK_SATISFIES,
            );
        }
        SyntaxKind::ExpressionWithTypeArguments => {
            return kinds.intersects(OuterExpressionKinds::OEK_EXPRESSIONS_WITH_TYPE_ARGUMENTS);
        }
        SyntaxKind::NonNullExpression => {
            return kinds.intersects(OuterExpressionKinds::OEK_NON_NULL_ASSERTIONS);
        }
        SyntaxKind::PartiallyEmittedExpression => {
            return kinds.intersects(OuterExpressionKinds::OEK_PARTIALLY_EMITTED_EXPRESSIONS);
        }
        // PERF: binderview1. With neither the assignment nor the comma bit in
        // `kinds` the answer is false for every operator, so the operator
        // token is not read (`skip_partially_emitted_expressions`).
        SyntaxKind::BinaryExpression
            if kinds.intersects(
                OuterExpressionKinds::OEK_ASSIGNMENTS | OuterExpressionKinds::OEK_COMMA,
            ) =>
        {
            match node.operator_token(ast).kind(ast) {
                SyntaxKind::EqualsToken => {
                    return kinds.intersects(OuterExpressionKinds::OEK_ASSIGNMENTS);
                }
                SyntaxKind::CommaToken => {
                    return kinds.intersects(OuterExpressionKinds::OEK_COMMA);
                }
                _ => {}
            }
        }
        _ => {}
    }
    false
}

// Descends into an expression, skipping past "outer expressions" of the provided kinds
// Go: ast/utilities.go:866 SkipOuterExpressions
pub fn skip_outer_expressions(ast: &Ast, node: Node, kinds: OuterExpressionKinds) -> Node {
    let mut node = node;
    while is_outer_expression(ast, node, kinds) {
        if is_binary_expression(ast, node) {
            node = node.right(ast);
        } else {
            node = node.expression(ast);
        }
    }
    node
}

// Skips past the parentheses of an expression
// Go: ast/utilities.go:878 SkipParentheses
pub fn skip_parentheses(ast: &Ast, node: Node) -> Node {
    skip_outer_expressions(ast, node, OuterExpressionKinds::OEK_PARENTHESES)
}

// Go: ast/utilities.go:882 SkipTypeParentheses
pub fn skip_type_parentheses(ast: &Ast, node: Node) -> Node {
    let mut node = node;
    while is_parenthesized_type_node(ast, node) {
        node = node.type_(ast);
    }
    node
}

// Go: ast/utilities.go:889 SkipPartiallyEmittedExpressions
pub fn skip_partially_emitted_expressions(ast: &Ast, node: Node) -> Node {
    skip_outer_expressions(
        ast,
        node,
        OuterExpressionKinds::OEK_PARTIALLY_EMITTED_EXPRESSIONS,
    )
}

// Walks up the parents of a parenthesized expression to find the containing node
// Go: ast/utilities.go:894 WalkUpParenthesizedExpressions
pub fn walk_up_parenthesized_expressions(ast: &Ast, node: Node) -> Node {
    let mut node = node;
    while node.is_some() && node.kind(ast) == SyntaxKind::ParenthesizedExpression {
        node = node.parent(ast);
    }
    node
}

// Walks up the parents of a parenthesized type to find the containing node
// Go: ast/utilities.go:902 WalkUpParenthesizedTypes
pub fn walk_up_parenthesized_types(ast: &Ast, node: Node) -> Node {
    let mut node = node;
    while node.is_some() && node.kind(ast) == SyntaxKind::ParenthesizedType {
        node = node.parent(ast);
    }
    node
}

// Walks up the parents of a node to find the containing SourceFile
// Go: ast/utilities.go:910 GetSourceFileOfNode
// PORT: a frozen store node whose parent walk ends at its store root gets
// that root in O(1) (`ast::store::frozen_source_file_of_node`). Other nodes
// (synthetic nodes, nodes before the freeze) walk the parents like Go.
pub fn get_source_file_of_node(ast: &Ast, node: Node) -> Node {
    if let Some(root) = frozen_source_file_of_node(ast, node) {
        debug_assert_eq!(root, walk_to_source_file(ast, node));
        return root;
    }
    walk_to_source_file(ast, node)
}

/// The Go `GetSourceFileOfNode` parent walk.
// PERF: noderef1 G2. Through views (`NodeRef`): no registry lookup for a
// parent in the same store.
fn walk_to_source_file(ast: &Ast, node: Node) -> Node {
    let mut node = NodeRef::new(ast, node);
    while node.is_some() {
        if node.kind(ast) == SyntaxKind::SourceFile {
            return node.node();
        }
        node = node.parent(ast);
    }
    Node::NIL
}

#[cfg(test)]
mod symbol_id_tests {
    use super::*;

    /// Two checker arenas made from one binder arena share the ids of the
    /// binder symbols. Their own symbols (`is_own_index`) get ids of their
    /// own, also at one index in both arenas.
    #[test]
    fn checker_symbols_have_ids_of_their_own() {
        let mut binder = SymbolArena::new();
        let shared = binder.new_symbol(SymbolFlags::NONE, "shared");
        let mut earlier = SymbolArena::new_with_key_of(&binder);
        assert_eq!(earlier.new_symbol(SymbolFlags::NONE, "shared"), shared);
        let mut first = earlier.for_checker();
        // A symbol that the copy `first` does not have.
        let later = binder.new_symbol(SymbolFlags::NONE, "later");
        let mut second = binder.for_checker();
        let own_first = first.new_symbol(SymbolFlags::NONE, "own");
        let own_second = second.new_symbol(SymbolFlags::NONE, "own");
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
        // An id stays when the thread switches between arenas.
        assert_eq!(get_symbol_id(&first, own_first), id_own_first);
        assert_eq!(get_symbol_id(&second, own_second), id_own_second);
        assert_eq!(first.symbol_at_slot(second.id_slot(later)), None);

        // A dropped checker arena frees its ids on this thread.
        let IdOwner::Checker(key) = first.id_slot(own_first).owner else {
            panic!("a checker symbol has an id of its own");
        };
        drop(first);
        OWN_SYMBOL_IDS.with(|own| {
            let own = own.borrow();
            assert!(own.key != key && !own.others.contains_key(&key));
        });
    }

    /// A shadow (`SymbolArena::push_shadow`) is the same Go symbol as its
    /// origin: one id, given on first use through either, and kept after
    /// the arena of the origin drops.
    #[test]
    fn shadows_have_the_id_of_their_origin() {
        let mut binder = SymbolArena::new();
        let earlier = SymbolArena::new_with_key_of(&binder);
        let mut first = earlier.for_checker();
        // A symbol that the copy `first` does not have.
        let later = binder.new_symbol(SymbolFlags::NONE, "later");
        let mut second = binder.for_checker();
        let own = first.new_symbol(SymbolFlags::TRANSIENT, "own");

        let origin = first.id_slot(own);
        let shadow = second.push_shadow(first.sym(own).clone(), origin);
        assert_eq!(second.symbol_at_slot(origin), Some(shadow));
        assert_eq!(first.symbol_at_slot(second.id_slot(shadow)), Some(own));
        let id = get_symbol_id(&second, shadow);
        assert_eq!(get_symbol_id(&first, own), id);

        let bound = second.id_slot(later);
        assert!(
            matches!(bound.owner, IdOwner::Binder(_)),
            "a binder symbol has the shared slot"
        );
        assert_eq!(first.symbol_at_slot(bound), None);
        let shadow_later = first.push_shadow(second.sym(later).clone(), bound);
        assert_eq!(
            get_symbol_id(&first, shadow_later),
            get_symbol_id(&binder, later)
        );

        drop(first);
        assert_eq!(get_symbol_id(&second, shadow), id);
    }

    /// linkids1: a block id lives in the 4-byte cell of a binder symbol
    /// and of a checker symbol. A second generator takes the next block of
    /// the program's block counter, not the block of an id that a cell
    /// already holds.
    #[test]
    fn block_ids_come_with_the_block_counter() {
        std::thread::spawn(|| {
            let mut binder = SymbolArena::new();
            let [a, b] = ["a", "b"].map(|name| binder.new_symbol(SymbolFlags::NONE, name));
            let mut checker = binder.for_checker();
            let own = checker.new_symbol(SymbolFlags::NONE, "own");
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
            let mut binder = SymbolArena::new();
            let symbols: Vec<_> = (0..300)
                .map(|n| binder.new_symbol(SymbolFlags::NONE, &format!("s{n}")))
                .collect();
            let global = binder.new_symbol(SymbolFlags::NONE, "global");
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
    /// has ids of its own, from a counter of its own. An id stays when the
    /// thread switches between them, and a dropped program's ids go.
    #[test]
    fn binder_arenas_of_two_programs_have_ids_of_their_own() {
        let mut first = SymbolArena::new();
        let mut second = SymbolArena::new();
        let in_first = first.new_symbol(SymbolFlags::NONE, "a");
        let in_second = second.new_symbol(SymbolFlags::NONE, "b");
        assert_eq!(in_first, in_second, "the test needs one index");
        assert_ne!(first.id_slot(in_first), second.id_slot(in_second));
        let id_first = get_symbol_id(&first, in_first);
        let later = first.new_symbol(SymbolFlags::NONE, "later");
        assert_eq!(get_symbol_id(&first, later), id_first + 1);
        let id_second = get_symbol_id(&second, in_second);
        assert_eq!(id_first, id_second, "each program counts from the start");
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

        forget_binder_symbol_ids(first.binder_key());
        assert!(get_symbol_id(&first, in_first) > id_first + 1, "a new id");
        assert_eq!(get_symbol_id(&second, in_second), id_second);
    }
}

#[cfg(test)]
mod node_id_tests {
    use super::*;

    /// A node id goes into a symbol name (`pattern@<id>`), so each program
    /// counts from the start, whatever else ran on the thread.
    #[test]
    fn each_ast_counts_its_node_ids() {
        std::thread::spawn(|| {
            let (first, second) = (Ast::new(), Ast::new());
            let id_of = |ast: &Ast| {
                let node = NodeFactory::new(ast).new_identifier("n");
                let id = get_node_id(ast, node);
                assert_eq!(get_node_id(ast, node), id, "an id stays");
                id
            };
            assert_eq!([id_of(&first), id_of(&first)], [1, 2]);
            assert_eq!(id_of(&second), 1);
            free_synthetic_nodes();
        })
        .join()
        .unwrap();
    }
}

#[cfg(test)]
mod binary_view_tests {
    use super::*;

    /// binderview1: a `BinaryView` holds what the field accessors read:
    /// before the publish (the accessor path), after it in an alias-free
    /// store (`FrozenIds::Direct`) and in a store with an alias slot (a
    /// synthetic right operand, `FrozenIds::Records`), and with no ids. Its
    /// build takes the store build lock (`crate::test_lock`).
    #[test]
    fn binary_view_reads_what_the_accessors_read() {
        let ast = &Ast::new();
        let plain = new_file_store("/binaryview/a.ts", "x = y;");
        let aliased = new_file_store("/binaryview/b.ts", "x + s;");
        let make = |file: usize, operator: SyntaxKind, right: Node| {
            let f = NodeFactory::for_file(ast, file);
            let left = f.new_identifier("x");
            let operator_token = f.new_token(operator);
            f.new_binary_expression(left, operator_token, right)
        };
        let a = make(
            plain,
            SyntaxKind::EqualsToken,
            NodeFactory::for_file(ast, plain).new_identifier("y"),
        );
        let b = make(
            aliased,
            SyntaxKind::PlusToken,
            NodeFactory::new(ast).new_identifier("s"),
        );
        let check = |when: &str| {
            for n in [a, b] {
                let operator_token = n.operator_token(ast);
                let read = BinaryView {
                    left: n.left(ast),
                    operator_token,
                    operator: operator_token.kind(ast),
                    right: n.right(ast),
                };
                assert_eq!(BinaryView::new(ast, n), read, "{when}");
                assert_eq!(BinaryView::with_ids(ast, n, None), read, "{when}");
            }
        };
        check("built");
        freeze_file_store(ast, plain);
        freeze_file_store(ast, aliased);
        crate::program::publish_parsed_files(ast, "/");
        assert!(frozen_store_ast_node(ast, a).is_some(), "a is published");
        assert!(matches!(
            frozen_store_ids(ast, plain),
            Some(FrozenIds::Direct { .. })
        ));
        assert!(matches!(
            frozen_store_ids(ast, aliased),
            Some(FrozenIds::Records { .. })
        ));
        check("published");
        assert_eq!(BinaryView::new(ast, a).operator, SyntaxKind::EqualsToken);
        assert_eq!(BinaryView::new(ast, b).operator, SyntaxKind::PlusToken);
    }
}
