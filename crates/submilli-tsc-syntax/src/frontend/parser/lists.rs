//! Parsing contexts' lists, expected tokens and node finishing.

use crate::frontend::prelude::*;
use smallvec::SmallVec;

impl<'a> Parser<'a> {
    // Go: parser.go:613 parseListIndex
    // PERF: identparse1. Go's `make([]*ast.Node, 0, 16)` stays on the stack
    // (the list is cloned into the arena at the end), so the scratch list is
    // a `SmallVec` of 16, not a heap `Vec` per list.
    pub fn parse_list_index(
        &mut self,
        kind: ParsingContext,
        mut parse_element: impl FnMut(&mut Parser<'a>, i32) -> Node,
    ) -> SmallVec<[Node; 16]> {
        let save_parsing_contexts = self.parsing_contexts;
        self.parsing_contexts |= 1 << (kind as i32);
        let mut list: SmallVec<[Node; 16]> = SmallVec::new();
        while !self.is_list_terminator(kind) {
            if self.is_list_element(kind, false /*inErrorRecovery*/) {
                // At most one element per token, and a text is at most
                // `i32::MAX` bytes.
                let index = i32::try_from(list.len()).unwrap_or(i32::MAX);
                let elt = parse_element(self, index);
                list.push(elt);
                continue;
            }
            if self.abort_parsing_list_or_move_to_next_token(kind) {
                break;
            }
        }
        self.parsing_contexts = save_parsing_contexts;
        list
    }

    // Go: parser.go:645 parseList
    pub fn parse_list(
        &mut self,
        kind: ParsingContext,
        mut parse_element: impl FnMut(&mut Parser<'a>) -> Node,
    ) -> NodeList {
        let pos = self.node_pos();
        let nodes = self.parse_list_index(kind, |p: &mut Parser<'a>, _: i32| parse_element(p));
        let end = self.node_pos();
        self.new_node_list(TextRange::new(pos, end), &nodes)
    }

    // Go: parser.go:652 parseDelimitedList
    /// Return a non-nil (but possibly empty) list if parsing was successful, or nil if parseElement returned nil
    pub fn parse_delimited_list(
        &mut self,
        kind: ParsingContext,
        mut parse_element: impl FnMut(&mut Parser<'a>) -> Node,
    ) -> NodeList {
        let pos = self.node_pos();
        let save_parsing_contexts = self.parsing_contexts;
        self.parsing_contexts |= 1 << (kind as i32);
        // PERF: `new_node_list` copies the nodes out, so the scratch list
        // stays on the stack. Most lists hold 16 nodes or fewer.
        let mut list: SmallVec<[Node; 16]> = SmallVec::new();
        loop {
            if self.is_list_element(kind, false /*inErrorRecovery*/) {
                let start_pos = self.node_pos();
                let element = parse_element(self);
                if element.is_nil() {
                    self.parsing_contexts = save_parsing_contexts;
                    // Return nil to indicate parseElement failed
                    return NodeList::NIL;
                }
                list.push(element);
                if self.parse_optional(SyntaxKind::CommaToken) {
                    // No need to check for a zero length node since we know we parsed a comma
                    continue;
                }
                if self.is_list_terminator(kind) {
                    break;
                }
                // We didn't get a comma, and the list wasn't terminated, explicitly parse
                // out a comma so we give a good error message.
                if self.token != SyntaxKind::CommaToken && kind == ParsingContext::EnumMembers {
                    self.parse_error_at_current_token(
                        diag::An_enum_member_name_must_be_followed_by_a_or,
                        args![],
                    );
                } else {
                    self.parse_expected(SyntaxKind::CommaToken);
                }
                // If the token was a semicolon, and the caller allows that, then skip it and
                // continue.  This ensures we get back on track and don't result in tons of
                // parse errors.  For example, this can happen when people do things like use
                // a semicolon to delimit object literal members.   Note: we'll have already
                // reported an error when we called parseExpected above.
                if (kind == ParsingContext::ObjectLiteralMembers
                    || kind == ParsingContext::ImportAttributes)
                    && self.token == SyntaxKind::SemicolonToken
                    && !self.has_preceding_line_break()
                {
                    self.next_token();
                }
                if start_pos == self.node_pos() {
                    // What we're parsing isn't actually remotely recognizable as a element and we've consumed no tokens whatsoever
                    // Consume a token to advance the parser in some way and avoid an infinite loop
                    // This can happen when we're speculatively parsing parenthesized expressions which we think may be arrow functions,
                    // or when a modifier keyword which is disallowed as a parameter name (ie, `static` in strict mode) is supplied
                    self.next_token();
                }
                continue;
            }
            if self.is_list_terminator(kind) {
                break;
            }
            if self.abort_parsing_list_or_move_to_next_token(kind) {
                break;
            }
        }
        self.parsing_contexts = save_parsing_contexts;
        let end = self.node_pos();
        self.new_node_list(TextRange::new(pos, end), &list)
    }

    // Go: parser.go:711 parseBracketedList
    /// Return a non-nil (but possibly empty) NodeList if parsing was successful, a missing NodeList if the opening
    /// token wasn't found, or nil if parseElement returned nil.
    pub fn parse_bracketed_list(
        &mut self,
        kind: ParsingContext,
        parse_element: impl FnMut(&mut Parser<'a>) -> Node,
        opening: SyntaxKind,
        closing: SyntaxKind,
    ) -> NodeList {
        if self.parse_expected(opening) {
            let result = self.parse_delimited_list(kind, parse_element);
            self.parse_expected(closing);
            return result;
        }
        self.create_missing_list()
    }

    // Go: parser.go:720 parseEmptyNodeList
    pub fn parse_empty_node_list(&mut self) -> NodeList {
        let pos = self.node_pos();
        self.new_node_list(TextRange::new(pos, pos), &[])
    }

    // Go: parser.go:724 createMissingList
    // PORT: see `is_missing_node_list`. The empty list is copied with the
    // marker bit set (`NodeList::with_missing_marker`).
    pub fn create_missing_list(&mut self) -> NodeList {
        self.parse_empty_node_list().with_missing_marker(self.ast)
    }

    // Go: parser.go:731 abortParsingListOrMoveToNextToken
    /// Returns true if we should abort parsing.
    pub fn abort_parsing_list_or_move_to_next_token(&mut self, kind: ParsingContext) -> bool {
        self.parsing_context_errors(kind);
        if self.is_in_some_parsing_context() {
            return true;
        }
        self.next_token();
        false
    }

    // Go: parser.go:741 isInSomeParsingContext
    /// True if positioned at element or terminator of the current list or any enclosing list
    pub fn is_in_some_parsing_context(&mut self) -> bool {
        // We should be in at least one parsing context, be it SourceElements while parsing
        // a SourceFile, or JSDocComment when lazily parsing JSDoc.
        self.ensure(self.parsing_contexts != 0, "Missing parsing context");
        for kind in ParsingContext::ALL {
            if self.parsing_contexts & (1 << (kind as i32)) != 0
                && (self.is_list_element(kind, true /*inErrorRecovery*/)
                    || self.is_list_terminator(kind))
            {
                return true;
            }
        }
        false
    }

    // Go: parser.go:755 parsingContextErrors
    pub fn parsing_context_errors(&mut self, context: ParsingContext) {
        use ParsingContext as PC;
        match context {
            PC::SourceElements => {
                if self.token == SyntaxKind::DefaultKeyword {
                    self.parse_error_at_current_token(diag::X_0_expected, args!["export"]);
                } else {
                    self.parse_error_at_current_token(
                        diag::Declaration_or_statement_expected,
                        args![],
                    );
                }
            }
            PC::BlockStatements => {
                self.parse_error_at_current_token(diag::Declaration_or_statement_expected, args![]);
            }
            PC::SwitchClauses => {
                self.parse_error_at_current_token(diag::X_case_or_default_expected, args![]);
            }
            PC::SwitchClauseStatements => {
                self.parse_error_at_current_token(diag::Statement_expected, args![]);
            }
            PC::RestProperties | PC::TypeMembers => {
                self.parse_error_at_current_token(diag::Property_or_signature_expected, args![]);
            }
            PC::ClassMembers => {
                self.parse_error_at_current_token(
                    diag::Unexpected_token_A_constructor_method_accessor_or_property_was_expected,
                    args![],
                );
            }
            PC::EnumMembers => {
                self.parse_error_at_current_token(diag::Enum_member_expected, args![]);
            }
            PC::HeritageClauseElement => {
                self.parse_error_at_current_token(diag::Expression_expected, args![]);
            }
            PC::VariableDeclarations => {
                if is_keyword(self.token) {
                    self.parse_error_at_current_token(
                        diag::X_0_is_not_allowed_as_a_variable_declaration_name,
                        args![token_to_string(self.token)],
                    );
                } else {
                    self.parse_error_at_current_token(diag::Variable_declaration_expected, args![]);
                }
            }
            PC::ObjectBindingElements => {
                self.parse_error_at_current_token(
                    diag::Property_destructuring_pattern_expected,
                    args![],
                );
            }
            PC::ArrayBindingElements => {
                self.parse_error_at_current_token(
                    diag::Array_element_destructuring_pattern_expected,
                    args![],
                );
            }
            PC::ArgumentExpressions => {
                self.parse_error_at_current_token(diag::Argument_expression_expected, args![]);
            }
            PC::ObjectLiteralMembers => {
                self.parse_error_at_current_token(diag::Property_assignment_expected, args![]);
            }
            PC::ArrayLiteralMembers => {
                self.parse_error_at_current_token(diag::Expression_or_comma_expected, args![]);
            }
            PC::JsDocParameters => {
                self.parse_error_at_current_token(diag::Parameter_declaration_expected, args![]);
            }
            PC::Parameters => {
                if is_keyword(self.token) {
                    self.parse_error_at_current_token(
                        diag::X_0_is_not_allowed_as_a_parameter_name,
                        args![token_to_string(self.token)],
                    );
                } else {
                    self.parse_error_at_current_token(
                        diag::Parameter_declaration_expected,
                        args![],
                    );
                }
            }
            PC::TypeParameters => {
                self.parse_error_at_current_token(
                    diag::Type_parameter_declaration_expected,
                    args![],
                );
            }
            PC::TypeArguments => {
                self.parse_error_at_current_token(diag::Type_argument_expected, args![]);
            }
            PC::TupleElementTypes => {
                self.parse_error_at_current_token(diag::Type_expected, args![]);
            }
            PC::HeritageClauses => {
                self.parse_error_at_current_token(diag::Unexpected_token_expected, args![]);
            }
            PC::ImportOrExportSpecifiers => {
                if self.token == SyntaxKind::FromKeyword {
                    self.parse_error_at_current_token(diag::X_0_expected, args!["}"]);
                } else {
                    self.parse_error_at_current_token(diag::Identifier_expected, args![]);
                }
            }
            PC::JsDocComment => {
                self.parse_error_at_current_token(diag::Identifier_expected, args![]);
            }
            PC::ImportAttributes => {
                self.parse_error_at_current_token(
                    diag::Identifier_or_string_literal_expected,
                    args![],
                );
            }
        }
    }

    // Go: parser.go:824 isListElement
    pub fn is_list_element(
        &mut self,
        parsing_context: ParsingContext,
        in_error_recovery: bool,
    ) -> bool {
        use ParsingContext as PC;
        match parsing_context {
            PC::SourceElements | PC::BlockStatements | PC::SwitchClauseStatements => {
                // If we're in error recovery, then we don't want to treat ';' as an empty statement.
                // The problem is that ';' can show up in far too many contexts, and if we see one
                // and assume it's a statement, then we may bail out inappropriately from whatever
                // we're parsing.  For example, if we have a semicolon in the middle of a class, then
                // we really don't want to assume the class is over and we're on a statement in the
                // outer module.  We just want to consume and move on.
                !(self.token == SyntaxKind::SemicolonToken && in_error_recovery)
                    && self.is_start_of_statement()
            }
            PC::SwitchClauses => {
                self.token == SyntaxKind::CaseKeyword || self.token == SyntaxKind::DefaultKeyword
            }
            PC::TypeMembers => self.look_ahead(Parser::scan_type_member_start),
            PC::ClassMembers => {
                // We allow semicolons as class elements (as specified by ES6) as long as we're
                // not in error recovery.  If we're in error recovery, we don't want an errant
                // semicolon to be treated as a class member (since they're almost always used
                // for statements.
                self.look_ahead(Parser::scan_class_member_start)
                    || self.token == SyntaxKind::SemicolonToken && !in_error_recovery
            }
            PC::EnumMembers => {
                // Include open bracket computed properties. This technically also lets in indexers,
                // which would be a candidate for improved error reporting.
                self.token == SyntaxKind::OpenBracketToken || self.is_literal_property_name()
            }
            PC::ObjectLiteralMembers => match self.token {
                // Not an object literal member, but don't want to close the object (see `tests/cases/fourslash/completionsDotInObjectLiteral.ts`)
                SyntaxKind::OpenBracketToken
                | SyntaxKind::AsteriskToken
                | SyntaxKind::DotDotDotToken
                | SyntaxKind::DotToken => true,
                _ => self.is_literal_property_name(),
            },
            PC::RestProperties => self.is_literal_property_name(),
            PC::ObjectBindingElements => {
                self.token == SyntaxKind::OpenBracketToken
                    || self.token == SyntaxKind::DotDotDotToken
                    || self.is_literal_property_name()
            }
            PC::ImportAttributes => self.is_import_attribute_name(),
            PC::HeritageClauseElement => {
                // If we see `{ ... }` then only consume it as an expression if it is followed by `,` or `{`
                // That way we won't consume the body of a class in its heritage clause.
                if self.token == SyntaxKind::OpenBraceToken {
                    return self.is_valid_heritage_clause_object_literal();
                }
                if !in_error_recovery {
                    return self.is_start_of_left_hand_side_expression()
                        && !self.is_heritage_clause_extends_or_implements_keyword();
                }
                // If we're in error recovery we tighten up what we're willing to match.
                // That way we don't treat something like "this" as a valid heritage clause
                // element during recovery.
                self.is_identifier() && !self.is_heritage_clause_extends_or_implements_keyword()
            }
            PC::VariableDeclarations => {
                self.is_binding_identifier_or_private_identifier_or_pattern()
            }
            PC::ArrayBindingElements => {
                self.token == SyntaxKind::CommaToken
                    || self.token == SyntaxKind::DotDotDotToken
                    || self.is_binding_identifier_or_private_identifier_or_pattern()
            }
            PC::TypeParameters => {
                self.token == SyntaxKind::InKeyword
                    || self.token == SyntaxKind::ConstKeyword
                    || self.is_identifier()
            }
            PC::ArrayLiteralMembers | PC::ArgumentExpressions => {
                // Not an array literal member, but don't want to close the array (see `tests/cases/fourslash/completionsDotInArrayLiteralInObjectLiteral.ts`)
                if parsing_context == PC::ArrayLiteralMembers
                    && (self.token == SyntaxKind::CommaToken || self.token == SyntaxKind::DotToken)
                {
                    return true;
                }
                // Go: fallthrough to PCArgumentExpressions
                self.token == SyntaxKind::DotDotDotToken || self.is_start_of_expression()
            }
            PC::Parameters => self.is_start_of_parameter(false /*isJSDocParameter*/),
            PC::JsDocParameters => self.is_start_of_parameter(true /*isJSDocParameter*/),
            PC::TypeArguments | PC::TupleElementTypes => {
                self.token == SyntaxKind::CommaToken
                    || self.is_start_of_type(false /*inStartOfParameter*/)
            }
            PC::HeritageClauses => self.is_heritage_clause(),
            PC::ImportOrExportSpecifiers => {
                // bail out if the next token is [FromKeyword StringLiteral].
                // That means we're in something like `import { from "mod"`. Stop here can give better error message.
                if self.token == SyntaxKind::FromKeyword
                    && self.look_ahead(Parser::next_token_is_token_string_literal)
                {
                    return false;
                }
                if self.token == SyntaxKind::StringLiteral {
                    return true; // For "arbitrary module namespace identifiers"
                }
                token_is_identifier_or_keyword(self.token)
            }
            PC::JsDocComment => true,
        }
    }

    // Go: parser.go:916 isListTerminator
    pub fn is_list_terminator(&mut self, kind: ParsingContext) -> bool {
        use ParsingContext as PC;
        if self.token == SyntaxKind::EndOfFile {
            return true;
        }
        match kind {
            PC::BlockStatements
            | PC::SwitchClauses
            | PC::TypeMembers
            | PC::ClassMembers
            | PC::EnumMembers
            | PC::ObjectLiteralMembers
            | PC::ObjectBindingElements
            | PC::ImportOrExportSpecifiers
            | PC::ImportAttributes => self.token == SyntaxKind::CloseBraceToken,
            PC::SwitchClauseStatements => {
                self.token == SyntaxKind::CloseBraceToken
                    || self.token == SyntaxKind::CaseKeyword
                    || self.token == SyntaxKind::DefaultKeyword
            }
            PC::HeritageClauseElement => {
                self.token == SyntaxKind::OpenBraceToken
                    || self.token == SyntaxKind::ExtendsKeyword
                    || self.token == SyntaxKind::ImplementsKeyword
            }
            PC::VariableDeclarations => {
                // If we can consume a semicolon (either explicitly, or with ASI), then consider us done
                // with parsing the list of variable declarators.
                // In the case where we're parsing the variable declarator of a 'for-in' statement, we
                // are done if we see an 'in' keyword in front of us. Same with for-of
                // ERROR RECOVERY TWEAK:
                // For better error recovery, if we see an '=>' then we just stop immediately.  We've got an
                // arrow function here and it's going to be very unlikely that we'll resynchronize and get
                // another variable declaration.
                self.can_parse_semicolon()
                    || self.token == SyntaxKind::InKeyword
                    || self.token == SyntaxKind::OfKeyword
                    || self.token == SyntaxKind::EqualsGreaterThanToken
            }
            PC::TypeParameters => {
                // Tokens other than '>' are here for better error recovery
                self.token == SyntaxKind::GreaterThanToken
                    || self.token == SyntaxKind::OpenParenToken
                    || self.token == SyntaxKind::OpenBraceToken
                    || self.token == SyntaxKind::ExtendsKeyword
                    || self.token == SyntaxKind::ImplementsKeyword
            }
            PC::ArgumentExpressions => {
                // Tokens other than ')' are here for better error recovery
                self.token == SyntaxKind::CloseParenToken
                    || self.token == SyntaxKind::SemicolonToken
            }
            PC::ArrayLiteralMembers | PC::TupleElementTypes | PC::ArrayBindingElements => {
                self.token == SyntaxKind::CloseBracketToken
            }
            PC::JsDocParameters | PC::Parameters | PC::RestProperties => {
                // Tokens other than ')' and ']' (the latter for index signatures) are here for better error recovery
                self.token == SyntaxKind::CloseParenToken
                    || self.token == SyntaxKind::CloseBracketToken /*|| token == ast.KindOpenBraceToken*/
            }
            PC::TypeArguments => {
                // All other tokens should cause the type-argument to terminate except comma token
                self.token != SyntaxKind::CommaToken
            }
            PC::HeritageClauses => {
                self.token == SyntaxKind::OpenBraceToken
                    || self.token == SyntaxKind::CloseBraceToken
            }
            _ => false,
        }
    }

    // Go: parser.go:962 parseExpectedJSDoc
    pub fn parse_expected_js_doc(&mut self, kind: SyntaxKind) -> bool {
        if self.token == kind {
            self.next_token_js_doc();
            return true;
        }
        // Go panics: the callers pass a token kind.
        self.ensure(
            is_keyword_or_punctuation(kind),
            "Invalid JSDoc kind: expected keyword or punctuation",
        );
        self.parse_error_at_current_token(diag::X_0_expected, args![token_to_string(kind)]);
        false
    }

    // Go: parser.go:974 parseExpectedMatchingBrackets
    pub fn parse_expected_matching_brackets(
        &mut self,
        open_kind: SyntaxKind,
        close_kind: SyntaxKind,
        open_parsed: bool,
        open_position: i32,
    ) {
        if self.token == close_kind {
            self.next_token();
            return;
        }
        let last_error = self
            .parse_error_at_current_token(diag::X_0_expected, args![token_to_string(close_kind)]);
        if !open_parsed {
            return;
        }
        if let Some(last_error) = last_error {
            let related = new_diagnostic(
                Node::NIL,
                TextRange::new(open_position, open_position),
                diag::The_parser_expected_to_find_a_1_to_match_the_0_token_here,
                args![token_to_string(open_kind), token_to_string(close_kind)],
            );
            self.diagnostics.add_related_info(last_error, related);
        }
    }

    // Go: parser.go:989 parseOptional
    pub fn parse_optional(&mut self, token: SyntaxKind) -> bool {
        if self.token == token {
            self.next_token();
            return true;
        }
        false
    }

    // Go: parser.go:997 parseExpected
    pub fn parse_expected(&mut self, kind: SyntaxKind) -> bool {
        self.parse_expected_with_diagnostic(kind, None, true)
    }

    // Go: parser.go:1005 parseExpectedWithDiagnostic
    // PERF: parsefast2. The matched token is inline; the error is out of
    // line (`parse_expected_failed`).
    #[inline]
    pub fn parse_expected_with_diagnostic(
        &mut self,
        kind: SyntaxKind,
        message: Option<&'static crate::diagnostics::Message>,
        should_advance: bool,
    ) -> bool {
        if self.token == kind {
            if should_advance {
                self.next_token();
            }
            return true;
        }
        self.parse_expected_failed(kind, message)
    }

    /// The error of `parse_expected_with_diagnostic`.
    #[inline(never)]
    fn parse_expected_failed(
        &mut self,
        kind: SyntaxKind,
        message: Option<&'static crate::diagnostics::Message>,
    ) -> bool {
        // Report specific message if provided with one.  Otherwise, report generic fallback message.
        match message {
            Some(message) => {
                self.parse_error_at_current_token(message, args![]);
            }
            None => {
                self.parse_error_at_current_token(diag::X_0_expected, args![token_to_string(kind)]);
            }
        }
        false
    }

    // Go: parser.go:1021 parseTokenNode
    pub fn parse_token_node(&mut self) -> Node {
        let pos = self.node_pos();
        let kind = self.token;
        self.next_token();
        let token = self.factory.new_token(kind);
        self.finish_node(token, pos)
    }

    // Go: parser.go:1028 parseExpectedToken
    pub fn parse_expected_token(&mut self, kind: SyntaxKind) -> Node {
        let mut token = self.parse_optional_token(kind);
        if token.is_nil() {
            self.parse_error_at_current_token(diag::X_0_expected, args![token_to_string(kind)]);
            let pos = self.node_pos();
            let missing = self.factory.new_token(kind);
            token = self.finish_node(missing, pos);
        }
        token
    }

    // Go: parser.go:1037 parseOptionalToken
    pub fn parse_optional_token(&mut self, kind: SyntaxKind) -> Node {
        if self.token == kind {
            return self.parse_token_node();
        }
        Node::NIL
    }

    // Go: parser.go:1044 parseExpectedTokenJSDoc
    pub fn parse_expected_token_js_doc(&mut self, kind: SyntaxKind) -> Node {
        let mut optional = self.parse_optional_token_js_doc(kind);
        if optional.is_nil() {
            // Go panics: the callers pass a token kind.
            self.ensure(
                is_keyword_or_punctuation(kind),
                "expected keyword or punctuation",
            );
            self.parse_error_at_current_token(diag::X_0_expected, args![token_to_string(kind)]);
            let pos = self.node_pos();
            let missing = self.factory.new_token(kind);
            optional = self.finish_node(missing, pos);
        }
        optional
    }

    // Go: parser.go:1056 parseOptionalTokenJSDoc
    pub fn parse_optional_token_js_doc(&mut self, kind: SyntaxKind) -> Node {
        if self.token == kind {
            return self.parse_token_node();
        }
        Node::NIL
    }

    // Go: parser/parser.go:5947 newNodeList
    // PORT: Go sets `list.Loc` after `NewNodeList`. Rust lists are immutable
    // once created, so the factory takes the range at creation.
    pub fn new_node_list(&mut self, loc: TextRange, nodes: &[Node]) -> NodeList {
        let loc = self.jsdoc_tail_range(loc);
        self.factory.new_node_list_with_loc(nodes, loc)
    }

    // Go: parser/parser.go:5953 newModifierList
    // PORT: see new_node_list.
    pub fn new_modifier_list(&mut self, loc: TextRange, nodes: &[Node]) -> ModifierList {
        let loc = self.jsdoc_tail_range(loc);
        self.factory.new_modifier_list_with_loc(nodes, loc)
    }

    /// `loc` with the positions in the cut tail of a JSDoc text mapped to
    /// the file (see `parse_js_doc_comment`).
    #[inline]
    fn jsdoc_tail_range(&self, loc: TextRange) -> TextRange {
        if loc.end() >= self.jsdoc_tail_first {
            TextRange::new(
                self.jsdoc_tail_pos(loc.pos()),
                self.jsdoc_tail_pos(loc.end()),
            )
        } else {
            loc
        }
    }

    // Go: parser/parser.go:5959 finishNode
    pub fn finish_node(&mut self, node: Node, pos: i32) -> Node {
        let end = self.node_pos();
        self.finish_node_with_end(node, pos, end)
    }

    // Go: parser/parser.go:5963 finishNodeWithEnd
    pub fn finish_node_with_end(&mut self, node: Node, pos: i32, end: i32) -> Node {
        self.charge_node();
        let loc = self.jsdoc_tail_range(TextRange::new(pos, end));
        let mut flags = self.context_flags;
        if self.has_parse_error() {
            flags |= NodeFlags::THIS_NODE_HAS_ERROR;
            self.set_has_parse_error(false);
        }
        // PORT: one store access for the Go `Loc` and `Flags` writes and
        // `overrideParentInImmediateChildren` (see there). A node of the
        // parse store has no binder flags yet, so `Flags |= flags` equals Go
        // `node.Flags = node.Flags | flags`.
        match finish_store_node_and_parents(self.ast, node, loc, flags) {
            FinishedStoreNode::All => {
                #[cfg(debug_assertions)]
                debug_check_store_parents(self.ast, node);
            }
            FinishedStoreNode::LocAndFlags => {
                self.current_parent = node;
                set_parent_in_children_generic(self.ast, node, node);
                self.current_parent = Node::NIL;
            }
            FinishedStoreNode::NotStore => {
                set_node_loc(self.ast, node, loc);
                set_node_flags(self.ast, node, node.flags(self.ast) | flags);
                self.override_parent_in_immediate_children(node);
            }
        }
        node
    }

    // Go: parser/parser.go:5974 overrideParentInImmediateChildren
    // PORT: Go calls the `p.setParentFromContext` closure field (set in
    // initializeClosures: `n.Parent = p.currentParent; return false`). The
    // closure body is in the two walks below, because the visitor cannot
    // borrow the parser while `for_each_child` runs.
    // PERF: R2-5. The same visit writes the binder child links of `node`
    // (`StoreChildLinks`), while its data is hot, so the binder can walk
    // the children without loading the node data (`bind_each_child`).
    // PERF: R3-2. A node of the parse store whose children are all nodes of
    // that store (nearly every node) takes one store borrow for the whole
    // visit (`set_parent_in_store_children`). Any other node takes the
    // generic walk. Debug builds run the generic walk after the fast one
    // and check that it writes the same parents and links.
    pub fn override_parent_in_immediate_children(&mut self, node: Node) {
        self.current_parent = node;
        let parent = self.current_parent;
        if set_parent_in_store_children(self.ast, parent) {
            #[cfg(debug_assertions)]
            debug_check_store_parents(self.ast, parent);
        } else {
            set_parent_in_children_generic(self.ast, node, parent);
        }
        self.current_parent = Node::NIL;
    }
}
