//! The overload that a call passes over for an empty object (row
//! `routed-primitive-view`, O-597; D-2030).
//!
//! The strict check never changes which overload the pin chose
//! ([`super::relations`]), but for this row: TypeScript takes a `{}`, which may
//! hold a primitive, at a type of index signatures, so it stops at the first
//! overload of `Object.values(c)` of a `c: {}`, the record's, where the next
//! takes any object. That overload is no match in `submilli` mode, as it is none
//! to TypeScript of an argument that it does not relate: the call is of the next
//! that the pin finds among the others, whose result it has. Where none takes the
//! arguments, the pin's choice stands, and the strict check of the call reports
//! its error.
//!
//! A value that may be an object written in the program is told as the file's
//! check ends (`const c = {}; Object.values(c)`), when the call has its type. The
//! next overload is then taken only where the call has the same type by it, so
//! that nothing rests on what is told later.
//!
//! A function written as an argument keeps the parameters' types that the first
//! overload gave it, as the pin's check of an argument does at the one it chose:
//! where the next asks for others, the call is refused as before.
//!
//! What it does not own: an overload that another row refuses an argument of,
//! which is still the error of the overload that the pin chose.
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

use super::relations::{Applicable, Outcome, ROUTED_PRIMITIVE_VIEW};
use crate::checker::calls::resolution::CallState;
use crate::prelude::*;

/// What the strict check says of the arguments of a call at an overload.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Taken {
    /// It takes them, or another row than this one refuses one.
    Kept,
    /// It refuses an empty object at a type of index signatures.
    EmptyObjectRefused,
    /// An argument is not told yet, and one may be an empty object.
    NotTold,
}

impl Checker<'_> {
    /// Row `routed-primitive-view` (O-597, D-2030): the overload that the call
    /// `s`, for which the pin chose `chosen`, is of: `chosen`, but where that
    /// takes an empty object at a type of index signatures and another overload
    /// takes the arguments. Its applicability check is then the one that
    /// [`Checker::strict_check_call`] relates again.
    pub(crate) fn hook_overload_past_empty_object(
        &mut self,
        s: &mut CallState,
        chosen: SignatureId,
    ) -> SignatureId {
        // (A run in progress is not to be nested, `defers_nested`.)
        if self.compiler_options.submilli_scope().is_none()
            || s.candidates.len() < 2
            || self.is_in_strict_run()
        {
            return chosen;
        }
        let Some(first) = self.take_applicable(s.node, chosen) else {
            return chosen;
        };
        let taken = self.taken_by(s, &first);
        if taken != Taken::Kept
            && let Some((next, applicable)) = self.next_overload(s, chosen, taken)
        {
            self.keep_applicable(applicable);
            return next;
        }
        self.keep_applicable(first);
        chosen
    }

    /// What the strict check says of the arguments at the overload of
    /// `applicable`, which the pin takes them at.
    fn taken_by(&mut self, s: &CallState, applicable: &Applicable) -> Taken {
        // (Most are taken whoever else holds them.)
        let pairs = applicable.types();
        if pairs
            .iter()
            .all(|&(source, target)| self.holds_of_any_value(source, target))
        {
            return Taken::Kept;
        }
        match self.ask_overload(s, applicable) {
            (Outcome::Reported, Some(ROUTED_PRIMITIVE_VIEW)) => Taken::EmptyObjectRefused,
            (Outcome::Undecided, _)
                if pairs
                    .iter()
                    .any(|&(source, _)| self.may_be_an_empty_object(source)) =>
            {
                Taken::NotTold
            }
            _ => Taken::Kept,
        }
    }

    /// Whether a member of `ty` is an empty object type, but a class's.
    fn may_be_an_empty_object(&mut self, ty: TypeId) -> bool {
        self.union_members(ty).into_iter().any(|member| {
            self.ty(member).flags.intersects(TypeFlags::OBJECT)
                && !self.is_class_instance(member)
                && self.is_empty_object_type(member)
        })
    }

    /// The overload of the call `s` that the pin chooses among those after
    /// `chosen` is left out, and the next of these, up to the first that the
    /// strict check finds no error of; where `taken` says that `chosen` may
    /// still take the arguments, only one that surely does and by which the call
    /// has the same type.
    fn next_overload(
        &mut self,
        s: &mut CallState,
        chosen: SignatureId,
        taken: Taken,
    ) -> Option<(SignatureId, Applicable)> {
        let result = self.get_return_type_of_signature(chosen);
        let mut passed = chosen;
        loop {
            // (Each turn leaves one out.)
            let position = s.candidates.iter().position(|&one| one == passed)?;
            s.candidates.remove(position);
            let next = self.choose_among(s)?;
            let applicable = self.take_applicable(s.node, next)?;
            let (outcome, _) = self.ask_overload(s, &applicable);
            let serves = match taken {
                Taken::NotTold => {
                    (outcome == Outcome::Held
                        || outcome == Outcome::Undecided && self.takes_any_value(&applicable))
                        && self.get_return_type_of_signature(next) == result
                }
                Taken::Kept | Taken::EmptyObjectRefused => outcome != Outcome::Reported,
            };
            if serves {
                return Some((next, applicable));
            }
            passed = next;
        }
    }

    /// Whether each parameter of `applicable` takes whatever the pin relates to it,
    /// as no more is known of it there: one of an empty object type, or one whose
    /// relation holds of any value.
    fn takes_any_value(&mut self, applicable: &Applicable) -> bool {
        applicable.types().into_iter().all(|(source, target)| {
            let is_of_any = self.ty(target).flags.intersects(TypeFlags::OBJECT)
                && self.may_be_an_empty_object(target);
            is_of_any || self.holds_of_any_value(source, target)
        })
    }

    /// The pin's choice among the candidates left of the call `s`, as
    /// `resolveCall` makes it.
    fn choose_among(&mut self, s: &mut CallState) -> Option<SignatureId> {
        let passes = [
            (s.candidates.len() > 1).then(|| self.subtype_relation.clone()),
            (!s.candidates.is_empty()).then(|| self.assignable_relation.clone()),
        ];
        self.call_resolution_stack.push(s.node);
        let mut next = SignatureId::NIL;
        for relation in passes.into_iter().flatten() {
            if next.is_nil() {
                next = self.choose_overload(s, &relation);
            }
        }
        self.call_resolution_stack.pop();
        Some(next).filter(|next| next.is_some())
    }
}
