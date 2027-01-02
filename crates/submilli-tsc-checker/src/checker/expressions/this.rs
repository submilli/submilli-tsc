//! `this`: its type at a location, from contextual types and `this` parameters,
//! and `super` calls that must come first.

use crate::diagnostics::Message;
use crate::prelude::*;

// Go: checker/checker.go:12249 getThisParameterFromNodeContext
pub fn get_this_parameter_from_node_context(ast: &Ast, node: Node) -> Node {
    let this_container = get_this_container(
        ast, node, false, /*includeArrowFunctions*/
        false, /*includeClassComputedPropertyName*/
    );
    if this_container.is_some() && is_function_like(ast, this_container) {
        return get_this_parameter(ast, this_container);
    }
    Node::NIL
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:12257 getContextualThisParameterType
    pub fn get_contextual_this_parameter_type(&mut self, func: Node) -> TypeId {
        if is_arrow_function(self.ast, func) {
            return TypeId::NIL;
        }
        if self.is_context_sensitive_function_or_object_literal_method(func) {
            let contextual_signature = self.get_contextual_signature(func);
            if contextual_signature.is_some() {
                let this_parameter = self.sig(contextual_signature).this_parameter;
                if this_parameter.is_some() {
                    return self.get_type_of_symbol(this_parameter);
                }
            }
        }
        if self.no_implicit_this {
            let containing_literal = get_containing_object_literal(self.ast, func);
            if containing_literal.is_some() {
                // We have an object literal method. Check if the containing object literal has a contextual type
                // that includes a ThisType<T>. If so, T is the contextual type for 'this'. We continue looking in
                // any directly enclosing object literals.
                let contextual_type = self
                    .get_apparent_type_of_contextual_type(containing_literal, ContextFlags::NONE);
                let mut this_type = self.get_this_type_of_object_literal_from_contextual_type(
                    containing_literal,
                    contextual_type,
                );
                if this_type.is_some() {
                    let inference_context = self.get_inference_context(containing_literal);
                    let mapper = self.get_mapper_from_context(inference_context);
                    return self.instantiate_type(this_type, mapper);
                }
                // There was no contextual ThisType<T> for the containing object literal, so the contextual type
                // for 'this' is the non-null form of the contextual type for the containing object literal or
                // the type of the object literal itself.
                if contextual_type.is_some() {
                    this_type = self.get_non_nullable_type(contextual_type);
                } else {
                    this_type = self.check_expression_cached(containing_literal);
                }
                return self.get_widened_type(this_type);
            }
            // In an assignment of the form 'obj.xxx = function(...)' or 'obj[xxx] = function(...)', the
            // contextual type for 'this' is 'obj'.
            let parent = walk_up_parenthesized_expressions(self.ast, func.parent(self.ast));
            if is_assignment_expression(self.ast, parent, false) {
                let target = parent.left(self.ast);
                if is_access_expression(self.ast, target) {
                    let expression = target.expression(self.ast);
                    let expression_type = self.check_expression_cached(expression);
                    return self.get_widened_type(expression_type);
                }
            }
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:12313 checkThisExpression
    pub fn check_this_expression(&mut self, node: Node) -> TypeId {
        // Stop at the first arrow function so that we can
        // tell whether 'this' needs to be captured.
        let mut container = get_this_container(
            self.ast, node, true, /*includeArrowFunctions*/
            true, /*includeClassComputedPropertyName*/
        );
        let mut captured_by_arrow_function = false;
        let mut this_in_computed_property_name = false;
        if is_constructor_declaration(self.ast, container) {
            self.check_this_before_super(
                node,
                container,
                diag::X_super_must_be_called_before_accessing_this_in_the_constructor_of_a_derived_class,
            );
        }
        loop {
            // Now skip arrow functions to get the "real" owner of 'this'.
            if is_arrow_function(self.ast, container) {
                container = get_this_container(
                    self.ast,
                    container,
                    false, /*includeArrowFunctions*/
                    !this_in_computed_property_name,
                );
                captured_by_arrow_function = true;
            }
            if is_computed_property_name(self.ast, container) {
                container = get_this_container(
                    self.ast,
                    container,
                    !captured_by_arrow_function,
                    false, /*includeClassComputedPropertyName*/
                );
                this_in_computed_property_name = true;
                continue;
            }
            break;
        }
        if this_in_computed_property_name {
            self.error(
                node,
                diag::X_this_cannot_be_referenced_in_a_computed_property_name,
                args![],
            );
        } else {
            match container.kind(self.ast) {
                SyntaxKind::ModuleDeclaration => {
                    self.error(
                        node,
                        diag::X_this_cannot_be_referenced_in_a_module_or_namespace_body,
                        args![],
                    );
                    // do not return here so in case if lexical this is captured - it will be reflected in flags on NodeLinks
                }
                SyntaxKind::EnumDeclaration => {
                    self.error(
                        node,
                        diag::X_this_cannot_be_referenced_in_current_location,
                        args![],
                    );
                    // do not return here so in case if lexical this is captured - it will be reflected in flags on NodeLinks
                }
                _ => {}
            }
        }
        let t = self.try_get_this_type_at_ex(node, true /*includeGlobalThis*/, container);
        if self.no_implicit_this {
            let global_this_type = self.get_type_of_symbol(self.global_this_symbol);
            if t == global_this_type && captured_by_arrow_function {
                self.error(
                    node,
                    diag::The_containing_arrow_function_captures_the_global_value_of_this,
                    args![],
                );
            } else if t.is_nil() {
                // With noImplicitThis, functions may not reference 'this' if it has type 'any'
                // PORT: Go mutates the diagnostic returned by c.error. Here the diagnostic is built
                // first, tryGetThisTypeAt runs, and then the diagnostic is added. Diagnostics that
                // tryGetThisTypeAt reports therefore come before this one in the collection.
                let mut diagnostic = new_diagnostic_for_node(
                    self.ast,
                    node,
                    diag::X_this_implicitly_has_type_any_because_it_does_not_have_a_type_annotation,
                    args![],
                );
                if !is_source_file(self.ast, container) {
                    let outside_this = self.try_get_this_type_at(container);
                    if outside_this.is_some() && outside_this != global_this_type {
                        diagnostic.add_related_info(Some(create_diagnostic_for_node(
                            self.ast,
                            container,
                            diag::An_outer_value_of_this_is_shadowed_by_this_container,
                            args![],
                        )));
                    }
                }
                self.add_diagnostic(diagnostic);
            }
        }
        if t.is_nil() {
            return self.any_type;
        }
        t
    }
    // Go: checker/checker.go:12370 tryGetThisTypeAt
    pub fn try_get_this_type_at(&mut self, node: Node) -> TypeId {
        self.try_get_this_type_at_ex(
            node,
            true,      /*includeGlobalThis*/
            Node::NIL, /*container*/
        )
    }

    // Go: checker/checker.go:12374 TryGetThisTypeAtEx
    // PORT: exported and unexported Go methods share the snake name
    // `try_get_this_type_at_ex`, so the exported one gets `_exported`.
    pub fn try_get_this_type_at_ex_exported(
        &mut self,
        node: Node,
        include_global_this: bool,
        container: Node,
    ) -> TypeId {
        if node.flags(self.ast).intersects(NodeFlags::JS_DOC) {
            return TypeId::NIL; // Binder doesn't process JSDoc nodes
        }
        self.try_get_this_type_at_ex(node, include_global_this, container)
    }

    // Go: checker/checker.go:12382 tryGetThisTypeAtEx
    pub fn try_get_this_type_at_ex(
        &mut self,
        node: Node,
        include_global_this: bool,
        container: Node,
    ) -> TypeId {
        let mut container = container;
        if container.is_nil() {
            container = self.get_this_container(
                node, false, /*includeArrowFunctions*/
                false, /*includeClassComputedPropertyName*/
            );
        }
        if is_function_like(self.ast, container)
            && (!self.is_in_parameter_initializer_before_containing_function(node)
                || get_this_parameter(self.ast, container).is_some())
        {
            let sig = self.get_signature_from_declaration(container);
            let mut this_type = self.get_this_type_of_signature(sig);
            // Note: a parameter initializer should refer to class-this unless function-this is explicitly annotated.
            if this_type.is_nil() {
                this_type = self.get_contextual_this_parameter_type(container);
            }
            if this_type.is_some() {
                return self.get_flow_type_of_reference(node, this_type);
            }
        }
        if container.parent(self.ast).is_some()
            && is_class_like(self.ast, container.parent(self.ast))
        {
            let symbol = self.get_symbol_of_declaration(container.parent(self.ast));
            let t;
            if is_static(self.ast, container) {
                t = self.get_type_of_symbol(symbol);
            } else {
                let declared = self.get_declared_type_of_symbol(symbol);
                t = self.ty(declared).as_interface_type().this_type;
            }
            return self.get_flow_type_of_reference(node, t);
        }
        if is_source_file(self.ast, container) {
            // look up in the source file's locals or exports
            if with_source_file_info(self.ast, container, |info| info.external_module_indicator)
                .is_some()
            {
                // TODO: Maybe issue a better error than 'object is possibly undefined'
                return self.undefined_type;
            }
            if include_global_this {
                return self.get_type_of_symbol(self.global_this_symbol);
            }
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:12424 getThisContainer
    pub fn get_this_container(
        &self,
        node: Node,
        include_arrow_functions: bool,
        include_class_computed_property_name: bool,
    ) -> Node {
        let mut node = node;
        loop {
            node = node.parent(self.ast);
            if node.is_nil() {
                // If we never pass in a SourceFile, this should be unreachable, since we'll stop when we reach that.
                panic!("No parent in getThisContainer");
            }
            match node.kind(self.ast) {
                // PORT: a chain of binary expressions is passed at once (D-2113).
                SyntaxKind::BinaryExpression => node = self.ast.outermost_operator(node),
                SyntaxKind::ComputedPropertyName => {
                    // If the grandparent node is an object literal (as opposed to a class),
                    // then the computed property is not a 'this' container.
                    // A computed property name in a class needs to be a this container
                    // so that we can error on it.
                    if include_class_computed_property_name
                        && is_class_like(self.ast, node.parent(self.ast).parent(self.ast))
                    {
                        return node;
                    }
                    // If this is a computed property, then the parent should not
                    // make it a this container. The parent might be a property
                    // in an object literal, like a method or accessor. But in order for
                    // such a parent to be a this container, the reference must be in
                    // the *body* of the container.
                    node = node.parent(self.ast).parent(self.ast);
                }
                SyntaxKind::ArrowFunction => {
                    if !include_arrow_functions {
                        continue;
                    }
                    // Go: fallthrough
                    return node;
                }
                SyntaxKind::FunctionDeclaration
                | SyntaxKind::FunctionExpression
                | SyntaxKind::ModuleDeclaration
                | SyntaxKind::ClassStaticBlockDeclaration
                | SyntaxKind::PropertyDeclaration
                | SyntaxKind::PropertySignature
                | SyntaxKind::MethodDeclaration
                | SyntaxKind::MethodSignature
                | SyntaxKind::Constructor
                | SyntaxKind::GetAccessor
                | SyntaxKind::SetAccessor
                | SyntaxKind::CallSignature
                | SyntaxKind::ConstructSignature
                | SyntaxKind::IndexSignature
                | SyntaxKind::EnumDeclaration
                | SyntaxKind::SourceFile => {
                    return node;
                }
                _ => {}
            }
        }
    }

    // Go: checker/checker.go:12471 isInParameterInitializerBeforeContainingFunction
    // PERF: parentname1. Each step reads the parent and its kind once
    // through a view (`NodeRef`), as Go loads `node.Parent` and its `Kind`.
    // The walk had 4 to 5 `parent()` reads per step, each a block
    // lookup (checkline1). The tests and their order are Go's.
    pub fn is_in_parameter_initializer_before_containing_function(&self, node: Node) -> bool {
        let mut node = NodeRef::new(self.ast, node);
        let mut in_binding_initializer = false;
        loop {
            let parent = node.parent(self.ast);
            if parent.is_nil() {
                break;
            }
            let parent_kind = parent.kind(self.ast);
            if is_function_like_kind(parent_kind) {
                break;
            }
            if parent_kind == SyntaxKind::Parameter
                && (in_binding_initializer || parent.initializer(self.ast) == node.node())
            {
                return true;
            }

            if parent_kind == SyntaxKind::BindingElement
                && parent.initializer(self.ast) == node.node()
            {
                in_binding_initializer = true;
            }

            node = parent;
        }

        false
    }

    // Go: checker/checker.go:12499 checkThisBeforeSuper
    pub fn check_this_before_super(
        &mut self,
        node: Node,
        container: Node,
        diagnostic_message: &'static Message,
    ) {
        let containing_class_decl = container.parent(self.ast);
        let base_type_node = get_class_extends_heritage_element(self.ast, containing_class_decl);
        // If a containing class does not have extends clause or the class extends null
        // skip checking whether super statement is called before "this" accessing.
        if base_type_node.is_some() && !self.class_declaration_extends_null(containing_class_decl) {
            // PORT: Go `node.FlowNodeData() != nil` is `canHaveFlowNode(node)`.
            if can_have_flow_node(self.ast, node)
                && !self
                    .is_post_super_flow_node(node.flow_node(self.ast), false /*noCacheCheck*/)
            {
                self.error(node, diagnostic_message, args![]);
            }
        }
    }

    // Check if the given class-declaration extends null then return true.
    // Otherwise, return false
    // @param classDecl a class declaration to check if it extends null
    // Go: checker/checker.go:12516 classDeclarationExtendsNull
    pub fn class_declaration_extends_null(&mut self, class_decl: Node) -> bool {
        let class_symbol = self.get_symbol_of_declaration(class_decl);
        let class_instance_type = self.get_declared_type_of_symbol(class_symbol);
        let base_constructor_type = self.get_base_constructor_type_of_class(class_instance_type);
        base_constructor_type == self.null_widening_type
    }
}
