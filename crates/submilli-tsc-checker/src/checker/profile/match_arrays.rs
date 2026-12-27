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

/// The prelude's arrays of a regex match.
const MATCH_ARRAYS: [&str; 2] = ["RegExpMatchArray", "RegExpExecArray"];

impl Checker<'_> {
    /// Row `match-array-elements` (O-122): the type a spread of a value of
    /// `spread` in an array literal is typed by, in `submilli` mode: of a
    /// match array or an interface over one, its base, `Array<string | undefined>`; of a union, its
    /// members' each; of a type variable, its constraint's where that holds
    /// a match array; of any other type, itself.
    pub(crate) fn hook_match_array_spread(&mut self, spread: TypeId) -> TypeId {
        if self.compiler_options.submilli_scope().is_none() {
            return spread;
        }
        let mut read = spread;
        if self.ty(read).flags.intersects(TypeFlags::INSTANTIABLE) {
            let constraint = self.get_base_constraint_of_type(read);
            if constraint.is_nil() {
                return spread;
            }
            read = constraint;
        }
        let members = if self.ty(read).flags.intersects(TypeFlags::UNION) {
            self.ty(read).types().to_vec()
        } else {
            vec![read]
        };
        let mut found = false;
        let mut spreads = Vec::with_capacity(members.len());
        for member in members {
            let base = self.match_array_under(member, true);
            found |= base.is_some();
            spreads.push(base.unwrap_or(member));
        }
        if found {
            self.get_union_type(&spreads)
        } else {
            spread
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
