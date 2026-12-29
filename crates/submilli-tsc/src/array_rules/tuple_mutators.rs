//! The rules of a call that changes the length of a tuple, whose type
//! TypeScript keeps (STC0092): `const p: [number, string] = [1, "a"];
//! p.pop();` checks, and a later `p[1]` is a `string` where the tuple holds
//! none.
//!
//! The call is of `push`, `pop`, `shift`, `unshift` or `splice` of the
//! prelude's `Array` (`super::methods`; a readonly tuple has none, the
//! pin's TS2339), and its receiver may be a tuple: by its type, a union's
//! or an intersection's member, a type parameter's bound, or an interface
//! that extends one.
//!
//! - Of a tuple of a fixed length, each (row `tuple-mutators`, O-123,
//!   D-176).
//! - Of a tuple with a rest element (feature `tuple-rest`; row
//!   `tuple-rest-mutators`, O-295, D-1097), `pop`, `shift` and `splice`; a
//!   `push` of a value that its last, rest element does not take, or where
//!   its last element is none; and an `unshift` of a value that the element
//!   it is put at does not take (its first elements, then its rest
//!   element's). Row `tuple-rest-moved-elements` (O-590, D-1448; PRF-158)
//!   has what such a call does to other places: an `unshift` that moves an
//!   element to a place that does not take it (`p.unshift(0)` of a `[number,
//!   string, ...string[]]`; the elements after the rest element keep their
//!   places, counted from the end), and a `push` of a value where an optional
//!   element may be missing that does not take it (`p.push(true)` of a
//!   `[number, string?, ...boolean[]]`).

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
use submilli_front_end::Span;

use super::array_values::{Element, Given, arrays_of, elements, given_by};
use super::methods::{Method, MethodCall};
use crate::ast::Ast;
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{Checker, ElementFlags, Node, TypeId};
use crate::quoting::{quoted_source, shortened};
use crate::type_parts::recorded_type;

/// The rules' help, the repair.
const REPAIR: &str = "write an element by its index, build a new tuple of the elements, or type the value as an array";

/// Row `tuple-mutators` (O-123).
const FIXED: &str = "tuple-mutators";
/// Row `tuple-rest-mutators` (O-295).
const REST: &str = "tuple-rest-mutators";
/// Row `tuple-rest-moved-elements` (O-590).
const MOVED: &str = "tuple-rest-moved-elements";

/// The STC0092 error of the call `call`, at `span`, where its receiver may
/// be a tuple whose type it breaks.
pub(super) fn error(
    checker: &mut Checker<'_>,
    ast: &Ast,
    root: Node,
    call: &MethodCall,
    span: Span,
) -> Option<Diagnostic> {
    let receiver = recorded_type(checker, call.receiver)?;
    let name = call.method.name();
    for tuple in arrays_of(checker, receiver) {
        if !checker.is_mutable_tuple_type(tuple) {
            continue;
        }
        let elements = elements(checker, tuple);
        let has_rest = elements.iter().any(|element| element.is_rest());
        let breaks = if has_rest {
            rest_call_breaks(checker, ast, call, &elements)
        } else {
            Some((Broken::Length, FIXED))
        };
        let Some((broken, row)) = breaks else {
            continue;
        };
        let text = quoted_source(ast, root, call.receiver);
        let ty = shortened(&checker.type_to_string(tuple));
        let message = match broken {
            Broken::Length => format!(
                "`{name}` changes the length of the tuple `{text}`, whose type `{ty}` says which element is at each index"
            ),
            Broken::Element(value) => {
                let value = shortened(&checker.type_to_string(value));
                format!(
                    "`{name}` puts a value of type `{value}` in the tuple `{text}`, where its type `{ty}` says another element is"
                )
            }
            Broken::Moved(element) => {
                let element = shortened(&checker.type_to_string(element));
                format!(
                    "`{name}` moves the element of type `{element}` of the tuple `{text}` to where its type `{ty}` says another element is"
                )
            }
        };
        return Some(
            Diagnostic::stc(Stc::TupleMutators, span, message)
                .with_rule(row)
                .with_note(REPAIR),
        );
    }
    None
}

/// What a call breaks of a tuple's type.
#[derive(Clone, Copy)]
enum Broken {
    /// Which element is at each index.
    Length,
    /// The element where it puts a value of the type.
    Element(TypeId),
    /// The element where it moves the one of the type.
    Moved(TypeId),
}

