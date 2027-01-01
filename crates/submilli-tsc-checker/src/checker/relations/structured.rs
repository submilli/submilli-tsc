//! `recursive_type_related_to` and the relation of object, conditional, mapped and
//! generic types.

use crate::checker::profile::{Generic, Variances};
use crate::diagnostics::Message;
use crate::prelude::*;

/// Go `a == b` on `*ErrorChain` values (pointer equality, nil == nil).
fn error_chain_eq(a: &Option<Rc<ErrorChain>>, b: &Option<Rc<ErrorChain>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
        _ => false,
    }
}

/// Go closure `relateVariances` inside `structuredTypeRelatedToWorker`. It
/// assigns the enclosing `result`, `varianceCheckFailed` and
/// `originalErrorChain` locals, so those are passed by `&mut`.
#[allow(clippy::too_many_arguments)]
fn relate_variances(
    c: &mut Checker,
    r: &Rc<RefCell<Relater>>,
    source_type_arguments: &[TypeId],
    target_type_arguments: &[TypeId],
    (variances, elaborates): (&[VarianceFlags], bool),
    intersection_state: IntersectionState,
    report_errors: bool,
    save_error_state: &ErrorState,
    result: &mut Ternary,
    variance_check_failed: &mut bool,
    original_error_chain: &mut Option<Rc<ErrorChain>>,
) -> (Ternary, bool) {
    *result = c.type_arguments_related_to(
        r,
        source_type_arguments,
        target_type_arguments,
        variances,
        report_errors,
        intersection_state,
    );
    if *result != Ternary::FALSE {
        return (*result, true);
    }
    if variances
        .iter()
        .any(|v| v.intersects(VarianceFlags::ALLOWS_STRUCTURAL_FALLBACK))
    {
        // If some type parameter was `Unmeasurable` or `Unreliable`, and we couldn't pass by assuming it was identical, then we
        // have to allow a structural fallback check
        // We elide the variance-based error elaborations, since those might not be too helpful, since we'll potentially
        // be assuming identity of the type parameter.
        *original_error_chain = None;
        c.restore_error_state(r, save_error_state.clone());
        return (Ternary::FALSE, false);
    }
    let allow_structural_fallback = c.has_covariant_void_argument(target_type_arguments, variances);
    *variance_check_failed = !allow_structural_fallback;
    // The type arguments did not relate appropriately, but it may be because we have no variance
    // information (in which case typeArgumentsRelatedTo defaulted to covariance for all type
    // arguments). It might also be the case that the target type has a 'void' type argument for
    // a covariant type parameter that is only used in return positions within the generic type
    // (in which case any type argument is permitted on the source side). In those cases we proceed
    // with a structural comparison. Otherwise, we know for certain the instantiations aren't
    // related and we can return here.
    if !variances.is_empty() && !allow_structural_fallback {
        // In some cases generic types that are covariant in regular type checking mode become
        // invariant in --strictFunctionTypes mode because one or more type parameters are used in
        // both co- and contravariant positions. In order to make it easier to diagnose *why* such
        // types are invariant, if any of the type parameters are invariant we reset the reported
        // errors and instead force a structural comparison (which will include elaborations that
        // reveal the reason).
        // We can switch on `reportErrors` here, since varianceCheckFailed guarantees we return `False`,
        // we can return `False` early here to skip calculating the structural error message we don't need.
        // SUBMILLI INTERVENTION (O-21): a strict measure of the generic
        // that a hook decided (`hook_variances`' row, `elaborates` false)
        // elaborates its failure by the type arguments, as the pin
        // elaborates a covariant parameter's, not structurally: each
        // nested level would relate again structurally, exponential in
        // the nesting, where the pin's measure (a writable member's
        // parameter, covariant there, D-933) relates by the variances
        // alone; Go: checker/relater.go:structuredTypeRelatedToWorker.
        if *variance_check_failed
            && !(report_errors
                && elaborates
                && variances
                    .iter()
                    .any(|v| (*v & VarianceFlags::VARIANCE_MASK) == VarianceFlags::INVARIANT))
        {
            return (Ternary::FALSE, true);
        }
        // We remember the original error information so we can restore it in case the structural
        // comparison unexpectedly succeeds. This can happen when the structural comparison result
        // is a Ternary.Maybe for example caused by the recursion depth limiter.
        *original_error_chain = r.borrow().error_chain.clone();
        c.restore_error_state(r, save_error_state.clone());
    }
    (Ternary::FALSE, false)
}

impl<'a> Checker<'a> {
    // Determine if possibly recursive types are related. First, check if the result is already available in the global cache.
    // Second, check if we have already started a comparison of the given two types in which case we assume the result to be true.
    // Third, check if both types are part of deeply nested chains of generic type instantiations and if so assume the types are
    // equal and infinitely expanding. Fourth, if we have reached a depth of 100 nested comparisons, assume we have runaway recursion
    // and issue an error. Otherwise, actually compare the structure of the two types.
    // Go: checker/relater.go:3095 recursiveTypeRelatedTo
    pub fn recursive_type_related_to(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
        intersection_state: IntersectionState,
        recursion_flags: RecursionFlags,
    ) -> Ternary {
        // PORT: perf. One borrow of `r` for `overflow` and the relation.
        // SUBMILLI INTERVENTION (D-907): and the relating stack's depth, at
        // which a strict failure the depth's hook caused holds; Go:
        // checker/relater.go:recursiveTypeRelatedTo.
        let (overflow, kind, strictness, depth) = {
            let rb = r.borrow();
            (
                rb.overflow,
                rb.kind,
                rb.strictness,
                rb.source_stack.len().max(rb.target_stack.len()),
            )
        };
        if overflow {
            // Note that stack depth overflows can cause _any_ relation involving structured types to become false, so it is
            // important to have well-defined behavior even in cases that shouldn't normally occur.
            return Ternary::FALSE;
        }
        let is_identity = kind == RelationKind::Identity;
        let (id, constrained) = self.get_relation_key(
            source,
            target,
            intersection_state,
            is_identity,
            false, /*ignoreConstraints*/
        );
        // SUBMILLI INTERVENTION (D-907): a strict relater holds the pair by
        // a key of its cast orientation (`oriented_key`); Go:
        // checker/relater.go:recursiveTypeRelatedTo.
        let id = self.oriented_key(strictness, id, source);
        // SUBMILLI INTERVENTION (D-906): a strict check's relater reads its
        // own cache (`profile::relations`); Go: checker/relater.go:recursiveTypeRelatedTo.
        let entry = self.relater_relation(kind, strictness).borrow().get(id);
        if entry != RelationComparisonResult::NONE {
            if report_errors
                && entry.intersects(RelationComparisonResult::FAILED)
                && !entry.intersects(RelationComparisonResult::OVERFLOW)
            {
                // We are elaborating errors and the cached result is a failure not due to a comparison overflow,
                // so we will do the comparison again to generate an error message.
            } else if entry.intersects(RelationComparisonResult::FAILED)
                && !self.cached_failure_stands(kind, strictness, id, depth)
            {
                // SUBMILLI INTERVENTION (D-907): a strict failure that does
                // not hold here (a hook was undecided in it, or the depth's
                // hook caused it deeper than here) is related again; Go:
                // checker/relater.go:recursiveTypeRelatedTo.
            } else {
                self.reliability_flags |= entry
                    & (RelationComparisonResult::REPORTS_UNMEASURABLE
                        | RelationComparisonResult::REPORTS_UNRELIABLE);
                if report_errors && entry.intersects(RelationComparisonResult::OVERFLOW) {
                    let source_string = self.type_to_string_exported(source);
                    let target_string = self.type_to_string_exported(target);
                    self.report_error(
                        r,
                        diag::Excessive_complexity_comparing_types_0_and_1,
                        args![source_string, target_string],
                    );
                }
                if entry.intersects(RelationComparisonResult::SUCCEEDED) {
                    return Ternary::TRUE;
                }
                // SUBMILLI INTERVENTION (D-907): a strict failure a hook
                // caused names that hook; Go: checker/relater.go:recursiveTypeRelatedTo.
                self.note_cached_failure(kind, strictness, id);
                return Ternary::FALSE;
            }
        }
        {
            // PORT: perf. One borrow of `r` for both tests.
            let mut rb = r.borrow_mut();
            if rb.relation_count <= 0 {
                rb.overflow = true;
                return Ternary::FALSE;
            }
            // If source and target are already being compared, consider them related with assumptions
            // PORT: perf. A linear scan while the stack is small (see
            // `Relater::maybe_keys_contain`).
            if rb.maybe_keys_contain(&id) {
                return Ternary::MAYBE;
            }
        }
        // A constrained key indicates that we have type references that reference constrained
        // type parameters. For such keys we also check against the key we would have gotten if all type parameters
        // were unconstrained.
        if constrained {
            let (broadest_equivalent_id, _) = self.get_relation_key(
                source,
                target,
                intersection_state,
                is_identity,
                true, /*ignoreConstraints*/
            );
            // SUBMILLI INTERVENTION (D-907): as `id`; Go:
            // checker/relater.go:recursiveTypeRelatedTo.
            let broadest_equivalent_id =
                self.oriented_key(strictness, broadest_equivalent_id, source);
            if r.borrow().maybe_keys_contain(&broadest_equivalent_id) {
                return Ternary::MAYBE;
            }
        }
        // PORT: one borrow for the stack pushes. The borrow is held across
        // isDeeplyNestedType, which cannot reach `r` (it is not in the
        // relater pool while in use).
        let (maybe_start, save_expanding_flags, expanding_flags) = {
            let mut guard = r.borrow_mut();
            // Reborrow so the stack and its ids can be borrowed apart.
            let rb = &mut *guard;
            if rb.source_stack.len() == 100 || rb.target_stack.len() == 100 {
                // We stop relating if we reach 100 levels of nesting. This is a backstop to catch infinite recursion
                // that wasn't caught by isDeeplyNestedType. It will also stop relating types that truly are over 100
                // levels deep, but those are exceedingly rare.
                // SUBMILLI INTERVENTION (O-121): a strict check's relation
                // fails here (row `relation-depth`), the pin's assumes the
                // types related (`hook_relation_depth`); Go:
                // checker/relater.go:recursiveTypeRelatedTo.
                drop(guard);
                return self.hook_relation_depth(r, strictness, source, target, report_errors);
            }
            let maybe_start = rb.maybe_keys.len() as i32;
            rb.push_maybe_key(id);
            let save_expanding_flags = rb.expanding_flags;
            if recursion_flags.intersects(RecursionFlags::SOURCE) {
                rb.source_stack.push(source);
                if !rb.expanding_flags.intersects(ExpandingFlags::SOURCE)
                    && self.is_deeply_nested_relater_type(
                        source,
                        &rb.source_stack,
                        &mut rb.source_ids,
                        3,
                    )
                {
                    rb.expanding_flags |= ExpandingFlags::SOURCE;
                }
            }
            if recursion_flags.intersects(RecursionFlags::TARGET) {
                rb.target_stack.push(target);
                if !rb.expanding_flags.intersects(ExpandingFlags::TARGET)
                    && self.is_deeply_nested_relater_type(
                        target,
                        &rb.target_stack,
                        &mut rb.target_ids,
                        3,
                    )
                {
                    rb.expanding_flags |= ExpandingFlags::TARGET;
                }
            }
            (maybe_start, save_expanding_flags, rb.expanding_flags)
        };
        let save_reliability_flags = self.reliability_flags;
        self.reliability_flags = RelationComparisonResult::NONE;
        // SUBMILLI INTERVENTION (D-907): a strict run keeps the hook that
        // fired in the pair apart, and beside the pair's failure in its
        // cache; Go: checker/relater.go:recursiveTypeRelatedTo.
        let scope = self.enter_fired_scope();
        let result = if expanding_flags == ExpandingFlags::BOTH {
            Ternary::MAYBE
        } else {
            self.structured_type_related_to(r, source, target, report_errors, intersection_state)
        };
        self.leave_pair_scope(scope, kind, strictness, id, result == Ternary::FALSE, depth);
        let propagating_variance_flags = self.reliability_flags;
        self.reliability_flags |= save_reliability_flags;
        let at_depth_zero = {
            let mut guard = r.borrow_mut();
            let rb = &mut *guard;
            if recursion_flags.intersects(RecursionFlags::SOURCE) {
                rb.source_stack.pop();
                rb.source_ids.truncate(rb.source_stack.len());
            }
            if recursion_flags.intersects(RecursionFlags::TARGET) {
                rb.target_stack.pop();
                rb.target_ids.truncate(rb.target_stack.len());
            }
            rb.expanding_flags = save_expanding_flags;
            rb.source_stack.is_empty() && rb.target_stack.is_empty()
        };
        if result != Ternary::FALSE {
            if result == Ternary::TRUE || at_depth_zero {
                if result == Ternary::TRUE || result == Ternary::MAYBE {
                    // If result is definitely true, record all maybe keys as having succeeded. Also, record Ternary.Maybe
                    // results as having succeeded once we reach depth 0, but never record Ternary.Unknown results.
                    self.reset_maybe_stack(r, maybe_start, propagating_variance_flags, true);
                } else {
                    self.reset_maybe_stack(r, maybe_start, propagating_variance_flags, false);
                }
            }
            // Note: it's intentional that we don't reset in the else case;
            // we leave them on the stack such that when we hit depth zero
            // above, we can report all of them as successful.
        } else {
            // A false result goes straight into global cache (when something is false under
            // assumptions it will also be false without assumptions)
            let mut rb = r.borrow_mut();
            // SUBMILLI INTERVENTION (D-906): into the strict check's own
            // cache for its relater; Go: checker/relater.go:recursiveTypeRelatedTo.
            self.relater_relation(rb.kind, rb.strictness)
                .borrow_mut()
                .set(
                    id,
                    RelationComparisonResult::FAILED | propagating_variance_flags,
                );
            rb.relation_count -= 1;
            drop(rb);
            self.reset_maybe_stack(r, maybe_start, propagating_variance_flags, false);
        }
        result
    }

