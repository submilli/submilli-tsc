//! Checks a call-like expression and caches its resolved signature.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:8458 checkImportCallExpression
    pub fn check_import_call_expression(&mut self, node: Node) -> TypeId {
        // Check grammar of dynamic import
        self.check_grammar_import_call_expression(node);
        let args = node.arguments(self.ast).to_vec();
        if args.is_empty() {
            // No call arguments exist, so there are no child expressions to check.
            return self.create_promise_return_type(node, self.any_type);
        }
        let specifier = args[0];
        let specifier_type = self.check_expression_cached(specifier);
        let mut options_type = TypeId::NIL;
        if args.len() > 1 {
            options_type = self.check_expression_cached(args[1]);
        }
        // Even though multiple arguments is grammatically incorrect, type-check extra arguments for completion
        for i in 2..args.len() {
            self.check_expression_cached(args[i]);
        }
        if self
            .ty(specifier_type)
            .flags
            .intersects(TypeFlags::NULLABLE)
            || !self.is_type_assignable_to(specifier_type, self.string_type)
        {
            let type_string = self.type_to_string_exported(specifier_type);
            self.error(
                specifier,
                diag::Dynamic_import_s_specifier_must_be_of_type_string_but_here_has_type_0,
                args![type_string],
            );
        }
        let mut import_attributes_type = TypeId::NIL;
        if options_type.is_some() {
            let import_call_options_type = self.get_global_import_call_options_type_checked();
            if import_call_options_type != self.empty_object_type {
                let nullable =
                    self.get_nullable_type(import_call_options_type, TypeFlags::UNDEFINED);
                self.check_type_assignable_to(options_type, nullable, args[1], None);
            }
            if is_object_literal_expression(self.ast, args[1]) {
                for prop in args[1].properties(self.ast) {
                    if is_property_assignment(self.ast, prop)
                        && is_identifier(self.ast, prop.name(self.ast))
                        && prop.name(self.ast).text(self.ast) == "assert"
                    {
                        self.error(
                            prop.name(self.ast),
                            diag::Import_assertions_have_been_replaced_by_import_attributes_Use_with_instead_of_assert,
                            args![],
                        );
                        break;
                    }
                }
            }
            import_attributes_type = self.get_type_of_property_of_type(options_type, &Name::WITH);
        }
        // ts#63915 (checker.go:8498)
        if is_source_phase_import_call(self.ast, node) {
            let abstract_module_source_type = self.get_global_abstract_module_source_type();
            return self.create_promise_return_type(node, abstract_module_source_type);
        }
        // resolveExternalModuleName will return undefined if the moduleReferenceExpression is not a string literal
        let module_symbol = self.resolve_external_module_name(
            node,
            specifier,
            false, /*ignoreErrors*/
            import_attributes_type,
        );
        if module_symbol.is_some() {
            let es_module_symbol =
                self.resolve_external_module_symbol(module_symbol, true /*dontResolveAlias*/);
            if es_module_symbol.is_some() {
                let es_module_type = self.get_type_of_symbol(es_module_symbol);
                let synthetic_type = self.get_type_with_synthetic_default_import_type(
                    es_module_type,
                    es_module_symbol,
                    module_symbol,
                    specifier,
                );
                return self.create_promise_return_type(node, synthetic_type);
            }
        }
        self.create_promise_return_type(node, self.any_type)
    }

    /**
     * Syntactically and semantically checks a call or new expression.
     * @param node The call/new expression to be checked.
     * @returns On success, the expression's signature's return type. On failure, anyType.
     */
    // Go: checker/checker.go:8521 checkCallExpression
    pub fn check_call_expression(&mut self, node: Node, check_mode: CheckMode) -> TypeId {
        self.check_grammar_type_arguments(node, node.type_argument_list(self.ast));
        let signature =
            self.get_resolved_signature(node, None /*candidatesOutArray*/, check_mode);
        if signature == self.resolving_signature {
            // CheckMode.SkipGenericFunctions is enabled and this is a call to a generic function that
            // returns a function type. We defer checking and return silentNeverType.
            return self.silent_never_type;
        }
        self.check_deprecated_signature(signature, node);
        if node.expression(self.ast).kind(self.ast) == SyntaxKind::SuperKeyword {
            return self.void_type;
        }
        if is_new_expression(self.ast, node) {
            let declaration = self.sig(signature).declaration;
            if declaration.is_some()
                && !is_constructor_declaration(self.ast, declaration)
                && !is_construct_signature_declaration(self.ast, declaration)
                && !is_constructor_type_node(self.ast, declaration)
            {
                // When resolved signature is a call signature (and not a construct signature) the result type is any
                if self.no_implicit_any {
                    self.error(
                        node,
                        diag::X_new_expression_whose_target_lacks_a_construct_signature_implicitly_has_an_any_type,
                        args![],
                    );
                }
                return self.any_type;
            }
        }
        let return_type = self.get_return_type_of_signature(signature);
        // SUBMILLI INTERVENTION (D-1168): the value of `Object.assign` is its
        // target with the sources' own properties (`hook_object_assign`,
        // rows `object-assign-primitive-source`, O-215,
        // `object-assign-nullish-source`, O-216,
        // `object-assign-instance-source`, O-217, and
        // `object-assign-record-source`, O-596); Go:
        // checker/checker.go:checkCallExpression
        let return_type = self.hook_object_assign(signature, return_type);
        // Treat any call to the global 'Symbol' function that is part of a const variable or readonly property
        // as a fresh unique symbol literal type.
        if self
            .ty(return_type)
            .flags
            .intersects(TypeFlags::ES_SYMBOL_LIKE)
            && self.is_symbol_or_symbol_for_call(node)
        {
            return self.get_es_symbol_like_type_for_node(walk_up_parenthesized_expressions(
                self.ast,
                node.parent(self.ast),
            ));
        }
        if is_call_expression(self.ast, node)
            && node.question_dot_token(self.ast).is_nil()
            && is_expression_statement(self.ast, node.parent(self.ast))
            && self.ty(return_type).flags.intersects(TypeFlags::VOID)
            && self.get_type_predicate_of_signature(signature).is_some()
        {
            if !is_dotted_name(self.ast, node.expression(self.ast)) {
                self.error(
                    node.expression(self.ast),
                    diag::Assertions_require_the_call_target_to_be_an_identifier_or_qualified_name,
                    args![],
                );
            } else if self.get_effects_signature(node).is_nil() {
                // PORT: Go adds the diagnostic (`c.error`), then `getTypeOfDottedName`
                // adds related info to the stored one (#4825: it can be an equal one
                // added before). The stored `&mut Diagnostic` cannot be kept across
                // that walk, so the walk runs first and collects the related info,
                // and it goes on the stored diagnostic after the add. The add still
                // compares the diagnostic without this info, as in Go.
                let mut related_info = Vec::new();
                self.get_type_of_dotted_name(node.expression(self.ast), Some(&mut related_info));
                let diagnostic = new_diagnostic_for_node(self.ast,
                    node.expression(self.ast),
                    diag::Assertions_require_every_name_in_the_call_target_to_be_declared_with_an_explicit_type_annotation,
                    args![],
                );
                if let Some(diagnostic) = self.add_diagnostic(diagnostic) {
                    for related in related_info {
                        diagnostic.add_related_info(Some(related));
                    }
                }
            }
        }
        return_type
    }

    // Go: checker/checker.go:8568 checkDeprecatedSignature
    pub fn check_deprecated_signature(&mut self, sig: SignatureId, node: Node) {
        if self
            .sig(sig)
            .flags
            .intersects(SignatureFlags::IS_SIGNATURE_CANDIDATE_FOR_OVERLOAD_FAILURE)
        {
            return;
        }
        let declaration = self.sig(sig).declaration;
        if declaration.is_some() && self.is_deprecated_declaration(declaration) {
            let suggestion_node = self.get_deprecated_suggestion_node(node);
            let name = try_get_property_access_or_identifier_to_string(
                self.ast,
                get_invoked_expression(self.ast, node),
            );
            let signature_string = self.signature_to_string(sig);
            self.add_deprecated_suggestion_with_signature(
                suggestion_node,
                declaration,
                &name,
                &signature_string,
            );
        }
    }

    // Go: checker/checker.go:8579 addDeprecatedSuggestionWithSignature
    pub fn add_deprecated_suggestion_with_signature(
        &mut self,
        location: Node,
        declaration: Node,
        deprecated_entity: &str,
        signature_string: &str,
    ) -> Diagnostic {
        let message = if !deprecated_entity.is_empty() {
            diag::The_signature_0_of_1_is_deprecated
        } else {
            diag::X_0_is_deprecated
        };
        let diagnostic = new_diagnostic_for_node(
            self.ast,
            location,
            message,
            args![signature_string, deprecated_entity],
        );
        self.add_deprecated_suggestion_worker(&[declaration], diagnostic)
    }

    // Go: checker/checker.go:8585 isSymbolOrSymbolForCall
    pub fn is_symbol_or_symbol_for_call(&mut self, node: Node) -> bool {
        if !is_call_expression(self.ast, node) {
            return false;
        }
        let mut left = node.expression(self.ast);
        if is_property_access_expression(self.ast, left)
            && left.name(self.ast).text(self.ast) == "for"
        {
            left = left.expression(self.ast);
        }
        if !is_identifier(self.ast, left) || left.text(self.ast) != "Symbol" {
            return false;
        }
        // make sure `Symbol` is the global symbol
        let global_es_symbol = self.get_global_es_symbol_constructor_symbol_or_nil();
        if global_es_symbol.is_nil() {
            return false;
        }
        global_es_symbol
            == self.resolve_name(
                left,
                "Symbol",
                SymbolFlags::VALUE,
                None,  /*nameNotFoundMessage*/
                false, /*isUse*/
                false,
            )
    }

    /**
     * Resolve a signature of a given call-like expression.
     * @param node a call-like expression to try resolve a signature for
     * @param candidatesOutArray an array of signature to be filled in by the function. It is passed by signature help in the language service;
     *    the function will fill it up with appropriate candidate signatures
     * @return a signature of the call-like expression or undefined if one can't be found
     */
    // Go: checker/checker.go:8611 getResolvedSignature
    pub fn get_resolved_signature(
        &mut self,
        node: Node,
        candidates_out_array: Option<&mut Vec<SignatureId>>,
        check_mode: CheckMode,
    ) -> SignatureId {
        // If getResolvedSignature has already been called, we will have cached the resolvedSignature.
        // However, it is possible that either candidatesOutArray was not passed in the first time,
        // or that a different candidatesOutArray was passed in. Therefore, we need to redo the work
        // to correctly fill the candidatesOutArray.
        let cached = self.signature_links.get(node).resolved_signature;
        if cached.is_some() && cached != self.resolving_signature && candidates_out_array.is_none()
        {
            return cached;
        }
        let save_resolution_start = self.resolution_start;
        if cached.is_nil() {
            // If we haven't already done so, temporarily reset the resolution stack. This allows us to
            // handle "inverted" situations where, for example, an API client asks for the type of a symbol
            // containined in a function call argument whose contextual type depends on the symbol itself
            // through resolution of the containing function call. By resetting the resolution stack we'll
            // retry the symbol type resolution with the resolvingSignature marker in place to suppress
            // the contextual type circularity.
            self.resolution_start = self.type_resolutions.len() as i32;
        }
        let resolving_signature = self.resolving_signature;
        self.signature_links.get(node).resolved_signature = resolving_signature;
        let mut result = self.resolve_signature(node, candidates_out_array, check_mode);
        self.resolution_start = save_resolution_start;
        // When CheckMode.SkipGenericFunctions is set we use resolvingSignature to indicate that call
        // resolution should be deferred.
        if result != self.resolving_signature {
            // if the signature resolution originated on a node that itself depends on the contextual type
            // then it's possible that the resolved signature might not be the same as the one that would be computed in source order
            // since resolving such signature leads to resolving the potential outer signature, its arguments and thus the very same signature
            // it's possible that this inner resolution sets the resolvedSignature first.
            // In such a case we ignore the local result and reuse the correct one that was cached.
            let links_resolved = self.signature_links.get(node).resolved_signature;
            if links_resolved != self.resolving_signature {
                result = links_resolved;
            }
            // If signature resolution originated in control flow type analysis (for example to compute the
            // assigned type in a flow assignment) we don't cache the result as it may be based on temporary
            // types from the control flow analysis.
            if self.flow_loop_stack.is_empty() {
                self.signature_links.get(node).resolved_signature = result;
            } else {
                self.signature_links.get(node).resolved_signature = cached;
                // SUBMILLI INTERVENTION (D-1364): the record of the check has
                // it (`note_loop_signature`); Go:
                // checker/checker.go:getResolvedSignature
                self.note_loop_signature(node, result);
            }
        }
        result
    }

    // Go: checker/checker.go:8657 resolveSignature
    pub fn resolve_signature(
        &mut self,
        node: Node,
        candidates_out_array: Option<&mut Vec<SignatureId>>,
        check_mode: CheckMode,
    ) -> SignatureId {
        match node.kind(self.ast) {
            SyntaxKind::CallExpression => {
                return self.resolve_call_expression(node, candidates_out_array, check_mode);
            }
            SyntaxKind::NewExpression => {
                return self.resolve_new_expression(node, candidates_out_array, check_mode);
            }
            SyntaxKind::TaggedTemplateExpression => {
                return self.resolve_tagged_template_expression(
                    node,
                    candidates_out_array,
                    check_mode,
                );
            }
            SyntaxKind::BinaryExpression => {
                return self.resolve_instanceof_expression(node, candidates_out_array, check_mode);
            }
            _ => {}
        }
        panic!("Unhandled case in resolveSignature")
    }

    // Go: checker/checker.go:10256 checkTaggedTemplateExpression
    pub fn check_tagged_template_expression(&mut self, node: Node) -> TypeId {
        if !self.check_grammar_tagged_template_chain(node) {
            self.check_grammar_type_arguments(node, node.type_argument_list(self.ast));
        }
        let signature = self.get_resolved_signature(node, None, CheckMode::NORMAL);
        self.check_deprecated_signature(signature, node);
        self.get_return_type_of_signature(signature)
    }
}
