//! Builds the flow graph: flow node constructors, labels, and the flow of each
//! statement and expression, with the explicit frames of binary expressions, and
//! the predicates that decide which expressions narrow. The narrowing itself is
//! the checker's (`checker/flow`).

use std::cell::Cell;

use crate::astdata::NodeData;
use crate::binder::work;
use crate::prelude::*;

impl<'a> Binder<'a> {
    // Go: binder/binder.go:454 newFlowNode
    pub fn new_flow_node(&mut self, flags: FlowFlags) -> FlowNodeId {
        let id = FlowNodeId::new(self.file_index, self.flow_nodes.len());
        self.flow_nodes.push(FlowNode {
            flags,
            ..FlowNode::default()
        });
        id
    }

    // Go: binder/binder.go:460 newFlowNodeEx
    pub fn new_flow_node_ex(
        &mut self,
        flags: FlowFlags,
        node: Node,
        antecedent: FlowNodeId,
    ) -> FlowNodeId {
        let result = self.new_flow_node(flags);
        let flow = self.flow_mut(result);
        flow.node = node;
        flow.antecedent = antecedent;
        result
    }

    // Go: binder/binder.go:467 createLoopLabel
    pub fn create_loop_label(&mut self) -> FlowNodeId {
        self.new_flow_node(FlowFlags::LOOP_LABEL)
    }

    // SUBMILLI INTERVENTION (O-130): in `submilli` mode (`call_sites`) the
    // label `label` of a loop has the statement `node` as its node, for the
    // note of a read the loop's finished analysis widens (row
    // `loop-incomplete-narrowing`); nothing in `pin` mode; Go:
    // binder/binder.go:createLoopLabel
    fn note_loop(&mut self, label: FlowNodeId, node: Node) {
        if self.call_sites {
            self.flow_mut(label).node = node;
        }
    }

    // Go: binder/binder.go:471 createBranchLabel
    pub fn create_branch_label(&mut self) -> FlowNodeId {
        self.new_flow_node(FlowFlags::BRANCH_LABEL)
    }

    // Go: binder/binder.go:475 createReduceLabel
    //
    // PORT: the Go `FlowReduceLabelData` node is stored in the flow node's
    // `antecedents` as `[target, antecedents...]`; see `FlowReduceLabelData`.
    pub fn create_reduce_label(
        &mut self,
        target: FlowNodeId,
        antecedents: &[FlowNodeId],
        antecedent: FlowNodeId,
    ) -> FlowNodeId {
        let result = self.new_flow_node_ex(FlowFlags::REDUCE_LABEL, Node::NIL, antecedent);
        let mut data = Vec::with_capacity(antecedents.len().saturating_add(1));
        data.push(target);
        data.extend_from_slice(antecedents);
        self.flow_mut(result).antecedents = data;
        result
    }

    // Go: binder/binder.go:479 createFlowCondition
    pub fn create_flow_condition(
        &mut self,
        flags: FlowFlags,
        antecedent: FlowNodeId,
        expression: Node,
    ) -> FlowNodeId {
        if self
            .flow(antecedent)
            .flags
            .intersects(FlowFlags::UNREACHABLE)
        {
            return antecedent;
        }
        if expression.is_nil() {
            if flags.intersects(FlowFlags::TRUE_CONDITION) {
                return antecedent;
            }
            return self.unreachable_flow;
        }
        if (expression.kind(self.ast) == SyntaxKind::TrueKeyword
            && flags.intersects(FlowFlags::FALSE_CONDITION)
            || expression.kind(self.ast) == SyntaxKind::FalseKeyword
                && flags.intersects(FlowFlags::TRUE_CONDITION))
            && !is_expression_of_optional_chain_root(self.ast, expression)
            && !is_nullish_coalesce(self.ast, expression.parent(self.ast))
        {
            return self.unreachable_flow;
        }
        // SUBMILLI INTERVENTION (O-43): in `submilli` mode (`call_sites`) a
        // test of what a cast in place holds (`typeof (v as { id?: unknown
        // }).id === "string"`), one by an order or a length (`i <
        // v.length`, `errors.length > 0`), and one of each member of an object
        // (`Object.values(v).every(…)`), is a flow node too, for the
        // layer's rule of a written type predicate (row `user-predicates`), in
        // a function that writes one; no other walk narrows by it, and `pin`
        // mode has none;
        // Go: binder/binder.go:createFlowCondition
        if !is_narrowing_expression(self.ast, expression)
            && !(self.call_sites
                && (tests_through_cast(self.ast, expression)
                    || is_condition_by_count(self.ast, expression)
                    || is_condition_of_each_member(self.ast, expression))
                && is_in_written_guard(self.ast, expression))
        {
            return antecedent;
        }
        self.set_flow_node_referenced(antecedent);
        self.new_flow_node_ex(flags, expression, antecedent)
    }

    // Go: binder/binder.go:499 createFlowMutation
    pub fn create_flow_mutation(
        &mut self,
        flags: FlowFlags,
        antecedent: FlowNodeId,
        node: Node,
    ) -> FlowNodeId {
        self.set_flow_node_referenced(antecedent);
        self.has_flow_effects = true;
        let result = self.new_flow_node_ex(flags, node, antecedent);
        if self.current_exception_target.is_some() {
            let target = self.current_exception_target;
            self.add_antecedent(target, result);
        }
        result
    }

    // Go: binder/binder.go:509 createFlowSwitchClause
    //
    // PORT: the Go `FlowSwitchClauseData` node is stored as `node` =
    // switch statement and `antecedents` = `[clause_start, clause_end]`
    // (raw values); see `FlowSwitchClauseData`.
    pub fn create_flow_switch_clause(
        &mut self,
        antecedent: FlowNodeId,
        switch_statement: Node,
        clause_start: i32,
        clause_end: i32,
    ) -> FlowNodeId {
        self.set_flow_node_referenced(antecedent);
        let result = self.new_flow_node_ex(FlowFlags::SWITCH_CLAUSE, switch_statement, antecedent);
        // The words that `FlowNode::as_flow_switch_clause_data` reads back.
        self.flow_mut(result).antecedents = vec![
            FlowNodeId(u64::from(clause_start.cast_unsigned())),
            FlowNodeId(u64::from(clause_end.cast_unsigned())),
        ];
        result
    }

    // Go: binder/binder.go:514 createFlowCall
    pub fn create_flow_call(&mut self, antecedent: FlowNodeId, node: Node) -> FlowNodeId {
        self.set_flow_node_referenced(antecedent);
        self.has_flow_effects = true;
        self.new_flow_node_ex(FlowFlags::CALL, node, antecedent)
    }

    // SUBMILLI INTERVENTION (O-132): in `submilli` mode each call (a call,
    // `new`, a tagged template, `super(...)`, not an immediately invoked
    // function, whose body is the flow itself) is a flow node where it
    // runs, after its operands: a branch label of the one antecedent with
    // `ran` as its node, which every walk passes as a label of one
    // antecedent, so the checker's walk can end there a narrowing that a
    // call may undo (`narrowing-across-own-calls`): the calls within
    // `ran`'s range ran there. (A call may throw after it assigned: the
    // start of a `catch` or `finally` block is a call node of the blocks
    // that may have thrown there, `bind_try_statement`.) Nothing where
    // there is no flow (an ambient context) or it is
    // unreachable, and nothing in `pin` mode (`call_sites` off). Each call
    // node's place in its chain of call nodes is kept (`CallStep`); Go:
    // binder/binder.go:bindCallExpressionFlow
    pub fn note_call(&mut self, ran: Node) {
        if !self.call_sites {
            return;
        }
        // (No flow in an ambient context.)
        let antecedent = self.current_flow;
        if antecedent.is_nil()
            || self
                .flow(antecedent)
                .flags
                .intersects(FlowFlags::UNREACHABLE)
        {
            return;
        }
        let label = self.new_flow_node_ex(FlowFlags::BRANCH_LABEL, ran, FlowNodeId::NIL);
        self.flow_mut(label).antecedents = vec![antecedent];
        self.set_flow_node_referenced(antecedent);
        self.noted_calls = self.noted_calls.saturating_add(1);
        self.current_flow = label;
        // (Its place in its chain: past its antecedent, a jump past the
        // antecedent's two jumps where they are as long, else to the
        // antecedent.)
        let own = CallSpan::of(self.ast, ran);
        let step = match self.call_steps.get(&antecedent).copied() {
            None => CallStep {
                below: antecedent,
                base: antecedent,
                depth: 1,
                jump: antecedent,
                calls: own,
            },
            Some(below) => {
                let depth = below.depth.saturating_add(1);
                match self.call_steps.get(&below.jump).copied() {
                    Some(jumped)
                        if below.depth.saturating_sub(jumped.depth)
                            == jumped.depth.saturating_sub(self.call_depth(jumped.jump)) =>
                    {
                        CallStep {
                            below: antecedent,
                            base: below.base,
                            depth,
                            jump: jumped.jump,
                            calls: own.joined(below.calls).joined(jumped.calls),
                        }
                    }
                    _ => CallStep {
                        below: antecedent,
                        base: below.base,
                        depth,
                        jump: antecedent,
                        calls: own,
                    },
                }
            }
        };
        self.call_steps.insert(label, step);
    }

    // SUBMILLI INTERVENTION (O-132): where the binder takes back the flow
    // it had before an expression it bound (a top-level `&&`, `||`, `??`
    // or optional chain with no assignment, whose conditions narrow nothing
    // after it), the calls `expression` made, if any were noted since
    // `noted`, stay on the flow after it: one call node of its range;
    // nothing in `pin` mode (no call is noted); Go:
    // binder/binder.go:bindBinaryExpressionFlow
    pub fn note_calls_of(&mut self, expression: Node, noted: usize) {
        if self.noted_calls != noted {
            self.note_call(expression);
        }
    }

    // SUBMILLI INTERVENTION (O-132): one antecedent for two, `listed` (on a
    // label's list) and `antecedent` (being added), whose chains of call
    // nodes end at one node, where the pin's label has that one node
    // (`add_antecedent`): the flow past their deepest common node with the
    // calls of both paths since it (taken to have run on each). The one
    // whose chain holds the other's, where one does; otherwise a call node
    // of each distinct call the two paths passed since the common node (a
    // call a merge noted again, a copy, is its call), up to
    // `PRECISE_CALLS`; past them one call node of the nearest node whose
    // range holds them all (which may hold calls a jump kept from the label
    // too). Each walk down the chains takes a logarithmic number of charged
    // jumps, and the walk naming the calls stops past `PRECISE_CALLS` (a
    // chain passes each call once, so it meets at most as many calls named
    // before as are named); `None` where the bind's budget stops it.
    // Nothing in `pin` mode (no call is noted); Go:
    // binder/binder.go:addAntecedent
    fn merge_past_calls(
        &mut self,
        listed: FlowNodeId,
        antecedent: FlowNodeId,
    ) -> Option<FlowNodeId> {
        /// The calls the flow past a label names one by one.
        const PRECISE_CALLS: usize = 16;
        let common = self.common_call_node(listed, antecedent)?;
        if common == listed {
            return Some(antecedent);
        }
        if common == antecedent {
            return Some(listed);
        }
        // (The distinct calls passed, one by one, up to one past
        // `PRECISE_CALLS`.)
        let mut named: FxHashSet<Node> = FxHashSet::default();
        let mut ran: Vec<Node> = Vec::new();
        'walks: for start in [listed, antecedent] {
            let mut at = start;
            while let Some(step) = self.call_steps.get(&at) {
                if at == common {
                    break;
                }
                let call = self.flow(at).node;
                if named.insert(call) {
                    if named.len() > PRECISE_CALLS {
                        break 'walks;
                    }
                    ran.push(call);
                }
                at = step.below;
            }
        }
        let ran = if named.len() <= PRECISE_CALLS {
            ran.reverse();
            ran
        } else {
            // (Past them, the node holding them all: the calls of each
            // chain down to the common node, its own call with them.)
            let calls = self
                .calls_down_to(listed, common)?
                .joined(self.calls_down_to(antecedent, common)?);
            vec![self.node_holding_calls(calls)?]
        };
        let flow = self.current_flow;
        self.current_flow = common;
        for node in ran {
            self.note_call(node);
        }
        Some(std::mem::replace(&mut self.current_flow, flow))
    }

    // SUBMILLI INTERVENTION (O-132): the node of `at`'s chain of call nodes
    // that holds `depth` of them (`at` where it holds no more), by its jump
    // pointers in a logarithmic number of jumps, each charged to the bind's
    // budget (`work::NODE_STEP`); `None` where the budget stops it. Nothing
    // in `pin` mode (no call is noted); Go: binder/binder.go:addAntecedent
    fn call_ancestor(&self, mut at: FlowNodeId, depth: usize) -> Option<FlowNodeId> {
        while let Some(step) = self.call_steps.get(&at) {
            if step.depth <= depth {
                break;
            }
            if !work::charge(self.ast, work::NODE_STEP) {
                return None;
            }
            at = if self.call_depth(step.jump) >= depth {
                step.jump
            } else {
                step.below
            };
        }
        Some(at)
    }

    // SUBMILLI INTERVENTION (O-132): the deepest node common to the chains
    // of call nodes of `a` and `b`, which end at one node (`merge_past_calls`):
    // `a` and `b` brought to one depth, then both taken down by their jumps
    // where those differ and else a step, as the jumps of two chains of one
    // depth are alike (a logarithmic number of steps, each charged to the
    // bind's budget, `work::NODE_STEP`); `None` where the budget stops it.
    // Nothing in `pin` mode (no call is noted); Go:
    // binder/binder.go:addAntecedent
    fn common_call_node(&self, a: FlowNodeId, b: FlowNodeId) -> Option<FlowNodeId> {
        let depth = self.call_depth(a).min(self.call_depth(b));
        let (mut a, mut b) = (self.call_ancestor(a, depth)?, self.call_ancestor(b, depth)?);
        while let (Some(on_a), Some(on_b)) = (self.call_steps.get(&a), self.call_steps.get(&b)) {
            if a == b {
                break;
            }
            if !work::charge(self.ast, work::NODE_STEP) {
                return None;
            }
            (a, b) = if on_a.jump == on_b.jump {
                (on_a.below, on_b.below)
            } else {
                (on_a.jump, on_b.jump)
            };
        }
        Some(a)
    }

    // SUBMILLI INTERVENTION (O-132): the calls of `at`'s chain of call
    // nodes from `at` down to `floor`, a node of the chain
    // (`merge_past_calls`): by jumps where they stay above `floor` (ids fall
    // down a chain), else steps, each charged to the bind's budget
    // (`work::NODE_STEP`); `None` where the budget stops it. Nothing in
    // `pin` mode (no call is noted); Go: binder/binder.go:addAntecedent
    fn calls_down_to(&self, mut at: FlowNodeId, floor: FlowNodeId) -> Option<CallSpan> {
        let ast = self.ast;
        let mut calls = CallSpan::of(ast, self.flow(at).node);
        while let Some(step) = self.call_steps.get(&at) {
            if at.0 <= floor.0 {
                break;
            }
            if !work::charge(ast, work::NODE_STEP) {
                return None;
            }
            let (to, span) = if step.jump.0 >= floor.0 {
                (step.jump, step.calls)
            } else {
                (step.below, CallSpan::of(ast, self.flow(at).node))
            };
            calls = calls.joined(span);
            at = to;
        }
        Some(calls)
    }

    // SUBMILLI INTERVENTION (O-132): how many call nodes the chain holds
    // from `at` to its base (none where `at` is no call node); nothing in
    // `pin` mode (no call is noted); Go: binder/binder.go:addAntecedent
    fn call_depth(&self, at: FlowNodeId) -> usize {
        self.call_steps.get(&at).map_or(0, |step| step.depth)
    }

    // SUBMILLI INTERVENTION (O-132): the newest flow node made, past which
    // a node `merge_past_calls` gives was made by it; nothing in `pin`
    // mode (no call is noted); Go: binder/binder.go:addAntecedent
    fn newest_flow_node(&self) -> FlowNodeId {
        FlowNodeId::new(self.file_index, self.flow_nodes.len().saturating_sub(1))
    }

    // SUBMILLI INTERVENTION (O-132): the nearest node whose range holds the
    // calls `calls` (`merge_past_calls`): their widest call or an ancestor
    // of it (the source file holds them all), each ancestor charged to the
    // bind's budget (`work::NODE_STEP`); `None` where the budget stops it,
    // whose bind publishes nothing. Nothing in `pin` mode (no call is
    // noted); Go: binder/binder.go:addAntecedent
    fn node_holding_calls(&self, calls: CallSpan) -> Option<Node> {
        let ast = self.ast;
        let mut at = calls.widest;
        while at.pos(ast) > calls.start || at.end(ast) < calls.end {
            if !work::charge(ast, work::NODE_STEP) {
                return None;
            }
            let parent = at.parent(ast);
            if parent.is_nil() {
                break;
            }
            at = parent;
        }
        Some(at)
    }

    // Go: binder/binder.go:527 combineFlowLists
    // PORT: `*ast.FlowList` is a `Vec<FlowNodeId>`; nil is empty. Go conses
    // each flow of `head` (`newFlowList`, binder.go:520) onto the combination
    // of the rest, by recursion over the list: the result is `head` followed
    // by `tail`, which is built here in one pass. A recursion as deep as
    // `head`, the antecedents of a label (one per mutation of a long `try`
    // block), would need a stack frame per antecedent, and each level copied
    // the rest.
    pub fn combine_flow_lists(
        &mut self,
        head: &[FlowNodeId],
        tail: &[FlowNodeId],
    ) -> Vec<FlowNodeId> {
        let mut combined = Vec::with_capacity(head.len().saturating_add(tail.len()));
        combined.extend_from_slice(head);
        combined.extend_from_slice(tail);
        combined
    }

    // Go: binder/binder.go:534 newSingleDeclaration
    // PORT: returns `Declarations`, which holds one node inline, so no list
    // is allocated.
    pub fn new_single_declaration(&mut self, declaration: Node) -> Declarations {
        Declarations::one(declaration)
    }

    // Go: binder/binder.go:538 setFlowNodeReferenced
    //
    // PORT: a package function in Go; a `Binder` method here because flow
    // nodes live in `Binder::flow_nodes` while binding.
    pub fn set_flow_node_referenced(&mut self, flow: FlowNodeId) {
        let flow = self.flow_mut(flow);
        // On first reference we set the Referenced flag, thereafter we set the Shared flag
        if !flow.flags.intersects(FlowFlags::REFERENCED) {
            flow.flags |= FlowFlags::REFERENCED;
        } else {
            flow.flags |= FlowFlags::SHARED;
        }
    }

    // Go: binder/binder.go:547 addAntecedent
    // Once the budget holds a failure (a limit of the bind's work, D-072),
    // nothing that the bind makes is published, so no antecedent is added:
    // the binary frames would otherwise go on scanning a label that grows with
    // each remaining operand of a long condition.
    pub fn add_antecedent(&mut self, label: FlowNodeId, antecedent: FlowNodeId) {
        if work::stopped(self.ast) {
            return;
        }
        if self
            .flow(antecedent)
            .flags
            .intersects(FlowFlags::UNREACHABLE)
        {
            return;
        }
        // SUBMILLI INTERVENTION (O-132): in `submilli` mode a label holds
        // the pin's list: an entry for each node the pin's label would have,
        // an antecedent or the node below its chain of call nodes (its
        // `base`), as each jump past a call has its own call node where the
        // pin's jumps have that one node. An antecedent of a base the label
        // holds is merged with its entry (`merge_past_calls`), else it is
        // added; the base's entry is found in one comparison, and each add
        // is charged the pin's scan of the list. Nothing in `pin` mode
        // (`call_sites` off); Go: binder/binder.go:addAntecedent
        if self.call_sites {
            let base = self
                .call_steps
                .get(&antecedent)
                .map_or(antecedent, |step| step.base);
            let length = self.flow(label).antecedents.len();
            work::charge(self.ast, work::units(length, work::COMPARE));
            let entry = self
                .label_bases
                .get(&(label, base))
                .and_then(|&index| Some((index, *self.flow(label).antecedents.get(index)?)));
            let Some((index, listed)) = entry else {
                self.label_bases.insert((label, base), length);
                self.flow_mut(label).antecedents.push(antecedent);
                self.set_flow_node_referenced(antecedent);
                return;
            };
            if listed == antecedent {
                return;
            }
            let newest = self.newest_flow_node();
            let Some(merged) = self.merge_past_calls(listed, antecedent) else {
                // (The bind's budget stopped the merge: nothing it makes is
                // published.)
                return;
            };
            if merged != listed {
                if let Some(slot) = self.flow_mut(label).antecedents.get_mut(index) {
                    *slot = merged;
                }
                // (As an add references the node it adds; one the merge
                // made is referenced here.)
                if merged == antecedent || merged.0 > newest.0 {
                    self.set_flow_node_referenced(merged);
                }
            }
            return;
        }
        // If antecedent isn't already on the Antecedents list, add it to the end of the list
        let antecedents = &self.flow(label).antecedents;
        work::charge(self.ast, work::units(antecedents.len(), work::COMPARE));
        if antecedents.contains(&antecedent) {
            return;
        }
        self.flow_mut(label).antecedents.push(antecedent);
        self.set_flow_node_referenced(antecedent);
    }

    // Go: binder/binder.go:567 finishFlowLabel
    pub fn finish_flow_label(&mut self, label: FlowNodeId) -> FlowNodeId {
        match self.flow(label).antecedents.as_slice() {
            [] => self.unreachable_flow,
            [antecedent] => *antecedent,
            _ => label,
        }
    }
}

