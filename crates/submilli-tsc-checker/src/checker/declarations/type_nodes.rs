//! Checks of type nodes, type predicates, type aliases, duplicate members and
//! alias symbols. Resolving a type node to a type is
//! `checker/types/type_nodes.rs`.

use crate::diagnostics::Message;
use crate::prelude::*;

// PORT: Go `core.OrElse(a, b)` for node handles.
pub(crate) fn node_or_else(a: Node, b: Node) -> Node {
    if a.is_some() { a } else { b }
}

// PORT: Go `core.OrElse(a, b)` for symbol handles.
pub(crate) fn symbol_or_else(a: SymbolId, b: SymbolId) -> SymbolId {
    if a.is_some() { a } else { b }
}

// PORT: Go `core.ElementOrNil(slice, i)`.
fn element_or_nil(nodes: &[Node], i: usize) -> Node {
    if i < nodes.len() { nodes[i] } else { Node::NIL }
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:3054 checkTypeReferenceNode
    pub fn check_type_reference_node(&mut self, node: Node) {
        self.check_grammar_type_arguments(node, node.type_argument_list(self.ast));
        if is_type_reference_node(self.ast, node)
            && !node.flags(self.ast).intersects(NodeFlags::JS_DOC)
        {
            let type_arguments = node.type_argument_list(self.ast);
            let type_name = node.type_name(self.ast);
            if !type_arguments.is_nil() && type_name.end(self.ast) != type_arguments.pos(self.ast) {
                // If there was a token between the type name and the type arguments, check if it was a DotToken
                let source_file = get_source_file_of_node(self.ast, node);
                if scan_token_at_position(self.ast, source_file, type_name.end(self.ast))
                    == SyntaxKind::DotToken
                {
                    self.grammar_error_at_pos(
                        node,
                        skip_trivia(
                            &source_file_text(self.ast, source_file),
                            type_name.end(self.ast),
                        ),
                        1,
                        diag::JSDoc_types_can_only_be_used_inside_documentation_comments,
                        args![],
                    );
                }
            }
        }
        self.check_source_elements(node.type_arguments(self.ast));
        if !(is_const_type_reference(self.ast, node)
            && is_assertion_expression(self.ast, node.parent(self.ast)))
        {
            self.check_type_reference_or_import(node);
        }
    }

    // Go: checker/checker.go:3072 checkTypeReferenceOrImport
    pub fn check_type_reference_or_import(&mut self, node: Node) {
        let t = self.get_type_from_type_node(node);
        if !self.is_error_type(t) {
            if node.type_arguments(self.ast).len() != 0 {
                let type_parameters = self.get_type_parameters_for_type_reference_or_import(node);
                if !type_parameters.is_empty() {
                    self.check_type_argument_constraints(node, &type_parameters);
                }
            }
            let symbol = self.get_resolved_symbol_or_nil(node);
            if symbol.is_some() {
                let declarations = self.sym(symbol).declarations.clone();
                let mut some = false;
                for &d in &declarations {
                    if is_type_declaration(self.ast, d) && self.is_deprecated_declaration(d) {
                        some = true;
                        break;
                    }
                }
                if some {
                    let name = self.sym(symbol).name.clone();
                    let suggestion_node = self.get_deprecated_suggestion_node(node);
                    self.add_deprecated_suggestion(
                        suggestion_node,
                        &declarations,
                        self.ast.names.text(&name),
                    );
                }
            }
        }
    }

    // Go: checker/checker.go:3090 checkTypeArgumentConstraints
    pub fn check_type_argument_constraints(
        &mut self,
        node: Node,
        type_parameters: &[TypeId],
    ) -> bool {
        // PORT: Go nil slice `typeArguments` is `None` until first computed.
        let mut type_arguments: Option<Vec<TypeId>> = None;
        let mut mapper = MapperId::NIL;
        let mut result = true;
        for (i, &type_parameter) in type_parameters.iter().enumerate() {
            let constraint = self.get_constraint_of_type_parameter(type_parameter);
            if constraint.is_some() {
                if type_arguments.is_none() {
                    let args = self.get_effective_type_arguments(node, type_parameters);
                    mapper = self.new_type_mapper(type_parameters, &args);
                    type_arguments = Some(args);
                }
                // Go short-circuits: `result = result && check(...)`.
                if result {
                    let type_argument = type_arguments.as_ref().unwrap()[i];
                    let instantiated = self.instantiate_type(constraint, mapper);
                    let error_node = element_or_nil(&node.type_arguments(self.ast).to_vec(), i);
                    result = self.check_type_assignable_to(
                        type_argument,
                        instantiated,
                        error_node,
                        Some(diag::Type_0_does_not_satisfy_the_constraint_1),
                    );
                }
            }
        }
        result
    }

    // Go: checker/checker.go:3107 getDeprecatedSuggestionNode
    pub fn get_deprecated_suggestion_node(&mut self, node: Node) -> Node {
        let node = skip_parentheses(self.ast, node);
        match node.kind(self.ast) {
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                return self.get_deprecated_suggestion_node(node.expression(self.ast));
            }
            SyntaxKind::TaggedTemplateExpression => {
                return self.get_deprecated_suggestion_node(node.tag(self.ast));
            }
            SyntaxKind::ElementAccessExpression => {
                return node.argument_expression(self.ast);
            }
            SyntaxKind::PropertyAccessExpression => {
                return node.name(self.ast);
            }
            SyntaxKind::TypeReference => {
                let type_name = node.type_name(self.ast);
                if is_qualified_name(self.ast, type_name) {
                    return type_name.right(self.ast);
                }
            }
            _ => {}
        }
        node
    }

    // Go: checker/checker.go:3129 checkTypePredicate
    pub fn check_type_predicate(&mut self, node: Node) {
        // Always check the predicate's type so nested type errors are reported even when the
        // predicate is in an invalid position, keeping diagnostics stable.
        self.check_source_element(node.type_(self.ast));
        let parent = self.get_type_predicate_parent(node);
        if parent.is_nil() {
            // The parent must not be valid.
            self.error(node, diag::A_type_predicate_is_only_allowed_in_return_type_position_for_functions_and_methods, args![]);
            return;
        }
        let signature = self.get_signature_from_declaration(parent);
        let type_predicate = self.get_type_predicate_of_signature(signature);
        if type_predicate.is_nil() {
            return;
        }
        let parameter_name = node.parameter_name(self.ast);
        let pred_kind = self.pred(type_predicate).kind;
        if pred_kind != TypePredicateKind::THIS && pred_kind != TypePredicateKind::ASSERTS_THIS {
            let parameter_index = self.pred(type_predicate).parameter_index;
            if parameter_index >= 0 {
                if self.signature_has_rest_parameter(signature)
                    && parameter_index as i32 == self.sig(signature).parameters.len() as i32 - 1
                {
                    self.error(
                        parameter_name,
                        diag::A_type_predicate_cannot_reference_a_rest_parameter,
                        args![],
                    );
                } else {
                    let pred_type = self.pred(type_predicate).t;
                    if pred_type.is_some() {
                        let mut diags: Vec<Diagnostic> = Vec::new();
                        let param = self.sig(signature).parameters[parameter_index as usize];
                        let param_type = self.get_type_of_symbol(param);
                        if !self.check_type_assignable_to_ex(
                            pred_type,
                            param_type,
                            node.type_(self.ast),
                            None, /*headMessage*/
                            Some(&mut diags),
                        ) {
                            self.add_diagnostic(new_diagnostic_chain(
                                Some(diags[0].clone()),
                                diag::A_type_predicate_s_type_must_be_assignable_to_its_parameter_s_type,
                                args![],
                            ));
                        }
                    }
                }
            } else if parameter_name.is_some() {
                let mut has_reported_error = false;
                let predicate_parameter_name = self.pred(type_predicate).parameter_name.clone();
                for param in parent.parameters(self.ast) {
                    let name = param.name(self.ast);
                    if is_binding_pattern(self.ast, name)
                        && self.check_if_type_predicate_variable_is_declared_in_binding_pattern(
                            name,
                            parameter_name,
                            &predicate_parameter_name,
                        )
                    {
                        has_reported_error = true;
                        break;
                    }
                }
                if !has_reported_error {
                    self.error(
                        parameter_name,
                        diag::Cannot_find_parameter_0,
                        args![predicate_parameter_name],
                    );
                }
            }
        }
    }

    // Go: checker/checker.go:3173 getTypePredicateParent
    pub fn get_type_predicate_parent(&self, node: Node) -> Node {
        let parent = node.parent(self.ast);
        match parent.kind(self.ast) {
            SyntaxKind::ArrowFunction
            | SyntaxKind::CallSignature
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::FunctionExpression
            | SyntaxKind::FunctionType
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::MethodSignature => {
                if node == parent.type_(self.ast) {
                    return parent;
                }
            }
            _ => {}
        }
        Node::NIL
    }

    // Go: checker/checker.go:3185 checkIfTypePredicateVariableIsDeclaredInBindingPattern
    pub fn check_if_type_predicate_variable_is_declared_in_binding_pattern(
        &mut self,
        pattern: Node,
        predicate_variable_node: Node,
        predicate_variable_name: &str,
    ) -> bool {
        for element in pattern.elements(self.ast) {
            let name = element.name(self.ast);
            if name.is_nil() {
                continue;
            }
            if is_identifier(self.ast, name) && name.text(self.ast) == predicate_variable_name {
                self.error(
                    predicate_variable_node,
                    diag::A_type_predicate_cannot_reference_element_0_in_a_binding_pattern,
                    args![predicate_variable_name],
                );
                return true;
            }
            if is_array_binding_pattern(self.ast, name) || is_object_binding_pattern(self.ast, name)
            {
                if self.check_if_type_predicate_variable_is_declared_in_binding_pattern(
                    name,
                    predicate_variable_node,
                    predicate_variable_name,
                ) {
                    return true;
                }
            }
        }
        false
    }

    // Go: checker/checker.go:3204 checkTypeQuery
    pub fn check_type_query(&mut self, node: Node) {
        self.get_type_from_type_query_node(node);
    }

    // Go: checker/checker.go:3208 checkTypeLiteral
    pub fn check_type_literal(&mut self, node: Node) {
        self.check_source_elements(node.members(self.ast));
        let t = self.get_type_from_type_literal_or_function_or_constructor_type_node(node);
        let symbol = self.ty(t).symbol;
        self.check_index_constraints(t, symbol, false /*isStaticIndex*/);
        self.check_type_for_duplicate_index_signatures(node);
        self.check_object_type_for_duplicate_declarations(node, false /*checkPrivateNames*/);
    }

    // Go: checker/checker.go:3216 checkObjectTypeForDuplicateDeclarations
    pub fn check_object_type_for_duplicate_declarations(
        &mut self,
        node: Node,
        check_private_names: bool,
    ) {
        // PORT: Go nil maps are `None` until first written.
        let mut instance_names: Option<FxHashMap<String, i32>> = None;
        let mut static_names: Option<FxHashMap<String, i32>> = None;
        let mut private_names: Option<FxHashMap<String, i32>> = None;
        let node_in_ambient_context = node.flags(self.ast).intersects(NodeFlags::AMBIENT);
        // PORT: Go closure `checkPropertyOrAccessor` captures `c`, `node` and the
        // two name maps; here they are passed explicitly.
        fn check_property_or_accessor(
            c: &mut Checker,
            node: Node,
            instance_names: &mut Option<FxHashMap<String, i32>>,
            static_names: &mut Option<FxHashMap<String, i32>>,
            symbol: SymbolId,
            kind: i32,
            is_static: bool,
        ) {
            if c.sym(symbol).declarations.len() > 1 {
                let names = if is_static {
                    static_names.get_or_insert_with(FxHashMap::default)
                } else {
                    instance_names.get_or_insert_with(FxHashMap::default)
                };
                let symbol_name = c.ast.names.text(&c.sym(symbol).name).to_string();
                let state = names.get(&symbol_name).copied().unwrap_or(0);
                if state == 0 {
                    // On first occurrence just record the kind
                    names.insert(symbol_name, kind);
                } else if state == 1 || state == 2 && kind != 2 {
                    // Error on second property or combination of property and accessor
                    c.report_duplicate_member_errors(
                        node,
                        &symbol_name,
                        true,
                        is_static,
                        diag::Duplicate_identifier_0,
                    );
                    // Record that errors have been reported
                    names.insert(symbol_name, 3);
                }
            }
        }
        for member in node.members(self.ast) {
            if is_constructor_declaration(self.ast, member) {
                for param in member.parameters(self.ast) {
                    if is_parameter_property_declaration(self.ast, param, member)
                        && !is_binding_pattern(self.ast, param.name(self.ast))
                    {
                        let param_symbol = self.get_symbol_of_declaration(param);
                        check_property_or_accessor(
                            self,
                            node,
                            &mut instance_names,
                            &mut static_names,
                            param_symbol,
                            1,
                            false, /*isStatic*/
                        );
                    }
                }
            } else {
                let symbol = self.get_symbol_of_declaration(member);
                let is_static_member = has_static_modifier(self.ast, member);
                // In non-ambient contexts, check that static members are not named 'prototype'.
                if !node_in_ambient_context
                    && is_static_member
                    && symbol.is_some()
                    && self.sym(symbol).name == Name::PROTOTYPE
                {
                    let symbol_name = self.ast.names.text(&self.sym(symbol).name).to_string();
                    let node_symbol = self.get_symbol_of_declaration(node);
                    let node_symbol_string = self.symbol_to_string(node_symbol);
                    self.error(
                        member.name(self.ast),
                        diag::Static_property_0_conflicts_with_built_in_property_Function_0_of_constructor_function_1,
                        args![symbol_name, node_symbol_string],
                    );
                }
                // Check that this object type declaration doesn't contain multiple declarations of the same property,
                // or accessor and property declarations with the same name.
                if is_property_declaration(self.ast, member)
                    && !has_accessor_modifier(self.ast, member)
                    || is_property_signature_declaration(self.ast, member)
                {
                    check_property_or_accessor(
                        self,
                        node,
                        &mut instance_names,
                        &mut static_names,
                        symbol,
                        1,
                        is_static_member,
                    );
                } else if is_accessor(self.ast, member)
                    || is_property_declaration(self.ast, member)
                        && has_accessor_modifier(self.ast, member)
                {
                    check_property_or_accessor(
                        self,
                        node,
                        &mut instance_names,
                        &mut static_names,
                        symbol,
                        2,
                        is_static_member,
                    );
                }
                // Check that each private identifier is used only for instance members or only for static members. It is an
                // error for an instance and a static member to have the same private identifier.
                if check_private_names
                    && member.name(self.ast).is_some()
                    && is_private_identifier(self.ast, member.name(self.ast))
                {
                    let symbol_name = self.ast.names.text(&self.sym(symbol).name).to_string();
                    let mut flags = private_names
                        .as_ref()
                        .and_then(|m| m.get(&symbol_name).copied())
                        .unwrap_or(0);
                    if flags != 3 {
                        flags |= if is_static(self.ast, member) { 2 } else { 1 };
                        private_names
                            .get_or_insert_with(FxHashMap::default)
                            .insert(symbol_name.clone(), flags);
                        if flags == 3 {
                            self.report_duplicate_member_errors(
                                node,
                                &symbol_name,
                                false,
                                false,
                                diag::Duplicate_identifier_0_Static_and_instance_elements_cannot_share_the_same_private_name,
                            );
                        }
                    }
                }
            }
        }
    }

    // Go: checker/checker.go:3287 reportDuplicateMemberErrors
    pub fn report_duplicate_member_errors(
        &mut self,
        node: Node,
        name: &str,
        check_static: bool,
        is_static_: bool,
        message: &'static Message,
    ) {
        for member in node.members(self.ast) {
            if is_constructor_declaration(self.ast, member) {
                for param in member.parameters(self.ast) {
                    if is_parameter_property_declaration(self.ast, param, member)
                        && !is_binding_pattern(self.ast, param.name(self.ast))
                    {
                        let symbol = self.get_symbol_of_declaration(param);
                        if self.ast.names.text(&self.sym(symbol).name) == name {
                            let symbol_string = self.symbol_to_string(symbol);
                            self.error(param.name(self.ast), message, args![symbol_string]);
                        }
                    }
                }
            } else {
                let symbol = self.get_symbol_of_declaration(member);
                if symbol.is_some()
                    && self.ast.names.text(&self.sym(symbol).name) == name
                    && (!check_static || is_static_ == is_static(self.ast, member))
                {
                    let symbol_string = self.symbol_to_string(symbol);
                    self.error(member.name(self.ast), message, args![symbol_string]);
                }
            }
        }
    }

    // Go: checker/checker.go:3303 checkArrayType
    pub fn check_array_type(&mut self, node: Node) {
        self.check_source_element(node.element_type(self.ast));
    }

    // Go: checker/checker.go:3307 checkTupleType
    pub fn check_tuple_type(&mut self, node: Node) {
        let mut seen_optional_element = false;
        let mut seen_rest_element = false;
        let elements = node.elements(self.ast);
        for e in elements {
            let mut flags = self.get_tuple_element_flags(e);
            if flags.intersects(ElementFlags::VARIADIC) {
                let t = self.get_type_from_type_node(e.type_(self.ast));
                if !self.is_array_like_type(t) {
                    self.error(e, diag::A_rest_element_type_must_be_an_array_type, args![]);
                    break;
                }
                // PORT: Go `t.TargetTupleType().combinedFlags` reads the tuple
                // data of the reference target; spelled out through the arena.
                let is_rest_tuple = self.is_tuple_type(t) && {
                    let target = self.ty(t).target();
                    self.ty(target)
                        .as_tuple_type()
                        .combined_flags
                        .intersects(ElementFlags::REST)
                };
                if self.is_array_type(t) || is_rest_tuple {
                    flags |= ElementFlags::REST;
                }
            }
            if flags.intersects(ElementFlags::REST) {
                if seen_rest_element {
                    self.grammar_error_on_node(
                        e,
                        diag::A_rest_element_cannot_follow_another_rest_element,
                        args![],
                    );
                    break;
                }
                seen_rest_element = true;
            } else if flags.intersects(ElementFlags::OPTIONAL) {
                if seen_rest_element {
                    self.grammar_error_on_node(
                        e,
                        diag::An_optional_element_cannot_follow_a_rest_element,
                        args![],
                    );
                    break;
                }
                seen_optional_element = true;
            } else if flags.intersects(ElementFlags::REQUIRED) && seen_optional_element {
                self.grammar_error_on_node(
                    e,
                    diag::A_required_element_cannot_follow_an_optional_element,
                    args![],
                );
                break;
            }
        }
        self.check_source_elements(elements);
        self.get_type_from_type_node(node);
    }

    // Go: checker/checker.go:3344 checkUnionOrIntersectionType
    pub fn check_union_or_intersection_type(&mut self, node: Node) {
        node.for_each_child(self.ast, &mut |child: Node| {
            self.check_source_element(child)
        });
        self.get_type_from_type_node(node);
    }

    // Go: checker/checker.go:3349 checkThisType
    pub fn check_this_type(&mut self, node: Node) {
        self.get_type_from_this_type_node(node);
    }

    // Go: checker/checker.go:3353 checkTypeOperator
    pub fn check_type_operator(&mut self, node: Node) {
        self.check_grammar_type_operator_node(node);
        self.check_source_element(node.type_(self.ast));
    }

    // Go: checker/checker.go:3358 checkConditionalType
    pub fn check_conditional_type(&mut self, node: Node) {
        node.for_each_child(self.ast, &mut |child: Node| {
            self.check_source_element(child)
        });
    }

    // Go: checker/checker.go:3362 checkInferType
    pub fn check_infer_type(&mut self, node: Node) {
        if find_ancestor(self.ast, node, |n: Node| {
            n.parent(self.ast).is_some()
                && n.parent(self.ast).kind(self.ast) == SyntaxKind::ConditionalType
                && n.parent(self.ast).extends_type(self.ast) == n
        })
        .is_nil()
        {
            self.grammar_error_on_node(
                node,
                diag::X_infer_declarations_are_only_permitted_in_the_extends_clause_of_a_conditional_type,
                args![],
            );
        }
        let type_parameter_declaration_node = node.type_parameter(self.ast);
        self.check_source_element(type_parameter_declaration_node);
        let symbol = self.get_symbol_of_declaration(type_parameter_declaration_node);
        if self.sym(symbol).declarations.len() > 1 {
            if !self.declared_type_links.get(symbol).type_parameters_checked {
                self.declared_type_links.get(symbol).type_parameters_checked = true;
                let type_parameter = self.get_declared_type_of_type_parameter(symbol);
                let declarations = self.get_declarations_of_kind(symbol, SyntaxKind::TypeParameter);
                if !self.are_type_parameters_identical(
                    &declarations,
                    &[type_parameter],
                    &mut |decl: Node| vec![decl],
                ) {
                    // Report an error on every conflicting declaration.
                    let name = self.symbol_to_string(symbol);
                    for &declaration in &declarations {
                        self.error(
                            declaration.name(self.ast),
                            diag::All_declarations_of_0_must_have_identical_constraints,
                            args![name],
                        );
                    }
                }
            }
        }
        self.register_for_unused_identifiers_check(node);
    }

    // Go: checker/checker.go:3389 checkTemplateLiteralType
    pub fn check_template_literal_type(&mut self, node: Node) {
        for span in node.template_spans(self.ast).nodes(self.ast) {
            self.check_source_element(span.type_(self.ast));
            let t = self.get_type_from_type_node(span.type_(self.ast));
            let template_constraint_type = self.template_constraint_type;
            self.check_type_assignable_to(t, template_constraint_type, span.type_(self.ast), None);
        }
        self.get_type_from_type_node(node);
    }

    // Go: checker/checker.go:3398 checkImportType
    pub fn check_import_type(&mut self, node: Node) {
        self.check_source_element(node.argument(self.ast));
        let attributes = node.attributes(self.ast);
        if attributes.is_some() {
            let import_attributes = attributes;
            self.check_grammar_import_attribute_values(import_attributes);
            self.get_resolution_mode_override(import_attributes, true /*reportErrors*/);
        }
        self.check_type_reference_or_import(node);
        self.check_import_attributes(node);
    }

    // Go: checker/checker.go:3409 getResolutionModeOverride
    // PORT: Go passes `c.grammarErrorOnNode` as the callback, or nil.
    pub fn get_resolution_mode_override(
        &mut self,
        node: Node,
        report_errors: bool,
    ) -> ResolutionMode {
        let (mode, _) = if report_errors {
            node.get_resolution_mode_override(
                self.ast,
                Some(
                    &mut |n: Node, message: &'static Message, args: Vec<String>| -> bool {
                        self.grammar_error_on_node(n, message, args)
                    },
                ),
            )
        } else {
            node.get_resolution_mode_override(self.ast, None)
        };
        mode
    }

    // Go: checker/checker.go:3418 checkNamedTupleMember
    pub fn check_named_tuple_member(&mut self, node: Node) {
        let member_type = node.type_(self.ast);
        if node.dot_dot_dot_token(self.ast).is_some() && node.question_token(self.ast).is_some() {
            self.grammar_error_on_node(
                node,
                diag::A_tuple_member_cannot_be_both_optional_and_rest,
                args![],
            );
        }
        if member_type.kind(self.ast) == SyntaxKind::OptionalType {
            self.grammar_error_on_node(
                member_type,
                diag::A_labeled_tuple_element_is_declared_as_optional_with_a_question_mark_after_the_name_and_before_the_colon_rather_than_after_the_type,
                args![],
            );
        }
        if member_type.kind(self.ast) == SyntaxKind::RestType {
            self.grammar_error_on_node(
                member_type,
                diag::A_labeled_tuple_element_is_declared_as_rest_with_a_before_the_name_rather_than_before_the_type,
                args![],
            );
        }
        self.check_source_element(node.type_(self.ast));
        self.get_type_from_type_node(node);
    }

    // Go: checker/checker.go:3433 checkIndexedAccessType
    pub fn check_indexed_access_type(&mut self, node: Node) {
        node.for_each_child(self.ast, &mut |child: Node| {
            self.check_source_element(child)
        });
        let t = self.get_type_from_indexed_access_type_node(node);
        self.check_indexed_access_index_type(t, node);
    }

    // Go: checker/checker.go:3438 checkMappedType
    pub fn check_mapped_type(&mut self, node: Node) {
        self.check_grammar_mapped_type(node);
        self.check_source_element(node.type_parameter(self.ast));
        self.check_source_element(node.name_type(self.ast));
        self.check_source_element(node.type_(self.ast));
        if node.type_(self.ast).is_nil() {
            let any_type = self.any_type;
            self.report_implicit_any(node, any_type, WideningKind::NORMAL);
        }
        let t = self.get_type_from_mapped_type_node(node);
        let name_type = self.get_name_type_from_mapped_type(t);
        let string_number_symbol_type = self.string_number_symbol_type;
        if name_type.is_some() {
            self.check_type_assignable_to(
                name_type,
                string_number_symbol_type,
                node.name_type(self.ast),
                None,
            );
        } else {
            let constraint_type = self.get_constraint_type_from_mapped_type(t);
            self.check_type_assignable_to(
                constraint_type,
                string_number_symbol_type,
                node.type_parameter(self.ast).constraint(self.ast),
                None,
            );
        }
    }
    // Go: checker/checker.go:6933 checkAliasSymbol
    pub fn check_alias_symbol(&mut self, node: Node) {
        let mut symbol = self.get_symbol_of_declaration(node);
        let target = self.resolve_alias(symbol);
        if target == self.unknown_symbol {
            return;
        }
        // For external modules, `symbol` represents the local symbol for an alias.
        // This local symbol will merge any other local declarations (excluding other aliases)
        // and symbol.flags will contains combined representation for all merged declaration.
        // Based on symbol.flags we can compute a set of excluded meanings (meaning that resolved alias should not have,
        // otherwise it will conflict with some local declaration). Note that in addition to normal flags we include matching SymbolFlags.Export*
        // in order to prevent collisions with declarations that were exported from the current module (they still contribute to local names).
        let export_symbol = self.sym(symbol).export_symbol;
        symbol = self.get_merged_symbol(if export_symbol.is_some() {
            export_symbol
        } else {
            symbol
        });
        let target_flags = self.get_symbol_flags(target);
        let symbol_flags = self.sym(symbol).flags;
        let excluded_meanings =
            (if symbol_flags.intersects(SymbolFlags::VALUE | SymbolFlags::EXPORT_VALUE) {
                SymbolFlags::VALUE
            } else {
                SymbolFlags::NONE
            }) | (if symbol_flags.intersects(SymbolFlags::TYPE) {
                SymbolFlags::TYPE
            } else {
                SymbolFlags::NONE
            }) | (if symbol_flags.intersects(SymbolFlags::NAMESPACE) {
                SymbolFlags::NAMESPACE
            } else {
                SymbolFlags::NONE
            });
        if target_flags.intersects(excluded_meanings) {
            let message = if is_export_specifier(self.ast, node) {
                diag::Export_declaration_conflicts_with_exported_declaration_of_0
            } else {
                diag::Import_declaration_conflicts_with_local_declaration_of_0
            };
            let symbol_string = self.symbol_to_string(symbol);
            self.error(node, message, args![symbol_string]);
        } else if !is_export_specifier(self.ast, node) {
            // Look at 'compilerOptions.isolatedModules' and not 'getIsolatedModules(...)' (which considers 'verbatimModuleSyntax')
            // here because 'verbatimModuleSyntax' will already have an error for importing a type without 'import type'.
            let appears_valuey_to_transpiler = self.compiler_options.isolated_modules.is_true()
                && find_ancestor(self.ast, node, |n| {
                    is_type_only_import_or_export_declaration(self.ast, n)
                })
                .is_nil();
            if appears_valuey_to_transpiler
                && symbol_flags.intersects(SymbolFlags::VALUE | SymbolFlags::EXPORT_VALUE)
            {
                let symbol_string = self.symbol_to_string(symbol);
                let flag_name = self.get_isolated_modules_like_flag_name();
                self.error(
                    node,
                    diag::Import_0_conflicts_with_local_value_so_must_be_declared_with_a_type_only_import_when_isolatedModules_is_enabled,
                    args![symbol_string, flag_name],
                );
            }
        }
        if self.compiler_options.get_isolated_modules()
            && !is_type_only_import_or_export_declaration(self.ast, node)
            && !node.flags(self.ast).intersects(NodeFlags::AMBIENT)
        {
            let type_only_alias = self.get_type_only_alias_declaration(symbol);
            let is_type = !target_flags.intersects(SymbolFlags::VALUE);
            if is_type || type_only_alias.is_some() {
                match node.kind(self.ast) {
                    SyntaxKind::ImportClause
                    | SyntaxKind::ImportSpecifier
                    | SyntaxKind::ImportEqualsDeclaration => {
                        if self.compiler_options.verbatim_module_syntax.is_true() {
                            debug_assert!(
                                node.name(self.ast).is_some(),
                                "An ImportClause with a symbol should have a name"
                            );
                            let message: &'static crate::diagnostics::Message = if self
                                .compiler_options
                                .verbatim_module_syntax
                                .is_true()
                                && is_internal_module_import_equals_declaration(self.ast, node)
                            {
                                diag::An_import_alias_cannot_resolve_to_a_type_or_type_only_declaration_when_verbatimModuleSyntax_is_enabled
                            } else if is_type {
                                diag::X_0_is_a_type_and_must_be_imported_using_a_type_only_import_when_verbatimModuleSyntax_is_enabled
                            } else {
                                diag::X_0_resolves_to_a_type_only_declaration_and_must_be_imported_using_a_type_only_import_when_verbatimModuleSyntax_is_enabled
                            };
                            let name = node
                                .property_name_or_name(self.ast)
                                .text(self.ast)
                                .to_string();
                            // PORT: Go adds related info to the diagnostic returned by
                            // `c.error`. Build, annotate, then add (same steps as `c.error`).
                            let diagnostic =
                                new_diagnostic_for_node(self.ast, node, message, args![name]);
                            let diagnostic = self.add_type_only_declaration_related_info(
                                diagnostic,
                                if is_type { Node::NIL } else { type_only_alias },
                                &name,
                            );
                            self.add_diagnostic(diagnostic);
                        }
                        if is_type
                            && node.kind(self.ast) == SyntaxKind::ImportEqualsDeclaration
                            && has_modifier(self.ast, node, ModifierFlags::EXPORT)
                        {
                            let flag_name = self.get_isolated_modules_like_flag_name();
                            self.error(
                                node,
                                diag::Cannot_use_export_import_on_a_type_or_type_only_namespace_when_0_is_enabled,
                                args![flag_name],
                            );
                        }
                    }
                    SyntaxKind::ExportSpecifier => {
                        // Don't allow re-exporting an export that will be elided when `--isolatedModules` is set.
                        // The exception is that `import type { A } from './a'; export { A }` is allowed
                        // because single-file analysis can determine that the export should be dropped.
                        // PORT: Go `ast.GetSourceFileOfNode(nil)` returns nil.
                        let type_only_alias_file = if type_only_alias.is_some() {
                            get_source_file_of_node(self.ast, type_only_alias)
                        } else {
                            Node::NIL
                        };
                        if self.compiler_options.verbatim_module_syntax.is_true()
                            || type_only_alias_file != get_source_file_of_node(self.ast, node)
                        {
                            let name = node
                                .property_name_or_name(self.ast)
                                .text(self.ast)
                                .to_string();
                            let flag_name = self.get_isolated_modules_like_flag_name();
                            // PORT: build, annotate, then add (same steps as `c.error`).
                            let diagnostic = if is_type {
                                new_diagnostic_for_node(self.ast,
                                    node,
                                    diag::Re_exporting_a_type_when_0_is_enabled_requires_using_export_type,
                                    args![flag_name],
                                )
                            } else {
                                new_diagnostic_for_node(self.ast,
                                    node,
                                    diag::X_0_resolves_to_a_type_only_declaration_and_must_be_re_exported_using_a_type_only_re_export_when_1_is_enabled,
                                    args![name, flag_name],
                                )
                            };
                            let diagnostic = self.add_type_only_declaration_related_info(
                                diagnostic,
                                if is_type { Node::NIL } else { type_only_alias },
                                &name,
                            );
                            self.add_diagnostic(diagnostic);
                        }
                    }
                    _ => {}
                }
            }
            if self.compiler_options.verbatim_module_syntax.is_true()
                && !is_import_equals_declaration(self.ast, node)
                && get_emit_module_format_of_file(
                    self.program,
                    get_source_file_of_node(self.ast, node),
                ) == ModuleKind::COMMON_JS
            {
                self.error(
                    node,
                    get_verbatim_module_syntax_error_message(self.ast, node),
                    args![],
                );
            }
            if self.compiler_options.verbatim_module_syntax.is_true()
                && !is_type_only_import_or_export_declaration(self.ast, node)
                && !node.flags(self.ast).intersects(NodeFlags::AMBIENT)
                && target_flags.intersects(SymbolFlags::CONST_ENUM)
            {
                let const_enum_declaration = self.sym(target).value_declaration;
                if const_enum_declaration.is_some()
                    && const_enum_declaration
                        .flags(self.ast)
                        .intersects(NodeFlags::AMBIENT)
                {
                    // PORT: Go does not report a const enum of the output of a
                    // project reference that preserves const enums
                    // (`GetProjectReferenceFromOutputDts`); DEL-012 deleted
                    // project references.
                    let flag_name = self.get_isolated_modules_like_flag_name();
                    self.error(
                        node,
                        diag::Cannot_access_ambient_const_enums_when_0_is_enabled,
                        args![flag_name],
                    );
                }
            }
        }
        if is_import_specifier(self.ast, node) {
            let target_symbol = self.resolve_alias_with_deprecation_check(symbol, node);
            // PORT: Go checks `targetSymbol.Declarations != nil`; an empty slice here.
            if self.is_deprecated_symbol(target_symbol)
                && !self.sym(target_symbol).declarations.is_empty()
            {
                let declarations = self.sym(target_symbol).declarations.clone();
                let name = self.sym(target_symbol).name.clone();
                self.add_deprecated_suggestion(node, &declarations, self.ast.names.text(&name));
            }
        }
    }

    // Go: checker/checker.go:7063 areDeclarationFlagsIdentical
    pub fn are_declaration_flags_identical(&self, left: Node, right: Node) -> bool {
        if is_parameter_declaration(self.ast, left) && is_variable_declaration(self.ast, right)
            || is_variable_declaration(self.ast, left) && is_parameter_declaration(self.ast, right)
        {
            // Differences in optionality between parameters and variables are allowed.
            return true;
        }
        if is_optional_declaration(self.ast, left) != is_optional_declaration(self.ast, right) {
            return false;
        }
        let interesting_flags = ModifierFlags::PRIVATE
            | ModifierFlags::PROTECTED
            | ModifierFlags::ASYNC
            | ModifierFlags::ABSTRACT
            | ModifierFlags::READONLY
            | ModifierFlags::STATIC;
        get_selected_modifier_flags(self.ast, left, interesting_flags)
            == get_selected_modifier_flags(self.ast, right, interesting_flags)
    }

    // Go: checker/checker.go:7075 checkTypeAliasDeclaration
    pub fn check_type_alias_declaration(&mut self, node: Node) {
        // Grammar checking
        self.check_grammar_modifiers(node);
        self.check_type_name_is_reserved(node.name(self.ast), diag::Type_alias_name_cannot_be_0);
        if !self.container_allows_block_scoped_variable(node.parent(self.ast)) {
            self.grammar_error_on_node(
                node,
                diag::X_0_declarations_can_only_be_declared_inside_a_block,
                args!["type"],
            );
        }
        self.check_exports_on_merged_declarations(node);

        let type_node = node.type_(self.ast);
        let type_parameters = node.type_parameters(self.ast);
        self.check_type_parameters(type_parameters);
        if type_node.is_some() && type_node.kind(self.ast) == SyntaxKind::IntrinsicKeyword {
            let name_text = node.name(self.ast).text(self.ast);
            if !(type_parameters.is_empty() && name_text == "BuiltinIteratorReturn"
                || type_parameters.len() == 1
                    && INTRINSIC_TYPE_KINDS
                        .get(name_text)
                        .copied()
                        .unwrap_or(IntrinsicTypeKind::UNKNOWN)
                        != IntrinsicTypeKind::UNKNOWN)
            {
                self.error(
                    type_node,
                    diag::The_intrinsic_keyword_can_only_be_used_to_declare_compiler_provided_intrinsic_types,
                    args![],
                );
            }
            // The `intrinsic` keyword is a leaf type node with no child nodes to check,
            // so skipping the checkSourceElement below visits nothing.
            return;
        }
        self.check_source_element(type_node);
        self.register_for_unused_identifiers_check(node);
    }

    // Go: checker/checker.go:7100 checkTypeNameIsReserved
    pub fn check_type_name_is_reserved(
        &mut self,
        name: Node,
        message: &'static crate::diagnostics::Message,
    ) {
        // TS 1.0 spec (April 2014): 3.6.1
        // The predefined type keywords are reserved and cannot be used as names of user defined types.
        match name.text(self.ast) {
            "any" | "unknown" | "never" | "number" | "bigint" | "boolean" | "string" | "symbol"
            | "void" | "object" | "undefined" => {
                self.error(name, message, args![name.text(self.ast)]);
            }
            _ => {}
        }
    }

    // Go: checker/checker.go:7109 checkExportsOnMergedDeclarations
    pub fn check_exports_on_merged_declarations(&mut self, node: Node) {
        // If localSymbol is defined on node then node itself is exported - check is required.
        let mut symbol = node.local_symbol(self.ast);
        if symbol.is_nil() {
            // Local symbol is undefined => this declaration is non-exported.
            // However, symbol might contain other declarations that are exported.
            symbol = self.get_symbol_of_declaration(node);
            if self.sym(symbol).export_symbol.is_nil() {
                // This is a pure local symbol (all declarations are non-exported) - no need to check anything.
                return;
            }
        }
        // ts#64566 (Go N' checker.go:7125): run the check once per merged
        // symbol, on whichever declaration is checked first.
        if self.sym(symbol).declarations.len() < 2 || !self.merged_exports_checked.insert(symbol) {
            return;
        }
        let mut exported_declaration_spaces = DeclarationSpaces::NONE;
        let mut non_exported_declaration_spaces = DeclarationSpaces::NONE;
        let mut default_exported_declaration_spaces = DeclarationSpaces::NONE;
        let declarations = self.sym(symbol).declarations.clone();
        for &d in &declarations {
            let declaration_spaces = self.get_declaration_spaces(d);
            let effective_declaration_flags = self
                .get_effective_declaration_flags(d, ModifierFlags::EXPORT | ModifierFlags::DEFAULT);
            if effective_declaration_flags.intersects(ModifierFlags::EXPORT) {
                if effective_declaration_flags.intersects(ModifierFlags::DEFAULT) {
                    default_exported_declaration_spaces = DeclarationSpaces(
                        default_exported_declaration_spaces.0 | declaration_spaces.0,
                    );
                } else {
                    exported_declaration_spaces =
                        DeclarationSpaces(exported_declaration_spaces.0 | declaration_spaces.0);
                }
            } else {
                non_exported_declaration_spaces =
                    DeclarationSpaces(non_exported_declaration_spaces.0 | declaration_spaces.0);
            }
        }
        // Spaces for anything not declared a 'default export'.
        let non_default_exported_declaration_spaces =
            exported_declaration_spaces.0 | non_exported_declaration_spaces.0;
        let common_declaration_spaces_for_exports_and_locals =
            exported_declaration_spaces.0 & non_exported_declaration_spaces.0;
        let common_declaration_spaces_for_default_and_non_default =
            default_exported_declaration_spaces.0 & non_default_exported_declaration_spaces;
        if common_declaration_spaces_for_exports_and_locals != 0
            || common_declaration_spaces_for_default_and_non_default != 0
        {
            // declaration spaces for exported and non-exported declarations intersect
            for &d in &declarations {
                let declaration_spaces = self.get_declaration_spaces(d);
                let name = get_name_of_declaration(self.ast, d);
                // Only error on the declarations that contributed to the intersecting spaces.
                if declaration_spaces.0 & common_declaration_spaces_for_default_and_non_default != 0
                {
                    self.error(
                        name,
                        diag::Merged_declaration_0_cannot_include_a_default_export_declaration_Consider_adding_a_separate_export_default_0_declaration_instead,
                        args![declaration_name_to_string(self.ast, name)],
                    );
                } else if declaration_spaces.0 & common_declaration_spaces_for_exports_and_locals
                    != 0
                {
                    self.error(
                        name,
                        diag::Individual_declarations_in_merged_declaration_0_must_be_all_exported_or_all_local,
                        args![declaration_name_to_string(self.ast, name)],
                    );
                }
            }
        }
    }

    // Go: checker/checker.go:7159 getDeclarationSpaces
    // PORT: Go calls itself for the declarations of an alias' target, without
    // an end where they hold the alias: the variable of `import source a`
    // takes the declarations of its alias. Here each declaration is read
    // once, in Go's order; one read before adds nothing.
    pub fn get_declaration_spaces(&mut self, node: Node) -> DeclarationSpaces {
        let mut result = DeclarationSpaces::NONE;
        let mut seen: FxHashSet<Node> = FxHashSet::default();
        let mut pending = vec![node];
        while let Some(declaration) = pending.pop() {
            if !seen.insert(declaration) {
                continue;
            }
            match self.get_own_declaration_spaces(declaration) {
                Some(spaces) => result = DeclarationSpaces(result.0 | spaces.0),
                None => {
                    let s = self.get_symbol_of_declaration(declaration);
                    let target = self.resolve_alias(s);
                    pending.extend(self.sym(target).declarations.iter().rev());
                }
            }
        }
        result
    }

    /// The spaces a declaration is in by its kind; `None` for an alias, which
    /// is in those of its target.
    fn get_own_declaration_spaces(&mut self, node: Node) -> Option<DeclarationSpaces> {
        let spaces = match node.kind(self.ast) {
            SyntaxKind::InterfaceDeclaration
            | SyntaxKind::TypeAliasDeclaration
            | SyntaxKind::JsDocTypedefTag
            | SyntaxKind::JsDocCallbackTag => DeclarationSpaces::EXPORT_TYPE,
            SyntaxKind::ModuleDeclaration => {
                if is_ambient_module(self.ast, node)
                    || get_module_instance_state(self.ast, node)
                        != ModuleInstanceState::NON_INSTANTIATED
                {
                    DeclarationSpaces(
                        DeclarationSpaces::EXPORT_NAMESPACE.0 | DeclarationSpaces::EXPORT_VALUE.0,
                    )
                } else {
                    DeclarationSpaces::EXPORT_NAMESPACE
                }
            }
            SyntaxKind::ClassDeclaration | SyntaxKind::EnumDeclaration | SyntaxKind::EnumMember => {
                DeclarationSpaces(
                    DeclarationSpaces::EXPORT_TYPE.0 | DeclarationSpaces::EXPORT_VALUE.0,
                )
            }
            SyntaxKind::SourceFile => DeclarationSpaces(
                DeclarationSpaces::EXPORT_TYPE.0
                    | DeclarationSpaces::EXPORT_VALUE.0
                    | DeclarationSpaces::EXPORT_NAMESPACE.0,
            ),
            SyntaxKind::ExportAssignment | SyntaxKind::BinaryExpression => {
                let expression = if is_export_assignment(self.ast, node) {
                    node.expression(self.ast)
                } else {
                    node.right(self.ast)
                };
                // Export assigned entity name expressions act as aliases, otherwise they export values.
                if is_entity_name_expression(self.ast, expression) {
                    let s = self.get_symbol_of_declaration(node);
                    if self.sym(s).flags.intersects(SymbolFlags::ALIAS) {
                        return None;
                    }
                }
                DeclarationSpaces::EXPORT_VALUE
            }
            // These declare an alias too, which is allowed to merge with other values within the importing module.
            SyntaxKind::ImportEqualsDeclaration
            | SyntaxKind::NamespaceImport
            | SyntaxKind::ImportClause => return None,
            SyntaxKind::MethodSignature | SyntaxKind::PropertySignature => {
                DeclarationSpaces::EXPORT_TYPE
            }
            // PORT: Go panics on a kind it does not list. An alias reaches
            // others: `import m = require("./a")` is the method that
            // `export = A.prototype.m` of that module names. They are values,
            // as the variables and the functions Go lists.
            _ => DeclarationSpaces::EXPORT_VALUE,
        };
        Some(spaces)
    }

    // Go: checker/checker.go:7200 checkTypeParameters
    // PERF: takes the `NodeSlice` (program data), so callers do not copy the
    // list into a `Vec`.
    pub fn check_type_parameters(&mut self, type_parameter_declarations: NodeSlice) {
        let mut seen_default = false;
        for (i, node) in type_parameter_declarations.iter().enumerate() {
            self.check_type_parameter(node);
            let default_type_node = node.default_type(self.ast);
            if default_type_node.is_some() {
                seen_default = true;
                self.check_type_parameters_not_referenced(
                    default_type_node,
                    type_parameter_declarations,
                    i as i32,
                );
            } else if seen_default {
                self.error(
                    node,
                    diag::Required_type_parameters_may_not_follow_optional_type_parameters,
                    args![],
                );
            }
            for j in 0..i {
                if type_parameter_declarations.get(j).symbol(self.ast) == node.symbol(self.ast) {
                    self.error(
                        node.name(self.ast),
                        diag::Duplicate_identifier_0,
                        args![declaration_name_to_string(self.ast, node.name(self.ast))],
                    );
                }
            }
        }
    }

    // Check that type parameter defaults only reference previously declared type parameters */
    // Go: checker/checker.go:7220 checkTypeParametersNotReferenced
    pub fn check_type_parameters_not_referenced(
        &mut self,
        root: Node,
        type_parameters: NodeSlice,
        index: i32,
    ) {
        fn visit(
            ast: &Ast,
            c: &mut Checker,
            node: Node,
            type_parameters: NodeSlice,
            index: i32,
        ) -> bool {
            if is_type_reference_node(ast, node) {
                let t = c.get_type_from_type_reference(node);
                if c.ty(t).flags.intersects(TypeFlags::TYPE_PARAMETER) {
                    for i in (index as usize)..type_parameters.len() {
                        let tp_symbol = c.get_symbol_of_declaration(type_parameters.get(i));
                        if c.ty(t).symbol == tp_symbol {
                            c.error(
                                node,
                                diag::Type_parameter_defaults_can_only_reference_previously_declared_type_parameters,
                                args![],
                            );
                        }
                    }
                }
            }
            node.for_each_child(ast, &mut |child: Node| {
                visit(ast, c, child, type_parameters, index)
            })
        }
        visit(self.ast, self, root, type_parameters, index);
    }
}
