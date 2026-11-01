use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/grammarchecks.go:1841 checkGrammarConstructorTypeParameters
    pub fn check_grammar_constructor_type_parameters(&mut self, node: Node) -> bool {
        // PORT: Go reads the `TypeParameters` *NodeList field; the Node method
        // `TypeParameterList()` returns that same list.
        let range_ = node.type_parameter_list(self.ast);
        if !range_.is_nil() {
            let pos: i32;
            if range_.pos(self.ast) == range_.end(self.ast) {
                pos = range_.pos(self.ast);
            } else {
                pos = skip_trivia(
                    &source_file_text(self.ast, get_source_file_of_node(self.ast, node)),
                    range_.pos(self.ast),
                );
            }
            return self.grammar_error_at_pos(
                node,
                pos,
                range_.end(self.ast) - pos,
                diag::Type_parameters_cannot_appear_on_a_constructor_declaration,
                args![],
            );
        }

        false
    }

    // Go: checker/grammarchecks.go:1856 checkGrammarConstructorTypeAnnotation
    pub fn check_grammar_constructor_type_annotation(&mut self, node: Node) -> bool {
        let t = node.type_(self.ast);
        if t.is_some() {
            return self.grammar_error_on_node(
                t,
                diag::Type_annotation_cannot_appear_on_a_constructor_declaration,
                args![],
            );
        }
        false
    }

    // Go: checker/grammarchecks.go:1864 checkGrammarProperty
    pub fn check_grammar_property(
        &mut self,
        node: Node, /*Union[PropertyDeclaration, PropertySignature]*/
    ) -> bool {
        let property_name = node.name(self.ast);
        if is_computed_property_name(self.ast, property_name)
            && is_binary_expression(self.ast, property_name.expression(self.ast))
            && property_name
                .expression(self.ast)
                .operator_token(self.ast)
                .kind(self.ast)
                == SyntaxKind::InKeyword
        {
            return self.grammar_error_on_node(
                node.parent(self.ast).members(self.ast).get(0),
                diag::A_mapped_type_may_not_declare_properties_or_methods,
                args![],
            );
        }
        if is_class_like(self.ast, node.parent(self.ast)) {
            if is_string_literal(self.ast, property_name)
                && property_name.text(self.ast) == "constructor"
            {
                return self.grammar_error_on_node(
                    property_name,
                    diag::Classes_may_not_have_a_field_named_constructor,
                    args![],
                );
            }
            if self.check_grammar_for_invalid_dynamic_name(
                property_name,
                diag::A_computed_property_name_in_a_class_property_declaration_must_have_a_simple_literal_type_or_a_unique_symbol_type,
            ) {
                return true;
            }
            if is_auto_accessor_property_declaration(self.ast, node)
                && self.check_grammar_for_invalid_question_mark(
                    node.postfix_token(self.ast),
                    diag::An_accessor_property_cannot_be_declared_optional,
                )
            {
                return true;
            }
        } else if is_interface_declaration(self.ast, node.parent(self.ast)) {
            if self.check_grammar_for_invalid_dynamic_name(
                property_name,
                diag::A_computed_property_name_in_an_interface_must_refer_to_an_expression_whose_type_is_a_literal_type_or_a_unique_symbol_type,
            ) {
                return true;
            }
            if !is_property_signature_declaration(self.ast, node) {
                // Interfaces cannot contain property declarations
                panic!("Unexpected node kind {:?}", node.kind(self.ast));
            }
            let initializer = node.initializer(self.ast);
            if initializer.is_some() {
                return self.grammar_error_on_node(
                    initializer,
                    diag::An_interface_property_cannot_have_an_initializer,
                    args![],
                );
            }
        } else if is_type_literal_node(self.ast, node.parent(self.ast)) {
            if self.check_grammar_for_invalid_dynamic_name(
                node.name(self.ast),
                diag::A_computed_property_name_in_a_type_literal_must_refer_to_an_expression_whose_type_is_a_literal_type_or_a_unique_symbol_type,
            ) {
                return true;
            }
            if !is_property_signature_declaration(self.ast, node) {
                // Type literals cannot contain property declarations
                panic!("Unexpected node kind {:?}", node.kind(self.ast));
            }
            let initializer = node.initializer(self.ast);
            if initializer.is_some() {
                return self.grammar_error_on_node(
                    initializer,
                    diag::A_type_literal_property_cannot_have_an_initializer,
                    args![],
                );
            }
        }

        if node.flags(self.ast).intersects(NodeFlags::AMBIENT) {
            self.check_ambient_initializer(node);
        }

        if is_property_declaration(self.ast, node) {
            let postfix_token = node.postfix_token(self.ast);
            if postfix_token.is_some()
                && postfix_token.kind(self.ast) == SyntaxKind::ExclamationToken
            {
                if node.initializer(self.ast).is_some() {
                    return self.grammar_error_on_node(
                        postfix_token,
                        diag::Declarations_with_initializers_cannot_also_have_definite_assignment_assertions,
                        args![],
                    );
                } else if node.type_(self.ast).is_nil() {
                    return self.grammar_error_on_node(
                        postfix_token,
                        diag::Declarations_with_definite_assignment_assertions_must_also_have_type_annotations,
                        args![],
                    );
                } else if !is_class_like(self.ast, node.parent(self.ast))
                    || node.flags(self.ast).intersects(NodeFlags::AMBIENT)
                    || is_static(self.ast, node)
                    || has_abstract_modifier(self.ast, node)
                {
                    return self.grammar_error_on_node(
                        postfix_token,
                        diag::A_definite_assignment_assertion_is_not_permitted_in_this_context,
                        args![],
                    );
                }
            }
        }

        false
    }

    // Go: checker/grammarchecks.go:1925 checkAmbientInitializer
    pub fn check_ambient_initializer(&mut self, node: Node) -> bool {
        let initializer: Node;
        let type_node: Node;
        match node.kind(self.ast) {
            SyntaxKind::VariableDeclaration => {
                initializer = node.initializer(self.ast);
                type_node = node.type_(self.ast);
            }
            SyntaxKind::PropertyDeclaration => {
                initializer = node.initializer(self.ast);
                type_node = node.type_(self.ast);
            }
            SyntaxKind::PropertySignature => {
                initializer = node.initializer(self.ast);
                type_node = node.type_(self.ast);
            }
            _ => panic!("Unexpected node kind {:?}", node.kind(self.ast)),
        }

        if initializer.is_some() {
            let is_invalid_initializer =
                !(is_initializer_string_or_number_literal_expression(self.ast, initializer)
                    || self.is_initializer_simple_literal_enum_reference(initializer)
                    || initializer.kind(self.ast) == SyntaxKind::TrueKeyword
                    || initializer.kind(self.ast) == SyntaxKind::FalseKeyword
                    || is_initializer_big_int_literal_expression(self.ast, initializer));
            let is_const_or_readonly = is_declaration_readonly(self.ast, node)
                || is_variable_declaration(self.ast, node) && self.is_var_const_like(node);
            if is_const_or_readonly && type_node.is_nil() {
                if is_invalid_initializer {
                    return self.grammar_error_on_node(
                        initializer,
                        diag::A_const_initializer_in_an_ambient_context_must_be_a_string_or_numeric_literal_or_literal_enum_reference,
                        args![],
                    );
                }
            } else {
                return self.grammar_error_on_node(
                    initializer,
                    diag::Initializers_are_not_allowed_in_ambient_contexts,
                    args![],
                );
            }
        }

        false
    }
}

