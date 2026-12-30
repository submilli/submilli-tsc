//! What a copy of a value that the runtime makes lacks (rows
//! `built-in-subclass-spread`, O-580, `built-in-interface-copy`, O-638,
//! `object-assign-parameter-built-in`, O-637, and
//! `object-assign-of-built-in-interface`, O-670): the members that the prelude
//! declares of a built-in are on its prototype or not enumerable (an error's
//! `message`, an array's `length`), and a type made from the built-in's, a
//! class's, an interface's or a mapped type, keeps them.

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

use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use super::instances::takes;
use crate::ast::{Ast, is_class_like};
use crate::prelude::{
    Checker, Name, ObjectFlags, SymbolFlags, SymbolId, TypeFlags, TypeId, is_numeric_literal_name,
};

/// The members of values that the runtime makes, by the type that has them.
#[derive(Default)]
pub(super) struct BuiltIns {
    /// Those of [`BuiltIns::lacked`].
    lacked: FxHashMap<(TypeId, Kept), Rc<[SymbolId]>>,
}

/// What a call gives that the runtime makes, or that extends it.
#[derive(Clone, Copy)]
pub(super) struct GivenBuiltIn {
    /// The value's type.
    pub(super) value: TypeId,
    /// The member that its copy lacks.
    pub(super) member: SymbolId,
    /// Whether an interface over a built-in's tells it (O-670), and not the
    /// value's own type (O-637).
    pub(super) of_interface: bool,
}

/// Which members of a value TypeScript keeps in the type of its copy.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kept {
    /// Those that are spreadable: no method nor accessor of a class.
    Spreadable,
    /// All, of a type parameter's value that `Object.assign` copies.
    All,
}

/// The types that the mapped type `ty` is made from, each no mapped type: the
/// one that its properties are of, a part of an intersection each (`Readonly`
/// of a `Pick<Error, "message">` is of `Error`).
pub(super) fn mapped_from(checker: &mut Checker<'_>, ty: TypeId) -> Vec<TypeId> {
    let mut found = Vec::new();
    let mut seen = FxHashSet::default();
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        if !seen.insert(ty) {
            continue;
        }
        let data = checker.ty(ty);
        if data.flags.intersects(TypeFlags::INTERSECTION) {
            pending.extend(data.types().iter().copied());
        } else if data.object_flags.intersects(ObjectFlags::MAPPED) {
            let modifiers = checker.get_modifiers_type_from_mapped_type(ty);
            if modifiers.is_some() {
                // (Of `Readonly<T>` given a value, `T` is an object type made
                // from the value's.)
                let source = checker.reverse_mapped_source(modifiers);
                pending
                    .push(source.unwrap_or_else(|| checker.get_base_constraint_or_type(modifiers)));
            }
        } else if data.flags.intersects(TypeFlags::OBJECT) {
            found.push(ty);
        }
    }
    found
}

/// Whether `ty` is the type of a value that the runtime makes: an array, a
/// tuple or a built-in's value.
fn is_made_by_runtime(checker: &mut Checker<'_>, ty: TypeId) -> bool {
    checker.is_array_or_tuple_type(ty) || checker.is_built_in_value(ty)
}

impl BuiltIns {
    /// The first member of a value of the type `ty`, no union nor
    /// intersection, that a copy's type keeps and the copy lacks, for the
    /// runtime makes the value or what it extends; none of the names
    /// `left_out`. A plain object type, which only happens to be an error's, is
    /// TypeScript's.
    pub(super) fn first_lacked(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        ty: TypeId,
        left_out: &FxHashSet<Name>,
    ) -> Option<SymbolId> {
        self.first(checker, ast, (ty, Kept::Spreadable), left_out)
    }

    /// [`Self::first_lacked`] of a value that a call gives a type parameter,
    /// with the value's type (`Error` for the `T` of a `Readonly<T>`).
    pub(super) fn first_given(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        ty: TypeId,
        left_out: &FxHashSet<Name>,
    ) -> Option<GivenBuiltIn> {
        let member = self.first(checker, ast, (ty, Kept::All), left_out)?;
        let sources = if checker.ty(ty).object_flags.intersects(ObjectFlags::MAPPED) {
            mapped_from(checker, ty)
        } else {
            vec![ty]
        };
        let of_interface = !sources.iter().all(|&source| {
            is_made_by_runtime(checker, source) || checker.is_class_instance(source)
        });
        let value = match sources.as_slice() {
            &[source] => source,
            _ => ty,
        };
        Some(GivenBuiltIn {
            value,
            member,
            of_interface,
        })
    }

