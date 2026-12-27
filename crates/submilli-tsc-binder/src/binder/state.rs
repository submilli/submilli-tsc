//! `Binder` and its per-file state: node bind records, the bound file and its
//! install, field reads and writes, size hints and diagnostics. How nodes are
//! visited is `binder/tree_walk.rs`.

use std::cell::Cell;

use crate::binder::flow_graph::TypeName;
use crate::prelude::*;

// Go: binder/binder.go:44 ExpandoAssignmentInfo
#[derive(Clone, Copy, Debug, Default)]
pub struct ExpandoAssignmentInfo {
    pub node: Node,
    pub container: Node,
    pub block_scope_container: Node,
}

// Go: binder/binder.go:50 Binder
//
// PORT: `bindFunc` (a cached closure over `b.bind`) is not stored; callers
// use a closure over `self.bind` at the call site. `symbolArena` becomes
// `symbols` (the shared `SymbolArena`, moved in for the duration of
// binding). `flowNodeArena` becomes `flow_nodes`. `flowListArena` and
// `singleDeclarationsArena` are not needed: `FlowList` is a
// `Vec<FlowNodeId>` and declaration lists are `Vec<Node>`. The last five
// fields are Rust-only storage for data Go writes onto nodes and the file.
pub struct Binder<'a> {
    pub(crate) ast: &'a Ast,
    pub file: Node,
    pub unreachable_flow: FlowNodeId,

    pub container: Node,
    pub this_container: Node,
    pub block_scope_container: Node,
    pub last_container: Node,
    pub current_flow: FlowNodeId,
    pub current_break_target: FlowNodeId,
    pub current_continue_target: FlowNodeId,
    pub current_return_target: FlowNodeId,
    pub current_true_target: FlowNodeId,
    pub current_false_target: FlowNodeId,
    pub current_exception_target: FlowNodeId,
    pub pre_switch_case_flow: FlowNodeId,
    pub active_label_list: Option<Rc<ActiveLabel>>,
    pub emit_flags: NodeFlags,
    pub seen_this_keyword: bool,
    pub has_explicit_return: bool,
    pub has_flow_effects: bool,
    pub in_assignment_pattern: bool,
    pub seen_parse_error: bool,
    pub symbol_count: i32,
    pub not_const_enum_only_modules: FxHashSet<SymbolId>,
    /// Rust-only: the classes of `file_bind.private_name_classes`, for the
    /// test of a new one (Go gives a class its symbol id there).
    pub(crate) private_name_class_set: FxHashSet<Node>,
    /// Go `symbolArena`. The program-wide symbol arena, moved in while binding.
    pub symbols: SymbolArena<'static>,
    /// Go `flowNodeArena`. Flow nodes of this file, indexed by
    /// `FlowNodeId::local_index`.
    pub flow_nodes: Vec<FlowNode>,
    pub expando_assignments: Vec<ExpandoAssignmentInfo>,

    /// Rust-only: `Node::file_index` of `file`.
    pub file_index: usize,
    /// Rust-only: the binder data of the nodes of `file`, in their node
    /// records (Go writes it into the nodes), indexed by `NodeId::index()`.
    /// It holds the parser flags of `file`.
    pub node_bind: NodeBindRecords<'a>,
    /// Rust-only: binder fields of `ast.SourceFile` (`BindDiagnostics`,
    /// `EndFlowNode`, `PatternAmbientModules`, `GlobalExports`, ...).
    pub file_bind: FileBindData,
    /// Rust-only: how the child ids of `file` resolve when it is a
    /// published store (`ast::frozen_store_ids`), read once for the node
    /// views (`binary_view`). `None` for any other file.
    pub frozen_ids: Option<FrozenIds<'a>>,
    /// Rust-only: the work stack of `bind_binary_expression_flow` (issue
    /// #99). Go binds each operand that is a BinaryExpression by recursion;
    /// here it gets a frame. Empty between binds.
    pub binary_frames: Vec<crate::binder::BindBinaryFrame>,
    /// Rust-only: the levels of `bind` that are open, which
    /// `Bound::BindDepth` bounds (`bind`, D-072). The binary frames bind a
    /// chain of BinaryExpressions in one level.
    pub bind_depth: u64,
    /// Rust-only: the flow node that a read or a write of a flow id that
    /// names no flow node of the file meets (`flow`, `flow_mut`), with an
    /// internal error latched. It is no flow node of the file, so a write to
    /// it writes nothing that the bind hands over.
    pub(crate) no_flow_node: FlowNode,
    /// SUBMILLI INTERVENTION (O-132): whether each call is a flow node
    /// (`note_call`): `submilli` mode's, off in `pin` mode; Go:
    /// binder/binder.go:Binder
    pub(crate) call_sites: bool,
    /// SUBMILLI INTERVENTION (O-206): the logical expression bound next
    /// whose value, where it is there, an optional chain reads a member of
    /// or a `??` gives (O-210), and where (`note_present_operand`,
    /// `enter_operand`); none in `pin` mode; Go: binder/binder.go:Binder
    pub(crate) present_value: Option<(Node, PresentTarget)>,
    /// SUBMILLI INTERVENTION (O-132): how many call nodes the bind made,
    /// so a flow the binder takes back keeps its calls
    /// (`note_calls_of`); Go: binder/binder.go:Binder
    pub(crate) noted_calls: usize,
    /// SUBMILLI INTERVENTION (O-132): by call node, its place in its chain
    /// of call nodes (`CallStep`, kept by `note_call`), which
    /// `merge_past_calls` passes in a logarithmic number of steps; empty in
    /// `pin` mode; Go: binder/binder.go:Binder
    pub(crate) call_steps: FxHashMap<FlowNodeId, CallStep>,
    /// SUBMILLI INTERVENTION (O-132): by label and node of the list the
    /// pin's label would have (an antecedent, or the node below its chain of
    /// call nodes), the place of its entry on the label's list, which
    /// `add_antecedent` merges an antecedent of that node with; empty in
    /// `pin` mode; Go: binder/binder.go:Binder
    pub(crate) label_bases: FxHashMap<(FlowNodeId, FlowNodeId), usize>,
    /// SUBMILLI INTERVENTION (O-187): the `switch` being bound, for the
    /// writes of its tests (`CaseWrites`); empty in `pin` mode; Go:
    /// binder/binder.go:Binder
    pub(crate) case_writes: CaseWrites,
    /// SUBMILLI INTERVENTION (O-196): the names of types the file declares
    /// (`declared_type_names`), once a catch clause's annotation asks; never
    /// asked in `pin` mode; Go: binder/binder.go:Binder
    pub(crate) catch_names: Option<FxHashMap<&'a str, TypeName>>,
}

