//! Synthetic AST nodes: the nodes Go creates with `ast.NodeFactory`.
//!
//! Go factory nodes are ordinary `*ast.Node` values. Here a synthetic node is
//! a `Node` handle whose file index is `SYNTHETIC_NODE_FILE`. Its low 32 bits
//! index the slot list of `Ast::synthetic`, so a handle means nothing without
//! its `Ast`, as a parsed handle does.
//!
//! Each node slot names a `crate::astdata::Node` (kind and `NodeData`) of the
//! arena, so the accessors in `node.rs` and `fields.rs` that match on
//! `NodeData` work on synthetic nodes too. Child ids inside that data are ids
//! in the synthetic id space:
//! - a synthetic child uses its own slot index;
//! - a parsed child (Go shares the pointer) uses an alias slot. `Node::new`
//!   resolves an alias slot to the parsed node, so identity is kept:
//!   `synthetic.name() == parsed_name` is true, like Go pointer equality;
//! - Go `nil` in a field that astdata stores as a required `NodeId` uses slot 0,
//!   which resolves to `Node::NIL`.
//!
//! Go mutates factory nodes after creation (`node.Parent = p`, `node.Loc = l`,
//! `node.Flags |= f`, `node.FlowNodeData().FlowNode = f`,
//! `node.AsX().Symbol = s`). Those fields live in the slot, not in the
//! `crate::astdata::Node`, and `node.rs` reads them through the hooks below.
//!
//! Ownership: the slots, the node data and the factory lists belong to the
//! arena of the `Ast`, so they go with it. Nothing hands out a
//! reference into them that outlives a read. Data is read inside a closure
//! (`with_ast_data`, or the `with_data!` macro in hot code),
//! and a list field through a selector (`list_of!`, `modifiers_of!`). A list
//! of synthetic data is a `SyntheticList` handle (an index), not a pointer,
//! and a text is interned (`synthetic_text`). Only a published store node
//! gives a borrow of its data (`published_ast_node`). An unpublished store node
//! (`ast/store.rs` `OwnedAst`) is read the same way as a synthetic node: in a
//! scope (`with_scoped_ast_node`, `read_scoped_ast_node`), with lists as handles
//! (`ast::StoreList`).
//!
//! Owners: the tables are in chunks, and each chunk has one owner, so a handle
//! stays an index and keeps Go pointer identity while its owner lives. A freed
//! chunk leaves a hole that is never used again: a read of a freed entry
//! panics, and a handle never names another node. The rules:
//! - a new node, a factory list, a list copy and an alias slot belong to the
//!   `Ast`, and live as long as it does;
//! - a data write (`replace_node_data`, and `set_node_modifiers` with its
//!   new list) goes to the owner of the node;
//! - in a print scope (`enter_print_scope`, a to-string call of the
//!   checker), a new node or list of a to-string factory
//!   (`NodeFactory::set_print_owned`) belongs to the print owner. The end of
//!   the call frees them, unless the call is pinned (`pin_print_scope`): then
//!   they go to the `Ast`.
//!
//! PORT: the Go GC frees request garbage at once and checker nodes with
//! their checker. Here they stay until their `Ast` is dropped.
//!
//! PORT: parsed nodes are immutable. The setters panic on a parsed node,
//! except on a node of a ported-parser file that the parser has not finished
//! (`ast/store.rs`). Go code that writes a field of a parsed node needs its
//! own port decision.

use crate::astdata::{BoxedData, NodeData};
use crate::prelude::*;
use std::cell::OnceCell;

/// File index of synthetic nodes. `SYNTHETIC_FLOW_FILE` is `0xffff_ffff`.
pub const SYNTHETIC_NODE_FILE: usize = 0xffff_fffe;

/// Slot 0: Go `nil` stored in a astdata field that has no `Option`.
const NIL_SLOT: u32 = 0;

/// One synthetic slot.
enum Slot {
    /// Go `nil`. Only slot 0.
    Nil,
    /// A parsed node used as a child of a synthetic node.
    Alias(Node),
    /// A node the factory created.
    Node(SyntheticNode),
    /// A node of a to-string call that ended (`exit_print_scope`). A read
    /// panics.
    Freed,
}

/// The mutable Go `NodeBase` fields of a factory node.
struct SyntheticNode {
    /// The astdata node (kind and data): an entry of `SyntheticArena::datas`.
    /// A Go write to a data field or to the kind adds a new entry and moves
    /// the node to it, so a list handle taken before the write still reads
    /// the old list, like a Go `*NodeList` pointer.
    data: u32,
    /// The kind of the astdata node `data`, so a kind read needs no data
    /// lookup (emitast1 F3).
    kind: SyntaxKind,
    /// Go `CompositeBase.facts` (`Node::subtree_facts`; emitast1 F1).
    facts: SlotFacts,
    parent: Node,
    flags: NodeFlags,
    loc: TextRange,
    /// Go `DeclarationData().Symbol`, `FlowNodeData().FlowNode`, ... `None`
    /// until the first write.
    bind: Option<Box<NodeBindData>>,
    /// Go `SyntheticExpression.Type.(*Type)`. Nil for other kinds.
    synthetic_type: TypeId,
    /// The Go `ast.SourceFile` fields of a factory SourceFile. `None` for
    /// other kinds.
    source_file: Option<Box<SyntheticSourceFileData>>,
}

/// The cached `Node::subtree_facts` of a factory node: `COMPUTED` is set
/// once they are cached.
#[derive(Default)]
struct SlotFacts(SubtreeFacts);

/// The Go `ast.SourceFile` fields (other than `Statements` and
/// `EndOfFileToken`, which are in the node data) of a SourceFile that the
/// factory made: `NewSourceFile` sets the first group, `copyFrom` and later
/// Go writes (`result.AsSourceFile().IsDeclarationFile = true`) set the rest.
// PORT: a parsed SourceFile keeps these fields in `SourceFileInfo`. astdata
// node data cannot hold them, so a factory SourceFile keeps them in its slot.
// Go `parseOptions` is kept as its file name and path; the external module
// indicator options are only read by the parser.
#[derive(Clone, Debug, Default)]
pub struct SyntheticSourceFileData {
    // Fields set by NewSourceFile
    pub file_name: Name,
    pub path: String,
    pub text: FileText,

    // Fields set by copyFrom (Go "fields set by parser") and later writes
    pub script_kind: ScriptKind,
    pub is_declaration_file: bool,
    pub uses_uri_style_node_core_modules: Tristate,
    pub imports: Vec<Node>,
    pub module_augmentations: Vec<Node>,
    pub ambient_module_names: Vec<String>,
    pub comment_directives: Vec<CommentDirective>,
    pub pragmas: Vec<Pragma>,
    pub referenced_files: Vec<FileReference>,
    pub type_reference_directives: Vec<FileReference>,
    pub lib_reference_directives: Vec<FileReference>,
    pub external_module_indicator: Node,
}

/// A list of a synthetic arena: a factory list
/// (`new_synthetic_node_list`, `new_synthetic_modifier_list`), or a list
/// field of synthetic node data, which names it by index (astshrink1,
/// `synthetic_list_value`).
#[derive(Clone, Debug)]
pub struct SyntheticListData {
    /// Go `list.Loc` in astdata form.
    pub range: crate::astdata::text::TextRange,
    /// The synthetic-space ids of the nodes (`synthetic_child_id`).
    pub nodes: Vec<crate::astdata::NodeId>,
    /// The astdata missing-list bit (`NodeList::stored_trailing_comma`).
    pub has_trailing_comma: bool,
    /// Go `ModifiersToFlags(nodes)` of a modifier list, 0 for a node list.
    pub flags: crate::astdata::ModifierFlags,
}

/// An entry of the list table of the synthetic arena.
enum OwnList {
    List(SyntheticListData),
    /// A list of a to-string call that ended. A read panics.
    Freed,
}

impl OwnList {
    /// The list; `Err` with the internal error's message for a freed one.
    fn get(&self) -> Result<&SyntheticListData, ArenaError> {
        match self {
            Self::List(l) => Ok(l),
            Self::Freed => Err(ArenaError::PrintFreed),
        }
    }
}

/// Bytes per chunk of `SyntheticArena::slots`, `datas` and `lists`.
// PERF: 14 KiB is jemalloc's largest small size class, and small classes
// pack densely in slabs. A larger chunk is a large allocation, which starts
// at a random cache line offset and so touches one page more (10% for a
// 40 KiB chunk).
const CHUNK_BYTES: usize = 14 * 1024;

/// Slots per chunk of `SyntheticArena::slots`.
const SLOT_CHUNK: usize = CHUNK_BYTES / size_of::<Slot>();
#[allow(clippy::disallowed_macros, reason = "compile-time assertion")]
const _: () = assert!(SLOT_CHUNK >= 128);

/// Cells per chunk of `SyntheticArena::datas`. The `Rc` header is 16 bytes.
const DATA_CHUNK: usize = (CHUNK_BYTES - 16) / size_of::<OnceCell<crate::astdata::Node>>();

/// Lists per chunk of `SyntheticArena::lists`.
const LIST_CHUNK: usize = CHUNK_BYTES / size_of::<OwnList>();

/// A chunk of `SyntheticArena::datas`: cells that fill in order.
type DataChunk = Rc<[OnceCell<crate::astdata::Node>]>;

/// A chunk of `SyntheticArena::slots`: its slots and its owner.
struct SlotChunk {
    owner: OwnerKey,
    slots: Vec<Slot>,
}

/// One table of `SyntheticArena`: its chunks by chunk number. A freed chunk
/// is a hole whose number is never used again, so a read of one of its
/// entries fails (the reader latches an internal error) and a handle never
/// names a second entry.
///
/// edleak3: only the print owner frees chunks (`take_full_print_chunks`), so
/// a run with many to-string calls leaves many holes, and a flat table would
/// keep an empty entry for each. The table keeps the numbers from `base` on in
/// `near`. When most of `near` is empty, `compact` moves `base` up past the
/// empty entries, and the few live chunks below it go to `far`. The `Ast`
/// still fills its open chunk when that chunk went to `far`, so it leaves no
/// partly filled chunk there. The reads of the entries added there go through
/// `far`. No print chunk reaches `far`: every hole is below the open print
/// chunk, and a cut ends just after a hole.
// PORT: Go's GC frees the nodes of an ended call, and nothing names them
// after.
// PERF: a read of `near` is one subtraction more than a read of the flat
// table, and `entry` takes a register copy out for it (followups59); a read
// of `far` is a cold hash lookup. Only a to-string call that filled more than
// one chunk frees any, so a table compacts only when those holes are 3/4 of
// it. Counted with uprobes on the R209 bins (followups59, `--noEmit`):
// Excalidraw compacts the slot table 16 times over its checker threads and
// moves 40 live chunks to `far` (4 times and 28 chunks with
// `--singleThreaded`); VS Code and Sentry never compact.
struct ChunkTable<T> {
    /// Chunk `base + i` at `near[i]`; `None` for a freed chunk.
    near: Vec<Option<T>>,
    base: usize,
    /// The live chunks below `base`.
    far: FxHashMap<usize, T>,
    /// The `Some` entries of `near`.
    live: usize,
    /// The empty entries of `near` when `compact` last found no cut, else
    /// 0. `compact` scans again only when more entries are empty. That is
    /// exact because a table never fills a hole of `near` (`push`).
    no_cut_empty: usize,
}

/// `ChunkTable::compact` runs when `near` has at least this many empty
/// entries, and they are at least 3/4 of it.
const COMPACT_MIN_EMPTY: usize = 1024;

impl<T> ChunkTable<T> {
    fn new() -> Self {
        Self {
            near: Vec::new(),
            base: 0,
            far: FxHashMap::default(),
            live: 0,
            no_cut_empty: 0,
        }
    }

    /// The next chunk number: every number below it is taken.
    fn len(&self) -> usize {
        self.base.saturating_add(self.near.len())
    }

    /// Chunk `c`, or `None` when it is freed or not made.
    #[inline]
    fn get(&self, c: usize) -> Option<&T> {
        let i = c.wrapping_sub(self.base);
        match self.near.get(i) {
            Some(Some(chunk)) => Some(chunk),
            _ => self.far_get(i),
        }
    }

    /// Chunk `c`; `None` when it is freed (`ArenaError::Freed`) or not made.
    // PERF (followups59): for the reads that need the chunk (the pushes).
    // The cold path takes `i`, so the fast path keeps no copy of `c`. R209
    // read through `get(..)`, and a push read its open chunk twice: on the
    // R209 PGO+BOLT tsgo, Excalidraw `--noEmit --singleThreaded` ran 3
    // instructions more per `SyntheticArena::node` call and 13 more per new
    // node than on R208 (callgrind).
    #[inline]
    fn at(&self, c: usize) -> Option<&T> {
        let i = c.wrapping_sub(self.base);
        match self.near.get(i) {
            Some(Some(chunk)) => Some(chunk),
            _ => self.far_get(i),
        }
    }

    /// Entry `index % PER` of chunk `index / PER`, picked by `pick`, for a
    /// table with `PER` entries per chunk. `None` when the chunk is freed or
    /// the entry is not in it.
    // PERF (followups59): `at` for the hottest reads (`slot`, `data`,
    // `own_list`). The cold path takes `index` and picks the entry itself,
    // so the fast path keeps no copy of the chunk number and nothing lives
    // across the call. Plain release builds, callgrind on Excalidraw
    // `--noEmit`: `SyntheticArena::node` runs 25 instructions per call,
    // against 26 on R208 (flat table) and 27 on R209.
    #[inline]
    fn entry<'a, const PER: usize, E: ?Sized>(
        &'a self,
        index: usize,
        pick: impl Fn(&'a T, usize) -> Option<&'a E>,
    ) -> Option<&'a E> {
        // `PER` is a constant above 0: the checked forms fold to the plain
        // ones.
        let (chunk, entry) = (index.checked_div(PER)?, index.checked_rem(PER)?);
        match self.near.get(chunk.wrapping_sub(self.base)) {
            Some(Some(found)) => pick(found, entry),
            _ => self.far_entry::<PER, E>(index, pick),
        }
    }

    /// `entry` in `far`.
    #[cold]
    #[inline(never)]
    fn far_entry<'a, const PER: usize, E: ?Sized>(
        &'a self,
        index: usize,
        pick: impl Fn(&'a T, usize) -> Option<&'a E>,
    ) -> Option<&'a E> {
        pick(
            self.far.get(&index.checked_div(PER)?)?,
            index.checked_rem(PER)?,
        )
    }

    /// The chunk of number `i + base` (wrapping) in `far`.
    #[cold]
    #[inline(never)]
    fn far_get(&self, i: usize) -> Option<&T> {
        self.far.get(&i.wrapping_add(self.base))
    }

    /// `get` to write.
    #[inline]
    fn get_mut(&mut self, c: usize) -> Option<&mut T> {
        match self.near.get_mut(c.wrapping_sub(self.base)) {
            Some(Some(chunk)) => Some(chunk),
            _ => self.far.get_mut(&c),
        }
    }

    /// `at` to write.
    #[inline]
    fn at_mut(&mut self, c: usize) -> Option<&mut T> {
        let base = self.base;
        let i = c.wrapping_sub(base);
        match self.near.get_mut(i) {
            Some(Some(chunk)) => Some(chunk),
            _ => far_at_mut(&mut self.far, i.wrapping_add(base)),
        }
    }

    /// Adds `chunk` as the next number (`len`).
    fn push(&mut self, chunk: T) {
        self.near.push(Some(chunk));
        self.live = self.live.saturating_add(1);
    }

    /// Takes chunk `c` out of the table: its number becomes a hole. Only print
    /// chunks are taken, so the arena never takes one from `far`, but a table
    /// answers for every number, as `get` does.
    fn take(&mut self, c: usize) -> Option<T> {
        match self.near.get_mut(c.wrapping_sub(self.base)) {
            Some(entry) => {
                let chunk = entry.take();
                self.live = self.live.saturating_sub(usize::from(chunk.is_some()));
                chunk
            }
            None => self.far.remove(&c),
        }
    }

    /// The live chunks, with their numbers.
    fn iter(&self) -> impl Iterator<Item = (usize, &T)> {
        let base = self.base;
        self.far.iter().map(|(&c, chunk)| (c, chunk)).chain(
            self.near
                .iter()
                .enumerate()
                .filter_map(move |(i, chunk)| Some((base.saturating_add(i), chunk.as_ref()?))),
        )
    }

    /// Moves `base` up when most of `near` is empty (`COMPACT_MIN_EMPTY`):
    /// to the cut that drops the most empty entries for the live chunks it
    /// moves to `far`, each of which counts as 4 empty entries. When no cut
    /// drops any (live chunks at the front, the holes after them), it does
    /// not scan again until more entries are empty (`no_cut_empty`).
    // PERF (followups59): without that, every free and every outermost
    // print exit scanned all of `near` in 3 tables while the trigger held
    // and no cut was possible.
    fn compact(&mut self) {
        // `live` counts the `Some` entries of `near`, so these do not
        // saturate.
        let empty = self.near.len().saturating_sub(self.live);
        if empty < COMPACT_MIN_EMPTY
            || empty.saturating_mul(4) < self.near.len().saturating_mul(3)
            || empty <= self.no_cut_empty
        {
            return;
        }
        let (mut score, mut best, mut cut) = (0isize, 0isize, 0usize);
        for (i, chunk) in self.near.iter().enumerate() {
            score = score.saturating_add(if chunk.is_some() { -4 } else { 1 });
            if score > best {
                (best, cut) = (score, i.saturating_add(1));
            }
        }
        if cut == 0 {
            self.no_cut_empty = empty;
            return;
        }
        self.no_cut_empty = 0;
        let base = self.base;
        let mut near = std::mem::take(&mut self.near).into_iter();
        for (i, chunk) in near.by_ref().take(cut).enumerate() {
            if let Some(chunk) = chunk {
                self.far.insert(base.saturating_add(i), chunk);
                self.live = self.live.saturating_sub(1);
            }
        }
        self.near = near.collect();
        self.base = self.base.saturating_add(cut);
    }
}

