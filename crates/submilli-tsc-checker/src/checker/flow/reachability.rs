//! Whether a flow node is reachable, and `super` calls before `this`.

use crate::prelude::*;
use smallvec::SmallVec;

/// Of how many nodes of a straight flow one is marked with its end
/// ([`Checker::past_straight_flow`]).
const MARKED_FLOW_NODES: usize = 16;

/// What waits, in a walk of this module, for the answer of a node inside it. Go
/// calls itself there, a frame for each join of a body that was not asked about
/// before (I-2667): here they are a list, and every step and its order is Go's.
enum Waiting {
    /// The shared node whose answer is kept.
    Kept(FlowNodeId),
    /// The branch label of which the ways before `next` are walked; its ways are
    /// `reduced` where a reduce label around it says so.
    Ways {
        label: FlowNodeId,
        reduced: Option<Box<[FlowNodeId]>>,
        next: usize,
    },
    /// The reduce label whose antecedents hold within it.
    Reduced,
}

/// Where a step of a walk leads: on to a node (with Go's `noCacheCheck`), or to
/// an answer for what waits.
enum FlowStep {
    On(FlowNodeId, bool),
    Answer(bool),
}

impl<'a> Checker<'a> {
    /// The ways of the branch label `flow`, none of them walked yet.
    fn ways_of(flow: FlowNodeId, flow_data: &FlowNode, f: &FlowState<'a>) -> Waiting {
        let reduced = match get_branch_label_antecedents(flow, flow_data, &f.reduce_labels) {
            std::borrow::Cow::Owned(ways) => Some(ways.into_boxed_slice()),
            std::borrow::Cow::Borrowed(_) => None,
        };
        Waiting::Ways {
            label: flow,
            reduced,
            next: 0,
        }
    }

    /// The way `next` of the branch label `label` ([`Waiting::Ways`]).
    fn way_of(
        &self,
        f: &mut FlowState<'a>,
        label: FlowNodeId,
        reduced: Option<&[FlowNodeId]>,
        next: usize,
    ) -> Option<FlowNodeId> {
        if let Some(ways) = reduced {
            return ways.get(next).copied();
        }
        let mut guard = None;
        self.flow_data(f, label, &mut guard)
            .antecedents
            .get(next)
            .copied()
    }

    // Go: checker/flow.go:2513 isReachableFlowNode
    pub fn is_reachable_flow_node(&mut self, flow: FlowNodeId) -> bool {
        let result = self.is_reachable_flow_node_worker(
            &mut FlowState::default(),
            flow,
            false, /*noCacheCheck*/
        );
        self.last_flow_node = flow;
        self.last_flow_node_reachable = result;
        result
    }