/// SUBMILLI INTERVENTION (O-187): of the `switch` being bound, the holder
/// of the writes of its tests (a `SUBMILLI_CASE_WRITES` node; none outside
/// a `switch` with a test and in `pin` mode), the holder of the `switch`
/// whose test is being bound (none outside a test), the node the switch's
/// next tests start from once a test wrote (none before) with the count of
/// the holder's entries it covers, whether a `default` comes before a
/// `case`, and whether the clauses bound since the last statements hold
/// the `default` (whose statements start past a reset node of every
/// test); Go: binder/binder.go:Binder
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct CaseWrites {
    pub(crate) holder: Option<FlowNodeId>,
    pub(crate) test_holder: Option<FlowNodeId>,
    pub(crate) test_flow: Option<FlowNodeId>,
    pub(crate) test_written: usize,
    pub(crate) early_default: bool,
    pub(crate) in_default: bool,
}

/// SUBMILLI INTERVENTION (O-132): a call node's place in its chain of call
/// nodes (each the antecedent of the next): the node before it (a call
/// node, or the chain's base, the first node that is none), the base (the
/// node the pin's flow has where this call node is), how many call nodes
/// the chain holds from it to the base, a node further down
/// (skew-binary jump pointers: a walk to any depth takes a logarithmic
/// number of jumps) and the calls from it down to that node, exclusive;
/// Go: binder/binder.go:Binder
#[derive(Clone, Copy, Debug)]
pub(crate) struct CallStep {
    pub(crate) below: FlowNodeId,
    pub(crate) base: FlowNodeId,
    pub(crate) depth: usize,
    pub(crate) jump: FlowNodeId,
    pub(crate) calls: CallSpan,
}

/// SUBMILLI INTERVENTION (O-132): the ranges of some calls: the smallest
/// start, the largest end, and the widest call with its width; Go:
/// binder/binder.go:Binder
#[derive(Clone, Copy, Debug)]
pub(crate) struct CallSpan {
    pub(crate) start: i32,
    pub(crate) end: i32,
    pub(crate) widest: Node,
    width: i32,
}

impl CallSpan {
    /// The range of the one call `ran`.
    pub(crate) fn of(ast: &Ast, ran: Node) -> Self {
        let (start, end) = (ran.pos(ast), ran.end(ast));
        Self {
            start,
            end,
            widest: ran,
            width: end.saturating_sub(start),
        }
    }

    /// These calls and `other`'s (the widest of `self` on a tie).
    pub(crate) fn joined(self, other: Self) -> Self {
        let (widest, width) = if other.width > self.width {
            (other.widest, other.width)
        } else {
            (self.widest, self.width)
        };
        Self {
            start: self.start.min(other.start),
            end: self.end.max(other.end),
            widest,
            width,
        }
    }
}

// Go: binder/binder.go:84 ActiveLabel
// PORT: Go's binder writes `referenced` and `continueTarget` through the
// pointer that the list shares; here they are `Cell`s of the shared label,
// whose reads and writes cannot fail.
#[derive(Clone, Debug, Default)]
pub struct ActiveLabel {
    pub next: Option<Rc<ActiveLabel>>,
    pub break_target: FlowNodeId,
    pub continue_target: Cell<FlowNodeId>,
    pub name: String,
    pub referenced: Cell<bool>,
}

impl ActiveLabel {
    // Go: binder/binder.go:92 BreakTarget
    pub fn break_target_exported(&self) -> FlowNodeId {
        self.break_target
    }

    // Go: binder/binder.go:93 ContinueTarget
    pub fn continue_target_exported(&self) -> FlowNodeId {
        self.continue_target.get()
    }
}

/// The binder output of the nodes of the file being bound, written while it
/// binds, as Go writes it into the nodes (binder.go). The symbol, the added
/// flags and the flow node of a node go into its node record (`records`,
/// `ast::BindRecords`). The other fields of a node (local symbol, locals,
/// next container, end and return flow node) go into an extras entry, made
/// on the first write of one of them; the `bind` word of its record then
/// holds the index + 1 of the entry with `ast::BIND_EXTRA`, and the entry
/// holds its flow node (the layout of `ast::bind_store_records`). The
/// binder reads them back from there, as Go reads the node.
///
/// A bind into a new arena (`bind_source_file_detached`) writes the ids of
/// that arena. `symbol_slots`
/// lists the slots whose record got a symbol, so `BoundFile::remap` moves
/// only those.
///
/// Until the install, a drop resets the records of the file
/// (`BindRecords::reset`): a bind that fails or is dropped. A later bind of
/// the file then finds the records as the parse left them.
// PERF: bindonce2. R214 kept this data in two zeroed u32 per node and a
// 48-byte entry per node with data (`NodeBindBuilder`), and the install
// walked every slot to write the records: 7.1% of VS Code st bind cycles
// (perfscan5).
pub struct NodeBindRecords<'a> {
    /// The `Ast` whose budget latches a broken invariant of the bind.
    ast: &'a Ast,
    file: usize,
    records: crate::ast::BindRecords<'a>,
    /// The parser flags of the file (`LoadedFile::parser_flags`), which
    /// `remove_node_flags` and the reset keep: one per slot of `records`
    /// (`start` checks it).
    parser_flags: &'a [NodeFlags],
    extras: Vec<NodeBindExtra>,
    symbol_slots: Vec<u32>,
    /// True from the start of the bind to the install.
    pending: bool,
}

impl Drop for NodeBindRecords<'_> {
    fn drop(&mut self) {
        if self.pending {
            self.records.reset(self.parser_flags);
        }
    }
}

