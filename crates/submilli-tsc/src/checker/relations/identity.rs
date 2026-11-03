//! Identity of properties and signatures, and matching a signature in a list.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:28277 compareProperties
    pub fn compare_properties(
        &mut self,
        source_prop: SymbolId,
        target_prop: SymbolId,
        compare_types: &mut dyn FnMut(&mut Checker, TypeId, TypeId) -> Ternary,
    ) -> Ternary {
        // Two members are considered identical when
        // - they are public properties with identical names, optionality, and types,
        // - they are private or protected properties originating in the same declaration and having identical types
        if source_prop == target_prop {
            return Ternary::TRUE;
        }
        let source_prop_accessibility = self
            .get_declaration_modifier_flags_from_symbol(source_prop)
            & ModifierFlags::NON_PUBLIC_ACCESSIBILITY_MODIFIER;
        let target_prop_accessibility = self
            .get_declaration_modifier_flags_from_symbol(target_prop)
            & ModifierFlags::NON_PUBLIC_ACCESSIBILITY_MODIFIER;
        if source_prop_accessibility != target_prop_accessibility {
            return Ternary::FALSE;
        }
        if source_prop_accessibility != ModifierFlags::NONE {
            if self.get_target_symbol(source_prop) != self.get_target_symbol(target_prop) {
                return Ternary::FALSE;
            }
        } else if (self.sym(source_prop).flags & SymbolFlags::OPTIONAL)
            != (self.sym(target_prop).flags & SymbolFlags::OPTIONAL)
        {
            return Ternary::FALSE;
        }
        if self.is_readonly_symbol(source_prop) != self.is_readonly_symbol(target_prop) {
            return Ternary::FALSE;
        }
        let source_type = self.get_non_missing_type_of_symbol(source_prop);
        let target_type = self.get_non_missing_type_of_symbol(target_prop);
        compare_types(self, source_type, target_type)
    }
}

// Go: checker/checker.go:28304 compareTypesEqual
// PORT: a free function because it only compares handles. Pass it as
// `&mut |_: &mut Checker, s, t| compare_types_equal(s, t)`.
pub fn compare_types_equal(s: TypeId, t: TypeId) -> Ternary {
    if s == t {
        return Ternary::TRUE;
    }
    Ternary::FALSE
}

impl<'a> Checker<'a> {
    // Go: checker/relater.go:2153 findMatchingSignatures
    pub fn find_matching_signatures(
        &mut self,
        signature_lists: &[Vec<SignatureId>],
        signature: SignatureId,
        list_index: i32,
    ) -> Vec<SignatureId> {
        if !self.sig(signature).type_parameters.is_empty() {
            // We require an exact match for generic signatures, so we only return signatures from the first
            // signature list and only if they have exact matches in the other signature lists.
            if list_index > 0 {
                return Vec::new();
            }
            for i in 1..signature_lists.len() {
                if self
                    .find_matching_signature(
                        &signature_lists[i],
                        signature,
                        false, /*partialMatch*/
                        false, /*ignoreThisTypes*/
                        false, /*ignoreReturnTypes*/
                    )
                    .is_nil()
                {
                    return Vec::new();
                }
            }
            return vec![signature];
        }
        let mut result: Vec<SignatureId> = Vec::new();
        for i in 0..signature_lists.len() {
            // Allow matching non-generic signatures to have excess parameters (as a fallback if exact parameter match is not found) and different return types.
            // Prefer matching this types if possible.
            let mut match_: SignatureId;
            if i as i32 == list_index {
                match_ = signature;
            } else {
                match_ = self.find_matching_signature(
                    &signature_lists[i],
                    signature,
                    false, /*partialMatch*/
                    false, /*ignoreThisTypes*/
                    true,  /*ignoreReturnTypes*/
                );
                if match_.is_nil() {
                    match_ = self.find_matching_signature(
                        &signature_lists[i],
                        signature,
                        true,  /*partialMatch*/
                        false, /*ignoreThisTypes*/
                        true,  /*ignoreReturnTypes*/
                    );
                }
            }
            if match_.is_nil() {
                return Vec::new();
            }
            if !result.contains(&match_) {
                result.push(match_);
            }
        }
        result
    }

