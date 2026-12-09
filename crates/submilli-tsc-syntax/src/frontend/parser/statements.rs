//! Statements, variable declarations and binding patterns.

use crate::frontend::prelude::*;

impl<'a> Parser<'a> {
    // Go: parser.go:1063 parseStatement
    pub fn parse_statement(&mut self) -> Node {
        self.nested(Self::parse_statement_level)
    }

    /// The body of this Go function, one guarded level of the parser's
    /// recursion in (`Parser::nested`, D-070).
    fn parse_statement_level(&mut self) -> Node {
        match self.token {
            SyntaxKind::SemicolonToken => return self.parse_empty_statement(),
            SyntaxKind::OpenBraceToken => {
                return self.parse_block(false /*ignoreMissingOpenBrace*/, None);
            }
            SyntaxKind::VarKeyword => {
                let (pos, jsdoc) = (self.node_pos(), self.jsdoc_scanner_info());
                return self.parse_variable_statement(
                    pos,
                    jsdoc,
                    ModifierList::NIL, /*modifiers*/
                );
            }
            SyntaxKind::LetKeyword => {
                if self.is_let_declaration() {
                    let (pos, jsdoc) = (self.node_pos(), self.jsdoc_scanner_info());
                    return self.parse_variable_statement(
                        pos,
                        jsdoc,
                        ModifierList::NIL, /*modifiers*/
                    );
                }
            }
            SyntaxKind::AwaitKeyword => {
                if self.is_await_using_declaration() {
                    let (pos, jsdoc) = (self.node_pos(), self.jsdoc_scanner_info());
                    return self.parse_variable_statement(
                        pos,
                        jsdoc,
                        ModifierList::NIL, /*modifiers*/
                    );
                }
            }
            SyntaxKind::UsingKeyword => {
                if self.is_using_declaration() {
                    let (pos, jsdoc) = (self.node_pos(), self.jsdoc_scanner_info());
                    return self.parse_variable_statement(
                        pos,
                        jsdoc,
                        ModifierList::NIL, /*modifiers*/
                    );
                }
            }
            SyntaxKind::FunctionKeyword => {
                let (pos, jsdoc) = (self.node_pos(), self.jsdoc_scanner_info());
                return self.parse_function_declaration(
                    pos,
                    jsdoc,
                    ModifierList::NIL, /*modifiers*/
                );
            }
            SyntaxKind::ClassKeyword => {
                let (pos, jsdoc) = (self.node_pos(), self.jsdoc_scanner_info());
                return self.parse_class_declaration(
                    pos,
                    jsdoc,
                    ModifierList::NIL, /*modifiers*/
                );
            }
            SyntaxKind::IfKeyword => return self.parse_if_statement(),
            SyntaxKind::DoKeyword => return self.parse_do_statement(),
            SyntaxKind::WhileKeyword => return self.parse_while_statement(),
            SyntaxKind::ForKeyword => return self.parse_for_or_for_in_or_for_of_statement(),
            SyntaxKind::ContinueKeyword => return self.parse_continue_statement(),
            SyntaxKind::BreakKeyword => return self.parse_break_statement(),
            SyntaxKind::ReturnKeyword => return self.parse_return_statement(),
            SyntaxKind::WithKeyword => return self.parse_with_statement(),
            SyntaxKind::SwitchKeyword => return self.parse_switch_statement(),
            SyntaxKind::ThrowKeyword => return self.parse_throw_statement(),
            SyntaxKind::TryKeyword | SyntaxKind::CatchKeyword | SyntaxKind::FinallyKeyword => {
                return self.parse_try_statement();
            }
            SyntaxKind::DebuggerKeyword => return self.parse_debugger_statement(),
            SyntaxKind::AtToken => return self.parse_declaration(),
            SyntaxKind::AsyncKeyword
            | SyntaxKind::InterfaceKeyword
            | SyntaxKind::TypeKeyword
            | SyntaxKind::ModuleKeyword
            | SyntaxKind::NamespaceKeyword
            | SyntaxKind::DeclareKeyword
            | SyntaxKind::ConstKeyword
            | SyntaxKind::EnumKeyword
            | SyntaxKind::ExportKeyword
            | SyntaxKind::ImportKeyword
            | SyntaxKind::PrivateKeyword
            | SyntaxKind::ProtectedKeyword
            | SyntaxKind::PublicKeyword
            | SyntaxKind::AbstractKeyword
            | SyntaxKind::AccessorKeyword
            | SyntaxKind::StaticKeyword
            | SyntaxKind::ReadonlyKeyword
            | SyntaxKind::GlobalKeyword => {
                if self.is_start_of_declaration() {
                    return self.parse_declaration();
                }
            }
            _ => {}
        }
        self.parse_expression_or_labeled_statement()
    }

