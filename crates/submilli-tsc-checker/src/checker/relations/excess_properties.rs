//! Weak types and the known property checks of excess property errors.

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
    // Go: checker/relater.go:679 isWeakType
    // A type is 'weak' if it is an object type with at least one optional property
    // and no required properties, call/construct signatures or index signatures
    pub fn is_weak_type(&mut self, t: TypeId) -> bool {
        let ty = self.ty(t);
        if ty.flags.intersects(TypeFlags::OBJECT) {
            // PERF: a resolved type reads its members here; the rest is out
            // of line.
            if !ty.object_flags.intersects(ObjectFlags::MEMBERS_RESOLVED) {
                return self.is_weak_unresolved_object_type(t);
            }
            return self.is_weak_resolved_object_type(t);
        }
        if self.ty(t).flags.intersects(TypeFlags::SUBSTITUTION) {
            let base_type = self.ty(t).as_substitution_type().base_type;
            return self.is_weak_type(base_type);
        }
        if self.ty(t).flags.intersects(TypeFlags::INTERSECTION) {
            for i in 0..self.ty(t).types().len() {
                if !self.is_weak_type(self.type_at(t, i)) {
                    return false;
                }
            }
            return true;
        }
        false
    }

    /// `is_weak_type` of an object type whose members are not resolved.
    #[inline(never)]
    fn is_weak_unresolved_object_type(&mut self, t: TypeId) -> bool {
        self.resolve_structured_type_members(t);
        self.is_weak_resolved_object_type(t)
    }

    /// `is_weak_type` of a resolved object type.
    // PORT: the resolved members are read in place, not copied.
    #[inline(always)]
    fn is_weak_resolved_object_type(&self, t: TypeId) -> bool {
        let resolved = self.ty(t).as_structured_type();
        resolved.signatures().is_empty()
            && resolved.index_infos().is_empty()
            && !resolved.properties.is_empty()
            && resolved
                .properties
                .iter()
                .all(|&p| self.sym(p).flags.intersects(SymbolFlags::OPTIONAL))
    }

    // Go: checker/relater.go:695 hasCommonProperties
    // PORT: no `isComparingJsxAttributes` parameter (JSX is deleted, R-11).
    pub fn has_common_properties(&mut self, source: TypeId, target: TypeId) -> bool {
        for prop in self.get_properties_of_type(source) {
            let name = self.sym(prop).name.clone();
            if self.is_known_property(target, &name) {
                return true;
            }
        }
        // SUBMILLI INTERVENTION (O-95): what an array or an iterator has for
        // the prelude's `Iterable#iterator` is a common member.
        self.hook_common_iterable_member(source, target)
    }

    // Go: checker/relater.go:717 isKnownProperty
    /**
     * Check if a property with the given name is known anywhere in the given type. In an object type, a property
     * is considered known if
     * 1. the object type is empty and the check is for assignability, or
     * 2. if the object type has index signatures, or
     * 3. if the property is actually declared in the object type
     *    (this means that 'toString', for example, is not usually a known property).
     * 4. In a union or intersection type,
     *    a property is considered known if it is known in any constituent type.
     * @param targetType a type to search a given name in
     * @param name a property name to search
     */
    // PORT: no `isComparingJsxAttributes` parameter (JSX is deleted, R-11).
    // PERF (jsxname1): `name` is the property symbol's `Name`, so the member
    // lookups compare name ids.
    pub fn is_known_property(&mut self, target_type: TypeId, name: &Name) -> bool {
        if self.ty(target_type).flags.intersects(TypeFlags::OBJECT) {
            // For backwards compatibility a symbol-named property is satisfied by a string index signature. This
            // is incorrect and inconsistent with element access expressions, where it is an error, so eventually
            // we should remove this exception.
            if self
                .get_property_of_object_type(target_type, name)
                .is_some()
                || self
                    .get_applicable_index_info_for_name(target_type, self.ast.names.text(name))
                    .is_some()
                || is_late_bound_name(self.ast.names.text(name)) && {
                    let string_type = self.string_type;
                    self.get_index_info_of_type(target_type, string_type)
                        .is_some()
                }
            {
                return true;
            }
        }
        if self
            .ty(target_type)
            .flags
            .intersects(TypeFlags::SUBSTITUTION)
        {
            let base_type = self.ty(target_type).as_substitution_type().base_type;
            return self.is_known_property(base_type, name);
        }
        if self
            .ty(target_type)
            .flags
            .intersects(TypeFlags::UNION_OR_INTERSECTION)
            && self.is_excess_property_check_target(target_type)
        {
            // SUBMILLI INTERVENTION (O-130): the members searched, charged
            // within a charged analysis (`charge_member_visits`); Go:
            // isKnownProperty.
            let members = self.ty(target_type).types().len();
            self.charge_member_visits(members);
            for i in 0..self.ty(target_type).types().len() {
                let t = self.type_at(target_type, i);
                if self.is_known_property(t, name) {
                    return true;
                }
            }
        }
        false
    }

    // Go: checker/relater.go:747 isExcessPropertyCheckTarget
    pub fn is_excess_property_check_target(&self, t: TypeId) -> bool {
        let ty = self.ty(t);
        ty.flags.intersects(TypeFlags::OBJECT)
            && !ty
                .object_flags
                .intersects(ObjectFlags::OBJECT_LITERAL_PATTERN_WITH_COMPUTED_PROPERTIES)
            || ty.flags.intersects(TypeFlags::NON_PRIMITIVE)
            || ty.flags.intersects(TypeFlags::SUBSTITUTION)
                && self.is_excess_property_check_target(ty.as_substitution_type().base_type)
            || ty.flags.intersects(TypeFlags::UNION)
                && ty
                    .types()
                    .iter()
                    .any(|&t| self.is_excess_property_check_target(t))
            || ty.flags.intersects(TypeFlags::INTERSECTION)
                && ty
                    .types()
                    .iter()
                    .all(|&t| self.is_excess_property_check_target(t))
    }
}
