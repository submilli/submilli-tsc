//! The meter of a program's work and memory after its bind (HRD-002, D-2112):
//! what ends every walk of the checker, and of the rules, the hints and the
//! lowering that ask it, within the program's budget.
//!
//! The meter counts what every such walk does, whatever it is for: the reads
//! of a node, a type or a symbol (`Ast::count_read`, `Checker::ty`,
//! `Checker::sym`), and, where a step works on a list that it does not read
//! so, the list's length ([`Checker::spend`]). What the checker makes and
//! keeps (types, symbols, their tables, signatures, mappers, printed nodes) is
//! counted in bytes. Neither count is asked about at each step: the places
//! that every recursion and every long loop passes ask [`Checker::out_of_work`],
//! which looks at the counts once for each [`STEPS_PER_CHARGE`] reads.
//!
//! Past a limit (`Counter::ProgramWork`, `Counter::ProgramMemory`), and once
//! the budget holds any failure, the checker is stopped: each such place gives
//! the neutral value of its result at once, so that the walks around it end,
//! and the program ends in its one failure (`boundary`). Nothing computed from
//! there on is published.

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

use crate::ast::STEPS_PER_CHARGE;
use crate::prelude::*;
use std::cell::Cell;
use submilli_tsc_core::budget::Counter;

/// The bytes of what the checker makes, by kind: each with its share of the
/// tables that hold it. Measured on the shapes of the crash corpus.
const BYTES_PER_TYPE: u64 = 160;
const BYTES_PER_SYMBOL: u64 = 96;
const BYTES_PER_TABLE_ENTRY: u64 = 14;
const BYTES_PER_SIGNATURE: u64 = 128;
const BYTES_PER_MAPPER: u64 = 24;
const BYTES_PER_CONTEXT: u64 = 160;
const BYTES_PER_PRINTED_NODE: u64 = 112;
const BYTES_PER_LISTED: u64 = 4;

/// The steps of one that goes to a node far from the last in its file, which the
/// processor reads from memory, or that copies a short text.
pub(crate) const FAR_STEPS: usize = 16;

/// The steps of a walk of the flow graph at one of its nodes, beside what it
/// reads of the program there.
pub(crate) const FLOW_STEPS: usize = 4;

/// The steps of a question whether a type is related to another, beside what it
/// reads of the two.
pub(crate) const QUERY_STEPS: usize = 4;

/// The steps of such a question that only the types' structures answer, beside
/// those of [`QUERY_STEPS`].
pub(crate) const STRUCTURE_STEPS: usize = 16;

/// The steps of a test of a member of a union, each a type of its own that
/// stands apart, beside what the test reads.
pub(crate) const MEMBER_STEPS: usize = 8;

/// The reads of a type in a step's time: most come in pairs, of one type.
const TYPE_READS_PER_STEP: u64 = 2;

/// The entries of a list, each a few words that stand together, that a search
/// compares in a step's time.
pub(crate) const SCANNED_PER_STEP: usize = 16;

/// Those of a mapper's list, which stands apart from what was read before it.
pub(crate) const MAPPED_PER_STEP: usize = 4;

/// The steps of an entry that is put into a symbol table, whose place its name's
/// hash gives.
const STEPS_PER_TABLE_ENTRY: u64 = 20;

/// The bytes of memory that are written in a step's time.
const BYTES_WRITTEN_PER_STEP: usize = 32;

/// The copies of a text that an error quotes: the checker's diagnostic, the
/// message made of it, and those of the caller's diagnostic and its help.
const COPIES_OF_A_TEXT: usize = 6;

/// Those of a text that a printed type holds, until the whole is one text.
const COPIES_OF_A_PRINTED_TEXT: usize = 4;

/// What the meter has counted, and up to where it has looked.
#[derive(Debug, Default)]
pub(crate) struct Meter {
    /// Bytes that no arena counts, since the last look.
    bytes: Cell<u64>,
    /// Bytes counted before that are kept no more, and that no later ones have
    /// taken the place of yet.
    freed: Cell<u64>,
    /// Those of the texts that the running print of a type holds.
    printed: Cell<usize>,
    /// What was counted at the last look.
    seen: Cell<Seen>,
    /// Whether the budget holds a failure.
    stopped: Cell<bool>,
    /// Where the work after the check is, for a limit that it meets.
    place: Node,
}

