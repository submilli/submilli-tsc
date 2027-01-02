//! The contextual types that are pushed while an expression is checked
//! (Go `contextualInfos`), and the search for a node's.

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

/// The entries that a search compares one by one: nearly every stack is
/// shorter.
const NEAR: usize = 32;

/// A stack of contextual types.
///
/// Every parent of a literal asks for its node's entry, so in literals nested
/// N deep a search of the whole stack made the cube of N (D-2113): the
/// entries past the first [`NEAR`] are found by their node.
#[derive(Default)]
pub struct ContextualInfos {
    stack: Vec<ContextualInfo>,
    /// Of each node with an entry past the first [`NEAR`]: its first there.
    far: FxHashMap<Node, Far>,
}

/// The first entries of a node past the first [`NEAR`], by their index.
#[derive(Clone, Copy, Debug)]
struct Far {
    any: usize,
    /// The first that is no cache.
    pushed: Option<usize>,
}

impl ContextualInfos {
    pub fn push(&mut self, node: Node, t: TypeId, is_cache: bool) {
        let index = self.stack.len();
        self.stack.push(ContextualInfo { node, t, is_cache });
        if index >= NEAR {
            let far = self.far.entry(node).or_insert(Far {
                any: index,
                pushed: None,
            });
            if !is_cache && far.pushed.is_none() {
                far.pushed = Some(index);
            }
        }
    }

    pub fn pop(&mut self) {
        let Some(info) = self.stack.pop() else {
            return;
        };
        let index = self.stack.len();
        if index >= NEAR
            && let Some(far) = self.far.get_mut(&info.node)
        {
            if far.any == index {
                self.far.remove(&info.node);
            } else if far.pushed == Some(index) {
                far.pushed = None;
            }
        }
    }

    #[must_use]
    pub fn last(&self) -> Option<&ContextualInfo> {
        self.stack.last()
    }

    /// The first entry of `node`, among those that are caches too where
    /// `include_caches`.
    #[must_use]
    pub fn find(&self, node: Node, include_caches: bool) -> Option<ContextualInfo> {
        let near = self
            .stack
            .iter()
            .take(NEAR)
            .find(|info| node == info.node && (include_caches || !info.is_cache));
        if near.is_some() || self.stack.len() <= NEAR {
            return near.copied();
        }
        let far = self.far.get(&node)?;
        let index = if include_caches {
            Some(far.any)
        } else {
            far.pushed
        };
        self.stack.get(index?).copied()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::arithmetic_side_effects)]
    use super::*;

    /// What the pin's search of the whole stack finds.
    fn first(stack: &[ContextualInfo], node: Node, include_caches: bool) -> Option<TypeId> {
        stack
            .iter()
            .find(|info| info.node == node && (include_caches || !info.is_cache))
            .map(|info| info.t)
    }

    #[test]
    fn a_search_finds_the_first_entry_of_a_node_at_every_depth() {
        let mut infos = ContextualInfos::default();
        let mut whole: Vec<ContextualInfo> = Vec::new();
        let mut random: u32 = 7;
        for step in 1..4_000_u32 {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            // (The stack grows to some hundred entries, and ends empty.)
            let grows = if step < 2_000 { 9 } else { 6 };
            if (random >> 8) % 16 < grows {
                let node = Node(u64::from((random >> 16) % 60 + 1));
                let is_cache = (random >> 24) % 3 == 0;
                infos.push(node, TypeId(step), is_cache);
                whole.push(ContextualInfo {
                    node,
                    t: TypeId(step),
                    is_cache,
                });
            } else {
                infos.pop();
                whole.pop();
            }
            for node in 1..=60 {
                let node = Node(node);
                for caches in [false, true] {
                    assert_eq!(
                        infos.find(node, caches).map(|info| info.t),
                        first(&whole, node, caches)
                    );
                }
            }
        }
    }
}
