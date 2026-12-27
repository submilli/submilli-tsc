//! The rule of row `concat-array-element` (O-251, D-1066; STC0155;
//! PRF-052): an array given to `concat` as one element. TypeScript takes
//! the argument for an element (`T | ConcatArray<T>`) where the array itself
//! is one, and JavaScript spreads every array: `rows.concat([1, 2])` of a
//! `rows: number[][]` appends `1` and `2`, at the type `number[][]`.
//!
//! An argument (each value of a spread one) is rejected where its type is
//! an array or a tuple, or a union with one, whose elements are not
//! assignable to the element type of the call's result. What only admits an
//! array (a type parameter of no array bound, `object`, an interface that an
//! array satisfies) is left to TypeScript.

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

use super::array_values::{arrays_of, given_by};
use super::methods::{MethodCall, iterated_type};
use crate::ast::Ast;
use crate::diagnostic::{Diagnostic, Stc};
use crate::prelude::{Checker, Node, SyntaxKind};
use crate::quoting::{quoted_source, shortened};
use crate::type_parts::recorded_type;

/// An error of an argument, before its place is known.
pub(super) struct ConcatError {
    message: String,
    repair: String,
}

impl ConcatError {
    pub(super) fn at(self, span: Span) -> Diagnostic {
        Diagnostic::stc(Stc::ConcatArrayElement, span, self.message).with_note(self.repair)
    }
}

/// The STC0155 errors of the call `call`, each with the argument it is of.
pub(super) fn errors(
    checker: &mut Checker<'_>,
    ast: &Ast,
    root: Node,
    call: &MethodCall,
) -> Vec<(Node, ConcatError)> {
    let arguments: Vec<Node> = call.call.arguments(ast).iter().collect();
    // (A defence: the call gives an array.)
    let Some(element) =
        recorded_type(checker, call.call).and_then(|result| iterated_type(checker, result))
    else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for argument in arguments {
        let mut wrong = None;
        for given in given_by(checker, ast, argument) {
            for array in arrays_of(checker, given.ty) {
                let spread = iterated_type(checker, array);
                checker.begin_query();
                if let Some(spread) = spread
                    && !checker.is_type_assignable_to(spread, element)
                {
                    wrong = wrong.or(Some((array, spread)));
                }
            }
        }
        let Some((array, spread)) = wrong else {
            continue;
        };
        let array = shortened(&checker.type_to_string(array));
        let spread = shortened(&checker.type_to_string(spread));
        let element = shortened(&checker.type_to_string(element));
        let rows = quoted_source(ast, root, call.receiver);
        let message = format!(
            "`concat` spreads an array of type `{array}` into its elements, of type `{spread}`, but the elements of the result are of type `{element}`"
        );
        let repair = if argument.kind(ast) == SyntaxKind::SpreadElement {
            let more = quoted_source(ast, root, argument.expression(ast));
            format!("to append each value whole, write `[...{rows}, ...{more}]`")
        } else {
            let row = quoted_source(ast, root, argument);
            format!(
                "to append it as one element, write `[...{rows}, {row}]` or `{rows}.concat([{row}])`"
            )
        };
        found.push((argument, ConcatError { message, repair }));
    }
    found
}
