//! The keys of element accesses as the lowering and the rules after the
//! check read them (PRF-013: shared by the lowering and `delete_rules`):
//! whether a key is a literal, and the array index a property name is.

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

use crate::prelude::{Node, SyntaxKind};

/// Whether the key `key` of an element access is a literal, which has no
/// effect: a string, a number or a template of no substitution.
pub(crate) fn is_literal_key(ast: &crate::ast::Ast, key: Node) -> bool {
    matches!(
        crate::ast::skip_parentheses(ast, key).kind(ast),
        SyntaxKind::StringLiteral
            | SyntaxKind::NumericLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
    )
}

/// The array index the property name `name` is, as JavaScript reads an
/// element by it: the canonical name of an integer from 0 below 2^32 - 1
/// (`"0"`, `"12"`; not `"1.5"`, `"01"`, `"NaN"` or `"Infinity"`).
pub(crate) fn array_index(name: &str) -> Option<f64> {
    let index: u32 = name.parse().ok()?;
    (index < u32::MAX && index.to_string() == name).then_some(f64::from(index))
}
