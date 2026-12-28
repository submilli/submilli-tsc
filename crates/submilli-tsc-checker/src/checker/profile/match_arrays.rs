//! The prelude's arrays of a regex match in `submilli` mode (row
//! `match-array-elements`, O-122, PRF-007). `RegExpMatchArray` extends
//! `Array<string | undefined>`, as a group that did not take part is
//! `undefined` at run time, and declares the `string` index signature that
//! TypeScript's library gives a read by an index. The checker iterates it by
//! its base; these say where else its elements are the base's:
//!
//! - `hook_match_array_spread`: a spread in an array literal, which the pin
//!   types by the index signature, of an interface over a match too;
//! - [`Checker::match_array_base`], for the relation of an index signature
//!   (`member_variance`): a match is a view of its base.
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

use rustc_hash::FxHashSet;

use crate::prelude::*;

/// Most unions, intersections and constraints one in another that
/// [`Checker::spread_through`] reads: a variable in an intersection in a union,
/// whose constraint is a union of intersections.
const SPREAD_LEVELS: u32 = 8;

/// The most members the intersection of what the parts of one are read as
/// may have, by the product of theirs: the checker reports one too large,
/// which the program did not write.
const SPREAD_PRODUCT: usize = 1_000;

/// The prelude's arrays of a regex match.
const MATCH_ARRAYS: [&str; 2] = ["RegExpMatchArray", "RegExpExecArray"];

impl Checker<'_> {
    /// Row `match-array-elements` (O-122): the type a spread of a value of
    /// `spread` in an array literal is typed by, in `submilli` mode: of a
    /// match array or an interface over one, its base, `Array<string |
    /// undefined>`, through unions, intersections and type variables
    /// ([`Self::spread_through`]); of any other type, itself.
    pub(crate) fn hook_match_array_spread(&mut self, spread: TypeId) -> TypeId {
        if self.compiler_options.submilli_scope().is_none() {
            return spread;
        }
        self.spread_through(spread, SPREAD_LEVELS).unwrap_or(spread)
    }

    /// `spread` with each match array it may be read as its base, `None`
    /// where it is none: of a union each member, of a type variable its
    /// constraint, and of an intersection (`T & RegExpMatchArray`, I-932) the
    /// parts, which the value is all of (`string[] & RegExpMatchArray` stays
    /// one of strings; so does one of a product past
    /// [`SPREAD_PRODUCT`]). Unions, intersections and constraints nest `levels`
    /// deep at most (a base constraint is of no type variable at its top).
    fn spread_through(&mut self, spread: TypeId, levels: u32) -> Option<TypeId> {
        let below = levels.checked_sub(1)?;
        let flags = self.ty(spread).flags;
        if flags.intersects(TypeFlags::INSTANTIABLE) {
            let constraint = self.get_base_constraint_of_type(spread);
            if constraint.is_nil() {
                return None;
            }
            return self.spread_through(constraint, below);
        }
        if !flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
            return self.match_array_under(spread, true);
        }
        let mut found = false;
        let mut members = self.ty(spread).types().to_vec();
        for member in &mut members {
            if let Some(read) = self.spread_through(*member, below) {
                *member = read;
                found = true;
            } else if flags.intersects(TypeFlags::INTERSECTION)
                && self.ty(*member).flags.intersects(TypeFlags::INSTANTIABLE)
            {
                // (An unbounded one says nothing of the elements.)
                let constraint = self.get_base_constraint_of_type(*member);
                *member = if constraint.is_nil() {
                    self.unknown_type
                } else {
                    constraint
                };
            }
        }
        if !found {
            None
        } else if flags.intersects(TypeFlags::UNION) {
            Some(self.get_union_type(&members))
        } else {
            let mut product = 1_usize;
            for &member in &members {
                let of = self.ty(member);
                if of.flags.intersects(TypeFlags::UNION) {
                    product = product.saturating_mul(of.types().len());
                }
            }
            (product <= SPREAD_PRODUCT).then(|| self.get_intersection_type(&members))
        }
    }

    /// The array type that `source` extends as one of the prelude's match
    /// arrays or an interface over one, where the checker has resolved the
    /// base types on the way (the strict check resolves none, I-788).
    pub(super) fn match_array_base(&mut self, source: TypeId) -> Option<TypeId> {
        self.match_array_under(source, false)
    }

    /// [`Self::match_array_base`], which resolves base types where
    /// `resolve` is set.
    fn match_array_under(&mut self, source: TypeId, resolve: bool) -> Option<TypeId> {
        let mut seen: FxHashSet<TypeId> = FxHashSet::default();
        let mut pending = vec![source];
        while let Some(at) = pending.pop() {
            if !seen.insert(at) || self.is_array_type(at) || self.is_tuple_type(at) {
                continue;
            }
            let declared = self.declared_interface(at);
            let resolved = self
                .ty(declared)
                .data
                .as_interface_type()
                .is_some_and(|interface| resolve || interface.base_types_resolved);
            if !resolved {
                continue;
            }
            let bases = self.get_base_types(declared);
            if self.is_match_array(declared) {
                return bases.into_iter().find(|base| self.is_array_type(*base));
            }
            pending.extend(bases);
        }
        None
    }

    /// The interface or class that `ty` is a reference to: itself, but for
    /// a reference with arguments, or a `this` argument, of its own.
    fn declared_interface(&self, ty: TypeId) -> TypeId {
        if self.ty(ty).object_flags.intersects(ObjectFlags::REFERENCE) {
            self.reference_target(ty).unwrap_or(ty)
        } else {
            ty
        }
    }

    /// Whether `ty` is one of the prelude's [`MATCH_ARRAYS`].
    fn is_match_array(&mut self, ty: TypeId) -> bool {
        let symbol = self.ty(ty).symbol;
        if symbol.is_nil() {
            return false;
        }
        MATCH_ARRAYS.contains(
            &self
                .ast
                .names
                .text(&self.sym(symbol).name)
                .to_string()
                .as_str(),
        ) && self.declared_by_the_prelude(symbol)
    }
}
