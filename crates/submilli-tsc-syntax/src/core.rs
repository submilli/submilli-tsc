//! Shared handles and stores for the Go port. Read `docs/architecture.md` first.
//!
//! Every Go pointer to a shared object becomes a `Copy` handle. Handle value
//! zero is Go `nil`, so Go `x == nil` ports to `x.is_nil()`.

use indexmap::IndexMap;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// `IndexMap` with the Fx hasher. Keys are small ids or short names, so Fx
/// is faster than SipHash. Iteration order is still insertion order.
pub type FxIndexMap<K, V> = IndexMap<K, V, FxBuildHasher>;
/// `IndexSet` with the Fx hasher.
pub type FxIndexSet<K> = indexmap::IndexSet<K, FxBuildHasher>;

use crate::ast::{Ast, BinderSymbolIds, OwnSymbolIds};
use crate::flags::{CheckFlags, FlowFlags, NodeFlags, SymbolFlags};

macro_rules! handle {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Debug)]
        pub struct $name(pub u32);

        impl $name {
            /// Go `nil`.
            pub const NIL: Self = Self(0);

            #[must_use]
            pub const fn is_nil(self) -> bool {
                self.0 == 0
            }

            #[must_use]
            pub const fn is_some(self) -> bool {
                self.0 != 0
            }

            /// Arena index. Arenas keep a dummy entry at index 0.
            #[must_use]
            pub const fn index(self) -> usize {
                self.0 as usize
            }

            /// Returns `None` for nil.
            #[must_use]
            pub const fn get(self) -> Option<Self> {
                if self.0 == 0 { None } else { Some(self) }
            }
        }
    };
}

handle!(
    /// Go `*Type`. Index into `Checker::types`.
    TypeId
);
handle!(
    /// Go `*ast.Symbol`. Index into `SymbolArena::symbols`.
    SymbolId
);
handle!(
    /// Go `*Signature`. Index into `Checker::signatures`.
    SignatureId
);
handle!(
    /// Go `*IndexInfo`. Index into `Checker::index_infos`.
    IndexInfoId
);
handle!(
    /// Go `*TypePredicate`. Index into `Checker::type_predicates`.
    TypePredicateId
);
handle!(
    /// Go `*TypeMapper`. Index into `Checker::mappers`.
    MapperId
);
handle!(
    /// Go `*InferenceContext`. Index into `Checker::inference_contexts`.
    InferenceContextId
);
handle!(
    /// Go `ast.SymbolTable` (a Go map, so it has reference semantics).
    /// Index into `SymbolArena::tables`. Nil is a nil map: reads see it as empty.
    SymbolTable
);

/// Go `*ast.FlowNode`. High 32 bits: file index. Low 32 bits: index + 1 into
/// that file's `LoadedFile::flow_nodes`. Zero is nil. Read with `flow.get_flow()`
/// (defined in `crate::ast`), or `Checker::flow_ref`, which also reads the
/// checker's own flow nodes (`checker::SYNTHETIC_FLOW_FILE`).
#[derive(Clone, Copy, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Debug)]
pub struct FlowNodeId(pub u64);

impl FlowNodeId {
    pub const NIL: Self = Self(0);

    #[must_use]
    pub const fn is_nil(self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub const fn is_some(self) -> bool {
        self.0 != 0
    }

    #[must_use]
    pub const fn new(file: usize, index: usize) -> Self {
        Self(((file as u64) << 32) | (index as u64 + 1))
    }

    #[must_use]
    pub const fn file_index(self) -> usize {
        (self.0 >> 32) as usize
    }

    #[must_use]
    pub const fn local_index(self) -> usize {
        ((self.0 & 0xffff_ffff) - 1) as usize
    }
}

/// SUBMILLI INTERVENTION (O-187): how many of the writes a `switch`'s
/// tests made so far (the entries of its holder) a reset node covers:
/// the first `n`, or all of them (row `case-test-assignment`). A reset
/// node (`FlowFlags::SUBMILLI_CASE_WRITES` with `ASSIGNMENT`) keeps it as
/// its second antecedent, an id no flow reaches, which only
/// [`CaseWritesCovered::of_reset`] reads; Go: ast/flow.go:FlowNode
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaseWritesCovered {
    First(u64),
    All,
}

impl CaseWritesCovered {
    /// The antecedents of a reset node of `holder` covering these writes.
    #[must_use]
    pub fn reset_antecedents(self, holder: FlowNodeId) -> Vec<FlowNodeId> {
        let count = match self {
            Self::First(count) => count.min(u64::MAX - 1),
            Self::All => u64::MAX,
        };
        vec![holder, FlowNodeId(count)]
    }

    /// The holder and the writes covered of a reset node (an `ASSIGNMENT`
    /// with `SUBMILLI_CASE_WRITES`, whose two antecedents are the holder
    /// and the count); `None` for any other node, a holder among them.
    #[must_use]
    pub fn of_reset(node: &FlowNode) -> Option<(FlowNodeId, Self)> {
        if !node
            .flags
            .contains(FlowFlags::ASSIGNMENT | FlowFlags::SUBMILLI_CASE_WRITES)
        {
            return None;
        }
        let [holder, count] = node.antecedents.as_slice() else {
            return None;
        };
        let covered = if count.0 == u64::MAX {
            Self::All
        } else {
            Self::First(count.0)
        };
        Some((*holder, covered))
    }
}

/// Go `*ast.Node` (and every alias: `*ast.Expression`, `*ast.TypeNode`,
/// `*ast.SourceFile`, ...). High 32 bits: file id in its `Ast`
/// (`ast/store.rs`). For a ported-parser file this is also its store id.
/// Low 32 bits: `crate::astdata::NodeId::index() + 1`. Zero is nil.
/// Node methods (kind, parent, fields, binder data) live in `crate::ast`.
#[derive(Clone, Copy, Default, Eq, Hash, Ord, PartialEq, PartialOrd, Debug)]
pub struct Node(pub u64);

impl Node {
    pub const NIL: Self = Self(0);

    #[must_use]
    pub const fn is_nil(self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub const fn is_some(self) -> bool {
        self.0 != 0
    }

    #[must_use]
    pub const fn get(self) -> Option<Self> {
        if self.0 == 0 { None } else { Some(self) }
    }

    #[inline]
    #[must_use]
    pub fn new(ast: &Ast, file: usize, node: crate::astdata::NodeId) -> Self {
        // After freeze, a store file resolves every child id with no store
        // borrow: an alias-free store gives the slot 0 value for id 0 and
        // the raw handle `(file << 32) | (id + 1)` for any other id, with no
        // table load; a store with alias slots reads the record of the id.
        // The synthetic file has no store, so it takes the slow path.
        if let Some(n) = crate::ast::frozen_resolve_store_id(ast, file, node) {
            return n;
        }
        Self::new_slow(ast, file, node)
    }

    #[inline(never)]
    fn new_slow(ast: &Ast, file: usize, node: crate::astdata::NodeId) -> Self {
        // Child ids inside factory-made nodes live in the synthetic id space.
        if file == crate::ast::SYNTHETIC_NODE_FILE {
            return crate::ast::resolve_synthetic_id(ast, node);
        }
        Self::new_store_slow(ast, file, node)
    }

    /// `new_slow` for a file that is not the synthetic file.
    // PERF: synthread1. Out of line, so the synthetic read in `new_slow`
    // has a small frame (2 saved registers in the port and in tsgo, 5 on R237)
    // and reads the slot with no call: the emit transforms resolve a child
    // id of factory data there for most child reads (uprobes on R237, VS
    // Code `--singleThreaded`: 16M more `new_slow` calls with emit than
    // with `--noEmit`).
    #[inline(never)]
    fn new_store_slow(ast: &Ast, file: usize, node: crate::astdata::NodeId) -> Self {
        // Child ids inside nodes of a ported-parser file are store slots.
        if let Some(n) = crate::ast::try_resolve_store_id(ast, file, node) {
            return n;
        }
        Self(((file as u64) << 32) | (node.index() as u64 + 1))
    }

    /// File id in its `Ast` (`crate::ast::loaded_file`).
    #[must_use]
    pub const fn file_index(self) -> usize {
        (self.0 >> 32) as usize
    }

    #[must_use]
    pub fn node_id(self) -> crate::astdata::NodeId {
        crate::astdata::NodeId::new(((self.0 & 0xffff_ffff) - 1) as u32)
    }
}

/// `Name` and the interner (`Ast::names`).
mod names;
pub use names::{Name, Names, TableKey};

/// `Symbol::declarations` (Go `[]*ast.Node`). An empty list allocates
/// nothing and a single declaration is stored inline. Longer lists share one
/// `Vec` between clones; the first write copies it, so each symbol still owns
/// its own list, like a Go slice that is copied before an append.
// PERF (memper1): a list is behind a thin pointer, so a `Declarations` is 16
// bytes and a `Symbol` 56.
#[derive(Clone, Default)]
pub struct Declarations(DeclarationList);

#[derive(Clone, Default)]
enum DeclarationList {
    #[default]
    Empty,
    One(Node),
    Many(Rc<Vec<Node>>),
}

impl Declarations {
    /// Go `[]*ast.Node{node}` (`newSingleDeclaration`): a list of one node.
    #[inline]
    #[must_use]
    pub fn one(node: Node) -> Self {
        Self(DeclarationList::One(node))
    }

    /// Go `append(declarations, node)`.
    pub fn push(&mut self, node: Node) {
        match &mut self.0 {
            DeclarationList::Empty => self.0 = DeclarationList::One(node),
            DeclarationList::One(first) => {
                self.0 = DeclarationList::Many(Rc::new(vec![*first, node]));
            }
            DeclarationList::Many(list) => Rc::make_mut(list).push(node),
        }
    }
}

impl std::ops::Deref for Declarations {
    type Target = [Node];
    #[inline]
    fn deref(&self) -> &[Node] {
        match &self.0 {
            DeclarationList::Empty => &[],
            DeclarationList::One(node) => std::slice::from_ref(node),
            DeclarationList::Many(list) => list,
        }
    }
}

impl std::ops::DerefMut for Declarations {
    fn deref_mut(&mut self) -> &mut [Node] {
        // The first write to a shared list copies it, so the symbol owns it.
        match &mut self.0 {
            DeclarationList::Empty => &mut [],
            DeclarationList::One(node) => std::slice::from_mut(node),
            DeclarationList::Many(list) => Rc::make_mut(list).as_mut_slice(),
        }
    }
}

impl std::fmt::Debug for Declarations {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&**self, f)
    }
}

impl From<Vec<Node>> for Declarations {
    fn from(v: Vec<Node>) -> Self {
        Declarations(match v.as_slice() {
            [] => DeclarationList::Empty,
            [node] => DeclarationList::One(*node),
            _ => DeclarationList::Many(Rc::new(v)),
        })
    }
}

impl From<Declarations> for Vec<Node> {
    fn from(d: Declarations) -> Self {
        match d.0 {
            DeclarationList::Empty => Vec::new(),
            DeclarationList::One(node) => vec![node],
            DeclarationList::Many(list) => Rc::unwrap_or_clone(list),
        }
    }
}

/// By-value iterator over `Declarations`. It reads a shared or static list
/// in place.
pub struct DeclarationsIntoIter {
    list: Declarations,
    next: usize,
}

impl Iterator for DeclarationsIntoIter {
    type Item = Node;
    #[inline]
    fn next(&mut self) -> Option<Node> {
        let node = self.list.get(self.next).copied()?;
        self.next += 1;
        Some(node)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        let left = self.list.len() - self.next;
        (left, Some(left))
    }
}

impl ExactSizeIterator for DeclarationsIntoIter {}

impl IntoIterator for Declarations {
    type Item = Node;
    type IntoIter = DeclarationsIntoIter;
    fn into_iter(self) -> Self::IntoIter {
        DeclarationsIntoIter {
            list: self,
            next: 0,
        }
    }
}

impl<'a> IntoIterator for &'a Declarations {
    type Item = &'a Node;
    type IntoIter = std::slice::Iter<'a, Node>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// Go `*ast.Symbol`. Field names follow Go.
#[derive(Clone, Debug, Default)]
pub struct Symbol {
    pub flags: SymbolFlags,
    pub check_flags: CheckFlags,
    pub name: Name,
    pub declarations: Declarations,
    pub value_declaration: Node,
    pub members: SymbolTable,
    pub exports: SymbolTable,
    pub parent: SymbolId,
    pub export_symbol: SymbolId,
}

// PERF (memper1): a checker makes millions of symbols, in chunks of
// `COW_CHUNK_LEN` (14 KiB at 56 bytes, a jemalloc size class).
#[cfg(target_pointer_width = "64")]
const _: () = assert!(std::mem::size_of::<Symbol>() == 56);

/// A growable array split into fixed-size chunks. Index `i` is value
/// `i % COW_CHUNK_LEN` of chunk `i / COW_CHUNK_LEN`. The values after the last
/// chunk are the tail, one `Vec` of at most one chunk. A chunk is owned by
/// this array, shared (a chunk of the binder array that a checker copy borrows
/// for `'a`, `for_checker`) or a gap of an interleaved array, which holds
/// nothing. The first write to a shared chunk copies it. A read at or above the
/// length panics (index out of bounds), as a `Vec` read does.
///
/// Interleaved arrays (`new_interleaved`): the binder arena of a program puts
/// its values in the even chunks only, and a checker copy of it
/// (`for_checker`) puts its own values in the odd chunks only. A sealed chunk
/// is followed by a gap, so the tail keeps its parity. So a checker's own
/// index is told from a binder index by one bit (`is_own_index`). In a
/// checker copy, the binder chunk that held the copy's last values is an
/// owned chunk padded with default values: its indexes after those values
/// read as default.
// PERF: an owned or shared chunk is a fixed array behind a thin pointer at
// the same place in the chunk entry, so `get` of one is one bounds test (the
// chunk list), one kind test and one load, with no branch between the two
// kinds and no pointer hop. A read of the tail is one bounds test more (its
// `Vec`), and that test also stops a read at or above the length. A read of a
// gap goes out of line.
// PERF (apisym1c): the parity is in the index, so `get` does not select a
// part (a second array cost 0.8 to 2.5 percent instructions in a check).
#[derive(Debug)]
pub struct CowChunks<'a, T: 'static> {
    chunks: Vec<Chunk<'a, T>>,
    /// The values from index `chunks.len() * COW_CHUNK_LEN` on.
    tail: Vec<T>,
    len: usize,
    /// Each sealed chunk is followed by a gap (`new_interleaved`).
    interleaved: bool,
}

const COW_CHUNK_SHIFT: usize = 8;
const COW_CHUNK_LEN: usize = 1 << COW_CHUNK_SHIFT;
const COW_CHUNK_MASK: usize = COW_CHUNK_LEN - 1;

type ChunkValues<T> = [T; COW_CHUNK_LEN];

#[derive(Debug)]
enum Chunk<'a, T: 'static> {
    /// Read in place (`get` tests for this kind once). Always full.
    Fixed(Fixed<'a, T>),
    /// An odd chunk of an interleaved array, or an even chunk of a checker
    /// copy past the binder values. It holds nothing.
    Gap,
}

// PERF: the two kinds keep the pointer at the same place, so `get` reads
// both with one load and no branch.
#[derive(Debug)]
enum Fixed<'a, T: 'static> {
    Owned(Box<ChunkValues<T>>),
    /// A full chunk of the binder array (`CowChunks::for_checker`).
    Shared(&'a ChunkValues<T>),
}

/// An owned chunk of `values`, which must be exactly `COW_CHUNK_LEN`. No
/// copy when their capacity is one chunk.
fn full_chunk<'a, T>(values: Vec<T>) -> Chunk<'a, T> {
    let values: Box<ChunkValues<T>> = values
        .into_boxed_slice()
        .try_into()
        .unwrap_or_else(|_| panic!("a fixed chunk holds {COW_CHUNK_LEN} values"));
    Chunk::Fixed(Fixed::Owned(values))
}

impl<T> Fixed<'_, T> {
    #[inline(always)]
    fn values(&self) -> &ChunkValues<T> {
        match self {
            Fixed::Owned(values) => values,
            Fixed::Shared(values) => values,
        }
    }
}

impl<T> Chunk<'_, T> {
    /// This chunk for a checker copy: shared with this array, whatever its
    /// kind here. A gap stays a gap.
    fn shared(&self) -> Chunk<'_, T> {
        match self {
            Chunk::Fixed(fixed) => Chunk::Fixed(Fixed::Shared(fixed.values())),
            Chunk::Gap => Chunk::Gap,
        }
    }
}

