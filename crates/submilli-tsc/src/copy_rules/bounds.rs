//! Whether a type parameter's bound admits a value that no plain object is
//! of the type of (rows `generic-spread`, O-133, and `generic-rest`, O-146):
//! a primitive, an array or a function. TypeScript types a copy of a value of
//! `T` as `T`, which such a value's copy is not.
//!
//! Asked of the checker's own relation, by a value of each kind that fits
//! where any of its kind does: an array and a tuple of `any`, the global
//! `Function`.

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

use crate::ast::Ast;
use crate::prelude::{Checker, SignatureKind, SymbolFlags, TypeFlags, TypeId};
use crate::type_parts::union_members;

/// The longest tuple a bound of indexed properties is asked with. A bound of
/// a larger index (`{ 200: string }`, by a status code) is taken for an
/// object of number keys, and admits no array (D-1169).
const LONGEST_TUPLE: usize = 16;

/// The value that is no plain object which a value of a type parameter of
/// the base constraint `bound` may be, as a message names it; `present`
/// where the value is known to be neither `undefined` nor `null`.
pub(super) fn admitted(
    checker: &mut Checker<'_>,
    ast: &Ast,
    bound: TypeId,
    present: bool,
) -> Option<&'static str> {
    union_members(checker, bound)
        .into_iter()
        .find_map(|member| admitted_by(checker, ast, member, present))
}

/// [`admitted`] of a bound that is no union.
fn admitted_by(
    checker: &mut Checker<'_>,
    ast: &Ast,
    bound: TypeId,
    present: bool,
) -> Option<&'static str> {
    let flags = checker.ty(bound).flags;
    // (`object`, which the checker's test of an empty type takes too.)
    if flags.intersects(TypeFlags::NON_PRIMITIVE) {
        return Some("an array or a function");
    }
    if flags.intersects(TypeFlags::ANY | TypeFlags::UNKNOWN) || checker.is_empty_object_type(bound)
    {
        return Some("a primitive, an array or a function");
    }
    if flags.intersects(TypeFlags::NULLABLE | TypeFlags::VOID) {
        return (!present).then_some("`undefined` or `null`");
    }
    if flags.intersects(TypeFlags::PRIMITIVE) || checker.is_brand(bound) {
        return Some("a primitive");
    }
    if checker.is_array_or_tuple_type(bound) {
        return Some("an array");
    }
    if has_signature(checker, bound) {
        return Some("a function");
    }
    let primitives = [
        checker.string_type,
        checker.number_type,
        checker.boolean_type,
        checker.bigint_type,
    ];
    if primitives
        .into_iter()
        .any(|value| fits(checker, value, bound))
    {
        return Some("a primitive");
    }
    let any = checker.any_type;
    let array = checker.create_array_type(any);
    if fits(checker, array, bound)
        || fitting_tuple(checker, ast, bound).is_some_and(|tuple| fits(checker, tuple, bound))
    {
        return Some("an array");
    }
    let function = checker.global_function_type;
    fits(checker, function, bound).then_some("a function")
}

/// Whether a value of `value` may be one of the bound `bound`, as the call
/// that instantiates the type parameter asks.
fn fits(checker: &mut Checker<'_>, value: TypeId, bound: TypeId) -> bool {
    checker.begin_query();
    checker.is_type_assignable_in_profile(value, bound)
}

/// Whether a value of the type `t` is called or constructed.
fn has_signature(checker: &mut Checker<'_>, t: TypeId) -> bool {
    [SignatureKind::CALL, SignatureKind::CONSTRUCT]
        .into_iter()
        .any(|kind| !checker.get_signatures_of_type(t, kind).is_empty())
}

/// The tuple of `any` of as many elements as the bound `bound` has required
/// properties of an index (`{ 0: number }`); none where it has none.
fn fitting_tuple(checker: &mut Checker<'_>, ast: &Ast, bound: TypeId) -> Option<TypeId> {
    let mut length = 0_usize;
    for property in checker.get_properties_of_type(bound).iter().copied() {
        let symbol = checker.sym(property);
        if symbol.flags.intersects(SymbolFlags::OPTIONAL) {
            continue;
        }
        let name = symbol.name;
        let index = crate::sources::text_of(ast.names.text(&name))
            .parse::<usize>()
            .ok();
        if let Some(index) = index.filter(|&index| index < LONGEST_TUPLE) {
            length = length.max(index.saturating_add(1));
        }
    }
    let any = checker.any_type;
    (length > 0).then(|| checker.create_tuple_type(&vec![any; length]))
}
