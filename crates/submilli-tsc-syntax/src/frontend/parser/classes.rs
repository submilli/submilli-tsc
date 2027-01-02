//! Classes and class members, heritage clauses, accessors and function bodies.

use crate::frontend::prelude::*;
use submilli_tsc_core::failure::InternalError;

impl<'a> Parser<'a> {
    // Go: parser/parser.go:1739 parseClassDeclaration
    pub fn parse_class_declaration(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
    ) -> Node {
        self.parse_class_declaration_or_expression(
            pos,
            jsdoc,
            modifiers,
            SyntaxKind::ClassDeclaration,
        )
    }

    // Go: parser/parser.go:1743 parseClassExpression
    pub fn parse_class_expression(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        self.parse_class_declaration_or_expression(
            pos,
            jsdoc,
            ModifierList::NIL, /*modifiers*/
            SyntaxKind::ClassExpression,
        )
    }

    // Go: parser/parser.go:1747 parseClassDeclarationOrExpression
    pub fn parse_class_declaration_or_expression(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
        kind: SyntaxKind,
    ) -> Node {
        let save_context_flags = self.context_flags;
        let save_has_await_identifier = self.statement_has_await_identifier;
        self.parse_expected(SyntaxKind::ClassKeyword);
        // We don't parse the name here in await context, instead we will report a grammar error in the checker.
        let name = self.parse_name_of_class_declaration_or_expression();
        let type_parameters = self.parse_type_parameters();
        if modifiers.is_some()
            && self.parsing_contexts & (1 << (ParsingContext::SourceElements as i32)) != 0
            && self.parsing_contexts
                & ((1 << (ParsingContext::BlockStatements as i32))
                    | (1 << (ParsingContext::SwitchClauseStatements as i32)))
                == 0
            && modifiers
                .nodes(self.ast)
                .iter()
                .any(|n| is_export_modifier(self.ast, n))
        {
            self.set_context_flags(NodeFlags::AWAIT_CONTEXT, true /*value*/);
        }
        let heritage_clauses = self.parse_heritage_clauses(false /*isInterface*/);
        let members;
        if self.parse_expected(SyntaxKind::OpenBraceToken) {
            // ClassTail[Yield,Await] : (Modified) See 14.5
            //      ClassHeritage[?Yield,?Await]opt { ClassBody[?Yield,?Await]opt }
            members = self.parse_list(ParsingContext::ClassMembers, Parser::parse_class_element);
            self.parse_expected(SyntaxKind::CloseBraceToken);
        } else {
            members = self.create_missing_list();
        }
        self.context_flags = save_context_flags;
        if modifiers.is_some()
            && modifiers_to_flags(self.ast, &modifiers.nodes(self.ast).to_vec())
                .intersects(ModifierFlags::AMBIENT)
        {
            self.statement_has_await_identifier = save_has_await_identifier;
        }
        let result = if kind == SyntaxKind::ClassDeclaration {
            self.factory.new_class_declaration(
                modifiers,
                name,
                type_parameters,
                heritage_clauses,
                members,
            )
        } else {
            self.factory.new_class_expression(
                modifiers,
                name,
                type_parameters,
                heritage_clauses,
                members,
            )
        };
        self.finish_node(result, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:1797 parseNameOfClassDeclarationOrExpression
    pub fn parse_name_of_class_declaration_or_expression(&mut self) -> Node {
        // implements is a future reserved word so
        // 'class implements' might mean either
        // - class expression with omitted name, 'implements' starts heritage clause
        // - class with name 'implements'
        // 'isImplementsClause' helps to disambiguate between these two cases
        if self.is_binding_identifier() && !self.is_implements_clause() {
            let save_has_await_identifier = self.statement_has_await_identifier;
            let is_binding_identifier = self.is_binding_identifier();
            let id = self.create_identifier(is_binding_identifier);
            self.statement_has_await_identifier = save_has_await_identifier;
            return id;
        }
        Node::NIL
    }

    // Go: parser/parser.go:1812 isImplementsClause
    pub fn is_implements_clause(&mut self) -> bool {
        self.token == SyntaxKind::ImplementsKeyword
            && self.look_ahead(Parser::next_token_is_identifier_or_keyword)
    }
}

// Go: parser/parser.go:1816 isExportModifier
pub fn is_export_modifier(ast: &Ast, modifier: Node) -> bool {
    modifier.kind(ast) == SyntaxKind::ExportKeyword
}

// Go: parser/parser.go:1820 isAsyncModifier
pub fn is_async_modifier(ast: &Ast, modifier: Node) -> bool {
    modifier.kind(ast) == SyntaxKind::AsyncKeyword
}

impl<'a> Parser<'a> {
    // Go: parser/parser.go:1824 parseHeritageClauses
    pub fn parse_heritage_clauses(&mut self, is_interface: bool) -> NodeList {
        // ClassTail[Yield,Await] : (Modified) See 14.5
        //      ClassHeritage[?Yield,?Await]opt { ClassBody[?Yield,?Await]opt }
        if self.is_heritage_clause() {
            return self.parse_list(ParsingContext::HeritageClauses, |p: &mut Parser<'a>| {
                p.parse_heritage_clause(is_interface)
            });
        }
        NodeList::NIL
    }

    // Go: parser/parser.go:1835 parseHeritageClause
    pub fn parse_heritage_clause(&mut self, is_interface: bool) -> Node {
        let pos = self.node_pos();
        let kind = self.token;
        self.next_token();
        let mut parse_element: fn(&mut Parser<'a>) -> Node =
            Parser::parse_expression_with_type_arguments;
        if is_type_heritage_clause(is_interface, kind) {
            parse_element = Parser::parse_type_heritage_clause_element;
        }
        let types = self.parse_delimited_list(ParsingContext::HeritageClauseElement, parse_element);
        let node = self.factory.new_heritage_clause(kind, types);
        self.finish_node(node, pos)
    }
}

// Go: parser/parser.go:1847 isTypeHeritageClause
pub fn is_type_heritage_clause(is_interface: bool, token: SyntaxKind) -> bool {
    is_interface && token == SyntaxKind::ExtendsKeyword
        || !is_interface && token == SyntaxKind::ImplementsKeyword
}

impl<'a> Parser<'a> {
    // Go: parser/parser.go:1852 parseTypeHeritageClauseElement
    /// Go returns an `*ast.HeritageClauseElement`: a TypeReference, or the
    /// ExpressionWithTypeArguments when its expression is not an entity name.
    pub fn parse_type_heritage_clause_element(&mut self) -> Node {
        let pos = self.node_pos();
        let expression_with_type_arguments = self.parse_expression_with_type_arguments();
        if !is_valid_heritage_type_reference_expression(
            self.ast,
            expression_with_type_arguments.expression(self.ast),
        ) {
            return expression_with_type_arguments;
        }
        let type_name = self.convert_entity_name_expression_to_entity_name(
            expression_with_type_arguments.expression(self.ast),
        );
        let type_arguments = expression_with_type_arguments.type_argument_list(self.ast);
        let result = self
            .factory
            .new_type_reference_node(type_name, type_arguments);
        self.finish_node(result, pos)
    }
}

// Go: parser/parser.go:1862 isValidHeritageTypeReferenceExpression
// PORT: Go recurses down the expression of each property access. A member
// chain parses in a loop, so it is as long as the source, not bounded by
// the parser's nesting (D-070); the same tests run in a loop here.
pub fn is_valid_heritage_type_reference_expression(ast: &Ast, node: Node) -> bool {
    let mut node = node;
    loop {
        if is_identifier(ast, node) {
            return node_is_present(ast, node);
        }
        if !(is_property_access_expression(ast, node)
            && !is_optional_chain(ast, node)
            && node_is_present(ast, node.name(ast)))
        {
            return false;
        }
        node = node.expression(ast);
    }
}

impl<'a> Parser<'a> {
    // Go: parser/parser.go:1872 convertEntityNameExpressionToEntityName
    // PORT: Go recurses down the expression of each property access and
    // makes the qualified names on the way back. A member chain is as long
    // as the source (see `is_valid_heritage_type_reference_expression`, which
    // the caller checked), so this walks it in a loop and then makes the
    // names from the innermost out, in Go's order.
    pub fn convert_entity_name_expression_to_entity_name(&mut self, node: Node) -> Node {
        let mut accesses = Vec::new();
        let mut left = node;
        while is_property_access_expression(self.ast, left) {
            accesses.push(left);
            left = left.expression(self.ast);
        }
        if !is_identifier(self.ast, left) {
            // The caller checked the chain; Go would read the expression
            // of whatever node this is.
            let _ = self.ast.budget().fail(InternalError::new(
                "convert_entity_name_expression_to_entity_name: a heritage name that is not \
                 an identifier or a property access",
            ));
        }
        for access in accesses.into_iter().rev() {
            let right = access.name(self.ast);
            let result = self.factory.new_qualified_name(left, right);
            left = self.finish_node_with_end(result, access.pos(self.ast), access.end(self.ast));
        }
        left
    }

    // Go: parser/parser.go:1884 parseExpressionWithTypeArguments
    pub fn parse_expression_with_type_arguments(&mut self) -> Node {
        let pos = self.node_pos();
        let expression = self.parse_left_hand_side_expression_or_higher();
        if is_expression_with_type_arguments(self.ast, expression) {
            return expression;
        }
        let type_arguments = self.parse_type_arguments();
        let node = self
            .factory
            .new_expression_with_type_arguments(expression, type_arguments);
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:1894 parseClassElement
    pub fn parse_class_element(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        if self.token == SyntaxKind::SemicolonToken {
            self.next_token();
            let node = self.factory.new_semicolon_class_element();
            let result = self.finish_node(node, pos);
            self.with_js_doc(result, jsdoc);
            return result;
        }
        let modifiers = self.parse_modifiers_ex(
            true, /*allowDecorators*/
            true, /*permitConstAsModifier*/
            true, /*stopOnStartOfClassStaticBlock*/
        );
        if self.token == SyntaxKind::StaticKeyword
            && self.look_ahead(Parser::next_token_is_open_brace)
        {
            return self.parse_class_static_block_declaration(pos, jsdoc, modifiers);
        }
        if self.parse_contextual_modifier(SyntaxKind::GetKeyword) {
            return self.parse_accessor_declaration(
                pos,
                jsdoc,
                modifiers,
                SyntaxKind::GetAccessor,
                ParseFlags::NONE,
            );
        }
        if self.parse_contextual_modifier(SyntaxKind::SetKeyword) {
            return self.parse_accessor_declaration(
                pos,
                jsdoc,
                modifiers,
                SyntaxKind::SetAccessor,
                ParseFlags::NONE,
            );
        }
        if self.token == SyntaxKind::ConstructorKeyword || self.token == SyntaxKind::StringLiteral {
            let constructor_declaration =
                self.try_parse_constructor_declaration(pos, jsdoc, modifiers);
            if constructor_declaration.is_some() {
                return constructor_declaration;
            }
        }
        if self.is_index_signature() {
            return self.parse_index_signature_declaration(pos, jsdoc, modifiers);
        }
        // It is very important that we check this *after* checking indexers because
        // the [ token can start an index signature or a computed property name
        if token_is_identifier_or_keyword(self.token)
            || self.token == SyntaxKind::StringLiteral
            || self.token == SyntaxKind::NumericLiteral
            || self.token == SyntaxKind::BigIntLiteral
            || self.token == SyntaxKind::AsteriskToken
            || self.token == SyntaxKind::OpenBracketToken
        {
            let is_ambient = modifiers.is_some()
                && modifiers
                    .nodes(self.ast)
                    .iter()
                    .any(|n| is_declare_modifier(self.ast, n));
            if is_ambient {
                for m in modifiers.nodes(self.ast).iter() {
                    set_node_flags(self.ast, m, m.flags(self.ast) | NodeFlags::AMBIENT);
                }
                let save_context_flags = self.context_flags;
                self.set_context_flags(NodeFlags::AMBIENT, true);
                let result = self.parse_property_or_method_declaration(pos, jsdoc, modifiers);
                self.context_flags = save_context_flags;
                return result;
            } else {
                return self.parse_property_or_method_declaration(pos, jsdoc, modifiers);
            }
        }
        if modifiers.is_some() {
            // treat this as a property declaration with a missing name.
            let node_pos = self.node_pos();
            self.parse_error_at(node_pos, node_pos, diag::Declaration_expected, args![]);
            let name = self.create_missing_identifier();
            return self.parse_property_declaration(
                pos,
                jsdoc,
                modifiers,
                name,
                Node::NIL, /*questionToken*/
            );
        }
        // 'isClassMemberStart' should have hinted not to attempt parsing.
        // Go panics.
        self.fail("Should not have attempted to parse class member declaration.");
        let missing = self.factory.new_missing_declaration(modifiers);
        self.finish_node(missing, pos)
    }

    // Go: parser/parser.go:1949 parseClassStaticBlockDeclaration
    pub fn parse_class_static_block_declaration(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
    ) -> Node {
        self.parse_expected_token(SyntaxKind::StaticKeyword);
        let body = self.parse_class_static_block_body();
        let node = self
            .factory
            .new_class_static_block_declaration(modifiers, body);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:1957 parseClassStaticBlockBody
    pub fn parse_class_static_block_body(&mut self) -> Node {
        let save_context_flags = self.context_flags;
        self.set_context_flags(NodeFlags::YIELD_CONTEXT, false);
        self.set_context_flags(NodeFlags::AWAIT_CONTEXT, true);
        let body = self.parse_block(
            false, /*ignoreMissingOpenBrace*/
            None,  /*diagnosticMessage*/
        );
        self.context_flags = save_context_flags;
        body
    }

    // Go: parser/parser.go:1966 tryParseConstructorDeclaration
    pub fn try_parse_constructor_declaration(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
    ) -> Node {
        let state = self.mark();
        if self.token == SyntaxKind::ConstructorKeyword
            || self.token == SyntaxKind::StringLiteral
                && self.scanner.token_value() == "constructor"
                && self.look_ahead(Parser::next_token_is_open_paren)
        {
            self.next_token();
            let type_parameters = self.parse_type_parameters();
            let parameters = self.parse_parameters(ParseFlags::NONE);
            let return_type = self.parse_return_type(SyntaxKind::ColonToken, false /*isType*/);
            let body =
                self.parse_function_block_or_semicolon(ParseFlags::NONE, Some(diag::X_or_expected));
            let node = self.factory.new_constructor_declaration(
                modifiers,
                type_parameters,
                parameters,
                return_type,
                body,
            );
            let result = self.finish_node(node, pos);
            self.with_js_doc(result, jsdoc);
            return result;
        }
        self.rewind(state);
        Node::NIL
    }

    // Go: parser/parser.go:1983 nextTokenIsOpenParen
    pub fn next_token_is_open_paren(&mut self) -> bool {
        self.next_token() == SyntaxKind::OpenParenToken
    }

    // Go: parser/parser.go:1987 parsePropertyOrMethodDeclaration
    pub fn parse_property_or_method_declaration(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
    ) -> Node {
        let asterisk_token = self.parse_optional_token(SyntaxKind::AsteriskToken);
        let name = self.parse_property_name();
        // Note: this is not legal as per the grammar.  But we allow it in the parser and
        // report an error in the grammar checker.
        let question_token = self.parse_optional_token(SyntaxKind::QuestionToken);
        if asterisk_token.is_some()
            || self.token == SyntaxKind::OpenParenToken
            || self.token == SyntaxKind::LessThanToken
        {
            return self.parse_method_declaration(
                pos,
                jsdoc,
                modifiers,
                asterisk_token,
                name,
                question_token,
                Some(diag::X_or_expected),
            );
        }
        self.parse_property_declaration(pos, jsdoc, modifiers, name, question_token)
    }

    // Go: parser/parser.go:1999 parseMethodDeclaration
    #[allow(clippy::too_many_arguments)]
    pub fn parse_method_declaration(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
        asterisk_token: Node,
        name: Node,
        question_token: Node,
        diagnostic_message: Option<&'static Message>,
    ) -> Node {
        let signature_flags = (if asterisk_token.is_some() {
            ParseFlags::YIELD
        } else {
            ParseFlags::NONE
        }) | (if modifier_list_has_async(self.ast, modifiers) {
            ParseFlags::AWAIT
        } else {
            ParseFlags::NONE
        });
        let type_parameters = self.parse_type_parameters();
        let parameters = self.parse_parameters(signature_flags);
        let type_node = self.parse_return_type(SyntaxKind::ColonToken, false /*isType*/);
        let body = self.parse_function_block_or_semicolon(signature_flags, diagnostic_message);
        let node = self.factory.new_method_declaration(
            modifiers,
            asterisk_token,
            name,
            question_token,
            type_parameters,
            parameters,
            type_node,
            body,
        );
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }
}

// Go: parser/parser.go:2011 modifierListHasAsync
pub fn modifier_list_has_async(ast: &Ast, modifiers: ModifierList) -> bool {
    modifiers.is_some()
        && modifiers
            .nodes(ast)
            .iter()
            .any(|n| is_async_modifier(ast, n))
}

impl<'a> Parser<'a> {
    // Go: parser/parser.go:2015 parsePropertyDeclaration
    pub fn parse_property_declaration(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
        name: Node,
        question_token: Node,
    ) -> Node {
        let mut postfix_token = question_token;
        if postfix_token.is_nil() && !self.has_preceding_line_break() {
            postfix_token = self.parse_optional_token(SyntaxKind::ExclamationToken);
        }
        let type_node = self.parse_type_annotation();
        let initializer = self.do_in_context(
            NodeFlags::YIELD_CONTEXT | NodeFlags::AWAIT_CONTEXT | NodeFlags::DISALLOW_IN_CONTEXT,
            false,
            Parser::parse_initializer,
        );
        self.parse_semicolon_after_property_name(name, type_node, initializer);
        let node = self.factory.new_property_declaration(
            modifiers,
            name,
            postfix_token,
            type_node,
            initializer,
        );
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:2029 parseSemicolonAfterPropertyName
    pub fn parse_semicolon_after_property_name(
        &mut self,
        name: Node,
        type_node: Node,
        initializer: Node,
    ) {
        if self.token == SyntaxKind::AtToken && !self.has_preceding_line_break() {
            self.parse_error_at_current_token(
                diag::Decorators_must_precede_the_name_and_all_keywords_of_property_declarations,
                args![],
            );
            return;
        }
        if self.token == SyntaxKind::OpenParenToken {
            self.parse_error_at_current_token(
                diag::Cannot_start_a_function_call_in_a_type_annotation,
                args![],
            );
            self.next_token();
            return;
        }
        if type_node.is_some() && !self.can_parse_semicolon() {
            if initializer.is_some() {
                self.parse_error_at_current_token(
                    diag::X_0_expected,
                    args![token_to_string(SyntaxKind::SemicolonToken)],
                );
            } else {
                self.parse_error_at_current_token(diag::Expected_for_property_initializer, args![]);
            }
            return;
        }
        if self.try_parse_semicolon() {
            return;
        }
        if initializer.is_some() {
            self.parse_error_at_current_token(
                diag::X_0_expected,
                args![token_to_string(SyntaxKind::SemicolonToken)],
            );
            return;
        }
        self.parse_error_for_missing_semicolon_after(name);
    }

    // Go: parser/parser.go:2057 parseErrorForMissingSemicolonAfter
    pub fn parse_error_for_missing_semicolon_after(&mut self, node: Node) {
        // Tagged template literals are sometimes used in places where only simple strings are allowed, i.e.:
        //   module `M1` {
        //   ^^^^^^^^^^^ This block is parsed as a template literal like module`M1`.
        if node.kind(self.ast) == SyntaxKind::TaggedTemplateExpression {
            let range = self.skip_range_trivia(node.template(self.ast).loc(self.ast));
            self.parse_error_at_range(
                range,
                diag::Module_declaration_names_may_only_use_or_quoted_strings,
                args![],
            );
            return;
        }
        // Otherwise, if this isn't a well-known keyword-like identifier, give the generic fallback message.
        let mut expression_text = "";
        if node.kind(self.ast) == SyntaxKind::Identifier {
            expression_text = node.text(self.ast);
        }
        if expression_text.is_empty() {
            self.parse_error_at_current_token(
                diag::X_0_expected,
                args![token_to_string(SyntaxKind::SemicolonToken)],
            );
            return;
        }
        let pos = skip_trivia(self.source_text, node.pos(self.ast));
        // Some known keywords are likely signs of syntax being used improperly.
        match expression_text {
            "const" | "let" | "var" => {
                self.parse_error_at(
                    pos,
                    node.end(self.ast),
                    diag::Variable_declaration_not_allowed_at_this_location,
                    args![],
                );
                return;
            }
            "declare" => {
                // If a declared node failed to parse, it would have emitted a diagnostic already.
                return;
            }
            "interface" => {
                self.parse_error_for_invalid_name(
                    diag::Interface_name_cannot_be_0,
                    diag::Interface_must_be_given_a_name,
                    SyntaxKind::OpenBraceToken,
                );
                return;
            }
            "is" => {
                let token_start = self.scanner.token_start();
                self.parse_error_at(
                    pos,
                    token_start,
                    diag::A_type_predicate_is_only_allowed_in_return_type_position_for_functions_and_methods,
                    args![],
                );
                return;
            }
            "module" | "namespace" => {
                self.parse_error_for_invalid_name(
                    diag::Namespace_name_cannot_be_0,
                    diag::Namespace_must_be_given_a_name,
                    SyntaxKind::OpenBraceToken,
                );
                return;
            }
            "type" => {
                self.parse_error_for_invalid_name(
                    diag::Type_alias_name_cannot_be_0,
                    diag::Type_alias_must_be_given_a_name,
                    SyntaxKind::EqualsToken,
                );
                return;
            }
            _ => {}
        }
        // The user alternatively might have misspelled or forgotten to add a space after a common keyword.
        let mut suggestion = get_spelling_suggestion_for_strings(
            expression_text,
            viable_keyword_suggestions().map(str::to_string),
            |_| true,
        );
        if suggestion.is_empty() {
            suggestion = get_space_suggestion(expression_text);
        }
        if !suggestion.is_empty() {
            self.parse_error_at(
                pos,
                node.end(self.ast),
                diag::Unknown_keyword_or_identifier_Did_you_mean_0,
                args![suggestion],
            );
            return;
        }
        // Unknown tokens are handled with their own errors in the scanner
        if self.token == SyntaxKind::Unknown {
            return;
        }
        // Otherwise, we know this some kind of unknown word, not just a missing expected semicolon.
        self.parse_error_at(
            pos,
            node.end(self.ast),
            diag::Unexpected_keyword_or_identifier,
            args![],
        );
    }
}

// Go: parser/parser.go:2113 getSpaceSuggestion
pub fn get_space_suggestion(expression_text: &str) -> String {
    for keyword in viable_keyword_suggestions() {
        if expression_text.len() > keyword.len().saturating_add(2)
            && let Some(rest) = expression_text.strip_prefix(keyword)
        {
            return format!("{keyword} {rest}");
        }
    }
    String::new()
}

impl<'a> Parser<'a> {
    // Go: parser/parser.go:2122 parseErrorForInvalidName
    pub fn parse_error_for_invalid_name(
        &mut self,
        name_diagnostic: &'static Message,
        blank_diagnostic: &'static Message,
        token_if_blank_name: SyntaxKind,
    ) {
        if self.token == token_if_blank_name {
            self.parse_error_at_current_token(blank_diagnostic, args![]);
        } else {
            let token_value = self.scanner.token_value().to_string();
            self.parse_error_at_current_token(name_diagnostic, args![token_value]);
        }
    }

    // Go: parser/parser.go:3480 parseAccessorDeclaration
    pub fn parse_accessor_declaration(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
        kind: SyntaxKind,
        flags: ParseFlags,
    ) -> Node {
        let name = self.parse_property_name();
        let type_parameters = self.parse_type_parameters();
        let parameters = self.parse_parameters(ParseFlags::NONE);
        let return_type = self.parse_return_type(SyntaxKind::ColonToken, false /*isType*/);
        let body = self.parse_function_block_or_semicolon(flags, None /*diagnosticMessage*/);
        // Keep track of `typeParameters` (for both) and `type` (for setters) if they were parsed those indicate grammar errors
        let result = if kind == SyntaxKind::GetAccessor {
            self.factory.new_get_accessor_declaration(
                modifiers,
                name,
                type_parameters,
                parameters,
                return_type,
                body,
            )
        } else {
            self.factory.new_set_accessor_declaration(
                modifiers,
                name,
                type_parameters,
                parameters,
                return_type,
                body,
            )
        };
        let finished = self.finish_node(result, pos);
        self.with_js_doc(finished, jsdoc);
        result
    }

    // Go: parser/parser.go:3500 parsePropertyName
    pub fn parse_property_name(&mut self) -> Node {
        let save_has_await_identifier = self.statement_has_await_identifier;
        let prop = self.parse_property_name_worker(true /*allowComputedPropertyNames*/);
        self.statement_has_await_identifier = save_has_await_identifier;
        prop
    }

    // Go: parser/parser.go:3507 parsePropertyNameWorker
    pub fn parse_property_name_worker(&mut self, allow_computed_property_names: bool) -> Node {
        if self.token == SyntaxKind::StringLiteral
            || self.token == SyntaxKind::NumericLiteral
            || self.token == SyntaxKind::BigIntLiteral
        {
            return self.parse_literal_expression();
        }
        if allow_computed_property_names && self.token == SyntaxKind::OpenBracketToken {
            return self.parse_computed_property_name();
        }
        if self.token == SyntaxKind::PrivateIdentifier {
            return self.parse_private_identifier();
        }
        self.parse_identifier_name()
    }

    // Go: parser/parser.go:3520 parseComputedPropertyName
    pub fn parse_computed_property_name(&mut self) -> Node {
        // PropertyName [Yield]:
        //      LiteralPropertyName
        //      ComputedPropertyName[?Yield]
        let pos = self.node_pos();
        self.parse_expected(SyntaxKind::OpenBracketToken);
        // We parse any expression (including a comma expression). But the grammar
        // says that only an assignment expression is allowed, so the grammar checker
        // will error if it sees a comma expression.
        let expression = self.parse_expression_allow_in();
        self.parse_expected(SyntaxKind::CloseBracketToken);
        let result = self.factory.new_computed_property_name(expression);
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:3534 parseFunctionBlockOrSemicolon
    // PORT: Go `diagnosticMessage` can be nil; it is `Option<&'static Message>`.
    pub fn parse_function_block_or_semicolon(
        &mut self,
        flags: ParseFlags,
        diagnostic_message: Option<&'static crate::diagnostics::Message>,
    ) -> Node {
        if self.token != SyntaxKind::OpenBraceToken {
            if flags.intersects(ParseFlags::TYPE) {
                self.parse_type_member_semicolon();
                return Node::NIL;
            }
            if self.can_parse_semicolon() {
                self.parse_semicolon();
                return Node::NIL;
            }
        }
        self.parse_function_block(flags, diagnostic_message)
    }

    // Go: parser/parser.go:3548 parseFunctionBlock
    // PORT: Go `diagnosticMessage` can be nil; it is `Option<&'static Message>`.
    pub fn parse_function_block(
        &mut self,
        flags: ParseFlags,
        diagnostic_message: Option<&'static crate::diagnostics::Message>,
    ) -> Node {
        let save_context_flags = self.context_flags;
        let save_has_await_identifier = self.statement_has_await_identifier;
        self.set_context_flags(
            NodeFlags::YIELD_CONTEXT,
            flags.intersects(ParseFlags::YIELD),
        );
        self.set_context_flags(
            NodeFlags::AWAIT_CONTEXT,
            flags.intersects(ParseFlags::AWAIT),
        );
        // We may be in a [Decorator] context when parsing a function expression or
        // arrow function. The body of the function is not in [Decorator] context.
        self.set_context_flags(NodeFlags::DECORATOR_CONTEXT, false);
        let block = self.parse_block(
            flags.intersects(ParseFlags::IGNORE_MISSING_OPEN_BRACE),
            diagnostic_message,
        );
        self.context_flags = save_context_flags;
        self.statement_has_await_identifier = save_has_await_identifier;
        block
    }
}
