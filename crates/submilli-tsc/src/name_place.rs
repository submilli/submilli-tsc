//! What a name is read for, by its place in the syntax alone: the meaning
//! (a value, a type or a namespace) and whether it is `Date` read for its
//! `UTC`. The hints of an unknown name (`hints::names`) and the names a
//! program may not use (`unavailable`) both ask.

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
use crate::prelude::{Node, SyntaxKind};

/// The meaning a name is read in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reading {
    Value,
    Type,
    Namespace,
}

/// The meaning the identifier `node` is read in, by its place alone.
pub(crate) fn reading_of(ast: &Ast, node: Node) -> Reading {
    let parent = node.parent(ast);
    match parent.kind(ast) {
        SyntaxKind::TypeReference => Reading::Type,
        // The left of a `typeof` query's name is a value (`typeof
        // config.port`), of any other qualified name a namespace.
        SyntaxKind::QualifiedName if parent.left(ast) == node => {
            let mut root = parent;
            while root.parent(ast).kind(ast) == SyntaxKind::QualifiedName {
                root = root.parent(ast);
            }
            if root.parent(ast).kind(ast) == SyntaxKind::TypeQuery {
                Reading::Value
            } else {
                Reading::Namespace
            }
        }
        SyntaxKind::ExpressionWithTypeArguments => {
            let heritage = parent.parent(ast);
            let implements = heritage.kind(ast) == SyntaxKind::HeritageClause
                && (heritage.token(ast) == SyntaxKind::ImplementsKeyword
                    || heritage.parent(ast).kind(ast) == SyntaxKind::InterfaceDeclaration);
            if implements {
                Reading::Type
            } else {
                Reading::Value
            }
        }
        // `import D = Date;`.
        SyntaxKind::ImportEqualsDeclaration => Reading::Namespace,
        _ => Reading::Value,
    }
}

/// Whether the expression or `typeof` name `node` is read for its member
/// `UTC` alone: `Date.UTC`, `(Date).UTC`, `Date!.UTC`, `Date["UTC"]`,
/// `typeof Date.UTC`.
pub(crate) fn reads_utc(ast: &Ast, node: Node) -> bool {
    const UTC: &str = "UTC";
    let mut object = node;
    let mut parent = object.parent(ast);
    while matches!(
        parent.kind(ast),
        SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
    ) || (parent.kind(ast) == SyntaxKind::SatisfiesExpression
        && parent.expression(ast) == object)
    {
        object = parent;
        parent = object.parent(ast);
    }
    match parent.kind(ast) {
        SyntaxKind::PropertyAccessExpression => {
            parent.expression(ast) == object && parent.name(ast).text(ast) == UTC
        }
        SyntaxKind::QualifiedName => {
            parent.left(ast) == object && parent.right(ast).text(ast) == UTC
        }
        SyntaxKind::ElementAccessExpression => {
            let argument = parent.argument_expression(ast);
            parent.expression(ast) == object
                && matches!(
                    argument.kind(ast),
                    SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
                )
                && argument.text(ast) == UTC
        }
        _ => false,
    }
}
