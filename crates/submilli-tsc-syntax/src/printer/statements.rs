//! Emits statements.

use crate::prelude::*;

//
// Statements
//

impl<'a> Printer<'a> {
    // Go: printer/printer.go:3371 isEmptyBlock
    pub(crate) fn is_empty_block(&self, block: Node, statements: NodeList) -> bool {
        statements.nodes(self.ast).is_empty()
            && (self.current_source_file.is_nil()
                || range_end_is_on_same_line_as_range_start(
                    self.ast,
                    block.loc(self.ast),
                    block.loc(self.ast),
                    self.current_source_file,
                ))
    }

    // Go: printer/printer.go:3376 emitBlock
    pub(crate) fn emit_block(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.generate_names(node);
        self.emit_token(
            SyntaxKind::OpenBraceToken,
            node.pos(self.ast),
            WriteKind::PUNCTUATION,
            node,
        );

        let format = if !node.multi_line(self.ast)
            && self.is_empty_block(node, node.statement_list(self.ast))
            || self.should_emit_on_single_line(node)
        {
            ListFormat::SINGLE_LINE_BLOCK_STATEMENTS
        } else {
            ListFormat::MULTI_LINE_BLOCK_STATEMENTS
        };
        self.emit_list(
            Printer::emit_statement,
            node,
            node.statement_list(self.ast),
            format,
        );

        self.emit_token_ex(
            SyntaxKind::CloseBraceToken,
            node.statement_list(self.ast).end(self.ast),
            WriteKind::PUNCTUATION,
            node,
            if format.intersects(ListFormat::MULTI_LINE) {
                TokenEmitFlags::INDENT_LEADING_COMMENTS
            } else {
                TokenEmitFlags::NONE
            },
        );
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:3390 emitVariableStatement
    pub(crate) fn emit_variable_statement(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_modifier_list(
            node,
            node.modifiers(self.ast),
            false, /*allowDecorators*/
        );
        self.emit_variable_declaration_list(node.declaration_list(self.ast));
        self.write_trailing_semicolon();
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:3398 emitEmptyStatement
    pub(crate) fn emit_empty_statement(&mut self, node: Node, is_embedded_statement: bool) {
        let state = self.enter_node(node);

        // While most trailing semicolons are possibly insignificant, an embedded "empty"
        // statement is significant and cannot be elided by a trailing-semicolon-omitting writer.
        if is_embedded_statement {
            self.write_punctuation(";");
        } else {
            self.write_trailing_semicolon();
        }
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:3411 emitExpressionStatement
    pub(crate) fn emit_expression_statement(&mut self, node: Node) {
        let state = self.enter_node(node);

        if self.current_source_file.is_some()
            && source_file_script_kind(self.ast, self.current_source_file) == ScriptKind::JSON
        {
            // !!! In strada, this was handled by an undefined parenthesizerRule, so this is a hack.
            self.emit_expression(node.expression(self.ast), OperatorPrecedence::COMMA);
        } else if is_immediately_invoked_function_expression_or_arrow_function(
            self.ast,
            node.expression(self.ast),
        ) {
            // For IIFEs, parenthesize just the callee (not the whole call), matching TypeScript's
            // parenthesizeExpressionOfExpressionStatement which wraps the function/arrow in parens:
            //   (function() { })()  -- not (function() { }())
            self.emit_iife_with_parenthesized_callee(node.expression(self.ast));
        } else {
            match get_leftmost_expression(
                self.ast,
                node.expression(self.ast),
                false, /*stopAtCallExpression*/
            )
            .kind(self.ast)
            {
                SyntaxKind::FunctionExpression | SyntaxKind::ObjectLiteralExpression => {
                    self.emit_expression(
                        node.expression(self.ast),
                        OperatorPrecedence::PARENTHESES,
                    );
                }
                _ => self.emit_expression(node.expression(self.ast), OperatorPrecedence::COMMA),
            }
        }

        // Emit semicolon in non json files
        // or if json file that created synthesized expression(eg.define expression statement when --out and amd code generation)
        if self.current_source_file.is_nil()
            || source_file_script_kind(self.ast, self.current_source_file) != ScriptKind::JSON
            || node_is_synthesized(self.ast, node.expression(self.ast))
        {
            self.write_trailing_semicolon();
        }

        self.exit_node(node, state);
    }

    // emitIIFEWithParenthesizedCallee emits a call expression that is an IIFE,
    // wrapping just the callee in parens rather than the entire call expression.
    // This matches TypeScript's parenthesizeExpressionOfExpressionStatement behavior:
    //
    //	(function() { })()   -- parens around callee only
    //
    // instead of:
    //
    //	(function() { }())   -- parens around entire call
    // Go: printer/printer.go:3451 emitIIFEWithParenthesizedCallee
    pub(crate) fn emit_iife_with_parenthesized_callee(&mut self, node: Node) {
        // Walk through PartiallyEmittedExpression wrappers to find the call
        let call = skip_partially_emitted_expressions(self.ast, node);
        // PORT: Go `.AsCallExpression()` panics on other kinds.
        debug_assert!(call.kind(self.ast) == SyntaxKind::CallExpression);
        let state = self.enter_node(call);
        // Emit the callee wrapped in parens
        self.write_punctuation("(");
        self.emit_expression(call.expression(self.ast), OperatorPrecedence::LOWEST);
        self.write_punctuation(")");
        self.emit_token_node(call.question_dot_token(self.ast));
        self.emit_type_arguments(call, call.type_argument_list(self.ast));
        self.emit_list(
            Printer::emit_argument,
            call,
            call.argument_list(self.ast),
            ListFormat::CALL_EXPRESSION_ARGUMENTS,
        );
        self.exit_node(call, state);
    }

    // Go: printer/printer.go:3465 emitIfStatement
    pub(crate) fn emit_if_statement(&mut self, node: Node) {
        let state = self.enter_node(node);
        let pos = self.emit_token(
            SyntaxKind::IfKeyword,
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        self.emit_token(
            SyntaxKind::OpenParenToken,
            pos,
            WriteKind::PUNCTUATION,
            node,
        );
        self.emit_expression(node.expression(self.ast), OperatorPrecedence::LOWEST);
        self.emit_token(
            SyntaxKind::CloseParenToken,
            node.expression(self.ast).end(self.ast),
            WriteKind::PUNCTUATION,
            node,
        );
        self.emit_embedded_statement(node, node.then_statement(self.ast));
        if node.else_statement(self.ast).is_some() {
            self.write_line_or_space(
                node,
                node.then_statement(self.ast),
                node.else_statement(self.ast),
            );
            self.emit_token(
                SyntaxKind::ElseKeyword,
                node.then_statement(self.ast).end(self.ast),
                WriteKind::KEYWORD,
                node,
            );
            if node.else_statement(self.ast).kind(self.ast) == SyntaxKind::IfStatement {
                self.write_space();
                self.emit_if_statement(node.else_statement(self.ast));
            } else {
                self.emit_embedded_statement(node, node.else_statement(self.ast));
            }
        }
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:3486 emitWhileClause
    pub(crate) fn emit_while_clause(&mut self, node: Node, expression: Node, start_pos: i32) {
        let pos = self.emit_token(
            SyntaxKind::WhileKeyword,
            start_pos,
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        self.emit_token(
            SyntaxKind::OpenParenToken,
            pos,
            WriteKind::PUNCTUATION,
            node,
        );
        self.emit_expression(expression, OperatorPrecedence::LOWEST);
        self.emit_token(
            SyntaxKind::CloseParenToken,
            expression.end(self.ast),
            WriteKind::PUNCTUATION,
            node,
        );
    }

    // Go: printer/printer.go:3494 emitDoStatement
    pub(crate) fn emit_do_statement(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_token(
            SyntaxKind::DoKeyword,
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.emit_embedded_statement(node, node.statement(self.ast));
        if is_block(self.ast, node.statement(self.ast)) && !self.options.preserve_source_newlines {
            self.write_space();
        } else {
            self.write_line_or_space(node, node.statement(self.ast), node.expression(self.ast));
        }

        self.emit_while_clause(
            node,
            node.expression(self.ast),
            node.statement(self.ast).end(self.ast),
        );
        self.write_trailing_semicolon();
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:3509 emitWhileStatement
    pub(crate) fn emit_while_statement(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_while_clause(node, node.expression(self.ast), node.pos(self.ast));
        self.emit_embedded_statement(node, node.statement(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:3516 emitForInitializer
    pub(crate) fn emit_for_initializer(&mut self, node: Node) {
        if node.kind(self.ast) == SyntaxKind::VariableDeclarationList {
            self.emit_variable_declaration_list(node);
        } else {
            self.emit_expression(node, OperatorPrecedence::LOWEST);
        }
    }

    // Go: printer/printer.go:3524 emitForStatement
    pub(crate) fn emit_for_statement(&mut self, node: Node) {
        let state = self.enter_node(node);
        let mut pos = self.emit_token(
            SyntaxKind::ForKeyword,
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        pos = self.emit_token(
            SyntaxKind::OpenParenToken,
            pos,
            WriteKind::PUNCTUATION,
            node,
        );
        if node.initializer(self.ast).is_some() {
            self.emit_for_initializer(node.initializer(self.ast));
            pos = node.initializer(self.ast).end(self.ast);
        }
        pos = self.emit_token(
            SyntaxKind::SemicolonToken,
            pos,
            WriteKind::PUNCTUATION,
            node,
        );
        if node.condition(self.ast).is_some() {
            self.write_space();
            self.emit_expression(node.condition(self.ast), OperatorPrecedence::LOWEST);
            pos = node.condition(self.ast).end(self.ast);
        }
        pos = self.emit_token(
            SyntaxKind::SemicolonToken,
            pos,
            WriteKind::PUNCTUATION,
            node,
        );
        if node.incrementor(self.ast).is_some() {
            self.write_space();
            self.emit_expression(node.incrementor(self.ast), OperatorPrecedence::LOWEST);
            pos = node.incrementor(self.ast).end(self.ast);
        }
        self.emit_token(
            SyntaxKind::CloseParenToken,
            pos,
            WriteKind::PUNCTUATION,
            node,
        );
        self.emit_embedded_statement(node, node.statement(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:3550 emitForInStatement
    pub(crate) fn emit_for_in_statement(&mut self, node: Node) {
        let state = self.enter_node(node);
        let pos = self.emit_token(
            SyntaxKind::ForKeyword,
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        self.emit_token(
            SyntaxKind::OpenParenToken,
            pos,
            WriteKind::PUNCTUATION,
            node,
        );
        self.emit_for_initializer(node.initializer(self.ast));
        self.write_space();
        self.emit_token(
            SyntaxKind::InKeyword,
            node.initializer(self.ast).end(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        self.emit_expression(node.expression(self.ast), OperatorPrecedence::LOWEST);
        self.emit_token(
            SyntaxKind::CloseParenToken,
            node.expression(self.ast).end(self.ast),
            WriteKind::PUNCTUATION,
            node,
        );
        self.emit_embedded_statement(node, node.statement(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:3565 emitForOfStatement
    pub(crate) fn emit_for_of_statement(&mut self, node: Node) {
        let state = self.enter_node(node);
        let open_paren_pos = self.emit_token(
            SyntaxKind::ForKeyword,
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        if node.await_modifier(self.ast).is_some() {
            self.emit_keyword_node(node.await_modifier(self.ast));
            self.write_space();
        }
        self.emit_token(
            SyntaxKind::OpenParenToken,
            open_paren_pos,
            WriteKind::PUNCTUATION,
            node,
        );
        self.emit_for_initializer(node.initializer(self.ast));
        self.write_space();
        self.emit_token(
            SyntaxKind::OfKeyword,
            node.initializer(self.ast).end(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        self.emit_expression(node.expression(self.ast), OperatorPrecedence::LOWEST);
        self.emit_token(
            SyntaxKind::CloseParenToken,
            node.expression(self.ast).end(self.ast),
            WriteKind::PUNCTUATION,
            node,
        );
        self.emit_embedded_statement(node, node.statement(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:3584 emitContinueStatement
    pub(crate) fn emit_continue_statement(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_token(
            SyntaxKind::ContinueKeyword,
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        if node.label(self.ast).is_some() {
            self.write_space();
            self.emit_label_identifier(node.label(self.ast));
        }
        self.write_trailing_semicolon();
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:3595 emitBreakStatement
    pub(crate) fn emit_break_statement(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_token(
            SyntaxKind::BreakKeyword,
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        if node.label(self.ast).is_some() {
            self.write_space();
            self.emit_label_identifier(node.label(self.ast));
        }
        self.write_trailing_semicolon();
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:3606 emitReturnStatement
    pub(crate) fn emit_return_statement(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_token(
            SyntaxKind::ReturnKeyword,
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        if node.expression(self.ast).is_some() {
            self.write_space();
            self.emit_expression_no_asi(node.expression(self.ast), OperatorPrecedence::LOWEST);
        }
        self.write_trailing_semicolon();
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:3617 emitWithStatement
    pub(crate) fn emit_with_statement(&mut self, node: Node) {
        let state = self.enter_node(node);
        let pos = self.emit_token(
            SyntaxKind::WithKeyword,
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        self.emit_token(
            SyntaxKind::OpenParenToken,
            pos,
            WriteKind::PUNCTUATION,
            node,
        );
        self.emit_expression(node.expression(self.ast), OperatorPrecedence::LOWEST);
        self.emit_token(
            SyntaxKind::CloseParenToken,
            node.expression(self.ast).end(self.ast),
            WriteKind::PUNCTUATION,
            node,
        );
        self.emit_embedded_statement(node, node.statement(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:3628 emitSwitchStatement
    pub(crate) fn emit_switch_statement(&mut self, node: Node) {
        let state = self.enter_node(node);
        let pos = self.emit_token(
            SyntaxKind::SwitchKeyword,
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        self.emit_token(
            SyntaxKind::OpenParenToken,
            pos,
            WriteKind::PUNCTUATION,
            node,
        );
        self.emit_expression(node.expression(self.ast), OperatorPrecedence::LOWEST);
        self.emit_token(
            SyntaxKind::CloseParenToken,
            node.expression(self.ast).end(self.ast),
            WriteKind::PUNCTUATION,
            node,
        );
        self.write_space();
        self.emit_case_block(node.case_block(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:3640 emitLabeledStatement
    pub(crate) fn emit_labeled_statement(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_label_identifier(node.label(self.ast));
        self.emit_token(
            SyntaxKind::ColonToken,
            node.label(self.ast).end(self.ast),
            WriteKind::PUNCTUATION,
            node,
        );

        // TODO: use emitEmbeddedStatement rather than writeSpace/emitStatement here after Strada migration as it is
        //       more consistent with similar emit elsewhere. writeSpace/emitStatement is used here to reduce spurious
        //       diffs when testing the Strada migration.

        self.write_space();
        self.emit_statement(node.statement(self.ast));

        self.exit_node(node, state);
    }

    // Go: printer/printer.go:3656 emitThrowStatement
    pub(crate) fn emit_throw_statement(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_token(
            SyntaxKind::ThrowKeyword,
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        self.emit_expression_no_asi(node.expression(self.ast), OperatorPrecedence::LOWEST);
        self.write_trailing_semicolon();
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:3665 emitTryStatement
    pub(crate) fn emit_try_statement(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_token(
            SyntaxKind::TryKeyword,
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        self.emit_block(node.try_block(self.ast));
        // SUBMILLI INTERVENTION (O-96): the later catch clauses are
        // printed after the first, each as it is (none in `pin` mode, where
        // `last_catch_clause` is the first); Go:
        // printer/printer.go:emitTryStatement
        let mut last_catch_clause = node.catch_clause(self.ast);
        if last_catch_clause.is_some() {
            self.write_line_or_space(node, node.try_block(self.ast), last_catch_clause);
            self.emit_catch_clause(last_catch_clause);
            for later in node.later_catch_clauses(self.ast).nodes(self.ast) {
                self.write_line_or_space(node, last_catch_clause, later);
                self.emit_catch_clause(later);
                last_catch_clause = later;
            }
        }
        if node.finally_block(self.ast).is_some() {
            // Go: core.Coalesce(node.CatchClause, node.TryBlock)
            let prev = if last_catch_clause.is_some() {
                last_catch_clause
            } else {
                node.try_block(self.ast)
            };
            self.write_line_or_space(node, prev, node.finally_block(self.ast));
            self.emit_token(
                SyntaxKind::FinallyKeyword,
                prev.end(self.ast),
                WriteKind::KEYWORD,
                node,
            );
            self.write_space();
            self.emit_block(node.finally_block(self.ast));
        }
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:3683 emitDebuggerStatement
    pub(crate) fn emit_debugger_statement(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_token(
            SyntaxKind::DebuggerKeyword,
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.write_trailing_semicolon();
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:3690 emitNotEmittedStatement
    pub(crate) fn emit_not_emitted_statement(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.exit_node(node, state);
    }

    // Go: printer/printer.go:3694 emitNotEmittedTypeElement
    pub(crate) fn emit_not_emitted_type_element(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.exit_node(node, state);
    }
}
