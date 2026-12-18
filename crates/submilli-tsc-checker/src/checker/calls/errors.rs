//! Reports a failed call: the candidate for the error, arity messages and
//! elaboration of why a signature does not apply.

use crate::diagnostics::Message;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:9720 getCandidateForOverloadFailure
    // No signature was applicable. We have already reported the errors for the invalid signature.
    // PORT: Go mutates the caller's `candidates` slice (see pickLongestCandidateSignature), so it
    // is `&mut [SignatureId]`.
    pub fn get_candidate_for_overload_failure(
        &mut self,
        node: Node,
        candidates: &mut [SignatureId],
        args: &[Node],
        has_candidates_out_array: bool,
        check_mode: CheckMode,
    ) -> SignatureId {
        // Else should not have called this.
        self.check_node_deferred(node);
        // Normally we will combine overloads. Skip this if they have type parameters since that's hard to combine.
        // Don't do this if there is a `candidatesOutArray`,
        // because then we want the chosen best candidate to be one of the overloads, not a combination.
        if has_candidates_out_array
            || candidates.len() == 1
            || candidates
                .iter()
                .any(|&s| !self.sig(s).type_parameters.is_empty())
        {
            return self.pick_longest_candidate_signature(node, candidates, args, check_mode);
        }
        // SUBMILLI INTERVENTION (D-924): the unions of the failed overloads'
        // parameter types are noted by no absorbed value (they hold no
        // value, and the call is already an error). Go:
        // checker/checker.go:getCandidateForOverloadFailure.
        self.with_absorbing_held(|c| c.create_union_of_signatures_for_overload_failure(candidates))
    }

    // Go: checker/checker.go:9732 pickLongestCandidateSignature
    pub fn pick_longest_candidate_signature(
        &mut self,
        node: Node,
        candidates: &mut [SignatureId],
        args: &[Node],
        check_mode: CheckMode,
    ) -> SignatureId {
        // Pick the longest signature. This way we can get a contextual type for cases like:
        //     declare function f(a: { xa: number; xb: number; }, b: number);
        //     f({ |
        // Also, use explicitly-supplied type arguments if they are provided, so we can get a contextual signature in cases like:
        //     declare function f<T>(k: keyof T);
        //     f<Foo>("
        let mut arg_count = args.len() as i32;
        if let Some(apparent_argument_count) = self.apparent_argument_count {
            arg_count = apparent_argument_count;
        }
        let best_index = self.get_longest_candidate_index(candidates, arg_count);
        let candidate = candidates[best_index as usize];
        let type_parameters = self.sig(candidate).type_parameters.clone();
        if type_parameters.is_empty() {
            return candidate;
        }
        let type_argument_nodes: Vec<Node> =
            if self.call_like_expression_may_have_type_arguments(node) {
                node.type_arguments(self.ast).to_vec()
            } else {
                Vec::new()
            };
        let instantiated = if !type_argument_nodes.is_empty() {
            let type_arguments =
                self.get_type_arguments_from_nodes(&type_argument_nodes, &type_parameters);
            self.create_signature_instantiation(candidate, &type_arguments)
        } else {
            self.infer_signature_instantiation_for_overload_failure(
                node,
                &type_parameters,
                candidate,
                args,
                check_mode,
            )
        };
        candidates[best_index as usize] = instantiated;
        instantiated
    }

    // Go: checker/checker.go:9763 getLongestCandidateIndex
    pub fn get_longest_candidate_index(
        &mut self,
        candidates: &[SignatureId],
        args_count: i32,
    ) -> i32 {
        let mut max_params_index: i32 = -1;
        let mut max_params: i32 = -1;
        for (i, &candidate) in candidates.iter().enumerate() {
            let param_count = self.get_parameter_count(candidate);
            if self.has_effective_rest_parameter(candidate) || param_count >= args_count {
                return i as i32;
            }
            if param_count > max_params {
                max_params = param_count;
                max_params_index = i as i32;
            }
        }
        max_params_index
    }

    // Go: checker/checker.go:9779 getTypeArgumentsFromNodes
    pub fn get_type_arguments_from_nodes(
        &mut self,
        type_argument_nodes: &[Node],
        type_parameters: &[TypeId],
    ) -> Vec<TypeId> {
        let mut type_argument_nodes = type_argument_nodes;
        if type_argument_nodes.len() > type_parameters.len() {
            type_argument_nodes = &type_argument_nodes[..type_parameters.len()];
        }
        let mut type_arguments: Vec<TypeId> = Vec::with_capacity(type_parameters.len());
        for &n in type_argument_nodes {
            type_arguments.push(self.get_type_from_type_node(n));
        }
        while type_arguments.len() < type_parameters.len() {
            let mut t = self.get_default_from_type_parameter(type_parameters[type_arguments.len()]);
            if t.is_nil() {
                t = self.get_constraint_of_type_parameter(type_parameters[type_arguments.len()]);
                if t.is_nil() {
                    t = self.unknown_type;
                }
            }
            type_arguments.push(t);
        }
        type_arguments
    }

    // Go: checker/checker.go:9797 inferSignatureInstantiationForOverloadFailure
    pub fn infer_signature_instantiation_for_overload_failure(
        &mut self,
        node: Node,
        type_parameters: &[TypeId],
        candidate: SignatureId,
        args: &[Node],
        check_mode: CheckMode,
    ) -> SignatureId {
        let inference_context =
            self.new_inference_context(type_parameters, candidate, InferenceFlags::NONE, None);
        let type_argument_types = self.infer_type_arguments(
            node,
            candidate,
            args,
            check_mode | CheckMode::SKIP_CONTEXT_SENSITIVE | CheckMode::SKIP_GENERIC_FUNCTIONS,
            inference_context,
        );
        self.create_signature_instantiation(candidate, &type_argument_types)
    }

    // Go: checker/checker.go:9803 createUnionOfSignaturesForOverloadFailure
    pub fn create_union_of_signatures_for_overload_failure(
        &mut self,
        candidates: &[SignatureId],
    ) -> SignatureId {
        let this_parameters: Vec<SymbolId> = candidates
            .iter()
            .map(|&c| self.sig(c).this_parameter)
            .filter(|s| s.is_some())
            .collect();
        let mut this_parameter = SymbolId::NIL;
        if !this_parameters.is_empty() {
            let mut types = Vec::with_capacity(this_parameters.len());
            for &p in &this_parameters {
                types.push(self.get_type_of_parameter(p));
            }
            this_parameter = self.create_combined_symbol_from_types(&this_parameters, &types);
        }
        // PORT: Go `minAndMax(candidates, getNonRestParameterCount)`, inlined because the
        // value function needs the checker.
        let mut min_argument_count: i32 = 0;
        let mut max_non_rest_param: i32 = 0;
        for (i, &s) in candidates.iter().enumerate() {
            let value = self.get_non_rest_parameter_count(s);
            if i == 0 {
                min_argument_count = value;
                max_non_rest_param = value;
            } else {
                min_argument_count = min_argument_count.min(value);
                max_non_rest_param = max_non_rest_param.max(value);
            }
        }
        let mut parameters: Vec<SymbolId> = Vec::with_capacity(max_non_rest_param.max(0) as usize);
        for i in 0..max_non_rest_param {
            let iu = i as usize;
            let mut symbols: Vec<SymbolId> = Vec::new();
            for &s in candidates {
                let has_rest = self.signature_has_rest_parameter(s);
                let sig_parameters = &self.sig(s).parameters;
                let symbol = if has_rest {
                    if iu + 1 < sig_parameters.len() {
                        sig_parameters[iu]
                    } else {
                        sig_parameters.last().copied().unwrap_or(SymbolId::NIL)
                    }
                } else if iu < sig_parameters.len() {
                    sig_parameters[iu]
                } else {
                    SymbolId::NIL
                };
                if symbol.is_some() {
                    symbols.push(symbol);
                }
            }
            let mut types: Vec<TypeId> = Vec::new();
            for &s in candidates {
                let t = self.try_get_type_at_position(s, i);
                if t.is_some() {
                    types.push(t);
                }
            }
            let combined = self.create_combined_symbol_from_types(&symbols, &types);
            parameters.push(combined);
        }
        let mut rest_parameter_symbols: Vec<SymbolId> = Vec::new();
        for &s in candidates {
            if self.signature_has_rest_parameter(s) {
                let last = self
                    .sig(s)
                    .parameters
                    .last()
                    .copied()
                    .unwrap_or(SymbolId::NIL);
                if last.is_some() {
                    rest_parameter_symbols.push(last);
                }
            }
        }
        let mut flags = SignatureFlags::IS_SIGNATURE_CANDIDATE_FOR_OVERLOAD_FAILURE;
        if !rest_parameter_symbols.is_empty() {
            let mut rest_types: Vec<TypeId> = Vec::new();
            for &s in candidates {
                let t = self.try_get_rest_type_of_signature(s);
                if t.is_some() {
                    rest_types.push(t);
                }
            }
            let union =
                self.get_union_type_ex(&rest_types, UnionReduction::SUBTYPE, None, TypeId::NIL);
            let t = self.create_array_type(union);
            let combined =
                self.create_combined_symbol_for_overload_failure(&rest_parameter_symbols, t);
            parameters.push(combined);
            flags |= SignatureFlags::HAS_REST_PARAMETER;
        }
        for &s in candidates {
            if self.signature_has_literal_types(s) {
                flags |= SignatureFlags::HAS_LITERAL_TYPES;
                break;
            }
        }
        let declaration = self.sig(candidates[0]).declaration;
        let mut return_types = Vec::with_capacity(candidates.len());
        for &s in candidates {
            return_types.push(self.get_return_type_of_signature(s));
        }
        let return_type = self.get_intersection_type(&return_types);
        self.new_signature(
            flags,
            declaration,
            &[],
            this_parameter,
            &parameters,
            return_type,
            TypePredicateId::NIL,
            min_argument_count,
        )
    }

    // Go: checker/checker.go:9844 createCombinedSymbolFromTypes
    pub fn create_combined_symbol_from_types(
        &mut self,
        sources: &[SymbolId],
        types: &[TypeId],
    ) -> SymbolId {
        let union = self.get_union_type_ex(types, UnionReduction::SUBTYPE, None, TypeId::NIL);
        self.create_combined_symbol_for_overload_failure(sources, union)
    }

    // Go: checker/checker.go:9848 createCombinedSymbolForOverloadFailure
    pub fn create_combined_symbol_for_overload_failure(
        &mut self,
        sources: &[SymbolId],
        t: TypeId,
    ) -> SymbolId {
        // This function is currently only used for erroneous overloads, so it's good enough to just use the first source.
        let first = sources.first().copied().unwrap_or(SymbolId::NIL);
        self.create_symbol_with_type(first, t)
    }

    // Go: checker/checker.go:9853 getRestTypeOfSignature
    pub fn get_rest_type_of_signature(&mut self, signature: SignatureId) -> TypeId {
        let t = self.try_get_rest_type_of_signature(signature);
        if t.is_some() { t } else { self.any_type }
    }

    // Go: checker/checker.go:9857 tryGetRestTypeOfSignature
    pub fn try_get_rest_type_of_signature(&mut self, signature: SignatureId) -> TypeId {
        if !self.signature_has_rest_parameter(signature) {
            return TypeId::NIL;
        }
        let last = *self
            .sig(signature)
            .parameters
            .last()
            .expect("rest signature has parameters");
        let mut rest_type = self.get_type_of_symbol(last);
        if self.is_tuple_type(rest_type) {
            rest_type = self.get_rest_type_of_tuple_type(rest_type);
            if rest_type.is_nil() {
                return TypeId::NIL;
            }
        }
        let number_type = self.number_type;
        self.get_index_type_of_type(rest_type, number_type)
    }

    // Go: checker/checker.go:9871 reportCallResolutionErrors
    pub fn report_call_resolution_errors(
        &mut self,
        node: Node,
        s: &CallState,
        signatures: &[SignatureId],
        head_message: Option<&'static Message>,
    ) {
        if !s.candidates_for_argument_error.is_empty() {
            let last = *s.candidates_for_argument_error.last().unwrap();
            let mut diags: Vec<Diagnostic> = Vec::new();
            let assignable_relation = self.assignable_relation.clone();
            self.is_signature_applicable(
                s.node,
                &s.args,
                last,
                &assignable_relation,
                CheckMode::NORMAL,
                true, /*reportErrors*/
                Some(&mut diags),
            );
            for diagnostic in diags {
                let mut diagnostic = diagnostic;
                if s.candidates_for_argument_error.len() > 1 {
                    diagnostic = new_diagnostic_chain(
                        Some(diagnostic),
                        diag::The_last_overload_gave_the_following_error,
                        args![],
                    );
                    diagnostic = new_diagnostic_chain(
                        Some(diagnostic),
                        diag::No_overload_matches_this_call,
                        args![],
                    );
                }
                if let Some(head_message) = head_message {
                    diagnostic = new_diagnostic_chain(Some(diagnostic), head_message, args![]);
                }
                let last_declaration = self.sig(last).declaration;
                if last_declaration.is_some() && s.candidates_for_argument_error.len() > 1 {
                    diagnostic.add_related_info(Some(new_diagnostic_for_node(
                        self.ast,
                        last_declaration,
                        diag::The_last_overload_is_declared_here,
                        args![],
                    )));
                }
                self.add_implementation_success_elaboration(s, last, &mut diagnostic);
                self.add_diagnostic(diagnostic);
            }
        } else if s.candidate_for_argument_arity_error.is_some() {
            let d = self.get_argument_arity_error(
                s.node,
                &[s.candidate_for_argument_arity_error],
                &s.args,
                head_message,
            );
            self.add_diagnostic(d);
        } else if s.candidate_for_type_argument_error.is_some() {
            let type_arguments = s.node.type_arguments(self.ast).to_vec();
            self.check_type_arguments(
                s.candidate_for_type_argument_error,
                &type_arguments,
                true, /*reportErrors*/
                head_message,
            );
        } else {
            let mut signatures_with_correct_type_argument_arity: Vec<SignatureId> = Vec::new();
            for &sig in signatures {
                if self.has_correct_type_argument_arity(sig, &s.type_arguments) {
                    signatures_with_correct_type_argument_arity.push(sig);
                }
            }
            if signatures_with_correct_type_argument_arity.is_empty() {
                let d = self.get_type_argument_arity_error(
                    s.node,
                    signatures,
                    &s.type_arguments,
                    head_message,
                );
                self.add_diagnostic(d);
            } else {
                let d = self.get_argument_arity_error(
                    s.node,
                    &signatures_with_correct_type_argument_arity,
                    &s.args,
                    head_message,
                );
                self.add_diagnostic(d);
            }
        }
    }

    // Go: checker/checker.go:9907 addImplementationSuccessElaboration
    pub fn add_implementation_success_elaboration(
        &mut self,
        s: &CallState,
        failed: SignatureId,
        diagnostic: &mut Diagnostic,
    ) {
        let failed_declaration = self.sig(failed).declaration;
        if failed_declaration.is_some() && failed_declaration.symbol(self.ast).is_some() {
            let declarations = self
                .sym(failed_declaration.symbol(self.ast))
                .declarations
                .clone();
            if declarations.len() > 1 {
                let implementation = declarations
                    .iter()
                    .copied()
                    .find(|&d| {
                        is_function_like_declaration(self.ast, d)
                            && node_is_present(self.ast, d.body(self.ast))
                    })
                    .unwrap_or(Node::NIL);
                if implementation.is_some() {
                    let candidate = self.get_signature_from_declaration(implementation);
                    let mut local_state = s.clone();
                    local_state.candidates = smallvec::smallvec![candidate];
                    local_state.is_single_non_generic_candidate =
                        self.sig(candidate).type_parameters.is_empty();
                    let assignable_relation = self.assignable_relation.clone();
                    if self
                        .choose_overload(&mut local_state, &assignable_relation)
                        .is_some()
                    {
                        diagnostic.add_related_info(Some(new_diagnostic_for_node(self.ast,
                            implementation,
                            diag::The_call_would_have_succeeded_against_this_implementation_but_implementation_signatures_of_overloads_are_not_externally_visible,
                            args![],
                        )));
                    }
                }
            }
        }
    }

    // Go: checker/checker.go:9927 getArgumentArityError
    // PORT: Go `int` sentinels (math.MaxInt/MinInt) are kept as i64 locals.
    pub fn get_argument_arity_error(
        &mut self,
        node: Node,
        signatures: &[SignatureId],
        args: &[Node],
        head_message: Option<&'static Message>,
    ) -> Diagnostic {
        let spread_index = self.get_spread_argument_index(args);
        if spread_index > -1 {
            return new_diagnostic_for_node(self.ast,
                args[spread_index as usize],
                diag::A_spread_argument_must_either_have_a_tuple_type_or_be_passed_to_a_rest_parameter,
                args![],
            );
        }
        let args_len = args.len() as i64;
        let mut min_count = i64::MAX; // smallest parameter count
        let mut max_count = i64::MIN; // largest parameter count
        let mut max_below = i64::MIN; // largest parameter count that is smaller than the number of arguments
        let mut min_above = i64::MAX; // smallest parameter count that is larger than the number of arguments
        let mut closest_signature = SignatureId::NIL;
        for &sig in signatures {
            let min_parameter = self.get_min_argument_count(sig) as i64;
            let max_parameter = self.get_parameter_count(sig) as i64;
            // smallest/largest parameter counts
            if min_parameter < min_count {
                min_count = min_parameter;
                closest_signature = sig;
            }
            max_count = max_count.max(max_parameter);
            // shortest parameter count *longer than the call*/longest parameter count *shorter than the call*
            if min_parameter < args_len && min_parameter > max_below {
                max_below = min_parameter;
            }
            if args_len < max_parameter && max_parameter < min_above {
                min_above = max_parameter;
            }
        }
        let mut has_rest_parameter = false;
        for &sig in signatures {
            if self.has_effective_rest_parameter(sig) {
                has_rest_parameter = true;
                break;
            }
        }
        let parameter_range = if has_rest_parameter {
            min_count.to_string()
        } else if min_count < max_count {
            min_count.to_string() + "-" + &max_count.to_string()
        } else {
            min_count.to_string()
        };
        let is_void_promise_error = !has_rest_parameter
            && parameter_range == "1"
            && args.is_empty()
            && self.is_promise_resolve_arity_error(node);
        let error_node = get_error_node_for_call_node(self.ast, node);
        let message: &'static Message = if has_rest_parameter {
            diag::Expected_at_least_0_arguments_but_got_1
        } else if is_void_promise_error {
            diag::Expected_0_arguments_but_got_1_Did_you_forget_to_include_void_in_your_type_argument_to_Promise
        } else {
            diag::Expected_0_arguments_but_got_1
        };
        if min_count < args_len && args_len < max_count {
            // between min and max, but with no matching overload
            let mut diagnostic = new_diagnostic_for_node(self.ast,
                error_node,
                diag::No_overload_expects_0_arguments_but_overloads_do_exist_that_expect_either_1_or_2_arguments,
                args![args_len, max_below, min_above],
            );
            if let Some(head_message) = head_message {
                diagnostic = new_diagnostic_chain(Some(diagnostic), head_message, args![]);
            }
            diagnostic
        } else if args_len < min_count {
            // too short: put the error span on the call expression, not any of the args
            let mut diagnostic = new_diagnostic_for_node(
                self.ast,
                error_node,
                message,
                args![parameter_range, args_len],
            );
            if let Some(head_message) = head_message {
                diagnostic = new_diagnostic_chain(Some(diagnostic), head_message, args![]);
            }
            let mut parameter = Node::NIL;
            if closest_signature.is_some() && self.sig(closest_signature).declaration.is_some() {
                let closest_declaration = self.sig(closest_signature).declaration;
                let this_offset = if self.sig(closest_signature).this_parameter.is_some() {
                    1
                } else {
                    0
                };
                parameter = node_slice_element_or_nil(
                    closest_declaration.parameters(self.ast),
                    args.len() + this_offset,
                );
            }
            if parameter.is_some() {
                let related = if is_binding_pattern(self.ast, parameter.name(self.ast)) {
                    new_diagnostic_for_node(
                        self.ast,
                        parameter,
                        diag::An_argument_matching_this_binding_pattern_was_not_provided,
                        args![],
                    )
                } else if is_rest_parameter(self.ast, parameter) {
                    new_diagnostic_for_node(
                        self.ast,
                        parameter,
                        diag::Arguments_for_the_rest_parameter_0_were_not_provided,
                        args![parameter.name(self.ast).text(self.ast)],
                    )
                } else {
                    new_diagnostic_for_node(
                        self.ast,
                        parameter,
                        diag::An_argument_for_0_was_not_provided,
                        args![parameter.name(self.ast).text(self.ast)],
                    )
                };
                diagnostic.add_related_info(Some(related));
            }
            diagnostic
        } else {
            // Guard against out-of-bounds access when maxCount >= len(args).
            // This can happen when we reach this fallback error path but the argument
            // count actually matches the parameter count (e.g., due to trailing commas
            // causing signature resolution to fail for other reasons).
            if max_count >= args_len {
                let mut diagnostic = new_diagnostic_for_node(
                    self.ast,
                    error_node,
                    message,
                    args![parameter_range, args_len],
                );
                if let Some(head_message) = head_message {
                    diagnostic = new_diagnostic_chain(Some(diagnostic), head_message, args![]);
                }
                return diagnostic;
            }
            let source_file = get_source_file_of_node(self.ast, node);
            let mut pos = args[max_count as usize].pos(self.ast);
            let mut end = args[args.len() - 1].end(self.ast);
            if end == pos {
                end += 1;
            }
            pos = skip_trivia(&source_file_text(self.ast, source_file), pos);
            if end < pos {
                end = pos;
            }
            let mut diagnostic = new_diagnostic(
                source_file,
                TextRange::new(pos, end),
                message,
                args![parameter_range, args_len],
            );
            if let Some(head_message) = head_message {
                diagnostic = new_diagnostic_chain(Some(diagnostic), head_message, args![]);
            }
            diagnostic
        }
    }

    // Go: checker/checker.go:10045 isPromiseResolveArityError
    pub fn is_promise_resolve_arity_error(&mut self, node: Node) -> bool {
        if !is_call_expression(self.ast, node)
            || !is_identifier(self.ast, node.expression(self.ast))
        {
            return false;
        }
        let symbol = self.resolve_name(
            node.expression(self.ast),
            node.expression(self.ast).text(self.ast),
            SymbolFlags::VALUE,
            None,  /*nameNotFoundMessage*/
            false, /*isUse*/
            false,
        );
        if symbol.is_nil() {
            return false;
        }
        let decl = self.sym(symbol).value_declaration;
        if decl.is_nil()
            || !is_parameter_declaration(self.ast, decl)
            || !is_function_expression_or_arrow_function(self.ast, decl.parent(self.ast))
            || !is_new_expression(self.ast, decl.parent(self.ast).parent(self.ast))
            || !is_identifier(
                self.ast,
                decl.parent(self.ast).parent(self.ast).expression(self.ast),
            )
        {
            return false;
        }
        let global_promise_symbol = self.get_global_promise_constructor_symbol_or_nil();
        if global_promise_symbol.is_nil() {
            return false;
        }
        let constructor_symbol =
            self.get_resolved_symbol(decl.parent(self.ast).parent(self.ast).expression(self.ast));
        constructor_symbol == global_promise_symbol
    }
}

