//! The rule of row `tuple-element-order` (O-252, D-1066; STC0156; PRF-052):
//! a call that moves or replaces the elements of a mutable tuple, whose
//! type TypeScript keeps: `p.reverse()` of a `p: [number, string]` checks,
//! and `p[1]`, a `string` by its type, is a number after it.
//!
//! - `reverse`, `sort` and `copyWithin` of a tuple whose element types are
//!   not all one type (an optional element's holds `undefined`);
//! - `fill` of a tuple with a value that is not assignable to each of them.
//!
//! The receiver may be a tuple as [`super::tuple_mutators`] reads one; of a
//! union of tuples each is judged alone. A readonly tuple has none of the
//! methods (the pin's TS2339).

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

use submilli_front_end::Span;

use super::array_values::{Element, arrays_of, elements, given_by};
use super::methods::{Method, MethodCall};
use crate::ast::Ast;
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{Checker, Node, TypeId};
use crate::quoting::{quoted_source, shortened};
use crate::type_parts::recorded_type;

/// The STC0156 error of the call `call`, at `span`, where its receiver may
/// be a tuple whose type it breaks.
pub(super) fn error(
    checker: &mut Checker<'_>,
    ast: &Ast,
    root: Node,
    call: &MethodCall,
    span: Span,
) -> Option<Diagnostic> {
    let receiver = recorded_type(checker, call.receiver)?;
    let filled = if call.method == Method::Fill {
        let value = call.call.arguments(ast).iter().next()?;
        Some(given_by(checker, ast, value).first()?.ty)
    } else {
        None
    };
    for tuple in arrays_of(checker, receiver) {
        if !checker.is_mutable_tuple_type(tuple) {
            continue;
        }
        let elements = elements(checker, tuple);
        let keeps = match filled {
            Some(value) => elements.iter().all(|element| {
                checker.begin_query();
                checker.is_type_assignable_to(value, element.ty)
            }),
            None => are_one_type(checker, &elements),
        };
        if keeps {
            continue;
        }
        let name = call.method.name();
        let text = quoted_source(ast, root, call.receiver);
        let ty = shortened(&checker.type_to_string(tuple));
        let message = match filled {
            Some(value) => {
                let value = shortened(&checker.type_to_string(value));
                format!(
                    "`fill` writes a value of type `{value}` to every index of the tuple `{text}`, whose type `{ty}` says which element is at each"
                )
            }
            None => format!(
                "`{name}` moves the elements of the tuple `{text}`, whose type `{ty}` says which is at each index"
            ),
        };
        let repair = match call.method {
            Method::Reverse => format!(
                "write `{text}.toReversed()`, which gives a new array, or build a new tuple of the elements in their new order"
            ),
            Method::Sort => format!(
                "write `{text}.toSorted()`, which gives a new array, or build a new tuple of the elements in their new order"
            ),
            _ => "write each element by its index, or build a new tuple of the elements in their new order"
                .to_string(),
        };
        return Some(Diagnostic::stc(Stc::TupleElementOrder, span, message).with_note(repair));
    }
    None
}

/// Whether the elements `elements` of a tuple are of one type.
fn are_one_type(checker: &mut Checker<'_>, elements: &[Element]) -> bool {
    let Some((first, others)) = elements.split_first() else {
        return true;
    };
    let mut last: TypeId = first.ty;
    others.iter().all(|element| {
        let same = element.ty == last || {
            checker.begin_query();
            checker.is_type_identical_to(element.ty, last)
        };
        last = element.ty;
        same
    })
}
