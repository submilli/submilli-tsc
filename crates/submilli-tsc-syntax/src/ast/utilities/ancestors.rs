//! Walks up the parent chain (`find_ancestor` and its forms). The predicates that
//! such walks take are in the sibling modules.

use crate::prelude::*;

// Go: ast/utilities.go:955 SetImportsOfSourceFile
// PORT: skipped. Go documents it as "should never be called outside the
// parser". Parser data (`imports`) is fixed in `SourceFileInfo` when the
// program is installed, so there is nothing to set here.

// Go: ast/utilities.go:960 FindAncestor
/// Walks up the parents of a node to find the ancestor that matches the callback.
pub fn find_ancestor(ast: &Ast, mut node: Node, mut callback: impl FnMut(Node) -> bool) -> Node {
    while node.is_some() {
        if callback(node) {
            return node;
        }
        node = node.parent(ast);
    }
    Node::NIL
}

/// `find_ancestor` whose callback gets the view of each node (`NodeRef`):
/// a parent in the same store, and the kind and parent reads of the
/// callback, cost no block lookup. Same nodes, same order.
// PERF: checkid1. For the hot walks of the identifier and property access
// checks, which go to the root or near it.
#[inline]
pub fn find_ancestor_ref(ast: &Ast, node: Node, mut callback: impl FnMut(NodeRef) -> bool) -> Node {
    let mut node = NodeRef::new(ast, node);
    while node.is_some() {
        if callback(node) {
            return node.node();
        }
        node = node.parent(ast);
    }
    Node::NIL
}

// Go: ast/utilities.go:970 FindManyAncestors
/// Walks up the parents of `node` once. Slot `i` of the result is the nearest
/// ancestor that `callbacks[i]` matches, or nil. A node fills at most one
/// slot: the first callback that matches it and whose slot is still empty.
#[must_use]
pub fn find_many_ancestors(
    ast: &Ast,
    mut node: Node,
    callbacks: &[fn(&Ast, Node) -> bool],
) -> Vec<Node> {
    let mut ancestors = vec![Node::NIL; callbacks.len()];
    let mut found = 0usize;
    while node.is_some() {
        for (ancestor, callback) in ancestors.iter_mut().zip(callbacks) {
            if ancestor.is_nil() && callback(ast, node) {
                *ancestor = node;
                // At most one per slot.
                found = found.saturating_add(1);
                if found == callbacks.len() {
                    return ancestors;
                }
                break;
            }
        }
        node = node.parent(ast);
    }
    ancestors
}

/// `find_ancestor(node, |n| callback(n, n.kind()))`: the callback also gets
/// the node's Go `Kind`.
// PERF: U4 (CH7). The steps inside a published store read its records,
// found once (`frozen_find_ancestor`), not through the block lookup of
// every `kind()` and `parent()` read. Same nodes, same order.
pub fn find_ancestor_with_kind(
    ast: &Ast,
    mut node: Node,
    mut callback: impl FnMut(Node, SyntaxKind) -> bool,
) -> Node {
    loop {
        match frozen_find_ancestor(ast, node, &mut callback) {
            Some(AncestorWalk::Found(found)) => return found,
            Some(AncestorWalk::Next(next)) => node = next,
            None => {
                if node.is_nil() {
                    return Node::NIL;
                }
                if callback(node, node.kind(ast)) {
                    return node;
                }
                node = node.parent(ast);
            }
        }
    }
}

// Go: ast/utilities.go:990 FindAncestorKind
/// Walks up the parents of a node to find the ancestor that matches the kind.
// PERF: noderef1 G2. Through views (`NodeRef`): no block lookup for a
// parent in the same store.
pub fn find_ancestor_kind(ast: &Ast, node: Node, kind: SyntaxKind) -> Node {
    let mut node = NodeRef::new(ast, node);
    while node.is_some() {
        if node.kind(ast) == kind {
            return node.node();
        }
        node = node.parent(ast);
    }
    Node::NIL
}

// Go: ast/utilities.go:1008 ToFindAncestorResult
pub fn to_find_ancestor_result(b: bool) -> FindAncestorResult {
    if b {
        return FindAncestorResult::FIND_ANCESTOR_TRUE;
    }
    FindAncestorResult::FIND_ANCESTOR_FALSE
}

// Go: ast/utilities.go:1016 FindAncestorOrQuit
/// Walks up the parents of a node to find the ancestor that matches the callback.
pub fn find_ancestor_or_quit(
    ast: &Ast,
    mut node: Node,
    mut callback: impl FnMut(Node) -> FindAncestorResult,
) -> Node {
    while node.is_some() {
        let result = callback(node);
        if result == FindAncestorResult::FIND_ANCESTOR_QUIT {
            return Node::NIL;
        } else if result == FindAncestorResult::FIND_ANCESTOR_TRUE {
            return node;
        }
        node = node.parent(ast);
    }
    Node::NIL
}

/// `find_ancestor_or_quit` whose callback gets the view of each node
/// (`NodeRef`), as `find_ancestor_ref`.
#[inline]
pub fn find_ancestor_or_quit_ref(
    ast: &Ast,
    node: Node,
    mut callback: impl FnMut(NodeRef) -> FindAncestorResult,
) -> Node {
    let mut node = NodeRef::new(ast, node);
    while node.is_some() {
        let result = callback(node);
        if result == FindAncestorResult::FIND_ANCESTOR_QUIT {
            return Node::NIL;
        } else if result == FindAncestorResult::FIND_ANCESTOR_TRUE {
            return node.node();
        }
        node = node.parent(ast);
    }
    Node::NIL
}

// Go: ast/utilities.go:1029 IsNodeDescendantOf
// PERF: checkid1. Parent steps through views, as `find_ancestor_ref`.
pub fn is_node_descendant_of(ast: &Ast, node: Node, ancestor: Node) -> bool {
    let mut node = NodeRef::new(ast, node);
    while node.is_some() {
        if node.node() == ancestor {
            return true;
        }
        node = node.parent(ast);
    }
    false
}
