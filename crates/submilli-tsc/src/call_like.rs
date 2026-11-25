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

/// Whether the cast `node` (`as`, `<T>`) is to its operand's own type, by
/// the checker's records of the two (`as const` in a constant context, `x
/// as typeof x`): a cast that names what its operand names, which the
/// lowering's callee and receiver routes (`casts`) and the rule of row
/// `builtin-namespace-write` (`namespace_rules`) read alike.
pub(crate) fn is_identity_cast(
    checker: &crate::prelude::Checker<'_>,
    ast: &Ast,
    node: Node,
) -> bool {
    let operand = crate::ast::skip_parentheses(ast, node.expression(ast));
    let facts = checker.typed_facts();
    match (facts.expression(node), facts.expression(operand)) {
        (Some(cast), Some(operand)) => cast.ty == operand.ty,
        _ => false,
    }
}

/// One step down an expression that names what its operand names, as a
/// member's receiver is named through it: parentheses, `!`, `satisfies`
/// and a cast to the operand's own type ([`is_identity_cast`]) give their
/// operand, a comma its right operand after its left one, whose value it
/// drops. The lowering's named receivers (`function_values`), its
/// namespaces' names and written members (`members`) and the rule of row
/// `builtin-namespace-write` (`namespace_rules`) read it alike.
pub(crate) enum NamedStep {
    /// The operand of a wrapper.
    Operand(Node),
    /// A comma's right operand, after the left one (`effect`).
    Comma { effect: Node, right: Node },
}

impl NamedStep {
    /// The expression the step names.
    pub(crate) fn named(&self) -> Node {
        match self {
            Self::Operand(operand) => *operand,
            Self::Comma { right, .. } => *right,
        }
    }
}

/// The [`NamedStep`] of `node`, where it is such a wrapper.
pub(crate) fn named_step(
    checker: &crate::prelude::Checker<'_>,
    ast: &Ast,
    node: Node,
) -> Option<NamedStep> {
    match node.kind(ast) {
        SyntaxKind::ParenthesizedExpression
        | SyntaxKind::NonNullExpression
        | SyntaxKind::SatisfiesExpression => Some(NamedStep::Operand(node.expression(ast))),
        SyntaxKind::BinaryExpression
            if node.operator_token(ast).kind(ast) == SyntaxKind::CommaToken =>
        {
            Some(NamedStep::Comma {
                effect: node.left(ast),
                right: node.right(ast),
            })
        }
        SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
            if is_identity_cast(checker, ast, node) =>
        {
            Some(NamedStep::Operand(node.expression(ast)))
        }
        _ => None,
    }
}
