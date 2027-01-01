//! Relations of union and intersection constituents.

use crate::prelude::*;

// PORT: Go `*Relater` methods hold `r.c *Checker`. A Rust `Relater` cannot
// hold `&mut Checker`, and Go passes `r.isRelatedToWorker` as a stored
// `TypeComparer` (for example to `newInferenceContext`) that is called again
// while this relater is in use. So every `(r *Relater)` method is ported as
// an `impl Checker` method that takes the relater handle
// `r: &Rc<RefCell<Relater>>` as its first parameter (same snake name; Go has
// no Checker method with any of these names). `r.c.X` becomes `self.X`.
// Relater fields are read and written through short `r.borrow()` /
// `r.borrow_mut()` calls that never live across another call, so re-entrant
// use of the same relater is safe.

/// `is_type_subset_of_union` keeps the answer for a union source when its
/// searches make about this many comparisons or more. Shorter calls cost
/// about as much as a lookup, and the table stays small.
const UNION_SUBSET_MEMO_MIN: usize = 64;

/// Go `r.relation == rel` (pointer equality of `*Relation`).
pub(crate) fn relation_is(r: &Rc<RefCell<Relater>>, kind: RelationKind) -> bool {
    r.borrow().kind == kind
}

/// How a pair is met whose members are to be related.
enum Members {
    Entered,
    MetAgain,
    TooDeep(Strictness),
}

impl<'a> Checker<'a> {
    // Go: checker/relater.go:2830 getTypeOfPropertyInTypes
    // PERF (jsxname1): `name` is the property symbol's `Name`, so the
    // lookups compare name ids.
    pub fn get_type_of_property_in_types(&mut self, types: &[TypeId], name: &Name) -> TypeId {
        // SUBMILLI INTERVENTION (O-130): the types searched, charged within
        // a charged analysis (`charge_member_visits`); Go:
        // getTypeOfPropertyInTypes.
        self.charge_member_visits(types.len());
        let mut prop_types: Vec<TypeId> = Vec::new();
        for &t in types {
            let prop_type = self.get_type_of_property_in_type(t, name);
            prop_types.push(prop_type);
        }
        self.get_union_type(&prop_types)
    }

    // Go: checker/relater.go:2838 getTypeOfPropertyInType
    pub fn get_type_of_property_in_type(&mut self, t: TypeId, name: &Name) -> TypeId {
        let t = self.get_apparent_type(t);
        let prop = if self
            .ty(t)
            .flags
            .intersects(TypeFlags::UNION_OR_INTERSECTION)
        {
            self.get_property_of_union_or_intersection_type(t, name, false)
        } else {
            self.get_property_of_object_type(t, name)
        };
        if prop.is_some() {
            return self.get_type_of_symbol(prop);
        }
        let index_info = self.get_applicable_index_info_for_name(t, self.ast.names.text(name));
        if index_info.is_some() {
            return self.index_info(index_info).value_type;
        }
        self.undefined_type
    }

    // Go: checker/relater.go:2856 shouldCheckAsExcessProperty
    pub fn should_check_as_excess_property(&self, prop: SymbolId, container: SymbolId) -> bool {
        let prop_decl = self.sym(prop).value_declaration;
        let container_decl = self.sym(container).value_declaration;
        prop_decl.is_some()
            && container_decl.is_some()
            && prop_decl.parent(self.ast) == container_decl
    }

    // Go: checker/relater.go:2864 isTypeSubsetOf
    pub fn is_type_subset_of(&mut self, source: TypeId, target: TypeId) -> bool {
        source == target
            || self.ty(source).flags.intersects(TypeFlags::NEVER)
            || self.ty(target).flags.intersects(TypeFlags::UNION)
                && self.is_type_subset_of_union(source, target)
    }

