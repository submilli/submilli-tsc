//! Binary expressions with their explicit work stack, assignment and destructuring,
//! operator errors, `in`, `instanceof`, nullish coalescing and side effect checks.
//!
//! PORT: Go `func(left *Type, right *Type) bool` parameters become
//! `&mut dyn FnMut(&mut Checker, TypeId, TypeId) -> bool` (wrapped in
//! `Option` where Go passes nil).

use crate::diagnostics::Message;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:12567 checkBinaryExpression
    pub fn check_binary_expression(&mut self, node: Node, check_mode: CheckMode) -> TypeId {
        self.check_binary_like_expression(
            node.left(self.ast),
            node.operator_token(self.ast),
            node.right(self.ast),
            check_mode,
            node,
        )
    }

    // Go: checker/checker.go:12572 checkBinaryLikeExpression
    // PORT: issue #99. Go checks each operand with checkExpressionEx, which
    // recurses for an operand that is a BinaryExpression (4 frames for each
    // level of a chain). A long chain overflows a small host stack (wasm).
    // When an operand is a BinaryExpression, the binary frames
    // (`CheckBinaryFrame`) check the chain instead: the same calls in Go's
    // order, with a heap frame for each BinaryExpression operand.
    pub fn check_binary_like_expression(
        &mut self,
        left: Node,
        operator_token: Node,
        right: Node,
        check_mode: CheckMode,
        error_node: Node,
    ) -> TypeId {
        let ast = self.ast;
        if is_destructuring_binary(ast, operator_token, left) {
            return self.check_binary_destructuring(left, right, check_mode);
        }
        if left.kind(ast) == SyntaxKind::BinaryExpression
            || right.kind(ast) == SyntaxKind::BinaryExpression
        {
            let mut frames = CheckFrames::new(self);
            frames.c.binary_frames.push(CheckBinaryFrame {
                left,
                operator_token,
                right,
                check_mode,
                error_node,
                stage: CheckStage::Left,
                left_type: TypeId::NIL,
                right_type: TypeId::NIL,
                entered: None,
            });
            return frames.run(ast);
        }
        let left_type = self.check_expression_ex(left, check_mode);
        let right_type = self.check_expression_ex(right, check_mode);
        self.check_binary_like_expression_worker(
            left,
            operator_token,
            right,
            left_type,
            right_type,
            check_mode,
            error_node,
        )
    }

    /// The destructuring arm of `check_binary_like_expression` (Go
    /// checker.go:12574-12576), for `is_destructuring_binary` operands.
    fn check_binary_destructuring(
        &mut self,
        left: Node,
        right: Node,
        check_mode: CheckMode,
    ) -> TypeId {
        let right_checked = self.check_expression_ex(right, check_mode);
        self.check_destructuring_assignment(
            left,
            right_checked,
            check_mode,
            right.kind(self.ast) == SyntaxKind::ThisKeyword,
        )
    }

    /// `check_binary_like_expression` after both operands are checked (Go
    /// checker.go:12579-12785): the truthiness checks of a logical operator,
    /// then the operator's checks and type.
    #[allow(clippy::too_many_arguments)]
    pub fn check_binary_like_expression_worker(
        &mut self,
        left: Node,
        operator_token: Node,
        right: Node,
        mut left_type: TypeId,
        mut right_type: TypeId,
        check_mode: CheckMode,
        error_node: Node,
    ) -> TypeId {
        // PORT: the program is out of work (`checker::work`, D-2112).
        if self.out_of_work() {
            return self.error_type;
        }
        let operator = operator_token.kind(self.ast);
        if is_logical_or_coalescing_binary_operator(operator) {
            let mut parent = left.parent(self.ast).parent(self.ast);
            while is_parenthesized_expression(self.ast, parent)
                || is_logical_or_coalescing_binary_expression(self.ast, parent)
            {
                // PORT: a chain of logical operators is passed at once (D-2113).
                if !is_parenthesized_expression(self.ast, parent) {
                    parent = self.ast.outermost_logical_operator(parent);
                }
                parent = parent.parent(self.ast);
            }
            if operator == SyntaxKind::AmpersandAmpersandToken || is_if_statement(self.ast, parent)
            {
                let mut body = Node::NIL;
                if is_if_statement(self.ast, parent) {
                    body = parent.then_statement(self.ast);
                }
                self.check_testing_known_truthy_callable_or_awaitable_or_enum_member_type(
                    left, left_type, body,
                );
            }
            if is_logical_binary_operator(operator) {
                self.check_truthiness_of_type(left_type, left);
            }
        }
        match operator {
            SyntaxKind::AsteriskToken
            | SyntaxKind::AsteriskAsteriskToken
            | SyntaxKind::AsteriskEqualsToken
            | SyntaxKind::AsteriskAsteriskEqualsToken
            | SyntaxKind::SlashToken
            | SyntaxKind::SlashEqualsToken
            | SyntaxKind::PercentToken
            | SyntaxKind::PercentEqualsToken
            | SyntaxKind::MinusToken
            | SyntaxKind::MinusEqualsToken
            | SyntaxKind::LessThanLessThanToken
            | SyntaxKind::LessThanLessThanEqualsToken
            | SyntaxKind::GreaterThanGreaterThanToken
            | SyntaxKind::GreaterThanGreaterThanEqualsToken
            | SyntaxKind::GreaterThanGreaterThanGreaterThanToken
            | SyntaxKind::GreaterThanGreaterThanGreaterThanEqualsToken
            | SyntaxKind::BarToken
            | SyntaxKind::BarEqualsToken
            | SyntaxKind::CaretToken
            | SyntaxKind::CaretEqualsToken
            | SyntaxKind::AmpersandToken
            | SyntaxKind::AmpersandEqualsToken => {
                if left_type == self.silent_never_type || right_type == self.silent_never_type {
                    return self.silent_never_type;
                }
                left_type = self.check_non_null_type(left_type, left);
                right_type = self.check_non_null_type(right_type, right);
                // if a user tries to apply a bitwise operator to 2 boolean operands
                // try and return them a helpful suggestion
                if self.ty(left_type).flags.intersects(TypeFlags::BOOLEAN_LIKE)
                    && self
                        .ty(right_type)
                        .flags
                        .intersects(TypeFlags::BOOLEAN_LIKE)
                {
                    let suggested_operator = self.get_suggested_boolean_operator(operator);
                    if suggested_operator != SyntaxKind::Unknown {
                        self.error(
                            operator_token,
                            diag::The_0_operator_is_not_allowed_for_boolean_types_Consider_using_1_instead,
                            args![token_to_string(operator_token.kind(self.ast)), token_to_string(suggested_operator)],
                        );
                        return self.number_type;
                    }
                }
                // otherwise just check each operand separately and report errors as normal
                let left_ok = self.check_arithmetic_operand_type(
                    left,
                    left_type,
                    diag::The_left_hand_side_of_an_arithmetic_operation_must_be_of_type_any_number_bigint_or_an_enum_type,
                    true, /*isAwaitValid*/
                );
                let right_ok = self.check_arithmetic_operand_type(
                    right,
                    right_type,
                    diag::The_right_hand_side_of_an_arithmetic_operation_must_be_of_type_any_number_bigint_or_an_enum_type,
                    true, /*isAwaitValid*/
                );
                let result_type;
                // If both are any or unknown, allow operation; assume it will resolve to number
                if self.is_type_assignable_to_kind(left_type, TypeFlags::ANY_OR_UNKNOWN)
                    && self.is_type_assignable_to_kind(right_type, TypeFlags::ANY_OR_UNKNOWN)
                    || !self.maybe_type_of_kind(left_type, TypeFlags::BIG_INT_LIKE)
                        && !self.maybe_type_of_kind(right_type, TypeFlags::BIG_INT_LIKE)
                {
                    result_type = self.number_type;
                } else if self.both_are_big_int_like(left_type, right_type) {
                    match operator {
                        SyntaxKind::GreaterThanGreaterThanGreaterThanToken
                        | SyntaxKind::GreaterThanGreaterThanGreaterThanEqualsToken => {
                            self.report_operator_error(
                                left_type, operator, right_type, error_node, None,
                            );
                        }
                        _ => {}
                    }
                    result_type = self.bigint_type;
                } else {
                    self.report_operator_error(
                        left_type,
                        operator,
                        right_type,
                        error_node,
                        Some(&mut |c: &mut Checker, l: TypeId, r: TypeId| {
                            c.both_are_big_int_like(l, r)
                        }),
                    );
                    result_type = self.error_type;
                }
                if left_ok && right_ok {
                    self.check_assignment_operator(left, operator, right, left_type, result_type);
                    match operator {
                        SyntaxKind::LessThanLessThanToken
                        | SyntaxKind::LessThanLessThanEqualsToken
                        | SyntaxKind::GreaterThanGreaterThanToken
                        | SyntaxKind::GreaterThanGreaterThanEqualsToken
                        | SyntaxKind::GreaterThanGreaterThanGreaterThanToken
                        | SyntaxKind::GreaterThanGreaterThanGreaterThanEqualsToken => {
                            let rhs_eval = (self.evaluate.clone())(self, right, right);
                            if let Some(LiteralValue::Number(num_value)) = rhs_eval.value {
                                if num_value.abs() >= crate::jsnum::Number::new(32.0) {
                                    // Elevate from suggestion to error within an enum member
                                    self.error_or_suggestion(
                                        is_enum_member(self.ast, walk_up_parenthesized_expressions(self.ast, right.parent(self.ast).parent(self.ast))),
                                        error_node,
                                        diag::This_operation_can_be_simplified_This_shift_is_identical_to_0_1_2,
                                        args![
                                            get_text_of_node(self.ast, left),
                                            token_to_string(operator),
                                            num_value.remainder(crate::jsnum::Number::new(32.0))
                                        ],
                                    );
                                }
                            }
                        }
                        _ => {}
                    }
                }
                result_type
            }
            SyntaxKind::PlusToken | SyntaxKind::PlusEqualsToken => {
                if left_type == self.silent_never_type || right_type == self.silent_never_type {
                    return self.silent_never_type;
                }
                if !self.is_type_assignable_to_kind(left_type, TypeFlags::STRING_LIKE)
                    && !self.is_type_assignable_to_kind(right_type, TypeFlags::STRING_LIKE)
                {
                    left_type = self.check_non_null_type(left_type, left);
                    right_type = self.check_non_null_type(right_type, right);
                }
                let mut result_type = TypeId::NIL;
                if self.is_type_assignable_to_kind_ex(
                    left_type,
                    TypeFlags::NUMBER_LIKE,
                    true, /*strict*/
                ) && self.is_type_assignable_to_kind_ex(
                    right_type,
                    TypeFlags::NUMBER_LIKE,
                    true, /*strict*/
                ) {
                    // Operands of an enum type are treated as having the primitive type Number.
                    // If both operands are of the Number primitive type, the result is of the Number primitive type.
                    result_type = self.number_type;
                } else if self.is_type_assignable_to_kind_ex(
                    left_type,
                    TypeFlags::BIG_INT_LIKE,
                    true, /*strict*/
                ) && self.is_type_assignable_to_kind_ex(
                    right_type,
                    TypeFlags::BIG_INT_LIKE,
                    true, /*strict*/
                ) {
                    // If both operands are of the BigInt primitive type, the result is of the BigInt primitive type.
                    result_type = self.bigint_type;
                } else if self.is_type_assignable_to_kind_ex(
                    left_type,
                    TypeFlags::STRING_LIKE,
                    true, /*strict*/
                ) || self.is_type_assignable_to_kind_ex(
                    right_type,
                    TypeFlags::STRING_LIKE,
                    true, /*strict*/
                ) {
                    // If one or both operands are of the String primitive type, the result is of the String primitive type.
                    result_type = self.string_type;
                } else if self.is_type_any(left_type) || self.is_type_any(right_type) {
                    // Otherwise, the result is of type Any.
                    // NOTE: unknown type here denotes error type. Old compiler treated this case as any type so do we.
                    if self.is_error_type(left_type) || self.is_error_type(right_type) {
                        result_type = self.error_type;
                    } else {
                        result_type = self.any_type;
                    }
                }
                // Symbols are not allowed at all in arithmetic expressions
                if result_type.is_some()
                    && !self.check_for_disallowed_es_symbol_operand(
                        left, right, left_type, right_type, operator,
                    )
                {
                    return result_type;
                }
                if result_type.is_nil() {
                    // Types that have a reasonably good chance of being a valid operand type.
                    // If both types have an awaited type of one of these, we'll assume the user
                    // might be missing an await without doing an exhaustive check that inserting
                    // await(s) will actually be a completely valid binary expression.
                    let close_enough_kind = TypeFlags::NUMBER_LIKE
                        | TypeFlags::BIG_INT_LIKE
                        | TypeFlags::STRING_LIKE
                        | TypeFlags::ANY_OR_UNKNOWN;
                    self.report_operator_error(
                        left_type,
                        operator,
                        right_type,
                        error_node,
                        Some(&mut move |c: &mut Checker, l: TypeId, r: TypeId| {
                            c.is_type_assignable_to_kind(l, close_enough_kind)
                                && c.is_type_assignable_to_kind(r, close_enough_kind)
                        }),
                    );
                    return self.any_type;
                }
                if operator == SyntaxKind::PlusEqualsToken {
                    self.check_assignment_operator(left, operator, right, left_type, result_type);
                    // SUBMILLI INTERVENTION (D-1628): a value of `Object.assign`
                    // may hold a text where TypeScript has a number, which the
                    // operator joins (`hook_value_of_update`, rows
                    // `object-assign-instance-source`, O-217, and
                    // `object-assign-record-source`, O-596); Go:
                    // checker/checker.go:checkBinaryLikeExpressionWorker
                    result_type =
                        self.hook_value_of_update(left, operator, (right_type, result_type));
                }
                result_type
            }
            SyntaxKind::LessThanToken
            | SyntaxKind::GreaterThanToken
            | SyntaxKind::LessThanEqualsToken
            | SyntaxKind::GreaterThanEqualsToken => {
                if self.check_for_disallowed_es_symbol_operand(
                    left, right, left_type, right_type, operator,
                ) {
                    let l = self.check_non_null_type(left_type, left);
                    left_type = self.get_base_type_of_literal_type_for_comparison(l);
                    let r = self.check_non_null_type(right_type, right);
                    right_type = self.get_base_type_of_literal_type_for_comparison(r);
                    self.report_operator_error_unless(
                        left_type,
                        operator,
                        right_type,
                        error_node,
                        &mut |c: &mut Checker, left: TypeId, right: TypeId| {
                            if c.is_type_any(left) || c.is_type_any(right) {
                                return true;
                            }
                            let number_or_big_int_type = c.number_or_big_int_type;
                            let left_assignable_to_number =
                                c.is_type_assignable_to(left, number_or_big_int_type);
                            let right_assignable_to_number =
                                c.is_type_assignable_to(right, number_or_big_int_type);
                            left_assignable_to_number && right_assignable_to_number
                                || !left_assignable_to_number
                                    && !right_assignable_to_number
                                    && c.are_types_comparable(left, right)
                        },
                    );
                }
                self.boolean_type
            }
            SyntaxKind::EqualsEqualsToken
            | SyntaxKind::ExclamationEqualsToken
            | SyntaxKind::EqualsEqualsEqualsToken
            | SyntaxKind::ExclamationEqualsEqualsToken => {
                // We suppress errors in CheckMode.TypeOnly (meaning the invocation came from getTypeOfExpression). During
                // control flow analysis it is possible for operands to temporarily have narrower types, and those narrower
                // types may cause the operands to not be comparable. We don't want such errors reported (see #46475).
                if !check_mode.intersects(CheckMode::TYPE_ONLY) {
                    if is_literal_expression_of_object(self.ast, left)
                        || is_literal_expression_of_object(self.ast, right)
                    {
                        let eq_type = operator == SyntaxKind::EqualsEqualsToken
                            || operator == SyntaxKind::EqualsEqualsEqualsToken;
                        self.error(
                            error_node,
                            diag::This_condition_will_always_return_0_since_JavaScript_compares_objects_by_reference_not_value,
                            args![if eq_type { "false" } else { "true" }],
                        );
                    }
                    self.check_na_n_equality(error_node, operator, left, right);
                    self.report_operator_error_unless(
                        left_type,
                        operator,
                        right_type,
                        error_node,
                        &mut |c: &mut Checker, left: TypeId, right: TypeId| {
                            c.is_type_equality_comparable_to(left, right)
                                || c.is_type_equality_comparable_to(right, left)
                        },
                    );
                    // SUBMILLI INTERVENTION (O-29): in `submilli` mode, a
                    // comparison the pin accepts is checked again by the
                    // strict comparability (row `primitive-weak-comparability`,
                    // `strict_check_comparison`, D-935); Go:
                    // checker/checker.go:checkBinaryLikeExpressionWorker.
                    self.strict_check_comparison(crate::checker::profile::Comparison::Equality {
                        left: left_type,
                        right: right_type,
                        node: error_node,
                    });
                }
                self.boolean_type
            }
            SyntaxKind::InstanceOfKeyword => {
                self.check_instance_of_expression(left, right, left_type, right_type, check_mode)
            }
            SyntaxKind::InKeyword => self.check_in_expression(left, right, left_type, right_type),
            SyntaxKind::AmpersandAmpersandToken | SyntaxKind::AmpersandAmpersandEqualsToken => {
                let mut result_type = left_type;
                if self.has_type_facts(left_type, TypeFacts::TRUTHY) {
                    let mut t = left_type;
                    if !self.strict_null_checks {
                        t = self.get_base_type_of_literal_type(right_type);
                    }
                    // SUBMILLI INTERVENTION (O-129): in `submilli` mode a
                    // member of the left operand's type that may be falsy,
                    // though the pin gives it no falsy part, and `number`
                    // (whose `0` leaves `NaN` out) are kept whole, so the
                    // expression has both operands' types
                    // (`hook_and_falsy_operand`, row `and-falsy-operand`,
                    // D-232); Go: checker/checker.go:checkBinaryLikeExpressionWorker
                    let falsy = self.hook_and_falsy_operand(t);
                    result_type = self.get_union_type(&[falsy, right_type]);
                }
                if operator == SyntaxKind::AmpersandAmpersandEqualsToken {
                    self.check_assignment_operator(left, operator, right, left_type, right_type);
                    // SUBMILLI INTERVENTION (D-1628): as of the `+=` above
                    // (`hook_value_of_update`); Go:
                    // checker/checker.go:checkBinaryLikeExpressionWorker
                    result_type =
                        self.hook_value_of_update(left, operator, (right_type, result_type));
                }
                result_type
            }
            SyntaxKind::BarBarToken | SyntaxKind::BarBarEqualsToken => {
                let mut result_type = left_type;
                if self.has_type_facts(left_type, TypeFacts::FALSY) {
                    let removed = self.remove_definitely_falsy_types(left_type);
                    let non_nullable = self.get_non_nullable_type(removed);
                    result_type = self.get_union_type_ex(
                        &[non_nullable, right_type],
                        UnionReduction::SUBTYPE,
                        None,
                        TypeId::NIL,
                    );
                }
                if operator == SyntaxKind::BarBarEqualsToken {
                    self.check_assignment_operator(left, operator, right, left_type, right_type);
                    // SUBMILLI INTERVENTION (D-1628): as of the `+=` above
                    // (`hook_value_of_update`); Go:
                    // checker/checker.go:checkBinaryLikeExpressionWorker
                    result_type =
                        self.hook_value_of_update(left, operator, (right_type, result_type));
                }
                // SUBMILLI INTERVENTION (O-137): an operator whose left
                // operand may be missing by a read that has no type with
                // `undefined`, and whose right one holds a stored missing
                // value, gives it where the program is checked again for that
                // (`hook_undefined_read`, row `missing-read-storage`); Go:
                // checker/checker.go:checkBinaryLikeExpressionWorker
                self.hook_undefined_read(error_node, result_type)
            }
            SyntaxKind::QuestionQuestionToken | SyntaxKind::QuestionQuestionEqualsToken => {
                if operator == SyntaxKind::QuestionQuestionToken {
                    self.check_nullish_coalesce_operands(left, right);
                }
                let mut result_type = left_type;
                if self.has_type_facts(left_type, TypeFacts::EQ_UNDEFINED_OR_NULL) {
                    let non_nullable = self.get_non_nullable_type(left_type);
                    result_type = self.get_union_type_ex(
                        &[non_nullable, right_type],
                        UnionReduction::SUBTYPE,
                        None,
                        TypeId::NIL,
                    );
                }
                if operator == SyntaxKind::QuestionQuestionEqualsToken {
                    self.check_assignment_operator(left, operator, right, left_type, right_type);
                    // SUBMILLI INTERVENTION (D-1628): as of the `+=` above
                    // (`hook_value_of_update`); Go:
                    // checker/checker.go:checkBinaryLikeExpressionWorker
                    result_type =
                        self.hook_value_of_update(left, operator, (right_type, result_type));
                }
                // SUBMILLI INTERVENTION (O-137): as of the `||` above
                // (`hook_undefined_read`, row `missing-read-storage`); Go:
                // checker/checker.go:checkBinaryLikeExpressionWorker
                self.hook_undefined_read(error_node, result_type)
            }
            SyntaxKind::EqualsToken => {
                self.check_assignment_operator(left, operator, right, left_type, right_type);
                right_type
            }
            SyntaxKind::CommaToken => {
                if !self.compiler_options.allow_unreachable_code.is_true()
                    && self.is_side_effect_free(left)
                    && !self.is_indirect_call(left.parent(self.ast))
                {
                    // PORT: Go skips a comma inside a TS2657 parse error ("JSX
                    // expressions must have one parent element"); the JSX
                    // parser that reported it is deleted (R-11).
                    self.error(
                        left,
                        diag::Left_side_of_comma_operator_is_unused_and_has_no_side_effects,
                        args![],
                    );
                }
                right_type
            }
            _ => panic!("Unhandled case in checkBinaryLikeExpression"),
        }
    }

    // Go: checker/checker.go:12788 checkDestructuringAssignment
    pub fn check_destructuring_assignment(
        &mut self,
        node: Node,
        source_type: TypeId,
        check_mode: CheckMode,
        right_is_this: bool,
    ) -> TypeId {
        // PORT: the program is out of work (`checker::work`, D-2112).
        if self.out_of_work() {
            return self.error_type;
        }
        let mut source_type = source_type;
        let mut target;
        if is_shorthand_property_assignment(self.ast, node) {
            let initializer = node.object_assignment_initializer(self.ast);
            if initializer.is_some() {
                // In strict null checking mode, if a default value of a non-undefined type is specified, remove
                // undefined from the final type.
                if self.strict_null_checks {
                    let init_type = self.check_expression(initializer);
                    if !self.has_type_facts(init_type, TypeFacts::IS_UNDEFINED) {
                        source_type =
                            self.get_type_with_facts(source_type, TypeFacts::NE_UNDEFINED);
                    }
                }
                self.check_binary_like_expression(
                    node.name(self.ast),
                    node.equals_token(self.ast),
                    initializer,
                    check_mode,
                    Node::NIL,
                );
            }
            target = node.name(self.ast);
        } else {
            target = node;
        }
        if is_binary_expression(self.ast, target)
            && target.operator_token(self.ast).kind(self.ast) == SyntaxKind::EqualsToken
        {
            self.check_binary_expression(target, check_mode);
            target = target.left(self.ast);
            // A default value is specified, so remove undefined from the final type.
            if self.strict_null_checks {
                source_type = self.get_type_with_facts(source_type, TypeFacts::NE_UNDEFINED);
            }
        }
        if is_object_literal_expression(self.ast, target) {
            return self.check_object_literal_assignment(target, source_type, right_is_this);
        }
        if is_array_literal_expression(self.ast, target) {
            return self.check_array_literal_assignment(target, source_type, check_mode);
        }
        self.check_reference_assignment(target, source_type, check_mode)
    }

    // Go: checker/checker.go:12821 checkObjectLiteralAssignment
    pub fn check_object_literal_assignment(
        &mut self,
        node: Node,
        source_type: TypeId,
        right_is_this: bool,
    ) -> TypeId {
        let properties = node.property_list(self.ast);
        if self.strict_null_checks && properties.nodes(self.ast).len() == 0 {
            return self.check_non_null_type(source_type, node);
        }
        for i in 0..properties.nodes(self.ast).len() {
            self.check_object_literal_destructuring_property_assignment(
                node,
                source_type,
                i as i32,
                properties,
                right_is_this,
            );
        }
        source_type
    }

    // Note: If property cannot be a SpreadAssignment, then allProperties does not need to be provided
    // Go: checker/checker.go:12833 checkObjectLiteralDestructuringPropertyAssignment
    pub fn check_object_literal_destructuring_property_assignment(
        &mut self,
        node: Node,
        object_literal_type: TypeId,
        property_index: i32,
        all_properties: NodeList,
        right_is_this: bool,
    ) -> TypeId {
        let properties = node.properties(self.ast);
        let property = properties.get(property_index as usize);
        if is_property_assignment(self.ast, property)
            || is_shorthand_property_assignment(self.ast, property)
        {
            let name = property.name(self.ast);

            if name.is_some() && is_private_identifier(self.ast, name) {
                self.grammar_error_on_node(
                    name,
                    diag::Private_identifiers_cannot_be_used_in_destructuring_patterns,
                    args![],
                );
            }

            let expr_type = self.get_literal_type_from_property_name(name);
            if self.is_type_usable_as_property_name(expr_type) {
                let text = self.get_property_name_from_type(expr_type);
                let prop =
                    self.get_property_of_type(object_literal_type, &self.ast.names.intern(&text));
                if prop.is_some() {
                    self.mark_property_as_referenced(prop, property, right_is_this);
                    self.check_property_accessibility(
                        property,
                        false, /*isSuper*/
                        true,  /*writing*/
                        object_literal_type,
                        prop,
                    );
                }
            }
            let access_flags = AccessFlags::EXPRESSION_POSITION
                | if self.has_default_value(property) {
                    AccessFlags::ALLOW_MISSING
                } else {
                    AccessFlags::NONE
                };
            let element_type = self.get_indexed_access_type_ex(
                object_literal_type,
                expr_type,
                access_flags,
                name,
                None,
            );
            let t = self.get_flow_type_of_destructuring(property, element_type);
            let mut expr = property;
            if is_property_assignment(self.ast, property) {
                expr = property.initializer(self.ast);
            }
            return self.check_destructuring_assignment(expr, t, CheckMode::NORMAL, false);
        }
        if is_spread_assignment(self.ast, property) {
            if (property_index as usize) < properties.len() - 1 {
                self.error(
                    property,
                    diag::A_rest_element_must_be_last_in_a_destructuring_pattern,
                    args![],
                );
                return TypeId::NIL;
            }
            let mut non_rest_names: Vec<Node> = Vec::new();
            if !all_properties.is_nil() {
                for other_property in all_properties.nodes(self.ast) {
                    if !is_spread_assignment(self.ast, other_property) {
                        non_rest_names.push(other_property.name(self.ast));
                    }
                }
            }
            let object_literal_symbol = self.ty(object_literal_type).symbol;
            let t = self.get_rest_type(object_literal_type, &non_rest_names, object_literal_symbol);
            self.check_grammar_for_disallowed_trailing_comma(
                all_properties,
                diag::A_rest_parameter_or_binding_pattern_may_not_have_a_trailing_comma,
            );
            return self.check_destructuring_assignment(
                property.expression(self.ast),
                t,
                CheckMode::NORMAL,
                false,
            );
        }
        self.error(property, diag::Property_assignment_expected, args![]);
        TypeId::NIL
    }

    // Go: checker/checker.go:12884 checkArrayLiteralAssignment
    pub fn check_array_literal_assignment(
        &mut self,
        node: Node,
        source_type: TypeId,
        check_mode: CheckMode,
    ) -> TypeId {
        let elements = node.elements(self.ast);
        // This elementType will be used if the specific property corresponding to this index is not
        // present (aka the tuple element property). This call also checks that the parentType is in
        // fact an iterable or array (depending on target language).
        let undefined_type = self.undefined_type;
        let checked = self.check_iterated_type_or_element_type(
            IterationUse::DESTRUCTURING | IterationUse::POSSIBLY_OUT_OF_BOUNDS,
            source_type,
            undefined_type,
            node,
        );
        let possibly_out_of_bounds_type = if checked.is_some() {
            checked
        } else {
            self.error_type
        };
        let mut in_bounds_type =
            if self.compiler_options.no_unchecked_indexed_access == Tristate::True {
                TypeId::NIL
            } else {
                possibly_out_of_bounds_type
            };
        for i in 0..elements.len() {
            let mut t = possibly_out_of_bounds_type;
            if elements.get(i).kind(self.ast) == SyntaxKind::SpreadElement {
                if in_bounds_type.is_nil() {
                    let checked = self.check_iterated_type_or_element_type(
                        IterationUse::DESTRUCTURING,
                        source_type,
                        undefined_type,
                        node,
                    );
                    in_bounds_type = if checked.is_some() {
                        checked
                    } else {
                        self.error_type
                    };
                }
                t = in_bounds_type;
            }
            self.check_array_literal_destructuring_element_assignment(
                node,
                source_type,
                i as i32,
                t,
                check_mode,
            );
        }
        source_type
    }

    // Go: checker/checker.go:12904 checkArrayLiteralDestructuringElementAssignment
    pub fn check_array_literal_destructuring_element_assignment(
        &mut self,
        node: Node,
        source_type: TypeId,
        element_index: i32,
        element_type: TypeId,
        check_mode: CheckMode,
    ) -> TypeId {
        let elements = node.element_list(self.ast);
        let element = elements.nodes(self.ast).get(element_index as usize);
        if !is_omitted_expression(self.ast, element) {
            if !is_spread_element(self.ast, element) {
                let index_type =
                    self.get_number_literal_type(crate::jsnum::Number::new(element_index as f64));
                if self.is_array_like_type(source_type) {
                    // We create a synthetic expression so that getIndexedAccessType doesn't get confused
                    // when the element is a SyntaxKind.ElementAccessExpression.
                    let access_flags = AccessFlags::EXPRESSION_POSITION
                        | if self.has_default_value(element) {
                            AccessFlags::ALLOW_MISSING
                        } else {
                            AccessFlags::NONE
                        };
                    let synthetic =
                        self.create_synthetic_expression(element, index_type, false, Node::NIL);
                    let indexed = self.get_indexed_access_type_or_undefined(
                        source_type,
                        index_type,
                        access_flags,
                        synthetic,
                        None,
                    );
                    let element_type = if indexed.is_some() {
                        indexed
                    } else {
                        self.error_type
                    };
                    let mut assigned_type = element_type;
                    if self.has_default_value(element) {
                        assigned_type =
                            self.get_type_with_facts(element_type, TypeFacts::NE_UNDEFINED);
                    }
                    let t = self.get_flow_type_of_destructuring(element, assigned_type);
                    return self.check_destructuring_assignment(element, t, check_mode, false);
                }
                return self.check_destructuring_assignment(
                    element,
                    element_type,
                    check_mode,
                    false,
                );
            }
            if (element_index as usize) < elements.nodes(self.ast).len() - 1 {
                self.error(
                    element,
                    diag::A_rest_element_must_be_last_in_a_destructuring_pattern,
                    args![],
                );
            } else {
                let rest_expression = element.expression(self.ast);
                if is_binary_expression(self.ast, rest_expression)
                    && rest_expression.operator_token(self.ast).kind(self.ast)
                        == SyntaxKind::EqualsToken
                {
                    self.error(
                        rest_expression.operator_token(self.ast),
                        diag::A_rest_element_cannot_have_an_initializer,
                        args![],
                    );
                } else {
                    self.check_grammar_for_disallowed_trailing_comma(
                        elements,
                        diag::A_rest_parameter_or_binding_pattern_may_not_have_a_trailing_comma,
                    );
                    let t;
                    if self.every_type(source_type, &mut |c: &mut Checker, t: TypeId| {
                        c.is_tuple_type(t)
                    }) {
                        t = self.map_type(source_type, &mut |c: &mut Checker, t: TypeId| {
                            c.slice_tuple_type(t, element_index, 0)
                        });
                    } else {
                        t = self.create_array_type(element_type);
                    }
                    return self.check_destructuring_assignment(
                        rest_expression,
                        t,
                        check_mode,
                        false,
                    );
                }
            }
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:12945 checkReferenceAssignment
    pub fn check_reference_assignment(
        &mut self,
        target: Node,
        source_type: TypeId,
        check_mode: CheckMode,
    ) -> TypeId {
        let target_type = self.check_expression_ex(target, check_mode);
        let message = if is_spread_assignment(self.ast, target.parent(self.ast)) {
            diag::The_target_of_an_object_rest_assignment_must_be_a_variable_or_a_property_access
        } else {
            diag::The_left_hand_side_of_an_assignment_expression_must_be_a_variable_or_a_property_access
        };
        let optional_message = if is_spread_assignment(self.ast, target.parent(self.ast)) {
            diag::The_target_of_an_object_rest_assignment_may_not_be_an_optional_property_access
        } else {
            diag::The_left_hand_side_of_an_assignment_expression_may_not_be_an_optional_property_access
        };
        if self.check_reference_expression(target, message, optional_message) {
            // SUBMILLI INTERVENTION (D-1526): what a key read of the value of
            // `Object.assign` may be written back to it (`hook_written_back`,
            // row `object-assign-instance-source`, O-217); Go:
            // checker/checker.go:checkReferenceAssignment
            let target_type = self.hook_written_back(target, target_type, (Node::NIL, source_type));
            self.check_type_assignable_to_and_optionally_elaborate(
                source_type,
                target_type,
                target,
                target,
                None,
                None,
            );
        }
        source_type
    }

    // Go: checker/checker.go:12959 reportOperatorError
    pub fn report_operator_error(
        &mut self,
        left_type: TypeId,
        operator: SyntaxKind,
        right_type: TypeId,
        error_node: Node,
        mut is_related: Option<&mut dyn FnMut(&mut Checker, TypeId, TypeId) -> bool>,
    ) {
        let mut would_work_with_await = false;
        if let Some(is_related) = is_related.as_deref_mut() {
            let awaited_left_type = self.get_awaited_type_no_alias(left_type);
            let awaited_right_type = self.get_awaited_type_no_alias(right_type);
            would_work_with_await = !(awaited_left_type == left_type
                && awaited_right_type == right_type)
                && awaited_left_type.is_some()
                && awaited_right_type.is_some()
                && is_related(self, awaited_left_type, awaited_right_type);
        }
        let mut effective_left = left_type;
        let mut effective_right = right_type;
        if !would_work_with_await {
            if let Some(is_related) = is_related.as_deref_mut() {
                (effective_left, effective_right) =
                    self.get_base_types_if_unrelated(left_type, right_type, is_related);
            }
        }
        let (left_str, right_str) =
            self.get_type_names_for_error_display(effective_left, effective_right);
        match operator {
            SyntaxKind::EqualsEqualsEqualsToken
            | SyntaxKind::EqualsEqualsToken
            | SyntaxKind::ExclamationEqualsEqualsToken
            | SyntaxKind::ExclamationEqualsToken => {
                self.error_and_maybe_suggest_await(
                    error_node,
                    would_work_with_await,
                    diag::This_comparison_appears_to_be_unintentional_because_the_types_0_and_1_have_no_overlap,
                    args![left_str, right_str],
                );
            }
            _ => {
                self.error_and_maybe_suggest_await(
                    error_node,
                    would_work_with_await,
                    diag::Operator_0_cannot_be_applied_to_types_1_and_2,
                    args![token_to_string(operator), left_str, right_str],
                );
            }
        }
    }

    // Go: checker/checker.go:12980 reportOperatorErrorUnless
    pub fn report_operator_error_unless(
        &mut self,
        left_type: TypeId,
        operator: SyntaxKind,
        right_type: TypeId,
        error_node: Node,
        types_are_compatible: &mut dyn FnMut(&mut Checker, TypeId, TypeId) -> bool,
    ) {
        if !types_are_compatible(self, left_type, right_type) {
            self.report_operator_error(
                left_type,
                operator,
                right_type,
                error_node,
                Some(types_are_compatible),
            );
        }
    }

    // Go: checker/checker.go:12986 getBaseTypesIfUnrelated
    pub fn get_base_types_if_unrelated(
        &mut self,
        left_type: TypeId,
        right_type: TypeId,
        is_related: &mut dyn FnMut(&mut Checker, TypeId, TypeId) -> bool,
    ) -> (TypeId, TypeId) {
        let mut effective_left = left_type;
        let mut effective_right = right_type;
        let left_base = self.get_base_type_of_literal_type(left_type);
        let right_base = self.get_base_type_of_literal_type(right_type);
        if !is_related(self, left_base, right_base) {
            effective_left = left_base;
            effective_right = right_base;
        }
        (effective_left, effective_right)
    }

    // Go: checker/checker.go:12998 checkAssignmentOperator
    pub fn check_assignment_operator(
        &mut self,
        left: Node,
        operator: SyntaxKind,
        right: Node,
        left_type: TypeId,
        right_type: TypeId,
    ) {
        let mut left_type = left_type;
        if is_assignment_operator(operator) {
            // getters can be a subtype of setters, so to check for assignability we use the setter's type instead
            if is_compound_assignment(operator) && is_property_access_expression(self.ast, left) {
                left_type = self.check_property_access_expression(
                    left,
                    CheckMode::NORMAL,
                    true, /*writeOnly*/
                );
            }
            if self.check_reference_expression(
                left,
                diag::The_left_hand_side_of_an_assignment_expression_must_be_a_variable_or_a_property_access,
                diag::The_left_hand_side_of_an_assignment_expression_may_not_be_an_optional_property_access,
            ) {
                let mut head_message: Option<&'static Message> = None;
                if self.exact_optional_property_types
                    && is_property_access_expression(self.ast, left)
                    && self.maybe_type_of_kind(right_type, TypeFlags::UNDEFINED)
                {
                    let expr_type = self.get_type_of_expression(left.expression(self.ast));
                    let target = self.get_type_of_property_of_type(expr_type, &self.ast.names.intern(left.name(self.ast).text(self.ast)));
                    if self.is_exact_optional_property_mismatch(right_type, target) {
                        head_message = Some(diag::Type_0_is_not_assignable_to_type_1_with_exactOptionalPropertyTypes_Colon_true_Consider_adding_undefined_to_the_type_of_the_target);
                    }
                }
                // SUBMILLI INTERVENTION (D-1526): what a key read of the value
                // of `Object.assign` may be written back to it
                // (`hook_written_back`, row `object-assign-instance-source`,
                // O-217); Go: checker/checker.go:checkAssignmentOperator
                let left_type = self.hook_written_back(left, left_type, (right, right_type));
                // to avoid cascading errors check assignability only if 'isReference' check succeeded and no errors were reported
                self.check_type_assignable_to_and_optionally_elaborate(right_type, left_type, left, right, head_message, None);
            }
        }
    }

    // Go: checker/checker.go:13024 bothAreBigIntLike
    pub fn both_are_big_int_like(&mut self, left: TypeId, right: TypeId) -> bool {
        self.is_type_assignable_to_kind(left, TypeFlags::BIG_INT_LIKE)
            && self.is_type_assignable_to_kind(right, TypeFlags::BIG_INT_LIKE)
    }

    // Go: checker/checker.go:13028 getSuggestedBooleanOperator
    pub fn get_suggested_boolean_operator(&self, operator: SyntaxKind) -> SyntaxKind {
        match operator {
            SyntaxKind::BarToken | SyntaxKind::BarEqualsToken => SyntaxKind::BarBarToken,
            SyntaxKind::CaretToken | SyntaxKind::CaretEqualsToken => {
                SyntaxKind::ExclamationEqualsEqualsToken
            }
            SyntaxKind::AmpersandToken | SyntaxKind::AmpersandEqualsToken => {
                SyntaxKind::AmpersandAmpersandToken
            }
            _ => SyntaxKind::Unknown,
        }
    }

    // Go: checker/checker.go:13040 checkArithmeticOperandType
    pub fn check_arithmetic_operand_type(
        &mut self,
        operand: Node,
        t: TypeId,
        diagnostic: &'static Message,
        is_await_valid: bool,
    ) -> bool {
        let number_or_big_int_type = self.number_or_big_int_type;
        if !self.is_type_assignable_to(t, number_or_big_int_type) {
            let mut awaited_type = TypeId::NIL;
            if is_await_valid {
                awaited_type = self.get_awaited_type_of_promise(t);
            }
            let maybe_missing_await = awaited_type.is_some()
                && self.is_type_assignable_to(awaited_type, number_or_big_int_type);
            self.error_and_maybe_suggest_await(operand, maybe_missing_await, diagnostic, args![]);
            return false;
        }
        true
    }

    // Return true if there was no error, false if there was an error.
    // Go: checker/checker.go:13053 checkForDisallowedESSymbolOperand
    pub fn check_for_disallowed_es_symbol_operand(
        &mut self,
        left: Node,
        right: Node,
        left_type: TypeId,
        right_type: TypeId,
        operator: SyntaxKind,
    ) -> bool {
        let mut offending_symbol_operand = Node::NIL;
        if self.maybe_type_of_kind_considering_base_constraint(left_type, TypeFlags::ES_SYMBOL_LIKE)
        {
            offending_symbol_operand = left;
        } else if self
            .maybe_type_of_kind_considering_base_constraint(right_type, TypeFlags::ES_SYMBOL_LIKE)
        {
            offending_symbol_operand = right;
        }
        if offending_symbol_operand.is_some() {
            self.error(
                offending_symbol_operand,
                diag::The_0_operator_cannot_be_applied_to_type_symbol,
                args![token_to_string(operator)],
            );
            return false;
        }
        true
    }

    // Go: checker/checker.go:13068 checkNaNEquality
    pub fn check_na_n_equality(
        &mut self,
        error_node: Node,
        operator: SyntaxKind,
        left: Node,
        right: Node,
    ) {
        let is_left_na_n = self.is_global_na_n(skip_parentheses(self.ast, left));
        let is_right_na_n = self.is_global_na_n(skip_parentheses(self.ast, right));
        if is_left_na_n || is_right_na_n {
            let token = if operator == SyntaxKind::EqualsEqualsEqualsToken
                || operator == SyntaxKind::EqualsEqualsToken
            {
                SyntaxKind::FalseKeyword
            } else {
                SyntaxKind::TrueKeyword
            };
            // PORT: Go `c.error` adds the diagnostic, then mutates it below.
            // Build it, finish it, then add it (the same steps as `c.error`).
            let mut err = new_diagnostic_for_node(
                self.ast,
                error_node,
                diag::This_condition_will_always_return_0,
                args![token_to_string(token)],
            );
            if is_left_na_n && is_right_na_n {
                self.add_diagnostic(err);
                return;
            }
            let mut operator_string = String::new();
            if operator == SyntaxKind::ExclamationEqualsEqualsToken
                || operator == SyntaxKind::ExclamationEqualsToken
            {
                operator_string = token_to_string(SyntaxKind::ExclamationToken).to_string();
            }
            let mut location = left;
            if is_left_na_n {
                location = right;
            }
            let expression = skip_parentheses(self.ast, location);
            let mut entity_name = "...".to_string();
            if is_entity_name_expression(self.ast, expression) {
                // PORT: checker `entityNameToString(name)` is
                // `ast.EntityNameToString(name, scanner.GetTextOfNode)`.
                entity_name = crate::ast::entity_name_to_string(
                    self.ast,
                    expression,
                    Some(&|n| get_text_of_node(self.ast, n)),
                );
            }
            let suggestion = operator_string + "Number.isNaN(" + &entity_name + ")";
            err.add_related_info(Some(create_diagnostic_for_node(
                self.ast,
                location,
                diag::Did_you_mean_0,
                args![suggestion],
            )));
            self.add_diagnostic(err);
        }
    }

    // Go: checker/checker.go:13094 isGlobalNaN
    pub fn is_global_na_n(&mut self, expr: Node) -> bool {
        if is_identifier(self.ast, expr) && expr.text(self.ast) == "NaN" {
            let global_na_n_symbol = (self.get_global_na_n_symbol_or_nil.clone())(self);
            return global_na_n_symbol.is_some()
                && global_na_n_symbol == self.get_resolved_symbol(expr);
        }
        false
    }

    // Go: checker/checker.go:13102 isTypeEqualityComparableTo
    pub fn is_type_equality_comparable_to(&mut self, source: TypeId, target: TypeId) -> bool {
        self.ty(target).flags.intersects(TypeFlags::NULLABLE)
            || self.is_type_comparable_to(source, target)
    }

    // Go: checker/checker.go:13106 checkTruthinessOfType
    pub fn check_truthiness_of_type(&mut self, t: TypeId, node: Node) -> TypeId {
        if self.ty(t).flags.intersects(TypeFlags::VOID) {
            self.error(
                node,
                diag::An_expression_of_type_void_cannot_be_tested_for_truthiness,
                args![],
            );
            return t;
        }
        let semantics = self.get_syntactic_truthy_semantics(node);
        if semantics != PredicateSemantics::SOMETIMES {
            self.error(
                node,
                if semantics == PredicateSemantics::ALWAYS {
                    diag::This_kind_of_expression_is_always_truthy
                } else {
                    diag::This_kind_of_expression_is_always_falsy
                },
                args![],
            );
        }
        t
    }

    // PORT: Go `type PredicateSemantics` and its consts live in `flags.rs`.

    // Go: checker/checker.go:13127 getSyntacticTruthySemantics
    pub fn get_syntactic_truthy_semantics(&mut self, node: Node) -> PredicateSemantics {
        let node = skip_outer_expressions(self.ast, node, OuterExpressionKinds::OEK_ALL);
        match node.kind(self.ast) {
            SyntaxKind::NumericLiteral => {
                // Allow `while(0)` or `while(1)`
                if node.text(self.ast) == "0" || node.text(self.ast) == "1" {
                    return PredicateSemantics::SOMETIMES;
                }
                return PredicateSemantics::ALWAYS;
            }
            SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::BigIntLiteral
            | SyntaxKind::ClassExpression
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::RegularExpressionLiteral => {
                return PredicateSemantics::ALWAYS;
            }
            SyntaxKind::VoidExpression | SyntaxKind::NullKeyword => {
                return PredicateSemantics::NEVER;
            }
            SyntaxKind::NoSubstitutionTemplateLiteral | SyntaxKind::StringLiteral => {
                if node.text(self.ast) != "" {
                    return PredicateSemantics::ALWAYS;
                }
                return PredicateSemantics::NEVER;
            }
            SyntaxKind::ConditionalExpression => {
                return self.get_syntactic_truthy_semantics(node.when_true(self.ast))
                    | self.get_syntactic_truthy_semantics(node.when_false(self.ast));
            }
            SyntaxKind::Identifier => {
                if self.get_resolved_symbol(node) == self.undefined_symbol {
                    return PredicateSemantics::NEVER;
                }
            }
            _ => {}
        }
        PredicateSemantics::SOMETIMES
    }

    // Go: checker/checker.go:13156 checkNullishCoalesceOperands
    pub fn check_nullish_coalesce_operands(&mut self, left: Node, right: Node) {
        if is_binary_expression(self.ast, left.parent(self.ast).parent(self.ast)) {
            let grandparent_left = left.parent(self.ast).parent(self.ast).left(self.ast);
            let grandparent_operator_token = left
                .parent(self.ast)
                .parent(self.ast)
                .operator_token(self.ast);
            if is_binary_expression(self.ast, grandparent_left)
                && grandparent_operator_token.kind(self.ast) == SyntaxKind::BarBarToken
            {
                self.grammar_error_on_node(
                    grandparent_left,
                    diag::X_0_and_1_operations_cannot_be_mixed_without_parentheses,
                    args![
                        token_to_string(SyntaxKind::QuestionQuestionToken),
                        token_to_string(grandparent_operator_token.kind(self.ast))
                    ],
                );
            }
        } else if is_binary_expression(self.ast, left) {
            let operator_token = left.operator_token(self.ast);
            if operator_token.kind(self.ast) == SyntaxKind::BarBarToken
                || operator_token.kind(self.ast) == SyntaxKind::AmpersandAmpersandToken
            {
                self.grammar_error_on_node(
                    left,
                    diag::X_0_and_1_operations_cannot_be_mixed_without_parentheses,
                    args![
                        token_to_string(operator_token.kind(self.ast)),
                        token_to_string(SyntaxKind::QuestionQuestionToken)
                    ],
                );
            }
        } else if is_binary_expression(self.ast, right) {
            let operator_token = right.operator_token(self.ast);
            if operator_token.kind(self.ast) == SyntaxKind::AmpersandAmpersandToken {
                self.grammar_error_on_node(
                    right,
                    diag::X_0_and_1_operations_cannot_be_mixed_without_parentheses,
                    args![
                        token_to_string(SyntaxKind::QuestionQuestionToken),
                        token_to_string(operator_token.kind(self.ast))
                    ],
                );
            }
        }
        self.check_nullish_coalesce_operand_left(left);
    }

    // Go: checker/checker.go:13177 checkNullishCoalesceOperandLeft
    pub fn check_nullish_coalesce_operand_left(&mut self, left: Node) {
        let left_target = skip_outer_expressions(self.ast, left, OuterExpressionKinds::OEK_ALL);
        let nullish_semantics = self.get_syntactic_nullishness_semantics(left_target);
        if nullish_semantics != PredicateSemantics::SOMETIMES {
            if nullish_semantics == PredicateSemantics::ALWAYS {
                self.error(
                    left_target,
                    diag::This_expression_is_always_nullish,
                    args![],
                );
            } else {
                self.error(
                    left_target,
                    diag::Right_operand_of_is_unreachable_because_the_left_operand_is_never_nullish,
                    args![],
                );
            }
        }
    }

    // Go: checker/checker.go:13189 getSyntacticNullishnessSemantics
    // PORT: issue #99. Go recurses on the Right of `,` and `=` (a tail
    // call) and on the Left of `??` and `??=`, so a long `??` chain
    // recurses once for each level. Here both are a loop: `coalesce_rights`
    // keeps the Right of each `??` level on the way down, and the way up
    // combines them from the deepest level, as Go's returns do. The calls
    // with effects (`get_resolved_symbol`) come in Go's order.
    // A `??` chain asks at each level about all of its left side, so the last
    // answer about a `??` is kept, which the next level's ends with (D-2113).
    pub fn get_syntactic_nullishness_semantics(&mut self, node: Node) -> PredicateSemantics {
        let last = self.nullishness.get();
        let mut coalesce_rights: Vec<Node> = Vec::new();
        let mut node = skip_outer_expressions(self.ast, node, OuterExpressionKinds::OEK_ALL);
        let asked = node;
        let mut result = loop {
            node = skip_outer_expressions(self.ast, node, OuterExpressionKinds::OEK_ALL);
            if let Some((_, semantics)) = last.filter(|last| last.0 == node) {
                break semantics;
            }
            match node.kind(self.ast) {
                SyntaxKind::AwaitExpression
                | SyntaxKind::CallExpression
                | SyntaxKind::TaggedTemplateExpression
                | SyntaxKind::ElementAccessExpression
                | SyntaxKind::MetaProperty
                | SyntaxKind::NewExpression
                | SyntaxKind::PropertyAccessExpression
                | SyntaxKind::YieldExpression
                | SyntaxKind::ThisKeyword => break PredicateSemantics::SOMETIMES,
                SyntaxKind::BinaryExpression => {
                    // List of operators that can produce null/undefined:
                    // || ||= && &&= ?? ??=
                    match node.operator_token(self.ast).kind(self.ast) {
                        SyntaxKind::BarBarToken
                        | SyntaxKind::BarBarEqualsToken
                        | SyntaxKind::AmpersandAmpersandToken
                        | SyntaxKind::AmpersandAmpersandEqualsToken => {
                            break PredicateSemantics::SOMETIMES;
                        }
                        // For these operator kinds, the right operand is effectively controlling
                        SyntaxKind::CommaToken | SyntaxKind::EqualsToken => {
                            node = node.right(self.ast)
                        }
                        // For nullish coalescing: result is the left operand when left is non-null,
                        // or the right operand when left is null/undefined. The nullishness of the
                        // result combines both paths: the left's non-null path contributes Never,
                        // and when left can be null, the right's semantics are also included.
                        SyntaxKind::QuestionQuestionToken
                        | SyntaxKind::QuestionQuestionEqualsToken => {
                            coalesce_rights.push(node.right(self.ast));
                            node = node.left(self.ast);
                        }
                        _ => break PredicateSemantics::NEVER,
                    }
                }
                SyntaxKind::ConditionalExpression => {
                    break self.get_syntactic_nullishness_semantics(node.when_true(self.ast))
                        | self.get_syntactic_nullishness_semantics(node.when_false(self.ast));
                }
                SyntaxKind::NullKeyword => break PredicateSemantics::ALWAYS,
                SyntaxKind::Identifier => {
                    if self.get_resolved_symbol(node) == self.undefined_symbol {
                        break PredicateSemantics::ALWAYS;
                    }
                    break PredicateSemantics::SOMETIMES;
                }
                _ => break PredicateSemantics::NEVER,
            }
        };
        // The `??` levels, from the deepest: `result` is the semantics of
        // the level's Left.
        let is_coalescing = !coalesce_rights.is_empty();
        while let Some(right) = coalesce_rights.pop() {
            let left_semantics = result;
            // The non-null path (left is non-null): left branch taken, result has Never bit
            result = left_semantics & PredicateSemantics::NEVER;
            // The null path (left is null/undefined): right branch taken, result inherits right's semantics
            if left_semantics.intersects(PredicateSemantics::ALWAYS) {
                result |= self.get_syntactic_nullishness_semantics(right);
            }
        }
        if is_coalescing {
            self.nullishness.set(Some((asked, result)));
        }
        result
    }

    // This is a *shallow* check: An expression is side-effect-free if the
    // evaluation of the expression *itself* cannot produce side effects.
    // For example, x++ / 3 is side-effect free because the / operator
    // does not have side effects.
    // The intent is to "smell test" an expression for correctness in positions where
    // its value is discarded (e.g. the left side of the comma operator).
    // Go: checker/checker.go:13252 isSideEffectFree
    // PORT: issue #99. Go recurses on both operands of a BinaryExpression
    // (Left, then Right) and on both branches of a ConditionalExpression
    // (WhenTrue, then WhenFalse), so a long comma chain recurses once for
    // each level of its Left spine. Here a BinaryExpression checks its Right
    // by a recursive call and the loop goes on with its Left, and a
    // ConditionalExpression checks its WhenTrue by a recursive call and the
    // loop goes on with its WhenFalse. The function has no effects, so the
    // result is Go's in any order.
    // PORT: a comma chain asks at each level about all of its left side, so the
    // answer about the last binary expression is kept, which the next level's
    // ends with (D-2113).
    pub fn is_side_effect_free(&self, node: Node) -> bool {
        let last = self.side_effect_free.get();
        let is_free = self.is_side_effect_free_beyond(node, last);
        let asked = skip_parentheses(self.ast, node);
        if is_binary_expression(self.ast, asked) {
            self.side_effect_free.set(Some((asked, is_free)));
        }
        is_free
    }

    /// [`Self::is_side_effect_free`], where the answer of the node of `last` is
    /// known.
    fn is_side_effect_free_beyond(&self, node: Node, last: Option<(Node, bool)>) -> bool {
        let mut node = node;
        loop {
            node = skip_parentheses(self.ast, node);
            if let Some((_, is_free)) = last.filter(|last| last.0 == node) {
                return is_free;
            }
            match node.kind(self.ast) {
                SyntaxKind::ConditionalExpression => {
                    if !self.is_side_effect_free(node.when_true(self.ast)) {
                        return false;
                    }
                    node = node.when_false(self.ast);
                }
                SyntaxKind::BinaryExpression => {
                    if is_assignment_operator(node.operator_token(self.ast).kind(self.ast))
                        || !self.is_side_effect_free(node.right(self.ast))
                    {
                        return false;
                    }
                    node = node.left(self.ast);
                }
                _ => return self.is_side_effect_free_leaf(node),
            }
        }
    }

    /// `is_side_effect_free` of `node` (no parentheses), when it is no
    /// BinaryExpression or ConditionalExpression.
    fn is_side_effect_free_leaf(&self, node: Node) -> bool {
        match node.kind(self.ast) {
            SyntaxKind::Identifier
            | SyntaxKind::StringLiteral
            | SyntaxKind::RegularExpressionLiteral
            | SyntaxKind::TaggedTemplateExpression
            | SyntaxKind::TemplateExpression
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::NumericLiteral
            | SyntaxKind::BigIntLiteral
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::NullKeyword
            | SyntaxKind::UndefinedKeyword
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ClassExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::TypeOfExpression
            | SyntaxKind::NonNullExpression => true,
            SyntaxKind::PrefixUnaryExpression => {
                // Unary operators ~, !, +, and - have no side effects.
                // The rest do.
                match node.operator(self.ast) {
                    SyntaxKind::ExclamationToken
                    | SyntaxKind::PlusToken
                    | SyntaxKind::MinusToken
                    | SyntaxKind::TildeToken => true,
                    _ => false,
                }
            }
            _ => false,
        }
    }

    // Return true for "indirect calls", (i.e. `(0, x.f)(...)` or `(0, eval)(...)`), which prevents passing `this`.
    // Go: checker/checker.go:13280 isIndirectCall
    pub fn is_indirect_call(&self, node: Node) -> bool {
        let left = node.left(self.ast);
        let right = node.right(self.ast);
        is_parenthesized_expression(self.ast, node.parent(self.ast))
            && is_numeric_literal(self.ast, left)
            && left.text(self.ast) == "0"
            && (is_call_expression(self.ast, node.parent(self.ast).parent(self.ast))
                && node.parent(self.ast).parent(self.ast).expression(self.ast)
                    == node.parent(self.ast)
                || is_tagged_template_expression(self.ast, node.parent(self.ast).parent(self.ast)))
            && (is_access_expression(self.ast, right)
                || is_identifier(self.ast, right) && right.text(self.ast) == "eval")
    }

    // Go: checker/checker.go:13288 checkInstanceOfExpression
    pub fn check_instance_of_expression(
        &mut self,
        left: Node,
        right: Node,
        left_type: TypeId,
        right_type: TypeId,
        check_mode: CheckMode,
    ) -> TypeId {
        if left_type == self.silent_never_type || right_type == self.silent_never_type {
            return self.silent_never_type;
        }
        // TypeScript 1.0 spec (April 2014): 4.15.4
        // The instanceof operator requires the left operand to be of type Any, an object type, or a type parameter type,
        // and the right operand to be of type Any, a subtype of the 'Function' interface type, or have a call or construct signature.
        // The result is always of the Boolean primitive type.
        // NOTE: do not raise error if leftType is unknown as related error was already reported
        if !self.is_type_any(left_type)
            && self.all_types_assignable_to_kind(left_type, TypeFlags::PRIMITIVE)
        {
            self.error(
                left,
                diag::The_left_hand_side_of_an_instanceof_expression_must_be_of_type_any_an_object_type_or_a_type_parameter,
                args![],
            );
        }
        let signature = self.get_resolved_signature(
            left.parent(self.ast),
            None, /*candidatesOutArray*/
            check_mode,
        );
        if signature == self.resolving_signature {
            // CheckMode.SkipGenericFunctions is enabled and this is a call to a generic function that
            // returns a function type. We defer checking and return silentNeverType.
            return self.silent_never_type;
        }
        // If rightType has a `[Symbol.hasInstance]` method that is not `(value: unknown) => boolean`, we
        // must check the expression as if it were a call to `right[Symbol.hasInstance](left)`. The call to
        // `getResolvedSignature`, below, will check that leftType is assignable to the type of the first
        // parameter.
        let return_type = self.get_return_type_of_signature(signature);
        // We also verify that the return type of the `[Symbol.hasInstance]` method is assignable to
        // `boolean`. According to the spec, the runtime will actually perform `ToBoolean` on the result,
        // but this is more type-safe.
        let boolean_type = self.boolean_type;
        self.check_type_assignable_to(
            return_type,
            boolean_type,
            right,
            Some(diag::An_object_s_Symbol_hasInstance_method_must_return_a_boolean_value_for_it_to_be_used_on_the_right_hand_side_of_an_instanceof_expression),
        );
        self.boolean_type
    }
}

/// Go `operator == ast.KindEqualsToken && (left.Kind == ast.KindObjectLiteralExpression || left.Kind == ast.KindArrayLiteralExpression)`
/// (checker.go:12574): the destructuring arm of `checkBinaryLikeExpression`.
#[inline]
fn is_destructuring_binary(ast: &Ast, operator_token: Node, left: Node) -> bool {
    operator_token.kind(ast) == SyntaxKind::EqualsToken
        && matches!(
            left.kind(ast),
            SyntaxKind::ObjectLiteralExpression | SyntaxKind::ArrayLiteralExpression
        )
}

/// A binary operation on the checker's work stack (`Checker::binary_frames`,
/// issue #99). The frames check a chain of BinaryExpressions with the calls
/// of Go's recursion, in Go's order: for an operand that is a
/// BinaryExpression, `checkExpressionEx` (its trace event, `currentNode` and
/// `instantiationCount`, then after the operation the single generic call
/// signature and the const enum check), `checkExpressionWorker`,
/// `checkBinaryExpression` and `checkBinaryLikeExpression` (Left, then Right,
/// then `check_binary_like_expression_worker`). Only an operand that is a
/// BinaryExpression gets a frame; any other operand is checked by
/// `check_expression_ex`.
pub struct CheckBinaryFrame {
    left: Node,
    operator_token: Node,
    right: Node,
    check_mode: CheckMode,
    /// Go `errorNode`: the BinaryExpression of an operand frame.
    error_node: Node,
    stage: CheckStage,
    left_type: TypeId,
    right_type: TypeId,
    /// What `enter_check_expression` saved for an operand frame. None for
    /// the frame of the operands that `check_binary_like_expression` got.
    entered: Option<EnteredExpression>,
}

/// The next step of a `CheckBinaryFrame`.
#[derive(Clone, Copy)]
enum CheckStage {
    /// Check Left (Go checker.go:12577).
    Left,
    /// Left is checked: check Right (checker.go:12578).
    Right,
    /// Both are checked: the operation, then for an operand frame the end of
    /// `checkExpressionEx`.
    End,
}

/// The checker with its binary frames from `base` up. A drop pops the frames
/// down to `base`, the last first, so a panic (the LSP catches one for each
/// request) leaves none behind, and their trace events end in order.
struct CheckFrames<'a, 'c> {
    c: &'a mut Checker<'c>,
    base: usize,
}

/// The most frames whose memory `Checker::binary_frames` keeps when an
/// outer chain ends (72 B each, 72 KiB). After a longer chain the memory
/// goes back, as a checker can live long (LSP). A shorter chain, almost all
/// code, keeps it and pays one compare.
const KEEP_BINARY_FRAMES: usize = 1024;

impl Drop for CheckFrames<'_, '_> {
    fn drop(&mut self) {
        while self.c.binary_frames.len() > self.base {
            self.c.binary_frames.pop();
        }
        if self.base == 0 && self.c.binary_frames.capacity() > KEEP_BINARY_FRAMES {
            self.c.binary_frames = Vec::new();
        }
    }
}

impl<'a, 'c> CheckFrames<'a, 'c> {
    fn new(c: &'a mut Checker<'c>) -> Self {
        let base = c.binary_frames.len();
        Self { c, base }
    }

    /// Runs the frames above `base` and returns the type of the first one.
    fn run(&mut self, ast: &Ast) -> TypeId {
        loop {
            let top = self.c.binary_frames.len() - 1;
            let frame = &self.c.binary_frames[top];
            let (stage, check_mode, left, right) =
                (frame.stage, frame.check_mode, frame.left, frame.right);
            match stage {
                CheckStage::Left => {
                    self.c.binary_frames[top].stage = CheckStage::Right;
                    if let Some(t) = self.check_operand(ast, left, check_mode) {
                        self.c.binary_frames[top].left_type = t;
                    }
                }
                CheckStage::Right => {
                    self.c.binary_frames[top].stage = CheckStage::End;
                    if let Some(t) = self.check_operand(ast, right, check_mode) {
                        self.c.binary_frames[top].right_type = t;
                    }
                }
                CheckStage::End => {
                    let frame = self.c.binary_frames.pop().expect("binary frame");
                    let mut t = self.c.check_binary_like_expression_worker(
                        frame.left,
                        frame.operator_token,
                        frame.right,
                        frame.left_type,
                        frame.right_type,
                        check_mode,
                        frame.error_node,
                    );
                    if let Some(entered) = frame.entered {
                        t = self
                            .c
                            .exit_check_expression(frame.error_node, t, check_mode, entered);
                    }
                    if self.c.binary_frames.len() == self.base {
                        return t;
                    }
                    let parent = self.c.binary_frames.last_mut().expect("parent frame");
                    match parent.stage {
                        CheckStage::Right => parent.left_type = t,
                        CheckStage::End => parent.right_type = t,
                        CheckStage::Left => unreachable!("binary frame above an unstarted one"),
                    }
                }
            }
        }
    }

    /// Go `checkExpressionEx(operand, checkMode)`: the type of `operand`, or
    /// None when `operand` got a frame. A BinaryExpression operand runs the
    /// start of `checkExpressionEx` and gets a frame, unless it is a
    /// destructuring assignment, which is checked at once.
    fn check_operand(&mut self, ast: &Ast, operand: Node, check_mode: CheckMode) -> Option<TypeId> {
        let c = &mut *self.c;
        if operand.kind(ast) != SyntaxKind::BinaryExpression {
            return Some(c.check_expression_ex(operand, check_mode));
        }
        let entered = c.enter_check_expression(operand);
        // Go `checkExpressionWorker` (checker.go:8007) to `checkBinaryExpression`
        // (checker.go:12567) to `checkBinaryLikeExpression`.
        let (left, operator_token, right) = (
            operand.left(ast),
            operand.operator_token(ast),
            operand.right(ast),
        );
        if is_destructuring_binary(ast, operator_token, left) {
            let t = c.check_binary_destructuring(left, right, check_mode);
            return Some(c.exit_check_expression(operand, t, check_mode, entered));
        }
        c.binary_frames.push(CheckBinaryFrame {
            left,
            operator_token,
            right,
            check_mode,
            error_node: operand,
            stage: CheckStage::Left,
            left_type: TypeId::NIL,
            right_type: TypeId::NIL,
            entered: Some(entered),
        });
        None
    }
}

/// Issue #99: long chains of binary operators bind and check on a 1 MiB
/// thread stack (a wasm host has about 1 MB), with Go's diagnostics. Go and
/// the port before the binary frames recursed for each level: natively
/// about 320 B (bind) and 540 B (check) for each level, so 20,000 levels
/// needed 6 and 11 MB. Each test loads one file in a program of its own
/// (`singleThreaded`, so the bind runs on the test's thread): after a
/// TS2563, Go's checker skips flow analysis for the rest of its files. The
/// expected diagnostics are the output of tsgo-oracle-3e9236361fa9
/// (typescript@7.1.0-beta) on the same file and options, with
/// `--pretty false`.
#[cfg(test)]
mod binary_chain_tests {
    use super::*;

    /// `n` terms `v`, with `special` terms at their indexes, joined by `op`.
    fn chain(n: usize, op: &str, special: &[(usize, &str)]) -> String {
        let mut terms = vec!["v"; n];
        for &(index, term) in special {
            terms[index] = term;
        }
        terms.join(op)
    }

    /// A 1 MiB thread stack.
    const SMALL_STACK: usize = 1 << 20;

    /// `f` with a new checker and the root of file `name` (text `text`), in
    /// a program of its own, on a thread with a `stack`-byte stack. The
    /// program loads on that thread too (`singleThreaded`, so the bind runs
    /// there).
    fn on_a_stack<R: Send + 'static>(
        stack: usize,
        name: &'static str,
        text: String,
        f: impl FnOnce(&mut Checker, Node) -> R + Send + 'static,
    ) -> R {
        static CALLS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "submilli_tsc_stack99_{}_{call}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(name), text).unwrap();
        std::fs::write(
            dir.join("tsconfig.json"),
            format!(
                r#"{{"compilerOptions":{{"strict":true,"types":[],"lib":["es5"],"target":"es2022","noEmit":true,"skipLibCheck":true,"singleThreaded":true}},"files":["{name}"]}}"#
            ),
        )
        .unwrap();
        let config = dir.join("tsconfig.json").to_string_lossy().into_owned();
        let run = move || {
            let program = crate::program::load_input(
                crate::frontend::compiler::test_config::input_of(&config).unwrap(),
            )
            .unwrap_or_else(|e| panic!("cannot load {config}: {e}"));
            let ast = program.ast();
            let file = crate::program::source_files(&program)
                .into_iter()
                .find(|&file| {
                    source_file_info(ast, file)
                        .file_name
                        .ends_with(&format!("/{name}"))
                })
                .expect("the file is in the program");
            let mut checker = Box::new(Checker::new(&program, 0));
            let result = f(&mut checker, file);
            // A chain longer than KEEP_BINARY_FRAMES gave its memory back.
            assert!(checker.binary_frames.capacity() <= KEEP_BINARY_FRAMES);
            drop(checker);
            result
        };
        let result = std::thread::Builder::new()
            .name(format!("stack99-{name}"))
            .stack_size(stack)
            .spawn(run)
            .unwrap()
            .join()
            .unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        result
    }

    /// The diagnostics of `text` as file `name`, from a bind and a check on
    /// a thread with a `stack`-byte stack, one line each as tsc prints them,
    /// with the file name only.
    fn check_on_a_stack(stack: usize, name: &'static str, text: String) -> Vec<String> {
        on_a_stack(stack, name, text, move |checker, file| {
            let program = checker.program;
            let diagnostics = crate::program::sort_and_deduplicate_diagnostics(
                program.ast(),
                crate::program::get_semantic_diagnostics_with_checker(program, checker, file),
            );
            diagnostics
                .iter()
                .map(|d| {
                    let line = crate::program::format_diagnostic(program, d);
                    let at = line.find(name).expect("the line names the file");
                    line[at..].trim_end().to_string()
                })
                .collect()
        })
    }

    /// The initializer of the last statement of `file`, a variable
    /// statement.
    fn last_initializer(ast: &Ast, file: Node) -> Node {
        let statement = file.statements(ast).last().expect("a statement");
        statement
            .declaration_list(ast)
            .declarations(ast)
            .nodes(ast)
            .get(0)
            .initializer(ast)
    }

    /// `declare const v: number;` then `export const <name> = <body>;` for
    /// each statement.
    fn module(statements: &[(String, String)]) -> String {
        let mut text = String::from("declare const v: number;\n");
        for (name, body) in statements {
            text.push_str(&format!("export const {name} = {body};\n"));
        }
        text
    }

    /// `module` with one statement, `total`.
    fn total(body: String) -> String {
        module(&[("total".to_string(), body)])
    }

    const TS2563: &str = "error TS2563: The containing function or module body is too large for control flow analysis.";

    #[test]
    fn plus_chain_checks_on_a_small_stack() {
        let text = total(chain(20_000, " + ", &[]));
        assert_eq!(
            check_on_a_stack(SMALL_STACK, "plus.ts", text),
            Vec::<String>::new()
        );
    }

    /// Calls as operands: the identifier `f` of a function gets no flow
    /// analysis, so the stack holds only the bind and the check.
    #[test]
    fn logical_chains_check_on_a_small_stack() {
        for (name, op) in [
            ("and.ts", " && "),
            ("or.ts", " || "),
            ("nullish.ts", " ?? "),
        ] {
            let text = format!(
                "declare function f(): number;\nexport const total = {};\n",
                vec!["f()"; 20_000].join(op)
            );
            assert_eq!(
                check_on_a_stack(SMALL_STACK, name, text),
                Vec::<String>::new(),
                "{name}"
            );
        }
    }

    /// References as operands, as in the issue. The flow analysis of each
    /// `v` walks back through the condition of each `v` before it, by
    /// recursion as in Go, up to Go's limit of 2000 (TS2563). That walk is
    /// not in the binary frames: natively it needs about 650 B for each
    /// level, about 1.3 MB at the limit. On 4 MiB the old bind (about 8.5
    /// MB) overflowed.
    #[test]
    fn logical_chains_of_references_reach_the_flow_limit() {
        for (name, op) in [
            ("and.ts", " && "),
            ("or.ts", " || "),
            ("nullish.ts", " ?? "),
        ] {
            let text = total(chain(20_000, op, &[]));
            assert_eq!(
                check_on_a_stack(4 << 20, name, text),
                [format!("{name}(1,1): {TS2563}")],
                "{name}"
            );
        }
    }

    #[test]
    fn comma_chain_checks_on_a_small_stack() {
        // One term on each line, as in the measurements: the error span of
        // each Left starts at the first term.
        let text = total(format!("({})", chain(20_000, ",\n", &[])));
        let expected = vec![
            "comma.ts(2,23): error TS2695: Left side of comma operator is unused and has no side effects.";
            19_999
        ];
        assert_eq!(check_on_a_stack(SMALL_STACK, "comma.ts", text), expected);
    }

    /// Terms for the M1 and M2 tests. Go recurses once for each level, and a
    /// recursive call takes at least 16 B of stack on every target, so the
    /// recursion would need at least 1.6 MB.
    const LOOP_TERMS: usize = 100_000;

    /// M1 alone: one call of `is_side_effect_free` on a comma chain. Go
    /// recurses down its Left spine, and without the loop this test
    /// overflows the stack. (A check of the whole chain calls the function
    /// at each level, which takes quadratic time, as in Go.)
    #[test]
    fn side_effect_free_loops_down_a_comma_chain() {
        let text = total(format!("({})", chain(LOOP_TERMS, ", ", &[])));
        let free = on_a_stack(SMALL_STACK, "m1.ts", text, |checker, file| {
            checker.is_side_effect_free(last_initializer(checker.ast, file))
        });
        assert!(free);
    }

    /// M2 alone: one call of `get_syntactic_nullishness_semantics` on a `??`
    /// chain. Go recurses down its Left spine, and without the loop this
    /// test overflows the stack.
    #[test]
    fn nullishness_semantics_loops_down_a_coalesce_chain() {
        let text = format!(
            "declare function f(): number | undefined;\nexport const total = {};\n",
            vec!["f()"; LOOP_TERMS].join(" ?? ")
        );
        let semantics = on_a_stack(SMALL_STACK, "m2.ts", text, |checker, file| {
            checker.get_syntactic_nullishness_semantics(last_initializer(checker.ast, file))
        });
        assert_eq!(semantics, PredicateSemantics::SOMETIMES);
    }

    /// The check's T1 probes (stack99 go-note-check.md): a `null` in each of
    /// 4 chains gives a TS18050 for each, and 4 calls with one argument too
    /// many in one chain give a TS2554 for each, at Go's positions.
    #[test]
    fn chain_diagnostics_keep_go_positions_on_a_small_stack() {
        const N: usize = 5_000;
        let marks = [2, N / 4, N / 2, N - 1];
        let nulls: Vec<(String, String)> = marks
            .iter()
            .enumerate()
            .map(|(i, &mark)| (format!("bad{i}"), chain(N, " + ", &[(mark, "null")])))
            .collect();
        let null = "error TS18050: The value 'null' cannot be used here.";
        assert_eq!(
            check_on_a_stack(SMALL_STACK, "null.ts", module(&nulls)),
            [
                format!("null.ts(2,29): {null}"),
                format!("null.ts(3,5021): {null}"),
                format!("null.ts(4,10021): {null}"),
                format!("null.ts(5,20017): {null}"),
            ]
        );
        let calls: Vec<(usize, &str)> =
            marks.iter().map(|&mark| (mark, "Math.abs(v, 0)")).collect();
        let arity = "error TS2554: Expected 1 arguments, but got 2.";
        assert_eq!(
            check_on_a_stack(
                SMALL_STACK,
                "call.ts",
                module(&[("bad".to_string(), chain(N, " + ", &calls))])
            ),
            [
                format!("call.ts(2,40): {arity}"),
                format!("call.ts(2,5045): {arity}"),
                format!("call.ts(2,10058): {arity}"),
                format!("call.ts(2,20067): {arity}"),
            ]
        );
    }
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:13318 checkInExpression
    pub fn check_in_expression(
        &mut self,
        left: Node,
        right: Node,
        left_type: TypeId,
        right_type: TypeId,
    ) -> TypeId {
        if left_type == self.silent_never_type || right_type == self.silent_never_type {
            return self.silent_never_type;
        }
        if is_private_identifier(self.ast, left) {
            // Unlike in 'checkPrivateIdentifierExpression' we now have access to the RHS type
            // which provides us with the opportunity to emit more detailed errors
            if self.symbol_node_links.get(left).resolved_symbol.is_nil()
                && get_containing_class(self.ast, left).is_some()
            {
                self.report_nonexistent_property(left, right_type);
            }
        } else {
            // The type of the left operand must be assignable to string, number, or symbol.
            let source = self.check_non_null_type(left_type, left);
            let target = self.string_number_symbol_type;
            self.check_type_assignable_to(source, target, left, None);
        }
        // The type of the right operand must be assignable to 'object'.
        let source = self.check_non_null_type(right_type, right);
        let target = self.non_primitive_type;
        if self.check_type_assignable_to(source, target, right, None) {
            // The {} type is assignable to the object type, yet {} might represent a primitive type. Here we
            // detect and error on {} that results from narrowing the unknown type, as well as intersections
            // that include {} (we know that the other types in such intersections are assignable to object
            // since we already checked for that).
            if self.has_empty_object_intersection(right_type) {
                let type_string = self.type_to_string_exported(right_type);
                self.error(
                    right,
                    diag::Type_0_may_represent_a_primitive_value_which_is_not_permitted_as_the_right_operand_of_the_in_operator,
                    args![type_string],
                );
            }
        }
        // The result is always of the Boolean primitive type.
        self.boolean_type
    }

    // Go: checker/checker.go:13352 hasEmptyObjectIntersection
    pub fn has_empty_object_intersection(&mut self, t: TypeId) -> bool {
        self.some_type(t, &mut |c: &mut Checker, t: TypeId| {
            if t == c.unknown_empty_object_type {
                return true;
            }
            if c.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
                let constraint = c.get_base_constraint_or_type(t);
                return c.is_empty_anonymous_object_type(constraint);
            }
            false
        })
    }

    // Go: checker/checker.go:13358 getExactOptionalUnassignableProperties
    pub fn get_exact_optional_unassignable_properties(
        &mut self,
        source: TypeId,
        target: TypeId,
    ) -> Vec<SymbolId> {
        if self.is_tuple_type(source) && self.is_tuple_type(target) {
            return Vec::new();
        }
        let props = self.get_properties_of_type(target);
        let mut result = Vec::new();
        for target_prop in props {
            let name = self.sym(target_prop).name.clone();
            let source_type = self.get_type_of_property_of_type(source, &name);
            let target_type = self.get_type_of_symbol(target_prop);
            if self.is_exact_optional_property_mismatch(source_type, target_type) {
                result.push(target_prop);
            }
        }
        result
    }

    // Go: checker/checker.go:13367 isExactOptionalPropertyMismatch
    pub fn is_exact_optional_property_mismatch(&mut self, source: TypeId, target: TypeId) -> bool {
        if source.is_nil() || target.is_nil() {
            return false;
        }
        if !self.maybe_type_of_kind(source, TypeFlags::UNDEFINED) {
            return false;
        }
        let contains_missing_type = self.contains_missing_type.clone();
        contains_missing_type(self, target)
    }

    // Go: checker/checker.go:13371 checkReferenceExpression
    pub fn check_reference_expression(
        &mut self,
        expr: Node,
        invalid_reference_message: &'static Message,
        invalid_optional_chain_message: &'static Message,
    ) -> bool {
        // References are combinations of identifiers, parentheses, and property accesses.
        let node = skip_outer_expressions(
            self.ast,
            expr,
            OuterExpressionKinds::OEK_ASSERTIONS | OuterExpressionKinds::OEK_PARENTHESES,
        );
        if node.kind(self.ast) != SyntaxKind::Identifier && !is_access_expression(self.ast, node) {
            self.error(expr, invalid_reference_message, args![]);
            return false;
        }
        if node.flags(self.ast).intersects(NodeFlags::OPTIONAL_CHAIN) {
            self.error(expr, invalid_optional_chain_message, args![]);
            return false;
        }
        true
    }
}