/// `ChunkTable::at_mut` in `far`: chunk `c`, `None` when it is freed.
#[cold]
#[inline(never)]
fn far_at_mut<T>(far: &mut FxHashMap<usize, T>, c: usize) -> Option<&mut T> {
    far.get_mut(&c)
}

/// A broken invariant of an arena access. `latched` reports it as the
/// program's internal error, with `ArenaError::message`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArenaError {
    /// A read of an entry whose chunk was freed: a full chunk of the print
    /// owner (`take_full_print_chunks`), or of an entry never made.
    Freed,
    /// A read of an entry of a to-string call that ended (`Slot::Freed`,
    /// `OwnList::Freed`; see `exit_print_scope`).
    PrintFreed,
    /// A node read of a synthetic slot that holds no node (the nil slot or
    /// an alias slot).
    NotANode,
    /// A synthetic entry past the `u32` ids.
    IdsExhausted,
    /// The nil slot is not slot 0 of the arena.
    NilSlotNotFirst,
    /// A synthetic node data entry is filled twice.
    FilledTwice,
    /// A slot of a kind its read does not take.
    SlotKind,
}

impl ArenaError {
    /// The text of the internal error.
    const fn message(self) -> &'static str {
        match self {
            Self::Freed => "a synthetic entry of a freed print chunk is read",
            Self::PrintFreed => "a synthetic node of a to-string call that ended is read",
            Self::NotANode => "synthetic handle does not name a node slot",
            Self::IdsExhausted => "synthetic entry ids exhausted",
            Self::NilSlotNotFirst => "the nil slot is not slot 0",
            Self::FilledTwice => "synthetic node data entry is filled twice",
            Self::SlotKind => "synthetic slot kind",
        }
    }
}

/// The list index that names no list: what a list push gives after
/// `ArenaError::IdsExhausted` (its reads latch too).
const NO_LIST: u32 = u32::MAX;

/// The owner of an arena chunk (see "Owners" in the module comment).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OwnerKey {
    /// The `Ast`. Its chunks go with the arena.
    Ast,
    /// The nodes and lists that a to-string factory makes in a print scope
    /// (`enter_print_scope`). Its entries are freed when their call ends.
    Print,
}

/// The chunk numbers of one owner, oldest first. New entries of the owner
/// fill the last chunk of each table until it is full.
#[derive(Default)]
struct OwnerChunks {
    slots: Vec<u32>,
    datas: Vec<u32>,
    /// The number of filled cells in the last chunk of `datas`.
    data_fill: u32,
    lists: Vec<u32>,
}

/// The synthetic nodes of one `Ast` (`Ast::synthetic`). Each table is a list
/// of chunks, and each chunk has one owner. Entry `i` of a table with `N` entries per
/// chunk is entry `i % N` of chunk `i / N`. A freed chunk is a hole
/// (`ChunkTable`). Chunk numbers only grow, so an index never names a
/// second entry.
pub(crate) struct SyntheticArena {
    /// Node slots, in chunks of `SLOT_CHUNK`, with the owner of each chunk.
    slots: ChunkTable<SlotChunk>,
    /// Alias slot of each parsed node, so one parsed node gets one slot.
    aliases: FxHashMap<Node, u32>,
    /// The astdata nodes of the node slots (see `SyntheticNode::data`), in
    /// chunks of `DATA_CHUNK`. A read holds the chunk of its node (an `Rc`),
    /// so it can hold the node while the arena is not borrowed, even when
    /// its chunk leaves the table meanwhile. A new node fills the next
    /// cell (`OnceCell::set` needs no `&mut`), so it can be added while such
    /// a read runs.
    // PERF: one allocation per chunk. An `Rc` per node made each 40-byte
    // node a 64-byte allocation plus an 8-byte pointer (typesyms on
    // effect: +16% peak memory).
    datas: ChunkTable<DataChunk>,
    /// Factory lists (`SyntheticList`), in chunks of `LIST_CHUNK`. A
    /// chunk never grows past its capacity, so a list keeps its address
    /// (`synthetic_list_ptr`).
    lists: ChunkTable<Vec<OwnList>>,
    /// The chunks of `OwnerKey::Ast`.
    own: OwnerChunks,
    /// The number of slots made, freed or not.
    slots_made: usize,
    /// The chunks of `OwnerKey::Print` and the open print scopes.
    print: PrintState,
    /// The last id that `next_auto_generate_id` gave (Go `nextAutoGenerateId`).
    auto_generate_id: u32,
}

/// The print owner of an arena (`enter_print_scope`).
#[derive(Default)]
struct PrintState {
    chunks: OwnerChunks,
    /// Open print scopes. Only the outermost frees.
    depth: u32,
    /// The open call keeps its nodes (`pin_print_scope`).
    pinned: bool,
    /// When the outermost scope opened: the index in `chunks.slots` and the
    /// filled slots of that chunk.
    start: (usize, usize),
    /// The same for `chunks.datas` (filled cells) and `chunks.lists`.
    data_start: (usize, usize),
    list_start: (usize, usize),
}

impl SyntheticArena {
    /// An arena with no entry. The nil slot (slot 0) comes with the first
    /// slot (`push_slot`), but counts as made from the start
    /// (`slots_made`).
    pub(crate) fn new() -> Self {
        Self {
            slots: ChunkTable::new(),
            aliases: FxHashMap::default(),
            datas: ChunkTable::new(),
            lists: ChunkTable::new(),
            own: OwnerChunks::default(),
            slots_made: 1,
            print: PrintState::default(),
            auto_generate_id: 0,
        }
    }

    /// Adds the nil slot to an arena with no slot. `Err` when it cannot.
    fn ensure_nil_slot(&mut self) -> Result<(), ArenaError> {
        if self.slots.len() == 0 {
            return self.add_nil_slot();
        }
        Ok(())
    }

    #[cold]
    #[inline(never)]
    fn add_nil_slot(&mut self) -> Result<(), ArenaError> {
        // The first slot of an arena with no slot is slot 0.
        match self.push_slot_in(OwnerKey::Ast, Slot::Nil)? {
            NIL_SLOT => Ok(()),
            _ => Err(ArenaError::NilSlotNotFirst),
        }
    }

    /// The owner of a new node or list: the print owner for a to-string
    /// factory (`print`) in a print scope, else the `Ast`.
    #[inline]
    fn owner_for(&self, print: bool) -> OwnerKey {
        if print && self.print.depth > 0 {
            return OwnerKey::Print;
        }
        OwnerKey::Ast
    }

    /// `ChunkTable::compact` of each table, after a free.
    fn compact(&mut self) {
        self.slots.compact();
        self.datas.compact();
        self.lists.compact();
    }

    /// Slot `index`; `Err` when its chunk was freed or it was never made.
    #[inline]
    fn slot(&self, index: usize) -> Result<&Slot, ArenaError> {
        self.slots
            .entry::<SLOT_CHUNK, _>(index, |chunk, i| chunk.slots.get(i))
            .ok_or(ArenaError::Freed)
    }

    /// `slot` to write.
    fn slot_mut(&mut self, index: usize) -> Result<&mut Slot, ArenaError> {
        self.slots
            .at_mut(index / SLOT_CHUNK)
            .and_then(|chunk| chunk.slots.get_mut(index % SLOT_CHUNK))
            .ok_or(ArenaError::Freed)
    }

    /// The owner of slot `index`; `Err` when it was freed.
    fn slot_owner(&self, index: usize) -> Result<OwnerKey, ArenaError> {
        Ok(self
            .slots
            .at(index / SLOT_CHUNK)
            .ok_or(ArenaError::Freed)?
            .owner)
    }

    /// Adds a slot of `owner` and returns its index.
    fn push_slot(&mut self, owner: OwnerKey, slot: Slot) -> Result<u32, ArenaError> {
        self.ensure_nil_slot()?;
        self.slots_made = self.slots_made.saturating_add(1);
        self.push_slot_in(owner, slot)
    }

    /// `push_slot` in an arena that has the nil slot (or for the nil slot).
    fn push_slot_in(&mut self, owner: OwnerKey, slot: Slot) -> Result<u32, ArenaError> {
        let Self {
            slots, own, print, ..
        } = self;
        let chunks = owner_chunks(own, &mut print.chunks, owner);
        push_slot_into(slots, chunks, owner, slot)
    }

    /// Adds the data entry and the node slot of a new node of `owner`
    /// (`alloc_synthetic_node`) and returns the slot index. `slot` makes the
    /// slot from the data index.
    fn push_node(
        &mut self,
        owner: OwnerKey,
        node: crate::astdata::Node,
        slot: impl FnOnce(u32) -> Slot,
    ) -> Result<u32, ArenaError> {
        self.ensure_nil_slot()?;
        self.slots_made = self.slots_made.saturating_add(1);
        let Self {
            slots,
            datas,
            own,
            print,
            ..
        } = self;
        let chunks = owner_chunks(own, &mut print.chunks, owner);
        let data = push_data_into(datas, chunks, node)?;
        push_slot_into(slots, chunks, owner, slot(data))
    }

    /// The astdata node of data entry `index`; `Err` when its chunk was
    /// freed or it is not filled.
    #[inline]
    fn data(&self, index: u32) -> Result<&crate::astdata::Node, ArenaError> {
        self.datas
            .entry::<DATA_CHUNK, _>(index as usize, |chunk, i| chunk.get(i)?.get())
            .ok_or(ArenaError::Freed)
    }

    /// Adds a data entry of `owner` and returns its index.
    fn push_data(
        &mut self,
        owner: OwnerKey,
        node: crate::astdata::Node,
    ) -> Result<u32, ArenaError> {
        let Self {
            datas, own, print, ..
        } = self;
        let chunks = owner_chunks(own, &mut print.chunks, owner);
        push_data_into(datas, chunks, node)
    }

    /// The factory list of entry `index`; `Err` when its chunk was freed.
    #[inline]
    fn own_list(&self, index: u32) -> Result<&OwnList, ArenaError> {
        self.lists
            .entry::<LIST_CHUNK, _>(index as usize, |chunk, i| chunk.get(i))
            .ok_or(ArenaError::Freed)
    }

    /// Adds a factory list of `owner` and returns its index.
    fn push_list(&mut self, owner: OwnerKey, list: OwnList) -> Result<u32, ArenaError> {
        let Self {
            lists, own, print, ..
        } = self;
        let chunks = owner_chunks(own, &mut print.chunks, owner);
        // PERF (followups59): one table read for the open chunk, as in
        // `push_slot_into`.
        if let Some(&c) = chunks.lists.last()
            && let Some(chunk) = lists.at_mut(c as usize)
            && chunk.len() < LIST_CHUNK
        {
            let index = entry_id(c, LIST_CHUNK, chunk.len())?;
            chunk.push(list);
            return Ok(index);
        }
        let c = new_chunk_number(lists.len(), LIST_CHUNK)?;
        let mut chunk = Vec::with_capacity(LIST_CHUNK);
        chunk.push(list);
        lists.push(chunk);
        chunks.lists.push(c);
        entry_id(c, LIST_CHUNK, 0)
    }

    /// The node slot of synthetic handle `n`; `Err` with the internal
    /// error's message for any other slot.
    // PERF: emitast1. Out of line, as before: inlined at every synthetic
    // field read, it made `tsgo -p` effect check (16 threads) 0.9% to
    // 1.5% slower on mini-743d with the same instruction count (runs t3,
    // t5, t6); out of line it is +0.15% there, with the same emit gain.
    #[inline(never)]
    fn node(&self, n: Node) -> Result<&SyntheticNode, ArenaError> {
        self.node_inline(n)
    }

    /// `node`, inlined: for the few readers that the emit transforms call
    /// for each node they visit (`synthetic_kind`, `with_node`,
    /// `synthetic_ast_node`, `synthetic_list_of`). Each has one copy, so
    /// this adds no code at the field read sites.
    // PERF: synthread1. uprobes on R237, VS Code `--singleThreaded` with
    // emit: 124M `node` calls more than with `--noEmit` (40M for `kind`,
    // 32M for node data, 17M for `loc`).
    #[inline(always)]
    fn node_inline(&self, n: Node) -> Result<&SyntheticNode, ArenaError> {
        match self.slot(slot_index(n))? {
            Slot::Node(s) => Ok(s),
            Slot::Freed => Err(ArenaError::PrintFreed),
            Slot::Nil | Slot::Alias(_) => Err(ArenaError::NotANode),
        }
    }

    /// The Go node that synthetic-space id `index` stands for; `Err` for a
    /// freed slot.
    // PERF: synthread1. Inlined into its few callers (`resolve_synthetic_id`,
    // which `Node::new_slow` calls for each child id of factory data, and
    // the list reads): out of line it was one more call per child id.
    #[inline(always)]
    fn resolve(&self, index: usize) -> Result<Node, ArenaError> {
        // The nil id, also in an arena with no slot yet.
        if index == NIL_SLOT as usize {
            return Ok(Node::NIL);
        }
        match self.slot(index)? {
            Slot::Nil => Ok(Node::NIL),
            Slot::Alias(target) => Ok(*target),
            Slot::Node(_) => u32::try_from(index)
                .map(handle)
                .map_err(|_| ArenaError::Freed),
            Slot::Freed => Err(ArenaError::PrintFreed),
        }
    }