    // Go: checker/relater.go:2868 isTypeSubsetOfUnion
    // PERF (unionsub1): not in Go. When the searches of a union source are
    // long, the answer is kept in `union_subset_answers` and a repeat call
    // returns it. eslint-plugin-svelte makes 10,724 calls on 1,039 distinct
    // pairs, and the repeats made 16.2 M of the 19.7 M comparisons (sources
    // of 43,000 types searched in unions of 55,844). A repeat has Go's
    // answer and no effect: the member lists and the fields that
    // `compare_types` reads do not change after a type is made, so Go's
    // repeat makes the same comparisons with the same results, and the one
    // effect of a comparison (a lazy symbol id) came with the first call.
    // A long first call searches on entries (`contains_types_by_entries`).
    // Go's only caller is `isTypeSubsetOf` (from flow.go and relater.go:2754);
    // `removeSubtypes` (checker.go:26534) does not call it.
    pub fn is_type_subset_of_union(&mut self, source: TypeId, target: TypeId) -> bool {
        if self.ty(source).flags.intersects(TypeFlags::UNION) {
            let n = self.ty(source).types().len();
            let m = self.ty(target).types().len();
            // About the number of comparisons (n searches of log2(m) steps).
            let work = n * (usize::BITS - m.leading_zeros()) as usize;
            let keep = work >= UNION_SUBSET_MEMO_MIN;
            if keep && let Some(&answer) = self.union_subset_answers.get(&(source, target)) {
                return answer;
            }
            let (sources, targets) = (self.ty(source).types(), self.ty(target).types());
            // The entries cost about one comparison per type.
            let answer = if work >= 4 * (n + m) {
                self.contains_types_by_entries(targets, sources)
            } else {
                sources.iter().all(|&t| self.contains_type(targets, t))
            };
            if keep {
                self.union_subset_answers.insert((source, target), answer);
            }
            return answer;
        }
        if self.ty(source).flags.intersects(TypeFlags::ENUM_LIKE)
            && self.get_base_type_of_enum_like_type(source) == target
        {
            return true;
        }
        self.contains_type(self.ty(target).types(), source)
    }

    // Go: checker/relater.go:2883 unionOrIntersectionRelatedTo
    // PORT: Go relates the members without an end where the normal form of a
    // member is the union again, which overflows its stack: the element of
    // `type R<T> = C<T> | [...R<T>[number][]]`, `R<T>[number]`, is the union
    // of `C<T>[number]` and itself. Here the pair met again, with no
    // comparison of structure between, adds nothing to the other members'
    // results: it fails where one member is enough, and holds where each
    // must. Pairs that differ without an end stop at the pin's depth of 100.
    pub fn union_or_intersection_related_to(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        match self.enter_members(r, (source, target, intersection_state)) {
            Members::Entered => {}
            Members::MetAgain => {
                return if self.relates_each_member(r, source, target) {
                    Ternary::TRUE
                } else {
                    Ternary::FALSE
                };
            }
            // SUBMILLI INTERVENTION (O-121): a strict check's relation fails
            // where the pairs end, as at the 100 levels of structure (row
            // `relation-depth`), the pin's assumes the types related
            // (`hook_relation_depth`); Go:
            // checker/relater.go:unionOrIntersectionRelatedTo.
            Members::TooDeep(strictness) => {
                return self.hook_relation_depth(r, strictness, source, target, report_errors);
            }
        }
        let result = self.members_related_to(r, source, target, report_errors, intersection_state);
        if let Ok(mut rb) = r.try_borrow_mut() {
            rb.union_stack.pop();
        }
        result
    }

    /// Enters the members of a pair, unless it is met again or too deep
    /// among the pairs entered since the last comparison of structure.
    fn enter_members(
        &self,
        r: &Rc<RefCell<Relater>>,
        (source, target, state): (TypeId, TypeId, IntersectionState),
    ) -> Members {
        let Ok(mut rb) = r.try_borrow_mut() else {
            self.ast
                .fail("a relation's state is borrowed where its members are related");
            return Members::MetAgain;
        };
        let structures = rb.maybe_keys.len();
        let pair = (source, target, state, structures);
        let mut depth = 0_u32;
        for met in rb.union_stack.iter().rev() {
            if met.3 != structures {
                break;
            }
            if *met == pair {
                return Members::MetAgain;
            }
            depth = depth.saturating_add(1);
        }
        if depth >= 100 {
            return Members::TooDeep(rb.strictness);
        }
        rb.union_stack.push(pair);
        Members::Entered
    }

    /// Whether [`Checker::members_related_to`] relates each member of the
    /// union or the intersection it takes apart, not one of them.
    fn relates_each_member(
        &self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
    ) -> bool {
        if self.ty(source).flags.intersects(TypeFlags::UNION) {
            return !relation_is(r, RelationKind::Comparable);
        }
        let target = self.ty(target).flags;
        !target.intersects(TypeFlags::UNION) && target.intersects(TypeFlags::INTERSECTION)
    }