// Go: checker/checker.go:10065 getErrorNodeForCallNode
pub fn get_error_node_for_call_node(ast: &Ast, node: Node) -> Node {
    let mut node = node;
    if is_call_expression(ast, node) {
        node = node.expression(ast);
        if is_property_access_expression(ast, node) {
            node = node.name(ast);
        }
    }
    node
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:10075 getTypeArgumentArityError
    // PORT: Go `int` sentinels (math.MaxInt/MinInt) are kept as i64 locals.
    pub fn get_type_argument_arity_error(
        &mut self,
        node: Node,
        signatures: &[SignatureId],
        type_arguments: &[Node],
        head_message: Option<&'static Message>,
    ) -> Diagnostic {
        let mut diagnostic: Diagnostic;
        let arg_count = type_arguments.len() as i64;
        let source_file = get_source_file_of_node(self.ast, node);
        let type_argument_list = node.type_argument_list(self.ast);
        let loc = TextRange::new(
            skip_trivia(
                &source_file_text(self.ast, source_file),
                type_argument_list.pos(self.ast),
            ),
            type_argument_list.end(self.ast),
        );
        if signatures.len() == 1 {
            // No overloads exist
            let sig = signatures[0];
            let type_parameters = self.sig(sig).type_parameters.clone();
            let min_count = self.get_min_type_argument_count(&type_parameters) as i64;
            let max_count = type_parameters.len() as i64;
            let mut expected = min_count.to_string();
            if min_count < max_count {
                expected = expected + "-" + &max_count.to_string();
            }
            diagnostic = new_diagnostic(
                source_file,
                loc,
                diag::Expected_0_type_arguments_but_got_1,
                args![expected, arg_count],
            );
        } else {
            // Overloads exist
            let mut below_arg_count = i64::MIN;
            let mut above_arg_count = i64::MAX;
            for &sig in signatures {
                let type_parameters = self.sig(sig).type_parameters.clone();
                let min_count = self.get_min_type_argument_count(&type_parameters) as i64;
                let max_count = type_parameters.len() as i64;
                if min_count > arg_count {
                    above_arg_count = above_arg_count.min(min_count);
                } else if max_count < arg_count {
                    below_arg_count = below_arg_count.max(max_count);
                }
            }
            if below_arg_count != i64::MIN && above_arg_count != i64::MAX {
                diagnostic = new_diagnostic(
                    source_file,
                    loc,
                    diag::No_overload_expects_0_type_arguments_but_overloads_do_exist_that_expect_either_1_or_2_type_arguments,
                    args![arg_count, below_arg_count, above_arg_count],
                );
            } else {
                diagnostic = new_diagnostic(
                    source_file,
                    loc,
                    diag::Expected_0_type_arguments_but_got_1,
                    args![
                        if below_arg_count == i64::MIN {
                            above_arg_count
                        } else {
                            below_arg_count
                        },
                        arg_count
                    ],
                );
            }
        }
        if let Some(head_message) = head_message {
            diagnostic = new_diagnostic_chain(Some(diagnostic), head_message, args![]);
        }
        diagnostic
    }

    // Go: checker/checker.go:10116 reportCannotInvokePossiblyNullOrUndefinedError
    pub fn report_cannot_invoke_possibly_null_or_undefined_error(
        &mut self,
        node: Node,
        facts: TypeFacts,
    ) {
        let message = if facts.intersects(TypeFacts::IS_UNDEFINED) {
            if facts.intersects(TypeFacts::IS_NULL) {
                diag::Cannot_invoke_an_object_which_is_possibly_null_or_undefined
            } else {
                diag::Cannot_invoke_an_object_which_is_possibly_undefined
            }
        } else {
            diag::Cannot_invoke_an_object_which_is_possibly_null
        };
        self.error(node, message, args![]);
    }

    // Go: checker/checker.go:10162 invocationErrorDetails
    pub fn invocation_error_details(
        &mut self,
        error_target: Node,
        apparent_type: TypeId,
        kind: SignatureKind,
    ) -> Diagnostic {
        let mut diagnostic: Option<Diagnostic> = None;
        let is_call = kind == SignatureKind::CALL;
        let awaited_type = self.get_awaited_type(apparent_type);
        let maybe_missing_await =
            awaited_type.is_some() && !self.get_signatures_of_type(awaited_type, kind).is_empty();
        let mut target = error_target;
        if is_property_access_expression(self.ast, error_target)
            && is_call_expression(self.ast, error_target.parent(self.ast))
        {
            target = error_target.name(self.ast);
        }
        if self.ty(apparent_type).flags.intersects(TypeFlags::UNION) {
            let types = self.ty(apparent_type).types_list();
            let mut has_signatures = false;
            for constituent in types {
                let signatures = self.get_signatures_of_type(constituent, kind);
                if !signatures.is_empty() {
                    has_signatures = true;
                    if diagnostic.is_some() {
                        // Bail early if we already have an error, no chance of "No constituent of type is callable"
                        break;
                    }
                } else {
                    // Error on the first non callable constituent only
                    if diagnostic.is_none() {
                        let constituent_string = self.type_to_string(constituent);
                        let d = new_diagnostic_for_node(
                            self.ast,
                            target,
                            if is_call {
                                diag::Type_0_has_no_call_signatures
                            } else {
                                diag::Type_0_has_no_construct_signatures
                            },
                            args![constituent_string],
                        );
                        let apparent_string = self.type_to_string(apparent_type);
                        diagnostic = Some(new_diagnostic_chain_for_node(
                            self.ast,
                            Some(d),
                            target,
                            if is_call {
                                diag::Not_all_constituents_of_type_0_are_callable
                            } else {
                                diag::Not_all_constituents_of_type_0_are_constructable
                            },
                            args![apparent_string],
                        ));
                    }
                    if has_signatures {
                        // Bail early if we already found a signature, no chance of "No constituent of type is callable"
                        break;
                    }
                }
            }
            if !has_signatures {
                let apparent_string = self.type_to_string(apparent_type);
                diagnostic = Some(new_diagnostic_for_node(
                    self.ast,
                    target,
                    if is_call {
                        diag::No_constituent_of_type_0_is_callable
                    } else {
                        diag::No_constituent_of_type_0_is_constructable
                    },
                    args![apparent_string],
                ));
            }
            if diagnostic.is_none() {
                let apparent_string = self.type_to_string(apparent_type);
                diagnostic = Some(new_diagnostic_for_node(
                    self.ast,
                    target,
                    if is_call {
                        diag::Each_member_of_the_union_type_0_has_signatures_but_none_of_those_signatures_are_compatible_with_each_other
                    } else {
                        diag::Each_member_of_the_union_type_0_has_construct_signatures_but_none_of_those_signatures_are_compatible_with_each_other
                    },
                    args![apparent_string],
                ));
            }
        } else {
            let apparent_string = self.type_to_string(apparent_type);
            diagnostic = Some(new_diagnostic_chain_for_node(
                self.ast,
                diagnostic,
                target,
                if is_call {
                    diag::Type_0_has_no_call_signatures
                } else {
                    diag::Type_0_has_no_construct_signatures
                },
                args![apparent_string],
            ));
        }
        let mut head_message = if is_call {
            diag::This_expression_is_not_callable
        } else {
            diag::This_expression_is_not_constructable
        };
        // Diagnose get accessors incorrectly called as functions
        if is_call_expression(self.ast, error_target.parent(self.ast))
            && error_target.parent(self.ast).arguments(self.ast).is_empty()
        {
            let resolved_symbol = self.get_resolved_symbol_or_nil(error_target);
            if resolved_symbol.is_some()
                && self
                    .sym(resolved_symbol)
                    .flags
                    .intersects(SymbolFlags::GET_ACCESSOR)
            {
                head_message = diag::This_expression_is_not_callable_because_it_is_a_get_accessor_Did_you_mean_to_use_it_without;
            }
        }
        let mut diagnostic =
            new_diagnostic_chain_for_node(self.ast, diagnostic, target, head_message, args![]);
        if maybe_missing_await {
            diagnostic.add_related_info(Some(new_diagnostic_for_node(
                self.ast,
                error_target,
                diag::Did_you_forget_to_use_await,
                args![],
            )));
        }
        diagnostic
    }

    // Go: checker/checker.go:10218 invocationError
    // PORT: Go (#4825) adds the diagnostic, then `invocationErrorRecovery` adds
    // related info to the stored one (an equal diagnostic added before, or this
    // one). See `invocation_error_recovery` for the order here.
    pub fn invocation_error(
        &mut self,
        error_target: Node,
        apparent_type: TypeId,
        kind: SignatureKind,
        related_information: Option<Diagnostic>,
    ) {
        let mut diagnostic = self.invocation_error_details(error_target, apparent_type, kind);
        if related_information.is_some() {
            diagnostic.add_related_info(related_information);
        }
        let recovery = self.invocation_error_recovery(apparent_type, kind);
        if let Some(diagnostic) = self.add_diagnostic(diagnostic) {
            diagnostic.add_related_info(recovery);
        }
    }

    // Go: checker/checker.go:10227 invocationErrorRecovery
    // PORT: Go adds the related info to the diagnostic that `addDiagnostic`
    // returned. The stored `&mut Diagnostic` cannot be kept across the checker
    // calls here, so this returns the related info, and the caller runs it before
    // the add and adds the info to the stored diagnostic after it. The add still
    // compares the diagnostic without this info, as in Go. This only resolves
    // types, and a diagnostic it adds cannot equal the caller's, so the dedup and
    // the sorted lists are the same.
    pub fn invocation_error_recovery(
        &mut self,
        apparent_type: TypeId,
        kind: SignatureKind,
    ) -> Option<Diagnostic> {
        let symbol = self.ty(apparent_type).symbol;
        if symbol.is_nil() {
            return None;
        }
        let import_node = self.export_type_links.get(symbol).originating_import;
        // Create a diagnostic on the originating import if possible onto which we can attach a quickfix
        //  An import call expression cannot be rewritten into another form to correct the error - the only solution is to use `.default` at the use-site
        if import_node.is_some() && !is_import_call(self.ast, import_node) {
            let target = self.export_type_links.get(symbol).target;
            let target_type = self.get_type_of_symbol(target);
            let sigs = self.get_signatures_of_type(target_type, kind);
            if sigs.is_empty() {
                return None;
            }
            return Some(new_diagnostic_for_node(self.ast,
                import_node,
                diag::Type_originates_at_this_import_A_namespace_style_import_cannot_be_called_or_constructed_and_will_cause_a_failure_at_runtime_Consider_using_a_default_import_or_import_require_here_instead,
                args![],
            ));
        }
        None
    }
}