    // Go: checker/relater.go:3202 resetMaybeStack
    pub fn reset_maybe_stack(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        maybe_start: i32,
        propagating_variance_flags: RelationComparisonResult,
        mark_all_as_succeeded: bool,
    ) {
        let mut guard = r.borrow_mut();
        // Reborrow so the fields can be borrowed apart.
        let rb = &mut *guard;
        let maybe_start = maybe_start as usize;
        if mark_all_as_succeeded {
            // SUBMILLI INTERVENTION (D-906): into the strict check's own
            // cache for its relater; Go: checker/relater.go:resetMaybeStack.
            let mut relation = self.relater_relation(rb.kind, rb.strictness).borrow_mut();
            for &key in &rb.maybe_keys[maybe_start..] {
                relation.set(
                    key,
                    RelationComparisonResult::SUCCEEDED | propagating_variance_flags,
                );
                rb.relation_count -= 1;
            }
        }
        // PORT: perf. The set deletes happen here, in one step when the
        // stack becomes small (see `Relater::truncate_maybe_keys`).
        rb.truncate_maybe_keys(maybe_start);
    }

    // Go: checker/relater.go:3213 getErrorState
    // PERF: both fields are shared (`RelatedInfo`), so the state and each
    // copy of it copy two pointers, as Go copies a chain pointer and a slice
    // header. Before, each state copied and dropped a `Vec<Diagnostic>`.
    #[inline]
    pub fn get_error_state(&self, r: &Rc<RefCell<Relater>>) -> ErrorState {
        let rb = r.borrow();
        ErrorState {
            error_chain: rb.error_chain.clone(),
            related_info: rb.related_info.clone(),
        }
    }

    // Go: checker/relater.go:3220 restoreErrorState
    // PORT: Go passes `errorState` by value. Callers that reuse a saved state
    // pass a clone.
    pub fn restore_error_state(&mut self, r: &Rc<RefCell<Relater>>, e: ErrorState) {
        let mut rb = r.borrow_mut();
        rb.error_chain = e.error_chain;
        rb.related_info = e.related_info;
    }

    // Go: checker/relater.go:3225 structuredTypeRelatedTo
    pub fn structured_type_related_to(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        let save_error_state = self.get_error_state(r);
        let mut result = self.structured_type_related_to_worker(
            r,
            source,
            target,
            report_errors,
            intersection_state,
        );
        if !relation_is(r, RelationKind::Identity) {
            // The combined constraint of an intersection type is the intersection of the constraints of
            // the constituents. When an intersection type contains instantiable types with union type
            // constraints, there are situations where we need to examine the combined constraint. One is
            // when the target is a union type. Another is when the intersection contains types belonging
            // to one of the disjoint domains. For example, given type variables T and U, each with the
            // constraint 'string | number', the combined constraint of 'T & U' is 'string | number' and
            // we need to check this constraint against a union on the target side. Also, given a type
            // variable V constrained to 'string | number', 'V & number' has a combined constraint of
            // 'string & number | number & number' which reduces to just 'number'.
            // This also handles type parameters, as a type parameter with a union constraint compared against a union
            // needs to have its constraint hoisted into an intersection with said type parameter, this way
            // the type param can be compared with itself in the target (with the influence of its constraint to match other parts)
            // For example, if `T extends 1 | 2` and `U extends 2 | 3` and we compare `T & U` to `T & U & (1 | 2 | 3)`
            let source_flags = self.ty(source).flags;
            let target_flags = self.ty(target).flags;
            // SUBMILLI INTERVENTION (O-1136): `Object.values` and
            // `Object.entries` list the `undefined` that an optional member may
            // hold (`hook_options_listed`, row `optional-member-values`), asked of
            // objects alone, as each type read is priced in a loop (D-983); Go:
            // checker/relater.go:structuredTypeRelatedTo.
            if target_flags.intersects(TypeFlags::OBJECT)
                && source_flags.intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
            {
                result = self.hook_options_listed(
                    r,
                    (source, target),
                    result,
                    (report_errors, intersection_state),
                );
            }
            if result == Ternary::FALSE
                && (source_flags.intersects(TypeFlags::INTERSECTION)
                    || source_flags.intersects(TypeFlags::TYPE_PARAMETER)
                        && target_flags.intersects(TypeFlags::UNION))
            {
                let source_types: SharedList<TypeId> =
                    if source_flags.intersects(TypeFlags::INTERSECTION) {
                        self.ty(source).types_list()
                    } else {
                        vec![source].into()
                    };
                let constraint = self.get_effective_constraint_of_intersection(
                    &source_types,
                    target_flags.intersects(TypeFlags::UNION),
                );
                if constraint.is_some()
                    && self.every_type(constraint, &mut |_c: &mut Checker, c: TypeId| c != source)
                {
                    // TODO: Stack errors so we get a pyramid for the "normal" comparison above, _and_ a second for this
                    result = self.is_related_to_ex(
                        r,
                        constraint,
                        target,
                        RecursionFlags::SOURCE,
                        false, /*reportErrors*/
                        None,  /*headMessage*/
                        intersection_state,
                    );
                }
            }
            // When the target is an intersection we need an extra property check in order to detect nested excess
            // properties and nested weak types. The following are motivating examples that all should be errors, but
            // aren't without this extra property check:
            //
            //   let obj: { a: { x: string } } & { c: number } = { a: { x: 'hello', y: 2 }, c: 5 };  // Nested excess property
            //
            //   declare let wrong: { a: { y: string } };
            //   let weak: { a?: { x?: number } } & { c?: string } = wrong;  // Nested weak object type
            //
            if result != Ternary::FALSE
                && !intersection_state.intersects(IntersectionState::TARGET)
                && target_flags.intersects(TypeFlags::INTERSECTION)
                && !self.is_generic_object_type(target)
                && source_flags.intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
            {
                // SUBMILLI INTERVENTION (O-28): in the strict
                // assignability, a brand's phantom members relate to
                // another brand's with no member or container hook.
                let branded = self.enter_branded_properties(r, source, target);
                result &= self.properties_related_to(
                    r,
                    source,
                    target,
                    report_errors,
                    &FxHashSet::default(), /*excludedProperties*/
                    false,                 /*optionalsOnly*/
                    IntersectionState::NONE,
                );
                self.leave_branded_properties(branded);
                if result != Ternary::FALSE
                    && self.is_object_literal_type(source)
                    && self
                        .ty(source)
                        .object_flags
                        .intersects(ObjectFlags::FRESH_LITERAL)
                {
                    result &= self.index_signatures_related_to(
                        r,
                        source,
                        target,
                        false, /*sourceIsPrimitive*/
                        report_errors,
                        IntersectionState::NONE,
                    );
                }
            // When the source is an intersection we need an extra check of any optional properties in the target to
            // detect possible mismatched property types. For example:
            //
            //   function foo<T extends object>(x: { a?: string }, y: T & { a: boolean }) {
            //     x = y;  // Mismatched property in source intersection
            //   }
            //
            } else if result != Ternary::FALSE
                && self.is_non_generic_object_type(target)
                && !self.is_array_or_tuple_type(target)
                && self.is_source_intersection_needing_extra_check(r, source, target)
            {
                result &= self.properties_related_to(
                    r,
                    source,
                    target,
                    report_errors,
                    &FxHashSet::default(), /*excludedProperties*/
                    true,                  /*optionalsOnly*/
                    intersection_state,
                );
            }
        }
        // SUBMILLI INTERVENTION (O-28): in the strict assignability, a brand
        // (an intersection of a primitive and an object type) relates to an
        // object type or `object` only as its primitive part does (row
        // `branded-primitive-object-view`, `hook_branded_primitive_view`,
        // D-935); Go: checker/relater.go:structuredTypeRelatedTo.
        let result = self.hook_branded_primitive_view(
            r,
            (source, target),
            result,
            report_errors,
            intersection_state,
        );
        if result != Ternary::FALSE {
            self.restore_error_state(r, save_error_state);
        }
        result
    }

