//! Optional and nullable forms of a type.

use crate::prelude::*;

impl<'a> Checker<'a> {
    // Go: checker/checker.go:19065 addOptionality
    pub fn add_optionality(&mut self, t: TypeId) -> TypeId {
        self.add_optionality_ex(t, false /*isProperty*/, true /*isOptional*/)
    }

    // Go: checker/checker.go:19069 addOptionalityEx
    pub fn add_optionality_ex(
        &mut self,
        t: TypeId,
        is_property: bool,
        is_optional: bool,
    ) -> TypeId {
        if self.strict_null_checks && is_optional {
            return self.get_optional_type(t, is_property);
        }
        t
    }

    // Go: checker/checker.go:19076 getOptionalType
    pub fn get_optional_type(&mut self, t: TypeId, is_property: bool) -> TypeId {
        debug_assert!(self.strict_null_checks);
        let missing_or_undefined = if is_property {
            self.undefined_or_missing_type
        } else {
            self.undefined_type
        };
        if t == missing_or_undefined
            || self.ty(t).flags.intersects(TypeFlags::UNION)
                && self.ty(t).types()[0] == missing_or_undefined
        {
            return t;
        }
        self.get_union_type(&[t, missing_or_undefined])
    }

    // Go: checker/checker.go:19086 getNullableType
    // Add undefined or null or both to a type if they are missing.
    pub fn get_nullable_type(&mut self, t: TypeId, flags: TypeFlags) -> TypeId {
        let missing = (flags & !self.ty(t).flags) & (TypeFlags::UNDEFINED | TypeFlags::NULL);
        if missing.is_empty() {
            return t;
        } else if missing == TypeFlags::UNDEFINED {
            let undefined_type = self.undefined_type;
            return self.get_union_type(&[t, undefined_type]);
        } else if missing == TypeFlags::NULL {
            let null_type = self.null_type;
            return self.get_union_type(&[t, null_type]);
        }
        let undefined_type = self.undefined_type;
        let null_type = self.null_type;
        self.get_union_type(&[t, undefined_type, null_type])
    }

    // Go: checker/checker.go:19099 GetNonNullableType
    pub fn get_non_nullable_type(&mut self, t: TypeId) -> TypeId {
        if self.strict_null_checks {
            return self.get_adjusted_type_with_facts(t, TypeFacts::NE_UNDEFINED_OR_NULL);
        }
        t
    }

    // Go: checker/checker.go:19106 IsNullableType
    pub fn is_nullable_type(&mut self, t: TypeId) -> bool {
        self.has_type_facts(t, TypeFacts::IS_UNDEFINED_OR_NULL)
    }

    // Go: checker/checker.go:19110 getNonNullableTypeIfNeeded
    pub fn get_non_nullable_type_if_needed(&mut self, t: TypeId) -> TypeId {
        if self.is_nullable_type(t) {
            return self.get_non_nullable_type(t);
        }
        t
    }

    // Go: checker/checker.go:21044 addOptionalTypeMarker
    pub fn add_optional_type_marker(&mut self, t: TypeId) -> TypeId {
        if self.strict_null_checks {
            let optional_type = self.optional_type;
            return self.get_union_type(&[t, optional_type]);
        }
        t
    }

    // Go: checker/checker.go:29688 getOptionalExpressionType
    pub fn get_optional_expression_type(&mut self, expr_type: TypeId, expression: Node) -> TypeId {
        if is_expression_of_optional_chain_root(self.ast, expression) {
            return self.get_non_nullable_type(expr_type);
        }
        if is_optional_chain(self.ast, expression) {
            return self.remove_optional_type_marker(expr_type);
        }
        expr_type
    }

    // Go: checker/checker.go:29699 removeOptionalTypeMarker
    pub fn remove_optional_type_marker(&mut self, t: TypeId) -> TypeId {
        if self.strict_null_checks {
            let optional_type = self.optional_type;
            return self.remove_type(t, optional_type);
        }
        t
    }

    // Go: checker/checker.go:29706 propagateOptionalTypeMarker
    pub fn propagate_optional_type_marker(
        &mut self,
        t: TypeId,
        node: Node,
        was_optional: bool,
    ) -> TypeId {
        if was_optional {
            if is_outermost_optional_chain(self.ast, node) {
                return self.get_optional_type(t, false);
            }
            return self.add_optional_type_marker(t);
        }
        t
    }

    // Go: checker/checker.go:29716 removeMissingType
    pub fn remove_missing_type(&mut self, t: TypeId, is_optional: bool) -> TypeId {
        if self.exact_optional_property_types && is_optional {
            let missing_type = self.missing_type;
            return self.remove_type(t, missing_type);
        }
        t
    }

    // Go: checker/checker.go:29723 removeMissingOrUndefinedType
    pub fn remove_missing_or_undefined_type(&mut self, t: TypeId) -> TypeId {
        if self.exact_optional_property_types {
            let missing_type = self.missing_type;
            return self.remove_type(t, missing_type);
        }
        self.get_type_with_facts(t, TypeFacts::NE_UNDEFINED)
    }

    // Go: checker/checker.go:29730 removeDefinitelyFalsyTypes
    pub fn remove_definitely_falsy_types(&mut self, t: TypeId) -> TypeId {
        self.filter_type(t, &mut |c: &mut Checker, t: TypeId| {
            c.has_type_facts(t, TypeFacts::TRUTHY)
        })
    }

    // Go: checker/checker.go:29734 extractDefinitelyFalsyTypes
    pub fn extract_definitely_falsy_types(&mut self, t: TypeId) -> TypeId {
        self.map_type(t, &mut |c: &mut Checker, t: TypeId| {
            c.get_definitely_falsy_part_of_type(t)
        })
    }

    // Go: checker/checker.go:29738 getDefinitelyFalsyPartOfType
    pub fn get_definitely_falsy_part_of_type(&mut self, t: TypeId) -> TypeId {
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::STRING) {
            return self.empty_string_type;
        }
        if flags.intersects(TypeFlags::NUMBER) {
            return self.zero_type;
        }
        if flags.intersects(TypeFlags::BIG_INT) {
            return self.zero_big_int_type;
        }
        if t == self.regular_false_type
            || t == self.false_type
            || flags.intersects(
                TypeFlags::VOID
                    | TypeFlags::UNDEFINED
                    | TypeFlags::NULL
                    | TypeFlags::ANY_OR_UNKNOWN,
            )
            || flags.intersects(TypeFlags::STRING_LITERAL)
                && self.get_string_literal_value_ref(t).is_empty()
            || flags.intersects(TypeFlags::NUMBER_LITERAL)
                && self.get_number_literal_value(t).0 == 0.0
            || flags.intersects(TypeFlags::BIG_INT_LITERAL) && self.is_zero_big_int(t)
        {
            return t;
        }
        self.never_type
    }
}