    // Go: checker/flow.go:2522 isReachableFlowNodeWorker
    fn is_reachable_flow_node_worker(
        &mut self,
        f: &mut FlowState<'a>,
        mut flow: FlowNodeId,
        mut no_cache_check: bool,
    ) -> bool {
        let mut waiting: SmallVec<[Waiting; 8]> = SmallVec::new();
        'walk: loop {
            let answer = match self.reachable_step(f, &mut waiting, flow, no_cache_check) {
                FlowStep::On(next, unkept) => {
                    (flow, no_cache_check) = (next, unkept);
                    continue;
                }
                FlowStep::Answer(answer) => answer,
            };
            while let Some(around) = waiting.pop() {
                match around {
                    Waiting::Kept(shared) => {
                        self.flow_node_reachable.insert(shared, answer);
                    }
                    Waiting::Reduced => {
                        f.reduce_labels.pop();
                    }
                    // A branching point is reachable if any branch is reachable.
                    Waiting::Ways {
                        label,
                        reduced,
                        next,
                    } => {
                        if !answer
                            && let Some(way) = self.way_of(f, label, reduced.as_deref(), next)
                        {
                            waiting.push(Waiting::Ways {
                                label,
                                reduced,
                                next: next.saturating_add(1),
                            });
                            (flow, no_cache_check) = (way, false);
                            continue 'walk;
                        }
                    }
                }
            }
            return answer;
        }
    }

    /// A step of [`Self::is_reachable_flow_node_worker`], up to a node that waits
    /// for one inside it, or to an answer.
    fn reachable_step(
        &mut self,
        f: &mut FlowState<'a>,
        waiting: &mut SmallVec<[Waiting; 8]>,
        mut flow: FlowNodeId,
        mut no_cache_check: bool,
    ) -> FlowStep {
        loop {
            // PORT: the program is out of work (`checker::work`, D-2112).
            self.spend(1);
            if self.out_of_work() {
                return FlowStep::Answer(true);
            }
            if flow == self.last_flow_node {
                return FlowStep::Answer(self.last_flow_node_reachable);
            }
            // The guard holds a flow node of this checker.
            // flowcost1: the walk's cached flow nodes (`Checker::flow_data`).
            let mut flow_data_guard = None;
            let flow_data = self.flow_data(f, flow, &mut flow_data_guard);
            let flags = flow_data.flags;
            if flags.intersects(FlowFlags::SHARED) {
                if !no_cache_check && f.reduce_labels.is_empty() {
                    if let Some(&reachable) = self.flow_node_reachable.get(&flow) {
                        return FlowStep::Answer(reachable);
                    }
                    waiting.push(Waiting::Kept(flow));
                    return FlowStep::On(flow, true /*noCacheCheck*/);
                }
                no_cache_check = false;
            }
            if flags.intersects(
                FlowFlags::ASSIGNMENT | FlowFlags::CONDITION | FlowFlags::ARRAY_MUTATION,
            ) {
                flow = self.past_straight_flow(f, flow_data.antecedent);
            } else if flags.intersects(FlowFlags::CALL) {
                let signature = self.get_effects_signature(flow_data.node);
                if signature.is_some() {
                    let predicate = self.get_type_predicate_of_signature(signature);
                    if predicate.is_some()
                        && self.pred(predicate).kind == TypePredicateKind::ASSERTS_IDENTIFIER
                        && self.pred(predicate).t.is_nil()
                    {
                        let arguments = flow_data.node.arguments(self.ast);
                        let parameter_index = self.pred(predicate).parameter_index;
                        if parameter_index >= 0
                            && (parameter_index as usize) < arguments.len()
                            && self.is_false_expression(arguments.get(parameter_index as usize))
                        {
                            return FlowStep::Answer(false);
                        }
                    }
                    let return_type = self.get_return_type_of_signature(signature);
                    if self.ty(return_type).flags.intersects(TypeFlags::NEVER) {
                        return FlowStep::Answer(false);
                    }
                }
                flow = flow_data.antecedent;
            } else if let Some(antecedent) = call_node_antecedent(flow_data) {
                // SUBMILLI INTERVENTION (O-132): a call node of the binder
                // (`submilli` mode only) is as reachable as its antecedent,
                // walked past its run of call nodes at once, with no frame
                // per node; Go: checker/flow.go:isReachableFlowNodeWorker
                flow = self.past_call_nodes(f, antecedent);
                no_cache_check = false;
            } else if flags.intersects(FlowFlags::BRANCH_LABEL) {
                waiting.push(Self::ways_of(flow, flow_data, f));
                return FlowStep::Answer(false);
            } else if flags.intersects(FlowFlags::LOOP_LABEL) {
                if flow_data.antecedents.is_empty() {
                    return FlowStep::Answer(false);
                }
                // A loop is reachable if the control flow path that leads to the top is reachable.
                flow = flow_data.antecedents[0];
            } else if flags.intersects(FlowFlags::SWITCH_CLAUSE) {
                // The control flow path representing an unmatched value in a switch statement with
                // no default clause is unreachable if the switch statement is exhaustive.
                let data = flow_data.as_flow_switch_clause_data(self.ast);
                if data.clause_start == data.clause_end
                    && self.is_exhaustive_switch_statement(data.switch_statement)
                {
                    return FlowStep::Answer(false);
                }
                flow = flow_data.antecedent;
            } else if flags.intersects(FlowFlags::REDUCE_LABEL) {
                // Cache is unreliable once we start adjusting labels
                self.last_flow_node = FlowNodeId::NIL;
                f.reduce_labels.push(ReduceLabel::of(flow_data));
                waiting.push(Waiting::Reduced);
                return FlowStep::On(flow_data.antecedent, false /*noCacheCheck*/);
            } else {
                return FlowStep::Answer(!flags.intersects(FlowFlags::UNREACHABLE));
            }
        }
    }

    /// The first node from `flow` up that says something of whether what follows
    /// it is reached: past assignments, conditions, and calls with no effect on the
    /// flow, which are as reachable as what is before them, up to a shared node or
    /// the last one that was asked about. Go walks them at each question, and the
    /// walk of a variable that `n` statements in a row write asks one at each: the
    /// cube of their number. Here every [`MARKED_FLOW_NODES`]th node walked is
    /// marked with the node that the run led to, which never changes: a call's
    /// effects are kept as well, once asked (`get_effects_signature`) (HRD-002,
    /// D-2113).
    fn past_straight_flow(&mut self, f: &mut FlowState<'a>, mut flow: FlowNodeId) -> FlowNodeId {
        let mut marked: SmallVec<[FlowNodeId; 8]> = SmallVec::new();
        for walked in 1_usize.. {
            if flow == self.last_flow_node || self.out_of_work() {
                break;
            }
            if let Some(&past) = self.straight_flows.get(&flow) {
                flow = past;
                break;
            }
            self.spend(1);
            let mut guard = None;
            let data = self.flow_data(f, flow, &mut guard);
            let (flags, node, antecedent) = (data.flags, data.node, data.antecedent);
            if flags.intersects(FlowFlags::SHARED) {
                break;
            }
            // SUBMILLI INTERVENTION (O-132): a call node of the binder (`submilli`
            // mode only) is as reachable as its antecedent; Go:
            // checker/flow.go:isReachableFlowNodeWorker
            let call_node = call_node_antecedent(data);
            let next = if flags.intersects(
                FlowFlags::ASSIGNMENT | FlowFlags::CONDITION | FlowFlags::ARRAY_MUTATION,
            ) || flags.intersects(FlowFlags::CALL)
                && self.get_effects_signature(node).is_nil()
            {
                antecedent
            } else if let Some(next) = call_node {
                next
            } else {
                break;
            };
            if walked.is_multiple_of(MARKED_FLOW_NODES) {
                marked.push(flow);
            }
            flow = next;
        }
        for node in marked {
            self.straight_flows.insert(node, flow);
        }
        flow
    }

    // Go: checker/flow.go:2589 isFalseExpression
    pub fn is_false_expression(&mut self, expr: Node) -> bool {
        let node = skip_parentheses(self.ast, expr);
        if node.kind(self.ast) == SyntaxKind::FalseKeyword {
            return true;
        }
        if is_binary_expression(self.ast, node) {
            let operator = node.operator_token(self.ast).kind(self.ast);
            return operator == SyntaxKind::AmpersandAmpersandToken
                && (self.is_false_expression(node.left(self.ast))
                    || self.is_false_expression(node.right(self.ast)))
                || operator == SyntaxKind::BarBarToken
                    && self.is_false_expression(node.left(self.ast))
                    && self.is_false_expression(node.right(self.ast));
        }
        false
    }

    // Return true if the given flow node is preceded by a 'super(...)' call in every possible code path
    // leading to the node.
    // Go: checker/flow.go:2604 isPostSuperFlowNode
    pub fn is_post_super_flow_node(&mut self, flow: FlowNodeId, no_cache_check: bool) -> bool {
        self.is_post_super_flow_node_worker(&mut FlowState::default(), flow, no_cache_check)
    }

    // Go: checker/flow.go:2611 isPostSuperFlowNodeWorker
    fn is_post_super_flow_node_worker(
        &mut self,
        f: &mut FlowState<'a>,
        mut flow: FlowNodeId,
        mut no_cache_check: bool,
    ) -> bool {
        let mut waiting: SmallVec<[Waiting; 8]> = SmallVec::new();
        'walk: loop {
            let answer = match self.post_super_step(f, &mut waiting, flow, no_cache_check) {
                FlowStep::On(next, unkept) => {
                    (flow, no_cache_check) = (next, unkept);
                    continue;
                }
                FlowStep::Answer(answer) => answer,
            };
            while let Some(around) = waiting.pop() {
                match around {
                    // PORT: Go computes and caches the result here, then falls
                    // through and walks the node again; kept as is.
                    Waiting::Kept(shared) => {
                        self.flow_node_post_super.insert(shared, answer);
                        (flow, no_cache_check) = (shared, true);
                        continue 'walk;
                    }
                    Waiting::Reduced => {
                        f.reduce_labels.pop();
                    }
                    Waiting::Ways {
                        label,
                        reduced,
                        next,
                    } => {
                        if answer && let Some(way) = self.way_of(f, label, reduced.as_deref(), next)
                        {
                            waiting.push(Waiting::Ways {
                                label,
                                reduced,
                                next: next.saturating_add(1),
                            });
                            (flow, no_cache_check) = (way, false);
                            continue 'walk;
                        }
                    }
                }
            }
            return answer;
        }
    }

    /// A step of [`Self::is_post_super_flow_node_worker`], up to a node that waits
    /// for one inside it, or to an answer.
    fn post_super_step(
        &mut self,
        f: &mut FlowState<'a>,
        waiting: &mut SmallVec<[Waiting; 8]>,
        mut flow: FlowNodeId,
        mut no_cache_check: bool,
    ) -> FlowStep {
        loop {
            // PORT: the program is out of work (`checker::work`, D-2112).
            self.spend(1);
            if self.out_of_work() {
                return FlowStep::Answer(true);
            }
            // The guard holds a flow node of this checker.
            // flowcost1: the walk's cached flow nodes (`Checker::flow_data`).
            let mut flow_data_guard = None;
            let flow_data = self.flow_data(f, flow, &mut flow_data_guard);
            let flags = flow_data.flags;
            if flags.intersects(FlowFlags::SHARED) {
                if !no_cache_check {
                    if let Some(&post_super) = self.flow_node_post_super.get(&flow) {
                        return FlowStep::Answer(post_super);
                    }
                    waiting.push(Waiting::Kept(flow));
                    return FlowStep::On(flow, true /*noCacheCheck*/);
                }
                no_cache_check = false;
            }
            // SUBMILLI INTERVENTION (O-205): a way of a left operand that no
            // run takes (`has_left_way`, `submilli` mode only; O-206's too)
            // is as an unreachable node is; Go:
            // checker/flow.go:isPostSuperFlowNodeWorker
            if flags.intersects(FlowFlags::SUBMILLI_LEFT_WAY) && !self.has_left_way(flow_data) {
                return FlowStep::Answer(true);
            }
            if flags.intersects(
                FlowFlags::ASSIGNMENT
                    | FlowFlags::CONDITION
                    | FlowFlags::ARRAY_MUTATION
                    | FlowFlags::SWITCH_CLAUSE,
            ) {
                flow = flow_data.antecedent;
            } else if flags.intersects(FlowFlags::CALL) {
                if flow_data.node.expression(self.ast).kind(self.ast) == SyntaxKind::SuperKeyword {
                    return FlowStep::Answer(true);
                }
                flow = flow_data.antecedent;
            } else if let Some(antecedent) = call_node_antecedent(flow_data) {
                // SUBMILLI INTERVENTION (O-132): a call node of the binder
                // (`submilli` mode only) is post-super as its antecedent
                // is, walked past its run of call nodes at once, with no
                // frame per node; Go: checker/flow.go:isPostSuperFlowNodeWorker
                flow = self.past_call_nodes(f, antecedent);
                no_cache_check = false;
            } else if flags.intersects(FlowFlags::BRANCH_LABEL) {
                waiting.push(Self::ways_of(flow, flow_data, f));
                return FlowStep::Answer(true);
            } else if flags.intersects(FlowFlags::LOOP_LABEL) {
                // A loop is post-super if the control flow path that leads to the top is post-super.
                flow = flow_data.antecedents[0];
            } else if flags.intersects(FlowFlags::REDUCE_LABEL) {
                f.reduce_labels.push(ReduceLabel::of(flow_data));
                waiting.push(Waiting::Reduced);
                return FlowStep::On(flow_data.antecedent, false /*noCacheCheck*/);
            } else {
                // Unreachable nodes are considered post-super to silence errors
                return FlowStep::Answer(flags.intersects(FlowFlags::UNREACHABLE));
            }
        }
    }
}
