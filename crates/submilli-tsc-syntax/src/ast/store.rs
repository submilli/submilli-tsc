//! The node store of a compilation (`Ast`): the Go nodes that the ported parser
//! creates, per file, and everything a node read needs.
//!
//! Go parser nodes are ordinary `*ast.Node` values made by `ast.NodeFactory`.
//! Here each parsed file gets one store. The store id is the file id, so a
//! store node is a normal `Node` handle: high 32 bits are the file id, low 32
//! bits are the slot index + 1. File ids start at 0 in each `Ast`, so a handle
//! means something only with the `Ast` that made it (`docs/architecture.md`).
//!
//! Each slot has a record (the mutable Go `NodeBase` fields: parent, flags,
//! loc), a kind in the kind column, its child ids (`NodeKids`) and its node
//! data, which the store owns (`OwnedAst`). Child ids inside that data are slot
//! indexes of the same store:
//! - a child in the same file uses its own slot index;
//! - a child from another file or a synthetic child (Go shares the pointer)
//!   uses an alias slot, which `Node::new` resolves to that node;
//! - Go `nil` in a field that astdata stores as a required `NodeId` uses
//!   slot 0, which resolves to `Node::NIL`.
//!
//! `node.rs` reads kind, loc, flags and parent from the record of every
//! parsed node. Only synthetic nodes have no store.
//!
//! Phases of a store:
//! - Build: the parser writes the stores of its `Ast` (`BuildStores`). The
//!   record and the data can change until the parser finishes the file
//!   (`finishNode`, parent setting, JSDoc flags, reparser.go writes). Then the
//!   parser freezes the file, which also builds the per-store tables that the
//!   publish keeps.
//! - Published: the loader calls `publish_file_stores` with the `LoadedFile` of
//!   each build store, once. The stores become `FileBlock`s, set once in the
//!   `Ast`, and only the binder writes them from then on. A read of a published
//!   node borrows the `Ast` and nothing else: it needs no `RefCell` borrow, and
//!   a reference into a block lives as long as the `Ast` does.
//!
//! The binder writes the symbol, the flow node and the added flags of each
//! node into its record while it binds (`BindRecords`; `bind_store_records`
//! writes them at the install of a compact bind). The other binder fields go
//! to `LoadedFile::node_bind`, by the index in the record.

use crate::astdata::{AstData, BoxedData, NodeData};
use crate::frontend::parser::SourceFileParseOptions;
use crate::prelude::*;
use std::cell::{Cell, OnceCell};
use std::rc::Rc;

/// Slot 0: Go `nil` stored in a astdata field that has no `Option`.
const NIL_SLOT: u32 = 0;

/// Position that marks a Go `nil` list in a astdata list field that has no
/// `Option`. Go positions are byte offsets, so they never reach it, and
/// `u32::MAX` is already the undefined position `-1`.
// PORT: astdata cannot change under the R97 rules. For store nodes the factory
// stores Go `nil` in a required list field as an empty list at this position,
// and `NodeList::is_nil` reads it back as nil (plan risk 1).
pub const NIL_LIST_POS: u32 = u32::MAX - 1;

/// The Go kind and the mutable Go `NodeBase` fields of a store node, as the
/// node reads see them: the value form of its `NodeRecord`
/// (`NodeRecord::header`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeHeader {
    /// Go `node.Parent`.
    pub parent: Node,
    pub loc: TextRange,
    pub flags: NodeFlags,
    pub kind: SyntaxKind,
    /// Set by `mark_source_file_roots`: Go `GetSourceFileOfNode(node)` is the
    /// root of this store (`FileStore::root`). False means "walk the parents".
    source_file_is_root: bool,
    /// Set when the slot is made or its data is replaced, for an Identifier
    /// or PrivateIdentifier slot: Go `scanner.GetIdentifierToken(node.Text())
    /// != KindIdentifier` (`frozen_store_text_is_keyword`). False for other
    /// slots.
    text_is_keyword: bool,
}

impl NodeHeader {
    /// The stored form of `parent` for a node of store `file`.
    #[inline]
    fn stored_parent(file: usize, parent: Node) -> Node {
        if parent.is_some() && parent.file_index() == file {
            handle(LOCAL_STORE, slot_word(parent))
        } else {
            parent
        }
    }
}

/// The Go nodes of one file while it is parsed. Slot `i` is `kinds[i]`,
/// `records[i]`, `kids[i]` and the data of `owned`. `publish` makes the file's
/// `FileBlock` from it. The default value is an empty placeholder with no slots.
#[derive(Default)]
struct FileStore {
    /// The interned name of the file.
    file_name: Name,
    /// The file text, which the store shares with its parse and program inputs.
    text: FileText,
    /// AST node records, step 1: the `NodeRecord` of every slot, pushed when
    /// the slot is made and written by the parse (`get_mut`).
    records: Vec<NodeRecord>,
    /// AST node records, step 4: the Go `node.Kind` of every slot
    /// (`Unknown` for the nil slot and alias slots), pushed with its record.
    kinds: Vec<SyntaxKind>,
    /// AST node records, step 2: the parents in another store of node
    /// slots (`ParentCode`), in the order the parse wrote them.
    foreign_parents: Vec<Node>,
    /// AST node records, step 1: the `NodeKids` of every slot, pushed with
    /// its record and made again when its data is replaced. U1 (d): the only
    /// copy of the text of a node that `alloc_store_name_node` or
    /// `alloc_store_shared_name_node` made (`store_identifier_name`).
    // PERF: the text is interned and the child ids are read while the new
    // node data is hot, not in a pass over every slot after the parse,
    // which loaded each data box again when it was cold.
    kids: Vec<NodeKids>,
    /// The astdata nodes and lists of the file, and what the parse keeps for
    /// the publish.
    owned: OwnedAst,
    /// Alias slot of each foreign node, so one node gets one slot.
    aliases: FxHashMap<Node, u32>,
    /// Set when the parser has finished the file.
    frozen: bool,
    /// Slot of the SourceFile node that `mark_source_file_roots` found when
    /// the file was frozen, or 0 (the nil slot).
    root_slot: u32,
    /// `file_store_parser_flags`, made when the file is frozen. The loader
    /// takes it once.
    parser_flags: Option<Vec<NodeFlags>>,
    /// Go `file.hasLazyJSDoc`, set by `finishSourceFile`, with the inputs that
    /// Go `parseJSDocForNode` reads from the file (`ParseOptions()` and
    /// `ScriptKind`; the text is `text`). Node reads use it until the file is
    /// published. Then the `SourceFileInfo` of the file keeps the options and
    /// the script kind (`program::resolve_lazy_js_doc`).
    lazy_js_doc: Option<(SourceFileParseOptions, ScriptKind)>,
    /// The SourceFile node of this store, set by `publish`.
    root: Node,
    /// Set when the file is frozen, by the pass that makes `facts`,
    /// `bind_estimate` and `links` (`make_facts`).
    facts_made: bool,
    /// Made by `make_facts`, valid when `facts_made` is set.
    facts: StoreFacts,
    /// R2-5: the `SlotLinks` of every slot (`BlockFile::links`). Moved
    /// from `build_links` by `make_facts`.
    links: Box<[SlotLinks]>,
    /// R2-5 while the parser runs: the `links` entry of every slot, pushed
    /// (`SlotLinks::NONE`) when the slot is made and written by
    /// `StoreChildLinks` and `replace_store_node_data`.
    build_links: Vec<SlotLinks>,
    /// U1 (e): binder capacity hints, made with `facts`.
    bind_estimate: BindEstimate,
    /// What `make_facts` needs from the slots, kept as they are made and
    /// written (`BuildFacts`).
    build_facts: BuildFacts,
    /// The identifier name cache of the `Ast` while the parse of this store
    /// runs (`identifier_name`): `new_file_store` moves it here and `end_parse`
    /// gives it back.
    // PERF: identparse1. A name slot reads the cache with no second lookup and
    // no `RefCell` borrow.
    idents: Option<Box<IdentNames>>,
}

/// storefast1: the parts of `StoreFacts` and `BindCounts` that the slots of
/// an unfinished store give, kept as the slots are made (`kind`) and their
/// flags written (`flags`). Slot kinds never change, so `make_facts` reads
/// no record or kind for them. For the parent and deprecated tag facts it
/// reads the records only when a parent in another store or a flags write
/// with the tag was seen.
// PERF: storefast1. `make_facts` loaded every record and kind of the store
// at the freeze (Go has no such pass): 0.88 G instructions on VS Code.
#[derive(Default)]
struct BuildFacts {
    counts: BindCounts,
    has_alias_slot: bool,
    has_export_alias_kind: bool,
    has_flow_constraint_kind: bool,
    /// A flags write of a slot had `POSSIBLY_CONTAINS_DEPRECATED_TAG`.
    deprecated_tag_written: bool,
}

impl BuildFacts {
    /// A new node slot of kind `kind` (`StoreFacts::add` and
    /// `BindCounts::add` of its kind).
    #[inline]
    fn node(&mut self, kind: SyntaxKind) {
        self.counts.add(kind);
        match kind {
            SyntaxKind::ExportAssignment | SyntaxKind::ExportSpecifier => {
                self.has_export_alias_kind = true;
            }
            SyntaxKind::ConditionalType | SyntaxKind::MappedType => {
                self.has_flow_constraint_kind = true;
            }
            _ => {}
        }
    }

    /// A flags write of `flags` into a slot record.
    #[inline]
    fn flags(&mut self, flags: NodeFlags) {
        self.deprecated_tag_written |=
            flags.intersects(NodeFlags::POSSIBLY_CONTAINS_DEPRECATED_TAG);
    }
}

/// Facts about the slots of one finished store (`FileStore::make_facts`,
/// from `BuildFacts`).
#[derive(Clone, Copy, Debug, Default)]
pub struct StoreFacts {
    /// Every slot after slot 0 holds a node (the store has no alias slot),
    /// so `record_resolve(file, i) == handle(file, i)` for every `i >= 1`,
    /// and a child walk from a node of this store stays in this store.
    pub alias_free: bool,
    /// The parent of every node slot is nil or a node of this store, so a
    /// parent walk from a node of this store stays in this store.
    pub parents_local: bool,
    /// Some node slot has kind `ExportAssignment` or `ExportSpecifier`.
    pub has_export_alias_kind: bool,
    /// Some node slot has kind `ConditionalType` or `MappedType`.
    pub has_flow_constraint_kind: bool,
    /// U4 (CH7): some node slot has the parser flag
    /// `POSSIBLY_CONTAINS_DEPRECATED_TAG`. The parse of a frozen store is
    /// over, and the bind never adds that bit (`BINDER_ADDED_FLAGS` in
    /// node.rs), so without it no node of the store has the bit in Go
    /// `node.Flags` (`frozen_store_lacks_deprecated_tag`).
    pub has_deprecated_tag: bool,
}

impl StoreFacts {
    /// The facts of a store that has only slot 0. `add` adds the others.
    const ONLY_NIL_SLOT: Self = Self {
        alias_free: true,
        parents_local: true,
        has_export_alias_kind: false,
        has_flow_constraint_kind: false,
        has_deprecated_tag: false,
    };

    /// Adds the slot of `record`, after slot 0 (the pass that
    /// `debug_scan_facts` checks `BuildFacts` against).
    #[cfg(debug_assertions)]
    fn add(&mut self, record: &NodeRecord, kind: SyntaxKind) {
        if !record.is_node() {
            self.alias_free = false;
            return;
        }
        if record.has_foreign_parent() {
            self.parents_local = false;
        }
        if record
            .flags()
            .intersects(NodeFlags::POSSIBLY_CONTAINS_DEPRECATED_TAG)
        {
            self.has_deprecated_tag = true;
        }
        match kind {
            SyntaxKind::ExportAssignment | SyntaxKind::ExportSpecifier => {
                self.has_export_alias_kind = true;
            }
            SyntaxKind::ConditionalType | SyntaxKind::MappedType => {
                self.has_flow_constraint_kind = true;
            }
            _ => {}
        }
    }
}

/// U4 (CH6, bind A): two child ids of a node slot, so that `Node::name`,
/// `Node::expression`, `Node::postfix_token` and `Node::question_token` of a
/// published store node need no load of its astdata node and data
/// (`NodeKids`, `frozen_store_child`). C2 adds a third field for
/// `Node::type_`, `Node::initializer`, `Node::type_name` and
/// `Node::type_argument_list`. The ids are store-local
/// slot indexes, like the child ids in the node data. `node.rs`
/// (`store_node_children`) makes the value from the node data with the arm
/// lists of those accessors.
///
/// - `name`: the id of the Go `Name()` child, 0 for nil or for a kind
///   without the field, or `UNKNOWN_ID`.
/// - `other`: a tag in the top two bits and an id below. Each kind has at
///   most one of these fields: `TAG_EXPRESSION` (Go `Expression()`, also
///   tag 0 with id 0 for a kind with none of the fields), `TAG_POSTFIX` (Go
///   `PostfixToken()`) or `TAG_QUESTION` (the node's own Go
///   `QuestionToken` field). All ones (`UNKNOWN_ID`) is unknown.
/// - `typed` (C2): a tag in the top three bits, the `NO_TYPE_ARGUMENTS` bit
///   and an id below, for Go `Type()`, `Initializer()` and
///   `AsTypeReference().TypeName`. `TYPED_TYPE`: `Type()` is the id and
///   `Initializer()` is nil (also id 0 for a node where both are nil, as for
///   a kind with neither field). `TYPED_INITIALIZER`: `Type()` is nil and
///   `Initializer()` is the id. `TYPED_TYPE_WITH_INITIALIZER`: `Type()` is
///   the id, and `Initializer()` is set too but not held. `TYPED_TYPE_NAME`
///   (TypeReference): `TypeName` is the id, `Type()` and `Initializer()`
///   are nil. `NO_TYPE_ARGUMENTS` is set when Go `TypeArgumentList()` is nil
///   and the node data has no list (`Node::type_argument_list` then gives
///   `NodeList::NIL`).
///
/// Unknown means "read the node data": nil and alias slots, the kinds whose
/// accessor arm is not a plain field read (QualifiedName,
/// CaseOrDefaultClause) and an id that does not fit.
// PERF: 12 bytes of the `NodeKids` of the slot. A read is one kids word
// and the per-store record of `Node::new`, not the chain kind table, node
// pointer, node tag, data box, field.
// PERF: perfP2 item 2. Two words, `name` and `other` in one: a struct of two
// scalars comes back from `store_node_children` in two registers. Three
// `u32` fields came back through memory, three 4-byte stores, and the caller
// read `name` and `other` with one 8-byte load right after the call. That
// load cannot take its value from two stores still in the store buffer, so
// it waited for them: two thirds of the cycles of `alloc_store_boxed_slot`
// and of the lib snapshot load (deleted in DEL-005).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotChildren {
    /// `name` in the low half, `other` in the high half.
    name_other: u64,
    typed: u32,
}

impl SlotChildren {
    /// A field value that means "read the node data".
    const UNKNOWN_ID: u32 = u32::MAX;
    const TAG_SHIFT: u32 = 30;
    /// The largest id that `other` can hold.
    const MAX_TAGGED_ID: u32 = (1 << Self::TAG_SHIFT) - 1;
    pub(crate) const TAG_EXPRESSION: u32 = 0;
    pub(crate) const TAG_POSTFIX: u32 = 1;
    pub(crate) const TAG_QUESTION: u32 = 2;
    const TAG_UNKNOWN: u32 = 3;

    const TYPED_TAG_SHIFT: u32 = 29;
    /// C2: Go `TypeArgumentList()` is nil (see the type doc).
    const NO_TYPE_ARGUMENTS: u32 = 1 << 28;
    /// The largest id that `typed` can hold.
    const MAX_TYPED_ID: u32 = Self::NO_TYPE_ARGUMENTS - 1;
    pub(crate) const TYPED_TYPE: u32 = 0;
    pub(crate) const TYPED_INITIALIZER: u32 = 1;
    pub(crate) const TYPED_TYPE_WITH_INITIALIZER: u32 = 2;
    pub(crate) const TYPED_TYPE_NAME: u32 = 3;
    /// Tags 4 to 6 are not used.
    const TYPED_UNKNOWN: u32 = 7;
    /// `typed` when unknown: every read takes the node data. The
    /// `NO_TYPE_ARGUMENTS` bit is clear.
    const TYPED_UNKNOWN_VALUE: u32 = Self::TYPED_UNKNOWN << Self::TYPED_TAG_SHIFT;

    /// The entry of a slot whose data has none of the fields
    /// (`store_node_children`), such as an Identifier: no name,
    /// none of the `other` fields (tag 0, id 0), no type or initializer
    /// (`TYPED_TYPE`, id 0) and no type argument list.
    pub(crate) const NO_FIELDS: Self = Self {
        name_other: 0,
        typed: Self::NO_TYPE_ARGUMENTS,
    };
    /// Every read takes the node data.
    pub(crate) const UNKNOWN: Self = Self {
        name_other: Self::name_other_of(Self::UNKNOWN_ID, Self::UNKNOWN_ID),
        typed: Self::TYPED_UNKNOWN_VALUE,
    };
    /// The `name_other` word of field values `name` and `other`.
    #[inline]
    const fn name_other_of(name: u32, other: u32) -> u64 {
        (name as u64) | ((other as u64) << 32)
    }
    /// The `name` field value.
    #[inline]
    fn name(self) -> u32 {
        low_word(self.name_other)
    }
    /// The `other` field value.
    #[inline]
    fn other(self) -> u32 {
        high_word(self.name_other)
    }

    /// `name` is the name child id (0 for nil or no field, `None` for
    /// unknown); `other` is `(tag, id)` (`None` for unknown). The `typed`
    /// field is unknown (see `with_typed`).
    #[inline]
    pub(crate) fn new(name: Option<u32>, other: Option<(u32, u32)>) -> Self {
        let other = match other {
            Some((tag, id)) if tag < Self::TAG_UNKNOWN && id <= Self::MAX_TAGGED_ID => {
                (tag << Self::TAG_SHIFT) | id
            }
            _ => Self::UNKNOWN_ID,
        };
        Self {
            // `UNKNOWN_ID` itself is not a slot id a store can reach, and
            // it reads as unknown, which is always exact.
            name_other: Self::name_other_of(name.unwrap_or(Self::UNKNOWN_ID), other),
            typed: Self::TYPED_UNKNOWN_VALUE,
        }
    }

    /// C2: this entry with `typed` set from `typed` (`(tag, id)`, `None`
    /// for unknown) and `no_type_arguments`.
    #[inline]
    pub(crate) fn with_typed(self, typed: Option<(u32, u32)>, no_type_arguments: bool) -> Self {
        let typed = match typed {
            Some((tag, id)) if tag <= Self::TYPED_TYPE_NAME && id <= Self::MAX_TYPED_ID => {
                (tag << Self::TYPED_TAG_SHIFT) | id
            }
            _ => Self::TYPED_UNKNOWN_VALUE,
        };
        let no_type_arguments = if no_type_arguments {
            Self::NO_TYPE_ARGUMENTS
        } else {
            0
        };
        Self {
            typed: typed | no_type_arguments,
            ..self
        }
    }

    /// The tag and id of an `other` field value.
    #[inline]
    fn other_parts_of(other: u32) -> (u32, u32) {
        (other >> Self::TAG_SHIFT, other & Self::MAX_TAGGED_ID)
    }

    /// C2: the tag and id of a `typed` field value.
    #[inline]
    fn typed_parts_of(typed: u32) -> (u32, u32) {
        (typed >> Self::TYPED_TAG_SHIFT, typed & Self::MAX_TYPED_ID)
    }

    /// C2: a `typed` field value says Go `TypeArgumentList()` is nil.
    #[inline]
    fn has_no_type_arguments_in(typed: u32) -> bool {
        typed & Self::NO_TYPE_ARGUMENTS != 0
    }

    /// The tag and id of `other`.
    #[cfg(test)]
    fn other_parts(self) -> (u32, u32) {
        Self::other_parts_of(self.other())
    }

    /// C2: the tag and id of `typed`.
    #[cfg(test)]
    fn typed_parts(self) -> (u32, u32) {
        Self::typed_parts_of(self.typed)
    }

    /// C2: Go `TypeArgumentList()` is nil.
    #[cfg(test)]
    fn has_no_type_arguments(self) -> bool {
        Self::has_no_type_arguments_in(self.typed)
    }
}

/// AST node records (`ast-design/study.md`): the Go `NodeBase` fields and
/// the hot binder fields of one slot in 24 bytes (`FileStore::records`).
/// `NodeHeader` is the value form of its parse fields. The parse writes them
/// through `get_mut`; the binder writes its fields into the published record
/// through a shared borrow (`BindRecords`, `bind_store_records`), so those
/// words are `Cell`s.
///
/// - The Go `node.Kind` of the slot is not in its record but in the kind
///   column (`FileStore::kinds`, `FileBlock::kinds`).
/// - `flags`: Go `node.Flags` below `RECORD_BITS`: the parser flags, and
///   after the bind also the bits the binder added (`BINDER_ADDED_FLAGS` in
///   node.rs). In `RECORD_BITS` (the top 3 bits, which no Go `NodeFlags`
///   value uses): `SOURCE_FILE_ROOT`, `TEXT_IS_KEYWORD` and `NO_NODE`.
/// - `loc`: Go `node.Loc`, pos in the low half and end in the high half.
/// - `up` of a node slot: the parent code in the low half (`ParentCode`),
///   and the Go symbol (`SymbolId`) in the high half, 0 before the bind.
///   `up` of the nil slot or an alias slot: the whole target `Node`.
/// - `bind` without `BIND_EXTRA`: the low half of the Go
///   `FlowNodeData().FlowNode` (the flow node is in the same file; 0 is
///   nil). With `BIND_EXTRA`: the other bits are the index + 1 of the
///   binder fields of the node in `FileNodeBind` (`NodeBindExtra`), which
///   hold its flow node too.
///
/// Only the parse and the bind write a record. The bind writes after the
/// publish, and changes only `flags` (it ORs in the bits it adds, so the
/// record bits stay), the high half of `up` and `bind`; a bind that is not
/// installed sets them back (`BindRecords::reset`).
// PERF: step 4 first had an `AtomicU16` kind in the record, read through a
// 512-entry table (safe Rust has no cheaper `u16` to `SyntaxKind`):
// `tsc -p` +1.3% to +2.1% instructions against step 7, and a plain
// `transmute` of the atomic load still +0.6% to +1.1%
// (ast-design/step4b). The column adds 2 bytes per slot.
// PERF: astmem1 P3. 24 bytes, not 32: the record bits are in the top of
// `flags`, and the `bind` word is 32 bits. The extras index of the 60% of
// node slots with no binder data took 4 bytes, and `bits` 4 bytes with its
// padding. A slot with extras (locals containers, exported declarations,
// function-like nodes: about 6% of slots) keeps its flow node in its
// extras entry, so the flow read of every other node is one load, as before.
#[repr(C)]
#[derive(Debug)]
pub struct NodeRecord {
    flags: Cell<u32>,
    bind: Cell<u32>,
    loc: u64,
    up: Cell<u64>,
}

#[allow(clippy::disallowed_macros, reason = "compile-time assertion")]
const _: () = assert!(std::mem::size_of::<NodeRecord>() == 24);

// The bind ORs only `BINDER_ADDED_FLAGS` into a record's `flags`
// (`bind_store_records` checks it), so it keeps the record bits.
#[allow(clippy::disallowed_macros, reason = "compile-time assertion")]
const _: () = assert!(super::node::BINDER_ADDED_FLAGS.0 & NodeRecord::RECORD_BITS == 0);

/// The bit of a `NodeRecord::bind` word that holds an extras index
/// (`NodeBindExtra`), not a flow node.
pub const BIND_EXTRA: u32 = 1 << 31;

/// AST node records, step 2: the low half of `NodeRecord::up` of a node
/// slot. 0 is a nil parent. `1..FOREIGN_PARENT` is a parent in the same
/// store: its slot index + 1, so the handle is `(file << 32) | code`.
/// `FOREIGN_PARENT | i` is a parent in another store (or a synthetic
/// parent): entry `i` of the foreign parents of the store
/// (`FileStore::foreign_parents`, `BlockFile::foreign`).
type ParentCode = u32;

/// The `ParentCode` bit of a parent in another store.
const FOREIGN_PARENT: ParentCode = 1 << 31;

impl NodeRecord {
    /// Go `GetSourceFileOfNode(node)` is the root of the store
    /// (`mark_source_file_roots`).
    const SOURCE_FILE_ROOT: u32 = 1 << 29;
    /// U1 (a): Go `scanner.GetIdentifierToken(node.Text()) !=
    /// KindIdentifier` of an Identifier or PrivateIdentifier slot.
    const TEXT_IS_KEYWORD: u32 = 1 << 30;
    /// The slot holds no node: the nil slot or an alias slot. Its target is
    /// in `up`.
    const NO_NODE: u32 = 1 << 31;
    /// The record bits in the `flags` word. `NodeFlags` ends below bit 29;
    /// a flags write checks it: the parse
    /// writes in `checked_flags`, the bind writes in `bind_store_records`
    /// (`BINDER_ADDED_FLAGS`, which has no record bit).
    const RECORD_BITS: u32 = Self::SOURCE_FILE_ROOT | Self::TEXT_IS_KEYWORD | Self::NO_NODE;

    /// The record of a new node slot: Go `newNode` (undefined loc, nil
    /// parent, no flags).
    #[inline]
    fn node(text_is_keyword: bool) -> Self {
        Self::new(
            if text_is_keyword {
                Self::TEXT_IS_KEYWORD
            } else {
                0
            },
            TextRange::undefined(),
            0,
        )
    }

    /// The nil slot (`target` nil) or an alias slot.
    #[inline]
    fn target(target: Node) -> Self {
        Self::new(Self::NO_NODE, TextRange::undefined(), target.0)
    }

    /// A slot with record bits `bits` (`RECORD_BITS`), no Go flags, word `up`
    /// (see `NodeRecord`) and no binder fields.
    #[inline]
    fn new(bits: u32, loc: TextRange, up: u64) -> Self {
        Self {
            flags: Cell::new(bits & Self::RECORD_BITS),
            bind: Cell::new(0),
            loc: Self::loc_word(loc),
            up: Cell::new(up),
        }
    }

    /// Whether `flags` keeps out of `RECORD_BITS`, as every Go `NodeFlags`
    /// value does: a flags write that does not latches an internal error
    /// (`FileStore::set_slot_flags`, `set_store_node_flags`).
    #[inline]
    fn fits_record(flags: NodeFlags) -> bool {
        flags.0 & Self::RECORD_BITS == 0
    }

    #[inline]
    fn loc_word(loc: TextRange) -> u64 {
        u64::from(loc.pos().cast_unsigned()) | (u64::from(loc.end().cast_unsigned()) << 32)
    }

    /// The record bits (`RECORD_BITS`).
    #[inline]
    fn bits(&self) -> u32 {
        self.flags.get() & Self::RECORD_BITS
    }

    #[inline]
    fn has_bit(&self, bit: u32) -> bool {
        self.bits() & bit != 0
    }

    /// True for a node slot, false for the nil slot and alias slots.
    #[inline]
    fn is_node(&self) -> bool {
        !self.has_bit(Self::NO_NODE)
    }

    #[inline]
    fn flags(&self) -> NodeFlags {
        NodeFlags(self.flags.get() & !Self::RECORD_BITS)
    }

    #[inline]
    fn loc(&self) -> TextRange {
        TextRange::new(
            low_word(self.loc).cast_signed(),
            high_word(self.loc).cast_signed(),
        )
    }

    /// The target of the nil slot or an alias slot (`NO_NODE`).
    #[inline]
    fn target_node(&self) -> Node {
        Node(self.up.get())
    }

    /// The `ParentCode` of a node slot.
    #[inline]
    fn parent_code(&self) -> ParentCode {
        low_word(self.up.get())
    }

    /// The slot index of the parent of a node slot when it is a node of the
    /// same store, else `None` (nil or another store).
    #[inline]
    fn local_parent(&self) -> Option<usize> {
        let code = self.parent_code();
        if code & FOREIGN_PARENT != 0 {
            return None;
        }
        code.checked_sub(1).map(|index| index as usize)
    }

    /// True when the parent of a node slot is in another store.
    #[inline]
    fn has_foreign_parent(&self) -> bool {
        self.parent_code() & FOREIGN_PARENT != 0
    }

    /// The header of this slot of store `file`, whose kind is `kind` and
    /// whose foreign parents are `foreign`, as the node reads see it. The
    /// parent of the nil slot or an alias slot is its target.
    #[inline]
    fn header(&self, kind: SyntaxKind, file: usize, foreign: &[Node]) -> NodeHeader {
        let word = self.flags.get();
        let bits = word & Self::RECORD_BITS;
        let up = self.up.get();
        let code = low_word(up);
        NodeHeader {
            parent: if bits & Self::NO_NODE != 0 {
                Node(up)
            } else if code & FOREIGN_PARENT != 0 {
                // No call and no panic, so a reader that does not use the
                // parent loses this code after inlining. The code is an
                // entry the store pushed (`FileStore::foreign_parent_code`).
                foreign
                    .get((code & !FOREIGN_PARENT) as usize)
                    .copied()
                    .unwrap_or_default()
            } else {
                local_parent_of_code(code, file)
            },
            loc: self.loc(),
            flags: NodeFlags(word & !Self::RECORD_BITS),
            kind,
            source_file_is_root: bits & Self::SOURCE_FILE_ROOT != 0,
            text_is_keyword: bits & Self::TEXT_IS_KEYWORD != 0,
        }
    }

    /// AST node records, step 2: Go `node.Symbol()` of a node slot (nil
    /// before the bind).
    #[inline]
    fn symbol(&self) -> SymbolId {
        SymbolId(high_word(self.up.get()))
    }

    /// AST node records, step 2: the `bind` word (see `NodeRecord`).
    #[inline]
    fn bind_word(&self) -> u32 {
        self.bind.get()
    }

    /// Writes the parent code of a node slot.
    #[inline]
    fn set_parent_code(&mut self, code: ParentCode) {
        let up = self.up.get_mut();
        *up = (*up & !0xffff_ffff) | u64::from(code);
    }

    #[inline]
    fn set_loc(&mut self, loc: TextRange) {
        self.loc = Self::loc_word(loc);
    }

    /// Writes the Go flags and keeps the record bits. A writer checks
    /// `fits_record` first; a bit in `RECORD_BITS` is not written.
    #[inline]
    fn set_flags(&mut self, flags: NodeFlags) {
        let word = self.flags.get_mut();
        *word = (*word & Self::RECORD_BITS) | (flags.0 & !Self::RECORD_BITS);
    }

    /// `set_bit(SOURCE_FILE_ROOT, on)` through a shared borrow:
    /// `mark_roots` reads other records of the store while it writes.
    #[inline]
    fn set_root_bit(&self, on: bool) {
        let word = self.flags.get();
        let word = if on {
            word | Self::SOURCE_FILE_ROOT
        } else {
            word & !Self::SOURCE_FILE_ROOT
        };
        self.flags.set(word);
    }

    /// Sets or clears record bit `bit`, one of `RECORD_BITS`.
    #[inline]
    fn set_bit(&mut self, bit: u32, on: bool) {
        let bit = bit & Self::RECORD_BITS;
        let word = self.flags.get_mut();
        if on {
            *word |= bit;
        } else {
            *word &= !bit;
        }
    }

    /// AST node records, step 2: writes the binder fields of a node slot of
    /// a published store (`bind_store_records`): the symbol into `up`, the
    /// added flags into `flags` (the record bits stay), and the `bind` word.
    /// The bind is the only writer of a published record, and
    /// `bind_store_records` writes each record once. `added` has no record
    /// bit: `bind_store_records`
    /// checks each data entry against `BINDER_ADDED_FLAGS` in release
    /// builds too, and those flags have none (const assert after
    /// `NodeRecord`); a record bit in `added` is not written.
    #[inline]
    fn write_bind(&self, symbol: SymbolId, added: NodeFlags, bind: u32) {
        let added = NodeFlags(added.0 & !Self::RECORD_BITS);
        if symbol.is_some() {
            let up = self.up.get();
            self.up
                .set((up & 0xffff_ffff) | (u64::from(symbol.0) << 32));
        }
        if !added.is_empty() {
            let flags = self.flags.get();
            self.flags.set(flags | added.0);
        }
        if bind != 0 {
            self.bind.set(bind);
        }
    }
}

/// The `ParentCode` of `stored`, nil or a `LOCAL_STORE` handle
/// (`NodeHeader::stored_parent`). `None` for a slot past the codes, which
/// end below `FOREIGN_PARENT`: the writer latches an internal error.
#[inline]
fn local_parent_code(stored: Node) -> Option<ParentCode> {
    let code = low_word(stored.0);
    (code < FOREIGN_PARENT).then_some(code)
}

/// Go `node.Parent` of a node slot of store `file` whose parent code
/// `code` is nil or a slot of the store (not `FOREIGN_PARENT`, which the
/// callers read in the foreign parents; it reads as nil here).
#[inline]
fn local_parent_of_code(code: ParentCode, file: usize) -> Node {
    if code == 0 || code & FOREIGN_PARENT != 0 {
        Node::NIL
    } else {
        Node(((file as u64) << 32) | u64::from(code))
    }
}

/// AST node records, step 1: the child ids and the name or modifier word of
/// one slot in 16 bytes (`FileStore::kids`), next to its `NodeRecord`.
/// `name`, `other` and `typed` are the fields of `SlotChildren` (U4, C2).
/// `word` is the interned Go `node.Text()` (`Name::id`) of an Identifier or
/// PrivateIdentifier slot (U1 (a) (d)), and the U1 (b) modifier bits
/// (`ModifierList::modifier_flags` of the node's own list) of any other
/// slot.
#[derive(Debug)]
pub struct NodeKids {
    name: u32,
    other: u32,
    typed: u32,
    word: u32,
}

#[allow(clippy::disallowed_macros, reason = "compile-time assertion")]
const _: () = assert!(std::mem::size_of::<NodeKids>() == 16);

impl NodeKids {
    /// Every child read takes the node data; no name, no modifier bits. The
    /// nil slot and alias slots.
    #[inline]
    fn unknown() -> Self {
        Self::new(SlotChildren::UNKNOWN, 0)
    }

    #[inline]
    fn new(children: SlotChildren, word: u32) -> Self {
        Self {
            name: children.name(),
            other: children.other(),
            typed: children.typed,
            word,
        }
    }

    /// The word of a slot of kind `kind` with name `name` (U1 (a)) and
    /// modifier bits `modifier_bits` (U1 (b)). The writers give a name only
    /// to a name kind (`slot_text_name`) and modifier bits only to a kind
    /// with a modifier list, which no name kind has.
    #[inline]
    fn word_of(kind: SyntaxKind, name: &Name, modifier_bits: u32) -> u32 {
        if is_name_kind(kind) {
            name.id()
        } else {
            modifier_bits
        }
    }

    #[inline]
    fn children(&self) -> SlotChildren {
        SlotChildren {
            name_other: SlotChildren::name_other_of(self.name, self.other),
            typed: self.typed,
        }
    }

    #[inline]
    fn name_id(&self) -> u32 {
        self.name
    }

    #[inline]
    fn other(&self) -> u32 {
        self.other
    }

    #[inline]
    fn typed(&self) -> u32 {
        self.typed
    }

    #[inline]
    fn word(&self) -> u32 {
        self.word
    }

