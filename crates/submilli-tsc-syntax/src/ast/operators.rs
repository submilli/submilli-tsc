//! Where a long chain of binary operators ends.
//!
//! `a + b + c` nests to the left, so each operand of a chain of N operators is
//! under up to N of them, and who looks for what an operand is in (a scope, a
//! `this` container, the `if` that a condition is of) climbs them all, which
//! is the square of the chain's length. The climb of a long chain is made once
//! here, and kept (HRD-002, D-2113). The answer is that of the climb.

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

use crate::ast::{Ast, NodeCache, is_logical_or_coalescing_binary_expression};
use crate::prelude::{Node, SyntaxKind};

/// The operators that are climbed before anything is kept: nearly every chain
/// is shorter.
const NEAR: usize = 32;

/// The ends that are known, by the operators under them.
#[derive(Default)]
pub(crate) struct OperatorChains {
    /// Of a chain of any binary operators.
    any: NodeCache<Node>,
    /// Of one of `&&`, `||` and `??` alone.
    logical: NodeCache<Node>,
    /// Of one of the same operator, each the left operand of the next.
    same: NodeCache<Node>,
}

impl Ast {
    /// The outermost of the binary expressions that `node` is in with nothing
    /// between them: `node` itself where its parent is none.
    #[must_use]
    pub fn outermost_operator(&self, node: Node) -> Node {
        self.end_of_operators(node, &self.caches.operators.any, |_, parent| {
            parent.kind(self) == SyntaxKind::BinaryExpression
        })
    }

    /// [`Self::outermost_operator`] of `&&`, `||` and `??` alone.
    #[must_use]
    pub fn outermost_logical_operator(&self, node: Node) -> Node {
        self.end_of_operators(node, &self.caches.operators.logical, |_, parent| {
            is_logical_or_coalescing_binary_expression(self, parent)
        })
    }

    /// The outermost of the chain of one operator that the binary expression
    /// `node` starts, each expression the left operand of the next.
    #[must_use]
    pub fn outermost_of_same_operator(&self, node: Node) -> Node {
        let operator = node.operator_token(self).kind(self);
        self.end_of_operators(node, &self.caches.operators.same, |child, parent| {
            parent.kind(self) == SyntaxKind::BinaryExpression
                && parent.left(self) == child
                && parent.operator_token(self).kind(self) == operator
        })
    }

    fn end_of_operators(
        &self,
        node: Node,
        known: &NodeCache<Node>,
        is_operator: impl Fn(Node, Node) -> bool,
    ) -> Node {
        let mut end = node;
        for _ in 0..NEAR {
            let parent = end.parent(self);
            if !is_operator(end, parent) {
                return end;
            }
            end = parent;
        }
        let mut climbed = Vec::new();
        loop {
            if let Some(further) = known.get(end) {
                end = further;
                break;
            }
            climbed.push(end);
            let parent = end.parent(self);
            if !is_operator(end, parent) {
                break;
            }
            end = parent;
        }
        for operator in climbed {
            known.insert(operator, end);
        }
        end
    }
}