// PORT: Binder storage used by this file. Go stores binder output on the AST
// nodes and flow nodes directly. The Rust `Binder` (defined in `binder/state.rs`)
// writes the node records and holds the rest until `BoundFile::install` fills
// the `LoadedFile` cells:
// - `self.flow_nodes: Vec<FlowNode>`, read and written through `Binder::flow`
//   and `Binder::flow_mut`, which check that an id names one of them.
// - `self.node_bind: NodeBindRecords`, indexed by `node.node_id().index()`.
// - `self.file_bind: FileBindData` (bind diagnostics and the other file data).
// - `self.symbols: SymbolArena` (Go `symbolArena`).
// - `self.active_label_list: Option<Rc<ActiveLabel>>`.
// All flow node access goes through `flow`, `flow_mut` and the helpers below
// so a storage mismatch is fixed in one place.
impl<'a> Binder<'a> {
    fn flow_flags(&self, flow: FlowNodeId) -> FlowFlags {
        self.flow(flow).flags
    }

    fn flow_antecedents(&self, flow: FlowNodeId) -> Vec<FlowNodeId> {
        self.flow(flow).antecedents.clone()
    }

    fn set_flow_antecedents(&mut self, flow: FlowNodeId, antecedents: Vec<FlowNodeId>) {
        self.flow_mut(flow).antecedents = antecedents;
    }

    /// Writes the `flow_node` of a node: its record, or its extras entry
    /// (`NodeBindRecords::set_flow_node`).
    fn set_node_flow(&mut self, node: Node, flow: FlowNodeId) {
        let file_index = self.file.file_index();
        self.ast.debug_ensure(
            || node.file_index() == file_index,
            "binder data for a node in another file",
        );
        self.node_bind.set_flow_node(node.node_id().index(), flow);
    }
}

// PORT: Go `node.FlowNodeData() != nil`. True for node kinds whose Go data
// embeds `FlowNodeBase` (StatementBase, IterationStatementBase,
// AccessorDeclarationBase, Identifier, QualifiedName, BindingElement,
// MethodDeclaration, KeywordExpression, ArrowFunction, FunctionExpression,
// PropertyAccessExpression, ElementAccessExpression, MetaProperty).
fn has_flow_node_data(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        // IterationStatementBase
        SyntaxKind::DoStatement
            | SyntaxKind::WhileStatement
            | SyntaxKind::ForStatement
            // StatementBase
            | SyntaxKind::ForInStatement
            | SyntaxKind::ForOfStatement
            | SyntaxKind::EmptyStatement
            | SyntaxKind::IfStatement
            | SyntaxKind::BreakStatement
            | SyntaxKind::ContinueStatement
            | SyntaxKind::ReturnStatement
            | SyntaxKind::WithStatement
            | SyntaxKind::SwitchStatement
            | SyntaxKind::ThrowStatement
            | SyntaxKind::TryStatement
            | SyntaxKind::DebuggerStatement
            | SyntaxKind::LabeledStatement
            | SyntaxKind::ExpressionStatement
            | SyntaxKind::Block
            | SyntaxKind::VariableStatement
            | SyntaxKind::MissingDeclaration
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::ClassDeclaration
            | SyntaxKind::InterfaceDeclaration
            | SyntaxKind::TypeAliasDeclaration
            | SyntaxKind::EnumDeclaration
            | SyntaxKind::ModuleBlock
            | SyntaxKind::NotEmittedStatement
            | SyntaxKind::ImportDeclaration
            | SyntaxKind::ExportAssignment
            | SyntaxKind::NamespaceExportDeclaration
            | SyntaxKind::ModuleDeclaration
            | SyntaxKind::ImportEqualsDeclaration
            | SyntaxKind::ExportDeclaration
            // AccessorDeclarationBase
            | SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            // Other FlowNodeBase embedders
            | SyntaxKind::Identifier
            | SyntaxKind::QualifiedName
            | SyntaxKind::BindingElement
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::ArrowFunction
            | SyntaxKind::FunctionExpression
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression
            | SyntaxKind::MetaProperty
            // KeywordExpression
            | SyntaxKind::NullKeyword
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::ThisKeyword
            | SyntaxKind::SuperKeyword
            | SyntaxKind::ImportKeyword
    )
}

// Go: binder/binder.go:1818 isLogicalAssignmentExpression
pub fn is_logical_assignment_expression(ast: &Ast, node: Node) -> bool {
    is_logical_or_coalescing_assignment_expression(ast, skip_parentheses(ast, node))
}

impl<'a> Binder<'a> {
    // Go: binder/binder.go:1822 bindAssignmentTargetFlow
    pub fn bind_assignment_target_flow(&mut self, node: Node) {
        match node.kind(self.ast) {
            SyntaxKind::ArrayLiteralExpression => {
                for e in node.elements(self.ast).iter() {
                    if e.kind(self.ast) == SyntaxKind::SpreadElement {
                        self.bind_assignment_target_flow(e.expression(self.ast));
                    } else {
                        self.bind_destructuring_target_flow(e);
                    }
                }
            }
            SyntaxKind::ObjectLiteralExpression => {
                for p in node.properties(self.ast).iter() {
                    match p.kind(self.ast) {
                        SyntaxKind::PropertyAssignment => {
                            self.bind_destructuring_target_flow(p.initializer(self.ast));
                        }
                        SyntaxKind::ShorthandPropertyAssignment => {
                            self.bind_assignment_target_flow(p.name(self.ast));
                        }
                        SyntaxKind::SpreadAssignment => {
                            self.bind_assignment_target_flow(p.expression(self.ast));
                        }
                        _ => {}
                    }
                }
            }
            _ => {
                if is_narrowable_reference(self.ast, node) {
                    self.current_flow =
                        self.create_flow_mutation(FlowFlags::ASSIGNMENT, self.current_flow, node);
                    // SUBMILLI INTERVENTION (O-187): a write in a `case`'s
                    // test goes on its switch's holder (row
                    // `case-test-assignment`); Go:
                    // binder/binder.go:bindAssignmentTargetFlow
                    self.note_case_test_write(self.current_flow);
                } else if let Some(name) = self.asserted_name(node) {
                    // SUBMILLI INTERVENTION (O-203): a write of a name
                    // through an assertion is an assignment's node of the
                    // name (`asserted_name`, row
                    // `asserted-write-narrowing`); Go:
                    // binder/binder.go:bindAssignmentTargetFlow
                    self.current_flow =
                        self.create_flow_mutation(FlowFlags::ASSIGNMENT, self.current_flow, name);
                    self.note_case_test_write(self.current_flow);
                }
            }
        }
    }

    // SUBMILLI INTERVENTION (O-203): the name that a write whose target
    // `target` is no narrowable reference writes through an assertion
    // (`(x satisfies T) = …`, `[(x as T)] = …`, `(<T>x)++`); `None` for any
    // other target and in `pin` mode (`call_sites` off); Go:
    // binder/binder.go:bindAssignmentTargetFlow
    fn asserted_name(&self, target: Node) -> Option<Node> {
        let written = past_wrappers(self.ast, target);
        (self.call_sites && written.kind(self.ast) == SyntaxKind::Identifier).then_some(written)
    }

    // Go: binder/binder.go:1850 bindDestructuringTargetFlow
    pub fn bind_destructuring_target_flow(&mut self, node: Node) {
        if is_binary_expression(self.ast, node)
            && node.operator_token(self.ast).kind(self.ast) == SyntaxKind::EqualsToken
        {
            self.bind_assignment_target_flow(node.left(self.ast));
        } else {
            self.bind_assignment_target_flow(node);
        }
    }

    // Go: binder/binder.go:1858 bindWhileStatement
    pub fn bind_while_statement(&mut self, node: Node) {
        let loop_label = self.create_loop_label();
        self.note_loop(loop_label, node);
        let pre_while_label = self.set_continue_target(node, loop_label);
        let pre_body_label = self.create_branch_label();
        let post_while_label = self.create_branch_label();
        self.add_antecedent(pre_while_label, self.current_flow);
        self.current_flow = pre_while_label;
        self.bind_condition(node.expression(self.ast), pre_body_label, post_while_label);
        self.current_flow = self.finish_flow_label(pre_body_label);
        self.bind_iterative_statement(node.statement(self.ast), post_while_label, pre_while_label);
        self.add_antecedent(pre_while_label, self.current_flow);
        self.current_flow = self.finish_flow_label(post_while_label);
    }

    // Go: binder/binder.go:1872 bindDoStatement
    pub fn bind_do_statement(&mut self, node: Node) {
        let pre_do_label = self.create_loop_label();
        self.note_loop(pre_do_label, node);
        let branch_label = self.create_branch_label();
        let pre_condition_label = self.set_continue_target(node, branch_label);
        let post_do_label = self.create_branch_label();
        self.add_antecedent(pre_do_label, self.current_flow);
        self.current_flow = pre_do_label;
        self.bind_iterative_statement(node.statement(self.ast), post_do_label, pre_condition_label);
        self.add_antecedent(pre_condition_label, self.current_flow);
        self.current_flow = self.finish_flow_label(pre_condition_label);
        self.bind_condition(node.expression(self.ast), pre_do_label, post_do_label);
        self.current_flow = self.finish_flow_label(post_do_label);
    }

    // Go: binder/binder.go:1886 bindForStatement
    pub fn bind_for_statement(&mut self, node: Node) {
        self.bind(node.initializer(self.ast));
        if self.current_flow == self.unreachable_flow {
            // Unlike while/do, the for-loop initializer is bound inside this function before the loop's
            // flow graph is constructed. If it makes flow unreachable (e.g. a throwing IIFE), addAntecedent
            // will filter out the unreachable entry to preLoopLabel, leaving only the back-edge from the
            // incrementor. This creates a cycle with no exit that crashes isReachableFlowNodeWorker.
            // Bail out early and just bind the remaining children with unreachable flow.
            self.bind(node.condition(self.ast));
            self.bind(node.statement(self.ast));
            self.bind(node.incrementor(self.ast));
            return;
        }
        let loop_label = self.create_loop_label();
        self.note_loop(loop_label, node);
        let pre_loop_label = self.set_continue_target(node, loop_label);
        let pre_body_label = self.create_branch_label();
        let pre_incrementor_label = self.create_branch_label();
        let post_loop_label = self.create_branch_label();
        self.add_antecedent(pre_loop_label, self.current_flow);
        self.current_flow = pre_loop_label;
        self.bind_condition(node.condition(self.ast), pre_body_label, post_loop_label);
        self.current_flow = self.finish_flow_label(pre_body_label);
        self.bind_iterative_statement(
            node.statement(self.ast),
            post_loop_label,
            pre_incrementor_label,
        );
        self.add_antecedent(pre_incrementor_label, self.current_flow);
        self.current_flow = self.finish_flow_label(pre_incrementor_label);
        self.bind(node.incrementor(self.ast));
        self.add_antecedent(pre_loop_label, self.current_flow);
        self.current_flow = self.finish_flow_label(post_loop_label);
    }

