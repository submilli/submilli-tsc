//! The stores of a `JSON.stringify` that gives no text, into the places of
//! row `missing-read-storage` (O-137; INT-147, D-1240, I-1017).
//!
//! `JSON.stringify(v)` is `string` to TypeScript and `undefined` in
//! JavaScript where `v` has no JSON text; the operator's O-126 keeps the
//! type and throws where the program uses the text as a `string`. A place
//! of the row (a module-level binding, a field, a parameter) whose type names
//! `undefined` can hold it: the store takes it, and the reads it reaches are
//! decided as those of any stored read. O-126 accepts every program, so a
//! text's store is never the reason of the rule's error: a text whose store
//! reaches a read the rule does not take (at `string`, or one by which
//! TypeScript infers a type) is no store of the rule, and throws where it is
//! stored, as before the row decided it.
//!
//! So the rule runs with every text as a store, then again without those a
//! read it does not take holds, until there is none; past [`MAX_RUNS`] runs,
//! or where no text is found to be the reason, with none.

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
use submilli_front_end::compiler_error::CompilerFailure;

use super::script::Lowerer;
use super::stored_reads::StoredReads;
use crate::diagnostic::Diagnostic;
use crate::prelude::{Node, SyntaxKind};

/// The runs of the rule that take a text as a store, at most: each leaves
/// out the texts the one before found to reach an untaken read, all that
/// one store of each such read may hold.
const MAX_RUNS: usize = 3;

/// Which `JSON.stringify` calls the rule takes as reads that may find no
/// value.
#[derive(Default)]
pub(super) struct StoredTexts {
    /// Whether it takes any.
    taken: bool,
    /// Those it does not.
    left_out: FxHashSet<Node>,
    /// Whether a run met one it took.
    met: bool,
}

impl StoredTexts {
    /// Whether the rule takes the call `call`, which may give no text, as a
    /// read that may find no value.
    pub(super) fn takes(&mut self, call: Node) -> bool {
        let takes = self.taken && !self.left_out.contains(&call);
        self.met |= takes;
        takes
    }
}

impl Lowerer<'_, '_> {
    /// The errors of row `missing-read-storage`'s rule
    /// ([`Self::decide_stored_reads_once`]), with each text whose store
    /// reaches only reads the rule takes as a store of it.
    ///
    /// # Errors
    ///
    /// The rule's.
    pub(super) fn decide_stored_reads(&mut self) -> Result<Vec<Diagnostic>, CompilerFailure> {
        self.stored_reads.texts.taken = true;
        for _ in 0..MAX_RUNS {
            let decided = self.decide_stored_reads_once();
            if !self.stored_reads.texts.met {
                return decided;
            }
            // (A limit the texts' stores pass is no limit of the program.)
            if let Ok(diagnostics) = decided
                && self.stored_reads.untaken_stores.is_empty()
            {
                return Ok(diagnostics);
            }
            let reasons = self.untaken_texts();
            if reasons.is_empty() {
                break;
            }
            let mut left_out = std::mem::take(&mut self.stored_reads.texts.left_out);
            left_out.extend(reasons);
            self.forget_stored_reads(StoredTexts {
                taken: true,
                left_out,
                met: false,
            });
        }
        self.forget_stored_reads(StoredTexts::default());
        self.decide_stored_reads_once()
    }

    /// Forgets what a run of the rule decided, for the next, which takes
    /// the texts `texts`.
    fn forget_stored_reads(&mut self, texts: StoredTexts) {
        self.stored_reads = StoredReads::before_a_run(self.stored_reads.check_again, texts);
        self.missing_facts.forget_values();
    }

    /// The texts the run that ended took that the stores of its untaken
    /// reads hold: each store's value, the values of the locals it reads,
    /// and of a read of a place the store that reached it, each once.
    fn untaken_texts(&mut self) -> Vec<Node> {
        let ast = self.ast;
        // (Each value is asked for its own source, not a carrier's answer,
        // as the run asked it.)
        self.missing_facts.forget_values();
        self.stored_reads.is_decided = false;
        let mut values = std::mem::take(&mut self.stored_reads.untaken_stores);
        let mut texts = Vec::new();
        let mut asked: FxHashSet<Node> = FxHashSet::default();
        while let Some(value) = values.pop() {
            if !asked.insert(value) {
                continue;
            }
            let (found, declarations) = self.missing_sources(value);
            if let Some(found) = found {
                if found.kind(ast) == SyntaxKind::CallExpression {
                    texts.push(found);
                } else if let Some(store) = self.stored_reads.reached_by.get(&found) {
                    values.push(*store);
                } else if found.kind(ast) == SyntaxKind::Identifier
                    && let Some(declaration) = self.local_declaration(found)
                {
                    values.extend(self.values_of_local(declaration));
                }
            }
            for declaration in declarations {
                values.extend(self.values_of_local(declaration));
            }
        }
        texts
    }
}