    /// U1 (a): the name of a slot of name kind `kind`; `Name::default()`
    /// for any other kind.
    #[inline]
    fn text_name(&self, kind: SyntaxKind) -> Name {
        if is_name_kind(kind) {
            Name::from_id(self.word())
        } else {
            Name::default()
        }
    }

    /// U1 (b): the modifier bits of a slot of kind `kind`; 0 for a name
    /// kind.
    #[inline]
    fn modifier_bits(&self, kind: SyntaxKind) -> u32 {
        if is_name_kind(kind) { 0 } else { self.word() }
    }

    #[inline]
    fn set_children(&mut self, children: SlotChildren) {
        self.name = children.name();
        self.other = children.other();
        self.typed = children.typed;
    }

    #[inline]
    fn set_word(&mut self, word: u32) {
        self.word = word;
    }
}

/// Identifier or PrivateIdentifier: a kind whose slot has a U1 (a) name.
#[inline]
fn is_name_kind(kind: SyntaxKind) -> bool {
    matches!(kind, SyntaxKind::Identifier | SyntaxKind::PrivateIdentifier)
}

/// Which `SlotChildren` field `frozen_store_child` reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreChild {
    /// Go `node.Name()`.
    Name,
    /// Go `node.Expression()`.
    Expression,
    /// Go `node.PostfixToken()`.
    PostfixToken,
    /// Go `node.QuestionToken()`: the own field, else the postfix token when
    /// it is a `?` token.
    QuestionToken,
    /// C2: Go `node.Type()`.
    Type,
    /// C2: Go `node.Initializer()`.
    Initializer,
    /// C2: Go `node.AsTypeReference().TypeName`. `None` (read the data, which
    /// panics like Go) for other kinds.
    TypeName,
}

/// R2-5: the binder child links of one slot (`FileStore::links`): the
/// children of a node in Go `ForEachChild` order as a chain, first child
/// and next sibling, so `Binder::bind_each_child` walks them without the
/// node data. The ids are store-local slot indexes.
///
/// - `first_child`: the first child of this node, `LINK_END` for a node
///   with no child, `LINK_NONE` when the chain of this node is not known.
/// - `next_sibling`: the next child in the chain that holds this slot,
///   `LINK_END` for the last one, `LINK_NONE` when no chain holds it.
///
/// Rules that keep a known chain equal to Go `ForEachChild` of its node:
/// - The parser links a node when it sets the parents of its children
///   (`StoreChildLinks`), in the same visit. A chain holds only node slots
///   of the same store.
/// - A slot is in at most one chain. A child that another chain holds
///   (a node that two parents share, or a child twice in one node), a
///   child of another store and an alias child make the node unknown.
/// - A new data write to a node (`replace_store_node_data`) frees its chain
///   and makes it unknown until the parser links it again.
/// - A store whose parse did not finish gets no links (`publish`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SlotLinks {
    first_child: u32,
    next_sibling: u32,
}

/// R2-5: a `SlotLinks` field value: the chain ends (slot 0, the nil slot,
/// is never a child in a chain).
const LINK_END: u32 = NIL_SLOT;
/// R2-5: a `SlotLinks` field value: not known (`first_child`) or in no
/// chain (`next_sibling`).
const LINK_NONE: u32 = u32::MAX;

impl SlotLinks {
    /// A slot with no known chain that no chain holds.
    const NONE: Self = Self {
        first_child: LINK_NONE,
        next_sibling: LINK_NONE,
    };
}

/// U1 (e): capacity hints for the binder of a store file, counted from the
/// slot kinds when the store is frozen (`frozen_store_bind_estimate`).
/// Only capacities: the binder output does not depend on them.
// bindonce2: the estimate of the `NodeBindBuilder` entries went with it.
#[derive(Clone, Copy, Debug, Default)]
struct BindEstimate {
    /// `Binder::flow_nodes`: about the flow nodes the binder makes.
    flow_nodes: u32,
}

/// The slot kind counts of a `BindEstimate`, one `add` per slot kind.
// PERF: U1 (e). Each new node slot adds its kind (`BuildFacts::node`),
// so the estimate needs no second pass over the kinds.
#[derive(Default)]
struct BindCounts {
    flow_nodes: usize,
}

impl BindCounts {
    #[inline]
    fn add(&mut self, kind: SyntaxKind) {
        // The nil slot, alias slots and identifiers make no flow node
        // (`flow_node_weight` is 0 for them). A capacity hint: it saturates.
        self.flow_nodes = self.flow_nodes.saturating_add(flow_node_weight(kind));
    }

    fn estimate(&self) -> BindEstimate {
        // The unreachable flow node and the source file start node.
        let flow_nodes = self.flow_nodes.saturating_add(2);
        BindEstimate {
            flow_nodes: u32::try_from(flow_nodes).unwrap_or(u32::MAX),
        }
    }
}

/// About how many flow nodes the binder makes for a node of kind `kind`
/// (binder.go `bindContainer` and the `bind*Flow` functions).
// PERF: storefast1. A table read per new slot (`BuildFacts::node`), not a
// jump table.
#[inline]
fn flow_node_weight(kind: SyntaxKind) -> usize {
    FLOW_NODE_WEIGHTS
        .get(kind as usize)
        .map_or(0, |weight| usize::from(*weight))
}

/// `flow_node_weight` of every kind, by `kind as usize` (the test
/// `flow_node_weights_match_their_source` reads it against
/// `flow_node_weight_of`).
static FLOW_NODE_WEIGHTS: [u8; SyntaxKind::COUNT] = {
    let mut table = [0u8; SyntaxKind::COUNT];
    let mut slots: &mut [u8] = &mut table;
    let mut index = 0;
    while let [slot, rest @ ..] = slots {
        let mut kinds: &[SyntaxKind] = &FLOW_NODE_WEIGHT_KINDS;
        while let [kind, more @ ..] = kinds {
            if *kind as usize == index {
                *slot = flow_node_weight_of(*kind);
            }
            kinds = more;
        }
        slots = rest;
        index += 1;
    }
    table
};

/// The kinds whose `flow_node_weight_of` is not 0.
const FLOW_NODE_WEIGHT_KINDS: [SyntaxKind; 32] = [
    SyntaxKind::MethodSignature,
    SyntaxKind::CallSignature,
    SyntaxKind::ConstructSignature,
    SyntaxKind::FunctionType,
    SyntaxKind::ConstructorType,
    SyntaxKind::FunctionDeclaration,
    SyntaxKind::MethodDeclaration,
    SyntaxKind::GetAccessor,
    SyntaxKind::SetAccessor,
    SyntaxKind::FunctionExpression,
    SyntaxKind::ArrowFunction,
    SyntaxKind::ModuleBlock,
    SyntaxKind::CallExpression,
    SyntaxKind::VariableDeclaration,
    SyntaxKind::BindingElement,
    SyntaxKind::BinaryExpression,
    SyntaxKind::PostfixUnaryExpression,
    SyntaxKind::DeleteExpression,
    SyntaxKind::Constructor,
    SyntaxKind::ClassStaticBlockDeclaration,
    SyntaxKind::CaseClause,
    SyntaxKind::DefaultClause,
    SyntaxKind::LabeledStatement,
    SyntaxKind::IfStatement,
    SyntaxKind::ConditionalExpression,
    SyntaxKind::WhileStatement,
    SyntaxKind::DoStatement,
    SyntaxKind::ForStatement,
    SyntaxKind::ForInStatement,
    SyntaxKind::ForOfStatement,
    SyntaxKind::SwitchStatement,
    SyntaxKind::TryStatement,
];

/// `flow_node_weight` as a match (the table source).
const fn flow_node_weight_of(kind: SyntaxKind) -> u8 {
    match kind {
        // A start node for a control flow container, a flow call, a flow
        // assignment, or a logical or assignment operator.
        SyntaxKind::MethodSignature
        | SyntaxKind::CallSignature
        | SyntaxKind::ConstructSignature
        | SyntaxKind::FunctionType
        | SyntaxKind::ConstructorType
        | SyntaxKind::FunctionDeclaration
        | SyntaxKind::MethodDeclaration
        | SyntaxKind::GetAccessor
        | SyntaxKind::SetAccessor
        | SyntaxKind::FunctionExpression
        | SyntaxKind::ArrowFunction
        | SyntaxKind::ModuleBlock
        | SyntaxKind::CallExpression
        | SyntaxKind::VariableDeclaration
        | SyntaxKind::BindingElement
        | SyntaxKind::BinaryExpression
        | SyntaxKind::PostfixUnaryExpression
        | SyntaxKind::DeleteExpression => 1,
        // A start node and a return label, or a clause and its label.
        SyntaxKind::Constructor
        | SyntaxKind::ClassStaticBlockDeclaration
        | SyntaxKind::CaseClause
        | SyntaxKind::DefaultClause
        | SyntaxKind::LabeledStatement => 2,
        // Branch or loop labels and the true and false conditions.
        SyntaxKind::IfStatement
        | SyntaxKind::ConditionalExpression
        | SyntaxKind::WhileStatement
        | SyntaxKind::DoStatement
        | SyntaxKind::ForStatement
        | SyntaxKind::ForInStatement
        | SyntaxKind::ForOfStatement
        | SyntaxKind::SwitchStatement
        | SyntaxKind::TryStatement => 5,
        _ => 0,
    }
}

/// The stores of the first chunk of `BuildStores`. Chunk `k` holds
/// `FIRST_BUILD_CHUNK << k` stores, so a table of few files stays small and a
/// store never moves.
const FIRST_BUILD_CHUNK: usize = 1 << 6;
/// The chunks of `BuildStores`: enough for every id below `FILE_ID_LIMIT`.
const BUILD_CHUNKS: usize = 23;

#[allow(clippy::disallowed_macros, reason = "compile-time assertion")]
const _: () = assert!(FILE_ID_LIMIT <= FIRST_BUILD_CHUNK * ((1 << BUILD_CHUNKS) - 1));

/// The chunk of `BuildStores` that holds store `index`, and its entry there.
/// `None` for an index past every chunk's range of `usize`.
#[inline]
fn build_entry(index: usize) -> Option<(usize, usize)> {
    let chunk = index
        .checked_div(FIRST_BUILD_CHUNK)?
        .checked_add(1)?
        .checked_ilog2()?;
    let first = FIRST_BUILD_CHUNK
        .checked_shl(chunk)?
        .checked_sub(FIRST_BUILD_CHUNK)?;
    Some((usize::try_from(chunk).ok()?, index.checked_sub(first)?))
}

/// The files being parsed: the build state of an `Ast`. Store ids follow parse
/// order from 0, and go on past the published files if a parse comes after the
/// publish. A store is append-only and keeps its place while the table
/// grows, so a read through `&Ast` gets a reference to its cell, as the parser
/// and the node reads need: a `RefCell` of the table would give a guard.
// PERF: query Q8. Node reads have no parser or factory to ask, so the store of
// the parsed file is found here: one compare, a shift, two loads and a
// `RefCell` borrow. After the publish `len` is 0, so a published or synthetic
// id stops at the first compare.
struct BuildStores {
    chunks: [OnceCell<Box<[OnceCell<RefCell<FileStore>>]>>; BUILD_CHUNKS],
    /// The file id of the first store.
    first: Cell<usize>,
    /// The number of stores.
    len: Cell<usize>,
    /// The identifier name cache while no store holds it (`FileStore::idents`).
    idents: Cell<Option<Box<IdentNames>>>,
    /// The end of the new file ids, so a test can reach it.
    #[cfg(test)]
    file_id_cap: Cell<usize>,
}

impl BuildStores {
    fn new() -> Self {
        Self {
            chunks: [const { OnceCell::new() }; BUILD_CHUNKS],
            first: Cell::new(0),
            len: Cell::new(0),
            idents: Cell::new(None),
            #[cfg(test)]
            file_id_cap: Cell::new(FILE_ID_LIMIT),
        }
    }

    /// The end of the new file ids.
    #[cfg(not(test))]
    #[inline]
    fn file_id_cap(&self) -> usize {
        FILE_ID_LIMIT
    }

    #[cfg(test)]
    fn file_id_cap(&self) -> usize {
        self.file_id_cap.get()
    }

    /// Store `index` of the table.
    #[inline]
    fn at(&self, index: usize) -> Option<&RefCell<FileStore>> {
        let (chunk, entry) = build_entry(index)?;
        self.chunks.get(chunk)?.get()?.get(entry)?.get()
    }

    /// Unpublished store `file`, or `None` for any other id.
    #[inline]
    fn get(&self, file: usize) -> Option<&RefCell<FileStore>> {
        let index = file.wrapping_sub(self.first.get());
        if index >= self.len.get() {
            return None;
        }
        self.at(index)
    }

    /// Adds `store`, whose id is its place in parse order. `None` past the last
    /// file id.
    fn push(&self, store: FileStore) -> Option<usize> {
        let index = self.len.get();
        let id = self.first.get().checked_add(index)?;
        if id >= self.file_id_cap() {
            return None;
        }
        let (chunk, entry) = build_entry(index)?;
        let entries_in_chunk = u32::try_from(chunk)
            .ok()
            .and_then(|chunk| FIRST_BUILD_CHUNK.checked_shl(chunk))?;
        let entries = self
            .chunks
            .get(chunk)?
            .get_or_init(|| (0..entries_in_chunk).map(|_| OnceCell::new()).collect());
        *entries
            .get(entry)?
            .get_or_init(RefCell::default)
            .try_borrow_mut()
            .ok()? = store;
        self.len.set(index.checked_add(1)?);
        Some(id)
    }

    /// Takes every store out, in id order, for the publish. The next store, if
    /// any, takes the id after them. `None`, with nothing taken, while a store
    /// is borrowed.
    fn take_all(&self) -> Option<Vec<FileStore>> {
        let len = self.len.get();
        let mut guards = Vec::with_capacity(len);
        for index in 0..len {
            guards.push(self.at(index)?.try_borrow_mut().ok()?);
        }
        let stores = guards
            .iter_mut()
            .map(|store| std::mem::take(&mut **store))
            .collect();
        self.len.set(0);
        // `push` keeps `first + len` below `FILE_ID_LIMIT`.
        self.first.set(self.first.get().saturating_add(len));
        Some(stores)
    }
}

/// File index that marks a parent in the same store inside a stored
/// header. Reads give the handle of the store (`NodeHeader::read`).
const LOCAL_STORE: usize = 0x7fff_ffff;

/// Every real file id is below this; synthetic node and flow ids are above it.
pub(crate) const FILE_ID_LIMIT: usize = 1 << 28;

/// A file id that names no store: what a parse writes into when
/// `new_file_store` could make none (its writes latch).
pub(crate) const NO_STORE_FILE: usize = FILE_ID_LIMIT;

// A real file id is never `LOCAL_STORE`.
#[allow(clippy::disallowed_macros, reason = "compile-time assertion")]
const _: () = assert!(FILE_ID_LIMIT <= LOCAL_STORE);

/// AST node records, step 3: the entry of one published file (`file_block`),
/// set once by the publish. It holds the per-slot columns of the file, so a
/// hot node read is two dependent loads (the entry, then the slot). The rest of
/// the file is in `BlockFile`.
// PERF: 56 bytes, so an entry fills one cache line with room to spare. Step 4
// added `kinds` and moved the node column into `BlockFile`: a 72-byte entry
// took two cache lines, and cost 0.1% fewer `tsc -p` instructions.
#[repr(align(64))]
struct FileBlock {
    /// `FileStore::kinds`. A `Node::kind` read reads only this.
    kinds: Box<[SyntaxKind]>,
    /// `FileStore::records`. The header reads (`Node::kind`, `parent`,
    /// `loc`, `flags`) and the binder fields in the records read only
    /// this.
    records: Box<[NodeRecord]>,
    /// `FileStore::kids`.
    kids: Box<[NodeKids]>,
    file: Box<BlockFile>,
}

#[allow(clippy::disallowed_macros, reason = "compile-time assertion")]
const _: () = assert!(std::mem::size_of::<FileBlock>() == 64);

/// The rest of a `FileBlock`: the node data, per-file facts and tables, and the
/// `LoadedFile`.
struct BlockFile {
    /// The node data of each slot, by slot. `None` for the nil slot, alias
    /// slots and the name slots that share one data (`shared_name_node`). A
    /// node data read loads one word more than a kind read (see `FileBlock`).
    nodes: Box<[Option<BoxedData>]>,
    /// astshrink1: `OwnedAst::lists`, the list table of the node data.
    lists: Box<[OwnedList]>,
    /// `FileStore::facts`. The child reads load it next to the kids
    /// (`block_resolve_slot`).
    facts: StoreFacts,
    /// `FileStore::root` (`frozen_source_file_of_node`).
    root: Node,
    /// AST node records, step 2: `FileStore::foreign_parents` (`ParentCode`).
    foreign: Box<[Node]>,
    /// R2-5: `FileStore::links`.
    links: Box<[SlotLinks]>,
    /// The `LoadedFile` of the file, in place, so a `LoadedFile` read is one load
    /// after the entry (`try_loaded_file`).
    loaded_file: LoadedFile,
    /// Go `CompositeBase.facts` of the nodes of the file: one word per slot
    /// (`published_facts_word`), made at the first facts read of the file.
    // PERF: factscol1b. Go keeps the facts in a field of the node
    // (`ast.go:1602`). A map cost a `LocalKey::with`, a `RefCell` borrow and a
    // hash lookup per read.
    subtree_facts: OnceCell<Box<[Cell<u32>]>>,
    /// Go `file.FileName()`, interned.
    file_name: Name,
    /// Go `file.Text()`.
    text: FileText,
    /// Go `SourceFile.ECMALineMap()`, computed on first use.
    ecma_line_starts: OnceCell<Rc<[i32]>>,
    /// U1 (e): `FileStore::bind_estimate`.
    bind_estimate: BindEstimate,
}

impl FileBlock {
    /// Go `node.Kind` of slot `index`; `Unknown` past the slots.
    #[inline]
    fn kind(&self, index: usize) -> SyntaxKind {
        self.kinds
            .get(index)
            .copied()
            .unwrap_or(SyntaxKind::Unknown)
    }

    /// The node data of node slot `index`. `None` for the nil slot, alias
    /// slots and an index past the slots: the reader latches.
    #[inline]
    fn node_data(&self, index: usize) -> Option<NodeData<'_>> {
        match self.file.nodes.get(index)? {
            Some(data) => Some(data.view()),
            None => shared_name_node(self.kind(index)),
        }
    }
}

/// The steps of work (`Ast::count_read`) between two charges of the program's
/// budget: a charge costs some tens of them.
pub const STEPS_PER_CHARGE: u64 = 4_096;

/// Everything a node read needs (`docs/architecture.md`). Every read takes it,
/// as the first parameter after the receiver, and a `Program` owns it: the
/// nodes of its files, and what a read of them caches.
pub struct Ast {
    /// The identity of this `Ast`: a parse keeps a clone
    /// (`ParsedSourceFile::is_parse_of`). Handles restart in each `Ast`, so a
    /// file id cannot tell whose parse a host gave back, and `Ast` moves, so its
    /// address cannot either.
    identity: Rc<()>,
    /// The published files by file id, set once at the publish.
    blocks: OnceCell<Box<[FileBlock]>>,
    /// The files being parsed.
    build: BuildStores,
    /// The files of the program, set once at its publish.
    files: OnceCell<ProgramFiles>,
    /// What node reads compute once and keep (`FileCaches`).
    pub(crate) caches: FileCaches,
    /// The nodes that the factories make (`ast::synthetic`).
    pub(super) synthetic: RefCell<crate::ast::synthetic::SyntheticArena>,
    /// The interner: the text of every `Name` of this `Ast`.
    pub names: crate::core::Names,
    /// The last node id given (Go `nextNodeId`). A node id goes into the name
    /// of a pattern module with attributes (`pattern@<id>`), so ids count from
    /// the start in each program.
    node_id: Cell<u64>,
    /// The steps of work since the program was last charged for them
    /// (`count_read`, `take_reads`; HRD-002, D-2112).
    reads: Cell<u64>,
    /// The `LoadedFile` of no file, which `loaded_file` gives for an id that
    /// names no published file after it latches an internal error.
    no_file: LoadedFile,
    /// The binder data of no file, which `file_bind_data` gives for a file
    /// that is not bound after it latches an internal error.
    no_file_bind: crate::core::FileBindData,
    /// Every message of `Ast::fail`, also after the first (which the budget
    /// keeps): a test of a latching read reads them (`take_failures`).
    #[cfg(any(test, feature = "test-support"))]
    failures: Cell<Vec<String>>,
}

/// What a node read of an `Ast` computes once and keeps, by the node or the
/// SourceFile node it is about: a file of the `Ast`, or a factory SourceFile.
/// A value is an `Rc`, because a borrow cannot leave the `RefCell` of its map;
/// a Go `SourceFile` keeps these fields on the file.
#[derive(Default)]
pub(crate) struct FileCaches {
    /// Go `CompositeBase.facts` of the nodes of the files with no block, by
    /// file id and slot, with `COMPUTED` set once cached (emitast1 F1).
    subtree_facts: RefCell<FxHashMap<usize, Vec<SubtreeFacts>>>,
    /// Go `file.jsdocCache` entries that `resolveJSDoc` adds to a published file
    /// (`resolve_lazy_js_doc`). Few nodes have one, so a map, not a column.
    pub(crate) lazy_js_doc: NodeCache<Rc<[Node]>>,
    /// Go `SourceFile.ecmaLineMap` of a file with no block.
    pub(crate) ecma_line_maps: NodeCache<Rc<[i32]>>,
    /// Go `SourceFile.nameTable`.
    pub(crate) name_tables: NodeCache<Rc<FxHashMap<String, i32>>>,
    /// Go `SourceFile.positionMap`.
    pub(crate) position_maps: NodeCache<Rc<PositionMap>>,
    /// Go `SourceFile.declarationMap`.
    pub(crate) declaration_maps: NodeCache<Rc<FxHashMap<String, Vec<Node>>>>,
    /// Go `SourceFile.identifiers` of a parsed file.
    /// Keyed (`Names::keys`): its keys are source text (I-016).
    pub(crate) identifier_sets: NodeCache<Rc<submilli_tsc_core::hashing::KeyedHashSet<String>>>,
    /// Go `Node.Text()` results that Go builds with string concatenation.
    pub(crate) joined_text: NodeCache<Name>,
    /// Go `node.id`, given at the first request.
    pub(crate) node_ids: NodeCache<u64>,
    /// Where long chains of binary operators end.
    pub(crate) operators: crate::ast::operators::OperatorChains,
}

/// One cache of `FileCaches`. No borrow leaves a method, and no method calls
/// out, so its `RefCell` is never held twice.
pub(crate) struct NodeCache<V>(RefCell<FxHashMap<Node, V>>);

impl<V> Default for NodeCache<V> {
    fn default() -> Self {
        Self(RefCell::default())
    }
}

impl<V: Clone> NodeCache<V> {
    /// The entry of `n`.
    #[inline]
    pub(crate) fn get(&self, n: Node) -> Option<V> {
        self.0.try_borrow().ok()?.get(&n).cloned()
    }

    /// Sets the entry of `n`.
    pub(crate) fn insert(&self, n: Node, value: V) {
        if let Ok(mut map) = self.0.try_borrow_mut() {
            map.insert(n, value);
        }
    }
}

/// The files of a program: its file order and the lookup by path that a
/// factory SourceFile reads (`published_source_file`).
pub struct ProgramFiles {
    /// File ids in Go `Program.SourceFiles()` order. The slot of a program
    /// file is its position here.
    source_file_order: Vec<usize>,
    /// The ids of the files that `by_path` names and that are not program
    /// files: slot `source_file_order.len() + i` is file `other_files[i]`.
    other_files: Vec<usize>,
    /// The slot of the file at each path (Go `filesByPath`), under the
    /// program's keys (D-080).
    by_path: submilli_tsc_core::hashing::KeyedHashMap<String, usize>,
}

impl ProgramFiles {
    #[must_use]
    pub fn new(
        source_file_order: Vec<usize>,
        other_files: Vec<usize>,
        by_path: submilli_tsc_core::hashing::KeyedHashMap<String, usize>,
    ) -> Self {
        ProgramFiles {
            source_file_order,
            other_files,
            by_path,
        }
    }

    /// The id of the file in `slot` of `by_path`.
    fn file_at_slot(&self, slot: usize) -> Option<usize> {
        match self.source_file_order.get(slot) {
            Some(&file) => Some(file),
            None => {
                let other = slot.checked_sub(self.source_file_order.len())?;
                self.other_files.get(other).copied()
            }
        }
    }
}

impl std::fmt::Debug for Ast {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Ast")
    }
}

impl Ast {
    /// A context with no files, whose maps hash under `keys` and whose work
    /// `budget` bounds. `Program::load` makes the one of a program.
    #[must_use]
    pub fn new(
        keys: submilli_tsc_core::hashing::KeyedState,
        budget: submilli_tsc_core::budget::Budget,
    ) -> Ast {
        Ast {
            identity: Rc::default(),
            blocks: OnceCell::new(),
            build: BuildStores::new(),
            files: OnceCell::new(),
            caches: FileCaches::default(),
            synthetic: RefCell::new(crate::ast::synthetic::SyntheticArena::new()),
            names: crate::core::Names::new(keys, Rc::new(budget)),
            node_id: Cell::new(0),
            reads: Cell::new(0),
            no_file: LoadedFile::default(),
            no_file_bind: crate::core::FileBindData::default(),
            #[cfg(any(test, feature = "test-support"))]
            failures: Cell::default(),
        }
    }

    /// A context with no files, with the fixed keys of
    /// `KeyedState::for_tests` and the product's limits, for a test that
    /// parses with no program.
    #[cfg(any(test, feature = "test-support"))]
    #[must_use]
    pub fn for_tests() -> Ast {
        Self::new(
            submilli_tsc_core::hashing::KeyedState::for_tests(),
            submilli_tsc_core::budget::Budget::new(),
        )
    }

    /// Counts a read of a node, or of another arena's value that a walk reads
    /// as often: every walk of a program reads what it visits, so the count is
    /// the program's work (HRD-002, D-2112).
    #[inline(always)]
    pub fn count_read(&self) {
        self.reads.set(self.reads.get().wrapping_add(1));
    }

    /// Counts `steps` of work that no read counts: the length of a list that is
    /// compared, sorted or copied.
    #[inline]
    pub fn count_steps(&self, steps: usize) {
        let steps = u64::try_from(steps).unwrap_or(u64::MAX);
        self.reads.set(self.reads.get().saturating_add(steps));
    }

    /// The steps counted since [`Self::take_reads`] last gave them.
    #[inline(always)]
    #[must_use]
    pub fn reads(&self) -> u64 {
        self.reads.get()
    }

    /// The steps counted since the last such call, for who charges them.
    pub fn take_reads(&self) -> u64 {
        self.reads.replace(0)
    }

    /// Whether the program's budget holds a failure, a limit that its work meets
    /// here among them: for a walk that has no checker to ask
    /// (`Checker::out_of_work`). The steps are charged once for each
    /// [`STEPS_PER_CHARGE`].
    #[must_use]
    pub fn out_of_work(&self) -> bool {
        let budget = self.budget();
        if budget.failure().is_some() {
            return true;
        }
        self.reads() >= STEPS_PER_CHARGE
            && budget
                .charge(
                    submilli_tsc_core::budget::Counter::ProgramWork,
                    self.take_reads(),
                )
                .is_err()
    }

    /// The program's budget (`submilli_tsc_core::budget`): every phase charges
    /// it and latches a failure there, and the program boundary reads it.
    #[must_use]
    pub fn budget(&self) -> &submilli_tsc_core::budget::Budget {
        self.names.budget()
    }

    /// The program's budget, shared (`Names::shared_budget`).
    #[must_use]
    pub fn shared_budget(&self) -> Rc<submilli_tsc_core::budget::Budget> {
        self.names.shared_budget()
    }

    /// The program's hash keys (`Names::keys`): every map of the program
    /// whose keys a source chooses hashes under them (D-069, D-080).
    #[must_use]
    pub fn keys(&self) -> &submilli_tsc_core::hashing::KeyedState {
        self.names.keys()
    }

    /// Latches an internal error with `message` (`Budget::fail`): a read or
    /// write of the syntax tree met a broken invariant, such as a handle
    /// that names no node, a field read on a kind without the field or a
    /// list past its end, which the Go code would panic on. The caller goes
    /// on with a neutral value (nil, empty, zero), and the program boundary
    /// reports the failure and publishes nothing that the value reached.
    #[cold]
    #[inline(never)]
    pub fn fail(&self, message: impl Into<std::borrow::Cow<'static, str>>) {
        let message = message.into();
        #[cfg(any(test, feature = "test-support"))]
        {
            let mut failures = self.failures.take();
            failures.push(message.to_string());
            self.failures.set(failures);
        }
        let _ = self
            .budget()
            .fail(submilli_tsc_core::failure::InternalError::new(message));
    }

    /// The binder data of no file (`Ast::no_file_bind`).
    pub(crate) fn no_file_bind(&self) -> &crate::core::FileBindData {
        &self.no_file_bind
    }

    /// `fail(message)` unless `holds`: Go `debug.Assert(holds)`, and the
    /// port's own release checks of the tree.
    #[inline]
    pub fn ensure(&self, holds: bool, message: &'static str) {
        if !holds {
            self.fail(message);
        }
    }

    /// `ensure(holds(), message)` in a debug build, and nothing in a release
    /// build: the port's debug checks that a cached or derived value equals
    /// the reference read it stands for (a node record column against its
    /// node data, a cursor against Go's descent). `holds` may cost what the
    /// reference read costs, so a release build does not run it.
    #[inline]
    pub fn debug_ensure(&self, holds: impl FnOnce() -> bool, message: &'static str) {
        if cfg!(debug_assertions) && !holds() {
            self.fail(message);
        }
    }

    /// The identity of this `Ast` (`Ast::identity`).
    pub(crate) fn identity(&self) -> &Rc<()> {
        &self.identity
    }

    /// Sets the files of the program, once, at its publish. `Err` gives
    /// `files` back when they are set.
    pub fn set_program_files(&self, files: ProgramFiles) -> Result<(), ProgramFiles> {
        self.files.set(files)
    }

    /// The file ids of the program in Go `Program.SourceFiles()` order; none
    /// before its publish.
    #[must_use]
    pub fn source_file_order(&self) -> &[usize] {
        self.files
            .get()
            .map_or(&[], |files| files.source_file_order.as_slice())
    }

    /// The slot of the file at `path`, or None (`ProgramFiles::by_path`).
    pub fn file_slot(&self, path: &str) -> Option<usize> {
        self.files.get()?.by_path.get(path).copied()
    }

    /// The id of the file at `path` (Go `filesByPath`), or None.
    #[must_use]
    pub fn file_at_path(&self, path: &str) -> Option<usize> {
        let files = self.files.get()?;
        files.file_at_slot(*files.by_path.get(path)?)
    }

    /// Go `nextNodeId.Add(1)`, for this program.
    pub(crate) fn next_node_id(&self) -> u64 {
        let id = self.node_id.get().wrapping_add(1);
        self.node_id.set(id);
        id
    }
}

/// The messages of `Ast::fail` since the last call, for a test of latching
/// reads (the budget keeps only the first).
#[cfg(any(test, feature = "test-support"))]
#[must_use]
pub fn take_failures(ast: &Ast) -> Vec<String> {
    ast.failures.take()
}

/// The span of `n` for a located limit: its text range in its file for a
/// node of a store, and an empty span of the compiler for any other node.
#[must_use]
pub fn node_span(ast: &Ast, n: Node) -> submilli_tsc_core::failure::Span {
    use submilli_tsc_core::failure::{FileId, Span};
    let file = n.file_index();
    if n.is_nil() || !has_file_store(ast, file) {
        return Span {
            file: FileId::COMPILER,
            start: 0,
            end: 0,
        };
    }
    let loc = n.loc(ast);
    let offset = |position: i32| u32::try_from(position).unwrap_or(0);
    Span {
        file: u32::try_from(file).map_or(FileId::COMPILER, FileId),
        start: offset(loc.pos()),
        end: offset(loc.end()),
    }
}

/// The message of the internal error that `ast` latched, for a test of a
/// latching read; `None` when it latched none (or a limit).
#[cfg(any(test, feature = "test-support"))]
#[must_use]
pub fn failure_message(ast: &Ast) -> Option<String> {
    match ast.budget().failure()? {
        submilli_tsc_core::failure::Fatal::Internal(error) => Some(error.message().to_string()),
        submilli_tsc_core::failure::Fatal::Limit(_) => None,
    }
}

/// `Ast::for_tests`: a production `Ast` draws its keys (`Ast::new`).
#[cfg(any(test, feature = "test-support"))]
impl Default for Ast {
    fn default() -> Self {
        Ast::for_tests()
    }
}

/// The one file lookup of the published node reads (docs/architecture.md "AST
/// reads": store columns are read through one helper): the block of published
/// file `file`. `None` for any other id: unpublished or synthetic.
#[inline]
fn file_block(ast: &Ast, file: usize) -> Option<&FileBlock> {
    ast.count_read();
    ast.blocks.get()?.get(file)
}

/// `try_resolve_store_id(file, index)` for published store `file`, whose
/// block is `b`.
// PERF: effect P7-1. Most stores have no alias slot. For them a child id is
// the slot handle (or nil for slot 0), so `Node::new` needs no load from a
// per-slot table. A store with alias slots reads the record of the id.
#[inline]
fn block_resolve_slot(ast: &Ast, b: &FileBlock, file: usize, index: usize) -> Node {
    if !b.file.facts.alias_free {
        return record_resolve(file, index, &b.records);
    }
    // Slot 0 always resolves to nil (its record never changes). An alias-free
    // store resolves every other slot to its own handle (`StoreFacts`).
    let n = match u32::try_from(index) {
        Ok(NIL_SLOT) | Err(_) => Node::NIL,
        Ok(index) => handle(file, index),
    };
    ast.debug_ensure(
        || n == record_resolve(file, index, &b.records),
        "an alias-free store resolves a slot to another node",
    );
    n
}

/// The handle of slot `index` in store `file`. Does not resolve aliases.
const fn handle(file: usize, index: u32) -> Node {
    Node(((file as u64) << 32) | (index as u64 + 1))
}

/// The slot word of a store handle: its low half less one, `u32::MAX` for
/// the nil handle (no slot has it: a store's slots end below
/// `FOREIGN_PARENT`).
#[inline]
const fn slot_word(n: Node) -> u32 {
    low_word(n.0).wrapping_sub(1)
}

/// Slot index of a store handle (`slot_word`).
#[inline]
const fn slot_index(n: Node) -> usize {
    slot_word(n) as usize
}

/// The low half of `word`.
#[inline]
const fn low_word(word: u64) -> u32 {
    let [b0, b1, b2, b3, _, _, _, _] = word.to_le_bytes();
    u32::from_le_bytes([b0, b1, b2, b3])
}

/// The high half of `word`.
#[inline]
const fn high_word(word: u64) -> u32 {
    let [_, _, _, _, b4, b5, b6, b7] = word.to_le_bytes();
    u32::from_le_bytes([b4, b5, b6, b7])
}

/// The unpublished store `file` of `ast`, after a block miss (`file_block`).
/// `None` for a synthetic id, and for every id after the publish.
#[inline]
fn unpublished_store(ast: &Ast, file: usize) -> Option<&RefCell<FileStore>> {
    ast.build.get(file)
}