    // Go: parser.go:1124 parseDeclaration
    pub fn parse_declaration(&mut self) -> Node {
        // `parseListElement` attempted to get the reused node at this position,
        // but the ambient context flag was not yet set, so the node appeared
        // not reusable in that context.
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        let modifiers = self.parse_modifiers_ex(
            true,  /*allowDecorators*/
            false, /*permitConstAsModifier*/
            false, /*stopOnStartOfClassStaticBlock*/
        );
        let is_ambient = modifiers.is_some()
            && modifiers
                .nodes(self.ast)
                .iter()
                .any(|n| is_declare_modifier(self.ast, n));
        if is_ambient {
            // !!! incremental parsing
            // node := p.tryReuseAmbientDeclaration(pos)
            // if node {
            // 	return node
            // }
            for m in modifiers.nodes(self.ast).iter() {
                set_node_flags(self.ast, m, m.flags(self.ast) | NodeFlags::AMBIENT);
            }
            let save_context_flags = self.context_flags;
            self.set_context_flags(NodeFlags::AMBIENT, true);
            let result = self.parse_declaration_worker(pos, jsdoc, modifiers);
            self.context_flags = save_context_flags;
            result
        } else {
            self.parse_declaration_worker(pos, jsdoc, modifiers)
        }
    }

    // Go: parser.go:1151 parseDeclarationWorker
    pub fn parse_declaration_worker(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
    ) -> Node {
        match self.token {
            SyntaxKind::VarKeyword
            | SyntaxKind::LetKeyword
            | SyntaxKind::ConstKeyword
            | SyntaxKind::UsingKeyword => {
                return self.parse_variable_statement(pos, jsdoc, modifiers);
            }
            SyntaxKind::AwaitKeyword => {
                if self.is_await_using_declaration() {
                    return self.parse_variable_statement(pos, jsdoc, modifiers);
                }
            }
            SyntaxKind::FunctionKeyword => {
                return self.parse_function_declaration(pos, jsdoc, modifiers);
            }
            SyntaxKind::ClassKeyword => return self.parse_class_declaration(pos, jsdoc, modifiers),
            SyntaxKind::InterfaceKeyword => {
                return self.parse_interface_declaration(pos, jsdoc, modifiers);
            }
            SyntaxKind::TypeKeyword => {
                return self.parse_type_alias_declaration(pos, jsdoc, modifiers);
            }
            SyntaxKind::EnumKeyword => return self.parse_enum_declaration(pos, jsdoc, modifiers),
            SyntaxKind::GlobalKeyword
            | SyntaxKind::ModuleKeyword
            | SyntaxKind::NamespaceKeyword => {
                return self.parse_module_declaration(pos, jsdoc, modifiers);
            }
            SyntaxKind::ImportKeyword => {
                return self
                    .parse_import_declaration_or_import_equals_declaration(pos, jsdoc, modifiers);
            }
            SyntaxKind::ExportKeyword => {
                self.next_token();
                return match self.token {
                    SyntaxKind::DefaultKeyword | SyntaxKind::EqualsToken => {
                        self.parse_export_assignment(pos, jsdoc, modifiers)
                    }
                    SyntaxKind::AsKeyword => {
                        self.parse_namespace_export_declaration(pos, jsdoc, modifiers)
                    }
                    _ => self.parse_export_declaration(pos, jsdoc, modifiers),
                };
            }
            _ => {}
        }
        if modifiers.is_some() {
            // We reached this point because we encountered decorators and/or modifiers and assumed a declaration
            // would follow. For recovery and error reporting purposes, return an incomplete declaration.
            let at = self.node_pos();
            self.parse_error_at(at, at, diag::Declaration_expected, args![]);
            let missing = self.factory.new_missing_declaration(modifiers);
            return self.finish_node(missing, pos);
        }
        // Go panics: `is_start_of_declaration` led here.
        self.fail("Unhandled case in parseDeclarationWorker");
        let missing = self.factory.new_missing_declaration(modifiers);
        self.finish_node(missing, pos)
    }

