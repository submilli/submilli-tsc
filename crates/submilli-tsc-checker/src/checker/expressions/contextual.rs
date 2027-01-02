//! Contextual types: the type an expression's position expects, the stack of
//! pushed contexts, and context sensitivity.

use crate::jsnum::Number;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:29986 getContextualType
    /**
     * Whoa! Do you really want to use this function?
     *
     * Unless you're trying to get the *non-apparent* type for a
     * value-literal type or you're authoring relevant portions of this algorithm,
     * you probably meant to use 'getApparentTypeOfContextualType'.
     * Otherwise this may not be very useful.
     *
     * In cases where you *are* working on this function, you should understand
     * when it is appropriate to use 'getContextualType' and 'getApparentTypeOfContextualType'.
     *
     *   - Use 'getContextualType' when you are simply going to propagate the result to the expression.
     *   - Use 'getApparentTypeOfContextualType' when you're going to need the members of the type.
     *
     * @param node the expression whose contextual type will be returned.
     * @returns the contextual type of an expression.
     */
    // PERF: deferbody1. Go reads `node.Flags`, `node.Parent` and
    // `parent.Kind` as fields. Here each read was a block lookup, so they
    // are read through the node's view (`NodeRef`): one lookup.
    pub fn get_contextual_type(&mut self, node: Node, context_flags: ContextFlags) -> TypeId {
        // SUBMILLI INTERVENTION (O-130): the step is charged within a
        // charged loop analysis (`charge_context_step`, row
        // `loop-incomplete-narrowing`): the walk up to a contextual type
        // asks again at each parent; Go: checker/checker.go:getContextualType
        self.charge_context_step();
        // PORT: the program is out of work (`checker::work`, D-2112).
        if self.out_of_work() {
            return TypeId::NIL;
        }
        let view = NodeRef::new(self.ast, node);
        if view
            .flags(self.ast)
            .intersects(NodeFlags::IN_WITH_STATEMENT)
        {
            // We cannot answer semantic questions within a with block, do not proceed any further
            return TypeId::NIL;
        }
        // Cached contextual types are obtained with no ContextFlags, so we can only consult them for
        // requests with no ContextFlags.
        let known = self.find_contextual_node(
            node,
            context_flags == ContextFlags::NONE, /*includeCaches*/
        );
        if let Some(info) = known {
            return info.t;
        }
        let parent_view = view.parent(self.ast);
        let parent = parent_view.node();
        match parent_view.kind(self.ast) {
            SyntaxKind::VariableDeclaration
            | SyntaxKind::Parameter
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::PropertySignature
            | SyntaxKind::BindingElement => {
                return self.get_contextual_type_for_initializer_expression(node, context_flags);
            }
            SyntaxKind::ArrowFunction | SyntaxKind::ReturnStatement => {
                return self.get_contextual_type_for_return_expression(node, context_flags);
            }
            SyntaxKind::YieldExpression => {
                return self.get_contextual_type_for_yield_operand(parent, context_flags);
            }
            SyntaxKind::AwaitExpression => {
                return self.get_contextual_type_for_await_operand(parent, context_flags);
            }
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                return self.get_contextual_type_for_argument(parent, node);
            }
            SyntaxKind::TypeAssertionExpression | SyntaxKind::AsExpression => {
                if is_const_assertion(self.ast, parent) {
                    return self.get_contextual_type(parent, context_flags);
                }
                return self.get_type_from_type_node(parent.type_(self.ast));
            }
            SyntaxKind::BinaryExpression => {
                return self.get_contextual_type_for_binary_operand(node, context_flags);
            }
            SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment => {
                return self.get_contextual_type_for_object_literal_element(parent, context_flags);
            }
            SyntaxKind::SpreadAssignment => {
                return self.get_contextual_type(parent.parent(self.ast), context_flags);
            }
            SyntaxKind::ArrayLiteralExpression => {
                let t = self.get_apparent_type_of_contextual_type(parent, context_flags);
                let elements = parent.elements(self.ast);
                let element_index = index_of_node(self.ast, elements, node);
                if element_index < 0 {
                    return TypeId::NIL;
                }
                let (first_spread_index, last_spread_index) = self.get_spread_indices(parent);
                let length = elements.len() as i32;
                return self.get_contextual_type_for_element_expression(
                    t,
                    element_index,
                    length,
                    first_spread_index,
                    last_spread_index,
                );
            }
            SyntaxKind::ConditionalExpression => {
                return self.get_contextual_type_for_conditional_operand(node, context_flags);
            }
            SyntaxKind::TemplateSpan => {
                return self.get_contextual_type_for_substitution_expression(
                    parent.parent(self.ast),
                    node,
                );
            }
            SyntaxKind::ParenthesizedExpression => {
                return self.get_contextual_type(parent, context_flags);
            }
            SyntaxKind::NonNullExpression => {
                return self.get_contextual_type(parent, context_flags);
            }
            SyntaxKind::SatisfiesExpression => {
                return self.get_type_from_type_node(parent.type_(self.ast));
            }
            SyntaxKind::ImportAttribute => {
                return self.get_contextual_import_attribute_type(parent);
            }
            _ => {}
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:30066 getContextualTypeForInitializerExpression
    // In a variable, parameter or property declaration with a type annotation,
    // the contextual type of an initializer expression is the type of the variable, parameter or property.
    //
    // Otherwise, in a parameter declaration of a contextually typed function expression,
    // the contextual type of an initializer expression is the contextual type of the parameter.
    //
    // Otherwise, in a variable or parameter declaration with a binding pattern name,
    // the contextual type of an initializer expression is the type implied by the binding pattern.
    //
    // Otherwise, in a binding pattern inside a variable or parameter declaration,
    // the contextual type of an initializer expression is the type annotation of the containing declaration, if present.
    pub fn get_contextual_type_for_initializer_expression(
        &mut self,
        node: Node,
        context_flags: ContextFlags,
    ) -> TypeId {
        let declaration = node.parent(self.ast);
        let initializer = declaration.initializer(self.ast);
        if node == initializer {
            let result =
                self.get_contextual_type_for_variable_like_declaration(declaration, context_flags);
            if result.is_some() {
                return result;
            }
            if !context_flags.intersects(ContextFlags::SKIP_BINDING_PATTERNS)
                && is_binding_pattern(self.ast, declaration.name(self.ast))
                && !declaration.name(self.ast).elements(self.ast).is_empty()
            {
                return self.get_type_from_binding_pattern(
                    declaration.name(self.ast),
                    true,  /*includePatternInType*/
                    false, /*reportErrors*/
                );
            }
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:30081 getContextualTypeForVariableLikeDeclaration
    pub fn get_contextual_type_for_variable_like_declaration(
        &mut self,
        declaration: Node,
        context_flags: ContextFlags,
    ) -> TypeId {
        let type_node = declaration.type_(self.ast);
        if type_node.is_some() {
            return self.get_type_from_type_node(type_node);
        }
        match declaration.kind(self.ast) {
            SyntaxKind::Parameter => {
                return self.get_contextually_typed_parameter_type(declaration);
            }
            SyntaxKind::BindingElement => {
                return self.get_contextual_type_for_binding_element(declaration, context_flags);
            }
            SyntaxKind::PropertyDeclaration => {
                if is_static(self.ast, declaration) {
                    return self.get_contextual_type_for_static_property_declaration(
                        declaration,
                        context_flags,
                    );
                }
            }
            _ => {}
        }
        // By default, do nothing and return nil - only the above cases have context implied by a parent
        TypeId::NIL
    }

    // Go: checker/checker.go:30101 getContextuallyTypedParameterType
    // Return contextual type of parameter or undefined if no contextual type is available
    pub fn get_contextually_typed_parameter_type(&mut self, parameter: Node) -> TypeId {
        let fn_ = parameter.parent(self.ast);
        if !self.is_context_sensitive_function_or_object_literal_method(fn_) {
            return TypeId::NIL;
        }
        let iife = get_immediately_invoked_function_expression(self.ast, fn_);
        if iife.is_some() {
            let args = self.get_effective_call_arguments(iife);
            let index_of_parameter = fn_
                .parameters(self.ast)
                .iter()
                .position(|p| p == parameter)
                .map_or(-1, |i| i as i32);
            if has_dot_dot_dot_token(self.ast, parameter) {
                let any_type = self.any_type;
                let args: Vec<Node> = args.iter().collect();
                return self.get_spread_argument_type(
                    &args,
                    index_of_parameter,
                    args.len() as i32,
                    any_type,
                    InferenceContextId::NIL, /*context*/
                    CheckMode::NORMAL,
                );
            }
            let cached = self.signature_links.get(iife).resolved_signature;
            let any_signature = self.any_signature;
            self.signature_links.get(iife).resolved_signature = any_signature;
            let t;
            if index_of_parameter < args.len() as i32 {
                let arg_type = self.check_expression(args.get(index_of_parameter as usize));
                t = self.get_widened_literal_type(arg_type);
            } else if parameter.initializer(self.ast).is_some() {
                t = TypeId::NIL;
            } else {
                t = self.undefined_widening_type;
            }
            self.signature_links.get(iife).resolved_signature = cached;
            return t;
        }
        let contextual_signature = self.get_contextual_signature(fn_);
        if contextual_signature.is_some() {
            let parameters = fn_.parameters(self.ast);
            let index = parameters
                .iter()
                .position(|p| p == parameter)
                .map_or(-1, |i| i as i32)
                - if get_this_parameter(self.ast, fn_).is_some() {
                    1
                } else {
                    0
                };
            if has_dot_dot_dot_token(self.ast, parameter)
                && parameters.last().unwrap_or(Node::NIL) == parameter
            {
                return self.get_rest_type_at_position(contextual_signature, index, false);
            }
            return self.try_get_type_at_position(contextual_signature, index);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:30139 isContextSensitiveFunctionOrObjectLiteralMethod
    pub fn is_context_sensitive_function_or_object_literal_method(&mut self, fn_: Node) -> bool {
        (is_function_expression_or_arrow_function(self.ast, fn_)
            || is_object_literal_method(self.ast, fn_))
            && self.is_context_sensitive_function_like_declaration(fn_)
    }

    // Go: checker/checker.go:30143 getSpreadArgumentType
    pub fn get_spread_argument_type(
        &mut self,
        args: &[Node],
        index: i32,
        arg_count: i32,
        rest_type: TypeId,
        context: InferenceContextId,
        check_mode: CheckMode,
    ) -> TypeId {
        let in_const_context = self.is_const_type_variable(rest_type, 0);
        if arg_count > 0 && index >= arg_count - 1 {
            let mut arg = args[(arg_count - 1) as usize];
            if is_spread_argument(self.ast, arg) {
                // We are inferring from a spread expression in the last argument position, i.e. both the parameter
                // and the argument are ...x forms.
                let spread_type;
                if is_synthetic_expression(self.ast, arg) {
                    spread_type = synthetic_expression_type(self.ast, arg);
                } else {
                    spread_type = self.check_expression_with_contextual_type(
                        arg.expression(self.ast),
                        rest_type,
                        context,
                        check_mode,
                    );
                }
                if self.is_array_like_type(spread_type) {
                    return self.get_mutable_array_or_tuple_type(spread_type);
                }
                if is_spread_element(self.ast, arg) {
                    arg = arg.expression(self.ast);
                }
                let undefined_type = self.undefined_type;
                let element_type = self.check_iterated_type_or_element_type(
                    IterationUse::SPREAD,
                    spread_type,
                    undefined_type,
                    arg,
                );
                return self.create_array_type_ex(element_type, in_const_context);
            }
        }
        let mut types: Vec<TypeId> = Vec::new();
        let mut infos: Vec<TupleElementInfo> = Vec::new();
        let mut i = index;
        while i < arg_count {
            let arg = args[i as usize];
            let t;
            let mut info = TupleElementInfo::default();
            if is_spread_argument(self.ast, arg) {
                let spread_type;
                if is_synthetic_expression(self.ast, arg) {
                    spread_type = synthetic_expression_type(self.ast, arg);
                } else {
                    spread_type = self.check_expression(arg.expression(self.ast));
                }
                if self.is_array_like_type(spread_type) {
                    t = spread_type;
                    info.flags = ElementFlags::VARIADIC;
                } else {
                    let undefined_type = self.undefined_type;
                    if is_spread_element(self.ast, arg) {
                        t = self.check_iterated_type_or_element_type(
                            IterationUse::SPREAD,
                            spread_type,
                            undefined_type,
                            arg.expression(self.ast),
                        );
                    } else {
                        t = self.check_iterated_type_or_element_type(
                            IterationUse::SPREAD,
                            spread_type,
                            undefined_type,
                            arg,
                        );
                    }
                    info.flags = ElementFlags::REST;
                }
            } else {
                let contextual_type;
                if self.is_tuple_type(rest_type) {
                    let ct = self.get_contextual_type_for_element_expression(
                        rest_type,
                        i - index,
                        arg_count - index,
                        -1,
                        -1,
                    );
                    contextual_type = if ct.is_some() { ct } else { self.unknown_type };
                } else {
                    let index_type = self.get_number_literal_type(Number((i - index) as f64));
                    contextual_type = self.get_indexed_access_type_ex(
                        rest_type,
                        index_type,
                        AccessFlags::CONTEXTUAL,
                        Node::NIL,
                        None,
                    );
                }
                let arg_type = self.check_expression_with_contextual_type(
                    arg,
                    contextual_type,
                    context,
                    check_mode,
                );
                let has_primitive_contextual_type = in_const_context
                    || self.maybe_type_of_kind(
                        contextual_type,
                        TypeFlags::PRIMITIVE
                            | TypeFlags::INDEX
                            | TypeFlags::TEMPLATE_LITERAL
                            | TypeFlags::STRING_MAPPING,
                    );
                if has_primitive_contextual_type {
                    t = self.get_regular_type_of_literal_type(arg_type);
                } else {
                    t = self.get_widened_literal_type(arg_type);
                }
                info.flags = ElementFlags::REQUIRED;
            }
            if is_synthetic_expression(self.ast, arg) && arg.tuple_name_source(self.ast).is_some() {
                info.labeled_declaration = arg.tuple_name_source(self.ast);
            }
            types.push(t);
            infos.push(info);
            i += 1;
        }
        let readonly = in_const_context
            && !self.some_type(rest_type, &mut |c: &mut Checker, t: TypeId| {
                c.is_mutable_array_like_type(t)
            });
        self.create_tuple_type_ex(&types, &infos, readonly)
    }

    // Go: checker/checker.go:30214 getMutableArrayOrTupleType
    pub fn get_mutable_array_or_tuple_type(&mut self, t: TypeId) -> TypeId {
        if self.ty(t).flags.intersects(TypeFlags::UNION) {
            return self.map_type(t, &mut |c: &mut Checker, t: TypeId| {
                c.get_mutable_array_or_tuple_type(t)
            });
        }
        if self.ty(t).flags.intersects(TypeFlags::ANY) {
            return t;
        }
        let base = self.get_base_constraint_or_type(t);
        if self.is_mutable_array_or_tuple(base) {
            return t;
        }
        if self.is_tuple_type(t) {
            let element_types = self.get_element_types(t);
            let element_infos = self.target_tuple_type(t).element_infos().to_vec();
            return self.create_tuple_type_ex(
                &element_types,
                &element_infos,
                false, /*readonly*/
            );
        }
        self.create_tuple_type_ex(
            &[t],
            &[TupleElementInfo {
                flags: ElementFlags::VARIADIC,
                labeled_declaration: Node::NIL,
            }],
            false,
        )
    }

    // Go: checker/checker.go:30226 getContextualTypeForBindingElement
    pub fn get_contextual_type_for_binding_element(
        &mut self,
        declaration: Node,
        context_flags: ContextFlags,
    ) -> TypeId {
        let name = declaration.property_name_or_name(self.ast);
        if is_binding_pattern(self.ast, name) || is_computed_non_literal_name(self.ast, name) {
            return TypeId::NIL;
        }
        let parent = declaration.parent(self.ast).parent(self.ast);
        let mut parent_type =
            self.get_contextual_type_for_variable_like_declaration(parent, context_flags);
        if parent_type.is_nil() {
            if !is_binding_element(self.ast, parent) && parent.initializer(self.ast).is_some() {
                let check_mode = if has_dot_dot_dot_token(self.ast, declaration) {
                    CheckMode::REST_BINDING_ELEMENT
                } else {
                    CheckMode::NORMAL
                };
                parent_type = self.check_declaration_initializer(parent, check_mode, TypeId::NIL);
            }
        }
        if parent_type.is_nil() {
            return TypeId::NIL;
        }
        if is_array_binding_pattern(self.ast, parent.name(self.ast)) {
            let index = declaration
                .parent(self.ast)
                .elements(self.ast)
                .to_vec()
                .iter()
                .position(|&e| e == declaration)
                .map_or(-1, |i| i as i32);
            if index < 0 {
                return TypeId::NIL;
            }
            return self.get_contextual_type_for_element_expression(parent_type, index, -1, -1, -1);
        }
        let name_type = self.get_literal_type_from_property_name(name);
        if self.is_type_usable_as_property_name(name_type) {
            let prop_name = self.get_property_name_from_type(name_type);
            return self
                .get_type_of_property_of_type(parent_type, &self.ast.names.intern(&prop_name));
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:30255 getContextualTypeForStaticPropertyDeclaration
    pub fn get_contextual_type_for_static_property_declaration(
        &mut self,
        declaration: Node,
        context_flags: ContextFlags,
    ) -> TypeId {
        if is_expression(self.ast, declaration.parent(self.ast)) {
            // Don't contextually type a static property by its own class, its type might still be in-progress and that would cause spurious circularities
            // (ts#64525, Go N' checker.go:30163)
            let parent_type = self.get_contextual_type(declaration.parent(self.ast), context_flags);
            if parent_type.is_some() && {
                let class_symbol = self.get_symbol_of_declaration(declaration.parent(self.ast));
                self.ty(parent_type).symbol != class_symbol
            } {
                let symbol = self.get_symbol_of_declaration(declaration);
                let name = self.sym(symbol).name.clone();
                return self.get_type_of_property_of_contextual_type(parent_type, &name);
            }
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:30265 getContextualTypeForReturnExpression
    pub fn get_contextual_type_for_return_expression(
        &mut self,
        node: Node,
        context_flags: ContextFlags,
    ) -> TypeId {
        let fn_ = get_containing_function(self.ast, node);
        if fn_.is_some() {
            let mut contextual_return_type = self.get_contextual_return_type(fn_, context_flags);
            if contextual_return_type.is_some() {
                let function_flags = get_function_flags(self.ast, fn_);
                if function_flags.intersects(FunctionFlags::GENERATOR) {
                    let is_async_generator = function_flags.intersects(FunctionFlags::ASYNC);
                    if self
                        .ty(contextual_return_type)
                        .flags
                        .intersects(TypeFlags::UNION)
                    {
                        contextual_return_type = self.filter_type(
                            contextual_return_type,
                            &mut |c: &mut Checker, t: TypeId| {
                                c.get_iteration_type_of_generator_function_return_type(
                                    IterationTypeKind::RETURN,
                                    t,
                                    is_async_generator,
                                )
                                .is_some()
                            },
                        );
                    }
                    let iteration_return_type = self
                        .get_iteration_type_of_generator_function_return_type(
                            IterationTypeKind::RETURN,
                            contextual_return_type,
                            function_flags.intersects(FunctionFlags::ASYNC),
                        );
                    if iteration_return_type.is_nil() {
                        return TypeId::NIL;
                    }
                    contextual_return_type = iteration_return_type;
                    // falls through to unwrap Promise for AsyncGenerators
                }
                if function_flags.intersects(FunctionFlags::ASYNC) {
                    // Get the awaited type without the `Awaited<T>` alias
                    let contextual_awaited_type = self
                        .map_type(contextual_return_type, &mut |c: &mut Checker, t: TypeId| {
                            c.get_awaited_type_no_alias(t)
                        });
                    if contextual_awaited_type.is_nil() {
                        return TypeId::NIL;
                    }
                    let promise_like = self.create_promise_like_type(contextual_awaited_type);
                    return self.get_union_type(&[contextual_awaited_type, promise_like]);
                }
                // Regular function or Generator function
                return contextual_return_type;
            }
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:30300 getContextualIterationType
    pub fn get_contextual_iteration_type(
        &mut self,
        kind: IterationTypeKind,
        function_decl: Node,
    ) -> TypeId {
        let is_async = get_function_flags(self.ast, function_decl).intersects(FunctionFlags::ASYNC);
        let contextual_return_type =
            self.get_contextual_return_type(function_decl, ContextFlags::NONE);
        if contextual_return_type.is_some() {
            return self.get_iteration_type_of_generator_function_return_type(
                kind,
                contextual_return_type,
                is_async,
            );
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:30309 getContextualReturnType
    pub fn get_contextual_return_type(
        &mut self,
        function_decl: Node,
        context_flags: ContextFlags,
    ) -> TypeId {
        // If the containing function has a return type annotation, is a constructor, or is a get accessor whose
        // corresponding set accessor has a type annotation, return statements in the function are contextually typed
        let return_type = self.get_return_type_from_annotation(function_decl);
        if return_type.is_some() {
            return return_type;
        }
        // Otherwise, if the containing function is contextually typed by a function type with exactly one call signature
        // and that call signature is non-generic, return statements are contextually typed by the return type of the signature
        let signature = self.get_contextual_signature_for_function_like_declaration(function_decl);
        if signature.is_some() && !self.is_resolving_return_type_of_signature(signature) {
            let return_type = self.get_return_type_of_signature(signature);
            let function_flags = get_function_flags(self.ast, function_decl);
            if function_flags.intersects(FunctionFlags::GENERATOR) {
                return self.filter_type(return_type, &mut |c: &mut Checker, t: TypeId| {
                    c.ty(t).flags.intersects(
                        TypeFlags::ANY_OR_UNKNOWN
                            | TypeFlags::VOID
                            | TypeFlags::INSTANTIABLE_NON_PRIMITIVE,
                    ) || c.check_generator_instantiation_assignability_to_return_type(
                        t,
                        function_flags,
                        Node::NIL, /*errorNode*/
                    )
                });
            }
            if function_flags.intersects(FunctionFlags::ASYNC) {
                return self.filter_type(return_type, &mut |c: &mut Checker, t: TypeId| {
                    c.ty(t).flags.intersects(
                        TypeFlags::ANY_OR_UNKNOWN
                            | TypeFlags::VOID
                            | TypeFlags::INSTANTIABLE_NON_PRIMITIVE,
                    ) || c.get_awaited_type_of_promise(t).is_some()
                });
            }
            return return_type;
        }
        let iife = get_immediately_invoked_function_expression(self.ast, function_decl);
        if iife.is_some() {
            return self.get_contextual_type(iife, context_flags);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:30341 checkGeneratorInstantiationAssignabilityToReturnType
    pub fn check_generator_instantiation_assignability_to_return_type(
        &mut self,
        return_type: TypeId,
        function_flags: FunctionFlags,
        error_node: Node,
    ) -> bool {
        // Naively, one could check that Generator<any, any, any> is assignable to the return type annotation.
        // However, that would not catch the error in the following case.
        //
        //    interface BadGenerator extends Iterable<number>, Iterator<string> { }
        //    function* g(): BadGenerator { } // Iterable and Iterator have different types!
        //
        let is_async = function_flags.intersects(FunctionFlags::ASYNC);
        let mut generator_yield_type = self.get_iteration_type_of_generator_function_return_type(
            IterationTypeKind::YIELD,
            return_type,
            is_async,
        );
        if generator_yield_type.is_nil() {
            generator_yield_type = self.any_type;
        }
        let mut generator_return_type = self.get_iteration_type_of_generator_function_return_type(
            IterationTypeKind::RETURN,
            return_type,
            is_async,
        );
        if generator_return_type.is_nil() {
            generator_return_type = generator_yield_type;
        }
        let mut generator_next_type = self.get_iteration_type_of_generator_function_return_type(
            IterationTypeKind::NEXT,
            return_type,
            is_async,
        );
        if generator_next_type.is_nil() {
            generator_next_type = self.unknown_type;
        }
        let generator_instantiation = self.create_generator_type(
            generator_yield_type,
            generator_return_type,
            generator_next_type,
            is_async,
        );
        self.check_type_assignable_to(generator_instantiation, return_type, error_node, None)
    }

    // Go: checker/checker.go:30355 getContextualSignatureForFunctionLikeDeclaration
    pub fn get_contextual_signature_for_function_like_declaration(
        &mut self,
        node: Node,
    ) -> SignatureId {
        // Only function expressions, arrow functions, and object literal methods are contextually typed.
        if is_function_expression_or_arrow_function(self.ast, node)
            || is_object_literal_method(self.ast, node)
        {
            return self.get_contextual_signature(node);
        }
        SignatureId::NIL
    }

    // Go: checker/checker.go:30363 getContextualTypeForYieldOperand
    pub fn get_contextual_type_for_yield_operand(
        &mut self,
        node: Node,
        context_flags: ContextFlags,
    ) -> TypeId {
        let fn_ = get_containing_function(self.ast, node);
        if fn_.is_some() {
            let function_flags = get_function_flags(self.ast, fn_);
            let mut contextual_return_type = self.get_contextual_return_type(fn_, context_flags);
            if contextual_return_type.is_some() {
                let is_async_generator = function_flags.intersects(FunctionFlags::ASYNC);
                let is_yield_star = node.asterisk_token(self.ast).is_some();
                if !is_yield_star
                    && self
                        .ty(contextual_return_type)
                        .flags
                        .intersects(TypeFlags::UNION)
                {
                    contextual_return_type = self.filter_type(
                        contextual_return_type,
                        &mut |c: &mut Checker, t: TypeId| {
                            c.get_iteration_type_of_generator_function_return_type(
                                IterationTypeKind::RETURN,
                                t,
                                is_async_generator,
                            )
                            .is_some()
                        },
                    );
                }
                if is_yield_star {
                    let iteration_types = self
                        .get_iteration_types_of_generator_function_return_type(
                            contextual_return_type,
                            is_async_generator,
                        );
                    let yield_type = if iteration_types.yield_type.is_some() {
                        iteration_types.yield_type
                    } else {
                        self.silent_never_type
                    };
                    let mut return_type = self.get_contextual_type(node, context_flags);
                    if return_type.is_nil() {
                        return_type = self.silent_never_type;
                    }
                    let next_type = if iteration_types.next_type.is_some() {
                        iteration_types.next_type
                    } else {
                        self.unknown_type
                    };
                    let generator_type = self.create_generator_type(
                        yield_type,
                        return_type,
                        next_type,
                        false, /*isAsyncGenerator*/
                    );
                    if is_async_generator {
                        let async_generator_type = self.create_generator_type(
                            yield_type,
                            return_type,
                            next_type,
                            true, /*isAsyncGenerator*/
                        );
                        return self.get_union_type(&[generator_type, async_generator_type]);
                    }
                    return generator_type;
                }
                return self.get_iteration_type_of_generator_function_return_type(
                    IterationTypeKind::YIELD,
                    contextual_return_type,
                    is_async_generator,
                );
            }
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:30394 getContextualTypeForAwaitOperand
    pub fn get_contextual_type_for_await_operand(
        &mut self,
        node: Node,
        context_flags: ContextFlags,
    ) -> TypeId {
        let contextual_type = self.get_contextual_type(node, context_flags);
        if contextual_type.is_some() {
            let contextual_awaited_type = self.get_awaited_type_no_alias(contextual_type);
            if contextual_awaited_type.is_some() {
                let promise_like = self.create_promise_like_type(contextual_awaited_type);
                return self.get_union_type(&[contextual_awaited_type, promise_like]);
            }
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:30406 getContextualTypeForArgument
    // In a typed function call, an argument or substitution expression is contextually typed by the type of the corresponding parameter.
    pub fn get_contextual_type_for_argument(&mut self, call_target: Node, arg: Node) -> TypeId {
        // PORT: perf. A call of many arguments is asked for each (D-2113).
        let arg_index = match self.argument_of_many(call_target, arg) {
            Some(index) => index,
            None => {
                let args = self.get_effective_call_arguments(call_target);
                args.iter().position(|a| a == arg).map_or(-1, |i| i as i32)
            }
        };
        // -1 for e.g. the expression of a CallExpression, or the tag of a TaggedTemplateExpression
        if arg_index == -1 {
            return TypeId::NIL;
        }
        self.get_contextual_type_for_argument_at_index(call_target, arg_index)
    }

    // Go: checker/checker.go:30416 getContextualTypeForArgumentAtIndex
    pub fn get_contextual_type_for_argument_at_index(
        &mut self,
        call_target: Node,
        arg_index: i32,
    ) -> TypeId {
        if is_import_call(self.ast, call_target) {
            if arg_index == 0 {
                return self.string_type;
            }
            if arg_index == 1 {
                return (self.get_global_import_call_options_type.clone())(self);
            }
            return self.any_type;
        }
        // If we're already in the process of resolving the given signature, don't resolve again as
        // that could cause infinite recursion. Instead, return anySignature.
        let signature;
        if self.signature_links.get(call_target).resolved_signature == self.resolving_signature {
            signature = self.resolving_signature;
        } else {
            signature = self.get_resolved_signature(call_target, None, CheckMode::NORMAL);
        }
        let rest_index = self.sig(signature).parameters.len() as i32 - 1;
        if self.signature_has_rest_parameter(signature) && arg_index >= rest_index {
            let rest_param = self.sig(signature).parameters[rest_index as usize];
            let rest_type = self.get_type_of_symbol(rest_param);
            let index_type = self.get_number_literal_type(Number((arg_index - rest_index) as f64));
            return self.get_indexed_access_type_ex(
                rest_type,
                index_type,
                AccessFlags::CONTEXTUAL,
                Node::NIL,
                None,
            );
        }
        self.get_type_at_position(signature, arg_index)
    }

    // Go: checker/checker.go:30453 getContextualTypeForBinaryOperand
    pub fn get_contextual_type_for_binary_operand(
        &mut self,
        node: Node,
        context_flags: ContextFlags,
    ) -> TypeId {
        let binary = node.parent(self.ast);
        match binary.operator_token(self.ast).kind(self.ast) {
            SyntaxKind::EqualsToken
            | SyntaxKind::AmpersandAmpersandEqualsToken
            | SyntaxKind::BarBarEqualsToken
            | SyntaxKind::QuestionQuestionEqualsToken => {
                // In an assignment expression, the right operand is contextually typed by the type of the left operand
                // unless it's an assignment declaration.
                if node == binary.right(self.ast) {
                    let target = get_leftmost_expression(self.ast, binary.left(self.ast), false);
                    if is_identifier(self.ast, target) {
                        self.get_resolved_symbol(target);
                    }
                    return self.get_contextual_type_for_assignment_expression(binary);
                }
            }
            SyntaxKind::BarBarToken | SyntaxKind::QuestionQuestionToken => {
                // When an || expression has a contextual type, the operands are contextually typed by that type, except
                // when that type originates in a binding pattern, the right operand is contextually typed by the type of
                // the left operand. When an || expression has no contextual type, the right operand is contextually typed
                // by the type of the left operand, except for the special case of Javascript declarations of the form
                // `namespace.prop = namespace.prop || {}`.
                let t = self.get_contextual_type(binary, context_flags);
                if node == binary.right(self.ast)
                    && (t.is_nil()
                        || self
                            .pattern_for_type
                            .get(&t)
                            .copied()
                            .unwrap_or_default()
                            .is_some())
                {
                    // SUBMILLI INTERVENTION (D-1585): a read by a key of the
                    // value of `Object.assign` gives the right operand the
                    // context that TypeScript's has (`hook_context_of_a_read`,
                    // row `object-assign-record-source`, O-596); Go:
                    // checker/checker.go:getContextualTypeForBinaryOperand
                    let left = binary.left(self.ast);
                    let left_type = self.get_type_of_expression(left);
                    return self.hook_context_of_a_read(left, left_type);
                }
                return t;
            }
            SyntaxKind::AmpersandAmpersandToken | SyntaxKind::CommaToken => {
                if node == binary.right(self.ast) {
                    return self.get_contextual_type(binary, context_flags);
                }
            }
            _ => {}
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:30487 getContextualTypeForAssignmentExpression
    // PORT: Go takes `*ast.BinaryExpression`; here it is the binary expression `Node`.
    pub fn get_contextual_type_for_assignment_expression(&mut self, binary: Node) -> TypeId {
        let left = binary.left(self.ast);
        if is_access_expression(self.ast, left) {
            let expr = left.expression(self.ast);
            match expr.kind(self.ast) {
                SyntaxKind::Identifier => {
                    let resolved = self.get_resolved_symbol(expr);
                    let symbol = self.get_export_symbol_of_value_symbol_if_exported(resolved);
                    if binary.symbol(self.ast).is_some() {
                        // We have an assignment declaration (a binary expression with a symbol assigned by the binder) of the form
                        // 'F.id = expr' or 'F[xxx] = expr'. If 'F' is declared as a variable with a type annotation, we can obtain a
                        // contextual type from the annotated type without triggering a circularity. Otherwise, the assignment
                        // declaration has no contextual type.
                        let value_declaration = self.sym(symbol).value_declaration;
                        if value_declaration.is_some()
                            && is_variable_declaration(self.ast, value_declaration)
                        {
                            let type_node = value_declaration.type_(self.ast);
                            if type_node.is_some() {
                                if is_property_access_expression(self.ast, left) {
                                    let t = self.get_type_from_type_node(type_node);
                                    return self.get_type_of_property_of_contextual_type(
                                        t,
                                        &self.ast.names.intern(left.name(self.ast).text(self.ast)),
                                    );
                                }
                                let name_type = self
                                    .check_expression_cached(left.argument_expression(self.ast));
                                if self.is_type_usable_as_property_name(name_type) {
                                    let t = self.get_type_from_type_node(type_node);
                                    let prop_name = self.get_property_name_from_type(name_type);
                                    return self.get_type_of_property_of_contextual_type_ex(
                                        t,
                                        &self.ast.names.intern(&prop_name),
                                        name_type,
                                    );
                                }
                                return self.get_type_of_expression(left);
                            }
                        }
                        return TypeId::NIL;
                    }
                }
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    if binary.symbol(self.ast).is_some() {
                        return TypeId::NIL;
                    }
                }
                SyntaxKind::ThisKeyword => {
                    let mut symbol = SymbolId::NIL;
                    let this_type = self.get_type_of_expression(expr);
                    if is_property_access_expression(self.ast, left) {
                        let name = left.name(self.ast);
                        if is_private_identifier(self.ast, name) {
                            let this_symbol = self.ty(this_type).symbol;
                            if this_symbol.is_some() {
                                let private_name = self.private_identifier_symbol_name(
                                    this_symbol,
                                    name.text(self.ast),
                                );
                                symbol = self.get_property_of_type(
                                    this_type,
                                    &self.ast.names.intern(&private_name),
                                );
                            }
                        } else {
                            symbol = self.get_property_of_type(
                                this_type,
                                &self.ast.names.intern(name.text(self.ast)),
                            );
                        }
                    } else {
                        let prop_type =
                            self.check_expression_cached(left.argument_expression(self.ast));
                        if self.is_type_usable_as_property_name(prop_type) {
                            let prop_name = self.get_property_name_from_type(prop_type);
                            symbol = self.get_property_of_type(
                                this_type,
                                &self.ast.names.intern(&prop_name),
                            );
                        }
                    }
                    if symbol.is_some() {
                        let d = self.sym(symbol).value_declaration;
                        if d.is_some()
                            && (is_property_declaration(self.ast, d)
                                || is_property_signature_declaration(self.ast, d))
                            && d.type_(self.ast).is_nil()
                            && d.initializer(self.ast).is_nil()
                        {
                            // No contextual type for 'this.xxx = expr', where xxx is declared as a property with no type annotation or initializer.
                            return TypeId::NIL;
                        }
                    }
                    let binary_symbol = binary.symbol(self.ast);
                    if binary_symbol.is_some() {
                        let value_declaration = self.sym(binary_symbol).value_declaration;
                        if value_declaration.is_some() && value_declaration.type_(self.ast).is_nil()
                        {
                            // We have an assignment declaration 'this.xxx = expr' with no (synthetic) type annotation
                            let this_container = self.get_this_container(expr, false, false);
                            if !is_object_literal_method(self.ast, this_container) {
                                return TypeId::NIL;
                            }
                            // and now for one single case of object literal methods
                            let name = get_element_or_property_access_name(self.ast, left);
                            if name.is_nil() {
                                return TypeId::NIL;
                            } else {
                                // !!! contextual typing for `this` in object literals
                                return TypeId::NIL;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        self.get_type_of_expression(left)
    }
    // Go: checker/checker.go:30564 getContextualTypeForObjectLiteralElement
    pub fn get_contextual_type_for_object_literal_element(
        &mut self,
        element: Node,
        context_flags: ContextFlags,
    ) -> TypeId {
        let t = element.type_(self.ast);
        if t.is_some() && !is_object_literal_method(self.ast, element) {
            return self.get_type_from_type_node(t);
        }
        let object_literal = element.parent(self.ast);
        let t = self.get_apparent_type_of_contextual_type(object_literal, context_flags);
        if t.is_some() {
            if self.has_bindable_name(element) {
                // For a (non-symbol) computed property, there is no reason to look up the name
                // in the type. It will just be "__computed", which does not appear in any
                // SymbolTable.
                let symbol = self.get_symbol_of_declaration(element);
                let name = self.sym(symbol).name.clone();
                let name_type = self
                    .value_symbol_links
                    .get_by_id(&self.symbols, symbol)
                    .name_type;
                return self.get_type_of_property_of_contextual_type_ex(t, &name, name_type);
            }
            if has_dynamic_name(self.ast, element) {
                let name = get_name_of_declaration(self.ast, element);
                if name.is_some() && is_computed_property_name(self.ast, name) {
                    let expr_type = self.check_expression(name.expression(self.ast));
                    if self.is_type_usable_as_property_name(expr_type) {
                        let prop_name = self.get_property_name_from_type(expr_type);
                        let prop_type = self.get_type_of_property_of_contextual_type(
                            t,
                            &self.ast.names.intern(&prop_name),
                        );
                        if prop_type.is_some() {
                            return prop_type;
                        }
                    }
                }
            }
            if element.name(self.ast).is_some() {
                let name_type = self.get_literal_type_from_property_name(element.name(self.ast));
                // We avoid calling getApplicableIndexInfo here because it performs potentially expensive intersection reduction.
                return self.map_type_ex(
                    t,
                    &mut |c: &mut Checker, t: TypeId| -> TypeId {
                        let infos = c.get_index_infos_of_structured_type(t);
                        let index_info = c.find_applicable_index_info(&infos, name_type);
                        if index_info.is_nil() {
                            return TypeId::NIL;
                        }
                        c.index_info(index_info).value_type
                    },
                    true, /*noReductions*/
                );
            }
        }
        TypeId::NIL
    }

    // In an object literal contextually typed by a type T, the contextual type of a property assignment is the type of
    // the matching property in T, if one exists. Otherwise, it is the type of the numeric index signature in T, if one
    // exists. Otherwise, it is the type of the string index signature in T, if one exists.
    // Go: checker/checker.go:30608 getContextualTypeForObjectLiteralMethod
    pub fn get_contextual_type_for_object_literal_method(
        &mut self,
        node: Node,
        context_flags: ContextFlags,
    ) -> TypeId {
        if node
            .flags(self.ast)
            .intersects(NodeFlags::IN_WITH_STATEMENT)
        {
            // We cannot answer semantic questions within a with block, do not proceed any further
            return TypeId::NIL;
        }
        self.get_contextual_type_for_object_literal_element(node, context_flags)
    }

    // Go: checker/checker.go:30616 getContextualTypeForElementExpression
    pub fn get_contextual_type_for_element_expression(
        &mut self,
        t: TypeId,
        index: i32,
        length: i32,
        first_spread_index: i32,
        last_spread_index: i32,
    ) -> TypeId {
        if t.is_nil() {
            return TypeId::NIL;
        }
        self.map_type_ex(
            t,
            &mut |c: &mut Checker, t: TypeId| -> TypeId {
                if c.is_tuple_type(t) {
                    // If index is before any spread element and within the fixed part of the contextual tuple type, return
                    // the type of the contextual tuple element.
                    if (first_spread_index < 0 || index < first_spread_index)
                        && index < c.target_tuple_type(t).fixed_length
                    {
                        let type_arg = c.type_arguments_of(t)[index as usize];
                        let is_optional = c.target_tuple_type(t).element_infos[index as usize]
                            .flags
                            .intersects(ElementFlags::OPTIONAL);
                        return c.remove_missing_type(type_arg, is_optional);
                    }
                    // When the length is known and the index is after all spread elements we compute the offset from the element
                    // to the end and the number of ending fixed elements in the contextual tuple type.
                    let mut offset = 0;
                    if length >= 0 && (last_spread_index < 0 || index > last_spread_index) {
                        offset = length - index;
                    }
                    let mut fixed_end_length = 0;
                    if offset > 0
                        && c.target_tuple_type(t)
                            .combined_flags
                            .intersects(ElementFlags::VARIABLE)
                    {
                        fixed_end_length =
                            get_end_element_count(c.target_tuple_type(t), ElementFlags::FIXED);
                    }
                    // If the offset is within the ending fixed part of the contextual tuple type, return the type of the contextual
                    // tuple element.
                    if offset > 0 && offset <= fixed_end_length {
                        let arity = c.get_type_reference_arity(t);
                        return c.type_arguments_of(t)[(arity - offset) as usize];
                    }
                    // Return a union of the possible contextual element types with no subtype reduction.
                    let mut tuple_index = c.target_tuple_type(t).fixed_length;
                    if first_spread_index >= 0 {
                        tuple_index = tuple_index.min(first_spread_index);
                    }
                    let mut end_skip_count = fixed_end_length;
                    if length >= 0 && last_spread_index >= 0 {
                        end_skip_count = fixed_end_length.min(length - last_spread_index);
                    }
                    return c.get_element_type_of_slice_of_tuple_type(
                        t,
                        tuple_index,
                        end_skip_count,
                        false, /*writing*/
                        true,  /*noReductions*/
                    );
                }
                // If element index is known and a contextual property with that name exists, return it. Otherwise return the
                // iterated or element type of the contextual type.
                if first_spread_index < 0 || index < first_spread_index {
                    let prop_type = c.get_type_of_property_of_contextual_type(
                        t,
                        &c.ast.names.intern(&index.to_string()),
                    );
                    if prop_type.is_some() {
                        return prop_type;
                    }
                }
                let undefined_type = c.undefined_type;
                c.get_iterated_type_or_element_type(
                    IterationUse::ELEMENT,
                    t,
                    undefined_type,
                    Node::NIL, /*errorNode*/
                    false,     /*checkAssignability*/
                )
            },
            true, /*noReductions*/
        )
    }

    // In a contextually typed conditional expression, the true/false expressions are contextually typed by the same type.
    // Go: checker/checker.go:30666 getContextualTypeForConditionalOperand
    pub fn get_contextual_type_for_conditional_operand(
        &mut self,
        node: Node,
        context_flags: ContextFlags,
    ) -> TypeId {
        let conditional = node.parent(self.ast);
        if node == conditional.when_true(self.ast) || node == conditional.when_false(self.ast) {
            return self.get_contextual_type(node.parent(self.ast), context_flags);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:30674 getContextualTypeForSubstitutionExpression
    pub fn get_contextual_type_for_substitution_expression(
        &mut self,
        template: Node,
        substitution_expression: Node,
    ) -> TypeId {
        if is_tagged_template_expression(self.ast, template.parent(self.ast)) {
            return self.get_contextual_type_for_argument(
                template.parent(self.ast),
                substitution_expression,
            );
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:30681 getContextualImportAttributeType
    pub fn get_contextual_import_attribute_type(&mut self, node: Node) -> TypeId {
        let get_global_import_attributes_type = self.get_global_import_attributes_type.clone();
        let import_attributes_type = get_global_import_attributes_type(self);
        self.get_type_of_property_of_contextual_type(
            import_attributes_type,
            &self.ast.names.intern(node.name(self.ast).text(self.ast)),
        )
    }

    // Go: checker/checker.go:31195 getTypeOfPropertyOfContextualType
    pub fn get_type_of_property_of_contextual_type(&mut self, t: TypeId, name: &Name) -> TypeId {
        self.get_type_of_property_of_contextual_type_ex(t, name, TypeId::NIL)
    }

    // Go: checker/checker.go:31199 getTypeOfPropertyOfContextualTypeEx
    // PERF: intern1 fix 7. The properties are looked up by id
    // (`get_type_of_concrete_property_of_contextual_type`); the text is read
    // only for a mapped type or an index info.
    pub fn get_type_of_property_of_contextual_type_ex(
        &mut self,
        t: TypeId,
        name: &Name,
        name_type: TypeId,
    ) -> TypeId {
        let key = *name;
        self.map_type_ex(
            t,
            &mut |c: &mut Checker, t: TypeId| -> TypeId {
                if c.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
                    let mut types: Vec<TypeId> = Vec::new();
                    let mut index_info_candidates: Vec<TypeId> = Vec::new();
                    let mut ignore_index_infos = false;
                    for i in 0..c.ty(t).types().len() {
                        let constituent_type = c.type_at(t, i);
                        if !c.ty(constituent_type).flags.intersects(TypeFlags::OBJECT) {
                            continue;
                        }
                        if c.is_generic_mapped_type(constituent_type)
                            && c.get_mapped_type_name_type_kind(constituent_type)
                                != MappedTypeNameTypeKind::REMAPPING
                        {
                            let substituted_type = c
                                .get_indexed_mapped_type_substituted_type_of_contextual_type(
                                    constituent_type,
                                    c.ast.names.text(&key),
                                    name_type,
                                );
                            types = c.append_contextual_property_type_constituent(
                                types,
                                substituted_type,
                            );
                            continue;
                        }
                        let property_type = c.get_type_of_concrete_property_of_contextual_type(
                            constituent_type,
                            &key,
                        );
                        if property_type.is_nil() {
                            if !ignore_index_infos {
                                index_info_candidates.push(constituent_type);
                            }
                            continue;
                        }
                        ignore_index_infos = true;
                        index_info_candidates = Vec::new();
                        types = c.append_contextual_property_type_constituent(types, property_type);
                    }
                    for candidate in index_info_candidates {
                        let index_info_type = c.get_type_from_index_infos_of_contextual_type(
                            candidate,
                            c.ast.names.text(&key),
                            name_type,
                        );
                        types =
                            c.append_contextual_property_type_constituent(types, index_info_type);
                    }
                    if types.is_empty() {
                        return TypeId::NIL;
                    }
                    if types.len() == 1 {
                        return types[0];
                    }
                    return c.get_intersection_type(&types);
                }
                if !c.ty(t).flags.intersects(TypeFlags::OBJECT) {
                    return TypeId::NIL;
                }
                if c.is_generic_mapped_type(t)
                    && c.get_mapped_type_name_type_kind(t) != MappedTypeNameTypeKind::REMAPPING
                {
                    return c.get_indexed_mapped_type_substituted_type_of_contextual_type(
                        t,
                        c.ast.names.text(&key),
                        name_type,
                    );
                }
                let result = c.get_type_of_concrete_property_of_contextual_type(t, &key);
                if result.is_some() {
                    return result;
                }
                c.get_type_from_index_infos_of_contextual_type(t, c.ast.names.text(&key), name_type)
            },
            true, /*noReductions*/
        )
    }

    // Go: checker/checker.go:31251 getIndexedMappedTypeSubstitutedTypeOfContextualType
    pub fn get_indexed_mapped_type_substituted_type_of_contextual_type(
        &mut self,
        t: TypeId,
        name: &str,
        name_type: TypeId,
    ) -> TypeId {
        let mut property_name_type = name_type;
        if property_name_type.is_nil() {
            property_name_type = self.get_string_literal_type(name);
        }
        let constraint = self.get_constraint_type_from_mapped_type(t);
        // special case for conditional types pretending to be negated types
        let mapped_name_type = self.ty(t).as_mapped_type().name_type;
        if mapped_name_type.is_some()
            && self.is_excluded_mapped_property_name(mapped_name_type, property_name_type)
            || self.is_excluded_mapped_property_name(constraint, property_name_type)
        {
            return TypeId::NIL;
        }
        let constraint_of_constraint = self.get_base_constraint_or_type(constraint);
        if !self.is_type_assignable_to(property_name_type, constraint_of_constraint) {
            return TypeId::NIL;
        }
        self.substitute_indexed_mapped_type(t, property_name_type)
    }

    // Go: checker/checker.go:31268 isExcludedMappedPropertyName
    pub fn is_excluded_mapped_property_name(
        &mut self,
        t: TypeId,
        property_name_type: TypeId,
    ) -> bool {
        if self.ty(t).flags.intersects(TypeFlags::CONDITIONAL) {
            let true_type = self.get_true_type_from_conditional_type(t);
            let reduced_true_type = self.get_reduced_type(true_type);
            if !self
                .ty(reduced_true_type)
                .flags
                .intersects(TypeFlags::NEVER)
            {
                return false;
            }
            let false_type = self.get_false_type_from_conditional_type(t);
            let check_type = self.ty(t).as_conditional_type().check_type;
            if self.get_actual_type_variable(false_type)
                != self.get_actual_type_variable(check_type)
            {
                return false;
            }
            let extends_type = self.ty(t).as_conditional_type().extends_type;
            return self.is_type_assignable_to(property_name_type, extends_type);
        }
        if self.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
            for i in 0..self.ty(t).types().len() {
                let t = self.type_at(t, i);
                if self.is_excluded_mapped_property_name(t, property_name_type) {
                    return true;
                }
            }
            return false;
        }
        false
    }

    // Go: checker/checker.go:31282 getTypeOfConcretePropertyOfContextualType
    pub fn get_type_of_concrete_property_of_contextual_type(
        &mut self,
        t: TypeId,
        name: &Name,
    ) -> TypeId {
        let prop = self.get_property_of_type_ex(
            t, name, false, /*skipObjectFunctionPropertyAugment*/
            false, /*includeTypeOnlyMembers*/
        );
        if prop.is_nil() || self.is_circular_mapped_property(prop) {
            return TypeId::NIL;
        }
        let prop_type = self.get_type_of_symbol(prop);
        let is_optional = self.sym(prop).flags.intersects(SymbolFlags::OPTIONAL);
        self.remove_missing_type(prop_type, is_optional)
    }

    // Go: checker/checker.go:31290 getTypeFromIndexInfosOfContextualType
    pub fn get_type_from_index_infos_of_contextual_type(
        &mut self,
        t: TypeId,
        name: &str,
        name_type: TypeId,
    ) -> TypeId {
        if self.is_tuple_type(t)
            && is_numeric_literal_name(name)
            && crate::jsnum::from_string(name) >= Number::new(0.0)
        {
            let fixed_length = self.target_tuple_type(t).fixed_length;
            let rest_type = self.get_element_type_of_slice_of_tuple_type(
                t,
                fixed_length,
                0,     /*endSkipCount*/
                false, /*writing*/
                true,  /*noReductions*/
            );
            if rest_type.is_some() {
                return rest_type;
            }
        }
        let mut name_type = name_type;
        if name_type.is_nil() {
            name_type = self.get_string_literal_type(name);
        }
        let infos = self.get_index_infos_of_structured_type(t);
        let index_info = self.find_applicable_index_info(&infos, name_type);
        if index_info.is_nil() {
            return TypeId::NIL;
        }
        self.index_info(index_info).value_type
    }

    // Go: checker/checker.go:31307 isCircularMappedProperty
    pub fn is_circular_mapped_property(&mut self, symbol: SymbolId) -> bool {
        if self.sym(symbol).check_flags.intersects(CheckFlags::MAPPED) {
            let resolved_type = self
                .value_symbol_links
                .get_by_id(&self.symbols, symbol)
                .resolved_type;
            return resolved_type.is_nil()
                && self.find_resolution_cycle_start_index(
                    TypeSystemEntity::Symbol(symbol),
                    TypeSystemPropertyName::TYPE,
                ) >= 0;
        }
        false
    }

    // Go: checker/checker.go:31315 appendContextualPropertyTypeConstituent
    pub fn append_contextual_property_type_constituent(
        &self,
        mut types: Vec<TypeId>,
        t: TypeId,
    ) -> Vec<TypeId> {
        // any doesn't provide any contextual information but could spoil the overall result by nullifying contextual information
        // provided by other intersection constituents so it gets replaced with `unknown` as `T & unknown` is just `T` and all
        // types computed based on the contextual information provided by other constituens are still assignable to any
        if t.is_nil() {
            return types;
        }
        if self.ty(t).flags.intersects(TypeFlags::ANY) {
            types.push(self.unknown_type);
            return types;
        }
        types.push(t);
        types
    }

    // Return the contextual type for a given expression node. During overload resolution, a contextual type may temporarily
    // be "pushed" onto a node using the contextualType property.
    // Go: checker/checker.go:31330 getApparentTypeOfContextualType
    pub fn get_apparent_type_of_contextual_type(
        &mut self,
        node: Node,
        context_flags: ContextFlags,
    ) -> TypeId {
        let contextual_type = if is_object_literal_method(self.ast, node) {
            self.get_contextual_type_for_object_literal_method(node, context_flags)
        } else {
            self.get_contextual_type(node, context_flags)
        };
        let instantiated_type =
            self.instantiate_contextual_type(contextual_type, node, context_flags);
        if instantiated_type.is_some()
            && !(context_flags.intersects(ContextFlags::NO_CONSTRAINTS)
                && self
                    .ty(instantiated_type)
                    .flags
                    .intersects(TypeFlags::TYPE_VARIABLE))
        {
            let apparent_type = self.map_type_ex(
                instantiated_type,
                &mut |c: &mut Checker, t: TypeId| -> TypeId {
                    if c.ty(t).object_flags.intersects(ObjectFlags::MAPPED) {
                        return t;
                    }
                    c.get_apparent_type(t)
                },
                true,
            );
            if self.ty(apparent_type).flags.intersects(TypeFlags::UNION)
                && is_object_literal_expression(self.ast, node)
            {
                return self.discriminate_contextual_type_by_object_members(node, apparent_type);
            } else {
                return apparent_type;
            }
        }
        TypeId::NIL
    }
}

// Go: checker/checker.go:31357 ObjectLiteralDiscriminator
// PORT: Go keeps a `c *Checker` field. The Rust `Discriminator` trait
// methods receive the checker instead, so the struct only holds the items.
#[derive(Clone, Debug, Default)]
pub struct ObjectLiteralDiscriminator {
    pub props: Vec<Node>,
    pub members: Vec<SymbolId>,
}

impl Discriminator for ObjectLiteralDiscriminator {
    // Go: checker/checker.go:31363 ObjectLiteralDiscriminator.len
    fn len(&self) -> i32 {
        (self.props.len() + self.members.len()) as i32
    }

    // Go: checker/checker.go:31367 ObjectLiteralDiscriminator.name
    fn name(&self, ast: &Ast, c: &Checker, index: i32) -> Name {
        let index = index as usize;
        if index < self.props.len() {
            return c.sym(self.props[index].symbol(ast)).name.clone();
        }
        c.sym(self.members[index - self.props.len()]).name.clone()
    }

    // Go: checker/checker.go:31374 ObjectLiteralDiscriminator.matches
    fn matches(&mut self, ast: &Ast, c: &mut Checker, index: i32, t: TypeId) -> bool {
        let index = index as usize;
        let prop_type;
        if index < self.props.len() {
            let prop = self.props[index];
            if is_property_assignment(ast, prop) {
                let initializer = prop.initializer(ast);
                if initializer.is_some() {
                    prop_type = c.get_context_free_type_of_expression(prop.initializer(ast));
                } else {
                    // PORT: Go gives a JsxAttribute without an initializer
                    // `true` here (JSX is deleted, R-11).
                    prop_type = c.true_type;
                }
            } else {
                prop_type = c.get_context_free_type_of_expression(prop.name(ast));
            }
        } else {
            prop_type = c.undefined_type;
        }
        for &s in c.ty(prop_type).distributed().iter() {
            if c.is_type_assignable_to(s, t) {
                return true;
            }
        }
        false
    }
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:31399 discriminateContextualTypeByObjectMembers
    pub fn discriminate_contextual_type_by_object_members(
        &mut self,
        node: Node,
        contextual_type: TypeId,
    ) -> TypeId {
        let key = DiscriminatedContextualTypeKey {
            node_id: node,
            type_id: contextual_type,
        };
        if let Some(&discriminated) = self.discriminated_contextual_types.get(&key) {
            if discriminated.is_some() {
                return discriminated;
            }
        }
        let mut discriminated =
            self.get_matching_union_constituent_for_object_literal(contextual_type, node);
        if discriminated.is_nil() {
            let mut discriminant_properties: Vec<Node> = Vec::new();
            for p in node.properties(self.ast).iter() {
                let symbol = p.symbol(self.ast);
                let keep = if symbol.is_nil() {
                    false
                } else if is_property_assignment(self.ast, p) {
                    let name = self.sym(symbol).name.clone();
                    self.is_possibly_discriminant_value(p.initializer(self.ast))
                        && self.is_discriminant_property(contextual_type, &name)
                } else if is_shorthand_property_assignment(self.ast, p) {
                    let name = self.sym(symbol).name.clone();
                    self.is_discriminant_property(contextual_type, &name)
                } else {
                    false
                };
                if keep {
                    discriminant_properties.push(p);
                }
            }
            let mut discriminant_members: Vec<SymbolId> = Vec::new();
            let node_members = self.sym(node.symbol(self.ast)).members;
            for s in self.get_properties_of_type(contextual_type) {
                let name = self.sym(s).name.clone();
                if self.sym(s).flags.intersects(SymbolFlags::OPTIONAL)
                    && self.symbols.get(node_members, &name).is_nil()
                    && self.is_discriminant_property(contextual_type, &name)
                {
                    discriminant_members.push(s);
                }
            }
            let mut discriminator = ObjectLiteralDiscriminator {
                props: discriminant_properties,
                members: discriminant_members,
            };
            discriminated =
                self.discriminate_type_by_discriminable_items(contextual_type, &mut discriminator);
        }
        self.discriminated_contextual_types
            .insert(key, discriminated);
        discriminated
    }

    // Go: checker/checker.go:31429 getMatchingUnionConstituentForObjectLiteral
    pub fn get_matching_union_constituent_for_object_literal(
        &mut self,
        union_type: TypeId,
        node: Node,
    ) -> TypeId {
        let key_property_name = self.get_key_property_name(union_type);
        if !key_property_name.is_empty() {
            let mut prop_node = Node::NIL;
            for p in node.properties(self.ast).iter() {
                if p.symbol(self.ast).is_some()
                    && is_property_assignment(self.ast, p)
                    && self.ast.names.text(&self.sym(p.symbol(self.ast)).name) == key_property_name
                    && self.is_possibly_discriminant_value(p.initializer(self.ast))
                {
                    prop_node = p;
                    break;
                }
            }
            if prop_node.is_some() {
                let prop_type =
                    self.get_context_free_type_of_expression(prop_node.initializer(self.ast));
                return self.get_constituent_type_for_key_type(union_type, prop_type);
            }
        }
        TypeId::NIL
    }

    // Return true if the given expression is possibly a discriminant value. We limit the kinds of
    // expressions we check to those that don't depend on their contextual type in order not to cause
    // recursive (and possibly infinite) invocations of getContextualType.
    // Go: checker/checker.go:31446 isPossiblyDiscriminantValue
    pub fn is_possibly_discriminant_value(&self, node: Node) -> bool {
        match node.kind(self.ast) {
            SyntaxKind::StringLiteral
            | SyntaxKind::NumericLiteral
            | SyntaxKind::BigIntLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::TemplateExpression
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::NullKeyword
            | SyntaxKind::Identifier
            | SyntaxKind::UndefinedKeyword => return true,
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ParenthesizedExpression => {
                return self.is_possibly_discriminant_value(node.expression(self.ast));
            }
            _ => {}
        }
        false
    }

    // If the given contextual type contains instantiable types and if a mapper representing
    // return type inferences is available, instantiate those types using that mapper.
    // Go: checker/checker.go:31461 instantiateContextualType
    pub fn instantiate_contextual_type(
        &mut self,
        contextual_type: TypeId,
        node: Node,
        context_flags: ContextFlags,
    ) -> TypeId {
        if contextual_type.is_some()
            && self.maybe_type_of_kind(contextual_type, TypeFlags::INSTANTIABLE)
        {
            let inference_context = self.get_inference_context(node);
            // If no inferences have been made, and none of the type parameters for which we are inferring
            // specify default types, nothing is gained from instantiating as type parameters would just be
            // replaced with their constraints similar to the apparent type.
            if inference_context.is_some() {
                if context_flags.intersects(ContextFlags::SIGNATURE) {
                    let inference_count =
                        self.inference_context(inference_context).inferences.len();
                    let mut has_candidates_or_default = false;
                    for i in 0..inference_count {
                        if self.has_inference_candidates_or_default(inference_context, i) {
                            has_candidates_or_default = true;
                            break;
                        }
                    }
                    if has_candidates_or_default {
                        // For contextual signatures we incorporate all inferences made so far, e.g. from return
                        // types as well as arguments to the left in a function call.
                        let non_fixing_mapper =
                            self.inference_context(inference_context).non_fixing_mapper;
                        let t =
                            self.instantiate_instantiable_types(contextual_type, non_fixing_mapper);
                        if !self.ty(t).flags.intersects(TypeFlags::ANY_OR_UNKNOWN) {
                            return t;
                        }
                    }
                }
                let return_mapper = self.inference_context(inference_context).return_mapper();
                if return_mapper.is_some() {
                    // For other purposes (e.g. determining whether to produce literal types) we only
                    // incorporate inferences made from the return type in a function call. We remove
                    // the 'boolean' type from the contextual type such that contextually typed boolean
                    // literals actually end up widening to 'boolean' (see #48363).
                    let t = self.instantiate_instantiable_types(contextual_type, return_mapper);
                    if !self.ty(t).flags.intersects(TypeFlags::ANY_OR_UNKNOWN) {
                        if self.ty(t).flags.intersects(TypeFlags::UNION) {
                            let types = self.ty(t).types_list();
                            let (regular_false_type, regular_true_type) =
                                (self.regular_false_type, self.regular_true_type);
                            if self.contains_type(&types, regular_false_type)
                                && self.contains_type(&types, regular_true_type)
                            {
                                return self.filter_type(t, &mut |c: &mut Checker, t: TypeId| {
                                    t != c.regular_false_type && t != c.regular_true_type
                                });
                            }
                        }
                        return t;
                    }
                }
            }
        }
        contextual_type
    }
    // Go: checker/checker.go:31499 instantiateInstantiableTypes
    pub fn instantiate_instantiable_types(&mut self, t: TypeId, mapper: MapperId) -> TypeId {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::INSTANTIABLE) {
            return self.instantiate_type(t, mapper);
        }
        if flags.intersects(TypeFlags::UNION) {
            let mapped =
                self.map_constituents(t, &mut |c, u| c.instantiate_instantiable_types(u, mapper));
            return self.get_union_type_ex(&mapped, UnionReduction::NONE, None, TypeId::NIL);
        }
        if flags.intersects(TypeFlags::INTERSECTION) {
            let mapped =
                self.map_constituents(t, &mut |c, u| c.instantiate_instantiable_types(u, mapper));
            return self.get_intersection_type(&mapped);
        }
        t
    }

    // Go: checker/checker.go:31516 pushCachedContextualType
    pub fn push_cached_contextual_type(&mut self, node: Node) {
        let t = self.get_contextual_type(node, ContextFlags::NONE);
        self.push_contextual_type(node, t, true /*isCache*/);
    }

    // Go: checker/checker.go:31520 pushContextualType
    pub fn push_contextual_type(&mut self, node: Node, t: TypeId, is_cache: bool) {
        self.contextual_infos.push(node, t, is_cache);
    }

    // Go: checker/checker.go:31524 popContextualType
    pub fn pop_contextual_type(&mut self) {
        self.contextual_infos.pop();
    }

    // Go: checker/checker.go:31530 findContextualNode
    pub fn find_contextual_node(&self, node: Node, include_caches: bool) -> Option<ContextualInfo> {
        self.contextual_infos.find(node, include_caches)
    }

    // Go: checker/checker.go:31541 isContextSensitive
    // Returns true if the given expression contains (at any level of nesting) a function or arrow expression
    // that is subject to contextual typing.
    pub fn is_context_sensitive(&mut self, node: Node) -> bool {
        match node.kind(self.ast) {
            SyntaxKind::FunctionExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::MethodDeclaration
            | SyntaxKind::FunctionDeclaration => {
                return self.is_context_sensitive_function_like_declaration(node);
            }
            SyntaxKind::ObjectLiteralExpression => {
                return node
                    .properties(self.ast)
                    .iter()
                    .any(|p| self.is_context_sensitive(p));
            }
            SyntaxKind::ArrayLiteralExpression => {
                return node
                    .elements(self.ast)
                    .iter()
                    .any(|e| self.is_context_sensitive(e));
            }
            SyntaxKind::ConditionalExpression => {
                return self.is_context_sensitive(node.when_true(self.ast))
                    || self.is_context_sensitive(node.when_false(self.ast));
            }
            SyntaxKind::BinaryExpression => {
                return node_kind_is(
                    self.ast,
                    node.operator_token(self.ast),
                    &[SyntaxKind::BarBarToken, SyntaxKind::QuestionQuestionToken],
                ) && (self.is_context_sensitive(node.left(self.ast))
                    || self.is_context_sensitive(node.right(self.ast)));
            }
            SyntaxKind::PropertyAssignment => {
                return self.is_context_sensitive(node.initializer(self.ast));
            }
            SyntaxKind::ParenthesizedExpression => {
                return self.is_context_sensitive(node.expression(self.ast));
            }
            SyntaxKind::YieldExpression => {
                let expression = node.expression(self.ast);
                return expression.is_some() && self.is_context_sensitive(expression);
            }
            _ => {}
        }
        false
    }

    // Go: checker/checker.go:31575 isContextSensitiveFunctionLikeDeclaration
    pub fn is_context_sensitive_function_like_declaration(&mut self, node: Node) -> bool {
        has_context_sensitive_parameters(self.ast, node)
            || self.has_context_sensitive_return_expression(node)
            || self.has_context_sensitive_yield_expression(node)
    }

    // Go: checker/checker.go:31579 hasContextSensitiveReturnExpression
    pub fn has_context_sensitive_return_expression(&mut self, node: Node) -> bool {
        if !node.type_parameters(self.ast).is_empty() || node.type_(self.ast).is_some() {
            // PORT: Go `node.TypeParameters() != nil`; NodeSlice is empty when nil.
            return false;
        }
        let body = node.body(self.ast);
        if body.is_nil() {
            return false;
        }
        if !is_block(self.ast, body) {
            return self.is_context_sensitive(body);
        }
        for_each_return_statement(self.ast, body, |statement: Node| -> bool {
            statement.expression(self.ast).is_some()
                && self.is_context_sensitive(statement.expression(self.ast))
        })
    }

    // Go: checker/checker.go:31595 hasContextSensitiveYieldExpression
    pub fn has_context_sensitive_yield_expression(&mut self, node: Node) -> bool {
        get_function_flags(self.ast, node).intersects(FunctionFlags::GENERATOR)
            && node.body(self.ast).is_some()
            && for_each_yield_expression(self.ast, node.body(self.ast), &mut |e: Node| -> bool {
                self.is_context_sensitive(e)
            })
    }

    // Go: checker/checker.go:31599 pushInferenceContext
    pub fn push_inference_context(&mut self, node: Node, context: InferenceContextId) {
        self.inference_context_infos
            .push(InferenceContextInfo { node, context });
    }

    // Go: checker/checker.go:31603 popInferenceContext
    pub fn pop_inference_context(&mut self) {
        self.inference_context_infos.pop();
    }

    // Go: checker/checker.go:31609 getInferenceContext
    pub fn get_inference_context(&self, node: Node) -> InferenceContextId {
        // Go: `slices.Backward` (ts#63902).
        for v in self.inference_context_infos.iter().rev() {
            if is_node_descendant_of(self.ast, node, v.node) {
                return v.context;
            }
        }
        InferenceContextId::NIL
    }
}
