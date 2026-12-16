//! Type assertions, `satisfies`, and instantiation expressions.

use crate::prelude::*;

// PORT: Go `getInstantiationExpressionType` keeps its state in closure
// variables shared by nested recursive closures. This struct holds that
// shared state; the closures are the `instantiation_expression_*` methods.
struct InstantiationExpressionTypeState {
    node: Node,
    type_arguments: Vec<Node>,
    has_some_applicable_signature: bool,
    non_applicable_type: TypeId,
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:10865 checkExpressionWithTypeArguments
    pub fn check_expression_with_type_arguments(&mut self, node: Node) -> TypeId {
        self.check_grammar_expression_with_type_arguments(node);
        self.check_source_elements(node.type_arguments(self.ast));
        if is_expression_with_type_arguments(self.ast, node) {
            let parent = walk_up_parenthesized_expressions(self.ast, node.parent(self.ast));
            if is_binary_expression(self.ast, parent)
                && parent.operator_token(self.ast).kind(self.ast) == SyntaxKind::InstanceOfKeyword
                && is_node_descendant_of(self.ast, node, parent.right(self.ast))
            {
                self.error(
                    node,
                    diag::The_right_hand_side_of_an_instanceof_expression_must_not_be_an_instantiation_expression,
                    args![],
                );
            }
        }
        let expr_type;
        if is_expression_with_type_arguments(self.ast, node) {
            expr_type = self.check_expression(node.expression(self.ast));
        } else {
            let expr_name = node.expr_name(self.ast);
            if is_this_identifier(self.ast, expr_name) {
                expr_type = self.check_this_expression(node.expr_name(self.ast));
            } else {
                expr_type = self.check_expression(node.expr_name(self.ast));
            }
        }
        self.get_instantiation_expression_type(expr_type, node)
    }

    // Go: checker/checker.go:10888 getInstantiationExpressionType
    pub fn get_instantiation_expression_type(&mut self, expr_type: TypeId, node: Node) -> TypeId {
        let type_arguments = node.type_argument_list(self.ast);
        if expr_type == self.silent_never_type
            || self.is_error_type(expr_type)
            || type_arguments.is_nil()
        {
            return expr_type;
        }
        let key = InstantiationExpressionKey {
            node_id: node,
            type_id: expr_type,
        };
        if let Some(cached) = self.instantiation_expression_types.get(&key).copied() {
            if cached.is_some() {
                return cached;
            }
        }
        let mut state = InstantiationExpressionTypeState {
            node,
            type_arguments: type_arguments.nodes(self.ast).to_vec(),
            has_some_applicable_signature: false,
            non_applicable_type: TypeId::NIL,
        };
        let result = self.instantiation_expression_get_instantiated_type(&mut state, expr_type);
        self.instantiation_expression_types.insert(key, result);
        let error_type = if state.has_some_applicable_signature {
            state.non_applicable_type
        } else {
            expr_type
        };
        if error_type.is_some() {
            let source_file = get_source_file_of_node(self.ast, node);
            let loc = TextRange::new(
                skip_trivia(
                    &source_file_text(self.ast, source_file),
                    type_arguments.pos(self.ast),
                ),
                type_arguments.end(self.ast),
            );
            let type_string = self.type_to_string_exported(error_type);
            self.add_diagnostic(new_diagnostic(
                source_file,
                loc,
                diag::Type_0_has_no_signatures_for_which_the_type_argument_list_is_applicable,
                args![type_string],
            ));
        }
        result
    }

    // PORT: Go closure `getInstantiatedSignatures` inside getInstantiationExpressionType.
    // Go `core.Filter` + `core.SameMap` return the input slice when nothing
    // changed; callers compare with `core.Same`, which here is content
    // equality (a changed result always differs in length or content).
    // Go: checker/checker.go:10899 getInstantiationExpressionType.getInstantiatedSignatures
    fn instantiation_expression_get_instantiated_signatures(
        &mut self,
        state: &mut InstantiationExpressionTypeState,
        signatures: &[SignatureId],
    ) -> Vec<SignatureId> {
        let type_arguments = state.type_arguments.clone();
        let mut applicable_signatures: Vec<SignatureId> = Vec::new();
        for sig in signatures.iter().copied() {
            if !self.sig(sig).type_parameters.is_empty()
                && self.has_correct_type_argument_arity(sig, &type_arguments)
            {
                applicable_signatures.push(sig);
            }
        }
        let mut result = Vec::with_capacity(applicable_signatures.len());
        for sig in applicable_signatures {
            let type_argument_types =
                self.check_type_arguments(sig, &type_arguments, true /*reportErrors*/, None);
            if let Some(type_argument_types) = type_argument_types {
                result.push(self.get_signature_instantiation(sig, &type_argument_types, &[], 0));
            } else {
                result.push(sig);
            }
        }
        result
    }

