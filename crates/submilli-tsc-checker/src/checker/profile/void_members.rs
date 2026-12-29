//! A value typed `void`, or a union with it, tested for `undefined` or by
//! truth (PRF-052), in `submilli` mode, row `void-member-narrowing`
//! (O-254): a function that returns a value may stand for one of the
//! result `void`, so a value typed `void` may be any, where TypeScript's
//! tests take it for `undefined`.
//!
//! - `hook_void_facts`: `void` passes a test for not `undefined`, for
//!   neither `null` nor `undefined`, and for truthy, as it passes the
//!   opposite ones at the pin. So `v !== undefined`, `v ?? d`, `v?.x`, `v!`,
//!   `if (v)`, `v || d` and a default (`{ a = d }`) leave `void` in the type.
//! - `hook_void_kept`: such a test leaves the member `void` itself, where
//!   the pin's code for a type that may be `undefined` would make it
//!   `void & {}`.
//!
//! - `hook_void_left_out` and `hook_for_in_object`: where TypeScript asks
//!   the same facts and nothing is tested, `void` leaves the type as at the
//!   pin: a spread (`{ ...f() }`) and an object's rest, a `for…in`'s object,
//!   a contextual type, a callback's, an optional property's.
//!
//! And a test that an object may pass, row `void-object-test` (O-586;
//! PRF-159, D-1516):
//!
//! - `hook_void_of_type_name`: `typeof v === "object"` and `"function"` leave
//!   `void` too, and so does a primitive's name where no other member of the
//!   type passes it (TypeScript leaves `never`). Where one does (`string |
//!   void` at `"string"`) the test is TypeScript's: the value is a string.
//! - `hook_beside_void`: `"a" in v` leaves it.
//!
//! What it does not own: the ways a union with `void` comes to a variable's
//! written type (row `void-position`, a rule of the layer).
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
    /// The facts of the type `void`: the pin's, and in `submilli` mode those
    /// of a value that is not `undefined` too.
    pub(crate) fn hook_void_facts(&self) -> TypeFacts {
        if self.compiler_options.submilli_scope().is_none() {
            return TypeFacts::VOID_FACTS;
        }
        TypeFacts::VOID_FACTS
            | TypeFacts::NE_UNDEFINED
            | TypeFacts::NE_UNDEFINED_OR_NULL
            | TypeFacts::TRUTHY
    }

    /// The type `t` as TypeScript reads it for the value that is there,
    /// where no test is of it (a spread, a contextual type, a callback's
    /// type): in `submilli` mode without `void`, which `hook_void_facts`
    /// would leave in it.
    pub(crate) fn hook_void_left_out(&mut self, t: TypeId) -> TypeId {
        if self.compiler_options.submilli_scope().is_none() {
            return t;
        }
        self.remove_type(t, self.void_type)
    }

    /// The object of a `for…in`, a `t`: the same where TypeScript takes the
    /// value that is there of it (`getNonNullableTypeIfNeeded`).
    pub(crate) fn hook_for_in_object(&mut self, t: TypeId) -> TypeId {
        if self.compiler_options.submilli_scope().is_none() || !self.is_nullable_type(t) {
            return t;
        }
        self.hook_void_left_out(t)
    }

    /// The type `t` holds where a test for `facts` passes
    /// (`get_adjusted_type_with_facts`), where `t` is `void` or a union with
    /// it: `void` itself if it passes, beside what the test makes of the
    /// others; `None` for any other type, and in `pin` mode.
    pub(crate) fn hook_void_kept(&mut self, t: TypeId, facts: TypeFacts) -> Option<TypeId> {
        if self.compiler_options.submilli_scope().is_none() {
            return None;
        }
        let void = self.void_type;
        let rest = self.remove_type(t, void);
        if rest == t {
            return None;
        }
        let narrowed = self.get_adjusted_type_with_facts(rest, facts);
        if !self.has_type_facts(void, facts) {
            return Some(narrowed);
        }
        if narrowed == rest {
            return Some(t);
        }
        Some(self.get_union_type(&[narrowed, void]))
    }
    /// What `typeof v === type_name` leaves of a `t` that is `void` or a union
    /// with it: what it leaves of the others, and `void` unless the value is
    /// one of theirs; `None` for any other type, for the name `undefined`,
    /// whose test TypeScript has right, and in `pin` mode.
    pub(crate) fn hook_void_of_type_name(&mut self, t: TypeId, type_name: &str) -> Option<TypeId> {
        if type_name == "undefined" {
            return None;
        }
        let rest = self.hook_beside_void(t)?;
        let void = self.void_type;
        let narrowed = self.narrow_type_by_type_name(rest, type_name);
        let may_be_an_object = matches!(type_name, "object" | "function");
        if !may_be_an_object && !self.ty(narrowed).flags.intersects(TypeFlags::NEVER) {
            return Some(narrowed);
        }
        Some(self.get_union_type(&[narrowed, void]))
    }

    /// The rest of a `t` that is `void` or a union with it, which a test by
    /// `in` narrows alone, as it leaves `void` in either branch; `None` for
    /// any other type, and in `pin` mode.
    pub(crate) fn hook_beside_void(&mut self, t: TypeId) -> Option<TypeId> {
        if self.compiler_options.submilli_scope().is_none() {
            return None;
        }
        let rest = self.remove_type(t, self.void_type);
        (rest != t).then_some(rest)
    }
}
