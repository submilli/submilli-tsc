//! Type facts, and filtering by them.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::todo,
    clippy::unimplemented,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::dbg_macro,
    clippy::exit,
    clippy::string_slice,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

use crate::prelude::*;

/// The flags of the arms of Go `getTypeFactsWorker` up to its intersection
/// arm. A type takes that arm when these flags give `INTERSECTION`.
const INTERSECTION_ARM: TypeFlags = TypeFlags::STRING
    .union(TypeFlags::STRING_MAPPING)
    .union(TypeFlags::STRING_LITERAL)
    .union(TypeFlags::TEMPLATE_LITERAL)
    .union(TypeFlags::NUMBER)
    .union(TypeFlags::ENUM)
    .union(TypeFlags::NUMBER_LITERAL)
    .union(TypeFlags::BIG_INT)
    .union(TypeFlags::BIG_INT_LITERAL)
    .union(TypeFlags::BOOLEAN)
    .union(TypeFlags::BOOLEAN_LIKE)
    .union(TypeFlags::OBJECT)
    .union(TypeFlags::VOID)
    .union(TypeFlags::UNDEFINED)
    .union(TypeFlags::NULL)
    .union(TypeFlags::ES_SYMBOL_LIKE)
    .union(TypeFlags::NON_PRIMITIVE)
    .union(TypeFlags::NEVER)
    .union(TypeFlags::UNION)
    .union(TypeFlags::INTERSECTION);

impl<'a> Checker<'a> {
    // Go: checker/checker.go:31618 getTypeFacts
    pub fn get_type_facts(&mut self, t: TypeId, mask: TypeFacts) -> TypeFacts {
        self.get_type_facts_worker(t, mask) & mask
    }

    // Go: checker/checker.go:31622 hasTypeFacts
    pub fn has_type_facts(&mut self, t: TypeId, mask: TypeFacts) -> bool {
        self.get_type_facts(t, mask).0 != 0
    }