    // Go: binder/binder.go:1916 bindForInOrForOfStatement
    pub fn bind_for_in_or_for_of_statement(&mut self, node: Node) {
        self.bind(node.expression(self.ast));
        if self.current_flow == self.unreachable_flow {
            // Like the for-loop initializer, the for-in/for-of expression is bound before the loop's
            // flow graph is constructed. If it makes flow unreachable (e.g. a throwing IIFE), addAntecedent
            // will filter out the unreachable entry to preLoopLabel, leaving only the back-edge from the
            // loop body. This creates a cycle with no exit that crashes isReachableFlowNodeWorker.
            // Bail out early and just bind the remaining children with unreachable flow.
            self.bind(node.initializer(self.ast));
            self.bind(node.statement(self.ast));
            return;
        }
        let loop_label = self.create_loop_label();
        self.note_loop(loop_label, node);
        let pre_loop_label = self.set_continue_target(node, loop_label);
        let post_loop_label = self.create_branch_label();
        self.add_antecedent(pre_loop_label, self.current_flow);
        self.current_flow = pre_loop_label;
        if node.kind(self.ast) == SyntaxKind::ForOfStatement {
            self.bind(node.await_modifier(self.ast));
        }
        self.add_antecedent(post_loop_label, self.current_flow);
        let initializer = node.initializer(self.ast);
        self.bind(initializer);
        if initializer.kind(self.ast) != SyntaxKind::VariableDeclarationList {
            self.bind_assignment_target_flow(initializer);
        }
        self.bind_iterative_statement(node.statement(self.ast), post_loop_label, pre_loop_label);
        self.add_antecedent(pre_loop_label, self.current_flow);
        self.current_flow = self.finish_flow_label(post_loop_label);
    }

    // Go: binder/binder.go:1946 bindIfStatement
    pub fn bind_if_statement(&mut self, node: Node) {
        let then_label = self.create_branch_label();
        let else_label = self.create_branch_label();
        let post_if_label = self.create_branch_label();
        // PERF: noderead2. Both branches from one node data read (Go
        // `node.AsIfStatement()` fields).
        let (then_statement, else_statement) = match frozen_data_ids(self.ast, node) {
            Some((NodeData::IfStatement(d), ids)) => (
                ids.node(d.then_statement),
                d.else_statement.map_or(Node::NIL, |id| ids.node(id)),
            ),
            _ => (node.then_statement(self.ast), node.else_statement(self.ast)),
        };
        self.bind_condition(node.expression(self.ast), then_label, else_label);
        self.current_flow = self.finish_flow_label(then_label);
        self.bind(then_statement);
        self.add_antecedent(post_if_label, self.current_flow);
        self.current_flow = self.finish_flow_label(else_label);
        self.bind(else_statement);
        self.add_antecedent(post_if_label, self.current_flow);
        self.current_flow = self.finish_flow_label(post_if_label);
    }

    // Go: binder/binder.go:1961 bindReturnStatement
    pub fn bind_return_statement(&mut self, node: Node) {
        self.bind(node.expression(self.ast));
        if self.current_return_target.is_some() {
            self.add_antecedent(self.current_return_target, self.current_flow);
        }
        self.current_flow = self.unreachable_flow;
        self.has_explicit_return = true;
        self.has_flow_effects = true;
    }

    // Go: binder/binder.go:1971 bindThrowStatement
    pub fn bind_throw_statement(&mut self, node: Node) {
        self.bind(node.expression(self.ast));
        self.current_flow = self.unreachable_flow;
        self.has_flow_effects = true;
    }

    // Go: binder/binder.go:1977 bindBreakStatement
    pub fn bind_break_statement(&mut self, node: Node) {
        self.bind_break_or_continue_statement(
            node.label(self.ast),
            self.current_break_target,
            ActiveLabel::break_target_exported,
        );
    }

    // Go: binder/binder.go:1981 bindContinueStatement
    pub fn bind_continue_statement(&mut self, node: Node) {
        self.bind_break_or_continue_statement(
            node.label(self.ast),
            self.current_continue_target,
            ActiveLabel::continue_target_exported,
        );
    }

    // Go: binder/binder.go:1985 bindBreakOrContinueStatement
    pub fn bind_break_or_continue_statement(
        &mut self,
        label: Node,
        current_target: FlowNodeId,
        get_target: fn(&ActiveLabel) -> FlowNodeId,
    ) {
        self.bind(label);
        if label.is_some() {
            let active_label = self.find_active_label(label.text(self.ast));
            if let Some(active_label) = active_label {
                active_label.referenced.set(true);
                let target = get_target(&active_label);
                self.bind_break_or_continue_flow(target);
            }
        } else {
            self.bind_break_or_continue_flow(current_target);
        }
    }

    // Go: binder/binder.go:1998 findActiveLabel
    // Each `break` or `continue` with a label walks the labels it is in
    // (`work::Walk`).
    pub fn find_active_label(&self, name: &str) -> Option<Rc<ActiveLabel>> {
        let mut walk = work::Walk::new(self.ast);
        let mut label = self.active_label_list.clone();
        while let Some(l) = label {
            walk.step();
            // Each compare reads up to the label's name.
            work::charge(self.ast, work::units(l.name.len(), work::BYTE));
            if l.name == name {
                return Some(l);
            }
            label = l.next.clone();
        }
        None
    }

    // Go: binder/binder.go:2007 bindBreakOrContinueFlow
    pub fn bind_break_or_continue_flow(&mut self, flow_label: FlowNodeId) {
        if flow_label.is_some() {
            self.add_antecedent(flow_label, self.current_flow);
            self.current_flow = self.unreachable_flow;
            self.has_flow_effects = true;
        }
    }

    // SUBMILLI INTERVENTION (O-196): whether an error may leave the `try`
    // statement `node` past every catch clause, by the last clause's syntax
    // (`submilli` mode's grammar takes several, and an annotation of an
    // `Error` class, row `typed-multi-catch`; none in `pin` mode): a clause
    // of no variable, of no annotation, or of one that names every error
    // (`catches_every_error`) lets none out, and one of any other annotation
    // may (the class it names is the checker's); Go:
    // binder/binder.go:bindTryStatement
    fn may_leave_uncaught(&mut self, node: Node) -> bool {
        if !self.call_sites {
            return false;
        }
        let ast = self.ast;
        let last = node
            .later_catch_clauses(ast)
            .nodes(ast)
            .last()
            .unwrap_or_else(|| node.catch_clause(ast));
        let variable = last.variable_declaration(ast);
        if variable.is_nil() {
            return false;
        }
        let annotation = variable.type_(ast);
        if annotation.is_nil() {
            return false;
        }
        !self.catches_every_error(annotation)
    }

    // SUBMILLI INTERVENTION (O-196): whether a clause of the annotation
    // `annotation` catches every error, by the text of the file: through
    // parentheses and the aliases the file declares, `unknown`, `any`, or
    // `Error` where the file declares nothing else of that name. A name is
    // read as every declaration of it in the file at once, wherever each is
    // in scope; Go: binder/binder.go:bindTryStatement
    fn catches_every_error(&mut self, annotation: Node) -> bool {
        // More aliases than this in a chain are taken for a class.
        const MAX_ALIASES: usize = 64;
        let ast = self.ast;
        let names = self
            .catch_names
            .get_or_insert_with(|| declared_type_names(ast, self.file));
        let mut met: Vec<&str> = Vec::new();
        let mut pending = vec![annotation];
        while let Some(at) = pending.pop() {
            match at.kind(ast) {
                SyntaxKind::UnknownKeyword | SyntaxKind::AnyKeyword => {}
                SyntaxKind::ParenthesizedType => pending.push(at.type_(ast)),
                SyntaxKind::TypeReference => {
                    let name = at.type_name(ast);
                    if name.kind(ast) != SyntaxKind::Identifier {
                        return false;
                    }
                    let name = name.text(ast);
                    if met.contains(&name) {
                        continue;
                    }
                    if met.len() == MAX_ALIASES {
                        return false;
                    }
                    met.push(name);
                    match names.get(name) {
                        None if name == "Error" => {}
                        Some(TypeName::Aliases(types))
                            if types.len().saturating_add(met.len()) <= MAX_ALIASES =>
                        {
                            pending.extend(types);
                        }
                        _ => return false,
                    }
                }
                _ => return false,
            }
        }
        true
    }

    // Go: binder/binder.go:2015 bindTryStatement
    pub fn bind_try_statement(&mut self, node: Node) {
        // We conservatively assume that *any* code in the try block can cause an exception, but we only need
        // to track code that causes mutations (because only mutations widen the possible control flow type of
        // a variable). The exceptionLabel is the target label for control flows that result from exceptions.
        // We add all mutation flow nodes as antecedents of this label such that we can analyze them as possible
        // antecedents of the start of catch or finally blocks. Furthermore, we add the current control flow to
        // represent exceptions that occur before any mutations.
        let finally_block = node.finally_block(self.ast);
        let catch_clause = node.catch_clause(self.ast);
        let save_return_target = self.current_return_target;
        let save_exception_target = self.current_exception_target;
        let normal_exit_label = self.create_branch_label();
        let return_label = self.create_branch_label();
        let mut exception_label = self.create_branch_label();
        if finally_block.is_some() {
            self.current_return_target = return_label;
        }
        self.add_antecedent(exception_label, self.current_flow);
        self.current_exception_target = exception_label;
        let try_block = node.try_block(self.ast);
        let noted = self.noted_calls;
        self.bind(try_block);
        self.add_antecedent(normal_exit_label, self.current_flow);
        // SUBMILLI INTERVENTION (O-132): in `submilli` mode (`call_sites`)
        // the blocks whose calls may have thrown into the `catch` or the
        // `finally` block, each with the calls noted in it: the start of
        // each is a call node of their ranges (`note_call`), as a call may
        // throw after it assigned; nothing in `pin` mode (no call is
        // noted); Go: binder/binder.go:bindTryStatement
        let mut thrown: Vec<Node> = Vec::new();
        if self.noted_calls != noted {
            thrown.push(try_block);
        }
        if catch_clause.is_some() {
            // Start of catch clause is the target of exceptions from try block.
            self.current_flow = self.finish_flow_label(exception_label);
            // SUBMILLI INTERVENTION (O-132): the try block's calls at the
            // start of the catch clause (above); the catch clauses' own
            // may throw into the finally block; Go:
            // binder/binder.go:bindTryStatement
            for &block in &thrown {
                self.note_call(block);
            }
            thrown.clear();
            // The currentExceptionTarget now represents control flows from exceptions in the catch clause.
            // Effectively, in a try-catch-finally, if an exception occurs in the try block, the catch block
            // acts like a second try block.
            exception_label = self.create_branch_label();
            self.add_antecedent(exception_label, self.current_flow);
            self.current_exception_target = exception_label;
            let catch_start = self.current_flow;
            let noted = self.noted_calls;
            self.bind(catch_clause);
            if self.noted_calls != noted {
                thrown.push(catch_clause);
            }
            self.add_antecedent(normal_exit_label, self.current_flow);
            // SUBMILLI INTERVENTION (O-96): each later catch clause of
            // `submilli` mode's grammar (none in `pin` mode) starts where
            // the first does, at an exception of the try block, and its
            // exceptions join the first's label. An error no clause
            // catches leaves as an exception of the catch clauses: the
            // label's first antecedent, the clauses' start, is that way;
            // Go: binder/binder.go:bindTryStatement
            for clause in node.later_catch_clauses(self.ast).nodes(self.ast) {
                self.current_flow = catch_start;
                let noted = self.noted_calls;
                self.bind(clause);
                if self.noted_calls != noted {
                    thrown.push(clause);
                }
                self.add_antecedent(normal_exit_label, self.current_flow);
            }
            // SUBMILLI INTERVENTION (O-196): with no `finally`, whose own
            // way out passes the exceptions on, an error that no clause may
            // catch (`may_leave_uncaught`, never in `pin` mode) reaches the
            // outer exception target from where the clauses start; Go:
            // binder/binder.go:bindTryStatement
            if finally_block.is_nil()
                && save_exception_target.is_some()
                && self.may_leave_uncaught(node)
            {
                self.add_antecedent(save_exception_target, catch_start);
            }
        }
        self.current_return_target = save_return_target;
        self.current_exception_target = save_exception_target;
        if finally_block.is_some() {
            // Possible ways control can reach the finally block:
            // 1) Normal completion of try block of a try-finally or try-catch-finally
            // 2) Normal completion of catch block (following exception in try block) of a try-catch-finally
            // 3) Return in try or catch block of a try-finally or try-catch-finally
            // 4) Exception in try block of a try-finally
            // 5) Exception in catch block of a try-catch-finally
            // When analyzing a control flow graph that starts inside a finally block we want to consider all
            // five possibilities above. However, when analyzing a control flow graph that starts outside (past)
            // the finally block, we only want to consider the first two (if we're past a finally block then it
            // must have completed normally). Likewise, when analyzing a control flow graph from return statements
            // in try or catch blocks in an IIFE, we only want to consider the third. To make this possible, we
            // inject a ReduceLabel node into the control flow graph. This node contains an alternate reduced
            // set of antecedents for the pre-finally label. As control flow analysis passes by a ReduceLabel
            // node, the pre-finally label is temporarily switched to the reduced antecedent set.
            let finally_label = self.create_branch_label();
            let normal_exit_antecedents = self.flow_antecedents(normal_exit_label);
            let mut exception_antecedents = self.flow_antecedents(exception_label);
            let return_antecedents = self.flow_antecedents(return_label);
            // SUBMILLI INTERVENTION (O-132): the calls of the blocks that
            // may have thrown into the finally block (above), on the way
            // of an exception alone: a label of the exceptions' antecedents
            // and past it a call node of each block's range, which stand
            // for the exceptions in the finally label's antecedents and in
            // the reduce label of an outer exception target (below). The
            // way of the try and catch blocks' normal end and of a
            // `return` passes no such node: their calls are on their own
            // flow; Go: binder/binder.go:bindTryStatement
            if !thrown.is_empty() && !exception_antecedents.is_empty() {
                let thrown_label = self.create_branch_label();
                self.set_flow_antecedents(thrown_label, exception_antecedents);
                self.current_flow = thrown_label;
                for &block in &thrown {
                    self.note_call(block);
                }
                exception_antecedents = vec![self.current_flow];
            }
            let tail = self.combine_flow_lists(&exception_antecedents, &return_antecedents);
            let combined = self.combine_flow_lists(&normal_exit_antecedents, &tail);
            self.set_flow_antecedents(finally_label, combined);
            self.current_flow = finally_label;
            self.bind(finally_block);
            if self
                .flow_flags(self.current_flow)
                .intersects(FlowFlags::UNREACHABLE)
            {
                // If the end of the finally block is unreachable, the end of the entire try statement is unreachable.
                self.current_flow = self.unreachable_flow;
            } else {
                // If we have an IIFE return target and return statements in the try or catch blocks, add a control
                // flow that goes back through the finally block and back through only the return statements.
                if self.current_return_target.is_some() && !return_antecedents.is_empty() {
                    let reduce = self.create_reduce_label(
                        finally_label,
                        &return_antecedents,
                        self.current_flow,
                    );
                    self.add_antecedent(self.current_return_target, reduce);
                }
                // If we have an outer exception target (i.e. a containing try-finally or try-catch-finally), add a
                // control flow that goes back through the finally block and back through each possible exception source.
                if self.current_exception_target.is_some() && !exception_antecedents.is_empty() {
                    let reduce = self.create_reduce_label(
                        finally_label,
                        &exception_antecedents,
                        self.current_flow,
                    );
                    self.add_antecedent(self.current_exception_target, reduce);
                }
                // If the end of the finally block is reachable, but the end of the try and catch blocks are not,
                // convert the current flow to unreachable. For example, 'try { return 1; } finally { ... }' should
                // result in an unreachable current control flow.
                if !normal_exit_antecedents.is_empty() {
                    self.current_flow = self.create_reduce_label(
                        finally_label,
                        &normal_exit_antecedents,
                        self.current_flow,
                    );
                } else {
                    self.current_flow = self.unreachable_flow;
                }
            }
        } else {
            self.current_flow = self.finish_flow_label(normal_exit_label);
        }
    }