    /// The list that `list` names; `Err` for a freed one.
    fn list(&self, list: SyntheticList) -> Result<&SyntheticListData, ArenaError> {
        self.own_list(list.index)?.get()
    }
}

/// The number of a new chunk of a table that has `len` chunks with
/// `per_chunk` entries each. Entry ids are `u32` and are not used again, so an
/// `Ast` that makes about 4 billion entries of one kind runs out of them:
/// `Err(ArenaError::IdsExhausted)`.
fn new_chunk_number(len: usize, per_chunk: usize) -> Result<u32, ArenaError> {
    let fits = len
        .checked_add(1)
        .and_then(|chunks| chunks.checked_mul(per_chunk))
        .is_some_and(|entries| entries < u32::MAX as usize);
    match u32::try_from(len) {
        Ok(c) if fits => Ok(c),
        _ => Err(ArenaError::IdsExhausted),
    }
}

/// The id of entry `entry` of chunk `c` of a table with `per_chunk` entries
/// per chunk. `new_chunk_number` keeps every id of a chunk below `u32::MAX`.
fn entry_id(c: u32, per_chunk: usize, entry: usize) -> Result<u32, ArenaError> {
    (c as usize)
        .checked_mul(per_chunk)
        .and_then(|first| first.checked_add(entry))
        .and_then(|id| u32::try_from(id).ok())
        .ok_or(ArenaError::IdsExhausted)
}

/// The chunks of `owner`, from the owner fields of an arena, so the caller can
/// still borrow its tables.
fn owner_chunks<'a>(
    own: &'a mut OwnerChunks,
    print: &'a mut OwnerChunks,
    owner: OwnerKey,
) -> &'a mut OwnerChunks {
    match owner {
        OwnerKey::Ast => own,
        OwnerKey::Print => print,
    }
}

/// `SyntheticArena::push_slot_in` on the arena tables: `chunks` are the
/// chunks of `owner`.
fn push_slot_into(
    slots: &mut ChunkTable<SlotChunk>,
    chunks: &mut OwnerChunks,
    owner: OwnerKey,
    slot: Slot,
) -> Result<u32, ArenaError> {
    // PERF (followups59): one table read for the open chunk. R209 read it
    // twice (its length, then the push), each read with a `far` path.
    if let Some(&c) = chunks.slots.last()
        && let Some(chunk) = slots.at_mut(c as usize)
        && chunk.slots.len() < SLOT_CHUNK
    {
        let index = entry_id(c, SLOT_CHUNK, chunk.slots.len())?;
        chunk.slots.push(slot);
        return Ok(index);
    }
    let c = new_chunk_number(slots.len(), SLOT_CHUNK)?;
    let mut chunk = Vec::with_capacity(SLOT_CHUNK);
    chunk.push(slot);
    slots.push(SlotChunk {
        owner,
        slots: chunk,
    });
    chunks.slots.push(c);
    entry_id(c, SLOT_CHUNK, 0)
}

/// `SyntheticArena::push_data` on the arena tables: `chunks` are the chunks
/// of the owner.
fn push_data_into(
    datas: &mut ChunkTable<DataChunk>,
    chunks: &mut OwnerChunks,
    node: crate::astdata::Node,
) -> Result<u32, ArenaError> {
    let fill = chunks.data_fill;
    let open = chunks
        .datas
        .last()
        .copied()
        .filter(|_| (fill as usize) < DATA_CHUNK);
    let (c, cell) = match open {
        Some(c) => (c, fill),
        None => {
            let c = new_chunk_number(datas.len(), DATA_CHUNK)?;
            datas.push(empty_data_chunk());
            chunks.datas.push(c);
            (c, 0)
        }
    };
    let id = entry_id(c, DATA_CHUNK, cell as usize)?;
    // A cell below `DATA_CHUNK`, so this does not wrap.
    chunks.data_fill = cell.wrapping_add(1);
    let filled = datas
        .at(c as usize)
        .and_then(|chunk| chunk.get(cell as usize))
        .is_some_and(|slot| slot.set(node).is_ok());
    if !filled {
        return Err(ArenaError::FilledTwice);
    }
    Ok(id)
}

/// A chunk of `SyntheticArena::datas` with no filled cell.
fn empty_data_chunk() -> DataChunk {
    (0..DATA_CHUNK).map(|_| OnceCell::new()).collect()
}

static EMPTY_BIND: NodeBindData = NodeBindData {
    symbol: SymbolId::NIL,
    local_symbol: SymbolId::NIL,
    locals: SymbolTable::NIL,
    next_container: Node::NIL,
    flow_node: FlowNodeId::NIL,
    end_flow_node: FlowNodeId::NIL,
    return_flow_node: FlowNodeId::NIL,
    added_flags: NodeFlags::NONE,
};

/// Go `nextAutoGenerateId.Add(1)`, for the generated names of `ast`.
pub(crate) fn next_auto_generate_id(ast: &Ast) -> u32 {
    let Some(mut a) = arena_mut(ast) else {
        return 0;
    };
    a.auto_generate_id = a.auto_generate_id.wrapping_add(1);
    a.auto_generate_id
}

/// The arena of `ast`, for a read. `None`, with an internal error latched,
/// while a write holds it.
#[inline]
fn arena(ast: &Ast) -> Option<std::cell::Ref<'_, SyntheticArena>> {
    let arena = ast.synthetic.try_borrow().ok();
    if arena.is_none() {
        ast.fail("the synthetic arena is read while it is written");
    }
    arena
}

/// The arena of `ast`, for a write. `None`, with an internal error latched,
/// while another access holds it.
#[inline]
fn arena_mut(ast: &Ast) -> Option<std::cell::RefMut<'_, SyntheticArena>> {
    let arena = ast.synthetic.try_borrow_mut().ok();
    if arena.is_none() {
        ast.fail("the synthetic arena is written while it is held");
    }
    arena
}

/// The value of an arena access, or `None` with its internal error latched.
#[inline]
fn latched<T>(ast: &Ast, result: Result<T, ArenaError>) -> Option<T> {
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            ast.fail(error.message());
            None
        }
    }
}

// ──────────────────────────────────────────────────────────────────────
// Print scopes (Go `getNodeBuilder` release: `Factory.ReleaseArenas`)
// ──────────────────────────────────────────────────────────────────────

/// Opens a print scope, for a to-string call of the checker
/// (Go `getNodeBuilder`, whose callers defer its `release`). While a scope
/// is open, the new nodes and lists of a to-string factory
/// (`NodeFactory::set_print_owned`) belong to the print owner. A nested
/// call joins the outermost scope. `exit_print_scope` closes it.
// PORT: Go `release` (`Factory.ReleaseArenas`) only drops the factory's
// arena slices, and the GC frees the nodes that nothing reaches. Here the end
// of the outermost scope frees the nodes of the call at once, unless a cache
// that a later call reads keeps one of them (`pin_print_scope`).
pub fn enter_print_scope(ast: &Ast) {
    if let Some(mut a) = arena_mut(ast) {
        let opened = a.open_print_scope();
        drop(a);
        latched(ast, opened);
    }
}

/// Keeps the nodes of the open print call: a cache that a later call reads
/// (the node builder's serialized types under an enclosing declaration)
/// stored one of them, or the call returns one. Does nothing outside a print
/// scope.
pub fn pin_print_scope(ast: &Ast) {
    let Some(mut a) = arena_mut(ast) else {
        return;
    };
    if a.print.depth > 0 {
        a.print.pinned = true;
    }
}

/// True when `n` is a node of the print owner: a node of the open print
/// call.
#[must_use]
pub fn is_print_node(ast: &Ast, n: Node) -> bool {
    is_synthetic_node(n)
        && arena(ast).is_some_and(|a| {
            a.slots
                .get(slot_index(n) / SLOT_CHUNK)
                .is_some_and(|chunk| chunk.owner == OwnerKey::Print)
        })
}

/// True when `n` is a node in the slot index ranges of an ended print call
/// (`exit_print_scope`).
#[must_use]
pub fn in_print_ranges(ranges: &[(u32, u32)], n: Node) -> bool {
    if !is_synthetic_node(n) {
        return false;
    }
    let i = slot_word(n);
    ranges.iter().any(|&(lo, hi)| (lo..hi).contains(&i))
}

/// The handles of the nodes in the slot index ranges of an ended print call
/// (`exit_print_scope`).
pub fn print_range_nodes(ranges: &[(u32, u32)]) -> impl Iterator<Item = Node> + '_ {
    ranges.iter().flat_map(|&(lo, hi)| (lo..hi).map(handle))
}

/// Closes a print scope (`enter_print_scope`). At the end of the outermost
/// scope of a call that is not pinned, it frees the entries of the call:
/// their slots become `Slot::Freed`, their lists `OwnList::Freed` and their
/// data cells empty, so a later read panics. The print chunks that are full
/// go. It returns the slot index ranges `[lo, hi)` of the freed nodes, so
/// the caller drops their side data (emit records, idToSymbol entries). The
/// chunks of a pinned call go to the `Ast` and live on, as before
/// print scopes. During a panic it frees nothing (as for a pinned call).
/// Returns `None` when it frees nothing.
pub fn exit_print_scope(ast: &Ast) -> Option<Vec<(u32, u32)>> {
    let panicking = std::thread::panicking();
    let closed = arena_mut(ast)?.close_print_scope(panicking);
    // The payloads drop after the arena borrow ends.
    let (ranges, freed) = latched(ast, closed)?;
    drop(freed);
    ranges
}

impl SyntheticArena {
    /// `enter_print_scope`. `Err` when the open print chunk is freed.
    fn open_print_scope(&mut self) -> Result<(), ArenaError> {
        let SyntheticArena {
            slots,
            lists,
            print,
            ..
        } = self;
        print.depth = print.depth.saturating_add(1);
        if print.depth > 1 {
            return Ok(());
        }
        print.pinned = false;
        // (the index in the chunk list of the chunk that the next entry
        // goes to, the filled entries of that chunk).
        let next = |chunks: &[u32], fill: Option<usize>, per_chunk: usize| match fill {
            Some(fill) if fill < per_chunk => (chunks.len().saturating_sub(1), fill),
            _ => (chunks.len(), 0),
        };
        let c = &print.chunks;
        let slot_fill = match c.slots.last() {
            Some(&last) => Some(
                slots
                    .at(last as usize)
                    .ok_or(ArenaError::Freed)?
                    .slots
                    .len(),
            ),
            None => None,
        };
        let list_fill = match c.lists.last() {
            Some(&last) => Some(lists.at(last as usize).ok_or(ArenaError::Freed)?.len()),
            None => None,
        };
        print.start = next(&c.slots, slot_fill, SLOT_CHUNK);
        print.data_start = next(
            &c.datas,
            c.datas.last().map(|_| c.data_fill as usize),
            DATA_CHUNK,
        );
        print.list_start = next(&c.lists, list_fill, LIST_CHUNK);
        Ok(())
    }

    /// `exit_print_scope`: the ranges that it returns, and the chunks that
    /// the call freed, to drop after the arena borrow ends.
    /// `exit_print_scope`: the ranges that it returns, and the chunks that
    /// the call freed, to drop after the arena borrow ends. `Err` when a
    /// print chunk is freed before its call ended.
    fn close_print_scope(
        &mut self,
        panicking: bool,
    ) -> Result<(Option<Vec<(u32, u32)>>, Option<FreedChunks>), ArenaError> {
        // An exit with no open scope closes nothing.
        if self.print.depth == 0 {
            return Ok((None, None));
        }
        self.print.depth = self.print.depth.saturating_sub(1);
        if self.print.depth > 0 {
            return Ok((None, None));
        }
        if std::mem::take(&mut self.print.pinned) || panicking {
            self.adopt_print_chunks()?;
            return Ok((None, None));
        }
        let ranges = self.print_call_ranges()?;
        let SyntheticArena {
            slots,
            datas,
            lists,
            print,
            ..
        } = self;
        clear_print_call(print, slots, datas, lists, &ranges)?;
        let freed = take_full_print_chunks(&mut print.chunks, slots, datas, lists);
        // PERF (followups59): most calls free no chunk, and then no table
        // has a new hole.
        if !(freed.0.is_empty() && freed.1.is_empty() && freed.2.is_empty()) {
            self.compact();
        }
        Ok((Some(ranges), Some(freed)))
    }

    /// The slot index ranges of the open print call: from `print.start` to
    /// the end of each print slot chunk.
    fn print_call_ranges(&self) -> Result<Vec<(u32, u32)>, ArenaError> {
        let (first, filled) = self.print.start;
        let mut ranges = Vec::new();
        for (i, &c) in self.print.chunks.slots.iter().enumerate().skip(first) {
            let len = self
                .slots
                .at(c as usize)
                .ok_or(ArenaError::Freed)?
                .slots
                .len();
            let lo = if i == first { filled } else { 0 };
            if len > lo {
                ranges.push((entry_id(c, SLOT_CHUNK, lo)?, entry_id(c, SLOT_CHUNK, len)?));
            }
        }
        Ok(ranges)
    }

    /// Gives all print chunks to the `Ast`, before the chunk that it fills
    /// now, so it keeps filling that one. The next print call starts new
    /// chunks.
    fn adopt_print_chunks(&mut self) -> Result<(), ArenaError> {
        let chunks = std::mem::take(&mut self.print.chunks);
        for &c in &chunks.slots {
            self.slots
                .at_mut(c as usize)
                .ok_or(ArenaError::Freed)?
                .owner = OwnerKey::Ast;
        }
        let target = &mut self.own;
        /// `src` into `dst` before its last entry.
        fn put(dst: &mut Vec<u32>, src: Vec<u32>) {
            let last = dst.pop();
            dst.extend(src);
            dst.extend(last);
        }
        if target.datas.is_empty() {
            target.data_fill = chunks.data_fill;
        }
        put(&mut target.slots, chunks.slots);
        put(&mut target.datas, chunks.datas);
        put(&mut target.lists, chunks.lists);
        Ok(())
    }
}

/// Frees in place the entries of the ended print call (`ranges`: its slot
/// ranges) that are in the last print chunk of each table, the chunk that
/// the next call fills. Its slots become `Slot::Freed`, its lists
/// `OwnList::Freed`, and its data cells are emptied (their payloads are
/// freed now, while they are hot). `take_full_print_chunks` takes the other
/// chunks whole.
fn clear_print_call(
    print: &PrintState,
    slots: &mut ChunkTable<SlotChunk>,
    datas: &mut ChunkTable<DataChunk>,
    lists: &mut ChunkTable<Vec<OwnList>>,
    ranges: &[(u32, u32)],
) -> Result<(), ArenaError> {
    let c = &print.chunks;
    if let (Some(&last), Some(&(lo, hi))) = (c.slots.last(), ranges.last())
        && lo as usize / SLOT_CHUNK == last as usize
    {
        let chunk = &mut slots.at_mut(last as usize).ok_or(ArenaError::Freed)?.slots;
        // The range is in this chunk: its entries from `lo % SLOT_CHUNK` on.
        let count = hi.saturating_sub(lo) as usize;
        for slot in chunk.iter_mut().skip(lo as usize % SLOT_CHUNK).take(count) {
            *slot = Slot::Freed;
        }
    }
    // The filled entries of the call in the last chunk of a table: from its
    // start when the call started in that chunk, else from 0.
    // `None` when the call put no entry in the table.
    let call_from = |(first, filled): (usize, usize), chunk_count: usize| {
        if first >= chunk_count {
            None
        } else if first.saturating_add(1) == chunk_count {
            Some(filled)
        } else {
            Some(0)
        }
    };
    if let Some(&last) = c.datas.last()
        && let Some(lo) = call_from(print.data_start, c.datas.len())
        // A read that still holds the chunk (none at a call end) keeps it.
        && let Some(cells) = datas.get_mut(last as usize).and_then(Rc::get_mut)
    {
        let end = (c.data_fill as usize).max(lo);
        for cell in cells.iter_mut().take(end).skip(lo) {
            drop(cell.take());
        }
    }
    if let Some(&last) = c.lists.last()
        && let Some(lo) = call_from(print.list_start, c.lists.len())
    {
        let chunk = lists.at_mut(last as usize).ok_or(ArenaError::Freed)?;
        for list in chunk.iter_mut().skip(lo) {
            *list = OwnList::Freed;
        }
    }
    Ok(())
}

