//! The values of an enum's members as the checker computed them (PRF-013:
//! shared by the lowering's build of an enum and `feature_rules`).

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
use crate::prelude::{Checker, LiteralValue, Node, SyntaxKind};
use crate::sources::literal_text;

/// The values of an enum's members, as the checker computed them.
#[derive(Clone, Debug)]
pub(crate) enum EnumValues {
    Numbers(Vec<(String, f64)>),
    Strings(Vec<(String, String)>),
    /// Of number and string members both (row `enum-forms`).
    Mixed,
    /// A member whose value is computed at run time: its name and node.
    Computed(String, Node),
    /// A member whose name is neither an identifier nor a string.
    Unnamed(Node),
}

/// The values of the members of the enum `declaration`.
pub(crate) fn enum_values(
    ast: &Ast,
    checker: &mut Checker<'_>,
    declarations: &[Node],
) -> EnumValues {
    let mut numbers = Vec::new();
    let mut strings = Vec::new();
    let members = declarations
        .iter()
        .flat_map(|declaration| declaration.members(ast).iter());
    for member in members {
        let Some(name) = member_name(ast, member) else {
            return EnumValues::Unnamed(member);
        };
        match checker.get_enum_member_value(member).value {
            // TypeScript writes a member of `-0` as `0` (`constantExpression`
            // in its emit: `-0 < 0` is false), so the enum holds `+0`.
            Some(LiteralValue::Number(number)) => {
                let value = if number.0 == 0.0 { 0.0 } else { number.0 };
                numbers.push((name, value));
            }
            Some(LiteralValue::String(text)) => strings.push((name, literal_text(&text))),
            Some(LiteralValue::Bool(_) | LiteralValue::PseudoBigInt(_)) | None => {
                return EnumValues::Computed(name, member);
            }
        }
    }
    match (numbers.is_empty(), strings.is_empty()) {
        (_, true) => EnumValues::Numbers(numbers),
        (true, false) => EnumValues::Strings(strings),
        (false, false) => EnumValues::Mixed,
    }
}

/// Whether the enum of the declarations `declarations` is of number and
/// string members both, by the checker's values of its members, as its
/// build decides it (`enum_values`; row `enum-forms`): shared with the
/// rule of the feature (`feature_rules`), whose error covers the build's
/// refusal.
pub(crate) fn is_mixed_enum(ast: &Ast, checker: &mut Checker<'_>, declarations: &[Node]) -> bool {
    matches!(enum_values(ast, checker, declarations), EnumValues::Mixed)
}

/// The name a member declares: an identifier, or a string.
fn member_name(ast: &Ast, member: Node) -> Option<String> {
    let name = member.name(ast);
    match name.kind(ast) {
        SyntaxKind::Identifier => Some(literal_text(name.text(ast))),
        SyntaxKind::StringLiteral => Some(literal_text(name.text(ast))),
        _ => None,
    }
}