    // Go: binder/binder.go:2096 bindSwitchStatement
    pub fn bind_switch_statement(&mut self, node: Node) {
        let post_switch_label = self.create_branch_label();
        self.bind(node.expression(self.ast));
        // SUBMILLI INTERVENTION (O-132): the binder binds a `case`'s test
        // off the flow, from the switch's start, and takes the flow back
        // after it (`bindCaseOrDefaultClause`), so the tests' calls are on
        // no path to a clause or past the switch: in `submilli` mode each
        // test is a call node of its range before the switch's clauses (a
        // test may run before any clause, as far as a walk asks);
        // Go: binder/binder.go:bindSwitchStatement
        if self.call_sites {
            let case_block = node.case_block(self.ast);
            for clause in case_block.clauses(self.ast).nodes(self.ast) {
                let test = clause.expression(self.ast);
                if test.is_some() {
                    self.note_call(test);
                }
            }
        }
        let save_break_target = self.current_break_target;
        let save_pre_switch_case_flow = self.pre_switch_case_flow;
        self.current_break_target = post_switch_label;
        self.pre_switch_case_flow = self.current_flow;
        let case_block = node.case_block(self.ast);
        // SUBMILLI INTERVENTION (O-187): the writes of the tests are kept
        // (`start_case_writes`, row `case-test-assignment`); Go:
        // binder/binder.go:bindSwitchStatement
        let save_case_writes = self.start_case_writes(case_block);
        self.bind(case_block);
        self.add_antecedent(post_switch_label, self.current_flow);
        let has_default = case_block
            .clauses(self.ast)
            .nodes(self.ast)
            .iter()
            .any(|c| c.kind(self.ast) == SyntaxKind::DefaultClause);
        if !has_default {
            let clause_flow = self.create_flow_switch_clause(self.pre_switch_case_flow, node, 0, 0);
            self.add_antecedent(post_switch_label, clause_flow);
        }
        self.current_break_target = save_break_target;
        self.pre_switch_case_flow = save_pre_switch_case_flow;
        self.current_flow = self.finish_flow_label(post_switch_label);
        // SUBMILLI INTERVENTION (O-187): past the switch, a variable a test
        // assigned has its declared type (`past_case_writes`, row
        // `case-test-assignment`); Go: binder/binder.go:bindSwitchStatement
        self.current_flow = self.past_case_writes(self.current_flow, CaseWritesReach::SoFar);
        self.case_writes = save_case_writes;
    }

    // SUBMILLI INTERVENTION (O-187): in `submilli` mode (`call_sites`) a
    // `switch` with a test has a holder of the writes of its tests
    // (`SUBMILLI_CASE_WRITES`, its node the case block): the binder binds
    // a test off the flow, from the switch's start, and takes the flow
    // back after it (`bind_case_or_default_clause`), so an assignment in a
    // test narrows nothing past it, and a read keeps the narrowing of
    // before the switch though the test assigned the variable (row
    // `case-test-assignment`). The holder's antecedents are the writes of
    // its tests make (`note_case_test_write`, in the
    // functions they hold too) and the holders, so filled, of the
    // `switch`es in its tests (its antecedent the holder of the switch
    // whose test holds it); a reset node of it (`past_case_writes`) is
    // where the variables they write have their declared type. The
    // `switch` as it was, to give back; nothing in `pin` mode; Go:
    // binder/binder.go:bindSwitchStatement
    fn start_case_writes(&mut self, case_block: Node) -> CaseWrites {
        let saved = self.case_writes;
        self.case_writes = CaseWrites {
            holder: None,
            test_holder: saved.test_holder,
            test_flow: None,
            test_written: 0,
            early_default: false,
            in_default: false,
        };
        if !self.call_sites {
            return saved;
        }
        let ast = self.ast;
        let clauses = case_block.clauses(ast).nodes(ast);
        if !clauses
            .iter()
            .any(|clause| clause.expression(ast).is_some())
        {
            return saved;
        }
        // (A `default` before a `case` runs after every test, including
        // the later ones, which are bound after its statements: the
        // statements of its clauses start past a reset node of them all,
        // `bind_case_or_default_clause`.)
        let default_index = clauses
            .iter()
            .position(|clause| clause.kind(ast) == SyntaxKind::DefaultClause);
        self.case_writes.early_default =
            default_index.is_some_and(|index| index.saturating_add(1) < clauses.len());
        self.case_writes.holder = Some(self.new_flow_node_ex(
            FlowFlags::SUBMILLI_CASE_WRITES,
            case_block,
            saved.test_holder.unwrap_or(FlowNodeId::NIL),
        ));
        saved
    }

    // SUBMILLI INTERVENTION (O-187): the assignment `write`, made in a test
    // of the `switch` whose holder is `CaseWrites::test_holder`, goes on that
    // holder, of a variable or of a property path; a holder that had none
    // goes on its own holder's list the same way, so a holder lists its
    // `switch`es' holders that hold a write. Nothing outside a test and in
    // `pin` mode (no holder); Go: binder/binder.go:bindAssignmentTargetFlow
    fn note_case_test_write(&mut self, write: FlowNodeId) {
        let Some(mut holder) = self.case_writes.test_holder else {
            return;
        };
        let mut entry = write;
        while holder.is_some() {
            let flow = self.flow_mut(holder);
            let first = flow.antecedents.is_empty();
            flow.antecedents.push(entry);
            if !first {
                break;
            }
            entry = holder;
            holder = flow.antecedent;
        }
    }

    // SUBMILLI INTERVENTION (O-187): the flow past `flow` where a variable
    // the tests of the `switch` being bound assign, the ones `reach`
    // names, has its declared type (row `case-test-assignment`): a reset
    // node (`ASSIGNMENT` and `SUBMILLI_CASE_WRITES`, its node the case
    // block, its antecedents those of `CaseWritesCovered::reset_antecedents`),
    // which every other walk passes as an assignment of no reference it
    // walks; `flow` where the tests bound so far wrote nothing (for
    // `SoFar`), where it is unreachable and in `pin` mode (no holder);
    // Go: binder/binder.go:bindCaseOrDefaultClause
    fn past_case_writes(&mut self, flow: FlowNodeId, reach: CaseWritesReach) -> FlowNodeId {
        let Some(holder) = self.case_writes.holder else {
            return flow;
        };
        if flow.is_nil()
            || self.flow(flow).flags.intersects(FlowFlags::UNREACHABLE)
            || reach == CaseWritesReach::SoFar && self.flow(holder).antecedents.is_empty()
        {
            return flow;
        }
        self.set_flow_node_referenced(flow);
        let case_block = self.flow(holder).node;
        let covered = match reach {
            CaseWritesReach::Every => CaseWritesCovered::All,
            CaseWritesReach::SoFar => CaseWritesCovered::First(
                u64::try_from(self.flow(holder).antecedents.len()).unwrap_or(u64::MAX),
            ),
        };
        let reset = self.new_flow_node_ex(
            FlowFlags::ASSIGNMENT | FlowFlags::SUBMILLI_CASE_WRITES,
            case_block,
            flow,
        );
        self.flow_mut(reset).antecedents = covered.reset_antecedents(holder);
        reset
    }

    // Go: binder/binder.go:2117 bindCaseBlock
    pub fn bind_case_block(&mut self, node: Node) {
        let switch_statement = node.parent(self.ast);
        let clauses = node.clauses(self.ast).nodes(self.ast);
        let is_narrowing_switch = switch_statement.expression(self.ast).kind(self.ast)
            == SyntaxKind::TrueKeyword
            || is_narrowing_expression(self.ast, switch_statement.expression(self.ast));
        // Go `int` clause indices; a source has fewer than 2^31 clauses.
        let clause_index = |index: usize| i32::try_from(index).unwrap_or(i32::MAX);
        let mut fallthrough_flow: FlowNodeId = self.unreachable_flow;
        let mut i = 0usize;
        while i < clauses.len() {
            let clause_start = i;
            while clauses.get(i).statements(self.ast).is_empty()
                && i.saturating_add(1) < clauses.len()
            {
                if fallthrough_flow == self.unreachable_flow {
                    self.current_flow = self.pre_switch_case_flow;
                }
                self.bind(clauses.get(i));
                i = i.saturating_add(1);
            }
            let pre_case_label = self.create_branch_label();
            let mut pre_case_flow = self.pre_switch_case_flow;
            if is_narrowing_switch {
                pre_case_flow = self.create_flow_switch_clause(
                    self.pre_switch_case_flow,
                    switch_statement,
                    clause_index(clause_start),
                    clause_index(i.saturating_add(1)),
                );
            }
            self.add_antecedent(pre_case_label, pre_case_flow);
            self.add_antecedent(pre_case_label, fallthrough_flow);
            self.current_flow = self.finish_flow_label(pre_case_label);
            let clause = clauses.get(i);
            self.bind(clause);
            fallthrough_flow = self.current_flow;
            if !self
                .flow_flags(self.current_flow)
                .intersects(FlowFlags::UNREACHABLE)
                && i.saturating_add(1) != clauses.len()
            {
                // PORT: Go `clause.AsCaseOrDefaultClause().FallthroughFlowNode`. `NodeBindData` has no
                // separate field, and case/default clauses have no Go `FlowNodeData`, so the fallthrough
                // flow node is stored in the clause's `flow_node` slot (read it with `clause.flow_node()`).
                let current_flow = self.current_flow;
                self.set_node_flow(clause, current_flow);
            }
            i = i.saturating_add(1);
        }
    }

    // Go: binder/binder.go:2148 bindCaseOrDefaultClause
    pub fn bind_case_or_default_clause(&mut self, node: Node) {
        let expression = node.expression(self.ast);
        if expression.is_some() {
            let save_current_flow = self.current_flow;
            // SUBMILLI INTERVENTION (O-187): once a test wrote, the later
            // ones start past a reset node of the switch's start that
            // covers the writes of the tests before them, and the test's
            // writes go on the switch's holder (row
            // `case-test-assignment`); Go:
            // binder/binder.go:bindCaseOrDefaultClause
            let writes = self.case_writes;
            self.current_flow = writes.test_flow.unwrap_or(self.pre_switch_case_flow);
            if writes.holder.is_some() {
                self.case_writes.test_holder = writes.holder;
            }
            self.bind(expression);
            self.case_writes.test_holder = writes.test_holder;
            if let Some(holder) = writes.holder {
                let written = self.flow(holder).antecedents.len();
                if written > writes.test_written {
                    self.case_writes.test_flow = Some(
                        self.past_case_writes(self.pre_switch_case_flow, CaseWritesReach::SoFar),
                    );
                    self.case_writes.test_written = written;
                }
            }
            self.current_flow = save_current_flow;
        }
        let statements = node.statements(self.ast).to_vec();
        // SUBMILLI INTERVENTION (O-187): the statements start past the
        // writes of the tests bound so far, those of a `default`'s clauses
        // (the `default`, or a `case` after it with no statement between)
        // past those of every test where a `case` follows it (row
        // `case-test-assignment`); Go:
        // binder/binder.go:bindCaseOrDefaultClause
        if node.kind(self.ast) == SyntaxKind::DefaultClause {
            self.case_writes.in_default = true;
        }
        if !statements.is_empty() {
            let reach = if self.case_writes.early_default && self.case_writes.in_default {
                CaseWritesReach::Every
            } else {
                CaseWritesReach::SoFar
            };
            self.case_writes.in_default = false;
            self.current_flow = self.past_case_writes(self.current_flow, reach);
        }
        self.bind_each(&statements);
    }

    // Go: binder/binder.go:2159 bindExpressionStatement
    pub fn bind_expression_statement(&mut self, node: Node) {
        let expression = node.expression(self.ast);
        self.bind(expression);
        self.maybe_bind_expression_flow_if_call(expression);
    }

    // Go: binder/binder.go:2165 maybeBindExpressionFlowIfCall
    pub fn maybe_bind_expression_flow_if_call(&mut self, node: Node) {
        // A top level or comma expression call expression with a dotted function name and at least one argument
        // is potentially an assertion and is therefore included in the control flow.
        if is_call_expression(self.ast, node) {
            let expression = node.expression(self.ast);
            if expression.kind(self.ast) != SyntaxKind::SuperKeyword
                && is_dotted_name(self.ast, expression)
            {
                self.current_flow = self.create_flow_call(self.current_flow, node);
            }
        }
    }

    // Go: binder/binder.go:2175 bindLabeledStatement
    pub fn bind_labeled_statement(&mut self, node: Node) {
        let label = node.label(self.ast);
        let post_statement_label = self.create_branch_label();
        self.active_label_list = Some(Rc::new(ActiveLabel {
            next: self.active_label_list.take(),
            name: label.text(self.ast).to_string(),
            break_target: post_statement_label,
            continue_target: Cell::new(FlowNodeId::NIL),
            referenced: Cell::new(false),
        }));
        self.bind(label);
        self.bind(node.statement(self.ast));
        // The statement's bind pops what it pushes, so the label is on top.
        match self.active_label_list.clone() {
            Some(active) => {
                if !active.referenced.get() {
                    // Mark the label as unused; the checker will decide whether to report it
                    self.add_node_flags(label, NodeFlags::UNREACHABLE);
                }
                self.active_label_list = active.next.clone();
            }
            None => self
                .ast
                .fail("bindLabeledStatement: the active label list is empty"),
        }
        self.add_antecedent(post_statement_label, self.current_flow);
        self.current_flow = self.finish_flow_label(post_statement_label);
    }

    // Go: binder/binder.go:2196 bindPrefixUnaryExpressionFlow
    pub fn bind_prefix_unary_expression_flow(&mut self, node: Node) {
        let operator = node.operator(self.ast);
        if operator == SyntaxKind::ExclamationToken {
            let save_true_target = self.current_true_target;
            self.current_true_target = self.current_false_target;
            self.current_false_target = save_true_target;
            self.bind_each_child(node);
            self.current_false_target = self.current_true_target;
            self.current_true_target = save_true_target;
        } else {
            self.bind_each_child(node);
            if operator == SyntaxKind::PlusPlusToken || operator == SyntaxKind::MinusMinusToken {
                self.bind_assignment_target_flow(node.operand(self.ast));
            }
        }
    }

    // Go: binder/binder.go:2213 bindPostfixUnaryExpressionFlow
    pub fn bind_postfix_unary_expression_flow(&mut self, node: Node) {
        let operator = node.operator(self.ast);
        self.bind_each_child(node);
        if operator == SyntaxKind::PlusPlusToken || operator == SyntaxKind::MinusMinusToken {
            self.bind_assignment_target_flow(node.operand(self.ast));
        }
    }

    // Go: binder/binder.go:2221 bindDestructuringAssignmentFlow
    // PERF: binderview1. `expr` holds the fields of the node (Go
    // `node.AsBinaryExpression()`), read once.
    pub fn bind_destructuring_assignment_flow(&mut self, expr: &BinaryView) {
        if self.in_assignment_pattern {
            self.in_assignment_pattern = false;
            self.bind(expr.operator_token);
            self.bind(expr.right);
            self.in_assignment_pattern = true;
            self.bind(expr.left);
        } else {
            self.in_assignment_pattern = true;
            self.bind(expr.left);
            self.in_assignment_pattern = false;
            self.bind(expr.operator_token);
            self.bind(expr.right);
        }
        self.bind_assignment_target_flow(expr.left);
    }

