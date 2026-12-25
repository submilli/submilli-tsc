//! A flow walk that leaves out what some calls narrow (INT-160, D-1020), in
//! `submilli` mode, for the layer's rule of a written type predicate (O-43):
//! TypeScript narrows an array by `every` and a guard of an element, and
//! keeps that past a write of an element, so the rule asks what the body's
//! other tests show of the value. It leaves the calls out
//! ([`Checker::swap_left_out_calls`]) only while it asks, after the check:
//! at any other time none is, and the walk is the pin's.
//!
//! A loop's type found so is its own (the calls' key is a part of the
//! loop's, `get_flow_reference_key`), and so is an expression's kept for its
//! flow (`Checker::flow_type_cache`, swapped with the calls).
//!
//! What it does not own: which calls are left out, and why (the layer's
//! `predicate_rules`).
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

use super::FlowDependency;
use crate::prelude::*;

/// Calls whose predicates a flow walk leaves out, with the types of the
/// expressions it asked, which are of such walks alone.
#[derive(Default)]
pub struct LeftOutCalls {
    calls: FxHashSet<Node>,
    /// What tells the loops' types found without them from any other's.
    key: CacheHashKey,
    flow_types: FxHashMap<Node, (TypeId, Option<FlowDependency>)>,
}

impl LeftOutCalls {
    /// The calls `calls`, in any order.
    #[must_use]
    pub fn new(ast: &Ast, mut calls: Vec<Node>) -> Self {
        calls.sort_unstable();
        let mut key = KeyBuilder::default();
        for &call in &calls {
            key.write_node(ast, call);
        }
        Self {
            key: key.hash(),
            calls: calls.into_iter().collect(),
            flow_types: FxHashMap::default(),
        }
    }

    /// Whether none is left out.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.calls.is_empty()
    }

    /// Whether the predicate of `call` narrows nothing.
    pub(crate) fn has(&self, call: Node) -> bool {
        !self.calls.is_empty() && self.calls.contains(&call)
    }

    /// The key of the calls, where some are left out.
    pub(crate) fn key(&self) -> Option<CacheHashKey> {
        (!self.calls.is_empty()).then_some(self.key)
    }
}

impl Checker<'_> {
    /// Leaves `other`'s calls out of the walks from here, and gives those
    /// left out before in their place: a caller swaps twice, around what it
    /// asks.
    pub fn swap_left_out_calls(&mut self, other: &mut LeftOutCalls) {
        // (The types kept for the flow go with the calls they were asked
        // without.)
        let asked = std::mem::take(&mut self.flow_type_cache);
        std::mem::swap(&mut self.left_out_calls, other);
        self.flow_type_cache = std::mem::take(&mut self.left_out_calls.flow_types);
        other.flow_types = asked;
    }
}
