//! Simplified and normalized types, substitution types.

use crate::checker::work::FAR_STEPS;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:27999 getNoInferType
    pub fn get_no_infer_type(&mut self, t: TypeId) -> TypeId {
        if self.is_no_infer_target_type(t) {
            let unknown_type = self.unknown_type;
            return self.get_or_create_substitution_type(t, unknown_type);
        }
        t
    }

    // Go: checker/checker.go:28006 isNoInferTargetType
    pub fn is_no_infer_target_type(&mut self, t: TypeId) -> bool {
        // This is effectively a more conservative and predictable form of couldContainTypeVariables. We want to
        // preserve NoInfer<T> only for types that could contain type variables, but we don't want to exhaustively
        // examine all object type members.
        let flags = self.ty(t).flags;
        (flags.intersects(TypeFlags::UNION_OR_INTERSECTION) && {
            let types = self.ty(t).as_union_or_intersection_type().types.clone();
            types.into_iter().any(|t| self.is_no_infer_target_type(t))
        }) || (flags.intersects(TypeFlags::SUBSTITUTION) && !self.is_no_infer_type(t) && {
            let base_type = self.ty(t).as_substitution_type().base_type;
            self.is_no_infer_target_type(base_type)
        }) || (flags.intersects(TypeFlags::OBJECT) && !self.is_empty_anonymous_object_type(t))
            || (flags.intersects(TypeFlags::INSTANTIABLE.without(TypeFlags::SUBSTITUTION))
                && !self.is_pattern_literal_type(t))
    }

    // Go: checker/checker.go:28016 getSubstitutionType
    pub fn get_substitution_type(&mut self, base_type: TypeId, constraint: TypeId) -> TypeId {
        if self
            .ty(constraint)
            .flags
            .intersects(TypeFlags::ANY_OR_UNKNOWN)
            || constraint == base_type
            || self.ty(base_type).flags.intersects(TypeFlags::ANY)
        {
            return base_type;
        }
        self.get_or_create_substitution_type(base_type, constraint)
    }

    // Go: checker/checker.go:28023 getOrCreateSubstitutionType
    pub fn get_or_create_substitution_type(
        &mut self,
        base_type: TypeId,
        constraint: TypeId,
    ) -> TypeId {
        let key = SubstitutionTypeKey {
            base_id: base_type,
            constraint_id: constraint,
        };
        if let Some(&cached) = self.substitution_types.get(&key) {
            if cached.is_some() {
                return cached;
            }
        }
        let result = self.new_substitution_type(base_type, constraint);
        self.substitution_types.insert(key, result);
        result
    }

    // Go: checker/checker.go:28470 getNormalizedType
    pub fn get_normalized_type(&mut self, t: TypeId, writing: bool) -> TypeId {
        let mut t = t;
        loop {
            let n: TypeId;
            let flags = self.ty(t).flags;
            if self.is_fresh_literal_type(t) {
                n = self.ty(t).as_literal_type().regular_type;
            } else if self.is_generic_tuple_type(t) {
                n = self.get_normalized_tuple_type(t, writing);
            } else if self.ty(t).object_flags.intersects(ObjectFlags::REFERENCE) {
                if self.ty(t).as_type_reference().node.is_some() {
                    let target = self.ty(t).target();
                    let type_arguments = self.get_type_arguments(t);
                    n = self.create_type_reference(target, &type_arguments);
                } else {
                    let single = self.get_single_base_for_non_augmenting_subtype(t);
                    n = if single.is_nil() { t } else { single };
                }
            } else if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
                n = self.get_normalized_union_or_intersection_type(t, writing);
            } else if flags.intersects(TypeFlags::SUBSTITUTION) {
                if writing {
                    n = self.ty(t).as_substitution_type().base_type;
                } else {
                    n = self.get_substitution_intersection(t);
                }
            } else if flags.intersects(TypeFlags::SIMPLIFIABLE) {
                n = self.get_simplified_type(t, writing);
            } else {
                return t;
            }
            if n == t {
                return n;
            }
            t = n;
        }
    }

    // Go: checker/checker.go:28507 getSimplifiedType
    pub fn get_simplified_type(&mut self, t: TypeId, writing: bool) -> TypeId {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::INDEXED_ACCESS) {
            return self.get_simplified_indexed_access_type(t, writing);
        } else if flags.intersects(TypeFlags::CONDITIONAL) {
            return self.get_simplified_conditional_type(t, writing);
        } else if flags.intersects(TypeFlags::INDEX) {
            return self.get_simplified_index_type(t);
        }
        t
    }

    // Go: checker/checker.go:28519 getSimplifiedIndexType
    pub fn get_simplified_index_type(&mut self, t: TypeId) -> TypeId {
        let target = self.ty(t).as_index_type().target;
        if self.is_generic_mapped_type(target)
            && self.get_name_type_from_mapped_type(target).is_some()
            && !self.is_mapped_type_with_keyof_constraint_declaration(target)
        {
            return self.get_index_type_for_mapped_type(target, IndexFlags::NONE);
        }
        t
    }

    // Transform an indexed access to a simpler form, if possible. Return the simpler form, or return
    // the type itself if no transformation is possible. The writing flag indicates that the type is
    // the target of an assignment.
    // Go: checker/checker.go:28530 getSimplifiedIndexedAccessType
    pub fn get_simplified_indexed_access_type(&mut self, t: TypeId, writing: bool) -> TypeId {
        let key = CachedTypeKey {
            kind: if writing {
                CachedTypeKind::INDEXED_ACCESS_FOR_WRITING
            } else {
                CachedTypeKind::INDEXED_ACCESS_FOR_READING
            },
            type_id: t,
        };
        // PORT: it is found in a table of them all (D-2112).
        self.spend(FAR_STEPS);
        if let Some(&cached) = self.cached_types.get(&key) {
            if cached.is_some() {
                return if cached == self.circular_constraint_type {
                    t
                } else {
                    cached
                };
            }
        }
        self.cached_types.insert(key, t);
        let mut result = self.get_simplified_indexed_access_type_worker(t, writing);
        if result != t {
            // If the simplification is a union type that includes t, remove t from the type.
            result = self.remove_type(result, t);
            self.cached_types.insert(key, result);
        }
        result
    }

    // Go: checker/checker.go:28545 getSimplifiedIndexedAccessTypeWorker
    pub fn get_simplified_indexed_access_type_worker(
        &mut self,
        t: TypeId,
        writing: bool,
    ) -> TypeId {
        // We recursively simplify the object type as it may in turn be an indexed access type. For example, with
        // '{ [P in T]: { [Q in U]: number } }[T][U]' we want to first simplify the inner indexed access type.
        let t_object_type = self.ty(t).as_indexed_access_type().object_type;
        let t_index_type = self.ty(t).as_indexed_access_type().index_type;
        let object_type = self.get_simplified_type(t_object_type, writing);
        let index_type = self.get_simplified_type(t_index_type, writing);
        // T[A | B] -> T[A] | T[B] (reading)
        // T[A | B] -> T[A] & T[B] (writing)
        let distributed_over_index =
            self.distribute_object_over_index_type(object_type, index_type, writing);
        if distributed_over_index.is_some() {
            return distributed_over_index;
        }
        // Only do the inner distributions if the index can no longer be instantiated to cause index distribution again
        if !self
            .ty(index_type)
            .flags
            .intersects(TypeFlags::INSTANTIABLE)
        {
            // (T | U)[K] -> T[K] | U[K] (reading)
            // (T | U)[K] -> T[K] & U[K] (writing)
            // (T & U)[K] -> T[K] & U[K]
            let distributed_over_object =
                self.distribute_index_over_object_type(object_type, index_type, writing);
            if distributed_over_object.is_some() {
                return distributed_over_object;
            }
        }
        // So ultimately (reading):
        // ((A & B) | C)[K1 | K2] -> ((A & B) | C)[K1] | ((A & B) | C)[K2] -> (A & B)[K1] | C[K1] | (A & B)[K2] | C[K2] -> (A[K1] & B[K1]) | C[K1] | (A[K2] & B[K2]) | C[K2]
        // A generic tuple type indexed by a number exists only when the index type doesn't select a
        // fixed element. We simplify to either the combined type of all elements (when the index type
        // the actual number type) or to the combined type of all non-fixed elements.
        if self.is_generic_tuple_type(object_type)
            && self.ty(index_type).flags.intersects(TypeFlags::NUMBER_LIKE)
        {
            let index = if self.ty(index_type).flags.intersects(TypeFlags::NUMBER) {
                0
            } else {
                self.target_tuple_type(object_type).fixed_length
            };
            let element_type = self.get_element_type_of_slice_of_tuple_type(
                object_type,
                index,
                0, /*endSkipCount*/
                writing,
                false,
            );
            if element_type.is_some() {
                return element_type;
            }
        }
        // If the object type is a mapped type { [P in K]: E }, where K is generic, or { [P in K as N]: E }, where
        // K is generic and N is assignable to P, instantiate E using a mapper that substitutes the index type for P.
        // For example, for an index access { [P in K]: Box<T[P]> }[X], we construct the type Box<T[X]>.
        if self.is_generic_mapped_type(object_type) {
            if self.get_mapped_type_name_type_kind(object_type) != MappedTypeNameTypeKind::REMAPPING
            {
                let substituted = self.substitute_indexed_mapped_type(object_type, t_index_type);
                return self.map_type(substituted, &mut |c: &mut Checker, t: TypeId| {
                    c.get_simplified_type(t, writing)
                });
            }
        }
        t
    }
    // Go: checker/checker.go:28590 distributeObjectOverIndexType
    pub fn distribute_object_over_index_type(
        &mut self,
        object_type: TypeId,
        index_type: TypeId,
        writing: bool,
    ) -> TypeId {
        // T[A | B] -> T[A] | T[B] (reading)
        // T[A | B] -> T[A] & T[B] (writing)
        if self.ty(index_type).flags.intersects(TypeFlags::UNION) {
            let types = self.map_constituents(index_type, &mut |c, t| {
                let indexed = c.get_indexed_access_type(object_type, t);
                c.get_simplified_type(indexed, writing)
            });
            if writing {
                return self.get_intersection_type(&types);
            }
            return self.get_union_type(&types);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:28605 distributeIndexOverObjectType
    pub fn distribute_index_over_object_type(
        &mut self,
        object_type: TypeId,
        index_type: TypeId,
        writing: bool,
    ) -> TypeId {
        // (T | U)[K] -> T[K] | U[K] (reading)
        // (T | U)[K] -> T[K] & U[K] (writing)
        // (T & U)[K] -> T[K] & U[K]
        let object_flags = self.ty(object_type).flags;
        if object_flags.intersects(TypeFlags::UNION)
            || object_flags.intersects(TypeFlags::INTERSECTION)
                && !self.should_defer_index_type(object_type, IndexFlags::NONE)
        {
            let types = self.map_constituents(object_type, &mut |c, t| {
                let indexed = c.get_indexed_access_type(t, index_type);
                c.get_simplified_type(indexed, writing)
            });
            if self
                .ty(object_type)
                .flags
                .intersects(TypeFlags::INTERSECTION)
                || writing
            {
                return self.get_intersection_type(&types);
            }
            return self.get_union_type(&types);
        }
        TypeId::NIL
    }

    // Go: checker/checker.go:28621 getSimplifiedConditionalType
    pub fn get_simplified_conditional_type(&mut self, t: TypeId, writing: bool) -> TypeId {
        let key = CachedTypeKey {
            kind: if writing {
                CachedTypeKind::SIMPLIFIED_CONDITIONAL_TYPE_FOR_WRITING
            } else {
                CachedTypeKind::SIMPLIFIED_CONDITIONAL_TYPE_FOR_READING
            },
            type_id: t,
        };
        if let Some(&cached) = self.cached_types.get(&key) {
            return cached;
        }
        let result = self.get_simplified_conditional_type_worker(t, writing);
        self.cached_types.insert(key, result);
        result
    }

    // Go: checker/checker.go:28631 getSimplifiedConditionalTypeWorker
    pub fn get_simplified_conditional_type_worker(&mut self, t: TypeId, writing: bool) -> TypeId {
        let check_type = self.ty(t).as_conditional_type().check_type;
        let extends_type = self.ty(t).as_conditional_type().extends_type;
        let true_type = self.get_true_type_from_conditional_type(t);
        let false_type = self.get_false_type_from_conditional_type(t);
        // Simplifications for types of the form `T extends U ? T : never` and `T extends U ? never : T`.
        if self.ty(false_type).flags.intersects(TypeFlags::NEVER)
            && self.get_actual_type_variable(true_type) == self.get_actual_type_variable(check_type)
        {
            if self.ty(check_type).flags.intersects(TypeFlags::ANY) || {
                let source = self.get_restrictive_instantiation(check_type);
                let target = self.get_restrictive_instantiation(extends_type);
                self.is_type_assignable_to(source, target)
            } {
                return self.get_simplified_type(true_type, writing);
            } else if self.is_intersection_empty(check_type, extends_type) {
                return self.never_type;
            }
        } else if self.ty(true_type).flags.intersects(TypeFlags::NEVER)
            && self.get_actual_type_variable(false_type)
                == self.get_actual_type_variable(check_type)
        {
            if !self.ty(check_type).flags.intersects(TypeFlags::ANY) && {
                let source = self.get_restrictive_instantiation(check_type);
                let target = self.get_restrictive_instantiation(extends_type);
                self.is_type_assignable_to(source, target)
            } {
                return self.never_type;
            } else if self.ty(check_type).flags.intersects(TypeFlags::ANY)
                || self.is_intersection_empty(check_type, extends_type)
            {
                return self.get_simplified_type(false_type, writing);
            }
        }
        t
    }

    // Invokes union simplification logic to determine if an intersection is considered empty as a union constituent
    // Go: checker/checker.go:28654 isIntersectionEmpty
    pub fn is_intersection_empty(&mut self, type1: TypeId, type2: TypeId) -> bool {
        let intersected = self.intersect_types(type1, type2);
        let never_type = self.never_type;
        let u = self.get_union_type(&[intersected, never_type]);
        self.ty(u).flags.intersects(TypeFlags::NEVER)
    }

    // Go: checker/checker.go:28658 getSimplifiedTypeOrConstraint
    pub fn get_simplified_type_or_constraint(&mut self, t: TypeId) -> TypeId {
        let simplified = self.get_simplified_type(t, false /*writing*/);
        if simplified != t {
            return simplified;
        }
        self.get_constraint_of_type(t)
    }

    // Go: checker/checker.go:28665 getNormalizedUnionOrIntersectionType
    pub fn get_normalized_union_or_intersection_type(
        &mut self,
        t: TypeId,
        writing: bool,
    ) -> TypeId {
        let reduced = self.get_reduced_type(t);
        if reduced != t {
            return reduced;
        }
        if self.ty(t).flags.intersects(TypeFlags::INTERSECTION)
            && self.should_normalize_intersection(t)
        {
            // Normalization handles cases like
            // Partial<T>[K] & ({} | null) ==>
            // Partial<T>[K] & {} | Partial<T>[K} & null ==>
            // (T[K] | undefined) & {} | (T[K] | undefined) & null ==>
            // T[K] & {} | undefined & {} | T[K] & null | undefined & null ==>
            // T[K] & {} | T[K] & null
            // PORT: Go `core.SameMap` + `core.Same`: the result differs only
            // when some element was changed by the mapping.
            let count = self.ty(t).types().len();
            if let Some(normalized_types) =
                self.map_stored_types_if_changed(t, count, Checker::type_at, &mut |c, u| {
                    c.get_normalized_type(u, writing)
                })
            {
                return self.get_intersection_type(&normalized_types);
            }
        }
        t
    }

    // Go: checker/checker.go:28685 shouldNormalizeIntersection
    pub fn should_normalize_intersection(&mut self, t: TypeId) -> bool {
        let mut has_instantiable = false;
        let mut has_nullable_or_empty = false;
        for i in 0..self.ty(t).types().len() {
            let t = self.type_at(t, i);
            has_instantiable =
                has_instantiable || self.ty(t).flags.intersects(TypeFlags::INSTANTIABLE);
            has_nullable_or_empty = has_nullable_or_empty
                || self.ty(t).flags.intersects(TypeFlags::NULLABLE)
                || self.is_empty_anonymous_object_type(t);
            if has_instantiable && has_nullable_or_empty {
                return true;
            }
        }
        false
    }

    // Go: checker/checker.go:28698 getNormalizedTupleType
    pub fn get_normalized_tuple_type(&mut self, t: TypeId, writing: bool) -> TypeId {
        let elements = self.get_element_types(t);
        // PORT: Go `core.SameMap` + `core.Same`.
        let mut normalized_elements: Vec<TypeId> = Vec::with_capacity(elements.len());
        for &e in &elements {
            if self.ty(e).flags.intersects(TypeFlags::SIMPLIFIABLE) {
                normalized_elements.push(self.get_simplified_type(e, writing));
            } else {
                normalized_elements.push(e);
            }
        }
        if elements[..] != normalized_elements[..] {
            let target = self.ty(t).target();
            return self.create_normalized_tuple_type(target, &normalized_elements);
        }
        t
    }

    // Go: checker/checker.go:28712 getSingleBaseForNonAugmentingSubtype
    pub fn get_single_base_for_non_augmenting_subtype(&mut self, t: TypeId) -> TypeId {
        if !self.ty(t).object_flags.intersects(ObjectFlags::REFERENCE) {
            return TypeId::NIL;
        }
        let target = self.ty(t).target();
        if !self
            .ty(target)
            .object_flags
            .intersects(ObjectFlags::CLASS_OR_INTERFACE)
        {
            return TypeId::NIL;
        }
        let key = CachedTypeKey {
            kind: CachedTypeKind::EQUIVALENT_BASE_TYPE,
            type_id: t,
        };
        if self
            .ty(t)
            .object_flags
            .intersects(ObjectFlags::IDENTICAL_BASE_TYPE_CALCULATED)
        {
            return self.cached_types.get(&key).copied().unwrap_or_default();
        }
        self.ty_mut(t).object_flags |= ObjectFlags::IDENTICAL_BASE_TYPE_CALCULATED;
        if self.ty(target).object_flags.intersects(ObjectFlags::CLASS) {
            let base_type_node = self.get_base_type_node_of_class(target);
            // A base type expression may circularly reference the class itself (e.g. as an argument to function call), so we only
            // check for base types specified as simple qualified names.
            if base_type_node.is_some()
                && !is_identifier(self.ast, base_type_node.expression(self.ast))
                && !is_property_access_expression(self.ast, base_type_node.expression(self.ast))
            {
                return TypeId::NIL;
            }
        }
        let bases = self.get_base_types(target);
        if bases.len() != 1 {
            return TypeId::NIL;
        }
        let symbol = self.ty(t).symbol;
        let members = self.get_members_of_symbol(symbol);
        if self.symbols.len(members) != 0 {
            // If the interface has any members, they may subtype members in the base, so we should do a full structural comparison
            return TypeId::NIL;
        }
        let instantiated_base: TypeId;
        let type_parameters = self
            .ty(target)
            .as_interface_type()
            .type_parameters()
            .to_vec();
        if type_parameters.is_empty() {
            instantiated_base = bases[0];
        } else {
            let type_arguments = self.get_type_arguments(t);
            let mapper =
                self.new_type_mapper(&type_parameters, &type_arguments[..type_parameters.len()]);
            instantiated_base = self.instantiate_type(bases[0], mapper);
        }
        let mut instantiated_base = instantiated_base;
        let last = {
            let type_arguments = self.type_arguments_of(t);
            (type_arguments.len() > type_parameters.len())
                .then(|| type_arguments.last().copied().unwrap_or(TypeId::NIL))
        };
        if let Some(last) = last {
            instantiated_base = self.get_type_with_this_argument(instantiated_base, last, false);
        }
        self.cached_types.insert(key, instantiated_base);
        instantiated_base
    }
}

// Go: checker/checker.go:143 const(CachedTypeKindSimplifiedConditionalTypeForReading)
// PORT: the other kinds are in `src/flags.rs` (int_enum! CachedTypeKind). Go adds
// these 2 at the end of the enum (#64648); bump E lane L3 does not own flags.rs,
// so they are here with Go's values (after CachedTypeKindDecoratorContextPrivateStatic = 21).
impl CachedTypeKind {
    pub const SIMPLIFIED_CONDITIONAL_TYPE_FOR_READING: Self = Self(22); // CachedTypeKindSimplifiedConditionalTypeForReading
    pub const SIMPLIFIED_CONDITIONAL_TYPE_FOR_WRITING: Self = Self(23); // CachedTypeKindSimplifiedConditionalTypeForWriting
}
