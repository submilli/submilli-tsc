//! Functions, interfaces, type aliases, enums and modules.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use crate::frontend::prelude::*;

impl<'a> Parser<'a> {
    // Go: parser/parser.go:1715 parseFunctionDeclaration
    pub fn parse_function_declaration(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
    ) -> Node {
        self.parse_expected(SyntaxKind::FunctionKeyword);
        let asterisk_token = self.parse_optional_token(SyntaxKind::AsteriskToken);
        // We don't parse the name here in await context, instead we will report a grammar error in the checker.
        let mut name = Node::NIL;
        if modifiers.is_nil()
            || !modifiers
                .modifier_flags(self.ast)
                .intersects(ModifierFlags::DEFAULT)
            || self.is_binding_identifier()
        {
            name = self.parse_binding_identifier();
        }
        let signature_flags = (if asterisk_token.is_some() {
            ParseFlags::YIELD
        } else {
            ParseFlags::NONE
        }) | (if modifiers.is_some()
            && modifiers
                .modifier_flags(self.ast)
                .intersects(ModifierFlags::ASYNC)
        {
            ParseFlags::AWAIT
        } else {
            ParseFlags::NONE
        });
        let type_parameters = self.parse_type_parameters();
        let save_context_flags = self.context_flags;
        if modifiers.is_some()
            && modifiers
                .modifier_flags(self.ast)
                .intersects(ModifierFlags::EXPORT)
        {
            self.set_context_flags(NodeFlags::AWAIT_CONTEXT, true);
        }
        let parameters = self.parse_parameters(signature_flags);
        let return_type = self.parse_return_type(SyntaxKind::ColonToken, false /*isType*/);
        let body =
            self.parse_function_block_or_semicolon(signature_flags, Some(diag::X_or_expected));
        self.context_flags = save_context_flags;
        let node = self.factory.new_function_declaration(
            modifiers,
            asterisk_token,
            name,
            type_parameters,
            parameters,
            return_type,
            body,
        );
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:2130 parseInterfaceDeclaration
    pub fn parse_interface_declaration(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
    ) -> Node {
        self.parse_expected(SyntaxKind::InterfaceKeyword);
        let name = self.parse_identifier();
        let type_parameters = self.parse_type_parameters();
        let heritage_clauses = self.parse_heritage_clauses(true /*isInterface*/);
        let members = self.parse_object_type_members();
        let node = self.factory.new_interface_declaration(
            modifiers,
            name,
            type_parameters,
            heritage_clauses,
            members,
        );
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:2142 parseTypeAliasDeclaration
    pub fn parse_type_alias_declaration(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
    ) -> Node {
        self.parse_expected(SyntaxKind::TypeKeyword);
        if self.has_preceding_line_break() {
            self.parse_error_at_current_token(diag::Line_break_not_permitted_here, args![]);
        }
        let name = self.parse_identifier();
        let type_parameters = self.parse_type_parameters();
        self.parse_expected(SyntaxKind::EqualsToken);
        let type_node = if self.token == SyntaxKind::IntrinsicKeyword
            && self.look_ahead(Parser::next_is_not_dot)
        {
            self.parse_keyword_type_node()
        } else {
            self.parse_type()
        };
        self.parse_semicolon();
        let node =
            self.factory
                .new_type_alias_declaration(modifiers, name, type_parameters, type_node);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:2163 nextIsNotDot
    pub fn next_is_not_dot(&mut self) -> bool {
        self.next_token() != SyntaxKind::DotToken
    }

    // Go: parser/parser.go:2171 parseEnumMember
    // In an ambient declaration, the grammar only allows integer literals as initializers.
    // In a non-ambient declaration, the grammar allows uninitialized members only in a
    // ConstantEnumMemberSection, which starts at the beginning of an enum declaration
    // or any time an integer literal initializer is encountered.
    pub fn parse_enum_member(&mut self) -> Node {
        let pos = self.node_pos();
        let jsdoc = self.jsdoc_scanner_info();
        let name = self.parse_property_name();
        let initializer = self.do_in_context(
            NodeFlags::DISALLOW_IN_CONTEXT,
            false,
            Parser::parse_initializer,
        );
        let node = self.factory.new_enum_member(name, initializer);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        result
    }

    // Go: parser/parser.go:2181 parseEnumDeclaration
    pub fn parse_enum_declaration(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
    ) -> Node {
        let save_has_await_identifier = self.statement_has_await_identifier;
        self.parse_expected(SyntaxKind::EnumKeyword);
        let name = self.parse_identifier();
        let members;
        if self.parse_expected(SyntaxKind::OpenBraceToken) {
            let save_context_flags = self.context_flags;
            self.set_context_flags(NodeFlags::YIELD_CONTEXT | NodeFlags::AWAIT_CONTEXT, false);
            members =
                self.parse_delimited_list(ParsingContext::EnumMembers, Parser::parse_enum_member);
            self.context_flags = save_context_flags;
            self.parse_expected(SyntaxKind::CloseBraceToken);
        } else {
            members = self.create_missing_list();
        }
        let node = self.factory.new_enum_declaration(modifiers, name, members);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        self.statement_has_await_identifier = save_has_await_identifier;
        result
    }

    // Go: parser/parser.go:2202 parseModuleDeclaration
    pub fn parse_module_declaration(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
    ) -> Node {
        let mut keyword = SyntaxKind::ModuleKeyword;
        if self.token == SyntaxKind::GlobalKeyword {
            // global augmentation
            return self.parse_ambient_external_module_declaration(pos, jsdoc, modifiers);
        } else if self.parse_optional(SyntaxKind::NamespaceKeyword) {
            keyword = SyntaxKind::NamespaceKeyword;
        } else {
            self.parse_expected(SyntaxKind::ModuleKeyword);
            if self.token == SyntaxKind::StringLiteral {
                return self.parse_ambient_external_module_declaration(pos, jsdoc, modifiers);
            }
        }
        self.parse_module_or_namespace_declaration(
            pos, jsdoc, modifiers, false, /*nested*/
            keyword,
        )
    }

    // Go: parser/parser.go:2218 parseAmbientExternalModuleDeclaration
    pub fn parse_ambient_external_module_declaration(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
    ) -> Node {
        let name;
        let mut keyword = SyntaxKind::ModuleKeyword;
        let save_has_await_identifier = self.statement_has_await_identifier;
        if self.token == SyntaxKind::GlobalKeyword {
            // parse 'global' as name of global scope augmentation
            name = self.parse_identifier();
            keyword = SyntaxKind::GlobalKeyword;
        } else {
            // parse string literal
            name = self.parse_literal_expression();
        }
        let mut attributes = Node::NIL;
        if keyword == SyntaxKind::ModuleKeyword && self.parse_optional(SyntaxKind::WithKeyword) {
            attributes = self.parse_type_literal();
        }
        let mut body = Node::NIL;
        if self.token == SyntaxKind::OpenBraceToken {
            body = self.parse_module_block();
        } else {
            self.parse_semicolon();
        }
        let node = self
            .factory
            .new_module_declaration(modifiers, keyword, name, attributes, body);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        self.statement_has_await_identifier = save_has_await_identifier;
        result
    }

    // Go: parser/parser.go:2246 parseModuleBlock
    pub fn parse_module_block(&mut self) -> Node {
        let pos = self.node_pos();
        let statements;
        if self.parse_expected(SyntaxKind::OpenBraceToken) {
            statements = self.parse_list(ParsingContext::BlockStatements, Parser::parse_statement);
            self.parse_expected(SyntaxKind::CloseBraceToken);
        } else {
            statements = self.create_missing_list();
        }
        let node = self.factory.new_module_block(statements);
        self.finish_node(node, pos)
    }

    /// The `export` modifier that the inner part of `namespace A.B` gets.
    // PERF: out of line, so this rare arm adds nothing to the frame of
    // `parse_module_or_namespace_declaration`, a recursion over the source:
    // inlined here it took nested namespaces down 3.1% (ARC-004).
    #[inline(never)]
    fn new_implicit_export_modifiers(&mut self) -> ModifierList {
        let implicit_export = self.factory.new_modifier(SyntaxKind::ExportKeyword);
        let node_pos = self.node_pos();
        set_node_loc(
            self.ast,
            implicit_export,
            TextRange::new(node_pos, node_pos),
        );
        set_node_flags(self.ast, implicit_export, NodeFlags::REPARSED);
        // PORT: Go `p.nodeSliceArena.NewSlice1(implicitExport)` is a one-element slice.
        self.new_modifier_list(implicit_export.loc(self.ast), &[implicit_export])
    }

    // Go: parser/parser.go:2258 parseModuleOrNamespaceDeclaration
    pub fn parse_module_or_namespace_declaration(
        &mut self,
        pos: i32,
        jsdoc: JsdocScannerInfo,
        modifiers: ModifierList,
        nested: bool,
        keyword: SyntaxKind,
    ) -> Node {
        let save_has_await_identifier = self.statement_has_await_identifier;
        let name = if nested {
            self.parse_identifier_name()
        } else {
            self.parse_identifier()
        };
        let body;
        if self.parse_optional(SyntaxKind::DotToken) {
            let implicit_modifiers = self.new_implicit_export_modifiers();
            let inner_pos = self.node_pos();
            // One guarded level of the parser's recursion (D-070): a dotted
            // name nests a declaration per name.
            body = self.nested(|p| {
                p.parse_module_or_namespace_declaration(
                    inner_pos,
                    JsdocScannerInfo::default(), /*jsdoc*/
                    implicit_modifiers,
                    true, /*nested*/
                    keyword,
                )
            });
        } else {
            body = self.parse_module_block();
        }
        let node = self
            .factory
            .new_module_declaration(modifiers, keyword, name, Node::NIL, body);
        let result = self.finish_node(node, pos);
        self.with_js_doc(result, jsdoc);
        self.statement_has_await_identifier = save_has_await_identifier;
        result
    }
}
