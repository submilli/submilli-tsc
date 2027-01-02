//! Union types, their reduction, and walks over constituents.

use crate::checker::TemplateLiteralEnds;
use crate::checker::work::MEMBER_STEPS;
use crate::prelude::*;
use smallvec::SmallVec;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:26142 mapTypeWithAlias
    pub fn map_type_with_alias(
        &mut self,
        t: TypeId,
        f: &mut dyn FnMut(&mut Checker, TypeId) -> TypeId,
        alias: Option<Rc<TypeAlias>>,
    ) -> TypeId {
        if self.ty(t).flags.intersects(TypeFlags::UNION) && alias.is_some() {
            let mapped = self.map_constituents(t, f);
            return self.get_union_type_ex(&mapped, UnionReduction::LITERAL, alias, TypeId::NIL);
        }
        self.map_type(t, f)
    }

    // Go: checker/checker.go:26149 mapType
    pub fn map_type(
        &mut self,
        t: TypeId,
        f: &mut dyn FnMut(&mut Checker, TypeId) -> TypeId,
    ) -> TypeId {
        self.map_type_ex(t, f, false /*noReductions*/)
    }

    // Go: checker/checker.go:26153 mapTypeEx
    pub fn map_type_ex(
        &mut self,
        t: TypeId,
        f: &mut dyn FnMut(&mut Checker, TypeId) -> TypeId,
        no_reductions: bool,
    ) -> TypeId {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::NEVER) {
            return t;
        }
        if !flags.intersects(TypeFlags::UNION) {
            return f(self, t);
        }
        // PORT: the program is out of work (`checker::work`, D-2112).
        if self.out_of_work() {
            return t;
        }
        let origin = self.ty(t).as_union_type().origin;
        let owner = if origin.is_some() && self.ty(origin).flags.intersects(TypeFlags::UNION) {
            origin
        } else {
            t
        };
        // PORT: the constituents are read in place (`type_at`). Until the
        // first changed element every mapped type equals its non-nil source,
        // so the mapped list is built only from the first change, and a
        // mapping that changes nothing costs no copy (Go `changed` is
        // `mapped_types.is_some()`). The list is a stack `TypeSet`, as Go's
        // `getTemporaryTypeSet` (`inline [16]`); it holds at most `count`.
        // PERF (typeset1): the prefix is copied with an iterator, as
        // `extend_from_slice` on a `SmallVec` costs a memmove and a memcpy
        // call. Go keeps spilled sets on a free list; a port of that list
        // measured slower than these stack sets, so the port has none.
        let count = self.ty(owner).types().len();
        // SUBMILLI INTERVENTION (O-130): the members mapped, charged within
        // a charged analysis (`charge_member_visits`); Go: mapTypeEx.
        self.charge_member_visits(count);
        let mut mapped_types: Option<TypeSet> = None;
        for i in 0..count {
            let s = self.type_at(owner, i);
            let mapped = if self.ty(s).flags.intersects(TypeFlags::UNION) {
                self.map_type_ex(s, f, no_reductions)
            } else {
                f(self, s)
            };
            if let Some(list) = &mut mapped_types {
                if mapped.is_some() {
                    list.push(mapped);
                }
            } else if mapped != s {
                let mut list = TypeSet::with_capacity(count);
                list.extend(self.ty(owner).types()[..i].iter().copied());
                if mapped.is_some() {
                    list.push(mapped);
                }
                mapped_types = Some(list);
            }
        }
        if let Some(mapped_types) = mapped_types {
            if mapped_types.is_empty() {
                return TypeId::NIL;
            }
            let reduction = if no_reductions {
                UnionReduction::NONE
            } else {
                UnionReduction::LITERAL
            };
            return self.get_union_type_ex(
                &mapped_types,
                reduction,
                None,        /*alias*/
                TypeId::NIL, /*origin*/
            );
        }
        t
    }

    // Go: checker/checker.go:26208 getUnionOrIntersectionType
    pub fn get_union_or_intersection_type(
        &mut self,
        types: &[TypeId],
        is_union: bool,
        union_reduction: UnionReduction,
    ) -> TypeId {
        if is_union {
            return self.get_union_type_ex(types, union_reduction, None, TypeId::NIL);
        }
        self.get_intersection_type(types)
    }

    // Go: checker/checker.go:26215 getUnionType
    pub fn get_union_type(&mut self, types: &[TypeId]) -> TypeId {
        self.get_union_type_ex(
            types,
            UnionReduction::LITERAL,
            None,        /*alias*/
            TypeId::NIL, /*origin*/
        )
    }

    // We sort and deduplicate the constituent types based on object identity. If the subtypeReduction
    // flag is specified we also reduce the constituent type set to only include types that aren't subtypes
    // of other types. Subtype reduction is expensive for large union types and is possible only when union
    // types are known not to circularly reference themselves (as is the case with union types created by
    // expression constructs such as array literals and the || and ?: operators). Named types can
    // circularly reference themselves and therefore cannot be subtype reduced during their declaration.
    // For example, "type Item = string | (() => Item" is a named type that circularly references itself.
    // Go: checker/checker.go:26226 getUnionTypeEx
    pub fn get_union_type_ex(
        &mut self,
        types: &[TypeId],
        union_reduction: UnionReduction,
        alias: Option<Rc<TypeAlias>>,
        origin: TypeId,
    ) -> TypeId {
        if types.is_empty() {
            return self.never_type;
        }
        if types.len() == 1 {
            return types[0];
        }
        // PORT: the program is out of work (`checker::work`, D-2112).
        if self.out_of_work() {
            return self.error_type;
        }
        // We optimize for the common case of unioning a union type with some other type (such as `undefined`).
        if types.len() == 2
            && origin.is_nil()
            && (self.ty(types[0]).flags.intersects(TypeFlags::UNION)
                || self.ty(types[1]).flags.intersects(TypeFlags::UNION))
        {
            let mut id1 = self.ty(types[0]).id;
            let mut id2 = self.ty(types[1]).id;
            if id1 > id2 {
                std::mem::swap(&mut id1, &mut id2);
            }
            let key = UnionOfUnionKey {
                id1,
                id2,
                r: union_reduction,
                a: self.get_alias_key(alias.as_deref()),
            };
            let mut t = self
                .union_of_union_types
                .get(&key)
                .copied()
                .unwrap_or_default();
            // SUBMILLI INTERVENTION (D-924): what the subtype reduction of
            // a union the cache keeps dropped is kept with it, and noted
            // at each of its answers as where it is made
            // (`profile::absorbed`); Go: checker/checker.go:getUnionTypeEx.
            if t.is_nil() {
                self.begin_cached_absorbed();
                t = self.get_union_type_worker(
                    types,
                    union_reduction,
                    alias,
                    TypeId::NIL, /*origin*/
                );
                self.keep_cached_absorbed(types, union_reduction);
                self.union_of_union_types.insert(key, t);
            } else {
                self.note_absorbed_cached(types, union_reduction, t);
            }
            return t;
        }
        self.get_union_type_worker(types, union_reduction, alias, origin)
    }

    // Go: checker/checker.go:26251 getUnionTypeWorker
    pub fn get_union_type_worker(
        &mut self,
        types: &[TypeId],
        union_reduction: UnionReduction,
        alias: Option<Rc<TypeAlias>>,
        origin: TypeId,
    ) -> TypeId {
        let mut origin = origin;
        // PORT: the set is built in a stack `TypeSet` and reduced in place.
        // `get_union_type_from_sorted_list` copies it only when it creates
        // the union.
        let (mut type_set, includes) = self.add_types_to_union(types);
        if union_reduction != UnionReduction::NONE {
            if includes.intersects(TypeFlags::ANY_OR_UNKNOWN) {
                if includes.intersects(TypeFlags::ANY) {
                    if includes.intersects(TypeFlags::INCLUDES_WILDCARD) {
                        return self.wildcard_type;
                    } else if includes.intersects(TypeFlags::INCLUDES_ERROR) {
                        return self.error_type;
                    }
                    return self.any_type;
                }
                return self.unknown_type;
            }
            if includes.intersects(TypeFlags::UNDEFINED) {
                // If type set contains both undefinedType and missingType, remove missingType
                if type_set.len() >= 2
                    && type_set[0] == self.undefined_type
                    && type_set[1] == self.missing_type
                {
                    type_set.remove(1);
                }
            }
            if includes.intersects(
                TypeFlags::ENUM
                    | TypeFlags::LITERAL
                    | TypeFlags::UNIQUE_ES_SYMBOL
                    | TypeFlags::TEMPLATE_LITERAL
                    | TypeFlags::STRING_MAPPING,
            ) || includes.intersects(TypeFlags::VOID)
                && includes.intersects(TypeFlags::UNDEFINED)
            {
                self.remove_redundant_literal_types(
                    &mut type_set,
                    includes,
                    (union_reduction.0 & UnionReduction::SUBTYPE.0) != 0,
                );
            }
            if includes.intersects(TypeFlags::STRING_LITERAL)
                && includes.intersects(TypeFlags::TEMPLATE_LITERAL | TypeFlags::STRING_MAPPING)
            {
                self.remove_string_literals_matched_by_template_literals(&mut type_set);
            }
            if includes.intersects(TypeFlags::INCLUDES_CONSTRAINED_TYPE_VARIABLE) {
                self.remove_constrained_type_variables(&mut type_set);
            }
            if union_reduction == UnionReduction::SUBTYPE {
                // SUBMILLI INTERVENTION (D-924): in `submilli` mode, the
                // members the subtype reduction drops are noted with the
                // node being checked, as their values are held at the
                // union's other members' types (`profile::absorbed`); Go:
                // checker/checker.go:getUnionTypeEx.
                let before = self.absorption_snapshot(&type_set);
                // SUBMILLI INTERVENTION (D-1585): what a read by a key of the
                // value of `Object.assign` adds is compared with no other
                // member where it holds a function whose type is inferred
                // (`hook_reduce_apart`, row `object-assign-record-source`,
                // O-596); Go: checker/checker.go:getUnionTypeEx
                let has_object_types = includes.intersects(TypeFlags::OBJECT);
                let reduced = self
                    .hook_reduce_apart(types, &mut type_set, has_object_types)
                    .unwrap_or_else(|| self.remove_subtypes(&mut type_set, has_object_types));
                self.note_absorbed(before, &type_set, reduced);
                if !reduced {
                    return self.error_type;
                }
            }
            if type_set.is_empty() {
                if includes.intersects(TypeFlags::NULL) {
                    if includes.intersects(TypeFlags::INCLUDES_NON_WIDENING_TYPE) {
                        return self.null_type;
                    }
                    return self.null_widening_type;
                } else if includes.intersects(TypeFlags::UNDEFINED) {
                    if includes.intersects(TypeFlags::INCLUDES_NON_WIDENING_TYPE) {
                        return self.undefined_type;
                    }
                    return self.undefined_widening_type;
                }
                return self.never_type;
            }
        }
        if origin.is_nil() && includes.intersects(TypeFlags::UNION) {
            let named_unions = self.add_named_unions(Vec::new(), types);
            let mut reduced_types: Vec<TypeId> = Vec::new();
            // Go: checker/checker.go:26311 `containsType(u.Types(), t)` for
            // each `t` and named union `u`, until one contains `t`.
            // PERF: unionsort1. The keys of each named union's types are read
            // once, when it is first searched, and the key of each `t` once.
            // The keyed searches make Go's comparisons (`search_keyed_types`).
            // Before, these searches made most of the union comparisons.
            let mut named_keys: Vec<Vec<(u128, TypeId)>> = vec![Vec::new(); named_unions.len()];
            for &t in &type_set {
                let key = self.union_sort_key(t);
                let mut in_named = false;
                for (i, &u) in named_unions.iter().enumerate() {
                    if named_keys[i].is_empty() {
                        named_keys[i] = self.union_sort_keys(self.ty(u).types());
                    }
                    if self.search_keyed_types(&named_keys[i], key, t).1 {
                        in_named = true;
                        break;
                    }
                }
                if !in_named {
                    reduced_types.push(t);
                }
            }
            if alias.is_none() && named_unions.len() == 1 && reduced_types.is_empty() {
                return named_unions[0];
            }
            // We create a denormalized origin type only when the union was created from one or more named unions
            // (unions with alias symbols or origins) and when there is no overlap between those named unions.
            let mut named_types_count = 0;
            for &u in &named_unions {
                named_types_count += self.ty(u).types().len();
            }
            if named_types_count + reduced_types.len() == type_set.len() {
                for &t in &named_unions {
                    let (inserted, _) = self.insert_type(&reduced_types, t);
                    reduced_types = inserted;
                }
                origin = self.new_union_type(ObjectFlags::NONE, &reduced_types);
            }
        }
        let object_flags = (if includes.intersects(TypeFlags::NOT_PRIMITIVE_UNION) {
            ObjectFlags::NONE
        } else {
            ObjectFlags::PRIMITIVE_UNION
        }) | (if includes.intersects(TypeFlags::INTERSECTION) {
            ObjectFlags::CONTAINS_INTERSECTIONS
        } else {
            ObjectFlags::NONE
        });
        self.get_union_type_from_sorted_list(&type_set, object_flags, alias, origin)
    }

    // This function assumes the constituent type list is sorted and deduplicated.
    // Go: checker/checker.go:26337 getUnionTypeFromSortedList
    pub fn get_union_type_from_sorted_list(
        &mut self,
        types: &[TypeId],
        precomputed_object_flags: ObjectFlags,
        alias: Option<Rc<TypeAlias>>,
        origin: TypeId,
    ) -> TypeId {
        if types.is_empty() {
            return self.never_type;
        }
        if types.len() == 1 {
            return types[0];
        }
        let key = self.get_union_key(types, origin, alias.as_deref());
        let mut t = self.union_types.get(&key).copied().unwrap_or_default();
        if t.is_nil() {
            let propagating = self.get_propagating_flags_of_types(types, TypeFlags::NULLABLE);
            t = self.new_union_type(precomputed_object_flags | propagating, types);
            self.ty_mut(t).as_union_type_mut().origin = origin;
            self.ty_mut(t).alias = alias;
            if types.len() == 2
                && self
                    .ty(types[0])
                    .flags
                    .intersects(TypeFlags::BOOLEAN_LITERAL)
                && self
                    .ty(types[1])
                    .flags
                    .intersects(TypeFlags::BOOLEAN_LITERAL)
            {
                self.ty_mut(t).flags |= TypeFlags::BOOLEAN;
            }
            self.union_types.insert(key, t);
        }
        t
    }

    // Go: checker/checker.go:26358 UnionTypes
    // PORT: Go returns `iter.Seq[*Type]` over the map values; this returns
    // them as a `Vec` (map order, like Go).
    pub fn union_types(&self) -> Vec<TypeId> {
        self.union_types.values().copied().collect()
    }

    // Go: checker/checker.go:26362 addTypesToUnion
    pub fn add_types_to_union(&mut self, source_types: &[TypeId]) -> (TypeSet, TypeFlags) {
        let mut types = TypeSet::with_capacity(source_types.len());
        let mut includes = TypeFlags::NONE;
        // PORT: Go closure `addType`; it reads the checker and grows `types` and `includes`.
        fn add_type(c: &Checker, types: &mut TypeSet, includes: &mut TypeFlags, t: TypeId) {
            let flags = c.ty(t).flags;
            let object_flags = c.ty(t).object_flags;
            // We ignore 'never' types in unions
            if flags.intersects(TypeFlags::NEVER) {
                return;
            }
            *includes |= flags & TypeFlags::INCLUDES_MASK;
            if flags.intersects(TypeFlags::INSTANTIABLE) {
                *includes |= TypeFlags::INCLUDES_INSTANTIABLE;
            }
            if flags.intersects(TypeFlags::INTERSECTION)
                && object_flags.intersects(ObjectFlags::IS_CONSTRAINED_TYPE_VARIABLE)
            {
                *includes |= TypeFlags::INCLUDES_CONSTRAINED_TYPE_VARIABLE;
            }
            if t == c.wildcard_type {
                *includes |= TypeFlags::INCLUDES_WILDCARD;
            }
            if c.is_error_type(t) {
                *includes |= TypeFlags::INCLUDES_ERROR;
            }
            if !c.strict_null_checks && flags.intersects(TypeFlags::NULLABLE) {
                if !object_flags.intersects(ObjectFlags::CONTAINS_WIDENING_TYPE) {
                    *includes |= TypeFlags::INCLUDES_NON_WIDENING_TYPE;
                }
                return;
            }
            types.push(t);
        }
        let mut last_type = TypeId::NIL;
        for &t in source_types {
            if t != last_type {
                if self.ty(t).flags.intersects(TypeFlags::UNION) {
                    let ty = self.ty(t);
                    let u = ty.as_union_type();
                    if ty.alias.is_some() || u.origin.is_some() {
                        includes |= TypeFlags::UNION;
                    }
                    for &s in u.union_or_intersection.types.iter() {
                        add_type(self, &mut types, &mut includes, s);
                    }
                } else {
                    add_type(self, &mut types, &mut includes, t);
                }
                last_type = t;
            }
        }
        // SUBMILLI INTERVENTION (O-130): the members gathered are charged
        // within a charged loop analysis (`charge_gathered_members`, row
        // `loop-incomplete-narrowing`), a union found in the cache too;
        // Go: checker/checker.go:addTypesToUnion
        self.charge_gathered_members(types.len());
        // PORT: and are compared as they are sorted (`checker::work`, D-2112).
        self.spend(types.len());
        if types.len() >= 2 {
            // Sort and deduplicate types
            // Go: checker/checker.go:26410 slices.SortStableFunc(types, CompareTypes)
            self.sort_union_types(&mut types);
            types.dedup();
        }
        (types, includes)
    }

    // Go: checker/checker.go:26424 addNamedUnions
    pub fn add_named_unions(&self, named_unions: Vec<TypeId>, types: &[TypeId]) -> Vec<TypeId> {
        let mut named_unions = named_unions;
        for &t in types {
            let ty = self.ty(t);
            if ty.flags.intersects(TypeFlags::UNION) {
                let origin = ty.as_union_type().origin;
                let origin_is_union =
                    origin.is_some() && self.ty(origin).flags.intersects(TypeFlags::UNION);
                if ty.alias.is_some() || origin.is_some() && !origin_is_union {
                    if !named_unions.contains(&t) {
                        named_unions.push(t);
                    }
                } else if origin.is_some() && origin_is_union {
                    named_unions = self.add_named_unions(named_unions, self.ty(origin).types());
                }
            }
        }
        named_unions
    }

    // Go: checker/checker.go:26438 removeRedundantLiteralTypes
    // PORT: Go returns the filtered slice; Rust filters `types` in place.
    pub fn remove_redundant_literal_types(
        &mut self,
        types: &mut TypeSet,
        includes: TypeFlags,
        reduce_void_undefined: bool,
    ) {
        let mut i = types.len();
        while i > 0 {
            i -= 1;
            let t = types[i];
            let flags = self.ty(t).flags;
            let remove = flags.intersects(
                TypeFlags::STRING_LITERAL | TypeFlags::TEMPLATE_LITERAL | TypeFlags::STRING_MAPPING,
            ) && includes.intersects(TypeFlags::STRING)
                || flags.intersects(TypeFlags::NUMBER_LITERAL)
                    && includes.intersects(TypeFlags::NUMBER)
                || flags.intersects(TypeFlags::BIG_INT_LITERAL)
                    && includes.intersects(TypeFlags::BIG_INT)
                || flags.intersects(TypeFlags::UNIQUE_ES_SYMBOL)
                    && includes.intersects(TypeFlags::ES_SYMBOL)
                || reduce_void_undefined
                    && flags.intersects(TypeFlags::UNDEFINED)
                    && includes.intersects(TypeFlags::VOID)
                || self.is_fresh_literal_type(t)
                    && self.contains_type(types, self.ty(t).as_literal_type().regular_type);
            if remove {
                types.remove(i);
            }
        }
    }

    // Go: checker/checker.go:26457 removeStringLiteralsMatchedByTemplateLiterals
    // PORT: Go returns the filtered slice; Rust filters `types` in place.
    // PERF (sortmisc1): Go calls `isTypeMatchedByTemplateLiteralOrStringMapping`
    // for each template until one matches. For a template literal, that call
    // first tests the start and end texts (Go `inferFromLiteralPartsToTemplateLiteral`)
    // and returns false with no other effect when they do not match, which
    // is almost every pair. So the end texts of all templates are read once
    // (`TemplateLiteralEnds`), each string literal is tested against them,
    // and only the templates that pass (and string mappings) get Go's call,
    // in Go's order. The calls with an effect and their order are Go's.
    pub fn remove_string_literals_matched_by_template_literals(&mut self, types: &mut TypeSet) {
        let templates: Vec<TypeId> = types
            .iter()
            .copied()
            .filter(|&t| self.is_pattern_literal_type(t))
            .collect();
        if !templates.is_empty() {
            let ends = TemplateLiteralEnds::new(self, &templates);
            let mut candidates: SmallVec<[TypeId; 4]> = SmallVec::new();
            let mut i = types.len();
            while i > 0 {
                i -= 1;
                let t = types[i];
                if !self.ty(t).flags.intersects(TypeFlags::STRING_LITERAL) {
                    continue;
                }
                candidates.clear();
                self.template_candidates_of_string_literal(t, &templates, &ends, &mut candidates);
                if candidates.iter().any(|&template| {
                    self.is_type_matched_by_template_literal_or_string_mapping(t, template)
                }) {
                    types.remove(i);
                }
            }
        }
    }

    // Go: checker/checker.go:26474 isTypeMatchedByTemplateLiteralOrStringMapping
    pub fn is_type_matched_by_template_literal_or_string_mapping(
        &mut self,
        t: TypeId,
        template: TypeId,
    ) -> bool {
        if self
            .ty(template)
            .flags
            .intersects(TypeFlags::TEMPLATE_LITERAL)
        {
            // PERF (chkmid1): most pairs fail the start and end text test,
            // so it runs before the template and the comparer are cloned.
            if self.ty(t).flags.intersects(TypeFlags::STRING_LITERAL)
                && self.string_literal_misses_template_literal_ends(t, template)
            {
                return false;
            }
            let template_literal = self.ty(template).as_template_literal_type().clone();
            let comparer = self.compare_types_assignable.clone();
            return self.is_type_matched_by_template_literal_type(
                t,
                &template_literal,
                &mut |c: &mut Checker, s: TypeId, t: TypeId, r: bool| comparer(c, s, t, r),
            );
        }
        self.is_member_of_string_mapping(t, template)
    }

    // Go: checker/checker.go:26481 removeConstrainedTypeVariables
    // PORT: Go returns the new slice; Rust changes `types` in place.
    pub fn remove_constrained_type_variables(&mut self, types: &mut TypeSet) {
        let mut type_variables: Vec<TypeId> = Vec::new();
        // First collect a list of the type variables occurring in constraining intersections.
        for &t in types.iter() {
            if let Some((variable, _)) = self.constrained_type_variable_parts(t) {
                if !type_variables.contains(&variable) {
                    type_variables.push(variable);
                }
            }
        }
        // For each type variable, check if the constraining intersections for that type variable fully
        // cover the constraint of the type variable; if so, remove the constraining intersections and
        // substitute the type variable.
        for type_variable in type_variables {
            let mut primitives: Vec<TypeId> = Vec::new();
            // First collect the primitive types from the constraining intersections.
            for &t in types.iter() {
                if let Some((variable, primitive)) = self.constrained_type_variable_parts(t) {
                    if variable == type_variable {
                        (primitives, _) = self.insert_type(&primitives, primitive);
                    }
                }
            }
            // If every constituent in the type variable's constraint is covered by an intersection of the type
            // variable and that constituent, remove those intersections and substitute the type variable.
            let constraint = self.get_base_constraint_of_type(type_variable);
            let covered = {
                let primitives = &primitives;
                self.every_type(constraint, &mut |c: &mut Checker, t: TypeId| {
                    c.contains_type(primitives, t)
                })
            };
            if covered {
                let mut i = types.len();
                while i > 0 {
                    i -= 1;
                    let t = types[i];
                    if let Some((variable, primitive)) = self.constrained_type_variable_parts(t) {
                        if variable == type_variable && self.contains_type(&primitives, primitive) {
                            types.remove(i);
                        }
                    }
                }
                // Go `insertType(types, typeVariable)`, in place.
                let (index, found) = self.search_union_types(types, type_variable);
                if !found {
                    types.insert(index, type_variable);
                }
            }
        }
    }

    // PORT: shared helper for the three identical blocks in Go
    // removeConstrainedTypeVariables. For an intersection flagged
    // IsConstrainedTypeVariable it returns (types[index], types[1-index]),
    // where index is 0 when types[0] is a type variable and 1 otherwise.
    fn constrained_type_variable_parts(&self, t: TypeId) -> Option<(TypeId, TypeId)> {
        let ty = self.ty(t);
        if ty.flags.intersects(TypeFlags::INTERSECTION)
            && ty
                .object_flags
                .intersects(ObjectFlags::IS_CONSTRAINED_TYPE_VARIABLE)
        {
            let members = &ty.as_intersection_type().union_or_intersection.types;
            let index = if !self
                .ty(members[0])
                .flags
                .intersects(TypeFlags::TYPE_VARIABLE)
            {
                1
            } else {
                0
            };
            return Some((members[index], members[1 - index]));
        }
        None
    }

    // Go: checker/checker.go:26534 removeSubtypes
    // PORT: Go returns the reduced slice, or nil when the union is too
    // complex. Rust reduces `types` in place and returns false for nil.
    pub fn remove_subtypes(&mut self, types: &mut TypeSet, has_object_types: bool) -> bool {
        // [] and [T] immediately reduce to [] and [T] respectively
        if types.len() < 2 {
            return true;
        }
        let key = self.get_type_list_key(types);
        if let Some(cached) = self.subtype_reduction_cache.get(&key) {
            types.clear();
            types.extend_from_slice(cached);
            return true;
        }
        // We assume that redundant primitive types have already been removed from the types array and that there
        // are no any and unknown types in the array. Thus, the only possible supertypes for primitive types are empty
        // object types, and if none of those are present we can exclude primitive types from the subtype check.
        let mut has_empty_object = false;
        if has_object_types {
            for &t in types.iter() {
                if self.ty(t).flags.intersects(TypeFlags::OBJECT) && !self.is_generic_mapped_type(t)
                {
                    self.resolve_structured_type_members(t);
                    if self.is_empty_resolved_type(t) {
                        has_empty_object = true;
                        break;
                    }
                }
            }
        }
        let length = types.len();
        let mut i = length;
        let mut count: usize = 0;
        while i > 0 {
            i -= 1;
            let source = types[i];
            let source_flags = self.ty(source).flags;
            if has_empty_object || source_flags.intersects(TypeFlags::STRUCTURED_OR_INSTANTIABLE) {
                // A type parameter with a union constraint may be a subtype of some union, but not a subtype of the
                // individual constituents of that union. For example, `T extends A | B` is a subtype of `A | B`, but not
                // a subtype of just `A` or just `B`. When we encounter such a type parameter, we therefore check if the
                // type parameter is a subtype of a union of all the other types.
                if source_flags.intersects(TypeFlags::TYPE_PARAMETER) {
                    let base = self.get_base_constraint_or_type(source);
                    if self.ty(base).flags.intersects(TypeFlags::UNION) {
                        let never = self.never_type;
                        let others: Vec<TypeId> = types
                            .iter()
                            .map(|&t| if t == source { never } else { t })
                            .collect();
                        let others_union = self.get_union_type(&others);
                        let relation = self.strict_subtype_relation.clone();
                        if self.is_type_related_to(source, others_union, &relation) {
                            types.remove(i);
                        }
                        continue;
                    }
                }
                // Find the first property with a unit type, if any. When constituents have a property by the same name
                // but of a different unit type, we can quickly disqualify them from subtype checks. This helps subtype
                // reduction of large discriminated union types.
                let mut key_property = SymbolId::NIL;
                let mut key_property_type = TypeId::NIL;
                if source_flags.intersects(
                    TypeFlags::OBJECT
                        | TypeFlags::INTERSECTION
                        | TypeFlags::INSTANTIABLE_NON_PRIMITIVE,
                ) {
                    for p in self.get_properties_of_type(source) {
                        let prop_type = self.get_type_of_symbol(p);
                        if self.is_unit_type(prop_type) {
                            key_property = p;
                            break;
                        }
                    }
                }
                if key_property.is_some() {
                    let prop_type = self.get_type_of_symbol(key_property);
                    key_property_type = self.get_regular_type_of_literal_type(prop_type);
                }
                // PORT: Go ranges over the slice captured at loop start and
                // breaks right after a delete, so indexing the live Vec matches.
                let mut j = 0;
                while j < types.len() {
                    let target = types[j];
                    j += 1;
                    if source != target {
                        if count == 100000 {
                            // After 100000 subtype checks we estimate the remaining amount of work by assuming the
                            // same ratio of checks per element. If the estimated number of remaining type checks is
                            // greater than 1M we deem the union type too complex to represent. This for example
                            // caps union types at 1000 unique object types.
                            let estimated_count = (count / (length - i)) * length;
                            if estimated_count > 1000000 {
                                let node = self.current_node;
                                self.error(node, diag::Expression_produces_a_union_type_that_is_too_complex_to_represent, args![]);
                                return false;
                            }
                        }
                        count += 1;
                        if key_property.is_some()
                            && self.ty(target).flags.intersects(
                                TypeFlags::OBJECT
                                    | TypeFlags::INTERSECTION
                                    | TypeFlags::INSTANTIABLE_NON_PRIMITIVE,
                            )
                        {
                            let name = self.sym(key_property).name.clone();
                            let t = self.get_type_of_property_of_type(target, &name);
                            if t.is_some()
                                && self.is_unit_type(t)
                                && self.get_regular_type_of_literal_type(t) != key_property_type
                            {
                                continue;
                            }
                        }
                        if (source == self.empty_object_type
                            || source == self.unknown_empty_object_type)
                            && self.ty(target).symbol.is_some()
                            && self.is_empty_anonymous_object_type(target)
                        {
                            continue;
                        }
                        let relation = self.strict_subtype_relation.clone();
                        // SUBMILLI INTERVENTION (O-30): in `submilli` mode a
                        // class that the global scope renders as an interface
                        // beside a value of its name is a class here too
                        // (`is_kept_beside_classes`), and so is the value's
                        // constructor, so the reduction keeps `TypeError`
                        // beside `RangeError`; Go:
                        // checker/checker.go:removeSubtypes
                        if self.is_type_related_to(source, target, &relation)
                            && (!self.is_kept_beside_classes(source)
                                || !self.is_kept_beside_classes(target)
                                || self.is_type_derived_from(source, target))
                        {
                            types.remove(i);
                            break;
                        }
                    }
                }
            }
        }
        self.subtype_reduction_cache.insert(key, types.to_vec());
        true
    }

    // Go: checker/checker.go:27053 getConstituentCount
    pub fn get_constituent_count(&self, t: TypeId) -> i32 {
        let ty = self.ty(t);
        if !ty.flags.intersects(TypeFlags::UNION_OR_INTERSECTION) || ty.alias.is_some() {
            return 1;
        }
        if ty.flags.intersects(TypeFlags::UNION) && ty.as_union_type().origin.is_some() {
            return self.get_constituent_count(ty.as_union_type().origin);
        }
        self.get_constituent_count_of_types(ty.types())
    }

    // Go: checker/checker.go:27063 getConstituentCountOfTypes
    pub fn get_constituent_count_of_types(&self, types: &[TypeId]) -> i32 {
        let mut n = 0;
        for &t in types {
            n += self.get_constituent_count(t);
        }
        n
    }

    // Go: checker/checker.go:27071 filterTypes
    // PORT: Go writes into the caller's slice, so the parameter is `&mut [TypeId]`.
    pub fn filter_types(
        &mut self,
        types: &mut [TypeId],
        predicate: &mut dyn FnMut(&mut Checker, TypeId) -> bool,
    ) {
        for i in 0..types.len() {
            types[i] = self.filter_type(types[i], &mut *predicate);
        }
    }

    // Go: checker/checker.go:27077 IsEmptyAnonymousObjectType
    pub fn is_empty_anonymous_object_type(&mut self, t: TypeId) -> bool {
        let object_flags = self.ty(t).object_flags;
        let symbol = self.ty(t).symbol;
        object_flags.intersects(ObjectFlags::ANONYMOUS)
            && (object_flags.intersects(ObjectFlags::MEMBERS_RESOLVED)
                && self.is_empty_resolved_type(t)
                || symbol.is_some()
                    && self.sym(symbol).flags.intersects(SymbolFlags::TYPE_LITERAL)
                    && {
                        let members = self.get_members_of_symbol(symbol);
                        self.symbols.len(members) == 0
                    })
    }

    // Go: checker/checker.go:27082 isEmptyResolvedType
    // PORT: Go takes the `*StructuredType` of a type. Every Go caller passes
    // `t.AsStructuredType()` or `resolveStructuredTypeMembers(t)` (which is
    // `t.AsStructuredType()` after resolving), so this takes the type `t` and
    // reads its `StructuredType`. Callers resolve members first as Go does.
    pub fn is_empty_resolved_type(&self, t: TypeId) -> bool {
        let s = self.ty(t).as_structured_type();
        t != self.any_function_type
            && s.properties.is_empty()
            && s.signatures().is_empty()
            && s.index_infos().is_empty()
    }

    // Go: checker/checker.go:27086 isEmptyObjectType
    pub fn is_empty_object_type(&mut self, t: TypeId) -> bool {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::OBJECT) {
            if self.is_generic_mapped_type(t) {
                return false;
            }
            self.resolve_structured_type_members(t);
            return self.is_empty_resolved_type(t);
        }
        if flags.intersects(TypeFlags::NON_PRIMITIVE) {
            return true;
        }
        if flags.intersects(TypeFlags::UNION) {
            let types = self.ty(t).types_list();
            for u in types {
                if self.is_empty_object_type(u) {
                    return true;
                }
            }
            return false;
        }
        if flags.intersects(TypeFlags::INTERSECTION) {
            for i in 0..self.ty(t).types().len() {
                let u = self.type_at(t, i);
                if !self.is_empty_object_type(u) {
                    return false;
                }
            }
            return true;
        }
        false
    }

    // Go: checker/checker.go:27100 isPatternLiteralPlaceholderType
    pub fn is_pattern_literal_placeholder_type(&self, t: TypeId) -> bool {
        if self.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
            // Return true if the intersection consists of one or more placeholders and zero or
            // more object type tags.
            let mut seen_placeholder = false;
            for &s in self.ty(t).types() {
                if self
                    .ty(s)
                    .flags
                    .intersects(TypeFlags::LITERAL | TypeFlags::NULLABLE)
                    || self.is_pattern_literal_placeholder_type(s)
                {
                    seen_placeholder = true;
                } else if !self.ty(s).flags.intersects(TypeFlags::OBJECT) {
                    return false;
                }
            }
            return seen_placeholder;
        }
        self.ty(t)
            .flags
            .intersects(TypeFlags::ANY | TypeFlags::STRING | TypeFlags::NUMBER | TypeFlags::BIG_INT)
            || self.is_pattern_literal_type(t)
    }

    // Go: checker/checker.go:27117 isPatternLiteralType
    pub fn is_pattern_literal_type(&self, t: TypeId) -> bool {
        // A pattern literal type is a template literal or a string mapping type that contains only
        // non-generic pattern literal placeholders.
        let flags = self.ty(t).flags;
        flags.intersects(TypeFlags::TEMPLATE_LITERAL)
            && self
                .ty(t)
                .as_template_literal_type()
                .types
                .iter()
                .all(|&u| self.is_pattern_literal_placeholder_type(u))
            || flags.intersects(TypeFlags::STRING_MAPPING)
                && self.is_pattern_literal_placeholder_type(self.ty(t).target())
    }

    // Go: checker/checker.go:27124 isGenericStringLikeType
    pub fn is_generic_string_like_type(&self, t: TypeId) -> bool {
        self.ty(t)
            .flags
            .intersects(TypeFlags::TEMPLATE_LITERAL | TypeFlags::STRING_MAPPING)
            && !self.is_pattern_literal_type(t)
    }

    // Go: checker/checker.go:27128 forEachType
    pub fn for_each_type(&mut self, t: TypeId, f: &mut dyn FnMut(&mut Checker, TypeId)) {
        if self.ty(t).flags.intersects(TypeFlags::UNION) {
            // SUBMILLI INTERVENTION (O-130): the members visited, charged
            // within a charged analysis (`charge_member_tests`); Go:
            // forEachType.
            let members = self.ty(t).types().len();
            self.charge_member_tests(members);
            for i in 0..self.ty(t).types().len() {
                let u = self.type_at(t, i);
                f(self, u);
            }
        } else {
            f(self, t);
        }
    }

    // Go: checker/checker.go:27138 someType
    pub fn some_type(
        &mut self,
        t: TypeId,
        f: &mut dyn FnMut(&mut Checker, TypeId) -> bool,
    ) -> bool {
        if self.ty(t).flags.intersects(TypeFlags::UNION) {
            for i in 0..self.ty(t).types().len() {
                // PORT: the members read (D-2112).
                self.spend(1);
                // SUBMILLI INTERVENTION (O-130): each member visited,
                // charged within a charged analysis
                // (`charge_member_tests`); Go: someType.
                self.charge_member_tests(1);
                let u = self.type_at(t, i);
                if f(self, u) {
                    return true;
                }
            }
            return false;
        }
        f(self, t)
    }

    // Go: checker/checker.go:27145 everyType
    pub fn every_type(
        &mut self,
        t: TypeId,
        f: &mut dyn FnMut(&mut Checker, TypeId) -> bool,
    ) -> bool {
        if self.ty(t).flags.intersects(TypeFlags::UNION) {
            for i in 0..self.ty(t).types().len() {
                // SUBMILLI INTERVENTION (O-130): each member visited,
                // charged within a charged analysis
                // (`charge_member_tests`); Go: everyType.
                self.charge_member_tests(1);
                let u = self.type_at(t, i);
                if !f(self, u) {
                    return false;
                }
            }
            return true;
        }
        f(self, t)
    }

    // Go: checker/checker.go:27152 everyContainedType
    pub fn every_contained_type(
        &mut self,
        t: TypeId,
        f: &mut dyn FnMut(&mut Checker, TypeId) -> bool,
    ) -> bool {
        if self
            .ty(t)
            .flags
            .intersects(TypeFlags::UNION_OR_INTERSECTION)
        {
            for i in 0..self.ty(t).types().len() {
                // SUBMILLI INTERVENTION (O-130): each member visited,
                // charged within a charged analysis
                // (`charge_member_tests`); Go: everyContainedType.
                self.charge_member_tests(1);
                let u = self.type_at(t, i);
                if !f(self, u) {
                    return false;
                }
            }
            return true;
        }
        f(self, t)
    }

    // Go: checker/checker.go:27159 filterType
    pub fn filter_type(
        &mut self,
        t: TypeId,
        f: &mut dyn FnMut(&mut Checker, TypeId) -> bool,
    ) -> TypeId {
        if self.ty(t).flags.intersects(TypeFlags::UNION) {
            // PORT: Go `core.Same(types, core.Filter(types, f))` is true exactly
            // when nothing was filtered out. The filtered list is built only
            // once the first type is dropped, so a type that keeps every
            // constituent costs no copy.
            let types_len = self.ty(t).types().len();
            // SUBMILLI INTERVENTION (O-130): the members filtered, charged
            // within a charged analysis (`charge_member_visits`); Go:
            // filterType.
            self.charge_member_visits(types_len);
            // PORT: the program is out of work (`checker::work`, D-2112).
            self.spend(types_len.saturating_mul(MEMBER_STEPS));
            if self.out_of_work() {
                return t;
            }
            let mut filtered: Option<Vec<TypeId>> = None;
            for i in 0..types_len {
                let u = self.type_at(t, i);
                let keep = f(self, u);
                if let Some(list) = &mut filtered {
                    if keep {
                        list.push(u);
                    }
                } else if !keep {
                    let mut list = Vec::with_capacity(types_len - 1);
                    list.extend_from_slice(&self.ty(t).types()[..i]);
                    filtered = Some(list);
                }
            }
            let Some(filtered) = filtered else {
                return t;
            };
            let origin = self.ty(t).as_union_type().origin;
            let mut new_origin = TypeId::NIL;
            if origin.is_some() && self.ty(origin).flags.intersects(TypeFlags::UNION) {
                // If the origin type is a (denormalized) union type, filter its non-union constituents. If that ends
                // up removing a smaller number of types than in the normalized constituent set (meaning some of the
                // filtered types are within nested unions in the origin), then we can't construct a new origin type.
                // Otherwise, if we have exactly one type left in the origin set, return that as the filtered type.
                // Otherwise, construct a new filtered origin type.
                let origin_types = self.ty(origin).types_list();
                let mut origin_filtered: Vec<TypeId> = Vec::with_capacity(origin_types.len());
                for &u in &origin_types {
                    if self.ty(u).flags.intersects(TypeFlags::UNION) || f(self, u) {
                        origin_filtered.push(u);
                    }
                }
                if origin_types.len() - origin_filtered.len() == types_len - filtered.len() {
                    if origin_filtered.len() == 1 {
                        return origin_filtered[0];
                    }
                    new_origin = self.new_union_type(ObjectFlags::NONE, &origin_filtered);
                }
            }
            // filtering could remove intersections so `ContainsIntersections` might be forwarded "incorrectly"
            // it is purely an optimization hint so there is no harm in accidentally forwarding it
            let object_flags = self.ty(t).object_flags
                & (ObjectFlags::PRIMITIVE_UNION | ObjectFlags::CONTAINS_INTERSECTIONS);
            return self.get_union_type_from_sorted_list(
                &filtered,
                object_flags,
                None, /*alias*/
                new_origin,
            );
        }
        if self.ty(t).flags.intersects(TypeFlags::NEVER) || f(self, t) {
            return t;
        }
        self.never_type
    }

    // Go: checker/checker.go:27195 removeType
    pub fn remove_type(&mut self, t: TypeId, target_type: TypeId) -> TypeId {
        if !self.ty(t).flags.intersects(TypeFlags::UNION) {
            if t == target_type {
                return self.never_type;
            }
            return t;
        }
        let origin = self.ty(t).as_union_type().origin;
        if origin.is_some()
            && self.ty(origin).flags.intersects(TypeFlags::UNION)
            && self.contains_type(self.ty(origin).types(), target_type)
        {
            return self.filter_type(t, &mut |_c: &mut Checker, t: TypeId| t != target_type);
        }
        let types = self.ty(t).types();
        if let (i, true) = self.search_union_types(types, target_type) {
            if types.len() == 2 {
                return types[1 - i];
            }
            // Remove the target type from the slice.
            // PORT: Go borrows a temporary type set here. A stack `TypeSet`
            // measured slower than this `Vec` on most perf cells (typeset1).
            let mut filtered = Vec::with_capacity(types.len() - 1);
            filtered.extend_from_slice(&types[..i]);
            filtered.extend_from_slice(&types[i + 1..]);
            let object_flags = self.ty(t).object_flags
                & (ObjectFlags::PRIMITIVE_UNION | ObjectFlags::CONTAINS_INTERSECTIONS);
            return self.get_union_type_from_sorted_list(
                &filtered,
                object_flags,
                None,        /*alias*/
                TypeId::NIL, /*origin*/
            );
        }
        t
    }

    // Go: checker/checker.go:27221 containsType
    pub fn contains_type(&self, types: &[TypeId], t: TypeId) -> bool {
        self.search_union_types(types, t).1
    }

    // Go: checker/checker.go:27226 insertType
    // PORT: Go returns the (possibly grown) slice; Rust returns a new Vec.
    pub fn insert_type(&self, types: &[TypeId], t: TypeId) -> (Vec<TypeId>, bool) {
        match self.search_union_types(types, t) {
            (i, false) => {
                let mut result = types.to_vec();
                result.insert(i, t);
                (result, true)
            }
            (_, true) => (types.to_vec(), false),
        }
    }

    // Go: checker/checker.go:27233 countTypes
    pub fn count_types(&self, t: TypeId) -> i32 {
        let ty = self.ty(t);
        if ty.flags.intersects(TypeFlags::UNION) {
            return ty.types().len() as i32;
        }
        if ty.flags.intersects(TypeFlags::NEVER) {
            return 0;
        }
        1
    }

    // Go: checker/checker.go:27243 isErrorType
    pub fn is_error_type(&self, t: TypeId) -> bool {
        // The only 'any' types that have alias symbols are those manufactured by getTypeFromTypeAliasReference for
        // a reference to an unresolved symbol. We want those to behave like the errorType.
        t == self.error_type
            || self.ty(t).flags.intersects(TypeFlags::ANY) && self.ty(t).alias.is_some()
    }
}

