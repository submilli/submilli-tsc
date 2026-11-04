//! Where a JSDoc comment hangs: its root, host and the signature of its host. The
//! JSDoc nodes are the parser's.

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

use crate::prelude::*;

// Go: ast/utilities.go:4138 IsJSDocNameReferenceContext
pub fn is_js_doc_name_reference_context(ast: &Ast, node: Node) -> bool {
    node.flags(ast).intersects(NodeFlags::JS_DOC)
        && find_ancestor(ast, node, &|node: Node| {
            is_js_doc_name_reference(ast, node) || is_js_doc_link_like(ast, node)
        })
        .is_some()
}

// GetJSDocRoot returns the containing JSDoc node for a node inside a JSDoc comment.
// Go: ast/utilities.go:4145 GetJSDocRoot
pub fn get_js_doc_root(ast: &Ast, node: Node) -> Node {
    find_ancestor(ast, node.parent(ast), &|n: Node| {
        n.kind(ast) == SyntaxKind::JsDoc
    })
}

// GetJSDocHost returns the declaration that the JSDoc comment containing the given node is attached to.
// Go: ast/utilities.go:4152 GetJSDocHost
pub fn get_js_doc_host(ast: &Ast, node: Node) -> Node {
    let js_doc = get_js_doc_root(ast, node);
    if js_doc.is_nil() {
        return Node::NIL;
    }
    js_doc.parent(ast)
}

// GetHostSignatureFromJSDoc returns the function-like declaration that hosts the JSDoc comment
// containing the given node. This is used to resolve @link references to parameters.
// Go: ast/utilities.go:4162 GetHostSignatureFromJSDoc
pub fn get_host_signature_from_js_doc(ast: &Ast, node: Node) -> Node {
    let host = get_js_doc_host(ast, node);
    if host.is_nil() {
        return Node::NIL;
    }
    // !!! Strada's getEffectiveJSDocHost applies JS assignment pattern transforms (getSourceOfAssignment, getSourceOfDefaultedAssignment, etc.) not yet ported
    if is_property_signature_declaration(ast, host)
        && host.type_(ast).is_some()
        && is_function_like(ast, host.type_(ast))
    {
        return host.type_(ast);
    }
    if is_function_like(ast, host) {
        return host;
    }
    Node::NIL
}

// Finds the declaration that owns the JSDoc for a function-like node.
// Keep in sync with getNextJSDocCommentLocation in the API's src/ast/jsdoc.ts
// Go: ast/utilities.go:4180 GetNextJSDocCommentLocation
pub fn get_next_js_doc_comment_location(ast: &Ast, node: Node) -> Node {
    let parent = node.parent(ast);
    if parent.is_some() {
        match parent.kind(ast) {
            SyntaxKind::PropertyAssignment
            | SyntaxKind::ExportAssignment
            | SyntaxKind::PropertyDeclaration
            | SyntaxKind::VariableDeclaration
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::ReturnStatement
            | SyntaxKind::VariableStatement
            | SyntaxKind::ExpressionStatement => return parent,
            SyntaxKind::VariableDeclarationList => {
                if parent.declarations(ast).nodes(ast).get(0) == node {
                    return parent;
                }
            }
            _ => {}
        }
    }
    Node::NIL
}