    // Go: checker/checker.go:31626 getTypeFactsWorker
    // PERF: unionfn1. Go's switch is split in two, in Go's order. The arms
    // that read only the type (flags, literal values, the false types, an
    // object whose facts the caller does not need) are
    // `type_facts_of_flags`, which inlines into the constituent loops, so
    // most constituents need no call. The other arms (an object whose facts
    // the caller needs, a union, an intersection) are `type_facts_slow`.
    pub fn get_type_facts_worker(&mut self, t: TypeId, caller_only_needs: TypeFacts) -> TypeFacts {
        let mut t = t;
        let mut flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::INTERSECTION | TypeFlags::INSTANTIABLE) {
            // SUBMILLI INTERVENTION (O-190): in `submilli` mode a value of an
            // intersection with a type parameter of no constraint may be a
            // falsy primitive, which its base constraint, the other members
            // alone, does not tell (`hook_type_parameter_intersection`, row
            // `empty-object-route-truthiness`, D-1209); Go:
            // checker/checker.go:getTypeFactsWorker
            if flags.intersects(TypeFlags::INTERSECTION)
                && let Some(facts) = self.hook_type_parameter_intersection(t, caller_only_needs)
            {
                return facts;
            }
            t = self.get_base_constraint_of_type(t);
            if t.is_nil() {
                t = self.unknown_type;
            }
            flags = self.ty(t).flags;
            // PERF: chkfacts1. An intersection (the base constraint of a
            // plain intersection is the intersection itself) goes to its arm
            // at once when it has none of the flags of an earlier arm.
            if flags & INTERSECTION_ARM == TypeFlags::INTERSECTION {
                return self.get_intersection_type_facts(t, caller_only_needs);
            }
        }
        match self.type_facts_of_flags(t, flags, caller_only_needs) {
            Some(facts) => facts,
            None => self.type_facts_slow(t, flags, caller_only_needs),
        }
    }

    /// `get_type_facts_worker` of constituent `t`, whose flags are `flags`.
    #[inline(always)]
    fn constituent_type_facts(
        &mut self,
        t: TypeId,
        flags: TypeFlags,
        caller_only_needs: TypeFacts,
    ) -> TypeFacts {
        if flags.intersects(TypeFlags::INTERSECTION | TypeFlags::INSTANTIABLE) {
            return self.get_type_facts_worker(t, caller_only_needs);
        }
        match self.type_facts_of_flags(t, flags, caller_only_needs) {
            Some(facts) => facts,
            None => self.type_facts_slow(t, flags, caller_only_needs),
        }
    }

    /// The arms of Go `getTypeFactsWorker` that read only `t` (after its base
    /// constraint step), in Go's order. `None` for the arms that
    /// `type_facts_slow` takes: an object whose facts the caller needs, a
    /// union and an intersection.
    #[inline(always)]
    fn type_facts_of_flags(
        &self,
        t: TypeId,
        flags: TypeFlags,
        caller_only_needs: TypeFacts,
    ) -> Option<TypeFacts> {
        let strict = self.strict_null_checks;
        let facts = if flags.intersects(TypeFlags::STRING | TypeFlags::STRING_MAPPING) {
            if strict {
                TypeFacts::STRING_STRICT_FACTS
            } else {
                TypeFacts::STRING_FACTS
            }
        } else if flags.intersects(TypeFlags::STRING_LITERAL | TypeFlags::TEMPLATE_LITERAL) {
            let is_empty = flags.intersects(TypeFlags::STRING_LITERAL)
                && self.get_string_literal_value_ref(t).is_empty();
            match (strict, is_empty) {
                (true, true) => TypeFacts::EMPTY_STRING_STRICT_FACTS,
                (true, false) => TypeFacts::NON_EMPTY_STRING_STRICT_FACTS,
                (false, true) => TypeFacts::EMPTY_STRING_FACTS,
                (false, false) => TypeFacts::NON_EMPTY_STRING_FACTS,
            }
        // SUBMILLI INTERVENTION (O-191): in `submilli` mode the literal type
        // of the value `NaN` (a computed enum member's), which is falsy, has
        // `number`'s facts, where the pin's take every literal but `0` as
        // truthy (`hook_nan_literal`, row `nan-literal-truthiness`, D-985);
        // Go: checker/checker.go:getTypeFactsWorker
        } else if flags.intersects(TypeFlags::NUMBER | TypeFlags::ENUM)
            || self.hook_nan_literal(t, flags)
        {
            if strict {
                TypeFacts::NUMBER_STRICT_FACTS
            } else {
                TypeFacts::NUMBER_FACTS
            }
        } else if flags.intersects(TypeFlags::NUMBER_LITERAL) {
            let is_zero = self.get_number_literal_value(t).0 == 0.0;
            match (strict, is_zero) {
                (true, true) => TypeFacts::ZERO_NUMBER_STRICT_FACTS,
                (true, false) => TypeFacts::NON_ZERO_NUMBER_STRICT_FACTS,
                (false, true) => TypeFacts::ZERO_NUMBER_FACTS,
                (false, false) => TypeFacts::NON_ZERO_NUMBER_FACTS,
            }
        } else if flags.intersects(TypeFlags::BIG_INT) {
            if strict {
                TypeFacts::BIG_INT_STRICT_FACTS
            } else {
                TypeFacts::BIG_INT_FACTS
            }
        } else if flags.intersects(TypeFlags::BIG_INT_LITERAL) {
            let is_zero = self.is_zero_big_int(t);
            match (strict, is_zero) {
                (true, true) => TypeFacts::ZERO_BIG_INT_STRICT_FACTS,
                (true, false) => TypeFacts::NON_ZERO_BIG_INT_STRICT_FACTS,
                (false, true) => TypeFacts::ZERO_BIG_INT_FACTS,
                (false, false) => TypeFacts::NON_ZERO_BIG_INT_FACTS,
            }
        } else if flags.intersects(TypeFlags::BOOLEAN) {
            if strict {
                TypeFacts::BOOLEAN_STRICT_FACTS
            } else {
                TypeFacts::BOOLEAN_FACTS
            }
        } else if flags.intersects(TypeFlags::BOOLEAN_LIKE) {
            let is_false = t == self.false_type || t == self.regular_false_type;
            match (strict, is_false) {
                (true, true) => TypeFacts::FALSE_STRICT_FACTS,
                (true, false) => TypeFacts::TRUE_STRICT_FACTS,
                (false, true) => TypeFacts::FALSE_FACTS,
                (false, false) => TypeFacts::TRUE_FACTS,
            }
        } else if flags.intersects(TypeFlags::OBJECT) {
            let possible_facts = if strict {
                TypeFacts::EMPTY_OBJECT_STRICT_FACTS
                    | TypeFacts::FUNCTION_STRICT_FACTS
                    | TypeFacts::OBJECT_STRICT_FACTS
            } else {
                TypeFacts::EMPTY_OBJECT_FACTS | TypeFacts::FUNCTION_FACTS | TypeFacts::OBJECT_FACTS
            };
            if caller_only_needs.intersects(possible_facts) {
                return None;
            }
            // If the caller doesn't care about any of the facts that we could possibly produce,
            // return zero so we can skip resolving members.
            TypeFacts::NONE
        // SUBMILLI INTERVENTION (O-254): in `submilli` mode a value typed
        // `void` may be any, so it passes a test for not `undefined` and for
        // truthy too (`hook_void_facts`, row `void-member-narrowing`); Go:
        // checker/checker.go:getTypeFactsWorker
        } else if flags.intersects(TypeFlags::VOID) {
            self.hook_void_facts()
        } else if flags.intersects(TypeFlags::UNDEFINED) {
            TypeFacts::UNDEFINED_FACTS
        } else if flags.intersects(TypeFlags::NULL) {
            TypeFacts::NULL_FACTS
        } else if flags.intersects(TypeFlags::ES_SYMBOL_LIKE) {
            if strict {
                TypeFacts::SYMBOL_STRICT_FACTS
            } else {
                TypeFacts::SYMBOL_FACTS
            }
        } else if flags.intersects(TypeFlags::NON_PRIMITIVE) {
            if strict {
                TypeFacts::OBJECT_STRICT_FACTS
            } else {
                TypeFacts::OBJECT_FACTS
            }
        } else if flags.intersects(TypeFlags::NEVER) {
            TypeFacts::NONE
        } else if flags.intersects(TypeFlags::UNION | TypeFlags::INTERSECTION) {
            return None;
        } else {
            TypeFacts::UNKNOWN_FACTS
        };
        Some(facts)
    }

    /// The arms of Go `getTypeFactsWorker` that `type_facts_of_flags` leaves:
    /// an object whose facts the caller needs, a union, an intersection.
    #[inline(never)]
    fn type_facts_slow(
        &mut self,
        t: TypeId,
        flags: TypeFlags,
        caller_only_needs: TypeFacts,
    ) -> TypeFacts {
        let strict = self.strict_null_checks;
        if flags.intersects(TypeFlags::OBJECT) {
            let object_flags = self.ty(t).object_flags;
            // PERF: chkfacts1. Go `isEmptyObjectType` of an object that is
            // not a mapped type is its members and `isEmptyResolvedType`
            // (`isGenericMappedType` is false), without the two calls.
            if object_flags.intersects(ObjectFlags::ANONYMOUS)
                && if object_flags.intersects(ObjectFlags::MAPPED) {
                    self.is_empty_object_type(t)
                } else {
                    self.resolve_structured_type_members(t);
                    self.is_empty_resolved_type(t)
                }
            {
                if strict {
                    return TypeFacts::EMPTY_OBJECT_STRICT_FACTS;
                }
                return TypeFacts::EMPTY_OBJECT_FACTS;
            } else if self.is_function_object_type(t) {
                if strict {
                    return TypeFacts::FUNCTION_STRICT_FACTS;
                }
                return TypeFacts::FUNCTION_FACTS;
            // SUBMILLI INTERVENTION (O-131): in `submilli` mode an object
            // type that a `number`, `string`, `boolean` or `bigint` is
            // assignable to has `{}`'s facts, and one that a primitive reaches
            // through `{}` or a type parameter (O-190) an object's, but may be
            // falsy: a value of it may be a falsy primitive
            // (`hook_object_type_truthiness`, rows
            // `object-type-truthiness`, D-234, and
            // `empty-object-route-truthiness`, D-1209); Go: checker/checker.go:getTypeFactsWorker
            } else if let Some(facts) = self.hook_object_type_truthiness(t, caller_only_needs) {
                return facts;
            } else if strict {
                return TypeFacts::OBJECT_STRICT_FACTS;
            }
            return TypeFacts::OBJECT_FACTS;
        }
        if flags.intersects(TypeFlags::UNION) {
            // The list never changes after the type is made. PERF:
            // chkfacts1. The loop reads it in place (`detach`), not through
            // a handle copied on the stack.
            let mut buf: SharedListBuf<TypeId> = Default::default();
            let list = &self.ty(t).as_union_or_intersection_type().types;
            let Some(types) = list.detach(&mut buf) else {
                let types = list.clone();
                return self.union_type_facts(&types, caller_only_needs);
            };
            return self.union_type_facts(types, caller_only_needs);
        }
        self.get_intersection_type_facts(t, caller_only_needs)
    }

    /// The union arm of Go `getTypeFactsWorker` over the constituents
    /// `types`.
    #[inline(always)]
    fn union_type_facts(&mut self, types: &[TypeId], caller_only_needs: TypeFacts) -> TypeFacts {
        let mut facts = TypeFacts::NONE;
        for &m in types {
            let member_flags = self.ty(m).flags;
            facts |= self.constituent_type_facts(m, member_flags, caller_only_needs);
        }
        facts
    }

    // Go: checker/checker.go:31762 getIntersectionTypeFacts
    // PERF: chkfacts1. Go walks the list twice: `maybeTypeOfKind(t,
    // Primitive)`, then `getTypeFactsWorker` of each member. Here the first
    // walk does the kind test and also takes the facts of each member that
    // `type_facts_of_flags` gives: they read only the member and have no
    // effects. A second walk, only when a member needs more (a constraint, an
    // object whose facts the caller needs, a union), takes those members in
    // Go's order, so their effects come in Go's order. `|` and `&` give the
    // same facts in any order. The list is read in place (`detach`).
    pub fn get_intersection_type_facts(
        &mut self,
        t: TypeId,
        caller_only_needs: TypeFacts,
    ) -> TypeFacts {
        // SUBMILLI INTERVENTION (O-131): in `submilli` mode an intersection
        // of object types that a `number`, `string`, `boolean` or `bigint`
        // is assignable to has `{}`'s facts as a whole, and one that a
        // primitive reaches through `{}` or a type parameter (O-190) an
        // object's, but may be falsy: a value of it may be a falsy primitive.
        // So where the caller needs a fact an object may
        // have (the `possible_facts` with which `type_facts_of_flags` asks of
        // an object; `hook_object_type_truthiness`, rows
        // `object-type-truthiness`, D-893, and `empty-object-route-truthiness`,
        // D-1209); Go: checker/checker.go:getIntersectionTypeFacts
        if self.needs_facts_of_an_object(caller_only_needs)
            && let Some(facts) = self.hook_object_type_truthiness(t, caller_only_needs)
        {
            return facts;
        }
        let mut buf: SharedListBuf<TypeId> = Default::default();
        let list = &self.ty(t).as_union_or_intersection_type().types;
        let Some(types) = list.detach(&mut buf) else {
            let types = list.clone();
            return self.intersection_type_facts(&types, caller_only_needs);
        };
        self.intersection_type_facts(types, caller_only_needs)
    }

    /// `get_intersection_type_facts` over the constituents `types`.
    #[inline(always)]
    fn intersection_type_facts(
        &mut self,
        types: &[TypeId],
        caller_only_needs: TypeFacts,
    ) -> TypeFacts {
        // When an intersection contains a primitive type we ignore object type constituents as they are
        // presumably type tags. For example, in string & { __kind__: "name" } we ignore the object type.
        let mut ignore_objects = false;
        // When computing the type facts of an intersection type, certain type facts are computed as `and`
        // and others are computed as `or`.
        let mut ored_facts = TypeFacts::NONE;
        let mut anded_facts = TypeFacts::ALL;
        // The flags-only facts of object members, which count only when
        // `ignore_objects` stays false.
        let mut ored_object_facts = TypeFacts::NONE;
        let mut anded_object_facts = TypeFacts::ALL;
        let mut second_walk = false;
        for &m in types {
            let member_flags = self.ty(m).flags;
            // Go `maybeTypeOfKind` of a member, as `maybe_type_of_kind`
            // tests it.
            if member_flags.intersects(TypeFlags::PRIMITIVE)
                || (member_flags.intersects(TypeFlags::UNION_OR_INTERSECTION)
                    && self.maybe_type_of_kind(m, TypeFlags::PRIMITIVE))
            {
                ignore_objects = true;
            }
            if member_flags.intersects(TypeFlags::INTERSECTION | TypeFlags::INSTANTIABLE) {
                second_walk = true;
                continue;
            }
            match self.type_facts_of_flags(m, member_flags, caller_only_needs) {
                Some(f) if member_flags.intersects(TypeFlags::OBJECT) => {
                    ored_object_facts |= f;
                    anded_object_facts &= f;
                }
                Some(f) => {
                    ored_facts |= f;
                    anded_facts &= f;
                }
                None => second_walk = true,
            }
        }
        if !ignore_objects {
            ored_facts |= ored_object_facts;
            anded_facts &= anded_object_facts;
        }
        if second_walk {
            for &m in types {
                let member_flags = self.ty(m).flags;
                if ignore_objects && member_flags.intersects(TypeFlags::OBJECT) {
                    continue;
                }
                let f = if member_flags
                    .intersects(TypeFlags::INTERSECTION | TypeFlags::INSTANTIABLE)
                {
                    self.get_type_facts_worker(m, caller_only_needs)
                } else if self
                    .type_facts_of_flags(m, member_flags, caller_only_needs)
                    .is_none()
                {
                    // SUBMILLI INTERVENTION (O-131): an object member's
                    // facts are the pin's, as the intersection is
                    // related as a whole (`facts_of_intersection_member`,
                    // row `object-type-truthiness`, D-897); Go: checker/checker.go:getIntersectionTypeFacts
                    let member = member_flags.intersects(TypeFlags::OBJECT).then_some(m);
                    let outer = std::mem::replace(&mut self.facts_of_intersection_member, member);
                    let f = self.type_facts_slow(m, member_flags, caller_only_needs);
                    self.facts_of_intersection_member = outer;
                    f
                } else {
                    // Taken in the first walk.
                    continue;
                };
                ored_facts |= f;
                anded_facts &= f;
            }
        }
        (ored_facts & TypeFacts::OR_FACTS_MASK) | (anded_facts & TypeFacts::AND_FACTS_MASK)
    }

    // Go: checker/checker.go:31780 isZeroBigInt
    pub fn is_zero_big_int(&self, t: TypeId) -> bool {
        // PORT: Go compares with `jsnum.PseudoBigInt{}` (the zero value).
        let v = self.get_big_int_literal_value(t);
        !v.negative && v.base10_value.is_empty()
    }

    // Go: checker/checker.go:31784 isFunctionObjectType
    pub fn is_function_object_type(&mut self, t: TypeId) -> bool {
        if self
            .ty(t)
            .object_flags
            .intersects(ObjectFlags::EVOLVING_ARRAY)
        {
            return false;
        }
        // PERF: a resolved type reads its members below; the rest is out of
        // line.
        if !self
            .ty(t)
            .object_flags
            .intersects(ObjectFlags::MEMBERS_RESOLVED)
        {
            return self.is_function_object_type_of_unresolved(t);
        }
        self.is_function_object_type_of_resolved(t)
    }

    /// `is_function_object_type` of a type whose members are not resolved.
    #[inline(never)]
    fn is_function_object_type_of_unresolved(&mut self, t: TypeId) -> bool {
        self.resolve_structured_type_members(t);
        self.is_function_object_type_of_resolved(t)
    }

    /// `is_function_object_type` of a resolved type.
    #[inline]
    fn is_function_object_type_of_resolved(&mut self, t: TypeId) -> bool {
        // We do a quick check for a "bind" property before performing the more expensive subtype
        // check. This gives us a quicker out in the common case where an object type is not a function.
        let resolved = self.ty(t).as_structured_type();
        let has_signatures = !resolved.signatures().is_empty();
        let members = resolved.members;
        if has_signatures {
            return true;
        }
        let global_function_type = self.global_function_type;
        self.symbols.get(members, &Name::BIND).is_some()
            && self.is_type_subtype_of(t, global_function_type)
    }

    // Go: checker/checker.go:31794 getTypeWithFacts
    pub fn get_type_with_facts(&mut self, t: TypeId, include: TypeFacts) -> TypeId {
        self.filter_type(t, &mut |c: &mut Checker, t: TypeId| {
            c.has_type_facts(t, include)
        })
    }

    // Go: checker/checker.go:31803 getAdjustedTypeWithFacts
    // This function is similar to getTypeWithFacts, except that in strictNullChecks mode it replaces type
    // unknown with the union {} | null | undefined (and reduces that accordingly), and it intersects remaining
    // instantiable types with {}, {} | null, or {} | undefined in order to remove null and/or undefined.
    pub fn get_adjusted_type_with_facts(&mut self, t: TypeId, facts: TypeFacts) -> TypeId {
        // SUBMILLI INTERVENTION (O-254): in `submilli` mode the member `void`
        // stays itself, not `void & {}` (`hook_void_kept`, row
        // `void-member-narrowing`); Go: checker/checker.go:getAdjustedTypeWithFacts
        if let Some(kept) = self.hook_void_kept(t, facts) {
            return kept;
        }
        let source = if self.strict_null_checks && self.ty(t).flags.intersects(TypeFlags::UNKNOWN) {
            self.unknown_union_type
        } else {
            t
        };
        let with_facts = self.get_type_with_facts(source, facts);
        let reduced = self.recombine_unknown_type(with_facts);
        if self.strict_null_checks {
            if facts == TypeFacts::NE_UNDEFINED {
                let null_type = self.null_type;
                return self.remove_nullable_by_intersection(
                    reduced,
                    TypeFacts::EQ_UNDEFINED,
                    TypeFacts::EQ_NULL,
                    TypeFacts::IS_NULL,
                    null_type,
                );
            } else if facts == TypeFacts::NE_NULL {
                let undefined_type = self.undefined_type;
                return self.remove_nullable_by_intersection(
                    reduced,
                    TypeFacts::EQ_NULL,
                    TypeFacts::EQ_UNDEFINED,
                    TypeFacts::IS_UNDEFINED,
                    undefined_type,
                );
            // SUBMILLI INTERVENTION (O-190): who asks (`OF_PREDICATE`) is no
            // fact (`hook_truth_in_walk`, row `empty-object-route-truthiness`,
            // D-1209); Go: checker/checker.go:getAdjustedTypeWithFacts
            } else if facts == TypeFacts::NE_UNDEFINED_OR_NULL
                || facts & TypeFacts::ALL == TypeFacts::TRUTHY
            {
                return self.map_type(reduced, &mut |c: &mut Checker, t: TypeId| {
                    if c.has_type_facts(t, TypeFacts::EQ_UNDEFINED_OR_NULL) {
                        return c.get_global_non_nullable_type_instantiation(t);
                    }
                    t
                });
            }
        }
        reduced
    }

    // Go: checker/checker.go:31823 removeNullableByIntersection
    pub fn remove_nullable_by_intersection(
        &mut self,
        t: TypeId,
        target_facts: TypeFacts,
        other_facts: TypeFacts,
        other_includes_facts: TypeFacts,
        other_type: TypeId,
    ) -> TypeId {
        let facts = self.get_type_facts(
            t,
            TypeFacts::EQ_UNDEFINED
                | TypeFacts::EQ_NULL
                | TypeFacts::IS_UNDEFINED
                | TypeFacts::IS_NULL,
        );
        // Simply return the type if it never compares equal to the target nullable.
        if !facts.intersects(target_facts) {
            return t;
        }
        // By default we intersect with a union of {} and the opposite nullable.
        let empty_object_type = self.empty_object_type;
        let empty_and_other_union = self.get_union_type(&[empty_object_type, other_type]);
        // For each constituent type that can compare equal to the target nullable, intersect with the above union
        // if the type doesn't already include the opposite nullable and the constituent can compare equal to the
        // opposite nullable; otherwise, just intersect with {}.
        self.map_type(t, &mut |c: &mut Checker, t: TypeId| {
            if c.has_type_facts(t, target_facts) {
                if !facts.intersects(other_includes_facts) && c.has_type_facts(t, other_facts) {
                    return c.get_intersection_type(&[t, empty_and_other_union]);
                }
                let empty_object_type = c.empty_object_type;
                return c.get_intersection_type(&[t, empty_object_type]);
            }
            t
        })
    }

    // Go: checker/checker.go:31845 recombineUnknownType
    pub fn recombine_unknown_type(&self, t: TypeId) -> TypeId {
        if t == self.unknown_union_type {
            return self.unknown_type;
        }
        t
    }

    // Go: checker/checker.go:31852 getGlobalNonNullableTypeInstantiation
    pub fn get_global_non_nullable_type_instantiation(&mut self, t: TypeId) -> TypeId {
        let resolver = self.get_global_non_nullable_type_alias_or_nil.clone();
        let alias = resolver(self);
        if alias.is_some() {
            return self.get_type_alias_instantiation(alias, &[t], None);
        }
        let empty_object_type = self.empty_object_type;
        self.get_intersection_type(&[t, empty_object_type])
    }

    // Go: checker/checker.go:31860 convertAutoToAny
    pub fn convert_auto_to_any(&self, t: TypeId) -> TypeId {
        if t == self.auto_type {
            return self.any_type;
        } else if t == self.auto_array_type {
            return self.any_array_type;
        }
        t
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::panic,
    clippy::arithmetic_side_effects,
    reason = "test code under the module's graduation deny (lints/README.md)"
)]
mod tests {
    use super::*;

