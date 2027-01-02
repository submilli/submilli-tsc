//! Enums, namespaces, imports, exports, import attributes and module
//! augmentations.

use crate::diagnostics::Message;
use crate::prelude::*;
// PORT: Go `tspath.FileExtensionIsOneOf` as a private copy. ts#64544 and
// ts#64159 changed the root rules of `tspath.IsExternalModuleNameRelative`
// (dynamic file names, file URLs without case), so that one is the tspath
// port.
use crate::frontend::tspath::is_external_module_name_relative;

// Go: tspath/extension.go:79 FileExtensionIsOneOf
fn has_extension_in(path: &str, extensions: &[&str]) -> bool {
    extensions
        .iter()
        .any(|ext| path.len() > ext.len() && path.ends_with(ext))
}

/// The elements of Go `node.AsImportAttributes().Attributes.Nodes`.
// PORT: Go `Node.Attributes()` (JSX only) wins the name in node.rs and
// fields.rs does not generate the clashing `Attributes` field accessor. The
// `Attributes` list is the only child list of an `ImportAttributes` node, so
// its `ImportAttribute` children are exactly the list nodes, in order.
fn import_attributes_of_node(ast: &Ast, node: Node) -> Vec<Node> {
    let mut result = Vec::new();
    node.for_each_child(ast, &mut |child: Node| {
        if child.kind(ast) == SyntaxKind::ImportAttribute {
            result.push(child);
        }
        false
    });
    result
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:5177 checkEnumDeclaration
    pub fn check_enum_declaration(&mut self, node: Node) {
        self.check_grammar_modifiers(node);
        self.check_collisions_for_declaration_name(node, node.name(self.ast));
        self.check_exports_on_merged_declarations(node);
        self.check_source_elements(node.members(self.ast));

        if self.should_check_erasable_syntax()
            && !node.flags(self.ast).intersects(NodeFlags::AMBIENT)
        {
            self.error(
                node,
                diag::This_syntax_is_not_allowed_when_erasableSyntaxOnly_is_enabled,
                args![],
            );
        }

        self.compute_enum_member_values(node);
        // Spec 2014 - Section 9.3:
        // It isn't possible for one enum declaration to continue the automatic numbering sequence of another,
        // and when an enum type has multiple declarations, only one declaration is permitted to omit a value
        // for the first member.
        //
        // Only perform this check once per symbol
        let enum_symbol = self.get_symbol_of_declaration(node);
        if !self.declared_type_links.get(enum_symbol).enum_checked {
            self.declared_type_links.get(enum_symbol).enum_checked = true;
            let declarations = self.sym(enum_symbol).declarations.clone();
            if declarations.len() > 1 {
                // ts#64566 (Go N' checker.go:5202): the const test of the first enum declaration.
                let first_enum_declaration = get_declaration_of_kind(
                    self.ast,
                    &self.symbols,
                    enum_symbol,
                    SyntaxKind::EnumDeclaration,
                );
                let enum_is_const = is_enum_const(self.ast, first_enum_declaration);
                // check that const is placed\omitted on all enum declarations
                for &decl in &declarations {
                    if is_enum_declaration(self.ast, decl)
                        && is_enum_const(self.ast, decl) != enum_is_const
                    {
                        self.error(
                            get_name_of_declaration(self.ast, decl),
                            diag::Enum_declarations_must_all_be_const_or_non_const,
                            args![],
                        );
                    }
                }
            }
            let mut seen_enum_missing_initial_initializer = false;
            for &declaration in &declarations {
                // return true if we hit a violation of the rule, false otherwise
                if declaration.kind(self.ast) != SyntaxKind::EnumDeclaration {
                    continue;
                }
                let members = declaration.members(self.ast);
                if members.is_empty() {
                    continue;
                }
                let first_enum_member = members.get(0);
                if first_enum_member.initializer(self.ast).is_nil() {
                    if seen_enum_missing_initial_initializer {
                        self.error(
                            first_enum_member.name(self.ast),
                            diag::In_an_enum_with_multiple_declarations_only_one_declaration_can_omit_an_initializer_for_its_first_enum_element,
                            args![],
                        );
                    } else {
                        seen_enum_missing_initial_initializer = true;
                    }
                }
            }
        }
    }

    // Go: checker/checker.go:5229 checkEnumMember
    pub fn check_enum_member(&mut self, node: Node) {
        if is_private_identifier(self.ast, node.name(self.ast)) {
            self.error(
                node,
                diag::An_enum_member_cannot_be_named_with_a_private_identifier,
                args![],
            );
        }
        // ts#64674, Go N' checker.go:5237: a computed name is checked even
        // though it is a grammar error.
        if is_computed_property_name(self.ast, node.name(self.ast)) {
            self.check_expression(node.name(self.ast).expression(self.ast));
        }
        if node.initializer(self.ast).is_some() {
            self.check_expression(node.initializer(self.ast));
        }
    }

    // Go: checker/checker.go:5241 checkModuleDeclaration
    pub fn check_module_declaration(&mut self, node: Node) {
        let body = node.body(self.ast);
        if body.is_some() {
            self.check_source_element(body);
            if !is_global_scope_augmentation(self.ast, node) {
                self.register_for_unused_identifiers_check(node);
            }
        }
        let is_global_augmentation = is_global_scope_augmentation(self.ast, node);
        let in_ambient_context = node.flags(self.ast).intersects(NodeFlags::AMBIENT);
        if is_global_augmentation && !in_ambient_context {
            self.error(
                node.name(self.ast),
                diag::Augmentations_for_the_global_scope_should_have_declare_modifier_unless_they_appear_in_already_ambient_context,
                args![],
            );
        }
        let attributes = node.attributes(self.ast);
        if attributes.is_some() {
            self.check_import_attributes_type(attributes);
        }
        let is_ambient_external_module = is_ambient_module(self.ast, node);
        let context_error_message = if is_ambient_external_module {
            diag::An_ambient_module_declaration_is_only_allowed_at_the_top_level_in_a_file
        } else {
            diag::A_namespace_declaration_is_only_allowed_at_the_top_level_of_a_namespace_or_module
        };
        if self.check_grammar_module_element_context(node, context_error_message) {
            // If we hit a module declaration in an illegal context, just bail out to avoid cascading errors.
            return;
        }
        if !self.check_grammar_modifiers(node) {
            if !in_ambient_context && is_string_literal(self.ast, node.name(self.ast)) {
                self.grammar_error_on_node(
                    node.name(self.ast),
                    diag::Only_ambient_modules_can_use_quoted_names,
                    args![],
                );
            }
        }
        if is_identifier(self.ast, node.name(self.ast)) {
            self.check_collisions_for_declaration_name(node, node.name(self.ast));
            if node.keyword(self.ast) == SyntaxKind::ModuleKeyword {
                self.error(
                    node.name(self.ast),
                    diag::A_namespace_declaration_should_not_be_declared_using_the_module_keyword_Please_use_the_namespace_keyword_instead,
                    args![],
                );
            }
        }
        self.check_exports_on_merged_declarations(node);
        let symbol = self.get_symbol_of_declaration(node);
        // The following checks only apply on a non-ambient instantiated module declaration.
        if self.sym(symbol).flags.intersects(SymbolFlags::VALUE_MODULE)
            && !in_ambient_context
            && is_instantiated_module(
                self.ast,
                node,
                self.compiler_options.should_preserve_const_enums(),
            )
        {
            if self.should_check_erasable_syntax() {
                self.error(
                    node,
                    diag::This_syntax_is_not_allowed_when_erasableSyntaxOnly_is_enabled,
                    args![],
                );
            }
            if self.compiler_options.get_isolated_modules()
                && with_source_file_info(
                    self.ast,
                    get_source_file_of_node(self.ast, node),
                    |info| info.external_module_indicator,
                )
                .is_nil()
            {
                // This could be loosened a little if needed. The only problem we are trying to avoid is unqualified
                // references to namespace members declared in other files. But use of namespaces is discouraged anyway,
                // so for now we will just not allow them in scripts, which is the only place they can merge cross-file.
                let flag_name = self.get_isolated_modules_like_flag_name();
                self.error(
                    node.name(self.ast),
                    diag::Namespaces_are_not_allowed_in_global_script_files_when_0_is_enabled_If_this_file_is_not_intended_to_be_a_global_script_set_moduleDetection_to_force_or_add_an_empty_export_statement,
                    args![flag_name],
                );
            }
            if self.sym(symbol).declarations.len() > 1 {
                let first_non_ambient_class_or_func =
                    self.get_first_non_ambient_class_or_function_declaration(symbol);
                if first_non_ambient_class_or_func.is_some() {
                    if get_source_file_of_node(self.ast, node)
                        != get_source_file_of_node(self.ast, first_non_ambient_class_or_func)
                    {
                        self.error(
                            node.name(self.ast),
                            diag::A_namespace_declaration_cannot_be_in_a_different_file_from_a_class_or_function_with_which_it_is_merged,
                            args![],
                        );
                    } else if node.pos(self.ast) < first_non_ambient_class_or_func.pos(self.ast) {
                        self.error(
                            node.name(self.ast),
                            diag::A_namespace_declaration_cannot_be_located_prior_to_a_class_or_function_with_which_it_is_merged,
                            args![],
                        );
                    }
                }
            }
            if self.compiler_options.verbatim_module_syntax.is_true()
                && is_source_file(self.ast, node.parent(self.ast))
                && node
                    .modifier_flags(self.ast)
                    .intersects(ModifierFlags::EXPORT)
                && get_emit_module_format_of_file(self.program, node.parent(self.ast))
                    == ModuleKind::COMMON_JS
            {
                let export_modifier = node
                    .modifier_nodes(self.ast)
                    .iter()
                    .find(|m| m.kind(self.ast) == SyntaxKind::ExportKeyword)
                    .unwrap_or(Node::NIL);
                self.error(
                    export_modifier,
                    diag::A_top_level_export_modifier_cannot_be_used_on_value_declarations_in_a_CommonJS_module_when_verbatimModuleSyntax_is_enabled,
                    args![],
                );
            }
        }
        if is_ambient_external_module {
            if is_external_module_augmentation(self.ast, node) {
                if attributes.is_some() {
                    self.error(
                        attributes,
                        diag::Import_attributes_are_not_allowed_on_a_module_augmentation,
                        args![],
                    );
                }
                // body of the augmentation should be checked for consistency only if augmentation was applied to its target (either global scope or module)
                // otherwise we'll be swamped in cascading errors.
                // We can detect if augmentation was applied using following rules:
                // - augmentation for a global scope is always applied
                // - augmentation for some external module is applied if symbol for augmentation is merged (it was combined with target module).
                let check_body = is_global_augmentation || {
                    let s = self.get_symbol_of_declaration(node);
                    self.sym(s).flags.intersects(SymbolFlags::TRANSIENT)
                };
                if check_body && node.body(self.ast).is_some() {
                    for statement in node.body(self.ast).statements(self.ast) {
                        self.check_module_augmentation_element(statement);
                    }
                }
            } else if is_global_source_file(self.ast, node.parent(self.ast)) {
                if is_global_augmentation {
                    self.error(
                        node.name(self.ast),
                        diag::Augmentations_for_the_global_scope_can_only_be_directly_nested_in_external_modules_or_ambient_module_declarations,
                        args![],
                    );
                } else if is_external_module_name_relative(node.name(self.ast).text(self.ast)) {
                    self.error(
                        node.name(self.ast),
                        diag::Ambient_module_declaration_cannot_specify_relative_module_name,
                        args![],
                    );
                }
            } else {
                if is_global_augmentation {
                    self.error(
                        node.name(self.ast),
                        diag::Augmentations_for_the_global_scope_can_only_be_directly_nested_in_external_modules_or_ambient_module_declarations,
                        args![],
                    );
                } else {
                    // Node is not an augmentation and is not located on the script level.
                    // This means that this is declaration of ambient module that is located in other module or namespace which is prohibited.
                    self.error(
                        node.name(self.ast),
                        diag::Ambient_modules_cannot_be_nested_in_other_modules_or_namespaces,
                        args![],
                    );
                }
            }
        }
    }

    // Go: checker/checker.go:5338 checkImportAttributesType
    pub fn check_import_attributes_type(&mut self, attributes: Node) {
        self.check_grammar_import_attributes_type(attributes);
        self.check_source_element(attributes);
        let import_attributes_type = self.get_global_import_attributes_type_checked();
        let module_attributes_type =
            self.get_type_of_module_declaration_import_attributes(attributes);
        if import_attributes_type != self.empty_object_type {
            self.check_type_assignable_to(
                module_attributes_type,
                import_attributes_type,
                attributes,
                None,
            );
        }
    }

    // Go: checker/checker.go:5348 getTypeOfModuleDeclarationImportAttributes
    pub fn get_type_of_module_declaration_import_attributes(&mut self, attributes: Node) -> TypeId {
        if attributes.is_nil() {
            return self.empty_object_type;
        }
        self.get_type_from_type_node(attributes)
    }

    // Go: checker/checker.go:5355 getTypeOfModuleImportAttributes
    pub fn get_type_of_module_import_attributes(&mut self, symbol: SymbolId) -> TypeId {
        if let Some(&t) = self.module_import_attributes_types.get(&symbol) {
            return t;
        }
        let result;
        let module_decl = self
            .sym(symbol)
            .declarations
            .iter()
            .copied()
            .find(|&d| is_module_with_string_literal_name(self.ast, d))
            .unwrap_or(Node::NIL);
        if module_decl.is_nil() {
            result = self.empty_object_type;
        } else {
            result = self
                .get_type_of_module_declaration_import_attributes(module_decl.attributes(self.ast));
        }
        self.module_import_attributes_types.insert(symbol, result);
        result
    }
    // Go: checker/checker.go:5375 getFirstNonAmbientClassOrFunctionDeclaration
    // PORT: package-level Go function that reads symbol data, so it is a
    // `Checker` method per the contract.
    pub fn get_first_non_ambient_class_or_function_declaration(&self, symbol: SymbolId) -> Node {
        for &declaration in &self.sym(symbol).declarations {
            if (is_class_declaration(self.ast, declaration)
                || is_function_declaration(self.ast, declaration)
                    && node_is_present(self.ast, declaration.body(self.ast)))
                && !declaration.flags(self.ast).intersects(NodeFlags::AMBIENT)
            {
                return declaration;
            }
        }
        Node::NIL
    }

    // Go: checker/checker.go:5384 getIsolatedModulesLikeFlagName
    pub fn get_isolated_modules_like_flag_name(&self) -> String {
        if self.compiler_options.verbatim_module_syntax.is_true() {
            "verbatimModuleSyntax".to_string()
        } else {
            "isolatedModules".to_string()
        }
    }

    // Go: checker/checker.go:5388 checkModuleAugmentationElement
    pub fn check_module_augmentation_element(&mut self, node: Node) {
        match node.kind(self.ast) {
            SyntaxKind::VariableStatement => {
                // error each individual name in variable statement instead of marking the entire variable statement
                for decl in node
                    .declaration_list(self.ast)
                    .declarations(self.ast)
                    .nodes(self.ast)
                {
                    self.check_module_augmentation_element(decl);
                }
            }
            SyntaxKind::ExportAssignment | SyntaxKind::ExportDeclaration => {
                self.grammar_error_on_first_token(
                    node,
                    diag::Exports_and_export_assignments_are_not_permitted_in_module_augmentations,
                    args![],
                );
            }
            SyntaxKind::ImportEqualsDeclaration | SyntaxKind::ImportDeclaration => {
                // import a = e.x; in module augmentation is ok, but not import a = require('fs)
                if node.kind(self.ast) == SyntaxKind::ImportEqualsDeclaration
                    && is_internal_module_import_equals_declaration(self.ast, node)
                {
                    return;
                }
                // Go: fallthrough from KindImportEqualsDeclaration
                self.grammar_error_on_first_token(
                    node,
                    diag::Imports_are_not_permitted_in_module_augmentations_Consider_moving_them_to_the_enclosing_external_module,
                    args![],
                );
            }
            SyntaxKind::BindingElement | SyntaxKind::VariableDeclaration => {
                let name = node.name(self.ast);
                if is_binding_pattern(self.ast, name) {
                    for el in name.elements(self.ast) {
                        // mark individual names in binding pattern
                        self.check_module_augmentation_element(el);
                    }
                }
            }
            _ => {}
        }
    }

    // Go: checker/checker.go:5416 checkImportDeclaration
    pub fn check_import_declaration(&mut self, node: Node) {
        // Grammar checking
        let diagnostic =
            diag::An_import_declaration_can_only_be_used_at_the_top_level_of_a_namespace_or_module;
        if self.check_grammar_module_element_context(node, diagnostic) {
            // If we hit an import declaration in an illegal context, just bail out to avoid cascading errors.
            self.check_external_module_name_in_global_scope(node);
            return;
        }
        if !self.check_grammar_modifiers(node) && !node.modifiers(self.ast).is_nil() {
            self.grammar_error_on_first_token(
                node,
                diag::An_import_declaration_cannot_have_modifiers,
                args![],
            );
        }
        if self.check_external_import_or_export_declaration(node) {
            let attributes = get_import_attributes(self.ast, node);
            let import_clause = node.import_clause(self.ast);
            let module_specifier = node.module_specifier(self.ast);
            if import_clause.is_some() && !self.check_grammar_import_clause(import_clause) {
                if import_clause.name(self.ast).is_some() {
                    self.check_import_binding(import_clause);
                }
                let named_bindings = import_clause.named_bindings(self.ast);
                if named_bindings.is_some() {
                    if is_namespace_import(self.ast, named_bindings) {
                        self.check_import_binding(named_bindings);
                    } else if self.hook_prelude_import_noop(node) {
                        // SUBMILLI INTERVENTION (O-110): see below; nothing
                        // in `pin` mode; Go: checker.go:checkImportDeclaration
                        // Row `prelude-import-noop`: a forgiven import names
                        // no module, so its specifier is not resolved; its
                        // names alias the globals of their names.
                        for binding in named_bindings.elements(self.ast) {
                            // PORT: the program is out of work (`checker::work`, D-2112).
                            if self.out_of_work() {
                                return;
                            }
                            self.check_import_binding(binding);
                        }
                    } else {
                        let import_attributes_type =
                            self.get_type_from_import_attributes(attributes);
                        let resolved_module = self.resolve_external_module_name(
                            node,
                            node.module_specifier(self.ast),
                            false,
                            import_attributes_type,
                        );
                        if resolved_module.is_some() {
                            for binding in named_bindings.elements(self.ast) {
                                // PORT: the program is out of work (`checker::work`, D-2112).
                                if self.out_of_work() {
                                    return;
                                }
                                self.check_import_binding(binding);
                            }
                        }
                    }
                }
            } else if self
                .compiler_options
                .no_unchecked_side_effect_imports
                .is_true_or_unknown()
                && import_clause.is_nil()
            {
                let ignore_errors = self.compiler_options.no_check.is_true();
                let mut error_message: Option<&'static Message> = None;
                if !ignore_errors {
                    error_message = Some(
                        diag::Cannot_find_module_or_type_declarations_for_side_effect_import_of_0,
                    );
                }
                let import_attributes_type = self.get_type_from_import_attributes(attributes);
                self.resolve_external_module_name_worker(
                    node,
                    module_specifier,
                    error_message,
                    ignore_errors,
                    false, /*isForAugmentation*/
                    import_attributes_type,
                );
            }
        }
        self.check_import_attributes(node);
    }

    // Go: checker/checker.go:5485 checkExternalImportOrExportDeclaration
    pub fn check_external_import_or_export_declaration(&mut self, node: Node) -> bool {
        let module_name = get_external_module_name(self.ast, node);
        if module_name.is_nil() || node_is_missing(self.ast, module_name) {
            // Should be a parse error.
            return false;
        }
        if !is_string_literal(self.ast, module_name) {
            self.error(module_name, diag::String_literal_expected, args![]);
            return false;
        }
        let in_ambient_external_module = is_module_block(self.ast, node.parent(self.ast))
            && is_ambient_module(self.ast, node.parent(self.ast).parent(self.ast));
        if !is_source_file(self.ast, node.parent(self.ast)) && !in_ambient_external_module {
            self.error(
                module_name,
                if is_export_declaration(self.ast, node) {
                    diag::Export_declarations_are_not_permitted_in_a_namespace
                } else {
                    diag::Import_declarations_in_a_namespace_cannot_reference_a_module
                },
                args![],
            );
            return false;
        }
        if in_ambient_external_module
            && is_external_module_name_relative(module_name.text(self.ast))
        {
            // we have already reported errors on top level imports/exports in external module augmentations in checkModuleDeclaration
            // no need to do this again.
            if !is_top_level_in_external_module_augmentation(self.ast, node) {
                // TypeScript 1.0 spec (April 2013): 12.1.6
                // An ExternalImportDeclaration in an AmbientExternalModuleDeclaration may reference
                // other external modules only through top - level external module names.
                // Relative external module names are not permitted.
                self.error(
                    node,
                    diag::Import_or_export_declaration_in_an_ambient_module_declaration_cannot_reference_module_through_relative_module_name,
                    args![],
                );
                return false;
            }
        }
        if !is_import_equals_declaration(self.ast, node) {
            let attributes = get_import_attributes(self.ast, node);
            if attributes.is_some() {
                if self.check_grammar_import_attribute_values(attributes) {
                    return false;
                }
            }
        }
        true
    }

    // Go: checker/checker.go:5523 checkImportBinding
    // SIZE (inlineout1): out of line. PGO put a copy in a hot caller; it runs once per import
    // binding.
    #[inline(never)]
    pub fn check_import_binding(&mut self, node: Node) {
        self.check_collisions_for_declaration_name(node, node.name(self.ast));
        self.check_alias_symbol(node);
        if is_import_specifier(self.ast, node) {
            self.check_module_export_name(
                node.property_name(self.ast),
                true, /*allowStringLiteral*/
            );
        }
    }

    // Go: checker/checker.go:5535 checkModuleExportName
    pub fn check_module_export_name(&mut self, name: Node, allow_string_literal: bool) {
        if name.is_nil() || name.kind(self.ast) != SyntaxKind::StringLiteral {
            return;
        }
        if !allow_string_literal {
            self.grammar_error_on_node(name, diag::Identifier_expected, args![]);
        }
    }
    // Go: checker/checker.go:5555 checkImportAttributes
    pub fn check_import_attributes(&mut self, declaration: Node) {
        let node = get_import_attributes(self.ast, declaration);
        if node.is_nil() {
            return;
        }
        let import_attributes_type = self.get_global_import_attributes_type_checked();
        if import_attributes_type != self.empty_object_type {
            let source = self.get_type_from_import_attributes(node);
            let target = self.get_nullable_type(import_attributes_type, TypeFlags::UNDEFINED);
            self.check_type_assignable_to(source, target, node, None);
        }
        let is_type_only = is_exclusively_type_only_import_or_export(self.ast, declaration)
            || is_import_type_node(self.ast, declaration);
        let override_ = self.get_resolution_mode_override(node, is_type_only);
        if is_type_only {
            return; // Other grammar checks do not apply to type-only imports with import attributes
        }

        let module_specifier = get_external_module_name(self.ast, declaration);
        if module_specifier.is_some() {
            if self.get_emit_syntax_for_module_specifier_expression(module_specifier)
                == ModuleKind::COMMON_JS
            {
                self.grammar_error_on_node(
                    node,
                    diag::Import_attributes_are_not_allowed_on_statements_that_compile_to_CommonJS_require_calls,
                    args![],
                );
                return;
            }
        }

        if override_ != RESOLUTION_MODE_NONE {
            self.grammar_error_on_node(
                node,
                diag::X_resolution_mode_can_only_be_set_for_type_only_imports,
                args![],
            );
        }
    }

    // Go: checker/checker.go:5587 getTypeFromImportAttributes
    pub fn get_type_from_import_attributes(&mut self, node: Node) -> TypeId {
        if node.is_nil() {
            return TypeId::NIL;
        }
        if is_import_attributes(self.ast, node) {
            return self.check_import_attributes_expression(node);
        }
        self.check_expression_cached(node)
    }

    // Go: checker/checker.go:5597 checkImportAttributesExpression
    pub fn check_import_attributes_expression(&mut self, node: Node) -> TypeId {
        if self.type_node_links.get(node).resolved_type.is_nil() {
            let symbol = self.new_symbol(
                SymbolFlags::OBJECT_LITERAL,
                Name::INTERNAL_IMPORT_ATTRIBUTES,
            );
            let members = self.symbols.new_table();
            for attribute in import_attributes_of_node(self.ast, node) {
                let member = self.new_symbol(
                    SymbolFlags::PROPERTY,
                    self.ast
                        .names
                        .intern(attribute.name(self.ast).text(self.ast)),
                );
                // Go reads the links (and gives the id) before the right side.
                self.value_symbol_links.get_by_id(&self.symbols, member);
                let value_type = self.check_expression_cached(attribute.value(self.ast));
                let resolved_type = self.get_regular_type_of_literal_type(value_type);
                self.value_symbol_links
                    .get_by_id(&self.symbols, member)
                    .resolved_type = resolved_type;
                let member_name = self.sym(member).name.clone();
                self.symbols.set(members, &member_name, member);
            }
            let t = self.new_anonymous_type(symbol, members, &[], &[], &[]);
            self.ty_mut(t).object_flags |=
                ObjectFlags::OBJECT_LITERAL | ObjectFlags::NON_INFERRABLE_TYPE;
            self.type_node_links.get(node).resolved_type = t;
        }
        self.type_node_links.get(node).resolved_type
    }

    // Go: checker/checker.go:5614 getImportAttributesTypeForModuleSpecifier
    pub fn get_import_attributes_type_for_module_specifier(
        &mut self,
        module_specifier: Node,
    ) -> TypeId {
        let parent = module_specifier.parent(self.ast);
        if is_import_declaration(self.ast, parent) || is_export_declaration(self.ast, parent) {
            return self.get_type_from_import_attributes(get_import_attributes(self.ast, parent));
        }
        if is_literal_type_node(self.ast, parent)
            && is_literal_import_type_node(self.ast, parent.parent(self.ast))
        {
            return self.get_type_from_import_attributes(get_import_attributes(
                self.ast,
                parent.parent(self.ast),
            ));
        }
        if is_import_call(self.ast, parent) && parent.arguments(self.ast).len() > 1 {
            let options = parent.arguments(self.ast).get(1);
            let options_type = self.check_expression_cached(options);
            return self.get_type_of_property_of_type(options_type, &Name::WITH);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:5628 checkImportEqualsDeclaration
    pub fn check_import_equals_declaration(&mut self, node: Node) {
        let diagnostic =
            diag::An_import_declaration_can_only_be_used_at_the_top_level_of_a_namespace_or_module;
        if self.check_grammar_module_element_context(node, diagnostic) {
            self.check_external_module_name_in_global_scope(node);
            return; // If we hit an import declaration in an illegal context, just bail out to avoid cascading errors.
        }
        self.check_grammar_modifiers(node);
        if self.should_check_erasable_syntax()
            && !node.flags(self.ast).intersects(NodeFlags::AMBIENT)
        {
            self.error(
                node,
                diag::This_syntax_is_not_allowed_when_erasableSyntaxOnly_is_enabled,
                args![],
            );
        }
        if is_internal_module_import_equals_declaration(self.ast, node)
            || self.check_external_import_or_export_declaration(node)
        {
            self.check_import_binding(node);
            self.mark_linked_references(
                node,
                ReferenceHint::EXPORT_IMPORT_EQUALS,
                SymbolId::NIL,
                TypeId::NIL,
            );
            let module_reference = node.module_reference(self.ast);
            if !is_external_module_reference(self.ast, module_reference) {
                let node_symbol = self.get_symbol_of_declaration(node);
                let target = self.resolve_alias(node_symbol);
                if target != self.unknown_symbol {
                    let target_flags = self.get_symbol_flags(target);
                    if target_flags.intersects(SymbolFlags::VALUE) {
                        // Target is a value symbol, check that it is not hidden by a local declaration with the same name
                        let module_name = get_first_identifier(self.ast, module_reference);
                        let resolved = self.resolve_entity_name(
                            module_name,
                            SymbolFlags::VALUE | SymbolFlags::NAMESPACE,
                            false,
                            false,
                            Node::NIL,
                        );
                        if !self.sym(resolved).flags.intersects(SymbolFlags::NAMESPACE) {
                            self.error(
                                module_name,
                                diag::Module_0_is_hidden_by_a_local_declaration_with_the_same_name,
                                args![declaration_name_to_string(self.ast, module_name)],
                            );
                        }
                    }
                    if target_flags.intersects(SymbolFlags::TYPE) {
                        self.check_type_name_is_reserved(
                            node.name(self.ast),
                            diag::Import_name_cannot_be_0,
                        );
                    }
                }
                if node.is_type_only(self.ast) {
                    self.grammar_error_on_node(
                        node,
                        diag::An_import_alias_cannot_use_import_type,
                        args![],
                    );
                }
            } else {
                if !node.is_type_only(self.ast)
                    && !node.flags(self.ast).intersects(NodeFlags::AMBIENT)
                {
                    // Import equals declaration cannot be emitted as ESM
                    self.grammar_error_on_node(
                        node,
                        diag::Import_assignment_cannot_be_used_when_targeting_ECMAScript_modules_Consider_using_import_Asterisk_as_ns_from_mod_import_a_from_mod_import_d_from_mod_or_another_module_format_instead,
                        args![],
                    );
                }
            }
        }
    }

    // Go: checker/checker.go:5671 checkExportDeclaration
    pub fn check_export_declaration(&mut self, node: Node) {
        let diagnostic =
            diag::An_export_declaration_can_only_be_used_at_the_top_level_of_a_namespace_or_module;
        if self.check_grammar_module_element_context(node, diagnostic) {
            self.check_external_module_name_in_global_scope(node);
            return; // If we hit an export in an illegal context, just bail out to avoid cascading errors.
        }
        if !self.check_grammar_modifiers(node) && !node.modifiers(self.ast).is_nil() {
            self.grammar_error_on_first_token(
                node,
                diag::An_export_declaration_cannot_have_modifiers,
                args![],
            );
        }
        self.check_grammar_export_declaration(node);
        let module_specifier = node.module_specifier(self.ast);
        let export_clause = node.export_clause(self.ast);
        if module_specifier.is_nil() || self.check_external_import_or_export_declaration(node) {
            if export_clause.is_some() && !is_namespace_export(self.ast, export_clause) {
                // export { x, y }
                // export { x, y } from "foo"
                for binding in export_clause.elements(self.ast) {
                    // PORT: the program is out of work (`checker::work`, D-2112).
                    if self.out_of_work() {
                        return;
                    }
                    self.check_export_specifier(binding);
                }
                let in_ambient_external_module = is_module_block(self.ast, node.parent(self.ast))
                    && is_ambient_module(self.ast, node.parent(self.ast).parent(self.ast));
                let in_ambient_namespace_declaration = !in_ambient_external_module
                    && is_module_block(self.ast, node.parent(self.ast))
                    && module_specifier.is_nil()
                    && node.flags(self.ast).intersects(NodeFlags::AMBIENT);
                if !is_source_file(self.ast, node.parent(self.ast))
                    && !in_ambient_external_module
                    && !in_ambient_namespace_declaration
                {
                    self.error(
                        node,
                        diag::Export_declarations_are_not_permitted_in_a_namespace,
                        args![],
                    );
                }
            } else {
                // export * from "foo"
                // export * as ns from "foo";
                let import_attributes_type =
                    self.get_type_from_import_attributes(get_import_attributes(self.ast, node));
                let module_symbol = self.resolve_external_module_name(
                    node,
                    module_specifier,
                    false,
                    import_attributes_type,
                );
                if module_symbol.is_some() && self.has_export_assignment_symbol(module_symbol) {
                    let s = self.symbol_to_string(module_symbol);
                    self.error(
                        module_specifier,
                        diag::Module_0_uses_export_and_cannot_be_used_with_export_Asterisk,
                        args![s],
                    );
                } else if export_clause.is_some() {
                    self.check_alias_symbol(export_clause);
                    self.check_module_export_name(
                        export_clause.name(self.ast),
                        true, /*allowStringLiteral*/
                    );
                }
            }
        }
        self.check_import_attributes(node);
    }

    // Go: checker/checker.go:5720 checkExternalModuleNameInGlobalScope
    pub fn check_external_module_name_in_global_scope(&mut self, node: Node) {
        if get_enclosing_container(self.ast, node).kind(self.ast) != SyntaxKind::SourceFile
            || (is_import_declaration(self.ast, node) && node.import_clause(self.ast).is_nil())
        {
            return;
        }
        let module_name = get_external_module_name(self.ast, node);
        if module_name.is_some() {
            let mut attributes = Node::NIL;
            if has_import_attributes(self.ast, node) {
                attributes = get_import_attributes(self.ast, node);
            }
            let import_attributes_type = self.get_type_from_import_attributes(attributes);
            self.resolve_external_module_name(node, module_name, false, import_attributes_type);
        }
    }

    // Go: checker/checker.go:5734 checkExportSpecifier
    pub fn check_export_specifier(&mut self, node: Node) {
        self.check_alias_symbol(node);
        let has_module_specifier = node
            .parent(self.ast)
            .parent(self.ast)
            .module_specifier(self.ast)
            .is_some();
        self.check_module_export_name(node.property_name(self.ast), has_module_specifier);
        self.check_module_export_name(node.name(self.ast), true /*allowStringLiteral*/);

        if !has_module_specifier {
            let exported_name = node.property_name_or_name(self.ast);
            if exported_name.kind(self.ast) == SyntaxKind::StringLiteral {
                return; // Skip for invalid syntax like this: export { "x" }
            }
            // find immediate value referenced by exported name (SymbolFlags.Alias is set so we don't chase down aliases)
            let symbol = self.resolve_name(
                exported_name,
                exported_name.text(self.ast),
                SymbolFlags::VALUE
                    | SymbolFlags::TYPE
                    | SymbolFlags::NAMESPACE
                    | SymbolFlags::ALIAS,
                None, /*nameNotFoundMessage*/
                true, /*isUse*/
                false,
            );
            if symbol.is_some()
                && (symbol == self.undefined_symbol
                    || symbol == self.global_this_symbol
                    || !self.sym(symbol).declarations.is_empty()
                        && is_global_source_file(
                            self.ast,
                            get_declaration_container(self.ast, self.sym(symbol).declarations[0]),
                        ))
            {
                self.error(
                    exported_name,
                    diag::Cannot_export_0_Only_local_declarations_can_be_exported_from_a_module,
                    args![exported_name.text(self.ast)],
                );
            } else {
                self.mark_linked_references(
                    node,
                    ReferenceHint::EXPORT_SPECIFIER,
                    SymbolId::NIL, /*propSymbol*/
                    TypeId::NIL,   /*parentType*/
                );
            }
        }
    }
}

// Go: checker/checker.go:5758 isContainedByNamespace
pub fn is_contained_by_namespace(ast: &Ast, node: Node) -> bool {
    let mut container = node.parent(ast);
    if !is_source_file(ast, container) {
        container = container.parent(ast);
    }
    is_module_declaration(ast, container) && !is_ambient_module(ast, container)
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:5766 checkExportAssignment
    pub fn check_export_assignment(&mut self, node: Node) {
        let is_export_equals = node.is_export_equals(self.ast);
        // Always check the exported expression so its identifiers are resolved even when the
        // export assignment is misplaced (grammar error), keeping diagnostics stable
        // regardless of traversal order.
        let expr_type = self.check_expression_cached(node.expression(self.ast));
        let illegal_context_message = if is_export_equals {
            diag::An_export_assignment_must_be_at_the_top_level_of_a_file_or_module_declaration
        } else {
            diag::A_default_export_must_be_at_the_top_level_of_a_file_or_module_declaration
        };
        if self.check_grammar_module_element_context(node, illegal_context_message) {
            return; // If we hit an export assignment in an illegal context, just bail out to avoid cascading errors.
        }
        if self.should_check_erasable_syntax()
            && node.is_export_equals(self.ast)
            && !node.flags(self.ast).intersects(NodeFlags::AMBIENT)
        {
            self.error(
                node,
                diag::This_syntax_is_not_allowed_when_erasableSyntaxOnly_is_enabled,
                args![],
            );
        }
        if is_contained_by_namespace(self.ast, node) {
            // Go upstream note (danielr): should these be grammar errors?
            if is_export_equals {
                self.error(
                    node,
                    diag::An_export_assignment_cannot_be_used_in_a_namespace,
                    args![],
                );
            } else {
                self.error(
                    node,
                    diag::A_default_export_can_only_be_used_in_an_ECMAScript_style_module,
                    args![],
                );
            }
            return;
        }
        if !self.check_grammar_modifiers(node)
            && is_export_assignment(self.ast, node)
            && !node.modifiers(self.ast).is_nil()
        {
            self.grammar_error_on_first_token(
                node,
                diag::An_export_assignment_cannot_have_modifiers,
                args![],
            );
        }
        let is_illegal_export_default_in_cjs = !is_export_equals
            && !node.flags(self.ast).intersects(NodeFlags::AMBIENT)
            && self.compiler_options.verbatim_module_syntax.is_true()
            && get_emit_module_format_of_file(
                self.program,
                get_source_file_of_node(self.ast, node),
            ) == ModuleKind::COMMON_JS;
        if is_identifier(self.ast, node.expression(self.ast)) {
            let id = node.expression(self.ast);
            let resolved = self.resolve_entity_name(
                id,
                SymbolFlags::ALL,
                true, /*ignoreErrors*/
                true, /*dontResolveAlias*/
                node,
            );
            let sym = self.get_export_symbol_of_value_symbol_if_exported(resolved);
            if sym.is_some() {
                self.mark_linked_references(
                    node,
                    ReferenceHint::EXPORT_ASSIGNMENT,
                    SymbolId::NIL,
                    TypeId::NIL,
                );
                let type_only_declaration =
                    self.get_type_only_alias_declaration_ex(sym, SymbolFlags::VALUE);
                // If not a value, we're interpreting the identifier as a type export, along the lines of (`export { Id as default }`)
                if self.get_symbol_flags(sym).intersects(SymbolFlags::VALUE) {
                    // However if it is a value, we need to check it's being used correctly
                    if !is_illegal_export_default_in_cjs
                        && !node.flags(self.ast).intersects(NodeFlags::AMBIENT)
                        && self.compiler_options.verbatim_module_syntax.is_true()
                        && type_only_declaration.is_some()
                    {
                        let message = if is_export_equals {
                            diag::An_export_declaration_must_reference_a_real_value_when_verbatimModuleSyntax_is_enabled_but_0_resolves_to_a_type_only_declaration
                        } else {
                            diag::An_export_default_must_reference_a_real_value_when_verbatimModuleSyntax_is_enabled_but_0_resolves_to_a_type_only_declaration
                        };
                        self.error(id, message, args![id.text(self.ast)]);
                    }
                } else if !is_illegal_export_default_in_cjs
                    && !node.flags(self.ast).intersects(NodeFlags::AMBIENT)
                    && self.compiler_options.verbatim_module_syntax.is_true()
                {
                    let message = if is_export_equals {
                        diag::An_export_declaration_must_reference_a_value_when_verbatimModuleSyntax_is_enabled_but_0_only_refers_to_a_type
                    } else {
                        diag::An_export_default_must_reference_a_value_when_verbatimModuleSyntax_is_enabled_but_0_only_refers_to_a_type
                    };
                    self.error(id, message, args![id.text(self.ast)]);
                }
                if !is_illegal_export_default_in_cjs
                    && !node.flags(self.ast).intersects(NodeFlags::AMBIENT)
                    && self.compiler_options.get_isolated_modules()
                    && !self.sym(sym).flags.intersects(SymbolFlags::VALUE)
                {
                    let non_local_meanings = self.get_symbol_flags_ex(
                        sym, false, /*excludeTypeOnlyMeanings*/
                        true,  /*excludeLocalMeanings*/
                    );
                    if self.sym(sym).flags.intersects(SymbolFlags::ALIAS)
                        && non_local_meanings.intersects(SymbolFlags::TYPE)
                        && !non_local_meanings.intersects(SymbolFlags::VALUE)
                        && (type_only_declaration.is_nil()
                            || get_source_file_of_node(self.ast, type_only_declaration)
                                != get_source_file_of_node(self.ast, node))
                    {
                        // import { SomeType } from "./someModule";
                        // export default SomeType; OR
                        // export = SomeType;
                        let message = if is_export_equals {
                            diag::X_0_resolves_to_a_type_and_must_be_marked_type_only_in_this_file_before_re_exporting_when_1_is_enabled_Consider_using_import_type_where_0_is_imported
                        } else {
                            diag::X_0_resolves_to_a_type_and_must_be_marked_type_only_in_this_file_before_re_exporting_when_1_is_enabled_Consider_using_export_type_0_as_default
                        };
                        let flag_name = self.get_isolated_modules_like_flag_name();
                        self.error(id, message, args![id.text(self.ast), flag_name]);
                    } else if type_only_declaration.is_some()
                        && get_source_file_of_node(self.ast, type_only_declaration)
                            != get_source_file_of_node(self.ast, node)
                    {
                        // import { SomeTypeOnlyValue } from "./someModule";
                        // export default SomeTypeOnlyValue; OR
                        // export = SomeTypeOnlyValue;
                        let message = if is_export_equals {
                            diag::X_0_resolves_to_a_type_only_declaration_and_must_be_marked_type_only_in_this_file_before_re_exporting_when_1_is_enabled_Consider_using_import_type_where_0_is_imported
                        } else {
                            diag::X_0_resolves_to_a_type_only_declaration_and_must_be_marked_type_only_in_this_file_before_re_exporting_when_1_is_enabled_Consider_using_export_type_0_as_default
                        };
                        let flag_name = self.get_isolated_modules_like_flag_name();
                        // PORT: Go adds related info to the diagnostic returned by
                        // `c.error`. Build, annotate, then add (same steps as `c.error`).
                        let diagnostic = new_diagnostic_for_node(
                            self.ast,
                            id,
                            message,
                            args![id.text(self.ast), flag_name],
                        );
                        let diagnostic = self.add_type_only_declaration_related_info(
                            diagnostic,
                            type_only_declaration,
                            id.text(self.ast),
                        );
                        self.add_diagnostic(diagnostic);
                    }
                }
            }
        }
        if is_illegal_export_default_in_cjs {
            self.error(
                node,
                get_verbatim_module_syntax_error_message(self.ast, node),
                args![],
            );
        }
        let mut container = node.parent(self.ast);
        if !is_source_file(self.ast, container) {
            container = container.parent(self.ast);
        }
        self.check_external_module_exports(container);
        if node.flags(self.ast).intersects(NodeFlags::AMBIENT)
            && !is_entity_name_expression(self.ast, node.expression(self.ast))
        {
            self.grammar_error_on_node(
                node.expression(self.ast),
                diag::The_expression_of_an_export_assignment_must_be_an_identifier_or_qualified_name_in_an_ambient_context,
                args![],
            );
        }
        if is_export_equals {
            // Forbid export= in esm implementation files, and esm mode declaration files
            if (node.flags(self.ast).intersects(NodeFlags::AMBIENT)
                && get_implied_node_format_for_emit(
                    self.program,
                    get_source_file_of_node(self.ast, node),
                ) == ModuleKind::ES_NEXT)
                || (!node.flags(self.ast).intersects(NodeFlags::AMBIENT)
                    && get_implied_node_format_for_emit(
                        self.program,
                        get_source_file_of_node(self.ast, node),
                    ) != ModuleKind::COMMON_JS)
            {
                // export assignment is not supported in es6 modules
                self.grammar_error_on_node(
                    node,
                    diag::Export_assignment_cannot_be_used_when_targeting_ECMAScript_modules_Consider_using_export_default_or_another_module_format_instead,
                    args![],
                );
            }
        }
    }
}

// Go: checker/checker.go:5864 getVerbatimModuleSyntaxErrorMessage
pub fn get_verbatim_module_syntax_error_message(ast: &Ast, node: Node) -> &'static Message {
    let source_file = get_source_file_of_node(ast, node);
    let file_name = source_file_file_name(ast, source_file);

    // Check if the file is .cts or .cjs (CommonJS-specific extensions)
    if has_extension_in(file_name, &[".cts", ".cjs"]) {
        return diag::ECMAScript_imports_and_exports_cannot_be_written_in_a_CommonJS_file_under_verbatimModuleSyntax;
    }
    // For .ts, .tsx, .js, etc.
    diag::ECMAScript_imports_and_exports_cannot_be_written_in_a_CommonJS_file_under_verbatimModuleSyntax_Adjust_the_type_field_in_the_nearest_package_json_to_make_this_file_an_ECMAScript_module_or_adjust_your_verbatimModuleSyntax_module_and_moduleResolution_settings_in_TypeScript
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:5876 checkExternalModuleExports
    pub fn check_external_module_exports(&mut self, node: Node) {
        let module_symbol = self.get_symbol_of_declaration(node);
        if !self.module_symbol_links.get(module_symbol).exports_checked {
            let module_exports = self.sym(module_symbol).exports;
            let export_equals_symbol = self.symbols.get(module_exports, &Name::EXPORT_EQUALS);
            // An export assignment is in error if (a) the module exports value members or (b) if the module exports type or
            // namespace members and the exported entity also exports type or namespace members.
            if export_equals_symbol.is_some()
                && (self.has_exported_members_of_kind(module_symbol, SymbolFlags::VALUE)
                    || self.has_shadowed_namespace(export_equals_symbol))
            {
                let alias_declaration = self.get_declaration_of_alias_symbol(export_equals_symbol);
                let declaration = if alias_declaration.is_some() {
                    alias_declaration
                } else {
                    self.sym(export_equals_symbol).value_declaration
                };
                if declaration.is_some()
                    && !is_top_level_in_external_module_augmentation(self.ast, declaration)
                {
                    self.error(declaration, diag::An_export_assignment_cannot_be_used_in_a_module_with_other_exported_elements, args![]);
                }
            }
            // Checks for export * conflicts
            let exports = self.get_exports_of_module(module_symbol);
            // PORT: Go map iteration order is random; this uses table insertion order.
            for (id, symbol) in self.symbols.entries(exports) {
                if id == Name::INTERNAL_EXPORT_STAR {
                    continue;
                }
                // ECMA262: 15.2.1.1 It is a Syntax Error if the ExportedNames of ModuleItemList contains any duplicate entries.
                // (TS Exceptions: namespaces, function overloads, enums, and interfaces)
                if self
                    .sym(symbol)
                    .flags
                    .intersects(SymbolFlags::NAMESPACE | SymbolFlags::ENUM)
                {
                    continue;
                }
                let declarations = self.sym(symbol).declarations.clone();
                let exported_declarations_count = declarations
                    .iter()
                    .filter(|&&d| {
                        is_not_overload(self.ast, d)
                            && !is_accessor(self.ast, d)
                            && !is_interface_declaration(self.ast, d)
                    })
                    .count();
                if self.sym(symbol).flags.intersects(SymbolFlags::TYPE_ALIAS)
                    && exported_declarations_count <= 2
                {
                    // it is legal to merge type alias with other values
                    // so count should be either 1 (just type alias) or 2 (type alias + merged value)
                    continue;
                }
                if exported_declarations_count > 1 {
                    for &declaration in &declarations {
                        if is_not_overload(self.ast, declaration) {
                            self.error(
                                declaration,
                                diag::Cannot_redeclare_exported_variable_0,
                                args![self.ast.names.text(&id)],
                            );
                        }
                    }
                }
            }
            self.module_symbol_links.get(module_symbol).exports_checked = true;
        }
    }
    // Go: checker/checker.go:5921 hasExportedMembersOfKind
    pub fn has_exported_members_of_kind(
        &mut self,
        module_symbol: SymbolId,
        kind: SymbolFlags,
    ) -> bool {
        let exports = self.sym(module_symbol).exports;
        for symbol in self.symbols.values(exports) {
            if self.sym(symbol).name != Name::EXPORT_EQUALS
                && self.get_symbol_flags(symbol).intersects(kind)
            {
                return true;
            }
        }
        false
    }

    // Go: checker/checker.go:5930 hasShadowedNamespace
    pub fn has_shadowed_namespace(&mut self, symbol: SymbolId) -> bool {
        let flags = self.sym(symbol).flags;
        if flags.intersects(SymbolFlags::NAMESPACE_MODULE) && flags.intersects(SymbolFlags::ALIAS) {
            let target = self.resolve_alias(symbol);
            if self.sym(target).flags.intersects(SymbolFlags::NAMESPACE)
                && self.has_exported_members_of_kind(
                    target,
                    SymbolFlags::TYPE | SymbolFlags::NAMESPACE,
                )
            {
                return true;
            }
        }
        false
    }
}

// Go: checker/checker.go:5939 isNotOverload
pub fn is_not_overload(ast: &Ast, node: Node) -> bool {
    !is_function_declaration(ast, node) && !is_method_declaration(ast, node)
        || node.body(ast).is_some()
}

// Go: checker/checker.go:13875 isInlineImportAttributes
// PERF: deferbody1. The caller (`is_const_context`) has tested Go's first two
// tests on the kinds it read: `node` is an object literal and `parent`, its
// parent, a property assignment.
pub(crate) fn is_inline_import_attributes(ast: &Ast, node: Node, parent: Node) -> bool {
    debug_assert!(
        is_object_literal_expression(ast, node)
            && is_property_assignment(ast, parent)
            && parent == node.parent(ast)
    );
    if parent.initializer(ast) != node {
        return false;
    }
    let property = parent;
    if (!is_identifier(ast, property.name(ast)) && !is_string_literal_like(ast, property.name(ast)))
        || property.name(ast).text(ast) != "with"
    {
        return false;
    }
    let options = property.parent(ast);
    if !is_object_literal_expression(ast, options) {
        return false;
    }
    let import_call = find_ancestor(ast, options, |n| is_import_call(ast, n));
    import_call.is_some()
        && import_call.arguments(ast).len() > 1
        && skip_parentheses(ast, import_call.arguments(ast).get(1)) == options
}
