//! Literal types, their fresh and regular forms and base types.

use crate::jsnum::Number;
use crate::jsnum::PseudoBigInt;
use crate::prelude::*;
use rustc_hash::FxBuildHasher;
use std::borrow::Cow;
use std::hash::BuildHasher;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:25861 getRegularTypeOfLiteralType
    pub fn get_regular_type_of_literal_type(&mut self, t: TypeId) -> TypeId {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::FRESHABLE) {
            return self.ty(t).as_literal_type().regular_type;
        }
        if flags.intersects(TypeFlags::UNION) {
            if self.ty(t).as_union_type().regular_type.is_nil() {
                let regular = self.map_type(t, &mut |c: &mut Checker, t: TypeId| {
                    c.get_regular_type_of_literal_type(t)
                });
                self.ty_mut(t).as_union_type_mut().regular_type = regular;
            }
            return self.ty(t).as_union_type().regular_type;
        }
        t
    }

    // Go: checker/checker.go:25875 getFreshTypeOfLiteralType
    pub fn get_fresh_type_of_literal_type(&mut self, t: TypeId) -> TypeId {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::FRESHABLE) {
            if self.ty(t).as_literal_type().fresh_type.is_nil() {
                let value = self.ty(t).as_literal_type().value.clone();
                let f = self.new_literal_type(flags, value, t);
                let symbol = self.ty(t).symbol;
                self.ty_mut(f).symbol = symbol;
                self.ty_mut(f).as_literal_type_mut().fresh_type = f;
                self.ty_mut(t).as_literal_type_mut().fresh_type = f;
            }
            return self.ty(t).as_literal_type().fresh_type;
        }
        t
    }

    // Go: checker/checker.go:25889 isFreshLiteralType
    pub fn is_fresh_literal_type(&self, t: TypeId) -> bool {
        let ty = self.ty(t);
        ty.flags.intersects(TypeFlags::FRESHABLE) && ty.as_literal_type().fresh_type == t
    }

    // Go: checker/checker.go:25893 getStringLiteralType
    pub fn get_string_literal_type(&mut self, value: &str) -> TypeId {
        self.get_string_literal_type_cow(Cow::Borrowed(value))
    }

    /// `get_string_literal_type` for an owned value: a new type keeps
    /// `value` without a copy. `get_template_literal_type` moves its joined
    /// text in, as Go `sb.String()` gives the text without a copy.
    pub fn get_string_literal_type_owned(&mut self, value: String) -> TypeId {
        self.get_string_literal_type_cow(Cow::Owned(value))
    }

    // Go: checker/checker.go:25893 getStringLiteralType
    // PORT: perf (tcsplit1). In Go the map key and the type share one
    // string. Here `string_literal_types` keys on the FxHash of the value and
    // a lookup compares the value of each type in the bucket, so the value
    // is stored once, in the type. Types are made at the same calls as Go.
    fn get_string_literal_type_cow(&mut self, value: Cow<'_, str>) -> TypeId {
        let hash = FxBuildHasher.hash_one(&*value);
        if let Some(bucket) = self.string_literal_types.get(&hash) {
            for &t in bucket {
                if self.get_string_literal_value_ref(t) == value {
                    return t;
                }
            }
        }
        let mut value = value.into_owned();
        value.shrink_to_fit();
        let t = self.new_literal_type(
            TypeFlags::STRING_LITERAL,
            Some(LiteralValue::String(value)),
            TypeId::NIL,
        );
        self.string_literal_types.entry(hash).or_default().push(t);
        t
    }

    // Go: checker/checker.go:25902 getNumberLiteralType
    pub fn get_number_literal_type(&mut self, value: Number) -> TypeId {
        // NaN cannot be used as a Go map key because NaN != NaN in IEEE 754,
        // so Go map lookups for NaN always miss. Cache NaN type separately.
        if value.is_nan() {
            if self.nan_type.is_nil() {
                self.nan_type = self.new_literal_type(
                    TypeFlags::NUMBER_LITERAL,
                    Some(LiteralValue::Number(value)),
                    TypeId::NIL,
                );
            }
            return self.nan_type;
        }
        let key = NumberKey::from(value);
        let mut t = self
            .number_literal_types
            .get(&key)
            .copied()
            .unwrap_or_default();
        if t.is_nil() {
            t = self.new_literal_type(
                TypeFlags::NUMBER_LITERAL,
                Some(LiteralValue::Number(value)),
                TypeId::NIL,
            );
            self.number_literal_types.insert(key, t);
        }
        t
    }

    // Go: checker/checker.go:25919 getBigIntLiteralType
    pub fn get_big_int_literal_type(&mut self, value: PseudoBigInt) -> TypeId {
        let key = PseudoBigIntKey::from(&value);
        let mut t = self
            .bigint_literal_types
            .get(&key)
            .copied()
            .unwrap_or_default();
        if t.is_nil() {
            t = self.new_literal_type(
                TypeFlags::BIG_INT_LITERAL,
                Some(LiteralValue::PseudoBigInt(value)),
                TypeId::NIL,
            );
            self.bigint_literal_types.insert(key, t);
        }
        t
    }

    // text is a valid bigint string excluding a trailing `n`, but including a possible prefix `-`.
    // Use `isValidBigIntString(text, roundTripOnly)` before calling this function.
    // Go: checker/checker.go:25930 parseBigIntLiteralType
    pub fn parse_big_int_literal_type(&mut self, text: &str) -> TypeId {
        self.get_big_int_literal_type(PseudoBigInt::parse_valid(text))
    }

    // Go: checker/checker.go:25934 getStringLiteralValue
    pub fn get_string_literal_value(&self, t: TypeId) -> String {
        self.get_string_literal_value_ref(t).to_string()
    }

    // PORT: borrowing form of `getStringLiteralValue`. Callers that only read
    // the value use it to skip the `String` clone.
    // Go: checker/checker.go:25934 getStringLiteralValue
    pub fn get_string_literal_value_ref(&self, t: TypeId) -> &str {
        match self.ty(t).as_literal_type().value.as_ref() {
            Some(LiteralValue::String(s)) => s,
            _ => panic!("interface conversion: interface {{}} is not string"),
        }
    }

    // PORT: perf, no Go function. True when the string literal type `t` has
    // a value with no `scanner_util::UNIT_MARKER`, so the value is its own
    // Go bytes and needs no `text_bytes`. Computed once per type.
    pub fn string_literal_go_plain(&self, t: TypeId) -> bool {
        let literal = self.ty(t).as_literal_type();
        *literal
            .go_plain
            .get_or_init(|| match literal.value.as_ref() {
                Some(LiteralValue::String(s)) => !crate::scanner_util::contains_unit_marker(s),
                _ => false,
            })
    }

    // Go: checker/checker.go:25938 getNumberLiteralValue
    pub fn get_number_literal_value(&self, t: TypeId) -> Number {
        match self.ty(t).as_literal_type().value.as_ref() {
            Some(LiteralValue::Number(n)) => *n,
            _ => panic!("interface conversion: interface {{}} is not jsnum.Number"),
        }
    }

    // Go: checker/checker.go:25942 getBigIntLiteralValue
    pub fn get_big_int_literal_value(&self, t: TypeId) -> PseudoBigInt {
        match self.ty(t).as_literal_type().value.as_ref() {
            Some(LiteralValue::PseudoBigInt(v)) => v.clone(),
            _ => panic!("interface conversion: interface {{}} is not jsnum.PseudoBigInt"),
        }
    }

    // Go: checker/checker.go:25946 getBooleanLiteralValue
    pub fn get_boolean_literal_value(&self, t: TypeId) -> bool {
        match self.ty(t).as_literal_type().value.as_ref() {
            Some(LiteralValue::Bool(b)) => *b,
            _ => panic!("interface conversion: interface {{}} is not bool"),
        }
    }

    // Go: checker/checker.go:25950 getEnumLiteralType
    pub fn get_enum_literal_type(
        &mut self,
        value: LiteralValue,
        enum_symbol: SymbolId,
        symbol: SymbolId,
    ) -> TypeId {
        let flags;
        match &value {
            LiteralValue::String(_) => {
                flags = TypeFlags::ENUM_LITERAL | TypeFlags::STRING_LITERAL;
            }
            LiteralValue::Number(v) => {
                flags = TypeFlags::ENUM_LITERAL | TypeFlags::NUMBER_LITERAL;
                // NaN cannot be used as a Go map key because NaN != NaN in IEEE 754,
                // so Go map lookups for NaN always miss. Cache NaN enum types separately by enum symbol.
                if v.is_nan() {
                    let mut t = self
                        .enum_nan_literal_types
                        .get(&enum_symbol)
                        .copied()
                        .unwrap_or_default();
                    if t.is_nil() {
                        t = self.new_literal_type(flags, Some(value.clone()), TypeId::NIL);
                        self.ty_mut(t).symbol = symbol;
                        self.enum_nan_literal_types.insert(enum_symbol, t);
                    }
                    return t;
                }
            }
            _ => panic!("Unhandled case in getEnumLiteralType"),
        }
        let key = EnumLiteralKey {
            enum_symbol,
            value: LiteralValueKey::from(&value),
        };
        let mut t = self
            .enum_literal_types
            .get(&key)
            .copied()
            .unwrap_or_default();
        if t.is_nil() {
            // (The key holds the text as well.)
            self.spend_value(Some(&value));
            t = self.new_literal_type(flags, Some(value), TypeId::NIL);
            self.ty_mut(t).symbol = symbol;
            self.enum_literal_types.insert(key, t);
        }
        t
    }

    /// The value of the bigint literal `text`, 0 once the program is out of work.
    pub(crate) fn big_int_of_literal(&self, text: &str, negative: bool) -> PseudoBigInt {
        self.spend(crate::jsnum::steps_of_big_int(text));
        if self.out_of_work() {
            return PseudoBigInt::default();
        }
        PseudoBigInt::new(&crate::jsnum::parse_pseudo_big_int(text), negative)
    }

    // Go: checker/checker.go:25981 isLiteralType
    pub fn is_literal_type(&self, t: TypeId) -> bool {
        let ty = self.ty(t);
        if ty.flags.intersects(TypeFlags::BOOLEAN) {
            return true;
        }
        if ty.flags.intersects(TypeFlags::UNION) {
            if ty.flags.intersects(TypeFlags::ENUM_LITERAL) {
                return true;
            }
            return ty.types().iter().all(|&u| self.is_unit_type(u));
        }
        self.is_unit_type(t)
    }

    // Go: checker/checker.go:25994 isNeitherUnitTypeNorNever
    pub fn is_neither_unit_type_nor_never(&self, t: TypeId) -> bool {
        !self
            .ty(t)
            .flags
            .intersects(TypeFlags::UNIT | TypeFlags::NEVER)
    }

    // Go: checker/checker.go:25998 isUnitType
    pub fn is_unit_type(&self, t: TypeId) -> bool {
        self.ty(t).flags.intersects(TypeFlags::UNIT)
    }

    // Go: checker/checker.go:26002 isUnitLikeType
    pub fn is_unit_like_type(&mut self, t: TypeId) -> bool {
        // Intersections that reduce to 'never' (e.g. 'T & null' where 'T extends {}') are not unit types.
        let t = self.get_base_constraint_or_type(t);
        // Scan intersections such that tagged literal types are considered unit types.
        if self.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
            return self
                .ty(t)
                .as_intersection_type()
                .union_or_intersection
                .types
                .iter()
                .any(|&u| self.is_unit_type(u));
        }
        self.is_unit_type(t)
    }

    // Go: checker/checker.go:26012 extractUnitType
    pub fn extract_unit_type(&self, t: TypeId) -> TypeId {
        if self.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
            let u = self
                .ty(t)
                .as_intersection_type()
                .union_or_intersection
                .types
                .iter()
                .copied()
                .find(|&u| self.is_unit_type(u))
                .unwrap_or_default();
            if u.is_some() {
                return u;
            }
        }
        t
    }

    // Go: checker/checker.go:26022 getBaseTypeOfLiteralType
    pub fn get_base_type_of_literal_type(&mut self, t: TypeId) -> TypeId {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::ENUM_LIKE) {
            return self.get_base_type_of_enum_like_type(t);
        } else if flags.intersects(
            TypeFlags::STRING_LITERAL | TypeFlags::TEMPLATE_LITERAL | TypeFlags::STRING_MAPPING,
        ) {
            return self.string_type;
        } else if flags.intersects(TypeFlags::NUMBER_LITERAL) {
            return self.number_type;
        } else if flags.intersects(TypeFlags::BIG_INT_LITERAL) {
            return self.bigint_type;
        } else if flags.intersects(TypeFlags::BOOLEAN_LITERAL) {
            return self.boolean_type;
        } else if flags.intersects(TypeFlags::UNION) {
            return self.get_base_type_of_literal_type_union(t);
        }
        t
    }

    // This like getBaseTypeOfLiteralType, but instead treats enum literals as strings/numbers instead
    // of returning their enum base type (which depends on the types of other literals in the enum).
    // Go: checker/checker.go:26042 getBaseTypeOfLiteralTypeForComparison
    pub fn get_base_type_of_literal_type_for_comparison(&mut self, t: TypeId) -> TypeId {
        let flags = self.ty(t).flags;
        if flags.intersects(
            TypeFlags::STRING_LITERAL | TypeFlags::TEMPLATE_LITERAL | TypeFlags::STRING_MAPPING,
        ) {
            return self.string_type;
        } else if flags.intersects(TypeFlags::NUMBER_LITERAL | TypeFlags::ENUM) {
            return self.number_type;
        } else if flags.intersects(TypeFlags::BIG_INT_LITERAL) {
            return self.bigint_type;
        } else if flags.intersects(TypeFlags::BOOLEAN_LITERAL) {
            return self.boolean_type;
        } else if flags.intersects(TypeFlags::UNION) {
            return self.map_type(t, &mut |c: &mut Checker, t: TypeId| {
                c.get_base_type_of_literal_type_for_comparison(t)
            });
        }
        t
    }

    // Go: checker/checker.go:26058 getBaseTypeOfEnumLikeType
    pub fn get_base_type_of_enum_like_type(&mut self, t: TypeId) -> TypeId {
        let flags = self.ty(t).flags;
        let symbol = self.ty(t).symbol;
        if flags.intersects(TypeFlags::ENUM_LIKE)
            && self.sym(symbol).flags.intersects(SymbolFlags::ENUM_MEMBER)
        {
            let parent = self.get_parent_of_symbol(symbol);
            return self.get_declared_type_of_symbol(parent);
        }
        t
    }

    // Go: checker/checker.go:26065 getBaseTypeOfLiteralTypeUnion
    pub fn get_base_type_of_literal_type_union(&mut self, t: TypeId) -> TypeId {
        let key = CachedTypeKey {
            kind: CachedTypeKind::LITERAL_UNION_BASE_TYPE,
            type_id: t,
        };
        if let Some(&cached) = self.cached_types.get(&key) {
            return cached;
        }
        let result = self.map_type(t, &mut |c: &mut Checker, t: TypeId| {
            c.get_base_type_of_literal_type(t)
        });
        self.cached_types.insert(key, result);
        result
    }

    // Go: checker/checker.go:26075 getWidenedLiteralType
    pub fn get_widened_literal_type(&mut self, t: TypeId) -> TypeId {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::ENUM_LIKE) && self.is_fresh_literal_type(t) {
            return self.get_base_type_of_enum_like_type(t);
        } else if flags.intersects(TypeFlags::STRING_LITERAL) && self.is_fresh_literal_type(t) {
            return self.string_type;
        } else if flags.intersects(TypeFlags::NUMBER_LITERAL) && self.is_fresh_literal_type(t) {
            return self.number_type;
        } else if flags.intersects(TypeFlags::BIG_INT_LITERAL) && self.is_fresh_literal_type(t) {
            return self.bigint_type;
        } else if flags.intersects(TypeFlags::BOOLEAN_LITERAL) && self.is_fresh_literal_type(t) {
            return self.boolean_type;
        } else if flags.intersects(TypeFlags::UNION) {
            return self.map_type(t, &mut |c: &mut Checker, t: TypeId| {
                c.get_widened_literal_type(t)
            });
        }
        t
    }

    // Go: checker/checker.go:26093 getWidenedUniqueESSymbolType
    pub fn get_widened_unique_es_symbol_type(&mut self, t: TypeId) -> TypeId {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::UNIQUE_ES_SYMBOL) {
            return self.es_symbol_type;
        } else if flags.intersects(TypeFlags::UNION) {
            return self.map_type(t, &mut |c: &mut Checker, t: TypeId| {
                c.get_widened_unique_es_symbol_type(t)
            });
        }
        t
    }

    // Go: checker/checker.go:26103 getWidenedLiteralLikeTypeForContextualType
    pub fn get_widened_literal_like_type_for_contextual_type(
        &mut self,
        t: TypeId,
        contextual_type: TypeId,
    ) -> TypeId {
        let mut t = t;
        if !self.is_literal_of_contextual_type(t, contextual_type) {
            let widened = self.get_widened_literal_type(t);
            t = self.get_widened_unique_es_symbol_type(widened);
        }
        self.get_regular_type_of_literal_type(t)
    }

    // Go: checker/checker.go:26110 isLiteralOfContextualType
    pub fn is_literal_of_contextual_type(
        &mut self,
        candidate_type: TypeId,
        contextual_type: TypeId,
    ) -> bool {
        if contextual_type.is_some() {
            let contextual_flags = self.ty(contextual_type).flags;
            if contextual_flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
                return (0..self.ty(contextual_type).types().len()).any(|i| {
                    let t = self.type_at(contextual_type, i);
                    self.is_literal_of_contextual_type(candidate_type, t)
                });
            }
            if contextual_flags.intersects(TypeFlags::INSTANTIABLE_NON_PRIMITIVE) {
                // If the contextual type is a type variable constrained to a primitive type, consider
                // this a literal context for literals of that primitive type. For example, given a
                // type parameter 'T extends string', infer string literal types for T.
                let mut constraint = self.get_base_constraint_of_type(contextual_type);
                if constraint.is_nil() {
                    constraint = self.unknown_type;
                }
                return self.maybe_type_of_kind(constraint, TypeFlags::STRING)
                    && self.maybe_type_of_kind(candidate_type, TypeFlags::STRING_LITERAL)
                    || self.maybe_type_of_kind(constraint, TypeFlags::NUMBER)
                        && self.maybe_type_of_kind(candidate_type, TypeFlags::NUMBER_LITERAL)
                    || self.maybe_type_of_kind(constraint, TypeFlags::BIG_INT)
                        && self.maybe_type_of_kind(candidate_type, TypeFlags::BIG_INT_LITERAL)
                    || self.maybe_type_of_kind(constraint, TypeFlags::ES_SYMBOL)
                        && self.maybe_type_of_kind(candidate_type, TypeFlags::UNIQUE_ES_SYMBOL)
                    || self.is_literal_of_contextual_type(candidate_type, constraint);
            }
            // If the contextual type is a literal of a particular primitive type, we consider this a
            // literal context for all literals of that primitive type.
            return contextual_flags.intersects(
                TypeFlags::STRING_LITERAL
                    | TypeFlags::INDEX
                    | TypeFlags::TEMPLATE_LITERAL
                    | TypeFlags::STRING_MAPPING,
            ) && self.maybe_type_of_kind(candidate_type, TypeFlags::STRING_LITERAL)
                || contextual_flags.intersects(TypeFlags::NUMBER_LITERAL)
                    && self.maybe_type_of_kind(candidate_type, TypeFlags::NUMBER_LITERAL)
                || contextual_flags.intersects(TypeFlags::BIG_INT_LITERAL)
                    && self.maybe_type_of_kind(candidate_type, TypeFlags::BIG_INT_LITERAL)
                || contextual_flags.intersects(TypeFlags::BOOLEAN_LITERAL)
                    && self.maybe_type_of_kind(candidate_type, TypeFlags::BOOLEAN_LITERAL)
                || contextual_flags.intersects(TypeFlags::UNIQUE_ES_SYMBOL)
                    && self.maybe_type_of_kind(candidate_type, TypeFlags::UNIQUE_ES_SYMBOL);
        }
        false
    }
}
