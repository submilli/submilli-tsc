//! Grammar of imports, exports and import attributes.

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

use crate::diagnostics::Message;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/grammarchecks.go:199 checkGrammarExportDeclaration
    pub fn check_grammar_export_declaration(&mut self, node: Node) -> bool {
        // PORT: Go reads the `IsTypeOnly` field; the Go `IsTypeOnly()` method
        // returns it for an export declaration.
        let export_clause = node.export_clause(self.ast);
        if node.is_type_only(self.ast)
            && export_clause.is_some()
            && export_clause.kind(self.ast) == SyntaxKind::NamedExports
        {
            return self.check_grammar_type_only_named_imports_or_exports(export_clause);
        }
        false
    }

    // Go: checker/grammarchecks.go:206 checkGrammarModuleElementContext
    pub fn check_grammar_module_element_context(
        &mut self,
        node: Node,
        error_message: &'static Message,
    ) -> bool {
        let parent_kind = node.parent(self.ast).kind(self.ast);
        let is_in_appropriate_context = parent_kind == SyntaxKind::SourceFile
            || parent_kind == SyntaxKind::ModuleBlock
            || parent_kind == SyntaxKind::ModuleDeclaration;
        if !is_in_appropriate_context {
            self.grammar_error_on_first_token(node, error_message, args![]);
        }
        !is_in_appropriate_context
    }
}

// PORT: Go `tspath.FileExtensionIsOneOf`. The `tspath` package has no shared
// Rust port, so this file keeps a private copy (like `checker/declarations/modules.rs`).
pub(crate) fn has_extension_in(path: &str, extensions: &[&str]) -> bool {
    for ext in extensions {
        // Go: tspath/path.go:1142 FileExtensionIs
        if path.len() > ext.len() && path.ends_with(ext) {
            return true;
        }
    }
    false
}

impl<'a> Checker<'a> {
    // Go: checker/grammarchecks.go:2142 checkGrammarImportAttributeValues
    // PORT: in Go this follows checkGrammarImportClause, later in this file;
    // it is here because the checker lane owns this file. The children of an
    // ImportAttributes node are its `Attributes` list.
    pub fn check_grammar_import_attribute_values(&mut self, node: Node) -> bool {
        let mut has_error = false;
        let mut attributes = Vec::new();
        node.for_each_child(self.ast, &mut |child: Node| {
            if child.kind(self.ast) == SyntaxKind::ImportAttribute {
                attributes.push(child);
            }
            false
        });
        for attribute in attributes {
            let value = attribute.value(self.ast);
            if is_string_literal(self.ast, value) {
                continue;
            }
            has_error = true;
            self.error(
                value,
                diag::Import_attribute_values_must_be_string_literal_expressions,
                args![],
            );
        }
        has_error
    }

    // Go: checker/grammarchecks.go:2229 checkGrammarImportAttributesType
    // PORT: the Go function is last in grammarchecks.go;
    // it is here because the checker lane owns this file.
    pub fn check_grammar_import_attributes_type(&mut self, attributes: Node) -> bool {
        let members = attributes.members(self.ast);
        for member in members {
            if member.kind(self.ast) != SyntaxKind::PropertySignature {
                return self.grammar_error_on_node(
                    member,
                    diag::An_import_attributes_type_may_only_contain_property_signatures,
                    args![],
                );
            }
            let modifiers = member.modifiers(self.ast);
            if modifiers.is_some() {
                for modifier in modifiers.nodes(self.ast) {
                    if modifier.kind(self.ast) == SyntaxKind::ReadonlyKeyword {
                        return self.grammar_error_on_node(
                            modifier,
                            diag::An_import_attributes_property_cannot_have_a_readonly_modifier,
                            args![],
                        );
                    }
                }
            }
            if member.type_(self.ast).is_nil() {
                return self.grammar_error_on_node(
                    member,
                    diag::An_import_attributes_property_must_have_a_type_annotation,
                    args![],
                );
            }
            if member.question_token(self.ast).is_some() {
                return self.grammar_error_on_node(
                    member,
                    diag::An_import_attributes_property_cannot_be_optional,
                    args![],
                );
            }
            let name = member.name(self.ast);
            if !(is_string_literal_like(self.ast, name) || is_identifier(self.ast, name)) {
                return self.grammar_error_on_node(
                    name,
                    diag::An_import_attributes_property_must_have_a_string_literal_or_identifier_name,
                    args![],
                );
            }
            if name.text(self.ast) == "resolution-mode" {
                return self.grammar_error_on_node(
                    name,
                    diag::X_0_is_not_a_valid_key_for_an_import_attributes_type,
                    args![name.text(self.ast)],
                );
            }

            let type_node = member.type_(self.ast);
            // ts#64243 (Go N' grammarchecks.go:2261): a no-substitution template
            // literal type is no string literal type here.
            if !is_literal_type_node(self.ast, type_node)
                || !is_string_literal(self.ast, type_node.literal(self.ast))
            {
                return self.grammar_error_on_node(
                    type_node,
                    diag::An_import_attributes_property_must_have_a_string_literal_type_annotation,
                    args![],
                );
            }
        }
        false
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
