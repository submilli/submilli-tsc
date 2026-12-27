//! Whether one signature is assignable to another.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/relater.go:1487 isSignatureAssignableTo
    pub fn is_signature_assignable_to(
        &mut self,
        source: SignatureId,
        target: SignatureId,
        ignore_return_types: bool,
    ) -> bool {
        let compare_types = self.compare_types_assignable.clone();
        // SUBMILLI INTERVENTION (D-906): a relation of the pin's runs no
        // hook of a cast's strict check (`profile::relations`); Go:
        // checker/relater.go:isSignatureAssignableTo.
        let cast = self.enter_pin_relation();
        let related = self.compare_signatures_related(
            source,
            target,
            if ignore_return_types {
                SignatureCheckMode::IGNORE_RETURN_TYPES
            } else {
                SignatureCheckMode::NONE
            },
            false, /*reportErrors*/
            None,  /*errorReporter*/
            compare_types,
            MapperId::NIL, /*reportUnreliableMarkers*/
            crate::checker::profile::SignatureHooks::Pin,
        ) != Ternary::FALSE;
        self.leave_pin_relation(cast);
        related
    }

    // PORT: a nil Go `ErrorReporter` is `None`. Go only calls it when
    // `reportErrors` is true, and then it is never nil.
    // SUBMILLI INTERVENTION (D-918): `hooks`, new, the hooks of the strict
    // check's assignability the comparison runs (`SignatureHooks`, rows
    // `method-parameter-variance`, `callback-return-variance` and
    // `rest-and-overrides`, `profile::relations`), `Pin` from the pin's
    // relations; Go: checker/relater.go:compareSignaturesRelated.
    // Go: checker/relater.go:1491 compareSignaturesRelated
    #[allow(clippy::too_many_arguments)]
    pub fn compare_signatures_related(
        &mut self,
        source: SignatureId,
        target: SignatureId,
        check_mode: SignatureCheckMode,
        report_errors: bool,
        mut error_reporter: Option<ErrorReporter>,
        compare_types: TypeComparer,
        report_unreliable_markers: MapperId,
        hooks: crate::checker::profile::SignatureHooks,
    ) -> Ternary {
        let mut source = source;
        let mut target = target;
        if source == target {
            return Ternary::TRUE;
        }
        // SUBMILLI INTERVENTION (O-172): in a cast's strict check, a
        // signature of the value that requires an argument, of a type that
        // holds no `undefined`, where the cast's signature lets a call leave
        // it out, is not related (row `cast-call-missing-argument`,
        // `profile::relations`), before a top signature relates it (a
        // cast's erased generic signature, `(...x: any[]) => any`, D-907);
        // Go: checker/relater.go:compareSignaturesRelated.
        // SUBMILLI INTERVENTION (O-189): so is one that requires it at a
        // position past the cast's signature's parameters, which a call
        // through the cast never passes (row `cast-call-absent-argument`,
        // by the same call, D-935); Go: checker/relater.go:compareSignaturesRelated.
        if let Some((message, args)) =
            self.hook_cast_call_missing_argument(source, target, report_errors)
        {
            if report_errors {
                if let Some(reporter) = error_reporter.as_deref_mut() {
                    reporter(self, message, args);
                }
            }
            return Ternary::FALSE;
        }
        if !(check_mode.intersects(SignatureCheckMode::STRICT_TOP_SIGNATURE)
            && self.is_top_signature(source))
            && self.is_top_signature(target)
        {
            // SUBMILLI INTERVENTION (O-35): a top signature the program
            // declares (`(...a: never[]) => unknown`) is a rest function
            // type too, satisfied in the strict check's assignability only
            // by a rest function of one declared parameter
            // (`hook_top_rest_function`; declared parameters are a generic
            // source's in any context); the prelude's (the constraint of
            // `ReturnType`, `Parameters`) keeps the pin's answer; Go:
            // checker/relater.go:compareSignaturesRelated.
            if let Some((message, args)) =
                self.hook_top_rest_function(hooks, source, target, report_errors)
            {
                if report_errors && let Some(reporter) = error_reporter.as_deref_mut() {
                    reporter(self, message, args);
                }
                return Ternary::FALSE;
            }
            return Ternary::TRUE;
        }
        if check_mode.intersects(SignatureCheckMode::STRICT_TOP_SIGNATURE)
            && self.is_top_signature(source)
            && !self.is_top_signature(target)
        {
            return Ternary::FALSE;
        }
        let target_count = self.get_parameter_count(target);
        let mut source_has_more_parameters = false;
        if !self.has_effective_rest_parameter(target) {
            if check_mode.intersects(SignatureCheckMode::STRICT_ARITY) {
                source_has_more_parameters = self.has_effective_rest_parameter(source)
                    || self.get_parameter_count(source) > target_count;
            } else {
                source_has_more_parameters = self.get_min_argument_count(source) > target_count;
            }
        }
        if source_has_more_parameters {
            if report_errors && !check_mode.intersects(SignatureCheckMode::STRICT_ARITY) {
                // the second condition should be redundant, because there is no error reporting when comparing signatures by strict arity
                // since it is only done for subtype reduction
                let min_argument_count = self.get_min_argument_count(source);
                let reporter = error_reporter.as_deref_mut().expect("call of nil func");
                reporter(
                    self,
                    diag::Target_signature_provides_too_few_arguments_Expected_0_or_more_but_got_1,
                    args![min_argument_count, target_count],
                );
            }
            return Ternary::FALSE;
        }
        // PORT: Go `core.Same` compares slice identity (same length and same
        // backing array), not the elements. See `same_signature_type_parameters`.
        if !self.sig(source).type_parameters.is_empty()
            && !self.same_signature_type_parameters(source, target)
        {
            target = self.get_canonical_signature(target);
            source = self.instantiate_signature_in_context_of(
                source,
                target,
                InferenceContextId::NIL, /*inferenceContext*/
                Some(compare_types.clone()),
            );
        }
        // SUBMILLI INTERVENTION (O-35): in the strict check's assignability,
        // a target of a rest parameter is satisfied only by a source of a
        // rest parameter at the same position (row `rest-and-overrides`,
        // `hook_rest_function`), a generic source in the target's context;
        // Go: checker/relater.go:compareSignaturesRelated.
        if let Some((message, args)) = self.hook_rest_function(hooks, source, target, report_errors)
        {
            if report_errors && let Some(reporter) = error_reporter.as_deref_mut() {
                reporter(self, message, args);
            }
            return Ternary::FALSE;
        }
        let source_count = self.get_parameter_count(source);
        let source_rest_type = self.get_non_array_rest_type(source);
        let target_rest_type = self.get_non_array_rest_type(target);
        if source_rest_type.is_some() || target_rest_type.is_some() {
            self.instantiate_type(
                if source_rest_type.is_some() {
                    source_rest_type
                } else {
                    target_rest_type
                },
                report_unreliable_markers,
            );
        }
        let mut kind = SyntaxKind::Unknown;
        let target_declaration = self.sig(target).declaration;
        if target_declaration.is_some() {
            kind = target_declaration.kind(self.ast);
        }
        let strict_variance = !check_mode.intersects(SignatureCheckMode::CALLBACK)
            && self.strict_function_types
            && kind != SyntaxKind::MethodDeclaration
            && kind != SyntaxKind::MethodSignature
            && kind != SyntaxKind::Constructor;
        // SUBMILLI INTERVENTION (O-23): in the strict check's assignability,
        // the parameters and `this` of a method or a constructor relate
        // contravariantly where the program declares it or the source, as a
        // function's (row
        // `method-parameter-variance`, `hook_method_variance`), and a
        // callback's results under one covariantly (O-24, the hooks passed
        // on); Go: checker/relater.go:compareSignaturesRelated.
        let source_declaration = self.sig(source).declaration;
        let (method_variance, callback_hooks) = self.hook_method_variance(
            hooks,
            check_mode,
            strict_variance,
            target_declaration,
            source_declaration,
        );
        let mut result = Ternary::TRUE;
        let source_this_type = self.get_this_type_of_signature(source);
        if source_this_type.is_some() && source_this_type != self.void_type {
            let target_this_type = self.get_this_type_of_signature(target);
            if target_this_type.is_some() {
                // void sources are assignable to anything.
                let mut related = Ternary::FALSE;
                // SUBMILLI INTERVENTION (O-23): no try from source to target
                // where a method's `this` relates contravariantly; Go:
                // checker/relater.go:compareSignaturesRelated.
                if !strict_variance && !method_variance {
                    // SUBMILLI INTERVENTION (D-906): against the flow of a
                    // cast's value (`flip_cast_value`); Go:
                    // checker/relater.go:compareSignaturesRelated.
                    self.flip_cast_value();
                    related = compare_types(
                        self,
                        source_this_type,
                        target_this_type,
                        false, /*reportErrors*/
                    );
                    self.flip_cast_value();
                }
                if related == Ternary::FALSE {
                    related =
                        compare_types(self, target_this_type, source_this_type, report_errors);
                }
                // SUBMILLI INTERVENTION (O-23): a failure the pin's try from
                // source to target would have held is the row's
                // (`note_method_variance`); Go:
                // checker/relater.go:compareSignaturesRelated.
                if related == Ternary::FALSE && method_variance {
                    self.note_method_variance(source_this_type, target_this_type, report_errors);
                }
                if related == Ternary::FALSE {
                    if report_errors {
                        let reporter = error_reporter.as_deref_mut().expect("call of nil func");
                        reporter(
                            self,
                            diag::The_this_types_of_each_signature_are_incompatible,
                            args![],
                        );
                    }
                    return Ternary::FALSE;
                }
                result &= related;
            }
        }
        let param_count: i32 = if source_rest_type.is_some() || target_rest_type.is_some() {
            source_count.min(target_count)
        } else {
            source_count.max(target_count)
        };
        let rest_index: i32 = if source_rest_type.is_some() || target_rest_type.is_some() {
            param_count - 1
        } else {
            -1
        };
        for i in 0..param_count {
            let source_type = if i == rest_index {
                self.get_rest_or_any_type_at_position(source, i)
            } else {
                self.try_get_type_at_position(source, i)
            };
            let target_type = if i == rest_index {
                self.get_rest_or_any_type_at_position(target, i)
            } else {
                self.try_get_type_at_position(target, i)
            };
            if source_type.is_some()
                && target_type.is_some()
                && (source_type != target_type
                    || check_mode.intersects(SignatureCheckMode::STRICT_ARITY))
            {
                // In order to ensure that any generic type Foo<T> is at least co-variant with respect to T no matter
                // how Foo uses T, we need to relate parameters bi-variantly (given that parameters are input positions,
                // they naturally relate only contra-variantly). However, if the source and target parameters both have
                // function types with a single call signature, we know we are relating two callback parameters. In
                // that case it is sufficient to only relate the parameters of the signatures co-variantly because,
                // similar to return values, callback parameters are output positions. This means that a Promise<T>,
                // where T is used only in callback parameter positions, will be co-variant (as opposed to bi-variant)
                // with respect to T.
                let mut source_sig = SignatureId::NIL;
                let mut target_sig = SignatureId::NIL;
                if !check_mode.intersects(SignatureCheckMode::CALLBACK)
                    && !self.is_instantiated_generic_parameter(source, i)
                {
                    // SUBMILLI INTERVENTION (O-254): a callback's type is
                    // without `void` as at the pin, here and below
                    // (`hook_void_left_out`, row `void-member-narrowing`); Go:
                    // checker/relater.go:compareSignaturesRelated
                    let present = self.hook_void_left_out(source_type);
                    let non_nullable = self.get_non_nullable_type(present);
                    source_sig = self.get_single_call_signature(non_nullable);
                }
                if !check_mode.intersects(SignatureCheckMode::CALLBACK)
                    && !self.is_instantiated_generic_parameter(target, i)
                {
                    let present = self.hook_void_left_out(target_type);
                    let non_nullable = self.get_non_nullable_type(present);
                    target_sig = self.get_single_call_signature(non_nullable);
                }
                let callbacks = source_sig.is_some()
                    && target_sig.is_some()
                    && self.get_type_predicate_of_signature(source_sig).is_nil()
                    && self.get_type_predicate_of_signature(target_sig).is_nil()
                    && self.get_type_facts(source_type, TypeFacts::IS_UNDEFINED_OR_NULL)
                        == self.get_type_facts(target_type, TypeFacts::IS_UNDEFINED_OR_NULL);
                let mut related = Ternary::FALSE;
                if callbacks {
                    related = self.compare_signatures_related(
                        target_sig,
                        source_sig,
                        (check_mode & SignatureCheckMode::STRICT_ARITY)
                            | if strict_variance {
                                SignatureCheckMode::STRICT_CALLBACK
                            } else {
                                SignatureCheckMode::BIVARIANT_CALLBACK
                            },
                        report_errors,
                        error_reporter.as_deref_mut().map(|r| r as ErrorReporter),
                        compare_types.clone(),
                        report_unreliable_markers,
                        // SUBMILLI INTERVENTION (O-24): the callback's
                        // results under a method the program declares
                        // relate covariantly only (`callback_hooks`); Go:
                        // checker/relater.go:compareSignaturesRelated.
                        callback_hooks,
                    );
                } else {
                    // SUBMILLI INTERVENTION (O-23): no try from source to
                    // target where a method's parameters relate
                    // contravariantly; Go:
                    // checker/relater.go:compareSignaturesRelated.
                    if !check_mode.intersects(SignatureCheckMode::CALLBACK)
                        && !strict_variance
                        && !method_variance
                    {
                        // SUBMILLI INTERVENTION (D-906): against the flow of
                        // a cast's value (`flip_cast_value`); Go:
                        // checker/relater.go:compareSignaturesRelated.
                        self.flip_cast_value();
                        related = compare_types(
                            self,
                            source_type,
                            target_type,
                            false, /*reportErrors*/
                        );
                        self.flip_cast_value();
                    }
                    if related == Ternary::FALSE {
                        related = compare_types(self, target_type, source_type, report_errors);
                    }
                    // SUBMILLI INTERVENTION (O-23): a failure the pin's try
                    // from source to target would have held is the row's
                    // (`note_method_variance`); Go:
                    // checker/relater.go:compareSignaturesRelated.
                    if related == Ternary::FALSE && method_variance {
                        self.note_method_variance(source_type, target_type, report_errors);
                    }
                }
                // With strict arity, (x: number | undefined) => void is a subtype of (x?: number | undefined) => void
                if related != Ternary::FALSE
                    && check_mode.intersects(SignatureCheckMode::STRICT_ARITY)
                    && i >= self.get_min_argument_count(source)
                    && i < self.get_min_argument_count(target)
                    && compare_types(self, source_type, target_type, false /*reportErrors*/)
                        != Ternary::FALSE
                {
                    related = Ternary::FALSE;
                }
                if related == Ternary::FALSE {
                    if report_errors {
                        let source_name = self.get_parameter_name_at_position(source, i);
                        let target_name = self.get_parameter_name_at_position(target, i);
                        let reporter = error_reporter.as_deref_mut().expect("call of nil func");
                        reporter(
                            self,
                            diag::Types_of_parameters_0_and_1_are_incompatible,
                            args![source_name, target_name],
                        );
                    }
                    return Ternary::FALSE;
                }
                result &= related;
            }
        }
        if !check_mode.intersects(SignatureCheckMode::IGNORE_RETURN_TYPES) {
            // SUBMILLI INTERVENTION (O-138): in the strict check's
            // assignability, a type guard is taken only at a guard of its
            // own type (row `guard-false-branch`, `hook_predicates`); Go:
            // checker/relater.go:compareSignaturesRelated.
            // SUBMILLI INTERVENTION (O-139): the same call: an assertion's
            // function type is taken only from an assertion that establishes
            // it (row `assertion-predicates`), before the pin's answer for a
            // target that returns `void`; Go:
            // checker/relater.go:compareSignaturesRelated.
            if let Some((message, args)) =
                self.hook_predicates(hooks, source, target, report_errors, &compare_types)
            {
                if report_errors && let Some(reporter) = error_reporter.as_deref_mut() {
                    reporter(self, message, args);
                }
                return Ternary::FALSE;
            }
            // If a signature resolution is already in-flight, skip issuing a circularity error
            // here and just use the `any` type directly
            let target_return_type = self.get_non_circular_return_type_of_signature(target);
            if target_return_type == self.void_type || target_return_type == self.any_type {
                return result;
            }
            let source_return_type = self.get_non_circular_return_type_of_signature(source);
            // The following block preserves behavior forbidding boolean returning functions from being assignable to type guard returning functions
            let target_type_predicate = self.get_type_predicate_of_signature(target);
            if target_type_predicate.is_some() {
                let source_type_predicate = self.get_type_predicate_of_signature(source);
                if source_type_predicate.is_some() {
                    result &= self.compare_type_predicate_related_to(
                        source_type_predicate,
                        target_type_predicate,
                        report_errors,
                        error_reporter.as_deref_mut().map(|r| r as ErrorReporter),
                        compare_types.clone(),
                    );
                } else if self.pred(target_type_predicate).kind == TypePredicateKind::IDENTIFIER
                    || self.pred(target_type_predicate).kind == TypePredicateKind::THIS
                {
                    if report_errors {
                        let source_str = self.signature_to_string(source);
                        let reporter = error_reporter.as_deref_mut().expect("call of nil func");
                        reporter(
                            self,
                            diag::Signature_0_must_be_a_type_predicate,
                            args![source_str],
                        );
                    }
                    return Ternary::FALSE;
                }
            } else {
                // When relating callback signatures, we still need to relate return types bi-variantly as otherwise
                // the containing type wouldn't be co-variant. For example, interface Foo<T> { add(cb: () => T): void }
                // wouldn't be co-variant for T without this rule.
                let mut related = Ternary::FALSE;
                // SUBMILLI INTERVENTION (O-24): no try from target to source
                // where a callback's results under a method relate
                // covariantly only (`hook_callback_return_variance`); Go:
                // checker/relater.go:compareSignaturesRelated.
                let covariant_only = self.hook_callback_return_variance(hooks, check_mode);
                if check_mode.intersects(SignatureCheckMode::BIVARIANT_CALLBACK) && !covariant_only
                {
                    // SUBMILLI INTERVENTION (D-906): against the flow of a
                    // cast's value (`flip_cast_value`); Go:
                    // checker/relater.go:compareSignaturesRelated.
                    self.flip_cast_value();
                    related = compare_types(
                        self,
                        target_return_type,
                        source_return_type,
                        false, /*reportErrors*/
                    );
                    self.flip_cast_value();
                }
                if related == Ternary::FALSE {
                    // SUBMILLI INTERVENTION (D-933): a function whose
                    // returns are literals written there returns a value
                    // held by the call alone (`enter_held_return`), at any
                    // depth (`relate_fresh_return`, D-1006); Go:
                    // checker/relater.go:compareSignaturesRelated.
                    let source_return = self.relate_fresh_return(
                        hooks,
                        source,
                        (source_return_type, target_return_type),
                        &compare_types,
                    );
                    related = match source_return {
                        crate::checker::profile::FreshReturn::Held(related) => related,
                        crate::checker::profile::FreshReturn::Related(source_return_type) => {
                            let held = self.enter_held_return(hooks, source, source_return_type);
                            let related = compare_types(
                                self,
                                source_return_type,
                                target_return_type,
                                report_errors,
                            );
                            self.leave_held_return(held);
                            related
                        }
                    };
                }
                // SUBMILLI INTERVENTION (O-24): a failure the pin's try from
                // target to source would have held is the row's
                // (`note_callback_return_variance`); Go:
                // checker/relater.go:compareSignaturesRelated.
                if related == Ternary::FALSE && covariant_only {
                    self.note_callback_return_variance(
                        source_return_type,
                        target_return_type,
                        report_errors,
                    );
                }
                result &= related;
                if result == Ternary::FALSE && report_errors {
                    // The errors reported here serve as markers that trigger error chain reduction in the (*Relater).reportError
                    // method. The markers are elided in the final diagnostic chain and never actually reported.
                    let message: &'static crate::diagnostics::Message;
                    let source_is_construct =
                        self.sig(source).flags.intersects(SignatureFlags::CONSTRUCT);
                    if self.sig(source).parameters.is_empty()
                        && self.sig(target).parameters.is_empty()
                    {
                        message = if source_is_construct {
                            diag::Construct_signatures_with_no_arguments_have_incompatible_return_types_0_and_1
                        } else {
                            diag::Call_signatures_with_no_arguments_have_incompatible_return_types_0_and_1
                        };
                    } else {
                        message = if source_is_construct {
                            diag::Construct_signature_return_types_0_and_1_are_incompatible
                        } else {
                            diag::Call_signature_return_types_0_and_1_are_incompatible
                        };
                    }
                    let source_str = self.type_to_string_exported(source_return_type);
                    let target_str = self.type_to_string_exported(target_return_type);
                    let reporter = error_reporter.as_deref_mut().expect("call of nil func");
                    reporter(self, message, args![source_str, target_str]);
                }
            }
        }
        result
    }

    // Go: checker/relater.go:1675 compareTypePredicateRelatedTo
    pub fn compare_type_predicate_related_to(
        &mut self,
        source: TypePredicateId,
        target: TypePredicateId,
        report_errors: bool,
        mut error_reporter: Option<ErrorReporter>,
        compare_types: TypeComparer,
    ) -> Ternary {
        let source_pred = self.pred(source).clone();
        let target_pred = self.pred(target).clone();
        if source_pred.kind != target_pred.kind {
            if report_errors {
                let reporter = error_reporter.as_deref_mut().expect("call of nil func");
                reporter(self, diag::A_this_based_type_guard_is_not_compatible_with_a_parameter_based_type_guard, args![]);
                let source_str = self.type_predicate_to_string(source);
                let target_str = self.type_predicate_to_string(target);
                reporter(
                    self,
                    diag::Type_predicate_0_is_not_assignable_to_1,
                    args![source_str, target_str],
                );
            }
            return Ternary::FALSE;
        }
        if source_pred.kind == TypePredicateKind::IDENTIFIER
            || source_pred.kind == TypePredicateKind::ASSERTS_IDENTIFIER
        {
            if source_pred.parameter_index != target_pred.parameter_index {
                if report_errors {
                    let reporter = error_reporter.as_deref_mut().expect("call of nil func");
                    reporter(
                        self,
                        diag::Parameter_0_is_not_in_the_same_position_as_parameter_1,
                        args![source_pred.parameter_name, target_pred.parameter_name],
                    );
                    let source_str = self.type_predicate_to_string(source);
                    let target_str = self.type_predicate_to_string(target);
                    reporter(
                        self,
                        diag::Type_predicate_0_is_not_assignable_to_1,
                        args![source_str, target_str],
                    );
                }
                return Ternary::FALSE;
            }
        }
        let related: Ternary = if source_pred.t == target_pred.t {
            Ternary::TRUE
        } else if source_pred.t.is_some() && target_pred.t.is_some() {
            compare_types(self, source_pred.t, target_pred.t, report_errors)
        } else {
            Ternary::FALSE
        };
        if related == Ternary::FALSE && report_errors {
            let source_str = self.type_predicate_to_string(source);
            let target_str = self.type_predicate_to_string(target);
            let reporter = error_reporter.as_deref_mut().expect("call of nil func");
            reporter(
                self,
                diag::Type_predicate_0_is_not_assignable_to_1,
                args![source_str, target_str],
            );
        }
        related
    }

    // Returns true if `s` is `(...args: A) => R` where `A` is `any`, `any[]`, `never`, or `never[]`, and `R` is `any` or `unknown`.
    // Go: checker/relater.go:1708 isTopSignature
    pub fn is_top_signature(&mut self, s: SignatureId) -> bool {
        let this_parameter = self.sig(s).this_parameter;
        if self.sig(s).type_parameters.is_empty()
            && (this_parameter.is_nil() || {
                let this_type = self.get_type_of_parameter(this_parameter);
                self.is_type_any(this_type)
            })
            && self.sig(s).parameters.len() == 1
            && self.signature_has_rest_parameter(s)
        {
            let first_parameter = self.sig(s).parameters[0];
            let param_type = self.get_type_of_parameter(first_parameter);
            let rest_type = if self.is_array_type(param_type) {
                self.type_arguments_of(param_type)[0]
            } else {
                param_type
            };
            return self
                .ty(rest_type)
                .flags
                .intersects(TypeFlags::ANY | TypeFlags::NEVER)
                && {
                    let return_type = self.get_return_type_of_signature(s);
                    self.ty(return_type)
                        .flags
                        .intersects(TypeFlags::ANY_OR_UNKNOWN)
                };
        }
        false
    }
}