    // Go: checker/relater.go:2188 findMatchingSignature
    pub fn find_matching_signature(
        &mut self,
        signature_list: &[SignatureId],
        signature: SignatureId,
        partial_match: bool,
        ignore_this_types: bool,
        ignore_return_types: bool,
    ) -> SignatureId {
        let mut compare_types = |c: &mut Checker, s: TypeId, t: TypeId| -> Ternary {
            if partial_match {
                c.compare_types_subtype_of(s, t)
            } else {
                c.compare_types_identical(s, t)
            }
        };
        for &s in signature_list {
            if self.compare_signatures_identical(
                s,
                signature,
                partial_match,
                ignore_this_types,
                ignore_return_types,
                &mut compare_types,
            ) != Ternary::FALSE
            {
                return s;
            }
        }
        SignatureId::NIL
    }

    /**
     * See signatureRelatedTo, compareSignaturesIdentical
     */
    // Go: checker/relater.go:2201 compareSignaturesIdentical
    pub fn compare_signatures_identical(
        &mut self,
        source: SignatureId,
        target: SignatureId,
        partial_match: bool,
        ignore_this_types: bool,
        ignore_return_types: bool,
        compare_types: &mut dyn FnMut(&mut Checker, TypeId, TypeId) -> Ternary,
    ) -> Ternary {
        let mut source = source;
        if source == target {
            return Ternary::TRUE;
        }
        if !self.is_matching_signature(source, target, partial_match) {
            return Ternary::FALSE;
        }
        // Check that the two signatures have the same number of type parameters.
        let source_type_parameters = self.sig(source).type_parameters.clone();
        let target_type_parameters = self.sig(target).type_parameters.clone();
        if source_type_parameters.len() != target_type_parameters.len() {
            return Ternary::FALSE;
        }
        // Check that type parameter constraints and defaults match. If they do, instantiate the source
        // signature with the type parameters of the target signature and continue the comparison.
        if !target_type_parameters.is_empty() {
            let mapper = self.new_type_mapper(&source_type_parameters, &target_type_parameters);
            for i in 0..target_type_parameters.len() {
                let s = source_type_parameters[i];
                let t = target_type_parameters[i];
                let matches = s == t || {
                    let sc = self.get_constraint_or_unknown_from_type_parameter(s);
                    let sc = self.instantiate_type(sc, mapper);
                    let tc = self.get_constraint_or_unknown_from_type_parameter(t);
                    compare_types(self, sc, tc) != Ternary::FALSE && {
                        let sd = self.get_default_or_unknown_from_type_parameter(s);
                        let sd = self.instantiate_type(sd, mapper);
                        let td = self.get_default_or_unknown_from_type_parameter(t);
                        compare_types(self, sd, td) != Ternary::FALSE
                    }
                };
                if !matches {
                    return Ternary::FALSE;
                }
            }
            source =
                self.instantiate_signature_ex(source, mapper, true /*eraseTypeParameters*/);
        }
        let mut result = Ternary::TRUE;
        if !ignore_this_types {
            let source_this_type = self.get_this_type_of_signature(source);
            if source_this_type.is_some() {
                let target_this_type = self.get_this_type_of_signature(target);
                if target_this_type.is_some() {
                    let related = compare_types(self, source_this_type, target_this_type);
                    if related == Ternary::FALSE {
                        return Ternary::FALSE;
                    }
                    result &= related;
                }
            }
        }
        let target_parameter_count = self.get_parameter_count(target);
        for i in 0..target_parameter_count {
            let s = self.get_type_at_position(source, i);
            let t = self.get_type_at_position(target, i);
            let related = compare_types(self, t, s);
            if related == Ternary::FALSE {
                return Ternary::FALSE;
            }
            result &= related;
        }
        if !ignore_return_types {
            let source_type_predicate = self.get_type_predicate_of_signature(source);
            let target_type_predicate = self.get_type_predicate_of_signature(target);
            if source_type_predicate.is_some() || target_type_predicate.is_some() {
                result &= self.compare_type_predicates_identical(
                    source_type_predicate,
                    target_type_predicate,
                    compare_types,
                );
            } else {
                let source_return_type = self.get_return_type_of_signature(source);
                let target_return_type = self.get_return_type_of_signature(target);
                result &= compare_types(self, source_return_type, target_return_type);
            }
        }
        result
    }