    /// The first of [`Self::lacked`] of none of the names `left_out`.
    fn first(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        of: (TypeId, Kept),
        left_out: &FxHashSet<Name>,
    ) -> Option<SymbolId> {
        let lacked = self.lacked(checker, ast, of);
        lacked
            .iter()
            .copied()
            .find(|&member| !left_out.contains(&checker.sym(member).name))
    }

    /// The members of the type `ty` that a copy's type keeps, none optional,
    /// and the copy lacks, in their order.
    fn lacked(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        (ty, kept): (TypeId, Kept),
    ) -> Rc<[SymbolId]> {
        if let Some(known) = self.lacked.get(&(ty, kept)) {
            return Rc::clone(known);
        }
        let found = if checker.ty(ty).object_flags.intersects(ObjectFlags::MAPPED) {
            self.lacked_by_mapped(checker, ast, (ty, kept))
        } else if is_made_by_runtime(checker, ty) {
            kept_members(checker, (ty, kept), |checker, member| {
                checker.is_declared_by_prelude(member)
                    && !(checker.is_tuple_type(ty)
                        && is_numeric_literal_name(ast.names.text(&checker.sym(member).name)))
            })
        } else if checker.is_class_instance(ty) {
            kept_members(checker, (ty, kept), |checker, member| {
                checker.is_declared_by_prelude(member)
            })
        } else {
            lacked_by_interface(checker, ast, (ty, kept))
        };
        // (A message names the first: `size` before a `[Symbol.iterator]`.)
        let mut found = found;
        found.sort_by_key(|&member| checker.sym(member).name.is_internal());
        let found: Rc<[SymbolId]> = found.into();
        self.lacked.insert((ty, kept), Rc::clone(&found));
        found
    }

    /// [`Self::lacked`] of a mapped type: the properties that take such a
    /// member of what it is made from.
    fn lacked_by_mapped(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        (ty, kept): (TypeId, Kept),
    ) -> Vec<SymbolId> {
        let mut members: FxHashMap<Name, SymbolId> = FxHashMap::default();
        for source in mapped_from(checker, ty) {
            for &member in self.lacked(checker, ast, (source, kept)).iter() {
                members.insert(checker.sym(member).name, member);
            }
        }
        if members.is_empty() {
            return Vec::new();
        }
        kept_members(checker, (ty, kept), |checker, property| {
            let member = members.get(&checker.sym(property).name);
            member.is_some_and(|&member| {
                let property = checker.get_type_of_symbol(property);
                takes(checker, property, member)
            })
        })
    }
}

/// The members of `ty` that TypeScript keeps in the type of its copy, as
/// `kept` says, none optional, and that `is_lacked` tells.
fn kept_members(
    checker: &mut Checker<'_>,
    (ty, kept): (TypeId, Kept),
    mut is_lacked: impl FnMut(&mut Checker<'_>, SymbolId) -> bool,
) -> Vec<SymbolId> {
    let mut members = checker.get_properties_of_type(ty).to_vec();
    members.retain(|&member| {
        !checker.sym(member).flags.intersects(SymbolFlags::OPTIONAL)
            && (kept == Kept::All || checker.is_spreadable_property(member))
            && is_lacked(checker, member)
    });
    members
}

/// The members of the interface `ty` that a built-in it extends has, if it
/// extends one, itself or through another interface or a class: its value is
/// the built-in's, whatever type the interface gives the member. A field that a
/// class between them declares is the instance's own.
fn lacked_by_interface(
    checker: &mut Checker<'_>,
    ast: &Ast,
    (ty, kept): (TypeId, Kept),
) -> Vec<SymbolId> {
    let mut names = FxHashSet::default();
    let mut seen = FxHashSet::default();
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        let is_extended = checker
            .ty(ty)
            .object_flags
            .intersects(ObjectFlags::CLASS_OR_INTERFACE | ObjectFlags::REFERENCE);
        if !is_extended || !seen.insert(ty) {
            continue;
        }
        if is_made_by_runtime(checker, ty) {
            for &member in checker.get_properties_of_type(ty).iter() {
                names.insert(checker.sym(member).name);
            }
        } else {
            // (A generic one's by its own declaration: their names are asked.)
            let declared = checker.get_target_type(ty);
            pending.extend(checker.get_base_types(declared).iter().copied());
        }
    }
    if names.is_empty() {
        return Vec::new();
    }
    kept_members(checker, (ty, kept), |checker, member| {
        let symbol = checker.sym(member);
        let is_named = names.contains(&symbol.name);
        let of_class = symbol
            .declarations
            .iter()
            .any(|declaration| is_class_like(ast, declaration.parent(ast)));
        is_named && (!of_class || checker.is_declared_by_prelude(member))
    })
}
