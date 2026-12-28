//! The locals that hold a stored read of row `missing-read-storage`
//! (O-137; INT-147, D-1239, I-729).
//!
//! A function's own local that no closure reads holds a read that may find
//! no value itself (row `missing-value`, `missing_reads`): each of its reads
//! is decided where it is used, and throws at `T`. Where the value it holds
//! is a read of a place of the row, its read is taken as that read is
//! (D-810): as `T | undefined` at a use that has room for it (an argument of
//! an `unknown` parameter, a template's span, a string's `+`). A local that
//! holds only reads of row `missing-value` is that row's, which throws there.
//!
//! What it does not own: which uses have room (`stored_reads`' `taken_use`),
//! and the retyping (`missing_reads`).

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

use rustc_hash::{FxHashMap, FxHashSet};

use super::script::Lowerer;
use super::stored_reads::{Decision, is_storing_operator};
use crate::prelude::{Node, SymbolId, SyntaxKind, TypeFlags};

impl Lowerer<'_, '_> {
    /// Takes each read of a local that may hold a stored read
    /// (`StoredReads::checked`) as `undefined` where its use has room for it
    /// (`StoredReads::taken`). Every read of such a local is, whichever of
    /// its stores reaches it: at such a use a missing value is as sound
    /// whatever stored it, and a present one is as it was. Each local, and
    /// each value that goes into one, is followed once.
    pub(super) fn take_held_reads(&mut self) {
        let ast = self.ast;
        // (In no order: only sets are added to.)
        let mut values: Vec<Node> = self.stored_reads.checked.iter().copied().collect();
        if values.is_empty() {
            return;
        }
        let mut reads_of: FxHashMap<SymbolId, Vec<Node>> = FxHashMap::default();
        for group in &self.stored_reads.local_groups {
            reads_of
                .entry(group.symbol)
                .or_default()
                .extend(&group.reads);
        }
        let mut followed: FxHashSet<Node> = values.iter().copied().collect();
        while let Some(value) = values.pop() {
            let (child, parent) = self.value_use(value);
            // (An assignment's own value is the one it stores.)
            if parent.kind(ast) == SyntaxKind::BinaryExpression
                && parent.right(ast) == child
                && is_storing_operator(ast, parent)
                && followed.insert(parent)
            {
                values.push(parent);
            }
            if !self.goes_into_holding_local(child, parent) {
                continue;
            }
            let Some((symbol, _, _)) = self.stored_local(child, parent) else {
                continue;
            };
            // (Its reads are taken out: a local is followed once.)
            for read in reads_of.remove(&symbol).unwrap_or_default() {
                if !followed.insert(read) {
                    continue;
                }
                values.push(read);
                self.take_held_read(read);
            }
        }
    }

    /// Takes the read `read` of a local that holds a stored read as
    /// `undefined` where its use has room for it. (At a check or in a place
    /// whose type names `undefined`, the post-pass takes it.)
    fn take_held_read(&mut self, read: Node) {
        let Some(narrowed) = self
            .checker
            .typed_facts()
            .expression(read)
            .map(|facts| facts.ty)
        else {
            return;
        };
        if self.may_hold_undefined(narrowed) {
            return;
        }
        // (Into another place of the rule it is that place's store, whose
        // reads the rule decided where it knows the store; where it does
        // not, nothing decides them, and the store throws.)
        let (child, parent) = self.value_use(read);
        if let Decision::Taken(using) = self.decide_use(read, narrowed)
            && !self.is_storage_slot(child)
            && !self.is_typed_by_stores(child, parent)
        {
            self.stored_reads.taken.insert(using);
        }
    }

    /// Whether the slot of the value `child` of `parent` is one TypeScript
    /// types by what is stored there, where the value would be read at `T` in
    /// silence: an element put into an array declared empty (`a.push(v)`, of
    /// the checker's auto type), or a member of an array literal in such a
    /// slot, which is an `any` of no origin (`a.push([v])`, `K = [v]`).
    fn is_typed_by_stores(&mut self, child: Node, parent: Node) -> bool {
        self.checker.begin_query();
        crate::generic_conversions::slot_type(self.checker, self.ast, child).is_some_and(|slot| {
            slot == self.checker.auto_type
                || parent.kind(self.ast) == SyntaxKind::ArrayLiteralExpression
                    && self.checker.ty(slot).flags.intersects(TypeFlags::ANY)
        })
    }
}