    // Go: binder/binder.go:2241 bindBinaryExpressionFlow
    // PERF: binderview1. `expr` holds the fields of `node`, read once.
    // PORT: issue #99. Go binds an operand that is a BinaryExpression by
    // recursion (bind, bindChildren, bindBinaryExpressionFlow, and for a
    // logical operator bindLogicalLikeExpression and bindCondition), 3 to 5
    // frames for each level of a chain. A long chain overflows a small host
    // stack (wasm). When an operand is a BinaryExpression, the binary frames
    // (`BindBinaryFrame`) bind the chain instead: the same calls in Go's
    // order, with a heap frame for each BinaryExpression operand.
    pub fn bind_binary_expression_flow(&mut self, node: Node, expr: &BinaryView) {
        let ast = self.ast;
        if expr.left.kind(ast) == SyntaxKind::BinaryExpression
            || expr.right.kind(ast) == SyntaxKind::BinaryExpression
        {
            let mut frames = BindFrames::new(self);
            frames.push_flow(ast, node, *expr, None);
            frames.run(ast);
            return;
        }
        let operator = expr.operator;
        if is_logical_or_coalescing_binary_operator(operator)
            || is_logical_or_coalescing_assignment_operator(operator)
        {
            let top_level = is_top_level_logical_expression(ast, node);
            // SUBMILLI INTERVENTION (O-128): a `??` in a condition is bound
            // as a value, then tests nothing (`coalescing_condition`); Go:
            // binder/binder.go:bindBinaryExpressionFlow
            let condition = (!top_level)
                .then(|| self.coalescing_condition(node, operator))
                .flatten();
            if top_level || condition.is_some() {
                let post_expression_label = self.create_branch_label();
                let save_current_flow = self.current_flow;
                let save_has_flow_effects = self.has_flow_effects;
                let save_noted_calls = self.noted_calls;
                self.has_flow_effects = false;
                self.bind_logical_like_expression(
                    node,
                    expr,
                    post_expression_label,
                    post_expression_label,
                );
                if self.has_flow_effects {
                    self.current_flow = self.finish_flow_label(post_expression_label);
                } else {
                    self.current_flow = save_current_flow;
                    // SUBMILLI INTERVENTION (O-132): the operands' calls stay
                    // on the flow the binder takes back (`note_calls_of`);
                    // Go: binder/binder.go:bindBinaryExpressionFlow
                    self.note_calls_of(node, save_noted_calls);
                }
                self.has_flow_effects = self.has_flow_effects || save_has_flow_effects;
                // SUBMILLI INTERVENTION (O-128): the value's flow goes to
                // both branches of the condition (`coalescing_condition_flows`);
                // Go: binder/binder.go:bindBinaryExpressionFlow
                if let Some((true_target, false_target)) = condition {
                    self.coalescing_condition_flows(node, true_target, false_target);
                }
            } else {
                self.bind_logical_like_expression(
                    node,
                    expr,
                    self.current_true_target,
                    self.current_false_target,
                );
            }
        } else {
            let left = expr.left;
            let right = expr.right;
            self.bind(left);
            if operator == SyntaxKind::CommaToken {
                self.maybe_bind_expression_flow_if_call(left);
            }
            self.bind(expr.operator_token);
            self.bind(right);
            self.bind_binary_expression_flow_end(node, expr);
        }
    }

    /// The end of the non-logical arm of `bind_binary_expression_flow`,
    /// after Right is bound (Go binder.go:2268-2279): the comma call flow,
    /// then the assignment flow.
    #[inline]
    fn bind_binary_expression_flow_end(&mut self, node: Node, expr: &BinaryView) {
        let operator = expr.operator;
        let left = expr.left;
        if operator == SyntaxKind::CommaToken {
            self.maybe_bind_expression_flow_if_call(expr.right);
        }
        let ast = self.ast;
        if is_assignment_operator(operator)
            && !work::counted(ast, |steps| is_assignment_target_counted(ast, node, steps))
        {
            self.bind_assignment_target_flow(left);
            if operator == SyntaxKind::EqualsToken
                && left.kind(self.ast) == SyntaxKind::ElementAccessExpression
            {
                if is_narrowable_operand(self.ast, left.expression(self.ast)) {
                    self.current_flow = self.create_flow_mutation(
                        FlowFlags::ARRAY_MUTATION,
                        self.current_flow,
                        node,
                    );
                }
            }
        }
    }

    /// The end of `bind_logical_like_expression`, after Right is bound (Go
    /// binder.go:2295-2297): a logical assignment adds its assignment flow
    /// and its own condition flows.
    #[inline]
    fn bind_logical_like_expression_end(
        &mut self,
        node: Node,
        expr: &BinaryView,
        true_target: FlowNodeId,
        false_target: FlowNodeId,
    ) {
        if is_logical_or_coalescing_assignment_operator(expr.operator) {
            self.bind_assignment_target_flow(expr.left);
            let true_flow =
                self.create_flow_condition(FlowFlags::TRUE_CONDITION, self.current_flow, node);
            self.add_antecedent(true_target, true_flow);
            let false_flow =
                self.create_flow_condition(FlowFlags::FALSE_CONDITION, self.current_flow, node);
            self.add_antecedent(false_target, false_flow);
        }
    }

    // SUBMILLI INTERVENTION (O-128): in `submilli` mode (`call_sites`) a
    // `??` (not `??=`) in a condition (of a statement or `? :`, or an
    // operand of `&&` or `||`, through parentheses and `!`; not an operand
    // of a `??` nor an optional chain's expression, whose targets are of
    // whether the value is nullish, which the pin's narrowing of the left
    // operand tests) narrows nothing in
    // either branch: the pin binds it as `||`, its left operand's true
    // flow (tested as not nullish) to the condition's true branch and its
    // right operand's flows to both, so the false branch takes the left
    // operand as nullish and the right operand's tests as run, though
    // JavaScript takes it for a left operand of `0`, `""` or `false` too
    // (row `coalesce-condition-narrowing`). It is bound as a value, as
    // where it is no condition (the reads in its right operand keep the
    // left operand's nullish narrowing, which holds there), and the
    // condition's targets, `None` otherwise, get its flow after it
    // (`coalescing_condition_flows`); Go: binder/binder.go:bindBinaryExpressionFlow
    fn coalescing_condition(
        &self,
        node: Node,
        operator: SyntaxKind,
    ) -> Option<(FlowNodeId, FlowNodeId)> {
        if !self.call_sites || operator != SyntaxKind::QuestionQuestionToken {
            return None;
        }
        is_truth_tested(self.ast, node)
            .then_some((self.current_true_target, self.current_false_target))
    }

    // SUBMILLI INTERVENTION (O-205): in `submilli` mode (`call_sites`) the
    // way into the false branch of a `??=` in a condition that the pin's
    // flow lacks: the pin binds it as `||=`, a left side that is not
    // `null` or `undefined` to the true branch alone, though its value may
    // be `0`, `""` or `false`, with the right side not run (row
    // `coalesce-assignment-narrowing`). `node` is the `??=`, whose left side
    // is bound (`add_left_way`); Go:
    // binder/binder.go:bindLogicalLikeExpression
    fn bind_falsy_left_way(&mut self, node: Node, expr: &BinaryView, false_target: FlowNodeId) {
        if !self.call_sites
            || expr.operator != SyntaxKind::QuestionQuestionEqualsToken
            || !is_truth_tested(self.ast, node)
        {
            return;
        }
        let present =
            self.create_flow_condition(FlowFlags::TRUE_CONDITION, self.current_flow, expr.left);
        self.add_left_way(FlowFlags::FALSE_CONDITION, node, present, false_target);
    }

    // SUBMILLI INTERVENTION (O-206): notes that the value of the logical
    // expression before the `?.` of `chain` is the one the chain reads its
    // member of, at `target`, where it is there: in `submilli` mode
    // (`call_sites`; row `optional-chain-condition-narrowing`, and of a
    // chain that is no condition row `and-assignment-narrowing`, O-210); Go:
    // binder/binder.go:bindOptionalChain
    fn note_present_operand(&mut self, chain: Node, target: FlowNodeId) {
        if !self.call_sites {
            return;
        }
        // (The chain's own condition nodes give the whole value's flow to
        // `target`, and with it the last operand's.)
        let present = PresentTarget {
            target,
            has_last: true,
        };
        let operand = skip_parentheses(self.ast, chain.expression(self.ast));
        if self.passes_present(operand, present) {
            self.present_value = Some((operand, present));
        }
    }

    // SUBMILLI INTERVENTION (O-589): where the falsy flow of the value before
    // the `?.` of `chain` goes, `falsy` in the pin: of a `!` of a logical
    // expression, whose operands the pin binds to the branches of the whole
    // condition, into the member read at `target` too, as its `false` is there
    // (`enter_operand`, `leave_operand_way`; row
    // `negated-chain-condition-narrowing`); Go:
    // binder/binder.go:bindOptionalChain
    fn enter_negated_operand(
        &mut self,
        chain: Node,
        target: FlowNodeId,
        falsy: FlowNodeId,
    ) -> OperandWay {
        let operand = skip_parentheses(self.ast, chain.expression(self.ast));
        let present =
            (self.call_sites && is_negated_logical(self.ast, operand)).then_some(PresentTarget {
                target,
                has_last: true,
            });
        self.enter_operand(operand, present, falsy)
    }

    /// Whether the value of `operand`, no parenthesis, is that of one of its
    /// own operands, each of which is bound with targets of its own: those
    /// that may be falsy have their ways within it. A `??` in a condition is
    /// bound as a value (`coalescing_condition`), and so is the right side
    /// of an assignment, whose other operand alone is falsy before the
    /// assignment.
    fn passes_present(&self, operand: Node, present: PresentTarget) -> bool {
        let ast = self.ast;
        if operand.kind(ast) != SyntaxKind::BinaryExpression {
            return false;
        }
        match operand.operator_token(ast).kind(ast) {
            SyntaxKind::AmpersandAmpersandToken | SyntaxKind::BarBarToken => true,
            SyntaxKind::QuestionQuestionToken => !is_truth_tested(ast, operand),
            SyntaxKind::AmpersandAmpersandEqualsToken => present.has_last,
            _ => false,
        }
    }

    // SUBMILLI INTERVENTION (O-210): where the falsy flow of the left operand
    // of the logical expression `node` goes, `falsy` in the pin, bound next
    // with `truthy` for its other flow; and where the value of `node` is
    // read, if that is noted; Go: binder/binder.go:bindLogicalLikeExpression
    fn enter_left_operand(
        &mut self,
        node: Node,
        expr: &BinaryView,
        (truthy, falsy): (FlowNodeId, FlowNodeId),
    ) -> OperandWay {
        let present = self
            .present_value
            .and_then(|(value, present)| (value == node).then_some(present));
        // (The value of a falsy left operand is that of a `&&`, whatever
        // reads it; that of a `??`'s, where it is there, too.)
        let of_left = match expr.operator {
            SyntaxKind::AmpersandAmpersandToken | SyntaxKind::AmpersandAmpersandEqualsToken => {
                present.map(|present| present.target)
            }
            SyntaxKind::QuestionQuestionToken if self.call_sites => {
                let left = skip_parentheses(self.ast, expr.left);
                (is_logical_or_coalescing_binary_expression(self.ast, left)
                    || is_logical_or_coalescing_assignment_expression(self.ast, left))
                .then_some(truthy)
            }
            _ => None,
        };
        let of_left = of_left.map(|target| PresentTarget {
            target,
            has_last: false,
        });
        OperandWay {
            present,
            ..self.enter_operand(expr.left, of_left, falsy)
        }
    }

    /// [`Self::enter_left_operand`] of the right operand, whose value is that
    /// of `node` too.
    fn enter_right_operand(
        &mut self,
        expr: &BinaryView,
        present: Option<PresentTarget>,
        falsy: FlowNodeId,
    ) -> OperandWay {
        let is_assignment = is_logical_or_coalescing_assignment_operator(expr.operator);
        self.enter_operand(expr.right, present.filter(|_| !is_assignment), falsy)
    }

    /// Where the falsy flow of `operand`, `falsy` in the pin, goes: to a label
    /// of its own where its value is read at `present` too, which
    /// `leave_operand_way` gives both; to `falsy` where its own operands
    /// have their ways, noted for it. (The `!` of a logical expression binds
    /// that one's operands with the targets of its own, so the chain's
    /// condition nodes do not give its value's flow: it has its way here.)
    fn enter_operand(
        &mut self,
        operand: Node,
        present: Option<PresentTarget>,
        falsy: FlowNodeId,
    ) -> OperandWay {
        let mut way = OperandWay {
            present: None,
            falsy,
            own: None,
        };
        let Some(present) = present else {
            return way;
        };
        let operand = skip_parentheses(self.ast, operand);
        if self.passes_present(operand, present) {
            self.present_value = Some((operand, present));
        } else if !present.has_last || is_negated_logical(self.ast, operand) {
            way.falsy = self.create_branch_label();
            way.own = Some((operand, present.target));
        }
        way
    }

    // SUBMILLI INTERVENTION (O-206): the way that the pin's flow lacks into
    // the member read of `(a && b)?.c`: a falsy `a` is the value of the
    // `&&`, which is there where it is `0`, `""` or `false`, though the pin
    // gives its flow to the false branch alone (row
    // `optional-chain-condition-narrowing`); and past a `??` whose left
    // operand is a logical expression, whose value may be such a one of any
    // operand of it, though the pin gives that flow to the right side alone
    // (row `and-assignment-narrowing`, O-210). `way` is of an operand bound
    // with `way.falsy` for its falsy flow, which goes to `falsy` as in the
    // pin; Go: binder/binder.go:bindLogicalLikeExpression
    fn leave_operand_way(&mut self, way: OperandWay, falsy: FlowNodeId) {
        let Some((operand, target)) = way.own else {
            return;
        };
        let flow = self.finish_flow_label(way.falsy);
        self.add_antecedent(falsy, flow);
        self.add_left_way(FlowFlags::TRUE_CONDITION, operand, flow, target);
    }

    /// Adds to `target` a way of an operand that the pin's flow lacks, a
    /// condition node of its own kind (`FlowFlags::SUBMILLI_LEFT_WAY`) of
    /// `node` past `flow`, which the checker types
    /// (`Checker::type_at_left_way`).
    fn add_left_way(
        &mut self,
        branch: FlowFlags,
        node: Node,
        flow: FlowNodeId,
        target: FlowNodeId,
    ) {
        if self.flow(flow).flags.intersects(FlowFlags::UNREACHABLE) {
            return;
        }
        self.set_flow_node_referenced(flow);
        let way = self.new_flow_node_ex(branch | FlowFlags::SUBMILLI_LEFT_WAY, node, flow);
        self.add_antecedent(target, way);
    }

    // SUBMILLI INTERVENTION (O-128): the flows a condition `node` that is a
    // `??` bound as a value gives its branches: the flow after it, which a
    // `??` does not narrow (`isNarrowingExpression`), with a condition's
    // node of its own where the pin's binding of an operand has one, so
    // that a read past it can be told the narrowing TypeScript gives there
    // (`Checker::passes_coalescing`); Go: binder/binder.go:bindCondition
    fn coalescing_condition_flows(
        &mut self,
        node: Node,
        true_target: FlowNodeId,
        false_target: FlowNodeId,
    ) {
        let ast = self.ast;
        let after = self.current_flow;
        // (The operands the pin tests, from the last.)
        let mut narrows = false;
        let mut at = node;
        while !narrows
            && is_binary_expression(ast, at)
            && at.operator_token(ast).kind(ast) == SyntaxKind::QuestionQuestionToken
        {
            narrows = is_narrowing_expression(ast, at.right(ast));
            at = skip_parentheses(ast, at.left(ast));
        }
        narrows = narrows || is_narrowing_expression(ast, at);
        if !narrows || self.flow(after).flags.intersects(FlowFlags::UNREACHABLE) {
            self.add_antecedent(true_target, after);
            self.add_antecedent(false_target, after);
            return;
        }
        self.set_flow_node_referenced(after);
        let true_flow = self.new_flow_node_ex(FlowFlags::TRUE_CONDITION, node, after);
        self.add_antecedent(true_target, true_flow);
        let false_flow = self.new_flow_node_ex(FlowFlags::FALSE_CONDITION, node, after);
        self.add_antecedent(false_target, false_flow);
    }

    // Go: binder/binder.go:2283 bindLogicalLikeExpression
    // PERF: binderview1. `expr` holds the fields of `node`, read once.
    pub fn bind_logical_like_expression(
        &mut self,
        node: Node,
        expr: &BinaryView,
        true_target: FlowNodeId,
        false_target: FlowNodeId,
    ) {
        let pre_right_label = self.create_branch_label();
        let (truthy, falsy) =
            left_operand_targets(expr.operator, pre_right_label, (true_target, false_target));
        // SUBMILLI INTERVENTION (O-206): a falsy operand has a label of its
        // own where its value is read elsewhere too (`enter_left_operand`);
        // Go: binder/binder.go:bindLogicalLikeExpression
        let left = self.enter_left_operand(node, expr, (truthy, falsy));
        self.bind_condition(expr.left, truthy, left.falsy);
        // SUBMILLI INTERVENTION (O-205): the ways of the left operand that
        // the pin lacks (`bind_falsy_left_way`, `leave_operand_way`); Go:
        // binder/binder.go:bindLogicalLikeExpression
        self.bind_falsy_left_way(node, expr, false_target);
        self.leave_operand_way(left, falsy);
        self.current_flow = self.finish_flow_label(pre_right_label);
        self.bind(expr.operator_token);
        // SUBMILLI INTERVENTION (O-210): as the left operand's; Go:
        // binder/binder.go:bindLogicalLikeExpression
        let right = self.enter_right_operand(expr, left.present, false_target);
        if is_logical_or_coalescing_assignment_operator(expr.operator) {
            self.do_with_conditional_branches(
                &mut Binder::bind,
                expr.right,
                true_target,
                false_target,
            );
        } else {
            self.bind_condition(expr.right, true_target, right.falsy);
        }
        // SUBMILLI INTERVENTION (O-206): as the left operand's; Go:
        // binder/binder.go:bindLogicalLikeExpression
        self.leave_operand_way(right, false_target);
        self.bind_logical_like_expression_end(node, expr, true_target, false_target);
    }

