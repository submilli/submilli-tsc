//! The reads that hold `undefined` where TypeScript narrowed it away (row
//! `missing-read-storage`, O-137; INT-147, D-1238): a read of a place that
//! a store of a read that may find no value reaches, where TypeScript infers
//! the type of what uses it from it (`id(G)`, `[...[G]]`, `() => c`).
//!
//! The lowering's rule of the row decides which reads those are, after a
//! check that takes every read as the pin does; the program is then checked
//! again by a new checker, which is given the reads and types each
//! `T | undefined`, so that all TypeScript infers from one is TypeScript's
//! inference at the row's type.
//!
//! What it does not own: which reads they are, and why (the facade's
//! `lowering::stored_reads`), and what an error of the second check means
//! (`lowering::retyped`).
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

use crate::prelude::*;

impl Checker<'_> {
    /// Gives the checker, before it checks anything, the reads (names and
    /// property and element accesses) that hold `undefined` beside what the
    /// flow walk finds, and the operators (`??`, `||`) that give one's.
    pub(crate) fn take_undefined_reads(&mut self, reads: FxHashSet<Node>) {
        self.undefined_reads = reads;
    }

    /// Row `missing-read-storage`: the flow type `flow_type` of the
    /// reference `reference`, with `undefined` where the reference is one of
    /// the reads the checker was given. (A read TypeScript narrowed to
    /// `never` is of the type `undefined`.) So is the type of a `??` or a `||`
    /// that is one of them.
    pub(crate) fn hook_undefined_read(&mut self, reference: Node, flow_type: TypeId) -> TypeId {
        if self.undefined_reads.is_empty() || !self.undefined_reads.contains(&reference) {
            return flow_type;
        }
        let undefined = self.undefined_type;
        self.get_union_type(&[flow_type, undefined])
    }
}
