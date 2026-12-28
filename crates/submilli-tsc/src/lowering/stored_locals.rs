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
use submilli_front_end::compiler_error::CompilerFailure;

use super::expressions::skip_parentheses;
use super::script::Lowerer;
use super::stored_reads::{Decision, is_storing_operator};
use crate::prelude::{Node, NodeFlags, SymbolId, SyntaxKind, TypeFlags};

/// How a use of a local's stored read is decided ([`Lowerer::take_held_read`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum HeldUse {
    /// By the rule, or at `T`, where a missing value throws.
    Decided,
    /// TypeScript infers a type from it.
    Inferred,
}

/// Where the values that locals hold come from, and the locals that need
/// another check of the program ([`Lowerer::note_tried_reads`]).
#[derive(Default)]
struct Held {
    /// The values stored into each local that holds one.
    stored: FxHashMap<SymbolId, Vec<Node>>,
    /// The locals a use of which TypeScript infers a type from.
    inferred: Vec<SymbolId>,
}

impl Lowerer<'_, '_> {
    /// Takes each read of a local that may hold a stored read
    /// (`StoredReads::checked`) as `undefined` where its use has room for it
    /// (`StoredReads::taken`). Every read of such a local is, whichever of
    /// its stores reaches it: at such a use a missing value is as sound
    /// whatever stored it, and a present one is as it was. So is each chain of
    /// the program's nodes `nodes` whose `?.` tests a read that may find no
    /// value ([`Self::tests_a_missing_read`]). Each local, and each value that
    /// goes into one, is followed once.
    ///
    /// Where TypeScript infers a type from such a use, the stored reads its
    /// local holds are tried with `undefined` in a further check
    /// (`StoredReads::tried`).
    ///
    /// # Errors
    ///
    /// An internal failure for a node whose range does not fit its file.
    pub(super) fn take_held_reads(&mut self, nodes: &[Node]) -> Result<(), CompilerFailure> {
        let ast = self.ast;
        // (In no order: only sets are added to.)
        let mut values: Vec<Node> = self.stored_reads.checked.iter().copied().collect();
        for &node in nodes {
            if self.tests_a_missing_read(node) {
                self.take_held_read(node);
                values.push(node);
            }
        }
        if values.is_empty() {
            return Ok(());
        }
        let mut reads_of: FxHashMap<SymbolId, Vec<Node>> = FxHashMap::default();
        for group in &self.stored_reads.local_groups {
            reads_of
                .entry(group.symbol)
                .or_default()
                .extend(&group.reads);
        }
        let mut held = Held::default();
        let mut followed: FxHashSet<Node> = values.iter().copied().collect();
        while let Some(value) = values.pop() {
            let (child, parent) = self.value_use(value);
            // (An assignment's own value is the one it stores.)
            if parent.kind(ast) == SyntaxKind::BinaryExpression
                && parent.right(ast) == child
                && is_storing_operator(ast, parent)
                && followed.insert(parent)
            {
                self.take_held_read(parent);
                values.push(parent);
            }
            if !self.goes_into_holding_local(child, parent) {
                continue;
            }
            let Some((symbol, _, _)) = self.stored_local(child, parent) else {
                continue;
            };
            held.stored.entry(symbol).or_default().push(value);
            // (Its reads are taken out: a local is followed once.)
            for read in reads_of.remove(&symbol).unwrap_or_default() {
                if !followed.insert(read) {
                    continue;
                }
                values.push(read);
                if self.take_held_read(read) == HeldUse::Inferred {
                    held.inferred.push(symbol);
                }
            }
        }
        self.note_tried_reads(held)
    }

