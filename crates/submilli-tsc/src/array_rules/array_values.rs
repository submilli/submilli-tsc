//! The arrays and tuples a value may be, by its type (PRF-007, PRF-052):
//! what the rules of the tuple methods and of `concat` ask of a receiver or
//! an argument.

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

use super::methods::iterated_type;
use crate::ast::Ast;
use crate::pattern_rules::tuple_element_flags;
use crate::prelude::{Checker, ElementFlags, Node, ObjectFlags, SyntaxKind, TypeFlags, TypeId};
use crate::type_parts::recorded_type;

/// The array and tuple types that a value of `ty` may be: over a union's
/// and an intersection's members, a type variable's base constraint and the
/// bases of an interface or a class, as its type arguments instantiate
/// them; in the order of the types, each visited once.
pub(super) fn arrays_of(checker: &mut Checker<'_>, ty: TypeId) -> Vec<TypeId> {
    let mut seen: FxHashSet<TypeId> = FxHashSet::default();
    let mut found = Vec::new();
    let mut pending = vec![ty];
    while let Some(at) = pending.pop() {
        if !seen.insert(at) {
            continue;
        }
        let flags = checker.ty(at).flags;
        if checker.is_tuple_type(at) || checker.is_array_type(at) {
            found.push(at);
        } else if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
            pending.extend(checker.ty(at).types().iter().rev());
        } else if flags.intersects(TypeFlags::INSTANTIABLE) {
            checker.begin_query();
            let constraint = checker.get_base_constraint_of_type_exported(at);
            if !constraint.is_nil() {
                pending.push(constraint);
            }
        } else {
            pending.extend(bases(checker, at).into_iter().rev());
        }
    }
    found
}

/// The base types of `ty`, an interface or a class or an instance of one,
/// at its type arguments.
fn bases(checker: &mut Checker<'_>, ty: TypeId) -> Vec<TypeId> {
    let data = checker.ty(ty);
    let declared = if data.object_flags.intersects(ObjectFlags::REFERENCE) {
        data.target()
    } else {
        ty
    };
    if declared.is_nil()
        || !checker
            .ty(declared)
            .object_flags
            .intersects(ObjectFlags::CLASS_OR_INTERFACE)
    {
        return Vec::new();
    }
    checker.begin_query();
    let bases = checker.get_base_types(declared);
    if declared == ty {
        return bases;
    }
    let parameters = checker
        .ty(declared)
        .data
        .as_interface_type()
        .map(|interface| interface.all_type_parameters.to_vec())
        .unwrap_or_default();
    let mut arguments = checker.get_type_arguments(ty).to_vec();
    // (The checker's own padding of a reference with no `this` argument.)
    if arguments.len().saturating_add(1) == parameters.len() {
        arguments.push(ty);
    }
    if arguments.is_empty() || arguments.len() != parameters.len() {
        return bases;
    }
    let mapper = checker.new_type_mapper(&parameters, &arguments);
    bases
        .into_iter()
        .map(|base| checker.instantiate_type(base, mapper))
        .collect()
}

/// An element of a tuple type: its flags, and the type of the values there
/// (of a rest or a variadic element, of each of its values).
#[derive(Clone, Copy)]
pub(super) struct Element {
    pub(super) flags: ElementFlags,
    pub(super) ty: TypeId,
}

impl Element {
    /// Whether it stands for any number of values.
    pub(super) fn is_rest(self) -> bool {
        self.flags.intersects(ElementFlags::VARIABLE)
    }
}

/// The elements of the tuple type `tuple`.
pub(super) fn elements(checker: &mut Checker<'_>, tuple: TypeId) -> Vec<Element> {
    // (The empty tuple, which is its own target, has none.)
    let flags = tuple_element_flags(checker, tuple).unwrap_or_default();
    let types = checker.get_element_types(tuple).to_vec();
    flags
        .into_iter()
        .zip(types)
        .map(|(flags, ty)| Element {
            flags,
            ty: if flags.intersects(ElementFlags::VARIADIC) {
                iterated_type(checker, ty).unwrap_or(ty)
            } else {
                ty
            },
        })
        .collect()
}

/// A value, or a run of any number of values, that an argument gives.
#[derive(Clone, Copy)]
pub(super) struct Given {
    pub(super) ty: TypeId,
    /// Whether it is one value.
    pub(super) one: bool,
}

/// The values the argument `argument` gives a call: itself, or a spread's
/// elements (a tuple's each; another iterable's, any number).
pub(super) fn given_by(checker: &mut Checker<'_>, ast: &Ast, argument: Node) -> Vec<Given> {
    let spread = argument.kind(ast) == SyntaxKind::SpreadElement;
    let value = if spread {
        argument.expression(ast)
    } else {
        argument
    };
    // (A defence: the checker records each argument of a call it resolves.)
    let Some(ty) = recorded_type(checker, value) else {
        return Vec::new();
    };
    if !spread {
        return vec![Given { ty, one: true }];
    }
    if checker.is_tuple_type(ty) {
        return elements(checker, ty)
            .into_iter()
            .map(|element| Given {
                ty: element.ty,
                one: element.flags.intersects(ElementFlags::REQUIRED),
            })
            .collect();
    }
    iterated_type(checker, ty)
        .map(|ty| Given { ty, one: false })
        .into_iter()
        .collect()
}
