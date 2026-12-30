//! Whether one object may be of two types (PRF-278, D-1697): what is stored by one of them is
//! then read by the other, though neither is wider (`p.r = undefined` of a `p: { r?: string[];
//! a: number }` beside an `o: { r: string[]; b: number }`). Each member that both name has to
//! have a value of both.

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

use crate::predicate_rules::Rules;
use crate::prelude::{ObjectFlags, SignatureKind, SymbolFlags, SymbolId, TypeFlags, TypeId};

/// The members, each of the one before it, that are asked of: past them, one object may be of
/// both.
const DEEP: usize = 4;

/// The members that one question compares: past them, one object may be of both.
const COMPARED: usize = 512;

/// What comparing one member costs: its type may be one that is made for it.
const COST: usize = 16;

impl Rules<'_, '_, '_> {
    /// Whether an object, or an array, that is stored into at the type `into` may be the one that
    /// is read of at the type `of`: two arrays where one element may be of both. (An empty
    /// one may be of any two, I-2727.)
    pub(super) fn may_be_one(&mut self, into: TypeId, of: TypeId) -> bool {
        if self.is_of(into, of) || self.is_of(of, into) {
            return true;
        }
        match (self.elements_of(into), self.elements_of(of)) {
            (Some((_, into)), Some((_, of))) => self.may_be_both(into, of),
            _ => self.may_be_both(into, of),
        }
    }

    /// Whether a value may be of the types `one` and `other`.
    pub(super) fn may_be_both(&mut self, one: TypeId, other: TypeId) -> bool {
        let mut left = COMPARED;
        self.may_be_both_by(one, other, DEEP, &mut left)
    }

    fn may_be_both_by(
        &mut self,
        one: TypeId,
        other: TypeId,
        deep: usize,
        left: &mut usize,
    ) -> bool {
        if one == other {
            return true;
        }
        let asked = (one.min(other), one.max(other), deep);
        if let Some(&known) = self.writers.both.get(&asked) {
            return known;
        }
        let ones = self.parts_of(one, TypeFlags::UNION);
        let others = self.parts_of(other, TypeFlags::UNION);
        // (What is not paid for is taken as so.)
        let may = !self.pay(ones.len().saturating_mul(others.len()) / 4)
            || ones.iter().any(|&one| {
                others
                    .iter()
                    .any(|&other| self.may_part_be_both((one, other), deep, left))
            });
        self.writers.both.insert(asked, may);
        may
    }

    /// [`Self::may_be_both`], of two types that are no unions.
    fn may_part_be_both(
        &mut self,
        (one, other): (TypeId, TypeId),
        deep: usize,
        left: &mut usize,
    ) -> bool {
        let untold = TypeFlags::ANY_OR_UNKNOWN | TypeFlags::INSTANTIABLE;
        let (of_one, of_other) = (self.checker.ty(one).flags, self.checker.ty(other).flags);
        // (Of two classes, an object is of one that extends the other, or of neither.)
        if let (Some(one), Some(other)) = (self.class_of(one), self.class_of(other)) {
            return self.is_of(one, other)
                || self.is_of(other, one)
                || self.may_be_of_one_class((one, other), deep, left);
        }
        if one == other || of_one.intersects(untold) || of_other.intersects(untold) {
            return true;
        }
        if of_one.intersects(TypeFlags::PRIMITIVE) || of_other.intersects(TypeFlags::PRIMITIVE) {
            return self.is_of(one, other) || self.is_of(other, one);
        }
        let is_list = |rules: &Self, ty| rules.checker.is_array_or_tuple_type(ty);
        match (is_list(self, one), is_list(self, other)) {
            (true, true) => return true,
            (true, false) => return self.is_of(one, other),
            (false, true) => return self.is_of(other, one),
            (false, false) => {}
        }
        // (What is called is no plain object.)
        if self.is_called(one) != self.is_called(other) {
            return self.is_of(one, other) || self.is_of(other, one);
        }
        let Some(deep) = deep.checked_sub(1) else {
            return true;
        };
        for member in self.checker.get_properties_of_type(one).to_vec() {
            // (What is not paid for is taken as so.)
            match left.checked_sub(1) {
                Some(less) if self.pay(COST) => *left = less,
                _ => return true,
            }
            let name = self.checker.sym(member).name;
            let named = self.checker.get_property_of_type(other, &name);
            if named == SymbolId::NIL || named == member {
                continue;
            }
            let (one, other) = (
                self.checker.get_type_of_symbol(member),
                self.checker.get_type_of_symbol(named),
            );
            if !self.may_be_both_by(one, other, deep, left) {
                return false;
            }
        }
        true
    }

    /// Whether `one` and `other` are of one generic class, or `Map`, whose type arguments a value may
    /// be both of.
    fn may_be_of_one_class(
        &mut self,
        (one, other): (TypeId, TypeId),
        deep: usize,
        left: &mut usize,
    ) -> bool {
        let Some(deep) = deep.checked_sub(1) else {
            return true;
        };
        if self.checker.ty(one).symbol != self.checker.ty(other).symbol {
            return false;
        }
        let ones = self.checker.type_arguments_of(one).to_vec();
        let others = self.checker.type_arguments_of(other).to_vec();
        !ones.is_empty()
            && ones
                .into_iter()
                .zip(others)
                .all(|(one, other)| self.may_be_both_by(one, other, deep, left))
    }

    /// The type of a class that `ty` is, or that a `this` of it is.
    fn class_of(&mut self, ty: TypeId) -> Option<TypeId> {
        let ty = if self.checker.is_this_type_parameter(ty) {
            self.checker.get_base_constraint_of_type(ty)
        } else {
            ty
        };
        if ty == TypeId::NIL {
            return None;
        }
        // (An instance of a generic class is a reference to it.)
        let symbol = self.checker.ty(ty).symbol;
        let is_one = self.checker.ty(ty).flags.intersects(TypeFlags::OBJECT)
            && symbol != SymbolId::NIL
            && self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::CLASS)
            && !self
                .checker
                .ty(ty)
                .object_flags
                .intersects(ObjectFlags::ANONYMOUS);
        is_one.then_some(ty)
    }

    fn is_called(&mut self, ty: TypeId) -> bool {
        !self
            .checker
            .get_signatures_of_type(ty, SignatureKind::CALL)
            .is_empty()
    }
}
