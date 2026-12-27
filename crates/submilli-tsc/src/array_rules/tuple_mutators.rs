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
//!   element's). That the elements after the new ones move, or that an
//!   optional element is missing where a value is pushed, is row
//!   `tuple-rest-moved-elements`' (`Proposed`, D-1139).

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
use crate::prelude::{Checker, Node, TypeId};
use crate::quoting::{quoted_source, shortened};
use crate::type_parts::recorded_type;

/// The rules' help, the repair.
const REPAIR: &str = "write an element by its index, build a new tuple of the elements, or type the value as an array";

/// Row `tuple-mutators` (O-123).
const FIXED: &str = "tuple-mutators";
/// Row `tuple-rest-mutators` (O-295).
const REST: &str = "tuple-rest-mutators";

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
            Some(Broken::Length)
        };
        let Some(broken) = breaks else {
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
        };
        return Some(
            Diagnostic::stc(Stc::TupleMutators, span, message)
                .with_rule(if has_rest { REST } else { FIXED })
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
}

/// What the call `call` breaks of a tuple of `elements`, one of them a rest
/// element.
fn rest_call_breaks(
    checker: &mut Checker<'_>,
    ast: &Ast,
    call: &MethodCall,
    elements: &[Element],
) -> Option<Broken> {
    if !matches!(call.method, Method::Push | Method::Unshift) {
        return Some(Broken::Length);
    }
    let given: Vec<Given> = call
        .call
        .arguments(ast)
        .iter()
        .flat_map(|argument| given_by(checker, ast, argument))
        .collect();
    let mut takes = |element: &Element, value: &Given| {
        checker.begin_query();
        checker.is_type_assignable_to(value.ty, element.ty)
    };
    let refused = if call.method == Method::Push {
        let last = elements.last().filter(|element| element.is_rest());
        given
            .iter()
            .find(|value| !last.is_some_and(|last| takes(last, value)))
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
            !reached.iter().all(|element| takes(element, value))
        })
    };
    refused.map(|value| Broken::Element(value.ty))
}
