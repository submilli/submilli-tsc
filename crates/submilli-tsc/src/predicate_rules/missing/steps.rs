//! How a name of whole numbers is stepped by another name (`i += n`), and by a function that is
//! called (`const next = () => { i++; };`) (PRF-277, D-1677).
//!
//! What it does not own: what is asked of the name before the step (`least`), and which names
//! hold whole numbers alone.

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
use std::rc::Rc;

use super::bounds::Row;
use super::function_around;
use super::least::{
    Asked, At, Base, Demand, Fact, Holder, Read, Sum, Untold, number, stepped, steps_within,
    value_given,
};
use crate::ast::{is_assignment_target, skip_parentheses};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{uses_of, write_of};
use crate::prelude::{Node, SymbolId, SyntaxKind};

/// How the functions within the one that declares a name give it a value.
#[derive(Default)]
pub(in crate::predicate_rules) struct Steps {
    /// Each call that may run one, or the function, where a call that it is given to does.
    calls: Vec<Node>,
    is_up: bool,
    is_down: bool,
    /// The least of the numbers that it is given.
    least_given: Option<i64>,
}

/// Two sums that a name is given together: one with the other added, or taken from it.
#[derive(Clone, Copy)]
pub(super) struct Two {
    one: Sum,
    other: Sum,
    is_minus: bool,
}

/// Whether what is asked is met by a greater `holder` too, or by a less one.
fn is_met_by_greater(asked: Asked, holder: Holder) -> Option<bool> {
    match asked {
        Asked::Least(_) | Asked::Over(_) => Some(true),
        Asked::Room(_) => Some(false),
        Asked::Past(one, other) if one != other => Some(one == holder),
        Asked::Past(..) | Asked::Length => None,
    }
}