/// The extras index that the `bind` word `word` of a record holds, or
/// `None` for a word without `BIND_EXTRA` (a flow node of the file).
#[inline]
fn extra_index(word: u32) -> Option<usize> {
    if word & crate::ast::BIND_EXTRA == 0 {
        return None;
    }
    usize::try_from(word & !crate::ast::BIND_EXTRA)
        .ok()?
        .checked_sub(1)
}

/// The flow node of file `file` whose low half is the `bind` word `word`
/// of a record without `BIND_EXTRA` (the layout of `ast::bind_store_records`):
/// nil for 0.
#[inline]
fn flow_of_word(file: usize, word: u32) -> FlowNodeId {
    if word == 0 {
        return FlowNodeId::NIL;
    }
    FlowNodeId(file_flow_bits(file) | u64::from(word))
}

/// The high half of the flow node ids of file `file` (`FlowNodeId::new`).
#[inline]
fn file_flow_bits(file: usize) -> u64 {
    u64::try_from(file).map_or(0, |file| file.checked_shl(32).unwrap_or(0))
}

/// The low half of `flow`, which a record's `bind` word holds.
#[inline]
fn flow_word(flow: FlowNodeId) -> u32 {
    let [b0, b1, b2, b3, ..] = flow.0.to_le_bytes();
    u32::from_le_bytes([b0, b1, b2, b3])
}

impl<'a> NodeBindRecords<'a> {
    /// The records of published file `file`, whose parser flags are
    /// `parser_flags`, for a bind. `None`, with an internal error latched,
    /// when the file has binder output (the bind would write over it) or its
    /// parser flags do not match its slots.
    fn start(ast: &'a Ast, file: usize, loaded_file: &'a LoadedFile) -> Option<Self> {
        if loaded_file.node_bind.get().is_some() {
            ast.fail(format!("bind of file {file}, which is bound already"));
            return None;
        }
        let records = crate::ast::bind_records(ast, file);
        let parser_flags = loaded_file.parser_flags.as_slice();
        if records.len() != parser_flags.len() {
            ast.fail(format!(
                "bind of file {file}: {} slots and {} parser flags",
                records.len(),
                parser_flags.len()
            ));
            return None;
        }
        let slots = records.len();
        Some(NodeBindRecords {
            ast,
            file,
            records,
            parser_flags,
            // About one node in 16 has extras (locals containers, exported
            // declarations, function-like nodes) and one in 8 a symbol, so
            // the lists do not grow by doubling. Capacity only.
            extras: Vec::with_capacity((slots / 16).saturating_add(1)),
            symbol_slots: Vec::with_capacity((slots / 8).saturating_add(1)),
            pending: true,
        })
    }

    /// Go `node.Symbol()` of node `index` (`NodeId::index()`).
    #[inline]
    fn symbol(&self, index: usize) -> SymbolId {
        self.records.symbol(index)
    }

    /// Go `node.DeclarationData().Symbol = symbol`. A nil symbol latches an
    /// internal error and writes nothing: a slot that went from a symbol
    /// back to nil and on to a new one would be listed twice and move twice.
    #[inline]
    fn set_symbol(&mut self, index: usize, symbol: SymbolId) {
        if symbol.is_nil() {
            self.ast.fail("binder wrote a nil symbol");
            return;
        }
        let Ok(slot) = u32::try_from(index) else {
            self.ast
                .fail(format!("binder symbol on slot {index}, past the slot ids"));
            return;
        };
        if self.records.set_symbol(index, symbol) {
            self.symbol_slots.push(slot);
        }
    }

    /// The parser flags of slot `index`; none past the slots, which
    /// `records` latches on its own read of the slot.
    #[inline]
    fn parser_flags_of(&self, index: usize) -> NodeFlags {
        self.parser_flags
            .get(index)
            .copied()
            .unwrap_or(NodeFlags::NONE)
    }

    /// The extras entry `entry` that the record of node `index` names, or
    /// `None`, with an internal error latched, when there is none.
    fn extra_entry_mut(&mut self, index: usize, entry: usize) -> Option<&mut NodeBindExtra> {
        let extra = self.extras.get_mut(entry);
        if extra.is_none() {
            self.ast.fail(format!(
                "binder extras entry {entry} of slot {index}, past the entries"
            ));
        }
        extra
    }

    /// The extras entry of node `index`, or `None` for a node with none
    /// (and, with an internal error latched, for a record that names an
    /// entry past the entries).
    #[inline]
    fn extra(&self, index: usize) -> Option<&NodeBindExtra> {
        let entry = extra_index(self.records.bind_word(index))?;
        let extra = self.extras.get(entry);
        if extra.is_none() {
            self.ast.fail(format!(
                "binder extras entry {entry} of slot {index}, past the entries"
            ));
        }
        extra
    }

    /// Runs `write` on the extras entry of node `index`, made with the
    /// flow node of its record on first use. A nil value (`nil`) makes no
    /// entry: R214 made one only for a node with a field that is not nil.
    fn write_extra(&mut self, index: usize, nil: bool, write: impl FnOnce(&mut NodeBindExtra)) {
        let word = self.records.bind_word(index);
        let entry = match extra_index(word) {
            Some(entry) => entry,
            None if nil => return,
            None => {
                let entry = self.extras.len();
                // The record holds the index + 1 without `BIND_EXTRA`.
                let Some(extra) = entry
                    .checked_add(1)
                    .and_then(|extra| u32::try_from(extra).ok())
                    .filter(|extra| extra & crate::ast::BIND_EXTRA == 0)
                else {
                    self.ast.fail("binder extras past the record's index bits");
                    return;
                };
                self.extras.push(NodeBindExtra {
                    flow_node: flow_of_word(self.file, word),
                    ..NodeBindExtra::NONE
                });
                self.records
                    .set_bind_word(index, crate::ast::BIND_EXTRA | extra);
                entry
            }
        };
        if let Some(extra) = self.extra_entry_mut(index, entry) {
            write(extra);
        }
    }

