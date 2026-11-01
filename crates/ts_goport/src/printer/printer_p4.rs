use crate::gostd::debug::kind_string;
use crate::prelude::*;

// Port of printer/printer.go lines 3690 to 4691: declarations, module
// references, clauses, property assignments, enum members, JSDoc and
// top-level nodes.
//
// PORT: every Go `*ast.X` parameter is a `Node`. Go `node.AsX()` conversions
// are dropped. Go `(*Printer).emitX` method values passed to `emitList` are
// `Printer::emit_x` (`fn(&mut Printer, Node)`).
// PORT: Go variadic `greatestEnd(end, nodes...)` is
// `greatest_end(end, &[&a, &b])`, where each element is a `Node`,
// `NodeList`, `ModifierList` or `TextRange` behind the `tryGetEnd` trait of
// printer/utilities.rs.

//
// Declarations
//

impl<'a> Printer<'a> {
    // Go: printer.go:3702 emitVariableDeclaration
    pub(crate) fn emit_variable_declaration(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_binding_name(node.name(self.ast));
        self.emit_punctuation_node(node.exclamation_token(self.ast));
        self.emit_type_annotation(node.type_(self.ast));
        let type_node = self.emit_context.get_type_node(node.name(self.ast));
        self.emit_initializer(
            node.initializer(self.ast),
            greatest_end(
                self.ast,
                node.name(self.ast).end(self.ast),
                &[&node.type_(self.ast), &type_node],
            ),
            node,
        );
        self.exit_node(node, state);
    }

    // Go: printer.go:3711 emitVariableDeclarationNode
    pub(crate) fn emit_variable_declaration_node(&mut self, node: Node) {
        self.emit_variable_declaration(node);
    }

    // Go: printer.go:3715 emitVariableDeclarationList
    pub(crate) fn emit_variable_declaration_list(&mut self, node: Node) {
        let state = self.enter_node(node);
        if is_var_let(self.ast, node) {
            self.write_keyword("let");
        } else if is_var_const(self.ast, node) {
            self.write_keyword("const");
        } else if is_var_using(self.ast, node) {
            self.write_keyword("using");
        } else if is_var_await_using(self.ast, node) {
            self.write_keyword("await");
            self.write_space();
            self.write_keyword("using");
        } else {
            self.write_keyword("var");
        }
        self.write_space();
        self.emit_list(
            Printer::emit_variable_declaration_node,
            node,
            node.declarations(self.ast),
            ListFormat::VARIABLE_DECLARATION_LIST,
        );
        self.exit_node(node, state);
    }

    // Go: printer.go:3736 emitFunctionDeclaration
    pub(crate) fn emit_function_declaration(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.generate_name_if_needed(node.name(self.ast));
        self.emit_modifier_list(
            node,
            node.modifiers(self.ast),
            false, /*allowDecorators*/
        );
        self.write_keyword("function");
        self.emit_token_node(node.asterisk_token(self.ast));
        self.write_space();
        let name = node.name(self.ast);
        if name != Node::NIL {
            self.emit_identifier_name(name);
        }
        let indented = self.should_emit_indented(node);
        self.increase_indent_if(indented);
        self.push_name_generation_scope(node);
        self.emit_signature(node);
        self.emit_function_body_node(node.body(self.ast));
        self.pop_name_generation_scope(node);
        self.decrease_indent_if(indented);
        self.exit_node(node, state);
    }

    // Go: printer.go:3756 emitClassDeclaration
    pub(crate) fn emit_class_declaration(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.generate_name_if_needed(node.name(self.ast));
        let pos = self.emit_modifier_list(
            node,
            node.modifiers(self.ast),
            true, /*allowDecorators*/
        );
        self.emit_token(SyntaxKind::ClassKeyword, pos, WriteKind::KEYWORD, node);
        if node.name(self.ast) != Node::NIL {
            self.write_space();
            self.emit_identifier_name(node.name(self.ast));
        }
        let indented = self.should_emit_indented(node);
        self.increase_indent_if(indented);
        self.emit_type_parameters(node, node.type_parameter_list(self.ast));
        self.emit_list(
            Printer::emit_heritage_clause_node,
            node,
            node.heritage_clauses(self.ast),
            ListFormat::CLASS_HERITAGE_CLAUSES,
        );
        self.write_space();
        self.write_punctuation("{");
        self.push_name_generation_scope(node);
        self.generate_all_member_names(node.member_list(self.ast));
        self.emit_list(
            Printer::emit_class_element,
            node,
            node.member_list(self.ast),
            ListFormat::CLASS_MEMBERS,
        );
        self.pop_name_generation_scope(node);
        self.write_punctuation("}");
        self.decrease_indent_if(indented);
        self.exit_node(node, state);
    }