    // Go: checker/relater.go:3287 isSourceIntersectionNeedingExtraCheck
    pub fn is_source_intersection_needing_extra_check(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
    ) -> bool {
        if !self.ty(source).flags.intersects(TypeFlags::INTERSECTION) {
            return false;
        }
        let apparent = self.get_apparent_type(source);
        self.ty(apparent)
            .flags
            .intersects(TypeFlags::STRUCTURED_TYPE)
            && !self.ty(source).types().iter().any(|&t| {
                t == target
                    || self
                        .ty(t)
                        .object_flags
                        .intersects(ObjectFlags::NON_INFERRABLE_TYPE)
            })
    }

    // Go: checker/relater.go:3294 structuredTypeRelatedToWorker
    pub fn structured_type_related_to_worker(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        let mut source = source;
        let mut result = Ternary::FALSE;
        let mut variance_check_failed = false;
        let mut original_error_chain: Option<Rc<ErrorChain>> = None;
        let save_error_state = self.get_error_state(r);
        // PORT: the Go closure `relateVariances` is the free fn `relate_variances`.
        let is_identity = relation_is(r, RelationKind::Identity);
        let source_flags = self.ty(source).flags;
        let target_flags = self.ty(target).flags;
        if is_identity {
            // We've already checked that source.flags and target.flags are identical
            if source_flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
                let mut result = self.each_type_related_to_some_type(r, source, target);
                if result != Ternary::FALSE {
                    result &= self.each_type_related_to_some_type(r, target, source);
                }
                return result;
            } else if source_flags.intersects(TypeFlags::INDEX) {
                let s = self.ty(source).target();
                let t = self.ty(target).target();
                return self.is_related_to(
                    r,
                    s,
                    t,
                    RecursionFlags::BOTH,
                    false, /*reportErrors*/
                );
            } else if source_flags.intersects(TypeFlags::INDEXED_ACCESS) {
                let (s_obj, s_idx) = {
                    let d = self.ty(source).as_indexed_access_type();
                    (d.object_type, d.index_type)
                };
                let (t_obj, t_idx) = {
                    let d = self.ty(target).as_indexed_access_type();
                    (d.object_type, d.index_type)
                };
                result = self.is_related_to(
                    r,
                    s_obj,
                    t_obj,
                    RecursionFlags::BOTH,
                    false, /*reportErrors*/
                );
                if result != Ternary::FALSE {
                    result &= self.is_related_to(
                        r,
                        s_idx,
                        t_idx,
                        RecursionFlags::BOTH,
                        false, /*reportErrors*/
                    );
                    if result != Ternary::FALSE {
                        return result;
                    }
                }
            } else if source_flags.intersects(TypeFlags::CONDITIONAL) {
                let (s_dist, s_check, s_extends) = {
                    let d = self.ty(source).as_conditional_type();
                    (
                        d.root.borrow().is_distributive,
                        d.check_type,
                        d.extends_type,
                    )
                };
                let (t_dist, t_check, t_extends) = {
                    let d = self.ty(target).as_conditional_type();
                    (
                        d.root.borrow().is_distributive,
                        d.check_type,
                        d.extends_type,
                    )
                };
                if s_dist == t_dist {
                    result = self.is_related_to(
                        r,
                        s_check,
                        t_check,
                        RecursionFlags::BOTH,
                        false, /*reportErrors*/
                    );
                    if result != Ternary::FALSE {
                        result &= self.is_related_to(
                            r,
                            s_extends,
                            t_extends,
                            RecursionFlags::BOTH,
                            false, /*reportErrors*/
                        );
                        if result != Ternary::FALSE {
                            let s_true = self.get_true_type_from_conditional_type(source);
                            let t_true = self.get_true_type_from_conditional_type(target);
                            result &= self.is_related_to(
                                r,
                                s_true,
                                t_true,
                                RecursionFlags::BOTH,
                                false, /*reportErrors*/
                            );
                            if result != Ternary::FALSE {
                                let s_false = self.get_false_type_from_conditional_type(source);
                                let t_false = self.get_false_type_from_conditional_type(target);
                                result &= self.is_related_to(
                                    r,
                                    s_false,
                                    t_false,
                                    RecursionFlags::BOTH,
                                    false, /*reportErrors*/
                                );
                                if result != Ternary::FALSE {
                                    return result;
                                }
                            }
                        }
                    }
                }
            } else if source_flags.intersects(TypeFlags::SUBSTITUTION) {
                let (s_base, s_constraint) = {
                    let d = self.ty(source).as_substitution_type();
                    (d.base_type, d.constraint)
                };
                let (t_base, t_constraint) = {
                    let d = self.ty(target).as_substitution_type();
                    (d.base_type, d.constraint)
                };
                result = self.is_related_to(
                    r,
                    s_base,
                    t_base,
                    RecursionFlags::BOTH,
                    false, /*reportErrors*/
                );
                if result != Ternary::FALSE {
                    result &= self.is_related_to(
                        r,
                        s_constraint,
                        t_constraint,
                        RecursionFlags::BOTH,
                        false, /*reportErrors*/
                    );
                    if result != Ternary::FALSE {
                        return result;
                    }
                }
            } else if source_flags.intersects(TypeFlags::TEMPLATE_LITERAL) {
                let (s_texts, s_types) = {
                    let d = self.ty(source).as_template_literal_type();
                    (d.texts.clone(), d.types.clone())
                };
                let (t_texts, t_types) = {
                    let d = self.ty(target).as_template_literal_type();
                    (d.texts.clone(), d.types.clone())
                };
                if s_texts == t_texts {
                    result = Ternary::TRUE;
                    for (i, &source_type) in s_types.iter().enumerate() {
                        let target_type = t_types[i];
                        result &= self.is_related_to(
                            r,
                            source_type,
                            target_type,
                            RecursionFlags::BOTH,
                            false, /*reportErrors*/
                        );
                        if result == Ternary::FALSE {
                            return result;
                        }
                    }
                    return result;
                }
            } else if source_flags.intersects(TypeFlags::STRING_MAPPING) {
                if self.ty(source).symbol == self.ty(target).symbol {
                    let s = self.ty(source).as_string_mapping_type().target;
                    let t = self.ty(target).as_string_mapping_type().target;
                    return self.is_related_to(
                        r,
                        s,
                        t,
                        RecursionFlags::BOTH,
                        false, /*reportErrors*/
                    );
                }
            }
            if !source_flags.intersects(TypeFlags::OBJECT) {
                return Ternary::FALSE;
            }
        } else if source_flags.intersects(TypeFlags::UNION_OR_INTERSECTION)
            || target_flags.intersects(TypeFlags::UNION_OR_INTERSECTION)
        {
            result = self.union_or_intersection_related_to(
                r,
                source,
                target,
                report_errors,
                intersection_state,
            );
            if result != Ternary::FALSE {
                return result;
            }
            // The ordered decomposition above doesn't handle all cases. Specifically, we also need to handle:
            // Source is instantiable (e.g. source has union or intersection constraint).
            // Source is an object, target is a union (e.g. { a, b: boolean } <=> { a, b: true } | { a, b: false }).
            // Source is an intersection, target is an object (e.g. { a } & { b } <=> { a, b }).
            // Source is an intersection, target is a union (e.g. { a } & { b: boolean } <=> { a, b: true } | { a, b: false }).
            // Source is an intersection, target instantiable (e.g. string & { tag } <=> T["a"] constrained to string & { tag }).
            if !(source_flags.intersects(TypeFlags::INSTANTIABLE)
                || source_flags.intersects(TypeFlags::OBJECT)
                    && target_flags.intersects(TypeFlags::UNION)
                || source_flags.intersects(TypeFlags::INTERSECTION)
                    && target_flags
                        .intersects(TypeFlags::OBJECT | TypeFlags::UNION | TypeFlags::INSTANTIABLE))
            {
                return Ternary::FALSE;
            }
        }
        // We limit alias variance probing to only object and conditional types since their alias behavior
        // is more predictable than other, interned types, which may or may not have an alias depending on
        // the order in which things were checked.
        let source_alias = self.ty(source).alias.clone();
        let target_alias = self.ty(target).alias.clone();
        if let (Some(sa), Some(ta)) = (&source_alias, &target_alias) {
            if source_flags.intersects(TypeFlags::OBJECT | TypeFlags::CONDITIONAL)
                && !sa.type_arguments.is_empty()
                && sa.symbol == ta.symbol
                && !(self.is_marker_type(source) || self.is_marker_type(target))
            {
                // SUBMILLI INTERVENTION (O-23): as a generic type's
                // reference, an alias the program declares by the variances
                // the strict check measured (`hook_variances`), or
                // structurally where a hook could not decide them; Go:
                // checker/relater.go:structuredTypeRelatedToWorker.
                let (variances, strict_row) = match self
                    .hook_variances(r, Generic::Alias(sa.symbol))
                {
                    None => (Some(self.get_alias_variances(sa.symbol)), None),
                    Some(Variances::Measured(measured)) => (Some(measured.variances), measured.row),
                    Some(Variances::Structural) => (None, None),
                };
                if let Some(variances) = variances {
                    if variances.is_empty() {
                        return Ternary::UNKNOWN;
                    }
                    let params = self.type_alias_links.get(sa.symbol).type_parameters.clone();
                    let min_params = self.get_min_type_argument_count(&params);
                    let source_types =
                        self.fill_missing_type_arguments(&sa.type_arguments, &params, min_params);
                    let target_types =
                        self.fill_missing_type_arguments(&ta.type_arguments, &params, min_params);
                    let (variance_result, ok) = relate_variances(
                        self,
                        r,
                        &source_types,
                        &target_types,
                        (&variances, strict_row.is_none()),
                        intersection_state,
                        report_errors,
                        &save_error_state,
                        &mut result,
                        &mut variance_check_failed,
                        &mut original_error_chain,
                    );
                    if ok {
                        if variance_result == Ternary::FALSE {
                            self.note_variances_failed(strict_row, source, target, report_errors);
                        }
                        return variance_result;
                    }
                }
            }
        }
        // For a generic type T and a type U that is assignable to T, [...U] is assignable to T, U is assignable to readonly [...T],
        // and U is assignable to [...T] when U is constrained to a mutable array or tuple type.
        if self.is_single_element_generic_tuple_type(source)
            && !self.target_tuple_type(source).readonly
        {
            let first = self.type_arguments_of(source)[0];
            result = self.is_related_to(
                r,
                first,
                target,
                RecursionFlags::SOURCE,
                false, /*reportErrors*/
            );
            if result != Ternary::FALSE {
                return result;
            }
        }
        if self.is_single_element_generic_tuple_type(target) && {
            let readonly = self.target_tuple_type(target).readonly;
            readonly || {
                let base = self.get_base_constraint_or_type(source);
                self.is_mutable_array_or_tuple(base)
            }
        } {
            let first = self.type_arguments_of(target)[0];
            result = self.is_related_to(
                r,
                source,
                first,
                RecursionFlags::TARGET,
                false, /*reportErrors*/
            );
            if result != Ternary::FALSE {
                return result;
            }
        }
        if target_flags.intersects(TypeFlags::TYPE_PARAMETER) {
            // A source type { [P in Q]: X } is related to a target type T if keyof T is related to Q and X is related to T[Q].
            if self.ty(source).object_flags.intersects(ObjectFlags::MAPPED)
                && self
                    .ty(source)
                    .as_mapped_type()
                    .declaration()
                    .name_type(self.ast)
                    .is_nil()
                && {
                    let index_type = self.get_index_type(target);
                    let constraint_type = self.get_constraint_type_from_mapped_type(source);
                    self.is_related_to(r, index_type, constraint_type, RecursionFlags::BOTH, false)
                        != Ternary::FALSE
                }
            {
                if !self
                    .get_mapped_type_modifiers(source)
                    .intersects(MappedTypeModifiers::INCLUDE_OPTIONAL)
                {
                    let template_type = self.get_template_type_from_mapped_type(source);
                    let type_parameter = self.get_type_parameter_from_mapped_type(source);
                    let indexed_access_type = self.get_indexed_access_type(target, type_parameter);
                    result = self.is_related_to(
                        r,
                        template_type,
                        indexed_access_type,
                        RecursionFlags::BOTH,
                        report_errors,
                    );
                    // SUBMILLI INTERVENTION (O-22): in the strict assignability
                    // one that says `readonly` is not related to the type
                    // parameter, which may be written (D-1965), nor is it a strict
                    // subtype of it in `submilli` mode (D-1967;
                    // `hook_mapped_readonly_view`); Go:
                    // checker/relater.go:structuredTypeRelatedToWorker
                    result = self.hook_mapped_readonly_view(r, (source, target), result);
                    if result != Ternary::FALSE {
                        return result;
                    }
                }
            }
            if relation_is(r, RelationKind::Comparable)
                && source_flags.intersects(TypeFlags::TYPE_PARAMETER)
            {
                // This is a carve-out in comparability to essentially forbid comparing a type parameter with another type parameter
                // unless one extends the other. (Remember: comparability is mostly bidirectional!)
                let constraint = self.get_constraint_of_type_parameter(source);
                if constraint.is_some()
                    && self.some_type(constraint, &mut |c: &mut Checker, t: TypeId| {
                        c.ty(t).flags.intersects(TypeFlags::TYPE_PARAMETER)
                    })
                {
                    return self.is_related_to(
                        r,
                        constraint,
                        target,
                        RecursionFlags::SOURCE,
                        false, /*reportErrors*/
                    );
                }
                return Ternary::FALSE;
            }
        } else if target_flags.intersects(TypeFlags::INDEXED_ACCESS) {
            if source_flags.intersects(TypeFlags::INDEXED_ACCESS) {
                // Relate components directly before falling back to constraint relationships
                // A type S[K] is related to a type T[J] if S is related to T and K is related to J.
                let (s_obj, s_idx) = {
                    let d = self.ty(source).as_indexed_access_type();
                    (d.object_type, d.index_type)
                };
                let (t_obj, t_idx) = {
                    let d = self.ty(target).as_indexed_access_type();
                    (d.object_type, d.index_type)
                };
                result = self.is_related_to(r, s_obj, t_obj, RecursionFlags::BOTH, report_errors);
                if result != Ternary::FALSE {
                    result &=
                        self.is_related_to(r, s_idx, t_idx, RecursionFlags::BOTH, report_errors);
                }
                if result != Ternary::FALSE {
                    return result;
                }
                if report_errors {
                    original_error_chain = r.borrow().error_chain.clone();
                }
            }
            // A type S is related to a type T[K] if S is related to C, where C is the base
            // constraint of T[K] for writing.
            if relation_is(r, RelationKind::Assignable) || relation_is(r, RelationKind::Comparable)
            {
                let (object_type, index_type) = {
                    let d = self.ty(target).as_indexed_access_type();
                    (d.object_type, d.index_type)
                };
                let base_object_type = self.get_base_constraint_or_type(object_type);
                let base_index_type = self.get_base_constraint_or_type(index_type);
                if !self.is_generic_object_type(base_object_type)
                    && !self.is_generic_index_type(base_index_type)
                {
                    let access_flags = AccessFlags::WRITING
                        | if base_object_type != object_type {
                            AccessFlags::NO_INDEX_SIGNATURES
                        } else {
                            AccessFlags::NONE
                        };
                    let constraint = self.get_indexed_access_type_or_undefined(
                        base_object_type,
                        base_index_type,
                        access_flags,
                        Node::NIL,
                        None,
                    );
                    if constraint.is_some() {
                        if report_errors && original_error_chain.is_some() {
                            // create a new chain for the constraint error
                            self.restore_error_state(r, save_error_state.clone());
                        }
                        result = self.is_related_to_ex(
                            r,
                            source,
                            constraint,
                            RecursionFlags::TARGET,
                            report_errors,
                            None, /*headMessage*/
                            intersection_state,
                        );
                        if result != Ternary::FALSE {
                            return result;
                        }
                        // prefer the shorter chain of the constraint comparison chain, and the direct comparison chain
                        let current_chain = r.borrow().error_chain.clone();
                        if report_errors
                            && original_error_chain.is_some()
                            && current_chain.is_some()
                        {
                            if chain_depth(&original_error_chain) <= chain_depth(&current_chain) {
                                r.borrow_mut().error_chain = original_error_chain.clone();
                            }
                        }
                    }
                }
            }
            if report_errors {
                original_error_chain = None;
            }
        } else if target_flags.intersects(TypeFlags::INDEX) {
            let (target_type, target_index_flags) = {
                let d = self.ty(target).as_index_type();
                (d.target, d.index_flags)
            };
            // A keyof S is related to a keyof T if T is related to S.
            if source_flags.intersects(TypeFlags::INDEX) {
                let s_target = self.ty(source).as_index_type().target;
                result = self.is_related_to(
                    r,
                    target_type,
                    s_target,
                    RecursionFlags::BOTH,
                    false, /*reportErrors*/
                );
                if result != Ternary::FALSE {
                    return result;
                }
            }
            if self.is_tuple_type(target_type) {
                // An index type can have a tuple type target when the tuple type contains variadic elements.
                // Check if the source is related to the known keys of the tuple type.
                let known_keys = self.get_known_keys_of_tuple_type(target_type);
                result = self.is_related_to(
                    r,
                    source,
                    known_keys,
                    RecursionFlags::TARGET,
                    report_errors,
                );
                if result != Ternary::FALSE {
                    return result;
                }
            } else {
                // A type S is assignable to keyof T if S is assignable to keyof C, where C is the
                // simplified form of T or, if T doesn't simplify, the constraint of T.
                let constraint = self.get_simplified_type_or_constraint(target_type);
                if constraint.is_some() {
                    // We require Ternary.True here such that circular constraints don't cause
                    // false positives. For example, given 'T extends { [K in keyof T]: string }',
                    // 'keyof T' has itself as its constraint and produces a Ternary.Maybe when
                    // related to other types.
                    let index_type = self.get_index_type_ex(
                        constraint,
                        target_index_flags | IndexFlags::NO_REDUCIBLE_CHECK,
                    );
                    if self.is_related_to(
                        r,
                        source,
                        index_type,
                        RecursionFlags::TARGET,
                        report_errors,
                    ) == Ternary::TRUE
                    {
                        return Ternary::TRUE;
                    }
                } else if self.is_generic_mapped_type(target_type) {
                    // generic mapped types that don't simplify or have a constraint still have a very simple set of keys we can compare against
                    // - their nameType or constraintType.
                    // In many ways, this comparison is a deferred version of what `getIndexTypeForMappedType` does to actually resolve the keys for _non_-generic types
                    let name_type = self.get_name_type_from_mapped_type(target_type);
                    let constraint_type = self.get_constraint_type_from_mapped_type(target_type);
                    let target_keys;
                    if name_type.is_some()
                        && self.is_mapped_type_with_keyof_constraint_declaration(target_type)
                    {
                        // we need to get the apparent mappings and union them with the generic mappings, since some properties may be
                        // missing from the `constraintType` which will otherwise be mapped in the object
                        let mapped_keys =
                            self.get_apparent_mapped_type_keys(name_type, target_type);
                        // We still need to include the non-apparent (and thus still generic) keys in the target side of the comparison (in case they're in the source side)
                        target_keys = self.get_union_type(&[mapped_keys, name_type]);
                    } else if name_type.is_some() {
                        target_keys = name_type;
                    } else {
                        target_keys = constraint_type;
                    }
                    if self.is_related_to(
                        r,
                        source,
                        target_keys,
                        RecursionFlags::TARGET,
                        report_errors,
                    ) == Ternary::TRUE
                    {
                        return Ternary::TRUE;
                    }
                }
            }
        } else if target_flags.intersects(TypeFlags::CONDITIONAL) {
            // If we reach 10 levels of nesting for the same conditional type, assume it is an infinitely expanding recursive
            // conditional type and bail out with a Ternary.Maybe result.
            // PORT: read under a borrow of `r`; nothing reached from
            // isDeeplyNestedType can use `r`. The borrow is mutable because
            // the check can fill the stack's recursion ids.
            let nested = {
                let mut guard = r.borrow_mut();
                let rb = &mut *guard;
                self.is_deeply_nested_relater_type(target, &rb.target_stack, &mut rb.target_ids, 10)
            };
            if nested {
                return Ternary::MAYBE;
            }
            let (c_root, c_check_type, c_extends_type) = {
                let c = self.ty(target).as_conditional_type();
                (c.root.clone(), c.check_type, c.extends_type)
            };
            // We check for a relationship to a conditional type target only when the conditional type has no
            // 'infer' positions, is not distributive or is distributive but doesn't reference the check type
            // parameter in either of the result types, and the source isn't an instantiation of the same
            // conditional type (as happens when computing variance).
            // PORT: Go `inferTypeParameters == nil`; an empty Vec stands for nil.
            let no_infer = c_root.borrow().infer_type_parameters.is_empty();
            if no_infer
                && !self.is_distribution_dependent(&c_root)
                && !(source_flags.intersects(TypeFlags::CONDITIONAL)
                    && Rc::ptr_eq(&self.ty(source).as_conditional_type().root, &c_root))
            {
                // Check if the conditional is always true or always false but still deferred for distribution purposes.
                let permissive_check = self.get_permissive_instantiation(c_check_type);
                let permissive_extends = self.get_permissive_instantiation(c_extends_type);
                let skip_true = !self.is_type_assignable_to(permissive_check, permissive_extends);
                let skip_false = !skip_true && {
                    let restrictive_check = self.get_restrictive_instantiation(c_check_type);
                    let restrictive_extends = self.get_restrictive_instantiation(c_extends_type);
                    self.is_type_assignable_to(restrictive_check, restrictive_extends)
                };
                // TODO: Find a nice way to include potential conditional type breakdowns in error output, if they seem good (they usually don't)
                if skip_true {
                    result = Ternary::TRUE;
                } else {
                    let true_type = self.get_true_type_from_conditional_type(target);
                    result = self.is_related_to_ex(
                        r,
                        source,
                        true_type,
                        RecursionFlags::TARGET,
                        false, /*reportErrors*/
                        None,  /*headMessage*/
                        intersection_state,
                    );
                }
                if result != Ternary::FALSE {
                    if skip_false {
                        result &= Ternary::TRUE;
                    } else {
                        let false_type = self.get_false_type_from_conditional_type(target);
                        result &= self.is_related_to_ex(
                            r,
                            source,
                            false_type,
                            RecursionFlags::TARGET,
                            false, /*reportErrors*/
                            None,  /*headMessage*/
                            intersection_state,
                        );
                    }
                    if result != Ternary::FALSE {
                        return result;
                    }
                }
            }
        } else if target_flags.intersects(TypeFlags::TEMPLATE_LITERAL) {
            if source_flags.intersects(TypeFlags::TEMPLATE_LITERAL) {
                if relation_is(r, RelationKind::Comparable) {
                    let unrelated = self.template_literal_types_definitely_unrelated(
                        self.ty(source).as_template_literal_type(),
                        self.ty(target).as_template_literal_type(),
                    );
                    if unrelated {
                        return Ternary::FALSE;
                    }
                    return Ternary::TRUE;
                }
                // Report unreliable variance for type variables referenced in template literal type placeholders.
                // For example, `foo-${number}` is related to `foo-${string}` even though number isn't related to string.
                let report_unreliable_mapper = self.report_unreliable_mapper;
                self.instantiate_type(source, report_unreliable_mapper);
            }
            // PORT: the target data is cloned so the checker is not borrowed during the call.
            // PERF (perffu1): most pairs fail Go's first test, which makes no
            // type, so the clone comes after it.
            if !self.template_literal_match_fails_early(source, target) {
                let target_template = self.ty(target).as_template_literal_type().clone();
                let rr = r.clone();
                if self.is_type_matched_by_template_literal_type(
                    source,
                    &target_template,
                    &mut |c: &mut Checker, s: TypeId, t: TypeId, report_errors: bool| {
                        c.is_related_to_worker(&rr, s, t, report_errors)
                    },
                ) {
                    return Ternary::TRUE;
                }
            }
        } else if target_flags.intersects(TypeFlags::STRING_MAPPING) {
            if !source_flags.intersects(TypeFlags::STRING_MAPPING) {
                if self.is_member_of_string_mapping(source, target) {
                    return Ternary::TRUE;
                }
            }
        } else if self.is_generic_mapped_type(target) && !relation_is(r, RelationKind::Identity) {
            // Check if source type `S` is related to target type `{ [P in Q]: T }` or `{ [P in Q as R]: T}`.
            let keys_remapped = self
                .ty(target)
                .as_mapped_type()
                .declaration()
                .name_type(self.ast)
                .is_some();
            let template_type = self.get_template_type_from_mapped_type(target);
            let modifiers = self.get_mapped_type_modifiers(target);
            if !modifiers.intersects(MappedTypeModifiers::EXCLUDE_OPTIONAL) {
                // If the mapped type has shape `{ [P in Q]: T[P] }`,
                // source `S` is related to target if `T` = `S`, i.e. `S` is related to `{ [P in Q]: S[P] }`.
                if !keys_remapped
                    && self
                        .ty(template_type)
                        .flags
                        .intersects(TypeFlags::INDEXED_ACCESS)
                {
                    let (tt_obj, tt_idx) = {
                        let d = self.ty(template_type).as_indexed_access_type();
                        (d.object_type, d.index_type)
                    };
                    if tt_obj == source
                        && tt_idx == self.get_type_parameter_from_mapped_type(target)
                    {
                        return Ternary::TRUE;
                    }
                }
                if !self.is_generic_mapped_type(source) {
                    // If target has shape `{ [P in Q as R]: T}`, then its keys have type `R`.
                    // If target has shape `{ [P in Q]: T }`, then its keys have type `Q`.
                    let target_keys = if keys_remapped {
                        self.get_name_type_from_mapped_type(target)
                    } else {
                        self.get_constraint_type_from_mapped_type(target)
                    };
                    // Type of the keys of source type `S`, i.e. `keyof S`.
                    let source_keys =
                        self.get_index_type_ex(source, IndexFlags::NO_INDEX_SIGNATURES);
                    let include_optional =
                        modifiers.intersects(MappedTypeModifiers::INCLUDE_OPTIONAL);
                    let filtered_by_applicability = if include_optional {
                        self.intersect_types(target_keys, source_keys)
                    } else {
                        TypeId::NIL
                    };
                    // A source type `S` is related to a target type `{ [P in Q]: T }` if `Q` is related to `keyof S` and `S[Q]` is related to `T`.
                    // A source type `S` is related to a target type `{ [P in Q as R]: T }` if `R` is related to `keyof S` and `S[R]` is related to `T.
                    // A source type `S` is related to a target type `{ [P in Q]?: T }` if some constituent `Q'` of `Q` is related to `keyof S` and `S[Q']` is related to `T`.
                    // A source type `S` is related to a target type `{ [P in Q as R]?: T }` if some constituent `R'` of `R` is related to `keyof S` and `S[R']` is related to `T`.
                    if include_optional
                        && !self
                            .ty(filtered_by_applicability)
                            .flags
                            .intersects(TypeFlags::NEVER)
                        || !include_optional
                            && self.is_related_to(
                                r,
                                target_keys,
                                source_keys,
                                RecursionFlags::BOTH,
                                false,
                            ) != Ternary::FALSE
                    {
                        let template_type = self.get_template_type_from_mapped_type(target);
                        let type_parameter = self.get_type_parameter_from_mapped_type(target);
                        // Fastpath: When the template type has the form `Obj[P]` where `P` is the mapped type parameter, directly compare source `S` with `Obj`
                        // to avoid creating the (potentially very large) number of new intermediate types made by manufacturing `S[P]`.
                        let non_null_component =
                            self.extract_types_of_kind(template_type, !TypeFlags::NULLABLE);
                        let non_null_indexed = {
                            let nn = self.ty(non_null_component);
                            if nn.flags.intersects(TypeFlags::INDEXED_ACCESS) {
                                let d = nn.as_indexed_access_type();
                                Some((d.object_type, d.index_type))
                            } else {
                                None
                            }
                        };
                        let fast_path_object = match non_null_indexed {
                            Some((nn_obj, nn_idx))
                                if !keys_remapped && nn_idx == type_parameter =>
                            {
                                nn_obj
                            }
                            _ => TypeId::NIL,
                        };
                        if fast_path_object.is_some() {
                            let nn_obj = fast_path_object;
                            result = self.is_related_to(
                                r,
                                source,
                                nn_obj,
                                RecursionFlags::TARGET,
                                report_errors,
                            );
                            if result != Ternary::FALSE {
                                return result;
                            }
                        } else {
                            // We need to compare the type of a property on the source type `S` to the type of the same property on the target type,
                            // so we need to construct an indexing type representing a property, and then use indexing type to index the source type for comparison.
                            // If the target type has shape `{ [P in Q]: T }`, then a property of the target has type `P`.
                            // If the target type has shape `{ [P in Q]?: T }`, then a property of the target has type `P`,
                            // but the property is optional, so we only want to compare properties `P` that are common between `keyof S` and `Q`.
                            // If the target type has shape `{ [P in Q as R]: T }`, then a property of the target has type `R`.
                            // If the target type has shape `{ [P in Q as R]?: T }`, then a property of the target has type `R`,
                            // but the property is optional, so we only want to compare properties `R` that are common between `keyof S` and `R`.
                            let mut indexing_type = type_parameter;
                            if keys_remapped {
                                indexing_type = if filtered_by_applicability.is_some() {
                                    filtered_by_applicability
                                } else {
                                    target_keys
                                };
                            } else if filtered_by_applicability.is_some() {
                                indexing_type = self.get_intersection_type(&[
                                    filtered_by_applicability,
                                    type_parameter,
                                ]);
                            }
                            let indexed_access_type =
                                self.get_indexed_access_type(source, indexing_type);
                            // Compare `S[indexingType]` to `T`, where `T` is the type of a property of the target type.
                            result = self.is_related_to(
                                r,
                                indexed_access_type,
                                template_type,
                                RecursionFlags::BOTH,
                                report_errors,
                            );
                            if result != Ternary::FALSE {
                                return result;
                            }
                        }
                    }
                    original_error_chain = r.borrow().error_chain.clone();
                    self.restore_error_state(r, save_error_state.clone());
                }
            }
        }
        if source_flags.intersects(TypeFlags::TYPE_VARIABLE) {
            // IndexedAccess comparisons are handled above in the `target.flags&TypeFlagsIndexedAccess` branch
            if !source_flags.intersects(TypeFlags::INDEXED_ACCESS)
                || !target_flags.intersects(TypeFlags::INDEXED_ACCESS)
            {
                let mut constraint = self.get_constraint_of_type(source);
                if constraint.is_nil() {
                    constraint = self.unknown_type;
                }
                // hi-speed no-this-instantiation check (less accurate, but avoids costly `this`-instantiation when the constraint will suffice), see #28231 for report on why this is needed
                result = self.is_related_to_ex(
                    r,
                    constraint,
                    target,
                    RecursionFlags::SOURCE,
                    false, /*reportErrors*/
                    None,  /*headMessage*/
                    intersection_state,
                );
                if result != Ternary::FALSE {
                    return result;
                }
                let constraint_with_this = self.get_type_with_this_argument(
                    constraint, source, false, /*needApparentType*/
                );
                result = self.is_related_to_ex(
                    r,
                    constraint_with_this,
                    target,
                    RecursionFlags::SOURCE,
                    report_errors
                        && constraint != self.unknown_type
                        && !(target_flags & source_flags).intersects(TypeFlags::TYPE_PARAMETER),
                    None, /*headMessage*/
                    intersection_state,
                );
                if result != Ternary::FALSE {
                    return result;
                }
                if self.is_mapped_type_generic_indexed_access(source) {
                    // For an indexed access type { [P in K]: E}[X], above we have already explored an instantiation of E with X
                    // substituted for P. We also want to explore type { [P in K]: E }[C], where C is the constraint of X.
                    let (s_obj, s_idx) = {
                        let d = self.ty(source).as_indexed_access_type();
                        (d.object_type, d.index_type)
                    };
                    let index_constraint = self.get_constraint_of_type(s_idx);
                    if index_constraint.is_some() {
                        let indexed = self.get_indexed_access_type(s_obj, index_constraint);
                        result = self.is_related_to(
                            r,
                            indexed,
                            target,
                            RecursionFlags::SOURCE,
                            report_errors,
                        );
                        if result != Ternary::FALSE {
                            return result;
                        }
                    }
                }
            }
        } else if source_flags.intersects(TypeFlags::INDEX) {
            let (s_target, s_index_flags) = {
                let d = self.ty(source).as_index_type();
                (d.target, d.index_flags)
            };
            let is_deferred_mapped_index = self.should_defer_index_type(s_target, s_index_flags)
                && self
                    .ty(s_target)
                    .object_flags
                    .intersects(ObjectFlags::MAPPED);
            let string_number_symbol_type = self.string_number_symbol_type;
            result = self.is_related_to(
                r,
                string_number_symbol_type,
                target,
                RecursionFlags::SOURCE,
                report_errors && !is_deferred_mapped_index,
            );
            if result != Ternary::FALSE {
                return result;
            }
            if is_deferred_mapped_index {
                let mapped_type = s_target;
                let name_type = self.get_name_type_from_mapped_type(mapped_type);
                // Unlike on the target side, on the source side we do *not* include the generic part of the `nameType`, since that comes from a
                // (potentially anonymous) mapped type local type parameter, so that'd never assign outside the mapped type body, but we still want to
                // allow assignments of index types of identical (or similar enough) mapped types.
                // eg, `keyof {[X in keyof A]: Obj[X]}` should be assignable to `keyof {[Y in keyof A]: Tup[Y]}` because both map over the same set of keys (`keyof A`).
                // Without this source-side breakdown, a `keyof {[X in keyof A]: Obj[X]}` style type won't be assignable to anything except itself, which is much too strict.
                let source_mapped_keys = if name_type.is_some()
                    && self.is_mapped_type_with_keyof_constraint_declaration(mapped_type)
                {
                    self.get_apparent_mapped_type_keys(name_type, mapped_type)
                } else if name_type.is_some() {
                    name_type
                } else {
                    self.get_constraint_type_from_mapped_type(mapped_type)
                };
                result = self.is_related_to(
                    r,
                    source_mapped_keys,
                    target,
                    RecursionFlags::SOURCE,
                    report_errors,
                );
                if result != Ternary::FALSE {
                    return result;
                }
            }
        } else if source_flags.intersects(TypeFlags::CONDITIONAL) {
            // If we reach 10 levels of nesting for the same conditional type, assume it is an infinitely expanding recursive
            // conditional type and bail out with a Ternary.Maybe result.
            // PORT: read under a borrow of `r`; nothing reached from
            // isDeeplyNestedType can use `r`. The borrow is mutable because
            // the check can fill the stack's recursion ids.
            let nested = {
                let mut guard = r.borrow_mut();
                let rb = &mut *guard;
                self.is_deeply_nested_relater_type(source, &rb.source_stack, &mut rb.source_ids, 10)
            };
            if nested {
                return Ternary::MAYBE;
            }
            if target_flags.intersects(TypeFlags::CONDITIONAL) {
                // Two conditional types 'T1 extends U1 ? X1 : Y1' and 'T2 extends U2 ? X2 : Y2' are related if
                // one of T1 and T2 is related to the other, U1 and U2 are identical types, X1 is related to X2,
                // and Y1 is related to Y2.
                let (source_params, mut source_extends, s_check) = {
                    let d = self.ty(source).as_conditional_type();
                    (
                        d.root.borrow().infer_type_parameters.clone(),
                        d.extends_type,
                        d.check_type,
                    )
                };
                let (t_extends, t_check) = {
                    let d = self.ty(target).as_conditional_type();
                    (d.extends_type, d.check_type)
                };
                let mut mapper = MapperId::NIL;
                if !source_params.is_empty() {
                    // If the source has infer type parameters, we instantiate them in the context of the target
                    let rr = r.clone();
                    let compare_types: TypeComparer = Rc::new(
                        move |c: &mut Checker,
                              s: TypeId,
                              t: TypeId,
                              report_errors: bool|
                              -> Ternary {
                            c.is_related_to_worker(&rr, s, t, report_errors)
                        },
                    );
                    let ctx = self.new_inference_context(
                        &source_params,
                        SignatureId::NIL, /*signature*/
                        InferenceFlags::NONE,
                        Some(compare_types),
                    );
                    self.infer_types(
                        ctx,
                        t_extends,
                        source_extends,
                        InferencePriority::NO_CONSTRAINTS | InferencePriority::ALWAYS_STRICT,
                        false,
                    );
                    let ctx_mapper = self.inference_context(ctx).mapper;
                    source_extends = self.instantiate_type(source_extends, ctx_mapper);
                    mapper = ctx_mapper;
                }
                if self.is_type_identical_to(source_extends, t_extends)
                    && (self.is_related_to(r, s_check, t_check, RecursionFlags::BOTH, false)
                        != Ternary::FALSE
                        || self.is_related_to(r, t_check, s_check, RecursionFlags::BOTH, false)
                            != Ternary::FALSE)
                {
                    let s_true = self.get_true_type_from_conditional_type(source);
                    let s_true = self.instantiate_type(s_true, mapper);
                    let t_true = self.get_true_type_from_conditional_type(target);
                    result =
                        self.is_related_to(r, s_true, t_true, RecursionFlags::BOTH, report_errors);
                    if result != Ternary::FALSE {
                        let s_false = self.get_false_type_from_conditional_type(source);
                        let t_false = self.get_false_type_from_conditional_type(target);
                        result &= self.is_related_to(
                            r,
                            s_false,
                            t_false,
                            RecursionFlags::BOTH,
                            report_errors,
                        );
                    }
                    if result != Ternary::FALSE {
                        return result;
                    }
                }
            }
            // conditionals can be related to one another via normal constraint, as, eg, `A extends B ? O : never` should be assignable to `O`
            // when `O` is a conditional (`never` is trivially assignable to `O`, as is `O`!).
            let default_constraint = self.get_default_constraint_of_conditional_type(source);
            if default_constraint.is_some() {
                result = self.is_related_to(
                    r,
                    default_constraint,
                    target,
                    RecursionFlags::SOURCE,
                    report_errors,
                );
                if result != Ternary::FALSE {
                    return result;
                }
            }
            // conditionals aren't related to one another via distributive constraint as it is much too inaccurate and allows way
            // more assignments than are desirable (since it maps the source check type to its constraint, it loses information).
            if !target_flags.intersects(TypeFlags::CONDITIONAL)
                && self.has_non_circular_base_constraint(source)
            {
                let distributive_constraint =
                    self.get_constraint_of_distributive_conditional_type(source);
                if distributive_constraint.is_some() {
                    self.restore_error_state(r, save_error_state.clone());
                    result = self.is_related_to(
                        r,
                        distributive_constraint,
                        target,
                        RecursionFlags::SOURCE,
                        report_errors,
                    );
                    if result != Ternary::FALSE {
                        return result;
                    }
                }
            }
        } else if source_flags.intersects(TypeFlags::TEMPLATE_LITERAL)
            && !target_flags.intersects(TypeFlags::OBJECT)
        {
            if !target_flags.intersects(TypeFlags::TEMPLATE_LITERAL) {
                let constraint = self.get_base_constraint_of_type(source);
                if constraint.is_some() && constraint != source {
                    result = self.is_related_to(
                        r,
                        constraint,
                        target,
                        RecursionFlags::SOURCE,
                        report_errors,
                    );
                    if result != Ternary::FALSE {
                        return result;
                    }
                }
            }
        } else if source_flags.intersects(TypeFlags::STRING_MAPPING) {
            if target_flags.intersects(TypeFlags::STRING_MAPPING) {
                if self.ty(source).symbol != self.ty(target).symbol {
                    return Ternary::FALSE;
                }
                let s = self.ty(source).as_string_mapping_type().target;
                let t = self.ty(target).as_string_mapping_type().target;
                result = self.is_related_to(r, s, t, RecursionFlags::BOTH, report_errors);
                if result != Ternary::FALSE {
                    return result;
                }
            } else {
                let constraint = self.get_base_constraint_of_type(source);
                if constraint.is_some() {
                    result = self.is_related_to(
                        r,
                        constraint,
                        target,
                        RecursionFlags::SOURCE,
                        report_errors,
                    );
                    if result != Ternary::FALSE {
                        return result;
                    }
                }
            }
        } else {
            // An empty object type is related to any mapped type that includes a '?' modifier.
            // SUBMILLI INTERVENTION (O-33): in the strict assignability not to
            // one of a member it lacks (`hook_partial_mapped_members`, row
            // `optional-member-width`, D-1210), nor in a cast's proof (row
            // `checked-as`, D-1892); Go:
            // checker/relater.go:structuredTypeRelatedToWorker
            if !relation_is(r, RelationKind::Subtype)
                && !relation_is(r, RelationKind::StrictSubtype)
                && self.is_partial_mapped_type(target)
                && self.is_empty_object_type(source)
                && !self.hook_partial_mapped_members(r, source, target)
            {
                return Ternary::TRUE;
            }
            if self.is_generic_mapped_type(target) {
                if self.is_generic_mapped_type(source) {
                    result = self.mapped_type_related_to(r, source, target, report_errors);
                    // SUBMILLI INTERVENTION (O-22): nor to a mapped type that
                    // does not say it (D-1965), whose strict subtype it is not
                    // either in `submilli` mode (D-1967;
                    // `hook_mapped_readonly_view`); Go:
                    // checker/relater.go:structuredTypeRelatedToWorker
                    result = self.hook_mapped_readonly_view(r, (source, target), result);
                    if result != Ternary::FALSE {
                        return result;
                    }
                }
                return Ternary::FALSE;
            }
            let source_is_primitive = source_flags.intersects(TypeFlags::PRIMITIVE);
            // (The source before its apparent type, for O-28's intervention
            // at the discriminated relation below.)
            let unapparent_source = source;
            if !relation_is(r, RelationKind::Identity) {
                source = self.get_apparent_type(source);
            } else if self.is_generic_mapped_type(source) {
                return Ternary::FALSE;
            }
            // PORT: `source` may have changed above, so its flags are read again.
            let source_flags = self.ty(source).flags;
            let source_object_flags = self.ty(source).object_flags;
            let target_object_flags = self.ty(target).object_flags;
            if source_object_flags.intersects(ObjectFlags::REFERENCE)
                && target_object_flags.intersects(ObjectFlags::REFERENCE)
                && self.ty(source).target() == self.ty(target).target()
                && !self.is_tuple_type(source)
                && !self.is_marker_type(source)
                && !self.is_marker_type(target)
            {
                // When strictNullChecks is disabled, the element type of the empty array literal is undefinedWideningType,
                // and an empty array literal wouldn't be assignable to a `never[]` without this check.
                // SUBMILLI INTERVENTION (O-20): in the strict check's run of a
                // value an assignment's value is part of (I-766, D-933), the
                // empty array literal is held at another place too, and so is
                // one that the site does not write (I-3538), which
                // relates by its element type (`hook_aliased_empty_array`);
                // Go: checker/relater.go:structuredTypeRelatedToWorker.
                if self.is_empty_array_literal_type(source)
                    && !self.hook_aliased_empty_array(r, source)
                {
                    return Ternary::TRUE;
                }
                // We have type references to the same generic type, and the type references are not marker
                // type references (which are intended by be compared structurally). Obtain the variance
                // information for the type parameters and relate the type arguments accordingly.
                let source_target = self.ty(source).target();
                // SUBMILLI INTERVENTION (O-23): the strict check's assignability
                // relates two references to a generic type the program
                // declares by the variances it measured itself, not the
                // pin's, which hold a method's parameters bivariant
                // (`hook_variances`), or structurally where a hook could not
                // decide them; Go:
                // checker/relater.go:structuredTypeRelatedToWorker.
                let (variances, strict_row) = match self
                    .hook_variances(r, Generic::Reference(source_target))
                {
                    None => (Some(self.get_variances(source_target)), None),
                    Some(Variances::Measured(measured)) => (Some(measured.variances), measured.row),
                    Some(Variances::Structural) => (None, None),
                };
                if let Some(variances) = variances {
                    // We return Ternary.Maybe for a recursive invocation of getVariances (signaled by emptyArray). This
                    // effectively means we measure variance only from type parameter occurrences that aren't nested in
                    // recursive instantiations of the generic type.
                    if variances.is_empty() {
                        return Ternary::UNKNOWN;
                    }
                    let source_type_arguments = self.get_type_arguments(source);
                    let target_type_arguments = self.get_type_arguments(target);
                    let (variance_result, ok) = relate_variances(
                        self,
                        r,
                        &source_type_arguments,
                        &target_type_arguments,
                        (&variances, strict_row.is_none()),
                        intersection_state,
                        report_errors,
                        &save_error_state,
                        &mut result,
                        &mut variance_check_failed,
                        &mut original_error_chain,
                    );
                    if ok {
                        if variance_result == Ternary::FALSE {
                            self.note_variances_failed(strict_row, source, target, report_errors);
                            return variance_result;
                        }
                        // SUBMILLI INTERVENTION (O-20): the strict check's
                        // assignability relates a mutable array's, or a
                        // prelude container's, type arguments back too
                        // (`hook_container_invariance`, D-933); Go:
                        // checker/relater.go:structuredTypeRelatedToWorker.
                        return self.hook_container_invariance(
                            r,
                            (source, target),
                            source_target,
                            variance_result,
                            report_errors,
                            intersection_state,
                        );
                    }
                }
            } else if self.is_array_type(target)
                && (self.is_readonly_array_type(target)
                    && self.every_type(source, &mut |c: &mut Checker, t: TypeId| {
                        c.is_array_or_tuple_type(t)
                    })
                    || self.every_type(source, &mut |c: &mut Checker, t: TypeId| {
                        c.is_mutable_tuple_type(t)
                    }))
            {
                if !relation_is(r, RelationKind::Identity) {
                    let number_type = self.number_type;
                    let any_type = self.any_type;
                    let s = self.get_index_type_of_type_ex(source, number_type, any_type);
                    let t = self.get_index_type_of_type_ex(target, number_type, any_type);
                    let related = self.is_related_to(r, s, t, RecursionFlags::BOTH, report_errors);
                    // SUBMILLI INTERVENTION (O-20): the strict check's
                    // assignability relates a mutable array's element type
                    // back to the tuples' (`hook_array_of_tuples_invariance`,
                    // D-933); Go: checker/relater.go:structuredTypeRelatedToWorker.
                    return self.hook_array_of_tuples_invariance(
                        r,
                        (source, target),
                        (s, t),
                        related,
                        report_errors,
                    );
                }
                // By flags alone, we know that the `target` is a readonly array while the source is a normal array or tuple
                // or `target` is an array and source is a tuple - in both cases the types cannot be identical, by construction
                return Ternary::FALSE;
            } else if self.is_generic_tuple_type(source)
                && self.is_tuple_type(target)
                && !self.is_generic_tuple_type(target)
            {
                let constraint = self.get_base_constraint_or_type(source);
                if constraint != source {
                    return self.is_related_to(
                        r,
                        constraint,
                        target,
                        RecursionFlags::SOURCE,
                        report_errors,
                    );
                }
            } else if (relation_is(r, RelationKind::Subtype)
                || relation_is(r, RelationKind::StrictSubtype))
                && self.is_empty_object_type(target)
                && target_object_flags.intersects(ObjectFlags::FRESH_LITERAL)
                && !self.is_empty_object_type(source)
            {
                return Ternary::FALSE;
            }
            // Even if relationship doesn't hold for unions, intersections, or generic type references,
            // it may hold in a structural comparison.
            // In a check of the form X = A & B, we will have previously checked if A relates to X or B relates
            // to X. Failing both of those we want to check if the aggregation of A and B's members structurally
            // relates to X. Thus, we include intersection types on the source side here.
            // SUBMILLI INTERVENTION (O-30): a strict check's assignability
            // relates a class's instance type only from an instance of the
            // class or a subclass (row `nominal-classes`), and
            // SUBMILLI INTERVENTION (O-32): an interface with a method not
            // from a plain object type (row `nominal-method-interfaces`):
            // `hook_nominal_relation` turns the structural comparison false
            // (`profile::relations`, D-924); Go:
            // checker/relater.go:structuredTypeRelatedToWorker.
            // SUBMILLI INTERVENTION (I-788): a relation the strict check
            // relates back (`relate_back`, D-933) compares no members the
            // pin's relation has not resolved, outside a deferred site's
            // check: its run is undecided (`hook_unresolved_members`); Go:
            // checker/relater.go:structuredTypeRelatedToWorker.
            if source_flags.intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
                && target_flags.intersects(TypeFlags::OBJECT)
                && self.hook_unresolved_members(
                    r.try_borrow()
                        .map_or(Strictness::Pin, |relater| relater.strictness),
                    source,
                    target,
                )
            {
                return Ternary::FALSE;
            }
            // SUBMILLI INTERVENTION (O-20): the strict check's assignability
            // relates a prelude container to its readonly view by their
            // type arguments, covariantly (`hook_readonly_container_view`,
            // D-933); Go: checker/relater.go:structuredTypeRelatedToWorker.
            if let Some(related) = self.hook_readonly_container_view(
                r,
                (source, target),
                report_errors,
                intersection_state,
            ) {
                return related;
            }
            if source_flags.intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
                && target_flags.intersects(TypeFlags::OBJECT)
                && !self.hook_nominal_relation(r, source, target, report_errors)
            {
                // Report structural errors only if we haven't reported any errors yet
                let report_structural_errors = report_errors
                    && error_chain_eq(&r.borrow().error_chain, &save_error_state.error_chain)
                    && !source_is_primitive;
                result = self.properties_related_to(
                    r,
                    source,
                    target,
                    report_structural_errors,
                    &FxHashSet::default(), /*excludedProperties*/
                    false,                 /*optionalsOnly*/
                    intersection_state,
                );
                if result != Ternary::FALSE {
                    result &= self.signatures_related_to(
                        r,
                        source,
                        target,
                        SignatureKind::CALL,
                        report_structural_errors,
                        intersection_state,
                    );
                    if result != Ternary::FALSE {
                        result &= self.signatures_related_to(
                            r,
                            source,
                            target,
                            SignatureKind::CONSTRUCT,
                            report_structural_errors,
                            intersection_state,
                        );
                        // SUBMILLI INTERVENTION (O-597): in the strict
                        // assignability an empty object type, which may hold
                        // a primitive, is not of a type of index signatures
                        // (`hook_empty_object_at_index`, D-1330); Go:
                        // checker/relater.go:structuredTypeRelatedToWorker
                        if result != Ternary::FALSE
                            && self.hook_empty_object_at_index(
                                r,
                                (unapparent_source, source),
                                target,
                                report_structural_errors,
                            )
                        {
                            result = Ternary::FALSE;
                        }
                        if result != Ternary::FALSE {
                            result &= self.index_signatures_related_to(
                                r,
                                source,
                                target,
                                source_is_primitive,
                                report_structural_errors,
                                intersection_state,
                            );
                        }
                    }
                }
                if result != Ternary::FALSE {
                    if !variance_check_failed {
                        return result;
                    }
                    if original_error_chain.is_some() {
                        r.borrow_mut().error_chain = original_error_chain.clone();
                    } else if r.borrow().error_chain.is_none() {
                        r.borrow_mut().error_chain = save_error_state.error_chain.clone();
                    }
                    // Use variance error (there is no structural one) and return false
                }
            }
            // If S is an object type and T is a discriminated union, S may be related to T if
            // there exists a constituent of T for every combination of the discriminants of S
            // with respect to T. We do not report errors here, as we will use the existing
            // error result from checking each constituent of the union.
            if source_flags.intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
                && target_flags.intersects(TypeFlags::UNION)
            {
                let object_only_target = self.extract_types_of_kind(
                    target,
                    TypeFlags::OBJECT | TypeFlags::INTERSECTION | TypeFlags::SUBSTITUTION,
                );
                if self
                    .ty(object_only_target)
                    .flags
                    .intersects(TypeFlags::UNION)
                {
                    // SUBMILLI INTERVENTION (O-28): in the strict
                    // assignability, a brand is no object a union's
                    // discriminants decompose, nor an object one of its
                    // brands (row `branded-primitive-object-view`,
                    // `hook_branded_discriminated`, D-935); Go:
                    // checker/relater.go:structuredTypeRelatedToWorker.
                    let result = match self.hook_branded_discriminated(
                        r,
                        (unapparent_source, source),
                        object_only_target,
                        report_errors,
                    ) {
                        Some(result) => result,
                        None => {
                            self.type_related_to_discriminated_type(r, source, object_only_target)
                        }
                    };
                    if result != Ternary::FALSE {
                        return result;
                    }
                }
            }
        }
        Ternary::FALSE
    }
}