    /// Go `node.FlowNodeData().FlowNode = flow` for node `index`.
    #[inline]
    pub fn set_flow_node(&mut self, index: usize, flow: FlowNodeId) {
        let file = self.file;
        self.ast.debug_ensure(
            || flow.is_nil() || flow.file_index() == file,
            "flow node from another file",
        );
        let word = self.records.bind_word(index);
        if let Some(entry) = extra_index(word) {
            if let Some(extra) = self.extra_entry_mut(index, entry) {
                extra.flow_node = flow;
            }
        } else {
            // `bind_source_file_detached` checks the flow node count.
            let word = flow_word(flow);
            self.ast.debug_ensure(
                || word & crate::ast::BIND_EXTRA == 0,
                "flow node index in the record's extras bit",
            );
            self.records.set_bind_word(index, word);
        }
    }

    /// Moves the ids of a bind into a new arena to their place in the
    /// program arena (`BoundFile::remap`): the symbols of the records that
    /// got one, and the ids in the extras.
    fn remap(&mut self, offsets: ArenaOffsets) {
        self.records
            .map_symbols(&self.symbol_slots, |symbol| offsets.symbol(symbol));
        for extra in &mut self.extras {
            extra.local_symbol = offsets.symbol(extra.local_symbol);
            extra.locals = offsets.table(extra.locals);
        }
    }

    /// Ends the bind for the install: the records stay, and the extras go to
    /// the file's `FileNodeBind`.
    fn finish(mut self) -> Vec<NodeBindExtra> {
        self.pending = false;
        std::mem::take(&mut self.extras)
    }

    /// The compact form of the data: the data of each node read back from
    /// its record and extras entry. The
    /// added flags are the record flags that are not parser flags.
    fn compact(&self) -> NodeBindParts {
        let nodes = (0..self.records.len()).map(|index| {
            let (symbol, flags, word) = self.records.node_fields(index)?;
            let added_flags = flags.without(self.parser_flags_of(index));
            let data = match self.extra(index) {
                Some(extra) => NodeBindData {
                    symbol,
                    local_symbol: extra.local_symbol,
                    locals: extra.locals,
                    next_container: extra.next_container,
                    flow_node: extra.flow_node,
                    end_flow_node: extra.end_flow_node,
                    return_flow_node: extra.return_flow_node,
                    added_flags,
                },
                None => NodeBindData {
                    symbol,
                    flow_node: flow_of_word(self.file, word),
                    added_flags,
                    ..NodeBindData::default()
                },
            };
            (data != NodeBindData::default()).then_some(data)
        });
        NodeBindParts::new(nodes, self.records.len())
    }
}

/// The binder data of the nodes of one file as the bind hands it over
/// (`BoundFile`): the records that a live bind wrote, or the compact form,
/// which the install writes into the node records
/// (`ast::bind_store_records`). Only the lib bind snapshot made the compact
/// form until DEL-005 deleted it (`DEL-005-callerless.md`, ARC-007).
pub enum BoundNodes<'a> {
    Written(NodeBindRecords<'a>),
    Parts(NodeBindParts),
}

impl BoundNodes<'_> {
    /// The compact form (`NodeBindParts`).
    #[must_use]
    pub fn compact(&self) -> std::borrow::Cow<'_, NodeBindParts> {
        match self {
            BoundNodes::Written(nodes) => std::borrow::Cow::Owned(nodes.compact()),
            BoundNodes::Parts(parts) => std::borrow::Cow::Borrowed(parts),
        }
    }
}

/// The binder output of one file before it is stored in its `LoadedFile`.
pub struct BoundFile<'a> {
    pub file: Node,
    pub node_bind: BoundNodes<'a>,
    pub flow_nodes: Vec<FlowNode>,
    pub file_bind: FileBindData,
}

// Go: binder/binder.go:95 BindSourceFile
// Go: binder/binder.go:120 bindSourceFile
//
// PORT: `getBinder`/`putBinder` (a sync.Pool) are not needed. `symbols` is
// moved into the binder and moved back when binding ends. The binder writes
// the node records while it binds (`NodeBindRecords`), and the install stores
// the rest of its output in the file's `LoadedFile` `OnceCell`s (Go
// `file.BindOnce`).
/// Binds `file` into `symbols` and returns the output without storing it.
/// Each file binds into its own arena with this, then the symbols move into
/// the program arena (`BoundFile::remap`).
///
/// `None`, with an internal error latched and the node records as the parse
/// left them, for a file that is not published or is bound already, and for
/// a bind whose flow nodes do not fit a record's `bind` word. A bind that
/// meets `Bound::BindDepth` (D-072) gives its output: the budget holds the
/// limit, so the boundary publishes nothing that it reached.
///
/// SUBMILLI INTERVENTION (O-132): `call_sites` makes each call a flow node
/// (`submilli` mode, `Binder::note_call`); `pin` mode passes `false`; Go:
/// binder/binder.go:BindSourceFile
pub fn bind_source_file_detached<'a>(
    ast: &'a Ast,
    file: Node,
    symbols: &mut SymbolArena<'static>,
    call_sites: bool,
) -> Option<BoundFile<'a>> {
    let file_index = file.file_index();
    let Some(loaded_file) = crate::ast::try_loaded_file(ast, file_index) else {
        ast.fail(format!("bind of file {file_index}, which is not published"));
        return None;
    };
    let node_count = loaded_file.parser_flags.len();
    // PERF: U1 (e). A store file has counts from its slot kinds, made when
    // it was frozen, so the flow nodes grow with no copy. Capacity only:
    // the output does not change.
    let flow_nodes = match frozen_store_bind_estimate(ast, file_index) {
        Some(flow_nodes) => Vec::with_capacity(flow_nodes),
        None => Vec::new(),
    };
    // From here a drop resets the records of the file (`NodeBindRecords`).
    let node_bind = NodeBindRecords::start(ast, file_index, loaded_file)?;
    // PERF: bind D. About one symbol per 8 nodes and one table per 16 (lib
    // files have more), so the first arena chunk does not grow by doubling.
    // Capacity only.
    symbols.reserve_arena(
        (node_count / 8).saturating_add(1),
        (node_count / 16).saturating_add(1),
    );
    let file_symbols = std::mem::replace(symbols, SymbolArena::new_file(ast.names.table_key()));
    let mut b = Binder::new(ast, file, file_symbols, node_bind, flow_nodes);
    // SUBMILLI INTERVENTION (O-132): the calls are flow nodes where the
    // caller asks (`submilli` mode); Go: binder/binder.go:BindSourceFile
    b.call_sites = call_sites;
    b.unreachable_flow = b.new_flow_node(FlowFlags::UNREACHABLE);
    b.bind(file);
    b.bind_deferred_expando_assignments();
    b.file_bind.symbol_count = b.symbol_count;
    *symbols = std::mem::replace(&mut b.symbols, SymbolArena::new_file(ast.names.table_key()));
    let Binder {
        node_bind,
        file_bind,
        flow_nodes,
        ..
    } = b;
    // A record's `bind` word holds the low half of a flow node id, without
    // `BIND_EXTRA` (R214 checked each record at the install).
    let flow_ids_fit =
        u32::try_from(flow_nodes.len()).is_ok_and(|count| count < crate::ast::BIND_EXTRA);
    if !flow_ids_fit {
        ast.fail(format!("too many flow nodes in file {file_index}"));
        return None;
    }
    Some(BoundFile {
        file,
        node_bind: BoundNodes::Written(node_bind),
        flow_nodes,
        file_bind,
    })
}

