//! Grammar of modifiers: which are legal, in which order and on what.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/grammarchecks.go:214 checkGrammarModifiers
    pub fn check_grammar_modifiers(
        &mut self,
        node: Node, /*Union[HasModifiers, HasDecorators, HasIllegalModifiers, HasIllegalDecorators]*/
    ) -> bool {
        // PERF: portonly1 item 3. Go tests `node.Modifiers() == nil`
        // (grammarchecks.go:215). A published store node reads that from its
        // modifier bits column, without its node data: a parsed modifier list
        // is never empty, and each modifier and decorator kind has a flag, so
        // no bits means no list. Go's parser makes a modifier list at 6 sites
        // (pin fed0bf24149f), all through `newModifierList` (parser.go:5984),
        // and each list has one or more nodes:
        // - parser.go:2270 parseModuleOrNamespaceDeclaration: the implicit
        //   `export` of a nested namespace (1 node);
        // - parser.go:3876 parseModifiersForConstructorType: `abstract`
        //   (1 node);
        // - parser.go:3968 parseModifiersEx: only when `len(list) != 0`;
        // - parser.go:4518 parseModifiersForArrowFunction: `async` (1 node);
        // - reparser.go:564 reparseHosted: a JSDoc readonly, access or
        //   override tag (the old nodes plus 1);
        // - reparser.go:705 createExportModifier: `export` (1 node).
        if frozen_store_modifier_flags(self.ast, node) == Some(ModifierFlags::NONE) {
            debug_assert!(
                node.modifiers(self.ast).is_nil(),
                "modifier bits without a list"
            );
            return false;
        }
        let modifier_list = node.modifiers(self.ast);
        if modifier_list.is_nil() {
            return false;
        }
        // PERF: chkport1 item 4. Go reads `node.Modifiers()`, `node.Kind`
        // and `node.Parent` as plain fields. Here each one is an AST store
        // read, so they are read once and passed on.
        let modifiers = modifier_list.nodes(self.ast);
        let node_kind = node.kind(self.ast);
        let parent = node.parent(self.ast);
        if self.report_obvious_modifier_errors(node, node_kind, parent, modifiers) {
            return true;
        }
        if is_this_parameter(self.ast, node) {
            return self.grammar_error_on_first_token(
                node,
                diag::Neither_decorators_nor_modifiers_may_be_applied_to_this_parameters,
                args![],
            );
        }
        let mut block_scope_kind = NodeFlags::NONE;
        if is_variable_statement(self.ast, node) {
            block_scope_kind =
                node.declaration_list(self.ast).flags(self.ast) & NodeFlags::BLOCK_SCOPED;
        }
        let mut last_static = Node::NIL;
        let mut last_declare = Node::NIL;
        let mut last_async = Node::NIL;
        let mut last_override = Node::NIL;
        let mut flags = ModifierFlags::NONE;
        for modifier in modifiers {
            // The modifier list also holds the decorators the parser keeps; they
            // are not checked (R-12).
            if !is_decorator(self.ast, modifier) {
                let modifier_kind = modifier.kind(self.ast);
                if modifier_kind != SyntaxKind::ReadonlyKeyword {
                    if node_kind == SyntaxKind::PropertySignature
                        || node_kind == SyntaxKind::MethodSignature
                    {
                        return self.grammar_error_on_node(
                            modifier,
                            diag::X_0_modifier_cannot_appear_on_a_type_member,
                            args![token_to_string(modifier_kind)],
                        );
                    }
                    if node_kind == SyntaxKind::IndexSignature
                        && (modifier_kind != SyntaxKind::StaticKeyword
                            || !is_class_like(self.ast, parent))
                    {
                        return self.grammar_error_on_node(
                            modifier,
                            diag::X_0_modifier_cannot_appear_on_an_index_signature,
                            args![token_to_string(modifier_kind)],
                        );
                    }
                }
                if modifier_kind != SyntaxKind::InKeyword
                    && modifier_kind != SyntaxKind::OutKeyword
                    && modifier_kind != SyntaxKind::ConstKeyword
                {
                    if node_kind == SyntaxKind::TypeParameter {
                        return self.grammar_error_on_node(
                            modifier,
                            diag::X_0_modifier_cannot_appear_on_a_type_parameter,
                            args![token_to_string(modifier_kind)],
                        );
                    }
                }
                match modifier_kind {
                    SyntaxKind::ConstKeyword => {
                        if node_kind != SyntaxKind::EnumDeclaration
                            && node_kind != SyntaxKind::TypeParameter
                        {
                            return self.grammar_error_on_node(
                                node,
                                diag::A_class_member_cannot_have_the_0_keyword,
                                args![token_to_string(SyntaxKind::ConstKeyword)],
                            );
                        }
                        if node_kind == SyntaxKind::TypeParameter {
                            if !(is_function_like_declaration(self.ast, parent)
                                || is_class_like(self.ast, parent)
                                || is_function_type_node(self.ast, parent)
                                || is_constructor_type_node(self.ast, parent)
                                || is_call_signature_declaration(self.ast, parent)
                                || is_construct_signature_declaration(self.ast, parent)
                                || is_method_signature_declaration(self.ast, parent))
                            {
                                return self.grammar_error_on_node(
                                    modifier,
                                    diag::X_0_modifier_can_only_appear_on_a_type_parameter_of_a_function_method_or_class,
                                    args![token_to_string(modifier_kind)],
                                );
                            }
                        }
                    }
                    SyntaxKind::OverrideKeyword => {
                        // If node.kind === SyntaxKind.Parameter, checkParameter reports an error if it's not a parameter property.
                        if flags.intersects(ModifierFlags::OVERRIDE) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_already_seen,
                                args!["override"],
                            );
                        } else if flags.intersects(ModifierFlags::AMBIENT) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_be_used_with_1_modifier,
                                args!["override", "declare"],
                            );
                        } else if flags.intersects(ModifierFlags::READONLY) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_must_precede_1_modifier,
                                args!["override", "readonly"],
                            );
                        } else if flags.intersects(ModifierFlags::ACCESSOR) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_must_precede_1_modifier,
                                args!["override", "accessor"],
                            );
                        } else if flags.intersects(ModifierFlags::ASYNC) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_must_precede_1_modifier,
                                args!["override", "async"],
                            );
                        }
                        flags |= ModifierFlags::OVERRIDE;
                        last_override = modifier;
                    }

                    SyntaxKind::PublicKeyword
                    | SyntaxKind::ProtectedKeyword
                    | SyntaxKind::PrivateKeyword => {
                        let text = visibility_to_string(modifier_to_flag(modifier_kind));

                        if flags.intersects(ModifierFlags::ACCESSIBILITY_MODIFIER) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::Accessibility_modifier_already_seen,
                                args![],
                            );
                        } else if flags.intersects(ModifierFlags::OVERRIDE) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_must_precede_1_modifier,
                                args![text, "override"],
                            );
                        } else if flags.intersects(ModifierFlags::STATIC) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_must_precede_1_modifier,
                                args![text, "static"],
                            );
                        } else if flags.intersects(ModifierFlags::ACCESSOR) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_must_precede_1_modifier,
                                args![text, "accessor"],
                            );
                        } else if flags.intersects(ModifierFlags::READONLY) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_must_precede_1_modifier,
                                args![text, "readonly"],
                            );
                        } else if flags.intersects(ModifierFlags::ASYNC) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_must_precede_1_modifier,
                                args![text, "async"],
                            );
                        } else if parent.kind(self.ast) == SyntaxKind::ModuleBlock
                            || parent.kind(self.ast) == SyntaxKind::SourceFile
                        {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_appear_on_a_module_or_namespace_element,
                                args![text],
                            );
                        } else if flags.intersects(ModifierFlags::ABSTRACT) {
                            if modifier_kind == SyntaxKind::PrivateKeyword {
                                return self.grammar_error_on_node(
                                    modifier,
                                    diag::X_0_modifier_cannot_be_used_with_1_modifier,
                                    args![text, "abstract"],
                                );
                            } else {
                                return self.grammar_error_on_node(
                                    modifier,
                                    diag::X_0_modifier_must_precede_1_modifier,
                                    args![text, "abstract"],
                                );
                            }
                        } else if is_private_identifier_class_element_declaration(self.ast, node) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::An_accessibility_modifier_cannot_be_used_with_a_private_identifier,
                                args![],
                            );
                        }
                        flags |= modifier_to_flag(modifier_kind);
                    }
                    SyntaxKind::StaticKeyword => {
                        if flags.intersects(ModifierFlags::STATIC) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_already_seen,
                                args!["static"],
                            );
                        } else if flags.intersects(ModifierFlags::READONLY) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_must_precede_1_modifier,
                                args!["static", "readonly"],
                            );
                        } else if flags.intersects(ModifierFlags::ASYNC) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_must_precede_1_modifier,
                                args!["static", "async"],
                            );
                        } else if flags.intersects(ModifierFlags::ACCESSOR) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_must_precede_1_modifier,
                                args!["static", "accessor"],
                            );
                        } else if parent.kind(self.ast) == SyntaxKind::ModuleBlock
                            || parent.kind(self.ast) == SyntaxKind::SourceFile
                        {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_appear_on_a_module_or_namespace_element,
                                args!["static"],
                            );
                        } else if node_kind == SyntaxKind::Parameter {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_appear_on_a_parameter,
                                args!["static"],
                            );
                        } else if flags.intersects(ModifierFlags::ABSTRACT) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_be_used_with_1_modifier,
                                args!["static", "abstract"],
                            );
                        } else if flags.intersects(ModifierFlags::OVERRIDE) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_must_precede_1_modifier,
                                args!["static", "override"],
                            );
                        }
                        flags |= ModifierFlags::STATIC;
                        last_static = modifier;
                    }
                    SyntaxKind::AccessorKeyword => {
                        if flags.intersects(ModifierFlags::ACCESSOR) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_already_seen,
                                args!["accessor"],
                            );
                        } else if flags.intersects(ModifierFlags::READONLY) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_be_used_with_1_modifier,
                                args!["accessor", "readonly"],
                            );
                        } else if flags.intersects(ModifierFlags::AMBIENT) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_be_used_with_1_modifier,
                                args!["accessor", "declare"],
                            );
                        } else if node_kind != SyntaxKind::PropertyDeclaration {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_accessor_modifier_can_only_appear_on_a_property_declaration,
                                args![],
                            );
                        }

                        flags |= ModifierFlags::ACCESSOR;
                    }
                    SyntaxKind::ReadonlyKeyword => {
                        if flags.intersects(ModifierFlags::READONLY) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_already_seen,
                                args!["readonly"],
                            );
                        } else if node_kind != SyntaxKind::PropertyDeclaration
                            && node_kind != SyntaxKind::PropertySignature
                            && node_kind != SyntaxKind::IndexSignature
                            && node_kind != SyntaxKind::Parameter
                        {
                            // If node.kind === SyntaxKind.Parameter, checkParameter reports an error if it's not a parameter property.
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_readonly_modifier_can_only_appear_on_a_property_declaration_or_index_signature,
                                args![],
                            );
                        } else if flags.intersects(ModifierFlags::ACCESSOR) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_be_used_with_1_modifier,
                                args!["readonly", "accessor"],
                            );
                        }
                        flags |= ModifierFlags::READONLY;
                    }
                    SyntaxKind::ExportKeyword => {
                        if self.compiler_options.verbatim_module_syntax == Tristate::True
                            && !node.flags(self.ast).intersects(NodeFlags::AMBIENT)
                            && node_kind != SyntaxKind::TypeAliasDeclaration
                            && node_kind != SyntaxKind::InterfaceDeclaration
                            && node_kind != SyntaxKind::ModuleDeclaration
                            && parent.kind(self.ast) == SyntaxKind::SourceFile
                            && get_emit_module_format_of_file(
                                self.program,
                                get_source_file_of_node(self.ast, node),
                            ) == ModuleKind::COMMON_JS
                        {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::A_top_level_export_modifier_cannot_be_used_on_value_declarations_in_a_CommonJS_module_when_verbatimModuleSyntax_is_enabled,
                                args![],
                            );
                        }
                        if flags.intersects(ModifierFlags::EXPORT) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_already_seen,
                                args!["export"],
                            );
                        } else if flags.intersects(ModifierFlags::AMBIENT) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_must_precede_1_modifier,
                                args!["export", "declare"],
                            );
                        } else if flags.intersects(ModifierFlags::ABSTRACT) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_must_precede_1_modifier,
                                args!["export", "abstract"],
                            );
                        } else if flags.intersects(ModifierFlags::ASYNC) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_must_precede_1_modifier,
                                args!["export", "async"],
                            );
                        } else if is_class_like(self.ast, parent) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_appear_on_class_elements_of_this_kind,
                                args!["export"],
                            );
                        } else if node_kind == SyntaxKind::Parameter {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_appear_on_a_parameter,
                                args!["export"],
                            );
                        } else if block_scope_kind == NodeFlags::USING {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_appear_on_a_using_declaration,
                                args!["export"],
                            );
                        } else if block_scope_kind == NodeFlags::AWAIT_USING {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_appear_on_an_await_using_declaration,
                                args!["export"],
                            );
                        }
                        flags |= ModifierFlags::EXPORT;
                    }
                    SyntaxKind::DefaultKeyword => {
                        let container = if parent.kind(self.ast) == SyntaxKind::SourceFile {
                            parent
                        } else {
                            parent.parent(self.ast)
                        };
                        if container.kind(self.ast) == SyntaxKind::ModuleDeclaration
                            && !is_ambient_module(self.ast, container)
                        {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::A_default_export_can_only_be_used_in_an_ECMAScript_style_module,
                                args![],
                            );
                        } else if block_scope_kind == NodeFlags::USING {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_appear_on_a_using_declaration,
                                args!["default"],
                            );
                        } else if block_scope_kind == NodeFlags::AWAIT_USING {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_appear_on_an_await_using_declaration,
                                args!["default"],
                            );
                        } else if !flags.intersects(ModifierFlags::EXPORT) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_must_precede_1_modifier,
                                args!["export", "default"],
                            );
                        }

                        flags |= ModifierFlags::DEFAULT;
                    }
                    SyntaxKind::DeclareKeyword => {
                        if flags.intersects(ModifierFlags::AMBIENT) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_already_seen,
                                args!["declare"],
                            );
                        } else if flags.intersects(ModifierFlags::ASYNC) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_be_used_in_an_ambient_context,
                                args!["async"],
                            );
                        } else if flags.intersects(ModifierFlags::OVERRIDE) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_be_used_in_an_ambient_context,
                                args!["override"],
                            );
                        } else if is_class_like(self.ast, parent)
                            && !is_property_declaration(self.ast, node)
                        {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_appear_on_class_elements_of_this_kind,
                                args!["declare"],
                            );
                        } else if node_kind == SyntaxKind::Parameter {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_appear_on_a_parameter,
                                args!["declare"],
                            );
                        } else if block_scope_kind == NodeFlags::USING {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_appear_on_a_using_declaration,
                                args!["declare"],
                            );
                        } else if block_scope_kind == NodeFlags::AWAIT_USING {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_appear_on_an_await_using_declaration,
                                args!["declare"],
                            );
                        } else if parent.flags(self.ast).intersects(NodeFlags::AMBIENT)
                            && parent.kind(self.ast) == SyntaxKind::ModuleBlock
                        {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::A_declare_modifier_cannot_be_used_in_an_already_ambient_context,
                                args![],
                            );
                        } else if is_private_identifier_class_element_declaration(self.ast, node) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_be_used_with_a_private_identifier,
                                args!["declare"],
                            );
                        } else if flags.intersects(ModifierFlags::ACCESSOR) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_be_used_with_1_modifier,
                                args!["declare", "accessor"],
                            );
                        }
                        flags |= ModifierFlags::AMBIENT;
                        last_declare = modifier;
                    }
                    SyntaxKind::AbstractKeyword => {
                        if flags.intersects(ModifierFlags::ABSTRACT) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_already_seen,
                                args!["abstract"],
                            );
                        }
                        if node_kind != SyntaxKind::ClassDeclaration
                            && node_kind != SyntaxKind::ConstructorType
                        {
                            if node_kind != SyntaxKind::MethodDeclaration
                                && node_kind != SyntaxKind::PropertyDeclaration
                                && node_kind != SyntaxKind::GetAccessor
                                && node_kind != SyntaxKind::SetAccessor
                            {
                                return self.grammar_error_on_node(
                                    modifier,
                                    diag::X_abstract_modifier_can_only_appear_on_a_class_method_or_property_declaration,
                                    args![],
                                );
                            }
                            if !(parent.kind(self.ast) == SyntaxKind::ClassDeclaration
                                && has_syntactic_modifier(
                                    self.ast,
                                    parent,
                                    ModifierFlags::ABSTRACT,
                                ))
                            {
                                let message = if node_kind == SyntaxKind::PropertyDeclaration {
                                    diag::Abstract_properties_can_only_appear_within_an_abstract_class
                                } else {
                                    diag::Abstract_methods_can_only_appear_within_an_abstract_class
                                };
                                return self.grammar_error_on_node(modifier, message, args![]);
                            }
                            if flags.intersects(ModifierFlags::STATIC) {
                                return self.grammar_error_on_node(
                                    modifier,
                                    diag::X_0_modifier_cannot_be_used_with_1_modifier,
                                    args!["static", "abstract"],
                                );
                            }
                            if flags.intersects(ModifierFlags::PRIVATE) {
                                return self.grammar_error_on_node(
                                    modifier,
                                    diag::X_0_modifier_cannot_be_used_with_1_modifier,
                                    args!["private", "abstract"],
                                );
                            }
                            if flags.intersects(ModifierFlags::ASYNC) && last_async.is_some() {
                                return self.grammar_error_on_node(
                                    last_async,
                                    diag::X_0_modifier_cannot_be_used_with_1_modifier,
                                    args!["async", "abstract"],
                                );
                            }
                            if flags.intersects(ModifierFlags::OVERRIDE) {
                                return self.grammar_error_on_node(
                                    modifier,
                                    diag::X_0_modifier_must_precede_1_modifier,
                                    args!["abstract", "override"],
                                );
                            }
                            if flags.intersects(ModifierFlags::ACCESSOR) {
                                return self.grammar_error_on_node(
                                    modifier,
                                    diag::X_0_modifier_must_precede_1_modifier,
                                    args!["abstract", "accessor"],
                                );
                            }
                        }
                        let name = node.name(self.ast);
                        if name.is_some() && name.kind(self.ast) == SyntaxKind::PrivateIdentifier {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_be_used_with_a_private_identifier,
                                args!["abstract"],
                            );
                        }

                        flags |= ModifierFlags::ABSTRACT;
                    }
                    SyntaxKind::AsyncKeyword => {
                        if flags.intersects(ModifierFlags::ASYNC) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_already_seen,
                                args!["async"],
                            );
                        } else if flags.intersects(ModifierFlags::AMBIENT)
                            || parent.flags(self.ast).intersects(NodeFlags::AMBIENT)
                        {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_be_used_in_an_ambient_context,
                                args!["async"],
                            );
                        } else if node_kind == SyntaxKind::Parameter {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_appear_on_a_parameter,
                                args!["async"],
                            );
                        }
                        if flags.intersects(ModifierFlags::ABSTRACT) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_cannot_be_used_with_1_modifier,
                                args!["async", "abstract"],
                            );
                        }
                        flags |= ModifierFlags::ASYNC;
                        last_async = modifier;
                    }
                    SyntaxKind::InKeyword | SyntaxKind::OutKeyword => {
                        let in_out_flag = if modifier_kind == SyntaxKind::InKeyword {
                            ModifierFlags::IN
                        } else {
                            ModifierFlags::OUT
                        };
                        let in_out_text = if modifier_kind == SyntaxKind::InKeyword {
                            "in"
                        } else {
                            "out"
                        };
                        if node_kind != SyntaxKind::TypeParameter
                            || parent.is_some()
                                && !(is_interface_declaration(self.ast, parent)
                                    || is_class_like(self.ast, parent)
                                    || is_type_alias_declaration(self.ast, parent))
                        {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_can_only_appear_on_a_type_parameter_of_a_class_interface_or_type_alias,
                                args![in_out_text],
                            );
                        }
                        if flags.intersects(in_out_flag) {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_already_seen,
                                args![in_out_text],
                            );
                        }
                        if in_out_flag.intersects(ModifierFlags::IN)
                            && flags.intersects(ModifierFlags::OUT)
                        {
                            return self.grammar_error_on_node(
                                modifier,
                                diag::X_0_modifier_must_precede_1_modifier,
                                args!["in", "out"],
                            );
                        }
                        flags |= in_out_flag;
                    }
                    _ => {}
                }
            }
        }

        if node_kind == SyntaxKind::Constructor {
            if flags.intersects(ModifierFlags::STATIC) {
                return self.grammar_error_on_node(
                    last_static,
                    diag::X_0_modifier_cannot_appear_on_a_constructor_declaration,
                    args!["static"],
                );
            }
            if flags.intersects(ModifierFlags::OVERRIDE) {
                return self.grammar_error_on_node(
                    last_override,
                    diag::X_0_modifier_cannot_appear_on_a_constructor_declaration,
                    args!["override"],
                );
            }
            if flags.intersects(ModifierFlags::ASYNC) {
                return self.grammar_error_on_node(
                    last_async,
                    diag::X_0_modifier_cannot_appear_on_a_constructor_declaration,
                    args!["async"],
                );
            }
            return false;
        } else if (node_kind == SyntaxKind::ImportDeclaration
            || node_kind == SyntaxKind::ImportEqualsDeclaration)
            && flags.intersects(ModifierFlags::AMBIENT)
        {
            return self.grammar_error_on_node(
                last_declare,
                diag::A_0_modifier_cannot_be_used_with_an_import_declaration,
                args!["declare"],
            );
        } else if node_kind == SyntaxKind::Parameter
            && flags.intersects(ModifierFlags::PARAMETER_PROPERTY_MODIFIER)
            && is_binding_pattern(self.ast, node.name(self.ast))
        {
            return self.grammar_error_on_node(
                node,
                diag::A_parameter_property_may_not_be_declared_using_a_binding_pattern,
                args![],
            );
        } else if node_kind == SyntaxKind::Parameter
            && flags.intersects(ModifierFlags::PARAMETER_PROPERTY_MODIFIER)
            && node.dot_dot_dot_token(self.ast).is_some()
        {
            return self.grammar_error_on_node(
                node,
                diag::A_parameter_property_cannot_be_declared_using_a_rest_parameter,
                args![],
            );
        }
        if flags.intersects(ModifierFlags::ASYNC) {
            return self.check_grammar_async_modifier(node, last_async);
        }
        false
    }

    // Go: checker/grammarchecks.go:571 reportObviousModifierErrors
    // PERF: chkport1 item 4. The caller passes the node kind, the parent and
    // the modifier nodes that it read once (`check_grammar_modifiers`).
    pub fn report_obvious_modifier_errors(
        &mut self,
        node: Node,
        node_kind: SyntaxKind,
        parent: Node,
        modifiers: NodeSlice,
    ) -> bool {
        let modifier = self.find_first_illegal_modifier(node, node_kind, parent, modifiers);
        if modifier.is_nil() {
            return false;
        }
        self.grammar_error_on_first_token(modifier, diag::Modifiers_cannot_appear_here, args![])
    }

    // Go: checker/grammarchecks.go:579 findFirstModifierExcept
    // PERF: chkport1 item 4. Takes `node.ModifierNodes()`, read once.
    pub fn find_first_modifier_except(
        &self,
        modifiers: NodeSlice,
        allowed_modifier: SyntaxKind,
    ) -> Node {
        let modifier = modifiers
            .iter()
            .find(|&m| is_modifier(self.ast, m))
            .unwrap_or(Node::NIL);
        if modifier.is_some() && modifier.kind(self.ast) != allowed_modifier {
            return modifier;
        }
        Node::NIL
    }

    // Go: checker/grammarchecks.go:587 findFirstIllegalModifier
    // PERF: chkport1 item 4. `node_kind`, `parent` and `modifiers` are
    // `node.Kind`, `node.Parent` and `node.ModifierNodes()`, read once.
    pub fn find_first_illegal_modifier(
        &self,
        node: Node,
        node_kind: SyntaxKind,
        parent: Node,
        modifiers: NodeSlice,
    ) -> Node {
        match node_kind {
            SyntaxKind::GetAccessor
            | SyntaxKind::SetAccessor
            | SyntaxKind::Constructor
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertySignature
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::MethodSignature
            | SyntaxKind::IndexSignature
            | SyntaxKind::ModuleDeclaration
            | SyntaxKind::ImportDeclaration
            | SyntaxKind::ImportEqualsDeclaration
            | SyntaxKind::ExportDeclaration
            | SyntaxKind::ExportAssignment
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::Parameter
            | SyntaxKind::TypeParameter => Node::NIL,
            SyntaxKind::ClassStaticBlockDeclaration
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::ShorthandPropertyAssignment
            | SyntaxKind::NamespaceExportDeclaration
            | SyntaxKind::MissingDeclaration => modifiers
                .iter()
                .find(|&m| is_modifier(self.ast, m))
                .unwrap_or(Node::NIL),
            _ => {
                let parent_kind = parent.kind(self.ast);
                if parent_kind == SyntaxKind::ModuleBlock || parent_kind == SyntaxKind::SourceFile {
                    return Node::NIL;
                }
                match node_kind {
                    SyntaxKind::FunctionDeclaration => {
                        self.find_first_modifier_except(modifiers, SyntaxKind::AsyncKeyword)
                    }
                    SyntaxKind::ClassDeclaration | SyntaxKind::ConstructorType => {
                        self.find_first_modifier_except(modifiers, SyntaxKind::AbstractKeyword)
                    }
                    SyntaxKind::ClassExpression
                    | SyntaxKind::InterfaceDeclaration
                    | SyntaxKind::TypeAliasDeclaration => modifiers
                        .iter()
                        .find(|&m| is_modifier(self.ast, m))
                        .unwrap_or(Node::NIL),
                    SyntaxKind::VariableStatement => {
                        if node
                            .declaration_list(self.ast)
                            .flags(self.ast)
                            .intersects(NodeFlags::USING)
                        {
                            return self
                                .find_first_modifier_except(modifiers, SyntaxKind::AwaitKeyword);
                        }
                        modifiers
                            .iter()
                            .find(|&m| is_modifier(self.ast, m))
                            .unwrap_or(Node::NIL)
                    }
                    SyntaxKind::EnumDeclaration => {
                        self.find_first_modifier_except(modifiers, SyntaxKind::ConstKeyword)
                    }
                    _ => panic!("Unhandled case in findFirstIllegalModifier."),
                }
            }
        }
    }

    // Go: checker/grammarchecks.go:659 checkGrammarAsyncModifier
    pub fn check_grammar_async_modifier(&mut self, node: Node, async_modifier: Node) -> bool {
        match node.kind(self.ast) {
            SyntaxKind::MethodDeclaration
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction => {
                return false;
            }
            _ => {}
        }

        self.grammar_error_on_node(
            async_modifier,
            diag::X_0_modifier_cannot_be_used_here,
            args!["async"],
        )
    }
}