// PORT: Go methods on `*Relater` are `impl Checker` methods with the Go snake
// name that take the relater handle `r: &Rc<RefCell<Relater>>` right after
// `self`. The relater is shared (`Checker::free_relater` pools it) and Go
// passes `r.reportError` and `r.isRelatedTo` as func values into
// `compareSignaturesRelated` (a 'static `TypeComparer`), so each borrow of the
// relater is kept short and never held across a checker call. Go `r.c` is
// `self`. Go `r.relation == r.c.xxxRelation` compares the relater's
// `RelationKind`.
// PORT: Go `*ErrorChain` is `Option<Rc<ErrorChain>>` (the chain is shared by
// saved error states). `ErrorChain { next, message, args: Vec<String> }`.

// PORT: Go compares `*diagnostics.Message` pointers. `diag::X` are statics, so
// pointer equality is exact.
pub(crate) fn msg_eq(m: Option<&'static Message>, target: &'static Message) -> bool {
    m.is_some_and(|m| std::ptr::eq(m, target))
}

impl<'a> Checker<'a> {
    // Go: checker/relater.go:3936 typeArgumentsRelatedTo
    pub fn type_arguments_related_to(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        sources: &[TypeId],
        targets: &[TypeId],
        variances: &[VarianceFlags],
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        let relation = r.borrow().kind;
        if sources.len() != targets.len() && relation == RelationKind::Identity {
            return Ternary::FALSE;
        }
        let length = sources.len().min(targets.len());
        let mut result = Ternary::TRUE;
        for i in 0..length {
            // When variance information isn't available we default to covariance. This happens
            // in the process of computing variance information for recursive types and when
            // comparing 'this' type arguments.
            let mut variance_flags = VarianceFlags::COVARIANT;
            if i < variances.len() {
                variance_flags = variances[i];
            }
            let variance = variance_flags & VarianceFlags::VARIANCE_MASK;
            // We ignore arguments for independent type parameters (because they're never witnessed).
            if variance != VarianceFlags::INDEPENDENT {
                let s = sources[i];
                let t = targets[i];
                let mut related: Ternary;
                if variance_flags.intersects(VarianceFlags::UNMEASURABLE) {
                    // Even an `Unmeasurable` variance works out without a structural check if the source and target are _identical_.
                    // We can't simply assume invariance, because `Unmeasurable` marks nonlinear relations, for example, a relation tainted by
                    // the `-?` modifier in a mapped type (where, no matter how the inputs are related, the outputs still might not be)
                    if relation == RelationKind::Identity {
                        related = self.is_related_to(
                            r,
                            s,
                            t,
                            RecursionFlags::BOTH,
                            false, /*reportErrors*/
                        );
                    } else {
                        related = self.compare_types_identical(s, t);
                    }
                } else {
                    // Propagate unreliable variance flag in variance computations
                    // SUBMILLI INTERVENTION (O-23): the strict check's own
                    // measure of variances (`strict_variances`) is a variance
                    // computation too; Go:
                    // checker/relater.go:structuredTypeRelatedToWorker.
                    if (!self.variance_stack.is_empty() || self.in_strict_variance_measure())
                        && variance_flags.intersects(VarianceFlags::UNRELIABLE)
                    {
                        let m = self.report_unreliable_mapper;
                        self.instantiate_type(s, m);
                    }
                    if variance == VarianceFlags::COVARIANT {
                        related = self.is_related_to_ex(
                            r,
                            s,
                            t,
                            RecursionFlags::BOTH,
                            report_errors,
                            None, /*headMessage*/
                            intersection_state,
                        );
                    } else if variance == VarianceFlags::CONTRAVARIANT {
                        related = self.is_related_to_ex(
                            r,
                            t,
                            s,
                            RecursionFlags::BOTH,
                            report_errors,
                            None, /*headMessage*/
                            intersection_state,
                        );
                    } else if variance == VarianceFlags::BIVARIANT {
                        // In the bivariant case we first compare contravariantly without reporting
                        // errors. Then, if that doesn't succeed, we compare covariantly with error
                        // reporting. Thus, error elaboration will be based on the covariant check,
                        // which is generally easier to reason about.
                        related = self.is_related_to(
                            r,
                            t,
                            s,
                            RecursionFlags::BOTH,
                            false, /*reportErrors*/
                        );
                        if related == Ternary::FALSE {
                            related = self.is_related_to_ex(
                                r,
                                s,
                                t,
                                RecursionFlags::BOTH,
                                report_errors,
                                None, /*headMessage*/
                                intersection_state,
                            );
                        }
                    } else {
                        // In the invariant case we first compare covariantly, and only when that
                        // succeeds do we proceed to compare contravariantly. Thus, error elaboration
                        // will typically be based on the covariant check.
                        related = self.is_related_to_ex(
                            r,
                            s,
                            t,
                            RecursionFlags::BOTH,
                            report_errors,
                            None, /*headMessage*/
                            intersection_state,
                        );
                        if related != Ternary::FALSE {
                            related &= self.is_related_to_ex(
                                r,
                                t,
                                s,
                                RecursionFlags::BOTH,
                                report_errors,
                                None, /*headMessage*/
                                intersection_state,
                            );
                        }
                    }
                }
                if related == Ternary::FALSE {
                    return Ternary::FALSE;
                }
                result &= related;
            }
        }
        result
    }

