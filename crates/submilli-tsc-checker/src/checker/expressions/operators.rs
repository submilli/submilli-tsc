//! Prefix and postfix operators, `typeof`, `delete`, `void`, `await`, the
//! conditional operator and truthiness.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:10845 checkTypeOfExpression
    pub fn check_type_of_expression(&mut self, node: Node) -> TypeId {
        self.check_expression(node.expression(self.ast));
        self.typeof_type
    }

    // Go: checker/checker.go:10850 checkNonNullAssertion
    pub fn check_non_null_assertion(&mut self, node: Node) -> TypeId {
        if node.flags(self.ast).intersects(NodeFlags::OPTIONAL_CHAIN) {
            // checkNonNullChain checks the same operand expression (node.Expression()),
            // so the child is still visited on this branch.
            return self.check_non_null_chain(node);
        }
        let t = self.check_expression(node.expression(self.ast));
        self.get_non_nullable_type(t)
    }

    // Go: checker/checker.go:10859 checkNonNullChain
    pub fn check_non_null_chain(&mut self, node: Node) -> TypeId {
        let left_type = self.check_expression(node.expression(self.ast));
        let non_optional_type =
            self.get_optional_expression_type(left_type, node.expression(self.ast));
        let non_nullable = self.get_non_nullable_type(non_optional_type);
        self.propagate_optional_type_marker(non_nullable, node, non_optional_type != left_type)
    }

    // Go: checker/checker.go:11037 checkDeleteExpression
    pub fn check_delete_expression(&mut self, node: Node) -> TypeId {
        self.check_expression(node.expression(self.ast));
        let expr = skip_parentheses(self.ast, node.expression(self.ast));
        if !is_access_expression(self.ast, expr) {
            self.error(
                expr,
                diag::The_operand_of_a_delete_operator_must_be_a_property_reference,
                args![],
            );
            return self.boolean_type;
        }
        if is_property_access_expression(self.ast, expr)
            && is_private_identifier(self.ast, expr.name(self.ast))
        {
            self.error(
                expr,
                diag::The_operand_of_a_delete_operator_cannot_be_a_private_identifier,
                args![],
            );
        }
        let resolved = self.get_resolved_symbol_or_nil(expr);
        let symbol = self.get_export_symbol_of_value_symbol_if_exported(resolved);
        if symbol.is_some() {
            if self.is_readonly_symbol(symbol) {
                self.error(
                    expr,
                    diag::The_operand_of_a_delete_operator_cannot_be_a_read_only_property,
                    args![],
                );
            } else {
                self.check_delete_expression_must_be_optional(expr, symbol);
            }
        }
        self.boolean_type
    }

    // Go: checker/checker.go:11058 checkDeleteExpressionMustBeOptional
    pub fn check_delete_expression_must_be_optional(&mut self, expr: Node, symbol: SymbolId) {
        let t = self.get_type_of_symbol(symbol);
        if self.strict_null_checks
            && !self
                .ty(t)
                .flags
                .intersects(TypeFlags::ANY_OR_UNKNOWN | TypeFlags::NEVER)
        {
            let is_optional;
            if self.exact_optional_property_types {
                is_optional = self.sym(symbol).flags.intersects(SymbolFlags::OPTIONAL);
            } else {
                is_optional = self.has_type_facts(t, TypeFacts::IS_UNDEFINED);
            }
            if !is_optional {
                self.error(
                    expr,
                    diag::The_operand_of_a_delete_operator_must_be_optional,
                    args![],
                );
            }
        }
    }

    // Go: checker/checker.go:11073 checkVoidExpression
    pub fn check_void_expression(&mut self, node: Node) -> TypeId {
        self.check_node_deferred(node);
        self.undefined_widening_type
    }

    // Go: checker/checker.go:11078 checkAwaitExpression
    pub fn check_await_expression(&mut self, node: Node) -> TypeId {
        self.check_grammar_await_or_await_using(node);
        let operand_type = self.check_expression(node.expression(self.ast));
        let awaited_type = self.check_awaited_type(
            operand_type,
            true, /*withAlias*/
            node,
            diag::Type_of_await_operand_must_either_be_a_valid_promise_or_must_not_contain_a_callable_then_member,
        );
        if awaited_type == operand_type
            && !self.is_error_type(awaited_type)
            && !self
                .ty(operand_type)
                .flags
                .intersects(TypeFlags::ANY_OR_UNKNOWN)
        {
            self.add_error_or_suggestion(
                false,
                create_diagnostic_for_node(
                    self.ast,
                    node,
                    diag::X_await_has_no_effect_on_the_type_of_this_expression,
                    args![],
                ),
            );
        }
        awaited_type
    }

    // Go: checker/checker.go:11088 checkPrefixUnaryExpression
    pub fn check_prefix_unary_expression(&mut self, node: Node) -> TypeId {
        let operand = node.operand(self.ast);
        let operator = node.operator(self.ast);
        let operand_type = self.check_expression(operand);
        if operand_type == self.silent_never_type {
            return self.silent_never_type;
        }
        match operand.kind(self.ast) {
            SyntaxKind::NumericLiteral => match operator {
                SyntaxKind::MinusToken => {
                    let literal = self.get_number_literal_type(-crate::jsnum::Number::from_string(
                        operand.text(self.ast),
                    ));
                    return self.get_fresh_type_of_literal_type(literal);
                }
                SyntaxKind::PlusToken => {
                    let literal = self.get_number_literal_type(crate::jsnum::Number::from_string(
                        operand.text(self.ast),
                    ));
                    return self.get_fresh_type_of_literal_type(literal);
                }
                _ => {}
            },
            SyntaxKind::BigIntLiteral => {
                if operator == SyntaxKind::MinusToken {
                    let value =
                        self.big_int_of_literal(operand.text(self.ast), true /*negative*/);
                    let literal = self.get_big_int_literal_type(value);
                    return self.get_fresh_type_of_literal_type(literal);
                }
            }
            _ => {}
        }
        match operator {
            SyntaxKind::PlusToken | SyntaxKind::MinusToken | SyntaxKind::TildeToken => {
                self.check_non_null_type(operand_type, operand);
                if self.maybe_type_of_kind_considering_base_constraint(
                    operand_type,
                    TypeFlags::ES_SYMBOL_LIKE,
                ) {
                    self.error(
                        operand,
                        diag::The_0_operator_cannot_be_applied_to_type_symbol,
                        args![token_to_string(operator)],
                    );
                }
                if operator == SyntaxKind::PlusToken {
                    if self.maybe_type_of_kind_considering_base_constraint(
                        operand_type,
                        TypeFlags::BIG_INT_LIKE,
                    ) {
                        let base = self.get_base_type_of_literal_type(operand_type);
                        let base_string = self.type_to_string_exported(base);
                        self.error(
                            operand,
                            diag::Operator_0_cannot_be_applied_to_type_1,
                            args![token_to_string(operator), base_string],
                        );
                    }
                    return self.number_type;
                }
                return self.get_unary_result_type(operand_type);
            }
            SyntaxKind::ExclamationToken => {
                self.check_truthiness_of_type(operand_type, operand);
                let facts = self.get_type_facts(operand_type, TypeFacts::TRUTHY | TypeFacts::FALSY);
                if facts == TypeFacts::TRUTHY {
                    return self.false_type;
                } else if facts == TypeFacts::FALSY {
                    return self.true_type;
                } else {
                    return self.boolean_type;
                }
            }
            SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken => {
                let non_null = self.check_non_null_type(operand_type, operand);
                let ok = self.check_arithmetic_operand_type(
                    operand,
                    non_null,
                    diag::An_arithmetic_operand_must_be_of_type_any_number_bigint_or_an_enum_type,
                    false,
                );
                if ok {
                    // run check only if former checks succeeded to avoid reporting cascading errors
                    self.check_reference_expression(
                        operand,
                        diag::The_operand_of_an_increment_or_decrement_operator_must_be_a_variable_or_a_property_access,
                        diag::The_operand_of_an_increment_or_decrement_operator_may_not_be_an_optional_property_access,
                    );
                }
                return self.get_unary_result_type(operand_type);
            }
            _ => {}
        }
        self.error_type
    }

    // Go: checker/checker.go:11142 checkPostfixUnaryExpression
    pub fn check_postfix_unary_expression(&mut self, node: Node) -> TypeId {
        let operand = node.operand(self.ast);
        let operand_type = self.check_expression(operand);
        if operand_type == self.silent_never_type {
            return self.silent_never_type;
        }
        let non_null = self.check_non_null_type(operand_type, operand);
        let ok = self.check_arithmetic_operand_type(
            operand,
            non_null,
            diag::An_arithmetic_operand_must_be_of_type_any_number_bigint_or_an_enum_type,
            false,
        );
        if ok {
            // run check only if former checks succeeded to avoid reporting cascading errors
            self.check_reference_expression(
                operand,
                diag::The_operand_of_an_increment_or_decrement_operator_must_be_a_variable_or_a_property_access,
                diag::The_operand_of_an_increment_or_decrement_operator_may_not_be_an_optional_property_access,
            );
        }
        self.get_unary_result_type(operand_type)
    }

    // Go: checker/checker.go:11156 getUnaryResultType
    pub fn get_unary_result_type(&mut self, operand_type: TypeId) -> TypeId {
        if self.maybe_type_of_kind(operand_type, TypeFlags::BIG_INT_LIKE) {
            if self.is_type_assignable_to_kind(operand_type, TypeFlags::ANY_OR_UNKNOWN)
                || self.maybe_type_of_kind(operand_type, TypeFlags::NUMBER_LIKE)
            {
                return self.number_or_big_int_type;
            }
            return self.bigint_type;
        }
        // If it's not a bigint type, implicit coercion will result in a number
        self.number_type
    }

    // Go: checker/checker.go:11167 checkConditionalExpression
    pub fn check_conditional_expression(&mut self, node: Node, check_mode: CheckMode) -> TypeId {
        let condition = node.condition(self.ast);
        let when_true = node.when_true(self.ast);
        let when_false = node.when_false(self.ast);
        let t = self.check_truthiness_expression(condition, check_mode);
        self.check_testing_known_truthy_callable_or_awaitable_or_enum_member_type(
            condition, t, when_true,
        );
        let type1 = self.check_expression_ex(when_true, check_mode);
        let type2 = self.check_expression_ex(when_false, check_mode);
        if check_mode == CheckMode::NORMAL
            && let Some(branches) = &mut self.returned_branches
        {
            branches.insert(when_true, type1);
            branches.insert(when_false, type2);
        }
        self.get_union_type_ex(&[type1, type2], UnionReduction::SUBTYPE, None, TypeId::NIL)
    }

    // Go: checker/checker.go:11176 checkTruthinessExpression
    pub fn check_truthiness_expression(&mut self, node: Node, check_mode: CheckMode) -> TypeId {
        let t = self.check_expression_ex(node, check_mode);
        self.check_truthiness_of_type(t, node)
    }
}
