//! Signature declarations: type parameters, parameters, property signatures and
//! async return types.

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

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:2672 checkTypeParameter
    pub fn check_type_parameter(&mut self, node: Node) {
        // Grammar Checking
        self.check_grammar_modifiers(node);
        let expr = type_parameter_declaration_expression(self.ast, node);
        if expr.is_some() {
            self.grammar_error_on_first_token(expr, diag::Type_expected, args![]);
        }
        let constraint = node.constraint(self.ast);
        let default_type_node = node.default_type(self.ast);
        self.check_source_element(constraint);
        self.check_source_element(default_type_node);
        let symbol = self.get_symbol_of_declaration(node);
        let type_parameter = self.get_declared_type_of_type_parameter(symbol);
        // Resolve base constraint to reveal circularity errors
        self.get_base_constraint_of_type(type_parameter);
        if self.get_resolved_type_parameter_default(type_parameter) == self.circular_constraint_type
        {
            let type_string = self.type_to_string_exported(type_parameter);
            self.error(
                default_type_node,
                diag::Type_parameter_0_has_a_circular_default,
                args![type_string],
            );
        }
        let constraint_type = self.get_constraint_of_type_parameter(type_parameter);
        let default_type = self.get_default_from_type_parameter(type_parameter);
        if constraint_type.is_some() && default_type.is_some() {
            let mapper = self.new_simple_type_mapper(type_parameter, default_type);
            let instantiated = self.instantiate_type(constraint_type, mapper);
            let target = self.get_type_with_this_argument(instantiated, default_type, false);
            self.check_type_assignable_to(
                default_type,
                target,
                default_type_node,
                Some(diag::Type_0_does_not_satisfy_the_constraint_1),
            );
        }
        self.check_type_name_is_reserved(
            node.name(self.ast),
            diag::Type_parameter_name_cannot_be_0,
        );
        self.check_node_deferred(node);
    }

    // Go: checker/checker.go:2696 checkTypeParameterDeferred
    pub fn check_type_parameter_deferred(&mut self, node: Node) {
        let parent = node.parent(self.ast);
        if is_interface_declaration(self.ast, parent)
            || is_class_like(self.ast, parent)
            || is_type_alias_declaration(self.ast, parent)
        {
            let tp_symbol = self.get_symbol_of_declaration(node);
            let type_parameter = self.get_declared_type_of_type_parameter(tp_symbol);
            let modifiers = self.get_type_parameter_modifiers(type_parameter)
                & (ModifierFlags::IN | ModifierFlags::OUT);
            if modifiers != ModifierFlags::NONE {
                let symbol = self.get_symbol_of_declaration(parent);
                let is_alias_without_object_type = is_type_alias_declaration(self.ast, parent) && {
                    let declared = self.get_declared_type_of_symbol(symbol);
                    !self
                        .ty(declared)
                        .object_flags
                        .intersects(ObjectFlags::ANONYMOUS | ObjectFlags::MAPPED)
                };
                if is_alias_without_object_type {
                    self.error(
                        node,
                        diag::Variance_annotations_are_only_supported_in_type_aliases_for_object_function_constructor_and_mapped_types,
                        args![],
                    );
                } else if modifiers == ModifierFlags::IN || modifiers == ModifierFlags::OUT {
                    let source_marker = if modifiers == ModifierFlags::OUT {
                        self.marker_sub_type_for_check
                    } else {
                        self.marker_super_type_for_check
                    };
                    let source = self.create_marker_type(symbol, type_parameter, source_marker);
                    let target_marker = if modifiers == ModifierFlags::OUT {
                        self.marker_super_type_for_check
                    } else {
                        self.marker_sub_type_for_check
                    };
                    let target = self.create_marker_type(symbol, type_parameter, target_marker);
                    // PORT: Go saves `typeParameter` (not the previous value) and restores it; kept as is.
                    let save_variance_type_parameter = type_parameter;
                    self.variance_type_parameter = type_parameter;
                    self.check_type_assignable_to(
                        source,
                        target,
                        node,
                        Some(diag::Type_0_is_not_assignable_to_type_1_as_implied_by_variance_annotation),
                    );
                    self.variance_type_parameter = save_variance_type_parameter;
                }
            }
        }
    }

    // Go: checker/checker.go:2719 shouldCheckErasableSyntax
    pub fn should_check_erasable_syntax(&self) -> bool {
        self.compiler_options.erasable_syntax_only.is_true()
    }

    // Go: checker/checker.go:2723 checkParameter
    pub fn check_parameter(&mut self, node: Node) {
        // Grammar checking
        // It is a SyntaxError if the Identifier "eval" or the Identifier "arguments" occurs as the
        // Identifier in a PropertySetParameterList of a PropertyAssignment that is contained in strict code
        // or if its FunctionBody is strict code(11.1.5).
        self.check_grammar_modifiers(node);
        self.check_variable_like_declaration(node);
        let fn_ = get_containing_function(self.ast, node);
        let mut param_name = "";
        if node.name(self.ast).is_some() && is_identifier(self.ast, node.name(self.ast)) {
            param_name = node.name(self.ast).text(self.ast);
        }
        if has_syntactic_modifier(self.ast, node, ModifierFlags::PARAMETER_PROPERTY_MODIFIER) {
            if self.should_check_erasable_syntax() {
                self.error(
                    node,
                    diag::This_syntax_is_not_allowed_when_erasableSyntaxOnly_is_enabled,
                    args![],
                );
            }
            if !(is_constructor_declaration(self.ast, fn_)
                && node_is_present(self.ast, fn_.body(self.ast)))
            {
                self.error(
                    node,
                    diag::A_parameter_property_is_only_allowed_in_a_constructor_implementation,
                    args![],
                );
            }
            if is_constructor_declaration(self.ast, fn_) && param_name == "constructor" {
                self.error(
                    node.name(self.ast),
                    diag::X_constructor_cannot_be_used_as_a_parameter_property_name,
                    args![],
                );
            }
        }
        if node.initializer(self.ast).is_nil()
            && is_optional_declaration(self.ast, node)
            && is_binding_pattern(self.ast, node.name(self.ast))
            && fn_.body(self.ast).is_some()
        {
            self.error(
                node,
                diag::A_binding_pattern_parameter_cannot_be_optional_in_an_implementation_signature,
                args![],
            );
        }
        if param_name == "this" || param_name == "new" {
            if fn_
                .parameters(self.ast)
                .to_vec()
                .iter()
                .position(|&p| p == node)
                != Some(0)
            {
                self.error(
                    node,
                    diag::A_0_parameter_must_be_the_first_parameter,
                    args![param_name],
                );
            }
            if is_constructor_declaration(self.ast, fn_)
                || is_construct_signature_declaration(self.ast, fn_)
                || is_constructor_type_node(self.ast, fn_)
            {
                self.error(
                    node,
                    diag::A_constructor_cannot_have_a_this_parameter,
                    args![],
                );
            }
            if is_arrow_function(self.ast, fn_) {
                self.error(
                    node,
                    diag::An_arrow_function_cannot_have_a_this_parameter,
                    args![],
                );
            }
            if is_accessor(self.ast, fn_) {
                self.error(
                    node,
                    diag::X_get_and_set_accessors_cannot_declare_this_parameters,
                    args![],
                );
            }
        }
        // Only check rest parameter type if it's not a binding pattern. Since binding patterns are
        // not allowed in a rest parameter, we already have an error from checkGrammarParameterList.
        if has_dot_dot_dot_token(self.ast, node)
            && !is_binding_pattern(self.ast, node.name(self.ast))
        {
            let symbol_type = self.get_type_of_symbol(node.symbol(self.ast));
            let reduced = self.get_reduced_type(symbol_type);
            let any_readonly_array_type = self.any_readonly_array_type;
            if !self.is_type_assignable_to(reduced, any_readonly_array_type) {
                self.error(
                    node,
                    diag::A_rest_parameter_must_be_of_an_array_type,
                    args![],
                );
            }
        }
    }

    // Go: checker/checker.go:2770 checkPropertyDeclaration
    pub fn check_property_declaration(&mut self, node: Node) {
        // Grammar checking
        if !self.check_grammar_modifiers(node) && !self.check_grammar_property(node) {
            self.check_grammar_computed_property_name(node.name(self.ast));
        }
        self.check_variable_like_declaration(node);
        // property signatures already report "initializer not allowed in ambient context" elsewhere
        if has_syntactic_modifier(self.ast, node, ModifierFlags::ABSTRACT)
            && is_property_declaration(self.ast, node)
        {
            if node.initializer(self.ast).is_some() {
                self.error(
                    node,
                    diag::Property_0_cannot_have_an_initializer_because_it_is_marked_abstract,
                    args![declaration_name_to_string(self.ast, node.name(self.ast))],
                );
            }
        }
    }

    // Go: checker/checker.go:2785 checkPropertySignature
    pub fn check_property_signature(&mut self, node: Node) {
        if is_private_identifier(self.ast, node.name(self.ast)) {
            self.error(
                node,
                diag::Private_identifiers_are_not_allowed_outside_class_bodies,
                args![],
            );
        }
        self.check_property_declaration(node);
    }

    // Go: checker/checker.go:2792 checkSignatureDeclaration
    pub fn check_signature_declaration(&mut self, node: Node) {
        // Grammar checking
        match node.kind(self.ast) {
            SyntaxKind::IndexSignature => {
                self.check_grammar_index_signature(node);
            }
            SyntaxKind::FunctionType
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::ConstructorType
            | SyntaxKind::CallSignature
            | SyntaxKind::Constructor
            | SyntaxKind::ConstructSignature => {
                self.check_grammar_function_like_declaration(node);
            }
            _ => {}
        }
        let function_flags = get_function_flags(self.ast, node);
        self.check_type_parameters(node.type_parameters(self.ast));
        self.check_unmatched_js_doc_parameters(node);
        self.check_source_elements(node.parameters(self.ast));
        let return_type_node = node.type_(self.ast);
        if return_type_node.is_some() {
            self.check_source_element(return_type_node);
        }
        if self.no_implicit_any && return_type_node.is_nil() {
            match node.kind(self.ast) {
                SyntaxKind::ConstructSignature => {
                    self.error(
                        node,
                        diag::Construct_signature_which_lacks_return_type_annotation_implicitly_has_an_any_return_type,
                        args![],
                    );
                }
                SyntaxKind::CallSignature => {
                    self.error(
                        node,
                        diag::Call_signature_which_lacks_return_type_annotation_implicitly_has_an_any_return_type,
                        args![],
                    );
                }
                _ => {}
            }
        }
        if return_type_node.is_some() {
            if (function_flags & (FunctionFlags::INVALID | FunctionFlags::GENERATOR))
                == FunctionFlags::GENERATOR
            {
                let return_type = self.get_type_from_type_node(return_type_node);
                if return_type == self.void_type {
                    self.error(
                        return_type_node,
                        diag::A_generator_cannot_have_a_void_type_annotation,
                        args![],
                    );
                } else {
                    self.check_generator_instantiation_assignability_to_return_type(
                        return_type,
                        function_flags,
                        return_type_node,
                    );
                }
            } else if (function_flags & FunctionFlags::ASYNC_GENERATOR) == FunctionFlags::ASYNC {
                self.check_async_function_return_type(node, return_type_node);
            }
        }
        if !is_index_signature_declaration(self.ast, node) {
            self.register_for_unused_identifiers_check(node);
        }
    }

    // Go: checker/checker.go:2851 checkAsyncFunctionReturnType
    // Checks the return type of an async function to ensure it is a compatible
    // Promise implementation.
    //
    // This checks that an async function has a valid Promise-compatible return type.
    // An async function has a valid Promise-compatible return type if the resolved value
    // of the return type has a construct signature that takes in an `initializer` function
    // that in turn supplies a `resolve` function as one of its arguments and results in an
    // object with a callable `then` signature.
    pub fn check_async_function_return_type(&mut self, node: Node, return_type_node: Node) {
        let return_type = self.get_type_from_type_node(return_type_node);
        if self.is_error_type(return_type) {
            return;
        }
        let get_global_promise_type_checked = self.get_global_promise_type_checked.clone();
        let global_promise_type = get_global_promise_type_checked(self);
        if global_promise_type != self.empty_generic_type
            && !self.is_reference_to_type(return_type, global_promise_type)
        {
            // The promise type was not a valid type reference to the global promise type, so we
            // report an error and return the unknown type.
            let awaited = self.get_awaited_type_no_alias(return_type);
            let shown = if awaited.is_some() {
                awaited
            } else {
                self.void_type
            };
            let type_string = self.type_to_string_exported(shown);
            self.error(
                return_type_node,
                diag::The_return_type_of_an_async_function_or_method_must_be_the_global_Promise_T_type_Did_you_mean_to_write_Promise_0,
                args![type_string],
            );
            return;
        }
        self.check_awaited_type(
            return_type,
            false, /*withAlias*/
            node,
            diag::The_return_type_of_an_async_function_must_either_be_a_valid_promise_or_must_not_contain_a_callable_then_member,
        );
    }
}
