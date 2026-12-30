//! What the tests of a number that need not be whole tell of an index and of a length (PRF-293,
//! D-1728): `i < n` past `xs.length === n`, of an `n` that the guard's caller gives. Two whole
//! numbers stand for it, the one no more than it ([`Holder::Symbol`]) and the one no less
//! ([`Holder::Above`]), which are told of only where it is told to be no `NaN`.
//!
//! What it does not own: how a demand is followed by what they tell (`least`).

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

use super::Passed;
use super::bounds::Row;
use super::least::{Base, Fact, Holder, Sum, operator_is_met};
use super::{equality, sides};
use crate::ast::skip_parentheses;
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::past_negations;
use crate::prelude::{Node, SymbolId, SyntaxKind};

impl Rules<'_, '_, '_> {
    /// The name of a number, whole or not, that `node` is and nothing gives another value.
    pub(super) fn name_of_number(&mut self, node: Node) -> Option<SymbolId> {
        let name = self.symbol_named(skip_parentheses(self.ast, node))?;
        let is_named = !self.checker.is_symbol_assigned(name) && self.is_number_value(node);
        is_named.then_some(name)
    }

    /// What it tells that `low` is no more than `high`, or (`is_less`) less, where one of them is
    /// a name of any number, which is no `NaN`.
    pub(super) fn facts_of_number(
        &mut self,
        (low, high): (Node, Node),
        is_less: bool,
        row: &Row,
        is_named: bool,
    ) -> Vec<Fact> {
        let sum_of = |holder: Holder, add: i64| Sum {
            base: Base::Name(holder),
            add,
        };
        let next = i64::from(is_less);
        if let Some(low) = self.sum_tested(low, row, is_named) {
            let Some(name) = self.name_of_number(high) else {
                return Vec::new();
            };
            // (`2 < x` leaves `2` no more than the whole number no more than `x`, and less than
            // the one no less.)
            let above = low.add.checked_add(next).map(|add| {
                let low = Sum { add, ..low };
                Fact::Most(low, sum_of(Holder::Above(name), 0))
            });
            let above = above.filter(|_| self.are_types_kept());
            let below = Fact::Most(low, sum_of(Holder::Symbol(name), 0));
            return above.into_iter().chain([below]).collect();
        }
        let name = self.name_of_number(low);
        let high = self.sum_tested(high, row, is_named);
        let Some((name, high)) = name.zip(high) else {
            return Vec::new();
        };
        let above = Fact::Most(sum_of(Holder::Above(name), 0), high);
        std::iter::once(Fact::Most(sum_of(Holder::Symbol(name), next), high))
            .chain(self.are_types_kept().then_some(above))
            .collect()
    }

    /// Whether what `sides_of` names, of any number, is told to be no `NaN` where `row` is read:
    /// that a test of it is `false` tells of its order then.
    pub(super) fn are_numbers_told(&mut self, sides_of: [Node; 2], row: &Row) -> bool {
        self.are_types_kept()
            && sides_of.into_iter().all(|side| {
                self.name_of_number(side)
                    .is_none_or(|name| self.is_number_told(name, row))
            })
    }

    /// Whether each way to the read of `row` meets a test of `name`, to which nothing gives
    /// another value, that is met by no `NaN`.
    pub(super) fn is_number_told(&mut self, name: SymbolId, row: &Row) -> bool {
        let asked = (row.node, name);
        if let Some(&known) = self.writers.numbers_told.get(&asked) {
            return known;
        }
        let is_told = self.is_told_before(row.node, false, &mut |rules, passed| match passed {
            Passed::Test(test, outcome) => rules.is_order_met((test, outcome), name, row),
            // (Each turn of a loop declares another.)
            Passed::Given(target) => rules.is_given_to(target, name).then_some(false),
            Passed::Called(_) | Passed::Grown(_) | Passed::Case(_) => None,
        });
        self.writers.numbers_told.insert(asked, is_told);
        is_told
    }

    /// That an order of `name` and another is met, or that it is equal to a whole number, where
    /// `test` has the outcome `outcome`, if it is. (Two that are both missing are equal too.)
    fn is_order_met(
        &mut self,
        (test, outcome): (Node, bool),
        name: SymbolId,
        row: &Row,
    ) -> Option<bool> {
        let ast = self.ast;
        let (test, Some(outcome)) = past_negations(ast, test, Some(outcome)) else {
            return None;
        };
        if test.kind(ast) != SyntaxKind::BinaryExpression {
            return None;
        }
        let operator = test.operator_token(ast).kind(ast);
        let is_order = operator_is_met(operator, outcome);
        let is_equal = equality(operator, outcome).is_some_and(|(is_equal, _)| is_equal);
        if !is_order && !(is_equal && self.are_types_kept()) {
            return None;
        }
        let [(one, _, other), _] = sides(ast, test);
        [(one, other), (other, one)]
            .into_iter()
            .any(|(side, other)| {
                self.is_name_of(skip_parentheses(ast, side), name)
                    && (is_order || self.sum_tested(other, row, false).is_some())
            })
            .then_some(true)
    }
}