    // Go: parser.go:1197 isLetDeclaration
    pub fn is_let_declaration(&mut self) -> bool {
        // In ES6 'let' always starts a lexical declaration if followed by an identifier or {
        // or [.
        self.look_ahead(Parser::next_token_is_binding_identifier_or_start_of_destructuring)
    }

    // Go: parser.go:1203 nextTokenIsBindingIdentifierOrStartOfDestructuring
    pub fn next_token_is_binding_identifier_or_start_of_destructuring(&mut self) -> bool {
        self.next_token();
        self.is_binding_identifier()
            || self.token == SyntaxKind::OpenBraceToken
            || self.token == SyntaxKind::OpenBracketToken
    }

    // Go: parser.go:1208 parseBlock
    pub fn parse_block(
        &mut self,
        ignore_missing_open_brace: bool,
        diagnostic_message: Option<&'static crate::diagnostics::Message>,
    ) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        let open_brace_position = self.scanner.token_start();
        let open_brace_parsed = self.parse_expected_with_diagnostic(
            SyntaxKind::OpenBraceToken,
            diagnostic_message,
            true, /*shouldAdvance*/
        );
        let mut multiline = false;
        if open_brace_parsed || ignore_missing_open_brace {
            multiline = self.has_preceding_line_break();
            let statements =
                self.parse_list(ParsingContext::BlockStatements, Parser::parse_statement);
            self.parse_expected_matching_brackets(
                SyntaxKind::OpenBraceToken,
                SyntaxKind::CloseBraceToken,
                open_brace_parsed,
                open_brace_position,
            );
            let block = self.factory.new_block(statements, multiline);
            let result = self.finish_node(block, pos);
            self.with_js_doc(result, jsdoc);
            if self.token == SyntaxKind::EqualsToken {
                self.parse_error_at_current_token(diag::Declaration_or_statement_expected_This_follows_a_block_of_statements_so_if_you_intended_to_write_a_destructuring_assignment_you_might_need_to_wrap_the_whole_assignment_in_parentheses, args![]);
                self.next_token();
            }
            return result;
        }
        let missing = self.create_missing_list();
        let block = self.factory.new_block(missing, multiline);
        let result = self.finish_node(block, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser.go:1231 parseEmptyStatement
    pub fn parse_empty_statement(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        self.parse_expected(SyntaxKind::SemicolonToken);
        let statement = self.factory.new_empty_statement();
        let result = self.finish_node(statement, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser.go:1240 parseIfStatement
    pub fn parse_if_statement(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        self.parse_expected(SyntaxKind::IfKeyword);
        let open_paren_position = self.scanner.token_start();
        let open_paren_parsed = self.parse_expected(SyntaxKind::OpenParenToken);
        let expression = self.parse_expression_allow_in();
        self.parse_expected_matching_brackets(
            SyntaxKind::OpenParenToken,
            SyntaxKind::CloseParenToken,
            open_paren_parsed,
            open_paren_position,
        );
        let then_statement = self.parse_statement();
        let mut else_statement = Node::NIL;
        if self.parse_optional(SyntaxKind::ElseKeyword) {
            else_statement = self.parse_statement();
        }
        let statement = self
            .factory
            .new_if_statement(expression, then_statement, else_statement);
        let result = self.finish_node(statement, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser.go:1258 parseDoStatement
    pub fn parse_do_statement(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        self.parse_expected(SyntaxKind::DoKeyword);
        let statement = self.parse_statement();
        self.parse_expected(SyntaxKind::WhileKeyword);
        let open_paren_position = self.scanner.token_start();
        let open_paren_parsed = self.parse_expected(SyntaxKind::OpenParenToken);
        let expression = self.parse_expression_allow_in();
        self.parse_expected_matching_brackets(
            SyntaxKind::OpenParenToken,
            SyntaxKind::CloseParenToken,
            open_paren_parsed,
            open_paren_position,
        );
        // From: https://mail.mozilla.org/pipermail/es-discuss/2011-August/016188.html
        // 157 min --- All allen at wirfs-brock.com CONF --- "do{;}while(false)false" prohibited in
        // spec but allowed in consensus reality. Approved -- this is the de-facto standard whereby
        //  do;while(0)x will have a semicolon inserted before x.
        self.parse_optional(SyntaxKind::SemicolonToken);
        let node = self.factory.new_do_statement(statement, expression);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser.go:1278 parseWhileStatement
    pub fn parse_while_statement(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        self.parse_expected(SyntaxKind::WhileKeyword);
        let open_paren_position = self.scanner.token_start();
        let open_paren_parsed = self.parse_expected(SyntaxKind::OpenParenToken);
        let expression = self.parse_expression_allow_in();
        self.parse_expected_matching_brackets(
            SyntaxKind::OpenParenToken,
            SyntaxKind::CloseParenToken,
            open_paren_parsed,
            open_paren_position,
        );
        let statement = self.parse_statement();
        let node = self.factory.new_while_statement(expression, statement);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser.go:1292 parseForOrForInOrForOfStatement
    pub fn parse_for_or_for_in_or_for_of_statement(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        self.parse_expected(SyntaxKind::ForKeyword);
        let await_token = self.parse_optional_token(SyntaxKind::AwaitKeyword);
        self.parse_expected(SyntaxKind::OpenParenToken);
        let mut initializer = Node::NIL;
        if self.token != SyntaxKind::SemicolonToken {
            if self.token == SyntaxKind::VarKeyword
                || self.token == SyntaxKind::LetKeyword
                || self.token == SyntaxKind::ConstKeyword
                || self.token == SyntaxKind::UsingKeyword
                    && self.look_ahead(Parser::next_token_is_binding_identifier_or_start_of_destructuring_on_same_line_disallow_of)
                // this one is meant to allow of
                || self.token == SyntaxKind::AwaitKeyword
                    && self.look_ahead(Parser::next_is_using_keyword_then_binding_identifier_or_start_of_object_destructuring_on_same_line)
            {
                initializer = self.parse_variable_declaration_list(true /*inForStatementInitializer*/);
            } else {
                initializer = self.do_in_context(NodeFlags::DISALLOW_IN_CONTEXT, true, Parser::parse_expression);
            }
        }
        let result;
        if await_token.is_some() && self.parse_expected(SyntaxKind::OfKeyword)
            || await_token.is_nil() && self.parse_optional(SyntaxKind::OfKeyword)
        {
            let expression = self.do_in_context(
                NodeFlags::DISALLOW_IN_CONTEXT,
                false,
                Parser::parse_assignment_expression_or_higher,
            );
            self.parse_expected(SyntaxKind::CloseParenToken);
            let statement = self.parse_statement();
            result = self.factory.new_for_in_or_of_statement(
                SyntaxKind::ForOfStatement,
                await_token,
                initializer,
                expression,
                statement,
            );
        } else if self.parse_optional(SyntaxKind::InKeyword) {
            let expression = self.parse_expression_allow_in();
            self.parse_expected(SyntaxKind::CloseParenToken);
            let statement = self.parse_statement();
            result = self.factory.new_for_in_or_of_statement(
                SyntaxKind::ForInStatement,
                Node::NIL, /*awaitToken*/
                initializer,
                expression,
                statement,
            );
        } else {
            self.parse_expected(SyntaxKind::SemicolonToken);
            let mut condition = Node::NIL;
            if self.token != SyntaxKind::SemicolonToken && self.token != SyntaxKind::CloseParenToken
            {
                condition = self.parse_expression_allow_in();
            }
            self.parse_expected(SyntaxKind::SemicolonToken);
            let mut incrementor = Node::NIL;
            if self.token != SyntaxKind::CloseParenToken {
                incrementor = self.parse_expression_allow_in();
            }
            self.parse_expected(SyntaxKind::CloseParenToken);
            let statement = self.parse_statement();
            result = self
                .factory
                .new_for_statement(initializer, condition, incrementor, statement);
        }
        let result = self.finish_node(result, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser.go:1338 parseBreakStatement
    pub fn parse_break_statement(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        self.parse_expected(SyntaxKind::BreakKeyword);
        let label = self.parse_identifier_unless_at_semicolon();
        self.parse_semicolon();
        let node = self.factory.new_break_statement(label);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser.go:1349 parseContinueStatement
    pub fn parse_continue_statement(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        self.parse_expected(SyntaxKind::ContinueKeyword);
        let label = self.parse_identifier_unless_at_semicolon();
        self.parse_semicolon();
        let node = self.factory.new_continue_statement(label);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser.go:1360 parseIdentifierUnlessAtSemicolon
    pub fn parse_identifier_unless_at_semicolon(&mut self) -> Node {
        if !self.can_parse_semicolon() {
            return self.parse_identifier();
        }
        Node::NIL
    }

    // Go: parser.go:1367 parseReturnStatement
    pub fn parse_return_statement(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        self.parse_expected(SyntaxKind::ReturnKeyword);
        let mut expression = Node::NIL;
        if !self.can_parse_semicolon() {
            expression = self.parse_expression_allow_in();
        }
        self.parse_semicolon();
        let node = self.factory.new_return_statement(expression);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser.go:1381 parseWithStatement
    pub fn parse_with_statement(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        self.parse_expected(SyntaxKind::WithKeyword);
        let open_paren_position = self.scanner.token_start();
        let open_paren_parsed = self.parse_expected(SyntaxKind::OpenParenToken);
        let expression = self.parse_expression_allow_in();
        self.parse_expected_matching_brackets(
            SyntaxKind::OpenParenToken,
            SyntaxKind::CloseParenToken,
            open_paren_parsed,
            open_paren_position,
        );
        let statement =
            self.do_in_context(NodeFlags::IN_WITH_STATEMENT, true, Parser::parse_statement);
        let node = self.factory.new_with_statement(expression, statement);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser.go:1395 parseCaseClause
    pub fn parse_case_clause(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        self.parse_expected(SyntaxKind::CaseKeyword);
        let expression = self.parse_expression_allow_in();
        self.parse_expected(SyntaxKind::ColonToken);
        let statements = self.parse_list(
            ParsingContext::SwitchClauseStatements,
            Parser::parse_statement,
        );
        let node =
            self.factory
                .new_case_or_default_clause(SyntaxKind::CaseClause, expression, statements);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }
    // Go: parser/parser.go:1407 parseDefaultClause
    pub fn parse_default_clause(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        self.parse_expected(SyntaxKind::DefaultKeyword);
        self.parse_expected(SyntaxKind::ColonToken);
        let statements = self.parse_list(
            ParsingContext::SwitchClauseStatements,
            Parser::parse_statement,
        );
        let node = self.factory.new_case_or_default_clause(
            SyntaxKind::DefaultClause,
            Node::NIL, /*expression*/
            statements,
        );
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:1418 parseCaseOrDefaultClause
    pub fn parse_case_or_default_clause(&mut self) -> Node {
        if self.token == SyntaxKind::CaseKeyword {
            return self.parse_case_clause();
        }
        self.parse_default_clause()
    }

    // Go: parser/parser.go:1425 parseCaseBlock
    pub fn parse_case_block(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        self.parse_expected(SyntaxKind::OpenBraceToken);
        let clauses = self.parse_list(
            ParsingContext::SwitchClauses,
            Parser::parse_case_or_default_clause,
        );
        self.parse_expected(SyntaxKind::CloseBraceToken);
        let node = self.factory.new_case_block(clauses);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:1436 parseSwitchStatement
    pub fn parse_switch_statement(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        self.parse_expected(SyntaxKind::SwitchKeyword);
        self.parse_expected(SyntaxKind::OpenParenToken);
        let expression = self.parse_expression_allow_in();
        self.parse_expected(SyntaxKind::CloseParenToken);
        let case_block = self.parse_case_block();
        let node = self.factory.new_switch_statement(expression, case_block);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:1449 parseThrowStatement
    pub fn parse_throw_statement(&mut self) -> Node {
        // ThrowStatement[Yield] :
        //      throw [no LineTerminator here]Expression[In, ?Yield];
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        self.parse_expected(SyntaxKind::ThrowKeyword);
        // Because of automatic semicolon insertion, we need to report error if this
        // throw could be terminated with a semicolon.  Note: we can't call 'parseExpression'
        // directly as that might consume an expression on the following line.
        // Instead, we create a "missing" identifier, but don't report an error. The actual error
        // will be reported in the grammar walker.
        let expression = if !self.has_preceding_line_break() {
            self.parse_expression_allow_in()
        } else {
            self.create_missing_identifier()
        };
        if !self.try_parse_semicolon() {
            self.parse_error_for_missing_semicolon_after(expression);
        }
        let node = self.factory.new_throw_statement(expression);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:1475 parseTryStatement
    // TODO: Review for error recovery
    pub fn parse_try_statement(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        self.parse_expected(SyntaxKind::TryKeyword);
        let try_block = self.parse_block(false /*ignoreMissingOpenBrace*/, None);
        let mut catch_clause = Node::NIL;
        let mut later_catch_clauses = NodeList::NIL;
        if self.token == SyntaxKind::CatchKeyword {
            catch_clause = self.parse_catch_clause();
            // SUBMILLI INTERVENTION (O-96): in `submilli` mode's grammar a
            // `try` takes more catch clauses (`catch (e: Sub) {} catch (e:
            // Base) {}`, row `typed-multi-catch`), where the pin's parses a
            // second `catch` as a `try` with its keyword missing (TS1005);
            // Go: parser/parser.go:parseTryStatement
            if self.opts.grammar == Grammar::Submilli && self.token == SyntaxKind::CatchKeyword {
                let list_pos = self.node_pos();
                let mut clauses = Vec::new();
                while self.token == SyntaxKind::CatchKeyword {
                    clauses.push(self.parse_catch_clause());
                }
                later_catch_clauses =
                    self.new_node_list(TextRange::new(list_pos, self.node_pos()), &clauses);
            }
        }
        // If we don't have a catch clause, then we must have a finally clause.  Try to parse
        // one out no matter what.
        let mut finally_block = Node::NIL;
        if catch_clause.is_nil() || self.token == SyntaxKind::FinallyKeyword {
            self.parse_expected_with_diagnostic(
                SyntaxKind::FinallyKeyword,
                Some(diag::X_catch_or_finally_expected),
                true, /*shouldAdvance*/
            );
            finally_block = self.parse_block(false /*ignoreMissingOpenBrace*/, None);
        }
        let node = self.factory.new_try_statement(
            try_block,
            catch_clause,
            later_catch_clauses,
            finally_block,
        );
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:1496 parseCatchClause
    pub fn parse_catch_clause(&mut self) -> Node {
        let pos = self.node_pos();
        self.parse_expected(SyntaxKind::CatchKeyword);
        let mut variable_declaration = Node::NIL;
        if self.parse_optional(SyntaxKind::OpenParenToken) {
            variable_declaration = self.parse_variable_declaration();
            self.parse_expected(SyntaxKind::CloseParenToken);
        }
        let block = self.parse_block(false /*ignoreMissingOpenBrace*/, None);
        let node = self.factory.new_catch_clause(variable_declaration, block);
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:1509 parseDebuggerStatement
    pub fn parse_debugger_statement(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        self.parse_expected(SyntaxKind::DebuggerKeyword);
        self.parse_semicolon();
        let node = self.factory.new_debugger_statement();
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:1519 parseExpressionOrLabeledStatement
    pub fn parse_expression_or_labeled_statement(&mut self) -> Node {
        // Avoiding having to do the lookahead for a labeled statement by just trying to parse
        // out an expression, seeing if it is identifier and then seeing if it is followed by
        // a colon.
        let pos = self.node_pos();
        let mut jsdoc = self.jsdoc_scanner_info();
        let has_paren = self.token == SyntaxKind::OpenParenToken;
        let expression = self.parse_expression();

        if expression.kind(self.ast) == SyntaxKind::Identifier
            && self.parse_optional(SyntaxKind::ColonToken)
        {
            let statement = self.parse_statement();
            let node = self.factory.new_labeled_statement(expression, statement);
            let result = self.finish_node(node, pos);
            self.with_js_doc(result, jsdoc);
            return result;
        }

        if !self.try_parse_semicolon() {
            self.parse_error_for_missing_semicolon_after(expression);
        }
        let node = self.factory.new_expression_statement(expression);
        let result = self.finish_node(node, pos);
        if has_paren {
            jsdoc &= !JSDOC_SCANNER_INFO_HAS_JS_DOC;
        }
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:1545 parseVariableStatement
    pub fn parse_variable_statement(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
    ) -> Node {
        let declaration_list =
            self.parse_variable_declaration_list(false /*inForStatementInitializer*/);
        self.parse_semicolon();
        let node = self
            .factory
            .new_variable_statement(modifiers, declaration_list);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:1554 parseVariableDeclarationList
    pub fn parse_variable_declaration_list(&mut self, in_for_statement_initializer: bool) -> Node {
        let pos = self.node_pos();
        let mut flags = NodeFlags::default();
        match self.token {
            SyntaxKind::VarKeyword => flags = NodeFlags::NONE,
            SyntaxKind::LetKeyword => flags = NodeFlags::LET,
            SyntaxKind::ConstKeyword => flags = NodeFlags::CONST,
            SyntaxKind::UsingKeyword => flags = NodeFlags::USING,
            SyntaxKind::AwaitKeyword => {
                // PORT: Go `break` leaves the switch with flags unset.
                if self.is_await_using_declaration() {
                    flags = NodeFlags::AWAIT_USING;
                    self.next_token();
                }
            }
            // Go panics: the callers are at one of the keywords above.
            _ => self.fail("Unhandled case in parseVariableDeclarationList"),
        }
        self.next_token();
        // The user may have written the following:
        //
        //    for (let of X) { }
        //
        // In this case, we want to parse an empty declaration list, and then parse 'of'
        // as a keyword. The reason this is not automatic is that 'of' is a valid identifier.
        // So we need to look ahead to determine if 'of' should be treated as a keyword in
        // this context.
        // The checker will then give an error that there is an empty declaration list.
        let declarations;
        if self.token == SyntaxKind::OfKeyword
            && self.look_ahead(Parser::next_is_identifier_and_close_paren)
        {
            declarations = self.create_missing_list();
        } else {
            let save_context_flags = self.context_flags;
            self.set_context_flags(NodeFlags::DISALLOW_IN_CONTEXT, in_for_statement_initializer);
            let parse_element: fn(&mut Parser<'a>) -> Node = if in_for_statement_initializer {
                Parser::parse_variable_declaration
            } else {
                Parser::parse_variable_declaration_allow_exclamation
            };
            declarations =
                self.parse_delimited_list(ParsingContext::VariableDeclarations, parse_element);
            self.context_flags = save_context_flags;
        }
        let node = self
            .factory
            .new_variable_declaration_list(declarations, flags);
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:1598 nextIsIdentifierAndCloseParen
    pub fn next_is_identifier_and_close_paren(&mut self) -> bool {
        self.next_token_is_identifier() && self.next_token() == SyntaxKind::CloseParenToken
    }

    // Go: parser/parser.go:1602 nextTokenIsIdentifier
    pub fn next_token_is_identifier(&mut self) -> bool {
        self.next_token();
        self.is_identifier()
    }

    // Go: parser/parser.go:1607 parseVariableDeclaration
    pub fn parse_variable_declaration(&mut self) -> Node {
        self.parse_variable_declaration_worker(false /*allowExclamation*/)
    }

    // Go: parser/parser.go:1611 parseVariableDeclarationAllowExclamation
    pub fn parse_variable_declaration_allow_exclamation(&mut self) -> Node {
        self.parse_variable_declaration_worker(true /*allowExclamation*/)
    }

    // Go: parser/parser.go:1615 parseVariableDeclarationWorker
    pub fn parse_variable_declaration_worker(&mut self, allow_exclamation: bool) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        let name = self.parse_identifier_or_pattern_with_diagnostic(Some(
            diag::Private_identifiers_are_not_allowed_in_variable_declarations,
        ));
        let mut exclamation_token = Node::NIL;
        if allow_exclamation
            && name.kind(self.ast) == SyntaxKind::Identifier
            && self.token == SyntaxKind::ExclamationToken
            && !self.has_preceding_line_break()
        {
            exclamation_token = self.parse_token_node();
        }
        let type_node = self.parse_type_annotation();
        let mut initializer = Node::NIL;
        if self.token != SyntaxKind::InKeyword && self.token != SyntaxKind::OfKeyword {
            initializer = self.parse_initializer();
        }
        let node =
            self.factory
                .new_variable_declaration(name, exclamation_token, type_node, initializer);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:1634 parseIdentifierOrPattern
    pub fn parse_identifier_or_pattern(&mut self) -> Node {
        self.parse_identifier_or_pattern_with_diagnostic(None)
    }

    // Go: parser/parser.go:1638 parseIdentifierOrPatternWithDiagnostic
    pub fn parse_identifier_or_pattern_with_diagnostic(
        &mut self,
        private_identifier_diagnostic_message: Option<&'static Message>,
    ) -> Node {
        self.nested(|p| p.parse_identifier_or_pattern_level(private_identifier_diagnostic_message))
    }

    /// The body of this Go function, one guarded level of the parser's
    /// recursion in (`Parser::nested`, D-070).
    fn parse_identifier_or_pattern_level(
        &mut self,
        private_identifier_diagnostic_message: Option<&'static Message>,
    ) -> Node {
        if self.token == SyntaxKind::OpenBracketToken {
            return self.parse_array_binding_pattern();
        }
        if self.token == SyntaxKind::OpenBraceToken {
            return self.parse_object_binding_pattern();
        }
        self.parse_binding_identifier_with_diagnostic(private_identifier_diagnostic_message)
    }

    // Go: parser/parser.go:1648 parseArrayBindingPattern
    pub fn parse_array_binding_pattern(&mut self) -> Node {
        let pos = self.node_pos();
        self.parse_expected(SyntaxKind::OpenBracketToken);
        let save_context_flags = self.context_flags;
        self.set_context_flags(NodeFlags::DISALLOW_IN_CONTEXT, false);
        let elements = self.parse_delimited_list(
            ParsingContext::ArrayBindingElements,
            Parser::parse_array_binding_element,
        );
        self.context_flags = save_context_flags;
        self.parse_expected(SyntaxKind::CloseBracketToken);
        let node = self
            .factory
            .new_binding_pattern(SyntaxKind::ArrayBindingPattern, elements);
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:1659 parseArrayBindingElement
    pub fn parse_array_binding_element(&mut self) -> Node {
        let pos = self.node_pos();
        let mut dot_dot_dot_token = Node::NIL;
        let mut name = Node::NIL;
        let mut initializer = Node::NIL;
        if self.token != SyntaxKind::CommaToken {
            // These are all nil for a missing element
            dot_dot_dot_token = self.parse_optional_token(SyntaxKind::DotDotDotToken);
            name = self.parse_identifier_or_pattern();
            initializer = self.parse_initializer();
        }
        let node = self.factory.new_binding_element(
            dot_dot_dot_token,
            Node::NIL, /*propertyName*/
            name,
            initializer,
        );
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:1673 parseObjectBindingPattern
    pub fn parse_object_binding_pattern(&mut self) -> Node {
        let pos = self.node_pos();
        self.parse_expected(SyntaxKind::OpenBraceToken);
        let save_context_flags = self.context_flags;
        self.set_context_flags(NodeFlags::DISALLOW_IN_CONTEXT, false);
        let elements = self.parse_delimited_list(
            ParsingContext::ObjectBindingElements,
            Parser::parse_object_binding_element,
        );
        self.context_flags = save_context_flags;
        self.parse_expected(SyntaxKind::CloseBraceToken);
        let node = self
            .factory
            .new_binding_pattern(SyntaxKind::ObjectBindingPattern, elements);
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:1684 parseObjectBindingElement
    pub fn parse_object_binding_element(&mut self) -> Node {
        let pos = self.node_pos();
        let dot_dot_dot_token = self.parse_optional_token(SyntaxKind::DotDotDotToken);
        let token_is_identifier = self.is_binding_identifier();
        let mut property_name = self.parse_property_name();
        let name;
        if token_is_identifier && self.token != SyntaxKind::ColonToken {
            name = property_name;
            property_name = Node::NIL;
        } else {
            self.parse_expected(SyntaxKind::ColonToken);
            name = self.parse_identifier_or_pattern();
        }
        let initializer = self.parse_initializer();
        let node =
            self.factory
                .new_binding_element(dot_dot_dot_token, property_name, name, initializer);
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:1701 parseInitializer
    pub fn parse_initializer(&mut self) -> Node {
        if self.parse_optional(SyntaxKind::EqualsToken) {
            return self.parse_assignment_expression_or_higher();
        }
        Node::NIL
    }

    // Go: parser/parser.go:1708 parseTypeAnnotation
    pub fn parse_type_annotation(&mut self) -> Node {
        if self.parse_optional(SyntaxKind::ColonToken) {
            return self.parse_type();
        }
        Node::NIL
    }
}