/// What the call `call` breaks of a tuple of `elements`, one of them a rest
/// element, and the row it is of.
fn rest_call_breaks(
    checker: &mut Checker<'_>,
    ast: &Ast,
    call: &MethodCall,
    elements: &[Element],
) -> Option<(Broken, &'static str)> {
    if !matches!(call.method, Method::Push | Method::Unshift) {
        return Some((Broken::Length, REST));
    }
    let given: Vec<Given> = call
        .call
        .arguments(ast)
        .iter()
        .flat_map(|argument| given_by(checker, ast, argument))
        .collect();
    let refused = if call.method == Method::Push {
        let last = elements.last().filter(|element| element.is_rest());
        given
            .iter()
            .find(|value| !last.is_some_and(|&last| takes(checker, last, value.ty)))
    } else {
        // The elements at the place of the next value: from the first it
        // may be put at to the rest element.
        let rest = elements.iter().position(|element| element.is_rest())?;
        let fronts = elements.get(..=rest)?;
        let mut place = 0_usize;
        // Whether a value before it is one of any number.
        let mut past_many = false;
        // The types of the values after it, all put at the same places.
        let mut asked: FxHashSet<TypeId> = FxHashSet::default();
        given.iter().find(|value| {
            past_many |= !value.one;
            if past_many && !asked.insert(value.ty) {
                return false;
            }
            let reached = fronts.get(place.min(rest)..).unwrap_or_default();
            let reached = if past_many {
                reached
            } else {
                place = place.saturating_add(1);
                reached.get(..1).unwrap_or(reached)
            };
            !reached
                .iter()
                .all(|&element| takes(checker, element, value.ty))
        })
    };
    if let Some(value) = refused {
        return Some((Broken::Element(value.ty), REST));
    }
    let rest = elements.iter().position(|element| element.is_rest())?;
    let fronts = elements.get(..=rest)?;
    let broken = if call.method == Method::Push {
        let value = pushed_into_a_missing_place(checker, fronts, &given)?;
        Broken::Element(value.ty)
    } else {
        Broken::Moved(moved_out_of_its_place(checker, fronts, &given)?.ty)
    };
    Some((broken, MOVED))
}

/// Whether the element `element` takes a value of the type `value`.
fn takes(checker: &mut Checker<'_>, element: Element, value: TypeId) -> bool {
    checker.begin_query();
    checker.is_type_assignable_to(value, element.ty)
}

/// Whether each of `elements` takes a value of the type `value`: each type of
/// theirs is asked once.
fn take(checker: &mut Checker<'_>, elements: &[Element], value: TypeId) -> bool {
    let mut asked: FxHashSet<TypeId> = FxHashSet::default();
    elements
        .iter()
        .all(|&element| !asked.insert(element.ty) || takes(checker, element, value))
}

/// The first of the values `given` to `push` that may be put at the place of
/// an optional element that does not take it: a value is put at the first
/// place that is missing or at any after it, past the values before it.
/// `fronts` are the tuple's elements to its rest element.
fn pushed_into_a_missing_place<'g>(
    checker: &mut Checker<'_>,
    fronts: &[Element],
    given: &'g [Given],
) -> Option<&'g Given> {
    let rest = fronts.len().checked_sub(1)?;
    let mut first = fronts
        .iter()
        .position(|element| element.flags.intersects(ElementFlags::OPTIONAL))?;
    // (A value of the type of one before it may be put at no other place.)
    let mut asked: FxHashSet<TypeId> = FxHashSet::default();
    given.iter().find(|value| {
        let place = first.min(rest);
        if value.one {
            first = first.saturating_add(1);
        }
        asked.insert(value.ty) && !take(checker, fronts.get(place..).unwrap_or_default(), value.ty)
    })
}

/// The first element of `fronts`, a tuple's to its rest element, that an
/// `unshift` of the values `given` moves to the place of one that does not
/// take it: as many places on as there are values, or, where a spread gives
/// any number, as many as the other values are, or further.
fn moved_out_of_its_place(
    checker: &mut Checker<'_>,
    fronts: &[Element],
    given: &[Given],
) -> Option<Element> {
    let rest = fronts.len().checked_sub(1)?;
    let ones = given.iter().filter(|value| value.one).count();
    let is_known = ones == given.len();
    if is_known && ones == 0 {
        return None;
    }
    // (A place that a value of any number moves an element to first takes the
    // element, and what is there is moved on in its turn.)
    let by = ones.max(1);
    // (Two elements of one type moved to one of another are asked for once;
    // and of two that go any number of places on, the later one reaches none
    // that the earlier does not.)
    let mut asked: FxHashSet<(TypeId, Option<TypeId>)> = FxHashSet::default();
    fronts.iter().enumerate().find_map(|(place, &element)| {
        let first = place.saturating_add(by).min(rest);
        let reached = fronts.get(first..).unwrap_or_default();
        let (reached, only) = if is_known {
            let one = reached.get(..1).unwrap_or(reached);
            (one, one.first().map(|next| next.ty))
        } else {
            (reached, None)
        };
        (asked.insert((element.ty, only)) && !take(checker, reached, element.ty)).then_some(element)
    })
}
