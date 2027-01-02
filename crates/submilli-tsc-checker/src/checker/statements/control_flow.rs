//! `if`, loops, jumps, `return`, `switch`, `try` and blocks.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:3838 checkBlock
    pub fn check_block(&mut self, node: Node) {
        // Grammar checking for SyntaxKind.Block
        if node.kind(self.ast) == SyntaxKind::Block {
            self.check_grammar_statement_in_ambient_context(node);
        }
        if is_function_or_module_block(self.ast, node) {
            let save_flow_analysis_disabled = self.flow_analysis_disabled;
            self.check_source_elements(node.statements(self.ast));
            self.flow_analysis_disabled = save_flow_analysis_disabled;
        } else {
            self.check_source_elements(node.statements(self.ast));
        }
        if self.symbols.len(node.locals(self.ast)) != 0 {
            self.register_for_unused_identifiers_check(node);
        }
    }

    // Go: checker/checker.go:3855 checkIfStatement
    pub fn check_if_statement(&mut self, node: Node) {
        self.check_grammar_statement_in_ambient_context(node);
        let t = self.check_truthiness_expression(node.expression(self.ast), CheckMode::NORMAL);
        let then_statement = node.then_statement(self.ast);
        self.check_testing_known_truthy_callable_or_awaitable_or_enum_member_type(
            node.expression(self.ast),
            t,
            then_statement,
        );
        self.check_source_element(then_statement);
        if is_empty_statement(self.ast, then_statement) {
            self.error(
                then_statement,
                diag::The_body_of_an_if_statement_cannot_be_the_empty_statement,
                args![],
            );
        }
        self.check_source_element(node.else_statement(self.ast));
    }

    // Go: checker/checker.go:3867 checkTestingKnownTruthyCallableOrAwaitableOrEnumMemberType
    pub fn check_testing_known_truthy_callable_or_awaitable_or_enum_member_type(
        &mut self,
        cond_expr: Node,
        cond_type: TypeId,
        body: Node,
    ) {
        if !self.strict_null_checks {
            return;
        }
        self.check_testing_known_truthy_types(cond_expr, cond_type, body);
    }

    // Go: checker/checker.go:3874 checkTestingKnownTruthyTypes
    pub fn check_testing_known_truthy_types(
        &mut self,
        cond_expr: Node,
        cond_type: TypeId,
        body: Node,
    ) {
        let mut cond_expr = skip_parentheses(self.ast, cond_expr);
        self.check_testing_known_truthy_type(cond_expr, cond_type, body);
        while is_binary_expression(self.ast, cond_expr)
            && (cond_expr.operator_token(self.ast).kind(self.ast) == SyntaxKind::BarBarToken
                || cond_expr.operator_token(self.ast).kind(self.ast)
                    == SyntaxKind::QuestionQuestionToken)
        {
            cond_expr = skip_parentheses(self.ast, cond_expr.left(self.ast));
            self.check_testing_known_truthy_type(cond_expr, cond_type, body);
        }
    }

    // Go: checker/checker.go:3883 checkTestingKnownTruthyType
    pub fn check_testing_known_truthy_type(
        &mut self,
        cond_expr: Node,
        cond_type: TypeId,
        body: Node,
    ) {
        let mut location = cond_expr;
        if is_logical_or_coalescing_binary_expression(self.ast, cond_expr) {
            location = skip_parentheses(self.ast, cond_expr.right(self.ast));
        }
        if is_module_exports_access_expression(self.ast, location) {
            return;
        }
        if is_logical_or_coalescing_binary_expression(self.ast, location) {
            self.check_testing_known_truthy_types(location, cond_type, body);
            return;
        }
        let mut t = cond_type;
        if location != cond_expr {
            t = self.check_expression(location);
        }
        if self.ty(t).flags.intersects(TypeFlags::ENUM_LITERAL)
            && is_property_access_expression(self.ast, location)
            && {
                let resolved = self.get_resolved_symbol_or_nil(location.expression(self.ast));
                let unknown_symbol = self.unknown_symbol;
                self.sym(symbol_or_else(resolved, unknown_symbol))
                    .flags
                    .intersects(SymbolFlags::ENUM)
            }
        {
            // EnumLiteral type at condition with known value is always truthy or always falsy, likely an error
            let truthy = crate::evaluator::is_truthy(
                self.ty(t)
                    .as_literal_type()
                    .value
                    .as_ref()
                    .expect("Unhandled case in IsTruthy"),
            );
            self.error(
                location,
                diag::This_condition_will_always_return_0,
                args![if truthy { "true" } else { "false" }],
            );
            return;
        }
        // PORT: Go checker `isTypeAssertion(node)` is
        // `ast.IsAssertionExpression(ast.SkipParentheses(node))`. It is inlined
        // because its Rust name collides with the generated `ast.IsTypeAssertion`.
        let is_property_expression_cast = is_property_access_expression(self.ast, location)
            && is_assertion_expression(
                self.ast,
                skip_parentheses(self.ast, location.expression(self.ast)),
            );
        if !self.has_type_facts(t, TypeFacts::TRUTHY) || is_property_expression_cast {
            return;
        }
        // While it technically should be invalid for any known-truthy value
        // to be tested, we de-scope to functions and Promises unreferenced in
        // the block as a heuristic to identify the most common bugs. There
        // are too many false positives for values sourced from type
        // definitions without strictNullChecks otherwise.
        let call_signatures = self.get_signatures_of_type(t, SignatureKind::CALL);
        let is_promise = self.get_awaited_type_of_promise(t).is_some();
        if call_signatures.is_empty() && !is_promise {
            return;
        }
        let mut tested_node = Node::NIL;
        if is_identifier(self.ast, location) {
            tested_node = location;
        } else if is_property_access_expression(self.ast, location) {
            tested_node = location.name(self.ast);
        }
        let mut tested_symbol = SymbolId::NIL;
        if tested_node.is_some() {
            tested_symbol = self.get_symbol_at_location(tested_node, false);
        }
        if tested_symbol.is_nil() && !is_promise {
            return;
        }
        let is_used = tested_symbol.is_some()
            && is_binary_expression(self.ast, cond_expr.parent(self.ast))
            && self.is_symbol_used_in_binary_expression_chain(
                cond_expr.parent(self.ast),
                tested_symbol,
            )
            || tested_symbol.is_some()
                && body.is_some()
                && self.is_symbol_used_in_condition_body(
                    cond_expr,
                    body,
                    tested_node,
                    tested_symbol,
                );
        if !is_used {
            if is_promise {
                let type_name = self.get_type_name_for_error_display(t);
                self.error_and_maybe_suggest_await(
                    location,
                    true,
                    diag::This_condition_will_always_return_true_since_this_0_is_always_defined,
                    args![type_name],
                );
            } else {
                self.error(
                    location,
                    diag::This_condition_will_always_return_true_since_this_function_is_always_defined_Did_you_mean_to_call_it_instead,
                    args![],
                );
            }
        }
    }
}