// Go: checker/grammarchecks.go:1960 isInitializerStringOrNumberLiteralExpression
pub fn is_initializer_string_or_number_literal_expression(ast: &Ast, expr: Node) -> bool {
    is_string_or_numeric_literal_like(ast, expr)
        || expr.kind(ast) == SyntaxKind::PrefixUnaryExpression
            && expr.operator(ast) == SyntaxKind::MinusToken
            && expr.operand(ast).kind(ast) == SyntaxKind::NumericLiteral
}

// Go: checker/grammarchecks.go:1965 isInitializerBigIntLiteralExpression
pub fn is_initializer_big_int_literal_expression(ast: &Ast, expr: Node) -> bool {
    if expr.kind(ast) == SyntaxKind::BigIntLiteral {
        return true;
    }

    if expr.kind(ast) == SyntaxKind::PrefixUnaryExpression {
        return expr.operator(ast) == SyntaxKind::MinusToken
            && expr.operand(ast).kind(ast) == SyntaxKind::BigIntLiteral;
    }

    false
}

impl<'a> Checker<'a> {
    // Go: checker/grammarchecks.go:1978 isInitializerSimpleLiteralEnumReference
    pub fn is_initializer_simple_literal_enum_reference(&mut self, expr: Node) -> bool {
        if is_property_access_expression(self.ast, expr) {
            let t = self.check_expression_cached(expr);
            return self.ty(t).flags.intersects(TypeFlags::ENUM_LIKE);
        }

        if is_element_access_expression(self.ast, expr) {
            return is_initializer_string_or_number_literal_expression(
                self.ast,
                expr.argument_expression(self.ast),
            ) && is_entity_name_expression(self.ast, expr.expression(self.ast))
                && {
                    let t = self.check_expression_cached(expr);
                    self.ty(t).flags.intersects(TypeFlags::ENUM_LIKE)
                };
        }

        false
    }

