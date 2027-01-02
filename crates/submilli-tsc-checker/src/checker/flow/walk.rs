//! `FlowState` and the walk: the type at a flow node, branch and loop labels, and
//! flow types in constructors and static blocks.

use crate::checker::work::{FAR_STEPS, FLOW_STEPS};
use crate::prelude::*;
use std::borrow::Cow;

use super::super::profile::{JoinedWays, KeptLoop, LoopEntry, VoidTests};

// Go: checker/flow.go:19 FlowType
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FlowType {
    pub t: TypeId,
    pub incomplete: bool,
}

impl FlowType {
    // Go: checker/flow.go:24 isNil
    #[must_use]
    pub fn is_nil(&self) -> bool {
        self.t.is_nil()
    }
}

/// The cached types of shared nodes that a walk compares one by one
/// ([`Checker::first_shared_flow`]).
const COMPARED_SHARED_FLOWS: usize = 64;

impl<'a> Checker<'a> {
    // Go: checker/flow.go:28 newFlowType
    pub fn new_flow_type(&mut self, t: TypeId, incomplete: bool) -> FlowType {
        let mut t = t;
        if incomplete && self.ty(t).flags.intersects(TypeFlags::NEVER) {
            t = self.silent_never_type;
        }
        FlowType { t, incomplete }
    }
}

// Go: checker/flow.go:35 SharedFlow
#[derive(Clone, Copy, Debug, Default)]
pub struct SharedFlow {
    pub flow: FlowNodeId,
    pub flow_type: FlowType,
    /// SUBMILLI INTERVENTION (O-130): the loop analysis whose union so far
    /// the node's type read, if any, past whose end the entry holds no
    /// more (row `loop-incomplete-narrowing`); Go: checker/flow.go:SharedFlow
    pub dependency: Option<FlowDependency>,
    /// SUBMILLI INTERVENTION (O-661): the node's type by TypeScript's tests,
    /// where it is another (`VoidTests::other`, row `void-value-test`); nil in
    /// `pin` mode; Go: checker/flow.go:SharedFlow
    pub by_typescript: TypeId,
}

/// Go `*ast.FlowReduceLabelData` on the flow state: the target label and
/// the temporary antecedent list of a reduce label flow node.
// PERF: the parts come from the flow node's `antecedents`
// (`[target, antecedents...]`, see `FlowNode::as_flow_reduce_label_data`).
// The list is a copy: a synthetic flow node is held by a guard, so the flow
// state cannot borrow it. Reduce labels come only from `finally` blocks; `get_branch_label_antecedents` still borrows
// the list of an ordinary branch label (perf14).
#[derive(Clone, Debug)]
pub struct ReduceLabel {
    pub target: FlowNodeId,
    pub antecedents: Box<[FlowNodeId]>,
}

impl ReduceLabel {
    /// Go `flow.Node.AsFlowReduceLabelData()` of a reduce label flow node.
    #[must_use]
    pub fn of(flow_data: &FlowNode) -> Self {
        assert!(
            flow_data.flags.intersects(FlowFlags::REDUCE_LABEL),
            "not a reduce label flow node"
        );
        Self {
            target: flow_data.antecedents[0],
            antecedents: flow_data.antecedents[1..].into(),
        }
    }
}

// Go: checker/flow.go:40 FlowState
// PORT: Go `*FlowState` is `&mut FlowState`. Go `getFlowState` (flow.go:52)
// and `putFlowState` (:61) keep a free list so that a walk does not
// allocate its state on the heap; here each walk keeps its state on the
// stack (`flow_walk`, `is_reachable_flow_node`, `is_post_super_flow_node`),
// which starts as Go's reset state, so there is no free list and no `next`.
// Go `[]*ast.FlowReduceLabelData` is a list of `ReduceLabel`.
// PERF: flowcost1. The `Rc<RefCell<FlowState>>` before it paid a borrow
// flag test at each field read of each flow step and the free list moves.
#[derive(Clone, Debug)]
pub struct FlowState<'a> {
    pub reference: Node,
    /// PERF: flowcost1. Not in Go. `reference.kind()`, read once per walk
    /// (`flow_walk`) for the kind tests of the reference in each step
    /// (`is_matching_flow_reference`). `Unknown` for a nil reference.
    pub reference_kind: SyntaxKind,
    pub declared_type: TypeId,
    pub initial_type: TypeId,
    pub flow_container: Node,
    pub ref_key: CacheHashKey,
    pub depth: i32,
    pub shared_flow_start: i32,
    /// The places of the nodes of a long list of the walk's shared flows, up to
    /// `shared_index_end` ([`Checker::first_shared_flow`]).
    pub shared_index: FxHashMap<FlowNodeId, usize>,
    pub shared_index_end: usize,
    pub reduce_labels: Vec<ReduceLabel>,
    /// PERF: flowcost1. Not in Go. The flow nodes of the file of the last
    /// step (`flow_data`, `file_flow_nodes`) and that file's index + 1 (0:
    /// none yet). A
    /// walk stays in one file, so most steps read their flow node with one
    /// compare and one index, as Go reads `*flow`.
    pub flow_nodes: &'a [FlowNode],
    pub flow_nodes_file: usize,
    /// SUBMILLI INTERVENTION (O-132): of a walk of a read of a variable of
    /// the top level that only the reading function assigns, the sorted
    /// starts of the function's calls that may run it again, at whose call
    /// nodes the walk ends (`hook_call_endings`, row
    /// `narrowing-across-own-calls`), with the reading function; `None` in
    /// `pin` mode; Go: checker/flow.go:FlowState
    pub call_ends: Option<(Node, std::rc::Rc<[Node]>)>,
    /// SUBMILLI INTERVENTION (O-132): the ends of a narrowing the walk
    /// met (`WalkEnds`: a call, a condition, a loop), for the
    /// hints; none in `pin` mode; Go: checker/flow.go:FlowState
    pub ends: WalkEnds,
    /// SUBMILLI INTERVENTION (O-130): of each loop the walk is in, the
    /// ends it met before it (`FlowState::start_loop_ends`); Go:
    /// checker/flow.go:FlowState
    pub ends_before_loops: Vec<WalkEnds>,
    /// SUBMILLI INTERVENTION (O-132): which walk of the reference it is: a
    /// second one of a read whose first met an end is stopped by no row's
    /// (`WalkKind`); the default, `Reference`, in `pin` mode; Go:
    /// checker/flow.go:FlowState
    pub walk: WalkKind,
    /// SUBMILLI INTERVENTION (O-205): while the walk narrows by a branch's
    /// condition, the logical assignment that condition is, past whose right
    /// side the branch's flow is (`enter_branch_of`); none otherwise, nor in
    /// `pin` mode's use; Go: checker/flow.go:FlowState
    pub branch_of: Node,
    /// SUBMILLI INTERVENTION (O-210): whether the walk goes on from a way of
    /// an operand that the pin's flow lacks (`type_at_left_way`), where it
    /// asks for no assigned value that calls the function being resolved
    /// (`hook_untold_past_left_way`); never in `pin` mode; Go:
    /// checker/flow.go:FlowState
    pub past_left_way: bool,
    /// SUBMILLI INTERVENTION (O-661): of the ways that the walk came by, the
    /// type that the reference has by TypeScript's tests (`VoidTests`, row
    /// `void-value-test`); its own in `pin` mode; Go:
    /// checker/flow.go:FlowState
    pub void_tests: VoidTests,
}

/// All flow nodes of the file of `flow`, indexed by `local_index`.
#[inline]
fn file_flow_nodes(ast: &Ast, flow: FlowNodeId) -> &[FlowNode] {
    assert!(flow.is_some(), "nil flow node dereference");
    crate::ast::loaded_file(ast, flow.file_index())
        .flow_nodes
        .get()
        .expect("flow nodes are not built for this file")
}

impl Default for FlowState<'_> {
    /// Go `FlowState{}`.
    fn default() -> Self {
        Self {
            reference: Node::NIL,
            reference_kind: SyntaxKind::Unknown,
            declared_type: TypeId::NIL,
            initial_type: TypeId::NIL,
            flow_container: Node::NIL,
            ref_key: CacheHashKey::default(),
            depth: 0,
            shared_flow_start: 0,
            shared_index: FxHashMap::default(),
            shared_index_end: 0,
            reduce_labels: Vec::new(),
            flow_nodes: &[],
            flow_nodes_file: 0,
            // SUBMILLI INTERVENTION (O-132): no call ends a walk; Go:
            // checker/flow.go:FlowState
            call_ends: None,
            ends: WalkEnds::default(),
            ends_before_loops: Vec::new(),
            walk: WalkKind::Reference,
            // SUBMILLI INTERVENTION (O-205): it narrows by none; Go:
            // checker/flow.go:FlowState
            branch_of: Node::NIL,
            // SUBMILLI INTERVENTION (O-210): it starts on a way of the pin's;
            // Go: checker/flow.go:FlowState
            past_left_way: false,
            // SUBMILLI INTERVENTION (O-661): it came by none; Go:
            // checker/flow.go:FlowState
            void_tests: VoidTests::default(),
        }
    }
}

impl<'a> Checker<'a> {
    /// Go `*flow` for a step of walk `f`. A flow node of a file is read from
    /// the cached slice of its file; a flow node of this checker through
    /// `guard`.
    #[inline]
    pub fn flow_data<'g>(
        &self,
        f: &mut FlowState<'a>,
        flow: FlowNodeId,
        guard: &'g mut Option<FlowRef<'a>>,
    ) -> &'g FlowNode
    where
        'a: 'g,
    {
        let nodes = f.flow_nodes;
        // `checked_add`: the synthetic flow file is 0xffff_ffff, and on a
        // 32-bit target `+ 1` wraps to 0, the "no file" marker.
        if flow.file_index().checked_add(1) == Some(f.flow_nodes_file) {
            return &nodes[flow.local_index()];
        }
        self.flow_data_slow(f, flow, guard)
    }

    #[inline(never)]
    fn flow_data_slow<'g>(
        &self,
        f: &mut FlowState<'a>,
        flow: FlowNodeId,
        guard: &'g mut Option<FlowRef<'a>>,
    ) -> &'g FlowNode
    where
        'a: 'g,
    {
        if flow.file_index() == SYNTHETIC_FLOW_FILE {
            return guard.insert(FlowRef::Synthetic(self.synthetic_flow(flow)));
        }
        let nodes = file_flow_nodes(self.ast, flow);
        f.flow_nodes = nodes;
        f.flow_nodes_file = flow.file_index().wrapping_add(1);
        &nodes[flow.local_index()]
    }
}