    /// The relation of the members of `source` or `target`, a union or an
    /// intersection: Go's `unionOrIntersectionRelatedTo`.
    fn members_related_to(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        let mut source = source;
        // Note that these checks are specifically ordered to produce correct results. In particular,
        // we need to deconstruct unions before intersections (because unions are always at the top),
        // and we need to handle "each" relations before "some" relations for the same kind of type.
        if self.ty(source).flags.intersects(TypeFlags::UNION) {
            if self.ty(target).flags.intersects(TypeFlags::UNION) {
                // Intersections of union types are normalized into unions of intersection types, and such normalized
                // unions can get very large and expensive to relate. The following fast path checks if the source union
                // originated in an intersection. If so, and if that intersection contains the target type, then we know
                // the result to be true (for any two types A and B, A & B is related to both A and B).
                let source_origin = self.ty(source).as_union_type().origin;
                if source_origin.is_some()
                    && self
                        .ty(source_origin)
                        .flags
                        .intersects(TypeFlags::INTERSECTION)
                    && self.ty(target).alias.is_some()
                    && self.ty(source_origin).types().contains(&target)
                {
                    return Ternary::TRUE;
                }
                // Similarly, in unions of unions the we preserve the original list of unions. This original list is often
                // much shorter than the normalized result, so we scan it in the following fast path.
                let target_origin = self.ty(target).as_union_type().origin;
                if target_origin.is_some()
                    && self.ty(target_origin).flags.intersects(TypeFlags::UNION)
                    && self.ty(source).alias.is_some()
                    && self.ty(target_origin).types().contains(&source)
                {
                    return Ternary::TRUE;
                }
            }
            let source_is_primitive = self.ty(source).flags.intersects(TypeFlags::PRIMITIVE);
            if relation_is(r, RelationKind::Comparable) {
                return self.some_type_related_to_type(
                    r,
                    source,
                    target,
                    report_errors && !source_is_primitive,
                    intersection_state,
                );
            }
            return self.each_type_related_to_type(
                r,
                source,
                target,
                report_errors && !source_is_primitive,
                intersection_state,
            );
        }
        if self.ty(target).flags.intersects(TypeFlags::UNION) {
            let regular_source = self.get_regular_type_of_object_literal(source);
            let report = report_errors
                && !self.ty(source).flags.intersects(TypeFlags::PRIMITIVE)
                && !self.ty(target).flags.intersects(TypeFlags::PRIMITIVE);
            // SUBMILLI INTERVENTION (O-33): a fresh literal held at its
            // site alone is held so as the regular type the pin relates
            // in its place (`enter_held_regular`, D-933); Go:
            // checker/relater.go:unionOrIntersectionRelatedTo.
            let held = self.enter_held_regular(r, source, regular_source);
            let related = self.type_related_to_some_type(
                r,
                regular_source,
                target,
                report,
                intersection_state,
            );
            self.leave_held_regular(held);
            return related;
        }
        if self.ty(target).flags.intersects(TypeFlags::INTERSECTION) {
            return self.type_related_to_each_type(
                r,
                source,
                target,
                report_errors,
                IntersectionState::TARGET,
            );
        }
        // Source is an intersection. For the comparable relation, if the target is a primitive type we hoist the
        // constraints of all non-primitive types in the source into a new intersection. We do this because the
        // intersection may further constrain the constraints of the non-primitive types. For example, given a type
        // parameter 'T extends 1 | 2', the intersection 'T & 1' should be reduced to '1' such that it doesn't
        // appear to be comparable to '2'.
        if relation_is(r, RelationKind::Comparable)
            && self.ty(target).flags.intersects(TypeFlags::PRIMITIVE)
        {
            // PORT: Go `core.SameMap` returns the original slice when no element
            // changes, and `core.Same` then compares slice identity. Element-wise
            // equality with the original list gives the same answer.
            let source_types = self.ty(source).types_list();
            let mut constraints: Vec<TypeId> = Vec::with_capacity(source_types.len());
            for &t in &source_types {
                if self.ty(t).flags.intersects(TypeFlags::INSTANTIABLE) {
                    let constraint = self.get_base_constraint_of_type(t);
                    if constraint.is_some() {
                        constraints.push(constraint);
                    } else {
                        constraints.push(self.unknown_type);
                    }
                } else {
                    constraints.push(t);
                }
            }
            if constraints[..] != source_types[..] {
                source = self.get_intersection_type(&constraints);
                if self.ty(source).flags.intersects(TypeFlags::NEVER) {
                    return Ternary::FALSE;
                }
                if !self.ty(source).flags.intersects(TypeFlags::INTERSECTION) {
                    let result = self.is_related_to(
                        r,
                        source,
                        target,
                        RecursionFlags::SOURCE,
                        false, /*reportErrors*/
                    );
                    if result != Ternary::FALSE {
                        return result;
                    }
                    return self.is_related_to(
                        r,
                        target,
                        source,
                        RecursionFlags::SOURCE,
                        false, /*reportErrors*/
                    );
                }
            }
        }
        // Check to see if any constituents of the intersection are immediately related to the target.
        // Don't report errors though. Elaborating on whether a source constituent is related to the target is
        // not actually useful and leads to some confusing error messages. Instead, we rely on the caller
        // checking whether the full intersection viewed as an object is related to the target.
        self.some_type_related_to_type(
            r,
            source,
            target,
            false, /*reportErrors*/
            IntersectionState::SOURCE,
        )
    }