impl BoundFile<'_> {
    /// Stores the output in the file's `LoadedFile` `OnceCell`s (Go
    /// `file.BindOnce`). A live bind wrote the node records already
    /// (`NodeBindRecords`), so this moves its extras into the
    /// `FileNodeBind` of the file. A compact bind writes the symbol, the
    /// flow node and the added flags of each node into its record here
    /// (`ast::bind_store_records`). The ids must be program ids already
    /// (`remap`).
    ///
    /// A file that is not published, or is bound already, keeps what it has,
    /// with an internal error latched.
    pub fn install(self, ast: &Ast) {
        let file = self.file.file_index();
        let Some(loaded_file) = crate::ast::try_loaded_file(ast, file) else {
            ast.fail(format!("install of file {file}, which is not published"));
            return;
        };
        if loaded_file.node_bind.get().is_some() {
            ast.fail(format!("install of file {file}, which is bound already"));
            return;
        }
        let extras = match self.node_bind {
            BoundNodes::Written(nodes) => nodes.finish(),
            BoundNodes::Parts(parts) => crate::ast::bind_store_records(
                ast,
                file,
                parts
                    .nodes()
                    .map(|(index, entry, data)| (index, entry, Some(data), data.flow_node)),
            ),
        };
        let installed = loaded_file.node_bind.set(FileNodeBind::new(extras)).is_ok()
            && loaded_file.flow_nodes.set(self.flow_nodes).is_ok()
            && loaded_file.file_bind.set(self.file_bind).is_ok();
        if !installed {
            ast.fail(format!("install of file {file}, which is bound already"));
        }
    }

    /// Moves the symbol and table ids of a file that was bound into its own
    /// arena to their place in the program arena (see
    /// `SymbolArena::append_file_arena`).
    pub fn remap(&mut self, offsets: ArenaOffsets) {
        match &mut self.node_bind {
            BoundNodes::Written(nodes) => nodes.remap(offsets),
            BoundNodes::Parts(parts) => {
                for data in parts.entries_mut() {
                    data.symbol = offsets.symbol(data.symbol);
                    data.local_symbol = offsets.symbol(data.local_symbol);
                    data.locals = offsets.table(data.locals);
                }
            }
        }
        let file_bind = &mut self.file_bind;
        file_bind.global_exports = offsets.table(file_bind.global_exports);
        for module in &mut file_bind.pattern_ambient_modules {
            module.symbol = offsets.symbol(module.symbol);
        }
    }
}

/// Rust-only accessors for data Go stores on nodes, symbols and flow nodes.
impl<'a> Binder<'a> {
    /// The binder of `file` (`Node::file_index` `file_index`) with its
    /// arena, records and flow node storage, and every other field at its
    /// zero value.
    fn new(
        ast: &'a Ast,
        file: Node,
        symbols: SymbolArena<'static>,
        node_bind: NodeBindRecords<'a>,
        flow_nodes: Vec<FlowNode>,
    ) -> Self {
        let file_index = file.file_index();
        Self {
            ast,
            file,
            unreachable_flow: Default::default(),
            container: Default::default(),
            this_container: Default::default(),
            block_scope_container: Default::default(),
            last_container: Default::default(),
            current_flow: Default::default(),
            current_break_target: Default::default(),
            current_continue_target: Default::default(),
            current_return_target: Default::default(),
            current_true_target: Default::default(),
            current_false_target: Default::default(),
            current_exception_target: Default::default(),
            pre_switch_case_flow: Default::default(),
            active_label_list: Default::default(),
            emit_flags: Default::default(),
            seen_this_keyword: Default::default(),
            has_explicit_return: Default::default(),
            has_flow_effects: Default::default(),
            in_assignment_pattern: Default::default(),
            seen_parse_error: Default::default(),
            symbol_count: Default::default(),
            not_const_enum_only_modules: Default::default(),
            private_name_class_set: Default::default(),
            symbols,
            flow_nodes,
            expando_assignments: Default::default(),
            file_index,
            node_bind,
            file_bind: Default::default(),
            frozen_ids: frozen_store_ids(ast, file_index),
            binary_frames: Default::default(),
            bind_depth: 0,
            no_flow_node: FlowNode::default(),
            call_sites: false,
            // SUBMILLI INTERVENTION (O-206): none; Go: binder/binder.go:Binder
            present_value: None,
            noted_calls: 0,
            call_steps: FxHashMap::default(),
            label_bases: FxHashMap::default(),
            case_writes: CaseWrites::default(),
            // SUBMILLI INTERVENTION (O-196): not asked yet; Go:
            // binder/binder.go:Binder
            catch_names: None,
        }
    }
    /// Go `symbol` field reads: `self.sym(s).flags`.
    pub fn sym(&self, symbol: SymbolId) -> &Symbol {
        self.symbols.sym(symbol)
    }