// Go: checker/flow.go:69 getFlowNodeOfNode
pub fn get_flow_node_of_node(ast: &Ast, node: Node) -> FlowNodeId {
    // PORT: Go `node.FlowNodeData()` is nil for kinds without flow data; the
    // binder data then has a nil flow node, which is the same result.
    node.flow_node(ast)
}

impl<'a> Checker<'a> {
    // Go: checker/flow.go:77 getFlowTypeOfReference
    pub fn get_flow_type_of_reference(&mut self, reference: Node, declared_type: TypeId) -> TypeId {
        self.get_flow_type_of_reference_ex(
            reference,
            declared_type,
            declared_type,
            Node::NIL,
            FlowNodeId::NIL,
        )
    }

    // Go: checker/flow.go:81 getFlowTypeOfReferenceEx
    pub fn get_flow_type_of_reference_ex(
        &mut self,
        reference: Node,
        declared_type: TypeId,
        initial_type: TypeId,
        flow_container: Node,
        flow_node: FlowNodeId,
    ) -> TypeId {
        if self.flow_analysis_disabled {
            return self.error_type;
        }
        let mut flow_node = flow_node;
        if flow_node.is_nil() {
            flow_node = get_flow_node_of_node(self.ast, reference);
            if flow_node.is_nil() {
                return declared_type;
            }
        }
        self.flow_invocation_count += 1;
        // SUBMILLI INTERVENTION (O-130): the walk's charges are located at
        // the reference and its steps weigh by its declared type
        // (`enter_walk`, row `loop-incomplete-narrowing`); Go:
        // checker/flow.go:getFlowTypeOfReferenceEx
        let around = self.enter_walk(reference, declared_type);
        let evolved_type = self.flow_walk(
            reference,
            declared_type,
            initial_type,
            flow_container,
            flow_node,
        );
        self.leave_walk(around);
        // When the reference is 'x' in an 'x.length', 'x.push(value)', 'x.unshift(value)' or x[n] = value' operation,
        // we give type 'any[]' to 'x' instead of using the type determined by control flow analysis such that operations
        // on empty arrays are possible without implicit any errors and new element types can be inferred without
        // type mismatch errors.
        let result_type = if self
            .ty(evolved_type)
            .object_flags
            .intersects(ObjectFlags::EVOLVING_ARRAY)
            && self.is_evolving_array_operation_target(reference)
        {
            self.auto_array_type
        } else {
            // SUBMILLI INTERVENTION (D-924): in `submilli` mode, an evolving
            // array made final at a read is noted with the read: the
            // members its final type's subtype reduction drops are held at
            // the final type there (`profile::absorbed`);
            // Go: checker/flow.go:getFlowTypeOfReferenceEx.
            self.note_evolving_read(reference, evolved_type);
            self.finalize_evolving_array_type(evolved_type)
        };
        // PERF: chkA. The parent of `reference` and its kind are read once.
        if result_type == self.unreachable_never_type
            || node_parent_and_kind(self.ast, reference).1 == SyntaxKind::NonNullExpression
                && !self.ty(result_type).flags.intersects(TypeFlags::NEVER)
                && {
                    let with_facts =
                        self.get_type_with_facts(result_type, TypeFacts::NE_UNDEFINED_OR_NULL);
                    self.ty(with_facts).flags.intersects(TypeFlags::NEVER)
                }
        {
            return declared_type;
        }
        // SUBMILLI INTERVENTION (O-137): a read of a place that holds the
        // missing value of a read stored into it is of the type with
        // `undefined`, where the program is checked again for it
        // (`hook_undefined_read`, row `missing-read-storage`); Go:
        // checker/flow.go:getFlowTypeOfReferenceEx
        self.hook_undefined_read(reference, result_type)
    }

    /// The walk of `get_flow_type_of_reference_ex` (flow.go:87-99 without
    /// the count): a flow state, `getTypeAtFlowNode`, and the release of
    /// the state and of the shared flow entries of the walk.
    pub(crate) fn flow_walk(
        &mut self,
        reference: Node,
        declared_type: TypeId,
        initial_type: TypeId,
        flow_container: Node,
        flow_node: FlowNodeId,
    ) -> TypeId {
        // SUBMILLI INTERVENTION (O-190): taken before the walk asks anything
        // (`Checker::next_walk`); Go: checker/flow.go:getFlowTypeOfReferenceEx
        let walk = std::mem::take(&mut self.next_walk);
        // SUBMILLI INTERVENTION (O-435): the walk is one of the reference's
        // type before its tests, where the strict check asks that
        // (`hook_walk_before_tests`, row `narrowed-reference-own-type`); Go:
        // checker/flow.go:getFlowTypeOfReferenceEx
        let walk = self.hook_walk_before_tests(reference, walk);
        // SUBMILLI INTERVENTION (O-43): what a walk of a predicate's member
        // asks is asked as at any other time (`Checker::proves_members`, row
        // `user-predicates`); Go: checker/flow.go:getFlowTypeOfReferenceEx
        let proves_members = std::mem::take(&mut self.proves_members);
        let mut f = FlowState {
            reference,
            reference_kind: reference.kind(self.ast),
            declared_type,
            initial_type: if initial_type.is_some() {
                initial_type
            } else {
                declared_type
            },
            flow_container,
            shared_flow_start: self.shared_flows.len() as i32,
            // SUBMILLI INTERVENTION (O-132): the calls that end the walk of
            // a read the reading function's own call may undo
            // (`hook_call_endings`, row `narrowing-across-own-calls`),
            // noted with the read where one did; Go:
            // checker/flow.go:getFlowTypeOfReferenceEx
            call_ends: self.hook_call_endings(reference),
            // SUBMILLI INTERVENTION (O-190): the walk is one of what a type
            // predicate's body shows, where `flow_type_of_predicate` asks
            // (row `empty-object-route-truthiness`, D-1209); Go:
            // checker/flow.go:getFlowTypeOfReferenceEx
            walk,
            ..FlowState::default()
        };
        // SUBMILLI INTERVENTION (O-130): a question asked within a walk
        // that types a read as the pin does is a walk of its own
        // (`walk_as_the_pin`); Go: checker/flow.go:getFlowTypeOfReferenceEx
        let around = self.walk_as_the_pin(false);
        let evolved_type = self.get_type_at_flow_node(&mut f, flow_node).t;
        self.shared_flows.truncate(f.shared_flow_start as usize);
        // SUBMILLI INTERVENTION (O-132): a read whose walk met an end is
        // kept for its note (`note_walk_ends`); Go:
        // checker/flow.go:getFlowTypeOfReferenceEx
        if !f.ends.is_empty() && !self.flow_analysis_disabled {
            self.note_walk_ends(&f, flow_node, evolved_type);
        }
        self.walk_as_the_pin(around);
        self.proves_members = proves_members;
        evolved_type
    }

    /// Where the walk's cached types of shared nodes, `shared_flows` from `start`
    /// on, hold the first of the node `flow`; their end where they hold none. Go
    /// compares each (`getTypeAtFlowNode`), which takes the square of the cases of
    /// a long `switch` at each read after it; the entries are only added to, and a
    /// place keeps its node (HRD-002, D-2113).
    fn first_shared_flow(&self, f: &mut FlowState<'a>, flow: FlowNodeId, start: usize) -> usize {
        let end = self.shared_flows.len();
        if end.saturating_sub(start) <= COMPARED_SHARED_FLOWS {
            return start;
        }
        let indexed = f.shared_index_end.max(start);
        for (at, entry) in self.shared_flows.iter().enumerate().skip(indexed) {
            f.shared_index.entry(entry.flow).or_insert(at);
        }
        f.shared_index_end = end;
        f.shared_index.get(&flow).copied().unwrap_or(end)
    }

    // SUBMILLI INTERVENTION (O-132): from `flow`, past the binder's call
    // nodes (`submilli` mode only), the first node that is not one or is
    // one that ends the walk `f` (a call that may run the reading function
    // again, `f.call_ends`), or, where the run holds a shared call node,
    // the last such (the nearest to the run's end): the type there is the
    // type at each call node of the run, and the caller's cache of shared
    // nodes (the walk's `shared_flows`, reachability's
    // `flow_node_reachable`) holds at it as at a shared node of the pin, so
    // a walk that enters the run at any of its shared nodes takes one step
    // to it. Each run is passed once per reading function
    // (`Checker::call_node_skips`), so a walk past a long run, shared or
    // not, is one step where the pin has no node; Go:
    // checker/flow.go:getTypeAtFlowNode
    pub(super) fn past_call_nodes(
        &mut self,
        f: &mut FlowState<'a>,
        flow: FlowNodeId,
    ) -> FlowNodeId {
        let reader = f.call_ends.as_ref().map(|&(reader, _)| reader);
        let mut at = flow;
        // (Each call node passed, and whether it is shared.)
        let mut passed: Vec<(FlowNodeId, bool)> = Vec::new();
        // (Where the scan stops: a node that is no call node or ends the
        // walk, or a label passed before, whose node past it is known.)
        let (stop, known) = loop {
            // (Whether a node is a call node is read first: the run's stop
            // costs no lookup of the cache.)
            let mut guard = None;
            let data = self.flow_data(f, at, &mut guard);
            let Some(next) = call_node_antecedent(data) else {
                break (at, false);
            };
            if let Some(known) = self.call_node_skips.get(at, reader) {
                break (known, true);
            }
            if let Some((_, ends)) = &f.call_ends
                && ran_own_call(self.ast, ends, data.node)
            {
                break (at, false);
            }
            passed.push((at, data.flags.intersects(FlowFlags::SHARED)));
            at = next;
        };
        // (A known node that is a shared call node the walk does not end
        // at is the last shared call node of the rest of the run: the
        // last of the whole run, past every label this scan passed.)
        let known_shared = known && {
            let mut guard = None;
            let data = self.flow_data(f, stop, &mut guard);
            data.flags.intersects(FlowFlags::SHARED)
                && call_node_antecedent(data).is_some()
                && !f
                    .call_ends
                    .as_ref()
                    .is_some_and(|(_, ends)| ran_own_call(self.ast, ends, data.node))
        };
        let last_shared = if known_shared {
            passed.len().checked_sub(1)
        } else {
            passed.iter().rposition(|&(_, shared)| shared)
        };
        let end = if known_shared {
            stop
        } else {
            last_shared
                .and_then(|last| passed.get(last))
                .map_or(stop, |&(label, _)| label)
        };
        for (index, &(label, _)) in passed.iter().enumerate() {
            let to = if last_shared.is_some_and(|last| index <= last) {
                end
            } else {
                stop
            };
            self.call_node_skips.insert(label, reader, to);
        }
        end
    }