    // Go: checker/relater.go:2952 someTypeRelatedToType
    pub fn some_type_related_to_type(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        if self.ty(source).flags.intersects(TypeFlags::UNION)
            && self.contains_type(self.ty(source).types(), target)
        {
            return Ternary::TRUE;
        }
        let n = self.ty(source).types().len();
        for i in 0..n {
            let t = self.type_at(source, i);
            let related = self.is_related_to_ex(
                r,
                t,
                target,
                RecursionFlags::SOURCE,
                report_errors && i == n - 1,
                None, /*headMessage*/
                intersection_state,
            );
            if related != Ternary::FALSE {
                return related;
            }
        }
        Ternary::FALSE
    }

    // Go: checker/relater.go:2966 eachTypeRelatedToType
    pub fn each_type_related_to_type(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        let mut result = Ternary::TRUE;
        // PORT: both constituent lists are read in place (`type_at`); they
        // never change once the types exist.
        let source_count = self.ty(source).types().len();
        // We strip `undefined` from the target if the `source` trivially doesn't contain it for our correspondence-checking fastpath
        // since `undefined` is frequently added by optionality and would otherwise spoil a potentially useful correspondence
        let stripped_target = self.get_undefined_stripped_target_if_needed(r, source, target);
        let stripped_is_union = self.ty(stripped_target).flags.intersects(TypeFlags::UNION);
        let stripped_count = if stripped_is_union {
            self.ty(stripped_target).types().len()
        } else {
            0
        };
        for i in 0..source_count {
            let source_type = self.type_at(source, i);
            if stripped_is_union
                && source_count >= stripped_count
                && source_count % stripped_count == 0
            {
                // many unions are mappings of one another; in such cases, simply comparing members at the same index can shortcut the comparison
                // such unions will have identical lengths, and their corresponding elements will match up. Another common scenario is where a large
                // union has a union of objects intersected with it. In such cases, if the input was, eg `("a" | "b" | "c") & (string | boolean | {} | {whatever})`,
                // the result will have the structure `"a" | "b" | "c" | "a" & {} | "b" & {} | "c" & {} | "a" & {whatever} | "b" & {whatever} | "c" & {whatever}`
                // - the resulting union has a length which is a multiple of the original union, and the elements correspond modulo the length of the original union
                let related = self.is_related_to_ex(
                    r,
                    source_type,
                    self.type_at(stripped_target, i % stripped_count),
                    RecursionFlags::BOTH,
                    false, /*reportErrors*/
                    None,  /*headMessage*/
                    intersection_state,
                );
                if related != Ternary::FALSE {
                    result &= related;
                    continue;
                }
            }
            let related = self.is_related_to_ex(
                r,
                source_type,
                target,
                RecursionFlags::SOURCE,
                report_errors,
                None, /*headMessage*/
                intersection_state,
            );
            if related == Ternary::FALSE {
                return Ternary::FALSE;
            }
            result &= related;
        }
        result
    }

