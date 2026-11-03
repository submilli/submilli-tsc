//! Text of entity and property names.

use crate::prelude::*;

// PORT: Go `getTextOfNode func(*Node) string` may be nil, so it is an Option.
// Go: ast/utilities.go:2238 EntityNameToString
pub fn entity_name_to_string(
    ast: &Ast,
    name: Node,
    get_text_of_node: Option<&dyn Fn(Node) -> String>,
) -> String {
    match name.kind(ast) {
        SyntaxKind::ThisKeyword => {
            return "this".to_string();
        }
        SyntaxKind::Identifier | SyntaxKind::PrivateIdentifier => match get_text_of_node {
            Some(f) if !node_is_synthesized(ast, name) => return f(name),
            _ => return name.text(ast).to_string(),
        },
        SyntaxKind::QualifiedName => {
            return entity_name_to_string(ast, name.left(ast), get_text_of_node)
                + "."
                + &entity_name_to_string(ast, name.right(ast), get_text_of_node);
        }
        SyntaxKind::PropertyAccessExpression => {
            return entity_name_to_string(ast, name.expression(ast), get_text_of_node)
                + "."
                + &entity_name_to_string(ast, name.name(ast), get_text_of_node);
        }
        _ => {}
    }
    panic!("Unhandled case in EntityNameToString")
}

// Go: ast/utilities.go:2257 GetTextOfPropertyName
pub fn get_text_of_property_name(ast: &Ast, name: Node) -> String {
    let (text, _) = try_get_text_of_property_name(ast, name);
    text
}

// Go: ast/utilities.go:2262 TryGetTextOfPropertyName
// PORT: this returns an owned copy. `try_get_property_name_text` is the
// same with no copy.
pub fn try_get_text_of_property_name(ast: &Ast, name: Node) -> (String, bool) {
    match try_get_property_name_text(ast, name) {
        Some(text) => (text.into_owned(), true),
        None => (String::new(), false),
    }
}

// Go: ast/utilities.go:2262 TryGetTextOfPropertyName
// PORT: Go returns the node's string with no copy. This borrows the
// node text in the same way. `None` is Go's `"", false`.
// PERF: pathsdiag1. `for_each_property_assignment` reads the name of each
// property it passes. An owned copy for each one was one malloc and free
// per step of the O(N^2) `paths` diagnostics (Bun 0137).
pub fn try_get_property_name_text(ast: &Ast, name: Node) -> Option<std::borrow::Cow<'_, str>> {
    match name.kind(ast) {
        SyntaxKind::Identifier
        | SyntaxKind::PrivateIdentifier
        | SyntaxKind::StringLiteral
        | SyntaxKind::NumericLiteral
        | SyntaxKind::BigIntLiteral
        | SyntaxKind::NoSubstitutionTemplateLiteral => Some(name.text(ast).into()),
        SyntaxKind::ComputedPropertyName => {
            is_string_or_numeric_literal_like(ast, name.expression(ast))
                .then(|| name.expression(ast).text(ast).into())
        }
        _ => None,
    }
}