    // SUBMILLI INTERVENTION (O-132): whether the flow node `data` of a
    // test (a condition, a `switch`'s clause or an assertion's call) holds
    // a call that ends the walk `f` (`f.call_ends`): the expression it
    // tests, or the `switch`'s expression and `case` tests, decided once
    // per statement and reading function (`Checker::switch_own_calls`);
    // Go: checker/flow.go:getTypeAtFlowNode
    fn tests_past_own_call(&mut self, f: &FlowState<'a>, data: &FlowNode) -> bool {
        let Some((reader, ends)) = &f.call_ends else {
            return false;
        };
        let ast = self.ast;
        if !data.flags.intersects(FlowFlags::SWITCH_CLAUSE) {
            return ran_own_call(ast, ends, data.node);
        }
        let statement = data.as_flow_switch_clause_data(ast).switch_statement;
        if !ran_own_call(ast, ends, statement) {
            return false;
        }
        if let Some(&known) = self.switch_own_calls.get(&(statement, *reader)) {
            return known;
        }
        let holds = ran_own_call(ast, ends, statement.expression(ast))
            || statement
                .case_block(ast)
                .clauses(ast)
                .nodes(ast)
                .into_iter()
                .any(|clause| ran_own_call(ast, ends, clause.expression(ast)));
        self.switch_own_calls.insert((statement, *reader), holds);
        holds
    }

    // Go: checker/flow.go:117 getTypeAtFlowNode
    pub fn get_type_at_flow_node(&mut self, f: &mut FlowState<'a>, flow: FlowNodeId) -> FlowType {
        // SUBMILLI INTERVENTION (O-661): the step leaves the type that the
        // reference has by TypeScript's tests to the step that asked, beside
        // its own (`VoidTests`, row `void-value-test`); one that is done again
        // from that type is given it (`VoidTests::given`); Go:
        // checker/flow.go:getTypeAtFlowNode
        if let Some(given) = f.void_tests.given() {
            return given;
        }
        // SUBMILLI INTERVENTION (O-130): the step notes the loop analyses
        // whose union so far its type read, from none, and leaves them to
        // the step that asked (`start_flow_question`, row
        // `loop-incomplete-narrowing`); Go: checker/flow.go:getTypeAtFlowNode
        let before = self.start_flow_question();
        let around = f.void_tests.enter();
        let flow_type = self.get_type_at_flow_node_noted(f, flow);
        f.void_tests.leave(around, flow_type);
        self.end_flow_question(before);
        flow_type
    }

    /// `getTypeAtFlowNode` within the note of its step's reads
    /// (`get_type_at_flow_node`).
    // Go: checker/flow.go:117 getTypeAtFlowNode
    #[inline(always)]
    fn get_type_at_flow_node_noted(&mut self, f: &mut FlowState<'a>, flow: FlowNodeId) -> FlowType {
        let mut flow = flow;
        if f.depth == 2000 {
            // SUBMILLI INTERVENTION (O-128): a walk made for a note after
            // the check gives no type past the limit, and no error
            // (`FlowState::is_for_a_note`); Go: checker/flow.go:getTypeAtFlowNode
            if f.is_for_a_note() {
                return FlowType {
                    t: self.error_type,
                    incomplete: false,
                };
            }
            // We have made 2000 recursive invocations. To avoid overflowing the call stack we report an error
            // and disable further control flow analysis in the containing function or module body.
            self.flow_analysis_disabled = true;
            let reference = f.reference;
            self.report_flow_control_error(reference);
            return FlowType {
                t: self.error_type,
                incomplete: false,
            };
        }
        // SUBMILLI INTERVENTION (O-128): the walks for notes have spent
        // their allowance: this one, and those of the questions it asks,
        // end with no type, incomplete so that none is cached
        // (`note_work_spent`); Go: checker/flow.go:getTypeAtFlowNode
        if self.note_work_spent() {
            return FlowType {
                t: self.error_type,
                incomplete: true,
            };
        }
        // PORT: nor does a walk go on once the program is out of work, in this
        // loop's steps neither (`checker::work`, D-2112).
        if self.out_of_work() {
            return FlowType {
                t: self.error_type,
                incomplete: false,
            };
        }
        f.depth += 1;
        let mut shared_flow = FlowNodeId::NIL;
        // SUBMILLI INTERVENTION (O-130): the first entry of this node that
        // no longer holds, whose place its new type takes (row
        // `loop-incomplete-narrowing`); Go: checker/flow.go:getTypeAtFlowNode
        let mut stale_entry: Option<usize> = None;
        // The guard holds a flow node of this checker. flowcost1: a file's
        // flow nodes come from the walk's cache (`Checker::flow_data`).
        let mut flow_data_guard = None;
        let met = f.ends.kept();
        loop {
            // SUBMILLI INTERVENTION (O-43): the walk of the layer's rule of
            // a written type predicate ends at a write of the body, with
            // the type the rule says (`type_at_write`, row
            // `user-predicates`); Go: checker/flow.go:getTypeAtFlowNode
            if let Some(t) = self.type_at_write(f, flow) {
                f.depth = f.depth.saturating_sub(1);
                return t;
            }
            let flow_data = self.flow_data(f, flow, &mut flow_data_guard);
            let flags = flow_data.flags;
            // SUBMILLI INTERVENTION (O-130): each node walked is a step,
            // charged by what it does within a charged analysis
            // (`charge_loop_step`, row `loop-incomplete-narrowing`); Go:
            // checker/flow.go:getTypeAtFlowNode
            self.charge_loop_step(flags, flow_data.antecedents.len());
            // PORT: a step that reads no node is counted too, and the walk ends
            // once the program is out of work (`checker::work`, D-2112).
            self.spend(FLOW_STEPS);
            if self.out_of_work() {
                f.depth = f.depth.saturating_sub(1);
                return FlowType {
                    t: self.error_type,
                    incomplete: false,
                };
            }
            if flags.intersects(FlowFlags::SHARED) {
                // We cache results of flow type resolution for shared nodes that were previously visited in
                // the same getFlowTypeOfReference invocation. A node is considered shared when it is the
                // antecedent of more than one node.
                let start = f.shared_flow_start as usize;
                // PORT: a long list is asked by the node (`first_shared_flow`).
                let first = self.first_shared_flow(f, flow, start);
                for i in first..self.shared_flows.len() {
                    let Some(&entry) = self.shared_flows.get(i) else {
                        break;
                    };
                    // SUBMILLI INTERVENTION (O-130): an entry that read the
                    // union so far of a loop whose analysis has ended is no
                    // hit (`holds_unfinished`, row
                    // `loop-incomplete-narrowing`), and the first such of
                    // the node is noted; the entries compared are charged
                    // (`charge_loop_lookup`); Go: checker/flow.go:getTypeAtFlowNode
                    if entry.flow == flow {
                        if self.holds_unfinished(entry.dependency) {
                            self.charge_loop_lookup(i.saturating_sub(start).saturating_add(1));
                            f.depth -= 1;
                            // SUBMILLI INTERVENTION (O-661): with the type that
                            // the node has by TypeScript's tests
                            // (`SharedFlow::by_typescript`); Go:
                            // checker/flow.go:getTypeAtFlowNode
                            f.void_tests.other = entry.by_typescript;
                            return entry.flow_type;
                        }
                        if stale_entry.is_none() {
                            stale_entry = Some(i);
                        }
                    }
                }
                self.charge_loop_lookup(self.shared_flows.len().saturating_sub(start));
                // PORT: (`checker::work`, D-2112).
                self.spend(self.shared_flows.len().saturating_sub(first) / 2);
                shared_flow = flow;
            }
            // SUBMILLI INTERVENTION (O-132): a test, a `case` or an
            // assertion's call that holds a call that may run the reading
            // function again narrows nothing (`tests_past_own_call`): it
            // tests a value read before that call ran (row
            // `narrowing-across-own-calls`); Go: checker/flow.go:getTypeAtFlowNode
            if flags.intersects(FlowFlags::CALL | FlowFlags::CONDITION | FlowFlags::SWITCH_CLAUSE)
                && self.tests_past_own_call(f, flow_data)
            {
                flow = flow_data.antecedent;
                continue;
            }
            let t: FlowType;
            if flags.intersects(FlowFlags::SUBMILLI_CASE_WRITES) {
                // SUBMILLI INTERVENTION (O-187): a reset node of the binder
                // where a `switch`'s tests may have run gives a variable
                // they assign, or a property of it, its declared type, an
                // end met at the write (`case_test_writes`, row
                // `case-test-assignment`); any other reference passes it,
                // and the walk no row ends (`FlowState::is_second`); Go:
                // checker/flow.go:getTypeAtFlowNode
                if self.meet_case_test_write(f, flow_data) {
                    t = FlowType {
                        t: f.declared_type,
                        incomplete: false,
                    };
                } else {
                    flow = flow_data.antecedent;
                    continue;
                }
            } else if flags.intersects(FlowFlags::ASSIGNMENT) {
                let assigned = self.get_type_at_flow_assignment(f, flow, flow_data);
                if !assigned.is_nil() {
                    t = assigned;
                } else {
                    flow = flow_data.antecedent;
                    continue;
                }
            } else if flags.intersects(FlowFlags::CALL) {
                t = self.get_type_at_flow_call(f, flow_data);
                if t.is_nil() {
                    flow = flow_data.antecedent;
                    continue;
                }
            } else if flags.intersects(FlowFlags::CONDITION) {
                // SUBMILLI INTERVENTION (O-128): a `??` narrows nothing: the
                // walk goes past it, and notes it as an end where the pin's
                // narrows (`passes_coalescing`, row
                // `coalesce-condition-narrowing`); Go:
                // checker/flow.go:getTypeAtFlowNode
                if self.passes_coalescing(f, flow_data) {
                    flow = flow_data.antecedent;
                    continue;
                }
                // SUBMILLI INTERVENTION (O-205): a node of the binder for a
                // way of a left operand that the pin's flow lacks
                // (`type_at_left_way`, `submilli` mode only; O-206's too);
                // Go: checker/flow.go:getTypeAtFlowNode
                t = if flags.intersects(FlowFlags::SUBMILLI_LEFT_WAY) {
                    self.type_at_left_way(f, flow_data)
                } else {
                    self.get_type_at_flow_condition(f, flow, flow_data)
                };
            } else if flags.intersects(FlowFlags::SWITCH_CLAUSE) {
                t = self.get_type_at_switch_clause(f, flow_data);
            } else if let Some(next) = call_node_antecedent(flow_data) {
                // SUBMILLI INTERVENTION (O-132): a call node of the binder
                // (a branch label of one antecedent with a node, `submilli`
                // mode only, which no reduce label targets). A walk of a
                // read that the reading function's own call may undo ends
                // at one whose range holds such a call, with the type at
                // the function's start (row `narrowing-across-own-calls`);
                // past any other it goes at once to the first node before
                // the run of call nodes that is not one, or ends it
                // (`past_call_nodes`); Go: checker/flow.go:getTypeAtFlowNode
                if let Some(own) = f
                    .call_ends
                    .as_ref()
                    .and_then(|(_, ends)| own_call_in(self.ast, ends, flow_data.node))
                {
                    f.meet_end_at(own, EndKind::OwnCall, f.initial_type);
                    t = FlowType {
                        t: f.initial_type,
                        incomplete: false,
                    };
                } else if self.ends_at_writes(f) {
                    // (The write may be a call of the run; O-43.)
                    flow = next;
                    continue;
                } else {
                    flow = self.past_call_nodes(f, next);
                    continue;
                }
            } else if flags.intersects(FlowFlags::BRANCH_LABEL) {
                let antecedents = get_branch_label_antecedents(flow, flow_data, &f.reduce_labels);
                // PORT: Go `antecedents.Next == nil` (a one-element FlowList).
                if antecedents.len() <= 1 {
                    flow = antecedents[0];
                    continue;
                }
                t = self.get_type_at_flow_branch_label(f, &antecedents);
            } else if flags.intersects(FlowFlags::LOOP_LABEL) {
                if flow_data.antecedents.len() <= 1 {
                    flow = flow_data.antecedents[0];
                    continue;
                }
                // SUBMILLI INTERVENTION (O-130): the ends the walk
                // meets in the loop are noted apart from those it met
                // before (`WalkEnds`, cached with the loop's type), and
                // follow them; Go: checker/flow.go:getTypeAtFlowNode
                f.start_loop_ends();
                t = self.get_type_at_flow_loop_label(f, flow, flow_data);
                f.join_loop_ends();
            } else if flags.intersects(FlowFlags::ARRAY_MUTATION) {
                t = self.get_type_at_flow_array_mutation(f, flow_data);
                if t.is_nil() {
                    flow = flow_data.antecedent;
                    continue;
                }
            } else if flags.intersects(FlowFlags::REDUCE_LABEL) {
                f.reduce_labels.push(ReduceLabel::of(flow_data));
                t = self.get_type_at_flow_node(f, flow_data.antecedent);
                f.reduce_labels.pop();
            } else if flags.intersects(FlowFlags::START) {
                // Check if we should continue with the control flow of the containing function.
                let container = flow_data.node;
                let (reference_kind, flow_container, initial_type) =
                    (f.reference_kind, f.flow_container, f.initial_type);
                // PERF: Go `IsPropertyAccessExpression`,
                // `IsElementAccessExpression` and the `KindThisKeyword` test
                // on the reference kind of the walk (`FlowState::reference_kind`).
                if container.is_some() && container != flow_container && {
                    reference_kind != SyntaxKind::PropertyAccessExpression
                        && reference_kind != SyntaxKind::ElementAccessExpression
                        && !(reference_kind == SyntaxKind::ThisKeyword
                            && !is_arrow_function(self.ast, container))
                } {
                    flow = container.flow_node(self.ast);
                    continue;
                }
                // At the top of the flow we have the initial type.
                t = FlowType {
                    t: initial_type,
                    incomplete: false,
                };
            } else {
                // Unreachable code errors are reported in the binding phase. Here we
                // simply return the non-auto declared type to reduce follow-on errors.
                let declared_type = f.declared_type;
                t = FlowType {
                    t: self.convert_auto_to_any(declared_type),
                    incomplete: false,
                };
            }
            // SUBMILLI INTERVENTION (O-661): what a test by `typeof` for the
            // name of a primitive type left in the place of a literal type ends
            // where `void` is there still (`hook_past_void_test`, row
            // `void-value-test`); Go: checker/flow.go:getTypeAtFlowNode
            let t = self.hook_past_void_test(f, flow, flow_data, met, t);
            if shared_flow.is_some() {
                // Record visited node and the associated type in the cache.
                // SUBMILLI INTERVENTION (O-130): with the loop analysis its
                // type read (`unfinished_dependency`, row
                // `loop-incomplete-narrowing`); Go: checker/flow.go:getTypeAtFlowNode
                let dependency = self.unfinished_dependency();
                let entry = SharedFlow {
                    flow: shared_flow,
                    flow_type: t,
                    dependency,
                    by_typescript: f.void_tests.other,
                };
                // SUBMILLI INTERVENTION (O-130): in the place of the node's
                // entry that no longer held, where it is still the node's
                // (row `loop-incomplete-narrowing`); Go:
                // checker/flow.go:getTypeAtFlowNode
                match stale_entry {
                    Some(stale) => self.renew_shared_flow(f, stale, entry),
                    None => self.shared_flows.push(entry),
                }
            }
            f.depth -= 1;
            return t;
        }
    }
}

