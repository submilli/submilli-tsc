//! The object rests of the program's patterns, and the type of the value
//! each copies (rows `generic-rest`, O-146, and `this-mapped-rest`, O-181).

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

use rustc_hash::FxHashSet;

use crate::ast::{Ast, is_assignment_target, skip_parentheses};
use crate::prelude::{Checker, Name, Node, SyntaxKind, TypeId};
use crate::type_parts::recorded_type;

/// An object rest (`...rest` of `{ a, ...rest }`): the type of the value it
/// copies, and the names of the properties its pattern reads, which it
/// leaves out.
pub(super) struct Rest {
    pub(super) source: TypeId,
    pub(super) left_out: FxHashSet<Name>,
}

/// The rest that `node` is, of a declaration's or an assignment's pattern.
pub(super) fn rest(checker: &mut Checker<'_>, ast: &Ast, node: Node) -> Option<Rest> {
    let pattern = node.parent(ast);
    let (source, elements): (TypeId, Vec<Node>) = match node.kind(ast) {
        SyntaxKind::BindingElement
            if node.dot_dot_dot_token(ast).is_some()
                && pattern.kind(ast) == SyntaxKind::ObjectBindingPattern =>
        {
            (
                checker.type_of_rest_source(node, pattern.parent(ast)),
                pattern.elements(ast).iter().collect(),
            )
        }
        SyntaxKind::SpreadAssignment if is_assigned_pattern(ast, pattern) => (
            assigned_value(checker, ast, pattern)?,
            pattern.properties(ast).iter().collect(),
        ),
        _ => return None,
    };
    if source.is_nil() {
        return None;
    }
    let mut left_out = FxHashSet::default();
    for element in elements.into_iter().filter(|&element| element != node) {
        let (name, named) = checker.get_destructuring_property_name(element);
        if named {
            left_out.insert(ast.names.intern(name.as_ref()));
        }
    }
    Some(Rest { source, left_out })
}

/// Whether the object literal `literal` is the pattern of an assignment.
pub(super) fn is_assigned_pattern(ast: &Ast, literal: Node) -> bool {
    literal.kind(ast) == SyntaxKind::ObjectLiteralExpression && is_assignment_target(ast, literal)
}

/// The type of the value that `pattern`, a literal in an assignment's
/// pattern, takes apart: from the assigned value (or a `for…of`'s element),
/// each step into it by the checker's own reads of a pattern's element.
fn assigned_value(checker: &mut Checker<'_>, ast: &Ast, pattern: Node) -> Option<TypeId> {
    // The literals from the pattern out to the assignment's, each with the
    // default of the pattern in it.
    let mut steps: Vec<(Node, Node, Option<Node>)> = Vec::new();
    let mut inner = pattern;
    let mut ty = loop {
        let mut value = inner;
        let mut default = None;
        let mut parent = value.parent(ast);
        while parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
            value = parent;
            parent = value.parent(ast);
        }
        if parent.kind(ast) == SyntaxKind::BinaryExpression {
            let is_default = is_assignment_target(ast, parent);
            if !is_default {
                break recorded_type(checker, skip_parentheses(ast, parent.right(ast)))?;
            }
            default = Some(parent.right(ast));
            value = parent;
            parent = value.parent(ast);
        }
        match parent.kind(ast) {
            SyntaxKind::ForOfStatement => break checker.check_right_hand_side_of_for_of(parent),
            SyntaxKind::PropertyAssignment => {
                steps.push((parent, parent, default));
                inner = parent.parent(ast);
            }
            SyntaxKind::ArrayLiteralExpression => {
                steps.push((parent, value, default));
                inner = parent;
            }
            _ => return None,
        }
    };
    while let Some((holder, element, default)) = steps.pop() {
        ty = if holder.kind(ast) == SyntaxKind::PropertyAssignment {
            checker.get_type_of_destructured_property(ty, holder.name(ast))
        } else {
            let index = holder
                .elements(ast)
                .iter()
                .position(|written| written == element)?;
            checker.get_type_of_destructured_array_element(ty, i32::try_from(index).ok()?)
        };
        if let Some(default) = default.and_then(|default| recorded_type(checker, default)) {
            let present = checker.get_non_undefined_type(ty);
            ty = checker.get_union_type_exported(&[present, default]);
        }
    }
    Some(ty)
}