    // Go: binder/binder.go:2303 bindDeleteExpressionFlow
    pub fn bind_delete_expression_flow(&mut self, node: Node) {
        self.bind_each_child(node);
        if node.expression(self.ast).kind(self.ast) == SyntaxKind::PropertyAccessExpression {
            self.bind_assignment_target_flow(node.expression(self.ast));
        }
    }

    // Go: binder/binder.go:2311 bindConditionalExpressionFlow
    pub fn bind_conditional_expression_flow(&mut self, node: Node) {
        let true_label = self.create_branch_label();
        let false_label = self.create_branch_label();
        let post_expression_label = self.create_branch_label();
        let save_current_flow = self.current_flow;
        let save_has_flow_effects = self.has_flow_effects;
        let save_noted_calls = self.noted_calls;
        self.has_flow_effects = false;
        self.bind_condition(node.condition(self.ast), true_label, false_label);
        self.current_flow = self.finish_flow_label(true_label);
        self.bind(node.question_token(self.ast));
        self.bind(node.when_true(self.ast));
        self.add_antecedent(post_expression_label, self.current_flow);
        self.current_flow = self.finish_flow_label(false_label);
        self.bind(node.colon_token(self.ast));
        self.bind(node.when_false(self.ast));
        self.add_antecedent(post_expression_label, self.current_flow);
        if self.has_flow_effects {
            self.current_flow = self.finish_flow_label(post_expression_label);
        } else {
            self.current_flow = save_current_flow;
            // SUBMILLI INTERVENTION (O-132): the branches' calls stay on the
            // flow the binder takes back (`note_calls_of`); Go:
            // binder/binder.go:bindConditionalExpressionFlow
            self.note_calls_of(node, save_noted_calls);
        }
        self.has_flow_effects = self.has_flow_effects || save_has_flow_effects;
    }

    // Go: binder/binder.go:2336 bindVariableDeclarationFlow
    pub fn bind_variable_declaration_flow(&mut self, node: Node) {
        self.bind_each_child(node);
        if node.initializer(self.ast).is_some()
            || is_for_in_or_of_statement(self.ast, node.parent(self.ast).parent(self.ast))
        {
            self.bind_initialized_variable_flow(node);
        }
    }

    // Go: binder/binder.go:2343 bindInitializedVariableFlow
    pub fn bind_initialized_variable_flow(&mut self, node: Node) {
        let mut name = Node::NIL;
        match node.kind(self.ast) {
            SyntaxKind::VariableDeclaration => {
                name = node.name(self.ast);
            }
            SyntaxKind::BindingElement => {
                name = node.name(self.ast);
            }
            _ => {}
        }
        if name.is_some() && is_binding_pattern(self.ast, name) {
            for child in name.elements(self.ast).iter() {
                self.bind_initialized_variable_flow(child);
            }
        } else {
            self.current_flow =
                self.create_flow_mutation(FlowFlags::ASSIGNMENT, self.current_flow, node);
        }
    }

    // Go: binder/binder.go:2360 bindAccessExpressionFlow
    pub fn bind_access_expression_flow(&mut self, node: Node) {
        if is_optional_chain(self.ast, node) {
            self.bind_optional_chain_flow(node);
        } else {
            self.bind_each_child(node);
        }
    }

    // Go: binder/binder.go:2368 bindOptionalChainFlow
    pub fn bind_optional_chain_flow(&mut self, node: Node) {
        if is_top_level_logical_expression(self.ast, node) {
            let post_expression_label = self.create_branch_label();
            let save_current_flow = self.current_flow;
            let save_has_flow_effects = self.has_flow_effects;
            let save_noted_calls = self.noted_calls;
            self.bind_optional_chain(node, post_expression_label, post_expression_label);
            if self.has_flow_effects {
                self.current_flow = self.finish_flow_label(post_expression_label);
            } else {
                self.current_flow = save_current_flow;
                // SUBMILLI INTERVENTION (O-132): the chain's calls stay on
                // the flow the binder takes back (`note_calls_of`); Go:
                // binder/binder.go:bindOptionalChainFlow
                self.note_calls_of(node, save_noted_calls);
            }
            self.has_flow_effects = self.has_flow_effects || save_has_flow_effects;
        } else {
            self.bind_optional_chain(node, self.current_true_target, self.current_false_target);
        }
    }

    // Go: binder/binder.go:2385 bindOptionalChain
    pub fn bind_optional_chain(
        &mut self,
        node: Node,
        true_target: FlowNodeId,
        false_target: FlowNodeId,
    ) {
        // For an optional chain, we emulate the behavior of a logical expression:
        //
        // a?.b         -> a && a.b
        // a?.b.c       -> a && a.b.c
        // a?.b?.c      -> a && a.b && a.b.c
        // a?.[x = 1]   -> a && a[x = 1]
        //
        // To do this we descend through the chain until we reach the root of a chain (the expression with a `?.`)
        // and build it's CFA graph as if it were the first condition (`a && ...`). Then we bind the rest
        // of the node as part of the "true" branch, and continue to do so as we ascend back up to the outermost
        // chain node. We then treat the entire node as the right side of the expression.
        let mut pre_chain_label = FlowNodeId::NIL;
        // SUBMILLI INTERVENTION (O-589): none where nothing is negated
        // (`enter_negated_operand`); Go: binder/binder.go:bindOptionalChain
        let mut way = OperandWay {
            falsy: false_target,
            ..OperandWay::default()
        };
        if is_optional_chain_root(self.ast, node) {
            pre_chain_label = self.create_branch_label();
            // SUBMILLI INTERVENTION (O-206): the logical expression before a
            // `?.` in a condition is there at the label
            // (`note_present_operand`); Go: binder/binder.go:bindOptionalChain
            self.note_present_operand(node, pre_chain_label);
            way = self.enter_negated_operand(node, pre_chain_label, false_target);
        }
        let optional_true_target = if pre_chain_label.is_some() {
            pre_chain_label
        } else {
            true_target
        };
        self.bind_optional_expression(node.expression(self.ast), optional_true_target, way.falsy);
        self.leave_operand_way(way, false_target);
        if pre_chain_label.is_some() {
            self.current_flow = self.finish_flow_label(pre_chain_label);
        }
        self.do_with_conditional_branches(
            &mut Binder::bind_optional_chain_rest,
            node,
            true_target,
            false_target,
        );
        if is_outermost_optional_chain(self.ast, node) {
            let true_flow =
                self.create_flow_condition(FlowFlags::TRUE_CONDITION, self.current_flow, node);
            self.add_antecedent(true_target, true_flow);
            let false_flow =
                self.create_flow_condition(FlowFlags::FALSE_CONDITION, self.current_flow, node);
            self.add_antecedent(false_target, false_flow);
        }
    }

    // Go: binder/binder.go:2412 bindOptionalExpression
    pub fn bind_optional_expression(
        &mut self,
        node: Node,
        true_target: FlowNodeId,
        false_target: FlowNodeId,
    ) {
        self.do_with_conditional_branches(&mut Binder::bind, node, true_target, false_target);
        if !is_optional_chain(self.ast, node) || is_outermost_optional_chain(self.ast, node) {
            let true_flow =
                self.create_flow_condition(FlowFlags::TRUE_CONDITION, self.current_flow, node);
            self.add_antecedent(true_target, true_flow);
            let false_flow =
                self.create_flow_condition(FlowFlags::FALSE_CONDITION, self.current_flow, node);
            self.add_antecedent(false_target, false_flow);
        }
    }

    // Go: binder/binder.go:2420 bindOptionalChainRest
    pub fn bind_optional_chain_rest(&mut self, node: Node) -> bool {
        match node.kind(self.ast) {
            SyntaxKind::PropertyAccessExpression => {
                self.bind(node.question_dot_token(self.ast));
                self.bind(node.name(self.ast));
            }
            SyntaxKind::ElementAccessExpression => {
                self.bind(node.question_dot_token(self.ast));
                self.bind(node.argument_expression(self.ast));
            }
            SyntaxKind::CallExpression => {
                self.bind(node.question_dot_token(self.ast));
                self.bind_node_list(node.type_argument_list(self.ast));
                self.bind_each(&node.arguments(self.ast).to_vec());
                // SUBMILLI INTERVENTION (O-132): a call of an optional chain
                // runs here, where its callee is there and its arguments
                // are bound: a call node in `submilli` mode (`note_call`);
                // Go: binder/binder.go:bindOptionalChainRest
                self.note_call(node);
            }
            _ => {}
        }
        false
    }

    // Go: binder/binder.go:2436 bindCallExpressionFlow
    pub fn bind_call_expression_flow(&mut self, node: Node) {
        let call_expression = node.expression(self.ast);
        if is_optional_chain(self.ast, node) {
            self.bind_optional_chain_flow(node);
        } else {
            // If the target of the call expression is a function expression or arrow function we have
            // an immediately invoked function expression (IIFE). Initialize the flowNode property to
            // the current control flow (which includes evaluation of the IIFE arguments).
            let expr = skip_parentheses(self.ast, call_expression);
            if expr.kind(self.ast) == SyntaxKind::FunctionExpression
                || expr.kind(self.ast) == SyntaxKind::ArrowFunction
            {
                self.bind_node_list(node.type_argument_list(self.ast));
                self.bind_each(&node.arguments(self.ast).to_vec());
                self.bind(call_expression);
            } else {
                self.bind_each_child(node);
                // SUBMILLI INTERVENTION (O-132): the call runs here, after
                // its operands: a call node in `submilli` mode
                // (`note_call`); Go: binder/binder.go:bindCallExpressionFlow
                self.note_call(node);
                if call_expression.kind(self.ast) == SyntaxKind::SuperKeyword {
                    self.current_flow = self.create_flow_call(self.current_flow, node);
                }
            }
        }
        if is_property_access_expression(self.ast, call_expression) {
            let access = call_expression;
            if is_identifier(self.ast, access.name(self.ast))
                && is_narrowable_operand(self.ast, access.expression(self.ast))
                && is_push_or_unshift_identifier(self.ast, access.name(self.ast))
            {
                self.current_flow =
                    self.create_flow_mutation(FlowFlags::ARRAY_MUTATION, self.current_flow, node);
            }
        }
    }

    // Go: binder/binder.go:2464 bindNonNullExpressionFlow
    pub fn bind_non_null_expression_flow(&mut self, node: Node) {
        if is_optional_chain(self.ast, node) {
            self.bind_optional_chain_flow(node);
        } else {
            self.bind_each_child(node);
        }
    }

    // Go: binder/binder.go:2472 bindBindingElementFlow
    pub fn bind_binding_element_flow(&mut self, node: Node) {
        // When evaluating a binding pattern, the initializer is evaluated before the binding pattern, per:
        // - https://tc39.es/ecma262/#sec-destructuring-binding-patterns-runtime-semantics-iteratorbindinginitialization
        //   - `BindingElement: BindingPattern Initializer?`
        // - https://tc39.es/ecma262/#sec-runtime-semantics-keyedbindinginitialization
        //   - `BindingElement: BindingPattern Initializer?`
        self.bind(node.dot_dot_dot_token(self.ast));
        self.bind(node.property_name(self.ast));
        self.bind_initializer(node.initializer(self.ast));
        self.bind(node.name(self.ast));
    }

    // Go: binder/binder.go:2485 bindParameterFlow
    pub fn bind_parameter_flow(&mut self, node: Node) {
        // PERF: query Q7-3. The node data is looked up once for the
        // `_in` field reads. Binding never changes node data.
        let d = parsed_node_data(self.ast, node);
        self.bind_modifiers(node.modifiers_in(self.ast, d));
        self.bind(node.dot_dot_dot_token(self.ast));
        self.bind(node.question_token_in(self.ast, d));
        self.bind(node.type_(self.ast));
        self.bind_initializer(node.initializer_in(self.ast, d));
        self.bind(node.name_in(self.ast, d));
    }

    // Go: binder/binder.go:2496 bindInitializer
    // a BindingElement/Parameter does not have side effects if initializers are not evaluated and used. (see GH#49759)
    pub fn bind_initializer(&mut self, node: Node) {
        if node.is_nil() {
            return;
        }
        let entry_flow = self.current_flow;
        self.bind(node);
        if entry_flow == self.unreachable_flow || entry_flow == self.current_flow {
            return;
        }
        let exit_flow = self.create_branch_label();
        self.add_antecedent(exit_flow, entry_flow);
        self.add_antecedent(exit_flow, self.current_flow);
        self.current_flow = self.finish_flow_label(exit_flow);
    }

    // Go: binder/binder.go:2511 setFlowNode
    // PORT: Go package function that writes to the node. Binder output lives
    // in the binder until the file is bound, so this is a `Binder` method.
    pub fn set_flow_node(&mut self, node: Node, flow_node: FlowNodeId) {
        if has_flow_node_data(self.ast, node) {
            self.set_node_flow(node, flow_node);
        }
    }

    // Go: binder/binder.go:2518 setReturnFlowNode
    // PORT: Binder method for the same reason as `set_flow_node`.
    pub fn set_return_flow_node(&mut self, node: Node, return_flow_node: FlowNodeId) {
        match node.kind(self.ast) {
            SyntaxKind::Constructor
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ClassStaticBlockDeclaration => {
                self.set_node_return_flow_node(node, return_flow_node);
            }
            _ => {}
        }
    }
}

/// A BinaryExpression on the binder's work stack (`Binder::binary_frames`,
/// issue #99). The frames bind a chain of BinaryExpressions with the calls
/// of Go's recursion, in Go's order: `bind` (its kind arm, then the parse
/// error flags around `bindChildren`), `bindChildren` (`inAssignmentPattern`,
/// the unreachable path), `bindBinaryExpressionFlow`, and for a logical
/// operator `bindLogicalLikeExpression` and the `bindCondition` or
/// `doWithConditionalBranches` call of each operand. Only an operand that is
/// a BinaryExpression gets a frame; any other operand is bound by the usual
/// call.
#[derive(Clone, Copy)]
pub struct BindBinaryFrame {
    node: Node,
    expr: BinaryView,
    stage: BindStage,
    /// The targets of Go `bindLogicalLikeExpression` (logical operators).
    true_target: FlowNodeId,
    false_target: FlowNodeId,
    /// Go `preRightLabel` of `bindLogicalLikeExpression`.
    pre_right_label: FlowNodeId,
    /// SUBMILLI INTERVENTION (O-206): where the falsy flow of the operand
    /// being bound goes (`Binder::enter_left_operand`,
    /// `Binder::enter_right_operand`); Go:
    /// binder/binder.go:bindLogicalLikeExpression
    way: OperandWay,
    /// What Go `bindBinaryExpressionFlow` saved for a top-level logical
    /// expression.
    top_level: Option<TopLevelLogical>,
    /// What the operand's call, `bind` and `bindChildren` saved. None for
    /// the frame of the node that `bind_binary_expression_flow` got: its
    /// callers run those steps.
    entered: Option<EnteredOperand>,
}

impl BindBinaryFrame {
    /// The targets of the left operand of a logical expression, before any
    /// way of its own.
    fn left_targets(&self) -> (FlowNodeId, FlowNodeId) {
        left_operand_targets(
            self.expr.operator,
            self.pre_right_label,
            (self.true_target, self.false_target),
        )
    }
}

/// Whether `operand` is a `!`, or more than one, of a logical expression, or
/// of an assignment by one.
fn is_negated_logical(ast: &Ast, operand: Node) -> bool {
    let mut at = operand;
    while at.kind(ast) == SyntaxKind::PrefixUnaryExpression
        && at.operator(ast) == SyntaxKind::ExclamationToken
    {
        at = skip_parentheses(ast, at.operand(ast));
    }
    at != operand
        && (is_logical_or_coalescing_binary_expression(ast, at)
            || is_logical_or_coalescing_assignment_expression(ast, at))
}