// Go: checker/flow.go:208 getBranchLabelAntecedents
// PORT: Go returns the `*ast.FlowList`; here it is the antecedent slice of a
// flow node (see `core::FlowNode::antecedents` and `ReduceLabel`): borrowed
// from `flow_data`, or a copy of a reduce label's list (the caller changes
// the flow state while it walks the list).
// `flow_data` is `flow.get_flow()`, which the caller has read.
pub fn get_branch_label_antecedents<'a>(
    flow: FlowNodeId,
    flow_data: &'a FlowNode,
    reduce_labels: &[ReduceLabel],
) -> Cow<'a, [FlowNodeId]> {
    let mut i = reduce_labels.len();
    while i != 0 {
        i -= 1;
        let data = &reduce_labels[i];
        if data.target == flow {
            return Cow::Owned(data.antecedents.to_vec());
        }
    }
    Cow::Borrowed(&flow_data.antecedents)
}

impl<'a> Checker<'a> {
    // Go: checker/flow.go:220 getTypeAtFlowAssignment
    // PERF: `flow_data` is `flow.get_flow()`, which the caller has read
    // (perf14).
    pub fn get_type_at_flow_assignment(
        &mut self,
        f: &mut FlowState<'a>,
        flow: FlowNodeId,
        flow_data: &FlowNode,
    ) -> FlowType {
        let node = flow_data.node;
        let (reference, reference_kind, declared_type) =
            (f.reference, f.reference_kind, f.declared_type);
        // PERF: chkA. The kind of `node` is read once, for the match and the
        // `for ... in` test below. noderef1 G2: through a view (`NodeRef`),
        // which the `for ... in` test reads the grandparent with.
        let node_ref = NodeRef::new(self.ast, node);
        let node_kind = node_ref.kind(self.ast);
        // Assignments only narrow the computed type if the declared type is a union type. Thus, we
        // only need to evaluate the assigned type if the declared type is a union type.
        // PERF: this8000. See synthetic_access_memo_says_no.
        if !self.matching_reference_memo_says_no(reference, node, node_kind)
            && !self.synthetic_access_memo_says_no(reference, reference_kind, node, node_kind)
            && self.is_matching_reference_kinds(reference, reference_kind, node, node_kind)
        {
            if !self.is_reachable_flow_node(flow) {
                return FlowType {
                    t: self.unreachable_never_type,
                    incomplete: false,
                };
            }
            // SUBMILLI INTERVENTION (O-203): the node of a name written
            // through an assertion stands for the target around it
            // (`written_target`, row `asserted-write-narrowing`); Go:
            // checker/flow.go:getTypeAtFlowAssignment
            let node = written_target(self.ast, node);
            // SUBMILLI INTERVENTION (D-2012): the walk of an element of an
            // empty array, whose own type is `never`, asks what each
            // assignment gives (`hook_element_assigned`, row
            // `array-invariance`); none in `pin` mode; Go:
            // checker/flow.go:getTypeAtFlowAssignment
            if let Some(given) = self.hook_element_assigned(f, node) {
                return given;
            }
            if get_assignment_target_kind(self.ast, node) == AssignmentKind::COMPOUND {
                let flow_type = self.get_type_at_flow_node(f, flow_data.antecedent);
                let base = self.get_base_type_of_literal_type(flow_type.t);
                return self.new_flow_type(base, flow_type.incomplete);
            }
            // SUBMILLI INTERVENTION (O-26): in the walk that asks which values the
            // reference may have, the assigned one is of the type that tells its
            // operands apart (`hook_told_assignment`, row `empty-object-type`);
            // Go: checker/flow.go:getTypeAtFlowAssignment
            if let Some(t) = self.hook_told_assignment(f, node) {
                return FlowType {
                    t,
                    incomplete: false,
                };
            }
            if declared_type == self.auto_type || declared_type == self.auto_array_type {
                if self.is_empty_array_assignment(node) {
                    // SUBMILLI INTERVENTION (O-177): in `submilli` mode an
                    // empty array assigned to a variable TypeScript types by
                    // its assignments, which a reference off row
                    // `no-evolving-any`'s closed lists holds (D-884), is
                    // `unknown[]`, as the flow walk proves no type of it
                    // (`hook_held_evolving_assignment`); Go: flow.go:getTypeAtFlowAssignment
                    if declared_type == self.auto_type
                        && let Some(held) = self.hook_held_evolving_assignment(reference)
                    {
                        return FlowType {
                            t: held,
                            incomplete: false,
                        };
                    }
                    let never_type = self.never_type;
                    return FlowType {
                        t: self.get_evolving_array_type(never_type),
                        incomplete: false,
                    };
                }
                let initial_or_assigned = self.get_initial_or_assigned_type(f, node);
                let assigned_type = self.get_widened_literal_type(initial_or_assigned);
                if self.is_type_assignable_to(assigned_type, declared_type) {
                    return FlowType {
                        t: assigned_type,
                        incomplete: false,
                    };
                }
                return FlowType {
                    t: self.any_array_type,
                    incomplete: false,
                };
            }
            let mut t = declared_type;
            if is_in_compound_like_assignment(self.ast, node) {
                t = self.get_base_type_of_literal_type(t);
            }
            // SUBMILLI INTERVENTION (O-210): on a way that the pin's flow
            // lacks, a value that calls the function being resolved is not
            // asked, and may be any of the declared type
            // (`hook_untold_past_left_way`, row `and-assignment-narrowing`);
            // Go: checker/flow.go:getTypeAtFlowAssignment
            if self.ty(t).flags.intersects(TypeFlags::UNION)
                && !self.hook_untold_past_left_way(f, node)
            {
                let assigned = self.get_initial_or_assigned_type(f, node);
                return FlowType {
                    t: self.get_assignment_reduced_type(t, assigned),
                    incomplete: false,
                };
            }
            return FlowType {
                t,
                incomplete: false,
            };
        }
        // We didn't have a direct match. However, if the reference is a dotted name, this
        // may be an assignment to a left hand part of the reference. For example, for a
        // reference 'x.y.z', we may be at an assignment to 'x.y' or 'x'. In that case,
        // return the declared type.
        // PERF: chkA. `contains_matching_reference` is false at once for a
        // reference that is not an access expression (its kind is read once
        // per walk).
        if matches!(
            reference_kind,
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) && self.contains_matching_reference(reference, node)
        {
            if !self.is_reachable_flow_node(flow) {
                return FlowType {
                    t: self.unreachable_never_type,
                    incomplete: false,
                };
            }
            // A matching dotted name might also be an expando property on a function *expression*,
            // in which case we continue control flow analysis back to the function's declaration
            if is_variable_declaration(self.ast, node) && is_var_const_like(self.ast, node) {
                let init = node.initializer(self.ast);
                if init.is_some() && is_function_expression_or_arrow_function(self.ast, init) {
                    return self.get_type_at_flow_node(f, flow_data.antecedent);
                }
            }
            return FlowType {
                t: declared_type,
                incomplete: false,
            };
        }
        // for (const _ in ref) acts as a nonnull on ref
        if node_kind == SyntaxKind::VariableDeclaration && {
            let grand_parent = node_ref.parent(self.ast).parent(self.ast);
            grand_parent.kind(self.ast) == SyntaxKind::ForInStatement
                && (self.is_matching_flow_reference(f, grand_parent.expression(self.ast))
                    || self.optional_chain_contains_reference(
                        grand_parent.expression(self.ast),
                        reference,
                    ))
        } {
            let antecedent_type = self.get_type_at_flow_node(f, flow_data.antecedent).t;
            let finalized = self.finalize_evolving_array_type(antecedent_type);
            return FlowType {
                t: self.get_non_nullable_type_if_needed(finalized),
                incomplete: false,
            };
        }
        // Assignment doesn't affect reference
        FlowType::default()
    }