// Go: checker/checker.go:27249 compareTypeIds
pub fn compare_type_ids(t1: TypeId, t2: TypeId) -> i32 {
    t1.index() as i32 - t2.index() as i32
}

impl<'a> Checker<'a> {
    // Go: checker/checker.go:28408 isUnknownLikeUnionType
    pub fn is_unknown_like_union_type(&mut self, t: TypeId) -> bool {
        if self.strict_null_checks && self.ty(t).flags.intersects(TypeFlags::UNION) {
            if !self
                .ty(t)
                .object_flags
                .intersects(ObjectFlags::IS_UNKNOWN_LIKE_UNION_COMPUTED)
            {
                self.ty_mut(t).object_flags |= ObjectFlags::IS_UNKNOWN_LIKE_UNION_COMPUTED;
                let count = self.ty(t).types().len();
                if count >= 3
                    && self
                        .ty(self.type_at(t, 0))
                        .flags
                        .intersects(TypeFlags::UNDEFINED)
                    && self
                        .ty(self.type_at(t, 1))
                        .flags
                        .intersects(TypeFlags::NULL)
                    && (0..count).any(|i| self.is_empty_anonymous_object_type(self.type_at(t, i)))
                {
                    self.ty_mut(t).object_flags |= ObjectFlags::IS_UNKNOWN_LIKE_UNION;
                }
            }
            return self
                .ty(t)
                .object_flags
                .intersects(ObjectFlags::IS_UNKNOWN_LIKE_UNION);
        }
        false
    }

