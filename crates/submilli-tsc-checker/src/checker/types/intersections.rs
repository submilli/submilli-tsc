//! Intersection types and cross products.

use crate::checker::work::SCANNED_PER_STEP;
use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:26625 intersectTypes
    pub fn intersect_types(&mut self, type1: TypeId, type2: TypeId) -> TypeId {
        if type1.is_nil() {
            return type2;
        }
        if type2.is_nil() {
            return type1;
        }
        self.get_intersection_type(&[type1, type2])
    }

    // We normalize combinations of intersection and union types based on the distributive property of the '&'
    // operator. Specifically, because X & (A | B) is equivalent to X & A | X & B, we can transform intersection
    // types with union type constituents into equivalent union types with intersection type constituents and
    // effectively ensure that union types are always at the top level in type representations.
    //
    // We do not perform structural deduplication on intersection types. Intersection types are created only by the &
    // type operator and we can't reduce those because we want to support recursive intersection types. For example,
    // a type alias of the form "type List<T> = T & { next: List<T> }" cannot be reduced during its declaration.
    // Also, unlike union types, the order of the constituent types is preserved in order that overload resolution
    // for intersections of types with signatures can be deterministic.
    // Go: checker/checker.go:26653 getIntersectionType
    pub fn get_intersection_type(&mut self, types: &[TypeId]) -> TypeId {
        self.get_intersection_type_ex(types, IntersectionFlags::NONE, None /*alias*/)
    }

    // Go: checker/checker.go:26657 getIntersectionTypeEx
    // PORT: Go `orderedSet[*Type]` is a stack `TypeSet` here. It keeps
    // insertion order, and `contains` and `push` are Go `contains` and `add`
    // (checker/utilities.go:963, :971). Go `add` appends with no duplicate
    // test: each caller tests `contains` or a flag first
    // (addTypeToIntersection, checker.go:26882 and :26865). Intersections
    // are small, so a linear `contains` is cheaper than a hash set. The
    // reductions below change the set in place, and `new_intersection_type`
    // copies it only when it creates the type.
    pub fn get_intersection_type_ex(
        &mut self,
        types: &[TypeId],
        flags: IntersectionFlags,
        alias: Option<Rc<TypeAlias>>,
    ) -> TypeId {
        // PORT: the program is out of work (`checker::work`, D-2112): what
        // filters the members below keeps each of them then.
        if self.out_of_work() {
            return self.error_type;
        }
        let mut type_set = TypeSet::with_capacity(types.len());
        let includes = self.add_types_to_intersection(&mut type_set, TypeFlags::NONE, types);
        let mut object_flags = ObjectFlags::NONE;
        // An intersection type is considered empty if it contains
        // the type never, or
        // more than one unit type or,
        // an object type and a nullable type (null or undefined), or
        // a string-like type and a type known to be non-string-like, or
        // a number-like type and a type known to be non-number-like, or
        // a symbol-like type and a type known to be non-symbol-like, or
        // a void-like type and a type known to be non-void-like, or
        // a non-primitive type and a type known to be primitive.
        if includes.intersects(TypeFlags::NEVER) {
            if type_set.contains(&self.silent_never_type) {
                return self.silent_never_type;
            }
            return self.never_type;
        }
        if self.includes_disjoint_domains(includes) {
            return self.never_type;
        }
        if includes.intersects(TypeFlags::TEMPLATE_LITERAL | TypeFlags::STRING_MAPPING)
            && includes.intersects(TypeFlags::STRING_LITERAL)
        {
            let is_empty_set = self.extract_redundant_template_literals(&mut type_set);
            if is_empty_set {
                return self.never_type;
            }
        }
        if includes.intersects(TypeFlags::ANY) {
            if includes.intersects(TypeFlags::INCLUDES_WILDCARD) {
                return self.wildcard_type;
            }
            if includes.intersects(TypeFlags::INCLUDES_ERROR) {
                return self.error_type;
            }
            return self.any_type;
        }
        if !self.strict_null_checks && includes.intersects(TypeFlags::NULLABLE) {
            if includes.intersects(TypeFlags::INCLUDES_EMPTY_OBJECT) {
                return self.never_type;
            }
            if includes.intersects(TypeFlags::UNDEFINED) {
                return self.undefined_type;
            }
            return self.null_type;
        }
        if includes.intersects(TypeFlags::STRING)
            && includes.intersects(
                TypeFlags::STRING_LITERAL | TypeFlags::TEMPLATE_LITERAL | TypeFlags::STRING_MAPPING,
            )
            || includes.intersects(TypeFlags::NUMBER)
                && includes.intersects(TypeFlags::NUMBER_LITERAL)
            || includes.intersects(TypeFlags::BIG_INT)
                && includes.intersects(TypeFlags::BIG_INT_LITERAL)
            || includes.intersects(TypeFlags::ES_SYMBOL)
                && includes.intersects(TypeFlags::UNIQUE_ES_SYMBOL)
            || includes.intersects(TypeFlags::VOID) && includes.intersects(TypeFlags::UNDEFINED)
            || includes.intersects(TypeFlags::INCLUDES_EMPTY_OBJECT)
                && includes.intersects(TypeFlags::DEFINITELY_NON_NULLABLE)
        {
            if !flags.intersects(IntersectionFlags::NO_SUPERTYPE_REDUCTION) {
                self.remove_redundant_supertypes(&mut type_set, includes);
            }
        }
        if includes.intersects(TypeFlags::INCLUDES_MISSING_TYPE) {
            let undefined_type = self.undefined_type;
            // PORT: Go indexes with `slices.Index`, which panics on -1 the same way.
            let index = type_set
                .iter()
                .position(|&t| t == undefined_type)
                .expect("index out of range [-1]");
            type_set[index] = self.missing_type;
        }
        if type_set.is_empty() {
            return self.unknown_type;
        }
        if type_set.len() == 1 {
            return type_set[0];
        }
        if type_set.len() == 2 && !flags.intersects(IntersectionFlags::NO_CONSTRAINT_REDUCTION) {
            let mut type_var_index = 0;
            if !self
                .ty(type_set[0])
                .flags
                .intersects(TypeFlags::TYPE_VARIABLE)
            {
                type_var_index = 1;
            }
            let type_variable = type_set[type_var_index];
            let primitive_type = type_set[1 - type_var_index];
            if self
                .ty(type_variable)
                .flags
                .intersects(TypeFlags::TYPE_VARIABLE)
                && (self
                    .ty(primitive_type)
                    .flags
                    .intersects(TypeFlags::PRIMITIVE | TypeFlags::NON_PRIMITIVE)
                    && !self.is_generic_string_like_type(primitive_type)
                    || includes.intersects(TypeFlags::INCLUDES_EMPTY_OBJECT))
            {
                // We have an intersection T & P or P & T, where T is a type variable and P is a primitive type, the object type, or {}.
                let constraint = self.get_base_constraint_of_type(type_variable);
                // Check that T's constraint is similarly composed of primitive types, the object type, or {}.
                if constraint.is_some()
                    && self.every_type(constraint, &mut |c: &mut Checker, t: TypeId| {
                        c.is_primitive_or_object_or_empty_type(t)
                    })
                {
                    // If T's constraint is a subtype of P, simply return T. For example, given `T extends "a" | "b"`,
                    // the intersection `T & string` reduces to just T.
                    if self.is_type_strict_subtype_of(constraint, primitive_type) {
                        return type_variable;
                    }
                    if !(self.ty(constraint).flags.intersects(TypeFlags::UNION)
                        && self.some_type(constraint, &mut |c: &mut Checker, n: TypeId| {
                            c.is_type_strict_subtype_of(n, primitive_type)
                        }))
                    {
                        // No constituent of T's constraint is a subtype of P. If P is also not a subtype of T's constraint,
                        // then the constraint and P are unrelated, and the intersection reduces to never. For example, given
                        // `T extends "a" | "b"`, the intersection `T & number` reduces to never.
                        if !self.is_type_strict_subtype_of(primitive_type, constraint) {
                            return self.never_type;
                        }
                    }
                    // Some constituent of T's constraint is a subtype of P, or P is a subtype of T's constraint. Thus,
                    // the intersection further constrains the type variable. For example, given `T extends string | number`,
                    // the intersection `T & "a"` is marked as a constrained type variable. Likewise, given `T extends "a" | 1`,
                    // the intersection `T & number` is marked as a constrained type variable.
                    object_flags = ObjectFlags::IS_CONSTRAINED_TYPE_VARIABLE;
                }
            }
        }
        let key = self.get_intersection_key(&type_set, flags, alias.as_deref());
        let mut result = self
            .intersection_types
            .get(&key)
            .copied()
            .unwrap_or(TypeId::NIL);
        if result.is_nil() {
            if includes.intersects(TypeFlags::UNION) {
                let reduced = self.intersect_unions_of_primitive_types(&mut type_set);
                let every_union_with_undefined =
                    type_set.iter().all(|&t| self.is_union_with_undefined(t));
                if reduced {
                    // When the intersection creates a reduced set (which might mean that *all* union types have
                    // disappeared), we restart the operation to get a new set of combined flags. Once we have
                    // reduced we'll never reduce again, so this occurs at most once.
                    result = self.get_intersection_type_ex(&type_set, flags, alias);
                } else if every_union_with_undefined {
                    let mut contained_undefined_type = self.undefined_type;
                    let contains_missing_type = self.contains_missing_type.clone();
                    let mut some_contains_missing = false;
                    for &t in &type_set {
                        if contains_missing_type(self, t) {
                            some_contains_missing = true;
                            break;
                        }
                    }
                    if some_contains_missing {
                        contained_undefined_type = self.missing_type;
                    }
                    self.filter_types(&mut type_set, &mut |c: &mut Checker, t: TypeId| {
                        c.is_not_undefined_type(t)
                    });
                    let inner =
                        self.get_intersection_type_ex(&type_set, flags, None /*alias*/);
                    result = self.get_union_type_ex(
                        &[inner, contained_undefined_type],
                        UnionReduction::LITERAL,
                        alias,
                        TypeId::NIL, /*origin*/
                    );
                } else if type_set.iter().all(|&t| self.is_union_with_null(t)) {
                    self.filter_types(&mut type_set, &mut |c: &mut Checker, t: TypeId| {
                        c.is_not_null_type(t)
                    });
                    let inner =
                        self.get_intersection_type_ex(&type_set, flags, None /*alias*/);
                    let null_type = self.null_type;
                    result = self.get_union_type_ex(
                        &[inner, null_type],
                        UnionReduction::LITERAL,
                        alias,
                        TypeId::NIL, /*origin*/
                    );
                } else if type_set.len() >= 3 && types.len() > 2 {
                    // When we have three or more constituents, more than two inputs (to head off infinite reexpansion), some of which are unions, we employ a "divide and conquer" strategy
                    // where A & B & C & D is processed as (A & B) & (C & D). Since intersections of unions often produce far smaller
                    // unions of intersections than the full cartesian product (due to some intersections becoming `never`), this can
                    // dramatically reduce the overall work.
                    let middle = type_set.len() / 2;
                    let left = self.get_intersection_type_ex(
                        &type_set[..middle],
                        flags,
                        None, /*alias*/
                    );
                    let right = self.get_intersection_type_ex(
                        &type_set[middle..],
                        flags,
                        None, /*alias*/
                    );
                    result = self.get_intersection_type_ex(&[left, right], flags, alias);
                } else {
                    // We are attempting to construct a type of the form X & (A | B) & (C | D). Transform this into a type of
                    // the form X & A & C | X & A & D | X & B & C | X & B & D. If the estimated size of the resulting union type
                    // exceeds 100000 constituents, report an error.
                    if !self.check_cross_product_union(&type_set) {
                        return self.error_type;
                    }
                    let constituents = self.get_cross_product_intersections(&type_set, flags);
                    // We attach a denormalized origin type when at least one constituent of the cross-product union is an
                    // intersection (i.e. when the intersection didn't just reduce one or more unions to smaller unions) and
                    // the denormalized origin has fewer constituents than the union itself.
                    let mut origin = TypeId::NIL;
                    if constituents.iter().any(|&t| self.is_intersection_type(t))
                        && self.get_constituent_count_of_types(&constituents)
                            > self.get_constituent_count_of_types(&type_set)
                    {
                        origin = self.new_intersection_type(ObjectFlags::NONE, &type_set);
                    }
                    result = self.get_union_type_ex(
                        &constituents,
                        UnionReduction::LITERAL,
                        alias,
                        origin,
                    );
                }
            } else {
                let propagating = self.get_propagating_flags_of_types(
                    types,
                    TypeFlags::NULLABLE, /*excludeKinds*/
                );
                result = self.new_intersection_type(object_flags | propagating, &type_set);
                self.ty_mut(result).alias = alias;
            }
            self.intersection_types.insert(key, result);
        }
        result
    }

    // The disjoint-domain exit of get_intersection_type_ex: true when the `includes` of an
    // intersection make it empty (an object or non-primitive type with null or undefined under
    // strictNullChecks, or two disjoint domains). get_intersection_type_ex and the dead-row skip
    // of get_cross_product_intersections both use it, so they cannot drift apart.
    // Go: checker/checker.go:26678 getIntersectionTypeEx: the inline disjoint-domain test
    #[inline]
    fn includes_disjoint_domains(&self, includes: TypeFlags) -> bool {
        let dd = TypeFlags::DISJOINT_DOMAINS;
        self.strict_null_checks
            && includes.intersects(TypeFlags::NULLABLE)
            && includes.intersects(
                TypeFlags::OBJECT | TypeFlags::NON_PRIMITIVE | TypeFlags::INCLUDES_EMPTY_OBJECT,
            )
            || includes.intersects(TypeFlags::NON_PRIMITIVE)
                && includes.intersects(dd.without(TypeFlags::NON_PRIMITIVE))
            || includes.intersects(TypeFlags::STRING_LIKE)
                && includes.intersects(dd.without(TypeFlags::STRING_LIKE))
            || includes.intersects(TypeFlags::NUMBER_LIKE)
                && includes.intersects(dd.without(TypeFlags::NUMBER_LIKE))
            || includes.intersects(TypeFlags::BIG_INT_LIKE)
                && includes.intersects(dd.without(TypeFlags::BIG_INT_LIKE))
            || includes.intersects(TypeFlags::ES_SYMBOL_LIKE)
                && includes.intersects(dd.without(TypeFlags::ES_SYMBOL_LIKE))
            || includes.intersects(TypeFlags::VOID_LIKE)
                && includes.intersects(dd.without(TypeFlags::VOID_LIKE))
    }

    // Go: checker/checker.go:26826 isUnionWithUndefined
    pub fn is_union_with_undefined(&self, t: TypeId) -> bool {
        self.ty(t).flags.intersects(TypeFlags::UNION)
            && self
                .ty(self.ty(t).types()[0])
                .flags
                .intersects(TypeFlags::UNDEFINED)
    }

    // Go: checker/checker.go:26830 isUnionWithNull
    pub fn is_union_with_null(&self, t: TypeId) -> bool {
        self.ty(t).flags.intersects(TypeFlags::UNION)
            && (self
                .ty(self.ty(t).types()[0])
                .flags
                .intersects(TypeFlags::NULL)
                || self
                    .ty(self.ty(t).types()[1])
                    .flags
                    .intersects(TypeFlags::NULL))
    }

    // Go: checker/checker.go:26834 isIntersectionType
    pub fn is_intersection_type(&self, t: TypeId) -> bool {
        self.ty(t).flags.intersects(TypeFlags::INTERSECTION)
    }

    // Go: checker/checker.go:26838 isPrimitiveUnion
    pub fn is_primitive_union(&self, t: TypeId) -> bool {
        self.ty(t)
            .object_flags
            .intersects(ObjectFlags::PRIMITIVE_UNION)
    }

    // Go: checker/checker.go:26842 isNotUndefinedType
    pub fn is_not_undefined_type(&self, t: TypeId) -> bool {
        !self.ty(t).flags.intersects(TypeFlags::UNDEFINED)
    }

    // Go: checker/checker.go:26846 isNotNullType
    pub fn is_not_null_type(&self, t: TypeId) -> bool {
        !self.ty(t).flags.intersects(TypeFlags::NULL)
    }

    // Add the given types to the given type set. Order is preserved, freshness is removed from literal
    // types, duplicates are removed, and nested types of the given kind are flattened into the set.
    // Go: checker/checker.go:26852 addTypesToIntersection
    pub fn add_types_to_intersection(
        &mut self,
        type_set: &mut TypeSet,
        includes: TypeFlags,
        types: &[TypeId],
    ) -> TypeFlags {
        let mut includes = includes;
        for &t in types {
            let regular = self.get_regular_type_of_literal_type(t);
            includes = self.add_type_to_intersection(type_set, includes, regular);
        }
        includes
    }

    // Go: checker/checker.go:26859 addTypeToIntersection
    pub fn add_type_to_intersection(
        &mut self,
        type_set: &mut TypeSet,
        includes: TypeFlags,
        t: TypeId,
    ) -> TypeFlags {
        // SUBMILLI INTERVENTION (O-130): the member is charged within a
        // charged loop analysis (`charge_light_step`, row
        // `loop-incomplete-narrowing`); Go:
        // checker/checker.go:addTypeToIntersection
        self.charge_light_step();
        // PORT: the member is looked for in the list (`checker::work`, D-2112).
        self.spend((type_set.len().saturating_mul(2) / SCANNED_PER_STEP).saturating_add(1));
        let mut includes = includes;
        let mut t = t;
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::INTERSECTION) {
            // Go `addTypesToIntersection(typeSet, includes, t.Types())`.
            for i in 0..self.ty(t).types().len() {
                let regular = self.get_regular_type_of_literal_type(self.type_at(t, i));
                includes = self.add_type_to_intersection(type_set, includes, regular);
            }
            return includes;
        }
        if self.is_empty_anonymous_object_type(t) {
            if !includes.intersects(TypeFlags::INCLUDES_EMPTY_OBJECT) {
                includes |= TypeFlags::INCLUDES_EMPTY_OBJECT;
                // Go `typeSet.add(t)`: the checker's `orderedSet.add`
                // appends with no duplicate test. The flag test above keeps
                // a second empty object out.
                type_set.push(t);
            }
        } else {
            if flags.intersects(TypeFlags::ANY_OR_UNKNOWN) {
                if t == self.wildcard_type {
                    includes |= TypeFlags::INCLUDES_WILDCARD;
                }
                if self.is_error_type(t) {
                    includes |= TypeFlags::INCLUDES_ERROR;
                }
            } else if self.strict_null_checks || !flags.intersects(TypeFlags::NULLABLE) {
                if t == self.missing_type {
                    includes |= TypeFlags::INCLUDES_MISSING_TYPE;
                    t = self.undefined_type;
                }
                if !type_set.contains(&t) {
                    if self.ty(t).flags.intersects(TypeFlags::UNIT)
                        && includes.intersects(TypeFlags::UNIT)
                    {
                        // We have seen two distinct unit types which means we should reduce to an
                        // empty intersection. Adding TypeFlags.NonPrimitive causes that to happen.
                        includes |= TypeFlags::NON_PRIMITIVE;
                    }
                    type_set.push(t);
                }
            }
            includes |= flags & TypeFlags::INCLUDES_MASK;
        }
        includes
    }

    // Go: checker/checker.go:26896 removeRedundantSupertypes
    // PORT: Go returns the filtered slice; Rust filters `types` in place.
    pub fn remove_redundant_supertypes(&mut self, types: &mut TypeSet, includes: TypeFlags) {
        let mut i = types.len();
        while i > 0 {
            i -= 1;
            let t = types[i];
            let tf = self.ty(t).flags;
            let remove = tf.intersects(TypeFlags::STRING)
                && includes.intersects(
                    TypeFlags::STRING_LITERAL
                        | TypeFlags::TEMPLATE_LITERAL
                        | TypeFlags::STRING_MAPPING,
                )
                || tf.intersects(TypeFlags::NUMBER)
                    && includes.intersects(TypeFlags::NUMBER_LITERAL)
                || tf.intersects(TypeFlags::BIG_INT)
                    && includes.intersects(TypeFlags::BIG_INT_LITERAL)
                || tf.intersects(TypeFlags::ES_SYMBOL)
                    && includes.intersects(TypeFlags::UNIQUE_ES_SYMBOL)
                || tf.intersects(TypeFlags::VOID) && includes.intersects(TypeFlags::UNDEFINED)
                || self.is_empty_anonymous_object_type(t)
                    && includes.intersects(TypeFlags::DEFINITELY_NON_NULLABLE);
            if remove {
                types.remove(i);
            }
        }
    }

    /**
     * Returns true if the intersection of the template literals and string literals is the empty set,
     * for example `get${string}` & "setX", and should reduce to never.
     */
    // Go: checker/checker.go:26918 extractRedundantTemplateLiterals
    // PORT: Go returns the filtered slice and the flag; Rust filters `types`
    // in place and returns the flag.
    pub fn extract_redundant_template_literals(&mut self, types: &mut TypeSet) -> bool {
        let literals: Vec<TypeId> = types
            .iter()
            .copied()
            .filter(|&t| self.ty(t).flags.intersects(TypeFlags::STRING_LITERAL))
            .collect();
        let mut i = types.len();
        while i > 0 {
            i -= 1;
            let t = types[i];
            if !self
                .ty(t)
                .flags
                .intersects(TypeFlags::TEMPLATE_LITERAL | TypeFlags::STRING_MAPPING)
            {
                continue;
            }
            for &t2 in &literals {
                if self.is_type_subtype_of(t2, t) {
                    // For example, `get${T}` & "getX" is just "getX", and Lowercase<string> & "foo" is just "foo"
                    types.remove(i);
                    break;
                }
                if self.is_pattern_literal_type(t) {
                    return true;
                }
            }
        }
        false
    }

    // If the given list of types contains more than one union of primitive types, replace the
    // first with a union containing an intersection of those primitive types, then remove the
    // other unions and return true. Otherwise, do nothing and return false.
    // Go: checker/checker.go:26944 intersectUnionsOfPrimitiveTypes
    // PORT: Go returns the new slice and the flag; Rust changes `types` in
    // place and returns the flag.
    pub fn intersect_unions_of_primitive_types(&mut self, types: &mut TypeSet) -> bool {
        let index = match types.iter().position(|&t| self.is_primitive_union(t)) {
            Some(index) => index,
            None => return false,
        };
        // Remove all but the first union of primitive types and collect them in
        // the unionTypes array.
        let mut i = index + 1;
        let mut union_types: Vec<TypeId> = vec![types[index]];
        while i < types.len() {
            let t = types[i];
            if self
                .ty(t)
                .object_flags
                .intersects(ObjectFlags::PRIMITIVE_UNION)
            {
                union_types.push(t);
                types.remove(i);
            } else {
                i += 1;
            }
        }
        // Return false if there was only one union of primitive types
        if union_types.len() == 1 {
            return false;
        }
        // We have more than one union of primitive types, now intersect them. For each
        // type in each union we check if the type is matched in every union and if so
        // we include it in the result.
        let mut checked: Vec<TypeId> = Vec::new();
        let mut result: Vec<TypeId> = Vec::new();
        for &u in &union_types {
            for i in 0..self.ty(u).types().len() {
                let t = self.type_at(u, i);
                let (new_checked, inserted) = self.insert_type(&checked, t);
                checked = new_checked;
                if inserted {
                    if self.each_union_contains(&union_types, t) {
                        // undefinedType/missingType are always sorted first so we leverage that here
                        if t == self.undefined_type
                            && !result.is_empty()
                            && result[0] == self.missing_type
                        {
                            continue;
                        }
                        if t == self.missing_type
                            && !result.is_empty()
                            && result[0] == self.undefined_type
                        {
                            result[0] = self.missing_type;
                            continue;
                        }
                        result = self.insert_type(&result, t).0;
                    }
                }
            }
        }
        // Finally replace the first union with the result
        types[index] = self.get_union_type_from_sorted_list(
            &result,
            ObjectFlags::PRIMITIVE_UNION,
            None,        /*alias*/
            TypeId::NIL, /*origin*/
        );
        true
    }

    // Check that the given type has a match in every union. A given type is matched by
    // an identical type, and a literal type is additionally matched by its corresponding
    // primitive type, and missingType is matched by undefinedType (and vice versa).
    // Go: checker/checker.go:26997 eachUnionContains
    pub fn each_union_contains(&self, union_types: &[TypeId], t: TypeId) -> bool {
        for &u in union_types {
            if !self.union_contains_type(u, t, true /*matchSymbol*/) {
                return false;
            }
        }
        true
    }

    // Go: checker/checker.go:27006 unionContainsType
    pub fn union_contains_type(&self, union: TypeId, t: TypeId, match_symbol: bool) -> bool {
        let types = self.ty(union).types();
        if self.contains_type(types, t) {
            return true;
        }
        if t == self.missing_type {
            return self.contains_type(types, self.undefined_type);
        }
        if t == self.undefined_type {
            return self.contains_type(types, self.missing_type);
        }
        let mut primitive = TypeId::NIL;
        let tf = self.ty(t).flags;
        if tf.intersects(TypeFlags::STRING_LITERAL) {
            primitive = self.string_type;
        } else if tf.intersects(TypeFlags::ENUM | TypeFlags::NUMBER_LITERAL) {
            primitive = self.number_type;
        } else if tf.intersects(TypeFlags::BIG_INT_LITERAL) {
            primitive = self.bigint_type;
        } else if tf.intersects(TypeFlags::UNIQUE_ES_SYMBOL) && match_symbol {
            primitive = self.es_symbol_type;
        }
        primitive.is_some() && self.contains_type(types, primitive)
    }

    // Go: checker/checker.go:27031 getCrossProductIntersections
    // PORT: Go clones `types` for each row. Here one row buffer, a local of this call, holds
    // the row: each row writes every union column and the other columns keep `types[j]`, so
    // the buffer holds the same row as Go's clone. It must stay a local: a live row can enter
    // this function again (constraints, late-bound members, relations).
    // PORT: with strictNullChecks, a row that is_dead_cross_product_row accepts skips the
    // get_intersection_type_ex call. For such a row Go returns `neverType` at the disjoint-domain
    // exit before it makes a type, takes an id or fills a cache, and drops the row, so the
    // result and every effect are the same.
    pub fn get_cross_product_intersections(
        &mut self,
        types: &[TypeId],
        flags: IntersectionFlags,
    ) -> Vec<TypeId> {
        let count = self.get_cross_product_union_size(types);
        let mut intersections: Vec<TypeId> = Vec::new();
        let mut constituents = types.to_vec();
        for i in 0..count {
            let mut n = i;
            let mut j = types.len() as i32 - 1;
            while j >= 0 {
                let ju = j as usize;
                if self.ty(types[ju]).flags.intersects(TypeFlags::UNION) {
                    let source_types = self.ty(types[ju]).types();
                    let length = source_types.len() as i32;
                    constituents[ju] = source_types[(n % length) as usize];
                    n /= length;
                }
                j -= 1;
            }
            if self.strict_null_checks && self.is_dead_cross_product_row(&constituents) {
                continue;
            }
            let t = self.get_intersection_type_ex(&constituents, flags, None /*alias*/);
            if !self.ty(t).flags.intersects(TypeFlags::NEVER) {
                intersections.push(t);
            }
        }
        intersections
    }

    // Whether get_intersection_type_ex(row) returns `never_type` at its disjoint-domain exit
    // (checker.go:26678) with no other effect. Call it only with strictNullChecks on. It
    // computes, from flags and identities only, the `includes` that add_types_to_intersection
    // would compute, and is false at the first member with an Object, Union, Intersection,
    // Any, Unknown or Never flag (those members take other branches of addTypeToIntersection,
    // and an object member can resolve late-bound members).
    // With strictNullChecks every other member goes into the type set, so Go adds NonPrimitive
    // ("two distinct unit types") exactly when the members with a Unit flag have 2 or more
    // identities, after regularization and with `missing_type` mapped to `undefined_type`.
    // The inputs (TypeFlags of a type that is not a union, the regular type of a literal, the
    // intrinsic types and strictNullChecks) never change after creation, and nothing is kept
    // between rows or calls.
    fn is_dead_cross_product_row(&self, row: &[TypeId]) -> bool {
        let mut includes = TypeFlags::NONE;
        let mut unit = TypeId::NIL;
        for &m in row {
            let mut flags = self.ty(m).flags;
            if flags.intersects(
                TypeFlags::OBJECT
                    | TypeFlags::UNION
                    | TypeFlags::INTERSECTION
                    | TypeFlags::ANY_OR_UNKNOWN
                    | TypeFlags::NEVER,
            ) {
                return false;
            }
            // Go `getRegularTypeOfLiteralType` (a row holds no union, so this is a field read).
            let mut t = m;
            if flags.intersects(TypeFlags::FRESHABLE) {
                t = self.ty(m).as_literal_type().regular_type;
                flags = self.ty(t).flags;
            }
            if t == self.missing_type {
                t = self.undefined_type;
            }
            if flags.intersects(TypeFlags::UNIT) {
                if unit.is_nil() {
                    unit = t;
                } else if unit != t {
                    includes |= TypeFlags::NON_PRIMITIVE;
                }
            }
            includes |= flags & TypeFlags::INCLUDES_MASK;
        }
        self.includes_disjoint_domains(includes)
    }
    // Go: checker/checker.go:27253 checkCrossProductUnion
    pub fn check_cross_product_union(&mut self, types: &[TypeId]) -> bool {
        let size = self.get_cross_product_union_size(types);
        if size >= 100_000 {
            let current_node = self.current_node;
            self.error(
                current_node,
                diag::Expression_produces_a_union_type_that_is_too_complex_to_represent,
                args![],
            );
            return false;
        }
        true
    }

    // Go: checker/checker.go:27265 getCrossProductUnionSize
    // PORT: Go `int` is `i32` (docs/architecture.md), so the overflow cap is `i32::MAX`
    // in place of `math.MaxInt`. Both are far above the 100_000 limit.
    pub fn get_cross_product_union_size(&self, types: &[TypeId]) -> i32 {
        let mut size: i32 = 1;
        for &t in types {
            let ty = self.ty(t);
            if ty.flags.intersects(TypeFlags::UNION) {
                let n = ty.types().len() as i32;
                // Cap the result to avoid integer overflow when computing the cross product of many large unions.
                // In TypeScript, number overflow produces Infinity which naturally exceeds the limit check;
                // in Go, we must guard against int wrapping to zero or negative.
                if n > 0 && size > i32::MAX / n {
                    return i32::MAX;
                }
                size *= n;
            } else if ty.flags.intersects(TypeFlags::NEVER) {
                return 0;
            }
        }
        size
    }
}
