//! `Binder` and its per-file state: node bind records, the bound file and its
//! install, field reads and writes, size hints and diagnostics. How nodes are
//! visited is `binder/tree_walk.rs`.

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
    pub active_label_list: Option<Rc<RefCell<ActiveLabel>>>,
    pub emit_flags: NodeFlags,
    pub seen_this_keyword: bool,
    pub has_explicit_return: bool,
    pub has_flow_effects: bool,
    pub in_assignment_pattern: bool,
    pub seen_parse_error: bool,
    pub symbol_count: i32,
    pub not_const_enum_only_modules: FxHashSet<SymbolId>,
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
}

// Go: binder/binder.go:84 ActiveLabel
#[derive(Clone, Debug, Default)]
pub struct ActiveLabel {
    pub next: Option<Rc<RefCell<ActiveLabel>>>,
    pub break_target: FlowNodeId,
    pub continue_target: FlowNodeId,
    pub name: String,
    pub referenced: bool,
}

impl ActiveLabel {
    // Go: binder/binder.go:92 BreakTarget
    pub fn break_target_exported(&self) -> FlowNodeId {
        self.break_target
    }

    // Go: binder/binder.go:93 ContinueTarget
    pub fn continue_target_exported(&self) -> FlowNodeId {
        self.continue_target
    }
}

impl FlowNode {
    /// Go `flow.Node.AsFlowSwitchClauseData()`.
    pub fn as_flow_switch_clause_data(&self) -> FlowSwitchClauseData {
        assert!(
            self.flags.intersects(FlowFlags::SWITCH_CLAUSE),
            "not a switch clause flow node"
        );
        FlowSwitchClauseData {
            switch_statement: self.node,
            clause_start: self.antecedents[0].0 as u32 as i32,
            clause_end: self.antecedents[1].0 as u32 as i32,
        }
    }

    /// Go `flow.Node.AsFlowReduceLabelData()`.
    pub fn as_flow_reduce_label_data(&self) -> FlowReduceLabelData {
        assert!(
            self.flags.intersects(FlowFlags::REDUCE_LABEL),
            "not a reduce label flow node"
        );
        FlowReduceLabelData {
            target: self.antecedents[0],
            antecedents: self.antecedents[1..].to_vec(),
        }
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
/// (`BindRecords::reset`): a panic in the bind. A later bind of the file
/// then finds the records as the parse left them.
// PERF: bindonce2. R214 kept this data in two zeroed u32 per node and a
// 48-byte entry per node with data (`NodeBindBuilder`), and the install
// walked every slot to write the records: 7.1% of VS Code st bind cycles
// (perfscan5).
pub struct NodeBindRecords<'a> {
    file: usize,
    records: crate::ast::BindRecords<'a>,
    /// The parser flags of the file (`LoadedFile::parser_flags`), which
    /// `remove_node_flags` and the reset keep.
    parser_flags: &'a [NodeFlags],
    extras: Vec<NodeBindExtra>,
    symbol_slots: Vec<u32>,
    /// True from the start of the bind to the install.
    pending: bool,
}

impl Default for NodeBindRecords<'_> {
    fn default() -> Self {
        NodeBindRecords {
            file: 0,
            records: crate::ast::BindRecords::default(),
            parser_flags: &[],
            extras: Vec::new(),
            symbol_slots: Vec::new(),
            pending: false,
        }
    }
}

impl Drop for NodeBindRecords<'_> {
    fn drop(&mut self) {
        if self.pending {
            self.records.reset(self.parser_flags);
        }
    }
}

impl<'a> NodeBindRecords<'a> {
    /// The records of published file `file`, whose parser flags are
    /// `parser_flags`, for a bind. Panics when the file has binder output:
    /// the bind would write over it.
    fn start(ast: &'a Ast, file: usize, parser_flags: &'a [NodeFlags]) -> Self {
        assert!(
            crate::ast::loaded_file(ast, file).node_bind.get().is_none(),
            "file already bound"
        );
        let records = crate::ast::bind_records(ast, file);
        debug_assert_eq!(records.len(), parser_flags.len());
        let slots = records.len();
        NodeBindRecords {
            file,
            records,
            parser_flags,
            // About one node in 16 has extras (locals containers, exported
            // declarations, function-like nodes) and one in 8 a symbol, so
            // the lists do not grow by doubling. Capacity only.
            extras: Vec::with_capacity(slots / 16 + 1),
            symbol_slots: Vec::with_capacity(slots / 8 + 1),
            pending: true,
        }
    }