impl<T: Clone> Chunk<'_, T> {
    /// Value `k` for a write. Copies a shared chunk first.
    #[inline]
    fn value_mut(&mut self, k: usize) -> &mut T {
        if !matches!(self, Chunk::Fixed(Fixed::Owned(_))) {
            return self.take_back_value(k);
        }
        match self {
            Chunk::Fixed(Fixed::Owned(values)) => &mut values[k],
            _ => unreachable!("chunk was just tested"),
        }
    }

    /// `value_mut` of a chunk that is not owned: a shared chunk becomes
    /// owned.
    #[cold]
    #[inline(never)]
    fn take_back_value(&mut self, k: usize) -> &mut T {
        *self = match std::mem::replace(self, Chunk::Gap) {
            Chunk::Fixed(Fixed::Shared(values)) => full_chunk(values.to_vec()),
            Chunk::Fixed(Fixed::Owned(values)) => Chunk::Fixed(Fixed::Owned(values)),
            Chunk::Gap => panic!("write to a gap chunk"),
        };
        match self {
            Chunk::Fixed(Fixed::Owned(values)) => &mut values[k],
            _ => unreachable!("chunk was just taken back"),
        }
    }

    /// The values, moved out (or copied from a shared chunk).
    fn into_values(self) -> Vec<T> {
        match self {
            Chunk::Fixed(Fixed::Owned(values)) => Vec::from(values as Box<[T]>),
            Chunk::Fixed(Fixed::Shared(values)) => values.to_vec(),
            Chunk::Gap => Vec::new(),
        }
    }
}

impl<'a, T: Clone> CowChunks<'a, T> {
    #[must_use]
    pub fn new() -> Self {
        Self {
            chunks: Vec::new(),
            tail: Vec::new(),
            len: 0,
            interleaved: false,
        }
    }

    /// An empty interleaved array (see `CowChunks`): the values of a binder
    /// arena, in the even chunks.
    #[must_use]
    pub fn new_interleaved() -> Self {
        Self {
            interleaved: true,
            ..Self::new()
        }
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    /// The index that the next push gets: the length, or in an interleaved
    /// array whose tail is full, the start of the chunk after the gap that
    /// the push puts after the tail (`seal_full_tail`).
    #[must_use]
    pub fn next_index(&self) -> usize {
        if self.interleaved && self.tail.len() == COW_CHUNK_LEN {
            self.len + COW_CHUNK_LEN
        } else {
            self.len
        }
    }

    /// The number of indexes below `next_index` that the array's parity
    /// holds: in an interleaved binder array, the binder indexes (even
    /// chunks), as `ArenaOffsets` counts them; else `next_index`.
    #[must_use]
    pub fn dense_len(&self) -> usize {
        let next = self.next_index();
        if self.interleaved {
            next - ((next >> (COW_CHUNK_SHIFT + 1)) << COW_CHUNK_SHIFT)
        } else {
            next
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The index of the first tail value.
    #[inline(always)]
    fn tail_start(&self) -> usize {
        self.chunks.len() << COW_CHUNK_SHIFT
    }

    // PERF: the value is written into the tail inline when it has room, and
    // the out-of-line `make_room` takes no value. So an inlined caller builds
    // the value in its slot and does not copy it from the stack.
    #[inline(always)]
    pub fn push(&mut self, value: T) {
        if self.tail.len() == self.tail.capacity() {
            self.make_room();
        }
        self.tail.push(value);
        self.len += 1;
    }

    /// `push` when the tail has no room: makes a full tail a chunk, and
    /// grows the tail (as `Vec::push` does while the array has no chunk, else
    /// to one chunk).
    #[cold]
    #[inline(never)]
    fn make_room(&mut self) {
        self.seal_full_tail();
        let room = if self.chunks.is_empty() {
            (self.tail.capacity() * 2).clamp(4, COW_CHUNK_LEN)
        } else {
            COW_CHUNK_LEN
        };
        self.tail.reserve_exact(room - self.tail.len());
    }

    /// Makes a full tail an owned chunk. In an interleaved array a gap
    /// follows it, and the length moves to the chunk after that.
    fn seal_full_tail(&mut self) {
        if self.tail.len() == COW_CHUNK_LEN {
            let values = std::mem::take(&mut self.tail);
            self.chunks.push(full_chunk(values));
            if self.interleaved {
                self.chunks.push(Chunk::Gap);
                self.len = self.tail_start();
            }
        }
    }

    /// Makes room for `additional` more values, so the pushes that follow
    /// do not grow step by step: in the tail up to one chunk while the array
    /// has no chunk, and in the chunk list when the values need more than
    /// one chunk. Capacity only.
    // PERF: bind D. A file arena started with a one-value first chunk,
    // which `push` grew by doubling for every bound file. The tail gets at
    // most one chunk of room: the chunks after it free one by one in
    // `into_aligned`, so a large file arena does not hold its whole buffer
    // while its values move.
    pub fn reserve(&mut self, additional: usize) {
        if self.chunks.is_empty() {
            let room = COW_CHUNK_LEN.saturating_sub(self.tail.len());
            self.tail.reserve_exact(additional.min(room));
        }
        if self.len + additional > COW_CHUNK_LEN {
            let chunks = (self.len + additional) >> COW_CHUNK_SHIFT;
            self.chunks
                .reserve(chunks.saturating_sub(self.chunks.len()));
        }
    }

    #[inline(always)]
    #[must_use]
    pub fn get(&self, i: usize) -> &T {
        match self.chunks.get(i >> COW_CHUNK_SHIFT) {
            Some(Chunk::Fixed(values)) => &values.values()[i & COW_CHUNK_MASK],
            Some(_) => self.get_other(i),
            None => &self.tail[i - self.tail_start()],
        }
    }

    /// `get` from a gap.
    #[cold]
    #[inline(never)]
    fn get_other(&self, i: usize) -> &T {
        panic!("read of index {i}, in a gap chunk")
    }

    /// Copies a shared chunk first.
    #[inline]
    pub fn get_mut(&mut self, i: usize) -> &mut T {
        let tail_start = self.tail_start();
        match self.chunks.get_mut(i >> COW_CHUNK_SHIFT) {
            Some(chunk) => chunk.value_mut(i & COW_CHUNK_MASK),
            None => &mut self.tail[i - tail_start],
        }
    }

    /// Makes a full tail a chunk, so a checker copy (`for_checker`) shares it.
    pub fn seal(&mut self) {
        self.seal_full_tail();
    }

    /// Moves the values from index `skip` on into chunks for `append_aligned`
    /// at index `at` of another array, and runs `f` on each value first, in
    /// order. The chunks start where the chunks of that array start, so the
    /// append moves whole chunks and moves no value, except the values that
    /// fill a partial tail there (`head`).
    // PERF: the id remap (`f`) and the moves are here, so a join only appends
    // chunks (`SymbolArena::append_file_arena`).
    pub fn into_aligned(
        mut self,
        skip: usize,
        at: usize,
        mut f: impl FnMut(&mut T),
    ) -> AlignedChunks<'a, T> {
        debug_assert!(!self.interleaved, "a file arena is not interleaved");
        let len = self.len.saturating_sub(skip);
        let room = (COW_CHUNK_LEN - (at & COW_CHUNK_MASK)) & COW_CHUNK_MASK;
        let head_len = room.min(len);
        let mut head = Vec::with_capacity(head_len);
        let mut chunks = Vec::with_capacity((len - head_len) >> COW_CHUNK_SHIFT);
        let mut tail = Vec::new();
        let mut add = |mut value: T| {
            f(&mut value);
            if head.len() < room {
                head.push(value);
                return;
            }
            if tail.capacity() == 0 {
                tail.reserve_exact(COW_CHUNK_LEN);
            }
            tail.push(value);
            if tail.len() == COW_CHUNK_LEN {
                chunks.push(full_chunk(std::mem::take(&mut tail)));
            }
        };
        std::mem::take(&mut self.chunks)
            .into_iter()
            .flat_map(Chunk::into_values)
            .chain(std::mem::take(&mut self.tail))
            .skip(skip)
            .for_each(&mut add);
        debug_assert_eq!(head.len(), head_len, "aligned head length");
        debug_assert_eq!(
            chunks.len(),
            (len - head_len) >> COW_CHUNK_SHIFT,
            "aligned chunk count"
        );
        AlignedChunks {
            at,
            len,
            head,
            chunks,
            tail,
        }
    }

    /// Appends the values of `aligned`, which `into_aligned` made for the
    /// current length (`dense_len`). In an interleaved array a gap follows
    /// each of its chunks.
    pub fn append_aligned(&mut self, aligned: AlignedChunks<'a, T>) {
        assert_eq!(
            self.dense_len(),
            aligned.at,
            "aligned chunks made for another index"
        );
        // The head fills the tail up to a chunk end at most.
        self.tail.reserve_exact(aligned.head.len());
        self.tail.extend(aligned.head);
        if !aligned.chunks.is_empty() || !aligned.tail.is_empty() {
            self.seal_full_tail();
            debug_assert!(self.tail.is_empty(), "aligned chunks after a partial tail");
            if self.interleaved {
                self.chunks.reserve(2 * aligned.chunks.len());
                for chunk in aligned.chunks {
                    self.chunks.extend([chunk, Chunk::Gap]);
                }
            } else {
                self.chunks.extend(aligned.chunks);
            }
            self.tail = aligned.tail;
        }
        self.len = self.tail_start() + self.tail.len();
    }

    /// The values that chunk `position` holds: the tail at the chunk after
    /// the last, and none after it.
    fn chunk_values(&self, position: usize) -> &[T] {
        match self.chunks.get(position) {
            Some(Chunk::Fixed(values)) => values.values(),
            Some(Chunk::Gap) => &[],
            None if position == self.chunks.len() => &self.tail,
            None => &[],
        }
    }

    /// The indexes of the values in the odd chunks, the tail too when it is
    /// in one, in order: the own values of a checker copy (`for_checker`).
    pub fn odd_indexes(&self) -> impl Iterator<Item = usize> + '_ {
        (1..=self.chunks.len())
            .step_by(2)
            .flat_map(move |position| {
                let start = position << COW_CHUNK_SHIFT;
                start..start + self.chunk_values(position).len()
            })
    }
}

/// An owned chunk that holds `values` (at most one chunk) and default
/// values after them (see `CowChunks`).
fn padded_chunk<'a, T: Clone + Default>(values: &[T]) -> Chunk<'a, T> {
    let mut padded = Vec::with_capacity(COW_CHUNK_LEN);
    padded.extend_from_slice(values);
    padded.resize_with(COW_CHUNK_LEN, T::default);
    full_chunk(padded)
}

// apisym1c: the checker copies of a binder arena.
impl<T: Clone + Default> CowChunks<'_, T> {
    /// A checker copy of this interleaved binder array. It shares the chunks,
    /// which it borrows, so a copy costs no value and no reference count. It
    /// holds the tail as an owned chunk padded with default values, and pushes
    /// its own values from the next odd chunk on.
    #[must_use]
    pub fn for_checker(&self) -> CowChunks<'_, T> {
        debug_assert!(self.interleaved, "a checker copies a binder array");
        let mut chunks = Vec::with_capacity(self.chunks.len() + 2);
        chunks.extend(self.chunks.iter().map(Chunk::shared));
        if !self.tail.is_empty() {
            chunks.push(padded_chunk(&self.tail));
        }
        if chunks.len() % 2 == 0 {
            chunks.push(Chunk::Gap);
        }
        CowChunks {
            len: chunks.len() << COW_CHUNK_SHIFT,
            chunks,
            tail: Vec::new(),
            interleaved: true,
        }
    }
}

/// Values moved out of a `CowChunks` for `CowChunks::append_aligned` at
/// index `at`: the values that fill the partial tail at `at`, then whole
/// chunks and the values after them (the new tail).
#[derive(Debug)]
pub struct AlignedChunks<'a, T: 'static> {
    at: usize,
    len: usize,
    head: Vec<T>,
    chunks: Vec<Chunk<'a, T>>,
    tail: Vec<T>,
}

impl<T: Clone> Default for CowChunks<'_, T> {
    fn default() -> Self {
        Self::new()
    }
}

// PORT: no Go counterpart.
#[cfg(test)]
mod chunk_tests {
    use super::*;

    /// Pushes each index as its value until the length is `end`.
    fn push_to(values: &mut CowChunks<usize>, end: usize) {
        while values.len() < end {
            let index = values.len();
            values.push(index);
        }
    }

    // A read at or above the length panics, as a `Vec` read does: in the
    // tail with no chunk and in the tail after chunks.
    #[test]
    fn reads_at_or_above_the_length_panic() {
        let read = |values: &CowChunks<usize>, index: usize| {
            std::panic::catch_unwind(|| *values.get(index)).is_err()
        };
        let mut values = CowChunks::new();
        push_to(&mut values, 10);
        assert!(!read(&values, 9) && read(&values, 10), "no chunk");
        push_to(&mut values, 300);
        assert!(!read(&values, 299) && read(&values, 300) && read(&values, 511));

        push_to(&mut values, 600);
        assert!(!read(&values, 599) && read(&values, 600) && read(&values, 767));
        *values.get_mut(10) = 2;
        assert_eq!((*values.get(10), values.len()), (2, 600));
    }

    // A file arena whose tables were indexed under another key joins with its
    // tables indexed again under the binder's: every name of a table past the
    // linear size (so with an index) is found after the join.
    #[test]
    fn a_file_arena_of_another_key_joins_under_the_binder_key() {
        use submilli_tsc_core::hashing::KeyedState;
        let names = crate::core::Names::for_tests();
        let other = crate::core::TableKey::new(&KeyedState::from_entropy().unwrap());
        assert_ne!(other, names.table_key());
        let mut arena = SymbolArena::new(names.table_key());
        let mut file = SymbolArena::new_file(other);
        let members = file.new_table();
        let texts: Vec<String> = (0..64).map(|i| format!("member{i}")).collect();
        let symbols: Vec<SymbolId> = texts
            .iter()
            .map(|text| {
                let symbol = file.new_symbol(SymbolFlags::NONE, names.intern(text));
                file.set(members, &names.intern(text), symbol);
                symbol
            })
            .collect();
        let offsets = arena.append_file_arena(file);
        let members = offsets.table(members);
        for (text, symbol) in texts.iter().zip(&symbols) {
            assert_eq!(
                arena.get(members, &names.intern(text)),
                offsets.symbol(*symbol),
                "{text}"
            );
        }
        assert!(arena.get(members, &names.intern("absent")).is_nil());
    }

