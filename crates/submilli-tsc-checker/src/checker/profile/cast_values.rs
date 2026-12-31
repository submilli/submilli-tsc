//! Whether the type that a cast names tells the value it is of (PRF-368,
//! D-1882): `f({ fs: ["a"] as ("a" | "b")[] })`, of an `fs: string[]`.
//!
//! Rows `array-invariance` (O-20), `writable-member-invariance` (O-21),
//! `optional-member-width` (O-33) and `index-variance` (O-47) relate a value
//! that its site alone holds by what is written there ([`super::fresh_values`]).
//! A cast is no other holder of what it is of, so the array above is related as
//! the one that is written. But a cast may say of a value what is not so, and
//! the program goes on by what it says. So it is taken for what it is of only
//! where a variable declared with the type it names could be given that value,
//! by the rows too, and where that type then tells no less of it, at any depth:
//!
//! - each member that the value has, the type lists. One that it leaves out is
//!   seen by nobody: `{ ...({ a: 1, b: 2 } as { a: number }) }` has a `b` that its
//!   type does not say;
//! - no part of the value is one that the type says is only read. A program that
//!   writes `readonly` means it (row `readonly-member-view`, O-22).
//!
//! Any other cast has the type that it names, as another place may hold it. So
//! has one that a function returns, while this is asked of the cast of a value
//! that holds the function: no question begins within another, however many
//! classes return casts of each other's instances, and none is answered by where
//! it was asked from.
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

/// Most parts of one value that are compared with those of a cast's type; past
/// it the value has the cast's type.
const STEPS: usize = 16_384;

/// How deep the parts of a value are compared.
const DEPTH: usize = 16;

impl Checker<'_> {
    /// Whether the type `named`, which a cast names, tells the value it is of,
    /// of the built type `made` (the module documentation).
    pub(super) fn is_told_by_its_cast(&mut self, made: TypeId, named: TypeId) -> bool {
        // (As the initializer of a variable declared with the type.)
        let site = self.enter_no_site();
        self.strict_check.names_casts = true;
        // (A value that is being followed around the cast is followed here anew.)
        let around = std::mem::take(&mut self.strict_check.fresh.building);
        let told = self.is_strictly_related(made, named)
            && self.tells_each_part(made, named, &mut { STEPS }, DEPTH);
        self.strict_check.fresh.building = around;
        self.leave_no_site(site);
        told
    }

    /// Whether `named` tells each part of a value of the type `made`, which is
    /// related to it.
    fn tells_each_part(
        &mut self,
        made: TypeId,
        named: TypeId,
        steps: &mut usize,
        depth: usize,
    ) -> bool {
        let objects = self.objects_of(made);
        // (An `unknown` place is given to no other that asks more. An `any` has an
        // error of its own, row `any-ban`.)
        if made == named
            || objects.is_empty()
            || self.ty(named).flags.intersects(TypeFlags::ANY_OR_UNKNOWN)
        {
            return true;
        }
        let Some(depth) = depth.checked_sub(1) else {
            return false;
        };
        let places = self.objects_of(named);
        for object in objects {
            // (Of several, by one that the value is of.)
            let mut told = false;
            for &place in &places {
                let Some(left) = steps.checked_sub(1) else {
                    return false;
                };
                *steps = left;
                if (places.len() == 1 || self.is_strictly_related(object, place))
                    && self.tells_the_parts_of(object, place, steps, depth)
                {
                    told = true;
                    break;
                }
            }
            if !told {
                return false;
            }
        }
        true
    }

    /// See [`Checker::tells_each_part`], of one object's type `made` and the one
    /// `place`.
    fn tells_the_parts_of(
        &mut self,
        made: TypeId,
        place: TypeId,
        steps: &mut usize,
        depth: usize,
    ) -> bool {
        if self.is_array_or_tuple_type(place) && !self.is_mutable_array_or_tuple(place) {
            return false;
        }
        let Some(parts) = self.parts_told(made, place) else {
            return false;
        };
        for (held, seen) in parts {
            let Some(left) = steps.checked_sub(1) else {
                return false;
            };
            *steps = left;
            if !self.tells_each_part(held, seen, steps, depth) {
                return false;
            }
        }
        true
    }

    /// The type of each part of a value of the object type `made`, with the one
    /// that `place` gives it; none where it gives one none, or has it only read.
    fn parts_told(&mut self, made: TypeId, place: TypeId) -> Option<Vec<(TypeId, TypeId)>> {
        if self.is_array_type(made) {
            let held = self.get_type_arguments(made).first().copied()?;
            let number = self.number_type;
            return Some(vec![(held, self.element_told(place, number)?)]);
        }
        let mut parts = Vec::new();
        if self.is_tuple_type(made) {
            let elements = self.get_type_arguments(made).to_vec();
            for (index, held) in elements.into_iter().enumerate() {
                let name = self.ast.names.intern(&index.to_string());
                parts.push((held, self.member_told(place, name)?));
            }
            return Some(parts);
        }
        for &info in self.get_index_infos_of_type(made).iter() {
            let (key, held) = {
                let info = self.index_info(info);
                (info.key_type, info.value_type)
            };
            parts.push((held, self.element_told(place, key)?));
        }
        for property in self.get_properties_of_type(made) {
            // (What an accessor reads and writes is no part of the value.)
            if self.sym(property).flags.intersects(SymbolFlags::ACCESSOR) {
                return None;
            }
            let name = self.sym(property).name.clone();
            let held = self.get_type_of_symbol(property);
            parts.push((held, self.member_told(place, name)?));
        }
        Some(parts)
    }

    /// The type that `place` gives the members of any key of the type `key`, or
    /// its elements, where it lets them be written.
    fn element_told(&mut self, place: TypeId, key: TypeId) -> Option<TypeId> {
        let info = self.get_index_info_of_type(place, key);
        self.type_written_by(info)
    }

    /// The type that `place` gives the member `name`, where it lets it be
    /// written.
    fn member_told(&mut self, place: TypeId, name: Name) -> Option<TypeId> {
        let property = self.get_property_of_type(place, &name);
        if property.is_nil() {
            let info = self.get_applicable_index_info_for_name(place, self.ast.names.text(&name));
            return self.type_written_by(info);
        }
        (!self.is_said_readonly(property)).then(|| self.get_type_of_symbol(property))
    }

    /// The type of the values of the index signature `info`, where there is one
    /// and it is not only read.
    fn type_written_by(&self, info: IndexInfoId) -> Option<TypeId> {
        if info.is_nil() {
            return None;
        }
        let info = self.index_info(info);
        (!info.is_readonly).then_some(info.value_type)
    }
}