    /// Go `node.Symbol()` of node `index` (`NodeId::index()`).
    #[inline]
    fn symbol(&self, index: usize) -> SymbolId {
        self.records.symbol(index)
    }

    /// Go `node.DeclarationData().Symbol = symbol`.
    #[inline]
    fn set_symbol(&mut self, index: usize, symbol: SymbolId) {
        // A slot that went from a symbol back to nil and on to a new one
        // would be listed twice and move twice. The binder never writes nil.
        assert!(symbol.is_some(), "binder wrote a nil symbol");
        if self.records.set_symbol(index, symbol) {
            self.symbol_slots
                .push(u32::try_from(index).expect("slot index"));
        }
    }

    /// The extras entry of node `index`, or `None` for a node with none.
    #[inline]
    fn extra(&self, index: usize) -> Option<&NodeBindExtra> {
        let word = self.records.bind_word(index);
        (word & crate::ast::BIND_EXTRA != 0)
            .then(|| &self.extras[(word & !crate::ast::BIND_EXTRA) as usize - 1])
    }

    /// Runs `write` on the extras entry of node `index`, made with the
    /// flow node of its record on first use. A nil value (`nil`) makes no
    /// entry: R214 made one only for a node with a field that is not nil.
    fn write_extra(&mut self, index: usize, nil: bool, write: impl FnOnce(&mut NodeBindExtra)) {
        let word = self.records.bind_word(index);
        let entry = if word & crate::ast::BIND_EXTRA != 0 {
            (word & !crate::ast::BIND_EXTRA) as usize - 1
        } else if nil {
            return;
        } else {
            let flow_node = if word == 0 {
                FlowNodeId::NIL
            } else {
                FlowNodeId(((self.file as u64) << 32) | u64::from(word))
            };
            self.extras.push(NodeBindExtra {
                flow_node,
                ..NodeBindExtra::NONE
            });
            let extra = u32::try_from(self.extras.len()).expect("binder extras");
            assert_eq!(extra & crate::ast::BIND_EXTRA, 0, "binder extras");
            self.records
                .set_bind_word(index, crate::ast::BIND_EXTRA | extra);
            self.extras.len() - 1
        };
        write(&mut self.extras[entry]);
    }