    // Go: checker/relater.go:2998 getUndefinedStrippedTargetIfNeeded
    pub fn get_undefined_stripped_target_if_needed(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
    ) -> TypeId {
        if self.ty(source).flags.intersects(TypeFlags::UNION)
            && self.ty(target).flags.intersects(TypeFlags::UNION)
            && !self
                .ty(self.ty(source).types()[0])
                .flags
                .intersects(TypeFlags::UNDEFINED)
            && self
                .ty(self.ty(target).types()[0])
                .flags
                .intersects(TypeFlags::UNDEFINED)
        {
            return self.extract_types_of_kind(target, !TypeFlags::UNDEFINED);
        }
        target
    }

    // Go: checker/relater.go:3005 typeRelatedToSomeType
    pub fn type_related_to_some_type(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        if self.ty(target).flags.intersects(TypeFlags::UNION) {
            if self.contains_type(self.ty(target).types(), source) {
                return Ternary::TRUE;
            }
            let source_flags = self.ty(source).flags;
            if !relation_is(r, RelationKind::Comparable)
                && self
                    .ty(target)
                    .object_flags
                    .intersects(ObjectFlags::PRIMITIVE_UNION)
                && !source_flags.intersects(TypeFlags::ENUM_LITERAL)
                && (source_flags.intersects(
                    TypeFlags::STRING_LITERAL
                        | TypeFlags::BOOLEAN_LITERAL
                        | TypeFlags::BIG_INT_LITERAL,
                ) || (relation_is(r, RelationKind::Subtype)
                    || relation_is(r, RelationKind::StrictSubtype))
                    && source_flags.intersects(TypeFlags::NUMBER_LITERAL))
            {
                // When relating a literal type to a union of primitive types, we know the relation is false unless
                // the union contains the base primitive type or the literal type in one of its fresh/regular forms.
                // We exclude numeric literals for non-subtype relations because numeric literals are assignable to
                // numeric enum literals with the same value. Similarly, we exclude enum literal types because
                // identically named enum types are related (see isEnumTypeRelatedTo). We exclude the comparable
                // relation in entirety because it needs to be checked in both directions.
                let alternate_form = {
                    let literal = self.ty(source).as_literal_type();
                    if source == literal.regular_type {
                        literal.fresh_type
                    } else {
                        literal.regular_type
                    }
                };
                let primitive = if source_flags.intersects(TypeFlags::STRING_LITERAL) {
                    self.string_type
                } else if source_flags.intersects(TypeFlags::NUMBER_LITERAL) {
                    self.number_type
                } else if source_flags.intersects(TypeFlags::BIG_INT_LITERAL) {
                    self.bigint_type
                } else {
                    TypeId::NIL
                };
                let target_types = self.ty(target).types();
                if primitive.is_some() && self.contains_type(target_types, primitive)
                    || alternate_form.is_some() && self.contains_type(target_types, alternate_form)
                {
                    return Ternary::TRUE;
                }
                return Ternary::FALSE;
            }
            let match_ = self.get_matching_union_constituent_for_type(target, source);
            if match_.is_some() {
                let related = self.is_related_to_ex(
                    r,
                    source,
                    match_,
                    RecursionFlags::TARGET,
                    false, /*reportErrors*/
                    None,  /*headMessage*/
                    intersection_state,
                );
                if related != Ternary::FALSE {
                    return related;
                }
            }
        }
        for i in 0..self.ty(target).types().len() {
            let t = self.type_at(target, i);
            let related = self.is_related_to_ex(
                r,
                source,
                t,
                RecursionFlags::TARGET,
                false, /*reportErrors*/
                None,  /*headMessage*/
                intersection_state,
            );
            if related != Ternary::FALSE {
                return related;
            }
        }
        if report_errors {
            // Elaborate only if we can find a best matching type in the target union
            let best_matching_type = self.get_best_matching_type(
                source,
                target,
                &mut |c: &mut Checker, s: TypeId, t: TypeId| c.is_related_to_simple(r, s, t),
            );
            if best_matching_type.is_some() {
                self.is_related_to_ex(
                    r,
                    source,
                    best_matching_type,
                    RecursionFlags::TARGET,
                    true, /*reportErrors*/
                    None, /*headMessage*/
                    intersection_state,
                );
            }
        }
        Ternary::FALSE
    }