    /// Go `symbol` field writes: `self.sym_mut(s).flags |= ...`.
    pub fn sym_mut(&mut self, symbol: SymbolId) -> &mut Symbol {
        self.symbols.sym_mut(symbol)
    }

    /// `NodeId::index()` of `node`, a node of the file being bound.
    #[inline]
    fn bind_index(&self, node: Node) -> usize {
        self.ast
            .debug_ensure(|| node.is_some(), "nil node dereference");
        self.debug_ensure_of_file(node);
        node.node_id().index()
    }

    /// The port's debug check that `node` is a node of the file being bound.
    #[inline]
    fn debug_ensure_of_file(&self, node: Node) {
        let file_index = self.file_index;
        self.ast
            .debug_ensure(|| node.file_index() == file_index, "node from another file");
    }

    /// Go `node.Symbol()` while binding.
    #[inline]
    pub fn node_symbol(&self, node: Node) -> SymbolId {
        self.node_bind.symbol(self.bind_index(node))
    }

    /// Go `node.DeclarationData().Symbol = symbol`.
    #[inline]
    pub fn set_node_symbol(&mut self, node: Node, symbol: SymbolId) {
        let index = self.bind_index(node);
        self.node_bind.set_symbol(index, symbol);
    }

    /// Go `node.LocalSymbol()` while binding.
    pub fn node_local_symbol(&self, node: Node) -> SymbolId {
        let index = self.bind_index(node);
        self.node_bind
            .extra(index)
            .map_or(SymbolId::NIL, |extra| extra.local_symbol)
    }

    /// Go `node.ExportableData().LocalSymbol = symbol`.
    pub fn set_node_local_symbol(&mut self, node: Node, symbol: SymbolId) {
        let index = self.bind_index(node);
        self.node_bind
            .write_extra(index, symbol.is_nil(), |extra| extra.local_symbol = symbol);
    }

    /// Go `node.Locals()` while binding (nil when not created).
    pub fn node_locals(&self, node: Node) -> SymbolTable {
        let index = self.bind_index(node);
        self.node_bind
            .extra(index)
            .map_or(SymbolTable::NIL, |extra| extra.locals)
    }

    /// Go `node.LocalsContainerData().Locals = locals`.
    pub fn set_node_locals(&mut self, node: Node, locals: SymbolTable) {
        // U1 (d): `Node::locals` reads nil for other kinds.
        self.ast.debug_ensure(
            || is_locals_container(self.ast, node),
            "locals on a node that is no locals container",
        );
        let index = self.bind_index(node);
        self.node_bind
            .write_extra(index, locals.is_nil(), |extra| extra.locals = locals);
    }

    /// Go `ast.GetLocals(container)`: creates the locals table on first use.
    pub fn get_locals(&mut self, container: Node) -> SymbolTable {
        let locals = self.node_locals(container);
        if locals.is_some() {
            return locals;
        }
        let locals = self
            .symbols
            .new_table_with_capacity(locals_size_hint(self.ast, container));
        self.set_node_locals(container, locals);
        locals
    }

    /// Go `LocalsContainerData().NextContainer = next`.
    pub fn set_next_container(&mut self, container: Node, next: Node) {
        let index = self.bind_index(container);
        self.node_bind
            .write_extra(index, next.is_nil(), |extra| extra.next_container = next);
    }

    /// Go `bodyData.EndFlowNode = flow` of a function-like or module node.
    pub fn set_end_flow_node(&mut self, node: Node, flow: FlowNodeId) {
        let index = self.bind_index(node);
        self.node_bind
            .write_extra(index, flow.is_nil(), |extra| extra.end_flow_node = flow);
    }

    /// Go `ReturnFlowNode = flow` of a constructor, function or class
    /// static block (`set_return_flow_node` checks the kind).
    pub fn set_node_return_flow_node(&mut self, node: Node, flow: FlowNodeId) {
        let index = self.bind_index(node);
        self.node_bind
            .write_extra(index, flow.is_nil(), |extra| extra.return_flow_node = flow);
    }

    /// Go `ast.GetMembers(symbol)` where `symbol` is the symbol of
    /// `container`. A new table is sized for the members of `container`.
    pub fn get_container_members(&mut self, container: Node, symbol: SymbolId) -> SymbolTable {
        let members = self.symbols.sym(symbol).members;
        if members.is_some() {
            return members;
        }
        let members = self
            .symbols
            .new_table_with_capacity(members_size_hint(self.ast, container));
        self.symbols.sym_mut(symbol).members = members;
        members
    }

    /// Go `ast.GetExports(symbol)` where `symbol` is the symbol of
    /// `container`. A new table is sized for the exports of `container`.
    pub fn get_container_exports(&mut self, container: Node, symbol: SymbolId) -> SymbolTable {
        let exports = self.symbols.sym(symbol).exports;
        if exports.is_some() {
            return exports;
        }
        let exports = self
            .symbols
            .new_table_with_capacity(exports_size_hint(self.ast, container));
        self.symbols.sym_mut(symbol).exports = exports;
        exports
    }

    /// Go `ast.GetSymbolTable(&b.file.GlobalExports)`.
    pub fn get_global_exports(&mut self) -> SymbolTable {
        if self.file_bind.global_exports.is_nil() {
            self.file_bind.global_exports = self.symbols.new_table();
        }
        self.file_bind.global_exports
    }

    /// Go `node.Flags` while binding: parser flags plus the flags that the
    /// binder added so far, from the node record (`NodeBindRecords`).
    #[inline]
    pub fn node_flags(&self, node: Node) -> NodeFlags {
        self.debug_ensure_of_file(node);
        self.node_bind.records.flags(node.node_id().index())
    }

    /// Go `node.AsBinaryExpression()` of BinaryExpression `node` of `file`,
    /// with its fields read once (`BinaryView`).
    // The view reads the child ids of the bound file (`frozen_ids`), so a
    // node of another file would give wrong ids with no panic. The check
    // stays in release builds: one compare per binary expression, with no
    // measurable cost (followups25). A node of another file latches an
    // internal error and is read without the file's ids.
    #[inline]
    pub fn binary_view(&self, node: Node) -> BinaryView {
        if node.file_index() != self.file_index {
            self.ast.fail("binary_view: node from another file");
            return BinaryView::new(self.ast, node);
        }
        BinaryView::with_ids(self.ast, node, self.frozen_ids)
    }