    // A file arena joins a binder arena as it would bind there: its ids move
    // by the entries already there, past the odd chunks, and its tables point
    // to its symbols.
    #[test]
    fn a_file_arena_joins_a_binder_arena() {
        let names = crate::core::Names::for_tests();
        let mut arena = SymbolArena::new(crate::core::TableKey::for_tests());
        let before = arena.new_symbol(SymbolFlags::NONE, names.intern("before"));
        for _ in 0..299 {
            arena.new_symbol(SymbolFlags::NONE, names.intern("other"));
        }
        let offsets = arena.next_file_offsets();

        let mut file = SymbolArena::new_file(crate::core::TableKey::for_tests());
        let symbol = file.new_symbol(SymbolFlags::NONE, names.intern("f"));
        let members = file.new_table();
        file.set(members, &names.intern("f"), symbol);
        file.sym_mut(symbol).members = members;
        let moved = arena.append_file_arena(file);
        assert_eq!(moved, offsets);
        let id = moved.symbol(symbol);
        assert_eq!(id.index(), 2 * COW_CHUNK_LEN + 45);
        assert_eq!(names.text(&arena.sym(id).name), "f");
        assert_eq!(arena.get(arena.sym(id).members, &names.intern("f")), id);
        assert_eq!(names.text(&arena.sym(before).name), "before");
    }

    /// Pushes `count` values, each its own index, and returns the indexes.
    fn push_indexes(values: &mut CowChunks<usize>, count: usize) -> Vec<usize> {
        (0..count)
            .map(|_| {
                let index = values.next_index();
                values.push(index);
                assert_eq!(values.len() - 1, index, "next_index");
                index
            })
            .collect()
    }

    // apisym1c: an interleaved array puts its values in the even chunks, a
    // gap after each, so a read of an odd index panics. A full tail moves to
    // the next even chunk, and `dense_len` counts the even indexes.
    #[test]
    fn an_interleaved_array_skips_the_odd_chunks() {
        let mut values = CowChunks::new_interleaved();
        let pushed = push_indexes(&mut values, 600);
        let chunk = |index: usize| index >> COW_CHUNK_SHIFT;
        assert!(pushed.iter().all(|&index| chunk(index) % 2 == 0));
        assert_eq!(
            (pushed[255], pushed[256], pushed[599]),
            (255, 2 * COW_CHUNK_LEN, 4 * COW_CHUNK_LEN + 87)
        );
        assert!(pushed.iter().all(|&index| *values.get(index) == index));
        let read = |values: &CowChunks<usize>, index: usize| {
            std::panic::catch_unwind(|| *values.get(index)).is_err()
        };
        assert!(read(&values, COW_CHUNK_LEN) && read(&values, 3 * COW_CHUNK_LEN + 1));
        assert_eq!(values.dense_len(), 600);
        push_indexes(&mut values, 168);
        assert_eq!(values.next_index(), 6 * COW_CHUNK_LEN, "a full tail");
        assert_eq!(values.dense_len(), 3 * COW_CHUNK_LEN);
    }

    // apisym1c: a checker copy makes its own values in the odd chunks. It
    // keeps what it wrote, and the binder array does not see it.
    #[test]
    fn a_checker_copy_makes_its_own_values_in_the_odd_chunks() {
        let mut binder = CowChunks::new_interleaved();
        let bound = push_indexes(&mut binder, 300);
        let mut checker = binder.for_checker();
        let own: Vec<usize> = (0..300)
            .map(|n| {
                checker.push(10_000 + n);
                checker.len() - 1
            })
            .collect();
        assert!(own.iter().all(|&index| (index >> COW_CHUNK_SHIFT) % 2 == 1));
        assert_eq!(own[0], 3 * COW_CHUNK_LEN, "after the binder's tail chunk");
        assert_eq!(checker.odd_indexes().collect::<Vec<_>>(), own);
        *checker.get_mut(5) = 1005;
        *checker.get_mut(bound[290]) = 1290;
        for &index in &bound {
            let expected = match index {
                5 => 1005,
                _ if index == bound[290] => 1290,
                _ => index,
            };
            assert_eq!(*checker.get(index), expected, "{index}");
            assert_eq!(*binder.get(index), index, "{index}");
        }
        for (n, &index) in own.iter().enumerate() {
            assert_eq!(*checker.get(index), 10_000 + n, "own {index}");
        }
    }

    // A checker copy borrows the binder chunks, so they go with the binder
    // array and not with a copy; what a copy owns goes with it.
    #[test]
    fn binder_chunks_are_freed_with_the_binder_array() {
        #[derive(Clone, Default)]
        struct Held(Option<Rc<()>>);
        let value = Rc::new(());
        let mut binder: CowChunks<'_, Held> = CowChunks::new_interleaved();
        for _ in 0..2 * COW_CHUNK_LEN + 10 {
            binder.push(Held(Some(Rc::clone(&value))));
        }
        binder.seal();
        let held = Rc::strong_count(&value);
        {
            let mut checker = binder.for_checker();
            assert_eq!(
                Rc::strong_count(&value),
                held + 10,
                "a copy shares the chunks and copies the tail"
            );
            *checker.get_mut(0) = Held::default();
            assert_eq!(
                Rc::strong_count(&value),
                held + 10 + COW_CHUNK_LEN - 1,
                "a write copies the chunk"
            );
        }
        assert_eq!(Rc::strong_count(&value), held, "a copy drops what it owns");
        drop(binder);
        assert_eq!(Rc::strong_count(&value), 1, "the array frees its chunks");
    }

    /// A handle on the list of `declarations`, which has more than one.
    fn list_of(declarations: &Declarations) -> Rc<Vec<Node>> {
        match &declarations.0 {
            DeclarationList::Many(list) => Rc::clone(list),
            _ => panic!("a list of more than one declaration"),
        }
    }

    // A list of more than one declaration goes with the arena that holds it;
    // a checker copy shares it and copies it on its first write.
    #[test]
    fn declaration_lists_are_freed_with_their_arena() {
        let names = crate::core::Names::for_tests();
        let mut binder = SymbolArena::new(crate::core::TableKey::for_tests());
        let symbol = binder.new_symbol(SymbolFlags::NONE, names.intern("s"));
        for _ in 0..2 {
            binder.sym_mut(symbol).declarations.push(Node::NIL);
        }
        let list = list_of(&binder.sym(symbol).declarations);
        assert_eq!(Rc::strong_count(&list), 2, "the arena and this test");
        {
            // The symbol is in the binder's tail, which a copy holds a copy of.
            let mut checker = binder.for_checker();
            assert_eq!(Rc::strong_count(&list), 3, "a copy shares the list");
            let copy = checker.sym(symbol).declarations.clone();
            assert_eq!(Rc::strong_count(&list), 4, "a clone shares the list");
            drop(copy);
            checker.sym_mut(symbol).declarations.push(Node::NIL);
            assert_eq!(checker.sym(symbol).declarations.len(), 3);
        }
        assert_eq!(binder.sym(symbol).declarations.len(), 2, "a write copies");
        drop(binder);
        assert_eq!(Rc::strong_count(&list), 1, "the arena frees its lists");
    }

    // A file arena's lists move to the array it joins and go with that array:
    // the path every bound program takes.
    #[test]
    fn declaration_lists_of_a_file_arena_are_freed_with_the_array_it_joins() {
        let names = crate::core::Names::for_tests();
        let mut file = SymbolArena::new_file(crate::core::TableKey::for_tests());
        // The first symbol joins through the head that fills the binder's
        // first chunk; the second, a chunk on, in a chunk that moves whole.
        let symbols: Vec<SymbolId> = (0..3 * COW_CHUNK_LEN)
            .map(|_| file.new_symbol(SymbolFlags::NONE, names.intern("s")))
            .collect();
        let symbols = [symbols[0], symbols[COW_CHUNK_LEN]];
        let lists = symbols.map(|symbol| {
            for _ in 0..2 {
                file.sym_mut(symbol).declarations.push(Node::NIL);
            }
            list_of(&file.sym(symbol).declarations)
        });
        let mut binder = SymbolArena::new(crate::core::TableKey::for_tests());
        let offsets = binder.append_file_arena(file);
        for (symbol, list) in symbols.into_iter().zip(&lists) {
            assert_eq!(Rc::strong_count(list), 2, "the join moves the list");
            let joined = &binder.sym(offsets.symbol(symbol)).declarations;
            assert!(Rc::ptr_eq(list, &list_of(joined)));
        }
        drop(binder);
        for list in &lists {
            assert_eq!(Rc::strong_count(list), 1, "the array frees the list");
        }
    }

    // apisym1c: a checker arena makes its own symbols and tables in the odd
    // chunks and reads the binder symbols by their binder ids.
    #[test]
    fn a_checker_arena_makes_its_own_symbols_in_the_odd_chunks() {
        let names = crate::core::Names::for_tests();
        let mut binder = SymbolArena::new(crate::core::TableKey::for_tests());
        let early = binder.new_symbol(SymbolFlags::NONE, names.intern("early"));
        let mut checker = binder.for_checker();
        let own = checker.new_symbol(SymbolFlags::TRANSIENT, names.intern("own"));
        let own_table = checker.new_table();
        checker.set(own_table, &names.intern("early"), early);
        assert!(is_own_index(own.0) && is_own_index(own_table.0));
        assert_eq!(checker.symbol_count(), 2);
        assert_eq!(checker.own_symbols().collect::<Vec<_>>(), [own]);
        assert_eq!(names.text(&checker.sym(own).name), "own");
        assert_eq!(checker.get(own_table, &names.intern("early")), early);
        assert_eq!(checker.id_slot(early), binder.id_slot(early));
        assert_eq!(checker.id_slot(own), IdSlot::Own(0));
    }
}

/// `vec![T::default(); len]` for a large table that a probe reads before it
/// writes. Not a Go port. `T` is an integer: its `Default` is all zero
/// bytes, so `vec!` is calloc, and it is at most 4096 bytes, so the stores
/// below write each 4 KiB page. A compile-time assert checks the size, and a
/// debug assert checks that `T::default()` is 0.
///
/// PERF: prefault1. `vec![0; len]` is calloc, and jemalloc does not write a
/// fresh extent. A read first maps the huge zero page over its 2 MiB block.
/// On Linux up to 6.12 (6.13: "Do not shatter hugezeropage on wp-fault")
/// the first write splits it, and each 4 KiB page then takes a
/// copy-on-write fault with a TLB shootdown to the other checker threads
/// (zod MT: about 3,200 such faults per run). One store per 4 KiB page,
/// and one on the last element, makes the first touch a write. Linux only:
/// it was measured only there, and wasm has no page faults.
// PERF: `inline(never)`, so a call site stays as small as the `vec!` call it
// replaces. Inlined, the check and the loop made `Table::push` (through
// `reindex` and `empty_index`) too large to inline into its callers, and zod
// ST ran 0.55% more instructions.
#[inline(never)]
pub fn zeroed_vec<T: Copy + Default + PartialEq + From<u8>>(len: usize) -> Vec<T> {
    const {
        assert!(
            size_of::<T>() <= 4096,
            "zeroed_vec: T is larger than a page"
        )
    };
    debug_assert!(
        T::default() == T::from(0),
        "zeroed_vec: T::default() is not 0"
    );
    let mut vec = vec![T::default(); len];
    if cfg!(target_os = "linux") && size_of_val(vec.as_slice()) >= 16 << 10 {
        let step = 4096 / size_of::<T>().max(1);
        for i in (0..len).step_by(step).chain([len - 1]) {
            // black_box: LLVM removes a plain store of 0 into calloc memory.
            vec[i] = std::hint::black_box(T::default());
        }
    }
    vec
}

/// One symbol table entry: a name id and its symbol. The table hash of the
/// name comes from the id (`TableEntry::hash`).
// PERF (memper1 B): 8 bytes, not 12 with the hash. A lookup compares ids.
// One-byte index slots for tables of up to 255 entries (half the index) were
// measured and dropped: the slot width test kept the lookup and insert loops
// out of line (+1.6% instructions on zod, single-threaded).
#[derive(Clone, Copy, Debug)]
struct TableEntry {
    name: u32,
    symbol: SymbolId,
}

const _: () = assert!(std::mem::size_of::<TableEntry>() == 8);

impl TableEntry {
    /// The table hash of the name under the program's `key`.
    #[inline]
    fn hash(&self, key: TableKey) -> u32 {
        Name::from_id(self.name).table_hash(key)
    }
}

/// Tables up to this size are searched linearly and have no index.
const TABLE_LINEAR_MAX: usize = 8;

/// A Go `ast.SymbolTable`: entries in insertion order. Larger tables also
/// keep an open-addressing index. A slot holds `position % INDEX_MOD + 1`
/// (0 is empty); a table longer than `INDEX_MOD` checks every position with
/// that remainder.
#[derive(Clone, Debug, Default)]
struct Table {
    entries: Vec<TableEntry>,
    index: Box<[u16]>,
    /// The `filter_bit` of the hash of each entry. A name whose bit is clear
    /// is not in the table, so most lookups of an absent name end here and
    /// read no entry and no index slot, as most Go map lookups of an absent
    /// key end at the control bytes of one group.
    filter: u64,
}

/// The bit of a table hash in `Table::filter`: its top 6 bits, which the
/// index slot (the low bits) does not use.
#[inline]
fn filter_bit(hash: u32) -> u64 {
    1 << (hash >> 26)
}

const INDEX_MOD: usize = u16::MAX as usize;

impl Table {
    fn with_capacity(capacity: usize) -> Self {
        Table {
            entries: Vec::with_capacity(capacity),
            // PERF: a table sized past `TABLE_LINEAR_MAX` gets its index now,
            // so filling it never reindexes. The index is lookup only.
            index: Self::empty_index(capacity),
            filter: 0,
        }
    }

    /// An empty index for `len` entries, or no index when a table of that
    /// size is searched linearly.
    // PERF: `zeroed_vec`, as `index_insert` reads a slot before it writes one.
    fn empty_index(len: usize) -> Box<[u16]> {
        if len <= TABLE_LINEAR_MAX {
            return Box::default();
        }
        zeroed_vec((len * 2).next_power_of_two()).into_boxed_slice()
    }

    /// True when `additional` more entries fit without growing the entries
    /// or rebuilding the index.
    fn has_room(&self, additional: usize) -> bool {
        let len = self.entries.len() + additional;
        self.entries.capacity() >= len && (len <= TABLE_LINEAR_MAX || self.index.len() >= len * 2)
    }

    /// Makes room for `additional` more entries (see `has_room`). Entry
    /// order does not change.
    fn reserve(&mut self, additional: usize, key: TableKey) {
        self.entries.reserve(additional);
        let len = self.entries.len() + additional;
        if len > TABLE_LINEAR_MAX && self.index.len() < len * 2 {
            let mut index = Self::empty_index(len);
            for (position, entry) in self.entries.iter().enumerate() {
                Self::index_insert(&mut index, entry.hash(key), position);
            }
            self.index = index;
        }
    }

    /// The position of name id `id`, whose `table_hash` is `hash`. Equal
    /// texts intern to one id, so the ids compare.
    #[inline]
    fn find_id(&self, hash: u32, id: u32) -> Option<usize> {
        self.find_by(hash, |e| e.name == id)
    }

