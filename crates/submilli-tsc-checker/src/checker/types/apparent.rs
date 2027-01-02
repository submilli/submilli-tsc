//! Apparent and reduced types.

use crate::checker::work::FAR_STEPS;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:22177 isMappedTypeGenericIndexedAccess
    pub fn is_mapped_type_generic_indexed_access(&mut self, t: TypeId) -> bool {
        if self.ty(t).flags.intersects(TypeFlags::INDEXED_ACCESS) {
            let object_type = self.ty(t).as_indexed_access_type().object_type;
            let index_type = self.ty(t).as_indexed_access_type().index_type;
            return self
                .ty(object_type)
                .object_flags
                .intersects(ObjectFlags::MAPPED)
                && !self.is_generic_mapped_type(object_type)
                && self.is_generic_index_type(index_type)
                && !self
                    .get_mapped_type_modifiers(object_type)
                    .intersects(MappedTypeModifiers::EXCLUDE_OPTIONAL)
                && self
                    .ty(object_type)
                    .as_mapped_type()
                    .declaration()
                    .name_type(self.ast)
                    .is_nil();
        }
        false
    }

    /**
     * For a type parameter, return the base constraint of the type parameter. For the string, number,
     * boolean, and symbol primitive types, return the corresponding object types. Otherwise return the
     * type itself.
     */
    // Go: checker/checker.go:22191 getApparentType
    pub fn get_apparent_type(&mut self, t: TypeId) -> TypeId {
        let original_type = t;
        let mut t = t;
        if self.ty(t).flags.intersects(TypeFlags::INSTANTIABLE) {
            t = self.get_base_constraint_of_type(t);
            if t.is_nil() {
                t = self.unknown_type;
            }
        }
        let flags = self.ty(t).flags;
        let object_flags = self.ty(t).object_flags;
        if object_flags.intersects(ObjectFlags::MAPPED) {
            // PERF: the cached apparent type of a mapped type returns here,
            // without the call that would read it.
            let cached = self.ty(t).as_mapped_type().resolved_apparent_type;
            if cached.is_some() {
                return cached;
            }
            return self.get_apparent_type_of_mapped_type(t);
        } else if object_flags.intersects(ObjectFlags::REFERENCE) && t != original_type {
            return self.get_type_with_this_argument(
                t,
                original_type,
                false, /*needsApparentType*/
            );
        } else if flags.intersects(TypeFlags::INTERSECTION) {
            return self.get_apparent_type_of_intersection_type(t, original_type);
        } else if flags.intersects(TypeFlags::STRING_LIKE) {
            return self.global_string_type;
        } else if flags.intersects(TypeFlags::NUMBER_LIKE) {
            return self.global_number_type;
        } else if flags.intersects(TypeFlags::BIG_INT_LIKE) {
            let get_global_big_int_type = self.get_global_big_int_type.clone();
            return get_global_big_int_type(self);
        } else if flags.intersects(TypeFlags::BOOLEAN_LIKE) {
            return self.global_boolean_type;
        } else if flags.intersects(TypeFlags::ES_SYMBOL_LIKE) {
            let get_global_es_symbol_type = self.get_global_es_symbol_type.clone();
            return get_global_es_symbol_type(self);
        } else if flags.intersects(TypeFlags::NON_PRIMITIVE) {
            return self.empty_object_type;
        } else if flags.intersects(TypeFlags::INDEX) {
            return self.string_number_symbol_type;
        } else if flags.intersects(TypeFlags::UNKNOWN) && !self.strict_null_checks {
            return self.empty_object_type;
        }
        t
    }

    // Go: checker/checker.go:22226 getApparentTypeOfMappedType
    pub fn get_apparent_type_of_mapped_type(&mut self, t: TypeId) -> TypeId {
        if self.ty(t).as_mapped_type().resolved_apparent_type.is_nil() {
            let resolved = self.get_resolved_apparent_type_of_mapped_type(t);
            self.ty_mut(t).as_mapped_type_mut().resolved_apparent_type = resolved;
        }
        self.ty(t).as_mapped_type().resolved_apparent_type
    }

    // Go: checker/checker.go:22234 getResolvedApparentTypeOfMappedType
    pub fn get_resolved_apparent_type_of_mapped_type(&mut self, t: TypeId) -> TypeId {
        let mapped_target = self.ty(t).as_mapped_type().object.target;
        let target = if mapped_target.is_some() {
            mapped_target
        } else {
            t
        };
        let type_variable = self.get_homomorphic_type_variable(target);
        if type_variable.is_some()
            && self
                .ty(target)
                .as_mapped_type()
                .declaration()
                .name_type(self.ast)
                .is_nil()
        {
            // We have a homomorphic mapped type or an instantiation of a homomorphic mapped type, i.e. a type
            // of the form { [P in keyof T]: X }. Obtain the modifiers type (the T of the keyof T), and if it is
            // another generic mapped type, recursively obtain its apparent type. Otherwise, obtain its base
            // constraint. Then, if every constituent of the base constraint is an array or tuple type, apply
            // this mapped type to the base constraint. It is safe to recurse when the modifiers type is a
            // mapped type because we protect again circular constraints in getTypeFromMappedTypeNode.
            let modifiers_type = self.get_modifiers_type_from_mapped_type(t);
            let base_constraint = if self.is_generic_mapped_type(modifiers_type) {
                self.get_apparent_type_of_mapped_type(modifiers_type)
            } else {
                self.get_base_constraint_of_type(modifiers_type)
            };
            if base_constraint.is_some()
                && self.every_type(base_constraint, &mut |c: &mut Checker, t: TypeId| {
                    c.is_array_or_tuple_type(t) || c.is_array_or_tuple_or_intersection(t)
                })
            {
                let mapper = self.ty(t).as_mapped_type().object.mapper;
                let m = self.prepend_type_mapping(type_variable, base_constraint, mapper);
                return self.instantiate_type(target, m);
            }
        }
        t
    }

    // Go: checker/checker.go:22258 getApparentTypeOfIntersectionType
    pub fn get_apparent_type_of_intersection_type(
        &mut self,
        t: TypeId,
        this_argument: TypeId,
    ) -> TypeId {
        if t == this_argument {
            if self
                .ty(t)
                .as_intersection_type()
                .resolved_apparent_type
                .is_nil()
            {
                let resolved = self.get_type_with_this_argument(
                    t,
                    this_argument,
                    true, /*needApparentType*/
                );
                self.ty_mut(t)
                    .as_intersection_type_mut()
                    .resolved_apparent_type = resolved;
            }
            return self.ty(t).as_intersection_type().resolved_apparent_type;
        }
        let key = CachedTypeKey {
            kind: CachedTypeKind::APPARENT_TYPE,
            type_id: this_argument,
        };
        let mut result = self.cached_types.get(&key).copied().unwrap_or_default();
        if result.is_nil() {
            result =
                self.get_type_with_this_argument(t, this_argument, true /*needApparentType*/);
            self.cached_types.insert(key, result);
        }
        result
    }

    /**
     * Return the reduced form of the given type. For a union type, it is a union of the normalized constituent types.
     * For an intersection of types containing one or more mututally exclusive discriminant properties, it is 'never'.
     * For all other types, it is simply the type itself. Discriminant properties are considered mutually exclusive when
     * no constituent property has type 'never', but the intersection of the constituent property types is 'never'.
     */
    // Go: checker/checker.go:22281 getReducedType
    // PORT: split in two. This part returns `t` for the common case (not a
    // union with intersections and not an intersection) without the frame of
    // the slow part. The slow part repeats the same tests.
    #[inline]
    pub fn get_reduced_type(&mut self, t: TypeId) -> TypeId {
        let ty = self.ty(t);
        if ty.flags.intersects(TypeFlags::UNION) {
            if !ty
                .object_flags
                .intersects(ObjectFlags::CONTAINS_INTERSECTIONS)
            {
                return t;
            }
        } else if !ty.flags.intersects(TypeFlags::INTERSECTION) {
            return t;
        }
        self.get_reduced_type_slow(t)
    }

    /// The full `get_reduced_type` body. Only `get_reduced_type` calls it.
    #[inline(never)]
    fn get_reduced_type_slow(&mut self, t: TypeId) -> TypeId {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::UNION) {
            if self
                .ty(t)
                .object_flags
                .intersects(ObjectFlags::CONTAINS_INTERSECTIONS)
            {
                let reduced_type = self.ty(t).as_union_type().resolved_reduced_type;
                if reduced_type.is_some() {
                    return reduced_type;
                }
                let reduced_type = self.get_reduced_union_type(t);
                self.ty_mut(t).as_union_type_mut().resolved_reduced_type = reduced_type;
                return reduced_type;
            }
        } else if flags.intersects(TypeFlags::INTERSECTION) {
            if !self
                .ty(t)
                .object_flags
                .intersects(ObjectFlags::IS_NEVER_INTERSECTION_COMPUTED)
            {
                self.ty_mut(t).object_flags |= ObjectFlags::IS_NEVER_INTERSECTION_COMPUTED;
                let types = self.ty(t).types().to_vec();
                if !self.is_mapping_of_same_object_type(&types)
                    && self.some_property_reduces_to_never(t)
                {
                    self.ty_mut(t).object_flags |= ObjectFlags::IS_NEVER_INTERSECTION;
                }
            }
            if self
                .ty(t)
                .object_flags
                .intersects(ObjectFlags::IS_NEVER_INTERSECTION)
            {
                return self.never_type;
            }
        }
        t
    }

    // Go: checker/checker.go:22306 isMappingOfSameObjectType
    pub fn is_mapping_of_same_object_type(&mut self, types: &[TypeId]) -> bool {
        if !types.is_empty()
            && self
                .ty(types[0])
                .object_flags
                .intersects(ObjectFlags::MAPPED)
        {
            let first_type = self.get_modifiers_type_from_mapped_type(types[0]);
            if self.ty(first_type).flags.intersects(TypeFlags::OBJECT) {
                for &t in &types[1..] {
                    if !self.ty(t).object_flags.intersects(ObjectFlags::MAPPED)
                        || self.get_modifiers_type_from_mapped_type(t) != first_type
                    {
                        return false;
                    }
                }
                return true;
            }
        }
        false
    }

    // Go: checker/checker.go:22320 somePropertyReducesToNever
    // ts#64521, Go checker.go:22320: Go counts the names in a
    // `collections.OrderedMap` and tests them in first-seen order
    // (constituent order, then property order), so it makes the combined
    // properties in the same order every time. Every order gives the same
    // answer, but each name tested before the first match makes a synthetic
    // property (a Symbol, and Types and Instantiations when a constituent
    // property type is new), and `--extendedDiagnostics` prints those
    // counts. So the port tests the names in Go's order too.
    // PERF: the counts are keyed by the name id with FxHash, and each lookup
    // passes the `Name`, so no name text is hashed, compared or copied (Go
    // hashes the text).
    // ts#64804: the count map comes from the free list
    // (`get_temporary_property_counts`) and goes back to it at the end, as
    // in Go.
    pub fn some_property_reduces_to_never(&mut self, t: TypeId) -> bool {
        // PORT: Go `defer c.releaseTemporaryPropertyCounts(counts)`. The two
        // loops are in `some_counted_property_reduces_to_never`, so the map
        // is released in one place after its early return.
        let mut counts = self.get_temporary_property_counts();
        let reduces = self.some_counted_property_reduces_to_never(t, &mut counts);
        self.release_temporary_property_counts(counts);
        reduces
    }

    /// The two loops of Go `somePropertyReducesToNever` (checker.go:22320),
    /// with the count map `counts` that the caller took from the free list.
    /// Both loops can reduce a nested intersection again (through
    /// `get_properties_of_type` and the property lookup), and that call takes
    /// its own map.
    fn some_counted_property_reduces_to_never(
        &mut self,
        t: TypeId,
        counts: &mut TemporaryPropertyCounts,
    ) -> bool {
        // Collect declaration counts for each property across all constituent types of the intersection.
        for i in 0..self.ty(t).types().len() {
            let u = self.type_at(t, i);
            let props = self.get_properties_of_type(u);
            // PORT: each is found in a table (D-2112).
            self.spend(props.len().saturating_mul(FAR_STEPS));
            for &prop in props.iter() {
                *counts.entry(self.sym(prop).name.id()).or_insert(0) += 1;
            }
        }
        // Check if any property appears in more than one constituent type and reduces to 'never'.
        // Go in the order the properties were found so the combined properties are created in the same order every time.
        for (&id, &count) in counts.iter() {
            // PORT: the program is out of work (`checker::work`, D-2112).
            if self.out_of_work() {
                return false;
            }
            if count > 1 {
                let prop_name = Name::from_id(id);
                let prop = self.get_property_of_union_or_intersection_type(
                    t, &prop_name, true, /*skipObjectFunctionPropertyAugment*/
                );
                if prop.is_some() && self.is_never_reduced_property(prop) {
                    return true;
                }
            }
        }
        false
    }

    /// An empty count map for `some_property_reduces_to_never`: the last map
    /// released to the free list, or a new one. Give it back with
    /// `release_temporary_property_counts`.
    // PORT: Go keeps the free maps in a linked list (`next`). The port keeps
    // them in a `Vec` used as a stack, so the last map released is the first
    // one taken, as in Go.
    // Go: checker/utilities.go:941 getTemporaryPropertyCounts
    pub(crate) fn get_temporary_property_counts(&mut self) -> TemporaryPropertyCounts {
        self.free_property_counts.pop().unwrap_or_default()
    }

    /// Clears `counts` and puts it on the free list, unless it held more than
    /// 4,096 names: then it is dropped.
    // Go: checker/utilities.go:951 releaseTemporaryPropertyCounts
    pub(crate) fn release_temporary_property_counts(
        &mut self,
        mut counts: TemporaryPropertyCounts,
    ) {
        let size = counts.len();
        counts.clear();
        // Recursive reductions borrow separate maps. Do not retain unusually
        // large property tables or references to their names in the free list.
        if size > 4096 {
            return;
        }
        self.free_property_counts.push(counts);
    }

    // Go: checker/checker.go:22341 getReducedUnionType
    pub fn get_reduced_union_type(&mut self, union_type: TypeId) -> TypeId {
        // PORT: Go `core.SameMap` returns the input slice when no element
        // changes, so `core.Same` is "no element changed" (`None`) here.
        let count = self.ty(union_type).types().len();
        let Some(reduced_types) =
            self.map_stored_types_if_changed(union_type, count, Checker::type_at, &mut |c, t| {
                c.get_reduced_type(t)
            })
        else {
            return union_type;
        };
        let reduced = self.get_union_type(&reduced_types);
        if self.ty(reduced).flags.intersects(TypeFlags::UNION) {
            self.ty_mut(reduced)
                .as_union_type_mut()
                .resolved_reduced_type = reduced;
        }
        reduced
    }

    // Go: checker/checker.go:22353 isNeverReducedProperty
    pub fn is_never_reduced_property(&mut self, prop: SymbolId) -> bool {
        self.is_discriminant_with_never_type(prop) || self.is_conflicting_private_property(prop)
    }

    // Go: checker/checker.go:22357 getReducedApparentType
    pub fn get_reduced_apparent_type(&mut self, t: TypeId) -> TypeId {
        // PERF: an object type is its own reduced type. Its apparent type is
        // itself, or for a mapped type the cached apparent type, read with no
        // effect (`get_apparent_type`). So these return without the calls
        // (property lookups in the constituents of large unions).
        let ty = self.ty(t);
        if ty.flags.intersects(TypeFlags::OBJECT) {
            if !ty.object_flags.intersects(ObjectFlags::MAPPED) {
                return t;
            }
            let cached = ty.as_mapped_type().resolved_apparent_type;
            if cached.is_some() {
                return self.get_reduced_type(cached);
            }
        }
        // PERF (sentdisc1): an intersection whose never test is done and
        // false is its own reduced type, and its apparent type is its cached
        // one (an intersection is not instantiable, so getApparentType reads
        // getApparentTypeOfIntersectionType). Both reads change no state, so
        // this returns without the calls (property lookups in the
        // intersection constituents of large unions).
        if ty.flags.intersects(TypeFlags::INTERSECTION)
            && (ty.object_flags
                & (ObjectFlags::IS_NEVER_INTERSECTION_COMPUTED
                    | ObjectFlags::IS_NEVER_INTERSECTION
                    | ObjectFlags::MAPPED))
                == ObjectFlags::IS_NEVER_INTERSECTION_COMPUTED
        {
            let cached = ty.as_intersection_type().resolved_apparent_type;
            if cached == t {
                return t;
            }
            if cached.is_some() {
                return self.get_reduced_type(cached);
            }
        }
        // Since getApparentType may return a non-reduced union or intersection type, we need to perform
        // type reduction both before and after obtaining the apparent type. For example, given a type parameter
        // 'T extends A | B', the type 'T & X' becomes 'A & X | B & X' after obtaining the apparent type, and
        // that type may need further reduction to remove empty intersections.
        let reduced = self.get_reduced_type(t);
        let apparent = self.get_apparent_type(reduced);
        self.get_reduced_type(apparent)
    }

    // Go: checker/checker.go:22365 elaborateNeverIntersection
    pub fn elaborate_never_intersection(
        &mut self,
        chain: Option<Diagnostic>,
        node: Node,
        t: TypeId,
    ) -> Option<Diagnostic> {
        if self.ty(t).flags.intersects(TypeFlags::INTERSECTION)
            && self
                .ty(t)
                .object_flags
                .intersects(ObjectFlags::IS_NEVER_INTERSECTION)
        {
            let props = self
                .get_properties_of_union_or_intersection_type(t)
                .to_vec();
            let mut never_prop = SymbolId::NIL;
            for &p in &props {
                if self.is_discriminant_with_never_type(p) {
                    never_prop = p;
                    break;
                }
            }
            if never_prop.is_some() {
                let type_string =
                    self.type_to_string_ex(t, Node::NIL, TypeFormatFlags::NO_TYPE_REDUCTION, None);
                let prop_string = self.symbol_to_string(never_prop);
                return Some(new_diagnostic_chain_for_node(self.ast,
                    chain,
                    node,
                    diag::The_intersection_0_was_reduced_to_never_because_property_1_has_conflicting_types_in_some_constituents,
                    args![type_string, prop_string],
                ));
            }
            let props = self
                .get_properties_of_union_or_intersection_type(t)
                .to_vec();
            let mut private_prop = SymbolId::NIL;
            for &p in &props {
                if self.is_conflicting_private_property(p) {
                    private_prop = p;
                    break;
                }
            }
            if private_prop.is_some() {
                let type_string =
                    self.type_to_string_ex(t, Node::NIL, TypeFormatFlags::NO_TYPE_REDUCTION, None);
                let prop_string = self.symbol_to_string(private_prop);
                return Some(new_diagnostic_chain_for_node(self.ast,
                    chain,
                    node,
                    diag::The_intersection_0_was_reduced_to_never_because_property_1_exists_in_multiple_constituents_and_is_private_in_some,
                    args![type_string, prop_string],
                ));
            }
        }
        chain
    }

    // Go: checker/checker.go:22379 isDiscriminantWithNeverType
    pub fn is_discriminant_with_never_type(&mut self, prop: SymbolId) -> bool {
        // Return true for a synthetic non-optional property with non-uniform types, where at least one is
        // a literal type and none is never, that reduces to never.
        let (flags, check_flags) = {
            let s = self.sym(prop);
            (s.flags, s.check_flags)
        };
        if flags.intersects(SymbolFlags::OPTIONAL) {
            return false;
        }
        if check_flags & (CheckFlags::NON_UNIFORM_AND_LITERAL | CheckFlags::HAS_NEVER_TYPE)
            != CheckFlags::NON_UNIFORM_AND_LITERAL
        {
            return false;
        }
        let t = self.get_type_of_symbol(prop);
        self.ty(t).flags.intersects(TypeFlags::NEVER)
    }

    // Go: checker/checker.go:22385 isConflictingPrivateProperty
    pub fn is_conflicting_private_property(&self, prop: SymbolId) -> bool {
        // Return true for a synthetic property with multiple declarations, at least one of which is private.
        let s = self.sym(prop);
        s.value_declaration.is_nil() && s.check_flags.intersects(CheckFlags::CONTAINS_PRIVATE)
    }
}