// PORT: Go `core.OrElse(node, fallback)` for node handles.
pub(crate) fn or_else_node(node: Node, fallback: Node) -> Node {
    if node.is_some() { node } else { fallback }
}

// PORT: Go `core.OrElse(t, fallback)` for type handles.
fn or_else_type(t: TypeId, fallback: TypeId) -> TypeId {
    if t.is_some() { t } else { fallback }
}

// PORT: the Go closure `visit` inside isSymbolUsedInBinaryExpressionChain.
fn visit_binary_expression_chain_child(
    ast: &Ast,
    c: &mut Checker,
    child: Node,
    tested_symbol: SymbolId,
) -> bool {
    if is_identifier(ast, child) {
        let symbol = c.get_symbol_at_location(child, false);
        if symbol.is_some() && symbol == tested_symbol {
            return true;
        }
    }
    child.for_each_child(ast, &mut |n: Node| {
        visit_binary_expression_chain_child(ast, c, n, tested_symbol)
    })
}

// PORT: the Go closure `visit` inside isSymbolUsedInConditionBody.
fn visit_condition_body_child(
    ast: &Ast,
    c: &mut Checker,
    child_node: Node,
    expr: Node,
    tested_node: Node,
    tested_symbol: SymbolId,
) -> bool {
    if is_identifier(ast, child_node) {
        let child_symbol = c.get_symbol_at_location(child_node, false);
        if child_symbol.is_some() && child_symbol == tested_symbol {
            // If the test was a simple identifier, the above check is sufficient
            if is_identifier(ast, expr)
                || is_identifier(ast, tested_node)
                    && is_binary_expression(ast, tested_node.parent(ast))
            {
                return true;
            }
            // Otherwise we need to ensure the symbol is called on the same target
            let mut tested_expression = tested_node.parent(ast);
            let mut child_expression = child_node.parent(ast);
            while tested_expression.is_some() && child_expression.is_some() {
                if is_identifier(ast, tested_expression) && is_identifier(ast, child_expression)
                    || tested_expression.kind(ast) == SyntaxKind::ThisKeyword
                        && child_expression.kind(ast) == SyntaxKind::ThisKeyword
                {
                    let a = c.get_symbol_at_location(tested_expression, false);
                    let b = c.get_symbol_at_location(child_expression, false);
                    return a == b;
                } else if is_property_access_expression(ast, tested_expression)
                    && is_property_access_expression(ast, child_expression)
                {
                    let a = c.get_symbol_at_location(tested_expression.name(ast), false);
                    let b = c.get_symbol_at_location(child_expression.name(ast), false);
                    if a != b {
                        return false;
                    }
                    child_expression = child_expression.expression(ast);
                    tested_expression = tested_expression.expression(ast);
                } else if is_call_expression(ast, tested_expression)
                    && is_call_expression(ast, child_expression)
                {
                    child_expression = child_expression.expression(ast);
                    tested_expression = tested_expression.expression(ast);
                } else {
                    return false;
                }
            }
        }
    }
    child_node.for_each_child(ast, &mut |n: Node| {
        visit_condition_body_child(ast, c, n, expr, tested_node, tested_symbol)
    })
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:3943 isSymbolUsedInBinaryExpressionChain
    pub fn is_symbol_used_in_binary_expression_chain(
        &mut self,
        node: Node,
        tested_symbol: SymbolId,
    ) -> bool {
        let mut node = node;
        while is_binary_expression(self.ast, node)
            && node.operator_token(self.ast).kind(self.ast) == SyntaxKind::AmpersandAmpersandToken
        {
            let right = node.right(self.ast);
            let is_used = right.for_each_child(self.ast, &mut |child: Node| {
                visit_binary_expression_chain_child(self.ast, self, child, tested_symbol)
            });
            if is_used {
                return true;
            }
            node = node.parent(self.ast);
        }
        false
    }

    // Go: checker/checker.go:3964 isSymbolUsedInConditionBody
    pub fn is_symbol_used_in_condition_body(
        &mut self,
        expr: Node,
        body: Node,
        tested_node: Node,
        tested_symbol: SymbolId,
    ) -> bool {
        body.for_each_child(self.ast, &mut |child: Node| {
            visit_condition_body_child(self.ast, self, child, expr, tested_node, tested_symbol)
        })
    }

    // Go: checker/checker.go:4000 checkDoStatement
    pub fn check_do_statement(&mut self, node: Node) {
        self.check_grammar_statement_in_ambient_context(node);
        self.check_source_element(node.statement(self.ast));
        self.check_truthiness_expression(node.expression(self.ast), CheckMode::NORMAL);
    }

    // Go: checker/checker.go:4006 checkWhileStatement
    pub fn check_while_statement(&mut self, node: Node) {
        self.check_grammar_statement_in_ambient_context(node);
        self.check_truthiness_expression(node.expression(self.ast), CheckMode::NORMAL);
        self.check_source_element(node.statement(self.ast));
    }

    // Go: checker/checker.go:4012 checkForStatement
    pub fn check_for_statement(&mut self, node: Node) {
        if !self.check_grammar_statement_in_ambient_context(node) {
            let init = node.initializer(self.ast);
            if init.is_some() && init.kind(self.ast) == SyntaxKind::VariableDeclarationList {
                // PORT: Go passes `init.AsVariableDeclarationList()`; the Rust callee takes the node.
                self.check_grammar_variable_declaration_list(init);
            }
        }
        let initializer = node.initializer(self.ast);
        if initializer.is_some() {
            if is_variable_declaration_list(self.ast, initializer) {
                self.check_variable_declaration_list(initializer);
            } else {
                self.check_expression(initializer);
            }
        }
        let condition = node.condition(self.ast);
        if condition.is_some() {
            self.check_truthiness_expression(condition, CheckMode::NORMAL);
        }
        let incrementor = node.incrementor(self.ast);
        if incrementor.is_some() {
            self.check_expression(incrementor);
        }
        self.check_source_element(node.statement(self.ast));
        if node.locals(self.ast).is_some() {
            self.register_for_unused_identifiers_check(node);
        }
    }

    // Go: checker/checker.go:4038 checkForInStatement
    pub fn check_for_in_statement(&mut self, node: Node) {
        // PORT: Go passes `node.AsForInOrOfStatement()`; the Rust callee takes the node.
        self.check_grammar_for_in_or_for_of_statement(node);
        let expression = node.expression(self.ast);
        let checked = self.check_expression(expression);
        // SUBMILLI INTERVENTION (O-254): nothing tests the object, so `void`
        // leaves its type as at the pin (`hook_for_in_object`, row
        // `void-member-narrowing`); Go: checker/checker.go:checkForInStatement
        let checked = self.hook_for_in_object(checked);
        let right_type = self.get_non_nullable_type_if_needed(checked);
        // TypeScript 1.0 spec (April 2014): 5.4
        // In a 'for-in' statement of the form
        // for (let VarDecl in Expr) Statement
        //   VarDecl must be a variable declaration without a type annotation that declares a variable of type Any,
        //   and Expr must be an expression of type Any, an object type, or a type parameter type.
        let initializer = node.initializer(self.ast);
        if is_variable_declaration_list(self.ast, initializer) {
            let declarations = initializer.declarations(self.ast).nodes(self.ast).to_vec();
            if !declarations.is_empty()
                && is_binding_pattern(self.ast, declarations[0].name(self.ast))
            {
                self.error(
                    declarations[0].name(self.ast),
                    diag::The_left_hand_side_of_a_for_in_statement_cannot_be_a_destructuring_pattern,
                    args![],
                );
            }
            self.check_variable_declaration_list(initializer);
        } else {
            // In a 'for-in' statement of the form
            // for (Var in Expr) Statement
            //   Var must be an expression classified as a reference of type Any or the String primitive type,
            //   and Expr must be an expression of type Any, an object type, or a type parameter type.
            let var_expr = initializer;
            let left_type = self.check_expression(var_expr);
            if is_array_literal_expression(self.ast, var_expr)
                || is_object_literal_expression(self.ast, var_expr)
            {
                self.error(
                    var_expr,
                    diag::The_left_hand_side_of_a_for_in_statement_cannot_be_a_destructuring_pattern,
                    args![],
                );
            } else {
                let index_type = self.get_index_type_or_string(right_type);
                if !self.is_type_assignable_to(index_type, left_type) {
                    self.error(
                        var_expr,
                        diag::The_left_hand_side_of_a_for_in_statement_must_be_of_type_string_or_any,
                        args![],
                    );
                } else {
                    // run check only former check succeeded to avoid cascading errors
                    self.check_reference_expression(
                        var_expr,
                        diag::The_left_hand_side_of_a_for_in_statement_must_be_a_variable_or_a_property_access,
                        diag::The_left_hand_side_of_a_for_in_statement_may_not_be_an_optional_property_access,
                    );
                }
            }
        }
        // unknownType is returned i.e. if node.expression is identifier whose name cannot be resolved
        // in this case error about missing name is already reported - do not report extra one
        if right_type == self.never_type
            || !self.is_type_assignable_to_kind(
                right_type,
                TypeFlags::NON_PRIMITIVE | TypeFlags::INSTANTIABLE_NON_PRIMITIVE,
            )
        {
            let type_string = self.type_to_string_exported(right_type);
            self.error(
                expression,
                diag::The_right_hand_side_of_a_for_in_statement_must_be_of_type_any_an_object_type_or_a_type_parameter_but_here_has_type_0,
                args![type_string],
            );
        }
        self.check_source_element(node.statement(self.ast));
        if node.locals(self.ast).is_some() {
            self.register_for_unused_identifiers_check(node);
        }
    }

    // Go: checker/checker.go:4080 getIndexTypeOrString
    pub fn get_index_type_or_string(&mut self, t: TypeId) -> TypeId {
        let index = self.get_index_type(t);
        let index_type = self.get_extract_string_type(index);
        if self.ty(index_type).flags.intersects(TypeFlags::NEVER) {
            self.string_type
        } else {
            index_type
        }
    }

    // Go: checker/checker.go:4085 checkForOfStatement
    pub fn check_for_of_statement(&mut self, node: Node) {
        // PORT: Go passes `node.AsForInOrOfStatement()`; the Rust callee takes the node.
        self.check_grammar_for_in_or_for_of_statement(node);
        let container = get_containing_function_or_class_static_block(self.ast, node);
        let await_modifier = node.await_modifier(self.ast);
        if await_modifier.is_some() {
            if container.is_some() && is_class_static_block_declaration(self.ast, container) {
                self.grammar_error_on_node(
                    await_modifier,
                    diag::X_for_await_loops_cannot_be_used_inside_a_class_static_block,
                    args![],
                );
            }
        } // Check the LHS and RHS
        // If the LHS is a declaration, just check it as a variable declaration, which will in turn check the RHS
        // via checkRightHandSideOfForOf.
        // If the LHS is an expression, check the LHS, as a destructuring assignment or as a reference.
        // Then check that the RHS is assignable to it.
        let initializer = node.initializer(self.ast);
        if is_variable_declaration_list(self.ast, initializer) {
            self.check_variable_declaration_list(initializer);
        } else {
            let var_expr = initializer;
            let iterated_type = self.check_right_hand_side_of_for_of(node);
            // There may be a destructuring assignment on the left side
            if is_array_literal_expression(self.ast, var_expr)
                || is_object_literal_expression(self.ast, var_expr)
            {
                // iteratedType may be undefined. In this case, we still want to check the structure of
                // varExpr, in particular making sure it's a valid LeftHandSideExpression. But we'd like
                // to short circuit the type relation checking as much as possible, so we pass the unknownType.
                let source_type = or_else_type(iterated_type, self.error_type);
                self.check_destructuring_assignment(
                    var_expr,
                    source_type,
                    CheckMode::NORMAL,
                    false,
                );
            } else {
                let left_type = self.check_expression(var_expr);
                self.check_reference_expression(
                    var_expr,
                    diag::The_left_hand_side_of_a_for_of_statement_must_be_a_variable_or_a_property_access,
                    diag::The_left_hand_side_of_a_for_of_statement_may_not_be_an_optional_property_access,
                );
                // iteratedType will be undefined if the rightType was missing properties/signatures
                // required to get its iteratedType (like [Symbol.iterator] or next). This may be
                // because we accessed properties from anyType, or it may have led to an error inside
                // getElementTypeOfIterable.
                if iterated_type.is_some() {
                    // SUBMILLI INTERVENTION (D-1586): what a key read of the
                    // value of `Object.assign` may be written back to it
                    // (`hook_written_back`, row `object-assign-instance-source`,
                    // O-217); Go: checker/checker.go:checkForOfStatement
                    let left_type =
                        self.hook_written_back(var_expr, left_type, (Node::NIL, iterated_type));
                    self.check_type_assignable_to_and_optionally_elaborate(
                        iterated_type,
                        left_type,
                        var_expr,
                        node.expression(self.ast),
                        None,
                        None,
                    );
                }
            }
        }
        self.check_source_element(node.statement(self.ast));
        if node.locals(self.ast).is_some() {
            self.register_for_unused_identifiers_check(node);
        }
    }

    // Go: checker/checker.go:4133 checkBreakOrContinueStatement
    pub fn check_break_or_continue_statement(&mut self, node: Node) {
        if !self.check_grammar_statement_in_ambient_context(node) {
            self.check_grammar_break_or_continue_statement(node);
        }
    }

    // Go: checker/checker.go:4139 checkReturnStatement
    pub fn check_return_statement(&mut self, node: Node) {
        // Always check the return expression so its identifiers are resolved even when the
        // return statement is misplaced (grammar error), keeping diagnostics stable
        // regardless of traversal order.
        let expr_node = node.expression(self.ast);
        let mut expr_type = self.undefined_type;
        if expr_node.is_some() {
            expr_type = self.check_expression_cached(expr_node);
        }
        if self.check_grammar_statement_in_ambient_context(node) {
            return;
        }
        let container = get_containing_function_or_class_static_block(self.ast, node);
        if container.is_some() && is_class_static_block_declaration(self.ast, container) {
            self.grammar_error_on_first_token(
                node,
                diag::A_return_statement_cannot_be_used_inside_a_class_static_block,
                args![],
            );
            return;
        }
        if container.is_nil() {
            self.grammar_error_on_first_token(
                node,
                diag::A_return_statement_can_only_be_used_within_a_function_body,
                args![],
            );
            return;
        }
        let signature = self.get_signature_from_declaration(container);
        let return_type = self.get_return_type_of_signature(signature);
        let function_flags = get_function_flags(self.ast, container);
        if self.strict_null_checks
            || expr_node.is_some()
            || self.ty(return_type).flags.intersects(TypeFlags::NEVER)
        {
            if is_set_accessor_declaration(self.ast, container) {
                if expr_node.is_some() {
                    self.error(node, diag::Setters_cannot_return_a_value, args![]);
                }
            } else if is_constructor_declaration(self.ast, container) {
                if expr_node.is_some()
                    && !self.check_type_assignable_to_and_optionally_elaborate(
                        expr_type,
                        return_type,
                        node,
                        expr_node,
                        None,
                        None,
                    )
                {
                    self.error(
                        node,
                        diag::Return_type_of_constructor_signature_must_be_assignable_to_the_instance_type_of_the_class,
                        args![],
                    );
                }
            } else if self.get_return_type_from_annotation(container).is_some() {
                let unwrapped = self.unwrap_return_type(return_type, function_flags);
                let unwrapped_return_type = or_else_type(unwrapped, return_type);
                self.check_return_expression(
                    container,
                    unwrapped_return_type,
                    node,
                    node.expression(self.ast),
                    expr_type,
                    false,
                );
            }
        } else if !is_constructor_declaration(self.ast, container)
            && self.compiler_options.no_implicit_returns.is_true()
            && !self.is_unwrapped_return_type_undefined_void_or_any(container, return_type)
        {
            // The function has a return type, but the return statement doesn't have an expression.
            self.error(node, diag::Not_all_code_paths_return_a_value, args![]);
        }
    }

    // When checking an arrow expression such as `(x) => exp`, then `node` is the expression `exp`.
    // Otherwise, `node` is a return statement.
    // Go: checker/checker.go:4184 checkReturnExpression
    pub fn check_return_expression(
        &mut self,
        container: Node,
        unwrapped_return_type: TypeId,
        node: Node,
        expr: Node,
        expr_type: TypeId,
        in_conditional_expression: bool,
    ) {
        let mut unwrapped_expr_type = expr_type;
        let function_flags = get_function_flags(self.ast, container);
        if expr.is_some() {
            let unwrapped_expr = skip_parentheses(self.ast, expr);
            if is_conditional_expression(self.ast, unwrapped_expr) {
                let when_true = unwrapped_expr.when_true(self.ast);
                let when_false = unwrapped_expr.when_false(self.ast);
                let when_true_type =
                    self.check_returned_branch(when_true, in_conditional_expression);
                self.check_return_expression(
                    container,
                    unwrapped_return_type,
                    node,
                    when_true,
                    when_true_type,
                    true, /*inConditionalExpression*/
                );
                let when_false_type =
                    self.check_returned_branch(when_false, in_conditional_expression);
                self.check_return_expression(
                    container,
                    unwrapped_return_type,
                    node,
                    when_false,
                    when_false_type,
                    true, /*inConditionalExpression*/
                );
                if !in_conditional_expression {
                    self.returned_branches = None;
                }
                return;
            }
        }
        let in_return_statement = node.kind(self.ast) == SyntaxKind::ReturnStatement;
        if function_flags.intersects(FunctionFlags::ASYNC) {
            unwrapped_expr_type = self.check_awaited_type(
                expr_type,
                false, /*withAlias*/
                node,
                diag::The_return_type_of_an_async_function_must_either_be_a_valid_promise_or_must_not_contain_a_callable_then_member,
            );
        }
        let mut effective_expr = expr; // The effective expression for diagnostics purposes.
        if expr.is_some() {
            effective_expr = self.get_effective_check_node(expr);
        }
        let error_node = if in_return_statement && !in_conditional_expression {
            node
        } else {
            effective_expr
        };
        self.check_type_assignable_to_and_optionally_elaborate(
            unwrapped_expr_type,
            unwrapped_return_type,
            error_node,
            effective_expr,
            None,
            None,
        );
    }

    /// The type of `branch` of a returned conditional expression. Go checks it
    /// (`checkReturnExpression`), and with it each conditional expression within
    /// it, whose branches it then checks in the same way: the square of a chain's
    /// length, and each of its tests reads a variable through those before it.
    /// Here the types of the `inner` ones are those that the check of the
    /// outermost one's branch has just found (HRD-002, D-2113).
    fn check_returned_branch(&mut self, branch: Node, inner: bool) -> TypeId {
        if inner {
            let found = self
                .returned_branches
                .as_ref()
                .and_then(|found| found.get(&branch));
            return match found {
                Some(&t) => t,
                None => self.check_expression(branch),
            };
        }
        // (Left in place for the inner ones, which are checked next.)
        self.returned_branches = Some(FxHashMap::default());
        self.check_expression(branch)
    }

    // Go: checker/checker.go:4209 checkWithStatement
    pub fn check_with_statement(&mut self, node: Node) {
        if !self.check_grammar_statement_in_ambient_context(node) {
            if node.flags(self.ast).intersects(NodeFlags::AWAIT_CONTEXT) {
                self.grammar_error_on_first_token(
                    node,
                    diag::X_with_statements_are_not_allowed_in_an_async_function_block,
                    args![],
                );
            }
        }
        self.check_expression(node.expression(self.ast));
        let source_file = get_source_file_of_node(self.ast, node);
        if !self.has_parse_diagnostics(source_file) {
            let start = skip_trivia(&source_file_text(self.ast, source_file), node.pos(self.ast));
            let end = node.statement(self.ast).pos(self.ast);
            self.grammar_error_at_pos(
                source_file,
                start,
                end - start,
                diag::The_with_statement_is_not_supported_All_symbols_in_a_with_block_will_have_type_any,
                args![],
            );
        }
    }

    // Go: checker/checker.go:4224 checkSwitchStatement
    pub fn check_switch_statement(&mut self, node: Node) {
        // Grammar checking
        self.check_grammar_statement_in_ambient_context(node);
        let mut first_default_clause = Node::NIL;
        let mut has_duplicate_default_clause = false;
        let expression_type = self.check_expression(node.expression(self.ast));
        let case_block = node.case_block(self.ast);
        for clause in case_block.clauses(self.ast).nodes(self.ast) {
            // Grammar check for duplicate default clauses, skip if we already report duplicate default clause
            if is_default_clause(self.ast, clause) && !has_duplicate_default_clause {
                if first_default_clause.is_nil() {
                    first_default_clause = clause;
                } else {
                    self.grammar_error_on_node(
                        clause,
                        diag::A_default_clause_cannot_appear_more_than_once_in_a_switch_statement,
                        args![],
                    );
                    has_duplicate_default_clause = true;
                }
            }
            if is_case_clause(self.ast, clause) {
                let case_type = self.check_expression(clause.expression(self.ast));
                if !self.is_type_equality_comparable_to(expression_type, case_type) {
                    // expressionType is not comparable to caseType, try the reversed check and report errors if it fails
                    self.check_type_comparable_to(
                        case_type,
                        expression_type,
                        clause.expression(self.ast),
                        None, /*headMessage*/
                    );
                } else {
                    // SUBMILLI INTERVENTION (O-29): in `submilli` mode, a
                    // case the pin accepts is checked again by the strict
                    // comparability (row `primitive-weak-comparability`,
                    // `strict_check_comparison`, D-935); Go:
                    // checker/checker.go:checkSwitchStatement.
                    self.strict_check_comparison(crate::checker::profile::Comparison::Case {
                        expression: expression_type,
                        case: case_type,
                        node: clause.expression(self.ast),
                    });
                }
            }
            self.check_source_elements(clause.statements(self.ast));
            if self
                .compiler_options
                .no_fallthrough_cases_in_switch
                .is_true()
            {
                let flow_node = clause.fallthrough_flow_node(self.ast);
                if flow_node.is_some() && self.is_reachable_flow_node(flow_node) {
                    self.error(clause, diag::Fallthrough_case_in_switch, args![]);
                }
            }
        }
        if case_block.locals(self.ast).is_some() {
            self.register_for_unused_identifiers_check(case_block);
        }
    }

    // Go: checker/checker.go:4260 checkLabeledStatement
    pub fn check_labeled_statement(&mut self, node: Node) {
        let label_node = node.label(self.ast);
        let label_text = label_node.text(self.ast);
        if !self.check_grammar_statement_in_ambient_context(node) {
            let mut current = node.parent(self.ast);
            while current.is_some() && !is_function_like(self.ast, current) {
                if is_labeled_statement(self.ast, current)
                    && current.label(self.ast).text(self.ast) == label_text
                {
                    self.grammar_error_on_node(
                        label_node,
                        diag::Duplicate_label_0,
                        args![label_text],
                    );
                    break;
                }
                current = current.parent(self.ast);
            }
        }
        if label_node
            .flags(self.ast)
            .intersects(NodeFlags::UNREACHABLE)
            && self.compiler_options.allow_unused_labels != Tristate::True
        {
            let is_error = self.compiler_options.allow_unused_labels == Tristate::False;
            self.error_or_suggestion(is_error, label_node, diag::Unused_label, args![]);
        }
        self.check_source_element(node.statement(self.ast));
    }

    // Go: checker/checker.go:4278 checkThrowStatement
    pub fn check_throw_statement(&mut self, node: Node) {
        let throw_expr = node.expression(self.ast);
        if !self.check_grammar_statement_in_ambient_context(node) {
            if is_identifier(self.ast, throw_expr) && throw_expr.text(self.ast).is_empty() {
                self.grammar_error_at_pos(
                    node,
                    throw_expr.pos(self.ast),
                    0, /*length*/
                    diag::Line_break_not_permitted_here,
                    args![],
                );
            }
        }
        self.check_expression(throw_expr);
    }

    // Go: checker/checker.go:4288 checkTryStatement
    pub fn check_try_statement(&mut self, node: Node) {
        self.check_grammar_statement_in_ambient_context(node);
        self.check_block(node.try_block(self.ast));
        let catch_clause = node.catch_clause(self.ast);
        if catch_clause.is_some() {
            self.check_catch_clause(catch_clause);
            // SUBMILLI INTERVENTION (O-96): the later catch clauses of
            // `submilli` mode's grammar (none in `pin` mode), each checked
            // as the first; Go: checker/checker.go:checkTryStatement
            for clause in node.later_catch_clauses(self.ast).nodes(self.ast) {
                self.check_catch_clause(clause);
            }
        }
        let finally_block = node.finally_block(self.ast);
        if finally_block.is_some() {
            self.check_block(finally_block);
        }
    }

    // Go: checker/checker.go:4300 checkCatchClause
    pub fn check_catch_clause(&mut self, node: Node) {
        let declaration = node.variable_declaration(self.ast);
        if declaration.is_some() {
            self.check_variable_like_declaration(declaration);
            let type_node = declaration.type_(self.ast);
            if type_node.is_some() {
                let t = self.get_type_from_type_node(type_node);
                // SUBMILLI INTERVENTION (O-96): an `Error` class annotation
                // filters the caught errors in `submilli` mode
                // (`hook_catch_clause_class`, row `typed-multi-catch`); Go:
                // checker/checker.go:checkCatchClause
                if t.is_some()
                    && !self.ty(t).flags.intersects(TypeFlags::ANY_OR_UNKNOWN)
                    && !self.hook_catch_clause_class(t)
                {
                    self.grammar_error_on_first_token(
                        type_node,
                        diag::Catch_clause_variable_type_annotation_must_be_any_or_unknown_if_specified,
                        args![],
                    );
                }
            } else if declaration.initializer(self.ast).is_some() {
                self.grammar_error_on_first_token(
                    declaration.initializer(self.ast),
                    diag::Catch_clause_variable_cannot_have_an_initializer,
                    args![],
                );
            } else {
                let block_locals = node.block(self.ast).locals(self.ast);
                if block_locals.is_some() {
                    // PORT: Go ranges over a map (random order); we use insertion order.
                    for (caught_name, _) in self.symbols.entries(node.locals(self.ast)) {
                        let block_local = self.symbols.get(block_locals, &caught_name);
                        if block_local.is_some() {
                            let value_declaration = self.sym(block_local).value_declaration;
                            let flags = self.sym(block_local).flags;
                            if value_declaration.is_some()
                                && flags.intersects(SymbolFlags::BLOCK_SCOPED_VARIABLE)
                            {
                                self.grammar_error_on_node(
                                    value_declaration,
                                    diag::Cannot_redeclare_identifier_0_in_catch_clause,
                                    args![self.ast.names.text(&caught_name)],
                                );
                            }
                        }
                    }
                }
            }
        }
        self.check_block(node.block(self.ast));
    }
}