    /// The position of the entry with hash `hash` that `is_name` accepts.
    #[inline]
    fn find_by(&self, hash: u32, is_name: impl Fn(&TableEntry) -> bool) -> Option<usize> {
        if self.filter & filter_bit(hash) == 0 {
            return None;
        }
        if self.index.is_empty() {
            return self.entries.iter().position(is_name);
        }
        let mask = self.index.len() - 1;
        let mut slot = hash as usize & mask;
        loop {
            let stored = self.index[slot];
            if stored == 0 {
                return None;
            }
            let mut position = stored as usize - 1;
            while position < self.entries.len() {
                let entry = &self.entries[position];
                if is_name(entry) {
                    return Some(position);
                }
                position += INDEX_MOD;
            }
            slot = (slot + 1) & mask;
        }
    }

    /// Adds `position` to the index. The index has a free slot.
    fn index_insert(index: &mut [u16], hash: u32, position: usize) {
        let mask = index.len() - 1;
        let mut slot = hash as usize & mask;
        while index[slot] != 0 {
            slot = (slot + 1) & mask;
        }
        index[slot] = u16::try_from(position % INDEX_MOD + 1).expect("index slot");
    }

    /// Rebuilds the index and the filter for the current entries.
    // PERF: one hash read per entry, for the filter and the index. Out of
    // line, so `push`, which calls it when a table grows, stays small enough
    // to inline into its callers.
    #[inline(never)]
    fn reindex(&mut self, key: TableKey) {
        let mut filter = 0;
        let mut index = Self::empty_index(self.entries.len());
        let indexed = !index.is_empty();
        for (position, entry) in self.entries.iter().enumerate() {
            let hash = entry.hash(key);
            filter |= filter_bit(hash);
            if indexed {
                Self::index_insert(&mut index, hash, position);
            }
        }
        self.filter = filter;
        self.index = index;
    }

    /// Go `table[name] = symbol`. A new name goes last, like `IndexMap`.
    fn insert(&mut self, name: &Name, symbol: SymbolId, key: TableKey) {
        let hash = name.table_hash(key);
        match self.find_id(hash, name.id()) {
            Some(position) => self.entries[position].symbol = symbol,
            None => self.push(hash, name.id(), symbol, key),
        }
    }

    /// Appends an entry for name id `name`, which is not in the table.
    // PERF: inline, as before the filter: out of line, the binder's inserts
    // paid a call per new entry (+0.2% instructions on Hono).
    #[inline]
    fn push(&mut self, hash: u32, name: u32, symbol: SymbolId, key: TableKey) {
        self.entries.push(TableEntry { name, symbol });
        self.filter |= filter_bit(hash);
        let len = self.entries.len();
        // A table can have an index before it passes `TABLE_LINEAR_MAX`
        // (`with_capacity`, `reserve`). Every entry of an indexed table is in
        // the index.
        if self.index.len() >= len * 2 {
            Self::index_insert(&mut self.index, hash, len - 1);
        } else if len > TABLE_LINEAR_MAX {
            self.reindex(key);
        }
    }

    /// Go `delete(table, name)`. Later entries keep their order.
    fn remove(&mut self, name: &Name, key: TableKey) {
        if let Some(position) = self.find_id(name.table_hash(key), name.id()) {
            self.entries.remove(position);
            self.reindex(key);
        }
    }
}

/// Owns all symbols and symbol tables. A program binds into one arena of its
/// own (`program::bind_all`), and each checker starts from a copy
/// (`for_checker`), so binder ids stay valid and checker (transient) symbols
/// stay private to that checker. The copy shares the binder's symbol and table
/// chunks, which it borrows for `'a`; a checker copies a chunk only when it
/// first writes to it. The binder arena of a program owns its chunks, and a
/// checker holds a copy for less long, so the program's drop frees them.
///
/// apisym1c: a binder arena and its copies are interleaved
/// (`CowChunks::new_interleaved`): binder symbols and tables are in the even
/// chunks, and a checker arena makes its own in the odd chunks
/// (`is_own_index`). So a binder index names one symbol or table in every
/// copy of the arena, as a Go `*ast.Symbol` is one object for every checker.
/// A file arena (`new_file`) is not interleaved: its ids move to binder ids
/// when it joins (`ArenaOffsets`).
#[derive(Debug)]
pub struct SymbolArena<'a> {
    symbols: CowChunks<'a, Symbol>,
    tables: CowChunks<'a, Table>,
    /// Where `crate::ast::get_symbol_id` keeps the ids of these symbols.
    ids: SymbolIds,
    /// The program's table hash key (`Names::table_key`), which every arena
    /// of the program has, so a table indexes alike in each.
    table_key: TableKey,
    /// The entries that were written into tables, a copied table's among them
    /// (`table_entries_made`).
    table_entries: u64,
}

/// Whether symbol or table index `index` of a checker arena is one that the
/// checker made (an odd chunk, see `SymbolArena`), not a binder index.
#[inline(always)]
#[must_use]
pub const fn is_own_index(index: u32) -> bool {
    index as usize & COW_CHUNK_LEN != 0
}

/// Where `crate::ast::get_symbol_id` keeps the ids of the symbols of one
/// arena. A binder arena and its checker copies give a binder symbol one id,
/// like Go, where a bound file keeps its symbols (`program`). A checker arena
/// (`SymbolArena::for_checker`) makes its own symbols (`is_own_index`), which
/// other checkers do not have, so those symbols have ids of their own (`own`).
#[derive(Debug)]
struct SymbolIds {
    /// `COW_CHUNK_LEN`, the index bit of an own symbol, in a checker arena;
    /// 0 in a binder arena, whose symbols all have shared ids.
    own_bit: u32,
    /// The first own chunk of a checker arena, as a chunk pair (chunk
    /// `2 * own_base + 1`): own symbol places count from it (`own_place`).
    own_base: u32,
    /// The binder symbol length that a checker arena copies; `u32::MAX` in
    /// a binder arena.
    binder_symbols: u32,
    /// The ids of the symbols that this checker arena made. Empty in a binder
    /// arena.
    own: RefCell<OwnSymbolIds>,
    /// What a binder arena and its checker copies share, so the ids of a
    /// program do not depend on what else ran. A file arena (`new_file`) has
    /// its own, as no id is read from one.
    program: Rc<ProgramSymbolIds>,
}

/// The ids of the binder symbols of one program, with Go `nextSymbolId` and
/// `nextSymbolBlockId`. Symbol ids reach output (`docs/architecture.md`
/// "Checker data").
#[derive(Debug, Default)]
pub struct ProgramSymbolIds {
    /// The last symbol id given.
    symbol_id: Cell<u64>,
    /// The start of the next block of symbol ids that a link store takes
    /// (`crate::ast::SymbolIdGenerator`).
    symbol_block_id: Cell<u64>,
    /// The ids of the binder symbols, by index.
    binder: RefCell<BinderSymbolIds>,
}

impl SymbolIds {
    /// Every symbol has the shared id of its index.
    fn shared() -> SymbolIds {
        SymbolIds {
            own_bit: 0,
            own_base: 0,
            binder_symbols: u32::MAX,
            own: RefCell::default(),
            program: Rc::default(),
        }
    }

    /// The own symbols (from chunk pair `own_base` on) of a checker copy of
    /// a binder arena have ids of their own.
    fn own(own_base: u32, binder_symbols: usize, program: Rc<ProgramSymbolIds>) -> SymbolIds {
        SymbolIds {
            own_bit: COW_CHUNK_LEN as u32,
            own_base,
            binder_symbols: u32::try_from(binder_symbols).expect("symbol overflow"),
            own: RefCell::default(),
            program,
        }
    }

    /// The place of own symbol index `index` among the own symbols: its
    /// index without the even chunks, from chunk pair `own_base` on. The
    /// places are dense.
    #[inline]
    fn own_place(&self, index: u32) -> u32 {
        (((index >> (COW_CHUNK_SHIFT + 1)) - self.own_base) << COW_CHUNK_SHIFT)
            | (index & COW_CHUNK_MASK as u32)
    }
}

/// Where `crate::ast::get_symbol_id` keeps the id of one symbol
/// (`SymbolArena::id_slot`). Go keeps the id on the `*ast.Symbol`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdSlot {
    /// A binder symbol, whose id a binder arena and its copies share: its
    /// binder index.
    Binder(u32),
    /// A symbol that a checker arena made: its place among the own symbols of
    /// the arena.
    Own(u32),
}

impl<'a> SymbolArena<'a> {
    /// The binder arena of a program, whose tables hash under `table_key`
    /// (`Names::table_key`): interleaved (see `SymbolArena`).
    #[must_use]
    pub fn new(table_key: TableKey) -> Self {
        Self::with_arrays(
            CowChunks::new_interleaved(),
            CowChunks::new_interleaved(),
            table_key,
        )
    }

    /// A file arena: one file binds into it on its own, and it joins a
    /// binder arena (`append_file_arena`, `prepare_file_arena`). It is not
    /// interleaved, so its ids are dense.
    #[must_use]
    pub fn new_file(table_key: TableKey) -> Self {
        Self::with_arrays(CowChunks::new(), CowChunks::new(), table_key)
    }

    fn with_arrays(
        mut symbols: CowChunks<'a, Symbol>,
        mut tables: CowChunks<'a, Table>,
        table_key: TableKey,
    ) -> Self {
        symbols.push(Symbol::default());
        tables.push(Table::default());
        Self {
            symbols,
            tables,
            ids: SymbolIds::shared(),
            table_key,
            table_entries: 0,
        }
    }

    /// Whether this is a binder arena or a copy of one (`new`), not a file
    /// arena (`new_file`).
    #[must_use]
    pub fn is_interleaved(&self) -> bool {
        self.symbols.interleaved
    }