/// The sizes of the checker's arenas at a look.
#[derive(Clone, Copy, Debug, Default)]
struct Seen {
    type_reads: u64,
    types: usize,
    symbols: u64,
    table_entries: u64,
    signatures: usize,
    mappers: usize,
    contexts: usize,
    printed: usize,
}

impl Checker<'_> {
    /// Whether the program's budget holds a failure, a limit that its work
    /// meets here among them: the caller gives the neutral value of its
    /// result. Every recursion of the checker, and every loop whose steps are
    /// not each such a question, asks it.
    #[inline]
    pub fn out_of_work(&self) -> bool {
        if self.meter.stopped.get() {
            return true;
        }
        if self.steps() < STEPS_PER_CHARGE {
            return false;
        }
        self.look()
    }

    /// The work that follows, after the check, is at `node`: where a limit that it
    /// meets is located. (`current_node` is the check's own.)
    #[inline]
    pub const fn work_at(&mut self, node: Node) {
        self.meter.place = node;
    }

    /// Counts `steps` of work that no read counts: the length of a list that is
    /// compared, sorted or copied.
    #[inline]
    pub fn spend(&self, steps: usize) {
        self.ast.count_steps(steps);
    }

    /// Counts `bytes` of memory that are kept and that no arena of the checker
    /// holds.
    pub fn spend_memory(&self, bytes: usize) {
        let counted = u64::try_from(bytes).unwrap_or(u64::MAX);
        let meter = &self.meter;
        meter.bytes.set(meter.bytes.get().saturating_add(counted));
        self.spend(bytes / BYTES_WRITTEN_PER_STEP);
    }

    /// Counts what `diagnostic`, an error of the program, takes of memory: the
    /// texts that it quotes, in each form that it has up to the caller's.
    pub(crate) fn spend_diagnostic(&self, diagnostic: &Diagnostic) {
        let mut bytes = 0_usize;
        let mut pending = vec![diagnostic];
        while let Some(diagnostic) = pending.pop() {
            bytes = diagnostic
                .message_args()
                .iter()
                .map(String::len)
                .fold(bytes, usize::saturating_add);
            pending.extend(diagnostic.message_chain());
            pending.extend(diagnostic.related_information());
        }
        self.spend_memory(bytes.saturating_mul(COPIES_OF_A_TEXT));
    }

    /// Counts a text of `bytes` that the running print of a type holds.
    pub(crate) fn spend_printed(&self, bytes: usize) {
        let bytes = bytes.saturating_mul(COPIES_OF_A_PRINTED_TEXT);
        self.spend_memory(bytes);
        let printed = &self.meter.printed;
        printed.set(printed.get().saturating_add(bytes));
    }

    /// The prints that [`Self::spend_printed`] counted the texts of are done: what
    /// an error keeps of one is that error's ([`Self::spend_diagnostic`]).
    pub(crate) fn free_printed(&self) {
        self.free_memory(self.meter.printed.take());
    }

    /// Counts the text of `value`, which is made or copied.
    pub(crate) fn spend_value(&self, value: Option<&LiteralValue>) {
        if let Some(LiteralValue::String(text)) = value {
            self.spend_memory(text.len());
        }
    }

    /// The text of `value`, which [`Self::spend_value`] counted, is kept no more.
    pub(crate) fn free_value(&self, value: Option<&LiteralValue>) {
        if let Some(LiteralValue::String(text)) = value {
            self.free_memory(text.len());
        }
    }

    /// `bytes` that [`Self::spend_memory`] counted are kept no more: as many of
    /// those counted next take their place.
    pub fn free_memory(&self, bytes: usize) {
        let freed = &self.meter.freed;
        let bytes = u64::try_from(bytes).unwrap_or(u64::MAX);
        freed.set(freed.get().saturating_add(bytes));
    }

    /// The steps since the last look.
    #[inline]
    fn steps(&self) -> u64 {
        let types = self.type_reads.get();
        self.ast.reads().saturating_add(
            types.wrapping_sub(self.meter.seen.get().type_reads) / TYPE_READS_PER_STEP,
        )
    }

    /// Charges what was counted since the last look.
    #[cold]
    #[inline(never)]
    fn look(&self) -> bool {
        let work = self.steps();
        self.ast.take_reads();
        let now = self.sizes();
        let seen = self.meter.seen.replace(now);
        let bytes = self.meter.bytes.replace(0);
        let entries = now.table_entries.saturating_sub(seen.table_entries);
        let work = work.saturating_add(entries.saturating_mul(STEPS_PER_TABLE_ENTRY));
        let made = self.bytes_made(seen, now).saturating_add(bytes);
        let freed = self.meter.freed.get().min(made);
        self.meter
            .freed
            .set(self.meter.freed.get().saturating_sub(freed));
        let memory = made.saturating_sub(freed);
        let ast = self.ast;
        let at = if self.current_node.is_some() {
            self.current_node
        } else {
            self.meter.place
        };
        let locate = || crate::ast::node_span(ast, at);
        let budget = ast.budget();
        let charged = if at.is_some() {
            budget
                .charge_at(Counter::ProgramWork, work, locate)
                .and_then(|()| budget.charge_at(Counter::ProgramMemory, memory, locate))
        } else {
            budget
                .charge(Counter::ProgramWork, work)
                .and_then(|()| budget.charge(Counter::ProgramMemory, memory))
        };
        let stopped = charged.is_err();
        self.meter.stopped.set(stopped);
        stopped
    }

    /// The program's work begins: what its load and its bind read, and what every
    /// checker makes first, is theirs.
    pub(crate) fn begin_work(&mut self) {
        self.ast.take_reads();
        self.meter.seen.set(self.sizes());
    }

    /// The sizes of the arenas.
    fn sizes(&self) -> Seen {
        Seen {
            type_reads: self.type_reads.get(),
            types: self.types.len(),
            symbols: u64::from(self.symbol_count),
            table_entries: self.symbols.table_entries_made(),
            signatures: self.signatures.len(),
            mappers: self.mappers.len(),
            contexts: self.inference_contexts.len(),
            printed: crate::ast::synthetic_slot_count(self.ast),
        }
    }

    /// The bytes of what was made between `seen` and `now`.
    fn bytes_made(&self, seen: Seen, now: Seen) -> u64 {
        let made =
            |from: usize, to: usize| u64::try_from(to.saturating_sub(from)).unwrap_or(u64::MAX);
        // (What is read here is no work of the program's.)
        let reads = self.type_reads.get();
        let mut listed = 0_usize;
        for index in seen.types..now.types {
            let Ok(index) = u32::try_from(index) else {
                break;
            };
            listed = listed.saturating_add(self.listed_members(TypeId(index)));
        }
        self.type_reads.set(reads);
        for index in seen.mappers..now.mappers {
            let Ok(index) = u32::try_from(index) else {
                break;
            };
            listed = listed.saturating_add(self.mapper_list_len(MapperId(index)));
        }
        [
            (made(seen.types, now.types), BYTES_PER_TYPE),
            (now.symbols.saturating_sub(seen.symbols), BYTES_PER_SYMBOL),
            (
                now.table_entries.saturating_sub(seen.table_entries),
                BYTES_PER_TABLE_ENTRY,
            ),
            (made(seen.signatures, now.signatures), BYTES_PER_SIGNATURE),
            (made(seen.mappers, now.mappers), BYTES_PER_MAPPER),
            (made(seen.contexts, now.contexts), BYTES_PER_CONTEXT),
            (made(seen.printed, now.printed), BYTES_PER_PRINTED_NODE),
            (made(0, listed), BYTES_PER_LISTED),
        ]
        .into_iter()
        .fold(0_u64, |bytes, (count, each)| {
            bytes.saturating_add(count.saturating_mul(each))
        })
    }

    /// The members that the type `t` lists: a union's or an intersection's.
    fn listed_members(&self, t: TypeId) -> usize {
        self.ty(t)
            .data
            .as_union_or_intersection_type()
            .map_or(0, |made| made.types.len())
    }
}