    /// Notes the stored reads that the locals of `held` TypeScript infers a
    /// type from hold, themselves or through others: another check may type
    /// them with `undefined` (`StoredReads::tried`). Each local is gone through
    /// once.
    fn note_tried_reads(&mut self, held: Held) -> Result<(), CompilerFailure> {
        let mut gone: FxHashSet<SymbolId> = held.inferred.iter().copied().collect();
        let mut pending: Vec<SymbolId> = gone.iter().copied().collect();
        while let Some(local) = pending.pop() {
            for &value in held.stored.get(&local).into_iter().flatten() {
                // (An assignment's value: what it stores.)
                let mut value = skip_parentheses(self.ast, value);
                while value.kind(self.ast) == SyntaxKind::BinaryExpression
                    && is_storing_operator(self.ast, value)
                {
                    value = skip_parentheses(self.ast, value.right(self.ast));
                }
                if self.stored_reads.checked.contains(&value) {
                    self.try_held_read(value)?;
                } else if value.kind(self.ast) == SyntaxKind::Identifier
                    && let Some(symbol) =
                        self.expression_facts(value).and_then(|facts| facts.symbol)
                    && gone.insert(symbol)
                {
                    pending.push(symbol);
                }
            }
        }
        Ok(())
    }

    /// Whether `node` is a chain that TypeScript gives no `undefined`, though
    /// the value a `?.` of it tests may be a read that finds none: the chain is
    /// `undefined` there, as JavaScript gives it (I-733, I-734). Or a `??` or a
    /// `||` that gives the `undefined` of its right operand past such a read
    /// (I-1556).
    fn tests_a_missing_read(&mut self, node: Node) -> bool {
        let is_chain = matches!(
            node.kind(self.ast),
            SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
                | SyntaxKind::CallExpression
        ) && node.flags(self.ast).intersects(NodeFlags::OPTIONAL_CHAIN)
            && self
                .typescript_type(node)
                .is_some_and(|ty| !self.may_hold_undefined(ty));
        if is_chain {
            self.may_hold_missing_read(node)
        } else {
            self.leaves_out_undefined(node) && self.may_hold_missing_read(node.left(self.ast))
        }
    }

    /// Takes the read `read` of a local that holds a stored read as
    /// `undefined` where its use has room for it. (At a check or in a place
    /// whose type names `undefined`, the post-pass takes it.)
    fn take_held_read(&mut self, read: Node) -> HeldUse {
        let Some(narrowed) = self.typescript_type(read) else {
            return HeldUse::Decided;
        };
        if self.may_hold_undefined(narrowed) {
            return HeldUse::Decided;
        }
        // (Into another place of the rule it is that place's store, whose
        // reads the rule decided where it knows the store; where it does
        // not, nothing decides them, and the store throws.)
        let (child, parent) = self.value_use(read);
        match self.decide_use(read, narrowed) {
            Decision::Taken(using) => {
                if self.is_storage_slot(child) {
                    // (One it knows is a store of the rule's.)
                    if self.stored_reads.is_known_store(child) {
                        HeldUse::Decided
                    } else {
                        HeldUse::Inferred
                    }
                } else if self.is_typed_by_stores(child, parent) {
                    HeldUse::Inferred
                } else {
                    self.stored_reads.taken.insert(using);
                    HeldUse::Decided
                }
            }
            Decision::Refused(_) => HeldUse::Inferred,
            Decision::Rejected if self.is_typed_by_read(read) => HeldUse::Inferred,
            Decision::Rejected | Decision::Checked | Decision::Covered => HeldUse::Decided,
        }
    }

    /// Whether the slot of the value `child` of `parent` is one TypeScript
    /// types by what is stored there, where the value would be read at `T` in
    /// silence: an element put into an array declared empty (`a.push(v)`, of
    /// the checker's auto type), or a member of an array literal in such a
    /// slot, which is an `any` of no origin (`a.push([v])`, `K = [v]`).
    pub(super) fn is_typed_by_stores(&mut self, child: Node, parent: Node) -> bool {
        self.checker.begin_query();
        crate::generic_conversions::slot_type(self.checker, self.ast, child).is_some_and(|slot| {
            slot == self.checker.auto_type
                || parent.kind(self.ast) == SyntaxKind::ArrayLiteralExpression
                    && self.checker.ty(slot).flags.intersects(TypeFlags::ANY)
        })
    }
}