    // Go: checker/flow.go:276 getInitialOrAssignedType
    // PORT: takes `flow.Node` (`node`), the only part of the flow node it reads.
    pub fn get_initial_or_assigned_type(&mut self, f: &mut FlowState<'a>, node: Node) -> TypeId {
        let reference = f.reference;
        if is_variable_declaration(self.ast, node) || is_binding_element(self.ast, node) {
            let initial_type = self.get_initial_type(node);
            return self.get_narrowable_type_for_reference(
                initial_type,
                reference,
                CheckMode::NORMAL,
            );
        }
        let assigned_type = self.get_assigned_type(node);
        self.get_narrowable_type_for_reference(assigned_type, reference, CheckMode::NORMAL)
    }

    // Go: checker/flow.go:283 isEmptyArrayAssignment
    pub fn is_empty_array_assignment(&self, node: Node) -> bool {
        is_variable_declaration(self.ast, node)
            && node.initializer(self.ast).is_some()
            && is_empty_array_literal(self.ast, node.initializer(self.ast))
            || !is_binding_element(self.ast, node)
                && is_binary_expression(self.ast, node.parent(self.ast))
                && is_empty_array_literal(self.ast, node.parent(self.ast).right(self.ast))
    }

    // Go: checker/flow.go:288 getTypeAtFlowCall
    // PERF: takes the flow node that the caller has read (`flow.get_flow()`).
    pub fn get_type_at_flow_call(
        &mut self,
        f: &mut FlowState<'a>,
        flow_data: &FlowNode,
    ) -> FlowType {
        let signature = self.get_effects_signature(flow_data.node);
        if signature.is_some() {
            let predicate = self.get_type_predicate_of_signature(signature);
            if predicate.is_some()
                && (self.pred(predicate).kind == TypePredicateKind::ASSERTS_THIS
                    || self.pred(predicate).kind == TypePredicateKind::ASSERTS_IDENTIFIER)
            {
                let met = f.ends.kept();
                let flow_type = self.get_type_at_flow_node(f, flow_data.antecedent);
                let t = self.finalize_evolving_array_type(flow_type.t);
                let (pred_kind, pred_t, pred_parameter_index) = {
                    let p = self.pred(predicate);
                    (p.kind, p.t, p.parameter_index)
                };
                let arguments = flow_data.node.arguments(self.ast);
                let narrowed_type = if pred_t.is_some() {
                    self.narrow_type_by_type_predicate(
                        f,
                        t,
                        predicate,
                        flow_data.node,
                        true, /*assumeTrue*/
                    )
                } else if pred_kind == TypePredicateKind::ASSERTS_IDENTIFIER
                    && pred_parameter_index >= 0
                    && (pred_parameter_index as usize) < arguments.len()
                {
                    self.narrow_type_by_assertion(
                        f,
                        t,
                        arguments.get(pred_parameter_index as usize),
                    )
                } else {
                    t
                };
                // SUBMILLI INTERVENTION (O-435): in the walk of the reference before
                // its tests, a type that the test makes of a member of the union is
                // the member (`hook_type_before_test`, row
                // `narrowed-reference-own-type`); Go: checker/flow.go:getTypeAtFlowCall
                let narrowed_type = self.hook_type_before_test(f, t, narrowed_type);
                if narrowed_type == t {
                    return flow_type;
                }
                // SUBMILLI INTERVENTION (O-132): the ends met before the
                // assertion reach as far as it lets them
                // (`narrow_walk_ends`); Go: checker/flow.go:getTypeAtFlowCall
                self.narrow_walk_ends(f, met, t, narrowed_type);
                return self.new_flow_type(narrowed_type, flow_type.incomplete);
            }
            let return_type = self.get_return_type_of_signature(signature);
            if self.ty(return_type).flags.intersects(TypeFlags::NEVER) {
                return FlowType {
                    t: self.unreachable_never_type,
                    incomplete: false,
                };
            }
        }
        FlowType::default()
    }

    // Go: checker/flow.go:354 getTypeAtFlowCondition
    // PERF: takes the flow node that the caller has read (`flow.get_flow()`).
    pub fn get_type_at_flow_condition(
        &mut self,
        f: &mut FlowState<'a>,
        flow: FlowNodeId,
        flow_data: &FlowNode,
    ) -> FlowType {
        let met = f.ends.kept();
        let flow_type = self.get_type_at_flow_node(f, flow_data.antecedent);
        if self.ty(flow_type.t).flags.intersects(TypeFlags::NEVER) {
            return flow_type;
        }
        // If we have an antecedent type (meaning we're reachable in some way), we first
        // attempt to narrow the antecedent type. If that produces the never type, and if
        // the antecedent type is incomplete (i.e. a transient type in a loop), then we
        // take the type guard as an indication that control *could* reach here once we
        // have the complete type. We proceed by switching to the silent never type which
        // doesn't report errors when operators are applied to it. Note that this is the
        // *only* place a silent never type is ever generated.
        let assume_true = flow_data.flags.intersects(FlowFlags::TRUE_CONDITION);
        let non_evolving_type = self.finalize_evolving_array_type(flow_type.t);
        // SUBMILLI INTERVENTION (O-205): `narrowType`, told which logical
        // assignment the branch is of, whose right side tells on this way
        // (`right_side_is_silent`), and in a walk for a note the ends met before
        // the test (`test_past`, for `meet_test_end`); Go:
        // checker/flow.go:getTypeAtFlowCondition
        f.ends.test_past(Some(met));
        let narrowed_type = self.narrow_type_at_condition(f, non_evolving_type, flow, flow_data);
        f.ends.test_past(None);
        // SUBMILLI INTERVENTION (O-435): in the walk of the reference before
        // its tests, a type that the test makes of a member of the union is
        // the member (`hook_type_before_test`, row
        // `narrowed-reference-own-type`); Go: checker/flow.go:getTypeAtFlowCondition
        let narrowed_type = self.hook_type_before_test(f, non_evolving_type, narrowed_type);
        if narrowed_type == non_evolving_type {
            // SUBMILLI INTERVENTION (O-128): the walk no row ends narrows
            // by a `??` as the pin does (`pinned_condition_type`); Go:
            // checker/flow.go:getTypeAtFlowCondition
            return self.pinned_condition_type(f, flow_type, flow_data.node, assume_true);
        }
        // SUBMILLI INTERVENTION (O-132): the ends met before the test reach
        // as far as it lets them (`narrow_walk_ends`); Go:
        // checker/flow.go:getTypeAtFlowCondition
        self.narrow_walk_ends(f, met, non_evolving_type, narrowed_type);
        self.new_flow_type(narrowed_type, flow_type.incomplete)
    }