    /// Writes `aliases` as `type T<i> = <alias>;` lines of `a.ts` in a new
    /// project (`type T<i><alias>;` for an alias that starts with `<`, so it
    /// can have type parameters), with `strictNullChecks` set to `strict`,
    /// and runs `f` on the checker of `a.ts` with the type of each alias, in
    /// order.
    fn with_alias_types<R>(
        label: &str,
        aliases: &[&str],
        strict: bool,
        f: impl FnOnce(&mut Checker, &[TypeId]) -> R,
    ) -> R {
        let dir = std::env::temp_dir().join(format!(
            "submilli_tsc_{label}_{strict}_{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let source: String = aliases
            .iter()
            .enumerate()
            .map(|(i, alias)| {
                if alias.starts_with('<') {
                    format!("type T{i}{alias};\n")
                } else {
                    format!("type T{i} = {alias};\n")
                }
            })
            .collect();
        std::fs::write(dir.join("a.ts"), source).unwrap();
        std::fs::write(
            dir.join("tsconfig.json"),
            format!(
                r#"{{ "compilerOptions": {{ "strictNullChecks": {strict}, "target": "es2020", "types": [] }}, "files": ["a.ts"] }}"#
            ),
        )
        .unwrap();
        let config = dir.join("tsconfig.json");
        let program = crate::program::load_input(
            crate::frontend::compiler::test_config::input_of(&config.to_string_lossy()).unwrap(),
        )
        .unwrap_or_else(|e| panic!("cannot load {}: {e}", config.display()));
        let _ = std::fs::remove_dir_all(&dir);
        let ast = program.ast();
        let mut pool = CheckerPool::new(&program);
        let file = crate::program::source_files(&program)
            .into_iter()
            .find(|&file| source_file_info(ast, file).file_name.ends_with("/a.ts"))
            .expect("a.ts is not in the program");
        let result = crate::program::with_type_checker_for_file(&mut pool, file, move |checker| {
            let types: Vec<TypeId> = file
                .statements(ast)
                .iter()
                .map(|alias| checker.get_type_from_type_node(alias.type_(ast)))
                .collect();
            f(checker, &types)
        });
        result
    }

    /// Go `getStringLiteralType` (checker.go:25839) keys its map on the
    /// value. The port keys `string_literal_types` on the value's FxHash and
    /// compares each type's value in the bucket (`checker/types/literals.rs`
    /// `get_string_literal_type_cow`, tmpl1). The test puts the type of "b"
    /// in the buckets of "a" and "c", as a hash collision would: "a" still
    /// gives its own type, and "c" makes a new type once.
    #[test]
    fn string_literal_types_compare_values_in_a_hash_bucket() {
        use std::hash::BuildHasher;
        let aliases = [r#""a""#, r#""b""#];
        let got = with_alias_types("strlit_bucket", &aliases, true, |checker, types| {
            let (a, b) = (types[0], types[1]);
            assert_eq!(checker.get_string_literal_type("a"), a);
            assert_eq!(checker.get_string_literal_type("b"), b);
            for value in ["a", "c"] {
                let hash = rustc_hash::FxBuildHasher.hash_one(value);
                checker
                    .string_literal_types
                    .entry(hash)
                    .or_default()
                    .insert(0, b);
            }
            let c = checker.get_string_literal_type("c");
            (
                checker.get_string_literal_type("a") == a,
                c != b && c != a,
                checker.get_string_literal_value_ref(c) == "c",
                checker.get_string_literal_type("c") == c,
                checker.get_string_literal_type("b") == b,
            )
        });
        assert_eq!(got, (true, true, true, true, true));
    }

    /// Go `maybeTypeOfKind` recurses into a union or intersection
    /// constituent (checker.go:28140). unionfn1 tests the flags of other
    /// constituents in its loop.
    #[test]
    fn maybe_type_of_kind_looks_into_nested_constituents() {
        let aliases = [
            "(string & { a: 1 }) | { b: 1 }",
            "{ a: 1 } | { b: 1 }",
            "number | { b: 1 }",
        ];
        let got = with_alias_types("maybe_kind", &aliases, true, |checker, types| {
            types
                .iter()
                .map(|&t| {
                    (
                        checker.maybe_type_of_kind(t, TypeFlags::STRING),
                        checker.maybe_type_of_kind(t, TypeFlags::NUMBER),
                    )
                })
                .collect::<Vec<_>>()
        });
        assert_eq!(got, [(true, false), (false, false), (false, true)]);
    }

    /// Go `getTypeFactsWorker` (checker.go:31531) and
    /// `getIntersectionTypeFacts` (:31602) for each arm, with and without
    /// `strictNullChecks`. unionfn1 split the switch in two and reads
    /// union and intersection constituents in its own loops.
    #[test]
    fn type_facts_match_go_arms() {
        type F = TypeFacts;
        let object = |strict: bool| {
            if strict {
                F::OBJECT_STRICT_FACTS
            } else {
                F::OBJECT_FACTS
            }
        };
        let function = |strict: bool| {
            if strict {
                F::FUNCTION_STRICT_FACTS
            } else {
                F::FUNCTION_FACTS
            }
        };
        // (alias, facts with strictNullChecks, facts without).
        let cases = [
            ("string", F::STRING_STRICT_FACTS, F::STRING_FACTS),
            (
                r#""" | "a""#,
                F::EMPTY_STRING_STRICT_FACTS | F::NON_EMPTY_STRING_STRICT_FACTS,
                F::EMPTY_STRING_FACTS | F::NON_EMPTY_STRING_FACTS,
            ),
            (
                "`a${string}`",
                F::NON_EMPTY_STRING_STRICT_FACTS,
                F::NON_EMPTY_STRING_FACTS,
            ),
            ("number", F::NUMBER_STRICT_FACTS, F::NUMBER_FACTS),
            (
                "0 | 1",
                F::ZERO_NUMBER_STRICT_FACTS | F::NON_ZERO_NUMBER_STRICT_FACTS,
                F::ZERO_NUMBER_FACTS | F::NON_ZERO_NUMBER_FACTS,
            ),
            ("bigint", F::BIG_INT_STRICT_FACTS, F::BIG_INT_FACTS),
            (
                "0n | 1n",
                F::ZERO_BIG_INT_STRICT_FACTS | F::NON_ZERO_BIG_INT_STRICT_FACTS,
                F::ZERO_BIG_INT_FACTS | F::NON_ZERO_BIG_INT_FACTS,
            ),
            ("boolean", F::BOOLEAN_STRICT_FACTS, F::BOOLEAN_FACTS),
            ("false", F::FALSE_STRICT_FACTS, F::FALSE_FACTS),
            ("true", F::TRUE_STRICT_FACTS, F::TRUE_FACTS),
            (
                r#""" | 0 | 0n | false | "a""#,
                F::EMPTY_STRING_STRICT_FACTS
                    | F::ZERO_NUMBER_STRICT_FACTS
                    | F::ZERO_BIG_INT_STRICT_FACTS
                    | F::FALSE_STRICT_FACTS
                    | F::NON_EMPTY_STRING_STRICT_FACTS,
                F::EMPTY_STRING_FACTS
                    | F::ZERO_NUMBER_FACTS
                    | F::ZERO_BIG_INT_FACTS
                    | F::FALSE_FACTS
                    | F::NON_EMPTY_STRING_FACTS,
            ),
            ("void", F::VOID_FACTS, F::VOID_FACTS),
            ("undefined", F::UNDEFINED_FACTS, F::UNDEFINED_FACTS),
            ("null", F::NULL_FACTS, F::NULL_FACTS),
            ("symbol", F::SYMBOL_STRICT_FACTS, F::SYMBOL_FACTS),
            ("object", object(true), object(false)),
            ("never", F::NONE, F::NONE),
            ("unknown", F::UNKNOWN_FACTS, F::UNKNOWN_FACTS),
            ("{}", F::EMPTY_OBJECT_STRICT_FACTS, F::EMPTY_OBJECT_FACTS),
            ("{ a: 1 }", object(true), object(false)),
            ("() => void", function(true), function(false)),
            // A primitive in an intersection: the object constituent is ignored.
            (
                r#"string & { __kind: "name" }"#,
                F::STRING_STRICT_FACTS,
                F::STRING_FACTS,
            ),
            // No primitive: facts are or-ed and and-ed by the two masks.
            (
                "{ a: 1 } & (() => void)",
                ((object(true) | function(true)) & F::OR_FACTS_MASK)
                    | (object(true) & function(true) & F::AND_FACTS_MASK),
                ((object(false) | function(false)) & F::OR_FACTS_MASK)
                    | (object(false) & function(false) & F::AND_FACTS_MASK),
            ),
            // The base constraint step: a constraint, and none (unknown).
            (
                r#"<X extends "" | 0> = X"#,
                F::EMPTY_STRING_STRICT_FACTS | F::ZERO_NUMBER_STRICT_FACTS,
                F::EMPTY_STRING_FACTS | F::ZERO_NUMBER_FACTS,
            ),
            ("<X> = X", F::UNKNOWN_FACTS, F::UNKNOWN_FACTS),
            // An intersection constituent of a union.
            (
                "(string & { a: 1 }) | number",
                F::STRING_STRICT_FACTS | F::NUMBER_STRICT_FACTS,
                F::STRING_FACTS | F::NUMBER_FACTS,
            ),
        ];
        let aliases: Vec<&str> = cases.iter().map(|case| case.0).collect();
        for strict in [true, false] {
            let got = with_alias_types("type_facts", &aliases, strict, |checker, types| {
                types
                    .iter()
                    .map(|&t| checker.get_type_facts(t, TypeFacts::ALL))
                    .collect::<Vec<_>>()
            });
            assert_eq!(got.len(), cases.len());
            for (case, got) in cases.iter().zip(got) {
                let want = if strict { case.1 } else { case.2 };
                assert_eq!(
                    got.0, want.0,
                    "facts of {} (strictNullChecks {strict})",
                    case.0
                );
            }
        }
    }

    /// Go `getIntersectionTypeFacts` (checker.go:31667) where chkfacts1's
    /// first walk takes some members and its second walk the others: a
    /// primitive after an object, a member that needs its constraint, and a
    /// caller that needs no object facts.
    #[test]
    fn intersection_type_facts_match_go() {
        type F = TypeFacts;
        let aliases = [
            r#"{ __kind: "name" } & string"#,
            "<X extends string> = { a: 1 } & X",
            "{ a: 1 } & { b: 1 }",
        ];
        for strict in [true, false] {
            let (object, string) = if strict {
                (F::OBJECT_STRICT_FACTS, F::STRING_STRICT_FACTS)
            } else {
                (F::OBJECT_FACTS, F::STRING_FACTS)
            };
            let both =
                ((object | string) & F::OR_FACTS_MASK) | (object & string & F::AND_FACTS_MASK);
            // Go's object arm gives none when the caller needs none of the
            // object facts.
            let possible = if strict {
                F::EMPTY_OBJECT_STRICT_FACTS | F::FUNCTION_STRICT_FACTS | F::OBJECT_STRICT_FACTS
            } else {
                F::EMPTY_OBJECT_FACTS | F::FUNCTION_FACTS | F::OBJECT_FACTS
            };
            let needs = F::EQ_UNDEFINED;
            let object_for_needs = if needs.intersects(possible) {
                object
            } else {
                F::NONE
            };
            let objects = ((object_for_needs & F::OR_FACTS_MASK)
                | (object_for_needs & F::AND_FACTS_MASK))
                & needs;
            let got = with_alias_types("isect_facts", &aliases, strict, move |checker, types| {
                vec![
                    checker.get_type_facts(types[0], F::ALL),
                    checker.get_intersection_type_facts(types[1], F::ALL),
                    // The base constraint of the intersection is
                    // `{ a: 1 } & string`.
                    checker.get_type_facts(types[1], F::ALL),
                    checker.get_type_facts(types[2], F::ALL),
                    checker.get_type_facts(types[2], needs),
                ]
            });
            assert_eq!(
                got,
                [string, both, string, object, objects],
                "strictNullChecks {strict}"
            );
        }
    }

    /// Go `getBaseConstraintOfType` (checker.go:27970) gives the same
    /// constraint before and after it is resolved (chkfacts1 reads a
    /// resolved one inline): a constraint, none, a circular one and an
    /// intersection (its own constraint).
    #[test]
    fn base_constraint_of_type_when_resolved() {
        let aliases = [
            "<X extends string> = X",
            "<X> = X",
            "<X extends Y, Y extends X> = X",
            "{ a: 1 } & { b: 2 }",
        ];
        let got = with_alias_types("base_constraint", &aliases, true, |checker, types| {
            let string_type = checker.string_type;
            types
                .iter()
                .map(|&t| {
                    let first = checker.get_base_constraint_of_type(t);
                    let second = checker.get_base_constraint_of_type(t);
                    assert_eq!(first, second);
                    if first.is_nil() {
                        "none"
                    } else if first == string_type {
                        "string"
                    } else if first == t {
                        "itself"
                    } else {
                        "other"
                    }
                })
                .collect::<Vec<_>>()
        });
        assert_eq!(got, ["string", "none", "none", "itself"]);
    }
}