    /// A copy of this binder arena for a checker (Go `NewChecker` reads the
    /// bound program). The symbols and tables that the checker adds go to
    /// the odd chunks (`is_own_index`) and have ids of their own
    /// (`crate::ast::get_symbol_id`).
    #[must_use]
    pub fn for_checker(&self) -> SymbolArena<'_> {
        debug_assert!(
            self.ids.own_bit == 0 && self.is_interleaved(),
            "a checker arena is made from a binder arena"
        );
        let symbols = self.symbols.for_checker();
        let own_base = u32::try_from(symbols.chunks.len() >> 1).expect("symbol overflow");
        SymbolArena {
            symbols,
            tables: self.tables.for_checker(),
            ids: SymbolIds::own(own_base, self.symbols.len(), Rc::clone(&self.ids.program)),
            table_key: self.table_key,
            table_entries: 0,
        }
    }

    /// Go `nextSymbolId.Add(1)`, for this arena's program.
    pub(crate) fn next_symbol_id(&self) -> u64 {
        let program = &self.ids.program;
        let id = program.symbol_id.get().wrapping_add(1);
        program.symbol_id.set(id);
        id
    }

    /// Takes a block of `size` symbol ids of this arena's program and gives
    /// its start (Go `nextSymbolBlockId.Add(size) - size`).
    pub(crate) fn next_symbol_block(&self, size: u64) -> u64 {
        let program = &self.ids.program;
        let start = program.symbol_block_id.get();
        program.symbol_block_id.set(start.wrapping_add(size));
        start
    }

    /// A handle that lives as long as this arena and its copies, for tests of
    /// their drop.
    #[cfg(any(test, feature = "test-support"))]
    pub fn id_counters_of_arena(&self) -> std::rc::Weak<ProgramSymbolIds> {
        Rc::downgrade(&self.ids.program)
    }

    /// A handle on the declaration list of `symbol`, which lives as long as
    /// the arenas that hold the list, for tests of their drop.
    #[cfg(any(test, feature = "test-support"))]
    pub fn declaration_list_of_arena(&self, symbol: SymbolId) -> std::rc::Weak<Vec<Node>> {
        match &self.sym(symbol).declarations.0 {
            DeclarationList::Many(list) => Rc::downgrade(list),
            _ => std::rc::Weak::new(),
        }
    }

    /// The last symbol id given and the start of the next block, for tests.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn id_counters(&self) -> (u64, u64) {
        let program = &self.ids.program;
        (program.symbol_id.get(), program.symbol_block_id.get())
    }

    /// The ids of the binder symbols of this arena and its copies
    /// (`crate::ast::get_symbol_id`).
    #[inline(always)]
    pub(crate) fn binder_symbol_ids(&self) -> &RefCell<BinderSymbolIds> {
        &self.ids.program.binder
    }

    /// The ids of the symbols that this checker arena made
    /// (`crate::ast::get_symbol_id`).
    #[inline(always)]
    pub(crate) fn own_symbol_ids(&self) -> &RefCell<OwnSymbolIds> {
        &self.ids.own
    }

    /// Where `crate::ast::get_symbol_id` keeps the id of `symbol`.
    #[inline]
    #[must_use]
    pub fn id_slot(&self, symbol: SymbolId) -> IdSlot {
        if symbol.0 & self.ids.own_bit == 0 {
            return IdSlot::Binder(symbol.0);
        }
        IdSlot::Own(self.ids.own_place(symbol.0))
    }

    /// The index after the last binder symbol, with the nil symbol at
    /// index 0: in a binder arena the next symbol's index, in a checker
    /// arena that of the copy.
    #[must_use]
    pub fn symbol_count(&self) -> usize {
        if self.ids.own_bit == 0 {
            self.symbols.next_index()
        } else {
            self.ids.binder_symbols as usize
        }
    }

    /// The symbols that this checker arena made (`is_own_index`), in
    /// order. None in a binder arena.
    pub fn own_symbols(&self) -> impl Iterator<Item = SymbolId> + '_ {
        let own = self.ids.own_bit != 0;
        self.symbols
            .odd_indexes()
            .filter(move |_| own)
            .map(|index| SymbolId(u32::try_from(index).expect("symbol overflow")))
    }

    /// Pushes a new table that holds `entries` in this order and returns
    /// it: Go `make(ast.SymbolTable)` plus `table[name] = symbol` for each
    /// entry. The names must all differ, as in any table (`Table::insert`
    /// keeps one entry per name). The entries and the index are built once.
    pub fn push_table_from_entries(
        &mut self,
        entries: impl ExactSizeIterator<Item = (Name, SymbolId)>,
    ) -> SymbolTable {
        let mut table = Table {
            entries: Vec::with_capacity(entries.len()),
            index: Box::default(),
            filter: 0,
        };
        table
            .entries
            .extend(entries.map(|(name, symbol)| TableEntry {
                name: name.id(),
                symbol,
            }));
        table.reindex(self.table_key);
        debug_assert!(
            table.entries.iter().enumerate().all(|(position, e)| table
                .find_id(e.hash(self.table_key), e.name)
                == Some(position)),
            "table entries with the same name"
        );
        self.push_table(table)
    }

    /// Makes a full tail of the symbols and of the tables a chunk, so that
    /// checker copies share it. Only for a binder arena after a file joins it.
    pub fn seal(&mut self) {
        self.symbols.seal();
        self.tables.seal();
    }

    /// Go `&ast.Symbol{Flags: flags, Name: name}`.
    #[inline]
    pub fn new_symbol(&mut self, flags: SymbolFlags, name: Name) -> SymbolId {
        self.push_symbol(Symbol {
            flags,
            name,
            ..Symbol::default()
        })
    }

    /// Pushes a complete symbol and returns its id. Use it instead of
    /// `new_symbol` plus `sym_mut` writes when every field is known.
    // PERF: inlined with `CowChunks::push`, so the symbol is built in its
    // chunk slot.
    // apisym1c: the id is read after the push, which can move the tail to
    // the next chunk of its parity (`CowChunks::seal_full_tail`).
    #[inline]
    pub fn push_symbol(&mut self, symbol: Symbol) -> SymbolId {
        self.symbols.push(symbol);
        SymbolId(u32::try_from(self.symbols.len() - 1).expect("symbol overflow"))
    }

    fn push_table(&mut self, table: Table) -> SymbolTable {
        self.count_entries(table.entries.capacity());
        self.tables.push(table);
        SymbolTable(u32::try_from(self.tables.len() - 1).expect("table overflow"))
    }

    /// Makes room for `symbols` more symbols and `tables` more tables, so
    /// binding a file does not grow the arena step by step. Capacity only:
    /// ids and contents do not change.
    pub fn reserve_arena(&mut self, symbols: usize, tables: usize) {
        self.symbols.reserve(symbols);
        self.tables.reserve(tables);
    }

    /// Counts `entries` of a table as made.
    #[inline]
    fn count_entries(&mut self, entries: usize) {
        self.table_entries = self
            .table_entries
            .saturating_add(u64::try_from(entries).unwrap_or(u64::MAX));
    }

    /// The table entries made so far, what the tables' memory is counted by
    /// (HRD-002, D-2112): written, or given room.
    #[must_use]
    pub const fn table_entries_made(&self) -> u64 {
        self.table_entries
    }

    /// Go `make(ast.SymbolTable)`.
    pub fn new_table(&mut self) -> SymbolTable {
        self.push_table(Table::default())
    }

    /// Go `make(ast.SymbolTable, capacity)`.
    pub fn new_table_with_capacity(&mut self, capacity: usize) -> SymbolTable {
        self.push_table(Table::with_capacity(capacity))
    }

    /// Makes room for `additional` more entries in `table`, so the inserts
    /// that follow do not grow it or rebuild its index. Entry order and
    /// lookups do not change. A nil table stays nil. A table that has room
    /// is not written, so a shared chunk is not taken back.
    pub fn reserve(&mut self, table: SymbolTable, additional: usize) {
        if table.is_nil() || self.tables.get(table.index()).has_room(additional) {
            return;
        }
        self.count_entries(additional);
        self.tables
            .get_mut(table.index())
            .reserve(additional, self.table_key);
    }

    /// Go `table[name]`, plus the slot of `name` in `table`, so that
    /// `set_slot` stores it without a second lookup. The table must not
    /// change between the two calls. A nil table reads as empty.
    // PERF: always inlined, so the (id, slot) pair stays in registers in the
    // caller and is not returned through memory.
    #[inline(always)]
    #[must_use]
    pub fn get_slot(&self, table: SymbolTable, name: &Name) -> (SymbolId, TableSlot) {
        let hash = name.table_hash(self.table_key);
        let mut found = (SymbolId::NIL, None);
        if table.is_some() {
            let current = self.tables.get(table.index());
            if let Some(position) = current.find_id(hash, name.id()) {
                found = (current.entries[position].symbol, Some(position));
            }
        }
        let slot = TableSlot {
            table,
            hash,
            name: name.id(),
            position: found.1,
        };
        (found.0, slot)
    }

    /// Go `table[name] = symbol` for the `table` and `name` of `slot`
    /// (`get_slot`). Panics on a nil table, like Go.
    // PERF: always inlined, so the slot is passed in registers.
    #[inline(always)]
    pub fn set_slot(&mut self, slot: TableSlot, symbol: SymbolId) {
        assert!(slot.table.is_some(), "assignment to entry in nil map");
        let key = self.table_key;
        let current = self.tables.get_mut(slot.table.index());
        match slot.position {
            Some(position) => current.entries[position].symbol = symbol,
            None => {
                debug_assert!(
                    current.find_id(slot.hash, slot.name).is_none(),
                    "table changed after get_slot"
                );
                current.push(slot.hash, slot.name, symbol, key);
                self.count_entries(1);
            }
        }
    }

    /// The id offsets that a file arena appended now gets
    /// (`append_file_arena`): every id moves by the number of entries already
    /// here, counted without the odd chunks (`CowChunks::dense_len`).
    #[must_use]
    pub fn next_file_offsets(&self) -> ArenaOffsets {
        debug_assert!(
            self.ids.own_bit == 0 && self.is_interleaved(),
            "a file arena joins a binder arena"
        );
        ArenaOffsets {
            symbols: u32::try_from(self.symbols.dense_len() - 1).expect("symbol overflow"),
            tables: u32::try_from(self.tables.dense_len() - 1).expect("table overflow"),
        }
    }

    /// Appends the symbols and tables of `file_arena`, an arena that one
    /// file was bound into on its own, and returns how its ids moved. The
    /// ids get the values that binding the file into this arena would give:
    /// every id moves by the number of entries already here.
    pub fn append_file_arena(&mut self, file_arena: SymbolArena<'a>) -> ArenaOffsets {
        let offsets = self.next_file_offsets();
        let key = self.table_key;
        self.append_prepared_file_arena(file_arena.prepare_file_arena(offsets, key))
    }

    /// Moves every id in this file arena by `offsets`, in place, and puts
    /// the entries in chunks for `append_prepared_file_arena` with the same
    /// offsets, its tables indexed under `key`, the table key of the arena
    /// they join: a file arena of the program has it already, so a table is
    /// indexed again only for an arena of another key.
    // PORT: the names of private identifier symbols hold no symbol id
    // (`get_symbol_name_for_private_identifier`, edleak1), so no name moves.
    // PERF: the entries are changed in place and moved by chunk. Rebuilding
    // each symbol in an iterator chain was most of the join time.
    #[must_use]
    fn prepare_file_arena(self, offsets: ArenaOffsets, key: TableKey) -> PreparedFileArena<'a> {
        let SymbolArena {
            symbols,
            tables,
            ids: _,
            table_entries: _,
            table_key,
        } = self;
        // apisym1c: ids move with offset 0 too, from the second chunk on.
        let symbols = symbols.into_aligned(1, offsets.symbols as usize + 1, |symbol| {
            symbol.members = offsets.table(symbol.members);
            symbol.exports = offsets.table(symbol.exports);
            symbol.parent = offsets.symbol(symbol.parent);
            symbol.export_symbol = offsets.symbol(symbol.export_symbol);
        });
        let tables = tables.into_aligned(1, offsets.tables as usize + 1, |table| {
            for entry in &mut table.entries {
                entry.symbol = offsets.symbol(entry.symbol);
            }
            if table_key != key {
                table.reindex(key);
            }
        });
        PreparedFileArena {
            symbols,
            tables,
            offsets,
        }
    }

    /// Appends a file arena that `prepare_file_arena` prepared with the
    /// offsets that `next_file_offsets` gives now, and returns them.
    fn append_prepared_file_arena(&mut self, prepared: PreparedFileArena<'a>) -> ArenaOffsets {
        let offsets = self.next_file_offsets();
        assert_eq!(
            offsets, prepared.offsets,
            "file arena prepared for other offsets"
        );
        // The entries were moved at the prepare; their chunks stay in
        // use here.
        self.symbols.append_aligned(prepared.symbols);
        self.tables.append_aligned(prepared.tables);
        offsets
    }

    /// Go `maps.Clone(table)`. A nil table clones to nil.
    pub fn clone_table(&mut self, table: SymbolTable) -> SymbolTable {
        if table.is_nil() {
            return SymbolTable::NIL;
        }
        let cloned = self.tables.get(table.index()).clone();
        self.push_table(cloned)
    }

    #[inline(always)]
    #[must_use]
    pub fn sym(&self, symbol: SymbolId) -> &Symbol {
        debug_assert!(symbol.is_some(), "nil symbol dereference");
        self.symbols.get(symbol.index())
    }

    #[inline]
    pub fn sym_mut(&mut self, symbol: SymbolId) -> &mut Symbol {
        debug_assert!(symbol.is_some(), "nil symbol dereference");
        self.symbols.get_mut(symbol.index())
    }

    /// Go `table[name]`. A nil table reads as empty.
    #[must_use]
    pub fn get(&self, table: SymbolTable, name: &Name) -> SymbolId {
        if table.is_nil() {
            return SymbolId::NIL;
        }
        let table = self.tables.get(table.index());
        if table.entries.is_empty() {
            return SymbolId::NIL;
        }
        table
            .find_id(name.table_hash(self.table_key), name.id())
            .map_or(SymbolId::NIL, |position| table.entries[position].symbol)
    }

    /// Go `table[name]` for a text that the caller computes. A table holds only
    /// interned names, so a text that nothing interned is in no table, and the
    /// lookup keeps no text (`Names::find`).
    #[must_use]
    pub fn get_text(&self, names: &Names, table: SymbolTable, name: &str) -> SymbolId {
        names
            .find(name)
            .map_or(SymbolId::NIL, |name| self.get(table, &name))
    }

    /// Go `table[name] = symbol`. Panics on a nil table, like Go.
    pub fn set(&mut self, table: SymbolTable, name: &Name, symbol: SymbolId) {
        assert!(table.is_some(), "assignment to entry in nil map");
        self.count_entries(1);
        let key = self.table_key;
        self.tables.get_mut(table.index()).insert(name, symbol, key);
    }

    /// Go `if table[name] == nil { table[name] = symbol }` with one lookup.
    /// Returns true when it stored `symbol`. Panics on a nil table, like Go.
    pub fn set_if_absent(&mut self, table: SymbolTable, name: &Name, symbol: SymbolId) -> bool {
        self.set_if_absent_or(table, name, symbol, |_| false)
    }

    /// Like `set_if_absent`, but it also replaces a stored symbol that
    /// `replace` accepts: Go
    /// `if s := table[name]; s == nil || replace(s) { table[name] = symbol }`.
    /// One lookup. A replaced entry keeps its position.
    pub fn set_if_absent_or(
        &mut self,
        table: SymbolTable,
        name: &Name,
        symbol: SymbolId,
        replace: impl FnOnce(&Symbol) -> bool,
    ) -> bool {
        assert!(table.is_some(), "assignment to entry in nil map");
        let hash = name.table_hash(self.table_key);
        let found = {
            let current = self.tables.get(table.index());
            current
                .find_id(hash, name.id())
                .map(|position| (position, current.entries[position].symbol))
        };
        if let Some((_, old)) = found {
            if old.is_some() && !replace(self.sym(old)) {
                return false;
            }
        }
        self.count_entries(1);
        // Only a write takes a shared table chunk back, like `set`.
        let key = self.table_key;
        let current = self.tables.get_mut(table.index());
        match found {
            Some((position, _)) => current.entries[position].symbol = symbol,
            None => current.push(hash, name.id(), symbol, key),
        }
        true
    }

    /// Go `delete(table, name)`.
    pub fn delete(&mut self, table: SymbolTable, name: &Name) {
        if table.is_some() {
            let key = self.table_key;
            self.tables.get_mut(table.index()).remove(name, key);
        }
    }

    /// Go `len(table)`.
    #[must_use]
    pub fn len(&self, table: SymbolTable) -> usize {
        if table.is_nil() {
            0
        } else {
            self.tables.get(table.index()).entries.len()
        }
    }

    fn table_entries(&self, table: SymbolTable) -> &[TableEntry] {
        if table.is_nil() {
            &[]
        } else {
            &self.tables.get(table.index()).entries
        }
    }

    /// Snapshot of `(name, symbol)` pairs in insertion order. Go map order is
    /// random, so Go code never depends on it; ours is deterministic.
    #[must_use]
    pub fn entries(&self, table: SymbolTable) -> Vec<(Name, SymbolId)> {
        self.table_entries(table)
            .iter()
            .map(|e| (Name::from_id(e.name), e.symbol))
            .collect()
    }

    /// Borrowed `(name, symbol)` pairs in insertion order. Use it instead of
    /// `entries` when the table does not change during the loop.
    pub fn iter(&self, table: SymbolTable) -> impl Iterator<Item = (Name, SymbolId)> {
        self.table_entries(table)
            .iter()
            .map(|e| (Name::from_id(e.name), e.symbol))
    }

    /// Snapshot of the values in insertion order.
    #[must_use]
    pub fn values(&self, table: SymbolTable) -> Vec<SymbolId> {
        self.table_entries(table).iter().map(|e| e.symbol).collect()
    }
}

/// Where a name is, or goes, in one symbol table (`SymbolArena::get_slot`).
#[derive(Clone, Copy, Debug)]
pub struct TableSlot {
    table: SymbolTable,
    hash: u32,
    name: u32,
    position: Option<usize>,
}

/// A file arena with its ids moved to program ids
/// (`SymbolArena::prepare_file_arena`).
#[derive(Debug)]
pub struct PreparedFileArena<'a> {
    symbols: AlignedChunks<'a, Symbol>,
    tables: AlignedChunks<'a, Table>,
    offsets: ArenaOffsets,
}

/// How the ids of a file arena moved in `SymbolArena::append_file_arena`.
/// An offset counts the binder entries before the file, without the nil
/// entry and the odd chunks (`CowChunks::dense_len`), so a file arena id
/// plus its offset is a dense binder place (`binder_index`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArenaOffsets {
    symbols: u32,
    tables: u32,
}

/// The binder index of dense binder place `place`: chunk `n` of the places
/// is the even chunk `2 * n` of the interleaved binder arena (`SymbolArena`).
#[inline]
const fn binder_index(place: u32) -> u32 {
    place + (place & !(COW_CHUNK_MASK as u32))
}

impl ArenaOffsets {
    /// The program id of file arena symbol `symbol`.
    #[must_use]
    pub fn symbol(self, symbol: SymbolId) -> SymbolId {
        if symbol.is_nil() {
            symbol
        } else {
            SymbolId(binder_index(symbol.0 + self.symbols))
        }
    }

    /// The program id of file arena table `table`.
    #[must_use]
    pub fn table(self, table: SymbolTable) -> SymbolTable {
        if table.is_nil() {
            table
        } else {
            SymbolTable(binder_index(table.0 + self.tables))
        }
    }
}

/// Go `*ast.FlowNode`. `antecedents` replaces the Go `FlowList` linked list
/// in the same order.
#[derive(Clone, Debug, Default)]
pub struct FlowNode {
    pub flags: FlowFlags,
    pub node: Node,
    pub antecedent: FlowNodeId,
    pub antecedents: Vec<FlowNodeId>,
}

/// Go `ast.PatternAmbientModule`.
#[derive(Clone, Debug)]
pub struct PatternAmbientModule {
    pub pattern_prefix: String,
    pub pattern_suffix: String,
    pub symbol: SymbolId,
}

/// Binder output for one node. Go stores these on the node itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NodeBindData {
    pub symbol: SymbolId,
    pub local_symbol: SymbolId,
    pub locals: SymbolTable,
    pub next_container: Node,
    pub flow_node: FlowNodeId,
    pub end_flow_node: FlowNodeId,
    pub return_flow_node: FlowNodeId,
    /// Go `NodeFlags` bits the binder ORs into `node.Flags`.
    pub added_flags: NodeFlags,
}