    // Go: checker/grammarchecks.go:1994 checkGrammarTopLevelElementForRequiredDeclareModifier
    pub fn check_grammar_top_level_element_for_required_declare_modifier(
        &mut self,
        node: Node,
    ) -> bool {
        // A declare modifier is required for any top level .d.ts declaration except export=, export default, export as namespace
        // interfaces and imports categories:
        //
        //  DeclarationElement:
        //     ExportAssignment
        //     export_opt   InterfaceDeclaration
        //     export_opt   TypeAliasDeclaration
        //     export_opt   ImportDeclaration
        //     export_opt   ExternalImportDeclaration
        //     export_opt   AmbientDeclaration
        //
        // TODO: The spec needs to be amended to reflect this grammar.
        let kind = node.kind(self.ast);
        if kind == SyntaxKind::InterfaceDeclaration
            || kind == SyntaxKind::TypeAliasDeclaration
            || kind == SyntaxKind::ImportDeclaration
            || kind == SyntaxKind::ImportEqualsDeclaration
            || kind == SyntaxKind::ExportDeclaration
            || kind == SyntaxKind::ExportAssignment
            || kind == SyntaxKind::NamespaceExportDeclaration
            || has_syntactic_modifier(
                self.ast,
                node,
                ModifierFlags::AMBIENT | ModifierFlags::EXPORT | ModifierFlags::DEFAULT,
            )
        {
            return false;
        }

        self.grammar_error_on_first_token(
            node,
            diag::Top_level_declarations_in_d_ts_files_must_start_with_either_a_declare_or_export_modifier,
            args![],
        )
    }

    // Go: checker/grammarchecks.go:2014 checkGrammarTopLevelElementsForRequiredDeclareModifier
    pub fn check_grammar_top_level_elements_for_required_declare_modifier(
        &mut self,
        file: Node,
    ) -> bool {
        for decl in file.statements(self.ast).iter() {
            if is_declaration_node(self.ast, decl)
                || decl.kind(self.ast) == SyntaxKind::VariableStatement
            {
                if self.check_grammar_top_level_element_for_required_declare_modifier(decl) {
                    return true;
                }
            }
        }
        false
    }

    // Go: checker/grammarchecks.go:2025 checkGrammarSourceFile
    pub fn check_grammar_source_file(&mut self, node: Node) -> bool {
        node.flags(self.ast).intersects(NodeFlags::AMBIENT)
            && self.check_grammar_top_level_elements_for_required_declare_modifier(node)
    }

    // Go: checker/grammarchecks.go:2029 checkGrammarStatementInAmbientContext
    pub fn check_grammar_statement_in_ambient_context(&mut self, node: Node) -> bool {
        if node.flags(self.ast).intersects(NodeFlags::AMBIENT) {
            // Find containing block which is either Block, ModuleBlock, SourceFile
            let has_reported = self
                .node_links
                .get(node)
                .has_reported_statement_in_ambient_context;
            if !has_reported
                && (is_function_like(self.ast, node.parent(self.ast))
                    || is_accessor(self.ast, node.parent(self.ast)))
            {
                let reported = self.grammar_error_on_first_token(
                    node,
                    diag::An_implementation_cannot_be_declared_in_ambient_contexts,
                    args![],
                );
                self.node_links
                    .get(node)
                    .has_reported_statement_in_ambient_context = reported;
                return reported;
            }

            // We are either parented by another statement, or some sort of block.
            // If we're in a block, we only want to really report an error once
            // to prevent noisiness.  So use a bit on the block to indicate if
            // this has already been reported, and don't report if it has.
            //
            let parent = node.parent(self.ast);
            if parent.kind(self.ast) == SyntaxKind::Block
                || parent.kind(self.ast) == SyntaxKind::ModuleBlock
                || parent.kind(self.ast) == SyntaxKind::SourceFile
            {
                // Check if the containing block ever report this error
                if !self
                    .node_links
                    .get(parent)
                    .has_reported_statement_in_ambient_context
                {
                    let reported = self.grammar_error_on_first_token(
                        node,
                        diag::Statements_are_not_allowed_in_ambient_contexts,
                        args![],
                    );
                    self.node_links
                        .get(parent)
                        .has_reported_statement_in_ambient_context = reported;
                    return reported;
                }
            } else {
                // We must be parented by a statement.  If so, there's no need
                // to report the error as our parent will have already done it.
                // debug.Assert(ast.IsStatement(node.Parent)) // !!! commented out in strada - fails if uncommented
            }
        }
        false
    }