    /// Go `node.Flags |= flags`. `flags` must be in `BINDER_ADDED_FLAGS`.
    #[inline]
    pub fn add_node_flags(&mut self, node: Node, flags: NodeFlags) {
        let index = self.bind_index(node);
        self.node_bind.records.add_flags(index, flags);
    }

    /// Go `node.Flags &^= flags`.
    ///
    /// PORT: only binder-added bits are cleared: a parser flag stays, so the
    /// reset of a bind that is not installed (`BindRecords::reset`) gives
    /// the parse state back. This clears what Go clears: Go clears
    /// ExportContext on a SourceFile or ModuleDeclaration (binder.go:893),
    /// ReachabilityAndEmitFlags and ContainsThis on a control flow container
    /// (:1554) and ContainsThis on an interface (:1600). The parser sets
    /// none of these bits on those nodes. Of these bits it sets only
    /// IdentifierIsInJSDocNamespace (the HasAsyncFunctions bit), on an
    /// Identifier (parser/jsdoc.go:1013), which is never a container.
    pub fn remove_node_flags(&mut self, node: Node, flags: NodeFlags) {
        let index = self.bind_index(node);
        let parser_flags = self.node_bind.parser_flags_of(index);
        self.ast.debug_ensure(
            || !flags.intersects(parser_flags),
            "binder clears parser flags",
        );
        self.node_bind
            .records
            .clear_flags(index, flags.without(parser_flags));
    }

    /// The index in `flow_nodes` of `flow`, an id of a flow node of the
    /// file: `None` for nil (Go's nil dereference) and for an id of another
    /// file.
    #[inline]
    fn flow_index(&self, flow: FlowNodeId) -> Option<usize> {
        if flow.file_index() != self.file_index {
            return None;
        }
        // `FlowNodeId::local_index`, which a low half of 0 (nil) would
        // underflow.
        usize::try_from(flow_word(flow)).ok()?.checked_sub(1)
    }

    /// Go `*ast.FlowNode` field reads. A flow id that names no flow node of
    /// the file (Go's nil dereference) reads `no_flow_node`, with an internal
    /// error latched.
    pub fn flow(&self, flow: FlowNodeId) -> &FlowNode {
        match self
            .flow_index(flow)
            .and_then(|index| self.flow_nodes.get(index))
        {
            Some(node) => node,
            None => {
                self.ast.fail(format!(
                    "binder read of flow node {:#x}, no flow node of the file",
                    flow.0
                ));
                &self.no_flow_node
            }
        }
    }

    /// Go `*ast.FlowNode` field writes. A flow id that names no flow node of
    /// the file writes `no_flow_node`, made empty first, with an internal
    /// error latched.
    pub fn flow_mut(&mut self, flow: FlowNodeId) -> &mut FlowNode {
        let index = self.flow_index(flow);
        match index.and_then(|index| self.flow_nodes.get_mut(index)) {
            Some(node) => node,
            None => {
                self.ast.fail(format!(
                    "binder write of flow node {:#x}, no flow node of the file",
                    flow.0
                ));
                self.no_flow_node = FlowNode::default();
                &mut self.no_flow_node
            }
        }
    }

    /// Go `b.file.IsDeclarationFile`.
    pub fn file_is_declaration_file(&self) -> bool {
        with_source_file_info(self.ast, self.file, |info| info.is_declaration_file)
    }
}

// PERF: size hints for a new members, exports or locals table of a
// container, from its member or statement count, so that filling the table
// does not grow it or rebuild its index. A hint only sizes the table: entry
// order does not change. 0 gives an unsized table.

/// About the number of members of `container`.
fn members_size_hint(ast: &Ast, container: Node) -> usize {
    match container.kind(ast) {
        SyntaxKind::ClassDeclaration
        | SyntaxKind::ClassExpression
        | SyntaxKind::InterfaceDeclaration
        | SyntaxKind::TypeLiteral => container.members(ast).len(),
        SyntaxKind::ObjectLiteralExpression => container.properties(ast).len(),
        _ => 0,
    }
}

/// About the number of exports of `container`.
fn exports_size_hint(ast: &Ast, container: Node) -> usize {
    match container.kind(ast) {
        SyntaxKind::EnumDeclaration => container.members(ast).len(),
        _ => statement_count_hint(ast, container),
    }
}

/// About the number of locals of `container`.
fn locals_size_hint(ast: &Ast, container: Node) -> usize {
    statement_count_hint(ast, container)
}

/// The statement count of a source file or of a namespace body, else 0.
fn statement_count_hint(ast: &Ast, container: Node) -> usize {
    match container.kind(ast) {
        SyntaxKind::SourceFile => container.statements(ast).len(),
        SyntaxKind::ModuleDeclaration => {
            let body = container.body(ast);
            if body.is_some() && body.kind(ast) == SyntaxKind::ModuleBlock {
                body.statements(ast).len()
            } else {
                0
            }
        }
        _ => 0,
    }
}

// ---------------------------------------------------------------------------
// Module-private access helpers (not Go functions).
// ---------------------------------------------------------------------------

/// Go `node.Flags` during binding: parser flags plus the flags the binder added so far.
#[inline]
pub(crate) fn node_flags(b: &Binder, node: Node) -> NodeFlags {
    b.node_flags(node)
}

/// `Binder::flow`.
pub(crate) fn flow_data<'b>(b: &'b Binder<'_>, flow: FlowNodeId) -> &'b FlowNode {
    b.flow(flow)
}

/// `Binder::flow_mut`.
pub(crate) fn flow_data_mut<'b>(b: &'b mut Binder<'_>, flow: FlowNodeId) -> &'b mut FlowNode {
    b.flow_mut(flow)
}

/// Go `ast.GetExports(symbol)`: creates the table on first use.
pub(crate) fn binder_get_exports(b: &mut Binder, symbol: SymbolId) -> SymbolTable {
    let exports = b.symbols.sym(symbol).exports;
    if exports.is_some() {
        return exports;
    }
    let table = b.symbols.new_table();
    b.symbols.sym_mut(symbol).exports = table;
    table
}

