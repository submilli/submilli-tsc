//! The members that a destructuring of a reference reads (`const { p } =
//! o`, `[a] = t`), each narrowed by TypeScript as the read of the member
//! it takes (`getFlowTypeOfDestructuring`: `o["p"]` at the pattern's
//! value): what the rules that hold a narrowed read to the profile ask of
//! a pattern (`function_type_rules`, I-780; `narrowing_rules`).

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
use crate::prelude::{Checker, Node, SymbolId, SyntaxKind, TypeId, skip_parentheses};

/// The read of one element of a pattern.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PatternRead {
    /// The pattern's element (a binding element, a property of an
    /// assignment's pattern, an element of an array's).
    pub(crate) element: Node,
    /// The type of the value the element's pattern takes apart.
    pub(crate) receiver: TypeId,
    /// The member it reads, if a declared one.
    pub(crate) member: Option<SymbolId>,
    /// Whether it reads by an array pattern's index.
    pub(crate) indexed: bool,
    /// The member's type.
    pub(crate) declared: TypeId,
    /// Its type narrowed at the pattern's value.
    pub(crate) narrowed: TypeId,
    /// The element whose pattern holds this one, by its place among the
    /// reads.
    pub(crate) above: Option<usize>,
}

/// The reads of the elements of `pattern` (a binding pattern, or the
/// literal of a destructuring assignment) of the value `value`, each after
/// the element that holds it; none where `value` is no reference, whose
/// members TypeScript does not narrow. An element of a computed name that
/// is no literal, a rest and an omitted one read no one member.
pub(crate) fn reads(
    checker: &mut Checker<'_>,
    ast: &Ast,
    pattern: Node,
    value: Node,
) -> Vec<PatternRead> {
    let mut reads = Vec::new();
    let value = skip_parentheses(ast, value);
    if !is_pattern(ast, pattern)
        || !matches!(
            value.kind(ast),
            SyntaxKind::Identifier
                | SyntaxKind::ThisKeyword
                | SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
        )
    {
        return reads;
    }
    let Some(receiver) = checker
        .typed_facts()
        .expression(value)
        .map(|facts| facts.ty)
    else {
        return reads;
    };
    // An explicit stack: patterns nest as deep as the parser allows.
    let mut stack = vec![(pattern, receiver, None::<usize>)];
    while let Some((pattern, receiver, above)) = stack.pop() {
        let indexed = matches!(
            pattern.kind(ast),
            SyntaxKind::ArrayBindingPattern | SyntaxKind::ArrayLiteralExpression
        );
        let elements: Vec<Node> = if pattern.kind(ast) == SyntaxKind::ObjectLiteralExpression {
            pattern.properties(ast).iter().collect()
        } else {
            pattern.elements(ast).iter().collect()
        };
        for (index, element) in elements.into_iter().enumerate() {
            let Some(inner) = target(ast, element) else {
                continue;
            };
            let (name, named) = checker.get_destructuring_property_name(element);
            if !named {
                continue;
            }
            let name = ast.names.intern(name.as_ref());
            let declared = if indexed {
                let Ok(index) = i32::try_from(index) else {
                    continue;
                };
                checker.get_type_of_destructured_array_element(receiver, index)
            } else {
                checker.get_type_of_destructured_property(receiver, property_name(ast, element))
            };
            if checker.is_error_type(declared) {
                continue;
            }
            let apparent = checker.get_apparent_type_exported(receiver);
            let member = checker.get_property_of_type(apparent, &name);
            let narrowed = checker.get_flow_type_of_destructuring(element, declared);
            let place = reads.len();
            reads.push(PatternRead {
                element,
                receiver,
                member: member.is_some().then_some(member),
                indexed,
                declared,
                narrowed,
                above,
            });
            if is_pattern(ast, inner) {
                stack.push((inner, checker.get_non_undefined_type(narrowed), Some(place)));
            }
        }
    }
    reads
}

/// The pattern and the value of the destructuring that `node` is: a
/// variable's declaration, or an assignment.
pub(crate) fn destructuring(ast: &Ast, node: Node) -> Option<(Node, Node)> {
    let (pattern, value) = match node.kind(ast) {
        SyntaxKind::VariableDeclaration => (node.name(ast), node.initializer(ast)),
        SyntaxKind::BinaryExpression
            if node.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken =>
        {
            (skip_parentheses(ast, node.left(ast)), node.right(ast))
        }
        _ => return None,
    };
    (value.is_some() && is_pattern(ast, pattern)).then_some((pattern, value))
}

/// Whether `node` is a pattern: a binding's, or a destructuring
/// assignment's literal.
fn is_pattern(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ObjectBindingPattern
            | SyntaxKind::ArrayBindingPattern
            | SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::ArrayLiteralExpression
    )
}

/// What the element `element` of a pattern binds or writes: a name, a
/// target or a pattern; `None` of a rest or an omitted element.
fn target(ast: &Ast, element: Node) -> Option<Node> {
    match element.kind(ast) {
        SyntaxKind::BindingElement => {
            let name = element.name(ast);
            (name.is_some() && element.dot_dot_dot_token(ast).is_nil()).then_some(name)
        }
        SyntaxKind::PropertyAssignment => Some(element.initializer(ast)),
        SyntaxKind::ShorthandPropertyAssignment => Some(element.name(ast)),
        SyntaxKind::OmittedExpression
        | SyntaxKind::SpreadElement
        | SyntaxKind::SpreadAssignment => None,
        _ => Some(element),
    }
}

/// The target that the element `element` of an assignment's pattern writes;
/// `None` of a binding's element, a pattern, or an element with a default.
pub(crate) fn assigned(ast: &Ast, element: Node) -> Option<Node> {
    let default = element.kind(ast) == SyntaxKind::ShorthandPropertyAssignment
        && element.object_assignment_initializer(ast).is_some();
    if element.kind(ast) == SyntaxKind::BindingElement || default {
        return None;
    }
    target(ast, element).filter(|&target| {
        !is_pattern(ast, target) && target.kind(ast) != SyntaxKind::BinaryExpression
    })
}

/// The name of the property that the element `element` of an object's
/// pattern reads.
fn property_name(ast: &Ast, element: Node) -> Node {
    if element.kind(ast) == SyntaxKind::BindingElement {
        element.property_name_or_name(ast)
    } else {
        element.name(ast)
    }
}