    // Go: checker/relater.go:2261 isMatchingSignature
    pub fn is_matching_signature(
        &mut self,
        source: SignatureId,
        target: SignatureId,
        partial_match: bool,
    ) -> bool {
        let source_parameter_count = self.get_parameter_count(source);
        let target_parameter_count = self.get_parameter_count(target);
        let source_min_argument_count = self.get_min_argument_count(source);
        let target_min_argument_count = self.get_min_argument_count(target);
        let source_has_rest_parameter = self.has_effective_rest_parameter(source);
        let target_has_rest_parameter = self.has_effective_rest_parameter(target);
        // A source signature matches a target signature if the two signatures have the same number of required,
        // optional, and rest parameters.
        if source_parameter_count == target_parameter_count
            && source_min_argument_count == target_min_argument_count
            && source_has_rest_parameter == target_has_rest_parameter
        {
            return true;
        }
        // A source signature partially matches a target signature if the target signature has no fewer required
        // parameters
        if partial_match && source_min_argument_count <= target_min_argument_count {
            return true;
        }
        false
    }

    // Go: checker/relater.go:2281 compareTypeParametersIdentical
    pub fn compare_type_parameters_identical(
        &mut self,
        source_params: &[TypeId],
        target_params: &[TypeId],
    ) -> bool {
        if source_params.len() != target_params.len() {
            return false;
        }
        let mapper = self.new_type_mapper(target_params, source_params);
        for i in 0..source_params.len() {
            let source = source_params[i];
            let target = target_params[i];
            if source == target {
                continue;
            }
            // We instantiate the target type parameter constraints into the source types so we can recognize `<T, U extends T>` as the same as `<A, B extends A>`
            let mut source_constraint = self.get_constraint_from_type_parameter(source);
            if source_constraint.is_nil() {
                source_constraint = self.unknown_type;
            }
            let mut target_constraint = self.get_constraint_from_type_parameter(target);
            if target_constraint.is_nil() {
                target_constraint = self.unknown_type;
            }
            let target_constraint = self.instantiate_type(target_constraint, mapper);
            if !self.is_type_identical_to(source_constraint, target_constraint) {
                return false;
            }
            // We don't compare defaults - we just use the type parameter defaults from the first signature that seems to match.
            // It might make sense to combine these defaults in the future, but doing so intelligently requires knowing
            // if the parameter is used covariantly or contravariantly (so we intersect if it's used like a parameter or union if used like a return type)
            // and, since it's just an inference _default_, just picking one arbitrarily works OK.
        }
        true
    }

    // Go: checker/relater.go:2304 compareTypePredicatesIdentical
    pub fn compare_type_predicates_identical(
        &mut self,
        source: TypePredicateId,
        target: TypePredicateId,
        compare_types: &mut dyn FnMut(&mut Checker, TypeId, TypeId) -> Ternary,
    ) -> Ternary {
        if source.is_nil() || target.is_nil() || !self.type_predicate_kinds_match(source, target) {
            return Ternary::FALSE;
        }
        let (source_type, target_type) = (self.pred(source).t, self.pred(target).t);
        if source_type == target_type {
            return Ternary::TRUE;
        }
        if source_type.is_some() && target_type.is_some() {
            return compare_types(self, source_type, target_type);
        }
        Ternary::FALSE
    }
}