/// Go `ast.GetMembers(symbol)`: creates the table on first use.
pub(crate) fn binder_get_members(b: &mut Binder, symbol: SymbolId) -> SymbolTable {
    let members = b.symbols.sym(symbol).members;
    if members.is_some() {
        return members;
    }
    let table = b.symbols.new_table();
    b.symbols.sym_mut(symbol).members = table;
    table
}

/// Go `ast.GetLocals(container)`: creates the table on first use.
// PERF: `Binder::get_locals` sizes a new table for the container.
pub(crate) fn binder_get_locals(b: &mut Binder, container: Node) -> SymbolTable {
    b.get_locals(container)
}

/// Go `node.BodyData() != nil`: kinds that embed `ast.BodyBase`.
pub(crate) fn has_body_data(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::FunctionDeclaration
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::Constructor
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::ModuleDeclaration
    )
}

impl<'a> Binder<'a> {
    // Go: binder/binder.go:2728 errorOnNode
    pub fn error_on_node(
        &mut self,
        node: Node,
        message: &'static crate::diagnostics::Message,
        args: Vec<String>,
    ) {
        let diagnostic = self.create_diagnostic_for_node(node, message, args);
        self.add_diagnostic(diagnostic);
    }

    // Go: binder/binder.go:2732 errorOnFirstToken
    pub fn error_on_first_token(
        &mut self,
        node: Node,
        message: &'static crate::diagnostics::Message,
        args: Vec<String>,
    ) {
        let span = get_range_of_token_at_position(self.ast, self.file, node.pos(self.ast));
        self.add_diagnostic(new_diagnostic(self.file, span, message, args));
    }

    // Go: binder/binder.go:2740 createDiagnosticForNode
    // Inside the binder, we may create a diagnostic for an as-yet unbound node (with potentially no parent pointers, implying no accessible source file)
    // If so, the node _must_ be in the current file (as that's the only way anything could have traversed to it to yield it as the error node)
    // This version of `createDiagnosticForNode` uses the binder's context to account for this, and always yields correct diagnostics even in these situations.
    pub fn create_diagnostic_for_node(
        &mut self,
        node: Node,
        message: &'static crate::diagnostics::Message,
        args: Vec<String>,
    ) -> Diagnostic {
        new_diagnostic(
            self.file,
            get_error_range_for_node(self.ast, self.file, node),
            message,
            args,
        )
    }

    // Go: binder/binder.go:2744 addDiagnostic
    pub fn add_diagnostic(&mut self, diagnostic: Diagnostic) {
        self.file_bind.bind_diagnostics.push(diagnostic);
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
    use submilli_tsc_syntax::ast::publish_parsed_text;

    use super::*;
    use crate::ast::{FileText, failure_message};

    /// Runs `test` on a binder of a published `/a.ts` holding `text`, before
    /// its bind, with the unreachable flow node made.
    fn with_binder(text: &str, test: impl FnOnce(&Ast, &mut Binder<'_>)) {
        let ast = &Ast::for_tests();
        let file = publish_parsed_text(ast, "/a.ts", FileText::new(text.to_string())).unwrap();
        let loaded_file = crate::ast::try_loaded_file(ast, file.file_index()).unwrap();
        let node_bind = NodeBindRecords::start(ast, file.file_index(), loaded_file).unwrap();
        let symbols = SymbolArena::new_file(ast.names.table_key());
        let mut b = Binder::new(ast, file, symbols, node_bind, Vec::new());
        b.unreachable_flow = b.new_flow_node(FlowFlags::UNREACHABLE);
        assert_eq!(ast.budget().failure(), None);
        test(ast, &mut b);
    }

    // A flow id that names no flow node of the file (nil, past the flow nodes,
    // another file's) reads and writes `no_flow_node`, with an internal error
    // latched, and no flow node of the file changes.
    #[test]
    fn a_flow_id_of_no_flow_node_latches() {
        with_binder("x;\n", |ast, b| {
            assert_eq!(b.flow(FlowNodeId::NIL).flags, FlowFlags::default());
            assert!(
                failure_message(ast)
                    .unwrap()
                    .contains("no flow node of the file")
            );
        });
        for flow in [
            FlowNodeId::new(0, 5),
            FlowNodeId::new(7, 0),
            FlowNodeId::NIL,
        ] {
            with_binder("x;\n", |ast, b| {
                b.flow_mut(flow).flags = FlowFlags::REFERENCED;
                assert_eq!(b.flow_nodes.len(), 1);
                assert_eq!(b.flow_nodes[0].flags, FlowFlags::UNREACHABLE);
                assert!(failure_message(ast).is_some(), "{flow:?}");
            });
        }
    }

    // The binder never writes a nil symbol: the write latches and the record
    // keeps its symbol.
    #[test]
    fn a_nil_symbol_is_not_written() {
        with_binder("function f() {}\n", |ast, b| {
            let function = b.file.statements(ast).get(0);
            let symbol = b.new_symbol(SymbolFlags::FUNCTION, Name::INTERNAL_TYPE);
            b.set_node_symbol(function, symbol);
            assert_eq!(failure_message(ast), None);
            b.set_node_symbol(function, SymbolId::NIL);
            assert_eq!(b.node_symbol(function), symbol);
            assert_eq!(b.node_bind.symbol_slots.len(), 1);
            assert!(failure_message(ast).unwrap().contains("nil symbol"));
        });
    }

    // A record that names an extras entry past the entries reads none and
    // writes nothing, with an internal error latched.
    #[test]
    fn an_extras_index_past_the_entries_latches() {
        with_binder("function f() {}\n", |ast, b| {
            let function = b.file.statements(ast).get(0);
            let index = function.node_id().index();
            b.node_bind
                .records
                .set_bind_word(index, crate::ast::BIND_EXTRA | 5);
            assert_eq!(b.node_locals(function), SymbolTable::NIL);
            assert!(failure_message(ast).unwrap().contains("past the entries"));
            b.set_end_flow_node(function, b.unreachable_flow);
            assert!(b.node_bind.extras.is_empty());
        });
    }
}