/// Chunks that `take_full_print_chunks` took out of the tables.
type FreedChunks = (
    Vec<Option<SlotChunk>>,
    Vec<Option<DataChunk>>,
    Vec<Option<Vec<OwnList>>>,
);

/// Takes all print chunks but the last of each table out of the tables (the
/// holes stay `None`, so a read of their entries panics). Each of them is
/// full (a push fills the open chunk of its owner), and every call that put
/// entries in it has ended.
fn take_full_print_chunks(
    chunks: &mut OwnerChunks,
    slots: &mut ChunkTable<SlotChunk>,
    datas: &mut ChunkTable<DataChunk>,
    lists: &mut ChunkTable<Vec<OwnList>>,
) -> FreedChunks {
    fn all_but_last(v: &mut Vec<u32>) -> Vec<u32> {
        let last = v.pop();
        let full = std::mem::take(v);
        v.extend(last);
        full
    }
    (
        all_but_last(&mut chunks.slots)
            .into_iter()
            .map(|c| slots.take(c as usize))
            .collect(),
        all_but_last(&mut chunks.datas)
            .into_iter()
            .map(|c| datas.take(c as usize))
            .collect(),
        all_but_last(&mut chunks.lists)
            .into_iter()
            .map(|c| lists.take(c as usize))
            .collect(),
    )
}

/// The number of synthetic slots of `ast` made, freed or not. Work that must
/// not make synthetic nodes compares it before and after.
#[must_use]
pub fn synthetic_slot_count(ast: &Ast) -> usize {
    arena(ast).map_or(0, |a| a.slots_made)
}

/// The number of synthetic slots of `ast` in chunks that are not freed.
#[must_use]
pub fn synthetic_live_slot_count(ast: &Ast) -> usize {
    arena(ast).map_or(0, |a| {
        a.slots.iter().fold(0, |live: usize, (_, chunk)| {
            live.saturating_add(chunk.slots.len())
        })
    })
}

/// A handle on the data chunk of synthetic node `n`, which lives as long as
/// its chunk stays in the arena, for tests of its drop.
#[cfg(any(test, feature = "test-support"))]
pub fn data_chunk_of(ast: &Ast, n: Node) -> std::rc::Weak<[OnceCell<crate::astdata::Node>]> {
    // A node with no data gives a handle on a chunk that is gone.
    let chunk = synthetic_ast_node(ast, n).map_or_else(|| Rc::from(Vec::new()), |held| held.chunk);
    Rc::downgrade(&chunk)
}

/// The handle of slot `index`. Does not resolve aliases.
const fn handle(index: u32) -> Node {
    Node(((SYNTHETIC_NODE_FILE as u64) << 32) | (index as u64 + 1))
}

/// The slot word of a synthetic handle: its low half less one, `u32::MAX`
/// (no slot) for a handle with a low half of 0.
fn slot_word(n: Node) -> u32 {
    let [b0, b1, b2, b3, ..] = n.0.to_le_bytes();
    u32::from_le_bytes([b0, b1, b2, b3]).wrapping_sub(1)
}

/// Slot index of a synthetic handle (`slot_word`).
fn slot_index(n: Node) -> usize {
    slot_word(n) as usize
}

/// True when `n` is a node that the factory created.
#[must_use]
pub fn is_synthetic_node(n: Node) -> bool {
    n.is_some() && n.file_index() == SYNTHETIC_NODE_FILE
}

/// Hook for `Node::new(SYNTHETIC_NODE_FILE, id)`: the Go node that a child id
/// inside synthetic `NodeData` stands for.
// PERF: synthread1. Inlined into `Node::new_slow`, whose store path is out
// of line, so this read has a small frame there (uprobes on R237, VS Code
// `--singleThreaded`: 16M more `new_slow` calls with emit than with
// `--noEmit`; bpftrace, TypeORM: 73% of them are factory nodes, 27% parsed
// nodes, through their alias slots).
#[inline]
#[must_use]
pub fn resolve_synthetic_id(ast: &Ast, id: crate::astdata::NodeId) -> Node {
    let Some(a) = arena(ast) else {
        return Node::NIL;
    };
    let resolved = a.resolve(id.index());
    drop(a);
    latched(ast, resolved).unwrap_or_default()
}

/// Reads the node slot of a synthetic handle. `None`, with an internal error
/// latched, for a handle that names no node slot.
fn with_node<R>(ast: &Ast, n: Node, f: impl FnOnce(&SyntheticNode) -> R) -> Option<R> {
    let a = arena(ast)?;
    let read = a.node_inline(n).map(f);
    drop(a);
    latched(ast, read)
}

/// Writes the node slot of a synthetic handle. `None`, with an internal
/// error latched, on a parsed node (Go writes it; see the module comment)
/// and a handle that names no node slot.
fn with_node_mut<R>(ast: &Ast, n: Node, f: impl FnOnce(&mut SyntheticNode) -> R) -> Option<R> {
    if !is_synthetic_node(n) {
        ast.fail("cannot mutate a parsed node");
        return None;
    }
    let mut a = arena_mut(ast)?;
    let written = match a.slot_mut(slot_index(n)) {
        Ok(Slot::Node(s)) => Ok(f(s)),
        Ok(Slot::Freed) => Err(ArenaError::PrintFreed),
        Ok(_) => Err(ArenaError::NotANode),
        Err(message) => Err(message),
    };
    drop(a);
    latched(ast, written)
}

// ──────────────────────────────────────────────────────────────────────
// Node data reads
// ──────────────────────────────────────────────────────────────────────

/// The astdata node of a synthetic node, held apart from the arena by its
/// chunk (see `SyntheticArena::datas`). Its cell is filled
/// (`synthetic_ast_node`), and a held chunk is not cleared
/// (`clear_print_call`).
struct HeldNode {
    chunk: DataChunk,
    cell: usize,
}

impl HeldNode {
    /// The node data.
    #[inline]
    fn data(&self) -> NodeData<'_> {
        self.chunk
            .get(self.cell)
            .and_then(OnceCell::get)
            .map_or(crate::ast::store::NO_NODE_DATA, |node| node.data.view())
    }
}

/// The astdata node (kind and data) of synthetic node `n`, held apart from
/// the arena, so the reader can make and change synthetic nodes. `None`,
/// with an internal error latched, for a handle that names no node or whose
/// data entry is gone.
#[cold]
#[inline(never)]
fn synthetic_ast_node(ast: &Ast, n: Node) -> Option<HeldNode> {
    let a = arena(ast)?;
    let held = a.node_inline(n).and_then(|s| {
        let i = s.data as usize;
        let chunk = a.datas.at(i / DATA_CHUNK).ok_or(ArenaError::Freed)?;
        if chunk.get(i % DATA_CHUNK).and_then(OnceCell::get).is_none() {
            return Err(ArenaError::Freed);
        }
        Ok(HeldNode {
            chunk: Rc::clone(chunk),
            cell: i % DATA_CHUNK,
        })
    });
    drop(a);
    latched(ast, held)
}

/// The node data of a published store node, or `None` for a synthetic node and
/// an unpublished store node: read those with `with_scoped_ast_node`. Go
/// dereferences the pointer, so nil panics. A store keeps only the data of a
/// node (astmem1 P1): its kind and the Go `NodeBase` fields are in the slot.
// PERF: step 4b. `inline(always)`: the node column read (`BlockFile`) is one
// load longer since step 4, and LLVM then left it out of line at about 60
// call sites, the binder's child walks among them.
#[inline(always)]
#[must_use]
pub fn published_ast_node(ast: &Ast, n: Node) -> Option<NodeData<'_>> {
    // Nil gives `None`: its scoped read latches (`read_scoped_ast_node`).
    frozen_store_ast_node(ast, n)
}

/// The data of a parsed node that a caller loads once for several field
/// reads (`parsed_node_data`, the `_in` accessors of `node.rs`): `Some` for
/// a published node, `None` for an unpublished one. With `None` an `_in`
/// accessor reads the node again, as its plain accessor does (most of them
/// read a store column).
pub type LoadedData<'a> = Option<NodeData<'a>>;

/// The astdata data of parsed node `n`, for code that reads parsed nodes
/// only: the binder, which loads the data of a node once and passes it to
/// the `_in` field reads (`data_accessor!`). `None` for an unpublished node
/// (see `LoadedData`). A synthetic node gives `None` with an internal error
/// latched.
#[inline]
#[must_use]
pub fn parsed_node_data(ast: &Ast, n: Node) -> LoadedData<'_> {
    match published_ast_node(ast, n) {
        Some(data) => Some(data),
        None => {
            if n.file_index() == SYNTHETIC_NODE_FILE {
                ast.fail("synthetic node where a parsed node is read");
            }
            None
        }
    }
}

/// Calls `f` with the node data of any node, parsed or synthetic. Go
/// dereferences the pointer, so nil panics; here `f` gets `NO_NODE_DATA`
/// with an internal error latched. `f` cannot keep a reference
/// into the data. For a synthetic node the arena is not borrowed while `f`
/// runs, and an unpublished store node is held apart from its store, so `f`
/// can make and change nodes. Hot node reads use the `with_data!` macro
/// instead.
#[inline]
pub fn with_ast_data<R>(ast: &Ast, n: Node, f: impl FnOnce(NodeData<'_>) -> R) -> R {
    // One call of `f`, so a small `f` is inlined (see `with_data!`).
    let scoped;
    let data = match published_ast_node(ast, n) {
        Some(data) => data,
        None => {
            scoped = scoped_ast_node(ast, n);
            scoped.data()
        }
    };
    f(data)
}

/// The node data of a node that is not published, held for its reader: a
/// synthetic node (its data chunk, `HeldNode`) or an unpublished store node
/// (`ast::HeldStoreNode`).
enum ScopedNode {
    Synthetic(HeldNode),
    Store(crate::ast::store::HeldStoreNode),
}

impl ScopedNode {
    /// The held node data.
    #[inline]
    fn data(&self) -> NodeData<'_> {
        match self {
            Self::Synthetic(node) => node.data(),
            Self::Store(node) => node.data(),
        }
    }
}

/// `ScopedNode` of node `n`, which is not published. Nil and a synthetic
/// handle that names no node hold `NO_NODE_DATA` (`HeldStoreNode::Shared`),
/// with an internal error latched.
#[cold]
#[inline(never)]
fn scoped_ast_node(ast: &Ast, n: Node) -> ScopedNode {
    if n.file_index() == SYNTHETIC_NODE_FILE {
        if let Some(held) = synthetic_ast_node(ast, n) {
            return ScopedNode::Synthetic(held);
        }
        return ScopedNode::Store(crate::ast::store::HeldStoreNode::Shared(
            crate::ast::store::NO_NODE_DATA,
        ));
    }
    ScopedNode::Store(crate::ast::store::held_store_node(ast, n))
}

/// `with_ast_data` for a node that is not published, out of line. The node is
/// held, so `f` can make and change nodes.
#[cold]
#[inline(never)]
pub fn with_scoped_ast_node<R>(ast: &Ast, n: Node, f: impl FnOnce(NodeData<'_>) -> R) -> R {
    f(scoped_ast_node(ast, n).data())
}

/// `with_scoped_ast_node` for a field read (`with_data!`): `f` must not
/// make or change nodes of the store of `n`. An unpublished store node is read
/// in place, with its store borrowed (`ast::with_scoped_store_node`).
#[cold]
#[inline(never)]
pub fn read_scoped_ast_node<R>(ast: &Ast, n: Node, f: impl FnOnce(NodeData<'_>) -> R) -> R {
    if n.file_index() == SYNTHETIC_NODE_FILE {
        return match synthetic_ast_node(ast, n) {
            Some(held) => f(held.data()),
            None => f(crate::ast::store::NO_NODE_DATA),
        };
    }
    crate::ast::store::with_scoped_store_node(ast, n, f)
}

/// `published_ast_node` with the list table of the data (the `list_of!` read).
#[inline]
#[must_use]
pub fn published_ast_node_lists(
    ast: &Ast,
    n: Node,
) -> Option<(NodeData<'_>, &[crate::ast::store::OwnedList])> {
    // Nil gives `None`: its scoped read latches (`scoped_node_list_of`).
    crate::ast::store::frozen_store_ast_node_lists(ast, n)
}

/// The `NodeList` handle of list field `l` of the node data of node `n`,
/// parsed or synthetic (astshrink1: node data names a list by its index in
/// the list table of its owner).
#[must_use]
pub fn data_list(ast: &Ast, n: Node, l: crate::astdata::NodeList) -> NodeList {
    if n.file_index() == SYNTHETIC_NODE_FILE {
        return NodeList::synthetic(SyntheticList {
            index: list_word(l.index()),
        });
    }
    crate::ast::store::store_data_list(ast, n, l)
}

/// A list index of synthetic data as a `SyntheticList` index: list indexes
/// are `u32` (`NO_LIST` otherwise, which names no list).
fn list_word(index: usize) -> u32 {
    u32::try_from(index).unwrap_or(NO_LIST)
}

/// `data_list` for a modifier list field.
#[must_use]
pub fn data_modifiers(ast: &Ast, n: Node, m: crate::astdata::ModifierList) -> ModifierList {
    let list = data_list(ast, n, m.list);
    if let Some(l) = list.store_list() {
        return ModifierList::store(l);
    }
    match list.synthetic_list() {
        Some(l) => ModifierList::synthetic(l),
        // A list past its store's table, latched in `store_data_list`.
        None => ModifierList::NIL,
    }
}

/// `$body` with `$d` bound to the astdata data (`NodeData<'_>`) of node `$n`,
/// parsed or synthetic, like `with_ast_data`. Go dereferences the pointer, so
/// nil panics. `$body` cannot keep a reference into the data, and it cannot
/// `return` from the caller. It is a field read: it must not make or change
/// nodes of the store of `$n` (`read_scoped_ast_node`).
// PERF: the macro writes `$body` twice: inline for a published node (a borrow
// of the `Ast`, with no closure call) and in a closure that runs out of line
// for any other node (`read_scoped_ast_node`): a synthetic node or an unpublished
// store node. That closure holds the synthetic node data apart
// from the arena, so `$body` can make synthetic nodes. A closure with two
// call sites is not inlined, which cost about 1% of instructions in
// multiprog. To write `$body` once instead, make this
// `with_ast_data($n, |$d| $body)`; no call site changes.
macro_rules! with_data {
    ($ast:expr, $n:expr, |$d:ident| $body:expr) => {{
        let n__: $crate::core::Node = $n;
        match $crate::ast::synthetic::published_ast_node($ast, n__) {
            Some(data__) => {
                let $d: crate::astdata::NodeData<'_> = data__;
                $body
            }
            None => $crate::ast::synthetic::read_scoped_ast_node($ast, n__, |data__| {
                let $d: crate::astdata::NodeData<'_> = data__;
                $body
            }),
        }
    }};
}
pub(crate) use with_data;

/// The `NodeList` that the selector `|$d| $body` (a `ListSel` body) finds in
/// the data of node `$n` (nil for a Go `nil` field), or `None` when the kind
/// of `$n` has no such field. Like `with_data!`, the selector runs inline for
/// a published node; any other node (a synthetic node, an unpublished store
/// node) gets it as a `ListSel`.
macro_rules! list_of {
    ($ast:expr, $n:expr, |$d:ident| $body:expr) => {{
        let n__: $crate::core::Node = $n;
        match $crate::ast::synthetic::published_ast_node_lists($ast, n__) {
            Some((data__, lists__)) => {
                let $d: crate::astdata::NodeData<'_> = data__;
                let found: Option<Option<$crate::ast::synthetic::AnyList<'_>>> = $body;
                found.map(|l| {
                    $crate::ast::NodeList::from_table(
                        $ast,
                        n__.file_index(),
                        lists__,
                        l.map($crate::ast::synthetic::AnyList::nodes),
                    )
                })
            }
            None => $crate::ast::synthetic::scoped_node_list_of($ast, n__, |$d| $body),
        }
    }};
}
pub(crate) use list_of;

/// `list_of!` for a modifier list field.
macro_rules! modifiers_of {
    ($ast:expr, $n:expr, |$d:ident| $body:expr) => {{
        let n__: $crate::core::Node = $n;
        match $crate::ast::synthetic::published_ast_node_lists($ast, n__) {
            Some((data__, lists__)) => {
                let $d: crate::astdata::NodeData<'_> = data__;
                let found: Option<Option<$crate::ast::synthetic::AnyList<'_>>> = $body;
                found.map(|m| {
                    $crate::ast::ModifierList::from_table(
                        $ast,
                        n__.file_index(),
                        lists__,
                        // A modifiers selector gives a modifier list.
                        m.and_then($crate::ast::synthetic::AnyList::modifiers),
                    )
                })
            }
            None => $crate::ast::synthetic::scoped_modifiers_of($ast, n__, |$d| $body),
        }
    }};
}
pub(crate) use modifiers_of;

/// A list or modifier list read from node data.
#[derive(Clone, Copy)]
pub enum AnyList<'a> {
    Nodes(&'a crate::astdata::NodeList),
    Modifiers(&'a crate::astdata::ModifierList),
}

impl<'a> AnyList<'a> {
    /// The node list (for a modifier list, its `NodeList`).
    #[must_use]
    pub fn nodes(self) -> &'a crate::astdata::NodeList {
        match self {
            Self::Nodes(l) => l,
            Self::Modifiers(m) => &m.list,
        }
    }

    /// The modifier list; `None` for a node list.
    #[must_use]
    pub fn modifiers(self) -> Option<&'a crate::astdata::ModifierList> {
        match self {
            Self::Modifiers(m) => Some(m),
            Self::Nodes(_) => None,
        }
    }

    /// The list table index of the list.
    #[must_use]
    pub fn index(self) -> usize {
        self.nodes().index()
    }
}

/// Finds a list field in node data. `None`: the data has no such field (a
/// kind without it). `Some(None)`: the field is Go `nil`.
pub type ListSel = for<'a> fn(NodeData<'a>) -> Option<Option<AnyList<'a>>>;