    // A type [P in S]: X is related to a type [Q in T]: Y if T is related to S and X' is
    // related to Y, where X' is an instantiation of X in which P is replaced with Q. Notice
    // that S and T are contra-variant whereas X and Y are co-variant.
    // Go: checker/relater.go:4005 mappedTypeRelatedTo
    pub fn mapped_type_related_to(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
    ) -> Ternary {
        let relation = r.borrow().kind;
        let modifiers_related = relation == RelationKind::Comparable
            || relation == RelationKind::Identity
                && self.get_mapped_type_modifiers(source) == self.get_mapped_type_modifiers(target)
            || relation != RelationKind::Identity
                && self.get_combined_mapped_type_optionality(source)
                    <= self.get_combined_mapped_type_optionality(target);
        if modifiers_related {
            let target_constraint = self.get_constraint_type_from_mapped_type(target);
            let source_constraint_type = self.get_constraint_type_from_mapped_type(source);
            let marker_mapper = if self.get_combined_mapped_type_optionality(source) < 0 {
                self.report_unmeasurable_mapper
            } else {
                self.report_unreliable_mapper
            };
            let source_constraint = self.instantiate_type(source_constraint_type, marker_mapper);
            let result = self.is_related_to(
                r,
                target_constraint,
                source_constraint,
                RecursionFlags::BOTH,
                report_errors,
            );
            if result != Ternary::FALSE {
                let source_tp = self.get_type_parameter_from_mapped_type(source);
                let target_tp = self.get_type_parameter_from_mapped_type(target);
                let mapper = self.new_simple_type_mapper(source_tp, target_tp);
                let source_name_type = self.get_name_type_from_mapped_type(source);
                let source_name = self.instantiate_type(source_name_type, mapper);
                let target_name_type = self.get_name_type_from_mapped_type(target);
                let target_name = self.instantiate_type(target_name_type, mapper);
                if source_name == target_name {
                    let source_template = self.get_template_type_from_mapped_type(source);
                    let instantiated = self.instantiate_type(source_template, mapper);
                    let target_template = self.get_template_type_from_mapped_type(target);
                    return result
                        & self.is_related_to(
                            r,
                            instantiated,
                            target_template,
                            RecursionFlags::BOTH,
                            report_errors,
                        );
                }
            }
        }
        Ternary::FALSE
    }

