//! `check_expression` and its cached forms, the quick type of an expression,
//! non-null checks and the main dispatch of expression forms.

use crate::prelude::*;
use submilli_tsc_core::budget::{Bound, limits::MAX_CHECK_DEPTH};

impl<'a> Checker<'a> {
    // Go: checker/checker.go:7527 checkExpressionStatement
    pub fn check_expression_statement(&mut self, node: Node) {
        // Grammar checking
        self.check_grammar_statement_in_ambient_context(node);
        self.check_expression(node.expression(self.ast));
    }

    // Returns the type of an expression. Unlike checkExpression, this function is simply concerned
    // with computing the type and may not fully check all contained sub-expressions for errors.
    // Go: checker/checker.go:7535 getTypeOfExpression
    pub fn get_type_of_expression(&mut self, node: Node) -> TypeId {
        // Don't bother caching types that require no flow analysis and are quick to compute.
        let quick_type = self.get_quick_type_of_expression(node);
        if quick_type.is_some() {
            return quick_type;
        }
        // If a type has been cached for the node, return it.
        // SUBMILLI INTERVENTION (O-130): a type cached from the union so
        // far of a loop whose analysis has ended is asked again, and the
        // check notes the analysis its type read (`holds_unfinished`,
        // `unfinished_dependency`, row `loop-incomplete-narrowing`); Go:
        // checker/checker.go:getTypeOfExpression
        if let Some(&(cached_type, dependency)) = self.flow_type_cache.get(&node) {
            if cached_type.is_some() && self.holds_unfinished(dependency) {
                return cached_type;
            }
        }
        let start_invocation_count = self.flow_invocation_count;
        let before = self.start_flow_question();
        let t = self.check_expression_ex(node, CheckMode::TYPE_ONLY);
        let dependency = self.unfinished_dependency();
        self.end_flow_question(before);
        // If control flow analysis was required to determine the type, it is worth caching.
        // SUBMILLI INTERVENTION (O-128): a type that a walk past the
        // allowance of the walks for notes may have ended is not kept
        // (`note_work_spent`); Go: checker/checker.go:getTypeOfExpression
        if self.flow_invocation_count != start_invocation_count && !self.note_work_spent() {
            // PORT: Go lazily makes the nil map; the Rust map always exists.
            self.flow_type_cache.insert(node, (t, dependency));
        }
        t
    }