impl Rules<'_, '_, '_> {
    /// How the functions within the one that declares `symbol` step it: none where one gives it
    /// what is not told, or is run where that is not.
    pub(super) fn steps_elsewhere(&mut self, symbol: SymbolId) -> Option<Rc<Steps>> {
        if let Some(known) = self.writers.steps.get(&symbol) {
            return known.clone();
        }
        let found = self.steps_found(symbol).map(Rc::new);
        self.writers.steps.insert(symbol, found.clone());
        found
    }

    fn steps_found(&mut self, symbol: SymbolId) -> Option<Steps> {
        let ast = self.ast;
        let declaration = self.checker.sym(symbol).value_declaration;
        if declaration.is_nil() {
            return None;
        }
        let declaring = function_around(ast, declaration);
        let mut steps = Steps::default();
        if declaring.is_nil() || !self.pay_walk(declaring) {
            return None;
        }
        let mut met: FxHashSet<Node> = FxHashSet::default();
        for found in uses_of(ast, declaring.body(ast), declaration.name(ast).text(ast)) {
            let function = function_around(ast, found);
            if function == declaring
                || !is_assignment_target(ast, found)
                || !self.is_name_of(found, symbol)
            {
                continue;
            }
            steps.add(ast, write_of(ast, found)?)?;
            if met.insert(function) {
                steps.calls.extend(self.runs_within(function, declaring)?);
            }
        }
        Some(steps)
    }

    /// Where `declaring` runs `function`, or one around that: each a call, or a function that is
    /// run where it is written. None where it may be run by another, or later.
    fn runs_within(&mut self, function: Node, declaring: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        let mut at = function;
        loop {
            let around = function_around(ast, at);
            if around.is_nil() {
                return None;
            }
            let is_in_place = self.is_run_in_place(at);
            let runs = if is_in_place {
                vec![at]
            } else {
                let calls = self.calls_of(at)?;
                for &call in calls.iter() {
                    self.is_run_there(call.expression(ast), at, around)
                        .then_some(())?;
                }
                calls.to_vec()
            };
            if around == declaring {
                // (The flow past a jump does not pass the `finally`.)
                let mut leaves = rustc_hash::FxHashMap::default();
                let is_told = runs
                    .iter()
                    .all(|&run| !self.is_past_a_jump(run, declaring, &mut leaves));
                return is_told.then_some(runs);
            }
            at = around;
        }
    }

    /// Whether no function but the one that declares `symbol` gives it a value.
    pub(super) fn is_stepped_here_alone(&mut self, symbol: SymbolId) -> bool {
        self.steps_elsewhere(symbol)
            .is_some_and(|steps| steps.calls.is_empty())
    }

    /// Whether `node` runs what steps the name of `symbol`.
    pub(super) fn is_stepped_in(&mut self, node: Node, symbol: SymbolId) -> bool {
        self.steps_in(node, symbol).is_some()
    }

    fn steps_in(&mut self, node: Node, symbol: SymbolId) -> Option<Rc<Steps>> {
        if !self.checker.is_symbol_assigned(symbol) {
            return None;
        }
        let steps = self.steps_elsewhere(symbol)?;
        let is_run = steps.calls.iter().any(|&call| self.holds(node, call));
        is_run.then_some(steps)
    }

    /// Whether `demand` is met past the calls in `node` where it is before them, by how what they
    /// run steps the names it is about.
    pub(super) fn is_kept_by_steps(&mut self, node: Node, demand: Demand) -> bool {
        let names: Vec<SymbolId> = demand.names().collect();
        names.into_iter().all(|name| {
            let Some(steps) = self.steps_in(node, name) else {
                return true;
            };
            match is_met_by_greater(demand.asked, Holder::Symbol(name)) {
                Some(true) => {
                    !steps.is_down
                        && steps.least_given.is_none_or(|given| {
                            matches!(demand.asked, Asked::Least(_)) && given >= demand.least
                        })
                }
                Some(false) => !steps.is_up && steps.least_given.is_none(),
                None => false,
            }
        })
    }

    /// Whether `fact`, which `test` tells, is so past the whole of it: nothing that it runs steps
    /// a name of it.
    pub(super) fn is_told_past_steps(&mut self, test: Node, fact: Fact) -> bool {
        let (Fact::Most(one, other) | Fact::Apart(one, other)) = fact;
        [one, other].into_iter().all(|sum| match sum.base {
            Base::Name(Holder::Symbol(name)) => !self.is_stepped_in(test, name),
            // (Nothing gives a number that is not whole another value.)
            Base::Name(Holder::Above(_) | Holder::Far(_)) | Base::Zero | Base::Length => true,
        })
    }

    /// The two sums that `target`, `given`, is given: of the values before it.
    pub(super) fn two_given(&mut self, target: Node, given: Holder, row: &Row) -> Option<Two> {
        let ast = self.ast;
        let (left, value, operator) = if let Some(value) = value_given(ast, target) {
            let value = skip_parentheses(ast, value);
            (value.kind(ast) == SyntaxKind::BinaryExpression).then_some(())?;
            let operator = value.operator_token(ast).kind(ast);
            (Some(value.left(ast)), value.right(ast), operator)
        } else {
            let write = write_of(ast, target)
                .filter(|write| write.kind(ast) == SyntaxKind::BinaryExpression)?;
            let operator = match write.operator_token(ast).kind(ast) {
                SyntaxKind::PlusEqualsToken => SyntaxKind::PlusToken,
                SyntaxKind::MinusEqualsToken => SyntaxKind::MinusToken,
                _ => return None,
            };
            (None, write.right(ast), operator)
        };
        let is_minus = match operator {
            SyntaxKind::PlusToken => false,
            SyntaxKind::MinusToken => true,
            _ => return None,
        };
        if steps_within(ast, value) || left.is_some_and(|left| steps_within(ast, left)) {
            return None;
        }
        let one = match left {
            Some(left) => self.sum_of(left, row, Read::Past)?,
            None => Sum {
                base: Base::Name(given),
                add: 0,
            },
        };
        let other = self.sum_of(value, row, Read::Past)?;
        Some(Two {
            one,
            other,
            is_minus,
        })
    }

    /// What is asked before `given` is given `two`, at `at`, where `demand` is asked past it.
    pub(super) fn asked_before_two(
        &mut self,
        row: &Row,
        at: At,
        (given, two): (Holder, Two),
        demand: Demand,
        nested: usize,
    ) -> Result<Option<Demand>, Untold> {
        let is_greater = is_met_by_greater(demand.asked, given).ok_or(Untold)?;
        if is_greater == two.is_minus {
            if two.is_minus && matches!(demand.asked, Asked::Least(_)) {
                return two.difference(demand.least).ok_or(Untold).map(Some);
            }
            return Err(Untold);
        }
        // (One with no less than none added is no less than that one is.)
        let from = if self.is_no_less_there(row, at, two.other, nested) {
            two.one
        } else if !two.is_minus && self.is_no_less_there(row, at, two.one, nested) {
            two.other
        } else {
            return Err(Untold);
        };
        demand.before_given(given, from)
    }

    /// Whether `sum` is no less than none on each way to `at`.
    fn is_no_less_there(&mut self, row: &Row, (at, function): At, sum: Sum, nested: usize) -> bool {
        let asked = match sum.base {
            Base::Zero => return sum.add >= 0,
            Base::Name(holder) => Asked::Least(holder),
            Base::Length => Asked::Length,
        };
        let Some(least) = sum.add.checked_neg() else {
            return false;
        };
        self.flows_before(at)
            .into_iter()
            .all(|flow| self.is_met(row, (flow, function), Demand::new(asked, least), nested))
    }
}

impl Two {
    /// What is asked for the first less the second to be no less than `least`.
    fn difference(self, least: i64) -> Option<Demand> {
        let asked = match (self.one.base, self.other.base) {
            (Base::Name(one), Base::Name(other)) if one != other => Asked::Past(one, other),
            (Base::Length, Base::Name(other)) => Asked::Room(other),
            (Base::Name(one), Base::Length) => Asked::Over(one),
            _ => return None,
        };
        let by = self.other.add.checked_sub(self.one.add)?;
        Some(Demand::new(asked, least.checked_add(by)?))
    }
}

impl Steps {
    /// Adds the write `write`: a step by a number, or a number; none of another.
    fn add(&mut self, ast: &crate::ast::Ast, write: Node) -> Option<()> {
        let by = if let Some((_, by, _)) = stepped(ast, write) {
            by
        } else {
            (write.kind(ast) == SyntaxKind::BinaryExpression).then_some(())?;
            let value = number(ast, write.right(ast))?;
            match write.operator_token(ast).kind(ast) {
                SyntaxKind::PlusEqualsToken => value,
                SyntaxKind::MinusEqualsToken => value.checked_neg()?,
                SyntaxKind::EqualsToken => {
                    self.least_given =
                        Some(self.least_given.map_or(value, |least| least.min(value)));
                    return Some(());
                }
                _ => return None,
            }
        };
        self.is_up |= by > 0;
        self.is_down |= by < 0;
        Some(())
    }
}