/// AST node records, step 2: the binder fields of one node that are not in
/// its `NodeRecord` (`ast/store.rs`, which holds the symbol, the added
/// flags and, for a node with no entry here, the flow node). Most nodes
/// have none of them: only locals containers, exported declarations and
/// function-like nodes do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NodeBindExtra {
    pub local_symbol: SymbolId,
    pub locals: SymbolTable,
    pub next_container: Node,
    pub end_flow_node: FlowNodeId,
    pub return_flow_node: FlowNodeId,
    /// Go `FlowNodeData().FlowNode` of the node: astmem1 P3, its record
    /// has the extras index in place of the flow node (`ast::BIND_EXTRA`).
    /// The bind sets it (`binder::NodeBindRecords`, or
    /// `ast::bind_store_records` for a compact bind); `of` leaves it nil.
    pub flow_node: FlowNodeId,
}

impl NodeBindExtra {
    /// The fields of `data` that are not in the record, with a nil flow
    /// node.
    #[inline]
    #[must_use]
    pub fn of(data: &NodeBindData) -> Self {
        NodeBindExtra {
            local_symbol: data.local_symbol,
            locals: data.locals,
            next_container: data.next_container,
            end_flow_node: data.end_flow_node,
            return_flow_node: data.return_flow_node,
            flow_node: FlowNodeId::NIL,
        }
    }

    /// The empty fields: a node with no extras entry.
    pub const NONE: Self = NodeBindExtra {
        local_symbol: SymbolId::NIL,
        locals: SymbolTable::NIL,
        next_container: Node::NIL,
        end_flow_node: FlowNodeId::NIL,
        return_flow_node: FlowNodeId::NIL,
        flow_node: FlowNodeId::NIL,
    };
}

/// AST node records, step 2: the binder fields of the nodes of one bound
/// file that are not in their records (`NodeBindExtra`). The `bind` word of
/// a record holds the index + 1 of its entry with `ast::BIND_EXTRA`, or a
/// flow node (`FileNodeBind::extra`).
/// A live bind makes the entries while it binds (`binder::NodeBindRecords`);
/// a compact bind makes them at the install (`ast::bind_store_records`).
#[derive(Debug, Default)]
pub struct FileNodeBind {
    extras: Box<[NodeBindExtra]>,
}

impl FileNodeBind {
    /// The extras entries that the install made.
    #[must_use]
    pub fn new(extras: Vec<NodeBindExtra>) -> Self {
        FileNodeBind {
            extras: extras.into_boxed_slice(),
        }
    }

    /// The extras entry whose index + 1 is `extra`: the `bind` word of a
    /// record that has `ast::BIND_EXTRA`, with that bit cleared (never 0).
    #[inline]
    #[must_use]
    pub fn extra(&self, extra: u32) -> &NodeBindExtra {
        &self.extras[extra as usize - 1]
    }

    /// `extra`, or `None` for an index that names no entry.
    #[must_use]
    pub fn get_extra(&self, extra: u32) -> Option<&NodeBindExtra> {
        self.extras.get((extra as usize).checked_sub(1)?)
    }

    /// The extras entries.
    #[must_use]
    pub fn extras(&self) -> &[NodeBindExtra] {
        &self.extras
    }
}

/// The binder data of every node of one file, stored compactly, as the lib
/// bind snapshot keeps it (`parts`, `binder::BoundNodes`). Most nodes have
/// no data, or the same data as the node before them (a run of identifiers
/// in one flow region), so they share one entry. Each node keeps one byte:
/// the offset of its entry from the first entry of its block. The install
/// writes it into the node records and a `FileNodeBind`
/// (`ast::bind_store_records`).
#[derive(Clone, Debug, Default)]
pub struct NodeBindParts {
    /// Per node, by `NodeId::index()`: entry offset in its block, or
    /// `NO_NODE_BIND` for the empty data.
    slots: Vec<u8>,
    /// Per block of `NODE_BIND_BLOCK` nodes: the index of its first entry.
    bases: Vec<u32>,
    entries: Vec<NodeBindData>,
}

const NODE_BIND_BLOCK_BITS: usize = 7;
const NODE_BIND_BLOCK: usize = 1 << NODE_BIND_BLOCK_BITS;
const NO_NODE_BIND: u8 = u8::MAX;

/// The empty binder data.
static EMPTY_NODE_BIND: NodeBindData = NodeBindData {
    symbol: SymbolId::NIL,
    local_symbol: SymbolId::NIL,
    locals: SymbolTable::NIL,
    next_container: Node::NIL,
    flow_node: FlowNodeId::NIL,
    end_flow_node: FlowNodeId::NIL,
    return_flow_node: FlowNodeId::NIL,
    added_flags: NodeFlags::NONE,
};

impl NodeBindParts {
    /// Compacts the per-node data of a bound file, given in node order.
    /// `None` is a node with no data. At most `max_entries` items are
    /// `Some`.
    // PERF: bind C. A node with no data and no flow node is `None`, so it
    // costs one test and no 40-byte compare, and its slot is already
    // `NO_NODE_BIND` from the fill.
    #[must_use]
    pub fn new(
        nodes: impl ExactSizeIterator<Item = Option<NodeBindData>>,
        max_entries: usize,
    ) -> Self {
        let mut slots = vec![NO_NODE_BIND; nodes.len()];
        let mut bases = Vec::with_capacity(nodes.len().div_ceil(NODE_BIND_BLOCK));
        // The entries do not grow and copy step by step. `shrink_to_fit`
        // below gives back the unused part.
        let mut entries: Vec<NodeBindData> = Vec::with_capacity(max_entries.min(nodes.len()));
        let mut block_start = 0;
        for (index, data) in nodes.enumerate() {
            if index & (NODE_BIND_BLOCK - 1) == 0 {
                block_start = entries.len();
                bases.push(u32::try_from(block_start).expect("node bind overflow"));
            }
            let Some(data) = data else { continue };
            if data == EMPTY_NODE_BIND {
                continue;
            }
            // Entries are shared only inside a block, so offsets stay small.
            if entries.len() == block_start || entries.last() != Some(&data) {
                entries.push(data);
            }
            slots[index] = u8::try_from(entries.len() - 1 - block_start).expect("block offset");
        }
        entries.shrink_to_fit();
        NodeBindParts {
            slots,
            bases,
            entries,
        }
    }

    /// Each node that has data, in node order: its `NodeId::index()`, the
    /// index of its entry (nodes that share an entry give the same index)
    /// and the data.
    pub fn nodes(&self) -> impl Iterator<Item = (usize, usize, &NodeBindData)> {
        self.slots
            .iter()
            .enumerate()
            .filter(|&(_, &offset)| offset != NO_NODE_BIND)
            .map(|(index, &offset)| {
                let entry = self.bases[index >> NODE_BIND_BLOCK_BITS] as usize + offset as usize;
                (index, entry, &self.entries[entry])
            })
    }

    /// The distinct data entries, for remapping ids in place. Non-empty data
    /// stays non-empty and distinct under an id remap.
    pub fn entries_mut(&mut self) -> &mut [NodeBindData] {
        &mut self.entries
    }

    /// The stored form: the per-node slots, the block bases and the
    /// entries.
    #[must_use]
    pub fn parts(&self) -> (&[u8], &[u32], &[NodeBindData]) {
        (&self.slots, &self.bases, &self.entries)
    }
}

/// Binder output for one source file. Go stores these on `ast.SourceFile`.
#[derive(Clone, Debug, Default)]
pub struct FileBindData {
    pub bind_diagnostics: Vec<Diagnostic>,
    pub symbol_count: i32,
    // PORT: Go also keeps `ClassifiableNames` here. Nothing reads it, so the
    // binder does not collect it.
    pub pattern_ambient_modules: Vec<PatternAmbientModule>,
    pub global_exports: SymbolTable,
    /// Rust-only: the class-like nodes in which the binder named a private
    /// identifier declaration (`get_symbol_name_for_private_identifier`),
    /// in the order of the first such name in each. Go's binder gives the
    /// class symbol its id there (binder.go:375); the port gives these ids
    /// after the bind (`program::bind_all`).
    pub private_name_classes: Vec<Node>,
}

/// Go `*ast.Diagnostic`. Positions are Go positions (UTF-8 byte offsets).
/// `file` is the source file node, or nil for a global diagnostic.
#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub file: Node,
    pub pos: i32,
    pub end: i32,
    pub code: i32,
    pub category: crate::diagnostics::Category,
    /// Go `source` (tsgo#4712). When non-empty, a custom prefix (e.g. a
    /// content mapper's name) shown instead of "TS" before the code. It
    /// marks the diagnostic as coming from an external source whose ranges
    /// point into the file's original, untransformed text.
    pub source: String,
    /// Go `message`. The Go nil message is `crate::ast::NIL_MESSAGE`.
    pub message: &'static crate::diagnostics::Message,
    /// Go `messageText` (tsgo#4712): an already-localized message used when
    /// the message is nil, e.g. a diagnostic deserialized from an external
    /// process that owns its own localization.
    pub message_text: String,
    pub message_args: Vec<String>,
    pub message_chain: Vec<Diagnostic>,
    pub related_information: Vec<Diagnostic>,
    pub reports_unnecessary: bool,
    pub reports_deprecated: bool,
    /// Go `repopulateInfo`: lets an incremental build recompute a module
    /// resolution diagnostic chain.
    pub repopulate_info: Option<Rc<crate::ast::RepopulateDiagnosticInfo>>,
    /// SUBMILLI INTERVENTION (D-906): new, the `docs/divergences.md` row
    /// of the relation hook whose strict check reported the diagnostic
    /// (`profile::relations`), none of every other; Go: ast/diagnostic.go:Diagnostic.
    pub submilli_rule: Option<&'static str>,
    /// SUBMILLI INTERVENTION (D-906): new, whether the relation is of an
    /// array written empty, or of what was read of one, whose holder's type
    /// the error names (`profile::empty_reads`); Go: ast/diagnostic.go:Diagnostic.
    pub is_of_an_empty_array: bool,
}

/// Go `...any` diagnostic arguments. Go formats each with `%v`; we use
/// `ToString`. Example: `args![self.type_to_string(t), count]`.
#[macro_export]
macro_rules! args {
    ($($arg:expr),* $(,)?) => { vec![$(::std::string::ToString::to_string(&$arg)),*] };
}

/// Where a `LinkStore` keeps the record of a key.
#[derive(Clone, Copy, Debug)]
pub enum LinkSlot {
    /// An arena handle (`TypeId`, ...): an index into one page table for
    /// the whole arena.
    Arena(usize),
    /// A symbol index (`SymbolId`). Indexes below the store's flat bound
    /// (`LinkPage::FLAT_IDS`) use the arena table, as `Arena` does. The
    /// others use one page table per block of indexes that the store reads
    /// (`LinkStore::far_page`), so a store pays only for the blocks it uses.
    Symbol(usize),
    /// A node or flow node handle: (file, local index + 1). Each file has
    /// its own page table.
    File(usize, usize),
    /// Any other key (a synthetic node): the hash map.
    Map,
}

impl LinkSlot {
    /// The index of a key with slots in its table. Its place in its page is
    /// `index % LINK_PAGE_SIZE`, also for a symbol key in a block table, as
    /// the flat bounds and the block size are multiples of the page size.
    #[inline(always)]
    fn index(self) -> usize {
        match self {
            LinkSlot::Arena(index) | LinkSlot::Symbol(index) | LinkSlot::File(_, index) => index,
            LinkSlot::Map => unreachable!("map keys have no slot"),
        }
    }
}

/// A `LinkStore` key. Arena handles are dense small indexes, and node and
/// flow node handles are dense small indexes within a file, so their links
/// live in pages instead of a hash map.
pub trait LinkKey: Copy + Eq + std::hash::Hash {
    /// Where the record of this key lives.
    fn link_slot(self) -> LinkSlot;
}

macro_rules! arena_link_key {
    ($($name:ident),*) => {$(
        impl LinkKey for $name {
            #[inline]
            fn link_slot(self) -> LinkSlot {
                LinkSlot::Arena(self.index())
            }
        }
    )*};
}

arena_link_key!(
    TypeId,
    SignatureId,
    IndexInfoId,
    TypePredicateId,
    MapperId,
    InferenceContextId,
    SymbolTable
);

impl LinkKey for SymbolId {
    #[inline]
    fn link_slot(self) -> LinkSlot {
        LinkSlot::Symbol(self.index())
    }
}

/// Symbol indexes below this use the flat arena table of a dense store
/// (`LinkPage::FLAT_IDS`): at most 2 MiB of page pointers per store. Go
/// `core.PagedLinkStore` keeps keys below 2^24 in its page list too
/// (`maxPageCount` pages of 256 keys: a quarter of the page pointers). A Go
/// key is a dense symbol id; a symbol index is about two per symbol (the
/// binder takes the even chunks, a checker's own symbols the odd ones). So
/// the dense stores of Sentry (5.4 M symbols, index 10.8 M) are all flat, and
/// VS Code (9.5 M symbols, index 19.0 M) keeps its keys from here on in blocks
/// (linkflat1: VS Code st made 27.1 M far page calls with a bound of 2^22, and
/// 4.1 M with this one).
const LINK_FLAT_IDS: usize = 1 << 24;

/// The flat bound of a sparse store: at most 512 KiB of page pointers per
/// store.
const LINK_SPARSE_FLAT_IDS: usize = 1 << 22;

/// Symbol indexes from the flat bound on are in blocks of this many, with
/// one page table per block.
const LINK_BLOCK_SHIFT: usize = 16;

const _: () = assert!(
    LINK_FLAT_IDS % LINK_PAGE_SIZE == 0
        && LINK_SPARSE_FLAT_IDS % LINK_PAGE_SIZE == 0
        && (1 << LINK_BLOCK_SHIFT) % LINK_PAGE_SIZE == 0,
    "a block page holds the keys of one flat page (`LinkSlot::index`)"
);

/// The block (an index into `LinkStore::files`) and the index in its block
/// of symbol index `index`, in a store with flat bound `flat_ids`. An index
/// below the bound wraps to a block past every block table, so a lookup of
/// it finds no page.
#[inline]
fn far_slot(flat_ids: usize, index: usize) -> (usize, usize) {
    let far = index.wrapping_sub(flat_ids);
    (far >> LINK_BLOCK_SHIFT, far & ((1 << LINK_BLOCK_SHIFT) - 1))
}

/// Files with an index below this get paged node slots. Synthetic nodes
/// (a file index near `u32::MAX`) use the hash map.
const LINK_MAX_FILES: u64 = 1 << 20;

/// The slot of a (file << 32 | local + 1) handle.
#[inline]
fn file_link_slot(handle: u64) -> LinkSlot {
    let file = handle >> 32;
    if file < LINK_MAX_FILES {
        LinkSlot::File(file as usize, (handle & 0xffff_ffff) as usize)
    } else {
        LinkSlot::Map
    }
}

impl LinkKey for Node {
    #[inline]
    fn link_slot(self) -> LinkSlot {
        file_link_slot(self.0)
    }
}

impl LinkKey for FlowNodeId {
    #[inline]
    fn link_slot(self) -> LinkSlot {
        file_link_slot(self.0)
    }
}

/// Keys per page. Pages are made on first use, so a store that few keys use
/// stays small.
const LINK_PAGE_SIZE: usize = 1 << 6;