    // Returns the type of an expression. Unlike checkExpression, this function is simply concerned
    // with computing the type and may not fully check all contained sub-expressions for errors.
    // Go: checker/checker.go:7559 getQuickTypeOfExpression
    pub fn get_quick_type_of_expression(&mut self, node: Node) -> TypeId {
        let expr = skip_parentheses(self.ast, node);
        if is_await_expression(self.ast, expr) {
            let t = self.get_quick_type_of_expression(expr.expression(self.ast));
            if t.is_some() {
                return self.get_awaited_type(t);
            }
            return TypeId::NIL;
        }
        // Optimize for the common case of a call to a function with a single non-generic call
        // signature where we can just fetch the return type without checking the arguments.
        if is_call_expression(self.ast, expr)
            && expr.expression(self.ast).kind(self.ast) != SyntaxKind::SuperKeyword
            && !is_require_call(
                self.ast, expr, true, /*requireStringLiteralLikeArgument*/
            )
            && !self.is_symbol_or_symbol_for_call(expr)
            && !is_import_call(self.ast, expr)
        {
            if is_call_chain(self.ast, expr) {
                return self.get_return_type_of_single_non_generic_signature_of_call_chain(expr);
            }
            let func_type = self.check_non_null_expression(expr.expression(self.ast));
            return self
                .get_return_type_of_single_non_generic_signature(func_type, SignatureKind::CALL);
        }
        if is_new_expression(self.ast, expr) {
            let func_type = self.check_non_null_expression(expr.expression(self.ast));
            return self.get_return_type_of_single_non_generic_signature(
                func_type,
                SignatureKind::CONSTRUCT,
            );
        }
        if is_assertion_expression(self.ast, expr)
            && !is_const_type_reference(self.ast, expr.type_(self.ast))
        {
            return self.get_type_from_type_node(expr.type_(self.ast));
        }
        if is_literal_expression(self.ast, node) || is_boolean_literal(self.ast, node) {
            return self.check_expression(node);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:7585 getReturnTypeOfSingleNonGenericSignature
    pub fn get_return_type_of_single_non_generic_signature(
        &mut self,
        func_type: TypeId,
        kind: SignatureKind,
    ) -> TypeId {
        let signature = self.get_single_signature(func_type, kind, true /*allowMembers*/);
        if signature.is_some() && self.sig(signature).type_parameters.is_empty() {
            return self.get_return_type_of_signature(signature);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:7593 getReturnTypeOfSingleNonGenericSignatureOfCallChain
    pub fn get_return_type_of_single_non_generic_signature_of_call_chain(
        &mut self,
        expr: Node,
    ) -> TypeId {
        let func_type = self.check_expression(expr.expression(self.ast));
        let non_optional_type =
            self.get_optional_expression_type(func_type, expr.expression(self.ast));
        let return_type =
            self.get_return_type_of_single_non_generic_signature(func_type, SignatureKind::CALL);
        if return_type.is_some() {
            return self.propagate_optional_type_marker(
                return_type,
                expr,
                non_optional_type != func_type,
            );
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:7603 checkNonNullExpression
    pub fn check_non_null_expression(&mut self, node: Node) -> TypeId {
        let t = self.check_expression(node);
        self.check_non_null_type(t, node)
    }

    // Go: checker/checker.go:7607 checkNonNullType
    pub fn check_non_null_type(&mut self, t: TypeId, node: Node) -> TypeId {
        self.check_non_null_type_with_reporter(
            t,
            node,
            &mut |c: &mut Checker, n: Node, facts: TypeFacts| {
                c.report_object_possibly_null_or_undefined_error(n, facts)
            },
        )
    }

    // Go: checker/checker.go:7611 checkNonNullTypeWithReporter
    pub fn check_non_null_type_with_reporter(
        &mut self,
        t: TypeId,
        node: Node,
        report_error: &mut dyn FnMut(&mut Checker, Node, TypeFacts),
    ) -> TypeId {
        if self.strict_null_checks && self.ty(t).flags.intersects(TypeFlags::UNKNOWN) {
            if is_entity_name_expression(self.ast, node) {
                // PORT: checker `entityNameToString(node)` is
                // `ast.EntityNameToString(node, scanner.GetTextOfNode)`.
                let node_text =
                    entity_name_to_string(self.ast, node, Some(&|n| get_text_of_node(self.ast, n)));
                if node_text.len() < 100 {
                    self.error(node, diag::X_0_is_of_type_unknown, args![node_text]);
                    return self.error_type;
                }
            }
            self.error(node, diag::Object_is_of_type_unknown, args![]);
            return self.error_type;
        }
        let facts = self.get_type_facts(t, TypeFacts::IS_UNDEFINED_OR_NULL);
        if facts.intersects(TypeFacts::IS_UNDEFINED_OR_NULL) {
            report_error(self, node, facts);
            let non_nullable = self.get_non_nullable_type(t);
            if self
                .ty(non_nullable)
                .flags
                .intersects(TypeFlags::NULLABLE | TypeFlags::NEVER)
            {
                return self.error_type;
            }
            return non_nullable;
        }
        t
    }

    // Go: checker/checker.go:7635 checkNonNullNonVoidType
    pub fn check_non_null_non_void_type(&mut self, t: TypeId, node: Node) -> TypeId {
        let non_null_type = self.check_non_null_type(t, node);
        if self.ty(non_null_type).flags.intersects(TypeFlags::VOID) {
            if is_entity_name_expression(self.ast, node) {
                // PORT: checker `entityNameToString(node)`, see above.
                let node_text =
                    entity_name_to_string(self.ast, node, Some(&|n| get_text_of_node(self.ast, n)));
                if is_identifier(self.ast, node) && node_text == "undefined" {
                    self.error(
                        node,
                        diag::The_value_0_cannot_be_used_here,
                        args![node_text],
                    );
                    return non_null_type;
                }
                if node_text.len() < 100 {
                    self.error(node, diag::X_0_is_possibly_undefined, args![node_text]);
                    return non_null_type;
                }
            }
            self.error(node, diag::Object_is_possibly_undefined, args![]);
        }
        non_null_type
    }

    // Go: checker/checker.go:7654 reportObjectPossiblyNullOrUndefinedError
    pub fn report_object_possibly_null_or_undefined_error(&mut self, node: Node, facts: TypeFacts) {
        let mut node_text = String::new();
        if is_entity_name_expression(self.ast, node) {
            // PORT: checker `entityNameToString(node)`, see above.
            node_text =
                entity_name_to_string(self.ast, node, Some(&|n| get_text_of_node(self.ast, n)));
        }
        if node.kind(self.ast) == SyntaxKind::NullKeyword {
            self.error(node, diag::The_value_0_cannot_be_used_here, args!["null"]);
            return;
        }
        if !node_text.is_empty() && node_text.len() < 100 {
            if is_identifier(self.ast, node) && node_text == "undefined" {
                self.error(
                    node,
                    diag::The_value_0_cannot_be_used_here,
                    args!["undefined"],
                );
                return;
            }
            let message = if facts.intersects(TypeFacts::IS_UNDEFINED) {
                if facts.intersects(TypeFacts::IS_NULL) {
                    diag::X_0_is_possibly_null_or_undefined
                } else {
                    diag::X_0_is_possibly_undefined
                }
            } else {
                diag::X_0_is_possibly_null
            };
            self.error(node, message, args![node_text]);
        } else {
            let message = if facts.intersects(TypeFacts::IS_UNDEFINED) {
                if facts.intersects(TypeFacts::IS_NULL) {
                    diag::Object_is_possibly_null_or_undefined
                } else {
                    diag::Object_is_possibly_undefined
                }
            } else {
                diag::Object_is_possibly_null
            };
            self.error(node, message, args![]);
        }
    }

    // Go: checker/checker.go:7682 checkExpressionWithContextualType
    pub fn check_expression_with_contextual_type(
        &mut self,
        node: Node,
        contextual_type: TypeId,
        inference_context: InferenceContextId,
        check_mode: CheckMode,
    ) -> TypeId {
        let context_node = self.get_context_node(node);
        self.push_contextual_type(context_node, contextual_type, false /*isCache*/);
        self.push_inference_context(context_node, inference_context);
        let inferential = if inference_context.is_some() {
            CheckMode::INFERENTIAL
        } else {
            CheckMode::NORMAL
        };
        let mut t =
            self.check_expression_ex(node, check_mode | CheckMode::CONTEXTUAL | inferential);
        // In CheckMode.Inferential we collect intra-expression inference sites to process before fixing any type
        // parameters. This information is no longer needed after the call to checkExpression.
        // PORT: Go sets the slice to nil; an empty Vec is the Rust nil.
        if inference_context.is_some()
            && !self
                .inference_context(inference_context)
                .intra_expression_inference_sites()
                .is_empty()
        {
            self.inference_context_mut(inference_context)
                .rare_mut()
                .intra_expression_inference_sites = Vec::new();
        }
        // We strip literal freshness when an appropriate contextual type is present such that contextually typed
        // literals always preserve their literal types (otherwise they might widen during type inference). An alternative
        // here would be to not mark contextually typed literals as fresh in the first place.
        if self.maybe_type_of_kind(t, TypeFlags::LITERAL) && {
            let instantiated =
                self.instantiate_contextual_type(contextual_type, node, ContextFlags::NONE);
            self.is_literal_of_contextual_type(t, instantiated)
        } {
            t = self.get_regular_type_of_literal_type(t);
        }
        self.pop_inference_context();
        self.pop_contextual_type();
        t
    }

    // Go: checker/checker.go:7703 getContextNode
    // PORT: Go also maps JSX attributes to their element (deleted, R-11).
    pub fn get_context_node(&self, node: Node) -> Node {
        node
    }

    // Go: checker/checker.go:7711 checkExpressionCached
    pub fn check_expression_cached(&mut self, node: Node) -> TypeId {
        self.check_expression_cached_ex(node, CheckMode::NORMAL)
    }

    // Go: checker/checker.go:7715 checkExpressionCachedEx
    pub fn check_expression_cached_ex(&mut self, node: Node, check_mode: CheckMode) -> TypeId {
        if check_mode != CheckMode::NORMAL {
            return self.check_expression_ex(node, check_mode);
        }
        if self.type_node_links.get(node).resolved_type.is_nil() {
            // When computing a type that we're going to cache, we need to ignore any ongoing control flow
            // analysis because variables may have transient types in indeterminable states. Moving flowLoopStart
            // to the top of the stack ensures all transient types are computed from a known point.
            // PORT: Go nil-assigns the stack and cache; `mem::take` leaves them empty.
            let save_flow_loop_stack = std::mem::take(&mut self.flow_loop_stack);
            let save_flow_type_cache = std::mem::take(&mut self.flow_type_cache);
            // SUBMILLI INTERVENTION (O-130): the check from a known point
            // reads no enclosing loop's union: its note is its own, and the
            // enclosing one is given back as it was (row
            // `loop-incomplete-narrowing`); Go: checker/checker.go:checkExpressionCachedEx
            let save_flow_unfinished_note = self.start_flow_question();
            let t = self.check_expression_ex(node, check_mode);
            self.restore_flow_question(save_flow_unfinished_note);
            self.type_node_links.get(node).resolved_type = t;
            self.flow_type_cache = save_flow_type_cache;
            self.flow_loop_stack = save_flow_loop_stack;
        }
        self.type_node_links.get(node).resolved_type
    }

    // Returns the type of an expression. Unlike checkExpression, this function is simply concerned
    // with computing the type and may not fully check all contained sub-expressions for errors.
    // It is intended for uses where you know there is no contextual type,
    // and requesting the contextual type might cause a circularity or other bad behaviour.
    // It sets the contextual type of the node to any before calling getTypeOfExpression.
    // Go: checker/checker.go:7740 getContextFreeTypeOfExpression
    pub fn get_context_free_type_of_expression(&mut self, node: Node) -> TypeId {
        if let Some(&cached) = self.context_free_types.get(&node) {
            if cached.is_some() {
                return cached;
            }
        }
        let any_type = self.any_type;
        self.push_contextual_type(node, any_type, false /*isCache*/);
        let t = self.check_expression_ex(node, CheckMode::SKIP_CONTEXT_SENSITIVE);
        self.context_free_types.insert(node, t);
        self.pop_contextual_type();
        t
    }
}

// PORT: Go `hasInferenceCandidates(info)` (inference.go) inlined as a local
// helper on the Rust `InferenceInfo` value, because the Go `[]*InferenceInfo`
// slices used here are not all owned by one inference context.
fn info_has_inference_candidates(info: &InferenceInfo) -> bool {
    !info.candidates().is_empty() || !info.contra_candidates().is_empty()
}

/// What `enter_check_expression` saved for `exit_check_expression`: Go
/// `saveCurrentNode`.
pub struct EnteredExpression {
    save_current_node: Node,
    // SUBMILLI INTERVENTION (D-230): the token that pairs the end of this
    // check with its start in the typed facts' table, so a record is made
    // by the check that started it; Go: checker.go:checkExpressionEx
    facts: usize,
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:7751 checkExpression
    pub fn check_expression(&mut self, node: Node) -> TypeId {
        self.check_expression_ex(node, CheckMode::NORMAL)
    }

    // Go: checker/checker.go:7755 checkExpressionEx
    // PORT: the steps before and after `check_expression_worker` are
    // `enter_check_expression` and `exit_check_expression`, which the binary
    // frames (`check_binary_like_expression`) also run for an operand.
    // PORT: Go bounds the checks within each other by its stack alone, which
    // a type that depends on itself overflows, `[{ x: b } = {}] = b`. Past
    // `Bound::CheckDepth` every check has the error type at once, so that
    // the checks around it end, and the program ends in the limit (D-2055).
    pub fn check_expression_ex(&mut self, node: Node, check_mode: CheckMode) -> TypeId {
        let depth = self.check_depth.saturating_add(1);
        if depth > MAX_CHECK_DEPTH && !self.is_check_too_deep {
            let ast = self.ast;
            let _ = ast.budget().check_at(Bound::CheckDepth, depth, || {
                crate::ast::node_span(ast, node)
            });
            self.is_check_too_deep = true;
        }
        // PORT: nor does a program that is out of work check any
        // (`checker::work`, D-2112).
        if self.is_check_too_deep || self.out_of_work() {
            return self.error_type;
        }
        self.check_depth = depth;
        let saved = self.enter_check_expression(node);
        let uninstantiated_type = self.check_expression_worker(node, check_mode);
        let t = self.exit_check_expression(node, uninstantiated_type, check_mode, saved);
        self.check_depth = depth.saturating_sub(1);
        t
    }

    /// The start of `check_expression_ex` (Go checker.go:7756-7761):
    /// `currentNode` and `instantiationCount = 0`. Go's trace event went with
    /// tracing (DEL-004).
    #[inline(always)]
    pub fn enter_check_expression(&mut self, node: Node) -> EnteredExpression {
        let save_current_node = self.current_node;
        self.current_node = node;
        self.instantiation_count = 0;
        // SUBMILLI INTERVENTION (D-230): the typed facts' table is told
        // that the check of `node` starts, so that the records of one
        // check reach the table together; it returns at once in `pin`
        // mode and changes no type or diagnostic; Go:
        // checker.go:checkExpressionEx
        let facts = self.enter_expression(node);
        // SUBMILLI INTERVENTION (O-130): the check is charged within a
        // charged loop analysis (`charge_checked_expression`, row
        // `loop-incomplete-narrowing`); Go: checker.go:checkExpressionEx
        self.charge_checked_expression();
        EnteredExpression {
            save_current_node,
            facts,
        }
    }

    /// The end of `check_expression_ex` (Go checker.go:7763-7768) for the
    /// type that `check_expression_worker` gave.
    #[inline(always)]
    pub fn exit_check_expression(
        &mut self,
        node: Node,
        uninstantiated_type: TypeId,
        check_mode: CheckMode,
        saved: EnteredExpression,
    ) -> TypeId {
        let t = self.instantiate_type_with_single_generic_call_signature(
            node,
            uninstantiated_type,
            check_mode,
        );
        if self.is_const_enum_object_type(t) {
            self.check_const_enum_access(node, t);
        }
        // SUBMILLI INTERVENTION (D-230): the recording point (D-156) is
        // given the token of the check's start, and ends that check in
        // the typed facts' table; Go: checker.go:checkExpressionEx
        self.record_expression(node, t, check_mode, saved.facts);
        self.current_node = saved.save_current_node;
        t
    }

    // Go: checker/checker.go:7771 checkConstEnumAccess
    pub fn check_const_enum_access(&mut self, node: Node, t: TypeId) {
        // enum object type for const enums are only permitted in:
        // - 'left' in property access
        // - 'object' in indexed access
        // - target in rhs of import statement
        let parent = node.parent(self.ast);
        let ok = is_property_access_expression(self.ast, parent)
            && parent.expression(self.ast) == node
            || is_element_access_expression(self.ast, parent)
                && parent.expression(self.ast) == node
            || ((is_identifier(self.ast, node) || is_qualified_name(self.ast, node))
                && is_in_right_side_of_import_or_export_assignment(self.ast, node)
                || is_type_query_node(self.ast, parent) && parent.expr_name(self.ast) == node)
            || is_export_specifier(self.ast, parent); // We allow reexporting const enums
        if !ok {
            self.error(
                node,
                diag::X_const_enums_can_only_be_used_in_property_or_index_access_expressions_or_the_right_hand_side_of_an_import_declaration_or_export_assignment_or_type_query,
                args![],
            );
        }
        // --verbatimModuleSyntax only gets checked here when the enum usage does not
        // resolve to an import, because imports of ambient const enums get checked
        // separately in `checkAliasSymbol`.
        if self.compiler_options.isolated_modules.is_true()
            || self.compiler_options.verbatim_module_syntax.is_true()
                && ok
                && self
                    .resolve_name(
                        node,
                        get_first_identifier(self.ast, node).text(self.ast),
                        SymbolFlags::ALIAS,
                        None,
                        false,
                        true,
                    )
                    .is_nil()
        {
            let t_symbol = self.ty(t).symbol;
            debug_assert!(self.sym(t_symbol).flags.intersects(SymbolFlags::CONST_ENUM));
            let const_enum_declaration = self.sym(t_symbol).value_declaration;
            // PORT: Go does not report a const enum of the output of a project
            // reference that preserves const enums
            // (`GetProjectReferenceFromOutputDts`); DEL-012 deleted project
            // references.
            if const_enum_declaration
                .flags(self.ast)
                .intersects(NodeFlags::AMBIENT)
                && !is_valid_type_only_alias_use_site(self.ast, node)
            {
                let flag_name = self.get_isolated_modules_like_flag_name();
                self.error(
                    node,
                    diag::Cannot_access_ambient_const_enums_when_0_is_enabled,
                    args![flag_name],
                );
            }
        }
    }

    // Go: checker/checker.go:7797 instantiateTypeWithSingleGenericCallSignature
    pub fn instantiate_type_with_single_generic_call_signature(
        &mut self,
        node: Node,
        t: TypeId,
        check_mode: CheckMode,
    ) -> TypeId {
        if !check_mode.intersects(CheckMode::INFERENTIAL | CheckMode::SKIP_GENERIC_FUNCTIONS) {
            return t;
        }
        let call_signature =
            self.get_single_signature(t, SignatureKind::CALL, true /*allowMembers*/);
        let construct_signature =
            self.get_single_signature(t, SignatureKind::CONSTRUCT, true /*allowMembers*/);
        let signature = if call_signature.is_some() {
            call_signature
        } else {
            construct_signature
        };
        if signature.is_nil() || self.sig(signature).type_parameters.is_empty() {
            return t;
        }
        let contextual_type =
            self.get_apparent_type_of_contextual_type(node, ContextFlags::NO_CONSTRAINTS);
        if contextual_type.is_nil() {
            return t;
        }
        // SUBMILLI INTERVENTION (O-254): nothing tests a contextual type, so
        // `void` leaves it as at the pin (`hook_void_left_out`, row
        // `void-member-narrowing`); Go:
        // checker/checker.go:instantiateTypeWithSingleGenericCallSignature
        let contextual_type = self.hook_void_left_out(contextual_type);
        let non_nullable_contextual_type = self.get_non_nullable_type(contextual_type);
        let contextual_signature = self.get_single_signature(
            non_nullable_contextual_type,
            if call_signature.is_some() {
                SignatureKind::CALL
            } else {
                SignatureKind::CONSTRUCT
            },
            false, /*allowMembers*/
        );
        if contextual_signature.is_nil()
            || !self.sig(contextual_signature).type_parameters.is_empty()
        {
            return t;
        }
        if check_mode.intersects(CheckMode::SKIP_GENERIC_FUNCTIONS) {
            self.skipped_generic_function(node, check_mode);
            return self.any_function_type;
        }
        let context = self.get_inference_context(node);
        // We have an expression that is an argument of a generic function for which we are performing
        // type argument inference. The expression is of a function type with a single generic call
        // signature and a contextual function type with a single non-generic call signature. Now check
        // if the outer function returns a function type with a single non-generic call signature and
        // if some of the outer function type parameters have no inferences so far. If so, we can
        // potentially add inferred type parameters to the outer function return type.
        let mut return_signature = SignatureId::NIL;
        let context_signature = self.inference_context(context).signature;
        if context_signature.is_some() {
            let return_type = self.get_return_type_of_signature(context_signature);
            if return_type.is_some() {
                return_signature = self.get_single_call_or_construct_signature(return_type);
            }
        }
        if return_signature.is_some()
            && self.sig(return_signature).type_parameters.is_empty()
            && !self
                .inference_context(context)
                .inferences
                .iter()
                .all(info_has_inference_candidates)
        {
            // Instantiate the signature with its own type parameters as type arguments, possibly
            // renaming the type parameters to ensure they have unique names.
            let signature_type_parameters = self.sig(signature).type_parameters.clone();
            let unique_type_parameters =
                self.get_unique_type_parameters(context, &signature_type_parameters);
            let instantiated_signature = self
                .get_signature_instantiation_without_filling_in_type_arguments(
                    signature,
                    &unique_type_parameters,
                );
            // Infer from the parameters of the instantiated signature to the parameters of the
            // contextual signature starting with an empty set of inference candidates.
            let fresh_inferences: Vec<InferenceInfo> = self
                .inference_context(context)
                .inferences
                .iter()
                .map(|info| new_inference_info(info.type_parameter))
                .collect();
            // PORT: Go passes a fresh `[]*InferenceInfo` slice to `inferTypes`. Rust
            // `inferTypes` takes an inference context id and infers into its
            // `inferences`, so the fresh list lives in a scratch context cloned from
            // `context`. `inferTypes` reads only the inference list.
            let mut scratch = self.inference_context(context).clone();
            scratch.inferences = fresh_inferences.into_boxed_slice();
            let inferences = InferenceContextId(self.inference_contexts.len() as u32);
            self.inference_contexts.push(scratch);
            self.apply_to_parameter_types(
                instantiated_signature,
                contextual_signature,
                &mut |c: &mut Checker, source: TypeId, target: TypeId| {
                    c.infer_types(
                        inferences,
                        source,
                        target,
                        InferencePriority::NONE,
                        true, /*contravariant*/
                    );
                },
            );
            if self
                .inference_context(inferences)
                .inferences
                .iter()
                .any(info_has_inference_candidates)
            {
                // We have inference candidates, indicating that one or more type parameters are referenced
                // in the parameter types of the contextual signature. Now also infer from the return type.
                self.apply_to_return_types(
                    instantiated_signature,
                    contextual_signature,
                    &mut |c: &mut Checker, source: TypeId, target: TypeId| {
                        c.infer_types(inferences, source, target, InferencePriority::NONE, false);
                    },
                );
                // If the type parameters for which we produced candidates do not have any inferences yet,
                // we adopt the new inference candidates and add the type parameters of the expression type
                // to the set of inferred type parameters for the outer function return type.
                // PORT: Go `hasOverlappingInferences(context.inferences, inferences)` inlined.
                let has_overlapping = {
                    let a = &self.inference_context(context).inferences;
                    let b = &self.inference_context(inferences).inferences;
                    (0..a.len()).any(|i| {
                        info_has_inference_candidates(&a[i]) && info_has_inference_candidates(&b[i])
                    })
                };
                if !has_overlapping {
                    // PORT: Go `c.mergeInferences(context.inferences, inferences)` inlined.
                    // Go shares the `*InferenceInfo` pointer; the scratch context is
                    // discarded, so a clone of the value is equivalent.
                    let source_infos = self.inference_context(inferences).inferences.clone();
                    {
                        let target_infos = &mut self.inference_context_mut(context).inferences;
                        for i in 0..target_infos.len() {
                            if !info_has_inference_candidates(&target_infos[i])
                                && info_has_inference_candidates(&source_infos[i])
                            {
                                target_infos[i] = source_infos[i].clone();
                            }
                        }
                    }
                    // PORT: Go `core.Concatenate` returns a new slice whenever
                    // `uniqueTypeParameters` is not empty (the fresh slice from
                    // getUniqueTypeParameters itself, or a copy).
                    // An empty append leaves the list as it is, so it makes no
                    // `rare` box.
                    if !unique_type_parameters.is_empty() {
                        let origin = self.new_type_parameters_origin();
                        let rare = self.inference_context_mut(context).rare_mut();
                        rare.inferred_type_parameters_origin = origin;
                        rare.inferred_type_parameters
                            .extend(unique_type_parameters.iter().copied());
                    }
                    return self.get_or_create_type_from_signature(instantiated_signature);
                }
            }
        }
        // TODO: The signature may reference any outer inference contexts, but we map pop off and then apply new inference contexts,
        // and thus get different inferred types. That this is cached on the *first* such attempt is not currently an issue, since expression
        // types *also* get cached on the first pass. If we ever properly speculate, though, the cached "isolatedSignatureType" signature
        // field absolutely needs to be included in the list of speculative caches.
        let instantiated = self.instantiate_signature_in_context_of(
            signature,
            contextual_signature,
            context,
            None,
        );
        self.get_or_create_type_from_signature(instantiated)
    }

    // Go: checker/checker.go:7869 getOuterInferenceTypeParameters
    pub fn get_outer_inference_type_parameters(&self) -> Vec<TypeId> {
        let mut result: Vec<TypeId> = Vec::new();
        for i in 0..self.inference_context_infos.len() {
            let context = self.inference_context_infos[i].context;
            if context.is_some() {
                for info in &self.inference_context(context).inferences {
                    result.push(info.type_parameter);
                }
            }
        }
        result
    }

    // Go: checker/checker.go:7882 getUniqueTypeParameters
    pub fn get_unique_type_parameters(
        &mut self,
        context: InferenceContextId,
        type_parameters: &[TypeId],
    ) -> Vec<TypeId> {
        let mut old_type_parameters: Vec<TypeId> = Vec::new();
        let mut new_type_parameters: Vec<TypeId> = Vec::new();
        let mut result: Vec<TypeId> = Vec::with_capacity(type_parameters.len());
        for &tp in type_parameters {
            let name = self.sym(self.ty(tp).symbol).name.clone();
            let inferred_type_parameters = self
                .inference_context(context)
                .inferred_type_parameters()
                .to_vec();
            if self.has_type_parameter_with_name(&inferred_type_parameters, &name)
                || self.has_type_parameter_with_name(&result, &name)
            {
                let mut combined = inferred_type_parameters.clone();
                combined.extend(result.iter().copied());
                let new_name =
                    self.get_unique_type_parameter_name(&combined, self.ast.names.text(&name));
                let symbol = self.new_symbol(
                    SymbolFlags::TYPE_PARAMETER,
                    self.ast.names.intern(&new_name),
                );
                let new_type_parameter = self.new_type_parameter(symbol);
                self.ty_mut(new_type_parameter)
                    .as_type_parameter_mut()
                    .target = tp;
                old_type_parameters.push(tp);
                new_type_parameters.push(new_type_parameter);
                result.push(new_type_parameter);
            } else {
                result.push(tp);
            }
        }
        if !new_type_parameters.is_empty() {
            let mapper = self.new_type_mapper(&old_type_parameters, &new_type_parameters);
            for &tp in &new_type_parameters {
                self.ty_mut(tp).as_type_parameter_mut().mapper = mapper;
            }
        }
        result
    }

    // Go: checker/checker.go:7909 hasTypeParameterByName
    pub fn has_type_parameter_by_name(&self, type_parameters: &[TypeId], name: &str) -> bool {
        self.ast
            .names
            .find(name)
            .is_some_and(|name| self.has_type_parameter_with_name(type_parameters, &name))
    }

    /// `has_type_parameter_by_name` for a caller that holds the `Name`.
    fn has_type_parameter_with_name(&self, type_parameters: &[TypeId], name: &Name) -> bool {
        type_parameters
            .iter()
            .any(|&tp| self.sym(self.ty(tp).symbol).name == *name)
    }

    // Go: checker/checker.go:7915 getUniqueTypeParameterName
    pub fn get_unique_type_parameter_name(
        &self,
        type_parameters: &[TypeId],
        base_name: &str,
    ) -> String {
        let mut base_name = base_name;
        while base_name.len() > 1 && {
            let last = base_name.as_bytes()[base_name.len() - 1];
            last >= b'0' && last <= b'9'
        } {
            base_name = &base_name[..base_name.len() - 1];
        }
        let mut index = 1;
        loop {
            let augmented_name = format!("{}{}", base_name, index);
            if !self.has_type_parameter_by_name(type_parameters, &augmented_name) {
                return augmented_name;
            }
            index += 1;
        }
    }

    // Go: checker/checker.go:7929 checkExpressionWorker
    pub fn check_expression_worker(&mut self, node: Node, check_mode: CheckMode) -> TypeId {
        match node.kind(self.ast) {
            SyntaxKind::Identifier => return self.check_identifier(node, check_mode),
            SyntaxKind::PrivateIdentifier => return self.check_private_identifier_expression(node),
            SyntaxKind::ThisKeyword => return self.check_this_expression(node),
            SyntaxKind::SuperKeyword => return self.check_super_expression(node),
            SyntaxKind::NullKeyword => return self.null_widening_type,
            SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral => {
                if self.is_skip_direct_inference_node(node) {
                    return self.blocked_string_type;
                }
                let t = self.get_string_literal_type(node.text(self.ast));
                return self.get_fresh_type_of_literal_type(t);
            }
            SyntaxKind::NumericLiteral => {
                self.check_grammar_numeric_literal(node);
                let t =
                    self.get_number_literal_type(crate::jsnum::from_string(node.text(self.ast)));
                return self.get_fresh_type_of_literal_type(t);
            }
            SyntaxKind::BigIntLiteral => {
                let value = self.big_int_of_literal(node.text(self.ast), false /*negative*/);
                let t = self.get_big_int_literal_type(value);
                return self.get_fresh_type_of_literal_type(t);
            }
            SyntaxKind::TrueKeyword => return self.true_type,
            SyntaxKind::FalseKeyword => return self.false_type,
            SyntaxKind::TemplateExpression => return self.check_template_expression(node),
            SyntaxKind::RegularExpressionLiteral => {
                return self.check_regular_expression_literal(node);
            }
            SyntaxKind::ArrayLiteralExpression => {
                return self.check_array_literal(node, check_mode);
            }
            SyntaxKind::ObjectLiteralExpression => {
                return self.check_object_literal(node, check_mode);
            }
            SyntaxKind::PropertyAccessExpression => {
                return self
                    .check_property_access_expression(node, check_mode, false /*writeOnly*/);
            }
            SyntaxKind::QualifiedName => return self.check_qualified_name(node, check_mode),
            SyntaxKind::ElementAccessExpression => {
                return self.check_indexed_access(node, check_mode);
            }
            SyntaxKind::CallExpression => {
                if is_import_call(self.ast, node) {
                    return self.check_import_call_expression(node);
                }
                return self.check_call_expression(node, check_mode);
            }
            SyntaxKind::NewExpression => return self.check_call_expression(node, check_mode),
            SyntaxKind::TaggedTemplateExpression => {
                return self.check_tagged_template_expression(node);
            }
            SyntaxKind::ParenthesizedExpression => {
                return self.check_parenthesized_expression(node, check_mode);
            }
            SyntaxKind::ClassExpression => return self.check_class_expression(node),
            SyntaxKind::FunctionExpression | SyntaxKind::ArrowFunction => {
                return self.check_function_expression_or_object_literal_method(node, check_mode);
            }
            SyntaxKind::TypeAssertionExpression | SyntaxKind::AsExpression => {
                return self.check_assertion(node, check_mode);
            }
            SyntaxKind::TypeOfExpression => return self.check_type_of_expression(node),
            SyntaxKind::NonNullExpression => return self.check_non_null_assertion(node),
            SyntaxKind::ExpressionWithTypeArguments => {
                return self.check_expression_with_type_arguments(node);
            }
            SyntaxKind::SatisfiesExpression => return self.check_satisfies_expression(node),
            SyntaxKind::MetaProperty => return self.check_meta_property(node),
            SyntaxKind::DeleteExpression => return self.check_delete_expression(node),
            SyntaxKind::VoidExpression => return self.check_void_expression(node),
            SyntaxKind::AwaitExpression => return self.check_await_expression(node),
            SyntaxKind::PrefixUnaryExpression => return self.check_prefix_unary_expression(node),
            SyntaxKind::PostfixUnaryExpression => return self.check_postfix_unary_expression(node),
            SyntaxKind::BinaryExpression => return self.check_binary_expression(node, check_mode),
            SyntaxKind::ConditionalExpression => {
                return self.check_conditional_expression(node, check_mode);
            }
            SyntaxKind::SpreadElement => return self.check_spread_expression(node, check_mode),
            SyntaxKind::OmittedExpression => return self.undefined_widening_type,
            SyntaxKind::YieldExpression => return self.check_yield_expression(node),
            SyntaxKind::SyntheticExpression => return self.check_synthetic_expression(node),
            _ => {}
        }
        self.error_type
    }
}