/// Runs `f` on unpublished store `file`. `None`, with an internal error
/// latched, when `ast` has no such store or a writer holds it.
fn try_with_store<R>(ast: &Ast, file: usize, f: impl FnOnce(&FileStore) -> R) -> Option<R> {
    let Some(store) = unpublished_store(ast, file) else {
        no_store(ast, file);
        return None;
    };
    let Ok(store) = store.try_borrow() else {
        ast.fail("a node store read while it is written");
        return None;
    };
    Some(f(&store))
}

/// Runs `f` on unpublished store `file`, to write it. `None`, with an
/// internal error latched, when `file` is published, `ast` has no such
/// store or another reader holds it.
fn with_store_mut<R>(ast: &Ast, file: usize, f: impl FnOnce(&mut FileStore) -> R) -> Option<R> {
    // PERF: query Q8. No publish check: a published file has no store here.
    let Some(store) = unpublished_store(ast, file) else {
        no_store(ast, file);
        return None;
    };
    let Ok(mut store) = store.try_borrow_mut() else {
        ast.fail("a node store written while it is read");
        return None;
    };
    Some(f(&mut store))
}

/// Latches the internal error of a store access to `file`, which has no store.
#[cold]
#[inline(never)]
fn no_store(ast: &Ast, file: usize) {
    if is_published(ast, file) {
        ast.fail(format!(
            "the node store of published file {file:#x} is gone"
        ));
    } else {
        ast.fail(format!("file {file:#x} has no node store"));
    }
}

/// Runs `f` on the store and the slot index of the node slot of a store
/// handle, to write its record. `None`, with an internal error latched, on a
/// frozen store or a handle that names no node slot. Data writes go through
/// `replace_store_node_data`, which keeps the U1, U4 and R2-5 build entries
/// of the slot.
fn with_slot_mut<R>(ast: &Ast, n: Node, f: impl FnOnce(&mut FileStore, usize) -> R) -> Option<R> {
    with_store_mut(ast, n.file_index(), |s| {
        let index = slot_index(n);
        if s.frozen {
            ast.fail("a node of a finished file written");
            return None;
        }
        if !s.records.get(index).is_some_and(NodeRecord::is_node) {
            ast.fail("a store handle that names no node slot written");
            return None;
        }
        Some(f(s, index))
    })
    .flatten()
}

// ──────────────────────────────────────────────────────────────────────
// Stores
// ──────────────────────────────────────────────────────────────────────

/// Makes the store of the next parsed file and returns its file id. Ids
/// follow parse order. The store owns its astdata nodes (`OwnedAst`).
/// `None`, with an internal error latched, past the last file id
/// (`FILE_ID_LIMIT`).
pub fn new_file_store(ast: &Ast, file_name: &str, text: impl Into<FileText>) -> Option<usize> {
    let is_declaration_file = crate::frontend::tspath::is_declaration_file_name(file_name);
    let mut store = FileStore::new(
        ast.names.intern(file_name),
        is_declaration_file,
        text.into(),
    );
    store.idents = ast.build.idents.take();
    let file = ast.build.push(store);
    if file.is_none() {
        ast.fail("too many file ids");
    }
    file
}

/// Text bytes per slot that a new store reserves for (`FileStore::new`).
// PERF: U1 (e). The TypeScript parser makes one node for about 6 to 8 text
// bytes of the Query, Zod and Hono sources, and one for about 14 to 21 bytes
// of the lib and `@types` declaration files and the Effect sources (long
// JSDoc comments). At 12 a declaration file, such as lib.dom, fills its
// vectors without a `realloc` copy. `end_parse` gives the unused capacity
// back.
const STORE_TEXT_BYTES_PER_SLOT: usize = 12;

/// `STORE_TEXT_BYTES_PER_SLOT` for a file that is not a declaration file.
// PERF: storefast2. At 12 a source file grew each column once (a doubling,
// to the capacity of 6, and a copy). At 6 it has that capacity at once.
const SOURCE_TEXT_BYTES_PER_SLOT: usize = 6;

impl FileStore {
    fn new(file_name: Name, is_declaration_file: bool, text: FileText) -> Self {
        let bytes_per_slot = if is_declaration_file {
            STORE_TEXT_BYTES_PER_SLOT
        } else {
            SOURCE_TEXT_BYTES_PER_SLOT
        };
        let slots = text
            .len()
            .checked_div(bytes_per_slot)
            .unwrap_or_default()
            .saturating_add(1);
        let mut records = Vec::with_capacity(slots);
        records.push(NodeRecord::target(Node::NIL));
        let mut kinds = Vec::with_capacity(slots);
        kinds.push(SyntaxKind::Unknown);
        let mut kids = Vec::with_capacity(slots);
        kids.push(NodeKids::unknown());
        let mut build_links = Vec::with_capacity(slots);
        build_links.push(SlotLinks::NONE);
        Self {
            file_name,
            text,
            records,
            kinds,
            kids,
            owned: OwnedAst::new(slots),
            build_links,
            ..Self::default()
        }
    }

    /// The Go `ModifiersToFlags` bits of modifier list field `m` of node data
    /// of this store.
    fn modifier_list_bits(&self, m: crate::astdata::ModifierList) -> u32 {
        self.owned
            .lists
            .get(m.list.index())
            .and_then(|list| list.flags)
            .map_or(0, |flags| flags.0)
    }

    /// U1 (a): the name and the `text_is_keyword` bit of a new slot
    /// of kind `kind` with data `data`. The text is `text`, or the data text
    /// when `text` is `None`. `Name::default()` and false for a kind other
    /// than Identifier and PrivateIdentifier.
    // PERF: storefast1. The kind test is inline, so the other two thirds of
    // the slots make no call.
    #[inline]
    fn slot_text_name(
        &mut self,
        names: &crate::core::Names,
        kind: SyntaxKind,
        data: NodeData<'_>,
        text: Option<&str>,
    ) -> (Name, bool) {
        if !is_name_kind(kind) {
            return (Name::default(), false);
        }
        let idents = self.idents.get_or_insert_with(Box::default);
        identifier_name(names, idents, text.unwrap_or_else(|| identifier_text(data)))
    }

    /// The record, kind, kids and link vectors have one entry per slot.
    #[inline]
    fn has_build_columns(&self) -> bool {
        let slots = self.records.len();
        self.kinds.len() == slots
            && self.kids.len() == slots
            && self.build_links.len() == slots
            && self.owned.cell_of.len() == slots
    }

    /// R2-5: frees the chain of slot `index` (no chain holds its old
    /// children then) and makes the chain of `index` unknown.
    #[must_use]
    fn unlink_children(&mut self, index: usize) -> bool {
        unlink_children(&mut self.build_links, index)
    }

    /// R2-5: appends slot `child` to the chain of slot `parent`, whose last
    /// child is `*last` (`LINK_END` before the first). False, with nothing
    /// written, when a chain already holds `child`.
    #[inline]
    fn link_child(&mut self, parent: usize, last: &mut u32, child: usize) -> bool {
        link_child(&mut self.build_links, parent, last, child)
    }

    /// Go `node.Parent = parent` on slot `index`, with `stored` the stored
    /// form of the parent (`NodeHeader::stored_parent`). False, with nothing
    /// written, when the parent codes are used up (`FOREIGN_PARENT`) or the
    /// slot is past the records; in a debug build also when the stored
    /// parent does not read back. The writer latches an internal error.
    #[inline]
    fn set_slot_parent(&mut self, index: usize, stored: Node) -> bool {
        if index >= self.records.len() {
            return false;
        }
        let code = if stored.file_index() == LOCAL_STORE || stored.is_nil() {
            local_parent_code(stored)
        } else {
            self.foreign_parent_code(stored)
        };
        let (Some(code), Some(record)) = (code, self.records.get_mut(index)) else {
            return false;
        };
        record.set_parent_code(code);
        !cfg!(debug_assertions) || self.slot_stored_parent(index) == stored
    }

    /// The `ParentCode` of `parent`, a parent in another store: a new entry
    /// of `foreign_parents`. `None` when the codes are used up.
    #[cold]
    #[inline(never)]
    fn foreign_parent_code(&mut self, parent: Node) -> Option<ParentCode> {
        let index = ParentCode::try_from(self.foreign_parents.len())
            .ok()
            .filter(|index| *index < FOREIGN_PARENT)?;
        self.foreign_parents.push(parent);
        Some(FOREIGN_PARENT | index)
    }

    /// The stored parent of node slot `index` (`NodeHeader::stored_parent`):
    /// nil, a `LOCAL_STORE` handle or a node of another store. Nil past the
    /// records.
    fn slot_stored_parent(&self, index: usize) -> Node {
        let Some(record) = self.records.get(index) else {
            return Node::NIL;
        };
        let code = record.parent_code();
        if code & FOREIGN_PARENT != 0 {
            self.foreign_parents
                .get((code & !FOREIGN_PARENT) as usize)
                .copied()
                .unwrap_or_default()
        } else {
            match code.checked_sub(1) {
                None => Node::NIL,
                Some(slot) => handle(LOCAL_STORE, slot),
            }
        }
    }

    /// Go `node.Loc = loc` on slot `index`.
    #[inline]
    fn set_slot_loc(&mut self, index: usize, loc: TextRange) {
        if let Some(record) = self.records.get_mut(index) {
            record.set_loc(loc);
        }
    }

    /// Go `node.Flags = flags` on slot `index`. False, with nothing written,
    /// for flags in the record bits (`NodeRecord::fits_record`).
    #[inline]
    fn set_slot_flags(&mut self, index: usize, flags: NodeFlags) -> bool {
        if !NodeRecord::fits_record(flags) {
            return false;
        }
        self.build_facts.flags(flags);
        if let Some(record) = self.records.get_mut(index) {
            record.set_flags(flags);
        }
        true
    }

    /// The header of slot `index` of this store, which has id `file`, as the
    /// node reads see it. `None` past the records.
    #[inline]
    fn slot_header(&self, file: usize, index: usize) -> Option<NodeHeader> {
        let record = self.records.get(index)?;
        Some(record.header(self.kind(index), file, &self.foreign_parents))
    }

    /// Go `node.Kind` of slot `index`; `Unknown` past the slots.
    #[inline]
    fn kind(&self, index: usize) -> SyntaxKind {
        self.kinds
            .get(index)
            .copied()
            .unwrap_or(SyntaxKind::Unknown)
    }

    /// `record_resolve` of slot `index` of this store, which has id `file`.
    #[inline]
    fn slot_resolve(&self, file: usize, index: usize) -> Node {
        record_resolve(file, index, &self.records)
    }

    /// U1 (a) (d): the name of slot `index` (`store_identifier_name`).
    #[inline]
    fn slot_text_name_of(&self, index: usize) -> Name {
        self.kids
            .get(index)
            .map_or_else(Name::default, |kids| kids.text_name(self.kind(index)))
    }
}

/// The name of identifier text `text` in `names` and Go
/// `scanner.GetIdentifierToken(text) != KindIdentifier`, through the
/// cache `idents` of the `Ast` (`FileStore::idents`).
// Port only: Go stopped interning parser texts (`internIdentifier`) in
// tsgo#4731.
// PERF: storefast1: the cache lives for the `Ast`, not for one file, so
// the intern and the keyword lookup run once per distinct text of the
// program, not of each file. identparse1: a hit
// reads the text bytes (`IdentKey`) and one set of a table that keeps the
// recent texts (`IdentNames`), with no text hash and no full clear (VS Code
// parse: 0.42 M to 0.33 M interns for 6.6 M identifiers). Only a miss
// hashes the text and interns it. A text the cache has is interned already,
// so the cache does not change which call interns a text first: name ids
// and their order stay as without it.
// PERF: scanintern1 C3. A text of at most `IdentKey::WHOLE` bytes is found
// by its key alone (`IdentNames::find_whole`), so a hit makes no call and
// saves no registers. A longer text and a miss go to `identifier_name_slow`
// (VS Code load: 70 instructions per call, 93% first-way hits, 5% misses).
#[inline(never)]
fn identifier_name(
    names: &crate::core::Names,
    idents: &mut IdentNames,
    text: &str,
) -> (Name, bool) {
    // The name of "" is `Name::default()`, and "" is no keyword. Only a
    // missing identifier has no text.
    if text.is_empty() {
        return (Name::default(), false);
    }
    let key = IdentKey::new(text.as_bytes());
    if key.len <= IdentKey::WHOLE
        && let Some(found) = idents.find_whole(key)
    {
        return found;
    }
    identifier_name_slow(names, idents, text)
}

/// `identifier_name` of a text that `IdentNames::find_whole` did not find:
/// a text over `IdentKey::WHOLE` bytes (found with a text compare) or a text
/// that is not in the cache (interned, then put in).
// PERF: this makes the key again, and does not take it from
// `identifier_name`: a 32-byte argument goes through the stack, which the
// hit path of `identifier_name` would pay for. Making it again costs only
// the misses.
#[cold]
#[inline(never)]
fn identifier_name_slow(
    names: &crate::core::Names,
    idents: &mut IdentNames,
    text: &str,
) -> (Name, bool) {
    let key = IdentKey::new(text.as_bytes());
    if key.len > IdentKey::WHOLE
        && let Some(found) = idents.find_long(names, key, text)
    {
        return found;
    }
    let found = intern_identifier(names, text);
    idents.insert(key, found.0.id(), found.1);
    found
}

/// `identifier_name` of a text that is not in the cache.
#[cold]
#[inline(never)]
fn intern_identifier(names: &crate::core::Names, text: &str) -> (Name, bool) {
    (
        names.intern(text),
        get_identifier_token(text) != SyntaxKind::Identifier,
    )
}

/// An identifier text as `IdentNames` compares it: its length and up to 24
/// of its bytes. A text of 16 or more bytes keeps its first 16 bytes in `a`
/// and `c` and its last 8 in `b`, a text of 8 to 15 bytes its first and its
/// last 8 in `a` and `b` (the parts overlap when the text is shorter than
/// their sum), a text of 4 to 7 bytes its first and its last 4 in `a`, and a
/// shorter one its first, middle and last byte in `a`. So two texts of at
/// most 24 bytes are equal when their keys are. For a longer text a match
/// also compares the whole text.
#[derive(Clone, Copy)]
struct IdentKey {
    a: u64,
    b: u64,
    c: u64,
    len: u32,
}

impl IdentKey {
    /// The longest text whose key is the whole text.
    const WHOLE: u32 = 24;

    #[inline]
    fn new(t: &[u8]) -> Self {
        let n = t.len();
        let (a, b, c) = if let (Some(first), Some(last)) =
            (t.first_chunk::<8>(), t.last_chunk::<8>())
        {
            let c = t
                .get(8..)
                .and_then(<[u8]>::first_chunk::<8>)
                .map_or(0, |c| u64::from_le_bytes(*c));
            (u64::from_le_bytes(*first), u64::from_le_bytes(*last), c)
        } else if let (Some(first), Some(last)) = (t.first_chunk::<4>(), t.last_chunk::<4>()) {
            let a =
                u64::from(u32::from_le_bytes(*first)) | u64::from(u32::from_le_bytes(*last)) << 32;
            (a, 0, 0)
        } else if let (Some(first), Some(middle), Some(last)) = (t.first(), t.get(n / 2), t.last())
        {
            let a = u64::from(*first) | u64::from(*middle) << 8 | u64::from(*last) << 16;
            (a, 0, 0)
        } else {
            (0, 0, 0)
        };
        Self {
            a,
            b,
            c,
            // A text is at most `MAX_SOURCE_TEXT_BYTES` long; a longer key
            // still compares its whole text (`IdentEntry::holds`).
            len: u32::try_from(n).unwrap_or(u32::MAX),
        }
    }

    /// The hash whose top bits pick the `IdentNames` set.
    #[inline]
    fn set_hash(self) -> u64 {
        (self.a ^ self.b.rotate_left(21) ^ self.c.rotate_left(42) ^ u64::from(self.len) << 56)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
    }
}

/// One `IdentNames` entry (32 bytes): the key of a text, its `Name::id` (0
/// marks an empty entry: only "" has id 0) and its keyword bit
/// (`IDENT_KEYWORD`, in `len_keyword` with the text length).
#[derive(Clone, Copy, Default)]
struct IdentEntry {
    a: u64,
    b: u64,
    c: u64,
    len_keyword: u32,
    id: u32,
}

/// The keyword bit of `IdentEntry::len_keyword`.
const IDENT_KEYWORD: u32 = 1 << 31;

impl IdentEntry {
    /// True when this entry holds the text `text`, whose key is `key`. The
    /// text is compared too, so this is right for a text of any length
    /// (`holds_key` is enough for at most `IdentKey::WHOLE` bytes).
    #[inline]
    fn holds(&self, names: &crate::core::Names, key: IdentKey, text: &str) -> bool {
        self.holds_key(key) && names.text(&Name::from_id(self.id)) == text
    }

    /// True when this entry has the key `key`: it holds the text of `key`
    /// when the text has at most `IdentKey::WHOLE` bytes.
    #[inline]
    fn holds_key(&self, key: IdentKey) -> bool {
        self.a == key.a
            && self.b == key.b
            && self.c == key.c
            && self.len_keyword & !IDENT_KEYWORD == key.len
    }

    #[inline]
    fn value(&self) -> (Name, bool) {
        (
            Name::from_id(self.id),
            self.len_keyword & IDENT_KEYWORD != 0,
        )
    }

    fn key(&self) -> IdentKey {
        IdentKey {
            a: self.a,
            b: self.b,
            c: self.c,
            len: self.len_keyword & !IDENT_KEYWORD,
        }
    }
}

/// One `IdentNames` set: 2 entries, one cache line, the first entry the
/// most recently used.
#[derive(Clone, Copy, Default)]
#[repr(align(64))]
struct IdentSet([IdentEntry; 2]);

/// `identifier_name`'s cache: a 2-way set-associative table of identifier
/// texts. It starts at `IDENT_FIRST_SETS` sets and doubles each time it has
/// taken as many texts as it has entries, up to `IDENT_MAX_SETS` (2 MiB, 64K
/// texts). A text that comes into a full set drops the less recently used
/// entry, so a language server that parses for days keeps a bounded table.
/// The default table is empty: it finds nothing, and its first insert
/// makes the sets.
#[derive(Default)]
struct IdentNames {
    sets: Vec<IdentSet>,
    /// `64 - log2(sets.len())`: `set_hash >> shift` is the set index (0,
    /// and no set, before the first insert).
    shift: u32,
    /// Texts put in since the table last grew.
    inserts: usize,
}

/// `IdentNames` sets of a new table (32 KiB).
const IDENT_FIRST_SETS: usize = 1 << 9;
/// The most `IdentNames` sets: 2 MiB per `Ast` on 64-bit (32,768
/// sets of 64 bytes, two 32-byte entries each, so 65,536 texts). A full
/// table does not grow or clear: a new text drops an entry of its set.
const IDENT_MAX_SETS: usize = 1 << 15;

impl IdentNames {
    /// The name and keyword bit of `text` (key `key`) when the table has it.
    /// For a text over `IdentKey::WHOLE` bytes: a shorter one uses
    /// `find_whole`, which compares no text.
    #[inline]
    fn find_long(
        &mut self,
        names: &crate::core::Names,
        key: IdentKey,
        text: &str,
    ) -> Option<(Name, bool)> {
        let set = self.sets.get_mut(set_index(key, self.shift))?;
        let [first, second] = &mut set.0;
        if first.holds(names, key, text) {
            return Some(first.value());
        }
        if second.holds(names, key, text) {
            std::mem::swap(first, second);
            return Some(first.value());
        }
        None
    }

    /// `find_long` of a text of at most `IdentKey::WHOLE` bytes, whose key is
    /// the whole text: no text compare.
    #[inline]
    fn find_whole(&mut self, key: IdentKey) -> Option<(Name, bool)> {
        if key.len > IdentKey::WHOLE {
            return None;
        }
        let set = self.sets.get_mut(set_index(key, self.shift))?;
        let [first, second] = &mut set.0;
        if first.holds_key(key) {
            return Some(first.value());
        }
        if second.holds_key(key) {
            std::mem::swap(first, second);
            return Some(first.value());
        }
        None
    }

    /// Puts the text of key `key` in, with name id `id` and keyword bit
    /// `keyword`, as the most recently used entry of its set.
    fn insert(&mut self, key: IdentKey, id: u32, keyword: bool) {
        if id == 0 {
            return;
        }
        if self.inserts >= self.sets.len().saturating_mul(2) && self.sets.len() < IDENT_MAX_SETS {
            self.grow();
        }
        self.inserts = self.inserts.saturating_add(1);
        let entry = IdentEntry {
            a: key.a,
            b: key.b,
            c: key.c,
            len_keyword: key.len | if keyword { IDENT_KEYWORD } else { 0 },
            id,
        };
        if let Some(set) = self.sets.get_mut(set_index(key, self.shift)) {
            set.0 = [entry, set.0[0]];
        }
    }

    /// Doubles the sets (the first table: `IDENT_FIRST_SETS`) and puts the
    /// entries back, the less recently used first.
    #[cold]
    #[inline(never)]
    fn grow(&mut self) {
        let len = self
            .sets
            .len()
            .saturating_mul(2)
            .max(IDENT_FIRST_SETS)
            .min(IDENT_MAX_SETS);
        let old = std::mem::replace(&mut self.sets, vec![IdentSet::default(); len]);
        // `len` is a power of two from `IDENT_FIRST_SETS` to `IDENT_MAX_SETS`.
        self.shift = 64u32.saturating_sub(len.trailing_zeros());
        self.inserts = 0;
        // The less recently used entries first, so the more recent ones end
        // first in their new sets.
        for entry in old
            .iter()
            .map(|set| set.0[1])
            .chain(old.iter().map(|set| set.0[0]))
        {
            if entry.id != 0
                && let Some(new) = self.sets.get_mut(set_index(entry.key(), self.shift))
            {
                new.0 = [entry, new.0[0]];
            }
        }
    }
}

/// The `IdentNames` set of `key` in a table whose `shift` is `shift`: past
/// the sets (`get` gives `None`) when the table has none.
#[inline]
fn set_index(key: IdentKey, shift: u32) -> usize {
    key.set_hash()
        .checked_shr(shift)
        .and_then(|index| usize::try_from(index).ok())
        .unwrap_or(usize::MAX)
}

/// `FileStore::unlink_children` on the link column `links`. False when the
/// chain does not end (a link past the column, `LINK_NONE` included): the
/// writer latches an internal error.
#[must_use]
fn unlink_children(links: &mut [SlotLinks], index: usize) -> bool {
    let Some(entry) = links.get_mut(index) else {
        return false;
    };
    let mut child = std::mem::replace(&mut entry.first_child, LINK_NONE);
    if child == LINK_NONE {
        return true;
    }
    while child != LINK_END {
        let Some(entry) = links.get_mut(child as usize) else {
            return false;
        };
        child = std::mem::replace(&mut entry.next_sibling, LINK_NONE);
    }
    true
}

/// `FileStore::link_child` on the link column `links`. False, with nothing
/// written, also for a slot past the column: the chain stays unknown.
#[inline]
fn link_child(links: &mut [SlotLinks], parent: usize, last: &mut u32, child: usize) -> bool {
    let (Ok(child_word), true) = (u32::try_from(child), parent < links.len()) else {
        return false;
    };
    match links.get_mut(child) {
        Some(entry) if entry.next_sibling == LINK_NONE => entry.next_sibling = LINK_END,
        _ => return false,
    }
    let previous = if *last == LINK_END {
        links.get_mut(parent).map(|entry| &mut entry.first_child)
    } else {
        links
            .get_mut(*last as usize)
            .map(|entry| &mut entry.next_sibling)
    };
    if let Some(previous) = previous {
        *previous = child_word;
    }
    *last = child_word;
    true
}

// ──────────────────────────────────────────────────────────────────────
// Node data
// ──────────────────────────────────────────────────────────────────────

/// Cells per chunk of `OwnedAst::chunks`.
// PERF: 256 cells of 16 bytes (`BoxedData`, astmem1 P1) is a 4 KiB chunk,
// one small size class of jemalloc.
const OWNED_CHUNK: usize = 256;

/// `OwnedAst::cell_of` of a slot that has no owned node: the nil slot, an
/// alias slot, or a name slot that shares one data
/// (`alloc_store_shared_name_node`).
const NO_CELL: u32 = u32::MAX;

/// A sealed chunk of `OwnedAst::chunks` (up to `OWNED_CHUNK` cells), or
/// the flat table of every cell after the parse (`OwnedAst::flat`). A held
/// read shares it (`HeldStoreNode::Owned`).
pub type OwnedChunk = Rc<Vec<BoxedData>>;

/// The node datas and lists of one file, and what its parse keeps for the
/// publish. The store owns them, and the publish moves them into the file's
/// block (`into_slots`), so they are freed with the `Ast`.
///
/// While the parser runs, a node slot names its data by cell (`cell_of`). A
/// data write (`replace_store_node_data`) fills a new cell and moves the slot to
/// it, so a reader that holds the old data goes on reading it.
#[derive(Default)]
pub(crate) struct OwnedAst {
    /// While the parser runs: the sealed chunks, whose nodes never move, so
    /// a held read can share one apart from the store borrow
    /// (`HeldStoreNode`). Cell `c` is node `c % OWNED_CHUNK` of chunk
    /// `c / OWNED_CHUNK`; the open chunk (`open`) has the chunk index
    /// `chunks.len()`.
    chunks: Vec<OwnedChunk>,
    /// While the parser runs: the open chunk. A new node fills its next
    /// cell (a plain push); a full chunk, or one that a held read needs, is
    /// sealed (`seal`), and the next node starts a new chunk.
    open: Vec<BoxedData>,
    /// After the parse (`finish`): every cell, `flat[cell]`, in one table.
    /// A cell that an early seal skipped holds `hole_data`.
    flat: OwnedChunk,
    /// The cell of each slot, `NO_CELL` for a slot with no owned node. One
    /// entry per record.
    cell_of: Vec<u32>,
    /// The list table of the node data (astshrink1): a list field of node data
    /// names an entry by index (`StoreList`).
    lists: Vec<OwnedList>,
    /// Go `file.jsdocCache` before the publish: the entries of
    /// `set_file_store_js_doc_cache` and of `resolve_file_store_js_doc`.
    jsdoc: FxHashMap<Node, Box<[Node]>>,
    /// The parse diagnostics before the publish
    /// (`set_file_store_parse_fields`).
    diagnostics: Rc<[Diagnostic]>,
}

impl OwnedAst {
    /// The owned part of a new store with room for `slots` slots, with the
    /// entry of the nil slot.
    fn new(slots: usize) -> Self {
        let mut cell_of = Vec::with_capacity(slots);
        cell_of.push(NO_CELL);
        // astshrink1: about one list per 6 nodes (the census of astchunks0),
        // so the table of a large file does not grow through many copies.
        let mut lists = Vec::with_capacity((slots / 6).saturating_add(1));
        // Entry `NIL_LIST_INDEX`: the Go `nil` of a required list field.
        lists.push(OwnedList::new(
            nil_list_range(),
            Box::default(),
            false,
            None,
        ));
        Self {
            cell_of,
            lists,
            ..Self::default()
        }
    }

    /// The node data in cell `cell`.
    #[inline(always)]
    fn node(&self, cell: u32) -> NodeData<'_> {
        match self.flat.get(cell as usize) {
            Some(node) => node.view(),
            None => self.build_node(cell as usize),
        }
    }

    /// `node` while the parser runs. A cell past the open chunk holds no
    /// node: `hole_data`'s, as a cell an early seal skipped.
    #[inline]
    fn build_node(&self, cell: usize) -> NodeData<'_> {
        let node = match self.chunks.get(cell / OWNED_CHUNK) {
            Some(chunk) => chunk.get(cell % OWNED_CHUNK),
            None => self.open.get(cell % OWNED_CHUNK),
        };
        node.map_or(NO_NODE_DATA, BoxedData::view)
    }

    /// The node in cell `cell`, held apart from the store borrow. A cell of
    /// the open chunk seals it first (`&mut`). `None` for a cell of the
    /// open chunk when the caller has only a shared borrow.
    fn held(&self, cell: u32) -> Option<HeldStoreNode> {
        let cell = cell as usize;
        if cell < self.flat.len() {
            return Some(HeldStoreNode::Owned {
                chunk: Rc::clone(&self.flat),
                index: cell,
            });
        }
        let chunk = self.chunks.get(cell / OWNED_CHUNK)?;
        Some(HeldStoreNode::Owned {
            chunk: Rc::clone(chunk),
            index: cell % OWNED_CHUNK,
        })
    }

    /// `held`, which seals the open chunk when it has the cell. `None` for a
    /// cell past the chunks.
    fn held_mut(&mut self, cell: u32) -> Option<HeldStoreNode> {
        if self.flat.is_empty() && cell as usize / OWNED_CHUNK == self.chunks.len() {
            self.seal();
        }
        self.held(cell)
    }

    /// Moves the open chunk to the sealed chunks.
    fn seal(&mut self) {
        let open = std::mem::replace(&mut self.open, Vec::with_capacity(OWNED_CHUNK));
        self.chunks.push(Rc::new(open));
    }

    /// Puts `node` in the next cell and returns that cell.
    // PERF: lsshells M3f. A plain push into the open chunk; M3c tested
    // `Arc::get_mut` (an atomic compare-exchange) per node.
    /// `None`, with nothing put in, past the cells (`owned_cell`) or after
    /// the parse (`finish`): the writer latches an internal error.
    #[inline]
    fn push(&mut self, node: BoxedData) -> Option<u32> {
        if !self.flat.is_empty() {
            return None;
        }
        if self.open.len() == OWNED_CHUNK {
            self.seal();
        } else if self.open.capacity() == 0 {
            self.open.reserve_exact(OWNED_CHUNK);
        }
        let cell = owned_cell(self.chunks.len(), self.open.len())?;
        self.open.push(node);
        Some(cell)
    }

    /// Moves every cell into `flat` (end of the parse). A sealed chunk that
    /// a held read still shares is copied.
    fn finish(&mut self) {
        let chunks = std::mem::take(&mut self.chunks);
        let mut flat = Vec::with_capacity(
            chunks
                .len()
                .saturating_mul(OWNED_CHUNK)
                .saturating_add(self.open.len()),
        );
        for chunk in chunks {
            let mut cells = Rc::try_unwrap(chunk).unwrap_or_else(|chunk| (*chunk).clone());
            flat.append(&mut cells);
            // An early seal (`held_mut`) leaves the rest of its chunk unused.
            // `owned_cell` keeps every cell below `u32::MAX`, so the next
            // multiple is there.
            let end = flat
                .len()
                .checked_next_multiple_of(OWNED_CHUNK)
                .unwrap_or(flat.len());
            flat.resize_with(end, hole_data);
        }
        flat.append(&mut self.open);
        self.open = Vec::new();
        self.flat = Rc::new(flat);
    }

    /// The node data of each slot, by slot (`BlockFile::nodes`), `None` for a
    /// slot with no cell. Data that a data write replaced goes here. Runs after
    /// `finish`.
    // PERF: a published read is one index, as Go's `node.data`, not `cell_of`
    // and then a cell. One pass per file at the publish.
    fn into_slots(&mut self) -> Box<[Option<BoxedData>]> {
        let flat = std::mem::take(&mut self.flat);
        let mut flat = Rc::try_unwrap(flat).unwrap_or_else(|flat| (*flat).clone());
        self.cell_of
            .iter()
            .map(|&cell| {
                let data = flat.get_mut(cell as usize)?;
                Some(std::mem::replace(data, hole_data()))
            })
            .collect()
    }

    /// Adds list `list` and returns its handle in store `file`. `None`, with
    /// nothing added, past the list keys: the writer latches an internal
    /// error.
    fn push_list(&mut self, file: usize, list: OwnedList) -> Option<StoreList> {
        let key = u32::try_from(self.lists.len()).ok()?;
        let file = u32::try_from(file).ok()?;
        let sel = list.sel;
        self.lists.push(list);
        Some(StoreList { file, key, sel })
    }
}

/// The node data that a read of a slot or cell with no node gets after its
/// reader latched an internal error: a token's, which has no field, so every
/// field read of it gives the neutral value too.
pub(crate) const NO_NODE_DATA: NodeData<'static> = NodeData::Token(&crate::astdata::TokenData);

/// The data in a cell that an early seal skipped (`OwnedAst::finish`). No
/// slot names it. Its data box has no size, so it allocates nothing.
fn hole_data() -> BoxedData {
    BoxedData::Token(Box::new(crate::astdata::TokenData))
}

/// The cell of node `index` of chunk `chunk` (`OwnedAst::chunks`). `None`
/// past the cells: `NO_CELL` is no cell.
fn owned_cell(chunk: usize, index: usize) -> Option<u32> {
    chunk
        .checked_mul(OWNED_CHUNK)
        .and_then(|first| first.checked_add(index))
        .and_then(|cell| u32::try_from(cell).ok())
        .filter(|cell| *cell != NO_CELL)
}

/// A list of a store: Go `*NodeList`. The store's list table
/// (`OwnedAst::lists`) names it by index, and that index is the astdata list
/// field of the node data that holds it: 4 bytes, with no copy of the ids
/// (astshrink1). A `NodeList` handle names the same entry, so a list that the
/// parser made and the same list read from node data are one list, like the
/// Go pointer.
#[derive(Debug)]
pub struct OwnedList {
    /// Go `list.Loc` in astdata form (`ts_range`).
    range: crate::astdata::text::TextRange,
    /// The store ids of the nodes (`store_child_id`).
    nodes: Box<[crate::astdata::NodeId]>,
    /// `StoreList::sel` of the list, which a handle copies.
    sel: u32,
    /// Go `ModifiersToFlags(nodes)` of a modifier list; `None` for a node
    /// list.
    flags: Option<crate::astdata::ModifierFlags>,
}

impl OwnedList {
    fn new(
        range: crate::astdata::text::TextRange,
        nodes: Box<[crate::astdata::NodeId]>,
        has_trailing_comma: bool,
        flags: Option<crate::astdata::ModifierFlags>,
    ) -> Self {
        let sel = StoreList::sel_of(&range, has_trailing_comma, nodes.len());
        Self {
            range,
            nodes,
            sel,
            flags,
        }
    }

    /// Go `list.Loc` in astdata form.
    #[must_use]
    pub fn range(&self) -> crate::astdata::text::TextRange {
        self.range
    }

    /// The store ids of the nodes.
    #[must_use]
    pub fn ids(&self) -> &[crate::astdata::NodeId] {
        &self.nodes
    }

    /// Go `modifiers.ModifierFlags` of a modifier list; `None` for a node
    /// list.
    #[must_use]
    pub fn modifier_flags(&self) -> Option<ModifierFlags> {
        self.flags.map(|flags| ModifierFlags(flags.0))
    }

    /// The address of the list, for Go pointer compares and keys
    /// (`NodeList::list_ptr`). It stays the same from the publish on; the
    /// table of a store being parsed can grow.
    #[must_use]
    pub fn ptr(&self) -> *const () {
        std::ptr::from_ref(self).cast()
    }
}

/// A list of a store, as a `NodeList`, `ModifierList` or `NodeSlice` names it:
/// entry `key` of the list table of store `file`. A list field of node data
/// names the same entry (astshrink1). It is read at each use
/// (`with_store_list`), so it keeps no borrow. 12 bytes, so the list handles
/// stay 16 bytes.
// PERF: lsshells M3f. The handle also keeps what the hot list reads need
// and a list never changes (`sel`: the Go nil marker, the astdata
// `has_trailing_comma` bit and the length), so `NodeList::is_nil`,
// `NodeList::nodes` and `NodeSlice::len` read no store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreList {
    file: u32,
    key: u32,
    /// Bit 0: the range is the Go nil marker (`is_nil_list_range`). Bit 1: the
    /// astdata `has_trailing_comma` bit. Bits 2 to 31: the length, or `LEN_MAX`
    /// for a longer list (then read at each use).
    sel: u32,
}