    // Go: checker/grammarchecks.go:2059 checkGrammarNumericLiteral
    pub fn check_grammar_numeric_literal(&mut self, node: Node) {
        let node_text = get_text_of_node(self.ast, node);

        // Realism (size) checking
        // We should test against `getTextOfNode(node)` rather than `node.text`, because `node.text` for large numeric literals can contain "."
        // e.g. `node.text` for numeric literal `1100000000000000000000` is `1.1e21`.
        let is_fractional = node_text.contains('.');
        let is_scientific = node
            .token_flags(self.ast)
            .intersects(TokenFlags::SCIENTIFIC);

        // Scientific notation (e.g. 2e54 and 1e00000000010) can't be converted to bigint
        // Fractional numbers (e.g. 9000000000000000.001) are inherently imprecise anyway
        if is_fractional || is_scientific {
            return;
        }

        // Here `node` is guaranteed to be a numeric literal representing an integer.
        // We need to judge whether the integer `node` represents is <= 2 ** 53 - 1, which can be accomplished by comparing to `value` defined below because:
        // 1) when `node` represents an integer <= 2 ** 53 - 1, `node.text` is its exact string representation and thus `value` precisely represents the integer.
        // 2) otherwise, although `node.text` may be imprecise string representation, its mathematical value and consequently `value` cannot be less than 2 ** 53,
        //    thus the result of the predicate won't be affected.
        let value = crate::jsnum::from_string(&node.text(self.ast));
        if value <= crate::jsnum::MAX_SAFE_INTEGER {
            return;
        }

        self.add_error_or_suggestion(
            false,
            create_diagnostic_for_node(self.ast,
                node,
                diag::Numeric_literals_with_absolute_values_equal_to_2_53_or_greater_are_too_large_to_be_represented_accurately_as_integers,
                args![],
            ),
        );
    }

    // Go: checker/grammarchecks.go:2100 checkGrammarImportClause
    pub fn check_grammar_import_clause(&mut self, node: Node) -> bool {
        match node.phase_modifier(self.ast) {
            SyntaxKind::TypeKeyword => {
                if !node.flags(self.ast).intersects(NodeFlags::JS_DOC)
                    && node.name(self.ast).is_some()
                    && node.named_bindings(self.ast).is_some()
                {
                    return self.grammar_error_on_node(
                        node,
                        diag::A_type_only_import_can_specify_a_default_import_or_named_bindings_but_not_both,
                        args![],
                    );
                }
                if node.named_bindings(self.ast).is_some()
                    && node.named_bindings(self.ast).kind(self.ast) == SyntaxKind::NamedImports
                {
                    return self.check_grammar_type_only_named_imports_or_exports(
                        node.named_bindings(self.ast),
                    );
                }
            }
            SyntaxKind::DeferKeyword => {
                if node.name(self.ast).is_some() {
                    return self.grammar_error_on_node(
                        node,
                        diag::Default_imports_are_not_allowed_in_a_deferred_import,
                        args![],
                    );
                }
                // ts#64640, Go N' grammarchecks.go:2113
                if node.named_bindings(self.ast).is_nil() {
                    return self.grammar_error_on_node(
                        node,
                        diag::A_deferred_import_must_specify_a_namespace_binding,
                        args![],
                    );
                }
                if node.named_bindings(self.ast).kind(self.ast) == SyntaxKind::NamedImports {
                    return self.grammar_error_on_node(
                        node,
                        diag::Named_imports_are_not_allowed_in_a_deferred_import,
                        args![],
                    );
                }
                // ts#63915, Go N' grammarchecks.go:2119
                return false;
            }
            // ts#63915, Go N' grammarchecks.go:2123
            SyntaxKind::SourceKeyword => {
                if node.named_bindings(self.ast).is_some() {
                    return self.grammar_error_on_node(
                        node,
                        diag::Named_and_namespace_imports_are_not_allowed_in_a_source_phase_import,
                        args![],
                    );
                }
                if node.name(self.ast).is_nil() {
                    return self.grammar_error_on_node(
                        node,
                        diag::A_source_phase_import_must_specify_a_local_binding,
                        args![],
                    );
                }
                let module_specifier =
                    get_module_specifier_from_node(self.ast, node.parent(self.ast));
                if self.get_emit_syntax_for_module_specifier_expression(module_specifier)
                    == ModuleKind::COMMON_JS
                {
                    return self.grammar_error_on_node(
                        node,
                        diag::Source_phase_imports_are_not_allowed_on_statements_that_compile_to_CommonJS_require_calls,
                        args![],
                    );
                }
                return false;
            }
            _ => {}
        }
        false
    }