    // PORT: Go closure `getInstantiatedType` inside getInstantiationExpressionType.
    // Go: checker/checker.go:10912 getInstantiationExpressionType.getInstantiatedType
    fn instantiation_expression_get_instantiated_type(
        &mut self,
        state: &mut InstantiationExpressionTypeState,
        t: TypeId,
    ) -> TypeId {
        let mut has_signatures = false;
        let mut has_applicable_signature = false;
        let result = self.instantiation_expression_get_instantiated_type_part(
            state,
            &mut has_signatures,
            &mut has_applicable_signature,
            t,
        );
        state.has_some_applicable_signature =
            state.has_some_applicable_signature || has_applicable_signature;
        if has_signatures && !has_applicable_signature {
            if state.non_applicable_type.is_nil() {
                state.non_applicable_type = t;
            }
        }
        result
    }

    // PORT: Go closure `getInstantiatedTypePart` inside getInstantiatedType.
    // `has_signatures` and `has_applicable_signature` are the enclosing
    // getInstantiatedType call's locals.
    // Go: checker/checker.go:10916 getInstantiationExpressionType.getInstantiatedTypePart
    fn instantiation_expression_get_instantiated_type_part(
        &mut self,
        state: &mut InstantiationExpressionTypeState,
        has_signatures: &mut bool,
        has_applicable_signature: &mut bool,
        t: TypeId,
    ) -> TypeId {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::OBJECT) {
            self.resolve_structured_type_members(t);
            let resolved_call_signatures =
                self.ty(t).as_structured_type().call_signatures().to_vec();
            let call_signatures = self.instantiation_expression_get_instantiated_signatures(
                state,
                &resolved_call_signatures,
            );
            let resolved_construct_signatures = self
                .ty(t)
                .as_structured_type()
                .construct_signatures()
                .to_vec();
            let construct_signatures = self.instantiation_expression_get_instantiated_signatures(
                state,
                &resolved_construct_signatures,
            );
            *has_signatures = *has_signatures
                || !resolved_call_signatures.is_empty()
                || !resolved_construct_signatures.is_empty();
            *has_applicable_signature = *has_applicable_signature
                || !call_signatures.is_empty()
                || !construct_signatures.is_empty();
            if call_signatures != resolved_call_signatures
                || construct_signatures != resolved_construct_signatures
            {
                let symbol =
                    self.new_symbol(SymbolFlags::NONE, Name::INTERNAL_INSTANTIATION_EXPRESSION);
                let t_symbol = self.ty(t).symbol;
                debug_assert!(
                    t_symbol.is_some(),
                    "Instantiation expression source type must have a symbol"
                );
                let declarations = self.sym(t_symbol).declarations.clone();
                self.sym_mut(symbol).declarations = declarations;
                let result = self.new_object_type(
                    ObjectFlags::ANONYMOUS | ObjectFlags::INSTANTIATION_EXPRESSION_TYPE,
                    symbol,
                );
                let (members, index_infos) = {
                    let resolved = self.ty(t).as_structured_type();
                    (resolved.members, resolved.index_infos_list())
                };
                self.set_structured_type_members(
                    result,
                    members,
                    &call_signatures,
                    &construct_signatures,
                    &index_infos,
                );
                self.ty_mut(result)
                    .as_instantiation_expression_type_mut()
                    .node = state.node;
                return result;
            }
        } else if flags.intersects(TypeFlags::INSTANTIABLE_NON_PRIMITIVE) {
            let constraint = self.get_base_constraint_of_type(t);
            if constraint.is_some() {
                let instantiated = self.instantiation_expression_get_instantiated_type_part(
                    state,
                    has_signatures,
                    has_applicable_signature,
                    constraint,
                );
                if instantiated != constraint {
                    return instantiated;
                }
            }
        } else if flags.intersects(TypeFlags::UNION) {
            return self.map_type(t, &mut |c: &mut Checker, t: TypeId| {
                c.instantiation_expression_get_instantiated_type(state, t)
            });
        } else if flags.intersects(TypeFlags::INTERSECTION) {
            // PORT: Go `core.SameMap`; getIntersectionType sees the same elements either way.
            let types = self
                .ty(t)
                .as_intersection_type()
                .union_or_intersection
                .types
                .clone();
            let mut mapped = Vec::with_capacity(types.len());
            for member in types {
                mapped.push(self.instantiation_expression_get_instantiated_type_part(
                    state,
                    has_signatures,
                    has_applicable_signature,
                    member,
                ));
            }
            return self.get_intersection_type(&mapped);
        }
        t
    }

    // Go: checker/checker.go:10972 checkSatisfiesExpression
    pub fn check_satisfies_expression(&mut self, node: Node) -> TypeId {
        let type_node = node.type_(self.ast);
        self.check_source_element(type_node);
        let expr_type = self.check_expression(node.expression(self.ast));
        let target_type = self.get_type_from_type_node(type_node);
        if self.is_error_type(target_type) {
            return target_type;
        }
        self.check_type_assignable_to_and_optionally_elaborate(
            expr_type,
            target_type,
            node,
            node.expression(self.ast),
            Some(diag::Type_0_does_not_satisfy_the_expected_type_1),
            None,
        );
        expr_type
    }

    // Go: checker/checker.go:12523 checkAssertion
    pub fn check_assertion(&mut self, node: Node, check_mode: CheckMode) -> TypeId {
        if node.kind(self.ast) == SyntaxKind::TypeAssertionExpression {
            let file = get_source_file_of_node(self.ast, node);
            if file.is_some()
                && crate::frontend::tspath::file_extension_is_one_of(
                    source_file_file_name(self.ast, file),
                    &[
                        crate::frontend::tspath::EXTENSION_MTS,
                        crate::frontend::tspath::EXTENSION_CTS,
                    ],
                )
            {
                self.grammar_error_on_node(
                    node,
                    diag::This_syntax_is_reserved_in_files_with_the_mts_or_cts_extension_Use_an_as_expression_instead,
                    args![],
                );
            }
            if self.should_check_erasable_syntax() {
                let sf = get_source_file_of_node(self.ast, node);
                self.add_diagnostic(new_diagnostic(
                    sf,
                    TextRange::new(
                        skip_trivia(&source_file_text(self.ast, sf), node.pos(self.ast)),
                        node.expression(self.ast).pos(self.ast),
                    ),
                    diag::This_syntax_is_not_allowed_when_erasableSyntaxOnly_is_enabled,
                    args![],
                ));
            }
        }
        let type_node = node.type_(self.ast);
        let expr_type = self.check_expression_ex(node.expression(self.ast), check_mode);
        // Always check the type node so its identifiers are resolved. resolveName knows not
        // to resolve (or report an error for) the `const` in a `const` assertion, so this is
        // safe even for `x as const` and keeps diagnostics stable regardless of traversal order.
        self.check_source_element(type_node);
        if is_const_type_reference(self.ast, type_node) {
            if !self.is_valid_const_assertion_argument(node.expression(self.ast)) {
                self.error(
                    node.expression(self.ast),
                    diag::A_const_assertion_can_only_be_applied_to_references_to_enum_members_or_string_number_boolean_array_or_object_literals,
                    args![],
                );
            }
            return self.get_regular_type_of_literal_type(expr_type);
        }
        self.assertion_links.get(node).expr_type = expr_type;
        self.check_node_deferred(node);
        self.get_type_from_type_node(type_node)
    }

    // Go: checker/checker.go:12551 checkAssertionDeferred
    pub fn check_assertion_deferred(&mut self, node: Node) {
        let type_node = node.type_(self.ast);
        let links_expr_type = self.assertion_links.get(node).expr_type;
        let base = self.get_base_type_of_literal_type(links_expr_type);
        let expr_type = self.get_regular_type_of_object_literal(base);
        let target_type = self.get_type_from_type_node(type_node);
        if !self.is_error_type(target_type) {
            let widened_type = self.get_widened_type(expr_type);
            if !self.is_type_comparable_to(target_type, widened_type) {
                // SUBMILLI INTERVENTION (D-906): the strict check of this
                // comparison, where the pin's holds, is a cast's
                // (`profile::relations`); Go: checker/checker.go:checkAssertionDeferred.
                let saved = self.enter_cast_comparison(node);
                self.check_type_comparable_to(
                    expr_type,
                    target_type,
                    node,
                    Some(diag::Conversion_of_type_0_to_type_1_may_be_a_mistake_because_neither_type_sufficiently_overlaps_with_the_other_If_this_was_intentional_convert_the_expression_to_unknown_first),
                );
                self.leave_cast_comparison(saved);
            } else {
                // SUBMILLI INTERVENTION (D-906): a cast the pin accepts is
                // checked again by the strict check, which may add its error
                // (`profile::relations`); Go: checker/checker.go:checkAssertionDeferred.
                self.strict_check_assertion(node, expr_type, widened_type, target_type);
            }
        }
    }
}