impl StoreList {
    const NIL_BIT: u32 = 1;
    const COMMA_BIT: u32 = 1 << 1;
    const LEN_SHIFT: u32 = 2;
    const LEN_MAX: u32 = u32::MAX >> Self::LEN_SHIFT;

    /// The `sel` of a list with range `range`, the astdata
    /// `has_trailing_comma` bit `comma` and `len` nodes.
    fn sel_of(range: &crate::astdata::text::TextRange, comma: bool, len: usize) -> u32 {
        let mut bits = 0;
        if is_nil_list_range(range) {
            bits |= Self::NIL_BIT;
        }
        if comma {
            bits |= Self::COMMA_BIT;
        }
        let len = u32::try_from(len).map_or(Self::LEN_MAX, |len| len.min(Self::LEN_MAX));
        bits | (len << Self::LEN_SHIFT)
    }

    /// The handle of list field `list` of node data of store `file`, whose
    /// list table is `lists`. `None` for an entry past the table, which the
    /// store's node data never names (`OwnedAst::push_list`): the reader
    /// latches an internal error.
    #[inline]
    pub(crate) fn in_table(
        file: usize,
        lists: &[OwnedList],
        list: &crate::astdata::NodeList,
    ) -> Option<Self> {
        let index = list.index();
        Some(Self {
            file: u32::try_from(file).ok()?,
            key: u32::try_from(index).ok()?,
            sel: lists.get(index)?.sel,
        })
    }

    /// The store id of the list.
    #[inline]
    #[must_use]
    pub fn file(self) -> usize {
        self.file as usize
    }

    /// True when the list is the Go `nil` marker (`NIL_LIST_POS`): Go
    /// `list == nil`.
    #[inline]
    #[must_use]
    pub fn is_nil_marker(self) -> bool {
        self.sel & Self::NIL_BIT != 0
    }

    /// The astdata `has_trailing_comma` bit.
    #[inline]
    #[must_use]
    pub fn stored_trailing_comma(self) -> bool {
        self.sel & Self::COMMA_BIT != 0
    }

    /// The number of nodes in the list.
    #[inline]
    #[must_use]
    pub fn len(self, ast: &Ast) -> usize {
        match self.sel >> Self::LEN_SHIFT {
            Self::LEN_MAX => self.long_len(ast),
            len => len as usize,
        }
    }

    /// `len` of a list of `LEN_MAX` nodes or more.
    #[cold]
    #[inline(never)]
    fn long_len(self, ast: &Ast) -> usize {
        with_store_list(ast, self, |l| l.ids().len()).unwrap_or_default()
    }

    /// True when the list has no nodes.
    #[inline]
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.sel >> Self::LEN_SHIFT == 0
    }
}

/// `read` on list `list`: an entry of the table of a published file, or of an
/// unpublished store (borrowed while `read` runs, so `read` must not change
/// that store). `None`, with an internal error latched, when the list is not
/// in its table.
#[inline]
pub fn with_store_list<R>(
    ast: &Ast,
    list: StoreList,
    read: impl FnOnce(&OwnedList) -> R,
) -> Option<R> {
    let file = list.file();
    let found = match file_block(ast, file) {
        Some(block) => block.file.lists.get(list.key as usize).map(read),
        None => try_with_store(ast, file, |s| {
            s.owned.lists.get(list.key as usize).map(read)
        })?,
    };
    if found.is_none() {
        ast.fail("a store list past its table");
    }
    found
}

/// List `list` when its file is published, else `None`.
#[inline]
pub(crate) fn published_list(ast: &Ast, list: StoreList) -> Option<&OwnedList> {
    file_block(ast, list.file())?
        .file
        .lists
        .get(list.key as usize)
}

/// The `NodeList` handle of list field `l` of the node data of store node `n`.
/// Nil, with an internal error latched, for a list past its table.
#[must_use]
pub fn store_data_list(ast: &Ast, n: Node, l: crate::astdata::NodeList) -> NodeList {
    let file = n.file_index();
    let list = match file_block(ast, file) {
        Some(block) => StoreList::in_table(file, &block.file.lists, &l),
        None => {
            try_with_store(ast, file, |s| StoreList::in_table(file, &s.owned.lists, &l)).flatten()
        }
    };
    match list {
        Some(list) => NodeList::store(list),
        None => {
            ast.fail("a store list past its table");
            NodeList::NIL
        }
    }
}

/// A new list of unpublished store `file`: `range`, no nodes, and the astdata
/// `has_trailing_comma` bit (parser `createMissingList`,
/// `NodeList::with_missing_marker`).
#[must_use]
pub fn new_store_missing_list(
    ast: &Ast,
    file: usize,
    range: crate::astdata::text::TextRange,
) -> Option<StoreList> {
    let list = with_store_mut(ast, file, |s| {
        s.owned
            .push_list(file, OwnedList::new(range, Box::default(), true, None))
    })?;
    if list.is_none() {
        ast.fail("too many lists in one store");
    }
    list
}

/// The node data of a slot of an unpublished store, held apart from the store,
/// so the reader can make and change nodes of that store: an owned cell with
/// its chunk, or the shared data of a name slot.
pub enum HeldStoreNode {
    Shared(NodeData<'static>),
    Owned { chunk: OwnedChunk, index: usize },
}

impl HeldStoreNode {
    /// The held node data.
    #[inline(always)]
    #[must_use]
    pub fn data(&self) -> NodeData<'_> {
        match self {
            Self::Shared(node) => *node,
            Self::Owned { chunk, index } => chunk.get(*index).map_or(NO_NODE_DATA, BoxedData::view),
        }
    }
}

/// `read` on the node data of unpublished store node `n`, with the store
/// borrowed while `read` runs. `read` must not change the store of `n` (a field
/// read); `held_store_node` gives a node that a reader that makes nodes can
/// hold. For a handle that names no node of an unpublished store, `read` gets
/// `NO_NODE_DATA` with an internal error latched.
pub fn with_scoped_store_node<R>(ast: &Ast, n: Node, read: impl FnOnce(NodeData<'_>) -> R) -> R {
    let (file, index) = (n.file_index(), slot_index(n));
    let store = unpublished_store(ast, file).and_then(|store| store.try_borrow().ok());
    match store.as_ref().and_then(|store| store.slot_ast_node(index)) {
        Some(data) => read(data),
        None => {
            no_node_read(ast, n);
            read(NO_NODE_DATA)
        }
    }
}

/// Latches the internal error of a node data read of `n`, which names no
/// node of the `Ast`.
#[cold]
#[inline(never)]
pub(crate) fn no_node_read(ast: &Ast, n: Node) {
    if n.is_nil() {
        ast.fail("nil node dereference");
    } else {
        ast.fail(format!("node {n:?} is not synthetic and has no store"));
    }
}

/// The node data of unpublished store node `n` held apart from its store
/// (`HeldStoreNode`), so the reader can make and change nodes of that store.
/// `NO_NODE_DATA`, with an internal error latched, for a handle that names no
/// node of an unpublished store.
#[must_use]
pub fn held_store_node(ast: &Ast, n: Node) -> HeldStoreNode {
    let index = slot_index(n);
    // A held read inside a scoped read of the same store (a shared borrow)
    // cannot seal the open chunk, so it clones the node.
    let held =
        unpublished_store(ast, n.file_index()).and_then(|store| match store.try_borrow_mut() {
            Ok(mut s) => s.held_slot_node_mut(index),
            Err(_) => store.try_borrow().ok()?.held_slot_node(index),
        });
    held.unwrap_or_else(|| {
        no_node_read(ast, n);
        HeldStoreNode::Shared(NO_NODE_DATA)
    })
}

/// The list field that `sel` finds in the data of unpublished store node `n`:
/// `None` when the data has no such field, `Some(None)` when the field is Go
/// `nil`. `None`, with an internal error latched, for a handle that names no
/// node of an unpublished store.
#[must_use]
pub fn scoped_store_list_of(ast: &Ast, n: Node, sel: ListSel) -> Option<Option<StoreList>> {
    let (file, index) = (n.file_index(), slot_index(n));
    let store = unpublished_store(ast, file).and_then(|store| store.try_borrow().ok());
    let Some(data) = store.as_ref().and_then(|store| store.slot_ast_node(index)) else {
        no_node_read(ast, n);
        return None;
    };
    let found = sel(data)?;
    let Some(list) = found else {
        return Some(None);
    };
    let picked = store
        .as_ref()
        .and_then(|store| StoreList::in_table(file, &store.owned.lists, list.nodes()));
    if picked.is_none() {
        ast.fail("a store list past its table");
    }
    Some(picked)
}

impl FileStore {
    /// The owned cell of slot `index`, `NO_CELL` for none and past the slots.
    #[inline]
    fn cell_of(&self, index: usize) -> u32 {
        self.owned.cell_of.get(index).copied().unwrap_or(NO_CELL)
    }

    /// The node data of node slot `index`. `None` for the nil slot, alias
    /// slots and an index past the slots: the reader latches.
    #[inline(always)]
    fn slot_ast_node(&self, index: usize) -> Option<NodeData<'_>> {
        match self.cell_of(index) {
            NO_CELL => shared_name_node(self.kind(index)),
            cell => Some(self.owned.node(cell)),
        }
    }

    /// `slot_ast_node`, held apart from the store borrow. A node of the
    /// open chunk is cloned: this borrow is shared (see `held_store_node`).
    fn held_slot_node(&self, index: usize) -> Option<HeldStoreNode> {
        match self.cell_of(index) {
            NO_CELL => shared_name_node(self.kind(index)).map(HeldStoreNode::Shared),
            cell => Some(
                self.owned
                    .held(cell)
                    .unwrap_or_else(|| HeldStoreNode::Owned {
                        chunk: Rc::new(vec![self.owned.node(cell).to_boxed()]),
                        index: 0,
                    }),
            ),
        }
    }

    /// `held_slot_node` with the store borrowed for a write: a node of the
    /// open chunk seals it.
    fn held_slot_node_mut(&mut self, index: usize) -> Option<HeldStoreNode> {
        match self.cell_of(index) {
            NO_CELL => shared_name_node(self.kind(index)).map(HeldStoreNode::Shared),
            cell => self.owned.held_mut(cell),
        }
    }
}

// ──────────────────────────────────────────────────────────────────────
// Files
// ──────────────────────────────────────────────────────────────────────

/// The `LoadedFile` of published file `file`. When it is not published, the
/// empty `LoadedFile` of no file, with an internal error latched.
#[inline]
#[must_use]
pub fn loaded_file(ast: &Ast, file: usize) -> &LoadedFile {
    match try_loaded_file(ast, file) {
        Some(loaded_file) => loaded_file,
        None => not_published(ast, file),
    }
}

/// `loaded_file` of a file that is not published.
#[cold]
#[inline(never)]
fn not_published(ast: &Ast, file: usize) -> &LoadedFile {
    ast.fail(format!("file {file} is not published"));
    &ast.no_file
}

/// `loaded_file`, or `None` for a store still being built, a synthetic id or
/// an unknown id.
#[inline]
#[must_use]
pub fn try_loaded_file(ast: &Ast, file: usize) -> Option<&LoadedFile> {
    file_block(ast, file).map(|b| &b.file.loaded_file)
}

/// True when `file` is published.
#[inline]
#[must_use]
pub fn is_published(ast: &Ast, file: usize) -> bool {
    file_block(ast, file).is_some()
}

/// Ids of the stores that the `Ast` built and did not publish, in id order.
/// The publish gives them their `LoadedFile`s.
#[must_use]
pub fn unpublished_file_ids(ast: &Ast) -> std::ops::Range<usize> {
    let first = ast.build.first.get();
    first..first.saturating_add(ast.build.len.get())
}

/// True when file `file` was parsed by the ported parser.
#[inline]
#[must_use]
pub fn has_file_store(ast: &Ast, file: usize) -> bool {
    file_block(ast, file).is_some() || unpublished_store(ast, file).is_some()
}

/// True when `n` is a node of a store file.
#[inline]
#[must_use]
pub fn is_store_node(ast: &Ast, n: Node) -> bool {
    n.is_some() && has_file_store(ast, n.file_index())
}

/// Go `file.FileName()` of a store file.
#[must_use]
pub fn file_store_file_name(ast: &Ast, file: usize) -> &str {
    ast.names.text(&file_store_name(ast, file))
}

/// `file_store_file_name` as the `Name`.
#[must_use]
pub fn file_store_name(ast: &Ast, file: usize) -> Name {
    match file_block(ast, file) {
        Some(block) => block.file.file_name,
        None => try_with_store(ast, file, |s| s.file_name).unwrap_or_default(),
    }
}

/// Go `file.Text()` of a store file.
#[must_use]
pub fn file_store_text(ast: &Ast, file: usize) -> FileText {
    match file_block(ast, file) {
        Some(block) => block.file.text.clone(),
        None => try_with_store(ast, file, |s| s.text.clone()).unwrap_or_default(),
    }
}

/// Go `result.jsdocCache = p.createJSDocCache()` in `finishSourceFile`.
pub fn set_file_store_js_doc_cache(ast: &Ast, file: usize, cache: &FxHashMap<Node, Vec<Node>>) {
    with_store_mut(ast, file, |s| {
        s.owned.jsdoc = cache
            .iter()
            .map(|(node, jsdocs)| (*node, jsdocs.clone().into_boxed_slice()))
            .collect();
    });
}

/// Go `result.diagnostics` in `finishSourceFile`.
pub fn set_file_store_parse_fields(ast: &Ast, file: usize, diagnostics: Rc<[Diagnostic]>) {
    with_store_mut(ast, file, |s| s.owned.diagnostics = diagnostics);
}

/// Go `file.Diagnostics()` (the parse diagnostics) of an unpublished store file.
#[must_use]
pub fn file_store_diagnostics(ast: &Ast, file: usize) -> Rc<[Diagnostic]> {
    try_with_store(ast, file, |s| Rc::clone(&s.owned.diagnostics)).unwrap_or_default()
}

/// Go `file.jsdocCache[node]` of a store file whose program is not installed
/// yet. It never parses (Go `EagerJSDoc`). The list is read at each use
/// (`NodeSlice::from_file_js_doc`).
#[must_use]
pub fn file_store_js_doc(ast: &Ast, file: usize, node: Node) -> Option<NodeSlice<'_>> {
    try_with_store(ast, file, |s| s.owned.jsdoc.contains_key(&node))?
        .then(|| NodeSlice::from_file_js_doc(ast, file, node))
}

/// `read` on the JSDoc cache entry of `node` in unpublished store `file`
/// (`file_store_js_doc`). `None` when `file` is no such store or the entry is
/// missing.
pub fn with_owned_store_js_doc<R>(
    ast: &Ast,
    file: usize,
    node: Node,
    read: impl FnOnce(&[Node]) -> R,
) -> Option<R> {
    let store = unpublished_store(ast, file)?;
    let store = store.try_borrow().ok()?;
    store.owned.jsdoc.get(&node).map(|jsdocs| read(jsdocs))
}

/// Go `result.SetHasLazyJSDoc(true)` in `finishSourceFile`. The store keeps
/// the parse options and script kind of the file for
/// `resolve_file_store_js_doc`.
pub fn set_file_store_lazy_js_doc(
    ast: &Ast,
    file: usize,
    parse_options: &SourceFileParseOptions,
    script_kind: ScriptKind,
) {
    let lazy = Some((parse_options.clone(), script_kind));
    with_store_mut(ast, file, |s| s.lazy_js_doc = lazy);
}

// Go: ast/ast.go:2672 (*SourceFile).resolveJSDoc
/// Go `node.JSDoc(file)` of a store file whose program is not installed
/// yet: the cache, then, in a lazy file (`set_file_store_lazy_js_doc`), Go
/// `parseJSDocForNode`, whose result the cache keeps. None on a cache miss
/// in a file that is not lazy.
// PORT: Go takes `jsdocMu`. A compilation has one thread.
#[must_use]
pub fn resolve_file_store_js_doc(ast: &Ast, file: usize, node: Node) -> Option<NodeSlice<'_>> {
    if let Some(jsdocs) = file_store_js_doc(ast, file, node) {
        return Some(jsdocs);
    }
    let (parse_options, script_kind, text) = try_with_store(ast, file, |s| {
        s.lazy_js_doc
            .clone()
            .map(|(parse_options, script_kind)| (parse_options, script_kind, s.text.clone()))
    })??;
    let jsdocs = crate::frontend::parser::parse_js_doc_for_node(
        ast,
        &parse_options,
        &text,
        script_kind,
        node,
    );
    with_store_mut(ast, file, |s| {
        s.owned.jsdoc.insert(node, jsdocs.into_boxed_slice());
    });
    Some(NodeSlice::from_file_js_doc(ast, file, node))
}

/// True when node reads of store file `file` must use the store, because
/// the file is not published yet (the parser is still running).
#[must_use]
pub fn is_file_store_before_program(ast: &Ast, file: usize) -> bool {
    !is_published(ast, file) && has_file_store(ast, file)
}

/// Ends the parse of a file. Record and data writes panic after this.
/// Records cannot change after this, so it also marks the source file roots
/// (`mark_source_file_roots`) and makes the facts that the publish keeps
/// (`FileStore::facts`).
pub fn freeze_file_store(ast: &Ast, file: usize) {
    with_store_mut(ast, file, |s| s.freeze(&ast.build, &ast.names));
}

/// Latches an internal error of a store from code that reaches the names of
/// its `Ast`, not the `Ast` (`Ast::fail`).
#[cold]
#[inline(never)]
fn store_failure(names: &crate::core::Names, message: impl Into<std::borrow::Cow<'static, str>>) {
    let _ = names
        .budget()
        .fail(submilli_tsc_core::failure::InternalError::new(message));
}

impl FileStore {
    /// `freeze_file_store` for this store.
    fn freeze(&mut self, build: &BuildStores, names: &crate::core::Names) {
        self.end_parse(build);
        self.parser_flags = Some(self.records.iter().map(NodeRecord::flags).collect());
        self.make_facts(names);
    }

    /// Makes `facts` and the U1 (e) `bind_estimate` from `build_facts`.
    /// Then moves the R2-5 build vector into `links`.
    // PERF: no pass over the node data. Debug builds check the records and
    // kids against the node data (`debug_check_kids`). storefast1: no pass
    // over the records or kinds either, unless a parent in another store or
    // a deprecated tag was written (`BuildFacts`). Debug builds check the
    // result against the pass (`debug_scan_facts`).
    fn make_facts(&mut self, names: &crate::core::Names) {
        // `build_facts` is taken, so a second pass would write the facts of
        // an empty store (R202 review).
        if self.facts_made {
            store_failure(names, "make_facts ran twice on one store");
            return;
        }
        let built = std::mem::take(&mut self.build_facts);
        // `StoreFacts::add` of every node slot after slot 0.
        let node_records = || self.records.iter().skip(1).filter(|r| r.is_node());
        let facts = StoreFacts {
            alias_free: !built.has_alias_slot,
            // A record gets a foreign parent code only with a new entry of
            // `foreign_parents` (`foreign_parent_code`).
            parents_local: self.foreign_parents.is_empty()
                || node_records().all(|r| !r.has_foreign_parent()),
            has_export_alias_kind: built.has_export_alias_kind,
            has_flow_constraint_kind: built.has_flow_constraint_kind,
            has_deprecated_tag: built.deprecated_tag_written
                && node_records().any(|r| {
                    r.flags()
                        .intersects(NodeFlags::POSSIBLY_CONTAINS_DEPRECATED_TAG)
                }),
        };
        #[cfg(debug_assertions)]
        if !self.scanned_facts_equal(facts, built.counts.estimate()) {
            store_failure(names, "storefast1: store facts kept as slots are made");
        }
        self.facts = facts;
        self.facts_made = true;
        self.bind_estimate = built.counts.estimate();
        #[cfg(debug_assertions)]
        if let Err(problem) = self.check_kids(names) {
            let _ = names.budget().fail(problem);
        }
        // R2-5: a link written after the slot was made must have gone
        // through `replace_store_node_data` or the parser's parent writes.
        // The chains are checked against Go `ForEachChild` when the binder
        // walks them (`bind_each_child`).
        let slots = self.records.len();
        let links = std::mem::take(&mut self.build_links);
        self.links = if links.len() == slots {
            links.into_boxed_slice()
        } else {
            vec![SlotLinks::NONE; slots].into_boxed_slice()
        };
    }

    /// storefast1, debug builds: `facts` and `estimate` (from `BuildFacts`)
    /// equal the ones of one pass over the records and kinds.
    #[cfg(debug_assertions)]
    fn scanned_facts_equal(&self, facts: StoreFacts, estimate: BindEstimate) -> bool {
        let mut scanned = StoreFacts::ONLY_NIL_SLOT;
        let mut counts = BindCounts::default();
        for (i, (record, &kind)) in self.records.iter().zip(&self.kinds).enumerate() {
            counts.add(kind);
            if i != NIL_SLOT as usize {
                scanned.add(record, kind);
            }
        }
        format!("{facts:?} {estimate:?}") == format!("{scanned:?} {:?}", counts.estimate())
    }

    /// AST node records, debug builds: checks every record and kids entry
    /// against the node data of its slot, and gives the first difference.
    /// - U4: the child fields are unknown or equal the value
    ///   `store_node_children` makes from the final node data (a child
    ///   written after the slot was made must have gone through
    ///   `replace_store_node_data`, which makes the entry again; C2: the
    ///   `typed` field too).
    /// - U1 (a) (d): an identifier slot whose data has a text has that
    ///   name; one whose data text is empty (`alloc_store_name_node`,
    ///   `alloc_store_shared_name_node`) keeps the name it was made with. The
    ///   keyword bit follows the name.
    /// - U1 (b): the modifier bits equal the flags of the node's own list.
    /// - The kind fits the node data, and the `NO_NODE` bit agrees with the
    ///   node column.
    fn check_kids(
        &self,
        names: &crate::core::Names,
    ) -> Result<(), submilli_tsc_core::failure::InternalError> {
        let fail = |what: &str, i: usize| {
            Err(submilli_tsc_core::failure::InternalError::new(format!(
                "{what} of slot {i} differs from the node data"
            )))
        };
        for (i, ((record, kids), &kind)) in self
            .records
            .iter()
            .zip(&self.kids)
            .zip(&self.kinds)
            .enumerate()
        {
            let keyword = record.has_bit(NodeRecord::TEXT_IS_KEYWORD);
            let node = if record.is_node() {
                self.slot_ast_node(i)
            } else {
                None
            };
            let Some(node) = node else {
                if kind != SyntaxKind::Unknown
                    || kids.children() != SlotChildren::UNKNOWN
                    || kids.word() != 0
                    || keyword
                {
                    return fail("the kind, kids, word or keyword bit of an empty slot", i);
                }
                continue;
            };
            if !node.matches_syntax_kind(kind) {
                return fail("the kind", i);
            }
            let entry = kids.children();
            if i != NIL_SLOT as usize
                && entry != SlotChildren::UNKNOWN
                && entry != super::node::store_node_children(kind, node)
            {
                return fail("U4 children", i);
            }
            let modifier_bits =
                super::node::store_node_modifier_bits(kind, node, |m| self.modifier_list_bits(m));
            if kids.modifier_bits(kind) != modifier_bits {
                return fail("U1 (b) modifier bits", i);
            }
            if is_name_kind(kind) {
                let name = kids.text_name(kind);
                let text = identifier_text(node);
                if !(text.is_empty() || names.text(&name) == text) {
                    return fail("U1 (a) name", i);
                }
                if keyword != (get_identifier_token(names.text(&name)) != SyntaxKind::Identifier) {
                    return fail("U1 (a) keyword bit", i);
                }
            } else if keyword {
                return fail("U1 (a) keyword bit on a non-name slot", i);
            }
        }
        Ok(())
    }

    /// Marks the store finished and marks its source file roots. Gives the
    /// identifier name cache back to the build state of the `Ast`.
    fn end_parse(&mut self, build: &BuildStores) {
        self.frozen = true;
        if let Some(idents) = self.idents.take() {
            build.idents.set(Some(idents));
        }
        self.records.shrink_to_fit();
        self.kinds.shrink_to_fit();
        self.kids.shrink_to_fit();
        self.owned.cell_of.shrink_to_fit();
        self.owned.lists.shrink_to_fit();
        self.owned.finish();
        mark_source_file_roots(self);
    }

    /// The block of this store, which has id `file` (`publish_file_stores`):
    /// drops what only the parse and the loader used, and makes the facts when
    /// `freeze_file_store` did not.
    fn publish(
        mut self,
        build: &BuildStores,
        names: &crate::core::Names,
        file: usize,
        loaded_file: LoadedFile,
    ) -> FileBlock {
        if !self.frozen {
            // PORT: a store whose parse did not finish (a parse panic).
            self.end_parse(build);
            // R2-5: a panic can stop the parser between two children of a
            // node, so its chains may be partial. No links: the binder uses
            // Go `ForEachChild` (`make_facts`).
            self.build_links = Vec::new();
        }
        if self.root_slot != NIL_SLOT {
            self.root = handle(file, self.root_slot);
        }
        if !self.facts_made {
            self.make_facts(names);
        }
        if cfg!(debug_assertions)
            && record_resolve(file, NIL_SLOT as usize, &self.records) != Node::NIL
        {
            store_failure(names, "the nil slot of a store resolves to a node");
        }
        let nodes = self.owned.into_slots();
        FileBlock {
            kinds: self.kinds.into_boxed_slice(),
            records: self.records.into_boxed_slice(),
            kids: self.kids.into_boxed_slice(),
            file: Box::new(BlockFile {
                nodes,
                lists: self.owned.lists.into_boxed_slice(),
                facts: self.facts,
                root: self.root,
                foreign: self.foreign_parents.into_boxed_slice(),
                links: self.links,
                loaded_file,
                subtree_facts: OnceCell::new(),
                file_name: self.file_name,
                text: self.text,
                ecma_line_starts: OnceCell::new(),
                bind_estimate: self.bind_estimate,
            }),
        }
    }
}

/// Number of slots (nil, alias and node slots). Per-node vectors that are
/// indexed by `NodeId::index()` (`LoadedFile::parser_flags`) need this length.
#[must_use]
pub fn file_store_slot_count(ast: &Ast, file: usize) -> usize {
    file_block(ast, file)
        .map(|b| b.records.len())
        .unwrap_or_else(|| try_with_store(ast, file, |s| s.records.len()).unwrap_or_default())
}

/// The parser `node.Flags` of every slot, indexed by slot index. Nil and
/// alias slots give no flags. The loader fills `LoadedFile::parser_flags` from
/// this for the binder, before the publish.
#[must_use]
pub fn file_store_parser_flags(ast: &Ast, file: usize) -> Vec<NodeFlags> {
    // AST node records, step 2: the records of a published file also hold
    // the flags that the binder added, so its parser flags are the ones
    // that its `LoadedFile` took before the publish.
    if let Some(loaded_file) = try_loaded_file(ast, file) {
        return loaded_file.parser_flags.clone();
    }
    let computed = |s: &FileStore| s.records.iter().map(NodeRecord::flags).collect();
    with_store_mut(ast, file, |s| {
        s.parser_flags.take().unwrap_or_else(|| computed(s))
    })
    .unwrap_or_default()
}

/// Publishes the stores of `ast`: `loaded_files[i]` is the `LoadedFile` of id `i`. The
/// loader calls this once per program. The stores are then read-only but for
/// the binder fields, and a node read borrows them from the `Ast`. An empty
/// publish does nothing. `Err`, with nothing published, on a second publish,
/// while a store is borrowed, and when `loaded_files` has not one `LoadedFile` per store.
// PORT: Go needs no publish; its nodes are heap objects. The publish also
// computes `NodeHeader::source_file_is_root` for `get_source_file_of_node`.
pub fn publish_file_stores(
    ast: &Ast,
    loaded_files: Vec<LoadedFile>,
) -> Result<(), submilli_tsc_core::failure::InternalError> {
    use submilli_tsc_core::failure::InternalError;
    let count = ast.build.len.get();
    if ast.blocks.get().is_some() {
        return Err(InternalError::new(
            "publish_file_stores: an Ast publishes once",
        ));
    }
    if loaded_files.len() != count {
        return Err(InternalError::new(format!(
            "publish_file_stores: a publish needs one LoadedFile per store ({count} stores, {} \
             LoadedFiles)",
            loaded_files.len()
        )));
    }
    if count == 0 {
        return Ok(());
    }
    let stores = ast.build.take_all().ok_or_else(|| {
        InternalError::new("publish_file_stores: a publish needs no store borrowed")
    })?;
    let blocks: Box<[FileBlock]> = stores
        .into_iter()
        .zip(loaded_files)
        .enumerate()
        .map(|(file, (store, loaded_file))| {
            store.publish(&ast.build, &ast.names, file, loaded_file)
        })
        .collect();
    // No parse needs the identifier name cache after this one.
    drop(ast.build.idents.take());
    ast.blocks
        .set(blocks)
        .map_err(|_| InternalError::new("publish_file_stores: an Ast publishes once"))
}

/// Sets `store.root_slot` and `NodeHeader::source_file_is_root` of each node
/// slot whose Go parent walk (`GetSourceFileOfNode`) ends at that root.
/// Headers are frozen, so the walk result cannot change. A walk that leaves
/// the store (a synthetic or foreign parent) stays unmarked and is walked
/// at read time.
fn mark_source_file_roots(store: &mut FileStore) {
    // PERF: step 4b, storefast1. The walk reads the record and kind columns
    // through one iterator, so it has no bounds checks for them.
    store.root_slot = mark_roots(&store.records, &store.kinds);
}

/// `mark_source_file_roots` on the columns of a store: the root slot (0 for
/// none).
///
/// The result of a slot is a function of the slot alone: true when its
/// parent chain (parents in this store) reaches slot `root` before any other
/// SourceFile slot, a nil or foreign parent, or a slot it has passed. The
/// walk goes down from the last slot, so a node slot above the current one
/// already has its bit.
// PERF: storefast1. The parser makes a parent after its children, so
// nearly every node slot copies the bit of a node slot above it, with no
// state vector. Only a parent at or below the slot (or a parent slot that
// holds no node) takes `RootWalk::mark`, which keeps the state of the walks
// that R200 made for every slot. The bit goes in through the `Cell` flags
// word, so the walk reads the columns through iterators, with one bounds
// check per slot (the parent).
fn mark_roots(records: &[NodeRecord], kinds: &[SyntaxKind]) -> u32 {
    // PORT: the parser makes the SourceFile node last, so the root is the
    // last SourceFile slot. Any other SourceFile node stays unmarked. The
    // columns have one entry per slot (`FileStore::has_build_columns`).
    let Some((root, root_word)) = records
        .iter()
        .zip(kinds)
        .enumerate()
        .rev()
        .find(|(_, (record, kind))| record.is_node() && **kind == SyntaxKind::SourceFile)
        .and_then(|(root, _)| Some((root, u32::try_from(root).ok()?)))
    else {
        return 0;
    };
    let mut walk = RootWalk::default();
    let slots = records.iter().zip(kinds).enumerate().skip(1).rev();
    for (start, (record, &kind)) in slots {
        if !record.is_node() {
            continue;
        }
        let is_root = if kind == SyntaxKind::SourceFile {
            start == root
        } else {
            match record.local_parent() {
                None => false,
                Some(parent) => match records.get(parent) {
                    Some(up) if parent > start && up.is_node() => {
                        up.has_bit(NodeRecord::SOURCE_FILE_ROOT)
                    }
                    _ => walk.mark(records, kinds, root, start),
                },
            }
        };
        record.set_root_bit(is_root);
    }
    root_word
}

/// The state of the slots that `mark_roots` walked: the slot walk of R200,
/// for the rare slot whose parent is not a node slot above it.
#[derive(Default)]
struct RootWalk {
    /// `UNSEEN`, `ON_PATH`, `ROOT` or `NOT_ROOT` per slot, made by the first
    /// walk.
    state: Vec<u8>,
    path: Vec<usize>,
}

impl RootWalk {
    const UNSEEN: u8 = 0;
    const ON_PATH: u8 = 1;
    const ROOT: u8 = 2;
    const NOT_ROOT: u8 = 3;

    /// The bit of slot `start` (and of each slot of its walk, which gets it
    /// too): its parent chain up to a node slot above `start` (whose bit is
    /// made), a SourceFile slot, a nil or foreign parent, or a slot that
    /// the walk has passed (a parent cycle: Go never returns; the walk at
    /// read time handles it).
    #[cold]
    #[inline(never)]
    fn mark(
        &mut self,
        records: &[NodeRecord],
        kinds: &[SyntaxKind],
        root: usize,
        start: usize,
    ) -> bool {
        if self.state.is_empty() {
            self.state = vec![Self::UNSEEN; records.len()];
        }
        let state = &mut self.state;
        let mut cur = start;
        let is_root = loop {
            // A slot past the columns ends the walk as a nil parent does.
            let (Some(record), Some(kind), Some(seen)) =
                (records.get(cur), kinds.get(cur), state.get_mut(cur))
            else {
                break false;
            };
            if cur > start && record.is_node() {
                break record.has_bit(NodeRecord::SOURCE_FILE_ROOT);
            }
            match *seen {
                Self::ROOT => break true,
                Self::NOT_ROOT | Self::ON_PATH => break false,
                _ => {}
            }
            *seen = Self::ON_PATH;
            self.path.push(cur);
            if *kind == SyntaxKind::SourceFile {
                break cur == root;
            }
            let Some(parent) = record.local_parent() else {
                break false;
            };
            cur = parent;
        };
        let result = if is_root { Self::ROOT } else { Self::NOT_ROOT };
        for &i in &self.path {
            if let (Some(seen), Some(record)) = (state.get_mut(i), records.get(i)) {
                *seen = result;
                record.set_root_bit(is_root);
            }
        }
        self.path.clear();
        is_root
    }
}

// ──────────────────────────────────────────────────────────────────────
// Read hooks for node.rs and core.rs
// ──────────────────────────────────────────────────────────────────────

/// Hook for `Node::new(file, id)` on a store file: the Go node that a child
/// id inside store `NodeData` stands for.
#[inline]
#[must_use]
pub fn resolve_store_id(ast: &Ast, file: usize, id: crate::astdata::NodeId) -> Node {
    let index = id.index();
    // The nil slot or an alias slot: the target is in the record
    // (`record_resolve`).
    if let Some(b) = file_block(ast, file) {
        return record_resolve(file, index, &b.records);
    }
    try_with_store(ast, file, |s| s.slot_resolve(file, index)).unwrap_or_default()
}

/// Hook for `Node::kind`, `flags`, `parent` and `loc` on a store node. `None`,
/// with an internal error latched, for a handle past the slots of a store
/// (and, in a debug build, a slot that holds no node).
#[inline]
#[must_use]
pub fn store_header(ast: &Ast, n: Node) -> Option<NodeHeader> {
    let (file, index) = (n.file_index(), slot_index(n));
    let header = match file_block(ast, file) {
        Some(b) => b.records.get(index).map(|record| {
            ast.debug_ensure(
                || record.is_node(),
                "store handle does not name a node slot",
            );
            record.header(b.kind(index), file, &b.file.foreign)
        }),
        None => try_with_store(ast, file, |s| {
            let record = s.records.get(index)?;
            ast.debug_ensure(
                || record.is_node(),
                "store handle does not name a node slot",
            );
            s.slot_header(file, index)
        })
        .flatten(),
    };
    if header.is_none() {
        no_node_read(ast, n);
    }
    header
}