/// The records of the `LINK_PAGE_SIZE` keys of one page of a `LinkStore`.
/// `DenseLinkPage` holds a place for every key, `SparseLinkPage` only the
/// records that its keys have. `index` is the index of a key of the page in
/// its table (`LinkSlot`); the page uses `index % LINK_PAGE_SIZE`.
pub trait LinkPage<V: Default> {
    /// The flat bound of symbol keys.
    const FLAT_IDS: usize;
    /// A page with no record.
    fn new_page() -> Box<Self>;
    /// The record of key `index`.
    fn record(&self, index: usize) -> Option<&V>;
    /// The record of key `index`, made with `V::default()` if it has none.
    fn record_or_default(&mut self, index: usize) -> &mut V;
    /// Adds the record of key `index`, which has none, with `value`.
    fn insert_record(&mut self, index: usize, value: V) -> &mut V;
    /// Removes the record of key `index` and returns it.
    fn remove_record(&mut self, index: usize) -> Option<V>;
}

/// The records of `LINK_PAGE_SIZE` keys in place, `None` for a key with no
/// record. A page costs 64 values, used or not, so a value must be 32 bytes
/// or less (a page of 2 KiB at most).
pub type DenseLinkPage<V> = [Option<V>; LINK_PAGE_SIZE];

impl<V: Default> LinkPage<V> for DenseLinkPage<V> {
    const FLAT_IDS: usize = LINK_FLAT_IDS;

    fn new_page() -> Box<Self> {
        const {
            assert!(
                size_of::<Option<V>>() <= 32,
                "a link value over 32 bytes goes in a Box or a SparseLinkStore"
            );
        }
        Box::new(std::array::from_fn(|_| None))
    }

    #[inline(always)]
    fn record(&self, index: usize) -> Option<&V> {
        self[index % LINK_PAGE_SIZE].as_ref()
    }

    #[inline(always)]
    fn record_or_default(&mut self, index: usize) -> &mut V {
        let cell = &mut self[index % LINK_PAGE_SIZE];
        match cell {
            Some(value) => value,
            None => new_link_record(cell),
        }
    }

    #[inline(always)]
    fn insert_record(&mut self, index: usize, value: V) -> &mut V {
        self[index % LINK_PAGE_SIZE].insert(value)
    }

    fn remove_record(&mut self, index: usize) -> Option<V> {
        self[index % LINK_PAGE_SIZE].take()
    }
}

/// The records of the keys of a page that have one, in the order they were
/// made, and the place of each key's record. A page costs 88 bytes and its
/// records, so it suits a store where few keys of a page have a record
/// (lspage1: 2% to 30% in most checker stores). A read is one more load
/// than a `DenseLinkPage` read, and a record of any size stays in place.
#[derive(Clone, Debug)]
pub struct SparseLinkPage<V> {
    records: Vec<V>,
    /// For each key of the page, 1 + the index of its record in `records`,
    /// or 0 when it has none.
    places: [u8; LINK_PAGE_SIZE],
}

impl<V> SparseLinkPage<V> {
    /// The capacity of `records` in a new page: 64 bytes, and at least 4
    /// records. Then it doubles, as a `Vec` does (`grow`).
    // PERF: each growth is an allocation and a copy. Growing one record at a
    // time cost 0.5% more instructions on zod; from 4 records, about 0.1%
    // more on effect than from 64 bytes.
    const FIRST: usize = {
        let size = if size_of::<V>() == 0 {
            1
        } else {
            size_of::<V>()
        };
        if 64 / size > 4 { 64 / size } else { 4 }
    };

    /// Adds the record of key `index`, which has none.
    // PERF: out of line, so an inlined `get` stays small.
    #[inline(never)]
    fn push(&mut self, index: usize, value: V) -> &mut V {
        if self.records.len() == self.records.capacity() {
            self.grow();
        }
        self.records.push(value);
        let place = self.records.len();
        self.places[index % LINK_PAGE_SIZE] = place as u8;
        &mut self.records[place - 1]
    }

    /// Doubles the capacity of `records`, as `Vec::push` does.
    // PERF: a new allocation, a copy and a sized free, not the `realloc` of
    // `Vec::push`. jemalloc's `realloc` (`do_rallocx`) has no thread cache
    // fast path, and a doubled small block always moves to another size
    // class (linkgrow1: VS Code st, the `realloc` path was most of the 0.13%
    // of instructions that record growth took). Same records, same order.
    #[cold]
    #[inline(never)]
    fn grow(&mut self) {
        let mut grown = Vec::with_capacity((2 * self.records.capacity()).max(Self::FIRST));
        grown.append(&mut self.records);
        self.records = grown;
    }
}

impl<V: Default> LinkPage<V> for SparseLinkPage<V> {
    // PERF: a sparse store has few
    // records per page, so a flat table to 2^24 costs up to 2 MiB per store
    // for few records (linkflat1, VS Code st: the sparse stores made 1.35 M
    // of the 27.1 M far page calls, and flat tables to 2^24 for them cost
    // 12 MiB of peak RSS, 26 MiB in a default build).
    const FLAT_IDS: usize = LINK_SPARSE_FLAT_IDS;

    fn new_page() -> Box<Self> {
        // A page is made for a new record, so its records are allocated now.
        Box::new(Self {
            records: Vec::with_capacity(Self::FIRST),
            places: [0; LINK_PAGE_SIZE],
        })
    }

    #[inline(always)]
    fn record(&self, index: usize) -> Option<&V> {
        // Place 0 (no record) wraps to an index past every record.
        self.records
            .get(usize::from(self.places[index % LINK_PAGE_SIZE]).wrapping_sub(1))
    }

    #[inline(always)]
    fn record_or_default(&mut self, index: usize) -> &mut V {
        let at = usize::from(self.places[index % LINK_PAGE_SIZE]).wrapping_sub(1);
        if at < self.records.len() {
            return &mut self.records[at];
        }
        self.push(index, V::default())
    }

    #[inline(always)]
    fn insert_record(&mut self, index: usize, value: V) -> &mut V {
        // A real check: a second record of a key would stay in `records`
        // with no place, and a later `remove_record` could not find the
        // place of the last record. A `DenseLinkPage` and the map replace
        // the record, which breaks nothing. The check reads the place that
        // `push` writes.
        assert!(
            self.places[index % LINK_PAGE_SIZE] == 0,
            "insert_record on a key with a record"
        );
        self.push(index, value)
    }

    fn remove_record(&mut self, index: usize) -> Option<V> {
        let at =
            usize::from(std::mem::take(&mut self.places[index % LINK_PAGE_SIZE])).checked_sub(1)?;
        let value = self.records.swap_remove(at);
        // The last record moved to `at`: its key gets that place.
        let moved = self.records.len() + 1;
        if at + 1 < moved {
            let key = self
                .places
                .iter()
                .position(|&place| usize::from(place) == moved)
                .expect("the place of the last record");
            self.places[key] = (at + 1) as u8;
        }
        Some(value)
    }
}

/// A page table: for each page of `LINK_PAGE_SIZE` keys, the page, or `None`
/// when no key of the page has a record.
type PageTable<P> = Vec<Option<Box<P>>>;

/// Makes the record of a key that has none.
// PERF: out of line, so an inlined `get` stays small; not `#[cold]`, because
// `get` calls it for every new record.
#[inline(never)]
fn new_link_record<V: Default>(cell: &mut Option<V>) -> &mut V {
    cell.insert(V::default())
}

/// Go `core.LinkStore[K, V]`: lazily created per-key link records.
/// Dense keys keep their records in pages (Go `core.PagedLinkStore`,
/// tsgo#4329). Other keys use a hash map. `get` reads an existing record
/// inline and adds a new page out of line.
///
/// A key finds its page in 3 dependent loads (the list of file tables, the
/// table of the file, the page) for a node key, 2 for an arena key. The page
/// kind `P` is set by the store:
/// - `DenseLinkPage` (the default) holds the values in place, so a read is
///   one more load. Each page costs 64 values, used or not, so it suits
///   stores where most keys of a page have a record, of 32 bytes or less.
///   Put a larger value in a `Box` (`LinkStore<Node, Box<V>>`, like the
///   pages of Go `core.PagedLinkStore`, which hold pointers into an arena,
///   core/linkstore.go:46): a page then costs 8 bytes per key, and a read
///   one more load.
/// - `SparseLinkPage` (`SparseLinkStore`) holds only the records that its
///   keys have, of any size: a read is two more loads.
#[derive(Clone, Debug)]
pub struct LinkStore<K: LinkKey, V: Default, P: LinkPage<V> = DenseLinkPage<V>> {
    /// Page table of arena keys: one flat table for the whole arena (for
    /// symbol keys, up to `flat_ids`).
    arena: PageTable<P>,
    /// Page tables of file keys, by file. A store of symbol keys has no
    /// file keys: it keeps the page tables of its blocks here (`far_slot`).
    files: Vec<PageTable<P>>,
    map: FxHashMap<K, V>,
    /// The flat bound of symbol keys (`LinkPage::FLAT_IDS`).
    flat_ids: usize,
}

/// A `LinkStore` of `SparseLinkPage`s, for records that few keys of a page
/// have (lspage1: on VS Code, 7% of the keys of a `type_node_links` page).
// PORT: Go keeps one page kind (`core.PagedLinkStore`); the page kind does
// not change which keys have a record.
pub type SparseLinkStore<K, V> = LinkStore<K, V, SparseLinkPage<V>>;

impl<K: LinkKey, V: Default, P: LinkPage<V>> Default for LinkStore<K, V, P> {
    fn default() -> Self {
        Self {
            arena: Vec::new(),
            files: Vec::new(),
            map: FxHashMap::default(),
            flat_ids: P::FLAT_IDS,
        }
    }
}

impl<K: LinkKey, V: Default, P: LinkPage<V>> LinkStore<K, V, P> {
    /// The page of a key with slots, or `None` when it is absent.
    // PERF: a symbol key inside the flat table reads like an arena key.
    #[inline(always)]
    fn page(&self, slot: LinkSlot) -> Option<&P> {
        let (table, index) = match slot {
            LinkSlot::Arena(index) => (&self.arena, index),
            LinkSlot::Symbol(index) if index / LINK_PAGE_SIZE < self.arena.len() => {
                (&self.arena, index)
            }
            LinkSlot::Symbol(index) => return self.far_page(index),
            LinkSlot::File(file, index) => (self.files.get(file)?, index),
            LinkSlot::Map => return None,
        };
        table.get(index / LINK_PAGE_SIZE)?.as_deref()
    }

    /// `page` of a symbol key past the flat table: its block page, or
    /// `None` when the page is absent or the key belongs in the flat table.
    #[inline(never)]
    fn far_page(&self, index: usize) -> Option<&P> {
        self.far_lookup(index)
    }

    #[inline(always)]
    fn far_lookup(&self, index: usize) -> Option<&P> {
        let (block, index) = far_slot(self.flat_ids, index);
        self.files
            .get(block)?
            .get(index / LINK_PAGE_SIZE)?
            .as_deref()
    }

    /// `page_mut` of a symbol key past the flat table.
    // PERF: the page lookup runs twice, as in `page_mut`, and LLVM merges
    // them. `#[cold]` keeps the callers laid out for flat keys, which most
    // reads are; a build that passes the flat bound pays the call.
    #[cold]
    #[inline(never)]
    fn far_page_mut(&mut self, key: K, index: usize) -> &mut P {
        if self.far_lookup(index).is_none() {
            return self.add_page(key);
        }
        let (block, index) = far_slot(self.flat_ids, index);
        self.files[block][index / LINK_PAGE_SIZE]
            .as_deref_mut()
            .expect("link page")
    }

    /// The page of a key with slots. Adds the page if it is absent.
    // PERF: the page lookup runs twice in the source (a shared lookup, then
    // the mutable one, which the borrow checker needs), but the second one
    // reads the same memory with no store between, so LLVM merges them.
    // A symbol key past the flat table goes to `far_page_mut` first, so
    // `page` takes only its flat arm here and the merge above still holds.
    #[inline(always)]
    fn page_mut(&mut self, key: K, slot: LinkSlot) -> &mut P {
        if let LinkSlot::Symbol(index) = slot
            && index / LINK_PAGE_SIZE >= self.arena.len()
        {
            return self.far_page_mut(key, index);
        }
        if self.page(slot).is_none() {
            return self.add_page(key);
        }
        let (table, index) = match slot {
            LinkSlot::Arena(index) | LinkSlot::Symbol(index) => (&mut self.arena, index),
            LinkSlot::File(file, index) => (&mut self.files[file], index),
            LinkSlot::Map => unreachable!("map keys have no slot"),
        };
        table[index / LINK_PAGE_SIZE]
            .as_deref_mut()
            .expect("link page")
    }

    /// `page_mut` when the page of the key is absent: adds the page (and the
    /// file or block table) first. The key, not its 24-byte `LinkSlot`, is
    /// passed, so it goes in a register.
    #[cold]
    #[inline(never)]
    fn add_page(&mut self, key: K) -> &mut P {
        let (file, index) = match key.link_slot() {
            LinkSlot::Arena(index) => return Self::table_page(&mut self.arena, index),
            LinkSlot::Symbol(index) if index < self.flat_ids => {
                // The flat table stops at `flat_ids`; so does its capacity.
                let pages = index / LINK_PAGE_SIZE + 1;
                if pages > self.arena.capacity() {
                    let capacity =
                        (2 * self.arena.capacity()).clamp(pages, self.flat_ids / LINK_PAGE_SIZE);
                    self.arena.reserve_exact(capacity - self.arena.len());
                }
                return Self::table_page(&mut self.arena, index);
            }
            LinkSlot::Symbol(index) => far_slot(self.flat_ids, index),
            LinkSlot::File(file, index) => (file, index),
            LinkSlot::Map => unreachable!("map keys have no slot"),
        };
        if file >= self.files.len() {
            self.files.resize_with(file + 1, Vec::new);
        }
        Self::table_page(&mut self.files[file], index)
    }

    /// The page of `index` in `table`, added if it is absent.
    fn table_page(table: &mut PageTable<P>, index: usize) -> &mut P {
        let entry = index / LINK_PAGE_SIZE;
        if entry >= table.len() {
            table.resize_with(entry + 1, || None);
        }
        table[entry].get_or_insert_with(P::new_page)
    }

    /// Go `store.Get(key)`: creates the record on first use.
    #[inline]
    pub fn get(&mut self, key: K) -> &mut V {
        let slot = key.link_slot();
        if matches!(slot, LinkSlot::Map) {
            return self.map_get(key);
        }
        self.page_mut(key, slot).record_or_default(slot.index())
    }

    #[cold]
    #[inline(never)]
    fn map_get(&mut self, key: K) -> &mut V {
        self.map.entry(key).or_default()
    }

    /// Go `store.Get(key)` followed by writes to the new record, for a key
    /// that has no record (a symbol or type made just before): adds the
    /// record with `value` and returns it.
    // PERF: an inlined caller builds `value` in its dense page slot, and the
    // default record is not written first.
    #[inline(always)]
    pub fn insert_new(&mut self, key: K, value: V) -> &mut V {
        debug_assert!(!self.has(key), "insert_new on a key with a record");
        let slot = key.link_slot();
        if matches!(slot, LinkSlot::Map) {
            return self.map_insert_new(key, value);
        }
        self.page_mut(key, slot).insert_record(slot.index(), value)
    }

    #[cold]
    #[inline(never)]
    fn map_insert_new(&mut self, key: K, value: V) -> &mut V {
        self.map.entry(key).insert_entry(value).into_mut()
    }

