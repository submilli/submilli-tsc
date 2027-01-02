//! Type nodes, type members, signatures and parameters.

use crate::frontend::prelude::*;

impl<'a> Parser<'a> {
    // TYPES

    // Go: parser/parser.go:2659 parseType
    pub fn parse_type(&mut self) -> Node {
        self.nested(Self::parse_type_level)
    }

    /// The body of this Go function, one guarded level of the parser's
    /// recursion in (`Parser::nested`, D-070).
    fn parse_type_level(&mut self) -> Node {
        let save_context_flags = self.context_flags;
        self.set_context_flags(NodeFlags::TYPE_EXCLUDES_FLAGS, false);
        let mut type_node;
        if self.is_start_of_function_type_or_constructor_type() {
            type_node = self.parse_function_or_constructor_type();
        } else {
            let pos = self.node_pos();
            type_node = self.parse_union_type_or_higher();
            if !self.in_disallow_conditional_types_context()
                && !self.has_preceding_line_break()
                && self.parse_optional(SyntaxKind::ExtendsKeyword)
            {
                // The type following 'extends' is not permitted to be another conditional type
                let extends_type = self.do_in_context(
                    NodeFlags::DISALLOW_CONDITIONAL_TYPES_CONTEXT,
                    true,
                    Parser::parse_type,
                );
                self.parse_expected(SyntaxKind::QuestionToken);
                let true_type = self.do_in_context(
                    NodeFlags::DISALLOW_CONDITIONAL_TYPES_CONTEXT,
                    false,
                    Parser::parse_type,
                );
                self.parse_expected(SyntaxKind::ColonToken);
                let false_type = self.do_in_context(
                    NodeFlags::DISALLOW_CONDITIONAL_TYPES_CONTEXT,
                    false,
                    Parser::parse_type,
                );
                let conditional_type = self.factory.new_conditional_type_node(
                    type_node,
                    extends_type,
                    true_type,
                    false_type,
                );
                self.finish_node(conditional_type, pos);
                type_node = conditional_type;
            }
        }
        self.context_flags = save_context_flags;
        type_node
    }

    // Go: parser/parser.go:2684 parseUnionTypeOrHigher
    pub fn parse_union_type_or_higher(&mut self) -> Node {
        self.parse_union_or_intersection_type(
            SyntaxKind::BarToken,
            Parser::parse_intersection_type_or_higher,
        )
    }

    // Go: parser/parser.go:2688 parseIntersectionTypeOrHigher
    pub fn parse_intersection_type_or_higher(&mut self) -> Node {
        self.parse_union_or_intersection_type(
            SyntaxKind::AmpersandToken,
            Parser::parse_type_operator_or_higher,
        )
    }