    // Return true the given type is a primitive union type where no two literal type constituents are
    // comparable. Specifically, that means (a) the union doesn't contain literals from different enum
    // types, and (b) the union doesn't contain both enum literals and string or number literals.
    // Go: checker/checker.go:28425 isUniformUnionType
    pub fn is_uniform_union_type(&mut self, t: TypeId) -> bool {
        if self
            .ty(t)
            .object_flags
            .intersects(ObjectFlags::PRIMITIVE_UNION)
        {
            if !self
                .ty(t)
                .object_flags
                .intersects(ObjectFlags::IS_UNIFORM_ENUM_COMPUTED)
            {
                let types = self.ty(t).types_list();
                let uniform = if self.compute_is_uniform_union_type(&types) {
                    ObjectFlags::IS_UNIFORM_ENUM
                } else {
                    ObjectFlags::NONE
                };
                self.ty_mut(t).object_flags |= ObjectFlags::IS_UNIFORM_ENUM_COMPUTED | uniform;
            }
            return self
                .ty(t)
                .object_flags
                .intersects(ObjectFlags::IS_UNIFORM_ENUM);
        }
        false
    }

    // Go: checker/checker.go:28435 computeIsUniformUnionType
    pub fn compute_is_uniform_union_type(&mut self, types: &[TypeId]) -> bool {
        let mut enum_symbol = SymbolId::NIL;
        let mut has_string_or_number_literal = false;
        for &t in types {
            let flags = self.ty(t).flags;
            if flags.intersects(TypeFlags::ENUM_LIKE) {
                if has_string_or_number_literal {
                    return false;
                }
                let symbol = self.ty(t).symbol;
                let parent = self.get_parent_of_symbol(symbol);
                if enum_symbol.is_nil() {
                    enum_symbol = parent;
                } else if enum_symbol != parent {
                    return false;
                }
            } else if flags.intersects(TypeFlags::STRING_OR_NUMBER_LITERAL) {
                if enum_symbol.is_some() {
                    return false;
                }
                has_string_or_number_literal = true;
            }
        }
        true
    }

    // Go: checker/checker.go:28459 containsUndefinedType
    pub fn contains_undefined_type(&self, t: TypeId) -> bool {
        let mut t = t;
        if self.ty(t).flags.intersects(TypeFlags::UNION) {
            t = self.ty(t).types()[0];
        }
        self.ty(t).flags.intersects(TypeFlags::UNDEFINED)
    }

    // Go: checker/checker.go:28466 typeHasCallOrConstructSignatures
    pub fn type_has_call_or_construct_signatures(&mut self, t: TypeId) -> bool {
        self.ty(t).flags.intersects(TypeFlags::STRUCTURED_TYPE)
            && !self
                .resolve_structured_type_members(t)
                .signatures()
                .is_empty()
    }

    // Go: checker/checker.go:28780 extractTypesOfKind
    pub fn extract_types_of_kind(&mut self, t: TypeId, kind: TypeFlags) -> TypeId {
        self.filter_type(t, &mut |c: &mut Checker, t: TypeId| {
            c.ty(t).flags.intersects(kind)
        })
    }
}