    /// Go `node.FlowNodeData().FlowNode = flow` for node `index`.
    #[inline]
    pub fn set_flow_node(&mut self, index: usize, flow: FlowNodeId) {
        debug_assert!(
            flow.is_nil() || flow.file_index() == self.file,
            "flow node from another file"
        );
        let word = self.records.bind_word(index);
        if word & crate::ast::BIND_EXTRA != 0 {
            self.extras[(word & !crate::ast::BIND_EXTRA) as usize - 1].flow_node = flow;
        } else {
            // `bind_source_file_detached` checks the flow node count.
            debug_assert_eq!(flow.0 as u32 & crate::ast::BIND_EXTRA, 0);
            self.records.set_bind_word(index, flow.0 as u32);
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
        let flow_file = (self.file as u64) << 32;
        let nodes = (0..self.records.len()).map(|index| {
            let (symbol, flags, word) = self.records.node_fields(index)?;
            let added_flags = flags.without(self.parser_flags[index]);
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
                    flow_node: if word == 0 {
                        FlowNodeId::NIL
                    } else {
                        FlowNodeId(flow_file | u64::from(word))
                    },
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
pub fn bind_source_file_detached<'a>(
    ast: &'a Ast,
    file: Node,
    symbols: &mut SymbolArena<'static>,
) -> BoundFile<'a> {
    let file_index = file.file_index();
    let parser_flags = &crate::ast::loaded_file(ast, file_index).parser_flags[..];
    let node_count = parser_flags.len();
    // PERF: U1 (e). A store file has counts from its slot kinds, made when
    // it was frozen, so the flow nodes grow with no copy. Capacity only:
    // the output does not change.
    let flow_nodes = match frozen_store_bind_estimate(ast, file_index) {
        Some(flow_nodes) => Vec::with_capacity(flow_nodes),
        None => Vec::new(),
    };
    // From here a panic resets the records of the file (`NodeBindRecords`).
    let node_bind = NodeBindRecords::start(ast, file_index, parser_flags);
    // PERF: bind D. About one symbol per 8 nodes and one table per 16 (lib
    // files have more), so the first arena chunk does not grow by doubling.
    // Capacity only.
    symbols.reserve_arena(node_count / 8 + 1, node_count / 16 + 1);
    let mut b = Binder {
        file,
        file_index,
        symbols: std::mem::take(symbols),
        node_bind,
        flow_nodes,
        frozen_ids: frozen_store_ids(ast, file_index),
        ..Binder::new(ast)
    };
    b.unreachable_flow = b.new_flow_node(FlowFlags::UNREACHABLE);
    b.bind(file);
    b.bind_deferred_expando_assignments();
    b.file_bind.symbol_count = b.symbol_count;
    *symbols = std::mem::take(&mut b.symbols);
    let Binder {
        node_bind,
        file_bind,
        flow_nodes,
        ..
    } = b;
    // A record's `bind` word holds the low half of a flow node id, without
    // `BIND_EXTRA` (R214 checked each record at the install).
    assert!(
        flow_nodes.len() < crate::ast::BIND_EXTRA as usize,
        "too many flow nodes in file {file_index}"
    );
    BoundFile {
        file,
        node_bind: BoundNodes::Written(node_bind),
        flow_nodes,
        file_bind,
    }
}

impl BoundFile<'_> {
    /// Stores the output in the file's `LoadedFile` `OnceCell`s (Go
    /// `file.BindOnce`). A live bind wrote the node records already
    /// (`NodeBindRecords`), so this moves its extras into the
    /// `FileNodeBind` of the file. A compact bind writes the symbol, the
    /// flow node and the added flags of each node into its record here
    /// (`ast::bind_store_records`). The ids must be program ids already
    /// (`remap`).
    pub fn install(self, ast: &Ast) {
        let file = self.file.file_index();
        let loaded_file = crate::ast::loaded_file(ast, file);
        assert!(loaded_file.node_bind.get().is_none(), "file already bound");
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
        assert!(
            loaded_file.node_bind.set(FileNodeBind::new(extras)).is_ok(),
            "file already bound"
        );
        assert!(
            loaded_file.flow_nodes.set(self.flow_nodes).is_ok(),
            "file already bound"
        );
        assert!(
            loaded_file.file_bind.set(self.file_bind).is_ok(),
            "file already bound"
        );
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
    /// A binder with every field at its zero value.
    fn new(ast: &'a Ast) -> Self {
        Self {
            ast,
            file: Default::default(),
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
            symbols: Default::default(),
            flow_nodes: Default::default(),
            expando_assignments: Default::default(),
            file_index: Default::default(),
            node_bind: Default::default(),
            file_bind: Default::default(),
            frozen_ids: Default::default(),
            binary_frames: Default::default(),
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
        debug_assert!(node.is_some(), "nil node dereference");
        debug_assert_eq!(node.file_index(), self.file_index, "node from another file");
        node.node_id().index()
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
        debug_assert!(
            is_locals_container(self.ast, node),
            "locals on a {:?}",
            node.kind(self.ast)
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
        debug_assert_eq!(node.file_index(), self.file_index, "node from another file");
        self.node_bind.records.flags(node.node_id().index())
    }

    /// Go `node.AsBinaryExpression()` of BinaryExpression `node` of `file`,
    /// with its fields read once (`BinaryView`).
    // The view reads the child ids of the bound file (`frozen_ids`), so a
    // node of another file would give wrong ids with no panic. The check
    // stays in release builds: one compare per binary expression, with no
    // measurable cost (followups25).
    #[inline]
    pub fn binary_view(&self, node: Node) -> BinaryView {
        assert_eq!(node.file_index(), self.file_index, "node from another file");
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
        let parser_flags = self.node_bind.parser_flags[index];
        debug_assert!(
            !flags.intersects(parser_flags),
            "binder clears parser flags {:#x} of {:?}",
            (flags & parser_flags).bits(),
            node.kind(self.ast)
        );
        self.node_bind
            .records
            .clear_flags(index, flags.without(parser_flags));
    }

    /// Go `*ast.FlowNode` field reads.
    pub fn flow(&self, flow: FlowNodeId) -> &FlowNode {
        debug_assert!(flow.is_some(), "nil flow node dereference");
        debug_assert_eq!(
            flow.file_index(),
            self.file_index,
            "flow node from another file"
        );
        &self.flow_nodes[flow.local_index()]
    }

    /// Go `*ast.FlowNode` field writes.
    pub fn flow_mut(&mut self, flow: FlowNodeId) -> &mut FlowNode {
        debug_assert!(flow.is_some(), "nil flow node dereference");
        debug_assert_eq!(
            flow.file_index(),
            self.file_index,
            "flow node from another file"
        );
        &mut self.flow_nodes[flow.local_index()]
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The binder fields in the records of each slot of `file`.
    fn record_fields(ast: &Ast, file: usize) -> Vec<Option<(SymbolId, NodeFlags, u32)>> {
        let records = crate::ast::bind_records(ast, file);
        (0..records.len())
            .map(|index| records.node_fields(index))
            .collect()
    }

    /// bindonce2: the binder writes the node records while it binds. A bind
    /// that is not installed (a parallel bind that is dropped, or a panic)
    /// sets them back as the parse left them, so the serial bind after it
    /// gives the output of a first bind.
    #[test]
    fn a_bind_that_is_not_installed_resets_the_node_records() {
        let dir =
            std::env::temp_dir().join(format!("submilli_tsc_bindonce2_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("a.ts"),
            "export class C { x = 1; m() { return this.x; } }\n\
             export function f(a: number) { if (a) { return a; } }\n\
             namespace N { export const v = 1; }\n\
             outer: for (const i of [1]) { break outer; }\n\
             let y = f(1) ?? N.v;\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("tsconfig.json"),
            r#"{ "compilerOptions": { "noLib": true, "types": [] }, "files": ["a.ts"] }"#,
        )
        .unwrap();
        let config = dir.join("tsconfig.json");
        let program = crate::program::load_input(crate::frontend::compiler::test_config::input_of(
            &config.to_string_lossy(),
        ))
        .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
        let _ = std::fs::remove_dir_all(&dir);
        let ast = program.ast();
        let file = crate::program::source_files(&program)
            .into_iter()
            .find(|&file| source_file_info(ast, file).file_name.ends_with("/a.ts"))
            .expect("a.ts is in the program");
        let parsed = record_fields(ast, file.file_index());
        let bind = || bind_source_file_detached(ast, file, &mut SymbolArena::new_file());

        let first = bind();
        assert_ne!(
            record_fields(ast, file.file_index()),
            parsed,
            "the bind wrote no record"
        );
        let parts = first.node_bind.compact().into_owned();
        drop(first);
        assert_eq!(
            record_fields(ast, file.file_index()),
            parsed,
            "a dropped bind left its writes"
        );

        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _bound = bind();
            panic!("test: a bind panics after the bind");
        }));
        assert!(panicked.is_err());
        assert_eq!(
            record_fields(ast, file.file_index()),
            parsed,
            "a panicked bind left its writes"
        );

        let again = bind();
        assert!(
            again.node_bind.compact().parts() == parts.parts(),
            "a bind after the reset gives other data"
        );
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

pub(crate) fn flow_data<'b>(b: &'b Binder<'_>, flow: FlowNodeId) -> &'b FlowNode {
    debug_assert!(flow.is_some(), "nil flow node dereference");
    &b.flow_nodes[flow.local_index()]
}

pub(crate) fn flow_data_mut<'b>(b: &'b mut Binder<'_>, flow: FlowNodeId) -> &'b mut FlowNode {
    debug_assert!(flow.is_some(), "nil flow node dereference");
    &mut b.flow_nodes[flow.local_index()]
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
