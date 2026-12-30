//! Which call runs a function while it is asked what that gives (PRF-293, D-1726): what the
//! function reads of what it is given is told by the tests before that one call, whoever else
//! calls it (an exported function, a method, one that is given on).
//!
//! What it does not own: what is told at the call (`calls`).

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

use super::function_around;
use crate::ast::{Ast, is_node_descendant_of};
use crate::prelude::Node;

/// The calls, each within the function that the one before it runs, that are told apart.
const TOLD: usize = 3;

/// The functions that are being run, the innermost first, each with the call that runs it, as far
/// as they are told. One that a call within itself runs may be so any number of times.
#[derive(Clone, Default, PartialEq, Eq, Hash)]
pub(in crate::predicate_rules) struct Runs(Rc<[Run]>);

/// A function, and the call that runs it.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Run {
    pub(super) function: Node,
    pub(super) call: Node,
}

impl Runs {
    /// These, where `call` runs `function` within them; where no call is told to, those of the
    /// functions around it.
    pub(in crate::predicate_rules) fn within(
        &self,
        ast: &Ast,
        function: Node,
        call: Option<Node>,
    ) -> Self {
        let Some(call) = call else {
            let around = |one: &&Run| {
                one.function != function && is_node_descendant_of(ast, function, one.function)
            };
            return Self(self.0.iter().filter(around).copied().collect());
        };
        let run = Run { function, call };
        if self.0.first() == Some(&run) {
            return self.clone();
        }
        Self(
            std::iter::once(run)
                .chain(self.0.iter().copied())
                .take(TOLD)
                .collect(),
        )
    }

    /// What runs `function`, if it is told, with those that the call is within.
    pub(super) fn of(&self, function: Node) -> Option<(Run, Self)> {
        let at = self.0.iter().position(|one| one.function == function)?;
        let outer = self.0.iter().skip(at).skip(1).copied().collect();
        self.0.get(at).map(|&run| (run, Self(outer)))
    }

    pub(in crate::predicate_rules) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Run {
    /// Whether the function calls itself so.
    pub(super) fn is_by_itself(self, ast: &Ast) -> bool {
        function_around(ast, self.call) == self.function
    }
}