    /// Go `store.Has(key)`.
    #[inline]
    #[must_use]
    pub fn has(&self, key: K) -> bool {
        match key.link_slot() {
            LinkSlot::Map => self.map.contains_key(&key),
            slot => self
                .page(slot)
                .is_some_and(|page| page.record(slot.index()).is_some()),
        }
    }

    /// Go `store.TryGet(key)`.
    #[inline]
    #[must_use]
    pub fn try_get(&self, key: K) -> Option<&V> {
        match key.link_slot() {
            LinkSlot::Map => self.map.get(&key),
            slot => self.page(slot)?.record(slot.index()),
        }
    }

    /// Removes the record of `key` and returns it.
    // PORT: not in Go, whose `core.LinkStore` never deletes. The print
    // scopes of the checker drop the records of freed synthetic nodes.
    pub fn remove(&mut self, key: K) -> Option<V> {
        match key.link_slot() {
            LinkSlot::Map => self.map.remove(&key),
            slot => {
                if !self.has(key) {
                    return None;
                }
                self.page_mut(key, slot).remove_record(slot.index())
            }
        }
    }

    /// True when no key without a slot (a synthetic node, for a `Node` key)
    /// has a record.
    #[must_use]
    pub fn map_is_empty(&self) -> bool {
        self.map.is_empty()
    }
}

// PORT: no Go counterpart. The filter of a symbol table (`Table::filter`)
// never hides an entry: every way to add, remove or rename entries keeps it.
#[cfg(test)]
mod table_filter_tests {
    use super::*;

    #[test]
    fn table_filter_keeps_every_entry_findable() {
        let names = crate::core::Names::for_tests();
        let mut arena = SymbolArena::new(crate::core::TableKey::for_tests());
        let name = |n: usize| names.intern(format!("corefix1_name_{n}").as_str());
        for size in [0, 1, 7, 8, 9, 40, 255, 256, 300] {
            let set = arena.new_table();
            let built =
                arena.push_table_from_entries((0..size).map(|n| (name(n), SymbolId(n as u32 + 1))));
            for n in 0..size {
                arena.set(set, &name(n), SymbolId(n as u32 + 1));
            }
            for n in (0..size).step_by(3) {
                arena.delete(set, &names.intern(names.text(&name(n))));
            }
            for n in 0..size + 50 {
                let expected = if n < size {
                    SymbolId(n as u32 + 1)
                } else {
                    SymbolId::NIL
                };
                assert_eq!(arena.get(built, &name(n)), expected, "built {size} {n}");
                assert_eq!(
                    arena.get(built, &names.intern(names.text(&name(n)))),
                    expected,
                    "built {size} {n}"
                );
                let expected = if n % 3 == 0 { SymbolId::NIL } else { expected };
                assert_eq!(arena.get(set, &name(n)), expected, "set {size} {n}");
                assert_eq!(
                    arena.get(set, &names.intern(names.text(&name(n)))),
                    expected,
                    "set {size} {n}"
                );
            }
            let copy = arena.clone_table(set);
            for n in 0..size {
                assert_eq!(arena.get(copy, &name(n)), arena.get(set, &name(n)));
            }
        }
        // A table made with room for 200 entries grows past its index, and
        // `reserve` grows it again.
        let grown = arena.new_table_with_capacity(200);
        for n in 0..300 {
            arena.set(grown, &name(n), SymbolId(n as u32 + 1));
            if n == 280 {
                arena.reserve(grown, 1000);
            }
        }
        for n in 0..350 {
            let expected = if n < 300 {
                SymbolId(n as u32 + 1)
            } else {
                SymbolId::NIL
            };
            assert_eq!(arena.get(grown, &name(n)), expected, "grown {n}");
            assert_eq!(
                arena.get(grown, &names.intern(names.text(&name(n)))),
                expected,
                "grown {n}"
            );
        }
    }
}

// PORT: no Go counterpart. The pages of `LinkStore` (AST node records step 7).
#[cfg(test)]
mod link_store_tests {
    use super::*;

    // `get` makes a default record, `insert_new` a record with a value, and
    // `has` and `try_get` see only keys with a record: not the other keys of
    // a page, a file or the map. File keys, synthetic (map) keys and arena
    // keys with a boxed value.
    #[test]
    fn link_store_pages_keep_records_by_key() {
        let node = |file: u64, local: u64| Node(file << 32 | local);
        let mut nodes = LinkStore::<Node, u32>::default();
        let a = node(3, 5);
        assert!(!nodes.has(a) && nodes.try_get(a).is_none());
        *nodes.get(a) = 7;
        assert_eq!(nodes.try_get(a), Some(&7));
        assert!(!nodes.has(node(3, 6)), "a key in the same page");
        assert_eq!(*nodes.get(node(3, 6)), 0, "get makes a default record");
        assert!(nodes.has(node(3, 6)));
        assert!(!nodes.has(node(1, 5)), "a key of another file");
        let far = node(0, 64 * 1000 + 1);
        *nodes.insert_new(far, 9) += 1;
        assert_eq!(nodes.try_get(far), Some(&10));
        let synthetic = node(u64::from(u32::MAX) - 1, 5);
        *nodes.get(synthetic) = 4;
        assert_eq!(nodes.try_get(synthetic), Some(&4));
        assert!(!nodes.has(node(u64::from(u32::MAX) - 1, 6)));

        let mut symbols = LinkStore::<SymbolId, Box<[u64; 8]>>::default();
        symbols.get(SymbolId(70))[1] = 2;
        symbols.insert_new(SymbolId(1), Box::new([1; 8]));
        assert_eq!(symbols.try_get(SymbolId(70)).map(|v| v[1]), Some(2));
        assert_eq!(symbols.try_get(SymbolId(1)).map(|v| v[7]), Some(1));
        assert!(!symbols.has(SymbolId(71)) && !symbols.has(SymbolId(64 * 50)));
    }

    // `insert_new` on a key that has a record is a caller bug. A sparse
    // page checks it in a release build too: the second record would have
    // no place (`SparseLinkPage::insert_record`).
    #[test]
    #[should_panic(expected = "on a key with a record")]
    fn sparse_link_store_insert_new_on_a_key_with_a_record_panics() {
        let mut symbols = SparseLinkStore::<SymbolId, u64>::default();
        symbols.insert_new(SymbolId(1), 1);
        symbols.insert_new(SymbolId(1), 2);
    }

    // Symbol keys from the flat bound on keep their records in pages by
    // block: a store with a few far keys has no page table entries for the
    // indexes between them, and every key still finds its own record. Both
    // page kinds, at the dense and the sparse bound.
    #[test]
    fn link_store_far_symbol_keys_use_blocks() {
        for flat_ids in [LINK_FLAT_IDS, LINK_SPARSE_FLAT_IDS] {
            far_symbol_keys_use_blocks::<DenseLinkPage<u64>>(flat_ids);
            far_symbol_keys_use_blocks::<SparseLinkPage<u64>>(flat_ids);
        }
    }

    fn far_symbol_keys_use_blocks<P: LinkPage<u64>>(flat_ids: usize) {
        let mut symbols = LinkStore::<SymbolId, u64, P> {
            flat_ids,
            ..LinkStore::default()
        };
        let flat = flat_ids as u32;
        let block = 1u32 << LINK_BLOCK_SHIFT;
        let keys = [
            SymbolId(5),
            SymbolId(flat - 1),
            SymbolId(flat),
            SymbolId(flat + 70),
            SymbolId(flat + 900 * block + 3),
            SymbolId(u32::MAX - 1),
        ];
        for (n, key) in keys.into_iter().enumerate() {
            assert!(!symbols.has(key) && symbols.try_get(key).is_none());
            *symbols.get(key) = n as u64 + 1;
        }
        *symbols.insert_new(SymbolId(flat + 900 * block + 4), 40) += 2;
        for (n, key) in keys.into_iter().enumerate() {
            assert_eq!(symbols.try_get(key), Some(&(n as u64 + 1)));
            *symbols.get(key) += 10;
            assert_eq!(symbols.try_get(key), Some(&(n as u64 + 11)));
        }
        assert_eq!(symbols.try_get(SymbolId(flat + 900 * block + 4)), Some(&42));
        for absent in [
            6,
            flat - 2,
            flat + 1,
            flat + 64,
            flat + 899 * block,
            u32::MAX - 2,
        ] {
            assert!(!symbols.has(SymbolId(absent)), "{absent}");
        }
        assert_eq!(symbols.arena.len(), flat_ids / LINK_PAGE_SIZE);
        let far_entries: usize = symbols.files.iter().map(Vec::len).sum();
        assert!(far_entries < 3 * (1 << LINK_BLOCK_SHIFT) / LINK_PAGE_SIZE);
    }

    // A sparse page keeps the record of each key that has one, made by `get`
    // or `insert_new` in any order, up to every key of the page. The other
    // keys of the page and of the next pages have none.
    #[test]
    fn sparse_link_pages_keep_records_by_key() {
        let node = |local: u64| Node(2 << 32 | local);
        let mut nodes = SparseLinkStore::<Node, [u32; 5]>::default();
        let order: Vec<u64> = (0..64).map(|n| 64 + n * 37 % 64).collect();
        for (n, &local) in order.iter().enumerate() {
            assert!(order[n..].iter().all(|&later| !nodes.has(node(later))));
            if n % 2 == 0 {
                nodes.get(node(local))[0] = local as u32;
            } else {
                nodes.insert_new(node(local), [local as u32; 5]);
            }
        }
        for &local in &order {
            nodes.get(node(local))[4] += 1;
            let record = nodes.try_get(node(local)).expect("record");
            assert_eq!(record[0], local as u32);
            assert_eq!(
                record[4],
                if local % 2 == 0 { 1 } else { local as u32 + 1 },
                "{local}"
            );
        }
        assert!(!nodes.has(node(63)) && !nodes.has(node(128)));
        assert!(nodes.try_get(node(200)).is_none());
    }

    // `remove` takes the record of a key and leaves the other records of its
    // page, on dense and sparse pages: a sparse page moves its last record
    // into the freed place.
    #[test]
    fn link_store_remove_keeps_the_other_records() {
        let node = |local: u64| Node(2 << 32 | local);
        let mut dense = LinkStore::<Node, u32>::default();
        let mut sparse = SparseLinkStore::<Node, u32>::default();
        for local in 64..72 {
            *dense.get(node(local)) = local as u32;
            *sparse.get(node(local)) = local as u32;
        }
        for local in [66, 71, 64, 66, 200] {
            let want = dense.has(node(local)).then_some(local as u32);
            assert_eq!(dense.remove(node(local)), want, "dense {local}");
            assert_eq!(sparse.remove(node(local)), want, "sparse {local}");
        }
        for local in 64..72 {
            let want = (![64, 66, 71].contains(&local)).then_some(local as u32);
            assert_eq!(dense.try_get(node(local)).copied(), want, "dense {local}");
            assert_eq!(sparse.try_get(node(local)).copied(), want, "sparse {local}");
        }
        *sparse.get(node(66)) = 1;
        assert_eq!(sparse.try_get(node(66)), Some(&1));
        assert_eq!(sparse.try_get(node(70)), Some(&70));
    }
}

// Go panics: the core crate's `panic_value`.
pub use submilli_tsc_core::panic_value::*;

/// Runs `f` and returns the text of the Go panic that it raises. Fails the
/// test when `f` does not panic or raises a plain Rust panic. Tests of the
/// Go `debug.*` sites (`debug`) use it.
#[cfg(test)]
pub(crate) fn go_panic_text(f: impl FnOnce()) -> String {
    let payload = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).expect_err("no panic");
    match payload.downcast::<PanicValue>() {
        Ok(p) => p.message,
        Err(_) => panic!("not a PanicValue"),
    }
}

/// One loaded source file: one per file id. Its block in the `Ast`
/// (`ast/store.rs`) owns it from `publish_file_stores` on; read it with
/// `crate::ast::loaded_file`. Parser data is ready when the file is published. The
/// binder fills the `OnceCell` fields once. The default value is no file
/// (`ast::loaded_file` of an id that names none).
#[derive(Default)]
pub struct LoadedFile {
    /// The `SourceFile` node. Its nodes live in a node store (`ast::store`).
    pub root: Node,
    /// Go `node.Flags` from the parser for each node, indexed by
    /// `NodeId::index()`. It includes the Go parser context flags.
    pub parser_flags: Vec<NodeFlags>,
    /// Go `ast.SourceFile` fields that the parser and program set.
    pub info: crate::ast::SourceFileInfo,
    /// The binder fields of the nodes that are not in their node records
    /// (`ast/store.rs`, `NodeRecord`): set by the install with the records.
    pub node_bind: std::cell::OnceCell<FileNodeBind>,
    pub file_bind: std::cell::OnceCell<FileBindData>,
    pub flow_nodes: std::cell::OnceCell<Vec<FlowNode>>,
}

// Go: core/version.go:8 version
// This is a var so it can be overridden by ldflags.
// PORT: Go release builds set it with `-ldflags -X ...core.version=<v>`
// (Herebyfile.mjs getReleaseBuildFlags). The port has no release build: the
// value is Go's default, as in the pinned reference build.
pub const VERSION: &str = "7.1.0-beta";

// Go: core/version.go:10 Version
pub fn version() -> &'static str {
    VERSION
}

// Go: core/version.go:14 versionMajorMinor
// PORT: a const, so a version with no second '.' stops the build where Go
// panics at start.
const VERSION_MAJOR_MINOR: &str = {
    let bytes = VERSION.as_bytes();
    let mut seen_major = false;
    let mut i = 0;
    loop {
        assert!(i < bytes.len(), "invalid version string");
        if bytes[i] == b'.' {
            if seen_major {
                break;
            }
            seen_major = true;
        }
        i += 1;
    }
    VERSION.split_at(i).0
};

// Go: core/version.go:31 VersionMajorMinor
pub fn version_major_minor() -> &'static str {
    VERSION_MAJOR_MINOR
}

#[cfg(test)]
mod case_writes_tests {
    use super::*;

    // A reset node keeps its holder and the writes covered; a node without
    // both flags is none, whatever its antecedents (a holder: a branch label
    // of two writes), as is a reset node not of two antecedents.
    #[test]
    fn only_a_reset_node_has_the_writes_it_covers() {
        let holder = FlowNodeId(7);
        let node = |flags: FlowFlags, covered: CaseWritesCovered| FlowNode {
            flags,
            antecedents: covered.reset_antecedents(holder),
            ..FlowNode::default()
        };
        let reset = FlowFlags::ASSIGNMENT | FlowFlags::SUBMILLI_CASE_WRITES;
        for covered in [
            CaseWritesCovered::First(0),
            CaseWritesCovered::First(2),
            CaseWritesCovered::All,
        ] {
            assert_eq!(
                CaseWritesCovered::of_reset(&node(reset, covered)),
                Some((holder, covered))
            );
        }
        let first = CaseWritesCovered::First(1);
        for flags in [
            FlowFlags::BRANCH_LABEL,
            FlowFlags::ASSIGNMENT,
            FlowFlags::SUBMILLI_CASE_WRITES,
            FlowFlags::BRANCH_LABEL | FlowFlags::SUBMILLI_CASE_WRITES,
        ] {
            assert_eq!(CaseWritesCovered::of_reset(&node(flags, first)), None);
        }
        let one = FlowNode {
            flags: reset,
            antecedents: vec![holder],
            ..FlowNode::default()
        };
        assert_eq!(CaseWritesCovered::of_reset(&one), None);
    }
}
