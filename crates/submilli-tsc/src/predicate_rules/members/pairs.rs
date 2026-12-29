//! What a test of an object's own members goes over is made for it (row
//! `index-signature-by-values`, O-506; D-1336): the array of
//! `Object.entries(v)`, and each `[key, value]` pair in it. What a body tests
//! of one tells of the object while it holds what the object gave it, so a
//! body that may write one tells nothing: `p[1] = "s"` before `typeof p[1]`
//! leaves the object's member as it was.
//!
//! What it does not own: a write of the object's own members, or of what they
//! hold (`predicate_rules::writes`).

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

use super::elements::By;
use crate::ast::{Ast, is_assignment_target};
use crate::prelude::{Node, SyntaxKind};

/// Whether the function `callback`, given to a call that goes over an object's
/// own members `by` what the object makes, leaves that as it is made: it is
/// given no array of them (a third parameter, a rest, `arguments`), and reads
/// each pair alone ([`is_pair_read_alone`]). An array's own elements are no
/// such copy.
pub(super) fn leaves_what_it_is_given(ast: &Ast, callback: Node, by: By) -> bool {
    if by == By::Element {
        return true;
    }
    let parameters = callback.parameters(ast);
    if parameters.iter().count() > 2
        || parameters
            .iter()
            .any(|parameter| parameter.dot_dot_dot_token(ast).is_some())
        || !uses_of(ast, callback, "arguments").is_empty()
    {
        return false;
    }
    if by != By::Entry {
        return true;
    }
    parameters
        .iter()
        .next()
        .is_some_and(|pair| is_pair_read_alone(ast, pair.name(ast), callback))
}

/// Whether what is within `within` does no more with the pair that `name`
/// declares than read one of the two (`p[1]`) or name them (`const [k, e] =
/// p`): it writes neither, and gives the pair to nothing that may.
pub(super) fn is_pair_read_alone(ast: &Ast, name: Node, within: Node) -> bool {
    uses_of(ast, within, name.text(ast))
        .into_iter()
        .filter(|&found| found != name)
        .all(|found| is_read_of_one(ast, found))
}

/// The identifiers `text` within `within` that may be a variable's.
fn uses_of(ast: &Ast, within: Node, text: &str) -> Vec<Node> {
    let mut uses = Vec::new();
    let mut stack = vec![within];
    while let Some(node) = stack.pop() {
        if node.kind(ast) == SyntaxKind::Identifier && node.text(ast) == text {
            let around = node.parent(ast);
            let is_member = matches!(
                around.kind(ast),
                SyntaxKind::PropertyAccessExpression | SyntaxKind::PropertyAssignment
            ) && around.name(ast) == node;
            if !is_member {
                uses.push(node);
            }
        }
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
    }
    uses
}

/// Whether the use `pair` of a pair's name reads one of the two, or names them.
fn is_read_of_one(ast: &Ast, pair: Node) -> bool {
    let Some(pair) = as_it_is_used(ast, pair) else {
        return false;
    };
    let around = pair.parent(ast);
    match around.kind(ast) {
        SyntaxKind::VariableDeclaration => {
            around.initializer(ast) == pair
                && around.name(ast).kind(ast) == SyntaxKind::ArrayBindingPattern
        }
        SyntaxKind::ElementAccessExpression if around.expression(ast) == pair => {
            let Some(one) = as_it_is_used(ast, around) else {
                return false;
            };
            let user = one.parent(ast);
            // (A call of it gives the pair as `this`.)
            match user.kind(ast) {
                SyntaxKind::DeleteExpression => false,
                SyntaxKind::CallExpression => user.expression(ast) != one,
                SyntaxKind::TaggedTemplateExpression => user.tag(ast) != one,
                _ => true,
            }
        }
        _ => false,
    }
}

/// The expression `node` with the parentheses and the assertions around it,
/// which give the same value; none where one of them is written.
fn as_it_is_used(ast: &Ast, node: Node) -> Option<Node> {
    let mut used = node;
    loop {
        if is_assignment_target(ast, used) {
            return None;
        }
        let around = used.parent(ast);
        if !matches!(
            around.kind(ast),
            SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SatisfiesExpression
        ) || around.expression(ast) != used
        {
            return Some(used);
        }
        used = around;
    }
}