    // Go: printer.go:3780 emitInterfaceDeclaration
    pub(crate) fn emit_interface_declaration(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_modifier_list(
            node,
            node.modifiers(self.ast),
            false, /*allowDecorators*/
        );
        self.write_keyword("interface");
        self.write_space();
        self.emit_binding_identifier(node.name(self.ast));
        self.emit_type_parameters(node, node.type_parameter_list(self.ast));
        self.emit_list(
            Printer::emit_heritage_clause_node,
            node,
            node.heritage_clauses(self.ast),
            ListFormat::HERITAGE_CLAUSES,
        );
        self.write_space();
        self.write_punctuation("{");
        self.push_name_generation_scope(node);
        self.generate_all_member_names(node.member_list(self.ast));
        self.emit_list(
            Printer::emit_type_element,
            node,
            node.member_list(self.ast),
            ListFormat::INTERFACE_MEMBERS,
        );
        self.pop_name_generation_scope(node);
        self.write_punctuation("}");
        self.exit_node(node, state);
    }

    // Go: printer.go:3798 emitTypeAliasDeclaration
    pub(crate) fn emit_type_alias_declaration(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_modifier_list(
            node,
            node.modifiers(self.ast),
            false, /*allowDecorators*/
        );
        self.write_keyword("type");
        self.write_space();
        self.emit_binding_identifier(node.name(self.ast));
        self.emit_type_parameters(node, node.type_parameter_list(self.ast));
        self.write_space();
        self.write_punctuation("=");
        self.write_space();
        self.emit_type_node_outside_extends(node.type_(self.ast));
        self.write_trailing_semicolon();
        self.exit_node(node, state);
    }

    // Go: printer.go:3813 emitEnumDeclaration
    pub(crate) fn emit_enum_declaration(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_modifier_list(
            node,
            node.modifiers(self.ast),
            false, /*allowDecorators*/
        );
        self.write_keyword("enum");
        self.write_space();
        self.emit_binding_identifier(node.name(self.ast));
        self.write_space();
        self.write_punctuation("{");
        self.emit_list(
            Printer::emit_enum_member_node,
            node,
            node.member_list(self.ast),
            ListFormat::ENUM_MEMBERS,
        );
        self.write_punctuation("}");
        self.exit_node(node, state);
    }

    // Go: printer.go:3826 emitModuleDeclaration
    pub(crate) fn emit_module_declaration(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_modifier_list(
            node,
            node.modifiers(self.ast),
            false, /*allowDecorators*/
        );
        if node.keyword(self.ast) != SyntaxKind::GlobalKeyword {
            self.write_keyword(if node.keyword(self.ast) == SyntaxKind::NamespaceKeyword {
                "namespace"
            } else {
                "module"
            });
            self.write_space();
        }
        self.emit_module_name(node.name(self.ast));
        let mut body = node.body(self.ast);
        while body != Node::NIL && is_module_declaration(self.ast, body) {
            let module = body;
            self.write_punctuation(".");
            self.emit_nested_module_name(module.name(self.ast));
            body = module.body(self.ast);
        }
        if node.attributes(self.ast).is_some() {
            self.write_space();
            self.write_keyword("with");
            self.write_space();
            self.emit_type_node(node.attributes(self.ast), TypePrecedence::NON_ARRAY);
        }
        if body == Node::NIL {
            self.write_trailing_semicolon();
        } else {
            self.write_space();
            self.emit_module_block(body);
        }
        self.exit_node(node, state);
    }

