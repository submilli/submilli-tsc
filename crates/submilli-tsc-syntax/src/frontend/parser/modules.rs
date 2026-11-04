//! Imports, exports and import attributes.

use crate::frontend::prelude::*;

impl<'a> Parser<'a> {
    // Go: parser/parser.go:2282 parseImportDeclarationOrImportEqualsDeclaration
    pub fn parse_import_declaration_or_import_equals_declaration(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
    ) -> Node {
        self.parse_expected(SyntaxKind::ImportKeyword);
        let after_import_pos = self.node_pos();
        // We don't parse the identifier here in await context, instead we will report a grammar error in the checker.
        let save_has_await_identifier = self.statement_has_await_identifier;
        let phase_modifier_candidate = self.current_import_phase_modifier();
        let mut identifier = Node::NIL;
        if self.is_identifier() {
            identifier = self.parse_identifier();
        }
        let mut phase_modifier = SyntaxKind::Unknown;
        if identifier.is_some()
            && identifier.text(self.ast) == "type"
            && (self.token != SyntaxKind::FromKeyword
                || self.is_identifier()
                    && self.look_ahead(Parser::next_token_is_from_keyword_or_equals_token))
            && (self.is_identifier()
                || self.token_after_import_definitely_produces_import_declaration())
        {
            phase_modifier = SyntaxKind::TypeKeyword;
            identifier = Node::NIL;
            if self.is_identifier() {
                identifier = self.parse_identifier();
            }
        } else if identifier.is_some()
            && phase_modifier_candidate != SyntaxKind::Unknown
            && self.should_parse_import_phase_modifier()
        {
            phase_modifier = phase_modifier_candidate;
            identifier = Node::NIL;
            if self.is_identifier() {
                identifier = self.parse_identifier();
            }
        }
        if identifier.is_some()
            && self.token_after_imported_identifier_allows_import_equals_declaration()
            && phase_modifier != SyntaxKind::DeferKeyword
            && phase_modifier != SyntaxKind::SourceKeyword
        {
            let import_equals = self.parse_import_equals_declaration(
                pos,
                jsdoc,
                modifiers,
                identifier,
                phase_modifier == SyntaxKind::TypeKeyword,
            );
            self.statement_has_await_identifier = save_has_await_identifier; // Import= declaration is always parsed in an Await context, no need to reparse
            return import_equals;
        }
        let import_clause = self.try_parse_import_clause(
            identifier,
            after_import_pos,
            phase_modifier,
            false, /*skipJSDocLeadingAsterisks*/
        );
        self.statement_has_await_identifier = save_has_await_identifier; // import clause is always parsed in an Await context
        let module_specifier = self.parse_module_specifier();
        let attributes = self.try_parse_import_attributes();
        self.parse_semicolon();
        let node = self.factory.new_import_declaration(
            modifiers,
            import_clause,
            module_specifier,
            attributes,
        );
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:2324 nextTokenIsFromKeywordOrEqualsToken
    pub fn next_token_is_from_keyword_or_equals_token(&mut self) -> bool {
        self.next_token();
        self.token == SyntaxKind::FromKeyword || self.token == SyntaxKind::EqualsToken
    }

    // Go: parser/parser.go:2329 shouldParseImportPhaseModifier (ts#63915)
    pub fn should_parse_import_phase_modifier(&mut self) -> bool {
        match self.token {
            SyntaxKind::CommaToken | SyntaxKind::EqualsToken => return false,
            SyntaxKind::FromKeyword => {
                if self.look_ahead(Parser::next_token_is_token_string_literal) {
                    return false;
                }
            }
            _ => {}
        }
        true
    }

    // Go: parser/parser.go:2341 currentImportPhaseModifier (ts#63915)
    // The token text is the raw text, so an escaped `d\u0065fer` or
    // `s\u006furce` is not a phase modifier.
    pub fn current_import_phase_modifier(&self) -> SyntaxKind {
        match self.scanner.token_text() {
            "defer" => SyntaxKind::DeferKeyword,
            "source" => SyntaxKind::SourceKeyword,
            _ => SyntaxKind::Unknown,
        }
    }

    // Go: parser/parser.go:2352 tokenAfterImportDefinitelyProducesImportDeclaration
    pub fn token_after_import_definitely_produces_import_declaration(&self) -> bool {
        self.token == SyntaxKind::AsteriskToken || self.token == SyntaxKind::OpenBraceToken
    }

    // Go: parser/parser.go:2356 tokenAfterImportedIdentifierAllowsImportEqualsDeclaration (ts#63915; was tokenAfterImportedIdentifierDefinitelyProducesImportDeclaration)
    pub fn token_after_imported_identifier_allows_import_equals_declaration(&self) -> bool {
        !matches!(self.token, SyntaxKind::CommaToken | SyntaxKind::FromKeyword)
    }

    // Go: parser/parser.go:2347 parseImportEqualsDeclaration
    pub fn parse_import_equals_declaration(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
        identifier: Node,
        is_type_only: bool,
    ) -> Node {
        self.parse_expected(SyntaxKind::EqualsToken);
        let module_reference = self.parse_module_reference();
        self.parse_semicolon();
        let node = self.factory.new_import_equals_declaration(
            modifiers,
            is_type_only,
            identifier,
            module_reference,
        );
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:2356 parseModuleReference
    pub fn parse_module_reference(&mut self) -> Node {
        if self.token == SyntaxKind::RequireKeyword
            && self.look_ahead(Parser::next_token_is_open_paren)
        {
            return self.parse_external_module_reference();
        }
        self.parse_entity_name(
            false, /*allowReservedWords*/
            false, /*allowPrivateName*/
            None,  /*diagnosticMessage*/
        )
    }

    // Go: parser/parser.go:2363 parseExternalModuleReference
    pub fn parse_external_module_reference(&mut self) -> Node {
        let save_has_await_identifier = self.statement_has_await_identifier;
        let pos = self.node_pos();
        self.parse_expected(SyntaxKind::RequireKeyword);
        self.parse_expected(SyntaxKind::OpenParenToken);
        let expression = self.parse_module_specifier();
        self.parse_expected(SyntaxKind::CloseParenToken);
        let node = self.factory.new_external_module_reference(expression);
        let result = self.finish_node(node, pos);
        self.statement_has_await_identifier = save_has_await_identifier;
        result
    }

    // Go: parser/parser.go:2375 parseModuleSpecifier
    pub fn parse_module_specifier(&mut self) -> Node {
        if self.token == SyntaxKind::StringLiteral {
            return self.parse_literal_expression();
        }
        // We allow arbitrary expressions here, even though the grammar only allows string
        // literals.  We check to ensure that it is only a string literal later in the grammar
        // check pass.
        self.parse_expression()
    }

    // Go: parser/parser.go:2403 tryParseImportClause
    pub fn try_parse_import_clause(
        &mut self,
        identifier: Node,
        pos: i32,
        phase_modifier: SyntaxKind,
        skip_js_doc_leading_asterisks: bool,
    ) -> Node {
        // ImportDeclaration:
        //  import ImportClause from ModuleSpecifier ;
        //  import ModuleSpecifier;
        if identifier.is_some()
            || self.token == SyntaxKind::AsteriskToken
            || self.token == SyntaxKind::OpenBraceToken
        {
            let import_clause = self.parse_import_clause(
                identifier,
                pos,
                phase_modifier,
                skip_js_doc_leading_asterisks,
            );
            self.parse_expected(SyntaxKind::FromKeyword);
            return import_clause;
        }
        if phase_modifier == SyntaxKind::DeferKeyword || phase_modifier == SyntaxKind::SourceKeyword
        {
            let node = self.factory.new_import_clause(
                phase_modifier,
                Node::NIL, /*name*/
                Node::NIL, /*namedBindings*/
            );
            return self.finish_node(node, pos);
        }
        Node::NIL
    }

    // Go: parser/parser.go:2397 parseImportClause
    pub fn parse_import_clause(
        &mut self,
        identifier: Node,
        pos: i32,
        phase_modifier: SyntaxKind,
        skip_js_doc_leading_asterisks: bool,
    ) -> Node {
        // ImportClause:
        //  ImportedDefaultBinding
        //  NameSpaceImport
        //  NamedImports
        //  ImportedDefaultBinding, NameSpaceImport
        //  ImportedDefaultBinding, NamedImports
        // If there was no default import or if there is comma token after default import
        // parse namespace or named imports
        let mut named_bindings = Node::NIL;
        let save_has_await_identifier = self.statement_has_await_identifier;
        if identifier.is_nil() || self.parse_optional(SyntaxKind::CommaToken) {
            if skip_js_doc_leading_asterisks {
                self.scanner.set_skip_js_doc_leading_asterisks(true);
            }
            if self.token == SyntaxKind::AsteriskToken {
                named_bindings = self.parse_namespace_import();
            } else {
                named_bindings = self.parse_named_imports();
            }
            if skip_js_doc_leading_asterisks {
                self.scanner.set_skip_js_doc_leading_asterisks(false);
            }
        }
        let node = self
            .factory
            .new_import_clause(phase_modifier, identifier, named_bindings);
        let result = self.finish_node(node, pos);
        self.statement_has_await_identifier = save_has_await_identifier;
        result
    }

    // Go: parser/parser.go:2426 parseNamespaceImport
    pub fn parse_namespace_import(&mut self) -> Node {
        // NameSpaceImport:
        //  * as ImportedBinding
        let pos = self.node_pos();
        self.parse_expected(SyntaxKind::AsteriskToken);
        self.parse_expected(SyntaxKind::AsKeyword);
        let name = self.parse_identifier();
        let node = self.factory.new_namespace_import(name);
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:2436 parseNamedImports
    pub fn parse_named_imports(&mut self) -> Node {
        let pos = self.node_pos();
        // NamedImports:
        //  { }
        //  { ImportsList }
        //  { ImportsList, }
        let imports = self.parse_bracketed_list(
            ParsingContext::ImportOrExportSpecifiers,
            Parser::parse_import_specifier,
            SyntaxKind::OpenBraceToken,
            SyntaxKind::CloseBraceToken,
        );
        let node = self.factory.new_named_imports(imports);
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:2446 parseImportSpecifier
    pub fn parse_import_specifier(&mut self) -> Node {
        let pos = self.node_pos();
        let (is_type_only, property_name, name) =
            self.parse_import_or_export_specifier(SyntaxKind::ImportSpecifier);
        let identifier_name;
        if name.kind(self.ast) == SyntaxKind::Identifier {
            identifier_name = name;
        } else {
            let range = self.skip_range_trivia(name.loc(self.ast));
            self.parse_error_at_range(range, diag::Identifier_expected, args![]);
            identifier_name = self.new_identifier("");
            self.finish_node(identifier_name, name.pos(self.ast));
        }
        let node = self
            .factory
            .new_import_specifier(is_type_only, property_name, identifier_name);
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:2461 parseImportOrExportSpecifier
    pub fn parse_import_or_export_specifier(&mut self, kind: SyntaxKind) -> (bool, Node, Node) {
        // ImportSpecifier:
        //   BindingIdentifier
        //   ModuleExportName as BindingIdentifier
        // ExportSpecifier:
        //   ModuleExportName
        //   ModuleExportName as ModuleExportName
        // let checkIdentifierIsKeyword = isKeyword(token()) && !isIdentifier();
        // let checkIdentifierStart = scanner.getTokenStart();
        // let checkIdentifierEnd = scanner.getTokenEnd();
        let mut is_type_only = false;
        let mut property_name = Node::NIL;
        let mut can_parse_as_keyword = true;
        let disallow_keywords = kind == SyntaxKind::ImportSpecifier;
        // PERF: parsefast2. Go tests `name.Kind == KindIdentifier &&
        // name.Text() == "type"`; both reads are store accesses here. The
        // name is that identifier exactly when it is made from a `type`
        // token (the token value is the text, and its keyword is the
        // token), so the token decides with no read.
        let name_is_type = self.token == SyntaxKind::TypeKeyword;
        let (mut name, mut name_ok) = self.parse_module_export_name(disallow_keywords);
        self.ensure(
            name_is_type
                == (name.kind(self.ast) == SyntaxKind::Identifier && name.text(self.ast) == "type"),
            "an export name is `type` exactly when its token is",
        );
        if name_is_type {
            // If the first token of an import specifier is 'type', there are a lot of possibilities,
            // especially if we see 'as' afterwards:
            //
            // import { type } from "mod";          - isTypeOnly: false,   name: type
            // import { type as } from "mod";       - isTypeOnly: true,    name: as
            // import { type as as } from "mod";    - isTypeOnly: false,   name: as,    propertyName: type
            // import { type as as as } from "mod"; - isTypeOnly: true,    name: as,    propertyName: as
            if self.token == SyntaxKind::AsKeyword {
                // { type as ...? }
                let first_as = self.parse_identifier_name();
                if self.token == SyntaxKind::AsKeyword {
                    // { type as as ...? }
                    let second_as = self.parse_identifier_name();
                    if self.can_parse_module_export_name() {
                        // { type as as something }
                        // { type as as "something" }
                        is_type_only = true;
                        property_name = first_as;
                        (name, name_ok) = self.parse_module_export_name(disallow_keywords);
                        can_parse_as_keyword = false;
                    } else {
                        // { type as as }
                        property_name = name;
                        name = second_as;
                        can_parse_as_keyword = false;
                    }
                } else if self.can_parse_module_export_name() {
                    // { type as something }
                    // { type as "something" }
                    property_name = name;
                    can_parse_as_keyword = false;
                    (name, name_ok) = self.parse_module_export_name(disallow_keywords);
                } else {
                    // { type as }
                    is_type_only = true;
                    name = first_as;
                }
            } else if self.can_parse_module_export_name() {
                // { type something ...? }
                // { type "something" ...? }
                is_type_only = true;
                (name, name_ok) = self.parse_module_export_name(disallow_keywords);
            }
        }
        if can_parse_as_keyword && self.token == SyntaxKind::AsKeyword {
            property_name = name;
            self.parse_expected(SyntaxKind::AsKeyword);
            (name, name_ok) = self.parse_module_export_name(disallow_keywords);
        }

        if !name_ok {
            let range = self.skip_range_trivia(name.loc(self.ast));
            self.parse_error_at_range(range, diag::Identifier_expected, args![]);
        }

        (is_type_only, property_name, name)
    }

    // Go: parser/parser.go:2533 canParseModuleExportName
    pub fn can_parse_module_export_name(&self) -> bool {
        token_is_identifier_or_keyword(self.token) || self.token == SyntaxKind::StringLiteral
    }

    // Go: parser/parser.go:2537 parseModuleExportName
    pub fn parse_module_export_name(&mut self, disallow_keywords: bool) -> (Node, bool) {
        let mut name_ok = true;

        if self.token == SyntaxKind::StringLiteral {
            return (self.parse_literal_expression(), name_ok);
        }
        if disallow_keywords && is_keyword(self.token) && !self.is_identifier() {
            name_ok = false;
        }
        (self.parse_identifier_name(), name_ok)
    }

    // Go: parser/parser.go:2549 tryParseImportAttributes
    pub fn try_parse_import_attributes(&mut self) -> Node {
        if self.token == SyntaxKind::WithKeyword
            || (self.token == SyntaxKind::AssertKeyword && !self.has_preceding_line_break())
        {
            if self.token == SyntaxKind::AssertKeyword {
                self.parse_error_at_current_token(
                    diag::Import_assertions_have_been_replaced_by_import_attributes_Use_with_instead_of_assert,
                    args![],
                );
            }
            let token = self.token;
            return self.parse_import_attributes(token, false /*skipKeyword*/);
        }
        Node::NIL
    }

    // Go: parser/parser.go:2559 parseExportAssignment
    pub fn parse_export_assignment(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
    ) -> Node {
        let save_context_flags = self.context_flags;
        let save_has_await_identifier = self.statement_has_await_identifier;
        self.set_context_flags(NodeFlags::AWAIT_CONTEXT, true);
        let mut is_export_equals = false;
        if self.parse_optional(SyntaxKind::EqualsToken) {
            is_export_equals = true;
        } else {
            self.parse_expected(SyntaxKind::DefaultKeyword);
        }
        let expression = self.parse_assignment_expression_or_higher();
        self.parse_semicolon();
        self.context_flags = save_context_flags;
        self.statement_has_await_identifier = save_has_await_identifier;
        let node = self
            .factory
            .new_export_assignment(modifiers, is_export_equals, expression);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:2579 parseNamespaceExportDeclaration
    pub fn parse_namespace_export_declaration(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
    ) -> Node {
        self.parse_expected(SyntaxKind::AsKeyword);
        self.parse_expected(SyntaxKind::NamespaceKeyword);
        let save_has_await_identifier = self.statement_has_await_identifier;
        let name = self.parse_identifier();
        self.statement_has_await_identifier = save_has_await_identifier;
        self.parse_semicolon();
        // NamespaceExportDeclaration nodes cannot have decorators or modifiers, we attach them here so we can report them in the grammar checker
        let node = self
            .factory
            .new_namespace_export_declaration(modifiers, name);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:2592 parseExportDeclaration
    pub fn parse_export_declaration(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
    ) -> Node {
        let save_context_flags = self.context_flags;
        let save_has_await_identifier = self.statement_has_await_identifier;
        self.set_context_flags(NodeFlags::AWAIT_CONTEXT, true);
        let mut export_clause = Node::NIL;
        let mut module_specifier = Node::NIL;
        let mut attributes = Node::NIL;
        let is_type_only = self.parse_optional(SyntaxKind::TypeKeyword);
        let namespace_export_pos = self.node_pos();
        if self.parse_optional(SyntaxKind::AsteriskToken) {
            if self.parse_optional(SyntaxKind::AsKeyword) {
                export_clause = self.parse_namespace_export(namespace_export_pos);
            }
            self.parse_expected(SyntaxKind::FromKeyword);
            module_specifier = self.parse_module_specifier();
        } else {
            export_clause = self.parse_named_exports();
            // It is not uncommon to accidentally omit the 'from' keyword. Additionally, in editing scenarios,
            // the 'from' keyword can be parsed as a named export when the export clause is unterminated (i.e. `export { from "moduleName";`)
            // If we don't have a 'from' keyword, see if we have a string literal such that ASI won't take effect.
            if self.token == SyntaxKind::FromKeyword
                || (self.token == SyntaxKind::StringLiteral && !self.has_preceding_line_break())
            {
                self.parse_expected(SyntaxKind::FromKeyword);
                module_specifier = self.parse_module_specifier();
            }
        }
        if module_specifier.is_some()
            && (self.token == SyntaxKind::WithKeyword || self.token == SyntaxKind::AssertKeyword)
            && !self.has_preceding_line_break()
        {
            if self.token == SyntaxKind::AssertKeyword {
                self.parse_error_at_current_token(
                    diag::Import_assertions_have_been_replaced_by_import_attributes_Use_with_instead_of_assert,
                    args![],
                );
            }
            let token = self.token;
            attributes = self.parse_import_attributes(token, false /*skipKeyword*/);
        }
        self.parse_semicolon();
        self.context_flags = save_context_flags;
        self.statement_has_await_identifier = save_has_await_identifier;
        let node = self.factory.new_export_declaration(
            modifiers,
            is_type_only,
            export_clause,
            module_specifier,
            attributes,
        );
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:2632 parseNamespaceExport
    pub fn parse_namespace_export(&mut self, pos: i32) -> Node {
        let (export_name, _) = self.parse_module_export_name(false /*disallowKeywords*/);
        let node = self.factory.new_namespace_export(export_name);
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:2637 parseNamedExports
    pub fn parse_named_exports(&mut self) -> Node {
        let pos = self.node_pos();
        // NamedImports:
        //  { }
        //  { ImportsList }
        //  { ImportsList, }
        let exports = self.parse_bracketed_list(
            ParsingContext::ImportOrExportSpecifiers,
            Parser::parse_export_specifier,
            SyntaxKind::OpenBraceToken,
            SyntaxKind::CloseBraceToken,
        );
        let node = self.factory.new_named_exports(exports);
        self.finish_node(node, pos)
    }

    // Go: parser/parser.go:2647 parseExportSpecifier
    pub fn parse_export_specifier(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        let (is_type_only, property_name, name) =
            self.parse_import_or_export_specifier(SyntaxKind::ExportSpecifier);
        let node = self
            .factory
            .new_export_specifier(is_type_only, property_name, name);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }
}
