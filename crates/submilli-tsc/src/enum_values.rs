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
use crate::prelude::{Checker, LiteralValue, Node, SymbolFlags, SyntaxKind};
use crate::sources::literal_text;
use rustc_hash::FxHashSet;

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

/// Whether the value the enum member `member` writes is computed at run
/// time whatever the types and the names in it are (a call, a member of an
/// object, a `let`), so that no fix of an error elsewhere makes it a
/// constant TypeScript evaluates (its evaluator's `evaluate`). A part an error
/// is at (`is_wrong`: `null` in `1 << null`, `foo` in `foo()`) is no reason:
/// its fix writes another. A constant's initializer is followed once: linear in
/// what it reaches.
pub(crate) fn is_run_time_value(
    ast: &Ast,
    checker: &mut Checker<'_>,
    member: Node,
    is_wrong: &dyn Fn(Node) -> bool,
) -> bool {
    let initializer = member.initializer(ast);
    if initializer.is_nil() {
        return false;
    }
    let mut followed: FxHashSet<Node> = FxHashSet::default();
    let mut pending = vec![initializer];
    while let Some(node) = pending.pop() {
        if is_wrong(node) {
            continue;
        }
        match node.kind(ast) {
            SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::NumericLiteral => {}
            SyntaxKind::CallExpression if is_wrong(node.expression(ast)) => {}
            SyntaxKind::ParenthesizedExpression => pending.push(node.expression(ast)),
            SyntaxKind::PrefixUnaryExpression => pending.push(node.operand(ast)),
            SyntaxKind::BinaryExpression => pending.extend([node.left(ast), node.right(ast)]),
            SyntaxKind::TemplateExpression => pending.extend(
                node.template_spans(ast)
                    .nodes(ast)
                    .iter()
                    .map(|span| span.expression(ast)),
            ),
            SyntaxKind::Identifier => match value_of_name(ast, checker, node) {
                Named::Constant(value) => {
                    if followed.insert(value) {
                        pending.push(value);
                    }
                }
                Named::Variable => return true,
                Named::Unknown => {}
            },
            // (A member of a name may be another enum's.)
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                let receiver = node.expression(ast);
                if is_wrong(receiver) {
                    continue;
                }
                let computed = match receiver.kind(ast) {
                    SyntaxKind::Identifier => {
                        !matches!(value_of_name(ast, checker, receiver), Named::Unknown)
                    }
                    SyntaxKind::PropertyAccessExpression => false,
                    _ => true,
                };
                if computed {
                    return true;
                }
            }
            _ => return true,
        }
    }
    false
}

/// What a name in an enum member's value is of ([`is_run_time_value`]).
enum Named {
    /// A `const` of no written type, by its initializer, which TypeScript
    /// evaluates.
    Constant(Node),
    /// Any other variable.
    Variable,
    /// Anything else: an enum or its member, a name of no declaration.
    Unknown,
}

/// What the name `name` is of.
fn value_of_name(ast: &Ast, checker: &mut Checker<'_>, name: Node) -> Named {
    let Some(symbol) = checker
        .typed_facts()
        .expression(name)
        .and_then(|facts| facts.symbol)
    else {
        return Named::Unknown;
    };
    if !checker.sym(symbol).flags.intersects(SymbolFlags::VARIABLE) {
        return Named::Unknown;
    }
    let declaration = checker.sym(symbol).value_declaration;
    if declaration.is_some()
        && declaration.kind(ast) == SyntaxKind::VariableDeclaration
        && declaration.type_(ast).is_nil()
        && declaration.initializer(ast).is_some()
        && checker.is_constant_variable(symbol)
    {
        return Named::Constant(declaration.initializer(ast));
    }
    Named::Variable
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