    // Go: checker/flow.go:1059 getTypeAtSwitchClause
    // PERF: takes the flow node that the caller has read (`flow.get_flow()`).
    pub fn get_type_at_switch_clause(
        &mut self,
        f: &mut FlowState<'a>,
        flow_node: &FlowNode,
    ) -> FlowType {
        let data = flow_node.as_flow_switch_clause_data(self.ast);
        let expr = skip_parentheses(self.ast, data.switch_statement.expression(self.ast));
        let met = f.ends.kept();
        let flow_type = self.get_type_at_flow_node(f, flow_node.antecedent);
        let mut t = flow_type.t;
        let reference = f.reference;
        if self.is_matching_flow_reference(f, expr) {
            // SUBMILLI INTERVENTION (O-585): in `submilli` mode with the
            // members that the one object of the value and of a `case` may be
            // of (`narrow_type_by_switch_in`, row `switch-equality-overlap`);
            // Go: checker/flow.go:getTypeAtSwitchClause
            t = self.narrow_type_by_switch_in(f, t, &data);
        } else if expr.kind(self.ast) == SyntaxKind::TypeOfExpression
            && self.is_matching_flow_reference(f, expr.expression(self.ast))
        {
            // SUBMILLI INTERVENTION (O-661): in `submilli` mode a literal type
            // beside `void` is left as the primitive type whose name the
            // clause tests for (`hook_void_value_test`, row
            // `void-value-test`); Go: checker/flow.go:getTypeAtSwitchClause
            let tested = self.narrow_type_by_switch_on_type_of(t, &data);
            t = self.hook_void_value_test(f, expr, t, tested);
        } else if expr.kind(self.ast) == SyntaxKind::TrueKeyword {
            t = self.narrow_type_by_switch_on_true(f, t, &data);
        } else {
            if self.strict_null_checks {
                if self.optional_chain_contains_reference(expr, reference) {
                    t = self.narrow_type_by_switch_optional_chain_containment(
                        t,
                        &data,
                        &mut |c: &mut Checker, t: TypeId| {
                            !c.ty(t)
                                .flags
                                .intersects(TypeFlags::UNDEFINED | TypeFlags::NEVER)
                        },
                    );
                } else if is_type_of_expression(self.ast, expr)
                    && self.optional_chain_contains_reference(expr.expression(self.ast), reference)
                {
                    t = self.narrow_type_by_switch_optional_chain_containment(
                        t,
                        &data,
                        &mut |c: &mut Checker, t: TypeId| {
                            !(c.ty(t).flags.intersects(TypeFlags::NEVER)
                                || c.ty(t).flags.intersects(TypeFlags::STRING_LITERAL)
                                    && c.get_string_literal_value_ref(t) == "undefined")
                        },
                    );
                }
            }
            let access = self.get_discriminant_property_access(f, expr, t);
            if access.is_some() {
                t = self.narrow_type_by_switch_on_discriminant_property(Some(f), t, access, &data);
            }
        }
        // SUBMILLI INTERVENTION (O-435): in the walk of the reference before
        // its tests, a type that the test makes of a member of the union is
        // the member (`hook_type_before_test`, row
        // `narrowed-reference-own-type`); Go: checker/flow.go:getTypeAtSwitchClause
        t = self.hook_type_before_test(f, flow_type.t, t);
        // SUBMILLI INTERVENTION (O-132): the ends met before the clause
        // reach as far as it lets them (`narrow_walk_ends`); Go:
        // checker/flow.go:getTypeAtSwitchClause
        self.narrow_walk_ends(f, met, flow_type.t, t);
        self.new_flow_type(t, flow_type.incomplete)
    }

    // Go: checker/flow.go:1253 getTypeAtFlowBranchLabel
    // PORT: Go `*ast.FlowList` is the antecedent slice in list order. Go's
    // `flow` parameter is not read, so it is left out.
    pub fn get_type_at_flow_branch_label(
        &mut self,
        f: &mut FlowState<'a>,
        antecedents: &[FlowNodeId],
    ) -> FlowType {
        let antecedent_start = self.antecedent_types.len();
        let mut subtype_reduction = false;
        let mut seen_incomplete = false;
        let mut bypass_flow = FlowNodeId::NIL;
        for &antecedent in antecedents {
            // The guard holds a flow node of this checker.
            // flowcost1: the walk's cached flow nodes (`Checker::flow_data`).
            let mut antecedent_node_guard = None;
            let antecedent_node = self.flow_data(f, antecedent, &mut antecedent_node_guard);
            if bypass_flow.is_nil()
                && antecedent_node.flags.intersects(FlowFlags::SWITCH_CLAUSE)
                && antecedent_node
                    .as_flow_switch_clause_data(self.ast)
                    .is_empty()
            {
                // The antecedent is the bypass branch of a potentially exhaustive switch statement.
                bypass_flow = antecedent;
                continue;
            }
            let flow_type = self.get_type_at_flow_node(f, antecedent);
            let (declared_type, initial_type) = (f.declared_type, f.initial_type);
            // If the type at a particular antecedent path is the declared type and the
            // reference is known to always be assigned (i.e. when declared and initial types
            // are the same), there is no reason to process more antecedents since the only
            // possible outcome is subtypes that will be removed in the final union type anyway.
            if flow_type.t == declared_type && declared_type == initial_type {
                self.antecedent_types.truncate(antecedent_start);
                return FlowType {
                    t: flow_type.t,
                    incomplete: false,
                };
            }
            if !self.antecedent_types[antecedent_start..].contains(&flow_type.t) {
                self.antecedent_types.push(flow_type.t);
            }
            // If an antecedent type is not a subset of the declared type, we need to perform
            // subtype reduction. This happens when a "foreign" type is injected into the control
            // flow using the instanceof operator or a user defined type predicate.
            if !self.is_type_subset_of(flow_type.t, initial_type) {
                subtype_reduction = true;
            }
            if flow_type.incomplete {
                seen_incomplete = true;
            }
        }
        if bypass_flow.is_some() {
            let flow_type = self.get_type_at_flow_node(f, bypass_flow);
            // If the bypass flow contributes a type we haven't seen yet and the switch statement
            // isn't exhaustive, process the bypass flow type. Since exhaustiveness checks increase
            // the risk of circularities, we only want to perform them when they make a difference.
            if !self.ty(flow_type.t).flags.intersects(TypeFlags::NEVER)
                && !self.antecedent_types[antecedent_start..].contains(&flow_type.t)
                && !self.is_exhaustive_switch_statement(
                    self.flow_ref(bypass_flow)
                        .as_flow_switch_clause_data(self.ast)
                        .switch_statement,
                )
            {
                let (declared_type, initial_type) = (f.declared_type, f.initial_type);
                if flow_type.t == declared_type && declared_type == initial_type {
                    self.antecedent_types.truncate(antecedent_start);
                    return FlowType {
                        t: flow_type.t,
                        incomplete: false,
                    };
                }
                self.antecedent_types.push(flow_type.t);
                if !self.is_type_subset_of(flow_type.t, initial_type) {
                    subtype_reduction = true;
                }
                if flow_type.incomplete {
                    seen_incomplete = true;
                }
            } else {
                // SUBMILLI INTERVENTION (O-661): the way past an exhaustive
                // `switch` is none into the join (`VoidTests::leave_out_way`);
                // Go: checker/flow.go:getTypeAtFlowBranchLabel
                let types = self.antecedent_types.get(antecedent_start..);
                f.void_tests.leave_out_way(types.unwrap_or(&[]));
            }
        }
        let types: Vec<TypeId> = self.antecedent_types[antecedent_start..].to_vec();
        // SUBMILLI INTERVENTION (O-661): where a way has `void`, each is of the
        // type that it has by TypeScript's tests (`hook_joined_void_tests`, row
        // `void-value-test`); Go: checker/flow.go:getTypeAtFlowBranchLabel
        let (types, subtype_reduction) = self.hook_joined_void_tests(f, types, subtype_reduction);
        // SUBMILLI INTERVENTION (D-924): the join notes no member it drops
        // where each value was held at its type before the branches
        // (`join_ways`, I-882); Go: checker/flow.go:getTypeAtFlowBranchLabel
        let ways = JoinedWays::Branches(antecedents);
        let union_or_evolving = self.join_ways(f, ways, |checker, f| {
            checker.get_union_or_evolving_array_type(
                f,
                &types,
                if subtype_reduction {
                    UnionReduction::SUBTYPE
                } else {
                    UnionReduction::LITERAL
                },
            )
        });
        let result = self.new_flow_type(union_or_evolving, seen_incomplete);
        self.antecedent_types.truncate(antecedent_start);
        result
    }

    // At flow control branch or loop junctions, if the type along every antecedent code path
    // is an evolving array type, we construct a combined evolving array type. Otherwise we
    // finalize all evolving array types.
    // Go: checker/flow.go:1314 getUnionOrEvolvingArrayType
    pub fn get_union_or_evolving_array_type(
        &mut self,
        f: &mut FlowState<'a>,
        types: &[TypeId],
        subtype_reduction: UnionReduction,
    ) -> TypeId {
        if self.is_evolving_array_type_list(types) {
            let mut element_types = Vec::with_capacity(types.len());
            for &t in types {
                element_types.push(self.get_element_type_of_evolving_array_type(t));
            }
            let element_type = self.get_union_type(&element_types);
            return self.get_evolving_array_type(element_type);
        }
        let mut finalized = Vec::with_capacity(types.len());
        for &t in types {
            finalized.push(self.finalize_evolving_array_type(t));
        }
        // SUBMILLI INTERVENTION (O-26): the walk that asks which values the
        // reference may have drops none that the pin has at the same type
        // (`hook_union_of_told`, row `empty-object-type`); Go:
        // checker/flow.go:getUnionOrEvolvingArrayType
        let subtype_reduction = Self::hook_union_of_told(f, subtype_reduction);
        let union = self.get_union_type_ex(&finalized, subtype_reduction, None, TypeId::NIL);
        let result = self.recombine_unknown_type(union);
        let declared_type = f.declared_type;
        if result != declared_type
            && (self.ty(result).flags & self.ty(declared_type).flags).intersects(TypeFlags::UNION)
            && self.ty(result).types() == self.ty(declared_type).types()
        {
            return declared_type;
        }
        result
    }

