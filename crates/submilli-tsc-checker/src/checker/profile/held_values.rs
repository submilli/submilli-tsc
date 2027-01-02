//! What the lowering asks of a value that is, or has in it, an element of an empty array
//! (INT-574, I-3986, I-3779; D-2198): `const c = (o = []); const h = w ? c[0]! : "none";` of an
//! `o: (string | number)[]`.
//!
//! TypeScript's type of the element is `never`, and that of `h` a `string`, which the value is
//! not: the array's holder says what it is. The program is right where each use takes that
//! ([`super::empty_uses`]), and the tree that gives the value TypeScript's type is then read by a
//! back end that believes it. This module gives the types of the holder, once all files are
//! checked and every reader is known.
//!
//! What it does not own: who holds the array ([`super::held_empties`]), and which reads of the
//! tree are at the type of the holder (the lowering's `held_elements`).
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

use super::held_empties::{DEPTH, HeldPart, Holder};
use crate::prelude::*;

/// The elements of an empty array that a value is or has in it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct HeldElements {
    /// The types that the holders of the array give the value itself, where it may be an element.
    pub types: Vec<TypeId>,
    /// Whether the value may have an element, or an array of them, in it.
    pub is_within: bool,
}

impl HeldElements {
    /// Whether TypeScript's type says all of the value.
    pub fn is_none(&self) -> bool {
        self.types.is_empty() && !self.is_within
    }
}

impl Checker<'_> {
    /// The elements of an empty array that `value` may be or have in it.
    pub fn elements_held_at(&mut self, value: Node) -> HeldElements {
        if !self.may_hold_an_empty_array(value) {
            return HeldElements::default();
        }
        self.begin_query();
        self.deciding(|c| {
            let found = c.empties_at(value);
            c.elements_among(found)
        })
    }

    /// [`Checker::elements_held_at`] of what `declaration`, a name of a variable's pattern or of
    /// a parameter's, is given.
    pub fn elements_held_by(&mut self, declaration: Node) -> HeldElements {
        if !self.is_any_given() {
            return HeldElements::default();
        }
        self.begin_query();
        self.deciding(|c| {
            let found = c.once_followed(|c| c.empties_declared(declaration).to_vec());
            c.elements_among(found)
        })
    }

    /// Whether `value` has an element of an empty array in it, or an array of them: where it has,
    /// whether such an element, or one a member below the part that has it, may be the `undefined`
    /// of its holder.
    pub fn is_undefined_held_within(&mut self, value: Node) -> Option<bool> {
        if !self.may_hold_an_empty_array(value) {
            return None;
        }
        self.begin_query();
        self.deciding(|c| {
            let found = c.empties_at(value);
            let mut is_undefined = None;
            for held in found {
                let of_a_member = !c.is_never(held.own);
                let is_within = !held.way.is_empty() || of_a_member;
                if held.is_cast || !is_within {
                    continue;
                }
                let is_held = is_undefined == Some(true)
                    || c.types_at_the_holder(&held).into_iter().any(|ty| {
                        if of_a_member {
                            c.may_a_member_be_undefined(ty)
                        } else {
                            c.may_be_undefined(ty)
                        }
                    });
                is_undefined = Some(is_held);
            }
            is_undefined
        })
    }

    /// Whether a value of the type `ty` may be `undefined`.
    pub fn may_be_undefined(&self, ty: TypeId) -> bool {
        self.maybe_type_of_kind(
            ty,
            TypeFlags::UNDEFINED | TypeFlags::VOID | TypeFlags::ANY_OR_UNKNOWN,
        )
    }

    /// [`Checker::may_be_undefined`] of a member of `ty`.
    fn may_a_member_be_undefined(&mut self, ty: TypeId) -> bool {
        let indexed = self.get_index_infos_of_type(ty);
        if indexed
            .iter()
            .any(|&info| self.may_be_undefined(self.index_info(info).value_type))
        {
            return true;
        }
        self.get_properties_of_type(ty).iter().any(|&member| {
            let ty = self.get_type_of_symbol(member);
            self.may_be_undefined(ty)
        })
    }

    /// The elements of the parts `found` of a value.
    fn elements_among(&mut self, found: Vec<HeldPart>) -> HeldElements {
        let mut elements = HeldElements::default();
        for held in found {
            // (What a cast names is tested there.)
            if held.is_cast {
                continue;
            }
            if !held.way.is_empty() || !self.is_never(held.own) {
                elements.is_within = true;
                continue;
            }
            for ty in self.types_at_the_holder(&held) {
                if !elements.types.contains(&ty) {
                    elements.types.push(ty);
                }
            }
        }
        elements
    }

    /// The types that the holder of `held`, an element, gives it: of an array that a variable
    /// alone holds, those that its readers put there.
    fn types_at_the_holder(&mut self, held: &HeldPart) -> Vec<TypeId> {
        match held.holder {
            Holder::NoOne => Vec::new(),
            Holder::Place => vec![held.place],
            Holder::Readers(reader) => self
                .elements_put(reader, self.never_type)
                .into_iter()
                .map(|element| {
                    let mapper = self.new_simple_type_mapper(reader, element);
                    self.type_read(held.place, mapper, DEPTH)
                })
                .collect(),
        }
    }
}