/// The header of `n` when it is a store node (kind, parser flags, parent,
/// loc): one store lookup while the parser runs, one block lookup after the
/// publish. `None` for nil and synthetic nodes. With it a node read needs no
/// separate `has_file_store` call.
// PERF: query Q8. The build table is checked first and inline; it answers in
// one compare after the publish.
#[inline]
#[must_use]
pub fn try_store_header(ast: &Ast, n: Node) -> Option<NodeHeader> {
    if n.is_nil() {
        return None;
    }
    match unpublished_store_header(ast, n) {
        Some(header) => Some(header),
        None => try_store_header_slow(ast, n.file_index(), slot_index(n)),
    }
}

/// `try_store_header` for a node that is not in an unpublished store.
#[inline(never)]
fn try_store_header_slow(ast: &Ast, file: usize, index: usize) -> Option<NodeHeader> {
    let b = file_block(ast, file)?;
    Some(
        b.records
            .get(index)?
            .header(b.kind(index), file, &b.file.foreign),
    )
}

/// The header of `n` when `n` is a node of an unpublished store: the parse fast
/// path of the node reads. `None` for any other node.
#[inline]
#[must_use]
pub fn unpublished_store_header(ast: &Ast, n: Node) -> Option<NodeHeader> {
    if n.is_nil() {
        return None;
    }
    let file = n.file_index();
    let store = unpublished_store(ast, file)?;
    store.try_borrow().ok()?.slot_header(file, slot_index(n))
}

/// Go `node.Kind` of `n` when `n` is a node of an unpublished store: the kind
/// column only (`unpublished_store_header` makes the whole header). `None` for
/// any other node.
// PERF: storefast1. The parser reads the kind of the nodes it has just
// made (`Node::kind_slow`).
#[inline]
#[must_use]
pub fn unpublished_store_kind(ast: &Ast, n: Node) -> Option<SyntaxKind> {
    if n.is_nil() {
        return None;
    }
    let store = unpublished_store(ast, n.file_index())?;
    store.try_borrow().ok()?.kinds.get(slot_index(n)).copied()
}

/// Go `node.Flags` of `n` when `n` is a node of an unpublished store: the flags
/// word of its record only. Such a store has no binder flags. `None` for any
/// other node.
// PERF: storefast1, as `unpublished_store_kind` (`Node::flags_slow`).
#[inline]
#[must_use]
pub fn unpublished_store_flags(ast: &Ast, n: Node) -> Option<NodeFlags> {
    if n.is_nil() {
        return None;
    }
    let store = unpublished_store(ast, n.file_index())?;
    Some(store.try_borrow().ok()?.records.get(slot_index(n))?.flags())
}

/// Go `node.Kind` of a published store node. `None` for any other node: nil,
/// synthetic and unpublished store nodes.
#[inline]
#[must_use]
pub fn frozen_store_kind(ast: &Ast, n: Node) -> Option<SyntaxKind> {
    if n.is_nil() {
        return None;
    }
    file_block(ast, n.file_index()).map(|b| b.kind(slot_index(n)))
}

/// Go `node.facts` (`CompositeBase`) of published store node `n`: its word in
/// the facts column of its file (`BlockFile::subtree_facts`), which the first
/// call for that file makes. `None` for any other node: nil, synthetic or
/// unpublished.
#[inline]
pub(crate) fn published_facts_word(ast: &Ast, n: Node) -> Option<&Cell<u32>> {
    if n.is_nil() {
        return None;
    }
    let b = file_block(ast, n.file_index())?;
    b.file
        .subtree_facts
        .get_or_init(|| b.kinds.iter().map(|_| Cell::new(0)).collect())
        .get(slot_index(n))
}

/// The cached Go `node.facts` of unpublished store node `n`, `None` before the
/// first write. The caches of the `Ast` keep them, not the store: a data read
/// that the store borrows for can compute facts.
pub(crate) fn unpublished_subtree_facts(ast: &Ast, n: Node) -> Option<SubtreeFacts> {
    let facts = ast.caches.subtree_facts.try_borrow().ok()?;
    facts.get(&n.file_index())?.get(slot_index(n)).copied()
}

/// Keeps `facts` for unpublished store node `n`.
pub(crate) fn set_unpublished_subtree_facts(ast: &Ast, n: Node, facts: SubtreeFacts) {
    let Ok(mut caches) = ast.caches.subtree_facts.try_borrow_mut() else {
        return;
    };
    let column = caches.entry(n.file_index()).or_default();
    let index = slot_index(n);
    if column.len() <= index {
        // `resize` reserves with doubling, so a column grows in amortized
        // steps. A store's slots end below `FOREIGN_PARENT`.
        column.resize(index.saturating_add(1), SubtreeFacts::NONE);
    }
    if let Some(slot) = column.get_mut(index) {
        *slot = facts;
    }
}

/// The record of a published store node, by reference, so a read of one
/// field loads one word. `None` as for `frozen_store_kind`.
// PERF: lsshells M3 repair. Not generic over the read, as in R134: a
// generic `frozen_header<R>` was out of line in 21 copies, and `tsc -p`
// ran more instructions in the header reads.
#[inline]
fn frozen_record(ast: &Ast, n: Node) -> Option<&NodeRecord> {
    if n.is_nil() {
        return None;
    }
    file_block(ast, n.file_index())?.records.get(slot_index(n))
}

/// AST node records, step 2: entry `index` of the foreign parents
/// (`ParentCode`) of published store `file`; nil for an entry the store does
/// not have.
#[cold]
#[inline(never)]
fn frozen_foreign_parent(ast: &Ast, file: usize, index: usize) -> Node {
    file_block(ast, file)
        .and_then(|b| b.file.foreign.get(index))
        .copied()
        .unwrap_or_default()
}

/// Parser `node.Flags` of a published store node, with the binder bits after
/// its file is bound.
#[inline]
#[must_use]
pub fn frozen_store_flags(ast: &Ast, n: Node) -> Option<NodeFlags> {
    frozen_record(ast, n).map(NodeRecord::flags)
}

/// AST node records, step 2: Go `node.Symbol()` of a published store node,
/// nil before its file is bound.
#[inline]
#[must_use]
pub fn frozen_store_symbol(ast: &Ast, n: Node) -> Option<SymbolId> {
    let record = frozen_record(ast, n)?;
    // The high half of `up` of a slot with no node is part of its target.
    ast.debug_ensure(
        || record.is_node(),
        "store handle does not name a node slot",
    );
    Some(record.symbol())
}

/// AST node records, step 2: the `bind` word of a published store node
/// (see `NodeRecord`), 0 before its file is bound.
#[inline]
#[must_use]
pub fn frozen_store_bind_word(ast: &Ast, n: Node) -> Option<u32> {
    let record = frozen_record(ast, n)?;
    ast.debug_ensure(
        || record.is_node(),
        "store handle does not name a node slot",
    );
    Some(record.bind_word())
}

/// AST node records, step 3: `frozen_store_bind_word(n)` and the `LoadedFile` of
/// the file of `n`, with one block lookup: the extras of a node
/// (`Node::bind_extra`) are in that `LoadedFile`. `None` as for `frozen_record`.
#[inline]
#[must_use]
pub fn frozen_store_bind_and_file(ast: &Ast, n: Node) -> Option<(u32, &LoadedFile)> {
    if n.is_nil() {
        return None;
    }
    let b = file_block(ast, n.file_index())?;
    let r = b.records.get(slot_index(n))?;
    ast.debug_ensure(|| r.is_node(), "store handle does not name a node slot");
    Some((r.bind_word(), &b.file.loaded_file))
}

/// AST node records, step 2: true when `test` is true for the symbol of
/// some node slot of published store `file`. `None` when `file` is not a
/// published store.
#[must_use]
pub fn frozen_store_any_symbol(
    ast: &Ast,
    file: usize,
    mut test: impl FnMut(SymbolId) -> bool,
) -> Option<bool> {
    file_block(ast, file).map(|b| b.records.iter().any(|r| r.is_node() && test(r.symbol())))
}

/// AST node records, step 2 (`BoundFile::install` of a compact bind, which
/// only the lib bind snapshot made until DEL-005; a live bind writes the
/// records itself, `BindRecords`): writes the binder
/// output of published store file `file` into its records. `nodes` gives, in slot
/// order, each node slot that has binder data or a flow node: its slot
/// index, the index of its data entry, the data (`None` for a node with
/// only a flow node) and the flow node (`binder::BoundNodes`). The symbol
/// and the added flags go into the record. A node with no other fields
/// keeps its flow node in the record (`bind`); the other fields of any
/// other node go into the returned extras with its flow node, and the
/// record keeps their index + 1 with `BIND_EXTRA` (`NodeRecord`, `bind`).
/// Slots that share a data entry and a flow node share one extras entry.
// PORT: only this writes a published record (see `NodeRecord`).
// PERF: the fields of an entry are found once for a run of slots that
// share it, and a node with only a flow node writes one word.
pub fn bind_store_records<'d>(
    ast: &Ast,
    file: usize,
    nodes: impl Iterator<Item = (usize, usize, Option<&'d NodeBindData>, FlowNodeId)>,
) -> Vec<NodeBindExtra> {
    let Some(block) = file_block(ast, file) else {
        ast.fail(format!("file {file} has no published records"));
        return Vec::new();
    };
    let records = &block.records;
    let flow_file = (file as u64) << 32;
    let mut extras: Vec<NodeBindExtra> = Vec::new();
    // The last data entry, and its symbol, added flags and extras (`None`
    // for none).
    let mut last = (usize::MAX, SymbolId::NIL, NodeFlags::NONE, None);
    // The flow node and the `bind` word of the last extras entry of `last`
    // (0 for none yet).
    let mut last_extra = (FlowNodeId::NIL, 0u32);
    for (index, entry, data, flow) in nodes {
        // A slot with no node has no binder fields.
        let record = match records.get(index) {
            Some(record) if index != NIL_SLOT as usize => record,
            _ => {
                ast.fail(format!(
                    "binder data on slot {index} of file {file}, no node slot"
                ));
                continue;
            }
        };
        if !(flow.is_nil() || flow.0 & !0xffff_ffff == flow_file) {
            ast.fail(format!(
                "flow node of slot {index} of file {file} is in another file"
            ));
            continue;
        }
        let flow_word = low_word(flow.0);
        if flow_word & BIND_EXTRA != 0 {
            ast.fail(format!("too many flow nodes in file {file}"));
            continue;
        }
        let Some(data) = data else {
            record.write_bind(SymbolId::NIL, NodeFlags::NONE, flow_word);
            continue;
        };
        if last.0 != entry {
            // Once per data entry, in release builds too: a flag outside
            // `BINDER_ADDED_FLAGS` could set a record bit (`write_bind`).
            // One mask compare per entry, not per record.
            if !super::node::BINDER_ADDED_FLAGS.contains(data.added_flags) {
                ast.fail(format!(
                    "binder added {:#x}, outside BINDER_ADDED_FLAGS",
                    data.added_flags
                        .without(super::node::BINDER_ADDED_FLAGS)
                        .bits()
                ));
                continue;
            }
            let extra = NodeBindExtra::of(data);
            let extra = (extra != NodeBindExtra::NONE).then_some(extra);
            last = (entry, data.symbol, data.added_flags, extra);
            last_extra = (FlowNodeId::NIL, 0);
        }
        let (_, symbol, added, extra) = last;
        let bind = match extra {
            None => flow_word,
            Some(mut extra) => {
                if last_extra.1 == 0 || last_extra.0 != flow {
                    extra.flow_node = flow;
                    extras.push(extra);
                    let Some(index) = u32::try_from(extras.len())
                        .ok()
                        .filter(|index| index & BIND_EXTRA == 0)
                    else {
                        ast.fail(format!("too many binder extras in file {file}"));
                        continue;
                    };
                    last_extra = (flow, BIND_EXTRA | index);
                }
                last_extra.1
            }
        };
        // A symbol goes into `up`, which holds the target of a slot with
        // no node.
        if !(symbol.is_nil() || record.is_node()) {
            ast.fail(format!(
                "binder data on slot {index} of file {file}, not a node"
            ));
            continue;
        }
        record.write_bind(symbol, added, bind);
    }
    extras
}
/// bindonce2: the node records of one published file, as a live bind
/// writes them (`binder::NodeBindRecords`). Go's binder writes
/// `node.Symbol`, `node.Flags` and `FlowNode` into the node while it binds
/// and reads them back from there (binder.go); so does the binder here,
/// with the layout that `bind_store_records` writes: the symbol in the high
/// half of `up`, the added flags in `flags`, and the `bind` word. Index with
/// `NodeId::index()` of a node slot.
// PORT: the bind is the only writer of a published record (see `NodeRecord`).
#[derive(Clone, Copy)]
pub struct BindRecords<'a> {
    records: &'a [NodeRecord],
    /// The `Ast` whose budget latches a broken invariant of a bind.
    ast: &'a Ast,
}

/// The records of published store file `file` for its bind. No slot, with an
/// internal error latched, when `file` has no published records.
#[must_use]
pub fn bind_records(ast: &Ast, file: usize) -> BindRecords<'_> {
    let records = match file_block(ast, file) {
        Some(block) => &*block.records,
        None => {
            ast.fail(format!("file {file} has no published records"));
            &[]
        }
    };
    BindRecords { records, ast }
}

impl<'a> BindRecords<'a> {
    /// The slot count of the file.
    #[must_use]
    pub fn len(self) -> usize {
        self.records.len()
    }

    /// True for a file with no slots (a file with no published records).
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.records.is_empty()
    }

    /// Latches an internal error of the bind (`Ast::fail`).
    #[cold]
    #[inline(never)]
    fn fail(self, message: impl Into<std::borrow::Cow<'static, str>>) {
        self.ast.fail(message);
    }

    /// The record of slot `index`; `None`, with an internal error latched,
    /// past the slots.
    #[inline]
    fn record(self, index: usize) -> Option<&'a NodeRecord> {
        let record = self.records.get(index);
        if record.is_none() {
            self.fail(format!("binder access to slot {index}, past the slots"));
        }
        record
    }

    /// The record of node slot `index`, for a binder write; `None`, with an
    /// internal error latched, for the nil slot, an alias slot or past the
    /// slots.
    #[inline]
    fn node_record(self, index: usize) -> Option<&'a NodeRecord> {
        let record = self.record(index)?;
        if index == NIL_SLOT as usize || !record.is_node() {
            self.fail(format!("binder data on slot {index}, not a node"));
            return None;
        }
        Some(record)
    }

    /// Go `node.Symbol()` of node slot `index` while binding.
    #[inline]
    #[must_use]
    pub fn symbol(self, index: usize) -> SymbolId {
        let Some(record) = self.record(index) else {
            return SymbolId::NIL;
        };
        self.ast.debug_ensure(
            || record.is_node(),
            "binder read of a slot that is not a node",
        );
        record.symbol()
    }

    /// Go `node.DeclarationData().Symbol = symbol` of node slot `index`.
    /// Returns true when the slot had no symbol before.
    #[inline]
    pub fn set_symbol(self, index: usize, symbol: SymbolId) -> bool {
        // A symbol goes into `up`, which holds the target of a slot with
        // no node.
        let Some(record) = self.node_record(index) else {
            return false;
        };
        let up = record.up.get();
        record
            .up
            .set((up & 0xffff_ffff) | (u64::from(symbol.0) << 32));
        up >> 32 == 0
    }

    /// Go `node.Flags` of slot `index` while binding: the parser flags and
    /// the bits the binder added so far.
    #[inline]
    #[must_use]
    pub fn flags(self, index: usize) -> NodeFlags {
        self.record(index)
            .map_or(NodeFlags::NONE, NodeRecord::flags)
    }

    /// Go `node.Flags |= flags` of slot `index`. `flags` must be in
    /// `BINDER_ADDED_FLAGS`, which has no record bit (checked in release
    /// builds too, as `bind_store_records` does): other flags latch an
    /// internal error and are not written.
    #[inline]
    pub fn add_flags(self, index: usize, flags: NodeFlags) {
        if !super::node::BINDER_ADDED_FLAGS.contains(flags) {
            self.fail(format!(
                "binder added {:#x}, outside BINDER_ADDED_FLAGS",
                flags.without(super::node::BINDER_ADDED_FLAGS).bits()
            ));
            return;
        }
        if index == NIL_SLOT as usize {
            self.fail("binder data on the nil slot");
            return;
        }
        if let Some(record) = self.record(index) {
            record.flags.set(record.flags.get() | flags.0);
        }
    }

    /// Go `node.Flags &^= flags` of slot `index`, for flags in
    /// `BINDER_ADDED_FLAGS` (the record bits stay).
    #[inline]
    pub fn clear_flags(self, index: usize, flags: NodeFlags) {
        self.ast.debug_ensure(
            || super::node::BINDER_ADDED_FLAGS.contains(flags),
            "binder cleared flags outside BINDER_ADDED_FLAGS",
        );
        if let Some(record) = self.record(index) {
            record
                .flags
                .set(record.flags.get() & !(flags.0 & !NodeRecord::RECORD_BITS));
        }
    }

    /// The `bind` word of slot `index` (see `NodeRecord`).
    #[inline]
    #[must_use]
    pub fn bind_word(self, index: usize) -> u32 {
        self.record(index).map_or(0, NodeRecord::bind_word)
    }

    /// Writes the `bind` word of slot `index`: a flow node of the file (its
    /// low half) or an extras index with `BIND_EXTRA`. Never the nil slot
    /// (checked in release builds too: it latches an internal error).
    #[inline]
    pub fn set_bind_word(self, index: usize, word: u32) {
        if index == NIL_SLOT as usize {
            self.fail("binder data on the nil slot");
            return;
        }
        if let Some(record) = self.record(index) {
            record.bind.set(word);
        }
    }

    /// Moves the symbol of each slot of `slots` (slots that `set_symbol`
    /// gave a symbol) with `f` (`BoundFile::remap`).
    pub fn map_symbols(self, slots: &[u32], f: impl Fn(SymbolId) -> SymbolId) {
        for &index in slots {
            let Some(record) = self.record(index as usize) else {
                continue;
            };
            let up = record.up.get();
            let symbol = f(SymbolId(high_word(up)));
            record
                .up
                .set((up & 0xffff_ffff) | (u64::from(symbol.0) << 32));
        }
    }

    /// The binder fields of slot `index` that are in its record: the
    /// symbol, Go `node.Flags` and the `bind` word. `None` for the nil slot,
    /// alias slots and past the slots. `binder::BoundNodes::compact` reads a
    /// live bind back with it.
    #[must_use]
    pub fn node_fields(self, index: usize) -> Option<(SymbolId, NodeFlags, u32)> {
        let record = self.records.get(index)?;
        record
            .is_node()
            .then(|| (record.symbol(), record.flags(), record.bind_word()))
    }

    /// Undoes the writes of a bind that is not installed (a failed or
    /// panicked bind, `binder::NodeBindRecords`): every slot but the nil
    /// slot gets its parse state back, with no symbol, a `bind` word of 0
    /// and only the flags of `parser_flags` (the binder only adds bits to
    /// them). Runs during unwinding, so it does no lookup that can panic.
    pub fn reset(self, parser_flags: &[NodeFlags]) {
        for (index, record) in self.records.iter().enumerate().skip(1) {
            if record.is_node() {
                record.up.set(record.up.get() & 0xffff_ffff);
            }
            record.bind.set(0);
            let parser = parser_flags.get(index).map_or(0, |flags| flags.0);
            let word = record.flags.get();
            let added = word & super::node::BINDER_ADDED_FLAGS.0 & !parser;
            record.flags.set(word & !added);
        }
    }
}

/// Go `node.Loc` of a published store node (see `frozen_record`).
#[inline]
#[must_use]
pub fn frozen_store_loc(ast: &Ast, n: Node) -> Option<TextRange> {
    frozen_record(ast, n).map(NodeRecord::loc)
}

/// Go `node.Parent` of a published store node (see `frozen_record`) when
/// it is nil or a node of the same store. `None` for a parent in another
/// store (`ParentCode`): the caller reads the header (`try_store_header`).
// PERF: AST node records, step 2. No call here, so `Node::parent` stays
// inline: with the foreign table read in this path, it went out of line
// and `tsc -p` on effect ran about 1.4% more instructions in it.
#[inline]
#[must_use]
pub fn frozen_store_parent(ast: &Ast, n: Node) -> Option<Node> {
    let r = frozen_record(ast, n)?;
    ast.debug_ensure(|| r.is_node(), "store handle does not name a node slot");
    let code = r.parent_code();
    if code & FOREIGN_PARENT != 0 {
        return None;
    }
    Some(local_parent_of_code(code, n.file_index()))
}

/// The node data of a published store node: the inlined fast path of
/// `published_ast_node`. `None` as for `frozen_store_kind`, and for a nil or
/// alias slot, whose read goes on to the slow path, which latches.
#[inline]
#[must_use]
pub fn frozen_store_ast_node(ast: &Ast, n: Node) -> Option<NodeData<'_>> {
    if n.is_nil() {
        return None;
    }
    file_block(ast, n.file_index())?.node_data(slot_index(n))
}

/// `frozen_store_ast_node` with the list table of the data
/// (`BlockFile::lists`), from one block lookup: the `list_of!` read.
#[inline]
#[must_use]
pub fn frozen_store_ast_node_lists(ast: &Ast, n: Node) -> Option<(NodeData<'_>, &[OwnedList])> {
    if n.is_nil() {
        return None;
    }
    let block = file_block(ast, n.file_index())?;
    Some((block.node_data(slot_index(n))?, &block.file.lists))
}

/// A published store node with its block, read once. Its reads are plain loads
/// from the block's columns, so a caller that reads several fields of one node
/// does one block lookup, not one per field.
// PERF: noderef1 (getsym1 report, W1). Go reads `n.Kind` and `n.data` from
// one struct.
#[derive(Clone, Copy)]
pub struct FrozenNode<'a> {
    block: &'a FileBlock,
    file: usize,
    index: usize,
    /// Latches a broken invariant of a read of the node.
    ast: &'a Ast,
}

impl<'a> FrozenNode<'a> {
    /// Go `node.Kind` (`frozen_store_kind`).
    #[inline]
    #[must_use]
    pub fn kind(self) -> SyntaxKind {
        self.block.kind(self.index)
    }

    /// The node data (`frozen_store_ast_node`): `None` for a nil or alias
    /// slot, whose read goes on to the slow path, which latches.
    #[inline]
    #[must_use]
    pub fn data(self) -> Option<NodeData<'a>> {
        self.block.node_data(self.index)
    }

    /// The list table of the data of this node (`BlockFile::lists`).
    #[inline]
    #[must_use]
    pub fn lists(self) -> &'a [OwnedList] {
        &self.block.file.lists
    }

    /// How `Node::new(file, id)` maps the child ids in the data of this
    /// node (`frozen_store_ids`).
    // PERF: noderef1 W2. A child id becomes its handle with no call and no
    // second block lookup.
    #[inline]
    #[must_use]
    pub fn ids(self) -> FrozenIds<'a> {
        block_ids(self.ast, self.block, self.file)
    }

    /// `frozen_store_children` of this node: its children in Go
    /// `ForEachChild` order from the link column of its block, or `None`
    /// when its chain is not known or the block has no link column.
    // PERF: perfP1 item 1. No second block lookup.
    #[inline]
    #[must_use]
    pub fn children(self) -> Option<StoreChildren<'a>> {
        let links = &self.block.file.links;
        let first = links.get(self.index)?.first_child;
        (first != LINK_NONE).then_some(StoreChildren {
            file: self.file,
            links,
            next: first,
            ast: self.ast,
        })
    }
}

/// The `FrozenNode` of `n`. `None` as for `frozen_store_kind`: nil,
/// synthetic and unpublished store nodes.
#[inline]
#[must_use]
pub fn frozen_store_node(ast: &Ast, n: Node) -> Option<FrozenNode<'_>> {
    if n.is_nil() {
        return None;
    }
    let file = n.file_index();
    Some(FrozenNode {
        block: file_block(ast, file)?,
        file,
        index: slot_index(n),
        ast,
    })
}

/// A node with the block of its file, read once (`file_block`): Go `*ast.Node`
/// as a predicate reads it. Its reads of the kind, parent, flags, loc and the
/// column children are plain loads from the block's columns, and `parent` of a
/// node whose parent is in the same store keeps the block. Any other node (nil,
/// synthetic, unpublished; a parent in another store makes its own lookup)
/// reads through the `Node` methods, which give the same values.
// PERF: noderef1 G1 (getsym1 report). `node.parent().kind()` three times in
// one predicate was six lookups. Go reads struct fields.
#[derive(Clone, Copy)]
pub struct NodeRef<'a> {
    node: Node,
    /// The block of `node`'s file, `None` for a node that is not a
    /// published store node.
    block: Option<&'a FileBlock>,
}

impl std::fmt::Debug for NodeRef<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "NodeRef({:?})", self.node)
    }
}

impl<'a> NodeRef<'a> {
    /// The nil node.
    pub const NIL: NodeRef<'static> = NodeRef {
        node: Node::NIL,
        block: None,
    };

    /// The view of `n`: one block lookup for a published store node.
    #[inline]
    #[must_use]
    pub fn new(ast: &'a Ast, n: Node) -> Self {
        if n.is_nil() {
            return NodeRef {
                node: Node::NIL,
                block: None,
            };
        }
        NodeRef {
            node: n,
            block: file_block(ast, n.file_index()),
        }
    }

    #[inline]
    #[must_use]
    pub fn node(self) -> Node {
        self.node
    }

    #[inline]
    #[must_use]
    pub fn is_nil(self) -> bool {
        self.node.is_nil()
    }

    #[inline]
    #[must_use]
    pub fn is_some(self) -> bool {
        self.node.is_some()
    }

    /// Go `node.Kind` (`Node::kind`).
    #[inline]
    #[must_use]
    pub fn kind(self, ast: &Ast) -> SyntaxKind {
        match self.block {
            Some(b) => b.kind(slot_index(self.node)),
            None => node_ref_kind(ast, self.node),
        }
    }

    /// Go `node.Kind` of a node that may be nil: `SyntaxKind::Unknown` for
    /// nil (`node_parent_and_kind`).
    #[inline]
    #[must_use]
    pub fn kind_or_unknown(self, ast: &Ast) -> SyntaxKind {
        match self.block {
            Some(b) => b.kind(slot_index(self.node)),
            None if self.node.is_nil() => SyntaxKind::Unknown,
            None => node_ref_kind(ast, self.node),
        }
    }

    /// Go `node.Parent` (`Node::parent`). A parent in the same store keeps
    /// the block; a parent in another store makes its own lookup.
    // PERF: parentname1. The body is only the same-store step (and the nil
    // parent at the root), as Go loads `node.Parent`. A node with no block
    // and a parent in another store take the cold `parent_far`, so the body
    // is small enough to inline at the hot sites. In the PGO build the old
    // body, with two `NodeRef::new` lookups, was out of line, with about 20
    // instructions of call overhead per step (checkline1).
    #[inline]
    #[must_use]
    pub fn parent(self, ast: &'a Ast) -> NodeRef<'a> {
        ast.count_read();
        if let Some(b) = self.block
            && let Some(r) = b.records.get(slot_index(self.node))
        {
            ast.debug_ensure(|| r.is_node(), "store handle does not name a node slot");
            let code = r.parent_code();
            if code & FOREIGN_PARENT == 0 {
                return NodeRef {
                    node: local_parent_of_code(code, self.node.file_index()),
                    block: if code == 0 { None } else { Some(b) },
                };
            }
        }
        self.parent_far(ast)
    }

    /// `parent` of a node with no block (nil, synthetic, unpublished) or
    /// whose parent is in another store (`FOREIGN_PARENT`).
    #[cold]
    #[inline(never)]
    fn parent_far(self, ast: &'a Ast) -> NodeRef<'a> {
        let Some(record) = self.record() else {
            return NodeRef::new(ast, self.node.parent(ast));
        };
        let code = record.parent_code();
        NodeRef::new(
            ast,
            frozen_foreign_parent(
                ast,
                self.node.file_index(),
                (code & !FOREIGN_PARENT) as usize,
            ),
        )
    }

    /// The record of the node, when it has a block and is in its slots.
    #[inline]
    fn record(self) -> Option<&'a NodeRecord> {
        self.block?.records.get(slot_index(self.node))
    }

    /// Go `node.Flags` (`Node::flags`).
    #[inline]
    #[must_use]
    pub fn flags(self, ast: &Ast) -> NodeFlags {
        match self.record() {
            Some(record) => record.flags(),
            None => node_ref_flags(ast, self.node),
        }
    }

    /// Go `node.Flags & mask` for a `mask` without a binder-added bit
    /// (`Node::parser_flags`).
    #[inline]
    #[must_use]
    pub fn parser_flags(self, ast: &Ast, mask: NodeFlags) -> NodeFlags {
        ast.debug_ensure(
            || !mask.intersects(super::node::BINDER_ADDED_FLAGS),
            "parser_flags mask has binder bits",
        );
        // checkid1, neutral: a node that is not a published store node
        // reads through `Node::parser_flags`. That is the same read as the
        // old path (`Node::flags`: the frozen record, then `flags_slow`),
        // and neither needs binder data, so the value and the cost do not
        // change. It keeps this fallback in the shape of `modifier_flags`.
        match self.block {
            Some(_) => self.flags(ast) & mask,
            None => node_ref_parser_flags(ast, self.node, mask),
        }
    }

    /// Go `node.ModifierFlags()` (`Node::modifier_flags`): from the
    /// modifier word of the block's kids (`frozen_store_modifier_flags`).
    // PERF: checkid1. For `get_combined_modifier_flags`.
    #[inline]
    #[must_use]
    pub fn modifier_flags(self, ast: &Ast) -> ModifierFlags {
        let index = slot_index(self.node);
        match self.block.and_then(|b| Some((b, b.kids.get(index)?))) {
            Some((b, kids)) => {
                let flags = ModifierFlags(kids.modifier_bits(b.kind(index)));
                ast.debug_ensure(
                    || flags == self.node.modifier_flags(ast),
                    "NodeRef modifier flags",
                );
                flags
            }
            None => node_ref_modifier_flags(ast, self.node),
        }
    }

    /// Go `node.Loc` (`Node::loc`).
    #[inline]
    #[must_use]
    pub fn loc(self, ast: &Ast) -> TextRange {
        match self.record() {
            Some(record) => record.loc(),
            None => node_ref_loc(ast, self.node),
        }
    }

    /// Go `GetSourceFileOfNode(node)` when the node's parent walk ends at
    /// its store root (`frozen_source_file_of_node`), else `None`.
    #[inline]
    #[must_use]
    pub fn source_file_root(self) -> Option<Node> {
        let b = self.block?;
        self.record()?
            .has_bit(NodeRecord::SOURCE_FILE_ROOT)
            .then(|| b.file.root)
    }

    /// The node data (`published_ast_node`), or `None` for a node with no
    /// block (nil, synthetic, unpublished) or no data of its own. The caller
    /// then reads the data through the `Node` (`with_data!`).
    #[inline]
    #[must_use]
    pub fn data(self) -> Option<NodeData<'a>> {
        self.block?.node_data(slot_index(self.node))
    }

    /// The column child `which` (`frozen_store_child`), else `None`.
    // PERF: inlinefix1, as `frozen_store_child`.
    #[inline(always)]
    fn column_child(self, ast: &Ast, which: StoreChild) -> Option<Node> {
        column_store_child(ast, self.block?, self.node, which)
    }

    /// Go `node.Name()` (`Node::name`).
    #[inline]
    #[must_use]
    pub fn name(self, ast: &Ast) -> Node {
        match self.column_child(ast, StoreChild::Name) {
            Some(name) => {
                ast.debug_ensure(|| name == self.node.name(ast), "NodeRef name column");
                name
            }
            None => node_ref_name(ast, self.node),
        }
    }

    /// Go `node.Expression()` (`Node::expression`).
    #[inline]
    #[must_use]
    pub fn expression(self, ast: &Ast) -> Node {
        match self.column_child(ast, StoreChild::Expression) {
            Some(expression) => {
                ast.debug_ensure(
                    || expression == self.node.expression(ast),
                    "NodeRef expression",
                );
                expression
            }
            None => node_ref_expression(ast, self.node),
        }
    }

    /// Go `node.Initializer()` (`Node::initializer`).
    #[inline]
    #[must_use]
    pub fn initializer(self, ast: &Ast) -> Node {
        match self.column_child(ast, StoreChild::Initializer) {
            Some(initializer) => {
                ast.debug_ensure(
                    || initializer == self.node.initializer(ast),
                    "NodeRef initializer",
                );
                initializer
            }
            None => node_ref_initializer(ast, self.node),
        }
    }

    /// Go `node.Type()` (`Node::type_`).
    #[inline]
    #[must_use]
    pub fn type_(self, ast: &Ast) -> Node {
        match self.column_child(ast, StoreChild::Type) {
            Some(type_) => {
                ast.debug_ensure(|| type_ == self.node.type_(ast), "NodeRef type");
                type_
            }
            None => node_ref_type(ast, self.node),
        }
    }

    /// Go `node.AsTypeReference().TypeName` (`Node::type_name`).
    #[inline]
    #[must_use]
    pub fn type_name(self, ast: &Ast) -> Node {
        match self.column_child(ast, StoreChild::TypeName) {
            Some(type_name) => {
                ast.debug_ensure(
                    || type_name == self.node.type_name(ast),
                    "NodeRef type name",
                );
                type_name
            }
            None => node_ref_type_name(ast, self.node),
        }
    }
}

// The `NodeRef` reads of a node that is not a published store node. Out of
// line, so the view's hot reads stay small.
#[cold]
#[inline(never)]
fn node_ref_kind(ast: &Ast, n: Node) -> SyntaxKind {
    n.kind(ast)
}

#[cold]
#[inline(never)]
fn node_ref_flags(ast: &Ast, n: Node) -> NodeFlags {
    n.flags(ast)
}

#[cold]
#[inline(never)]
fn node_ref_loc(ast: &Ast, n: Node) -> TextRange {
    n.loc(ast)
}

#[cold]
#[inline(never)]
fn node_ref_parser_flags(ast: &Ast, n: Node, mask: NodeFlags) -> NodeFlags {
    n.parser_flags(ast, mask)
}

#[cold]
#[inline(never)]
fn node_ref_modifier_flags(ast: &Ast, n: Node) -> ModifierFlags {
    n.modifier_flags(ast)
}

#[inline(never)]
fn node_ref_name(ast: &Ast, n: Node) -> Node {
    n.name(ast)
}

#[inline(never)]
fn node_ref_expression(ast: &Ast, n: Node) -> Node {
    n.expression(ast)
}

#[inline(never)]
fn node_ref_initializer(ast: &Ast, n: Node) -> Node {
    n.initializer(ast)
}

#[inline(never)]
fn node_ref_type_name(ast: &Ast, n: Node) -> Node {
    n.type_name(ast)
}

#[inline(never)]
fn node_ref_type(ast: &Ast, n: Node) -> Node {
    n.type_(ast)
}