    // Go: checker/relater.go:4022 typeRelatedToDiscriminatedType
    pub fn type_related_to_discriminated_type(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
    ) -> Ternary {
        // 1. Generate the combinations of discriminant properties & types 'source' can satisfy.
        //    a. If the number of combinations is above a set limit, the comparison is too complex.
        // 2. Filter 'target' to the subset of types whose discriminants exist in the matrix.
        //    a. If 'target' does not satisfy all discriminants in the matrix, 'source' is not related.
        // 3. For each type in the filtered 'target', determine if all non-discriminant properties of
        //    'target' are related to a property in 'source'.
        //
        // NOTE: See ~/tests/cases/conformance/types/typeRelationships/assignmentCompatibility/assignmentCompatWithDiscriminatedUnion.ts
        //       for examples.
        let relation = r.borrow().kind;
        let source_properties = self.get_properties_of_type(source);
        let source_properties_filtered =
            self.find_discriminant_properties(&source_properties, target);
        if source_properties_filtered.is_empty() {
            return Ternary::FALSE;
        }
        // Though we could compute the number of combinations as we generate
        // the matrix, this would incur additional memory overhead due to
        // array allocations. To reduce this overhead, we first compute
        // the number of combinations to ensure we will not surpass our
        // fixed limit before incurring the cost of any allocations:
        let mut num_combinations: i32 = 1;
        for &source_property in &source_properties_filtered {
            let t = self.get_non_missing_type_of_symbol(source_property);
            num_combinations *= self.count_types(t);
            if num_combinations > 25 {
                return Ternary::FALSE;
            }
            if num_combinations == 0 {
                return Ternary::FALSE;
            }
        }
        // Compute the set of types for each discriminant property.
        let mut source_discriminant_types: Vec<SharedList<TypeId>> =
            vec![SharedList::default(); source_properties_filtered.len()];
        let mut excluded_properties: FxHashSet<String> = FxHashSet::default();
        for (i, &source_property) in source_properties_filtered.iter().enumerate() {
            let source_property_type = self.get_non_missing_type_of_symbol(source_property);
            source_discriminant_types[i] = self.ty(source_property_type).distributed();
            excluded_properties.insert(
                self.ast
                    .names
                    .text(&self.sym(source_property).name)
                    .to_string(),
            );
        }
        // Build the cartesian product
        let mut discriminant_combinations: Vec<Vec<TypeId>> =
            vec![Vec::new(); num_combinations as usize];
        for i in 0..num_combinations as usize {
            let mut combination: Vec<TypeId> = vec![TypeId::NIL; source_discriminant_types.len()];
            let mut n = i;
            for j in (0..source_discriminant_types.len()).rev() {
                let source_types = &source_discriminant_types[j];
                let length = source_types.len();
                combination[j] = source_types[n % length];
                n /= length;
            }
            discriminant_combinations[i] = combination;
        }
        // Match each combination of the cartesian product of discriminant properties to one or more
        // constituents of 'target'. If any combination does not have a match then 'source' is not relatable.
        let mut matching_types: Vec<TypeId> = Vec::new();
        let target_types = self.ty(target).types_list();
        let skip_optional = self.strict_null_checks || relation == RelationKind::Comparable;
        for combination in &discriminant_combinations {
            let mut has_match = false;
            'outer: for &t in &target_types {
                for i in 0..source_properties_filtered.len() {
                    let source_property = source_properties_filtered[i];
                    let name = self.sym(source_property).name.clone();
                    let target_property = self.get_property_of_type(t, &name);
                    if target_property.is_nil() {
                        continue 'outer;
                    }
                    if source_property == target_property {
                        continue;
                    }
                    // We compare the source property to the target in the context of a single discriminant type.
                    let combination_type = combination[i];
                    let related = self.property_related_to(
                        r,
                        source,
                        target,
                        source_property,
                        target_property,
                        &mut move |_: &mut Checker, _: SymbolId| combination_type,
                        false, /*reportErrors*/
                        IntersectionState::NONE,
                        skip_optional, /*skipOptional*/
                    );
                    // If the target property could not be found, or if the properties were not related,
                    // then this constituent is not a match.
                    if related == Ternary::FALSE {
                        continue 'outer;
                    }
                }
                if !matching_types.contains(&t) {
                    matching_types.push(t);
                }
                has_match = true;
            }
            if !has_match {
                // We failed to match any type for this combination.
                return Ternary::FALSE;
            }
        }
        // Compare the remaining non-discriminant properties of each match.
        let mut result = Ternary::TRUE;
        for &t in &matching_types {
            result &= self.properties_related_to(
                r,
                source,
                t,
                false, /*reportErrors*/
                &excluded_properties,
                false, /*optionalsOnly*/
                IntersectionState::NONE,
            );
            if result != Ternary::FALSE {
                result &= self.signatures_related_to(
                    r,
                    source,
                    t,
                    SignatureKind::CALL,
                    false, /*reportErrors*/
                    IntersectionState::NONE,
                );
                if result != Ternary::FALSE {
                    result &= self.signatures_related_to(
                        r,
                        source,
                        t,
                        SignatureKind::CONSTRUCT,
                        false, /*reportErrors*/
                        IntersectionState::NONE,
                    );
                    if result != Ternary::FALSE
                        && !(self.is_tuple_type(source) && self.is_tuple_type(t))
                    {
                        // Comparing numeric index types when both `source` and `type` are tuples is unnecessary as the
                        // element types should be sufficiently covered by `propertiesRelatedTo`. It also causes problems
                        // with index type assignability as the types for the excluded discriminants are still included
                        // in the index type.
                        result &= self.index_signatures_related_to(
                            r,
                            source,
                            t,
                            false, /*sourceIsPrimitive*/
                            false, /*reportErrors*/
                            IntersectionState::NONE,
                        );
                    }
                }
            }
            if result == Ternary::FALSE {
                return result;
            }
        }
        result
    }
}