    // Go: checker/grammarchecks.go:2155 checkGrammarTypeOnlyNamedImportsOrExports
    pub fn check_grammar_type_only_named_imports_or_exports(
        &mut self,
        named_bindings: Node,
    ) -> bool {
        let node_list = named_bindings.element_list(self.ast);
        for specifier in node_list.nodes(self.ast).iter() {
            let specifier_is_type_only: bool;
            let message: &'static crate::diagnostics::Message;
            if specifier.kind(self.ast) == SyntaxKind::ImportSpecifier {
                specifier_is_type_only = specifier.is_type_only(self.ast);
                message = diag::The_type_modifier_cannot_be_used_on_a_named_import_when_import_type_is_used_on_its_import_statement;
            } else {
                specifier_is_type_only = specifier.is_type_only(self.ast);
                message = diag::The_type_modifier_cannot_be_used_on_a_named_export_when_export_type_is_used_on_its_export_statement;
            }

            if specifier_is_type_only {
                return self.grammar_error_on_first_token(specifier, message, args![]);
            }
        }

        false
    }

    // Go: checker/grammarchecks.go:2176 checkGrammarImportCallExpression
    pub fn check_grammar_import_call_expression(&mut self, node: Node) -> bool {
        // ts#63915, Go N' grammarchecks.go:2197
        if is_source_phase_import_call(self.ast, node)
            && node.question_dot_token(self.ast).is_some()
        {
            return self.grammar_error_on_node(
                node.question_dot_token(self.ast),
                diag::Optional_chaining_cannot_be_used_with_import_source,
                args![],
            );
        }

        // PORT: Go reads the `TypeArguments` and `Arguments` *NodeList fields;
        // the Node methods `TypeArgumentList()`/`ArgumentList()` return them.
        if node.type_argument_list(self.ast).is_some() {
            return self.grammar_error_on_node(
                node,
                diag::This_use_of_import_is_invalid_import_calls_can_be_written_but_they_must_have_parentheses_and_cannot_have_type_arguments,
                args![],
            );
        }

        let node_arguments = node.argument_list(self.ast);
        let argument_nodes = node_arguments.nodes(self.ast);

        if argument_nodes.len() == 0 || argument_nodes.len() > 2 {
            return self.grammar_error_on_node(
                node,
                diag::Dynamic_imports_can_only_accept_a_module_specifier_and_an_optional_set_of_attributes_as_arguments,
                args![],
            );
        }

        // see: parseArgumentOrArrayLiteralElement...we use this function which parse arguments of callExpression to parse specifier for dynamic import.
        // parseArgumentOrArrayLiteralElement allows spread element to be in an argument list which is not allowed as specifier in dynamic import.
        let spread_element = argument_nodes
            .iter()
            .find(|n| is_spread_element(self.ast, *n))
            .unwrap_or(Node::NIL);
        if spread_element.is_some() {
            return self.grammar_error_on_node(
                spread_element,
                diag::Argument_of_dynamic_import_cannot_be_spread_element,
                args![],
            );
        }
        false
    }
}
