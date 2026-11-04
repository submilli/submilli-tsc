//! Whether a type or its constraint is of a kind.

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

impl<'a> Checker<'a> {
    // Return true if type might be of the given kind. A union or intersection type might be of a given
    // kind if at least one constituent type is of the given kind.
    // Go: checker/checker.go:28211 maybeTypeOfKind
    // PERF: unionfn1. It only reads flags and lists, so it takes `&self` and
    // loops over the list in place. For a constituent that is not a union or
    // intersection, Go's recursive call is its flags test, so the loop tests
    // the flags here and only a nested union or intersection recurses.
    pub fn maybe_type_of_kind(&self, t: TypeId, kind: TypeFlags) -> bool {
        let ty = self.ty(t);
        if ty.flags.intersects(kind) {
            return true;
        }
        if ty.flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
            for &m in ty.types() {
                let flags = self.ty(m).flags;
                if flags.intersects(kind)
                    || (flags.intersects(TypeFlags::UNION_OR_INTERSECTION)
                        && self.maybe_type_of_kind(m, kind))
                {
                    return true;
                }
            }
        }
        false
    }

    // Go: checker/checker.go:28225 maybeTypeOfKindConsideringBaseConstraint
    pub fn maybe_type_of_kind_considering_base_constraint(
        &mut self,
        t: TypeId,
        kind: TypeFlags,
    ) -> bool {
        if self.maybe_type_of_kind(t, kind) {
            return true;
        }
        let base_constraint = self.get_base_constraint_or_type(t);
        base_constraint.is_some() && self.maybe_type_of_kind(base_constraint, kind)
    }

    // Go: checker/checker.go:28233 allTypesAssignableToKind
    pub fn all_types_assignable_to_kind(&mut self, source: TypeId, kind: TypeFlags) -> bool {
        self.all_types_assignable_to_kind_ex(source, kind, false)
    }

    // Go: checker/checker.go:28237 allTypesAssignableToKindEx
    pub fn all_types_assignable_to_kind_ex(
        &mut self,
        source: TypeId,
        kind: TypeFlags,
        strict: bool,
    ) -> bool {
        if self.ty(source).flags.intersects(TypeFlags::UNION) {
            return (0..self.ty(source).types().len()).all(|i| {
                let sub_type = self.type_at(source, i);
                self.all_types_assignable_to_kind_ex(sub_type, kind, strict)
            });
        }
        self.is_type_assignable_to_kind_ex(source, kind, strict)
    }

    // Go: checker/checker.go:28246 isTypeAssignableToKind
    pub fn is_type_assignable_to_kind(&mut self, source: TypeId, kind: TypeFlags) -> bool {
        self.is_type_assignable_to_kind_ex(source, kind, false)
    }

    // Go: checker/checker.go:28250 isTypeAssignableToKindEx
    pub fn is_type_assignable_to_kind_ex(
        &mut self,
        source: TypeId,
        kind: TypeFlags,
        strict: bool,
    ) -> bool {
        let source_flags = self.ty(source).flags;
        if source_flags.intersects(kind) {
            return true;
        }
        if strict
            && source_flags.intersects(
                TypeFlags::ANY_OR_UNKNOWN
                    | TypeFlags::VOID
                    | TypeFlags::UNDEFINED
                    | TypeFlags::NULL,
            )
        {
            return false;
        }
        (kind.intersects(TypeFlags::NUMBER_LIKE) && {
            let target = self.number_type;
            self.is_type_assignable_to(source, target)
        }) || (kind.intersects(TypeFlags::BIG_INT_LIKE) && {
            let target = self.bigint_type;
            self.is_type_assignable_to(source, target)
        }) || (kind.intersects(TypeFlags::STRING_LIKE) && {
            let target = self.string_type;
            self.is_type_assignable_to(source, target)
        }) || (kind.intersects(TypeFlags::BOOLEAN_LIKE) && {
            let target = self.boolean_type;
            self.is_type_assignable_to(source, target)
        }) || (kind.intersects(TypeFlags::VOID) && {
            let target = self.void_type;
            self.is_type_assignable_to(source, target)
        }) || (kind.intersects(TypeFlags::NEVER) && {
            let target = self.never_type;
            self.is_type_assignable_to(source, target)
        }) || (kind.intersects(TypeFlags::NULL) && {
            let target = self.null_type;
            self.is_type_assignable_to(source, target)
        }) || (kind.intersects(TypeFlags::UNDEFINED) && {
            let target = self.undefined_type;
            self.is_type_assignable_to(source, target)
        }) || (kind.intersects(TypeFlags::ES_SYMBOL) && {
            let target = self.es_symbol_type;
            self.is_type_assignable_to(source, target)
        }) || (kind.intersects(TypeFlags::NON_PRIMITIVE) && {
            let target = self.non_primitive_type;
            self.is_type_assignable_to(source, target)
        })
    }

    // Go: checker/checker.go:28269 isConstEnumObjectType
    pub fn is_const_enum_object_type(&self, t: TypeId) -> bool {
        let ty = self.ty(t);
        ty.object_flags.intersects(ObjectFlags::ANONYMOUS)
            && ty.symbol.is_some()
            && self.is_const_enum_symbol(ty.symbol)
    }

    // Go: checker/checker.go:28273 isConstEnumSymbol
    pub fn is_const_enum_symbol(&self, symbol: SymbolId) -> bool {
        self.sym(symbol).flags.intersects(SymbolFlags::CONST_ENUM)
    }
}
