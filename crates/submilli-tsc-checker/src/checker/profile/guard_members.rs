//! Row `guard-drops-member` (the operator's O-437, D-1448; PRF-112, D-1331):
//! which members of a union a guard's `true` leaves.
//!
//! TypeScript narrows a union by a guard to the members that are of its type
//! already, or that it is of, and leaves out each other, though its value may
//! pass the guard as well: of a `B | C` whose `y` is `number | null` in both,
//! an earlier test may have made the first `B & { y: number }`, and a guard `v
//! is { y: number }` then leaves that one alone. Here such a member stays,
//! narrowed to both types.
//!
//! What it does not own, and stays TypeScript's: what a guard leaves where no
//! member is of its type; what `instanceof` leaves (a class's instances are
//! known by their class); and a member that is a type variable, which may be of
//! any guard's type (`Array.isArray(x)` of an `x: T | T[]` leaves the `T[]`,
//! row `guard-drops-type-parameter`, O-483).
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

impl Checker<'_> {
    /// What a guard of the type `guarded` leaves of the union `matching`, of
    /// which TypeScript leaves `related`: with it each member that is related
    /// to `guarded` neither way but is comparable to it, as both.
    pub(crate) fn hook_members_of_guard(
        &mut self,
        matching: TypeId,
        guarded: TypeId,
        related: TypeId,
    ) -> TypeId {
        if self.compiler_options.submilli_scope().is_none()
            || !self.ty(matching).flags.intersects(TypeFlags::UNION)
        {
            return related;
        }
        let mut left = vec![related];
        for member in self.ty(matching).types().to_vec() {
            if self.may_pass_unrelated(member, guarded) {
                left.push(self.get_intersection_type(&[member, guarded]));
            }
        }
        if left.len() == 1 {
            return related;
        }
        self.get_union_type(&left)
    }

    /// Whether a value of `member`, which TypeScript leaves out where a guard
    /// of the type `guarded` is true, may be of that type. (An instance of a
    /// class is none of another's: row `nominal-classes`, O-30.)
    fn may_pass_unrelated(&mut self, member: TypeId, guarded: TypeId) -> bool {
        !self.maybe_type_of_kind(member, TypeFlags::INSTANTIABLE)
            && !(self.is_class_instance(member) && self.is_class_instance(guarded))
            && !self.is_type_strict_subtype_of(member, guarded)
            && !self.is_type_strict_subtype_of(guarded, member)
            && !self.is_type_subtype_of(member, guarded)
            && !self.is_type_subtype_of(guarded, member)
            && self.is_type_comparable_to(member, guarded)
    }
}
