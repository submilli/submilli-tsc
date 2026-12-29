//! The object rests of the program's patterns, and the type of the value
//! each copies (rows `generic-rest`, O-146, `this-mapped-rest`, O-181, and
//! `instance-rest`, O-578).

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
use crate::prelude::{Checker, Name, Node, SyntaxKind, TypeFlags, TypeId};
use crate::type_parts::{recorded_type, union_members};

/// An object rest (`...rest` of `{ a, ...rest }`): the type of the value it
/// copies, and the names of the properties its pattern reads, which it
/// leaves out.
pub(super) struct Rest {
    pub(super) source: TypeId,
    /// The value itself, where the pattern takes apart one that an expression
    /// gives.
    pub(super) value: Option<Node>,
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
            let declaration = pattern.parent(ast);
            (
                checker.type_of_rest_source(node, declaration),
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
        } else {
            leave_out_by_key(checker, ast, element, source, &mut left_out);
        }
    }
    Some(Rest {
        source,
        value: value_of(ast, pattern),
        left_out,
    })
}

/// The expression that gives the value which `pattern`, of a declaration or an
/// assignment, takes apart: the initializer or the value assigned, and of a
/// pattern within another the value of its name in an object literal. None of
/// a parameter's, and where a default may be the value.
fn value_of(ast: &Ast, pattern: Node) -> Option<Node> {
    let mut names = Vec::new();
    let mut inner = pattern;
    let mut value = loop {
        let mut parent = inner.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::ParenthesizedExpression => inner = parent,
            SyntaxKind::VariableDeclaration => {
                break Some(parent.initializer(ast)).filter(|value| value.is_some())?;
            }
            SyntaxKind::BinaryExpression if !is_assignment_target(ast, parent) => {
                break parent.right(ast);
            }
            SyntaxKind::BindingElement if parent.initializer(ast).is_nil() => {
                names.push(parent.property_name(ast));
                parent = parent.parent(ast);
                inner = parent;
            }
            SyntaxKind::PropertyAssignment => {
                names.push(parent.name(ast));
                inner = parent.parent(ast);
            }
            _ => return None,
        }
    };
    while let Some(name) = names.pop() {
        value = skip_parentheses(ast, value);
        if value.kind(ast) != SyntaxKind::ObjectLiteralExpression || !is_plain_name(ast, name) {
            return None;
        }
        let mut found = None;
        for property in value.properties(ast).iter() {
            // (A spread or a computed key may give the name again.)
            if property.kind(ast) != SyntaxKind::PropertyAssignment
                || !is_plain_name(ast, property.name(ast))
            {
                return None;
            }
            if property.name(ast).text(ast) == name.text(ast) {
                found = Some(property.initializer(ast));
            }
        }
        value = found?;
    }
    Some(value)
}

/// Whether `name` is an identifier or a string that names a property.
fn is_plain_name(ast: &Ast, name: Node) -> bool {
    name.is_some()
        && matches!(
            name.kind(ast),
            SyntaxKind::Identifier | SyntaxKind::StringLiteral
        )
}

/// Adds the names of a value of the type `source` that the pattern's
/// `element`, of a computed key of more than one name (`[key]: value`), leaves
/// out of the rest's type, by TypeScript's own criterion (`getRestType`):
/// those whose literal type is of the key's.
fn leave_out_by_key(
    checker: &mut Checker<'_>,
    ast: &Ast,
    element: Node,
    source: TypeId,
    left_out: &mut FxHashSet<Name>,
) {
    let name = if element.kind(ast) == SyntaxKind::BindingElement {
        element.property_name(ast)
    } else {
        element.name(ast)
    };
    if name.is_nil() || name.kind(ast) != SyntaxKind::ComputedPropertyName {
        return;
    }
    let key = checker.get_literal_type_from_property_name(name);
    for part in union_members(checker, source) {
        for property in checker.get_properties_of_type(part).iter().copied() {
            let literal = checker.get_literal_type_from_property(
                property,
                TypeFlags::STRING_OR_NUMBER_LITERAL_OR_UNIQUE,
                false,
            );
            if checker.is_type_assignable_to(literal, key) {
                left_out.insert(checker.sym(property).name);
            }
        }
    }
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