/// `list_of!` for a node that is not published: a synthetic list handle for a
/// synthetic node, a `StoreList` handle for an unpublished store node.
#[cold]
#[inline(never)]
#[must_use]
pub fn scoped_node_list_of(ast: &Ast, n: Node, sel: ListSel) -> Option<NodeList> {
    if n.file_index() == SYNTHETIC_NODE_FILE {
        return synthetic_node_list_of(ast, n, sel);
    }
    scoped_store_list_of(ast, n, sel).map(|found| found.map_or(NodeList::NIL, NodeList::store))
}

/// `modifiers_of!` for a node that is not published (see
/// `scoped_node_list_of`).
#[cold]
#[inline(never)]
#[must_use]
pub fn scoped_modifiers_of(ast: &Ast, n: Node, sel: ListSel) -> Option<ModifierList> {
    if n.file_index() == SYNTHETIC_NODE_FILE {
        return synthetic_modifiers_of(ast, n, sel);
    }
    scoped_store_list_of(ast, n, sel)
        .map(|found| found.map_or(ModifierList::NIL, ModifierList::store))
}

/// `list_of!` for a synthetic node: a `Field` handle.
#[cold]
#[inline(never)]
#[must_use]
pub fn synthetic_node_list_of(ast: &Ast, n: Node, sel: ListSel) -> Option<NodeList> {
    synthetic_list_of(ast, n, sel).map(|l| match l {
        Some(l) => NodeList::synthetic(l),
        None => NodeList::NIL,
    })
}

/// `modifiers_of!` for a synthetic node: a `Field` handle.
#[cold]
#[inline(never)]
#[must_use]
pub fn synthetic_modifiers_of(ast: &Ast, n: Node, sel: ListSel) -> Option<ModifierList> {
    synthetic_list_of(ast, n, sel).map(|m| match m {
        Some(m) => ModifierList::synthetic(m),
        None => ModifierList::NIL,
    })
}

/// Go `node.Text()` (and the `RawText` of template literals) of synthetic
/// node `n`, or of an unpublished store node: the text that `text` finds in
/// its data, or "" for `None`. The text is interned (`Ast::names`), so it lives
/// as long as the `Ast`, and each distinct text is kept once.
// PORT: the text is in the node data, which a read cannot hand out past the
// borrow of the arena or the store, so the text is interned instead.
#[must_use]
pub fn synthetic_text<'a>(
    ast: &'a Ast,
    n: Node,
    text: impl FnOnce(NodeData<'_>) -> Option<&str>,
) -> &'a str {
    read_scoped_ast_node(ast, n, |data| match text(data) {
        Some(s) => ast.names.stored_text(s),
        None => "",
    })
}

/// Hook for `Node::flags` on a synthetic node.
#[must_use]
pub fn synthetic_flags(ast: &Ast, n: Node) -> NodeFlags {
    with_node(ast, n, |s| s.flags).unwrap_or_default()
}

/// Hook for `Node::parent` on a synthetic node.
#[must_use]
pub fn synthetic_parent(ast: &Ast, n: Node) -> Node {
    with_node(ast, n, |s| s.parent).unwrap_or_default()
}

/// Hook for `Node::loc` on a synthetic node.
#[must_use]
pub fn synthetic_loc(ast: &Ast, n: Node) -> TextRange {
    with_node(ast, n, |s| s.loc).unwrap_or_else(TextRange::undefined)
}

/// Hook for `Node::kind` on a synthetic node. It reads the kind in the
/// slot, so it does not look up the data entry or clone its chunk
/// (`synthetic_ast_node`).
#[must_use]
pub fn synthetic_kind(ast: &Ast, n: Node) -> SyntaxKind {
    let Some(a) = arena(ast) else {
        return SyntaxKind::Unknown;
    };
    let kind = a.node_inline(n).map(|s| {
        if cfg!(debug_assertions) && a.data(s.data).map(|d| d.kind) != Ok(s.kind) {
            return Err(ArenaError::SlotKind);
        }
        Ok(s.kind)
    });
    drop(a);
    latched(ast, kind.and_then(|kind| kind)).unwrap_or(SyntaxKind::Unknown)
}

/// The cached `Node::subtree_facts` of synthetic node `n`, if any.
#[must_use]
pub fn synthetic_subtree_facts(ast: &Ast, n: Node) -> Option<SubtreeFacts> {
    with_node(ast, n, |s| {
        s.facts
            .0
            .intersects(SubtreeFacts::COMPUTED)
            .then(|| s.facts.0.without(SubtreeFacts::COMPUTED))
    })
    .flatten()
}

/// Caches `facts` as the `Node::subtree_facts` of synthetic node `n`.
pub fn set_synthetic_subtree_facts(ast: &Ast, n: Node, facts: SubtreeFacts) {
    with_node_mut(ast, n, |s| {
        s.facts = SlotFacts(facts | SubtreeFacts::COMPUTED)
    });
}

/// Hook for `Node::bind` on a synthetic node. The data is in the arena, so it
/// is read by value.
#[must_use]
pub fn synthetic_bind(ast: &Ast, n: Node) -> NodeBindData {
    with_node(ast, n, |s| s.bind.as_deref().copied().unwrap_or(EMPTY_BIND)).unwrap_or(EMPTY_BIND)
}

/// Go `node.AsSyntheticExpression().Type.(*Type)`.
#[must_use]
pub fn synthetic_expression_type(ast: &Ast, n: Node) -> TypeId {
    ast.debug_ensure(
        || n.kind(ast) == SyntaxKind::SyntheticExpression,
        "the synthetic type of a node that is no SyntheticExpression",
    );
    with_node(ast, n, |s| s.synthetic_type).unwrap_or_default()
}

// ──────────────────────────────────────────────────────────────────────
// Lists of synthetic data
// ──────────────────────────────────────────────────────────────────────

/// A list of synthetic data: the `NodeList`, `ModifierList` and `NodeSlice`
/// form of a list of an arena. It is an index, so it means nothing without
/// its `Ast` (like a synthetic `Node`).
#[derive(Clone, Copy, Debug)]
pub struct SyntheticList {
    /// An entry of the list table: a factory list, or a list field of node
    /// data (astshrink1).
    pub index: u32,
}

/// The list field that `sel` finds in the data of synthetic node `n`. `None`
/// when the data has no such field; `Some(None)` when it is Go `nil`.
/// `None` also, with an internal error latched, for a handle that names no
/// node.
#[must_use]
pub fn synthetic_list_of(ast: &Ast, n: Node, sel: ListSel) -> Option<Option<SyntheticList>> {
    let a = arena(ast)?;
    let found = a.node_inline(n).and_then(|s| a.data(s.data)).map(|data| {
        sel(data.data.view()).map(|l| {
            l.map(|l| SyntheticList {
                index: list_word(l.index()),
            })
        })
    });
    drop(a);
    latched(ast, found).flatten()
}

/// Calls `f` with the list that `list` names. The arena stays borrowed while
/// `f` runs, so `f` must not make or change synthetic nodes. `None`, with
/// an internal error latched, for a list that is freed.
pub fn with_synthetic_list<R>(
    ast: &Ast,
    list: SyntheticList,
    f: impl FnOnce(&SyntheticListData) -> R,
) -> Option<R> {
    let a = arena(ast)?;
    let read = a.list(list).map(f);
    drop(a);
    latched(ast, read)
}

/// The number of nodes in `list`.
// SIZE (inlineout1): out of line, as `synthetic_list_node`.
#[inline(never)]
#[must_use]
pub fn synthetic_list_len(ast: &Ast, list: SyntheticList) -> usize {
    with_synthetic_list(ast, list, |l| l.nodes.len()).unwrap_or_default()
}

