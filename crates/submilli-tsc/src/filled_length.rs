//! The length form of the `Array` constructor that `.fill` fills at once
//! (`new Array(n).fill(v)`; the operator's O-180 as D-1003 amended it,
//! INT-154), which the rule after the check (`array_rules`, row
//! `array-length-constructor`) accepts and the lowering (`lowering`'s
//! `calls`) writes, so that both read one form (D-1098).
//!
//! JavaScript's `new Array(n)` has `n` holes, which `.fill(v)` overwrites
//! before the program reads one. That holds where:
//!
//! - the callee is the global `Array` by its name, whose value no other
//!   name stands for, or that at type arguments of its own (`new
//!   (Array<string>)(n)`, an instantiation expression, PRF-065);
//! - its one argument is a number by its type: of a type assignable to
//!   `number` that is neither `any` nor `never`. (A `number | string` may
//!   be the array's one element, and no `n` copies.);
//! - the result is the receiver of the call, through nothing but
//!   parentheses, `!`, `satisfies` and casts, which TypeScript gives no
//!   run-time meaning, and of an array type there (no tuple's, whose length
//!   nothing proves). A cast's own test of the elements (row `checked-as`)
//!   would read the holes, so the lowering writes none of what is between
//!   the two ([`length_form_in`]): the fill value, checked against the
//!   receiver's element type, proves the elements;
//! - `fill` is called with one argument, the value: a start or an end may
//!   leave holes, and `fill()` is the pin's TS2554.
//!
//! What it does not own: whether a call is the length form at all
//! (`array_rules`), the tree (`lowering`), and the type of its elements,
//! which the checker takes from `v` where no type is written (row
//! `filled-array-element`, and `filled-array-call` without `new`; its
//! `profile::filled_arrays`, whose reading of the `fill` this module shares).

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

use crate::ast::{Ast, skip_parentheses};
use crate::prelude::{Checker, Node, SyntaxKind, TypeFlags, only_argument, value_that_fills};
use crate::type_parts::recorded_type;

/// The receiver of the `.fill(v)` that fills `node`, a `new Array(n)` or
/// an `Array(n)`, at once: `node` itself, or the parentheses, the
/// assertions and the casts around it, whose type the array has. `None`
/// where `node` is no such form.
pub(crate) fn filled_receiver(checker: &mut Checker<'_>, ast: &Ast, node: Node) -> Option<Node> {
    if !matches!(
        node.kind(ast),
        SyntaxKind::NewExpression | SyntaxKind::CallExpression
    ) {
        return None;
    }
    let length = only_argument(ast, node)?;
    let receiver = receiver_around(ast, node);
    (value_that_fills(ast, receiver).is_some()
        && is_array(checker, receiver)
        && names_the_array_constructor(checker, ast, node.expression(ast))
        && is_number(checker, length))
    .then_some(receiver)
}

/// The `new Array(n)` or `Array(n)` that `receiver` (with no parentheses)
/// is under its assertions and casts, where a `.fill(v)` of `receiver` fills
/// it at once ([`filled_receiver`]). `None` where `receiver` is no
/// assertion or cast. Down the source from the outermost one alone: bounded
/// by its size.
pub(crate) fn length_form_in(checker: &mut Checker<'_>, ast: &Ast, receiver: Node) -> Option<Node> {
    if !is_erased(ast, receiver) {
        return None;
    }
    let outermost = in_parentheses(ast, receiver);
    if value_that_fills(ast, outermost).is_none() {
        return None;
    }
    let mut form = receiver;
    while is_erased(ast, form) {
        form = form.expression(ast);
    }
    filled_receiver(checker, ast, form).map(|_| form)
}

/// Whether `node` is its operand's value at run time: parentheses, `!`,
/// `satisfies` or a cast.
fn is_erased(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::AsExpression
            | SyntaxKind::TypeAssertionExpression
    )
}

/// The outermost expression around `node` that is its value. Up the
/// source: bounded by its size.
fn receiver_around(ast: &Ast, node: Node) -> Node {
    let mut receiver = node;
    while is_erased(ast, receiver.parent(ast)) {
        receiver = receiver.parent(ast);
    }
    receiver
}

/// The outermost parentheses around `node`, or `node`.
fn in_parentheses(ast: &Ast, node: Node) -> Node {
    let mut outermost = node;
    while outermost.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
        outermost = outermost.parent(ast);
    }
    outermost
}

/// Whether `receiver` is of an array type, no tuple's, or of the pin's
/// error type, which is that error's.
fn is_array(checker: &Checker<'_>, receiver: Node) -> bool {
    recorded_type(checker, receiver)
        .is_some_and(|ty| checker.is_array_type(ty) || checker.is_error_type(ty))
}

/// Whether `callee` is the global `Array` by its name, in parentheses or
/// an instantiation expression or not: a read with no effect. Down the
/// source: bounded by its size.
fn names_the_array_constructor(checker: &mut Checker<'_>, ast: &Ast, callee: Node) -> bool {
    let mut callee = skip_parentheses(ast, callee);
    while callee.kind(ast) == SyntaxKind::ExpressionWithTypeArguments {
        callee = skip_parentheses(ast, callee.expression(ast));
    }
    let named = checker
        .typed_facts()
        .expression(callee)
        .and_then(|facts| facts.symbol);
    named.is_some() && named == crate::namespace_rules::global_value(checker, "Array")
}

/// Whether the value of `argument` is a number by its type.
fn is_number(checker: &mut Checker<'_>, argument: Node) -> bool {
    let Some(ty) = recorded_type(checker, argument) else {
        return false;
    };
    if checker
        .ty(ty)
        .flags
        .intersects(TypeFlags::ANY | TypeFlags::NEVER)
    {
        return false;
    }
    let number = checker.number_type;
    checker.begin_query();
    checker.is_type_assignable_to(ty, number)
}
