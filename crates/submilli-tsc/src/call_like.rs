//! The parts of a call-like expression that the lowering, the rule of row
//! `generic-value-conversions` and the detectors read alike (INT-045): a
//! call, a `new` or a tagged template, which the pin's checker reads as the
//! call of its tag (`getEffectiveCallArguments`: the template object
//! first, then the substitutions).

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

/// The callee of the call-like `node`: a call's or a `new`'s expression,
/// or a tagged template's tag.
pub(crate) fn callee_of(ast: &Ast, node: Node) -> Node {
    if node.kind(ast) == SyntaxKind::TaggedTemplateExpression {
        node.tag(ast)
    } else {
        node.expression(ast)
    }
}

/// The written arguments of the call-like `node`, each with its index
/// among the call's arguments as written: a call's or a `new`'s, or a
/// tagged template's substitutions, whose indexes start after its template
/// object's.
pub(crate) fn written_arguments(ast: &Ast, node: Node) -> Vec<(usize, Node)> {
    if node.kind(ast) != SyntaxKind::TaggedTemplateExpression {
        return node.arguments(ast).iter().enumerate().collect();
    }
    let template = node.template(ast);
    if template.kind(ast) != SyntaxKind::TemplateExpression {
        return Vec::new();
    }
    template
        .template_spans(ast)
        .nodes(ast)
        .iter()
        .zip(1..)
        .map(|(span, index)| (index, span.expression(ast)))
        .collect()
}