/// The children of factory node `n` whose ids `pick` selects from its node
/// data (`None` is Go `nil`), resolved in one arena borrow. `None` when
/// `pick` gives `None` (a data shape the caller does not handle). `pick`
/// only reads the data.
// PERF: printfast1. A field accessor (`Node::name`, `Node::type_`) of a
// factory node reads the arena twice per child: its node data, then the
// child id (`resolve_synthetic_id`). The printer reads the children of a
// node it emits at once (`Printer::emit_property_signature`).
#[must_use]
pub fn synthetic_children<const N: usize>(
    ast: &Ast,
    n: Node,
    pick: impl FnOnce(NodeData<'_>) -> Option<[Option<crate::astdata::NodeId>; N]>,
) -> Option<[Node; N]> {
    let a = arena(ast)?;
    let data = a.node(n).and_then(|s| a.data(s.data));
    let picked = data.map(|data| {
        let ids = pick(data.data.view())?;
        let mut problem = None;
        let nodes = ids.map(|id| match id.map(|id| a.resolve(id.index())) {
            None => Node::NIL,
            Some(Ok(node)) => node,
            Some(Err(message)) => {
                problem = Some(message);
                Node::NIL
            }
        });
        Some(match problem {
            Some(message) => Err(message),
            None => Ok(nodes),
        })
    });
    drop(a);
    match latched(ast, data_and_ids(picked)) {
        Some(nodes) => nodes,
        None => None,
    }
}

/// `synthetic_children`'s result: the error of the data read or of an id.
fn data_and_ids<T>(
    picked: Result<Option<Result<T, ArenaError>>, ArenaError>,
) -> Result<Option<T>, ArenaError> {
    match picked? {
        None => Ok(None),
        Some(nodes) => nodes.map(Some),
    }
}

/// Go `list.Nodes` (copied) and `list.Loc` of factory list `list`, read in
/// one arena borrow.
// PERF: printfast1. `NodeSlice::to_vec` of a synthetic list reads the arena
// once per node (`synthetic_list_node`), and `NodeList::loc` once more; the
// printer reads both for each list it emits (`Printer::emit_list_range`).
/// No nodes and the undefined `Loc`, with an internal error latched, for a
/// list that is freed.
#[must_use]
pub fn synthetic_list_nodes_and_loc(ast: &Ast, list: SyntheticList) -> (Vec<Node>, TextRange) {
    let Some(a) = arena(ast) else {
        return (Vec::new(), TextRange::undefined());
    };
    let read = a.list(list).and_then(|l| {
        let nodes = l
            .nodes
            .iter()
            .map(|id| a.resolve(id.index()))
            .collect::<Result<Vec<_>, _>>()?;
        // As `node.rs` `text_range_of`.
        let loc = TextRange::new(
            l.range.start.get().cast_signed(),
            l.range.end.get().cast_signed(),
        );
        Ok((nodes, loc))
    });
    drop(a);
    latched(ast, read).unwrap_or_else(|| (Vec::new(), TextRange::undefined()))
}

/// Node `i` of `list`; `None` when `i` is out of range (Go panics; the
/// caller, `NodeSlice::get`, latches) or, with an internal error latched,
/// when the list or the node is freed.
// SIZE (inlineout1): out of line. PGO put a copy (about 700 bytes) in the
// synthetic arm of each hot `NodeSlice::get`, which a check never takes.
#[inline(never)]
#[must_use]
pub fn synthetic_list_node(ast: &Ast, list: SyntheticList, i: usize) -> Option<Node> {
    let a = arena(ast)?;
    let node = a
        .list(list)
        .and_then(|l| l.nodes.get(i).map(|id| a.resolve(id.index())).transpose());
    drop(a);
    latched(ast, node).flatten()
}

/// Go pointer equality of two lists.
#[must_use]
pub fn synthetic_list_eq(x: SyntheticList, y: SyntheticList) -> bool {
    x.index == y.index
}

/// The address of the node list that `list` names, for Go pointer keys
/// (`NodeList::list_ptr`). It stays the same while the owner of the list
/// lives: list chunks do not move.
/// `None`, with an internal error latched, for a list that is freed.
#[must_use]
pub fn synthetic_list_ptr(ast: &Ast, list: SyntheticList) -> Option<*const ()> {
    with_synthetic_list(ast, list, |l| std::ptr::from_ref(l).cast())
}

/// Parser `createMissingList` for synthetic `list` (see
/// `NodeList::with_missing_marker`): a new empty factory list at the `Loc`
/// of `list`, with the astdata `has_trailing_comma` bit set.
#[must_use]
pub fn synthetic_missing_list(ast: &Ast, list: SyntheticList) -> SyntheticList {
    let Some(range) = with_synthetic_list(ast, list, |l| l.range) else {
        return list;
    };
    push_own_list(
        ast,
        OwnList::List(SyntheticListData {
            range,
            nodes: Vec::new(),
            has_trailing_comma: true,
            flags: crate::astdata::ModifierFlags::default(),
        }),
    )
}

fn push_own_list(ast: &Ast, list: OwnList) -> SyntheticList {
    push_own_list_in(ast, false, list)
}

/// `NO_LIST`, with an internal error latched, when the list cannot be made.
fn push_own_list_in(ast: &Ast, print: bool, list: OwnList) -> SyntheticList {
    let pushed = arena_mut(ast).map(|mut a| {
        let owner = a.owner_for(print);
        a.push_list(owner, list)
    });
    SyntheticList {
        index: pushed
            .and_then(|pushed| latched(ast, pushed))
            .unwrap_or(NO_LIST),
    }
}

// ──────────────────────────────────────────────────────────────────────
// Go field writes on factory nodes
// ──────────────────────────────────────────────────────────────────────

/// Go `node.Parent = parent`. Works on factory nodes and on nodes of a
/// ported-parser file that is not finished.
pub fn set_node_parent(ast: &Ast, n: Node, parent: Node) {
    if is_store_node(ast, n) {
        return set_store_node_parent(ast, n, parent);
    }
    with_node_mut(ast, n, |s| s.parent = parent);
}

/// Go `node.Loc = loc`.
pub fn set_node_loc(ast: &Ast, n: Node, loc: TextRange) {
    if is_store_node(ast, n) {
        return set_store_node_loc(ast, n, loc);
    }
    with_node_mut(ast, n, |s| s.loc = loc);
}

/// Go `node.Flags = flags`.
pub fn set_node_flags(ast: &Ast, n: Node, flags: NodeFlags) {
    if is_store_node(ast, n) {
        return set_store_node_flags(ast, n, flags);
    }
    with_node_mut(ast, n, |s| s.flags = flags);
}

/// Go `node.Flags |= flags`.
// PERF: emitast2. One arena access for a synthetic node (the factory
// `onCreate` hook), not a flag read and a flag write.
pub fn add_node_flags(ast: &Ast, n: Node, flags: NodeFlags) {
    if is_store_node(ast, n) {
        return set_store_node_flags(ast, n, n.flags(ast) | flags);
    }
    with_node_mut(ast, n, |s| s.flags |= flags);
}

/// Gives synthetic node `n` a new astdata node that `f` makes from the
/// current one. The old one stays in the arena for the list handles taken
/// before (see `SyntheticNode::data`). The new one belongs to the owner of
/// `n`. `f` must not make or change synthetic nodes.
fn replace_synthetic_ast_node(
    ast: &Ast,
    n: Node,
    f: impl FnOnce(&crate::astdata::Node) -> crate::astdata::Node,
) {
    if !is_synthetic_node(n) {
        ast.fail("cannot mutate a parsed node");
        return;
    }
    let Some(mut a) = arena_mut(ast) else {
        return;
    };
    let replaced = replace_in_arena(&mut a, n, f);
    drop(a);
    latched(ast, replaced);
}

/// `replace_synthetic_ast_node` in arena `a`.
fn replace_in_arena(
    a: &mut SyntheticArena,
    n: Node,
    f: impl FnOnce(&crate::astdata::Node) -> crate::astdata::Node,
) -> Result<(), ArenaError> {
    let index = slot_index(n);
    let node = f(a.data(a.node(n)?.data)?);
    let kind = node.kind;
    let owner = a.slot_owner(index)?;
    let data = a.push_data(owner, node)?;
    let Slot::Node(s) = a.slot_mut(index)? else {
        return Err(ArenaError::NotANode);
    };
    s.data = data;
    s.kind = kind;
    Ok(())
}

/// A Go write to a data field of a node (`node.AsX().Field = v`): `data` is
/// the node's data with that field changed. Works on factory nodes and on
/// nodes of a ported-parser file that is not finished.
// PORT: astdata data is shared, so the node gets a new astdata node with the
// same kind. Writes are rare.
pub fn replace_node_data(ast: &Ast, n: Node, data: BoxedData) {
    if is_store_node(ast, n) {
        return replace_store_node_data(ast, n, data);
    }
    replace_synthetic_ast_node(ast, n, |old| {
        let kind = old.kind;
        ast.debug_ensure(
            || data.view().matches_syntax_kind(kind),
            "a node data write that does not fit the node kind",
        );
        new_ts_node(kind, data)
    });
}

/// A astdata node for synthetic data. Only kind and data are read; the
/// header lives in the slot.
fn new_ts_node(kind: SyntaxKind, data: BoxedData) -> crate::astdata::Node {
    crate::astdata::Node {
        kind,
        flags: crate::astdata::NodeFlags(0),
        range: undefined_ts_range(),
        parent: None,
        data,
    }
}

/// Go `node.AsMutable().SetModifiers(modifiers)`: the kinds that Go's switch
/// lists get the list; other kinds (also EnumMember and FunctionType, whose
/// data has a modifiers field) do nothing, as in Go.
// Go: ast/ast_generated.go:11904 (n *MutableNode) SetModifiers
pub fn set_node_modifiers(ast: &Ast, n: Node, modifiers: ModifierList) {
    // astshrink1: the list goes into the list table of the node's owner.
    let mods = node_modifiers_value(ast, n, modifiers);
    let mut data = with_ast_data(ast, n, |d| d.to_boxed());
    match &mut data {
        BoxedData::ArrowFunction(d) => d.modifiers = mods,
        BoxedData::ClassDeclaration(d) => d.modifiers = mods,
        BoxedData::ClassExpression(d) => d.modifiers = mods,
        BoxedData::ClassStaticBlockDeclaration(d) => d.modifiers = mods,
        BoxedData::ConstructorDeclaration(d) => d.modifiers = mods,
        BoxedData::ConstructorTypeNode(d) => d.modifiers = mods,
        BoxedData::EnumDeclaration(d) => d.modifiers = mods,
        BoxedData::ExportAssignment(d) => d.modifiers = mods,
        BoxedData::ExportDeclaration(d) => d.modifiers = mods,
        BoxedData::FunctionDeclaration(d) => d.modifiers = mods,
        BoxedData::FunctionExpression(d) => d.modifiers = mods,
        BoxedData::GetAccessorDeclaration(d) => d.modifiers = mods,
        BoxedData::ImportDeclaration(d) => d.modifiers = mods,
        BoxedData::ImportEqualsDeclaration(d) => d.modifiers = mods,
        BoxedData::IndexSignatureDeclaration(d) => d.modifiers = mods,
        BoxedData::InterfaceDeclaration(d) => d.modifiers = mods,
        BoxedData::MethodDeclaration(d) => d.modifiers = mods,
        BoxedData::MethodSignatureDeclaration(d) => d.modifiers = mods,
        BoxedData::MissingDeclaration(d) => d.modifiers = mods,
        BoxedData::ModuleDeclaration(d) => d.modifiers = mods,
        BoxedData::NamespaceExportDeclaration(d) => d.modifiers = mods,
        BoxedData::ParameterDeclaration(d) => d.modifiers = mods,
        BoxedData::PropertyAssignment(d) => d.modifiers = mods,
        BoxedData::PropertyDeclaration(d) => d.modifiers = mods,
        BoxedData::PropertySignatureDeclaration(d) => d.modifiers = mods,
        BoxedData::SetAccessorDeclaration(d) => d.modifiers = mods,
        BoxedData::ShorthandPropertyAssignment(d) => d.modifiers = mods,
        BoxedData::TypeAliasDeclaration(d) => d.modifiers = mods,
        BoxedData::TypeParameterDeclaration(d) => d.modifiers = mods,
        BoxedData::VariableStatement(d) => d.modifiers = mods,
        _ => return,
    }
    replace_node_data(ast, n, data);
}

/// Changes the binder data of a factory node: Go
/// `node.FlowNodeData().FlowNode = f`, `node.AsX().Symbol = s`, ...
pub fn update_node_bind(ast: &Ast, n: Node, f: impl FnOnce(&mut NodeBindData)) {
    with_node_mut(ast, n, |s| {
        f(s.bind.get_or_insert_with(|| Box::new(EMPTY_BIND)))
    });
}

/// Go `node.FlowNodeData().FlowNode = flow`.
pub fn set_node_flow_node(ast: &Ast, n: Node, flow: FlowNodeId) {
    update_node_bind(ast, n, |b| b.flow_node = flow);
}

/// Go `node.AsX().Symbol = symbol` (declaration data).
pub fn set_node_symbol(ast: &Ast, n: Node, symbol: SymbolId) {
    update_node_bind(ast, n, |b| b.symbol = symbol);
}

/// Go `node.AsX().LocalSymbol = symbol`.
pub fn set_node_local_symbol(ast: &Ast, n: Node, symbol: SymbolId) {
    update_node_bind(ast, n, |b| b.local_symbol = symbol);
}

/// Go `node.AsX().Locals = locals`.
pub fn set_node_locals(ast: &Ast, n: Node, locals: SymbolTable) {
    update_node_bind(ast, n, |b| b.locals = locals);
}

// ──────────────────────────────────────────────────────────────────────
// Allocation (used by factory.rs)
// ──────────────────────────────────────────────────────────────────────

/// Go `newNode(kind, data, hooks)`: a new factory node with
/// `Loc = UndefinedTextRange()`, nil parent, no flags and no binder data. It
/// belongs to the `Ast` (see "Owners" in the module comment).
pub fn alloc_synthetic_node(ast: &Ast, kind: SyntaxKind, data: BoxedData) -> Node {
    alloc_synthetic_node_in(ast, false, kind, data)
}

/// `alloc_synthetic_node` for a to-string factory
/// (`NodeFactory::set_print_owned`): in a print scope the node belongs to
/// the print owner.
pub fn alloc_synthetic_print_node(ast: &Ast, kind: SyntaxKind, data: BoxedData) -> Node {
    alloc_synthetic_node_in(ast, true, kind, data)
}

// SIZE (inlineout1): out of line, as `synthetic_child_id`: PGO put a copy
// in the synthetic arm of hot `NodeFactory::new_node` callers.
#[inline(never)]
fn alloc_synthetic_node_in(ast: &Ast, print: bool, kind: SyntaxKind, data: BoxedData) -> Node {
    ast.debug_ensure(
        || data.view().matches_syntax_kind(kind),
        "a new node whose kind does not fit its node data",
    );
    let node = new_ts_node(kind, data);
    let Some(mut a) = arena_mut(ast) else {
        return Node::NIL;
    };
    let owner = a.owner_for(print);
    let pushed = a.push_node(owner, node, |data| {
        Slot::Node(SyntheticNode {
            data,
            kind,
            facts: SlotFacts::default(),
            parent: Node::NIL,
            flags: NodeFlags::NONE,
            loc: TextRange::undefined(),
            bind: None,
            synthetic_type: TypeId::NIL,
            source_file: None,
        })
    });
    drop(a);
    latched(ast, pushed).map_or(Node::NIL, handle)
}

/// Sets the Go `SyntheticExpression.Type` of a new node.
pub(crate) fn set_synthetic_expression_type(ast: &Ast, n: Node, t: TypeId) {
    with_node_mut(ast, n, |s| s.synthetic_type = t);
}

// ──────────────────────────────────────────────────────────────────────
// Factory SourceFile fields
// ──────────────────────────────────────────────────────────────────────

/// Attaches the Go `ast.SourceFile` fields to a new factory SourceFile.
pub(crate) fn set_synthetic_source_file_data(ast: &Ast, n: Node, data: SyntheticSourceFileData) {
    ast.debug_ensure(
        || n.kind(ast) == SyntaxKind::SourceFile,
        "SourceFile fields on a node that is no SourceFile",
    );
    with_node_mut(ast, n, |s| s.source_file = Some(Box::new(data)));
}

/// True when `n` is a SourceFile that the factory made.
#[must_use]
pub fn is_synthetic_source_file(ast: &Ast, n: Node) -> bool {
    is_synthetic_node(n) && with_node(ast, n, |s| s.source_file.is_some()).unwrap_or(false)
}

/// The internal error of a SourceFile field read of a factory node that is
/// no factory SourceFile.
const NOT_A_SOURCE_FILE: &str = "node is not a factory SourceFile";

/// Reads the Go `ast.SourceFile` fields of a factory SourceFile. `None`,
/// with an internal error latched, for any other node.
pub fn with_synthetic_source_file<R>(
    ast: &Ast,
    n: Node,
    f: impl FnOnce(&SyntheticSourceFileData) -> R,
) -> Option<R> {
    let read = with_node(ast, n, |s| s.source_file.as_deref().map(f))?;
    if read.is_none() {
        ast.fail(NOT_A_SOURCE_FILE);
    }
    read
}

/// Go writes to the fields of a factory SourceFile
/// (`file.AsSourceFile().IsDeclarationFile = true`, ...). `None`, with an
/// internal error latched, on a parsed SourceFile (see the module comment)
/// and on any other node.
pub fn update_synthetic_source_file<R>(
    ast: &Ast,
    n: Node,
    f: impl FnOnce(&mut SyntheticSourceFileData) -> R,
) -> Option<R> {
    let written = with_node_mut(ast, n, |s| s.source_file.as_deref_mut().map(f))?;
    if written.is_none() {
        ast.fail(NOT_A_SOURCE_FILE);
    }
    written
}

/// Go `file.Text()` of a factory SourceFile.
#[must_use]
pub fn synthetic_source_file_text(ast: &Ast, n: Node) -> FileText {
    with_synthetic_source_file(ast, n, |d| d.text.clone()).unwrap_or_default()
}

/// Go `file.FileName()` of a factory SourceFile.
#[must_use]
pub fn synthetic_source_file_file_name(ast: &Ast, n: Node) -> Name {
    with_synthetic_source_file(ast, n, |d| d.file_name).unwrap_or_default()
}

/// Go `file.AsSourceFile().ReferencedFiles`, `TypeReferenceDirectives` and
/// `LibReferenceDirectives`, `IsDeclarationFile` of any SourceFile, parsed
/// or factory-made.
// PORT: `SourceFileInfo` is for parsed files only, so readers that must also
// see a factory SourceFile use this copy.
#[must_use]
pub fn source_file_parser_fields(ast: &Ast, file: Node) -> SyntheticSourceFileData {
    if is_synthetic_node(file) {
        return with_synthetic_source_file(ast, file, Clone::clone).unwrap_or_default();
    }
    let info = source_file_info(ast, file);
    SyntheticSourceFileData {
        file_name: source_file_name(ast, file),
        path: info.path.clone(),
        text: source_file_text(ast, file),
        script_kind: info.script_kind,
        is_declaration_file: info.is_declaration_file,
        uses_uri_style_node_core_modules: info.uses_uri_style_node_core_modules,
        imports: info.imports.clone(),
        module_augmentations: info.module_augmentations.clone(),
        ambient_module_names: info.ambient_module_names.clone(),
        comment_directives: info.comment_directives.clone(),
        pragmas: info.pragmas.clone(),
        referenced_files: info.referenced_files.clone(),
        type_reference_directives: info.type_reference_directives.clone(),
        lib_reference_directives: info.lib_reference_directives.clone(),
        external_module_indicator: info.external_module_indicator,
    }
}

// Go: ast/ast.go:2719 (node *SourceFile) copyFrom
/// Copies the parser fields of `other` (parsed or factory-made) to the
/// factory SourceFile `node`.
pub fn source_file_copy_from(ast: &Ast, node: Node, other: Node) {
    // Do not copy fields set by NewSourceFile (Text, FileName, Path, or Statements)
    let o = source_file_parser_fields(ast, other);
    update_synthetic_source_file(ast, node, |d| {
        d.script_kind = o.script_kind;
        d.is_declaration_file = o.is_declaration_file;
        d.uses_uri_style_node_core_modules = o.uses_uri_style_node_core_modules;
        d.imports = o.imports;
        d.module_augmentations = o.module_augmentations;
        d.ambient_module_names = o.ambient_module_names;
        d.comment_directives = o.comment_directives;
        d.pragmas = o.pragmas;
        d.referenced_files = o.referenced_files;
        d.type_reference_directives = o.type_reference_directives;
        d.lib_reference_directives = o.lib_reference_directives;
        d.external_module_indicator = o.external_module_indicator;
    });
    set_node_flags(ast, node, node.flags(ast) | other.flags(ast));
}

/// The synthetic-space id that stands for `n` inside synthetic `NodeData`.
/// Nil maps to the nil slot. A parsed node gets (or reuses) an alias slot,
/// which belongs to the `Ast`.
// SIZE (inlineout1): out of line. PGO put a copy (about 1.6 KB) in each of
// 153 hot factory callers (`NodeFactory::id`), where the parser's store
// target never takes it.
#[inline(never)]
#[must_use]
pub fn synthetic_child_id(ast: &Ast, n: Node) -> crate::astdata::NodeId {
    if n.is_nil() {
        return crate::astdata::NodeId::new(NIL_SLOT);
    }
    if n.file_index() == SYNTHETIC_NODE_FILE {
        return crate::astdata::NodeId::new(slot_word(n));
    }
    let Some(mut a) = arena_mut(ast) else {
        return crate::astdata::NodeId::new(NIL_SLOT);
    };
    if let Some(&index) = a.aliases.get(&n) {
        return crate::astdata::NodeId::new(index);
    }
    let pushed = a.push_slot(OwnerKey::Ast, Slot::Alias(n));
    if let Ok(index) = pushed {
        a.aliases.insert(n, index);
    }
    drop(a);
    // The nil slot after a failure, which is latched.
    crate::astdata::NodeId::new(latched(ast, pushed).unwrap_or(NIL_SLOT))
}

/// Like `synthetic_child_id`, for astdata fields that are `Option<NodeId>`.
#[must_use]
pub fn synthetic_opt_child_id(ast: &Ast, n: Node) -> Option<crate::astdata::NodeId> {
    if n.is_nil() {
        None
    } else {
        Some(synthetic_child_id(ast, n))
    }
}

/// Go `core.UndefinedTextRange()` in astdata form. `TextPos` is `u32`; the
/// `as i32` in `node.rs` `text_range_of` turns `u32::MAX` back into `-1`.
fn undefined_ts_range() -> crate::astdata::text::TextRange {
    ts_range(TextRange::undefined())
}

/// A Go `core.TextRange` in astdata form (`-1` is stored as `u32::MAX`).
fn ts_range(loc: TextRange) -> crate::astdata::text::TextRange {
    crate::astdata::text::TextRange {
        start: crate::astdata::text::TextPos::new(loc.pos().cast_unsigned()),
        end: crate::astdata::text::TextPos::new(loc.end().cast_unsigned()),
    }
}

/// The synthetic list over `nodes` at `loc`.
fn ts_list(
    ast: &Ast,
    nodes: &[Node],
    loc: TextRange,
    has_trailing_comma: bool,
    flags: crate::astdata::ModifierFlags,
) -> SyntheticListData {
    SyntheticListData {
        range: ts_range(loc),
        nodes: nodes.iter().map(|&n| synthetic_child_id(ast, n)).collect(),
        has_trailing_comma,
        flags,
    }
}

/// Go `f.NewNodeList(nodes)` with a given `Loc`.
// PORT: Go list `Loc` is mutable; here a synthetic list fixes its `Loc` at
// creation. Callers that set `list.Loc` later pass it here instead.
#[must_use]
pub fn new_synthetic_node_list(ast: &Ast, nodes: &[Node], loc: TextRange) -> NodeList {
    new_synthetic_node_list_in(ast, false, nodes, loc)
}

/// `new_synthetic_node_list`; with `print` (a to-string factory), in a
/// print scope the list belongs to the print owner
/// (`alloc_synthetic_print_node`).
// SIZE (inlineout1): out of line, as `alloc_synthetic_node_in`.
#[inline(never)]
#[must_use]
pub fn new_synthetic_node_list_in(
    ast: &Ast,
    print: bool,
    nodes: &[Node],
    loc: TextRange,
) -> NodeList {
    let list = ts_list(
        ast,
        nodes,
        loc,
        false,
        crate::astdata::ModifierFlags::default(),
    );
    NodeList::synthetic(push_own_list_in(ast, print, OwnList::List(list)))
}

/// Go `f.NewModifierList(nodes)` with a given `Loc`. `modifier_flags()` in
/// node.rs recomputes `ModifiersToFlags(nodes)`, as the Go factory does.
#[must_use]
pub fn new_synthetic_modifier_list(ast: &Ast, nodes: &[Node], loc: TextRange) -> ModifierList {
    new_synthetic_modifier_list_in(ast, false, nodes, loc)
}

/// `new_synthetic_modifier_list` (`print`: see `new_synthetic_node_list_in`).
#[must_use]
pub fn new_synthetic_modifier_list_in(
    ast: &Ast,
    print: bool,
    nodes: &[Node],
    loc: TextRange,
) -> ModifierList {
    let flags = crate::astdata::ModifierFlags(modifiers_to_flags(ast, nodes).0);
    let list = ts_list(ast, nodes, loc, false, flags);
    ModifierList::synthetic(push_own_list_in(ast, print, OwnList::List(list)))
}

/// A list value to store inside new synthetic `NodeData`: the index of a
/// new list of the arena, which the node's owner owns (`print`: see
/// `new_synthetic_node_list_in`). Go stores the `*NodeList` pointer; a list
/// that already is synthetic is copied as is, and a parsed list is rebuilt
/// over alias ids with its own `Loc`.
// PORT: a synthetic node that takes a list gets a copy, so the list has the
// lifetime of the node. `NodeList` equality on the copy is false where Go
// compares equal pointers.
// SIZE (inlineout1): out of line, as `alloc_synthetic_node_in`.
#[inline(never)]
#[must_use]
pub fn synthetic_list_value(
    ast: &Ast,
    print: bool,
    list: NodeList,
) -> Option<crate::astdata::NodeList> {
    let copy = list_copy(ast, list)?;
    Some(own_list_field(ast, print, copy))
}

/// The list that a list value copies, or `None` for Go `nil`.
fn list_copy(ast: &Ast, list: NodeList) -> Option<SyntheticListData> {
    if list.is_nil() {
        return None;
    }
    Some(match list.synthetic_list() {
        // A freed list (latched) copies as nil.
        Some(l) => with_synthetic_list(ast, l, SyntheticListData::clone)?,
        None => {
            let nodes = list.nodes(ast).to_vec();
            ts_list(
                ast,
                &nodes,
                list.loc(ast),
                list.stored_trailing_comma(ast),
                crate::astdata::ModifierFlags::default(),
            )
        }
    })
}

/// Like `synthetic_list_value` for a list field that astdata requires. Go
/// `nil` becomes an empty list with an undefined `Loc`.
// PORT: Go keeps `nil`; `NodeList::is_nil` on that field is false here.
// SIZE (inlineout1): out of line, as `alloc_synthetic_node_in`.
#[inline(never)]
#[must_use]
pub fn synthetic_req_list_value(
    ast: &Ast,
    print: bool,
    list: NodeList,
) -> crate::astdata::NodeList {
    synthetic_list_value(ast, print, list).unwrap_or_else(|| {
        let empty = ts_list(ast, &[], TextRange::undefined(), false, Default::default());
        own_list_field(ast, print, empty)
    })
}

/// A modifier list value to store inside new synthetic `NodeData` (see
/// `synthetic_list_value`).
#[must_use]
pub fn synthetic_modifiers_value(
    ast: &Ast,
    print: bool,
    modifiers: ModifierList,
) -> Option<crate::astdata::ModifierList> {
    let copy = modifiers_copy(ast, modifiers)?;
    Some(crate::astdata::ModifierList {
        list: own_list_field(ast, print, copy),
    })
}

// The values of a Go data write on node `n` (`node.AsX().Field = v`, as
// `replace_node_data` stores it): ids and lists in the space of `n` (its
// store, or the synthetic space). For a synthetic node a new list goes to
// the owner of `n`, as the new data does (`replace_synthetic_ast_node`), so
// it lives as long as the data that names it. A list of another owner would
// die before that data, or live longer (astshrink2).

/// A modifiers field of the new data of node `n` (`set_node_modifiers`).
#[must_use]
pub fn node_modifiers_value(
    ast: &Ast,
    n: Node,
    modifiers: ModifierList,
) -> Option<crate::astdata::ModifierList> {
    if is_store_node(ast, n) {
        return crate::ast::store::store_modifiers_value(ast, n.file_index(), modifiers);
    }
    Some(crate::astdata::ModifierList {
        list: push_node_owner_list(ast, n, modifiers_copy(ast, modifiers)?),
    })
}

/// Adds `list` to the arena in the owner of synthetic node `n`.
/// `NO_LIST`, with an internal error latched, when it cannot be made.
fn push_node_owner_list(ast: &Ast, n: Node, list: SyntheticListData) -> crate::astdata::NodeList {
    let pushed = arena_mut(ast).map(|mut a| {
        let owner = a.slot_owner(slot_index(n))?;
        a.push_list(owner, OwnList::List(list))
    });
    crate::astdata::NodeList::new(
        pushed
            .and_then(|pushed| latched(ast, pushed))
            .unwrap_or(NO_LIST),
    )
}

/// The list that a modifier list value copies, or `None` for Go `nil`.
fn modifiers_copy(ast: &Ast, modifiers: ModifierList) -> Option<SyntheticListData> {
    if modifiers.is_nil() {
        return None;
    }
    Some(match modifiers.synthetic_list() {
        // A freed list (latched) copies as nil.
        Some(m) => with_synthetic_list(ast, m, SyntheticListData::clone)?,
        None => {
            let nodes = modifiers.nodes(ast).to_vec();
            ts_list(
                ast,
                &nodes,
                modifiers.loc(ast),
                modifiers.node_list().stored_trailing_comma(ast),
                crate::astdata::ModifierFlags(modifiers_to_flags(ast, &nodes).0),
            )
        }
    })
}

/// Adds `list` to the arena for a list field of new node data.
fn own_list_field(ast: &Ast, print: bool, list: SyntheticListData) -> crate::astdata::NodeList {
    crate::astdata::NodeList::new(push_own_list_in(ast, print, OwnList::List(list)).index)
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
mod tests {
    use super::*;

    #[test]
    fn synthetic_lists_keep_go_pointer_identity() {
        let ast = &Ast::for_tests();
        let f = NodeFactory::new(ast);
        let a = f.new_identifier("a");
        let statements = f.new_node_list(&[a]);
        let block = f.new_block(statements, false);

        // Reads of one list field give one list. The node data holds a
        // copy of the factory list (`synthetic_list_value`).
        let read = block.statement_list(ast);
        assert_eq!(read, block.statement_list(ast));
        assert_eq!(read.list_ptr(ast), block.statement_list(ast).list_ptr(ast));
        assert_ne!(read, statements);
        assert_eq!(read.nodes(ast).to_vec(), vec![a]);
        assert_eq!(a.text(ast), "a");

        // A data write of a copy of the data keeps the list: node data
        // names its list by index (astshrink1), as a Go struct copy keeps
        // its `*NodeList` pointer. The old handle still reads the list.
        replace_node_data(ast, block, with_ast_data(ast, block, |d| d.to_boxed()));
        assert_eq!(block.statement_list(ast), read);
        assert_eq!(read.nodes(ast).get(0), a);

        assert!(synthetic_slot_count(ast) > 1);
    }

    // Node data and factory lists fill chunks. A new chunk does not move an
    // earlier entry, and a read that holds a node can make more nodes.
    #[test]
    fn synthetic_entries_stay_in_place_across_chunks() {
        let ast = &Ast::for_tests();
        let f = NodeFactory::new(ast);
        let first = f.new_identifier("first");
        let list = f.new_node_list(&[first]);
        let ptr = list.list_ptr(ast);
        let last = with_ast_data(ast, first, |_| {
            let mut last = NodeList::NIL;
            for i in 0..2 * DATA_CHUNK.max(LIST_CHUNK) {
                last = f.new_node_list(&[f.new_identifier(format!("n{i}"))]);
            }
            last
        });
        assert_eq!(list.list_ptr(ast), ptr);
        assert_eq!(list.nodes(ast).to_vec(), vec![first]);
        assert_eq!(first.text(ast), "first");
        let last_text = format!("n{}", 2 * DATA_CHUNK.max(LIST_CHUNK) - 1);
        assert_eq!(last.nodes(ast).get(0).text(ast), last_text);
    }

    /// The message of a caught panic.
    fn panic_message(payload: &(dyn std::any::Any + Send)) -> Option<&str> {
        payload
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| payload.downcast_ref::<&str>().copied())
    }

    // A handle means nothing without its `Ast`: one slot number is a node of
    // each arena, and a dropped `Ast` leaves the nodes of another.
    #[test]
    fn a_node_belongs_to_the_arena_of_its_ast() {
        let (first, second) = (Ast::for_tests(), Ast::for_tests());
        let a = NodeFactory::new(&first).new_identifier("a");
        let b = NodeFactory::new(&second).new_identifier("b");
        assert_eq!(a, b, "the test needs one handle for two nodes");
        assert_eq!(a.text(&first), "a");
        assert_eq!(b.text(&second), "b");
        drop(first);
        assert_eq!(b.text(&second), "b");
    }

    // The arena goes with its `Ast`.
    #[test]
    fn a_dropped_ast_frees_its_synthetic_nodes() {
        let ast = Ast::for_tests();
        let a = NodeFactory::new(&ast).new_identifier("a");
        let chunk = data_chunk_of(&ast, a);
        assert!(chunk.upgrade().is_some());
        drop(ast);
        assert!(chunk.upgrade().is_none());
    }

    // Go `SetModifiers` (ast_generated.go:11904) has a case for 31 kinds.
    // An enum member and a function type have a modifiers field, but Go has
    // no case for them, so the call leaves them as they were. A kind with a
    // case (a type parameter) gets the list.
    #[test]
    fn set_node_modifiers_skips_the_kinds_that_go_skips() {
        let ast = &Ast::for_tests();
        let f = NodeFactory::new(ast);
        let mods = f.new_modifier_list(&[f.new_modifier(SyntaxKind::ExportKeyword)]);
        let member = f.new_enum_member(f.new_identifier("a"), Node::NIL);
        let any = f.new_keyword_type_node(SyntaxKind::AnyKeyword);
        let function_type = f.new_function_type_node(NodeList::NIL, f.new_node_list(&[]), any);
        let t = f.new_type_parameter_declaration(
            ModifierList::NIL,
            f.new_identifier("T"),
            Node::NIL,
            Node::NIL,
            Node::NIL,
        );
        for n in [member, function_type, t] {
            set_node_modifiers(ast, n, mods);
        }
        assert!(member.modifiers(ast).is_nil());
        assert!(function_type.modifiers(ast).is_nil());
        assert_eq!(t.modifiers(ast).nodes(ast).len(), 1);
    }

    // `set_node_modifiers` on a synthetic node puts the new list in the
    // owner of the node, with its new data, not in the owner of the print
    // call that writes it. So a node of the `Ast` keeps its modifiers after the
    // call ends.
    #[test]
    fn set_node_modifiers_puts_the_list_in_the_node_owner() {
        let ast = &Ast::for_tests();
        let f = NodeFactory::new(ast);
        let printer = NodeFactory::new(ast);
        printer.set_print_owned();
        let export = f.new_modifier(SyntaxKind::ExportKeyword);
        let mods = f.new_modifier_list(&[export]);
        let parameter = f.new_type_parameter_declaration(
            ModifierList::NIL,
            f.new_identifier("a"),
            Node::NIL,
            Node::NIL,
            Node::NIL,
        );

        enter_print_scope(ast);
        set_node_modifiers(ast, parameter, mods);
        printer.new_identifier("the call makes a node");
        exit_print_scope(ast).expect("an unpinned call frees");

        assert_eq!(parameter.modifiers(ast).nodes(ast).to_vec(), vec![export]);
    }

    /// The number of chunks of each table of the print owner of `ast`.
    fn print_chunk_counts(ast: &Ast) -> (usize, usize, usize) {
        let a = ast.synthetic.borrow();
        let c = &a.print.chunks;
        (c.slots.len(), c.datas.len(), c.lists.len())
    }

    /// The panic message of `read`, or `None` when it does not panic.
    /// The first internal error that `read` latches in `ast`, if any (a
    /// read of a freed entry latches one and reads a neutral value).
    fn read_failure<R>(ast: &Ast, read: impl FnOnce() -> R) -> Option<String> {
        let _ = crate::ast::store::take_failures(ast);
        let _ = read();
        crate::ast::store::take_failures(ast).into_iter().next()
    }

    // The end of a print scope frees the nodes and lists of the to-string
    // factory made in it: a read of one panics. The nodes of other
    // factories and of earlier calls stay, and a handle is never used again.
    #[test]
    fn print_scope_frees_the_nodes_of_its_call() {
        let ast = &Ast::for_tests();
        let printer = NodeFactory::new(ast);
        printer.set_print_owned();
        let plain = NodeFactory::new(ast);
        let before = printer.new_identifier("before");

        enter_print_scope(ast);
        let a = printer.new_identifier("a");
        let list = printer.new_node_list(&[a, before]);
        let block = printer.new_block(list, false);
        let cloned = printer.new_synthetic_node_list(&[a], TextRange::new(-1, -1));
        let other = plain.new_identifier("other");
        assert!(is_print_node(ast, a) && is_print_node(ast, block));
        assert!(!is_print_node(ast, before) && !is_print_node(ast, other));
        assert_eq!(
            block.statement_list(ast).nodes(ast).to_vec(),
            vec![a, before]
        );
        let ranges = exit_print_scope(ast).expect("an unpinned call frees");

        let freed: Vec<Node> = print_range_nodes(&ranges).collect();
        assert_eq!(freed, vec![a, block]);
        for read in [
            read_failure(ast, || a.text(ast)),
            read_failure(ast, || block.kind(ast)),
        ] {
            assert_eq!(read.as_deref(), Some(ArenaError::PrintFreed.message()));
        }
        assert_eq!(
            read_failure(ast, || list.nodes(ast).to_vec()).as_deref(),
            Some(ArenaError::PrintFreed.message())
        );
        assert_eq!(
            read_failure(ast, || cloned.nodes(ast).to_vec()).as_deref(),
            Some(ArenaError::PrintFreed.message())
        );
        assert_eq!(before.text(ast), "before");
        assert_eq!(other.text(ast), "other");

        // Outside a scope the to-string factory makes ordinary nodes.
        let after = printer.new_identifier("after");
        assert!(!is_print_node(ast, after));
        enter_print_scope(ast);
        let b = printer.new_identifier("b");
        assert!(b != a && b != block && b != after);
        exit_print_scope(ast);
        assert_eq!(after.text(ast), "after");
    }

    // A print scope is one of its `Ast`: the to-string factory of another `Ast`
    // makes ordinary nodes, and the end of the scope frees none of them.
    #[test]
    fn a_print_scope_belongs_to_its_ast() {
        let (first, second) = (Ast::for_tests(), Ast::for_tests());
        let printer = NodeFactory::new(&second);
        printer.set_print_owned();
        enter_print_scope(&first);
        let node = printer.new_identifier("node");
        assert!(!is_print_node(&second, node));
        pin_print_scope(&second);
        assert!(!second.synthetic.borrow().print.pinned);
        exit_print_scope(&first);
        assert_eq!(node.text(&second), "node");
    }

    // Go `nextAutoGenerateId` counts per `Ast` here, as the node ids do.
    #[test]
    fn each_ast_counts_its_auto_generate_ids() {
        let (first, second) = (Ast::for_tests(), Ast::for_tests());
        assert_eq!(
            [next_auto_generate_id(&first), next_auto_generate_id(&first)],
            [1, 2]
        );
        assert_eq!(next_auto_generate_id(&second), 1);
    }

    // A pinned call keeps its nodes: they go to the `Ast`, also behind the
    // emptied cells of an earlier call in the same data chunk.
    #[test]
    fn a_pinned_print_scope_keeps_its_nodes() {
        let ast = &Ast::for_tests();
        let printer = NodeFactory::new(ast);
        printer.set_print_owned();
        let own = printer.new_identifier("own");
        enter_print_scope(ast);
        let gone = printer.new_identifier("gone");
        exit_print_scope(ast);

        enter_print_scope(ast);
        let kept = printer.new_identifier("kept");
        let list = printer.new_node_list(&[kept]);
        pin_print_scope(ast);
        assert_eq!(exit_print_scope(ast), None);
        assert!(!is_print_node(ast, kept));
        assert_eq!(print_chunk_counts(ast), (0, 0, 0));
        assert_eq!(kept.text(ast), "kept");
        assert_eq!(list.nodes(ast).to_vec(), vec![kept]);
        assert_eq!(
            read_failure(ast, || gone.text(ast)).as_deref(),
            Some(ArenaError::PrintFreed.message())
        );

        // The next call starts new chunks, and the `Ast` keeps filling its own.
        enter_print_scope(ast);
        let next = printer.new_identifier("next");
        exit_print_scope(ast);
        assert!(read_failure(ast, || next.text(ast)).is_some());
        let later = printer.new_identifier("later");
        assert_eq!(later.text(ast), "later");
        assert_eq!(slot_index(later) / SLOT_CHUNK, slot_index(own) / SLOT_CHUNK);
        assert!(data_chunk_of(ast, later).ptr_eq(&data_chunk_of(ast, own)));
    }

    // A nested scope joins the outermost one: its nodes live until the
    // outermost scope ends.
    #[test]
    fn nested_print_scopes_free_at_the_outermost_end() {
        let ast = &Ast::for_tests();
        let printer = NodeFactory::new(ast);
        printer.set_print_owned();
        enter_print_scope(ast);
        let outer = printer.new_identifier("outer");
        enter_print_scope(ast);
        let inner = printer.new_identifier("inner");
        assert_eq!(exit_print_scope(ast), None);
        assert_eq!(inner.text(ast), "inner");
        let late = printer.new_identifier("late");
        let ranges = exit_print_scope(ast).expect("the outermost scope frees");
        assert_eq!(
            print_range_nodes(&ranges).collect::<Vec<_>>(),
            vec![outer, inner, late]
        );
        for n in [outer, inner, late] {
            assert!(read_failure(ast, || n.text(ast)).is_some());
        }
    }

    // Calls across many chunks: each ended call's nodes panic, the full
    // chunks go, and the print owner keeps one chunk per table.
    #[test]
    fn print_scopes_free_full_chunks() {
        let ast = &Ast::for_tests();
        let printer = NodeFactory::new(ast);
        printer.set_print_owned();
        let mut last = Vec::new();
        for i in 0..3 * SLOT_CHUNK {
            enter_print_scope(ast);
            let id = printer.new_identifier(format!("n{i}"));
            let list = printer.new_node_list(&[id, id]);
            last = vec![printer.new_type_literal_node(list)];
            assert_eq!(list.nodes(ast).len(), 2);
            exit_print_scope(ast).expect("an unpinned call frees");
            assert!(print_chunk_counts(ast).0 <= 1);
        }
        assert_eq!(print_chunk_counts(ast), (1, 1, 1));
        assert!(read_failure(ast, || last[0].kind(ast)).is_some());
        // Freed slots stay in the kept chunk; the rest went.
        assert!(synthetic_live_slot_count(ast) <= 1 + SLOT_CHUNK);
    }

    // A scope that ends while its call panics keeps the call's nodes.
    #[test]
    fn a_print_scope_that_unwinds_keeps_its_nodes() {
        struct Scope<'a>(&'a Ast);
        impl Drop for Scope<'_> {
            fn drop(&mut self) {
                assert_eq!(exit_print_scope(self.0), None);
            }
        }
        let ast = &Ast::for_tests();
        let printer = NodeFactory::new(ast);
        printer.set_print_owned();
        let made = std::cell::Cell::new(Node::NIL);
        let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            enter_print_scope(ast);
            let _scope = Scope(ast);
            made.set(printer.new_identifier("made"));
            panic!("in a to-string call");
        }));
        assert!(caught.is_err());
        assert_eq!(made.get().text(ast), "made");
    }

    impl<T> ChunkTable<T> {
        /// Test check: `live` counts the chunks of `near`.
        fn assert_live(&self) {
            assert_eq!(self.live, self.near.iter().flatten().count(), "live");
        }
    }

    // edleak3: a table whose chunks are mostly freed moves its base past
    // them. The live chunks below the base stay readable, a freed number
    // stays a hole, and numbers never move.
    #[test]
    fn chunk_table_compacts_past_freed_numbers() {
        let count = 4 * COMPACT_MIN_EMPTY;
        let live = |c: usize| c % 512 == 0 || c >= count - 16;
        let mut table = ChunkTable::new();
        for c in 0..count {
            table.push(c);
        }
        table.assert_live();
        for c in (0..count).filter(|&c| !live(c)) {
            assert_eq!(table.take(c), Some(c));
        }
        table.assert_live();
        table.compact();
        table.assert_live();
        assert_eq!(table.base, count - 16, "the base moved to the live tail");
        assert_eq!(table.near.len(), 16, "near holds the live tail");
        assert_eq!(table.live, 16);
        assert_eq!(
            table.far.len(),
            (0..count - 16).filter(|&c| live(c)).count()
        );
        assert_eq!(table.len(), count, "numbers never move");
        for c in 0..count {
            assert_eq!(table.get(c), live(c).then_some(&c), "chunk {c}");
        }
        assert_eq!(
            table.iter().count(),
            (0..count).filter(|&c| live(c)).count()
        );
        assert_eq!(table.take(512), Some(512));
        assert_eq!(table.get(512), None, "a freed number below the base");
        table.assert_live();
        table.push(count);
        assert_eq!(table.get(count), Some(&count));
        table.assert_live();
    }

    // followups59: when the trigger holds but no cut drops more empty
    // entries than 4 per live chunk it moves (live chunks at the front,
    // holes after them), compact moves nothing, and it scans again only
    // when more entries are empty.
    #[test]
    fn chunk_table_waits_for_more_holes_when_no_cut_pays() {
        // 3 * front <= holes <= 4 * front: the trigger holds, no cut pays.
        let (front, holes) = (300, COMPACT_MIN_EMPTY + 76);
        let mut table = ChunkTable::new();
        for c in 0..front + holes {
            table.push(c);
        }
        for c in front..front + holes {
            table.take(c);
        }
        table.compact();
        table.assert_live();
        assert_eq!((table.base, table.far.len()), (0, 0), "no cut");
        assert_eq!(table.no_cut_empty, holes);
        table.compact();
        assert_eq!(table.no_cut_empty, holes, "no new hole, no scan");
        let next = table.len();
        table.push(next);
        table.take(next);
        table.compact();
        assert_eq!(table.base, 0, "one more hole still does not pay");
        assert_eq!(table.no_cut_empty, holes + 1, "a new hole, a new scan");
        // Holes at the front make a cut pay: 100 holes and 200 live chunks
        // before the 1,101 holes.
        for c in 0..100 {
            table.take(c);
        }
        table.compact();
        table.assert_live();
        assert_eq!(table.base, next + 1, "the base moved past every hole");
        assert_eq!(table.far.len(), front - 100);
        assert_eq!(
            (table.near.len(), table.live, table.no_cut_empty),
            (0, 0, 0)
        );
        assert_eq!(table.get(150), Some(&150));
        assert_eq!(table.get(50), None);
    }

    /// One to-string call of `printer` that fills `chunks` chunks of the
    /// slot and data tables: its end leaves a hole for each of them but the
    /// last, and the tables compact. Returns the first and last node.
    fn print_call(ast: &Ast, printer: &NodeFactory, chunks: usize) -> (Node, Node) {
        enter_print_scope(ast);
        let first = printer.new_identifier("first");
        let mut last = first;
        for _ in 1..chunks * SLOT_CHUNK.max(DATA_CHUNK) {
            last = printer.new_identifier("last");
        }
        exit_print_scope(ast).expect("an unpinned call frees");
        (first, last)
    }

    // edleak3: the chunks of a large to-string call leave the tables
    // (`ChunkTable::compact`). A node of the `Ast` made before stays readable
    // from below the base, and a node of the call panics. followups59: a new
    // node of the `Ast` fills its open chunk, which is below the base.
    #[test]
    fn freed_print_chunks_leave_the_tables() {
        let ast = &Ast::for_tests();
        let printer = NodeFactory::new(ast);
        printer.set_print_owned();
        let f = NodeFactory::new(ast);
        let kept = f.new_identifier("kept");
        let (first, last) = print_call(ast, &printer, 2 * COMPACT_MIN_EMPTY);
        let kept_chunk = slot_index(kept) / SLOT_CHUNK;
        {
            let a = ast.synthetic.borrow();
            for (name, base, near, live, far) in [
                (
                    "slots",
                    a.slots.base,
                    a.slots.near.len(),
                    a.slots.live,
                    a.slots.far.len(),
                ),
                (
                    "datas",
                    a.datas.base,
                    a.datas.near.len(),
                    a.datas.live,
                    a.datas.far.len(),
                ),
            ] {
                assert!(base > 0, "{name}: base {base}");
                assert!(
                    near - live < COMPACT_MIN_EMPTY,
                    "{name}: {near} entries, {live} live"
                );
                assert_eq!(far, 1, "{name}: the chunk of the `Ast` is in far");
            }
            assert!(a.slots.far.contains_key(&kept_chunk));
            a.slots.assert_live();
            a.datas.assert_live();
        }
        assert_eq!(kept.text(ast), "kept");
        assert_eq!(
            read_failure(ast, || first.kind(ast)).as_deref(),
            Some(ArenaError::Freed.message())
        );
        assert_eq!(
            read_failure(ast, || last.kind(ast)).as_deref(),
            Some(ArenaError::PrintFreed.message())
        );
        let new = f.new_identifier("new");
        assert_eq!(new.text(ast), "new");
        assert_eq!(
            slot_index(new) / SLOT_CHUNK,
            kept_chunk,
            "the open chunk of the `Ast`"
        );
        assert!(kept_chunk < ast.synthetic.borrow().slots.base);
    }
}