    // Go: checker/flow.go:1325 getTypeAtFlowLoopLabel
    // PERF: `flow_data` is `flow.get_flow()`, which the caller has read.
    pub fn get_type_at_flow_loop_label(
        &mut self,
        f: &mut FlowState<'a>,
        flow: FlowNodeId,
        flow_data: &FlowNode,
    ) -> FlowType {
        if f.ref_key.is_zero() {
            let ref_key = self.get_flow_reference_key(f);
            f.ref_key = ref_key;
        }
        let ref_key = f.ref_key;
        if ref_key == *NON_DOTTED_NAME_CACHE_KEY {
            // No cache key is generated when binding patterns are in unnarrowable situations
            return FlowType {
                t: f.declared_type,
                incomplete: false,
            };
        }
        let key = FlowLoopKey {
            flow_node: flow,
            ref_key,
            // SUBMILLI INTERVENTION (O-130): the walk that no row ends keeps
            // its loops' entries apart (`FlowLoopKey::walk`); Go:
            // checker/flow.go:getTypeAtFlowLoopLabel
            walk: f.walk,
        };
        // PORT: the loop is found in a table, or among those that are analysed
        // (`checker::work`, D-2112).
        self.spend(FAR_STEPS.saturating_add(self.flow_loop_stack.len()));
        // If we have previously computed the control flow type for the reference at
        // this flow loop junction, return the cached type.
        // SUBMILLI INTERVENTION (O-130): in a walk for a note, the type the
        // pin cached (`cached_loop_type`, row `loop-incomplete-narrowing`);
        // Go: checker/flow.go:getTypeAtFlowLoopLabel
        if let Some(cached) = self.cached_loop_type(f, key) {
            // SUBMILLI INTERVENTION (O-130): the cached type's ends are
            // met (`meet_loop_ends`); Go:
            // checker/flow.go:getTypeAtFlowLoopLabel
            self.meet_loop_ends(f, key);
            return FlowType {
                t: cached,
                incomplete: false,
            };
        }
        // If this flow loop junction and reference are already being processed, return
        // the union of the types computed for each branch so far, marked as incomplete.
        // It is possible to see an empty array in cases where loops are nested and the
        // back edge of the outer loop reaches an inner loop that is already being analyzed.
        // In such cases we restart the analysis of the inner loop, which will then see
        // a non-empty in-process array for the outer loop and eventually terminate because
        // the first antecedent of a loop junction is always the non-looping control flow
        // path that leads to the top.
        let in_process = self
            .flow_loop_stack
            .iter()
            .enumerate()
            .find(|(_, loop_info)| loop_info.key == key && !loop_info.types.is_empty())
            .map(|(index, loop_info)| (index, loop_info.types.clone()));
        if let Some((index, loop_types)) = in_process {
            // SUBMILLI INTERVENTION (O-130): the question read the union so
            // far of the loop at `index`, which it builds
            // (`note_unfinished_read`, row `loop-incomplete-narrowing`); Go:
            // checker/flow.go:getTypeAtFlowLoopLabel
            self.note_unfinished_read(index);
            // SUBMILLI INTERVENTION (O-661): with the union by TypeScript's
            // tests (`FlowLoopInfo::by_typescript`); Go:
            // checker/flow.go:getTypeAtFlowLoopLabel
            if let Some(frame) = self.flow_loop_stack.get(index) {
                f.void_tests.other = frame.by_typescript;
            }
            let union =
                self.get_union_or_evolving_array_type(f, &loop_types, UnionReduction::LITERAL);
            return self.new_flow_type(union, true /*incomplete*/);
        }
        // SUBMILLI INTERVENTION (O-130): the type an analysis of the loop
        // left unfinished, where the stack below is the one it read, or
        // the union to start from, where the analyses below are the same
        // ones (`unfinished_loop_type`, row `loop-incomplete-narrowing`);
        // Go: checker/flow.go:getTypeAtFlowLoopLabel
        let start = match self.unfinished_loop_type(f, key) {
            KeptLoop::Answer(flow_type) => return flow_type,
            KeptLoop::Start(start, by_typescript) => Some((start, by_typescript)),
            KeptLoop::Nothing => None,
        };
        // Add the flow loop junction and reference to the in-process stack and analyze
        // each antecedent code path.
        // SUBMILLI INTERVENTION (O-130): the analysis notes the loops whose
        // union so far it reads, from none, its frames at the top of the
        // stack, with its number (`start_loop_analysis`, row
        // `loop-incomplete-narrowing`); Go: checker/flow.go:getTypeAtFlowLoopLabel
        let mut analysis = self.start_loop_analysis(key);
        let mut antecedent_types: Vec<TypeId> = Vec::with_capacity(4);
        let mut subtype_reduction = false;
        let mut first_antecedent_type = FlowType {
            t: TypeId::NIL,
            incomplete: false,
        };
        // SUBMILLI INTERVENTION (O-130): whether the type before the loop
        // is incomplete where the pin's was complete (`LoopEntry::Withheld`,
        // row `loop-incomplete-narrowing`); Go:
        // checker/flow.go:getTypeAtFlowLoopLabel
        let mut entry_withheld = false;
        // SUBMILLI INTERVENTION (O-130): the analysis starts from the union
        // an earlier one found (`start_from`), and makes another pass over
        // the back edges, from the union it found, where a read in its pass
        // saw less of it (`next_loop_antecedent`, row
        // `loop-incomplete-narrowing`); Go: checker/flow.go:getTypeAtFlowLoopLabel
        if let Some(start) = start {
            self.start_from(
                f,
                &mut analysis,
                start,
                &mut antecedent_types,
                &mut subtype_reduction,
            );
        }
        while let Some(antecedent) =
            self.next_loop_antecedent(f, &mut analysis, &flow_data.antecedents, &antecedent_types)
        {
            let flow_type;
            if first_antecedent_type.t.is_nil() {
                // The first antecedent of a loop junction is always the non-looping control
                // flow path that leads to the top.
                // SUBMILLI INTERVENTION (O-130): whether the walk to the
                // loop gave a type incomplete where the pin's was complete
                // (`FinishedLoops::withheld_types`, row
                // `loop-incomplete-narrowing`); Go:
                // checker/flow.go:getTypeAtFlowLoopLabel
                let withheld = self.withheld_types();
                first_antecedent_type = self.get_type_at_flow_node(f, antecedent);
                entry_withheld = self.withheld_types() != withheld;
                flow_type = FlowType {
                    t: first_antecedent_type.t,
                    incomplete: first_antecedent_type.incomplete,
                };
            } else {
                // All but the first antecedent are the looping control flow paths that lead
                // back to the loop junction. We track these on the flow loop stack.
                // PORT: Go appends a slice header that shares `antecedentTypes`; this
                // frame does not change `antecedentTypes` while the entry is on the
                // stack, so a copy is equivalent.
                // SUBMILLI INTERVENTION (O-130): with the numbers of its
                // contents (`frame_content`), of its analysis and of the
                // stack up to it (`frame_prefix`, row
                // `loop-incomplete-narrowing`); Go:
                // checker/flow.go:getTypeAtFlowLoopLabel
                let content = self.frame_content(&mut analysis, &antecedent_types);
                let prefix = self.frame_prefix(content);
                self.flow_loop_stack.push(FlowLoopInfo {
                    key,
                    types: antecedent_types.clone(),
                    analysis: analysis.number(),
                    prefix,
                    lineage: analysis.lineage(),
                    read: false,
                    // SUBMILLI INTERVENTION (O-661): with the union by
                    // TypeScript's tests; Go:
                    // checker/flow.go:getTypeAtFlowLoopLabel
                    by_typescript: analysis.by_typescript(),
                });
                // PORT: Go sets `c.flowTypeCache = nil`; the map field is taken and
                // restored instead.
                let save_flow_type_cache = std::mem::take(&mut self.flow_type_cache);
                flow_type = self.get_type_at_flow_node(f, antecedent);
                self.flow_type_cache = save_flow_type_cache;
                let frame = self.flow_loop_stack.pop();
                // SUBMILLI INTERVENTION (O-130): the pass learns the union
                // a read of the frame saw (`fold_frame_read`, row
                // `loop-incomplete-narrowing`); Go:
                // checker/flow.go:getTypeAtFlowLoopLabel
                Self::fold_frame_read(&mut analysis, frame.as_ref());
                // If we see a value appear in the cache it is a sign that control flow analysis
                // was restarted and completed by checkExpressionCached. We can simply pick up
                // the resulting type and bail out.
                if let Some(&cached) = self.flow_loop_cache.get(&key) {
                    if cached.is_some() {
                        // SUBMILLI INTERVENTION (O-130): the cached type is a
                        // finished analysis's: this one's reads are dropped
                        // (row `loop-incomplete-narrowing`); Go:
                        // checker/flow.go:getTypeAtFlowLoopLabel
                        self.drop_loop_analysis(analysis);
                        // SUBMILLI INTERVENTION (O-130): the type a restarted
                        // analysis cached, with its ends (`meet_loop_ends`);
                        // Go: checker/flow.go:getTypeAtFlowLoopLabel
                        self.meet_loop_ends(f, key);
                        return FlowType {
                            t: cached,
                            incomplete: false,
                        };
                    }
                }
            }
            // SUBMILLI INTERVENTION (O-661): where a way into the loop has
            // `void`, each is of the type that it has by TypeScript's tests
            // (`hook_loop_void_tests`, row `void-value-test`); Go:
            // checker/flow.go:getTypeAtFlowLoopLabel
            let flow_type = self.hook_loop_void_tests(
                f,
                &mut analysis,
                &mut antecedent_types,
                &mut subtype_reduction,
                flow_type,
            );
            if !antecedent_types.contains(&flow_type.t) {
                antecedent_types.push(flow_type.t);
            }
            // If an antecedent type is not a subset of the declared type, we need to perform
            // subtype reduction. This happens when a "foreign" type is injected into the control
            // flow using the instanceof operator or a user defined type predicate.
            let (declared_type, initial_type) = (f.declared_type, f.initial_type);
            if !self.is_type_subset_of(flow_type.t, initial_type) {
                subtype_reduction = true;
            }
            // If the type at a particular antecedent path is the declared type there is no
            // reason to process more antecedents since the only possible outcome is subtypes
            // that will be removed in the final union type anyway.
            if flow_type.t == declared_type {
                break;
            }
        }
        // The result is incomplete if the first antecedent (the non-looping control flow path)
        // is incomplete.
        // SUBMILLI INTERVENTION (D-924): the join notes no member it drops
        // where each value was held at its type before the loop
        // (`join_ways`, I-882); Go: checker/flow.go:getTypeAtFlowLoopLabel
        let ways = JoinedWays::Loop(first_antecedent_type.t);
        let result = self.join_ways(f, ways, |checker, f| {
            checker.get_union_or_evolving_array_type(
                f,
                &antecedent_types,
                if subtype_reduction {
                    UnionReduction::SUBTYPE
                } else {
                    UnionReduction::LITERAL
                },
            )
        });
        // SUBMILLI INTERVENTION (O-130): the loop is an end of the walk
        // where the pin may keep another type for it, and has the check's
        // type in the walk for a note (`meet_loops_end`); Go:
        // checker/flow.go:getTypeAtFlowLoopLabel
        let result = self.meet_loops_end(f, &analysis, &antecedent_types, flow_data.node, result);
        // SUBMILLI INTERVENTION (O-661): the loop's type by TypeScript's tests
        // (`note_loop_void_tests`, row `void-value-test`); Go:
        // checker/flow.go:getTypeAtFlowLoopLabel
        self.note_loop_void_tests(f, &analysis);
        // SUBMILLI INTERVENTION (O-130): a loop whose analysis read the
        // union so far of an enclosing one has no finished type: it is not
        // cached, and is incomplete to its caller, as where the type before
        // it is; what the analysis leaves is kept as far as it holds
        // (`end_loop_analysis`, row `loop-incomplete-narrowing`); one of a
        // walk past the allowance of the walks for notes neither
        // (`note_work_spent`); Go:
        // checker/flow.go:getTypeAtFlowLoopLabel
        let unfinished = self.end_loop_analysis(
            f,
            analysis,
            &antecedent_types,
            result,
            if first_antecedent_type.incomplete {
                if entry_withheld {
                    LoopEntry::Withheld
                } else {
                    LoopEntry::Incomplete
                }
            } else {
                LoopEntry::Complete
            },
        );
        if first_antecedent_type.incomplete || unfinished || self.note_work_spent() {
            return self.new_flow_type(result, true /*incomplete*/);
        }
        self.flow_loop_cache.insert(key, result);
        // SUBMILLI INTERVENTION (O-130): the ends the walk met in the
        // loop, cached with its type (`WalkEnds`); Go:
        // checker/flow.go:getTypeAtFlowLoopLabel
        if !f.ends.is_empty() {
            self.flow_loop_ends.insert(key, f.ends.clone());
        }
        // SUBMILLI INTERVENTION (O-661): the loop's type by TypeScript's
        // tests, beside the cached one (`Checker::loop_void_tests`); Go:
        // checker/flow.go:getTypeAtFlowLoopLabel
        if f.void_tests.other.is_some() {
            self.loop_void_tests.insert(key, f.void_tests.other);
        }
        FlowType {
            t: result,
            incomplete: false,
        }
    }