/// The data of a name slot that holds no data of its own
/// (`alloc_store_shared_name_node`). `None` for any other slot with no data:
/// the nil slot and alias slots, whose reader latches.
#[inline(never)]
fn shared_name_node(kind: SyntaxKind) -> Option<NodeData<'static>> {
    static IDENTIFIER: crate::astdata::IdentifierData = crate::astdata::IdentifierData {
        text: String::new(),
    };
    static PRIVATE_IDENTIFIER: crate::astdata::PrivateIdentifierData =
        crate::astdata::PrivateIdentifierData {
            text: String::new(),
        };
    match kind {
        SyntaxKind::Identifier => Some(NodeData::Identifier(&IDENTIFIER)),
        SyntaxKind::PrivateIdentifier => Some(NodeData::PrivateIdentifier(&PRIVATE_IDENTIFIER)),
        _ => None,
    }
}

/// `resolve_store_id(file, id)` when `file` has a store, in one lookup (see
/// `try_store_header`). `None` when it has none.
#[inline]
#[must_use]
pub fn try_resolve_store_id(ast: &Ast, file: usize, id: crate::astdata::NodeId) -> Option<Node> {
    let index = id.index();
    // PERF: query Q8.
    if let Some(store) = unpublished_store(ast, file) {
        return Some(match store.try_borrow() {
            Ok(store) => store.slot_resolve(file, index),
            Err(_) => {
                ast.fail("a node store read while it is written");
                Node::NIL
            }
        });
    }
    try_resolve_store_id_slow(ast, file, index)
}

/// `try_resolve_store_id` for a file with no unpublished store.
#[inline(never)]
fn try_resolve_store_id_slow(ast: &Ast, file: usize, index: usize) -> Option<Node> {
    file_block(ast, file).map(|b| block_resolve_slot(ast, b, file, index))
}

/// The text in the data of an Identifier or PrivateIdentifier node. Empty
/// for a store node made by `alloc_store_name_node` or
/// `alloc_store_shared_name_node` (see `store_identifier_name`) and for
/// other kinds.
fn identifier_text(data: NodeData<'_>) -> &str {
    match data {
        NodeData::Identifier(d) => &d.text,
        NodeData::PrivateIdentifier(d) => &d.text,
        _ => "",
    }
}

/// U1 (d): Go `node.Text()` of an Identifier or PrivateIdentifier store
/// node, from the name word of its slot (`NodeKids`). `None` for nil and
/// synthetic nodes. `Name::default()` (the empty text) for other slots.
#[inline]
#[must_use]
pub fn store_identifier_name(ast: &Ast, n: Node) -> Option<Name> {
    if n.is_nil() {
        return None;
    }
    let (file, index) = (n.file_index(), slot_index(n));
    if let Some(b) = file_block(ast, file) {
        return Some(block_text_name_of(b, index));
    }
    store_identifier_name_slow(ast, file, index)
}

/// U1 (a) (d): the name of slot `index` of the published store whose block
/// is `b`.
#[inline]
fn block_text_name_of(b: &FileBlock, index: usize) -> Name {
    b.kids
        .get(index)
        .map_or_else(Name::default, |kids| kids.text_name(b.kind(index)))
}

/// `store_identifier_name` for a node that is not published.
// PORT: the name word is the only copy of the text, so every store must
// answer, not only the published ones.
#[inline(never)]
fn store_identifier_name_slow(ast: &Ast, file: usize, index: usize) -> Option<Name> {
    let store = unpublished_store(ast, file)?;
    Some(store.try_borrow().ok()?.slot_text_name_of(index))
}

/// The node for slot `index` of store `file`, whose records are `records`:
/// the slot itself when it holds a node, else the target in its record
/// (`NodeRecord::NO_NODE`). Nil past the records.
#[inline]
fn record_resolve(file: usize, index: usize, records: &[NodeRecord]) -> Node {
    match records.get(index) {
        None => Node::NIL,
        Some(record) if record.is_node() => {
            u32::try_from(index).map_or(Node::NIL, |slot| handle(file, slot))
        }
        Some(record) => record.target_node(),
    }
}

/// Hook for `Node::new(file, id)` on a published store: `try_resolve_store_id(file, id)`
/// without a per-slot table load for an alias-free store. `None` for any
/// other file (unpublished or synthetic).
#[inline]
#[must_use]
pub fn frozen_resolve_store_id(ast: &Ast, file: usize, id: crate::astdata::NodeId) -> Option<Node> {
    file_block(ast, file).map(|b| block_resolve_slot(ast, b, file, id.index()))
}

/// The `StoreFacts` of published store `file`. `None` for any other file.
#[inline]
#[must_use]
pub fn frozen_store_facts(ast: &Ast, file: usize) -> Option<StoreFacts> {
    file_block(ast, file).map(|b| b.file.facts)
}

/// The `StoreFacts` of the store of `n` when it is a published store node.
/// `None` for any other node: nil, synthetic and unpublished store
/// nodes.
#[inline]
#[must_use]
pub fn frozen_node_store_facts(ast: &Ast, n: Node) -> Option<StoreFacts> {
    if n.is_nil() {
        return None;
    }
    frozen_store_facts(ast, n.file_index())
}

/// Go `SourceFile.ECMALineMap()` of published store file `file`, made once.
/// `None` for an unpublished store or a file without a store.
#[must_use]
pub fn frozen_file_ecma_line_starts(ast: &Ast, file: usize) -> Option<&Rc<[i32]>> {
    let block = file_block(ast, file)?;
    Some(
        block
            .file
            .ecma_line_starts
            .get_or_init(|| crate::scanner_util::compute_ecma_line_starts(&block.file.text).into()),
    )
}

/// Go `GetSourceFileOfNode(n)` in O(1), when `n` is a published store node
/// whose parent walk ends at its store root. `None` means "walk".
#[inline]
#[must_use]
pub fn frozen_source_file_of_node(ast: &Ast, n: Node) -> Option<Node> {
    if n.is_nil() {
        return None;
    }
    let b = file_block(ast, n.file_index())?;
    b.records
        .get(slot_index(n))?
        .has_bit(NodeRecord::SOURCE_FILE_ROOT)
        .then(|| b.file.root)
}

/// U1 (a): Go `node.Text()` of a published Identifier or PrivateIdentifier
/// store node, interned when its slot was made (the
/// name word of its `NodeKids`). `None` for other kinds and for any other node:
/// nil, synthetic and unpublished store nodes.
#[inline]
#[must_use]
pub fn frozen_store_text_name(ast: &Ast, n: Node) -> Option<Name> {
    if n.is_nil() {
        return None;
    }
    let index = slot_index(n);
    let b = file_block(ast, n.file_index())?;
    let kids = b.kids.get(index)?;
    is_name_kind(b.kind(index)).then(|| Name::from_id(kids.word()))
}

/// U1 (a): Go `scanner.GetIdentifierToken(node.Text()) != KindIdentifier` of
/// a published Identifier or PrivateIdentifier store node, from its record.
/// `None` as for `frozen_store_text_name`.
#[inline]
#[must_use]
pub fn frozen_store_text_is_keyword(ast: &Ast, n: Node) -> Option<bool> {
    if n.is_nil() {
        return None;
    }
    let index = slot_index(n);
    let b = file_block(ast, n.file_index())?;
    let record = b.records.get(index)?;
    is_name_kind(b.kind(index)).then(|| record.has_bit(NodeRecord::TEXT_IS_KEYWORD))
}

/// U1 (b): Go `node.ModifierFlags()` (the flags of the node's own modifier
/// list) of a published store node, from the modifier
/// word of its `NodeKids`. `None` for any other node: nil, synthetic and
/// unpublished store nodes.
#[inline]
#[must_use]
pub fn frozen_store_modifier_flags(ast: &Ast, n: Node) -> Option<ModifierFlags> {
    if n.is_nil() {
        return None;
    }
    let index = slot_index(n);
    let b = file_block(ast, n.file_index())?;
    Some(ModifierFlags(
        b.kids.get(index)?.modifier_bits(b.kind(index)),
    ))
}

/// U4 (CH6, bind A): Go `n.Name()`, `n.Expression()`, `n.PostfixToken()` or
/// `n.QuestionToken()` (`which`) of a published store node, from the
/// child fields of its `NodeKids` (`SlotChildren`),
/// resolved like `Node::new`. C2: also Go `n.Type()`, `n.Initializer()` and
/// `n.AsTypeReference().TypeName`. `None` when the entry is unknown and for
/// any other node (nil, synthetic, unpublished): the caller reads
/// the node data.
// PERF: inlinefix1. Always inline, here and in `column_store_child`: every
// caller passes a constant `which`, and the match of `column_store_child`
// folds to one arm. With `#[inline]` alone, LLVM kept an out-of-line copy
// (with the whole match) in some 16-codegen-unit release builds after
// unrelated changes moved code between units, and every `Node::expression`,
// `type_` and `initializer` read paid for it (+0.3 to +0.9% instructions
// in extchain1, linkgrow1 and pathsdiag1).
#[inline(always)]
#[must_use]
pub fn frozen_store_child(ast: &Ast, n: Node, which: StoreChild) -> Option<Node> {
    if n.is_nil() {
        return None;
    }
    column_store_child(ast, file_block(ast, n.file_index())?, n, which)
}

/// `frozen_store_child` in `b`, the block of `n`.
#[inline(always)]
fn column_store_child(ast: &Ast, b: &FileBlock, n: Node, which: StoreChild) -> Option<Node> {
    let file = n.file_index();
    let kids = b.kids.get(slot_index(n))?;
    let id = match which {
        StoreChild::Name => {
            let id = kids.name_id();
            if id == SlotChildren::UNKNOWN_ID {
                return None;
            }
            id
        }
        StoreChild::Expression | StoreChild::PostfixToken | StoreChild::QuestionToken => {
            let (tag, id) = SlotChildren::other_parts_of(kids.other());
            match (which, tag) {
                (_, SlotChildren::TAG_UNKNOWN) => return None,
                (StoreChild::Expression, SlotChildren::TAG_EXPRESSION)
                | (StoreChild::PostfixToken, SlotChildren::TAG_POSTFIX)
                | (StoreChild::QuestionToken, SlotChildren::TAG_QUESTION) => id,
                // Go `QuestionToken()` of a kind with a postfix token: that
                // token when it is a `?` token (`question_of_postfix`).
                (StoreChild::QuestionToken, SlotChildren::TAG_POSTFIX) => {
                    let postfix = column_child(ast, b, file, id);
                    let is_question =
                        postfix.is_some() && postfix.kind(ast) == SyntaxKind::QuestionToken;
                    return Some(if is_question { postfix } else { Node::NIL });
                }
                // The kind of `n` has no such field.
                _ => NIL_SLOT,
            }
        }
        StoreChild::Type | StoreChild::Initializer | StoreChild::TypeName => {
            let (tag, id) = SlotChildren::typed_parts_of(kids.typed());
            match (which, tag) {
                (_, SlotChildren::TYPED_UNKNOWN) => return None,
                (
                    StoreChild::Type,
                    SlotChildren::TYPED_TYPE | SlotChildren::TYPED_TYPE_WITH_INITIALIZER,
                )
                | (StoreChild::Initializer, SlotChildren::TYPED_INITIALIZER)
                | (StoreChild::TypeName, SlotChildren::TYPED_TYPE_NAME) => id,
                // An initializer that the column does not hold.
                (StoreChild::Initializer, SlotChildren::TYPED_TYPE_WITH_INITIALIZER) => {
                    return None;
                }
                // Go `AsTypeReference()` panics on other kinds; the data read
                // keeps the panic.
                (StoreChild::TypeName, _) => return None,
                // The field is nil, or the kind of `n` has no such field.
                _ => NIL_SLOT,
            }
        }
    };
    Some(column_child(ast, b, file, id))
}

/// C2: true when `n` is a published store node whose Go `TypeArgumentList()`
/// is nil with no list in its node data (`SlotChildren` `NO_TYPE_ARGUMENTS`),
/// so `Node::type_argument_list` is `NodeList::NIL`. False when not known and
/// for any other node (nil, synthetic, unpublished).
#[inline]
#[must_use]
pub fn frozen_store_lacks_type_arguments(ast: &Ast, n: Node) -> bool {
    if n.is_nil() {
        return false;
    }
    file_block(ast, n.file_index()).is_some_and(|b| {
        b.kids
            .get(slot_index(n))
            .is_some_and(|kids| SlotChildren::has_no_type_arguments_in(kids.typed()))
    })
}

/// R2-5: the children of a published store node in Go
/// `ForEachChild` order, from the link column of its store (`SlotLinks`),
/// without its node data. `None` when the chain of `n` is not known and for
/// any other node (nil, synthetic, unpublished): the caller uses
/// `for_each_child`.
#[inline]
#[must_use]
pub fn frozen_store_children(ast: &Ast, n: Node) -> Option<StoreChildren<'_>> {
    frozen_store_node(ast, n)?.children()
}

/// R2-5: the iterator of `frozen_store_children`. A chain holds only node slots
/// of its store, so each child is the handle of its slot.
#[derive(Clone, Copy, Debug)]
pub struct StoreChildren<'a> {
    file: usize,
    links: &'a [SlotLinks],
    /// The next child, `LINK_END` at the end.
    next: u32,
    /// Latches a link past the column, which ends the chain.
    ast: &'a Ast,
}

impl Iterator for StoreChildren<'_> {
    type Item = Node;

    #[inline]
    fn next(&mut self) -> Option<Node> {
        if self.next == LINK_END {
            return None;
        }
        let index = self.next;
        let Some(link) = self.links.get(index as usize) else {
            self.ast.fail("an R2-5 child link past the link column");
            self.next = LINK_END;
            return None;
        };
        self.next = link.next_sibling;
        Some(handle(self.file, index))
    }
}

/// The node of child id `id` of published store `file`, whose block is
/// `b`, in a `children` entry.
#[inline]
fn column_child(ast: &Ast, b: &FileBlock, file: usize, id: u32) -> Node {
    // Slot 0 stands for Go nil, as for an optional field that is nil and a
    // kind without the field: it resolves to nil (the record of slot 0
    // never changes).
    if id == NIL_SLOT {
        return Node::NIL;
    }
    block_resolve_slot(ast, b, file, id as usize)
}

/// U4 (CH7): what `frozen_find_ancestor` found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AncestorWalk {
    /// The first node for which the callback was true, or nil when the walk
    /// passed the root.
    Found(Node),
    /// The walk reached this parent, which is not in the store. Walk on
    /// from it.
    Next(Node),
}

/// U4 (CH7): the part of Go `FindAncestor(n, callback)` that is inside the
/// published store of `n`. `callback(node, kind)` gets `n` and then each
/// parent, with its Go `node.Kind`. The kind and header tables of the store
/// are found once, not once per `kind()` and `parent()` read. `None` when
/// `n` is not a published store node (nil included).
#[inline]
pub fn frozen_find_ancestor(
    ast: &Ast,
    n: Node,
    callback: impl FnMut(Node, SyntaxKind) -> bool,
) -> Option<AncestorWalk> {
    if n.is_nil() {
        return None;
    }
    let file = n.file_index();
    let b = file_block(ast, file)?;
    let index = slot_index(n);
    // The columns have one entry per slot (`FileStore::has_build_columns`).
    let kinds = &b.kinds;
    Some(store_find_ancestor(
        ast,
        file,
        &b.records,
        |slot| kinds.get(slot).copied().unwrap_or(SyntaxKind::Unknown),
        index,
        callback,
    ))
}

/// `frozen_find_ancestor` in store `file`, whose records are `records` and
/// the kind of slot `i` is `kind(i)`, from slot `index`.
#[inline]
fn store_find_ancestor(
    ast: &Ast,
    file: usize,
    records: &[NodeRecord],
    kind: impl Fn(usize) -> SyntaxKind,
    mut index: usize,
    mut callback: impl FnMut(Node, SyntaxKind) -> bool,
) -> AncestorWalk {
    loop {
        let (Some(record), Ok(slot)) = (records.get(index), u32::try_from(index)) else {
            ast.fail("an ancestor walk past the slots");
            return AncestorWalk::Found(Node::NIL);
        };
        ast.count_read();
        let node = handle(file, slot);
        if callback(node, kind(index)) {
            return AncestorWalk::Found(node);
        }
        // The parent code (`ParentCode`): a node of this store, nil or a
        // node of another store.
        let code = record.parent_code();
        if code == 0 {
            return AncestorWalk::Found(Node::NIL);
        }
        if code & FOREIGN_PARENT != 0 {
            return AncestorWalk::Next(frozen_foreign_parent(
                ast,
                file,
                (code & !FOREIGN_PARENT) as usize,
            ));
        }
        // `code` is not 0 here.
        index = code.saturating_sub(1) as usize;
    }
}

/// U4 (CH7): Go `n.Parent` and `n.Parent.Kind` of a published store node
/// whose parent is a node of the same store, with one store lookup. `None` for
/// any other node or parent (nil, another store): the caller reads them one
/// by one.
#[inline]
#[must_use]
pub fn frozen_store_parent_kind(ast: &Ast, n: Node) -> Option<(Node, SyntaxKind)> {
    if n.is_nil() {
        return None;
    }
    let file = n.file_index();
    let b = file_block(ast, file)?;
    let index = b.records.get(slot_index(n))?.local_parent()?;
    Some((handle(file, u32::try_from(index).ok()?), b.kind(index)))
}

/// U4 (CH7): true when `n` is a published store node and no node of its store
/// has `POSSIBLY_CONTAINS_DEPRECATED_TAG` (`StoreFacts::has_deprecated_tag`)
/// while every parent in the store is local (`parents_local`). Then no
/// ancestor of `n` has the bit, so Go `GetCombinedNodeFlags(n)` lacks it
/// and `IsDeprecatedDeclaration(n)` is false. False for any other node.
#[inline]
#[must_use]
pub fn frozen_store_lacks_deprecated_tag(ast: &Ast, n: Node) -> bool {
    if n.is_nil() {
        return false;
    }
    file_block(ast, n.file_index()).is_some_and(|b| {
        let facts = b.file.facts;
        facts.parents_local && !facts.has_deprecated_tag
    })
}

/// U1 (c): how `Node::new(file, id)` maps the child ids of one published
/// store, read once for a loop over many ids (`NodeSliceIter`).
#[derive(Clone, Copy, Debug)]
pub enum FrozenIds<'a> {
    /// A store with alias slots: its records (`record_resolve`), and `base`
    /// as for `Direct`. `ast` latches an id past the records.
    Records {
        base: u64,
        records: &'a [NodeRecord],
        ast: &'a Ast,
    },
    /// An alias-free store: id 0 is nil (what slot 0 resolves to), and
    /// any other id is the handle `base | (id + 1)`, `base` = `file << 32`.
    Direct { base: u64 },
}

impl FrozenIds<'_> {
    /// `Node::new(file, id)` for the store this value was read for.
    #[inline]
    #[must_use]
    pub fn node(self, id: crate::astdata::NodeId) -> Node {
        // An id is a `u32`, so its index + 1 fits the low half.
        let handle = |base: u64| Node(base | (id.index() as u64).wrapping_add(1));
        match self {
            FrozenIds::Records { base, records, ast } => match records.get(id.index()) {
                Some(record) if record.is_node() => handle(base),
                Some(record) => record.target_node(),
                None => {
                    ast.fail("a child id past the records of its store");
                    Node::NIL
                }
            },
            FrozenIds::Direct { base } => {
                if id.index() == NIL_SLOT as usize {
                    Node::NIL
                } else {
                    handle(base)
                }
            }
        }
    }
}

/// U1 (c): the `FrozenIds` of published store `file`. `None` for any other
/// file (unpublished or synthetic): the caller resolves each id.
#[inline]
#[must_use]
pub fn frozen_store_ids(ast: &Ast, file: usize) -> Option<FrozenIds<'_>> {
    file_block(ast, file).map(|b| block_ids(ast, b, file))
}

/// The `FrozenIds` of published store `file`, whose block is `b`.
#[inline]
fn block_ids<'a>(ast: &'a Ast, b: &'a FileBlock, file: usize) -> FrozenIds<'a> {
    let base = (file as u64) << 32;
    if b.file.facts.alias_free {
        FrozenIds::Direct { base }
    } else {
        FrozenIds::Records {
            base,
            records: &b.records,
            ast,
        }
    }
}

/// U1 (e): the capacity hint for the flow nodes of the bind of published
/// store file `file`. `None` for an unpublished store and a file without a
/// store.
#[must_use]
pub fn frozen_store_bind_estimate(ast: &Ast, file: usize) -> Option<usize> {
    file_block(ast, file).map(|b| b.file.bind_estimate.flow_nodes as usize)
}

// ──────────────────────────────────────────────────────────────────────
// Go field writes during the parse
// ──────────────────────────────────────────────────────────────────────

/// The cell of the unpublished store that holds `n`. `None` when `n` is not a
/// node of such a store (for example nil, a synthetic or a published node).
#[inline]
fn build_cell(ast: &Ast, n: Node) -> Option<&RefCell<FileStore>> {
    if n.is_nil() {
        return None;
    }
    unpublished_store(ast, n.file_index())
}

/// Runs `f` on the store and the slot index of `n` when `n` is a node slot
/// of an unpublished store. False when `n` is not a node of such a store (for
/// example a synthetic or a published node). On a finished store, a held
/// store or a handle that names no node slot, an internal error latches, as
/// in `with_slot_mut`, and nothing runs (true: the caller writes nothing
/// else).
fn try_with_build_slot(ast: &Ast, n: Node, f: impl FnOnce(&mut FileStore, usize)) -> bool {
    let Some(store) = build_cell(ast, n) else {
        return false;
    };
    let Ok(mut s) = store.try_borrow_mut() else {
        ast.fail("a node store written while it is read");
        return true;
    };
    let index = slot_index(n);
    if s.frozen {
        ast.fail("a node of a finished file written");
    } else if !s.records.get(index).is_some_and(NodeRecord::is_node) {
        ast.fail("a store handle that names no node slot written");
    } else {
        f(&mut s, index);
    }
    true
}

/// What `finish_store_node_and_parents` wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FinishedStoreNode {
    /// Nothing: the node is not a node of an unfinished store.
    NotStore,
    /// The loc and the flags. The parents of the children are not all set
    /// (an alias child, a nil list entry): the caller runs the generic walk,
    /// as after `set_parent_in_store_children` gave false.
    LocAndFlags,
    /// The loc, the flags, and the parents and the R2-5 chain of the
    /// children (`set_parent_in_store_children`).
    All,
}

/// parser.go `finishNodeWithEnd` on a node of an unfinished store, in one store
/// access: `node.Loc = loc`, `node.Flags |= flags`, and then
/// `overrideParentInImmediateChildren` as `set_parent_in_store_children` does
/// it. Panics on a finished store, like `with_slot_mut`.
// PERF: perfP2 item 2. One store lookup, `RefCell` borrow and slot check per
// finished node, not one for the loc and flags and one more for the parents.
pub fn finish_store_node_and_parents(
    ast: &Ast,
    n: Node,
    loc: TextRange,
    flags: NodeFlags,
) -> FinishedStoreNode {
    let Some(store) = build_cell(ast, n) else {
        return FinishedStoreNode::NotStore;
    };
    // After a latched failure the node is left as it is: `All` asks the
    // caller for nothing more.
    let Ok(mut guard) = store.try_borrow_mut() else {
        ast.fail("a node store written while it is read");
        return FinishedStoreNode::All;
    };
    let s = &mut *guard;
    if s.frozen {
        ast.fail("a node of a finished file written");
        return FinishedStoreNode::All;
    }
    let index = slot_index(n);
    // PERF: storefast1. One record access for the slot check, the loc and the
    // flags. Only a node with child fields reads its node data.
    let Some(record) = s.records.get_mut(index).filter(|record| record.is_node()) else {
        ast.fail("a store handle that names no node slot written");
        return FinishedStoreNode::All;
    };
    let flags = record.flags() | flags;
    if !NodeRecord::fits_record(flags) {
        ast.fail("Go NodeFlags in the node record bits");
        return FinishedStoreNode::All;
    }
    record.set_loc(loc);
    record.set_flags(flags);
    s.build_facts.flags(flags);
    // PERF: storefast1. A leaf (Go `ForEachChild` has no case for its
    // kind, so the walk visits nothing) only gets its empty R2-5 chain:
    // what `set_slot_child_parents` writes for it, with no walk. Tokens,
    // identifiers and literals are about half of the finished nodes. Go
    // `overrideParentInImmediateChildren` on a leaf is a call that returns.
    if super::node::has_no_child_fields(s.kind(index)) {
        s.start_chain(ast, index);
        return FinishedStoreNode::All;
    }
    if s.set_slot_child_parents(ast, index) {
        FinishedStoreNode::All
    } else {
        FinishedStoreNode::LocAndFlags
    }
}

/// Go `node.Parent = parent` on a node of an unfinished store, in one store
/// access. False (nothing written) when `n` is not a node of an unpublished
/// store.
pub fn try_set_store_node_parent(ast: &Ast, n: Node, parent: Node) -> bool {
    let parent = NodeHeader::stored_parent(n.file_index(), parent);
    try_with_build_slot(ast, n, |s, index| {
        if !s.set_slot_parent(index, parent) {
            parent_not_written(ast);
        }
    })
}

/// Latches the internal error of a parent write that `set_slot_parent`
/// refused.
#[cold]
#[inline(never)]
fn parent_not_written(ast: &Ast) {
    ast.fail("a node parent that the store cannot hold");
}

/// R2-5: Go `child.Parent = parent` for each child of `parent` in Go
/// `ForEachChild` order (parser.go `overrideParentInImmediateChildren`),
/// which also makes the chain of `parent` in the link column (`SlotLinks`).
/// `new` starts the chain; `set_parent` sets the parent of one child and
/// links it, in the same store access.
pub struct StoreChildLinks {
    parent: Node,
    /// The last child linked so far, `LINK_END` before the first.
    last: u32,
    /// True while the chain of `parent` is made. False when `parent` is not
    /// a node of an unfinished store, or a child could not be
    /// linked (the chain of `parent` is then unknown).
    linking: bool,
}

impl StoreChildLinks {
    /// Starts the chain of `parent`: frees its old chain (the parser can set
    /// the parents of the same children again) and marks it as a node with
    /// no child yet.
    #[must_use]
    pub fn new(ast: &Ast, parent: Node) -> Self {
        let linking = build_cell(ast, parent).is_some_and(|store| {
            let Ok(mut s) = store.try_borrow_mut() else {
                ast.fail("a node store written while it is read");
                return false;
            };
            let index = slot_index(parent);
            // Nothing to link in a finished file; a child write latches there.
            if s.frozen || !s.records.get(index).is_some_and(NodeRecord::is_node) {
                return false;
            }
            s.start_chain(ast, index);
            true
        });
        Self {
            parent,
            last: LINK_END,
            linking,
        }
    }

    /// Go `child.Parent = parent` for the next child of `parent`, and links
    /// `child` after the children before it. False (nothing written) when
    /// `child` is not a node of an unfinished store; the caller then sets the
    /// parent itself (`set_node_parent`).
    pub fn set_parent(&mut self, ast: &Ast, child: Node) -> bool {
        let parent = self.parent;
        let stored = NodeHeader::stored_parent(child.file_index(), parent);
        // A chain holds only node slots of the store of `parent`.
        let link = self.linking && child.file_index() == parent.file_index();
        let last = &mut self.last;
        let mut linked = false;
        let written = try_with_build_slot(ast, child, |s, index| {
            if !s.set_slot_parent(index, stored) {
                parent_not_written(ast);
            }
            linked = link && s.link_child(slot_index(parent), last, index);
        });
        if self.linking && !linked {
            // PORT: Go has no such case; only the link column cannot hold it
            // (see `SlotLinks`). The binder then uses Go `ForEachChild`.
            self.linking = false;
            try_with_build_slot(ast, self.parent, |s, index| {
                if !s.unlink_children(index) {
                    chain_without_end(ast);
                }
            });
        }
        written
    }
}

/// R3-2: parser.go `overrideParentInImmediateChildren` for `parent` in one
/// borrow of its store: Go `child.Parent = parent` for each child in Go
/// `ForEachChild` order (`for_each_store_child_id`), and the R2-5 chain of
/// `parent`, with the same writes as `StoreChildLinks`. False when `parent`
/// is not a node of an unfinished store, or when a child is
/// not a node slot of that store (an alias slot, or a nil list entry). The
/// caller then runs the `StoreChildLinks` walk, which gives the same result
/// from any state this left: it frees the chain of `parent` first, and sets
/// the same parents again.
// PERF: R3-2. The `StoreChildLinks` walk found the store once per child
// (`try_with_build_slot`: a lookup and a `RefCell` borrow) and read the data
// and each child through the node reads. This reads the data from the slot and
// writes the children by slot index.
pub fn set_parent_in_store_children(ast: &Ast, parent: Node) -> bool {
    let Some(store) = build_cell(ast, parent) else {
        return false;
    };
    let Ok(mut guard) = store.try_borrow_mut() else {
        ast.fail("a node store written while it is read");
        return false;
    };
    let s = &mut *guard;
    let index = slot_index(parent);
    // A finished file: the `StoreChildLinks` walk latches on the first write.
    if s.frozen || !s.records.get(index).is_some_and(NodeRecord::is_node) {
        return false;
    }
    s.set_slot_child_parents(ast, index)
}

/// Latches the internal error of an R2-5 chain without an end
/// (`unlink_children`).
#[cold]
#[inline(never)]
fn chain_without_end(ast: &Ast) {
    ast.fail("an R2-5 chain without an end");
}

impl FileStore {
    /// `set_parent_in_store_children` for node slot `index` of this
    /// unfinished store. The fields are borrowed apart, so the node data is
    /// read while the records and the links change. Go's walk cannot panic
    /// here; only a port bug can (a list or child id that is not in the store).
    #[inline]
    fn set_slot_child_parents(&mut self, ast: &Ast, index: usize) -> bool {
        let kind = self.kind(index);
        let cell = self.cell_of(index);
        let Self {
            records,
            build_links,
            owned,
            ..
        } = self;
        // A slot with no data of its own that is no name slot, or a slot
        // past the parent codes: the caller's generic walk reads the node.
        let node = match cell {
            NO_CELL => shared_name_node(kind),
            cell => Some(owned.node(cell)),
        };
        // The `ParentCode` of `parent` in a child of its store
        // (`set_slot_parent` of a `LOCAL_STORE` parent).
        let code = u32::try_from(index)
            .ok()
            .and_then(|slot| local_parent_code(handle(LOCAL_STORE, slot)));
        let (Some(node), Some(code)) = (node, code) else {
            return false;
        };
        // `StoreChildLinks::new`.
        start_chain(ast, build_links, index);
        let mut sink = ParentLinks {
            records,
            links: build_links,
            parent: index,
            code,
            last: LINK_END,
            linking: true,
            broken: false,
        };
        let stopped = super::node::for_each_store_child_id(
            ast,
            kind,
            node,
            ListIds {
                lists: &owned.lists,
                ast,
            },
            &mut sink,
        );
        if sink.broken {
            chain_without_end(ast);
        }
        !stopped
    }

    /// `StoreChildLinks::new` on slot `index`: frees its old chain and marks
    /// it as a node with no child yet.
    #[inline]
    fn start_chain(&mut self, ast: &Ast, index: usize) {
        start_chain(ast, &mut self.build_links, index);
    }
}

/// `FileStore::start_chain` on the link column `links`.
#[inline]
fn start_chain(ast: &Ast, links: &mut [SlotLinks], index: usize) {
    if !unlink_children(links, index) {
        chain_without_end(ast);
    }
    if let Some(entry) = links.get_mut(index) {
        entry.first_child = LINK_END;
    }
}

/// `set_slot_child_parents` for each child: Go `child.Parent = parent`
/// (`StoreChildLinks::set_parent`) and the next link of the R2-5 chain of
/// `parent`, whose last child so far is `last`. `code` is the `ParentCode`
/// of `parent` in its store; `linking` is false once a child could not be
/// linked (the chain of `parent` is then unknown). `broken` is set when the
/// chain of `parent` had no end (`unlink_children`).
struct ParentLinks<'a> {
    records: &'a mut [NodeRecord],
    links: &'a mut [SlotLinks],
    parent: usize,
    code: ParentCode,
    last: u32,
    linking: bool,
    broken: bool,
}

impl super::node::StoreChildSink for &mut ParentLinks<'_> {
    // PERF: storefast1. Inlined into each arm of the child walk: no call
    // per child, and the state stays in registers.
    #[inline(always)]
    fn child(&mut self, child: u32) -> bool {
        let child = child as usize;
        // PERF: perfP2 item 2. The record bit, not the node column: the
        // parent write below reads and writes the same record. A child that
        // is not a node slot of the store stops the walk.
        let Some(record) = self
            .records
            .get_mut(child)
            .filter(|record| record.is_node())
        else {
            return true;
        };
        record.set_parent_code(self.code);
        if self.linking && !link_child(self.links, self.parent, &mut self.last, child) {
            self.linking = false;
            self.broken |= !unlink_children(self.links, self.parent);
        }
        false
    }
}

/// R3-2, debug builds: the slot index, stored parent and R2-5 links of
/// `parent` and of each child that the generic walk (`Node::iter_children`)
/// visits. Every child must be a node of the store of `parent`, an
/// unfinished store (`set_parent_in_store_children` made its parents): `Err`
/// names the first that is not.
#[cfg(debug_assertions)]
pub fn debug_store_child_link_state(
    ast: &Ast,
    parent: Node,
) -> Result<Vec<(u32, Node, u32, u32)>, submilli_tsc_core::failure::InternalError> {
    use submilli_tsc_core::failure::InternalError;
    // The walk reads the store, so it runs before the borrow below.
    let children = parent.iter_children(ast);
    let store = build_cell(ast, parent)
        .ok_or_else(|| InternalError::new("R3-2: parent is not a build store node"))?;
    let s = store
        .try_borrow()
        .map_err(|_| InternalError::new("R3-2: the store is held"))?;
    std::iter::once(parent)
        .chain(children)
        .map(|n| {
            if n.file_index() != parent.file_index() {
                return Err(InternalError::new("R3-2: a child in another store"));
            }
            let slot = slot_word(n);
            let index = slot as usize;
            let links = s
                .build_links
                .get(index)
                .ok_or_else(|| InternalError::new("R3-2: a child past the slots"))?;
            Ok((
                slot,
                s.slot_stored_parent(index),
                links.first_child,
                links.next_sibling,
            ))
        })
        .collect()
}

/// Go `node.Parent = parent` on a node of an unfrozen file.
pub fn set_store_node_parent(ast: &Ast, n: Node, parent: Node) {
    let parent = NodeHeader::stored_parent(n.file_index(), parent);
    if with_slot_mut(ast, n, |s, index| s.set_slot_parent(index, parent)) == Some(false) {
        parent_not_written(ast);
    }
}

/// Go `node.Loc = loc` on a node of an unfrozen file.
pub fn set_store_node_loc(ast: &Ast, n: Node, loc: TextRange) {
    with_slot_mut(ast, n, |s, index| s.set_slot_loc(index, loc));
}

/// Go `node.Flags = flags` on a node of an unfrozen file.
pub fn set_store_node_flags(ast: &Ast, n: Node, flags: NodeFlags) {
    if with_slot_mut(ast, n, |s, index| s.set_slot_flags(index, flags)) == Some(false) {
        ast.fail("Go NodeFlags in the node record bits");
    }
}