/// The targets Go `bindLogicalLikeExpression` binds the left operand of
/// `operator` with: of an `&&`, a truthy one goes to the right operand
/// (`pre_right`) and a falsy one past it; of the others, the other way.
fn left_operand_targets(
    operator: SyntaxKind,
    pre_right: FlowNodeId,
    (true_target, false_target): (FlowNodeId, FlowNodeId),
) -> (FlowNodeId, FlowNodeId) {
    match operator {
        SyntaxKind::AmpersandAmpersandToken | SyntaxKind::AmpersandAmpersandEqualsToken => {
            (pre_right, false_target)
        }
        _ => (true_target, pre_right),
    }
}

/// SUBMILLI INTERVENTION (O-206): where the value of a logical expression is
/// read, if it is there (neither `null` nor `undefined`): the member read of
/// a chain, or past a `??` (O-210); Go:
/// binder/binder.go:bindLogicalLikeExpression
#[derive(Clone, Copy)]
pub(crate) struct PresentTarget {
    target: FlowNodeId,
    /// Whether what reads the value gives `target` the flow past its last
    /// operand itself.
    has_last: bool,
}

/// SUBMILLI INTERVENTION (O-206): where the falsy flow of an operand of a
/// logical expression goes while it is bound; Go:
/// binder/binder.go:bindLogicalLikeExpression
#[derive(Clone, Copy, Default)]
struct OperandWay {
    /// Where the value of the whole expression is read, if that is noted.
    present: Option<PresentTarget>,
    /// The target of the operand's falsy flow.
    falsy: FlowNodeId,
    /// Where `falsy` is a label of the operand's own: the operand, and where
    /// its value is read.
    own: Option<(Node, FlowNodeId)>,
}

/// The next step of a `BindBinaryFrame`.
#[derive(Clone, Copy)]
enum BindStage {
    /// Bind Left (Go binder.go:2261).
    Left,
    /// Left is bound: Type, the comma call flow of Left, the operator, then
    /// Right (binder.go:2262-2267).
    Right,
    /// Right is bound (binder.go:2268-2279).
    End,
    /// Bind Left as a condition (binder.go:2285-2290).
    LogicalLeft,
    /// Left is bound: finish the pre-right label, the operator, then Right
    /// (binder.go:2291-2294, 2299).
    LogicalRight,
    /// Right is bound (binder.go:2295-2297), then the end of a top-level
    /// logical expression (binder.go:2251-2256).
    LogicalEnd,
}

/// Go `bindBinaryExpressionFlow` for a top-level logical expression.
#[derive(Clone, Copy)]
struct TopLevelLogical {
    post_expression_label: FlowNodeId,
    save_current_flow: FlowNodeId,
    save_has_flow_effects: bool,
    /// SUBMILLI INTERVENTION (O-132): the call nodes made before the
    /// expression (`Binder::note_calls_of`); Go:
    /// binder/binder.go:bindBinaryExpressionFlow
    save_noted_calls: usize,
    /// SUBMILLI INTERVENTION (O-128): of a `??` in a condition bound as a
    /// value, the condition's targets (`Binder::coalescing_condition`); Go:
    /// binder/binder.go:bindBinaryExpressionFlow
    condition: Option<(FlowNodeId, FlowNodeId)>,
}

/// How a frame binds an operand that is a BinaryExpression.
#[derive(Clone, Copy)]
enum OperandCall {
    /// Go `b.bind(operand)`.
    Bind,
    /// Go `b.bindCondition(operand, trueTarget, falseTarget)`.
    Condition(FlowNodeId, FlowNodeId),
    /// Go `b.doWithConditionalBranches((*Binder).bind, operand, trueTarget, falseTarget)`.
    Branches(FlowNodeId, FlowNodeId),
}

/// What a frame's operand call saved before it got to Go
/// `bindBinaryExpressionFlow` of the operand.
#[derive(Clone, Copy)]
struct EnteredOperand {
    call: OperandCall,
    /// `doWithConditionalBranches` (also in `bindCondition`). NIL for a
    /// Bind call, which does not restore them.
    save_true_target: FlowNodeId,
    save_false_target: FlowNodeId,
    /// `bind`.
    this_node_or_any_subnodes_has_error: bool,
    save_seen_parse_error: bool,
    /// `bindChildren`.
    save_in_assignment_pattern: bool,
}

/// The binder with its binary frames from `base` up. A drop truncates the
/// frames to `base`, so a panic (the LSP catches one for each request)
/// leaves none behind.
struct BindFrames<'a, 'b> {
    b: &'a mut Binder<'b>,
    base: usize,
}

impl Drop for BindFrames<'_, '_> {
    fn drop(&mut self) {
        self.b.binary_frames.truncate(self.base);
    }
}

impl<'a, 'b> BindFrames<'a, 'b> {
    fn new(b: &'a mut Binder<'b>) -> Self {
        let base = b.binary_frames.len();
        Self { b, base }
    }

    /// Go `bindBinaryExpressionFlow(node)` up to its first operand, and for
    /// a logical operator `bindLogicalLikeExpression` up to Left: pushes the
    /// frame of `node`.
    fn push_flow(
        &mut self,
        ast: &Ast,
        node: Node,
        expr: BinaryView,
        entered: Option<EnteredOperand>,
    ) {
        let b = &mut *self.b;
        let mut frame = BindBinaryFrame {
            node,
            expr,
            stage: BindStage::Left,
            true_target: FlowNodeId::NIL,
            false_target: FlowNodeId::NIL,
            pre_right_label: FlowNodeId::NIL,
            // SUBMILLI INTERVENTION (O-206): none yet; Go:
            // binder/binder.go:bindLogicalLikeExpression
            way: OperandWay::default(),
            top_level: None,
            entered,
        };
        let operator = expr.operator;
        if is_logical_or_coalescing_binary_operator(operator)
            || is_logical_or_coalescing_assignment_operator(operator)
        {
            let top_level = is_top_level_logical_expression(ast, node);
            // SUBMILLI INTERVENTION (O-128): a `??` in a condition is bound
            // as a value (`Binder::coalescing_condition`); Go:
            // binder/binder.go:bindBinaryExpressionFlow
            let condition = (!top_level)
                .then(|| b.coalescing_condition(node, operator))
                .flatten();
            if top_level || condition.is_some() {
                let post_expression_label = b.create_branch_label();
                frame.top_level = Some(TopLevelLogical {
                    post_expression_label,
                    save_current_flow: b.current_flow,
                    save_has_flow_effects: b.has_flow_effects,
                    save_noted_calls: b.noted_calls,
                    condition,
                });
                b.has_flow_effects = false;
                frame.true_target = post_expression_label;
                frame.false_target = post_expression_label;
            } else {
                frame.true_target = b.current_true_target;
                frame.false_target = b.current_false_target;
            }
            frame.pre_right_label = b.create_branch_label();
            // SUBMILLI INTERVENTION (O-206): as `bind_logical_like_expression`;
            // Go: binder/binder.go:bindLogicalLikeExpression
            frame.way = b.enter_left_operand(node, &frame.expr, frame.left_targets());
            frame.stage = BindStage::LogicalLeft;
        }
        b.binary_frames.push(frame);
    }

    /// Sets the stage of the top frame.
    fn set_top_stage(&mut self, stage: BindStage) {
        if let Some(top) = self.b.binary_frames.last_mut() {
            top.stage = stage;
        }
    }

    /// Runs the frames above `base` until none is left.
    fn run(&mut self, ast: &Ast) {
        while self.b.binary_frames.len() > self.base {
            let Some(&frame) = self.b.binary_frames.last() else {
                break;
            };
            let expr = frame.expr;
            match frame.stage {
                BindStage::Left => {
                    self.set_top_stage(BindStage::Right);
                    self.bind_operand(ast, expr.left, OperandCall::Bind);
                }
                BindStage::Right => {
                    self.set_top_stage(BindStage::End);
                    let b = &mut *self.b;
                    if expr.operator == SyntaxKind::CommaToken {
                        b.maybe_bind_expression_flow_if_call(expr.left);
                    }
                    b.bind(expr.operator_token);
                    self.bind_operand(ast, expr.right, OperandCall::Bind);
                }
                BindStage::End => {
                    self.b.binary_frames.pop();
                    self.b.bind_binary_expression_flow_end(frame.node, &expr);
                    self.leave(frame);
                }
                BindStage::LogicalLeft => {
                    self.set_top_stage(BindStage::LogicalRight);
                    let (truthy, _) = frame.left_targets();
                    let call = OperandCall::Condition(truthy, frame.way.falsy);
                    self.bind_operand(ast, expr.left, call);
                }
                BindStage::LogicalRight => {
                    self.set_top_stage(BindStage::LogicalEnd);
                    let b = &mut *self.b;
                    // SUBMILLI INTERVENTION (O-205): as
                    // `bind_logical_like_expression`; Go:
                    // binder/binder.go:bindLogicalLikeExpression
                    b.bind_falsy_left_way(frame.node, &expr, frame.false_target);
                    let (_, falsy) = frame.left_targets();
                    b.leave_operand_way(frame.way, falsy);
                    b.current_flow = b.finish_flow_label(frame.pre_right_label);
                    b.bind(expr.operator_token);
                    // SUBMILLI INTERVENTION (O-210): as
                    // `bind_logical_like_expression`; Go:
                    // binder/binder.go:bindLogicalLikeExpression
                    let right = b.enter_right_operand(&expr, frame.way.present, frame.false_target);
                    if let Some(top) = b.binary_frames.last_mut() {
                        top.way = right;
                    }
                    let call = if is_logical_or_coalescing_assignment_operator(expr.operator) {
                        OperandCall::Branches(frame.true_target, frame.false_target)
                    } else {
                        OperandCall::Condition(frame.true_target, right.falsy)
                    };
                    self.bind_operand(ast, expr.right, call);
                }
                BindStage::LogicalEnd => {
                    let b = &mut *self.b;
                    b.binary_frames.pop();
                    // SUBMILLI INTERVENTION (O-206): as
                    // `bind_logical_like_expression`; Go:
                    // binder/binder.go:bindLogicalLikeExpression
                    b.leave_operand_way(frame.way, frame.false_target);
                    b.bind_logical_like_expression_end(
                        frame.node,
                        &expr,
                        frame.true_target,
                        frame.false_target,
                    );
                    if let Some(top_level) = frame.top_level {
                        if b.has_flow_effects {
                            b.current_flow = b.finish_flow_label(top_level.post_expression_label);
                        } else {
                            b.current_flow = top_level.save_current_flow;
                            // SUBMILLI INTERVENTION (O-132): the operands'
                            // calls stay on the flow the binder takes back
                            // (`note_calls_of`); Go:
                            // binder/binder.go:bindBinaryExpressionFlow
                            b.note_calls_of(frame.node, top_level.save_noted_calls);
                        }
                        b.has_flow_effects = b.has_flow_effects || top_level.save_has_flow_effects;
                        // SUBMILLI INTERVENTION (O-128): the value's flow goes
                        // to both branches of the condition
                        // (`Binder::coalescing_condition_flows`); Go:
                        // binder/binder.go:bindBinaryExpressionFlow
                        if let Some((true_target, false_target)) = top_level.condition {
                            b.coalescing_condition_flows(frame.node, true_target, false_target);
                        }
                    }
                    self.leave(frame);
                }
            }
        }
    }

    /// Binds `operand` as `call` does. An operand that is a BinaryExpression
    /// runs Go `bind` and `bindChildren` up to `bindBinaryExpressionFlow`,
    /// which gets a frame. The unreachable path and a destructuring
    /// assignment run `bind_children_of_kind` (Go `bindChildren`) as it is.
    fn bind_operand(&mut self, ast: &Ast, operand: Node, call: OperandCall) {
        let b = &mut *self.b;
        if operand.kind(ast) != SyntaxKind::BinaryExpression {
            match call {
                OperandCall::Bind => {
                    b.bind(operand);
                }
                OperandCall::Condition(true_target, false_target) => {
                    b.bind_condition(operand, true_target, false_target);
                }
                OperandCall::Branches(true_target, false_target) => {
                    b.do_with_conditional_branches(
                        &mut Binder::bind,
                        operand,
                        true_target,
                        false_target,
                    );
                }
            }
            return;
        }
        // Go `doWithConditionalBranches` (binder.go:1790). A Bind call does
        // not save or set the targets.
        let (save_true_target, save_false_target) = match call {
            OperandCall::Bind => (FlowNodeId::NIL, FlowNodeId::NIL),
            OperandCall::Condition(true_target, false_target)
            | OperandCall::Branches(true_target, false_target) => {
                let saved = (b.current_true_target, b.current_false_target);
                b.current_true_target = true_target;
                b.current_false_target = false_target;
                saved
            }
        };
        // Go `bind` (binder.go:577) of a BinaryExpression, up to
        // `bindChildren`. Its container flags are None.
        let expr = b.binary_view(operand);
        b.bind_binary_expression_kind(operand, &expr);
        let this_node_or_any_subnodes_has_error = b
            .node_flags(operand)
            .intersects(NodeFlags::THIS_NODE_HAS_ERROR);
        let save_seen_parse_error = b.seen_parse_error;
        b.seen_parse_error = false;
        let entered = EnteredOperand {
            call,
            save_true_target,
            save_false_target,
            this_node_or_any_subnodes_has_error,
            save_seen_parse_error,
            save_in_assignment_pattern: b.in_assignment_pattern,
        };
        if b.current_flow == b.unreachable_flow || expr.is_destructuring_assignment(ast) {
            // Go `bindChildren` as it is. It ends with `inAssignmentPattern`
            // as it found it, as `leave_operand` sets it.
            b.bind_children_of_kind(operand, SyntaxKind::BinaryExpression, Some(&expr));
            b.leave_operand(operand, entered);
            return;
        }
        // Go `bindChildren` (binder.go:1646) up to `bindBinaryExpressionFlow`.
        b.in_assignment_pattern = false;
        self.push_flow(ast, operand, expr, Some(entered));
    }

    /// The end of a frame: for an operand, the end of Go `bindChildren`,
    /// `bind` and the operand's call.
    fn leave(&mut self, frame: BindBinaryFrame) {
        if let Some(entered) = frame.entered {
            self.b.leave_operand(frame.node, entered);
        }
    }
}

impl<'a> Binder<'a> {
    /// The end of Go `bindChildren` (binder.go:1742), `bind`
    /// (binder.go:740-748) and the operand's call, for a BinaryExpression
    /// operand of a binary frame.
    fn leave_operand(&mut self, node: Node, entered: EnteredOperand) {
        self.in_assignment_pattern = entered.save_in_assignment_pattern;
        let mut this_node_or_any_subnodes_has_error = entered.this_node_or_any_subnodes_has_error;
        if self.seen_parse_error {
            this_node_or_any_subnodes_has_error = true;
        }
        self.seen_parse_error = entered.save_seen_parse_error;
        if this_node_or_any_subnodes_has_error {
            self.add_node_flags(node, NodeFlags::THIS_NODE_OR_ANY_SUB_NODES_HAS_ERROR);
            self.seen_parse_error = true;
        }
        match entered.call {
            OperandCall::Bind => {}
            OperandCall::Branches(..) => {
                self.current_true_target = entered.save_true_target;
                self.current_false_target = entered.save_false_target;
            }
            OperandCall::Condition(true_target, false_target) => {
                self.current_true_target = entered.save_true_target;
                self.current_false_target = entered.save_false_target;
                self.bind_condition_flows(node, true_target, false_target);
            }
        }
    }
}

// Go: binder/binder.go:2531 isGeneratorFunctionExpression
pub fn is_generator_function_expression(ast: &Ast, node: Node) -> bool {
    is_function_expression(ast, node) && node.asterisk_token(ast).is_some()
}

/// Whether the truth of the expression `node` is what is tested: it is the
/// condition of a statement or of a `? :`, or an operand of `&&` or `||`,
/// through parentheses and `!`. Not an operand of a `??` nor an optional
/// chain's expression, whose test is whether the value is nullish.
fn is_truth_tested(ast: &Ast, node: Node) -> bool {
    let mut condition = node;
    let mut parent = condition.parent(ast);
    while is_parenthesized_expression(ast, parent)
        || is_prefix_unary_expression(ast, parent)
            && parent.operator(ast) == SyntaxKind::ExclamationToken
    {
        condition = parent;
        parent = condition.parent(ast);
    }
    is_statement_condition(ast, condition)
        || is_binary_expression(ast, parent)
            && matches!(
                parent.operator_token(ast).kind(ast),
                SyntaxKind::AmpersandAmpersandToken | SyntaxKind::BarBarToken
            )
}