    // SUBMILLI INTERVENTION (O-130): a walk that reads the cached
    // type of a loop meets the ends the walk that cached it met there
    // (`WalkEnds`), as if it had walked the loop; Go:
    // checker/flow.go:getTypeAtFlowLoopLabel
    fn meet_loop_ends(&mut self, f: &mut FlowState<'a>, key: FlowLoopKey) {
        if let Some(ends) = self.flow_loop_ends.get(&key) {
            f.ends.join(ends);
        }
        // SUBMILLI INTERVENTION (O-661): and has the loop's type by
        // TypeScript's tests (`Checker::loop_void_tests`); Go:
        // checker/flow.go:getTypeAtFlowLoopLabel
        if let Some(&other) = self.loop_void_tests.get(&key) {
            f.void_tests.other = other;
        }
    }

    // Go: checker/flow.go:1404 getTypeAtFlowArrayMutation
    // PERF: takes the flow node that the caller has read (`flow.get_flow()`).
    pub fn get_type_at_flow_array_mutation(
        &mut self,
        f: &mut FlowState<'a>,
        flow_node: &FlowNode,
    ) -> FlowType {
        let declared_type = f.declared_type;
        if declared_type == self.auto_type || declared_type == self.auto_array_type {
            let node = flow_node.node;
            let expr = if is_call_expression(self.ast, node) {
                node.expression(self.ast).expression(self.ast)
            } else {
                node.left(self.ast).expression(self.ast)
            };
            let reference = f.reference;
            let candidate = self.get_reference_candidate(expr);
            if self.is_matching_flow_reference(f, candidate) {
                let flow_type = self.get_type_at_flow_node(f, flow_node.antecedent);
                if self
                    .ty(flow_type.t)
                    .object_flags
                    .intersects(ObjectFlags::EVOLVING_ARRAY)
                {
                    let mut evolved_type = flow_type.t;
                    if is_call_expression(self.ast, node) {
                        for arg in node.arguments(self.ast) {
                            evolved_type = self.add_evolving_array_element_type(evolved_type, arg);
                        }
                    } else {
                        // We must get the context free expression type so as to not recur in an uncached fashion on the LHS (which causes exponential blowup in compile time)
                        let index_type = self.get_context_free_type_of_expression(
                            node.left(self.ast).argument_expression(self.ast),
                        );
                        if self.is_type_assignable_to_kind(index_type, TypeFlags::NUMBER_LIKE) {
                            evolved_type = self.add_evolving_array_element_type(
                                evolved_type,
                                node.right(self.ast),
                            );
                        }
                    }
                    return self.new_flow_type(evolved_type, flow_type.incomplete);
                }
                return flow_type;
            }
        }
        FlowType {
            t: TypeId::NIL,
            incomplete: false,
        }
    }

    // Go: checker/flow.go:1590 reportFlowControlError
    pub fn report_flow_control_error(&mut self, node: Node) {
        let block = find_ancestor(self.ast, node, |n| is_function_or_module_block(self.ast, n));
        let source_file = get_source_file_of_node(self.ast, node);
        let span = get_range_of_token_at_position(
            self.ast,
            source_file,
            block.statement_list(self.ast).pos(self.ast),
        );
        self.add_diagnostic(new_diagnostic(
            source_file,
            span,
            diag::The_containing_function_or_module_body_is_too_large_for_control_flow_analysis,
            vec![],
        ));
    }

    // Go: checker/flow.go:2466 getFlowTypeInConstructor
    pub fn get_flow_type_in_constructor(&mut self, symbol: SymbolId, constructor: Node) -> TypeId {
        let name = self.sym(symbol).name.clone();
        let access_name = if self
            .ast
            .names
            .text(&name)
            .starts_with(&format!("{}#", INTERNAL_SYMBOL_NAME_PREFIX))
        {
            // Go: symbol.Name[strings.Index(symbol.Name, "@")+1:]
            let text = self.ast.names.text(&name);
            let start = text.find('@').map_or(0, |i| i + 1);
            self.factory.new_private_identifier(&text[start..])
        } else {
            self.factory.new_identifier(self.ast.names.text(&name))
        };
        let this_keyword = self.factory.new_keyword_expression(SyntaxKind::ThisKeyword);
        let reference = self.factory.new_property_access_expression(
            this_keyword,
            Node::NIL,
            access_name,
            NodeFlags::NONE,
        );
        set_node_parent(self.ast, reference.expression(self.ast), reference);
        set_node_parent(self.ast, reference, constructor);
        set_node_flow_node(self.ast, reference, constructor.return_flow_node(self.ast));
        let flow_type = self.get_flow_type_of_property(reference, symbol);
        if self.no_implicit_any
            && (flow_type == self.auto_type || flow_type == self.auto_array_type)
        {
            let value_declaration = self.sym(symbol).value_declaration;
            let symbol_text = self.symbol_to_string(symbol);
            let type_text = self.type_to_string_exported(flow_type);
            self.error(
                value_declaration,
                diag::Member_0_implicitly_has_an_1_type,
                args![symbol_text, type_text],
            );
        }
        // We don't infer a type if assignments are only null or undefined.
        if self.every_type(flow_type, &mut |c: &mut Checker, t: TypeId| {
            c.is_nullable_type(t)
        }) {
            return TypeId::NIL;
        }
        self.convert_auto_to_any(flow_type)
    }

    // Go: checker/flow.go:2488 getFlowTypeInStaticBlocks
    pub fn get_flow_type_in_static_blocks(
        &mut self,
        symbol: SymbolId,
        static_blocks: &[Node],
    ) -> TypeId {
        let name = self.sym(symbol).name.clone();
        let access_name = if self
            .ast
            .names
            .text(&name)
            .starts_with(&format!("{}#", INTERNAL_SYMBOL_NAME_PREFIX))
        {
            // Go: symbol.Name[strings.Index(symbol.Name, "@")+1:]
            let text = self.ast.names.text(&name);
            let start = text.find('@').map_or(0, |i| i + 1);
            self.factory.new_private_identifier(&text[start..])
        } else {
            self.factory.new_identifier(self.ast.names.text(&name))
        };
        for &static_block in static_blocks {
            let this_keyword = self.factory.new_keyword_expression(SyntaxKind::ThisKeyword);
            let reference = self.factory.new_property_access_expression(
                this_keyword,
                Node::NIL,
                access_name,
                NodeFlags::NONE,
            );
            set_node_parent(self.ast, reference.expression(self.ast), reference);
            set_node_parent(self.ast, reference, static_block);
            set_node_flow_node(self.ast, reference, static_block.return_flow_node(self.ast));
            let flow_type = self.get_flow_type_of_property(reference, symbol);
            if self.no_implicit_any
                && (flow_type == self.auto_type || flow_type == self.auto_array_type)
            {
                let value_declaration = self.sym(symbol).value_declaration;
                let symbol_text = self.symbol_to_string(symbol);
                let type_text = self.type_to_string_exported(flow_type);
                self.error(
                    value_declaration,
                    diag::Member_0_implicitly_has_an_1_type,
                    args![symbol_text, type_text],
                );
            }
            // We don't infer a type if assignments are only null or undefined.
            if self.every_type(flow_type, &mut |c: &mut Checker, t: TypeId| {
                c.is_nullable_type(t)
            }) {
                continue;
            }
            return self.convert_auto_to_any(flow_type);
        }
        TypeId::NIL
    }
}
