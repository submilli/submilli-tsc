//! Whether the elements that one pattern writes leave no hole between them (PRF-293, D-1731):
//! `[xs[n], xs[n + 1]] = [a, b]`, where the first is written next to one that is there.
//!
//! What it does not own: whether one element alone is (`bounds`).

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

use rustc_hash::FxHashMap;

use super::bounds::Row;
use super::function_around;
use super::least::{Base, Holder, Read, steps_within};
use crate::ast::{Ast, is_node_descendant_of, skip_parentheses};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::past_casts;
use crate::prelude::{Node, SyntaxKind};

impl Rules<'_, '_, '_> {
    /// Whether an assignment of a pattern gives `target`, an element of an array, its value with
    /// that of the index one less, and so on down to one that is next to an element that is
    /// there.
    pub(super) fn is_next_in_pattern(&mut self, target: Node) -> bool {
        let ast = self.ast;
        let Some((write, pattern)) = pattern_around(ast, target) else {
            return false;
        };
        let function = function_around(ast, target);
        let array = past_casts(ast, target.expression(ast));
        if function.is_nil()
            || !self.are_types_kept()
            || !self.pay_walk(write)
            || !self.is_array_value(write.right(ast))
        {
            return false;
        }
        let Some(row) = self.row_of(target, array, function) else {
            return false;
        };
        // (What shortens it in the values.)
        let is_within = |at: Node| is_node_descendant_of(ast, at, write);
        if row.shorteners.iter().any(|one| is_within(one.at))
            || row.hidden.iter().any(|&(at, _)| is_within(at))
        {
            return false;
        }
        let Some(placed) = self.placed_by(pattern, &row) else {
            return false;
        };
        let key = target.argument_expression(ast);
        let Some(mut index) = self.sum_of(key, &row, Read::Before) else {
            return false;
        };
        // (Each is one less than the last.)
        while let Some(add) = index.add.checked_sub(1) {
            index.add = add;
            let Some(before) = placed.get(&(index.base, index.add)).copied() else {
                return false;
            };
            if self.is_next_to_one_there(before) {
                return true;
            }
        }
        false
    }

    /// The elements of what `row` reads that `pattern` gives a value, each by its index; none
    /// where the pattern writes anything else, or has a default or a step.
    fn placed_by(&mut self, pattern: Node, row: &Row) -> Option<FxHashMap<(Base, i64), Node>> {
        let ast = self.ast;
        let mut placed = FxHashMap::default();
        for element in pattern.elements(ast).iter() {
            let target = past_casts(ast, element);
            (target.kind(ast) == SyntaxKind::ElementAccessExpression).then_some(())?;
            let key = target.argument_expression(ast);
            let is_stepped = steps_within(ast, target.expression(ast)) || steps_within(ast, key);
            (!is_stepped).then_some(())?;
            // (Another may throw between them.)
            self.is_read_of(target.expression(ast), row).then_some(())?;
            let index = self.sum_of(key, row, Read::Before)?;
            // (It is read past what the values and the targets before it write.)
            let is_still = match index.base {
                Base::Zero => true,
                Base::Name(Holder::Symbol(name)) => !self.checker.is_symbol_assigned(name),
                Base::Name(_) | Base::Length => false,
            };
            is_still.then_some(())?;
            // (Of two of one index, the first.)
            placed.entry((index.base, index.add)).or_insert(target);
        }
        Some(placed)
    }
}

/// The assignment of a pattern that gives `target` its value, and the pattern.
fn pattern_around(ast: &Ast, target: Node) -> Option<(Node, Node)> {
    let around = target.parent(ast);
    let write =
        (around.kind(ast) == SyntaxKind::ArrayLiteralExpression).then(|| around.parent(ast))?;
    let is_write = write.kind(ast) == SyntaxKind::BinaryExpression
        && write.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
        && skip_parentheses(ast, write.left(ast)) == around;
    is_write.then_some((write, around))
}