/// Go write to a data field of a node of an unfrozen file (reparser.go).
/// The new data replaces the old, which the store keeps until the parse ends, so
/// a reader that holds it goes on reading it. The U1 and U4 build entries and
/// the keyword bit of the slot follow the new data, and its R2-5 chain becomes
/// unknown.
pub fn replace_store_node_data(ast: &Ast, n: Node, data: BoxedData) {
    with_slot_mut(ast, n, |s, index| {
        // The same code as `alloc_store_node`, on the slot kind, which a
        // data write keeps (the kind `check_kids` reads).
        let kind = s.kind(index);
        let view = data.view();
        ast.debug_ensure(
            || view.matches_syntax_kind(kind),
            "a node data write that does not fit the slot kind",
        );
        // PORT: U1 (d). Data cloned from a store identifier has an empty text
        // (`alloc_store_name_node`, `alloc_store_shared_name_node`), so an
        // empty text keeps the slot name. A new text replaces it. Go writes
        // no empty identifier text here.
        let keeps_name = is_name_kind(kind) && identifier_text(view).is_empty();
        let modifier_bits =
            super::node::store_node_modifier_bits(kind, view, |m| s.modifier_list_bits(m));
        if !keeps_name {
            let (name, text_is_keyword) = s.slot_text_name(&ast.names, kind, view, None);
            if let Some(record) = s.records.get_mut(index) {
                record.set_bit(NodeRecord::TEXT_IS_KEYWORD, text_is_keyword);
            }
            if let Some(kids) = s.kids.get_mut(index) {
                kids.set_word(NodeKids::word_of(kind, &name, modifier_bits));
            }
        }
        // U4: a reparser write can change a child that the kids hold. C2:
        // the same for the `typed` field.
        let children = super::node::store_node_children(kind, view);
        if let Some(kids) = s.kids.get_mut(index) {
            kids.set_children(children);
        }
        let Some(cell) = s.owned.push(data) else {
            ast.fail("too many owned nodes in one store");
            return;
        };
        if let Some(cell_of) = s.owned.cell_of.get_mut(index) {
            *cell_of = cell;
        }
        // R2-5: the children of the node can change, so its chain is freed
        // and unknown until the parser sets their parents again
        // (`StoreChildLinks`; reparser.go `finishMutatedNode`).
        if !s.unlink_children(index) {
            chain_without_end(ast);
        }
    });
}

// ──────────────────────────────────────────────────────────────────────
// Allocation (used by factory.rs through `NodeFactory::for_file`)
// ──────────────────────────────────────────────────────────────────────

/// S1, the factory's debug check: true when `data` (the payload the factory
/// builds for a store name node of kind `kind`) equals the data of the
/// shared node of `kind`. The struct patterns name every field, so a new
/// astdata field does not compile here until it is checked.
#[must_use]
pub fn is_shared_name_data(kind: SyntaxKind, data: NodeData<'_>) -> bool {
    match (data, shared_name_node(kind)) {
        (NodeData::Identifier(a), Some(NodeData::Identifier(b))) => {
            let crate::astdata::IdentifierData { text } = a;
            *text == b.text
        }
        (NodeData::PrivateIdentifier(a), Some(NodeData::PrivateIdentifier(b))) => {
            let crate::astdata::PrivateIdentifierData { text } = a;
            *text == b.text
        }
        _ => false,
    }
}

/// Go `newNode(kind, data, hooks)` in store `file`: `Loc =
/// UndefinedTextRange()`, nil parent, no flags.
#[inline]
pub fn alloc_store_node<T: AstData>(ast: &Ast, file: usize, kind: SyntaxKind, data: T) -> Node {
    alloc_store_slot(ast, file, kind, data, None)
}

/// `alloc_store_node` for an Identifier or PrivateIdentifier with Go text
/// `text`, whose `data` has an empty text: the name column of the slot
/// holds the text (`store_identifier_name`).
// PERF: U1 (d). The node data needs no `String` for the text.
pub fn alloc_store_name_node<T: AstData>(
    ast: &Ast,
    file: usize,
    kind: SyntaxKind,
    data: T,
    text: &str,
) -> Node {
    ast.debug_ensure(
        || is_name_kind(kind),
        "a name node of a kind that is not a name kind",
    );
    alloc_store_slot(ast, file, kind, data, Some(text))
}

/// S1: `alloc_store_name_node` for the Go factory payload of a name node
/// (empty data text), without a data box: the slot has no cell, and a data read
/// gives the shared data of `kind` (`shared_name_node`). The name column holds
/// `text`. The factory checks its payload against the shared one in debug
/// builds (`is_shared_name_data`).
// PERF: S1. Saves one malloc and about 88 bytes per identifier (a 32-byte
// data box and a 40-byte arena node, 16 bytes since astmem1 P1). Sharing
// one data is safe because node data is never changed in place: it has no
// interior mutability, the crate forbids unsafe code, and a data write
// gives the slot a new data (`replace_store_node_data`). No code uses the
// address of node data as an identity (the `data_accessor!` `_in` debug
// check only compares the data of one node with itself).
pub fn alloc_store_shared_name_node(ast: &Ast, file: usize, kind: SyntaxKind, text: &str) -> Node {
    let Some(node) = shared_name_node(kind) else {
        ast.fail("a shared name node of a kind that is not a name kind");
        return Node::NIL;
    };
    with_store_mut(ast, file, |s| {
        let index = s.new_slot(ast)?;
        let (name, text_is_keyword) = s.slot_text_name(&ast.names, kind, node, Some(text));
        s.push_node_header(kind, text_is_keyword);
        s.owned.cell_of.push(NO_CELL);
        s.push_build_columns(kind, name, 0, SlotChildren::NO_FIELDS);
        ast.debug_ensure(|| s.has_build_columns(), "a store column misses a slot");
        Some(handle(file, index))
    })
    .flatten()
    .unwrap_or_default()
}

/// `alloc_store_node` with the name text `text` (`slot_text_name`). The data
/// goes in a box in a new cell of the store.
#[inline]
fn alloc_store_slot<T: AstData>(
    ast: &Ast,
    file: usize,
    kind: SyntaxKind,
    data: T,
    text: Option<&str>,
) -> Node {
    ast.debug_ensure(
        || data.view().matches_syntax_kind(kind),
        "a new node whose kind does not fit its node data",
    );
    alloc_store_boxed_slot(ast, file, kind, data.into_boxed(), text)
}

/// The part of `alloc_store_slot` that is not generic.
#[inline(never)]
fn alloc_store_boxed_slot(
    ast: &Ast,
    file: usize,
    kind: SyntaxKind,
    node: BoxedData,
    text: Option<&str>,
) -> Node {
    ast.debug_ensure(
        || text.is_none() || identifier_text(node.view()).is_empty(),
        "a name node keeps its text in the name column",
    );
    // PERF: U1 (b), U4. Read while the new data is hot, not at freeze.
    let (modifiers, children) = slot_kids_parts(ast, kind, node.view());
    with_store_mut(ast, file, |s| {
        let modifier_bits = modifiers.map_or(0, |m| s.modifier_list_bits(m));
        let index = s.new_slot(ast)?;
        let (name, text_is_keyword) = s.slot_text_name(&ast.names, kind, node.view(), text);
        let Some(cell) = s.owned.push(node) else {
            ast.fail("too many owned nodes in one store");
            return None;
        };
        s.push_node_header(kind, text_is_keyword);
        s.owned.cell_of.push(cell);
        s.push_build_columns(kind, name, modifier_bits, children);
        ast.debug_ensure(|| s.has_build_columns(), "a store column misses a slot");
        Some(handle(file, index))
    })
    .flatten()
    .unwrap_or_default()
}

/// The own modifier list field (for the U1 (b) modifier bits, from the list
/// table: `FileStore::modifier_list_bits`) and the U4 child entry of a new
/// node slot of kind `kind` with data `node` (`store_node_modifier_list`,
/// `store_node_children`).
// PERF: perfP2 item 2. About a third of the slots are identifiers, whose
// entries are fixed (no modifier list, none of the child fields): no call.
// A test for the other kinds with fixed entries (tokens, keyword types,
// string and numeric literals) took fewer instructions but more cycles.
#[inline]
fn slot_kids_parts(
    ast: &Ast,
    kind: SyntaxKind,
    node: NodeData<'_>,
) -> (Option<crate::astdata::ModifierList>, SlotChildren) {
    if kind == SyntaxKind::Identifier {
        ast.debug_ensure(
            || {
                super::node::store_node_modifier_list(kind, node).is_none()
                    && super::node::store_node_children(kind, node) == SlotChildren::NO_FIELDS
            },
            "an identifier slot with a modifier list or a child field",
        );
        return (None, SlotChildren::NO_FIELDS);
    }
    (
        super::node::store_node_modifier_list(kind, node),
        super::node::store_node_children(kind, node),
    )
}

/// The most slots of one store: a parent code is a slot + 1 below
/// `FOREIGN_PARENT` (`ParentCode`).
const MAX_SLOTS: u32 = FOREIGN_PARENT - 1;

impl FileStore {
    /// The index of the next slot of this store. `None`, with an internal
    /// error latched, for a finished store and past `MAX_SLOTS`.
    #[inline]
    fn new_slot(&self, ast: &Ast) -> Option<u32> {
        if self.frozen {
            ast.fail("a node made in a finished file");
            return None;
        }
        let slot = u32::try_from(self.records.len())
            .ok()
            .filter(|slot| *slot < MAX_SLOTS);
        if slot.is_none() {
            ast.fail("too many nodes in one store");
        }
        slot
    }

    /// The record of a new node slot (`alloc_store_boxed_slot`).
    #[inline]
    fn push_node_header(&mut self, kind: SyntaxKind, text_is_keyword: bool) {
        // PERF: factscol1b round c. The push of the fast arm knows there
        // is room and makes no capacity check of its own. Each arm makes
        // the record where it pushes it: made before a push that can
        // grow, it went through the stack.
        if self.records.len() < self.records.capacity() {
            self.records.push(NodeRecord::node(text_is_keyword));
        } else {
            self.push_record_into_full_column(text_is_keyword);
        }
        self.kinds.push(kind);
        self.build_facts.node(kind);
    }

    /// `push_node_header` when the record column is full: `Vec::push`
    /// doubles it, and each other slot column doubles at its own push, as
    /// in R173. So every column has the capacity of R173 for every input.
    // factscol1b round d: rounds a to c grew the full columns of a dense
    // text by more than a doubling, to an estimate of its slots. When such
    // a growth just fit, its unused room left too little memory for the
    // rest of the parse, and inputs that R173 parses ran out of memory
    // (wasm32, and native under `ulimit -v`). It gave no instruction gain.
    #[cold]
    #[inline(never)]
    fn push_record_into_full_column(&mut self, text_is_keyword: bool) {
        self.records.push(NodeRecord::node(text_is_keyword));
    }

    /// The kids (U1, U4) and link entries of a new node slot of kind
    /// `kind`, after its record and node (`alloc_store_boxed_slot`).
    #[inline]
    fn push_build_columns(
        &mut self,
        kind: SyntaxKind,
        name: Name,
        modifier_bits: u32,
        children: SlotChildren,
    ) {
        self.kids.push(NodeKids::new(
            children,
            NodeKids::word_of(kind, &name, modifier_bits),
        ));
        self.build_links.push(SlotLinks::NONE);
    }
}

/// The store-local id that stands for `n` inside `NodeData` of store `file`.
/// Nil maps to the nil slot. A node of another file gets (or reuses) an
/// alias slot.
// PERF: U4 (4). The factory calls this for every child and list entry, and
// nearly all are nil or of the same file. Those two tests are inline; the
// alias path is out of line, so the function body stays small.
#[inline]
#[must_use]
pub fn store_child_id(ast: &Ast, file: usize, n: Node) -> crate::astdata::NodeId {
    if n.is_nil() {
        return crate::astdata::NodeId::new(NIL_SLOT);
    }
    if n.file_index() == file {
        return crate::astdata::NodeId::new(slot_word(n));
    }
    store_alias_id(ast, file, n)
}

/// The alias slot of foreign node `n` in store `file` (`store_child_id`).
/// The nil slot, with an internal error latched, when no slot can be made.
#[inline(never)]
fn store_alias_id(ast: &Ast, file: usize, n: Node) -> crate::astdata::NodeId {
    let index = with_store_mut(ast, file, |s| {
        if let Some(&index) = s.aliases.get(&n) {
            return Some(index);
        }
        let index = s.new_slot(ast)?;
        s.records.push(NodeRecord::target(n));
        s.kinds.push(SyntaxKind::Unknown);
        s.build_facts.has_alias_slot = true;
        s.kids.push(NodeKids::unknown());
        s.owned.cell_of.push(NO_CELL);
        s.build_links.push(SlotLinks::NONE);
        ast.debug_ensure(|| s.has_build_columns(), "a store column misses a slot");
        s.aliases.insert(n, index);
        Some(index)
    });
    crate::astdata::NodeId::new(index.flatten().unwrap_or(NIL_SLOT))
}

/// Like `store_child_id`, for astdata fields that are `Option<NodeId>`.
#[must_use]
pub fn store_opt_child_id(ast: &Ast, file: usize, n: Node) -> Option<crate::astdata::NodeId> {
    if n.is_nil() {
        None
    } else {
        Some(store_child_id(ast, file, n))
    }
}

/// A Go `core.TextRange` in astdata form (`-1` is stored as `u32::MAX`).
fn ts_range(loc: TextRange) -> crate::astdata::text::TextRange {
    crate::astdata::text::TextRange {
        start: crate::astdata::text::TextPos::new(loc.pos().cast_unsigned()),
        end: crate::astdata::text::TextPos::new(loc.end().cast_unsigned()),
    }
}

/// The range of the Go `nil` of a required list field (`NIL_LIST_POS`), which
/// `NodeList::is_nil` reads as nil.
fn nil_list_range() -> crate::astdata::text::TextRange {
    crate::astdata::text::TextRange {
        start: crate::astdata::text::TextPos::new(NIL_LIST_POS),
        end: crate::astdata::text::TextPos::new(NIL_LIST_POS),
    }
}

/// The list table entry of the Go `nil` marker of a required list field.
pub(crate) const NIL_LIST_INDEX: u32 = 0;

/// A new list of store `file` over `nodes` at `range`, with missing-list bit
/// `comma` and modifier flags `flags` (`None` for a node list).
fn new_store_list(
    ast: &Ast,
    file: usize,
    nodes: &[Node],
    range: crate::astdata::text::TextRange,
    comma: bool,
    flags: Option<crate::astdata::ModifierFlags>,
) -> Option<StoreList> {
    // The ids make the alias slots of the nodes in order, before the store
    // borrow below.
    let nodes: Box<[crate::astdata::NodeId]> = nodes
        .iter()
        .map(|&n| store_child_id(ast, file, n))
        .collect();
    let list = with_store_mut(ast, file, |s| {
        s.owned
            .push_list(file, OwnedList::new(range, nodes, comma, flags))
    })?;
    if list.is_none() {
        ast.fail("too many lists in one store");
    }
    list
}

/// Go `f.NewNodeList(nodes)` followed by `list.Loc = loc`, in store `file`.
/// Nil, with an internal error latched, when the store cannot hold it.
// PERF: astshrink1. Node data that holds the list stores its 4-byte table
// index (`store_list_value`): no copy into the data.
#[must_use]
pub fn new_store_node_list(ast: &Ast, file: usize, nodes: &[Node], loc: TextRange) -> NodeList {
    new_store_list(ast, file, nodes, ts_range(loc), false, None)
        .map_or(NodeList::NIL, NodeList::store)
}

/// Go `f.NewModifierList(nodes)` followed by `list.Loc = loc`, in store
/// `file`. `ModifierFlags = ModifiersToFlags(nodes)` as in Go.
// PERF: astshrink1, as `new_store_node_list`.
#[must_use]
pub fn new_store_modifier_list(
    ast: &Ast,
    file: usize,
    nodes: &[Node],
    loc: TextRange,
) -> ModifierList {
    let flags = crate::astdata::ModifierFlags(modifiers_to_flags(ast, nodes).0);
    new_store_list(ast, file, nodes, ts_range(loc), false, Some(flags))
        .map_or(ModifierList::NIL, ModifierList::store)
}

/// A list value to store inside new `NodeData` of store `file`: its list
/// table index. Go stores the `*NodeList` pointer. A list of the same store
/// is stored as is (its index); any other list is rebuilt over ids of this
/// store with its own `Loc` (and no missing-list bit).
// PERF: storefast2. The parser stores lists that it has just made in its
// own store: the index, read inline (Go: one pointer store). The rest is out
// of line (`other_store_list_value`).
#[inline]
#[must_use]
pub fn store_list_value(
    ast: &Ast,
    file: usize,
    list: NodeList,
) -> Option<crate::astdata::NodeList> {
    // An optional list field is nil in about half the calls.
    if list.is_nil_handle() {
        return None;
    }
    if let Some(l) = list.store_list()
        && l.file() == file
    {
        return (!l.is_nil_marker()).then(|| crate::astdata::NodeList::new(l.key));
    }
    other_store_list_value(ast, file, list)
}

/// `store_list_value` for a list of another store or a synthetic list.
#[inline(never)]
fn other_store_list_value(
    ast: &Ast,
    file: usize,
    list: NodeList,
) -> Option<crate::astdata::NodeList> {
    if list.is_nil() {
        return None;
    }
    let nodes = list.nodes(ast).to_vec();
    let list = new_store_list(ast, file, &nodes, ts_range(list.loc(ast)), false, None)?;
    Some(crate::astdata::NodeList::new(list.key))
}

/// Like `store_list_value` for a list field that astdata requires. Go `nil`
/// becomes the list table entry `NIL_LIST_INDEX` (`NIL_LIST_POS`), which
/// `NodeList::is_nil` reads as nil.
#[inline]
#[must_use]
pub fn store_req_list_value(ast: &Ast, file: usize, list: NodeList) -> crate::astdata::NodeList {
    store_list_value(ast, file, list).unwrap_or(crate::astdata::NodeList::new(NIL_LIST_INDEX))
}

/// A modifier list value to store inside new `NodeData` of store `file`.
// PERF: storefast2. As `store_list_value`: the index of a list of store
// `file` inline, the rest out of line.
#[inline]
#[must_use]
pub fn store_modifiers_value(
    ast: &Ast,
    file: usize,
    modifiers: ModifierList,
) -> Option<crate::astdata::ModifierList> {
    // Most nodes have no modifiers.
    if modifiers.is_nil() {
        return None;
    }
    if let Some(m) = modifiers.store_list()
        && m.file() == file
    {
        return Some(crate::astdata::ModifierList {
            list: crate::astdata::NodeList::new(m.key),
        });
    }
    other_store_modifiers_value(ast, file, modifiers)
}

/// `store_modifiers_value` for a list of another store or a synthetic list.
/// `None`, with an internal error latched, when the store cannot hold it.
#[inline(never)]
fn other_store_modifiers_value(
    ast: &Ast,
    file: usize,
    modifiers: ModifierList,
) -> Option<crate::astdata::ModifierList> {
    let nodes = modifiers.nodes(ast).to_vec();
    let flags = crate::astdata::ModifierFlags(modifiers_to_flags(ast, &nodes).0);
    let list = new_store_list(
        ast,
        file,
        &nodes,
        ts_range(modifiers.loc(ast)),
        false,
        Some(flags),
    )?;
    Some(crate::astdata::ModifierList {
        list: crate::astdata::NodeList::new(list.key),
    })
}

/// True when `range` is the range of a Go `nil` marker list
/// (`NIL_LIST_POS`).
#[inline]
#[must_use]
pub fn is_nil_list_range(range: &crate::astdata::text::TextRange) -> bool {
    range.start.get() == NIL_LIST_POS && range.end.get() == NIL_LIST_POS
}

/// The list table that a walk over the node data of a store reads the list
/// fields from (`for_each_store_child_id`), and the `Ast` that latches a
/// list field past it.
#[derive(Clone, Copy)]
pub(crate) struct ListIds<'l> {
    pub(crate) lists: &'l [OwnedList],
    pub(crate) ast: &'l Ast,
}

impl<'l> ListIds<'l> {
    /// The ids of list field `l`, `None` for the Go `nil` marker of a
    /// required list field (`NodeList::is_nil`), and, with an internal error
    /// latched, for a field past the table.
    #[inline(always)]
    pub(crate) fn ids(self, l: crate::astdata::NodeList) -> Option<&'l [crate::astdata::NodeId]> {
        let Some(list) = self.lists.get(l.index()) else {
            self.ast.fail("a store list past its table");
            return None;
        };
        (!is_nil_list_range(&list.range)).then_some(&*list.nodes)
    }
}

/// The text of a file: Go `file.Text()`.
///
/// - `Static`: a `'static` text: a literal (the empty text, a test's).
/// - `Shared`: any other text. The store, the parse and the program inputs
///   share it, and it goes with the last of them.
///
/// A parse borrows the text (`Parser<'a>`, `Scanner<'a>`).
// PORT: Go strings are GC values. No node data points into the text: the
// node texts are owned copies or interned names.
#[derive(Clone)]
pub enum FileText {
    Static(&'static str),
    Shared(Rc<String>),
}

impl FileText {
    /// The text of a new parse.
    #[must_use]
    pub fn new(text: String) -> Self {
        FileText::Shared(Rc::new(text))
    }

    /// The `'static` text, or `None` for a shared text.
    #[inline]
    #[must_use]
    pub fn as_static(&self) -> Option<&'static str> {
        match self {
            FileText::Static(text) => Some(text),
            FileText::Shared(_) => None,
        }
    }
}

impl Default for FileText {
    /// The empty static text.
    fn default() -> Self {
        FileText::Static("")
    }
}

impl std::ops::Deref for FileText {
    type Target = str;

    #[inline]
    fn deref(&self) -> &str {
        match self {
            FileText::Static(text) => text,
            FileText::Shared(text) => text,
        }
    }
}

impl From<&'static str> for FileText {
    #[inline]
    fn from(text: &'static str) -> Self {
        FileText::Static(text)
    }
}

impl std::fmt::Debug for FileText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        (**self).fmt(f)
    }
}

impl std::fmt::Display for FileText {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        (**self).fmt(f)
    }
}

