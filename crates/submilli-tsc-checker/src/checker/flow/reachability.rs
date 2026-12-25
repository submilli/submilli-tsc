//! Whether a flow node is reachable, and `super` calls before `this`.

use crate::prelude::*;

impl<'a> Checker<'a> {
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
    pub fn is_reachable_flow_node_worker(
        &mut self,
        f: &mut FlowState<'a>,
        flow: FlowNodeId,
        no_cache_check: bool,
    ) -> bool {
        let mut flow = flow;
        let mut no_cache_check = no_cache_check;
        loop {
            if flow == self.last_flow_node {
                return self.last_flow_node_reachable;
            }
            // The guard holds a flow node of this checker.
            // flowcost1: the walk's cached flow nodes (`Checker::flow_data`).
            let mut flow_data_guard = None;
            let flow_data = self.flow_data(f, flow, &mut flow_data_guard);
            let flags = flow_data.flags;
            if flags.intersects(FlowFlags::SHARED) {
                if !no_cache_check && f.reduce_labels.is_empty() {
                    if let Some(&reachable) = self.flow_node_reachable.get(&flow) {
                        return reachable;
                    }
                    let reachable =
                        self.is_reachable_flow_node_worker(f, flow, true /*noCacheCheck*/);
                    self.flow_node_reachable.insert(flow, reachable);
                    return reachable;
                }
                no_cache_check = false;
            }
            if flags.intersects(
                FlowFlags::ASSIGNMENT | FlowFlags::CONDITION | FlowFlags::ARRAY_MUTATION,
            ) {
                flow = flow_data.antecedent;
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
                            return false;
                        }
                    }
                    let return_type = self.get_return_type_of_signature(signature);
                    if self.ty(return_type).flags.intersects(TypeFlags::NEVER) {
                        return false;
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
                // A branching point is reachable if any branch is reachable.
                let antecedents = get_branch_label_antecedents(flow, flow_data, &f.reduce_labels);
                for &antecedent in antecedents.iter() {
                    if self
                        .is_reachable_flow_node_worker(f, antecedent, false /*noCacheCheck*/)
                    {
                        return true;
                    }
                }
                return false;
            } else if flags.intersects(FlowFlags::LOOP_LABEL) {
                if flow_data.antecedents.is_empty() {
                    return false;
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
                    return false;
                }
                flow = flow_data.antecedent;
            } else if flags.intersects(FlowFlags::REDUCE_LABEL) {
                // Cache is unreliable once we start adjusting labels
                self.last_flow_node = FlowNodeId::NIL;
                f.reduce_labels.push(ReduceLabel::of(flow_data));
                let result = self.is_reachable_flow_node_worker(
                    f,
                    flow_data.antecedent,
                    false, /*noCacheCheck*/
                );
                f.reduce_labels.pop();
                return result;
            } else {
                return !flags.intersects(FlowFlags::UNREACHABLE);
            }
        }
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
    pub fn is_post_super_flow_node_worker(
        &mut self,
        f: &mut FlowState<'a>,
        flow: FlowNodeId,
        no_cache_check: bool,
    ) -> bool {
        let mut flow = flow;
        let mut no_cache_check = no_cache_check;
        loop {
            // The guard holds a flow node of this checker.
            // flowcost1: the walk's cached flow nodes (`Checker::flow_data`).
            let mut flow_data_guard = None;
            let flow_data = self.flow_data(f, flow, &mut flow_data_guard);
            let flags = flow_data.flags;
            if flags.intersects(FlowFlags::SHARED) {
                if !no_cache_check {
                    if let Some(&post_super) = self.flow_node_post_super.get(&flow) {
                        return post_super;
                    }
                    // PORT: Go computes and caches the result here, then falls
                    // through and walks the node again; kept as is.
                    let post_super =
                        self.is_post_super_flow_node_worker(f, flow, true /*noCacheCheck*/);
                    self.flow_node_post_super.insert(flow, post_super);
                }
                no_cache_check = false;
            }
            // SUBMILLI INTERVENTION (O-205): a way of a left operand that no
            // run takes (`has_left_way`, `submilli` mode only; O-206's too)
            // is as an unreachable node is; Go:
            // checker/flow.go:isPostSuperFlowNodeWorker
            if flags.intersects(FlowFlags::SUBMILLI_LEFT_WAY) && !self.has_left_way(flow_data) {
                return true;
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
                    return true;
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
                let antecedents = get_branch_label_antecedents(flow, flow_data, &f.reduce_labels);
                for &antecedent in antecedents.iter() {
                    if !self
                        .is_post_super_flow_node_worker(f, antecedent, false /*noCacheCheck*/)
                    {
                        return false;
                    }
                }
                return true;
            } else if flags.intersects(FlowFlags::LOOP_LABEL) {
                // A loop is post-super if the control flow path that leads to the top is post-super.
                flow = flow_data.antecedents[0];
            } else if flags.intersects(FlowFlags::REDUCE_LABEL) {
                f.reduce_labels.push(ReduceLabel::of(flow_data));
                let result = self.is_post_super_flow_node_worker(
                    f,
                    flow_data.antecedent,
                    false, /*noCacheCheck*/
                );
                f.reduce_labels.pop();
                return result;
            } else {
                // Unreachable nodes are considered post-super to silence errors
                return flags.intersects(FlowFlags::UNREACHABLE);
            }
        }
    }
}