    // Go: printer.go:3856 emitModuleBlock
    pub(crate) fn emit_module_block(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.generate_names(node);
        self.emit_token(
            SyntaxKind::OpenBraceToken,
            node.pos(self.ast),
            WriteKind::PUNCTUATION,
            node,
        );
        let format = if self.is_empty_block(node, node.statement_list(self.ast))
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

    // Go: printer.go:3868 emitCaseBlock
    pub(crate) fn emit_case_block(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_token(
            SyntaxKind::OpenBraceToken,
            node.pos(self.ast),
            WriteKind::PUNCTUATION,
            node,
        );
        self.emit_list(
            Printer::emit_case_or_default_clause_node,
            node,
            node.clauses(self.ast),
            ListFormat::CASE_BLOCK_CLAUSES,
        );
        self.emit_token_ex(
            SyntaxKind::CloseBraceToken,
            node.clauses(self.ast).end(self.ast),
            WriteKind::PUNCTUATION,
            node,
            TokenEmitFlags::INDENT_LEADING_COMMENTS,
        );
        self.exit_node(node, state);
    }

    // Go: printer.go:3876 emitImportEqualsDeclaration
    pub(crate) fn emit_import_equals_declaration(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_modifier_list(
            node,
            node.modifiers(self.ast),
            false, /*allowDecorators*/
        );
        let pos = self.emit_token(
            SyntaxKind::ImportKeyword,
            greatest_end(self.ast, node.pos(self.ast), &[&node.modifiers(self.ast)]),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        if node.is_type_only(self.ast) {
            self.emit_token(SyntaxKind::TypeKeyword, pos, WriteKind::KEYWORD, node);
            self.write_space();
        }
        self.emit_binding_identifier(node.name(self.ast));
        self.write_space();
        self.emit_token(
            SyntaxKind::EqualsToken,
            node.name(self.ast).end(self.ast),
            WriteKind::PUNCTUATION,
            node,
        );
        self.write_space();
        self.emit_module_reference(node.module_reference(self.ast));
        self.write_trailing_semicolon();
        self.exit_node(node, state);
    }

    // Go: printer.go:3894 emitModuleReference
    pub(crate) fn emit_module_reference(&mut self, node: Node) {
        match node.kind(self.ast) {
            SyntaxKind::Identifier => self.emit_identifier_reference(node),
            SyntaxKind::QualifiedName => self.emit_qualified_name(node),
            SyntaxKind::ExternalModuleReference => self.emit_external_module_reference(node),
            kind => panic!("unhandled ModuleReference: {}", kind_string(kind)),
        }
    }

    // Go: printer.go:3907 emitImportDeclaration
    pub(crate) fn emit_import_declaration(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_modifier_list(
            node,
            node.modifiers(self.ast),
            false, /*allowDecorators*/
        );
        self.emit_token(
            SyntaxKind::ImportKeyword,
            greatest_end(self.ast, node.pos(self.ast), &[&node.modifiers(self.ast)]),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        if node.import_clause(self.ast) != Node::NIL {
            self.emit_import_clause(node.import_clause(self.ast));
            self.write_space();
            self.emit_token(
                SyntaxKind::FromKeyword,
                node.import_clause(self.ast).end(self.ast),
                WriteKind::KEYWORD,
                node,
            );
            self.write_space();
        }
        self.emit_expression(node.module_specifier(self.ast), OperatorPrecedence::LOWEST);
        if node.attributes(self.ast) != Node::NIL {
            self.write_space();
            self.emit_import_attributes(node.attributes(self.ast));
        }
        self.write_trailing_semicolon();
        self.exit_node(node, state);
    }

    // Go: printer.go:3927 emitImportClause
    pub(crate) fn emit_import_clause(&mut self, node: Node) {
        let state = self.enter_node(node);
        if node.phase_modifier(self.ast) != SyntaxKind::Unknown {
            self.emit_token(
                node.phase_modifier(self.ast),
                node.pos(self.ast),
                WriteKind::KEYWORD,
                node,
            );
            self.write_space();
        }
        let name = node.name(self.ast);
        if name != Node::NIL {
            self.emit_binding_identifier(node.name(self.ast));
            if node.named_bindings(self.ast) != Node::NIL {
                self.emit_token(
                    SyntaxKind::CommaToken,
                    name.end(self.ast),
                    WriteKind::PUNCTUATION,
                    node,
                );
                self.write_space();
            }
        }
        self.emit_named_import_bindings(node.named_bindings(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer.go:3944 emitNamespaceImport
    pub(crate) fn emit_namespace_import(&mut self, node: Node) {
        let state = self.enter_node(node);
        let pos = self.emit_token(
            SyntaxKind::AsteriskToken,
            node.pos(self.ast),
            WriteKind::PUNCTUATION,
            node,
        );
        self.write_space();
        self.emit_token(SyntaxKind::AsKeyword, pos, WriteKind::KEYWORD, node);
        self.write_space();
        self.emit_binding_identifier(node.name(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer.go:3954 emitNamedImports
    pub(crate) fn emit_named_imports(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.write_punctuation("{");
        self.emit_list(
            Printer::emit_import_specifier_node,
            node,
            node.element_list(self.ast),
            ListFormat::NAMED_IMPORTS_OR_EXPORTS_ELEMENTS,
        );
        self.write_punctuation("}");
        self.exit_node(node, state);
    }

    // Go: printer.go:3962 emitNamedImportBindings
    pub(crate) fn emit_named_import_bindings(&mut self, node: Node) {
        if node == Node::NIL {
            return;
        }
        match node.kind(self.ast) {
            SyntaxKind::NamespaceImport => self.emit_namespace_import(node),
            SyntaxKind::NamedImports => self.emit_named_imports(node),
            kind => panic!("unhandled NamedImportBindings: {}", kind_string(kind)),
        }
    }

    // Go: printer.go:3976 emitImportSpecifier
    pub(crate) fn emit_import_specifier(&mut self, node: Node) {
        let state = self.enter_node(node);
        if node.is_type_only(self.ast) {
            self.write_keyword("type");
            self.write_space();
        }
        if node.property_name(self.ast) != Node::NIL {
            self.emit_module_export_name(node.property_name(self.ast));
            self.write_space();
            self.emit_token(
                SyntaxKind::AsKeyword,
                node.property_name(self.ast).end(self.ast),
                WriteKind::KEYWORD,
                node,
            );
            self.write_space();
        }
        self.emit_binding_identifier(node.name(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer.go:3992 emitImportSpecifierNode
    pub(crate) fn emit_import_specifier_node(&mut self, node: Node) {
        self.emit_import_specifier(node);
    }

    // Go: printer.go:3996 emitExportAssignment
    pub(crate) fn emit_export_assignment(&mut self, node: Node) {
        let state = self.enter_node(node);
        let next_pos = self.emit_token(
            SyntaxKind::ExportKeyword,
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        if node.is_export_equals(self.ast) {
            self.emit_token(SyntaxKind::EqualsToken, next_pos, WriteKind::OPERATOR, node);
        } else {
            self.emit_token(
                SyntaxKind::DefaultKeyword,
                next_pos,
                WriteKind::KEYWORD,
                node,
            );
        }
        self.write_space();
        if node.is_export_equals(self.ast) {
            self.emit_expression(node.expression(self.ast), OperatorPrecedence::ASSIGNMENT);
        } else {
            // parenthesize `class` and `function` expressions so as not to conflict with exported `class` and `function` declarations
            let expr = get_leftmost_expression(
                self.ast,
                node.expression(self.ast),
                false, /*stopAtCallExpressions*/
            );
            if is_class_expression(self.ast, expr) || is_function_expression(self.ast, expr) {
                self.emit_expression(node.expression(self.ast), OperatorPrecedence::PARENTHESES);
            } else {
                self.emit_expression(node.expression(self.ast), OperatorPrecedence::ASSIGNMENT);
            }
        }
        self.write_trailing_semicolon();
        self.exit_node(node, state);
    }

    // Go: printer.go:4021 emitExportDeclaration
    pub(crate) fn emit_export_declaration(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_modifier_list(
            node,
            node.modifiers(self.ast),
            false, /*allowDecorators*/
        );
        let mut pos = self.emit_token(
            SyntaxKind::ExportKeyword,
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        if node.is_type_only(self.ast) {
            pos = self.emit_token(SyntaxKind::TypeKeyword, pos, WriteKind::KEYWORD, node);
            self.write_space();
        }
        if node.export_clause(self.ast) != Node::NIL {
            self.emit_named_export_bindings(node.export_clause(self.ast));
        } else {
            pos = self.emit_token(SyntaxKind::AsteriskToken, pos, WriteKind::PUNCTUATION, node);
        }
        if node.module_specifier(self.ast) != Node::NIL {
            self.write_space();
            self.emit_token(
                SyntaxKind::FromKeyword,
                greatest_end(self.ast, pos, &[&node.export_clause(self.ast)]),
                WriteKind::KEYWORD,
                node,
            );
            self.write_space();
            self.emit_expression(node.module_specifier(self.ast), OperatorPrecedence::LOWEST);
        }
        if node.attributes(self.ast) != Node::NIL {
            self.write_space();
            self.emit_import_attributes(node.attributes(self.ast));
        }
        self.write_trailing_semicolon();
        self.exit_node(node, state);
    }

    // Go: printer.go:4049 emitImportAttributes
    pub(crate) fn emit_import_attributes(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_token(
            node.token(self.ast),
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        // PORT: Go `node.AsImportAttributes().Attributes` is the
        // `attribute_list()` accessor of ast/node.rs.
        self.emit_list(
            Printer::emit_import_attribute_node,
            node,
            node.attribute_list(self.ast),
            ListFormat::IMPORT_ATTRIBUTES,
        );
        self.exit_node(node, state);
    }

    // Go: printer.go:4057 emitImportAttribute
    pub(crate) fn emit_import_attribute(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_import_attribute_name(node.name(self.ast));
        self.write_punctuation(":");
        self.write_space();
        let value = node.value(self.ast);
        if !self
            .emit_context
            .emit_flags(node.value(self.ast))
            .intersects(EmitFlags::NO_LEADING_COMMENTS)
        {
            let comment_range = self.emit_context.comment_range(value);
            self.emit_trailing_comments(comment_range.pos(), CommentSeparator::AFTER);
        }
        self.emit_expression(value, OperatorPrecedence::DISALLOW_COMMA);
        self.exit_node(node, state);
    }

    // Go: printer.go:4071 emitImportAttributeNode
    pub(crate) fn emit_import_attribute_node(&mut self, node: Node) {
        self.emit_import_attribute(node);
    }

    // Go: printer.go:4075 emitNamespaceExportDeclaration
    pub(crate) fn emit_namespace_export_declaration(&mut self, node: Node) {
        let state = self.enter_node(node);
        let mut pos = self.emit_token(
            SyntaxKind::ExportKeyword,
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        pos = self.emit_token(SyntaxKind::AsKeyword, pos, WriteKind::KEYWORD, node);
        self.write_space();
        self.emit_token(SyntaxKind::NamespaceKeyword, pos, WriteKind::KEYWORD, node);
        self.write_space();
        self.emit_binding_identifier(node.name(self.ast));
        self.write_trailing_semicolon();
        self.exit_node(node, state);
    }

    // Go: printer.go:4088 emitNamespaceExport
    pub(crate) fn emit_namespace_export(&mut self, node: Node) {
        let state = self.enter_node(node);
        let pos = self.emit_token(
            SyntaxKind::AsteriskToken,
            node.pos(self.ast),
            WriteKind::PUNCTUATION,
            node,
        );
        self.write_space();
        self.emit_token(SyntaxKind::AsKeyword, pos, WriteKind::KEYWORD, node);
        self.write_space();
        self.emit_module_export_name(node.name(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer.go:4098 emitNamedExports
    pub(crate) fn emit_named_exports(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.write_punctuation("{");
        self.emit_list(
            Printer::emit_export_specifier_node,
            node,
            node.element_list(self.ast),
            ListFormat::NAMED_IMPORTS_OR_EXPORTS_ELEMENTS,
        );
        self.write_punctuation("}");
        self.exit_node(node, state);
    }

    // Go: printer.go:4106 emitNamedExportBindings
    pub(crate) fn emit_named_export_bindings(&mut self, node: Node) {
        match node.kind(self.ast) {
            SyntaxKind::NamespaceExport => self.emit_namespace_export(node),
            SyntaxKind::NamedExports => self.emit_named_exports(node),
            kind => panic!("unhandled NamedExportBindings: {}", kind_string(kind)),
        }
    }

    // Go: printer.go:4117 emitExportSpecifier
    pub(crate) fn emit_export_specifier(&mut self, node: Node) {
        let state = self.enter_node(node);
        if node.is_type_only(self.ast) {
            self.write_keyword("type");
            self.write_space();
        }
        if node.property_name(self.ast) != Node::NIL {
            self.emit_module_export_name(node.property_name(self.ast));
            self.write_space();
            self.emit_token(
                SyntaxKind::AsKeyword,
                node.property_name(self.ast).end(self.ast),
                WriteKind::KEYWORD,
                node,
            );
            self.write_space();
        }
        self.emit_module_export_name(node.name(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer.go:4133 emitExportSpecifierNode
    pub(crate) fn emit_export_specifier_node(&mut self, node: Node) {
        self.emit_export_specifier(node);
    }

    // Go: printer.go:4137 emitEmbeddedStatement
    pub(crate) fn emit_embedded_statement(&mut self, parent_node: Node, node: Node) {
        if is_block(self.ast, node)
            || self.should_emit_on_single_line(parent_node)
            || self.options.preserve_source_newlines
                && self.get_leading_line_terminator_count(parent_node, node, ListFormat::NONE) == 0
        {
            self.write_space();
            self.emit_statement(node);
        } else {
            self.write_line();
            self.increase_indent();
            if node.kind(self.ast) == SyntaxKind::EmptyStatement {
                self.emit_empty_statement(node, true /*isEmbeddedStatement*/);
            } else {
                self.emit_statement(node);
            }
            self.decrease_indent();
        }
    }

    // Go: printer.go:4155 emitStatement
    pub(crate) fn emit_statement(&mut self, node: Node) {
        if let Some(snippet_element) = self.emit_context.snippet_element(node) {
            self.emit_snippet_node(node, &snippet_element);
            return;
        }

        match node.kind(self.ast) {
            // Statements
            SyntaxKind::Block => self.emit_block(node),
            SyntaxKind::EmptyStatement => {
                self.emit_empty_statement(node, false /*isEmbeddedStatement*/)
            }
            SyntaxKind::VariableStatement => self.emit_variable_statement(node),
            SyntaxKind::ExpressionStatement => self.emit_expression_statement(node),
            SyntaxKind::IfStatement => self.emit_if_statement(node),
            SyntaxKind::DoStatement => self.emit_do_statement(node),
            SyntaxKind::WhileStatement => self.emit_while_statement(node),
            SyntaxKind::ForStatement => self.emit_for_statement(node),
            SyntaxKind::ForInStatement => self.emit_for_in_statement(node),
            SyntaxKind::ForOfStatement => self.emit_for_of_statement(node),
            SyntaxKind::ContinueStatement => self.emit_continue_statement(node),
            SyntaxKind::BreakStatement => self.emit_break_statement(node),
            SyntaxKind::ReturnStatement => self.emit_return_statement(node),
            SyntaxKind::WithStatement => self.emit_with_statement(node),
            SyntaxKind::SwitchStatement => self.emit_switch_statement(node),
            SyntaxKind::LabeledStatement => self.emit_labeled_statement(node),
            SyntaxKind::ThrowStatement => self.emit_throw_statement(node),
            SyntaxKind::TryStatement => self.emit_try_statement(node),
            SyntaxKind::DebuggerStatement => self.emit_debugger_statement(node),
            SyntaxKind::NotEmittedStatement => self.emit_not_emitted_statement(node),

            // Declaration Statements
            SyntaxKind::FunctionDeclaration => self.emit_function_declaration(node),
            SyntaxKind::ClassDeclaration => self.emit_class_declaration(node),
            SyntaxKind::InterfaceDeclaration => self.emit_interface_declaration(node),
            SyntaxKind::TypeAliasDeclaration => {
                self.emit_type_alias_declaration(node);
            }
            SyntaxKind::EnumDeclaration => self.emit_enum_declaration(node),
            SyntaxKind::ModuleDeclaration => self.emit_module_declaration(node),
            SyntaxKind::MissingDeclaration => {
                // Missing declarations do not emit a statement.
            }

            // Import/Export Statements
            SyntaxKind::NamespaceExportDeclaration => self.emit_namespace_export_declaration(node),
            SyntaxKind::ImportEqualsDeclaration => self.emit_import_equals_declaration(node),
            SyntaxKind::ImportDeclaration => self.emit_import_declaration(node),
            SyntaxKind::ExportAssignment => self.emit_export_assignment(node),
            SyntaxKind::ExportDeclaration => self.emit_export_declaration(node),

            kind => panic!("unhandled statement: {}", kind_string(kind)),
        }
    }
}

//
// Module references
//

impl<'a> Printer<'a> {
    // Go: printer.go:4241 emitExternalModuleReference
    pub(crate) fn emit_external_module_reference(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.write_keyword("require");
        self.write_punctuation("(");
        self.emit_expression(
            node.expression(self.ast),
            OperatorPrecedence::DISALLOW_COMMA,
        );
        self.write_punctuation(")");
        self.exit_node(node, state);
    }
}

//
// Clauses
//

impl<'a> Printer<'a> {
    // Go: printer.go:4449 emitCaseOrDefaultClauseStatements
    pub(crate) fn emit_case_or_default_clause_statements(&mut self, node: Node, colon_pos: i32) {
        let statements = node.statement_list(self.ast);
        let emit_as_single_statement = statements.nodes(self.ast).len() == 1
            // treat synthesized nodes as located on the same line for emit purposes
            && (self.current_source_file == Node::NIL
                || node_is_synthesized(self.ast, node)
                || node_is_synthesized(self.ast, statements.nodes(self.ast).get(0))
                || range_start_positions_are_on_same_line(self.ast,
                    node.loc(self.ast),
                    statements.nodes(self.ast).get(0).loc(self.ast),
                    self.current_source_file,
                ));

        let mut format = ListFormat::CASE_OR_DEFAULT_CLAUSE_STATEMENTS;
        if emit_as_single_statement {
            // When emitting as a single statement, use writeToken (no comments) for the colon
            // to avoid duplicating trailing comments that will be picked up by the statement list.
            self.write_token_text(SyntaxKind::ColonToken, WriteKind::PUNCTUATION, colon_pos);
            self.write_space();
            format = format.without(ListFormat::MULTI_LINE | ListFormat::INDENTED);
        } else {
            self.emit_token(
                SyntaxKind::ColonToken,
                colon_pos,
                WriteKind::PUNCTUATION,
                node,
            );
        }

        self.emit_list(Printer::emit_statement, node, statements, format);
    }

    // Go: printer.go:4471 emitCaseClause
    pub(crate) fn emit_case_clause(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_token(
            SyntaxKind::CaseKeyword,
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        self.emit_expression(node.expression(self.ast), OperatorPrecedence::LOWEST);
        self.emit_case_or_default_clause_statements(node, node.expression(self.ast).end(self.ast));
        self.exit_node(node, state);
    }

    // Go: printer.go:4480 emitDefaultClause
    pub(crate) fn emit_default_clause(&mut self, node: Node) {
        let state = self.enter_node(node);
        let pos = self.emit_token(
            SyntaxKind::DefaultKeyword,
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.emit_case_or_default_clause_statements(node, pos);
        self.exit_node(node, state);
    }

    // Go: printer.go:4487 emitCaseOrDefaultClauseNode
    pub(crate) fn emit_case_or_default_clause_node(&mut self, node: Node) {
        match node.kind(self.ast) {
            SyntaxKind::CaseClause => self.emit_case_clause(node),
            SyntaxKind::DefaultClause => self.emit_default_clause(node),
            kind => panic!("unhandled CaseOrDefaultClause: {}", kind_string(kind)),
        }
    }

    // Go: printer.go:4498 emitHeritageClause
    pub(crate) fn emit_heritage_clause(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.write_space();
        self.emit_token(
            node.token(self.ast),
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();
        self.emit_list(
            Printer::emit_heritage_clause_element,
            node,
            node.types(self.ast),
            ListFormat::HERITAGE_CLAUSE_TYPES,
        );
        self.exit_node(node, state);
    }

    // Go: printer.go:4507 emitHeritageClauseElement
    /// Prints one element of a heritage clause: an ExpressionWithTypeArguments, or a
    /// TypeReference in an interface `extends` or a class `implements` clause (tsgo#4797).
    pub(crate) fn emit_heritage_clause_element(&mut self, node: Node) {
        match node.kind(self.ast) {
            SyntaxKind::ExpressionWithTypeArguments => {
                self.emit_expression_with_type_arguments(node)
            }
            SyntaxKind::TypeReference => self.emit_type_reference(node),
            kind => panic!("unhandled HeritageClauseElement: {}", kind_string(kind)),
        }
    }

    // Go: printer.go:4518 emitHeritageClauseNode
    pub(crate) fn emit_heritage_clause_node(&mut self, node: Node) {
        self.emit_heritage_clause(node);
    }

    // Go: printer.go:4522 emitCatchClause
    pub(crate) fn emit_catch_clause(&mut self, node: Node) {
        let state = self.enter_node(node);
        let open_paren_pos = self.emit_token(
            SyntaxKind::CatchKeyword,
            node.pos(self.ast),
            WriteKind::KEYWORD,
            node,
        );
        self.write_space();

        if node.variable_declaration(self.ast) != Node::NIL {
            self.emit_token(
                SyntaxKind::OpenParenToken,
                open_paren_pos,
                WriteKind::PUNCTUATION,
                node,
            );
            self.emit_variable_declaration(node.variable_declaration(self.ast));
            self.emit_token(
                SyntaxKind::CloseParenToken,
                node.variable_declaration(self.ast).end(self.ast),
                WriteKind::PUNCTUATION,
                node,
            );
            self.write_space();
        }

        self.emit_block(node.block(self.ast));
        self.exit_node(node, state);
    }
}

//
// Property assignments
//

impl<'a> Printer<'a> {
    // Go: printer.go:4542 emitPropertyAssignment
    pub(crate) fn emit_property_assignment(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_property_name(node.name(self.ast));
        self.write_punctuation(":");
        self.write_space();
        // This is to ensure that we emit comment in the following case:
        //      For example:
        //          obj = {
        //              id: /*comment1*/ ()=>void
        //          }
        // "comment1" is not considered to be leading comment for node.initializer
        // but rather a trailing comment on the previous node.
        let initializer = node.initializer(self.ast);
        if !self
            .emit_context
            .emit_flags(initializer)
            .intersects(EmitFlags::NO_LEADING_COMMENTS)
        {
            let comment_range = self.emit_context.comment_range(initializer);
            self.emit_trailing_comments(comment_range.pos(), CommentSeparator::AFTER);
        }
        self.emit_expression(initializer, OperatorPrecedence::DISALLOW_COMMA);
        self.exit_node(node, state);
    }

    // Go: printer.go:4563 emitShorthandPropertyAssignment
    pub(crate) fn emit_shorthand_property_assignment(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_property_name(node.name(self.ast));
        if node.object_assignment_initializer(self.ast) != Node::NIL {
            self.write_space();
            self.write_punctuation("=");
            self.write_space();
            self.emit_expression(
                node.object_assignment_initializer(self.ast),
                OperatorPrecedence::DISALLOW_COMMA,
            );
        }
        self.exit_node(node, state);
    }

    // Go: printer.go:4575 emitSpreadAssignment
    pub(crate) fn emit_spread_assignment(&mut self, node: Node) {
        let state = self.enter_node(node);
        if node.expression(self.ast) != Node::NIL {
            self.emit_token(
                SyntaxKind::DotDotDotToken,
                node.pos(self.ast),
                WriteKind::PUNCTUATION,
                node,
            );
            self.emit_expression(
                node.expression(self.ast),
                OperatorPrecedence::DISALLOW_COMMA,
            );
        }
        self.exit_node(node, state);
    }
}

//
// Enum
//

impl<'a> Printer<'a> {
    // Go: printer.go:4588 emitEnumMember
    pub(crate) fn emit_enum_member(&mut self, node: Node) {
        let state = self.enter_node(node);
        self.emit_property_name(node.name(self.ast));
        self.emit_initializer(
            node.initializer(self.ast),
            node.name(self.ast).end(self.ast),
            node,
        );
        self.exit_node(node, state);
    }

    // Go: printer.go:4595 emitEnumMemberNode
    pub(crate) fn emit_enum_member_node(&mut self, node: Node) {
        self.emit_enum_member(node);
    }
}

//
// JSDoc
//

impl<'a> Printer<'a> {
    // Go: printer.go:4603 emitJSDocNode
    pub(crate) fn emit_js_doc_node(&mut self, _node: Node) {
        // !!!
        panic!("not implemented");
    }
}

//
// Top-level nodes
//

impl<'a> Printer<'a> {
    // Go: printer.go:4612 emitShebangIfNeeded
    pub(crate) fn emit_shebang_if_needed(&mut self, node: Node) {
        if node_is_synthesized(self.ast, node) {
            return;
        }
        let shebang = get_shebang(&source_file_text(self.ast, node));
        if !shebang.is_empty() {
            self.write_comment(&shebang);
            self.write_line();
        }
    }

    // Go: printer.go:4623 emitPrologueDirectives
    pub(crate) fn emit_prologue_directives(&mut self, statements: NodeList) -> i32 {
        for (i, statement) in statements.nodes(self.ast).iter().enumerate() {
            if is_prologue_directive(self.ast, statement) {
                self.write_line();
                self.emit_statement(statement);
            } else {
                return i as i32;
            }
        }
        statements.nodes(self.ast).len() as i32
    }

    // Go: printer.go:4635 emitHelpers
    pub(crate) fn emit_helpers(&mut self, node: Node) -> bool {
        let mut helpers_emitted = false;
        let source_file = self.current_source_file;
        let should_skip = source_file != Node::NIL
            && self.emit_context.has_recorded_external_helpers(source_file);
        let mut helpers = self.emit_context.get_emit_helpers(node).to_vec();
        if !helpers.is_empty() {
            // Go: printer/printer.go:4634 slices.SortStableFunc(helpers, compareEmitHelpers)
            crate::gostd::slices::sort_stable_func(&mut helpers, |x, y| compare_emit_helpers(x, y));
            for helper in &helpers {
                if !helper.scoped {
                    if should_skip {
                        continue;
                    }
                }
                if let Some(text_callback) = &helper.text_callback {
                    // PORT: Go passes the `p.makeFileLevelOptimisticUniqueName`
                    // func value. Here a closure calls the Printer method.
                    let text = text_callback(&mut |name: &str| {
                        self.make_file_level_optimistic_unique_name(name)
                    });
                    self.write_lines(&text);
                } else {
                    self.write_lines(&helper.text);
                }
                helpers_emitted = true;
            }
        }

        helpers_emitted
    }

    // Go: printer.go:4663 emitSourceFile
    pub(crate) fn emit_source_file(&mut self, node: Node) {
        let saved_current_source_file = self.current_source_file;
        let saved_comments_disabled = self.comments_disabled;
        self.current_source_file = node;

        self.write_line();

        let statements = node.statement_list(self.ast);
        self.push_name_generation_scope(node);
        self.generate_all_names(statements);

        let mut index = 0;
        let info = source_file_parser_fields(self.ast, node);
        // PORT: Go `var state *commentState` starts nil; both branches assign it.
        let state;
        if info.script_kind != ScriptKind::JSON {
            self.emit_shebang_if_needed(node);
            index = self.emit_prologue_directives(statements);
            if !self.writer().is_at_start_of_line() {
                self.write_line();
            }
            state =
                self.emit_detached_comments_before_statement_list(node, statements.loc(self.ast));
            self.emit_helpers(node);
            if info.is_declaration_file {
                self.emit_triple_slash_directives(node);
            }
        } else {
            state =
                self.emit_detached_comments_before_statement_list(node, statements.loc(self.ast));
        }

        // !!! Emit triple-slash directives
        self.emit_list_range(
            Printer::emit_statement,
            node,
            statements,
            ListFormat::MULTI_LINE,
            index,
            -1, /*count*/
        );
        self.pop_name_generation_scope(node);
        self.emit_detached_comments_after_statement_list(node, statements.loc(self.ast), state);
        self.current_source_file = saved_current_source_file;
        self.comments_disabled = saved_comments_disabled;
    }

    // Go: printer.go:4705 emitTripleSlashDirectives
    pub(crate) fn emit_triple_slash_directives(&mut self, node: Node) {
        let info = source_file_parser_fields(self.ast, node);
        self.emit_directive("path", &info.referenced_files);
        self.emit_directive("types", &info.type_reference_directives);
        self.emit_directive("lib", &info.lib_reference_directives);
    }

    // Go: printer.go:4711 emitDirective
    pub(crate) fn emit_directive(&mut self, kind: &str, refs: &[FileReference]) {
        for ref_ in refs {
            let mut resolution_mode = String::new();
            if ref_.resolution_mode != ResolutionMode::NONE {
                resolution_mode = format!(
                    "resolution-mode=\"{}\" ",
                    if ref_.resolution_mode == ResolutionMode::ESM {
                        "import"
                    } else {
                        "require"
                    }
                );
            }
            self.write_comment(&format!(
                "/// <reference {}=\"{}\" {}{}/>",
                kind,
                ref_.file_name,
                resolution_mode,
                if ref_.preserve {
                    "preserve=\"true\" "
                } else {
                    ""
                }
            ));
            self.write_line();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::AssertUnwindSafe;

    // Go prints `%v` of the precedence (printer/printer.go:2867
    // `panic(fmt.Sprintf("unhandled precedence: %v", precedence))`).
    // `ast.OperatorPrecedence` is an int with no `String` method, so Go prints
    // the number. A binary expression whose operator is not a binary operator
    // has the invalid precedence -1 (gaps2a skeptic repro r-prec).
    #[test]
    fn unhandled_precedence_panic_prints_the_number() {
        let ast = &Ast::new();
        let f = NodeFactory::new(ast);
        let (left, right) = (f.new_identifier("x"), f.new_identifier("y"));
        let operator = f.new_token(SyntaxKind::OpenBraceToken);
        let binary = f.new_binary_expression(left, operator, right);
        let mut printer = new_printer(
            ast,
            PrinterOptions::default(),
            PrintHandlers::default(),
            None,
        );
        let payload = std::panic::catch_unwind(AssertUnwindSafe(|| {
            printer.get_binary_expression_precedence(binary)
        }))
        .expect_err("no panic");
        assert_eq!(
            payload.downcast_ref::<String>().map(String::as_str),
            Some("unhandled precedence: -1")
        );
    }
}