    // Go: parser/parser.go:2692 parseUnionOrIntersectionType
    pub fn parse_union_or_intersection_type(
        &mut self,
        operator: SyntaxKind,
        parse_constituent_type: fn(&mut Parser<'a>) -> Node,
    ) -> Node {
        let pos = self.node_pos();
        let is_union_type = operator == SyntaxKind::BarToken;
        let has_leading_operator = self.parse_optional(operator);
        let mut type_node = if has_leading_operator {
            self.parse_function_or_constructor_type_to_error(is_union_type, parse_constituent_type)
        } else {
            parse_constituent_type(self)
        };
        if self.token == operator || has_leading_operator {
            let mut types: Vec<Node> = Vec::with_capacity(8);
            types.push(type_node);
            while self.parse_optional(operator) {
                let t = self.parse_function_or_constructor_type_to_error(
                    is_union_type,
                    parse_constituent_type,
                );
                types.push(t);
            }
            // PORT: Go `p.nodeSliceArena.Clone(types)` copies into the arena; the list copies the slice.
            let end = self.node_pos();
            let list = self.new_node_list(TextRange::new(pos, end), &types);
            type_node = self.create_union_or_intersection_type_node(operator, list);
            self.finish_node(type_node, pos);
        }
        type_node
    }

    // Go: parser/parser.go:2714 createUnionOrIntersectionTypeNode
    pub fn create_union_or_intersection_type_node(
        &mut self,
        operator: SyntaxKind,
        types: NodeList,
    ) -> Node {
        match operator {
            SyntaxKind::BarToken => self.factory.new_union_type_node(types),
            SyntaxKind::AmpersandToken => self.factory.new_intersection_type_node(types),
            // Go panics: the callers pass `|` or `&`.
            _ => {
                self.fail("Unhandled case in createUnionOrIntersectionType");
                self.factory.new_union_type_node(types)
            }
        }
    }

    // Go: parser/parser.go:2725 parseTypeOperatorOrHigher
    pub fn parse_type_operator_or_higher(&mut self) -> Node {
        self.nested(Self::parse_type_operator_or_higher_level)
    }

    /// The body of this Go function, one guarded level of the parser's
    /// recursion in (`Parser::nested`, D-070).
    fn parse_type_operator_or_higher_level(&mut self) -> Node {
        let operator = self.token;
        match operator {
            SyntaxKind::KeyOfKeyword | SyntaxKind::UniqueKeyword | SyntaxKind::ReadonlyKeyword => {
                return self.parse_type_operator(operator);
            }
            SyntaxKind::InferKeyword => {
                return self.parse_infer_type();
            }
            _ => {}
        }
        self.do_in_context(
            NodeFlags::DISALLOW_CONDITIONAL_TYPES_CONTEXT,
            false,
            Parser::parse_postfix_type_or_higher,
        )
    }

    // Go: parser/parser.go:2736 parseTypeOperator
    pub fn parse_type_operator(&mut self, operator: SyntaxKind) -> Node {
        let pos = self.node_pos();
        self.parse_expected(operator);
        let type_node = self.parse_type_operator_or_higher();
        let node = self.factory.new_type_operator_node(operator, type_node);
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:2742 parseInferType
    pub fn parse_infer_type(&mut self) -> Node {
        let pos = self.node_pos();
        self.parse_expected(SyntaxKind::InferKeyword);
        let type_parameter = self.parse_type_parameter_of_infer_type();
        let node = self.factory.new_infer_type_node(type_parameter);
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:2748 parseTypeParameterOfInferType
    pub fn parse_type_parameter_of_infer_type(&mut self) -> Node {
        let pos = self.node_pos();
        let name = self.parse_identifier();
        let constraint = self.try_parse_constraint_of_infer_type();
        let node = self.factory.new_type_parameter_declaration(
            ModifierList::NIL, /*modifiers*/
            name,
            constraint,
            Node::NIL, /*expression*/
            Node::NIL, /*defaultType*/
        );
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:2755 tryParseConstraintOfInferType
    pub fn try_parse_constraint_of_infer_type(&mut self) -> Node {
        let state = self.mark();
        if self.parse_optional(SyntaxKind::ExtendsKeyword) {
            let constraint = self.do_in_context(
                NodeFlags::DISALLOW_CONDITIONAL_TYPES_CONTEXT,
                true,
                Parser::parse_type,
            );
            if self.in_disallow_conditional_types_context()
                || self.token != SyntaxKind::QuestionToken
            {
                return constraint;
            }
        }
        self.rewind(state);
        Node::NIL
    }

    // Go: parser/parser.go:2767 parsePostfixTypeOrHigher
    pub fn parse_postfix_type_or_higher(&mut self) -> Node {
        let pos = self.node_pos();
        let mut type_node = self.parse_non_array_type();
        while !self.has_preceding_line_break() {
            match self.token {
                SyntaxKind::ExclamationToken => {
                    self.next_token();
                    let node = self.factory.new_js_doc_non_nullable_type(type_node);
                    type_node = self.finish_node(node, pos);
                }
                SyntaxKind::QuestionToken => {
                    // If next token is start of a type we have a conditional type
                    if self.look_ahead(Parser::next_is_start_of_type) {
                        return type_node;
                    }
                    self.next_token();
                    let node = self.factory.new_js_doc_nullable_type(type_node);
                    type_node = self.finish_node(node, pos);
                }
                SyntaxKind::OpenBracketToken => {
                    self.parse_expected(SyntaxKind::OpenBracketToken);
                    if self.is_start_of_type(false /*isStartOfParameter*/) {
                        let index_type = self.parse_type();
                        self.parse_expected(SyntaxKind::CloseBracketToken);
                        let node = self
                            .factory
                            .new_indexed_access_type_node(type_node, index_type);
                        type_node = self.finish_node(node, pos);
                    } else {
                        self.parse_expected(SyntaxKind::CloseBracketToken);
                        let node = self.factory.new_array_type_node(type_node);
                        type_node = self.finish_node(node, pos);
                    }
                }
                _ => return type_node,
            }
        }
        type_node
    }

    // Go: parser/parser.go:2799 nextIsStartOfType
    pub fn next_is_start_of_type(&mut self) -> bool {
        self.next_token();
        self.is_start_of_type(false /*inStartOfParameter*/)
    }

    // Go: parser/parser.go:2804 parseNonArrayType
    pub fn parse_non_array_type(&mut self) -> Node {
        match self.token {
            SyntaxKind::AnyKeyword
            | SyntaxKind::UnknownKeyword
            | SyntaxKind::StringKeyword
            | SyntaxKind::NumberKeyword
            | SyntaxKind::BigIntKeyword
            | SyntaxKind::SymbolKeyword
            | SyntaxKind::BooleanKeyword
            | SyntaxKind::UndefinedKeyword
            | SyntaxKind::NeverKeyword
            | SyntaxKind::ObjectKeyword => {
                let state = self.mark();
                let keyword_type_node = self.parse_keyword_type_node();
                // If these are followed by a dot then parse these out as a dotted type reference instead
                if self.token != SyntaxKind::DotToken {
                    return keyword_type_node;
                }
                self.rewind(state);
                self.parse_type_reference()
            }
            SyntaxKind::AsteriskEqualsToken => {
                // If there is '*=', treat it as * followed by postfix =
                self.scanner.re_scan_asterisk_equals_token();
                // PORT: Go `fallthrough` into the AsteriskToken case.
                self.parse_js_doc_all_type()
            }
            SyntaxKind::AsteriskToken => self.parse_js_doc_all_type(),
            SyntaxKind::QuestionQuestionToken => {
                // If there is '??', treat it as prefix-'?' in JSDoc type.
                self.scanner.re_scan_question_token();
                // PORT: Go `fallthrough` into the QuestionToken case.
                self.parse_js_doc_nullable_type()
            }
            SyntaxKind::QuestionToken => self.parse_js_doc_nullable_type(),
            SyntaxKind::ExclamationToken => self.parse_js_doc_non_nullable_type(),
            SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::StringLiteral
            | SyntaxKind::NumericLiteral
            | SyntaxKind::BigIntLiteral
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::NullKeyword => self.parse_literal_type_node(false /*negative*/),
            SyntaxKind::MinusToken => {
                if self.look_ahead(Parser::next_token_is_numeric_or_big_int_literal) {
                    return self.parse_literal_type_node(true /*negative*/);
                }
                self.parse_type_reference()
            }
            SyntaxKind::VoidKeyword => self.parse_keyword_type_node(),
            SyntaxKind::ThisKeyword => {
                let this_keyword = self.parse_this_type_node();
                if self.token == SyntaxKind::IsKeyword && !self.has_preceding_line_break() {
                    return self.parse_this_type_predicate(this_keyword);
                }
                this_keyword
            }
            SyntaxKind::TypeOfKeyword => {
                if self.look_ahead(Parser::next_is_start_of_type_of_import_type) {
                    return self.parse_import_type();
                }
                self.parse_type_query()
            }
            SyntaxKind::OpenBraceToken => {
                if self.look_ahead(Parser::next_is_start_of_mapped_type) {
                    return self.parse_mapped_type();
                }
                self.parse_type_literal()
            }
            SyntaxKind::OpenBracketToken => self.parse_tuple_type(),
            SyntaxKind::OpenParenToken => self.parse_parenthesized_type(),
            SyntaxKind::ImportKeyword => self.parse_import_type(),
            SyntaxKind::AssertsKeyword => {
                if self.look_ahead(Parser::next_token_is_identifier_or_keyword_on_same_line) {
                    return self.parse_asserts_type_predicate();
                }
                self.parse_type_reference()
            }
            SyntaxKind::TemplateHead => self.parse_template_type(),
            _ => self.parse_type_reference(),
        }
    }
}

// PORT: Go reads `p.diagnostics` directly. The parser and the scanner share
// the diagnostics through `Rc<ParseDiagnostics>` (contract 4.5).
// These two helpers are the only places in this file that touch that store.
fn diagnostics_len(p: &Parser<'_>) -> usize {
    p.diagnostics.len()
}

// PORT: Go repeats this block in parseImportType and parseImportAttributes:
//
//	if len(p.diagnostics) != 0 {
//		lastDiagnostic := p.diagnostics[len(p.diagnostics)-1]
//		if lastDiagnostic.Code() == diagnostics.X_0_expected.Code() {
//			related := ast.NewDiagnostic(nil, core.NewTextRange(openBracePosition, openBracePosition), diagnostics.The_parser_expected_to_find_a_1_to_match_the_0_token_here, "{", "}")
//			lastDiagnostic.AddRelatedInfo(related)
//		}
//	}
//
// Both copies call this helper. Go changes the diagnostic through its pointer;
// Rust changes the stored diagnostic in place.
fn add_related_brace_info_to_last_diagnostic(p: &Parser<'_>, open_brace_position: i32) {
    if p.diagnostics.last_code() == Some(diag::X_0_expected.code().cast_signed()) {
        let related = new_diagnostic(
            Node::NIL,
            TextRange::new(open_brace_position, open_brace_position),
            diag::The_parser_expected_to_find_a_1_to_match_the_0_token_here,
            args!["{", "}"],
        );
        p.diagnostics.add_related_info_to_last(related);
    }
}

impl<'a> Parser<'a> {
    // Go: parser/parser.go:2874 parseKeywordTypeNode
    pub fn parse_keyword_type_node(&mut self) -> Node {
        let pos = self.node_pos();
        let result = self.factory.new_keyword_type_node(self.token);
        self.next_token();
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:2881 parseThisTypeNode
    pub fn parse_this_type_node(&mut self) -> Node {
        let pos = self.node_pos();
        self.next_token();
        let result = self.factory.new_this_type_node();
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:2887 parseThisTypePredicate
    pub fn parse_this_type_predicate(&mut self, lhs: Node) -> Node {
        self.next_token();
        let type_node = self.parse_type();
        let result = self.factory.new_type_predicate_node(
            Node::NIL, /*assertsModifier*/
            lhs,
            type_node,
        );
        self.finish_node(result, lhs.pos(self.ast))
    }

    // Go: parser/parser.go:2892 parseJSDocAllType
    pub fn parse_js_doc_all_type(&mut self) -> Node {
        let pos = self.node_pos();
        self.next_token();
        let result = self.factory.new_js_doc_all_type();
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:2898 parseJSDocNonNullableType
    pub fn parse_js_doc_non_nullable_type(&mut self) -> Node {
        let pos = self.node_pos();
        self.next_token();
        let type_node = self.parse_type_operator_or_higher();
        let result = self.factory.new_js_doc_non_nullable_type(type_node);
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:2904 parseJSDocNullableType
    pub fn parse_js_doc_nullable_type(&mut self) -> Node {
        let pos = self.node_pos();
        // skip the ?
        self.next_token();
        let type_node = self.parse_type_operator_or_higher();
        let result = self.factory.new_js_doc_nullable_type(type_node);
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:2911 parseJSDocType
    pub fn parse_js_doc_type(&mut self) -> Node {
        self.scanner.set_skip_js_doc_leading_asterisks(true);
        let pos = self.node_pos();

        let has_dot_dot_dot = self.parse_optional(SyntaxKind::DotDotDotToken);
        let mut t = self.parse_type_or_type_predicate();
        self.scanner.set_skip_js_doc_leading_asterisks(false);
        if has_dot_dot_dot {
            let variadic = self.factory.new_js_doc_variadic_type(t);
            t = self.finish_node(variadic, pos);
        }
        if self.token == SyntaxKind::EqualsToken {
            self.next_token();
            let optional = self.factory.new_js_doc_optional_type(t);
            return self.finish_node(optional, pos);
        }
        t
    }

    // Go: parser/parser.go:2928 parseLiteralTypeNode
    pub fn parse_literal_type_node(&mut self, negative: bool) -> Node {
        let pos = self.node_pos();
        if negative {
            self.next_token();
        }
        let mut expression = if self.token == SyntaxKind::TrueKeyword
            || self.token == SyntaxKind::FalseKeyword
            || self.token == SyntaxKind::NullKeyword
        {
            self.parse_keyword_expression()
        } else {
            self.parse_literal_expression()
        };
        if negative {
            let prefix = self
                .factory
                .new_prefix_unary_expression(SyntaxKind::MinusToken, expression);
            expression = self.finish_node(prefix, pos);
        }
        let result = self.factory.new_literal_type_node(expression);
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:2945 parseTypeReference
    pub fn parse_type_reference(&mut self) -> Node {
        let pos = self.node_pos();
        let type_name = self.parse_entity_name_of_type_reference();
        let type_arguments = self.parse_type_arguments_of_type_reference();
        let result = self
            .factory
            .new_type_reference_node(type_name, type_arguments);
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:2950 parseEntityNameOfTypeReference
    pub fn parse_entity_name_of_type_reference(&mut self) -> Node {
        self.parse_entity_name(
            true,  /*allowReservedWords*/
            false, /*allowPrivateName*/
            Some(diag::Type_expected),
        )
    }

    // Go: parser/parser.go:2954 parseEntityName
    // PORT: Go `diagnosticMessage` can be nil; it is `Option<&'static Message>`.
    pub fn parse_entity_name(
        &mut self,
        allow_reserved_words: bool,
        allow_private_name: bool,
        diagnostic_message: Option<&'static crate::diagnostics::Message>,
    ) -> Node {
        let pos = self.node_pos();
        let mut entity = if allow_reserved_words {
            self.parse_identifier_name_with_diagnostic(diagnostic_message)
        } else {
            self.parse_identifier_with_diagnostic(diagnostic_message, None)
        };
        while self.parse_optional(SyntaxKind::DotToken) {
            if self.token == SyntaxKind::LessThanToken {
                // The entity is part of a JSDoc-style generic. We will use the gap between `typeName` and
                // `typeArguments` to report it as a grammar error in the checker.
                break;
            }
            let right = self.parse_right_side_of_dot(
                allow_reserved_words,
                allow_private_name,
                true, /*allowUnicodeEscapeSequenceInIdentifierName*/
            );
            let qualified = self.factory.new_qualified_name(entity, right);
            entity = self.finish_node(qualified, pos);
        }
        entity
    }

    // Go: parser/parser.go:2973 parseRightSideOfDot
    pub fn parse_right_side_of_dot(
        &mut self,
        allow_identifier_names: bool,
        allow_private_identifiers: bool,
        allow_unicode_escape_sequence_in_identifier_name: bool,
    ) -> Node {
        // Technically a keyword is valid here as all identifiers and keywords are identifier names.
        // However, often we'll encounter this in error situations when the identifier or keyword
        // is actually starting another valid construct.
        //
        // So, we check for the following specific case:
        //
        //      name.
        //      identifierOrKeyword identifierNameOrKeyword
        //
        // Note: the newlines are important here.  For example, if that above code
        // were rewritten into:
        //
        //      name.identifierOrKeyword
        //      identifierNameOrKeyword
        //
        // Then we would consider it valid.  That's because ASI would take effect and
        // the code would be implicitly: "name.identifierOrKeyword; identifierNameOrKeyword".
        // In the first case though, ASI will not take effect because there is not a
        // line terminator after the identifier or keyword.
        if self.has_preceding_line_break()
            && token_is_identifier_or_keyword(self.token)
            && self.look_ahead(&mut Self::next_token_is_identifier_or_keyword_on_same_line)
        {
            // Report that we need an identifier.  However, report it right after the dot,
            // and not on the next token.  This is because the next token might actually
            // be an identifier and the error would be quite confusing.
            let pos = self.node_pos();
            self.parse_error_at(pos, pos, diag::Identifier_expected, args![]);
            return self.create_missing_identifier();
        }
        if self.token == SyntaxKind::PrivateIdentifier {
            let node = self.parse_private_identifier();
            if allow_private_identifiers {
                return node;
            }
            let pos = self.node_pos();
            self.parse_error_at(pos, pos, diag::Identifier_expected, args![]);
            return self.create_missing_identifier();
        }
        if allow_identifier_names {
            if allow_unicode_escape_sequence_in_identifier_name {
                return self.parse_identifier_name();
            }
            return self.parse_identifier_name_error_on_unicode_escape_sequence();
        }
        let save_has_await_identifier = self.statement_has_await_identifier;
        let id = self.parse_identifier();
        self.statement_has_await_identifier = save_has_await_identifier;
        id
    }

    // Go: parser/parser.go:3060 parseTypeArgumentsOfTypeReference
    pub fn parse_type_arguments_of_type_reference(&mut self) -> NodeList {
        if !self.has_preceding_line_break()
            && self.re_scan_less_than_token() == SyntaxKind::LessThanToken
        {
            return self.parse_type_arguments();
        }
        NodeList::NIL
    }

    // Go: parser/parser.go:3067 parseTypeArguments
    pub fn parse_type_arguments(&mut self) -> NodeList {
        if self.token == SyntaxKind::LessThanToken {
            return self.parse_bracketed_list(
                ParsingContext::TypeArguments,
                &mut Self::parse_type,
                SyntaxKind::LessThanToken,
                SyntaxKind::GreaterThanToken,
            );
        }
        NodeList::NIL
    }

    // Go: parser/parser.go:3074 nextIsStartOfTypeOfImportType
    pub fn next_is_start_of_type_of_import_type(&mut self) -> bool {
        self.next_token();
        self.token == SyntaxKind::ImportKeyword
    }

    // Go: parser/parser.go:3079 parseImportType
    pub fn parse_import_type(&mut self) -> Node {
        self.source_flags |= NodeFlags::POSSIBLY_CONTAINS_DYNAMIC_IMPORT;
        let pos = self.node_pos();
        let is_type_of = self.parse_optional(SyntaxKind::TypeOfKeyword);
        self.parse_expected(SyntaxKind::ImportKeyword);
        self.parse_expected(SyntaxKind::OpenParenToken);
        let type_node = self.parse_type();
        let mut attributes = Node::NIL;
        if self.parse_optional(SyntaxKind::CommaToken) {
            let open_brace_position = self.scanner.token_start();
            self.parse_expected(SyntaxKind::OpenBraceToken);
            let current_token = self.token;
            if current_token == SyntaxKind::WithKeyword
                || current_token == SyntaxKind::AssertKeyword
            {
                if current_token == SyntaxKind::AssertKeyword {
                    self.parse_error_at_current_token(
                        diag::Import_assertions_have_been_replaced_by_import_attributes_Use_with_instead_of_assert,
                        args![],
                    );
                }
                self.next_token();
            } else {
                self.parse_error_at_current_token(
                    diag::X_0_expected,
                    args![token_to_string(SyntaxKind::WithKeyword)],
                );
            }
            self.parse_expected(SyntaxKind::ColonToken);
            attributes = self.parse_import_attributes(current_token, true /*skipKeyword*/);
            self.parse_optional(SyntaxKind::CommaToken);
            if !self.parse_expected(SyntaxKind::CloseBraceToken) {
                add_related_brace_info_to_last_diagnostic(self, open_brace_position);
            }
        }
        self.parse_expected(SyntaxKind::CloseParenToken);
        let mut qualifier = Node::NIL;
        if self.parse_optional(SyntaxKind::DotToken) {
            qualifier = self.parse_entity_name_of_type_reference();
        }
        let type_arguments = self.parse_type_arguments_of_type_reference();
        let result = self.factory.new_import_type_node(
            is_type_of,
            type_node,
            attributes,
            qualifier,
            type_arguments,
        );
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:3121 parseImportAttribute
    pub fn parse_import_attribute(&mut self) -> Node {
        let pos = self.node_pos();
        let mut name = Node::NIL;
        if token_is_identifier_or_keyword(self.token) {
            name = self.parse_identifier_name();
        } else if self.token == SyntaxKind::StringLiteral {
            name = self.parse_literal_expression();
        }
        if name.is_some() {
            self.parse_expected(SyntaxKind::ColonToken);
        } else {
            self.parse_error_at_current_token(diag::Identifier_or_string_literal_expected, args![]);
        }
        let value = self.parse_assignment_expression_or_higher();
        let result = self.factory.new_import_attribute(name, value);
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:3138 parseImportAttributes
    pub fn parse_import_attributes(&mut self, token: SyntaxKind, skip_keyword: bool) -> Node {
        let pos = self.node_pos();
        if !skip_keyword {
            self.parse_expected(token);
        }
        let elements;
        let mut multi_line = false;
        let open_brace_position = self.scanner.token_start();
        if self.parse_expected(SyntaxKind::OpenBraceToken) {
            multi_line = self.has_preceding_line_break();
            elements = self.parse_delimited_list(
                ParsingContext::ImportAttributes,
                &mut Self::parse_import_attribute,
            );
            if !self.parse_expected(SyntaxKind::CloseBraceToken) {
                add_related_brace_info_to_last_diagnostic(self, open_brace_position);
            }
        } else {
            elements = self.parse_empty_node_list();
        }
        let result = self
            .factory
            .new_import_attributes(token, elements, multi_line);
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:3164 parseTypeQuery
    pub fn parse_type_query(&mut self) -> Node {
        let pos = self.node_pos();
        self.parse_expected(SyntaxKind::TypeOfKeyword);
        let entity_name = self.parse_entity_name(
            true, /*allowReservedWords*/
            true, /*allowPrivateName*/
            None,
        );
        // Make sure we perform ASI to prevent parsing the next line's type arguments as part of an instantiation expression
        let mut type_arguments = NodeList::NIL;
        if !self.has_preceding_line_break() {
            type_arguments = self.parse_type_arguments();
        }
        let result = self
            .factory
            .new_type_query_node(entity_name, type_arguments);
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:3176 nextIsStartOfMappedType
    pub fn next_is_start_of_mapped_type(&mut self) -> bool {
        self.next_token();
        if self.token == SyntaxKind::PlusToken || self.token == SyntaxKind::MinusToken {
            return self.next_token() == SyntaxKind::ReadonlyKeyword;
        }
        if self.token == SyntaxKind::ReadonlyKeyword {
            self.next_token();
        }
        self.token == SyntaxKind::OpenBracketToken
            && self.next_token_is_identifier()
            && self.next_token() == SyntaxKind::InKeyword
    }

    // Go: parser/parser.go:3187 parseMappedType
    pub fn parse_mapped_type(&mut self) -> Node {
        let pos = self.node_pos();
        self.parse_expected(SyntaxKind::OpenBraceToken);
        let mut readonly_token = Node::NIL; // ReadonlyKeyword | PlusToken | MinusToken
        if self.token == SyntaxKind::ReadonlyKeyword
            || self.token == SyntaxKind::PlusToken
            || self.token == SyntaxKind::MinusToken
        {
            readonly_token = self.parse_token_node();
            if readonly_token.kind(self.ast) != SyntaxKind::ReadonlyKeyword {
                self.parse_expected(SyntaxKind::ReadonlyKeyword);
            }
        }
        self.parse_expected(SyntaxKind::OpenBracketToken);
        let type_parameter = self.parse_mapped_type_parameter();
        let mut name_type = Node::NIL;
        if self.parse_optional(SyntaxKind::AsKeyword) {
            name_type = self.parse_type();
        }
        self.parse_expected(SyntaxKind::CloseBracketToken);
        let mut question_token = Node::NIL; // QuestionToken | PlusToken | MinusToken
        if self.token == SyntaxKind::QuestionToken
            || self.token == SyntaxKind::PlusToken
            || self.token == SyntaxKind::MinusToken
        {
            question_token = self.parse_token_node();
            if question_token.kind(self.ast) != SyntaxKind::QuestionToken {
                self.parse_expected(SyntaxKind::QuestionToken);
            }
        }
        let type_node = self.parse_type_annotation();
        self.parse_semicolon();
        let members = self.parse_list(ParsingContext::TypeMembers, &mut Self::parse_type_member);
        self.parse_expected(SyntaxKind::CloseBraceToken);
        let result = self.factory.new_mapped_type_node(
            readonly_token,
            type_parameter,
            name_type,
            question_token,
            type_node,
            members,
        );
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:3218 parseMappedTypeParameter
    pub fn parse_mapped_type_parameter(&mut self) -> Node {
        let pos = self.node_pos();
        let name = self.parse_identifier_name();
        self.parse_expected(SyntaxKind::InKeyword);
        let type_node = self.parse_type();
        let result = self.factory.new_type_parameter_declaration(
            ModifierList::NIL, /*modifiers*/
            name,
            type_node,
            Node::NIL, /*expression*/
            Node::NIL, /*defaultType*/
        );
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:3226 parseTypeMember
    pub fn parse_type_member(&mut self) -> Node {
        if self.token == SyntaxKind::OpenParenToken || self.token == SyntaxKind::LessThanToken {
            return self.parse_signature_member(SyntaxKind::CallSignature);
        }
        if self.token == SyntaxKind::NewKeyword
            && self.look_ahead(&mut Self::next_token_is_open_paren_or_less_than)
        {
            return self.parse_signature_member(SyntaxKind::ConstructSignature);
        }
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        let modifiers = self.parse_modifiers();
        if self.parse_contextual_modifier(SyntaxKind::GetKeyword) {
            return self.parse_accessor_member(
                pos,
                jsdoc,
                modifiers,
                SyntaxKind::GetAccessor,
                ParseFlags::TYPE,
            );
        }
        if self.parse_contextual_modifier(SyntaxKind::SetKeyword) {
            return self.parse_accessor_member(
                pos,
                jsdoc,
                modifiers,
                SyntaxKind::SetAccessor,
                ParseFlags::TYPE,
            );
        }
        if self.is_index_signature() {
            return self.parse_index_signature_declaration(pos, jsdoc, modifiers);
        }
        self.parse_property_or_method_signature(pos, jsdoc, modifiers)
    }

    // Out of line: `parse_type_member` is on the recursion of nested type
    // members, and with the accessor parse inlined it lowers the deepest input
    // that fits the stack (ARC-006). Object literals and classes call
    // `parse_accessor_declaration` directly, as before.
    #[inline(never)]
    fn parse_accessor_member(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
        kind: SyntaxKind,
        flags: ParseFlags,
    ) -> Node {
        self.parse_accessor_declaration(pos, jsdoc, modifiers, kind, flags)
    }

    // Go: parser/parser.go:3248 nextTokenIsOpenParenOrLessThan
    pub fn next_token_is_open_paren_or_less_than(&mut self) -> bool {
        self.next_token();
        self.token == SyntaxKind::OpenParenToken || self.token == SyntaxKind::LessThanToken
    }

    // Go: parser/parser.go:3253 parseSignatureMember
    pub fn parse_signature_member(&mut self, kind: SyntaxKind) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        if kind == SyntaxKind::ConstructSignature {
            self.parse_expected(SyntaxKind::NewKeyword);
        }
        let type_parameters = self.parse_type_parameters();
        let parameters = self.parse_parameters(ParseFlags::TYPE);
        let type_node = self.parse_return_type(SyntaxKind::ColonToken, true /*isType*/);
        self.parse_type_member_semicolon();
        let result = if kind == SyntaxKind::CallSignature {
            self.factory
                .new_call_signature_declaration(type_parameters, parameters, type_node)
        } else {
            self.factory
                .new_construct_signature_declaration(type_parameters, parameters, type_node)
        };
        self.finish_node(result, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:3274 parseTypeParameters
    // Out of line: this function is on the recursion of nested type members, and
    // inlined it lowers the deepest input that fits the stack (ARC-006).
    #[inline(never)]
    pub fn parse_type_parameters(&mut self) -> NodeList {
        if self.token == SyntaxKind::LessThanToken {
            return self.parse_bracketed_list(
                ParsingContext::TypeParameters,
                &mut Self::parse_type_parameter,
                SyntaxKind::LessThanToken,
                SyntaxKind::GreaterThanToken,
            );
        }
        NodeList::NIL
    }

    // Go: parser/parser.go:3281 parseTypeParameter
    pub fn parse_type_parameter(&mut self) -> Node {
        let pos = self.node_pos();
        let modifiers = self.parse_modifiers_ex(
            false, /*allowDecorators*/
            true,  /*permitConstAsModifier*/
            false, /*stopOnStartOfClassStaticBlock*/
        );
        let name = self.parse_identifier();
        let mut constraint = Node::NIL;
        let mut expression = Node::NIL;
        if self.parse_optional(SyntaxKind::ExtendsKeyword) {
            // It's not uncommon for people to write improper constraints to a generic.  If the
            // user writes a constraint that is an expression and not an actual type, then parse
            // it out as an expression (so we can recover well), but report that a type is needed
            // instead.
            if self.is_start_of_type(false /*inStartOfParameter*/) || !self.is_start_of_expression()
            {
                constraint = self.parse_type();
            } else {
                // It was not a type, and it looked like an expression.  Parse out an expression
                // here so we recover well.  Note: it is important that we call parseUnaryExpression
                // and not parseExpression here.  If the user has:
                //
                //      <T extends "">
                //
                // We do *not* want to consume the `>` as we're consuming the expression for "".
                expression = self.parse_unary_expression_or_higher();
            }
        }
        let mut default_type = Node::NIL;
        if self.parse_optional(SyntaxKind::EqualsToken) {
            default_type = self.parse_type();
        }
        let result = self.factory.new_type_parameter_declaration(
            modifiers,
            name,
            constraint,
            expression,
            default_type,
        );
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:3313 parseParameters
    // Out of line: this function is on the recursion of nested type members, and
    // inlined it lowers the deepest input that fits the stack (ARC-006).
    #[inline(never)]
    pub fn parse_parameters(&mut self, flags: ParseFlags) -> NodeList {
        // FormalParameters [Yield,Await]: (modified)
        //      [empty]
        //      FormalParameterList[?Yield,Await]
        //
        // FormalParameter[Yield,Await]: (modified)
        //      BindingElement[?Yield,Await]
        //
        // BindingElement [Yield,Await]: (modified)
        //      SingleNameBinding[?Yield,?Await]
        //      BindingPattern[?Yield,?Await]Initializer [In, ?Yield,?Await] opt
        //
        // SingleNameBinding [Yield,Await]:
        //      BindingIdentifier[?Yield,?Await]Initializer [In, ?Yield,?Await] opt
        if self.parse_expected(SyntaxKind::OpenParenToken) {
            let parameters = self.parse_parameters_worker(flags, true /*allowAmbiguity*/);
            self.parse_expected(SyntaxKind::CloseParenToken);
            return parameters;
        }
        self.create_missing_list()
    }

    // Go: parser/parser.go:3335 parseParametersWorker
    pub fn parse_parameters_worker(
        &mut self,
        flags: ParseFlags,
        allow_ambiguity: bool,
    ) -> NodeList {
        // FormalParameters [Yield,Await]: (modified)
        //      [empty]
        //      FormalParameterList[?Yield,Await]
        //
        // FormalParameter[Yield,Await]: (modified)
        //      BindingElement[?Yield,Await]
        //
        // BindingElement [Yield,Await]: (modified)
        //      SingleNameBinding[?Yield,?Await]
        //      BindingPattern[?Yield,?Await]Initializer [In, ?Yield,?Await] opt
        //
        // SingleNameBinding [Yield,Await]:
        //      BindingIdentifier[?Yield,?Await]Initializer [In, ?Yield,?Await] opt
        let in_await_context = self.context_flags.intersects(NodeFlags::AWAIT_CONTEXT);
        let save_context_flags = self.context_flags;
        self.set_context_flags(
            NodeFlags::YIELD_CONTEXT,
            flags.intersects(ParseFlags::YIELD),
        );
        self.set_context_flags(
            NodeFlags::AWAIT_CONTEXT,
            flags.intersects(ParseFlags::AWAIT),
        );
        let parameters = self
            .parse_delimited_list(ParsingContext::Parameters, &mut |p: &mut Parser<'a>| {
                p.parse_parameter_ex(in_await_context, allow_ambiguity)
            });
        self.context_flags = save_context_flags;
        parameters
    }

    // Go: parser/parser.go:3364 parseParameter
    pub fn parse_parameter(&mut self) -> Node {
        self.parse_parameter_ex(
            false, /*inOuterAwaitContext*/
            true,  /*allowAmbiguity*/
        )
    }

    // Go: parser/parser.go:3368 parseParameterEx
    pub fn parse_parameter_ex(
        &mut self,
        in_outer_await_context: bool,
        allow_ambiguity: bool,
    ) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        // FormalParameter [Yield,Await]:
        //      BindingElement[?Yield,?Await]
        // Decorators are parsed in the outer [Await] context, the rest of the parameter is parsed in the function's [Await] context.
        let save_context_flags = self.context_flags;
        self.set_context_flags(NodeFlags::AWAIT_CONTEXT, in_outer_await_context);
        let modifiers = self.parse_modifiers_ex(
            true,  /*allowDecorators*/
            false, /*permitConstAsModifier*/
            false, /*stopOnStartOfClassStaticBlock*/
        );
        self.context_flags = save_context_flags;
        if self.token == SyntaxKind::ThisKeyword {
            let name = self.create_identifier(true /*isIdentifier*/);
            let type_node = self.parse_type_annotation();
            let result = self.factory.new_parameter_declaration(
                modifiers,
                Node::NIL, /*dotDotDotToken*/
                name,
                Node::NIL, /*questionToken*/
                type_node,
                Node::NIL, /*initializer*/
            );
            if modifiers.is_some() {
                let loc = modifiers.nodes(self.ast).get(0).loc(self.ast);
                self.parse_error_at_range(
                    loc,
                    diag::Neither_decorators_nor_modifiers_may_be_applied_to_this_parameters,
                    args![],
                );
            }
            let finished = self.finish_node(result, pos);
            self.with_js_doc(finished, jsdoc);
            return result;
        }
        let dot_dot_dot_token = self.parse_optional_token(SyntaxKind::DotDotDotToken);
        if !allow_ambiguity && !self.is_parameter_name_start() {
            return Node::NIL;
        }
        let name = self.parse_name_of_parameter(modifiers);
        let question_token = self.parse_optional_token(SyntaxKind::QuestionToken);
        let type_node = self.parse_type_annotation();
        let initializer = self.parse_initializer();
        let result = self.factory.new_parameter_declaration(
            modifiers,
            dot_dot_dot_token,
            name,
            question_token,
            type_node,
            initializer,
        );
        let finished = self.finish_node(result, pos);
        self.with_js_doc(finished, jsdoc);
        result
    }

    // Go: parser/parser.go:3409 isParameterNameStart
    pub fn is_parameter_name_start(&mut self) -> bool {
        // Be permissive about await and yield by calling isBindingIdentifier instead of isIdentifier; disallowing
        // them during a speculative parse leads to many more follow-on errors than allowing the function to parse then later
        // complaining about the use of the keywords.
        self.is_binding_identifier()
            || self.token == SyntaxKind::OpenBracketToken
            || self.token == SyntaxKind::OpenBraceToken
    }

    // Go: parser/parser.go:3416 parseNameOfParameter
    // `#[inline]`: inlined into `parse_parameter_ex`, on the recursion of
    // nested parameter types, as in the one crate (ARC-007, D-064).
    #[inline]
    pub fn parse_name_of_parameter(&mut self, modifiers: ModifierList) -> Node {
        // FormalParameter [Yield,Await]:
        //      BindingElement[?Yield,?Await]
        let name = self.parse_identifier_or_pattern_with_diagnostic(Some(
            diag::Private_identifiers_cannot_be_used_as_parameters,
        ));
        if name.loc(self.ast).len() == 0 && modifiers.is_nil() && is_modifier_kind(self.token) {
            // in cases like
            // 'use strict'
            // function foo(static)
            // isParameter('static') == true, because of isModifier('static')
            // however 'static' is not a legal identifier in a strict mode.
            // so result of this function will be Parameter (flags = 0, name = missing, type = undefined, initializer = undefined)
            // and current token will not change => parsing of the enclosing parameter list will last till the end of time (or OOM)
            // to avoid this we'll advance cursor to the next token.
            self.next_token();
        }
        name
    }

    // Go: parser/parser.go:3434 parseReturnType
    pub fn parse_return_type(&mut self, return_token: SyntaxKind, is_type: bool) -> Node {
        if self.should_parse_return_type(return_token, is_type) {
            return self.do_in_context(
                NodeFlags::DISALLOW_CONDITIONAL_TYPES_CONTEXT,
                false,
                &mut Self::parse_type_or_type_predicate,
            );
        }
        Node::NIL
    }

    // Go: parser/parser.go:3441 shouldParseReturnType
    pub fn should_parse_return_type(&mut self, return_token: SyntaxKind, is_type: bool) -> bool {
        if return_token == SyntaxKind::EqualsGreaterThanToken {
            self.parse_expected(return_token);
            return true;
        } else if self.parse_optional(SyntaxKind::ColonToken) {
            return true;
        } else if is_type && self.token == SyntaxKind::EqualsGreaterThanToken {
            // This is easy to get backward, especially in type contexts, so parse the type anyway
            self.parse_error_at_current_token(
                diag::X_0_expected,
                args![token_to_string(SyntaxKind::ColonToken)],
            );
            self.next_token();
            return true;
        }
        false
    }

    // Go: parser/parser.go:3456 parseTypeOrTypePredicate
    pub fn parse_type_or_type_predicate(&mut self) -> Node {
        if self.is_identifier() {
            let state = self.mark();
            let pos = self.node_pos();
            let id = self.parse_identifier();
            if self.token == SyntaxKind::IsKeyword && !self.has_preceding_line_break() {
                self.next_token();
                let type_node = self.parse_type();
                let result = self.factory.new_type_predicate_node(
                    Node::NIL, /*assertsModifier*/
                    id,
                    type_node,
                );
                return self.finish_node(result, pos);
            }
            self.rewind(state);
        }
        self.parse_type()
    }

    // Go: parser/parser.go:3470 parseTypeMemberSemicolon
    pub fn parse_type_member_semicolon(&mut self) {
        // We allow type members to be separated by commas or (possibly ASI) semicolons.
        // First check if it was a comma.  If so, we're done with the member.
        if self.parse_optional(SyntaxKind::CommaToken) {
            return;
        }
        // Didn't have a comma.  We must have a (possible ASI) semicolon.
        self.parse_semicolon();
    }

    // Go: parser/parser.go:3562 isIndexSignature
    pub fn is_index_signature(&mut self) -> bool {
        self.token == SyntaxKind::OpenBracketToken
            && self.look_ahead(&mut Self::next_is_unambiguously_index_signature)
    }

    // Go: parser/parser.go:3566 nextIsUnambiguouslyIndexSignature
    pub fn next_is_unambiguously_index_signature(&mut self) -> bool {
        // The only allowed sequence is:
        //
        //   [id:
        //
        // However, for error recovery, we also check the following cases:
        //
        //   [...
        //   [id,
        //   [id?,
        //   [id?:
        //   [id?]
        //   [public id
        //   [private id
        //   [protected id
        //   []
        //
        self.next_token();
        if self.token == SyntaxKind::DotDotDotToken || self.token == SyntaxKind::CloseBracketToken {
            return true;
        }
        if is_modifier_kind(self.token) {
            self.next_token();
            if self.is_identifier() {
                return true;
            }
        } else if !self.is_identifier() {
            return false;
        } else {
            // Skip the identifier
            self.next_token();
        }
        // A colon signifies a well formed indexer
        // A comma should be a badly formed indexer because comma expressions are not allowed
        // in computed properties.
        if self.token == SyntaxKind::ColonToken || self.token == SyntaxKind::CommaToken {
            return true;
        }
        // Question mark could be an indexer with an optional property,
        // or it could be a conditional expression in a computed property.
        if self.token != SyntaxKind::QuestionToken {
            return false;
        }
        // If any of the following tokens are after the question mark, it cannot
        // be a conditional expression, so treat it as an indexer.
        self.next_token();
        self.token == SyntaxKind::ColonToken
            || self.token == SyntaxKind::CommaToken
            || self.token == SyntaxKind::CloseBracketToken
    }

    // Go: parser/parser.go:3615 parseIndexSignatureDeclaration
    // Out of line: this function is on the recursion of nested type members, and
    // inlined it lowers the deepest input that fits the stack (ARC-006).
    #[inline(never)]
    pub fn parse_index_signature_declaration(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
    ) -> Node {
        let parameters = self.parse_index_signature_parameters();
        let type_node = self.parse_type_annotation();
        self.parse_type_member_semicolon();
        let node = self
            .factory
            .new_index_signature_declaration(modifiers, parameters, type_node);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Out of line, so the frame of the list parse is gone by the time the type
    // annotation recurses (ARC-006).
    #[inline(never)]
    fn parse_index_signature_parameters(&mut self) -> NodeList {
        self.parse_bracketed_list(
            ParsingContext::Parameters,
            &mut Self::parse_parameter,
            SyntaxKind::OpenBracketToken,
            SyntaxKind::CloseBracketToken,
        )
    }

    // Go: parser/parser.go:3624 parsePropertyOrMethodSignature
    pub fn parse_property_or_method_signature(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
    ) -> Node {
        let name = self.parse_property_name();
        let question_token = self.parse_optional_token(SyntaxKind::QuestionToken);
        let result;
        if self.token == SyntaxKind::OpenParenToken || self.token == SyntaxKind::LessThanToken {
            // Method signatures don't exist in expression contexts.  So they have neither
            // [Yield] nor [Await]
            let type_parameters = self.parse_type_parameters();
            let parameters = self.parse_parameters(ParseFlags::TYPE);
            let return_type = self.parse_return_type(SyntaxKind::ColonToken, true /*isType*/);
            result = self.factory.new_method_signature_declaration(
                modifiers,
                name,
                question_token,
                type_parameters,
                parameters,
                return_type,
            );
        } else {
            let type_node = self.parse_type_annotation();
            // Although type literal properties cannot not have initializers, we attempt
            // to parse an initializer so we can report in the checker that an interface
            // property or type literal property cannot have an initializer.
            let mut initializer = Node::NIL;
            if self.token == SyntaxKind::EqualsToken {
                initializer = self.parse_initializer();
            }
            result = self.factory.new_property_signature_declaration(
                modifiers,
                name,
                question_token,
                type_node,
                initializer,
            );
        }
        self.parse_type_member_semicolon();
        let finished = self.finish_node(result, pos);
        self.with_js_doc(finished, jsdoc);
        result
    }

    // Go: parser/parser.go:3651 parseTypeLiteral
    pub fn parse_type_literal(&mut self) -> Node {
        let pos = self.node_pos();
        let members = self.parse_object_type_members();
        let node = self.factory.new_type_literal_node(members);
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:3657 parseObjectTypeMembers
    pub fn parse_object_type_members(&mut self) -> NodeList {
        if self.parse_expected(SyntaxKind::OpenBraceToken) {
            let members =
                self.parse_list(ParsingContext::TypeMembers, &mut Self::parse_type_member);
            self.parse_expected(SyntaxKind::CloseBraceToken);
            return members;
        }
        self.create_missing_list()
    }

    // Go: parser/parser.go:3666 parseTupleType
    pub fn parse_tuple_type(&mut self) -> Node {
        let pos = self.node_pos();
        let elements = self.parse_bracketed_list(
            ParsingContext::TupleElementTypes,
            &mut Self::parse_tuple_element_name_or_tuple_element_type,
            SyntaxKind::OpenBracketToken,
            SyntaxKind::CloseBracketToken,
        );
        let result = self.factory.new_tuple_type_node(elements);
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:3671 parseTupleElementNameOrTupleElementType
    pub fn parse_tuple_element_name_or_tuple_element_type(&mut self) -> Node {
        if self.look_ahead(&mut Self::scan_start_of_named_tuple_element) {
            let pos = self.node_pos();
            let jsdoc = self.jsdoc_scanner_info();
            let dot_dot_dot_token = self.parse_optional_token(SyntaxKind::DotDotDotToken);
            let name = self.parse_identifier_name();
            let question_token = self.parse_optional_token(SyntaxKind::QuestionToken);
            self.parse_expected(SyntaxKind::ColonToken);
            let type_node = self.parse_tuple_element_type();
            let node = self.factory.new_named_tuple_member(
                dot_dot_dot_token,
                name,
                question_token,
                type_node,
            );
            let result = self.finish_node(node, pos);
            self.with_js_doc(result, jsdoc);
            return result;
        }
        self.parse_tuple_element_type()
    }

    // Go: parser/parser.go:3687 scanStartOfNamedTupleElement
    pub fn scan_start_of_named_tuple_element(&mut self) -> bool {
        if self.token == SyntaxKind::DotDotDotToken {
            return token_is_identifier_or_keyword(self.next_token())
                && self.next_token_is_colon_or_question_colon();
        }
        token_is_identifier_or_keyword(self.token) && self.next_token_is_colon_or_question_colon()
    }

    // Go: parser/parser.go:3694 nextTokenIsColonOrQuestionColon
    pub fn next_token_is_colon_or_question_colon(&mut self) -> bool {
        self.next_token() == SyntaxKind::ColonToken
            || self.token == SyntaxKind::QuestionToken
                && self.next_token() == SyntaxKind::ColonToken
    }

    // Go: parser/parser.go:3698 parseTupleElementType
    pub fn parse_tuple_element_type(&mut self) -> Node {
        let pos = self.node_pos();
        if self.parse_optional(SyntaxKind::DotDotDotToken) {
            let type_node = self.parse_type();
            let result = self.factory.new_rest_type_node(type_node);
            return self.finish_node(result, pos);
        }
        let type_node = self.parse_type();
        if is_js_doc_nullable_type(self.ast, type_node)
            && type_node.pos(self.ast) == type_node.type_(self.ast).pos(self.ast)
        {
            let node = self
                .factory
                .new_optional_type_node(type_node.type_(self.ast));
            set_node_flags(self.ast, node, type_node.flags(self.ast));
            set_node_loc(self.ast, node, type_node.loc(self.ast));
            set_node_parent(self.ast, type_node.type_(self.ast), node);
            return node;
        }
        type_node
    }

    // Go: parser/parser.go:3714 parseParenthesizedType
    pub fn parse_parenthesized_type(&mut self) -> Node {
        let pos = self.node_pos();
        self.parse_expected(SyntaxKind::OpenParenToken);
        let type_node = self.parse_type();
        self.parse_expected(SyntaxKind::CloseParenToken);
        let result = self.factory.new_parenthesized_type_node(type_node);
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:3722 parseAssertsTypePredicate
    pub fn parse_asserts_type_predicate(&mut self) -> Node {
        let pos = self.node_pos();
        let asserts_modifier = self.parse_expected_token(SyntaxKind::AssertsKeyword);
        let parameter_name = if self.token == SyntaxKind::ThisKeyword {
            self.parse_this_type_node()
        } else {
            self.parse_identifier()
        };
        let mut type_node = Node::NIL;
        if self.parse_optional(SyntaxKind::IsKeyword) {
            type_node = self.parse_type();
        }
        let result =
            self.factory
                .new_type_predicate_node(asserts_modifier, parameter_name, type_node);
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:3738 parseTemplateType
    pub fn parse_template_type(&mut self) -> Node {
        let pos = self.node_pos();
        let head = self.parse_template_head(false /*isTaggedTemplate*/);
        let spans = self.parse_template_type_spans();
        let result = self.factory.new_template_literal_type_node(head, spans);
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:3743 parseTemplateHead
    pub fn parse_template_head(&mut self, is_tagged_template: bool) -> Node {
        if !is_tagged_template
            && self
                .scanner
                .token_flags()
                .intersects(TokenFlags::IS_INVALID)
        {
            self.re_scan_template_token(false /*isTaggedTemplate*/);
        }
        let pos = self.node_pos();
        let text = self.scanner.token_value().to_string();
        self.charge_text(&text);
        let raw_text = self.get_template_literal_raw_text(2 /*endLength*/);
        let result = self
            .factory
            .new_template_head(text, raw_text, self.scanner.token_flags());
        self.next_token();
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:3753 getTemplateLiteralRawText
    pub fn get_template_literal_raw_text(&self, end_length: i32) -> String {
        let token_text = self.scanner.token_text();
        let mut end_length = end_length;
        if self
            .scanner
            .token_flags()
            .intersects(TokenFlags::UNTERMINATED)
        {
            end_length = 0;
        }
        // PORT: Go slices the token text by byte offsets; the offsets fall on
        // ASCII delimiters (a backtick, `${`, `}`), so they are char boundaries.
        let end = token_text
            .len()
            .saturating_sub(usize::try_from(end_length).unwrap_or(0));
        match token_text.get(1..end) {
            Some(raw) => {
                self.charge_text(raw);
                raw.to_string()
            }
            None => {
                self.fail("a template token is shorter than its delimiters");
                String::new()
            }
        }
    }

    // Go: parser/parser.go:3761 parseTemplateTypeSpans
    pub fn parse_template_type_spans(&mut self) -> NodeList {
        let pos = self.node_pos();
        let mut list: Vec<Node> = Vec::new();
        loop {
            let span = self.parse_template_type_span();
            list.push(span);
            if span.literal(self.ast).kind(self.ast) != SyntaxKind::TemplateMiddle {
                break;
            }
        }
        let end = self.node_pos();
        self.new_node_list(TextRange::new(pos, end), &list)
    }

    // Go: parser/parser.go:3774 parseTemplateTypeSpan
    pub fn parse_template_type_span(&mut self) -> Node {
        let pos = self.node_pos();
        let type_node = self.parse_type();
        let literal = self.parse_literal_of_template_span(false /*isTaggedTemplate*/);
        let result = self
            .factory
            .new_template_literal_type_span(type_node, literal);
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:3779 parseLiteralOfTemplateSpan
    pub fn parse_literal_of_template_span(&mut self, is_tagged_template: bool) -> Node {
        if self.token == SyntaxKind::CloseBraceToken {
            self.re_scan_template_token(is_tagged_template);
            return self.parse_template_middle_or_tail();
        }
        self.parse_error_at_current_token(
            diag::X_0_expected,
            args![token_to_string(SyntaxKind::CloseBraceToken)],
        );
        let result = self.factory.new_template_tail("", "", TokenFlags::NONE);
        let pos = self.node_pos();
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:3788 parseTemplateMiddleOrTail
    pub fn parse_template_middle_or_tail(&mut self) -> Node {
        let pos = self.node_pos();
        let text = self.scanner.token_value().to_string();
        self.charge_text(&text);
        let result = if self.token == SyntaxKind::TemplateMiddle {
            let raw_text = self.get_template_literal_raw_text(2 /*endLength*/);
            self.factory
                .new_template_middle(text, raw_text, self.scanner.token_flags())
        } else {
            let raw_text = self.get_template_literal_raw_text(1 /*endLength*/);
            self.factory
                .new_template_tail(text, raw_text, self.scanner.token_flags())
        };
        self.next_token();
        self.finish_node(result, pos)
    }

    // Go: parser/parser.go:3800 parseFunctionOrConstructorTypeToError
    pub fn parse_function_or_constructor_type_to_error(
        &mut self,
        is_in_union_type: bool,
        parse_constituent_type: impl FnOnce(&mut Parser<'a>) -> Node,
    ) -> Node {
        // the function type and constructor type shorthand notation
        // are not allowed directly in unions and intersections, but we'll
        // try to parse them gracefully and issue a helpful message.
        if self.is_start_of_function_type_or_constructor_type() {
            let type_node = self.parse_function_or_constructor_type();
            let diagnostic = if type_node.kind(self.ast) == SyntaxKind::FunctionType {
                if is_in_union_type {
                    diag::Function_type_notation_must_be_parenthesized_when_used_in_a_union_type
                } else {
                    diag::Function_type_notation_must_be_parenthesized_when_used_in_an_intersection_type
                }
            } else if is_in_union_type {
                diag::Constructor_type_notation_must_be_parenthesized_when_used_in_a_union_type
            } else {
                diag::Constructor_type_notation_must_be_parenthesized_when_used_in_an_intersection_type
            };
            self.parse_error_at_range(type_node.loc(self.ast), diagnostic, args![]);
            return type_node;
        }
        parse_constituent_type(self)
    }

    // Go: parser/parser.go:3822 isStartOfFunctionTypeOrConstructorType
    pub fn is_start_of_function_type_or_constructor_type(&mut self) -> bool {
        self.token == SyntaxKind::LessThanToken
            || self.token == SyntaxKind::OpenParenToken
                && self.look_ahead(&mut Self::next_is_unambiguously_start_of_function_type)
            || self.token == SyntaxKind::NewKeyword
            || self.token == SyntaxKind::AbstractKeyword
                && self.look_ahead(&mut Self::next_token_is_new_keyword)
    }

    // Go: parser/parser.go:3829 parseFunctionOrConstructorType
    pub fn parse_function_or_constructor_type(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        let modifiers = self.parse_modifiers_for_constructor_type();
        let is_constructor_type = self.parse_optional(SyntaxKind::NewKeyword);
        self.ensure(
            modifiers.is_nil() || is_constructor_type,
            "Per isStartOfFunctionOrConstructorType, a function type cannot have modifiers.",
        );
        let type_parameters = self.parse_type_parameters();
        let parameters = self.parse_parameters(ParseFlags::TYPE);
        let return_type =
            self.parse_return_type(SyntaxKind::EqualsGreaterThanToken, false /*isType*/);
        let result = if is_constructor_type {
            self.factory.new_constructor_type_node(
                modifiers,
                type_parameters,
                parameters,
                return_type,
            )
        } else {
            self.factory
                .new_function_type_node(type_parameters, parameters, return_type)
        };
        self.finish_node(result, pos);
        self.with_js_doc(result, jsdoc);
        result
    }
    // Go: parser/parser.go:3849 parseModifiersForConstructorType
    pub fn parse_modifiers_for_constructor_type(&mut self) -> ModifierList {
        if self.token == SyntaxKind::AbstractKeyword {
            let pos = self.node_pos();
            let modifier = self.factory.new_modifier(self.token);
            self.next_token();
            self.finish_node(modifier, pos);
            // PORT: Go `p.nodeSliceArena.NewSlice1(modifier)` is a one-element slice.
            return self.new_modifier_list(modifier.loc(self.ast), &[modifier]);
        }
        ModifierList::NIL
    }

    // Go: parser/parser.go:3860 nextTokenIsNewKeyword
    pub fn next_token_is_new_keyword(&mut self) -> bool {
        self.next_token() == SyntaxKind::NewKeyword
    }

    // Go: parser/parser.go:3864 nextIsUnambiguouslyStartOfFunctionType
    pub fn next_is_unambiguously_start_of_function_type(&mut self) -> bool {
        self.next_token();
        if self.token == SyntaxKind::CloseParenToken || self.token == SyntaxKind::DotDotDotToken {
            // ( )
            // ( ...
            return true;
        }
        if self.skip_parameter_start() {
            // We successfully skipped modifiers (if any) and an identifier or binding pattern,
            // now see if we have something that indicates a parameter declaration
            if self.token == SyntaxKind::ColonToken
                || self.token == SyntaxKind::CommaToken
                || self.token == SyntaxKind::QuestionToken
                || self.token == SyntaxKind::EqualsToken
            {
                // ( xxx :
                // ( xxx ,
                // ( xxx ?
                // ( xxx =
                return true;
            }
            if self.token == SyntaxKind::CloseParenToken
                && self.next_token() == SyntaxKind::EqualsGreaterThanToken
            {
                // ( xxx ) =>
                return true;
            }
        }
        false
    }

    // Go: parser/parser.go:3889 skipParameterStart
    pub fn skip_parameter_start(&mut self) -> bool {
        if is_modifier_kind(self.token) {
            // Skip modifiers
            self.parse_modifiers();
        }
        self.parse_optional(SyntaxKind::DotDotDotToken);
        if self.is_identifier() || self.token == SyntaxKind::ThisKeyword {
            self.next_token();
            return true;
        }
        if self.token == SyntaxKind::OpenBracketToken || self.token == SyntaxKind::OpenBraceToken {
            // Return true if we can parse an array or object binding pattern with no errors
            let previous_error_count = diagnostics_len(self);
            self.parse_identifier_or_pattern();
            return previous_error_count == diagnostics_len(self);
        }
        false
    }
}