impl PartialEq for FileText {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

impl Eq for FileText {}

impl PartialEq<str> for FileText {
    fn eq(&self, other: &str) -> bool {
        &**self == other
    }
}

impl PartialEq<&str> for FileText {
    fn eq(&self, other: &&str) -> bool {
        &**self == *other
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
mod tests {
    use super::*;

    /// `super::new_file_store` of a test, which stays below the file ids.
    fn new_file_store(ast: &Ast, file_name: &str, text: impl Into<FileText>) -> usize {
        super::new_file_store(ast, file_name, text).expect("a file id")
    }

    /// `try_with_store` of a test, whose store exists.
    fn with_store<R>(ast: &Ast, file: usize, f: impl FnOnce(&FileStore) -> R) -> R {
        try_with_store(ast, file, f).expect("a store")
    }

    /// The lookup by path of a program: a program file by its slot, another
    /// file past the program files, and a miss. An `Ast` with no program has
    /// no files, and a program sets its files once.
    #[test]
    fn the_file_lookup_of_a_program() {
        let ast = Ast::for_tests();
        assert_eq!(ast.file_at_path("/a.ts"), None);
        assert!(ast.source_file_order().is_empty());
        let mut by_path = ast.keys().hash_map();
        by_path.extend(
            [("/a.ts", 0), ("/b.ts", 1), ("/redirect.ts", 2)]
                .map(|(path, slot)| (path.to_string(), slot)),
        );
        let files = ProgramFiles::new(vec![7, 8], vec![9], by_path);
        assert!(ast.set_program_files(files).is_ok());
        assert_eq!(ast.source_file_order(), [7, 8]);
        assert_eq!(ast.file_slot("/b.ts"), Some(1));
        assert_eq!(ast.file_at_path("/a.ts"), Some(7));
        assert_eq!(ast.file_at_path("/redirect.ts"), Some(9));
        assert_eq!(ast.file_at_path("/missing.ts"), None);
        let again = ProgramFiles::new(Vec::new(), Vec::new(), ast.keys().hash_map());
        assert!(ast.set_program_files(again).is_err());
    }

    /// astchunks2: a node column entry is Go's 16 B interface word (tag and
    /// reference), and the owning enum has the same layout (`view` is a copy).
    #[test]
    #[cfg(target_pointer_width = "64")]
    fn node_column_entry_is_16_bytes() {
        assert_eq!(std::mem::size_of::<Option<BoxedData>>(), 16);
        assert_eq!(std::mem::size_of::<BoxedData>(), 16);
    }

    #[test]
    fn parser_factory_writes_into_the_file_store() {
        let ast = &Ast::for_tests();
        let file = new_file_store(ast, "/a.ts", "a.b");
        let f = NodeFactory::for_file(ast, file);
        let a = f.new_identifier("a");
        let b = f.new_identifier("b");
        set_node_loc(ast, a, TextRange::new(0, 1));
        let q = f.new_qualified_name(a, b);
        set_node_parent(ast, a, q);
        set_node_flags(ast, q, NodeFlags::AMBIENT);

        assert_eq!(q.file_index(), file);
        assert_eq!(q.kind(ast), SyntaxKind::QualifiedName);
        assert_eq!(q.left(ast), a);
        assert_eq!(a.parent(ast), q);
        assert_eq!(a.loc(ast), TextRange::new(0, 1));
        assert_eq!(q.loc(ast), TextRange::undefined());
        assert_eq!(q.flags(ast), NodeFlags::AMBIENT);
        assert_eq!(source_file_text(ast, q), "a.b");

        // A synthetic child is an alias slot that resolves to the same node.
        let s = NodeFactory::new(ast).new_identifier("s");
        let q2 = f.new_qualified_name(q, s);
        assert_eq!(q2.right(ast), s);

        // Go nil in a required list field reads back as nil.
        let decls = f.new_variable_declaration_list(NodeList::NIL, NodeFlags::NONE);
        assert!(decls.declarations(ast).is_nil());
        let list = f.new_node_list_with_loc(&[a], TextRange::new(0, 3));
        assert_eq!(list.loc(ast), TextRange::new(0, 3));
        assert_eq!(list.nodes(ast).get(0), a);

        freeze_file_store(ast, file);
        set_node_parent(ast, b, q);
        assert_eq!(
            failure_message(ast).as_deref(),
            Some("a node of a finished file written")
        );
        assert_eq!(
            b.parent(ast),
            Node::NIL,
            "a finished file keeps its parents"
        );
    }

    #[test]
    fn freeze_makes_the_name_and_modifier_columns() {
        let ast = &Ast::for_tests();
        let file = new_file_store(ast, "/c.ts", "");
        let f = NodeFactory::for_file(ast, file);
        let keyword = f.new_identifier("await");
        let plain = f.new_identifier("b");
        let private = f.new_private_identifier("#c");
        let export = f.new_modifier(SyntaxKind::ExportKeyword);
        let declare = f.new_modifier(SyntaxKind::DeclareKeyword);
        let modifiers = f.new_modifier_list(&[export, declare]);
        let list = f.new_variable_declaration_list(NodeList::NIL, NodeFlags::NONE);
        let statement = f.new_variable_statement(modifiers, list);
        freeze_file_store(ast, file);

        with_store(ast, file, |s| {
            let names = |n: Node| s.slot_text_name_of(slot_index(n));
            assert_eq!(names(keyword), ast.names.intern("await"));
            assert_eq!(names(plain), ast.names.intern("b"));
            assert_eq!(names(private), ast.names.intern("#c"));
            assert_eq!(names(statement), Name::default());
            let is_keyword =
                |n: Node| s.records[slot_index(n)].has_bit(NodeRecord::TEXT_IS_KEYWORD);
            assert!(is_keyword(keyword));
            assert!(!is_keyword(plain));
            assert!(!is_keyword(private));
            let bits = |n: Node| {
                let i = slot_index(n);
                s.kids[i].modifier_bits(s.kinds[i])
            };
            assert_eq!(
                bits(statement),
                (ModifierFlags::EXPORT | ModifierFlags::AMBIENT).0
            );
            assert_eq!(bits(list), 0);
            assert_eq!(bits(export), 0);
        });
    }

    #[test]
    fn replaced_data_updates_the_name_and_modifier_columns() {
        let ast = &Ast::for_tests();
        let file = new_file_store(ast, "/d.ts", "");
        let f = NodeFactory::for_file(ast, file);
        let id = f.new_identifier("a");
        let export = f.new_modifier(SyntaxKind::ExportKeyword);
        let modifiers = f.new_modifier_list(&[export]);
        let list = f.new_variable_declaration_list(NodeList::NIL, NodeFlags::NONE);
        let statement = f.new_variable_statement(modifiers, list);
        with_store(ast, file, |s| {
            assert_eq!(s.slot_text_name_of(slot_index(id)), ast.names.intern("a"));
            assert_ne!(
                s.kids[slot_index(statement)].modifier_bits(SyntaxKind::VariableStatement),
                0
            );
        });

        let mut data = with_ast_data(ast, id, |d| d.to_boxed());
        if let BoxedData::Identifier(d) = &mut data {
            d.text = "await".to_string();
        }
        replace_store_node_data(ast, id, data);
        let mut data = with_ast_data(ast, statement, |d| d.to_boxed());
        if let BoxedData::VariableStatement(d) = &mut data {
            d.modifiers = None;
        }
        replace_store_node_data(ast, statement, data);
        freeze_file_store(ast, file);

        with_store(ast, file, |s| {
            assert_eq!(
                s.slot_text_name_of(slot_index(id)),
                ast.names.intern("await")
            );
            assert!(s.records[slot_index(id)].has_bit(NodeRecord::TEXT_IS_KEYWORD));
            assert_eq!(
                s.kids[slot_index(statement)].modifier_bits(SyntaxKind::VariableStatement),
                0
            );
        });
    }

    #[test]
    fn slots_get_the_children_column() {
        let ast = &Ast::for_tests();
        let file = new_file_store(ast, "/g.ts", "");
        let f = NodeFactory::for_file(ast, file);
        let id = |n: Node| slot_word(n);
        let a = f.new_identifier("a");
        let b = f.new_identifier("b");
        let access = f.new_property_access_expression(a, Node::NIL, b, NodeFlags::NONE);
        let statement = f.new_expression_statement(access);
        let question = f.new_token(SyntaxKind::QuestionToken);
        let p = f.new_identifier("p");
        let signature = f.new_property_signature_declaration(
            ModifierList::NIL,
            p,
            question,
            Node::NIL,
            Node::NIL,
        );
        let x = f.new_identifier("x");
        let parameter = f.new_parameter_declaration(
            ModifierList::NIL,
            Node::NIL,
            x,
            Node::NIL,
            Node::NIL,
            Node::NIL,
        );
        let qualified = f.new_qualified_name(a, b);
        // A synthetic child gets an alias slot.
        let s = NodeFactory::new(ast).new_identifier("s");
        let aliased = f.new_property_access_expression(s, Node::NIL, b, NodeFlags::NONE);
        // A reparser write replaces a child that the column holds.
        let c = f.new_identifier("c");
        let mut data = with_ast_data(ast, statement, |d| d.to_boxed());
        if let BoxedData::ExpressionStatement(d) = &mut data {
            d.expression = store_child_id(ast, file, c);
        }
        replace_store_node_data(ast, statement, data);
        freeze_file_store(ast, file);

        with_store(ast, file, |st| {
            let entry = |n: Node| st.kids[slot_index(n)].children();
            let expression = SlotChildren::TAG_EXPRESSION;
            // C2: none of these nodes has a type, an initializer or type
            // arguments.
            let untyped = |e: SlotChildren| e.with_typed(Some((SlotChildren::TYPED_TYPE, 0)), true);
            let no_type =
                |e: SlotChildren| e.with_typed(Some((SlotChildren::TYPED_INITIALIZER, 0)), true);
            assert_eq!(
                entry(access),
                untyped(SlotChildren::new(Some(id(b)), Some((expression, id(a)))))
            );
            assert_eq!(
                entry(statement),
                untyped(SlotChildren::new(Some(0), Some((expression, id(c)))))
            );
            assert_eq!(
                entry(signature),
                no_type(SlotChildren::new(
                    Some(id(p)),
                    Some((SlotChildren::TAG_POSTFIX, id(question)))
                ))
            );
            assert_eq!(
                entry(parameter),
                no_type(SlotChildren::new(
                    Some(id(x)),
                    Some((SlotChildren::TAG_QUESTION, 0))
                ))
            );
            assert_eq!(
                entry(a),
                untyped(SlotChildren::new(Some(0), Some((expression, 0))))
            );
            assert_eq!(entry(qualified), untyped(SlotChildren::UNKNOWN));
            // The nil slot and alias slots are unknown; an aliased child has
            // its alias slot id, as in the node data.
            assert_eq!(st.kids[NIL_SLOT as usize].children(), SlotChildren::UNKNOWN);
            let alias = st.aliases[&s];
            assert_eq!(st.kids[alias as usize].children(), SlotChildren::UNKNOWN);
            assert_eq!(
                entry(aliased),
                untyped(SlotChildren::new(Some(id(b)), Some((expression, alias))))
            );
            assert_eq!(st.check_kids(&ast.names), Ok(()));
        });
    }

    #[test]
    fn slots_get_the_typed_column() {
        let ast = &Ast::for_tests();
        let file = new_file_store(ast, "/i.ts", "");
        let f = NodeFactory::for_file(ast, file);
        let id = |n: Node| slot_word(n);
        let x = f.new_identifier("x");
        let t = f.new_keyword_type_node(SyntaxKind::NumberKeyword);
        let one = f.new_numeric_literal("1", TokenFlags::NONE);
        let both = f.new_variable_declaration(x, Node::NIL, t, one);
        let only_initializer = f.new_variable_declaration(x, Node::NIL, Node::NIL, one);
        let only_type = f.new_variable_declaration(x, Node::NIL, t, Node::NIL);
        let name = f.new_identifier("T");
        let plain_reference = f.new_type_reference_node(name, NodeList::NIL);
        let generic_reference = f.new_type_reference_node(name, f.new_node_list(&[t]));
        let call = f.new_call_expression(
            x,
            Node::NIL,
            NodeList::NIL,
            f.new_node_list(&[]),
            NodeFlags::NONE,
        );
        freeze_file_store(ast, file);

        with_store(ast, file, |st| {
            let typed = |n: Node| {
                let entry = st.kids[slot_index(n)].children();
                (entry.typed_parts(), entry.has_no_type_arguments())
            };
            // Both set: the column holds the type only.
            assert_eq!(
                typed(both),
                ((SlotChildren::TYPED_TYPE_WITH_INITIALIZER, id(t)), true)
            );
            // One set: the column holds it, and the other reads as nil.
            assert_eq!(
                typed(only_initializer),
                ((SlotChildren::TYPED_INITIALIZER, id(one)), true)
            );
            assert_eq!(typed(only_type), ((SlotChildren::TYPED_TYPE, id(t)), true));
            assert_eq!(
                typed(plain_reference),
                ((SlotChildren::TYPED_TYPE_NAME, id(name)), true)
            );
            assert_eq!(
                typed(generic_reference),
                ((SlotChildren::TYPED_TYPE_NAME, id(name)), false)
            );
            assert_eq!(typed(call), ((SlotChildren::TYPED_TYPE, 0), true));
            assert_eq!(typed(x), ((SlotChildren::TYPED_TYPE, 0), true));
            // Unknown never claims a nil type argument list.
            assert!(!SlotChildren::UNKNOWN.has_no_type_arguments());
            assert_eq!(st.check_kids(&ast.names), Ok(()));
        });
    }

    /// R2-5: the chain of `n` in the build links of its store, or `None`
    /// when it is not known.
    fn build_chain(ast: &Ast, n: Node) -> Option<Vec<Node>> {
        let file = n.file_index();
        with_store(ast, file, |s| {
            let mut next = s.build_links[slot_index(n)].first_child;
            if next == LINK_NONE {
                return None;
            }
            let mut chain = Vec::new();
            while next != LINK_END {
                chain.push(handle(file, next));
                next = s.build_links[next as usize].next_sibling;
            }
            Some(chain)
        })
    }

    /// R2-5: what `override_parent_in_immediate_children` does for `parent`.
    fn link_children(ast: &Ast, parent: Node) {
        let mut links = StoreChildLinks::new(ast, parent);
        parent.for_each_child(ast, |child| {
            if !links.set_parent(ast, child) {
                set_node_parent(ast, child, parent);
            }
            false
        });
    }

    // The child walk of `set_parent_in_store_children` borrows the list
    // table of the store and does not move it out. Go's walk cannot fail;
    // only a port bug can (here a list field that names no list), which
    // latches an internal error and stops the walk. The table stays in
    // place, and the other lists are found.
    #[test]
    fn set_parent_in_store_children_keeps_the_lists_after_a_failure() {
        let ast = &Ast::for_tests();
        let file = new_file_store(ast, "/walk-panic.ts", "a;");
        let f = NodeFactory::for_file(ast, file);
        let a = f.new_identifier("a");
        let statement = f.new_expression_statement(a);
        let block = f.new_block(f.new_node_list(&[statement]), false);
        let other = f.new_block(f.new_node_list(&[statement]), false);
        let lists = with_store(ast, file, |s| s.owned.lists.len());
        assert!(lists > 1, "the blocks have lists");

        let mut data = with_ast_data(ast, block, |d| d.to_boxed());
        if let BoxedData::Block(d) = &mut data {
            d.statements = crate::astdata::NodeList::new(u32::MAX - 1);
        }
        replace_store_node_data(ast, block, data);
        let _ = take_failures(ast);
        let _ = set_parent_in_store_children(ast, block);
        assert_eq!(
            take_failures(ast).first().map(String::as_str),
            Some("a store list past its table"),
            "the walk reads a list that is not there"
        );

        assert_eq!(with_store(ast, file, |s| s.owned.lists.len()), lists);
        assert_eq!(other.statements(ast).to_vec(), vec![statement]);
        assert!(set_parent_in_store_children(ast, other));
        assert_eq!(statement.parent(ast), other);
    }

    #[test]
    fn child_links_follow_the_parent_writes() {
        let ast = &Ast::for_tests();
        let file = new_file_store(ast, "/h.ts", "");
        let f = NodeFactory::for_file(ast, file);
        let a = f.new_identifier("a");
        let b = f.new_identifier("b");
        let q = f.new_qualified_name(a, b);
        link_children(ast, q);
        assert_eq!(build_chain(ast, q), Some(vec![a, b]));
        assert_eq!(a.parent(ast), q);
        // Setting the parents again makes the same chain.
        link_children(ast, q);
        assert_eq!(build_chain(ast, q), Some(vec![a, b]));
        // A leaf has an empty chain; a node the parser did not finish has
        // none.
        link_children(ast, a);
        assert_eq!(build_chain(ast, a), Some(Vec::new()));
        assert_eq!(build_chain(ast, b), None);
        // A second parent of linked children is unknown; the first keeps
        // its chain, as Go keeps them in its fields.
        let q2 = f.new_qualified_name(a, b);
        link_children(ast, q2);
        assert_eq!(build_chain(ast, q2), None);
        assert_eq!(build_chain(ast, q), Some(vec![a, b]));
        assert_eq!(a.parent(ast), q2);
        // A data write frees the chain, so the children can be linked again.
        replace_store_node_data(ast, q, with_ast_data(ast, q, |d| d.to_boxed()));
        assert_eq!(build_chain(ast, q), None);
        link_children(ast, q2);
        assert_eq!(build_chain(ast, q2), Some(vec![a, b]));
        // A child twice in one node, or a child of another store, makes the
        // chain unknown and frees the children linked before it.
        let twice = f.new_qualified_name(q, q);
        link_children(ast, twice);
        assert_eq!(build_chain(ast, twice), None);
        let synthetic = NodeFactory::new(ast).new_identifier("s");
        let mixed = f.new_qualified_name(q, synthetic);
        link_children(ast, mixed);
        assert_eq!(build_chain(ast, mixed), None);
        assert_eq!(synthetic.parent(ast), mixed);
        link_children(ast, twice);
        assert_eq!(build_chain(ast, twice), None);
        freeze_file_store(ast, file);
        with_store(ast, file, |s| {
            assert_eq!(s.links.len(), s.records.len());
            assert_eq!(s.links[slot_index(q2)].first_child, slot_word(a));
            assert_eq!(s.links[slot_index(a)].next_sibling, slot_word(b));
            assert_eq!(s.links[slot_index(b)].next_sibling, LINK_END);
        });
    }

    #[test]
    fn parsed_chains_equal_for_each_child() {
        let ast = &Ast::for_tests();
        use crate::frontend::parser::{SourceFileParseOptions, parse_source_file};
        let text = "function f(a: number, b = 1) { return a + b; }\n\
            let x: Array<string> = [1, 2].map(y => `${y}`);\n\
            type T = { a?: string } | number;\n\
            class C<U> extends Object { m(): U | undefined { return undefined; } }\n";
        let opts = SourceFileParseOptions {
            file_name: "/links.ts".to_string(),
            ..Default::default()
        };
        let parsed = parse_source_file(ast, &opts, text, ScriptKind::TS);
        let file = parsed.store;
        let links = with_store(ast, file, |s| s.links.clone());
        assert_eq!(links.len(), file_store_slot_count(ast, file));
        let mut known = 0;
        for index in 1..u32::try_from(links.len()).unwrap() {
            let mut next = links[index as usize].first_child;
            if next == LINK_NONE {
                continue;
            }
            known += 1;
            let mut chain = Vec::new();
            while next != LINK_END {
                chain.push(handle(file, next));
                next = links[next as usize].next_sibling;
            }
            let n = handle(file, index);
            assert_eq!(
                chain,
                n.iter_children(ast).collect::<Vec<_>>(),
                "{:?}",
                n.kind(ast)
            );
        }
        assert!(known > 0);
        // The parser links the root too.
        assert_ne!(links[slot_index(parsed.root)].first_child, LINK_NONE);
    }

    /// The R200 `mark_roots`: a state per slot, a walk for every slot whose
    /// parent has no state yet.
    fn mark_roots_with_state(records: &mut [NodeRecord], kinds: &[SyntaxKind]) -> u32 {
        let Some(root) = (0..records.len())
            .rev()
            .find(|&i| records[i].is_node() && kinds[i] == SyntaxKind::SourceFile)
        else {
            return 0;
        };
        const UNSEEN: u8 = 0;
        const ON_PATH: u8 = 1;
        const ROOT: u8 = 2;
        const NOT_ROOT: u8 = 3;
        let mut state = vec![UNSEEN; records.len()];
        let mut path = Vec::new();
        for start in (1..records.len()).rev() {
            if !records[start].is_node() {
                continue;
            }
            if kinds[start] != SyntaxKind::SourceFile
                && let Some(parent) = records[start].local_parent()
                && matches!(state[parent], ROOT | NOT_ROOT)
            {
                state[start] = state[parent];
                let on = state[start] == ROOT;
                records[start].set_bit(NodeRecord::SOURCE_FILE_ROOT, on);
                continue;
            }
            let mut cur = start;
            let result = loop {
                match state[cur] {
                    ROOT | NOT_ROOT => break state[cur],
                    ON_PATH => break NOT_ROOT,
                    _ => {}
                }
                state[cur] = ON_PATH;
                path.push(cur);
                if kinds[cur] == SyntaxKind::SourceFile {
                    break if cur == root { ROOT } else { NOT_ROOT };
                }
                let Some(parent) = records[cur].local_parent() else {
                    break NOT_ROOT;
                };
                cur = parent;
            };
            for i in path.drain(..) {
                state[i] = result;
                records[i].set_bit(NodeRecord::SOURCE_FILE_ROOT, result == ROOT);
            }
        }
        u32::try_from(root).unwrap()
    }

    #[test]
    fn mark_roots_equals_the_walk_of_every_slot() {
        // xorshift, so the shapes are the same in every run.
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = |n: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            usize::try_from(seed % u64::try_from(n).unwrap()).unwrap()
        };
        for _ in 0..2000 {
            let slots = 2 + next(40);
            let mut kinds = vec![SyntaxKind::Unknown];
            let mut records = vec![NodeRecord::target(Node::NIL)];
            for i in 1..slots {
                if next(12) == 0 {
                    // An alias slot whose target has a local parent code.
                    let target = (2u64 << 32) | next(slots) as u64;
                    records.push(NodeRecord::target(Node(target)));
                    kinds.push(SyntaxKind::Unknown);
                    continue;
                }
                let parent = match next(10) {
                    0 => 0,
                    1 => FOREIGN_PARENT,
                    // Mostly a slot above, as the parser makes them.
                    2..=7 if i + 1 < slots => {
                        u32::try_from(i + 1 + next(slots - i - 1)).unwrap() + 1
                    }
                    _ => u32::try_from(next(slots)).unwrap() + 1,
                };
                records.push(NodeRecord::new(
                    0,
                    TextRange::undefined(),
                    u64::from(parent),
                ));
                kinds.push(if next(8) == 0 {
                    SyntaxKind::SourceFile
                } else {
                    SyntaxKind::Block
                });
            }
            let mut expected: Vec<NodeRecord> = records.iter().map(copy_record).collect();
            let expected_root = mark_roots_with_state(&mut expected, &kinds);
            let root = mark_roots(&mut records, &kinds);
            assert_eq!(root, expected_root);
            for (i, (a, b)) in records.iter().zip(&expected).enumerate() {
                assert_eq!(
                    a.has_bit(NodeRecord::SOURCE_FILE_ROOT),
                    b.has_bit(NodeRecord::SOURCE_FILE_ROOT),
                    "slot {i} of {slots}"
                );
            }
        }
    }

    fn copy_record(r: &NodeRecord) -> NodeRecord {
        NodeRecord {
            flags: r.flags.clone(),
            bind: r.bind.clone(),
            loc: r.loc,
            up: r.up.clone(),
        }
    }

    #[test]
    fn slot_children_tags_round_trip() {
        let entry = SlotChildren::new(Some(7), Some((SlotChildren::TAG_QUESTION, 9)));
        assert_eq!(entry.name(), 7);
        assert_eq!(entry.other_parts(), (SlotChildren::TAG_QUESTION, 9));
        // An id that does not fit next to the tag is unknown.
        let big = SlotChildren::new(Some(1), Some((SlotChildren::TAG_POSTFIX, 1 << 30)));
        assert_eq!(big.other(), SlotChildren::UNKNOWN_ID);
        assert_eq!(big.other_parts().0, SlotChildren::TAG_UNKNOWN);
        assert_eq!(SlotChildren::new(None, None), SlotChildren::UNKNOWN);
        assert_eq!(
            SlotChildren::new(Some(0), Some((SlotChildren::TAG_EXPRESSION, 0)))
                .with_typed(Some((SlotChildren::TYPED_TYPE, 0)), true),
            SlotChildren::NO_FIELDS
        );
        // C2: the tag, the id and the type arguments bit round trip, and an
        // id that does not fit is unknown.
        let typed = entry.with_typed(Some((SlotChildren::TYPED_TYPE_NAME, 11)), true);
        assert_eq!(typed.typed_parts(), (SlotChildren::TYPED_TYPE_NAME, 11));
        assert!(typed.has_no_type_arguments());
        let big = entry.with_typed(Some((SlotChildren::TYPED_TYPE, 1 << 28)), false);
        assert_eq!(big.typed_parts().0, SlotChildren::TYPED_UNKNOWN);
        // perfP2 item 2: two words, so `store_node_children` returns it in
        // two registers. The kids column keeps its 12 bytes in `NodeKids`.
        assert_eq!(std::mem::size_of::<SlotChildren>(), 16);
        assert_eq!(std::mem::size_of::<NodeKids>(), 16);
    }

    #[test]
    fn store_identifier_text_lives_in_the_name_column() {
        let ast = &Ast::for_tests();
        let file = new_file_store(ast, "/e.ts", "");
        let f = NodeFactory::for_file(ast, file);
        let id = f.new_identifier("abc");
        let private = f.new_private_identifier("#p");
        let missing = f.new_identifier("");
        assert!(with_ast_data(ast, id, |d| identifier_text(d).is_empty()));
        // S1: every store identifier reads the one shared astdata node.
        let shares = |n: Node, kind| {
            with_ast_data(ast, n, |d| {
                shared_name_node(kind).is_some_and(|s| d.same(s))
            })
        };
        assert!(shares(id, SyntaxKind::Identifier));
        assert!(shares(missing, SyntaxKind::Identifier));
        assert!(shares(private, SyntaxKind::PrivateIdentifier));
        assert_eq!(id.text(ast), "abc");
        assert_eq!(private.text(ast), "#p");
        assert_eq!(missing.text(ast), "");
        // Data cloned from a store identifier has no text; the name stays.
        replace_store_node_data(ast, id, with_ast_data(ast, id, |d| d.to_boxed()));
        assert_eq!(id.text(ast), "abc");
        // S1: the write gives the slot its own node; the shared one stays.
        assert!(!shares(id, SyntaxKind::Identifier));
        assert!(shares(missing, SyntaxKind::Identifier));
        assert_eq!(missing.text(ast), "");
        // A synthetic identifier keeps its text in the data.
        assert_eq!(NodeFactory::new(ast).new_identifier("syn").text(ast), "syn");
        freeze_file_store(ast, file);
        assert_eq!(id.text(ast), "abc");
        assert_eq!(missing.text(ast), "");
        // The publish keeps both: a slot with data, and a shared one.
        crate::ast::publish_built_stores(ast).unwrap();
        assert_eq!(id.text(ast), "abc");
        assert_eq!(private.text(ast), "#p");
        assert_eq!(missing.text(ast), "");
        assert!(!shares(id, SyntaxKind::Identifier));
        assert!(shares(missing, SyntaxKind::Identifier));
        assert!(shares(private, SyntaxKind::PrivateIdentifier));
    }

    #[test]
    fn pending_lists_are_built_once_into_node_data() {
        let ast = &Ast::for_tests();
        assert_eq!(std::mem::size_of::<NodeList>(), 16);
        assert_eq!(std::mem::size_of::<ModifierList>(), 16);
        let file = new_file_store(ast, "/f.ts", "");
        let f = NodeFactory::for_file(ast, file);
        let a = f.new_identifier("a");
        let list = f.new_node_list_with_loc(&[a], TextRange::new(1, 4));
        assert!(list.store_list().is_some());
        assert_eq!(list, list);
        assert_eq!(list.nodes(ast).get(0), a);
        assert_eq!(list.loc(ast), TextRange::new(1, 4));
        let decls = f.new_variable_declaration_list(list, NodeFlags::NONE);
        let stored = decls.declarations(ast);
        assert!(stored.store_list().is_some());
        assert_eq!(stored, decls.declarations(ast));
        // astshrink1: the node data names the list that the parser made, so
        // the two are one list, like the Go `*NodeList` pointer.
        assert_eq!(stored, list);
        assert_eq!(stored.nodes(ast).get(0), a);
        assert_eq!(stored.loc(ast), TextRange::new(1, 4));

        let export = f.new_modifier(SyntaxKind::ExportKeyword);
        let modifiers = f.new_modifier_list(&[export]);
        assert!(modifiers.store_list().is_some());
        assert_eq!(modifiers.modifier_flags(ast), ModifierFlags::EXPORT);
        let statement = f.new_variable_statement(modifiers, decls);
        assert_eq!(
            statement.modifiers(ast).modifier_flags(ast),
            ModifierFlags::EXPORT
        );
        assert_eq!(statement.modifiers(ast), modifiers);

        let empty = f.new_node_list_with_loc(&[], TextRange::new(2, 2));
        let missing = empty.with_missing_marker(ast);
        assert!(!crate::frontend::parser::is_missing_node_list(ast, empty));
        assert!(crate::frontend::parser::is_missing_node_list(ast, missing));
        let holder = f.new_variable_declaration_list(missing, NodeFlags::NONE);
        assert!(crate::frontend::parser::is_missing_node_list(
            ast,
            holder.declarations(ast)
        ));
    }

    /// The nodes of the tree of `root` in `for_each_child` order.
    fn tree(ast: &Ast, root: Node) -> Vec<Node> {
        fn walk(ast: &Ast, n: Node, out: &mut Vec<Node>) {
            out.push(n);
            n.for_each_child(ast, |child| {
                walk(ast, child, out);
                false
            });
        }
        let mut out = Vec::new();
        walk(ast, root, &mut out);
        out
    }

    /// What the node reads give for `n` (lsshells M3c twin parses): header,
    /// text, modifiers, JSDoc and the lists of its data.
    fn twin_facts(ast: &Ast, n: Node) -> String {
        let mut lists = Vec::new();
        n.for_each_child_and_lists(ast, &mut |_| false, &mut |l, is_mod| {
            lists.push((l.nodes(ast).len(), l.pos(ast), l.end(ast), is_mod));
        });
        format!(
            "{:?} {:?} {:?} {:?} {:?} {:?} {} {:?}",
            n.kind(ast),
            n.loc(ast),
            n.flags(ast),
            n.text(ast),
            n.modifier_flags(ast),
            n.modifiers(ast).nodes(ast).to_vec().len(),
            n.js_doc(ast, Node::NIL).len(),
            lists
        )
    }

    // lsshells M3c: a data write fills a new cell, so a list handle of the old
    // data still reads the old list (a Go `*NodeList` pointer), and the data of
    // the slot is the new data, before and after the publish.
    #[test]
    fn data_write_keeps_old_list_handles() {
        let ast = &Ast::for_tests();
        let file = new_file_store(ast, "/owned-write.ts", "");
        let f = NodeFactory::for_file(ast, file);
        let export = f.new_modifier(SyntaxKind::ExportKeyword);
        let modifiers = f.new_modifier_list(&[export]);
        assert!(modifiers.store_list().is_some(), "a list of the store");
        let list = f.new_variable_declaration_list(NodeList::NIL, NodeFlags::NONE);
        let statement = f.new_variable_statement(modifiers, list);
        let old = statement.modifiers(ast);
        assert!(old.store_list().is_some());
        assert_eq!(old.nodes(ast).to_vec(), vec![export]);
        assert_eq!(old.modifier_flags(ast), ModifierFlags::EXPORT);
        assert_eq!(
            old,
            statement.modifiers(ast),
            "one list, one handle identity"
        );
        assert!(list.declarations(ast).is_nil());

        let mut data = with_ast_data(ast, statement, |d| d.to_boxed());
        if let BoxedData::VariableStatement(d) = &mut data {
            d.modifiers = None;
        }
        replace_store_node_data(ast, statement, data);
        assert!(statement.modifiers(ast).is_nil());
        assert_eq!(old.nodes(ast).to_vec(), vec![export], "the old list stays");
        assert_ne!(old, statement.modifiers(ast));
        freeze_file_store(ast, file);
        assert_eq!(statement.kind(ast), SyntaxKind::VariableStatement);
        assert_eq!(statement.declaration_list(ast), list);
        assert!(with_store(ast, file, |s| s.owned.flat.len() >= 4));
        crate::ast::publish_built_stores(ast).unwrap();
        assert!(statement.modifiers(ast).is_nil(), "the data of the write");
        assert_eq!(old.nodes(ast).to_vec(), vec![export], "the old list stays");
        assert_eq!(statement.declaration_list(ast), list);
    }

    // AST node records, steps 2 and 3: a node whose Go parent is a node of
    // another store keeps that parent in the foreign parent table of its
    // store (`ParentCode`, `FOREIGN_PARENT`). The protected tests never make
    // one (step 2 skeptic), so this test does, and reads the parents before
    // the publish (the store) and after it (the block).
    #[test]
    fn foreign_parents_read_through_the_file_block() {
        let ast = &Ast::for_tests();
        let a = new_file_store(ast, "/foreign/a.ts", "x;");
        let b = new_file_store(ast, "/foreign/b.ts", "y; w;");
        let c = new_file_store(ast, "/foreign/c.ts", "v;");
        let (fa, fb, fc) = (
            NodeFactory::for_file(ast, a),
            NodeFactory::for_file(ast, b),
            NodeFactory::for_file(ast, c),
        );
        let x = fa.new_identifier("x");
        let statement = fa.new_expression_statement(x);
        let z = fa.new_identifier("z");
        let y = fb.new_identifier("y");
        let w = fb.new_identifier("w");
        let v = fc.new_identifier("v");
        set_node_parent(ast, x, statement);
        set_node_parent(ast, statement, y);
        set_node_parent(ast, z, w);
        set_node_parent(ast, v, x);
        let check = |when: &str| {
            assert_eq!(x.parent(ast), statement, "{when}");
            assert_eq!(statement.parent(ast), y, "{when}");
            assert_eq!(z.parent(ast), w, "{when}");
            assert_eq!(v.parent(ast), x, "{when}");
            assert_eq!(y.parent(ast), Node::NIL, "{when}");
            // noderef1 G1: the view reads what the node reads read, before
            // the publish (no block) and after it, with local, foreign and nil
            // parents.
            for n in [x, statement, z, y, w, v] {
                let r = NodeRef::new(ast, n);
                assert_eq!(r.node(), n, "{when}");
                assert_eq!(r.kind(ast), n.kind(ast), "{when}");
                assert_eq!(r.loc(ast), n.loc(ast), "{when}");
                assert_eq!(r.flags(ast), n.flags(ast), "{when}");
                assert_eq!(r.parent(ast).node(), n.parent(ast), "{when}");
                let parent_kind = if n.parent(ast).is_some() {
                    n.parent(ast).kind(ast)
                } else {
                    SyntaxKind::Unknown
                };
                assert_eq!(r.parent(ast).kind_or_unknown(ast), parent_kind, "{when}");
            }
            assert_eq!(NodeRef::new(ast, statement).expression(ast), x, "{when}");
            assert_eq!(
                NodeRef::new(ast, v).parent(ast).parent(ast).node(),
                statement,
                "{when}"
            );
            assert!(NodeRef::new(ast, y).parent(ast).is_nil(), "{when}");
            assert_eq!(store_header(ast, statement).unwrap().parent, y, "{when}");
            assert_eq!(store_header(ast, v).unwrap().parent, x, "{when}");
        };
        check("built");
        for file in [a, b, c] {
            freeze_file_store(ast, file);
        }
        with_store(ast, a, |s| {
            assert_eq!(s.foreign_parents, [y, w]);
            assert!(!s.facts.parents_local);
        });
        check("frozen");

        crate::ast::publish_built_stores(ast).unwrap();
        assert!(file_block(ast, c).is_some_and(|block| *block.file.foreign == [x]));
        check("published");
        // A parent in the same store keeps the block of the view; a foreign
        // parent takes the block of its own file.
        let block_of = |r: NodeRef| r.block.map(|b| b as *const FileBlock);
        let block_of_file = |file: usize| file_block(ast, file).map(|b| b as *const FileBlock);
        assert_eq!(block_of(NodeRef::new(ast, x).parent(ast)), block_of_file(a));
        assert_eq!(
            block_of(NodeRef::new(ast, statement).parent(ast)),
            block_of_file(b)
        );
        assert_eq!(block_of(NodeRef::new(ast, v).parent(ast)), block_of_file(a));
        assert_eq!(frozen_store_parent(ast, x), Some(statement));
        assert_eq!(
            frozen_store_parent(ast, statement),
            None,
            "the header has it"
        );
        assert_eq!(frozen_store_parent(ast, v), None, "the header has it");
        assert_eq!(
            frozen_store_parent_kind(ast, x),
            Some((statement, SyntaxKind::ExpressionStatement))
        );
        assert_eq!(frozen_store_parent_kind(ast, statement), None);
        assert_eq!(
            frozen_find_ancestor(ast, x, |_, _| false),
            Some(AncestorWalk::Next(y))
        );
        assert_eq!(
            frozen_find_ancestor(ast, v, |_, _| false),
            Some(AncestorWalk::Next(x))
        );
        let parents_local = |file| frozen_store_facts(ast, file).map(|facts| facts.parents_local);
        assert_eq!(parents_local(a), Some(false));
        assert_eq!(parents_local(b), Some(true));
        assert_eq!(parents_local(c), Some(false));
        assert!(
            !frozen_store_lacks_deprecated_tag(ast, x),
            "parents leave store a"
        );
    }

    // fileid1: with a test cap, the last id below the cap is given, and the
    // next new store stops at the cap.
    #[test]
    fn new_file_ids_stop_at_the_cap() {
        let ast = &Ast::for_tests();
        ast.build.file_id_cap.set(1);
        assert_eq!(new_file_store(ast, "/fileidcap/a.ts", "a;"), 0);
        assert_eq!(super::new_file_store(ast, "/fileidcap/b.ts", "b;"), None);
        assert_eq!(failure_message(ast).as_deref(), Some("too many file ids"));
    }

    // The stores of a build keep their ids and their data past the end of the
    // first chunk of the table, and each id has one place.
    #[test]
    fn build_stores_span_their_chunks() {
        let mut seen = FxHashSet::default();
        for file in [
            0,
            FIRST_BUILD_CHUNK - 1,
            FIRST_BUILD_CHUNK,
            3 * FIRST_BUILD_CHUNK - 1,
            3 * FIRST_BUILD_CHUNK,
            FILE_ID_LIMIT - 1,
        ] {
            let (chunk, entry) = build_entry(file).unwrap();
            assert!(chunk < BUILD_CHUNKS, "file {file}");
            assert!(entry < FIRST_BUILD_CHUNK << chunk, "file {file}");
            assert!(seen.insert((chunk, entry)), "file {file}");
        }
        assert_eq!(build_entry(0), Some((0, 0)));
        assert_eq!(build_entry(FIRST_BUILD_CHUNK), Some((1, 0)));
        assert_eq!(build_entry(3 * FIRST_BUILD_CHUNK), Some((2, 0)));

        let ast = &Ast::for_tests();
        let names: Vec<Node> = (0..3 * FIRST_BUILD_CHUNK + 1)
            .map(|i| {
                let file = new_file_store(ast, "/chunks.ts", "");
                assert_eq!(file, i);
                NodeFactory::for_file(ast, file).new_identifier(&format!("n{i}"))
            })
            .collect();
        for (i, name) in names.iter().enumerate() {
            assert_eq!(name.text(ast), format!("n{i}"));
        }
        crate::ast::publish_built_stores(ast).unwrap();
        for (i, name) in names.iter().enumerate() {
            assert_eq!(name.text(ast), format!("n{i}"));
            assert_eq!(name.file_index(), i);
        }
    }

    // astmem1 P3: the bind ORs its added flags into the `flags` word of a
    // record, whose top bits are the record bits (`RECORD_BITS`). A flag
    // outside `BINDER_ADDED_FLAGS` (a binder bug) latches an internal error
    // in every build, before it writes the record.
    #[test]
    fn a_bind_flag_outside_binder_added_flags_latches_in_every_build() {
        let ast = &Ast::for_tests();
        let file = new_file_store(ast, "/bindflags/a.ts", "x;");
        let x = NodeFactory::for_file(ast, file).new_identifier("x");
        freeze_file_store(ast, file);
        crate::ast::publish_built_stores(ast).unwrap();
        let data = NodeBindData {
            added_flags: NodeFlags(NodeRecord::SOURCE_FILE_ROOT),
            ..NodeBindData::default()
        };
        let record = || &file_block(ast, file).expect("a is published").records[slot_index(x)];
        let bits = record().bits();
        let bind = || {
            bind_store_records(
                ast,
                file,
                std::iter::once((slot_index(x), 0, Some(&data), FlowNodeId::NIL)),
            )
        };
        assert!(bind().is_empty());
        let message = failure_message(ast).unwrap_or_default();
        assert!(
            message.contains("outside BINDER_ADDED_FLAGS"),
            "{message:?}"
        );
        assert_eq!(record().bits(), bits, "the bind changed the record bits");
    }

    /// identparse1: `identifier_name` gives the name and keyword bit of the
    /// intern for texts of each key form (up to 3, 4 to 7, 8 to 15, 16 to 24
    /// and more bytes), for long texts whose keys are equal, and after the cache grew
    /// and dropped entries.
    #[test]
    fn identifier_name_cache_gives_the_interned_name() {
        let names = crate::core::Names::for_tests();
        let mut idents = IdentNames::default();
        let mut check = |text: &str| {
            let (name, keyword) = identifier_name(&names, &mut idents, text);
            assert_eq!(name, names.intern(text), "{text:?}");
            assert_eq!(names.text(&name), text);
            assert_eq!(
                keyword,
                get_identifier_token(text) != SyntaxKind::Identifier,
                "{text:?}"
            );
        };
        let mut texts: Vec<String> = ["", "a", "ab", "abc", "acb", "if", "await", "instanceof"]
            .map(String::from)
            .to_vec();
        for len in 1..=40 {
            for fill in ['x', 'y'] {
                let mut text: Vec<char> = std::iter::repeat_n('m', len).collect();
                text[len / 2] = fill;
                texts.push(text.into_iter().collect());
            }
        }
        // More texts than the largest table has entries, so sets drop some.
        texts.extend((0..3 * 2 * IDENT_MAX_SETS).map(|i| format!("identparse1_{i}")));
        for _ in 0..2 {
            for text in &texts {
                check(text);
            }
        }
    }

    // A held read inside a scoped read of the same store cannot seal the open
    // chunk (a shared borrow), so it gets a copy of a node of that chunk, and the
    // chunk of a node that a seal closed. A held read with no scoped read seals
    // the open chunk.
    #[test]
    fn a_held_read_works_inside_a_scoped_read() {
        let ast = &Ast::for_tests();
        let file = new_file_store(ast, "/held.ts", "");
        let f = NodeFactory::for_file(ast, file);
        let first = f.new_expression_statement(Node::NIL);
        with_ast_data(ast, first, |d| {
            assert!(matches!(d, NodeData::ExpressionStatement(_)));
        });
        let sealed = with_store(ast, file, |s| s.owned.chunks.len());
        assert_eq!(sealed, 1, "a held read sealed the open chunk");
        let open = f.new_expression_statement(Node::NIL);
        with_scoped_store_node(ast, open, |_| {
            for n in [first, open] {
                with_ast_data(ast, n, |d| {
                    assert!(matches!(d, NodeData::ExpressionStatement(_)));
                });
            }
        });
        let sealed = with_store(ast, file, |s| s.owned.chunks.len());
        assert_eq!(sealed, 1, "a shared borrow cannot seal");
    }

    // A publish refuses while a store is borrowed, and takes nothing: a store
    // lost there would give the next file its `LoadedFile`.
    #[test]
    fn a_borrowed_store_stops_the_publish_with_nothing_taken() {
        let ast = &Ast::for_tests();
        let file = new_file_store(ast, "/held-a.ts", "");
        new_file_store(ast, "/held-b.ts", "");
        NodeFactory::for_file(ast, file).new_identifier("a");
        let loaded_files = crate::ast::loaded_files_of_built_stores(ast);
        let held = unpublished_store(ast, file).expect("the store").borrow();
        assert_eq!(
            publish_file_stores(ast, loaded_files)
                .unwrap_err()
                .message(),
            "publish_file_stores: a publish needs no store borrowed"
        );
        drop(held);
        assert_eq!(unpublished_file_ids(ast), 0..2, "nothing taken");
        assert_eq!(file_store_file_name(ast, file), "/held-a.ts");
        crate::ast::publish_built_stores(ast).unwrap();
        assert_eq!(file_store_file_name(ast, 1), "/held-b.ts");
    }

    // factscol1b: a published file gets a facts column at its first facts read,
    // one word per slot. A node of an unpublished store keeps its facts in the
    // caches of the `Ast`, by file and slot.
    #[test]
    fn subtree_facts_go_by_the_state_of_their_file() {
        let ast = &Ast::for_tests();
        let root = crate::ast::publish_parse(ast, "/a.ts", "const x = 1;\n");
        let block = file_block(ast, root.file_index()).unwrap();
        assert!(
            block.file.subtree_facts.get().is_none(),
            "made at first read"
        );
        let word = published_facts_word(ast, root).expect("a published node");
        assert_eq!(word.get(), 0, "no facts computed yet");
        word.set(7);
        let column = block.file.subtree_facts.get().map(|c| c.len());
        assert_eq!(column, Some(block.records.len()), "one word per slot");
        assert_eq!(published_facts_word(ast, root).map(Cell::get), Some(7));
        assert!(published_facts_word(ast, Node::NIL).is_none());
        assert!(
            ast.caches.subtree_facts.borrow().is_empty(),
            "a published file has no entry in the caches"
        );

        let ast = &Ast::for_tests();
        let first = new_file_store(ast, "/facts-a.ts", "");
        let second = new_file_store(ast, "/facts-b.ts", "");
        let (a, b) = (
            NodeFactory::for_file(ast, first).new_identifier("a"),
            NodeFactory::for_file(ast, second).new_identifier("b"),
        );
        assert!(published_facts_word(ast, a).is_none(), "not published");
        assert_eq!(unpublished_subtree_facts(ast, a), None);
        set_unpublished_subtree_facts(ast, a, SubtreeFacts(3));
        assert_eq!(unpublished_subtree_facts(ast, a), Some(SubtreeFacts(3)));
        assert_eq!(unpublished_subtree_facts(ast, b), None, "another file");
        set_unpublished_subtree_facts(ast, b, SubtreeFacts(5));
        assert_eq!(unpublished_subtree_facts(ast, a), Some(SubtreeFacts(3)));
        assert_eq!(unpublished_subtree_facts(ast, b), Some(SubtreeFacts(5)));
    }

    // The drop of an `Ast` frees its stores and its blocks: nothing else holds
    // the text of a file, a store being built or a published one.
    #[test]
    fn a_dropped_ast_frees_its_files() {
        for publish in [false, true] {
            let text = Rc::new("a;".to_string());
            let ast = Ast::for_tests();
            let file = new_file_store(&ast, "/drop.ts", FileText::Shared(Rc::clone(&text)));
            NodeFactory::for_file(&ast, file).new_identifier("a");
            freeze_file_store(&ast, file);
            if publish {
                crate::ast::publish_built_stores(&ast).unwrap();
                assert!(is_published(&ast, file));
            }
            assert_eq!(Rc::strong_count(&text), 2, "the file holds its text");
            drop(ast);
            assert_eq!(Rc::strong_count(&text), 1, "the drop frees the file");
        }
    }

    /// A store takes the identifier name cache of its `Ast` when it is made,
    /// and gives it back when its parse ends, so the next store finds its
    /// names. The publish drops it.
    #[test]
    fn stores_give_the_identifier_cache_back_when_their_parse_ends() {
        let ast = &Ast::for_tests();
        let has_cache = || {
            let idents = ast.build.idents.take();
            let has = idents
                .as_ref()
                .is_some_and(|idents| !idents.sets.is_empty());
            ast.build.idents.set(idents);
            has
        };
        let first = new_file_store(ast, "/idents-a.ts", "a");
        NodeFactory::for_file(ast, first).new_identifier("a");
        assert!(!has_cache(), "the store holds the cache");
        freeze_file_store(ast, first);
        assert!(has_cache(), "the end of the parse gives it back");

        let second = new_file_store(ast, "/idents-b.ts", "b");
        assert!(!has_cache(), "the next store takes it");
        assert!(with_store(ast, second, |s| s.idents.is_some()));
        NodeFactory::for_file(ast, second).new_identifier("b");
        crate::ast::publish_built_stores(ast).unwrap();
        assert!(!has_cache(), "no parse needs it after the publish");
    }
}