// PORT: the predicates below recurse in Go down the chains of their
// expression (`a.b.c`, `a!.b`, `a[0][1]`, `(a, b)`, `x == true == true`),
// which the parser builds in loops, so no nesting bound caps them. Each
// recursion is a tail call or the last operand of an `||` whose other
// operands come first, so each runs here as a loop that tests in Go's order
// and moves to the expression Go recurses into.

// Go: binder/binder.go:2624 isNarrowingExpression
pub fn is_narrowing_expression(ast: &Ast, expr: Node) -> bool {
    let mut walk = work::Walk::new(ast);
    let mut expr = expr;
    loop {
        walk.step();
        expr = match expr.kind(ast) {
            SyntaxKind::Identifier | SyntaxKind::ThisKeyword => return true,
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                return contains_narrowable_reference(ast, expr);
            }
            SyntaxKind::CallExpression => return has_narrowable_argument(ast, expr),
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::TypeOfExpression => expr.expression(ast),
            SyntaxKind::BinaryExpression => {
                match narrowing_binary_step(ast, &BinaryView::new(ast, expr)) {
                    NarrowingStep::Answer(answer) => return answer,
                    NarrowingStep::Operand(operand) => operand,
                }
            }
            SyntaxKind::PrefixUnaryExpression => {
                if expr.operator(ast) != SyntaxKind::ExclamationToken {
                    return false;
                }
                expr.operand(ast)
            }
            _ => return false,
        };
    }
}

// SUBMILLI INTERVENTION (O-43): whether `test` compares, asks the type of or
// passes on what is read through a cast in place (`create_flow_condition`);
// Go: binder/binder.go:isNarrowingExpression
fn tests_through_cast(ast: &Ast, test: Node) -> bool {
    let mut walk = work::Walk::new(ast);
    let mut at = test;
    loop {
        walk.step();
        at = match at.kind(ast) {
            SyntaxKind::ParenthesizedExpression => at.expression(ast),
            SyntaxKind::PrefixUnaryExpression => at.operand(ast),
            SyntaxKind::BinaryExpression => {
                return is_read_through_cast(ast, at.left(ast))
                    || is_read_through_cast(ast, at.right(ast));
            }
            SyntaxKind::CallExpression => {
                return is_read_through_cast(ast, at.expression(ast))
                    || at
                        .arguments(ast)
                        .iter()
                        .any(|argument| is_read_through_cast(ast, argument));
            }
            _ => return is_read_through_cast(ast, at),
        };
    }
}

// SUBMILLI INTERVENTION (O-43): whether `test` compares by an order, or
// compares or asks a `length` or a step down (`while (i--)`)
// (`create_flow_condition`): what a loop by an index ends by, and a guard that
// counts what is wrong; Go: binder/binder.go:isNarrowingExpression
fn is_condition_by_count(ast: &Ast, test: Node) -> bool {
    let is_length = |node: Node| {
        let node = skip_parentheses(ast, node);
        match node.kind(ast) {
            SyntaxKind::PropertyAccessExpression => node.name(ast).text(ast) == "length",
            SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => {
                node.operator(ast) == SyntaxKind::MinusMinusToken
            }
            _ => false,
        }
    };
    let mut test = skip_parentheses(ast, test);
    while test.kind(ast) == SyntaxKind::PrefixUnaryExpression
        && test.operator(ast) == SyntaxKind::ExclamationToken
    {
        test = skip_parentheses(ast, test.operand(ast));
    }
    if test.kind(ast) != SyntaxKind::BinaryExpression {
        return is_length(test);
    }
    match test.operator_token(ast).kind(ast) {
        SyntaxKind::LessThanToken
        | SyntaxKind::LessThanEqualsToken
        | SyntaxKind::GreaterThanToken
        | SyntaxKind::GreaterThanEqualsToken => true,
        SyntaxKind::EqualsEqualsEqualsToken
        | SyntaxKind::ExclamationEqualsEqualsToken
        | SyntaxKind::EqualsEqualsToken
        | SyntaxKind::ExclamationEqualsToken => {
            is_length(test.left(ast)) || is_length(test.right(ast))
        }
        _ => false,
    }
}

// SUBMILLI INTERVENTION (O-43): whether `test` is a call of `every` or `some`
// on what `Object.values`, `entries` or `keys` gives of an object
// (`create_flow_condition`), which holds no reference that a walk narrows; Go:
// binder/binder.go:isNarrowingExpression
fn is_condition_of_each_member(ast: &Ast, test: Node) -> bool {
    let called = |node: Node, methods: &[&str]| {
        let node = skip_parentheses(ast, node);
        if node.kind(ast) != SyntaxKind::CallExpression {
            return None;
        }
        let callee = skip_parentheses(ast, node.expression(ast));
        (callee.kind(ast) == SyntaxKind::PropertyAccessExpression
            && methods.contains(&callee.name(ast).text(ast)))
        .then(|| skip_parentheses(ast, callee.expression(ast)))
    };
    let mut test = skip_parentheses(ast, test);
    while test.kind(ast) == SyntaxKind::PrefixUnaryExpression
        && test.operator(ast) == SyntaxKind::ExclamationToken
    {
        test = skip_parentheses(ast, test.operand(ast));
    }
    called(test, &["every", "some"])
        .and_then(|list| called(list, &["values", "entries", "keys"]))
        .is_some_and(|holder| {
            holder.kind(ast) == SyntaxKind::Identifier && holder.text(ast) == "Object"
        })
}

// SUBMILLI INTERVENTION (O-43): whether a function around `node` writes a
// type predicate, whose body the layer's rule reads (`create_flow_condition`);
// Go: binder/binder.go:createFlowCondition
fn is_in_written_guard(ast: &Ast, node: Node) -> bool {
    let mut walk = work::Walk::new(ast);
    let mut at = node.parent(ast);
    while at.is_some() {
        walk.step();
        if is_function_like(ast, at) {
            // (An overload's is written at another declaration.)
            let result = at.type_(ast);
            if result.is_some() && result.kind(ast) == SyntaxKind::TypePredicate {
                return true;
            }
        }
        at = at.parent(ast);
    }
    false
}

// SUBMILLI INTERVENTION (O-43): whether `node` is a path from a name or
// `this` with a cast in it (`tests_through_cast`); Go:
// binder/binder.go:isNarrowableReference
fn is_read_through_cast(ast: &Ast, node: Node) -> bool {
    let mut walk = work::Walk::new(ast);
    let mut at = node;
    let mut is_cast = false;
    loop {
        walk.step();
        match at.kind(ast) {
            SyntaxKind::Identifier | SyntaxKind::ThisKeyword => return is_cast,
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => is_cast = true,
            SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression
            | SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::TypeOfExpression => {}
            _ => return false,
        }
        at = at.expression(ast);
    }
}

// Go: binder/binder.go:2642 containsNarrowableReference
pub fn contains_narrowable_reference(ast: &Ast, expr: Node) -> bool {
    let mut walk = work::Walk::new(ast);
    let mut expr = expr;
    loop {
        walk.step();
        if is_narrowable_reference(ast, expr) {
            return true;
        }
        if !expr.flags(ast).intersects(NodeFlags::OPTIONAL_CHAIN) {
            return false;
        }
        match expr.kind(ast) {
            SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression
            | SyntaxKind::CallExpression
            | SyntaxKind::NonNullExpression => expr = expr.expression(ast),
            _ => return false,
        }
    }
}

// Go: binder/binder.go:2655 isNarrowableReference
pub fn is_narrowable_reference(ast: &Ast, node: Node) -> bool {
    if work::stopped(ast) {
        return false;
    }
    let mut walk = work::Walk::new(ast);
    let mut node = node;
    loop {
        walk.step();
        node = match node.kind(ast) {
            SyntaxKind::Identifier
            | SyntaxKind::ThisKeyword
            | SyntaxKind::SuperKeyword
            | SyntaxKind::MetaProperty => return true,
            SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression => node.expression(ast),
            // PERF: binderview1. Go `IsStringOrNumericLiteralLike(arg) ||
            // IsEntityNameExpression(arg) && isNarrowableReference(Expression)`
            // with the kind of `arg` read once: a literal is no entity name, and
            // an entity name is an identifier or a property access.
            SyntaxKind::ElementAccessExpression => {
                let argument_expression = node.argument_expression(ast);
                match argument_expression.kind(ast) {
                    SyntaxKind::StringLiteral
                    | SyntaxKind::NoSubstitutionTemplateLiteral
                    | SyntaxKind::NumericLiteral => return true,
                    SyntaxKind::Identifier => node.expression(ast),
                    SyntaxKind::PropertyAccessExpression => {
                        let mut steps = 0;
                        let entity_name =
                            is_entity_name_expression_counted(ast, argument_expression, &mut steps);
                        walk.add(steps);
                        if !entity_name {
                            return false;
                        }
                        node.expression(ast)
                    }
                    _ => return false,
                }
            }
            // Go `op == Comma && isNarrowableReference(Right) ||
            // IsAssignmentOperator(op) && IsLeftHandSideExpression(Left)`: a
            // comma is no assignment operator, so a comma's answer is its
            // right operand's.
            SyntaxKind::BinaryExpression => {
                let expr = BinaryView::new(ast, node);
                if expr.operator != SyntaxKind::CommaToken {
                    return is_assignment_operator(expr.operator)
                        && is_left_hand_side_expression(ast, expr.left);
                }
                expr.right
            }
            _ => return false,
        };
    }
}

// Go: binder/binder.go:2673 hasNarrowableArgument
pub fn has_narrowable_argument(ast: &Ast, expr: Node) -> bool {
    for argument in expr.arguments(ast).iter() {
        if contains_narrowable_reference(ast, argument) {
            return true;
        }
    }
    let call_expression = expr.expression(ast);
    if is_property_access_expression(ast, call_expression) {
        if contains_narrowable_reference(ast, call_expression.expression(ast)) {
            return true;
        }
    }
    false
}

/// What Go `isNarrowingBinaryExpression` gives: its answer, or the operand
/// whose `isNarrowingExpression` is its answer.
enum NarrowingStep {
    Answer(bool),
    Operand(Node),
}

// Go: binder/binder.go:2688 isNarrowingBinaryExpression
// PORT: Go takes `*ast.BinaryExpression`; this takes its fields, read once
// (`BinaryView`).
pub fn is_narrowing_binary_expression(ast: &Ast, expr: &BinaryView) -> bool {
    match narrowing_binary_step(ast, expr) {
        NarrowingStep::Answer(answer) => answer,
        NarrowingStep::Operand(operand) => is_narrowing_expression(ast, operand),
    }
}

/// Go `isNarrowingBinaryExpression` up to its call of
/// `isNarrowingExpression`, which `is_narrowing_expression` makes in its
/// loop.
fn narrowing_binary_step(ast: &Ast, expr: &BinaryView) -> NarrowingStep {
    match expr.operator {
        SyntaxKind::EqualsToken
        | SyntaxKind::BarBarEqualsToken
        | SyntaxKind::AmpersandAmpersandEqualsToken
        | SyntaxKind::QuestionQuestionEqualsToken => {
            NarrowingStep::Answer(contains_narrowable_reference(ast, expr.left))
        }
        SyntaxKind::EqualsEqualsToken
        | SyntaxKind::ExclamationEqualsToken
        | SyntaxKind::EqualsEqualsEqualsToken
        | SyntaxKind::ExclamationEqualsEqualsToken => {
            let left = skip_parentheses(ast, expr.left);
            let right = skip_parentheses(ast, expr.right);
            if is_narrowable_operand(ast, left)
                || is_narrowable_operand(ast, right)
                || is_narrowing_type_of_operands(ast, right, left)
                || is_narrowing_type_of_operands(ast, left, right)
            {
                return NarrowingStep::Answer(true);
            }
            // Go `IsBooleanLiteral(right) && isNarrowingExpression(left) ||
            // IsBooleanLiteral(left) && isNarrowingExpression(right)`. A boolean
            // literal is no narrowing expression, so with `right` one the
            // second operand is false and the answer is `left`'s.
            if is_boolean_literal(ast, right) {
                NarrowingStep::Operand(left)
            } else if is_boolean_literal(ast, left) {
                NarrowingStep::Operand(right)
            } else {
                NarrowingStep::Answer(false)
            }
        }
        SyntaxKind::InstanceOfKeyword => {
            NarrowingStep::Answer(is_narrowable_operand(ast, expr.left))
        }
        SyntaxKind::InKeyword | SyntaxKind::CommaToken => NarrowingStep::Operand(expr.right),
        _ => NarrowingStep::Answer(false),
    }
}

// Go: binder/binder.go:2708 isNarrowableOperand
pub fn is_narrowable_operand(ast: &Ast, expr: Node) -> bool {
    let mut walk = work::Walk::new(ast);
    let mut expr = expr;
    loop {
        walk.step();
        match expr.kind(ast) {
            SyntaxKind::ParenthesizedExpression => {
                expr = expr.expression(ast);
                continue;
            }
            SyntaxKind::BinaryExpression => {
                let binary = BinaryView::new(ast, expr);
                match binary.operator {
                    SyntaxKind::EqualsToken => {
                        expr = binary.left;
                        continue;
                    }
                    SyntaxKind::CommaToken => {
                        expr = binary.right;
                        continue;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        return contains_narrowable_reference(ast, expr);
    }
}

// Go: binder/binder.go:2724 isNarrowingTypeOfOperands
pub fn is_narrowing_type_of_operands(ast: &Ast, expr1: Node, expr2: Node) -> bool {
    is_type_of_expression(ast, expr1)
        && is_narrowable_operand(ast, expr1.expression(ast))
        && is_string_literal_like(ast, expr2)
}

/// SUBMILLI INTERVENTION (O-203): what the target `target` of a write is
/// through parentheses, `!` and type assertions; Go:
/// binder/binder.go:bindAssignmentTargetFlow
pub fn past_wrappers(ast: &Ast, target: Node) -> Node {
    let mut written = target;
    while matches!(
        written.kind(ast),
        SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::TypeAssertionExpression
    ) {
        written = written.expression(ast);
    }
    written
}

/// SUBMILLI INTERVENTION (O-187): the tests of a `switch` whose writes a
/// reset node covers (row `case-test-assignment`): the tests bound so far,
/// or every test (past a `default` before a `case`, whose flow comes back
/// to the tests after it); Go: binder/binder.go:bindCaseOrDefaultClause
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaseWritesReach {
    SoFar,
    Every,
}

// SUBMILLI INTERVENTION (O-196): what the file declares a type's name as, for
// the annotation of a catch clause (`catches_every_error`); Go:
// binder/binder.go:bindTryStatement
pub(crate) enum TypeName {
    /// Type aliases alone: the type each is of.
    Aliases(Vec<Node>),
    /// A declaration that is no alias, or an import.
    Other,
}

// SUBMILLI INTERVENTION (O-196): the names of types the file declares
// anywhere, or imports; read once per file, where a catch clause has an
// annotation; Go: binder/binder.go:bindTryStatement
fn declared_type_names(ast: &Ast, file: Node) -> FxHashMap<&str, TypeName> {
    let mut names: FxHashMap<&str, TypeName> = FxHashMap::default();
    // An explicit stack: a source nests as deep as the parser allows.
    let mut stack = vec![file];
    while let Some(node) = stack.pop() {
        let kind = node.kind(ast);
        let alias = kind == SyntaxKind::TypeAliasDeclaration;
        if alias
            || matches!(
                kind,
                SyntaxKind::ClassDeclaration
                    | SyntaxKind::ClassExpression
                    | SyntaxKind::InterfaceDeclaration
                    | SyntaxKind::EnumDeclaration
                    | SyntaxKind::TypeParameter
                    | SyntaxKind::ImportClause
                    | SyntaxKind::ImportSpecifier
                    | SyntaxKind::ImportEqualsDeclaration
            )
        {
            let name = node.name(ast);
            if name.is_some() && name.kind(ast) == SyntaxKind::Identifier {
                let known = names
                    .entry(name.text(ast))
                    .or_insert_with(|| TypeName::Aliases(Vec::new()));
                match known {
                    TypeName::Aliases(types) if alias => types.push(node.type_(ast)),
                    _ => *known = TypeName::Other,
                }
            }
        }
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
    }
    names
}
