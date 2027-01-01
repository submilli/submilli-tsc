//! Where an object literal goes, and so the types that its members are read
//! at: a place of a type that is written (a variable's, a parameter's, a
//! result's, a cast's), which takes the literal's own type and is all that
//! a reader knows of it, or none, where the literal's own type is.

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

use crate::ast::{Ast, get_containing_function, is_const_assertion, skip_parentheses};
use crate::prelude::{Checker, ContextFlags, Node, SyntaxKind, TypeFlags, TypeId};
use crate::type_parts::{recorded_type, union_members};

/// The types that the members of a literal are read at.
pub(super) enum Place {
    /// The literal's own.
    Own,
    /// Those of a place that takes it: each member of its union that the
    /// literal is of.
    Types(Vec<TypeId>),
    /// None: its place has no such member (`unknown`, `object`).
    Unread,
}

/// Where the object literal `literal` goes.
pub(super) fn of_literal(checker: &mut Checker<'_>, ast: &Ast, literal: Node) -> Place {
    let Some(Typed { value, whole }) = typed_place(ast, literal) else {
        return Place::Own;
    };
    let ty = checker.get_contextual_type(value, ContextFlags::NONE);
    if ty.is_nil() {
        // (A part of a value whose place says nothing of its parts.)
        let around = checker.get_contextual_type(whole, ContextFlags::NONE);
        let is_own = value == whole || around.is_nil() || is_evolving(checker, ast, whole);
        return if is_own { Place::Own } else { Place::Unread };
    }
    if checker.ty(ty).flags.intersects(TypeFlags::ANY) {
        return if is_evolving(checker, ast, whole) {
            Place::Own
        } else {
            Place::Unread
        };
    }
    let parts = union_members(checker, ty);
    if parts.len() == 1 {
        return Place::Types(parts);
    }
    let Some(own) = recorded_type(checker, literal) else {
        return Place::Own;
    };
    let own = checker.get_regular_type_of_object_literal(own);
    let of: Vec<TypeId> = parts
        .iter()
        .copied()
        .filter(|&part| checker.is_type_assignable_to(own, part))
        .collect();
    Place::Types(if of.is_empty() { parts } else { of })
}

/// Whether the place that takes `value` is of no written type, and so of that
/// of what it is given: `let x; x = value;`, and `xs.push(value)` of a
/// `const xs = [];`.
fn is_evolving(checker: &mut Checker<'_>, ast: &Ast, value: Node) -> bool {
    let parent = value.parent(ast);
    if parent.kind(ast) != SyntaxKind::CallExpression {
        let is_assigned = parent.kind(ast) == SyntaxKind::BinaryExpression;
        return is_assigned && {
            let ty = checker.get_contextual_type(value, ContextFlags::NONE);
            ty.is_some() && checker.ty(ty).flags.intersects(TypeFlags::ANY)
        };
    }
    let callee = skip_parentheses(ast, parent.expression(ast));
    callee.kind(ast) == SyntaxKind::PropertyAccessExpression
        && recorded_type(checker, callee.expression(ast)) == Some(checker.auto_array_type)
}

/// A value that a place of a written type takes.
struct Typed {
    /// The expression that gives the literal, whole.
    value: Node,
    /// The one that the place takes, of which that is the value or a part.
    whole: Node,
}

/// The place of a written type that the literal `literal` goes to, through
/// the expressions that give it, the literals it is a part of and the
/// function literals that return it; `None` where its own type is read.
fn typed_place(ast: &Ast, literal: Node) -> Option<Typed> {
    let mut whole = literal;
    let mut value = literal;
    let mut is_part = false;
    loop {
        let parent = whole.parent(ast);
        if parent.is_nil() {
            return None;
        }
        let gives = match parent.kind(ast) {
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => true,
            // (Its type is the value's own, and its context another.)
            SyntaxKind::SatisfiesExpression => !is_part,
            SyntaxKind::ConditionalExpression => parent.condition(ast) != whole,
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => {
                if !is_const_assertion(ast, parent) {
                    return Some(Typed { value, whole });
                }
                true
            }
            SyntaxKind::BinaryExpression => match parent.operator_token(ast).kind(ast) {
                SyntaxKind::QuestionQuestionToken | SyntaxKind::BarBarToken => true,
                SyntaxKind::AmpersandAmpersandToken | SyntaxKind::CommaToken => {
                    parent.right(ast) == whole
                }
                SyntaxKind::EqualsToken
                | SyntaxKind::QuestionQuestionEqualsToken
                | SyntaxKind::BarBarEqualsToken
                | SyntaxKind::AmpersandAmpersandEqualsToken => {
                    return is_given_alone(ast, parent, whole).then_some(Typed { value, whole });
                }
                _ => false,
            },
            _ => false,
        };
        if gives {
            whole = parent;
            if !is_part {
                value = parent;
            }
            continue;
        }
        let container = match parent.kind(ast) {
            SyntaxKind::VariableDeclaration
            | SyntaxKind::Parameter
            | SyntaxKind::PropertyDeclaration => {
                let is_typed = !parent.type_(ast).is_nil() && parent.initializer(ast) == whole;
                return is_typed.then_some(Typed { value, whole });
            }
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                let is_argument = parent.expression(ast) != whole;
                return is_argument.then_some(Typed { value, whole });
            }
            SyntaxKind::PropertyAssignment | SyntaxKind::SpreadAssignment => parent.parent(ast),
            SyntaxKind::ArrayLiteralExpression => parent,
            SyntaxKind::ReturnStatement | SyntaxKind::ArrowFunction => {
                let function = match parent.kind(ast) {
                    SyntaxKind::ArrowFunction => parent,
                    _ => get_containing_function(ast, parent),
                };
                if function.is_nil() {
                    return None;
                }
                match function.kind(ast) {
                    _ if !function.type_(ast).is_nil() => return Some(Typed { value, whole }),
                    SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => function,
                    SyntaxKind::MethodDeclaration
                        if function.parent(ast).kind(ast)
                            == SyntaxKind::ObjectLiteralExpression =>
                    {
                        function.parent(ast)
                    }
                    _ => return None,
                }
            }
            _ => return None,
        };
        is_part = true;
        whole = container;
    }
}

/// Whether the assignment `assignment` gives `value` to a variable, a member
/// or an element, and its own value, whose type is `value`'s, to nothing.
fn is_given_alone(ast: &Ast, assignment: Node, value: Node) -> bool {
    let target = skip_parentheses(ast, assignment.left(ast));
    let mut at = assignment.parent(ast);
    while at.kind(ast) == SyntaxKind::ParenthesizedExpression {
        at = at.parent(ast);
    }
    assignment.right(ast) == value
        && matches!(
            target.kind(ast),
            SyntaxKind::Identifier
                | SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
        )
        && at.kind(ast) == SyntaxKind::ExpressionStatement
}
