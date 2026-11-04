//! Exhaustive switches and the types of switch clauses.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/flow.go:1933 isExhaustiveSwitchStatement
    pub fn is_exhaustive_switch_statement(&mut self, node: Node) -> bool {
        let state = self.switch_statement_links.get(node).exhaustive_state;
        if state == ExhaustiveState::UNKNOWN {
            // Indicate resolution is in process
            self.switch_statement_links.get(node).exhaustive_state = ExhaustiveState::COMPUTING;
            let is_exhaustive = self.compute_exhaustive_switch_statement(node);
            let links = self.switch_statement_links.get(node);
            if links.exhaustive_state == ExhaustiveState::COMPUTING {
                links.exhaustive_state = if is_exhaustive {
                    ExhaustiveState::TRUE
                } else {
                    ExhaustiveState::FALSE
                };
            }
        } else if state == ExhaustiveState::COMPUTING {
            // Resolve circularity to false
            self.switch_statement_links.get(node).exhaustive_state = ExhaustiveState::FALSE;
        }
        self.switch_statement_links.get(node).exhaustive_state == ExhaustiveState::TRUE
    }

    // Go: checker/flow.go:1949 computeExhaustiveSwitchStatement
    pub fn compute_exhaustive_switch_statement(&mut self, node: Node) -> bool {
        if is_type_of_expression(self.ast, node.expression(self.ast)) {
            let witnesses = self.get_switch_clause_type_of_witnesses(node);
            // PORT: Go checks `witnesses == nil`. A Rust `Vec` cannot tell nil
            // from empty; an empty witness list only occurs for a switch with no
            // clauses, and then Go also returns false below (no not-equal facts
            // are collected, so every type fails the check).
            if witnesses.is_empty() {
                return false;
            }
            let expr_type =
                self.check_expression_cached(node.expression(self.ast).expression(self.ast));
            let operand_constraint = self.get_base_constraint_or_type(expr_type);
            // Get the not-equal flags for all handled cases.
            let not_equal_facts = self.get_not_equal_facts_from_typeof_switch(0, 0, &witnesses);
            if self
                .ty(operand_constraint)
                .flags
                .intersects(TypeFlags::ANY_OR_UNKNOWN)
            {
                // We special case the top types to be exhaustive when all cases are handled.
                return (TypeFacts::ALL_TYPEOF_NE & not_equal_facts) == TypeFacts::ALL_TYPEOF_NE;
            }
            // A missing not-equal flag indicates that the type wasn't handled by some case.
            return !self.some_type(operand_constraint, &mut |c: &mut Checker,
                                                             t: TypeId|
             -> bool {
                c.get_type_facts(t, not_equal_facts) == not_equal_facts
            });
        }
        let expr_type = self.check_expression_cached(node.expression(self.ast));
        let t = self.get_base_constraint_or_type(expr_type);
        if !self.is_literal_type(t) {
            return false;
        }
        let switch_types = self.get_switch_clause_types(node);
        if switch_types.is_empty()
            || switch_types
                .iter()
                .any(|&t| self.is_neither_unit_type_nor_never(t))
        {
            return false;
        }
        let mapped = self.map_type(t, &mut |c: &mut Checker, t: TypeId| {
            c.get_regular_type_of_literal_type(t)
        });
        self.each_type_contained_in(mapped, &switch_types)
    }

    // Go: checker/flow.go:1978 eachTypeContainedIn
    pub fn each_type_contained_in(&self, source: TypeId, types: &[TypeId]) -> bool {
        if self.ty(source).flags.intersects(TypeFlags::UNION) {
            return !self.ty(source).types().iter().any(|t| !types.contains(t));
        }
        types.contains(&source)
    }

    // Get the type names from all cases in a switch on `typeof`. The default clause and/or duplicate type names are
    // represented as empty strings. Return nil if one or more case clause expressions are not string literals.
    // Go: checker/flow.go:1989 getSwitchClauseTypeOfWitnesses
    // PORT: Go nil is an empty `Vec` (see computeExhaustiveSwitchStatement).
    pub fn get_switch_clause_type_of_witnesses(&mut self, node: Node) -> Vec<String> {
        if !self.switch_statement_links.get(node).witnesses_computed {
            let clauses = node
                .case_block(self.ast)
                .clauses(self.ast)
                .nodes(self.ast)
                .to_vec();
            let mut witnesses: Vec<String> = vec![String::new(); clauses.len()];
            for (i, clause) in clauses.iter().enumerate() {
                if clause.kind(self.ast) == SyntaxKind::CaseClause {
                    if !is_string_literal_like(self.ast, clause.expression(self.ast)) {
                        witnesses = Vec::new();
                        break;
                    }
                    let text = clause.expression(self.ast).text(self.ast);
                    if !witnesses.iter().any(|w| w == text) {
                        witnesses[i] = text.to_string();
                    }
                }
            }
            let links = self.switch_statement_links.get(node);
            links.witnesses = witnesses;
            links.witnesses_computed = true;
        }
        self.switch_statement_links.get(node).witnesses.clone()
    }

    // Return the combined not-equal type facts for all cases except those between the start and end indices.
    // Go: checker/flow.go:2012 getNotEqualFactsFromTypeofSwitch
    pub fn get_not_equal_facts_from_typeof_switch(
        &mut self,
        start: i32,
        end: i32,
        witnesses: &[String],
    ) -> TypeFacts {
        let mut facts: TypeFacts = TypeFacts::NONE;
        for (i, witness) in witnesses.iter().enumerate() {
            let i = i as i32;
            if (i < start || i >= end) && !witness.is_empty() {
                // PORT: Go package var `typeofNEFacts` (flow.go:623) is
                // `TYPEOF_NE_FACTS`, a map keyed by the typeof name.
                let f = match TYPEOF_NE_FACTS.get(witness.as_str()) {
                    Some(f) => *f,
                    None => TypeFacts::TYPEOF_NE_HOST_OBJECT,
                };
                facts |= f;
            }
        }
        facts
    }

    // Go: checker/flow.go:2026 getSwitchClauseTypes
    pub fn get_switch_clause_types(&mut self, node: Node) -> Vec<TypeId> {
        if !self.switch_statement_links.get(node).switch_types_computed {
            let clauses = node
                .case_block(self.ast)
                .clauses(self.ast)
                .nodes(self.ast)
                .to_vec();
            let mut types: Vec<TypeId> = vec![TypeId::NIL; clauses.len()];
            for (i, clause) in clauses.iter().enumerate() {
                types[i] = self.get_type_of_switch_clause(*clause);
            }
            let links = self.switch_statement_links.get(node);
            links.switch_types = types;
            links.switch_types_computed = true;
        }
        self.switch_statement_links.get(node).switch_types.clone()
    }

    // Go: checker/flow.go:2040 getTypeOfSwitchClause
    pub fn get_type_of_switch_clause(&mut self, clause: Node) -> TypeId {
        if clause.kind(self.ast) == SyntaxKind::CaseClause {
            let t = self.get_type_of_expression(clause.expression(self.ast));
            return self.get_regular_type_of_literal_type(t);
        }
        self.never_type
    }
}