    // Go: checker/relater.go:3064 typeRelatedToEachType
    pub fn type_related_to_each_type(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
        report_errors: bool,
        intersection_state: IntersectionState,
    ) -> Ternary {
        let mut result = Ternary::TRUE;
        for i in 0..self.ty(target).types().len() {
            let target_type = self.type_at(target, i);
            // SUBMILLI INTERVENTION (O-28): in the strict assignability, a
            // brand relates to an object member of another brand by its own
            // object part, or its primitive part, as both are phantom (row
            // `branded-primitive-object-view`, `hook_branded_target_member`,
            // D-935); Go: checker/relater.go:typeRelatedToEachType.
            let related = match self.hook_branded_target_member(
                r,
                (source, target, target_type),
                report_errors,
                intersection_state,
            ) {
                Some(related) => related,
                None => self.is_related_to_ex(
                    r,
                    source,
                    target_type,
                    RecursionFlags::TARGET,
                    report_errors,
                    None, /*headMessage*/
                    intersection_state,
                ),
            };
            if related == Ternary::FALSE {
                return Ternary::FALSE;
            }
            result &= related;
        }
        result
    }

    // Go: checker/relater.go:3077 eachTypeRelatedToSomeType
    pub fn each_type_related_to_some_type(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        source: TypeId,
        target: TypeId,
    ) -> Ternary {
        let mut result = Ternary::TRUE;
        for i in 0..self.ty(source).types().len() {
            let source_type = self.type_at(source, i);
            let related = self.type_related_to_some_type(
                r,
                source_type,
                target,
                false, /*reportErrors*/
                IntersectionState::NONE,
            );
            if related == Ternary::FALSE {
                return Ternary::FALSE;
            }
            result &= related;
        }
        result
    }
}

#[cfg(test)]
mod union_subset_tests {
    use super::*;
    use crate::checker::union_sort_tests::with_alias_types;

    /// `is_type_subset_of_union` gives Go's answer (each source member
    /// searched in the target) on first and repeat calls, and keeps only
    /// the answers of long searches. The first calls from `Huge` or `Most`
    /// (300 and 260 types) to a target of 20 types or more search on
    /// entries (`contains_types_by_entries`).
    #[test]
    fn kept_subset_answers_are_go_answers() {
        let literals = |r: std::ops::Range<usize>| {
            r.map(|i| format!("\"a{i}\""))
                .collect::<Vec<_>>()
                .join(" | ")
        };
        let numbers =
            |r: std::ops::Range<usize>| r.map(|i| i.to_string()).collect::<Vec<_>>().join(" | ");
        let source = format!(
            "type Big = {};\ntype Half = {};\ntype Other = {} | \"zz\";\ntype Few = \"a1\" | \"a2\";\n\
             type Obj = {{ x: 1 }} | {{ y: 2 }} | {};\ntype Huge = {} | {};\ntype Most = {} | {};\n",
            literals(0..40),
            literals(0..20),
            literals(5..25),
            literals(0..12),
            literals(0..240),
            numbers(0..60),
            literals(0..200),
            numbers(0..60),
        );
        with_alias_types(&source, |c, types| {
            let unions: Vec<TypeId> = types
                .iter()
                .copied()
                .filter(|&t| c.ty(t).flags.intersects(TypeFlags::UNION))
                .collect();
            let [big, half, other, few, obj, huge, most] = unions[..] else {
                panic!("{} unions", unions.len());
            };
            for round in 0..2 {
                for &s in &unions {
                    for &t in &unions {
                        let targets = c.ty(t).types();
                        let go = c
                            .ty(s)
                            .types()
                            .iter()
                            .all(|&m| c.search_union_types(targets, m).1);
                        assert_eq!(c.is_type_subset_of_union(s, t), go, "round {round}");
                    }
                }
            }
            let kept = |s, t| c.union_subset_answers.get(&(s, t)).copied();
            assert_eq!(kept(half, big), Some(true));
            assert_eq!(kept(other, big), Some(false));
            assert_eq!(kept(big, obj), Some(false));
            assert_eq!(kept(obj, big), Some(false));
            assert_eq!(kept(most, huge), Some(true));
            assert_eq!(kept(huge, most), Some(false));
            assert_eq!(kept(most, half), Some(false));
            // 2 searches of 6 steps: not kept.
            assert_eq!(kept(few, big), None);
            assert!(c.is_type_subset_of_union(few, big));
        });
    }
}
