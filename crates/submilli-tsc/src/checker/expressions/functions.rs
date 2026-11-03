//! Function expressions and object literal methods: contextual signatures and
//! assignment of contextual parameter types.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:10337 checkFunctionExpressionOrObjectLiteralMethod
    pub fn check_function_expression_or_object_literal_method(
        &mut self,
        node: Node,
        check_mode: CheckMode,
    ) -> TypeId {
        self.check_node_deferred(node);
        if is_function_expression(self.ast, node) {
            self.check_collisions_for_declaration_name(node, node.name(self.ast));
        }
        if check_mode.intersects(CheckMode::SKIP_CONTEXT_SENSITIVE)
            && self.is_context_sensitive(node)
        {
            // Skip parameters, return signature with return type that retains noncontextual parts so inferences can still be drawn in an early stage
            if node.type_(self.ast).is_nil() && !has_context_sensitive_parameters(self.ast, node) {
                // Return plain anyFunctionType if there is no possibility we'll make inferences from the return type
                let contextual_signature = self.get_contextual_signature(node);
                if contextual_signature.is_some() {
                    let contextual_return_type =
                        self.get_return_type_of_signature(contextual_signature);
                    if self.could_contain_type_variables(contextual_return_type) {
                        if let Some(&cached) = self.context_free_types.get(&node) {
                            return cached;
                        }
                        let return_type = self.get_return_type_from_body(node, check_mode);
                        let return_only_signature = self.new_signature(
                            SignatureFlags::IS_NON_INFERRABLE,
                            Node::NIL,
                            &[],           /*typeParameters*/
                            SymbolId::NIL, /*thisParameter*/
                            &[],
                            return_type,
                            TypePredicateId::NIL, /*resolvedTypePredicate*/
                            0,
                        );
                        let return_only_type = self.new_anonymous_type(
                            node.symbol(self.ast),
                            SymbolTable::NIL,
                            &[return_only_signature],
                            &[],
                            &[],
                        );
                        self.ty_mut(return_only_type).object_flags |=
                            ObjectFlags::NON_INFERRABLE_TYPE;
                        self.context_free_types.insert(node, return_only_type);
                        return return_only_type;
                    }
                }
            }
            return self.any_function_type;
        }
        // Grammar checking
        let has_grammar_error = self.check_grammar_function_like_declaration(node);
        if !has_grammar_error && is_function_expression(self.ast, node) {
            self.check_grammar_for_generator(node);
        }
        self.contextually_check_function_expression_or_object_literal_method(node, check_mode);
        let symbol = self.get_symbol_of_declaration(node);
        self.get_type_of_symbol(symbol)
    }

    // Go: checker/checker.go:10378 contextuallyCheckFunctionExpressionOrObjectLiteralMethod
    pub fn contextually_check_function_expression_or_object_literal_method(
        &mut self,
        node: Node,
        check_mode: CheckMode,
    ) {
        // Check if function expression is contextually typed and assign parameter types if so.
        if !self
            .node_links
            .get(node)
            .flags
            .intersects(NodeCheckFlags::CONTEXT_CHECKED)
        {
            let contextual_signature = self.get_contextual_signature(node);
            // If a type check is started at a function expression that is an argument of a function call, obtaining the
            // contextual type may recursively get back to here during overload resolution of the call. If so, we will have
            // already assigned contextual types.
            if !self
                .node_links
                .get(node)
                .flags
                .intersects(NodeCheckFlags::CONTEXT_CHECKED)
            {
                self.node_links.get(node).flags |= NodeCheckFlags::CONTEXT_CHECKED;
                let symbol = self.get_symbol_of_declaration(node);
                let symbol_type = self.get_type_of_symbol(symbol);
                let signature = self
                    .get_signatures_of_type(symbol_type, SignatureKind::CALL)
                    .first()
                    .copied()
                    .unwrap_or(SignatureId::NIL);
                if signature.is_nil() {
                    return;
                }
                if self.is_context_sensitive(node) {
                    if contextual_signature.is_some() {
                        let inference_context = self.get_inference_context(node);
                        let mut instantiated_contextual_signature = SignatureId::NIL;
                        if check_mode.intersects(CheckMode::INFERENTIAL) {
                            self.infer_from_annotated_parameters_and_return(
                                signature,
                                contextual_signature,
                                inference_context,
                            );
                            let rest_type = self.get_effective_rest_type(contextual_signature);
                            if rest_type.is_some()
                                && self
                                    .ty(rest_type)
                                    .flags
                                    .intersects(TypeFlags::TYPE_PARAMETER)
                            {
                                let non_fixing_mapper =
                                    self.inference_context(inference_context).non_fixing_mapper;
                                instantiated_contextual_signature = self
                                    .instantiate_signature(contextual_signature, non_fixing_mapper);
                            }
                        }
                        if instantiated_contextual_signature.is_nil() {
                            if inference_context.is_some() {
                                let mapper = self.inference_context(inference_context).mapper;
                                instantiated_contextual_signature =
                                    self.instantiate_signature(contextual_signature, mapper);
                            } else {
                                instantiated_contextual_signature = contextual_signature;
                            }
                        }
                        self.assign_contextual_parameter_types(
                            signature,
                            instantiated_contextual_signature,
                        );
                    } else {
                        // Force resolution of all parameter types such that the absence of a contextual type is consistently reflected.
                        self.assign_non_contextual_parameter_types(signature);
                    }
                } else if contextual_signature.is_some()
                    && node.type_parameter_list(self.ast).is_nil()
                    && self.sig(contextual_signature).parameters.len()
                        > node.parameters(self.ast).len()
                {
                    // PORT: Go `node.TypeParameters() == nil` is nil exactly when the list is nil.
                    let inference_context = self.get_inference_context(node);
                    if check_mode.intersects(CheckMode::INFERENTIAL) {
                        self.infer_from_annotated_parameters_and_return(
                            signature,
                            contextual_signature,
                            inference_context,
                        );
                    }
                }
                if contextual_signature.is_some()
                    && self.get_return_type_from_annotation(node).is_nil()
                    && self.sig(signature).resolved_return_type.is_nil()
                {
                    // resolvedReturnType is cached indefinitely, so the return type here has to be computed without CheckModeSkipContextSensitive;
                    // otherwise anyFunctionType could leak as part of the computed (and cached) return type.
                    let return_type = self.get_return_type_from_body(
                        node,
                        check_mode.without(CheckMode::SKIP_CONTEXT_SENSITIVE),
                    );
                    if self.sig(signature).resolved_return_type.is_nil() {
                        self.sig_mut(signature).resolved_return_type = return_type;
                    }
                }
                self.check_signature_declaration(node);
            }
        }
    }

    // Go: checker/checker.go:10434 checkFunctionExpressionOrObjectLiteralMethodDeferred
    pub fn check_function_expression_or_object_literal_method_deferred(&mut self, node: Node) {
        let function_flags = get_function_flags(self.ast, node);
        let return_type = self.get_return_type_from_annotation(node);
        self.check_all_code_paths_in_non_void_function_return_or_throw(node, return_type);
        let body = node.body(self.ast);
        if body.is_some() {
            if node.type_(self.ast).is_nil() {
                // There are some checks that are only performed in getReturnTypeFromBody, that may produce errors
                // we need. An example is the noImplicitAny errors resulting from widening the return expression
                // of a function. Because checking of function expression bodies is deferred, there was never an
                // appropriate time to do this during the main walk of the file (see the comment at the top of
                // checkFunctionExpressionBodies). So it must be done now.
                let signature = self.get_signature_from_declaration(node);
                self.get_return_type_of_signature(signature);
            }
            if is_block(self.ast, body) {
                self.check_source_element(body);
            } else {
                // From within an async function you can return either a non-promise value or a promise. Any
                // Promise/A+ compatible implementation will always assimilate any foreign promise, so we
                // should not be checking assignability of a promise to the return type. Instead, we need to
                // check assignability of the awaited type of the expression body against the promised type of
                // its return type annotation.
                let expr_type = self.check_expression(body);
                if return_type.is_some() {
                    let return_or_promised_type =
                        self.unwrap_return_type(return_type, function_flags);
                    if return_or_promised_type.is_some() {
                        self.check_return_expression(
                            node,
                            return_or_promised_type,
                            body,
                            body,
                            expr_type,
                            false,
                        );
                    }
                }
            }
        }
    }

    // Go: checker/checker.go:10467 inferFromAnnotatedParametersAndReturn
    pub fn infer_from_annotated_parameters_and_return(
        &mut self,
        sig: SignatureId,
        context: SignatureId,
        inference_context: InferenceContextId,
    ) {
        let length = self.sig(sig).parameters.len()
            - if self.signature_has_rest_parameter(sig) {
                1
            } else {
                0
            };
        for i in 0..length {
            let parameter = self.sig(sig).parameters[i];
            let declaration = self.sym(parameter).value_declaration;
            let type_node = declaration.type_(self.ast);
            if type_node.is_some() {
                let declared = self.get_type_from_type_node(type_node);
                let source = self.add_optionality_ex(
                    declared,
                    false, /*isProperty*/
                    is_optional_declaration(self.ast, declaration),
                );
                let target = self.get_type_at_position(context, i as i32);
                self.infer_types(
                    inference_context,
                    source,
                    target,
                    InferencePriority::NONE,
                    false,
                );
            }
        }
        let declaration = self.sig(sig).declaration();
        if declaration.is_some() {
            let return_type_node = declaration.type_(self.ast);
            if return_type_node.is_some() {
                let source = self.get_type_from_type_node(return_type_node);
                let target = self.get_return_type_of_signature(context);
                self.infer_types(
                    inference_context,
                    source,
                    target,
                    InferencePriority::NONE,
                    false,
                );
            }
        }
    }

    // Go: checker/checker.go:10492 getContextualSignature
    // Return the contextual signature for a given expression node. A contextual type provides a
    // contextual signature if it has a single call signature and if that call signature is non-generic.
    // If the contextual type is a union type, get the signature from each type possible and if they are
    // all identical ignoring their return type, the result is same signature but with return type as
    // union type of return types from these signatures
    pub fn get_contextual_signature(&mut self, node: Node) -> SignatureId {
        let t = self.get_apparent_type_of_contextual_type(node, ContextFlags::SIGNATURE);
        if t.is_nil() {
            return SignatureId::NIL;
        }
        if !self.ty(t).flags.intersects(TypeFlags::UNION) {
            return self.get_contextual_call_signature(t, node);
        }
        let mut signature_list: Vec<SignatureId> = Vec::new();
        let types = self.ty(t).types_list();
        for current in types {
            let signature = self.get_contextual_call_signature(current, node);
            if signature.is_some() {
                if !signature_list.is_empty()
                    && self.compare_signatures_identical(
                        signature_list[0],
                        signature,
                        false, /*partialMatch*/
                        true,  /*ignoreThisTypes*/
                        true,  /*ignoreReturnTypes*/
                        &mut |c: &mut Checker, s: TypeId, t: TypeId| {
                            c.compare_types_identical(s, t)
                        },
                    ) == Ternary::FALSE
                {
                    // Signatures aren't identical, do not use
                    return SignatureId::NIL;
                }
                // Use this signature for contextual union signature
                signature_list.push(signature);
            }
        }
        match signature_list.len() {
            0 => return SignatureId::NIL,
            1 => return signature_list[0],
            _ => {}
        }
        // Result is union of signatures collected (return type is union of return types of this signature set)
        self.create_union_signature(signature_list[0], &signature_list)
    }
    // Go: checker/checker.go:10523 createUnionSignature
    pub fn create_union_signature(
        &mut self,
        sig: SignatureId,
        union_signatures: &[SignatureId],
    ) -> SignatureId {
        let result = self.clone_signature(sig);
        let s = self.sig_mut(result);
        s.composite = Some(Rc::new(CompositeSignature {
            is_union: true,
            signatures: union_signatures.to_vec(),
        }));
        s.target = SignatureId::NIL;
        s.mapper = MapperId::NIL;
        result
    }

    // If the given type is an object or union type with a single signature, and if that signature has at
    // least as many parameters as the given function, return the signature. Otherwise return undefined.
    // Go: checker/checker.go:10533 getContextualCallSignature
    // PERF: portonly1 item 6. Go `core.Filter` (checker.go:10535) returns
    // the input slice when every element passes and copies only otherwise.
    // The port collected the passing signatures into a new Vec each call.
    pub fn get_contextual_call_signature(&mut self, t: TypeId, node: Node) -> SignatureId {
        let signatures = self.get_signatures_of_type(t, SignatureKind::CALL);
        let mut filtered: Option<Vec<SignatureId>> = None;
        for (i, &s) in signatures.iter().enumerate() {
            let applicable = !self.is_arity_smaller(s, node);
            match &mut filtered {
                Some(list) if applicable => list.push(s),
                Some(_) => {}
                None if !applicable => filtered = Some(signatures[..i].to_vec()),
                None => {}
            }
        }
        let applicable_by_arity: &[SignatureId] = filtered.as_deref().unwrap_or(&signatures[..]);
        if applicable_by_arity.len() == 1 {
            return applicable_by_arity[0];
        }
        self.get_intersected_signatures(applicable_by_arity)
    }

    // Go: checker/checker.go:10542 getIntersectedSignatures
    pub fn get_intersected_signatures(&mut self, signatures: &[SignatureId]) -> SignatureId {
        if !self.no_implicit_any {
            return SignatureId::NIL;
        }
        let mut combined = SignatureId::NIL;
        for sig in signatures.iter().copied() {
            if combined == sig || combined.is_nil() {
                combined = sig;
            } else {
                let combined_type_parameters = self.sig(combined).type_parameters.clone();
                let sig_type_parameters = self.sig(sig).type_parameters.clone();
                if self.compare_type_parameters_identical(
                    &combined_type_parameters,
                    &sig_type_parameters,
                ) {
                    combined = self.combine_union_or_intersection_member_signatures(
                        combined, sig, false, /*isUnion*/
                    );
                } else {
                    return SignatureId::NIL;
                }
            }
        }
        combined
    }

    /** If the contextual signature has fewer parameters than the function expression, do not use it */
    // Go: checker/checker.go:10561 isAritySmaller
    pub fn is_arity_smaller(&mut self, signature: SignatureId, target: Node) -> bool {
        let parameters = target.parameters(self.ast);
        let mut target_parameter_count: i32 = 0;
        while (target_parameter_count as usize) < parameters.len() {
            let param = parameters.get(target_parameter_count as usize);
            // PERF: portonly1 item 6. Go reads the three fields of the
            // parameter struct (checker.go:10564 isAritySmaller); `parameter_parts`
            // reads them with one node data load, not one lookup each.
            let stops = match parameter_parts(self.ast, param) {
                Some(parts) => {
                    parts.initializer.is_some()
                        || parts.question_token.is_some()
                        || parts.dot_dot_dot_token.is_some()
                }
                None => {
                    param.initializer(self.ast).is_some()
                        || param.question_token(self.ast).is_some()
                        || has_dot_dot_dot_token(self.ast, param)
                }
            };
            if stops {
                break;
            }
            target_parameter_count += 1;
        }
        if parameters.len() != 0 && is_this_parameter(self.ast, parameters.get(0)) {
            target_parameter_count -= 1;
        }
        !self.has_effective_rest_parameter(signature)
            && self.get_parameter_count(signature) < target_parameter_count
    }

    // Go: checker/checker.go:10577 assignContextualParameterTypes
    pub fn assign_contextual_parameter_types(&mut self, sig: SignatureId, context: SignatureId) {
        if !self.sig(context).type_parameters.is_empty() {
            if !self.sig(sig).type_parameters.is_empty() {
                // This signature has already has a contextual inference performed and cached on it
                return;
            }
            let context_type_parameters = self.sig(context).type_parameters.clone();
            let origin = self.share_type_parameters_origin(context);
            let s = self.sig_mut(sig);
            s.type_parameters = context_type_parameters;
            s.type_parameters_origin = origin;
        }
        let context_this_parameter = self.sig(context).this_parameter;
        if context_this_parameter.is_some() {
            let parameter = self.sig(sig).this_parameter;
            let parameter_value_declaration = if parameter.is_some() {
                self.sym(parameter).value_declaration
            } else {
                Node::NIL
            };
            if parameter.is_nil()
                || parameter_value_declaration.is_some()
                    && parameter_value_declaration.type_(self.ast).is_nil()
            {
                if parameter.is_nil() {
                    let this_parameter = self
                        .create_symbol_with_type(context_this_parameter, TypeId::NIL /*type*/);
                    self.sig_mut(sig).this_parameter = this_parameter;
                }
                let this_parameter = self.sig(sig).this_parameter;
                let t = self.get_type_of_symbol(context_this_parameter);
                self.assign_parameter_type(this_parameter, t);
            }
        }
        let has_rest = self.signature_has_rest_parameter(sig);
        let length = self.sig(sig).parameters.len() - if has_rest { 1 } else { 0 };
        for i in 0..length {
            let parameter = self.sig(sig).parameters[i];
            let declaration = self.sym(parameter).value_declaration;
            if declaration.type_(self.ast).is_nil() {
                let mut t = self.try_get_type_at_position(context, i as i32);
                if t.is_some() && declaration.initializer(self.ast).is_some() {
                    let mut initializer_type = self.check_declaration_initializer(
                        declaration,
                        CheckMode::NORMAL,
                        TypeId::NIL,
                    );
                    if !self.is_type_assignable_to(initializer_type, t) {
                        initializer_type = self.get_widened_literal_type_for_initializer(
                            declaration,
                            initializer_type,
                        );
                        if self.is_type_assignable_to(t, initializer_type) {
                            t = initializer_type;
                        }
                    }
                }
                self.assign_parameter_type(parameter, t);
            }
        }
        if self.signature_has_rest_parameter(sig) {
            // parameter might be a transient symbol generated by use of `arguments` in the function body.
            let parameter = self.sig(sig).parameters.last().copied().unwrap_or_default();
            let value_declaration = self.sym(parameter).value_declaration;
            let check_flags = self.sym(parameter).check_flags;
            if value_declaration.is_some() && value_declaration.type_(self.ast).is_nil()
                || value_declaration.is_nil() && check_flags.intersects(CheckFlags::DEFERRED_TYPE)
            {
                let contextual_parameter_type =
                    self.get_rest_type_at_position(context, length as i32, false);
                self.assign_parameter_type(parameter, contextual_parameter_type);
            }
        }
    }

    // Go: checker/checker.go:10623 assignNonContextualParameterTypes
    pub fn assign_non_contextual_parameter_types(&mut self, signature: SignatureId) {
        let this_parameter = self.sig(signature).this_parameter;
        if this_parameter.is_some() {
            self.assign_parameter_type(this_parameter, TypeId::NIL);
        }
        let parameters = self.sig(signature).parameters.clone();
        for parameter in parameters {
            self.assign_parameter_type(parameter, TypeId::NIL);
        }
    }

    // Go: checker/checker.go:10632 assignParameterType
    pub fn assign_parameter_type(&mut self, parameter: SymbolId, contextual_type: TypeId) {
        if self
            .value_symbol_links
            .get_by_id(&self.symbols, parameter)
            .resolved_type
            .is_some()
        {
            return;
        }
        let declaration = self.sym(parameter).value_declaration;
        let mut t = contextual_type;
        if t.is_nil() {
            if declaration.is_some() {
                t = self.get_widened_type_for_variable_like_declaration(
                    declaration,
                    true, /*reportErrors*/
                );
            } else {
                t = self.get_type_of_symbol(parameter);
            }
        }
        let is_optional = declaration.is_some()
            && declaration.initializer(self.ast).is_nil()
            && is_optional_declaration(self.ast, declaration);
        let resolved_type = self.add_optionality_ex(t, false, is_optional);
        self.value_symbol_links
            .get_by_id(&self.symbols, parameter)
            .resolved_type = resolved_type;
        if declaration.is_some() && !is_identifier(self.ast, declaration.name(self.ast)) {
            // if inference didn't come up with anything but unknown, fall back to the binding pattern if present.
            if self
                .value_symbol_links
                .get_by_id(&self.symbols, parameter)
                .resolved_type
                == self.unknown_type
            {
                let binding_pattern_type =
                    self.get_type_from_binding_pattern(declaration.name(self.ast), false, false);
                self.value_symbol_links
                    .get_by_id(&self.symbols, parameter)
                    .resolved_type = binding_pattern_type;
            }
            let resolved_type = self
                .value_symbol_links
                .get_by_id(&self.symbols, parameter)
                .resolved_type;
            self.assign_binding_element_types(declaration.name(self.ast), resolved_type);
        }
    }

    // When contextual typing assigns a type to a parameter that contains a binding pattern, we also need to push
    // the destructured type into the contained binding elements.
    // Go: checker/checker.go:10658 assignBindingElementTypes
    pub fn assign_binding_element_types(&mut self, pattern: Node, parent_type: TypeId) {
        for element in pattern.elements(self.ast).iter() {
            let name = element.name(self.ast);
            if name.is_some() {
                let t = self.get_binding_element_type_from_parent_type(
                    element,
                    parent_type,
                    false, /*noTupleBoundsCheck*/
                );
                if is_identifier(self.ast, name) {
                    let symbol = self.get_symbol_of_declaration(element);
                    self.value_symbol_links
                        .get_by_id(&self.symbols, symbol)
                        .resolved_type = t;
                } else {
                    self.assign_binding_element_types(name, t);
                }
            }
        }
    }
}
