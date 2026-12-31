//! The ways back through a `finally` (PRF-201, D-1473). Its block is run where
//! its `try` ends, where that throws and where it returns, so the label it
//! starts at joins all of these; past the statement only the first are left,
//! which the binder says by a node of its own there (`REDUCE_LABEL`, the pin's).
//! A walk back that passes such a node goes on, at the label, by those alone.
//!
//! A walk tells few such ways to one node apart ([`Ways`]).
//!
//! What it does not own: what a walk asks (`members`, `supposed`). One that has
//! forgotten the node goes by every way, which shows less and never more.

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

use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use super::Members;
use crate::predicate_rules::Rules;
use crate::prelude::{FlowFlags, FlowNodeId};

/// The ways to one flow node, by the `finally`s passed, that a walk tells apart:
/// `finally`s within one another that are each left by a `break` too double them
/// at each level. Past these a walk forgets what it passed.
const WAYS: usize = 16;

/// The ways that one walk has told apart at each flow node.
#[derive(Default)]
pub(super) struct Ways(FxHashMap<FlowNodeId, FxHashSet<Past>>);

impl Ways {
    /// `place`, or its flow node with nothing passed where too many are told
    /// apart there.
    fn told(&mut self, (at, past): Place) -> Place {
        if past.0.is_none() {
            return (at, past);
        }
        let known = self.0.entry(at).or_default();
        if known.contains(&past) {
            return (at, past);
        }
        if known.len() >= WAYS {
            return (at, Past::default());
        }
        known.insert(past.clone());
        (at, past)
    }
}

/// The nodes past the `finally`s that a walk back is within, whose labels it has
/// not come to yet.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct Past(Option<Rc<[FlowNodeId]>>);

/// A flow node a walk back is at, with what it has passed.
pub(super) type Place = (FlowNodeId, Past);

impl Past {
    fn nodes(&self) -> &[FlowNodeId] {
        self.0.as_deref().unwrap_or_default()
    }

    /// This without `gone`, and with `added`.
    fn but(&self, gone: Option<FlowNodeId>, added: Option<FlowNodeId>) -> Self {
        let kept = self.nodes().iter().copied();
        let nodes: Rc<[FlowNodeId]> = kept
            .filter(|&node| Some(node) != gone)
            .chain(added)
            .collect();
        Self((!nodes.is_empty()).then_some(nodes))
    }
}

impl Rules<'_, '_, '_> {
    /// The places right before `at`, a node the proof made included, for a walk
    /// that has passed `past`, and told `ways` apart.
    pub(super) fn places_before(
        &self,
        members: &Members,
        place: (FlowNodeId, &Past),
        ways: &mut Ways,
    ) -> Vec<Place> {
        let before = self.each_before(members, place).into_iter();
        before.map(|before| ways.told(before)).collect()
    }

    fn each_before(&self, members: &Members, (at, past): (FlowNodeId, &Past)) -> Vec<Place> {
        if let Some(&(before, ..)) = members.conditions.get(&at) {
            return vec![(before, past.clone())];
        }
        if let Some(ways) = members.asserted.get(&at) {
            return ways.iter().map(|&way| (way, past.clone())).collect();
        }
        let ast = self.ast;
        let data = at.get_flow(ast);
        if data.flags.intersects(FlowFlags::REDUCE_LABEL) {
            // (Of a loop within the `finally`, the node is passed again.)
            return vec![(data.antecedent, past.but(Some(at), Some(at)))];
        }
        let reduced = past.nodes().iter().copied().find_map(|node| {
            let reduced = node.get_flow(ast).as_flow_reduce_label_data(ast);
            (reduced.target == at).then_some((node, reduced.antecedents))
        });
        if let Some((node, antecedents)) = reduced {
            let past = past.but(Some(node), None);
            let before = antecedents.into_iter();
            return before.map(|before| (before, past.clone())).collect();
        }
        let before = self.flows_before(at).into_iter();
        before.map(|before| (before, past.clone())).collect()
    }
}
