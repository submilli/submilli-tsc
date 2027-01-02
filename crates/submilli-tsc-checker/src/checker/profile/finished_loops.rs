//! Row `loop-incomplete-narrowing` (the operator's O-130, D-232): a read
//! in or after a loop has the type of a finished analysis (PRF-026,
//! D-970).
//!
//! The flow walk types a reference at a loop in one pass
//! (`getTypeAtFlowLoopLabel`): the type before the loop, then each path
//! back to the loop's start, during which a question about the reference
//! at that loop gets the union found so far, marked incomplete (the
//! loop's frame on `Checker::flow_loop_stack`). A type computed from such
//! a union is no finished answer while that loop is analysed, yet the pin
//! keeps some as if it were:
//!
//! - a loop's type, cached (`Checker::flow_loop_cache`) whenever the type
//!   before it is complete, though a back edge's question about another
//!   reference, or an assignment's right side (whose type carries no
//!   mark), read the union of an enclosing loop still being analysed
//!   (way (a) of the row);
//! - the type of a branch's join or a loop's start that one walk keeps
//!   for its other visits (`Checker::shared_flows`), computed under a
//!   loop's analysis and read after it ended, by the walk's own read or
//!   by an enclosing loop's analysis, which caches its type from it
//!   (ways (b) and (c));
//! - the type of an expression whose check asked the flow walk
//!   (`Checker::flow_type_cache`), read after the analysis it asked under
//!   ended.
//!
//! In `submilli` mode each such answer is held to the analyses it read:
//! the checker notes the lowest and the highest frames of the flow loop
//! stack whose unions the work since a mark read (`FinishedLoops::note`,
//! where a loop returns its union so far), each walk step and each
//! expression's cached type from its own start. A shared node's type and
//! an expression's cached type keep those frames (a [`FlowDependency`]:
//! the lowest place, and the highest with the number of the analysis pass
//! that pushed it and the number of the stack up to it, each frame's loop
//! key and union so far), so a later read of the entry is a hit while
//! that pass runs (its own pass, as the pin reads it; the frames below it
//! are then the ones read), or while a stack of the same contents is up
//! to that place (which gives the same reads: the walk of a node that many
//! paths reach within one pass of a loop, a `finally` of each of nested
//! loops, is done once, as the pin does), and no hit otherwise (the walk
//! asks again: the analysis ended); a hit notes the frames for the work
//! that reads it. A loop whose own analysis read the union of a loop below
//! its own frames is not cached and its type is incomplete to its caller,
//! as the pin does where the type before the loop is incomplete; the
//! enclosing analysis carries the note on.
//!
//! A loop's own pass is no finished analysis where a read of its union so
//! far saw less of it than the pass found: an assignment's right side, or
//! a question about another reference, typed from the union so far,
//! carries no mark. Each frame records whether a question read it; popped,
//! it tells its pass how much of the union was read; where that is less
//! than the pass found, the analysis makes another pass over the back
//! edges from the union it found, as a new pass whose earlier answers are
//! no hit, until a pass's reads all saw its union (D-975). An inner loop's
//! type left unfinished is where its next analysis starts while the
//! analyses below are the same ones, whose unions only grow, so the passes
//! of an enclosing loop do not each analyse their inner loops from
//! nothing.
//!
//! What an analysis leaves is kept as far as it holds
//! ([`Checker::end_loop_analysis`]), so that the questions an enclosing
//! analysis asks do not walk again what they read before. Of its last
//! pass, where its reads all saw its final union:
//!
//! - where it ended finished and its type is cached (the type before the
//!   loop complete), the shared nodes' types that read only its own frames
//!   hold for good: the pin's walk keeps them for the rest of its question
//!   too, with that union (reduced by subtypes or not);
//! - the other types that read its frames hold while the analysis below
//!   it, which they read too, runs; and where it ended unfinished its
//!   type, with the numbers of the stack below its frames, is kept
//!   (`FinishedLoops::unfinished`): a later question about the loop
//!   where the stack below is the same gets it, as incomplete, with the
//!   reads noted;
//! - a shared node walked again (its entry no longer held) keeps its new
//!   type in the old entry's place, so a walk's entries do not pile up.
//!
//! Loops nested in loops that assign their variables from one another
//! are still analysed again at each change of an enclosing union, which
//! multiplies at each level. A loop the pin would have cached and an
//! earlier analysis left unfinished may be analysed again twice, and an
//! analysis may make two passes, as the work beyond the pin's that a
//! program which does not multiply needs; past them every step of such an
//! analysis, with all the work within it and the unions it builds, is
//! charged to the account of its reference's flow container, whose most
//! is `Counter::FlowLoopWork`, and to the whole program's,
//! `Counter::FlowLoopProgramWork` (D-974, D-978, D-979, D-980); past
//! either the program ends in one `STC0002` at the read whose walk spent
//! the rest.
//! Once a limit has latched, or the pin's walk has disabled the flow
//! analysis of a function (TS2563, every read then of the error type),
//! the notes are read as in `pin` mode: the program has its error, and
//! the walk ends as the pin's.
//!
//! A question asked from a known point (`checkExpressionCached`, which
//! clears the loop stack) starts its own note and leaves the enclosing
//! one as it found it: its answer reads no enclosing analysis.
//!
//! In `pin` mode the notes are kept but nothing reads them: every entry
//! holds and every loop is cached as the pin caches it.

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
use std::num::NonZeroU64;

use submilli_tsc_core::budget::Counter;

/// SUBMILLI INTERVENTION (O-130): the frames of loop analyses whose
/// unions so far the work since a mark read, if any: the lowest and the
/// highest place on the flow loop stack; Go: checker/flow.go:FlowState
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FlowNote(Option<NoteRange>);

/// The lowest and the highest place a note's work read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct NoteRange {
    low: usize,
    high: usize,
}

impl FlowNote {
    /// No frame read.
    pub(crate) const NONE: Self = Self(None);

    /// The frame at `index` read.
    const fn at(index: usize) -> Self {
        Self(Some(NoteRange {
            low: index,
            high: index,
        }))
    }

    /// The frames both notes read.
    const fn with(self, other: Self) -> Self {
        match (self.0, other.0) {
            (Some(a), Some(b)) => Self(Some(NoteRange {
                low: if a.low < b.low { a.low } else { b.low },
                high: if a.high > b.high { a.high } else { b.high },
            })),
            (Some(_), None) => self,
            (None, _) => other,
        }
    }
}

/// SUBMILLI INTERVENTION (O-130): the frames of loop analyses whose
/// unions so far an answer read: the lowest place it read (`low`), and the
/// highest (`index`) with the number of the analysis pass that pushed it
/// ([`Checker::start_loop_analysis`]) and the number of the stack up to it
/// ([`Checker::frame_prefix`]): the answer holds while that pass runs
/// (whose frames below are then the ones it read), and while a stack of
/// the same contents is up to that place, which gives the same reads, so
/// the many paths of one pass that reach a node walk it once; Go:
/// checker/flow.go:FlowState
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlowDependency {
    low: usize,
    index: usize,
    analysis: Option<NonZeroU64>,
    prefix: Option<NonZeroU64>,
}

/// SUBMILLI INTERVENTION (O-130): the type of a loop's analysis that read
/// the union so far of an enclosing loop, with the lowest frame it read
/// (`floor`), the numbers of the stack below its own frames (`prefix`, of
/// its contents, and `lineage`, of the analysis that pushed the frame below
/// them, at `top`, which runs within the frames below it), the ends its
/// walk met, and whether the pin would have cached it (the type
/// before the loop was complete): the type a later analysis gives where
/// the stack below its frames is the same, and the union a later analysis
/// starts from where the analyses below are the same ones, whose unions
/// have only grown since (`FinishedLoops::unfinished`); Go:
/// checker/flow.go:getTypeAtFlowLoopLabel
#[derive(Clone, Debug)]
pub(crate) struct UnfinishedLoop {
    flow_type: TypeId,
    floor: usize,
    top: usize,
    prefix: Option<NonZeroU64>,
    lineage: NonZeroU64,
    ends: WalkEnds,
    /// Its type by TypeScript's tests, where it is another
    /// (`LoopAnalysis::by_typescript`).
    by_typescript: TypeId,
}

/// SUBMILLI INTERVENTION (O-130): what a number of the flow walk's frames
/// is given to (`FrameNumbers`): the contents of a frame, its loop's key
/// and union so far, each union the one before it with one type more; and
/// a stack's prefix, the one below it with one frame's contents more; Go:
/// checker/flow.go:getTypeAtFlowLoopLabel
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum FrameNumbered {
    Contents(FlowLoopKey, Option<NonZeroU64>, TypeId),
    /// The contents, with another union by TypeScript's tests.
    ByTypeScript(NonZeroU64, TypeId),
    Prefix(Option<NonZeroU64>, NonZeroU64),
}

/// SUBMILLI INTERVENTION (O-130): the numbers of the flow walk
/// (`FinishedLoops::numbers`), from 1: one for each analysis and
/// pass, and one for each contents and prefix met, the same while it is
/// remembered; a forgotten one gets a new number, which nothing kept
/// names (a miss, never a false hit); Go:
/// checker/flow.go:getTypeAtFlowLoopLabel
#[derive(Default)]
pub(crate) struct FrameNumbers {
    last: u64,
    numbers: FxHashMap<FrameNumbered, NonZeroU64>,
}

impl FrameNumbers {
    /// The next number, never given before (saturating at `u64::MAX`,
    /// more numbers than a walk can give).
    fn next(&mut self) -> NonZeroU64 {
        let next = NonZeroU64::MIN.saturating_add(self.last);
        self.last = next.get();
        next
    }

    /// The number given to `numbered`: the one remembered, or the next,
    /// every number forgotten first where `remembered` are.
    fn number_of(&mut self, numbered: FrameNumbered, remembered: usize) -> NonZeroU64 {
        if let Some(&number) = self.numbers.get(&numbered) {
            return number;
        }
        if self.numbers.len() >= remembered {
            self.numbers.clear();
        }
        let number = self.next();
        self.numbers.insert(numbered, number);
        number
    }

    /// Forgets every number given to contents and prefixes.
    fn forget(&mut self) {
        self.numbers.clear();
    }
}

/// SUBMILLI INTERVENTION (O-130): the flow walk's state of the row,
/// owned by the checker (`Checker::finished_loops`); Go:
/// checker/checker.go:Checker
#[derive(Default)]
pub(crate) struct FinishedLoops {
    /// The lowest and the highest frames of the flow loop stack whose
    /// unions so far the work since the last mark read.
    note: FlowNote,
    /// Whether the walk is the second one of a read, whose loops are typed
    /// as the pin's analysis types them (`Checker::settle_walk_notes`).
    as_pin: bool,
    /// Whether every walk of the checker types its loops so: one made to
    /// tell the types that TypeScript's own check finds, in its order
    /// (`Checker::types_with_the_pins_loops`).
    all_as_pin: bool,
    /// Whether the walks from here take loops' types from `pinned`
    /// (`WalkKind::Kept`).
    with_pinned: bool,
    /// How many of the analyses running are charged
    /// (`LoopAnalysis::charged`): the work within them is.
    charged: usize,
    /// The loop analyses running, whatever stack each is on
    /// (`forget_frame_numbers`).
    analyses: usize,
    /// The running walk: its reference and the weight of its steps
    /// (`enter_walk`).
    walk: RunningWalk,
    /// The type each loop's last analysis left unfinished, with the frames
    /// it read.
    unfinished: FxHashMap<FlowLoopKey, UnfinishedLoop>,
    /// The loops the pin would have cached whose type an analysis left
    /// incomplete, each with how many times it was analysed again since,
    /// and how many incomplete types the walk has given where the pin's
    /// was complete (such a loop's type, or its kept answer)
    /// (`end_loop_analysis`).
    withheld_loops: FxHashMap<FlowLoopKey, u32>,
    withheld_types: u64,
    /// Of each loop the pin keeps another type for, the types that its one
    /// pass found: the first pass of the check's first analysis, in the
    /// order in which the check asked. The walks for notes, made after the
    /// check, take TypeScript's type of the loop from them
    /// (`Checker::cached_loop_type`, I-862).
    pinned: FxHashMap<FlowLoopKey, PinnedLoop>,
    /// How many of the analyses running are of a loop that the pin had
    /// cached (`LoopAnalysis::again`): it does not ask what they ask.
    again: usize,
    /// The numbers of analyses, of each content of a frame and of each
    /// prefix of the stack met (`frame_content`, `frame_prefix`).
    numbers: FrameNumbers,
    /// The units of work charged to each flow container (that of the
    /// reference whose walk did the work), and the most of them, which is
    /// what `Counter::FlowLoopWork` has spent (`spend_loop_work`).
    accounts: FxHashMap<Option<Node>, u64>,
    most: u64,
    /// What is left of the notes' allowance while their walks are made
    /// (`Checker::start_note_work`).
    note_work: Option<u64>,
    /// The types of the checker's arena, the symbols it made
    /// (`Checker::symbol_count`), and its mappers, inference contexts and
    /// signatures, when the charged work last counted them
    /// (`charge_new_types`).
    types_seen: usize,
    symbols_seen: u32,
    mappers_seen: usize,
    contexts_seen: usize,
    signatures_seen: usize,
    /// `Checker::type_reads` up to which the charged work has counted the
    /// types read (`charge_new_types`).
    reads_seen: u64,
}

/// What the pin's one pass over a loop found
/// (`FinishedLoops::pinned`).
#[derive(Clone)]
struct PinnedLoop {
    types: Rc<[TypeId]>,
    /// How the union of them is reduced.
    reduction: UnionReduction,
}

/// SUBMILLI INTERVENTION (O-130): the reference of the running walk, at
/// which its charges are located, and the weight of its steps that may
/// narrow (`Checker::enter_walk`); Go: checker/flow.go:getFlowTypeOfReferenceEx
#[derive(Clone, Copy, Default)]
pub(crate) struct RunningWalk {
    reference: Option<Node>,
    weight: u64,
    /// The flow container of the reference, once a charge asked for it.
    container: Option<Node>,
}

/// SUBMILLI INTERVENTION (O-130): whether the type before a loop (its
/// first antecedent) was complete when its analysis ended: the pin caches
/// the loop's type only then; `Withheld` where it was incomplete after
/// the walk to it gave an incomplete type where the pin's was complete
/// (`FinishedLoops::withheld_types`), so the pin may have cached it; Go:
/// checker/flow.go:getTypeAtFlowLoopLabel
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LoopEntry {
    Complete,
    Withheld,
    Incomplete,
}

/// How an ended analysis keeps the shared nodes' types its last pass
/// kept that read its frames (`Checker::keep_shared_flows`): where it
/// ended finished and is to be cached, those that read nothing below it
/// hold for good (the type is then complete, the silent `never` of an
/// incomplete type `never`, as a walk with the loop's type cached gives
/// it, and as the pin's walk keeps it with that union) and the others are
/// held to the frame below, if any (otherwise they hold no more);
/// otherwise all are held to the frame below, whose analysis's reads
/// they are.
#[derive(Clone, Copy, Debug)]
enum Keeping {
    ForGood(Option<FlowDependency>),
    HeldTo(FlowDependency),
}

/// SUBMILLI INTERVENTION (O-130): what a loop's analysis knows before its
/// passes: the type an earlier analysis left unfinished where the stack
/// below is the same (its answer), the union to start from where the
/// analyses below are the same ones, or nothing; Go:
/// checker/flow.go:getTypeAtFlowLoopLabel
pub(crate) enum KeptLoop {
    Answer(FlowType),
    /// The union, and the one by TypeScript's tests
    /// (`LoopAnalysis::by_typescript`).
    Start(TypeId, TypeId),
    Nothing,
}

/// SUBMILLI INTERVENTION (O-130): the analysis of a loop: its loop's key,
/// the note before it, the place of its frames on the flow loop stack, the
/// number of its pass and of its first (`lineage`, which its passes
/// share), how many passes it made, whether its work is charged to
/// `Counter::FlowLoopWork` (an analysis again of a loop the pin would have
/// cached past `FREE_ANALYSES_AGAIN`, a pass past `FREE_PASSES`), the number of the contents of its
/// union so far with how many of its types that number counts
/// ([`Checker::frame_content`]), the fewest types of its union so far
/// that a read of its frames in this pass saw, and, once it makes another
/// pass, how many types its first found (the pin's only one); Go:
/// checker/flow.go:getTypeAtFlowLoopLabel
#[derive(Clone, Copy)]
pub(crate) struct LoopAnalysis {
    key: FlowLoopKey,
    before: FlowNote,
    own: usize,
    number: NonZeroU64,
    lineage: NonZeroU64,
    passes: u32,
    charged: bool,
    content: Option<NonZeroU64>,
    counted: usize,
    least_read: Option<usize>,
    next: usize,
    first_pass: Option<usize>,
    /// Whether it analyses again a loop the pin would have cached.
    again: bool,
    /// The union so far of the types that the loop's ways have by TypeScript's
    /// tests, where one has another and none has `void` (O-661,
    /// `hook_loop_void_tests`); else nil.
    pub(super) by_typescript: TypeId,
}

impl LoopAnalysis {
    /// The key of its loop.
    pub(super) const fn key(&self) -> FlowLoopKey {
        self.key
    }

    /// The number of the pass, which its frames carry.
    pub(crate) const fn number(&self) -> NonZeroU64 {
        self.number
    }

    /// The number of its first pass, which its frames carry as their
    /// lineage: an analysis runs within one frame of each analysis below
    /// it, so its lineage names theirs too.
    pub(crate) const fn lineage(&self) -> NonZeroU64 {
        self.lineage
    }

    /// The union so far by TypeScript's tests, which its frames carry.
    pub(crate) const fn by_typescript(&self) -> TypeId {
        self.by_typescript
    }

    /// The union by TypeScript's tests has grown, though the one of the types
    /// may not have: what a read of the frames saw in this pass is not final,
    /// so what came of it is not kept (`keep_shared_flows`), and the analysis
    /// makes another pass (`analyse_loop_again`).
    pub(super) fn outgrow_reads(&mut self) {
        if self.least_read.is_some() {
            self.least_read = Some(0);
        }
    }
}

/// The numbers of `FinishedLoops::numbers` past which they
/// are forgotten while an analysis runs (a later frame gets a new number:
/// a miss, never a false hit), so that memory stays bounded where the
/// pin's own walk pushes frames without end (I-845's shapes, D-976).
const MAX_FRAME_NUMBERS: usize = 1 << 18;

/// The passes a loop's analysis makes at least before the limit: each
/// starts from the union the one before found, which grows by a type or
/// more, so past them (and past the members of a larger declared union,
/// `Checker::max_loop_passes`) its union grows without end (an assignment
/// that wraps the variable in a new type each turn) and the program meets
/// `Counter::FlowLoopWork` (D-975, D-977).
const MAX_LOOP_PASSES: u32 = 64;

/// The kept types of shared nodes a lookup compares for a unit of the
/// walk's work: a comparison costs about a sixty-fourth of a step that
/// relates types (D-974, D-978).
const COMPARES_PER_UNIT: usize = 8;

/// The analyses again of a loop the pin would have cached that are not
/// charged: a program the row only slows by a constant analyses each such
/// loop again at most twice (the work item's measures), and one whose
/// analyses multiply analyses some thousands of times, each past these
/// charged with all the work within it (D-978).
const FREE_ANALYSES_AGAIN: u32 = 2;

/// The passes of an analysis that are not charged: a pass past them, with
/// all the work within it, is (D-978).
const FREE_PASSES: u32 = 2;

/// The units of `Counter::FlowLoopWork` a step that may narrow costs: a
/// unit is about the cost of a node walked that narrows nothing, or of
/// eight kept types compared (D-978).
const UNITS_PER_STEP: u64 = 8;

/// The units a member a union the walk builds gathers costs: a loop's
/// types across its passes are unions that grow with each pass, gathered
/// and sorted again at each, at about 100 million units a second at this
/// price (D-981).
const UNITS_PER_GATHERED: u64 = 4;

/// The units a step of the walk up to an expression's contextual type or
/// const context costs (D-981).
const UNITS_PER_CONTEXT_STEP: u64 = 4;

/// The units an expression checked within a charged analysis costs: a
/// node's check, whatever the walk's reference (the expressions an
/// assignment's right side holds are of other types) (D-979).
const UNITS_PER_EXPRESSION: u64 = 32;

/// The units a type made within a charged analysis costs (D-979).
const UNITS_PER_TYPE: u64 = 32;

/// The units a member of a union or an intersection made within a charged
/// analysis costs, beside its type's `UNITS_PER_TYPE`: building it sorts
/// and reduces its members (D-980).
const UNITS_PER_MEMBER: u64 = 2;

/// The units a symbol made within a charged analysis costs: a member of a
/// type built (a spread's, an instantiation's, an object literal's) is a
/// symbol made, with its table entry (D-980).
const UNITS_PER_SYMBOL: u64 = 16;

/// The units a pair of types the relater visits, or an inference from a
/// type to another, within a charged analysis costs: a check relates an
/// assignment's value to its target and infers a call's type arguments
/// member by member, which the expression's price does not weigh (D-980).
const UNITS_PER_RELATION: u64 = 4;

/// The units a mapper made within a charged analysis costs, beside
/// `UNITS_PER_MEMBER` for each type it maps from a list (D-982).
const UNITS_PER_MAPPER: u64 = 2;

/// The types read (`Checker::ty`) within a charged analysis for a unit:
/// a walk of a type's members, by any route, reads each, and a read costs
/// about an eighth of a node walked (D-983).
const READS_PER_UNIT: u64 = 8;

/// The units a type parameter's inference made within a charged analysis
/// costs: a call's inference context holds one for each of the
/// signature's type parameters, kept with the context (D-982).
const UNITS_PER_INFERENCE: u64 = 8;

/// The units a member of a union a walk of its members visits within a
/// charged analysis costs: mapping or filtering a union, or looking a
/// property up in each member, queries each (D-982).
const UNITS_PER_VISIT: u64 = 4;

/// The units an overload a call's resolution tries within a charged
/// analysis costs: each candidate is tested for its arity at least (D-980).
const UNITS_PER_CANDIDATE: u64 = 2;

/// The units a pair of an assignment's reduction of a declared union (a
/// member of it with one of the assigned type's) costs (D-978).
const UNITS_PER_PAIR: u64 = 2;

/// The units the walks for a program's notes take at most
/// (`Checker::start_note_work`): about a second's.
const NOTE_WORK: u64 = 1 << 24;

/// The members of the declared type that weigh one more unit in a step:
/// a step's narrowing and assignment test each member (D-976).
const MEMBERS_PER_UNIT: usize = 16;

/// How a frame is the one an answer read.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FrameMatch {
    /// Pushed by the same pass, whose frames below are the same.
    Same,
    /// Of a stack of the same contents up to it.
    Alike,
}

impl<'a> Checker<'a> {
    /// SUBMILLI INTERVENTION (O-130): the work about to start notes the
    /// frames it reads from none; the note before it, to give back
    /// ([`Self::end_flow_question`]); Go: checker/flow.go:getTypeAtFlowNode
    #[inline]
    pub(crate) fn start_flow_question(&mut self) -> FlowNote {
        std::mem::replace(&mut self.finished_loops.note, FlowNote::NONE)
    }

    /// SUBMILLI INTERVENTION (O-130): the work that started at `before`'s
    /// mark has ended: the note holds the frames both read; Go:
    /// checker/flow.go:getTypeAtFlowNode
    #[inline]
    pub(crate) fn end_flow_question(&mut self, before: FlowNote) {
        self.finished_loops.note = self.finished_loops.note.with(before);
    }

    /// SUBMILLI INTERVENTION (O-130): how many incomplete types the walk
    /// has given where the pin's was complete
    /// (`FinishedLoops::withheld_types`), by which a loop's analysis knows
    /// whether the walk to it gave one; Go:
    /// checker/flow.go:getTypeAtFlowLoopLabel
    #[inline]
    pub(crate) const fn withheld_types(&self) -> u64 {
        self.finished_loops.withheld_types
    }

    /// SUBMILLI INTERVENTION (O-130): a question asked from a known point
    /// has ended: the note is the one before it, as it was; Go:
    /// checker/checker.go:checkExpressionCachedEx
    #[inline]
    pub(crate) fn restore_flow_question(&mut self, before: FlowNote) {
        self.finished_loops.note = before;
    }

    /// The work read the frame at `index`.
    #[inline]
    fn note_read(&mut self, index: usize) {
        self.finished_loops.note = self.finished_loops.note.with(FlowNote::at(index));
    }

    /// The frame at `index` was read, at the union it holds: its pass
    /// learns the fewest types a read saw when the frame is popped
    /// ([`Self::fold_frame_read`]).
    #[inline]
    fn mark_read(&mut self, index: usize) {
        if let Some(frame) = self.flow_loop_stack.get_mut(index) {
            frame.read = true;
        }
    }

    /// SUBMILLI INTERVENTION (O-130): a question of `f`'s walk got the
    /// union so far of the loop whose frame is at `index` of the flow loop
    /// stack, which the walk builds from its types (charged by the
    /// members it gathers, `charge_union_work`); Go:
    /// checker/flow.go:getTypeAtFlowLoopLabel
    #[inline]
    pub(crate) fn note_unfinished_read(&mut self, index: usize) {
        self.note_read(index);
        self.mark_read(index);
        if self.finished_loops.charged == 0 {
            return;
        }
        let members = self
            .flow_loop_stack
            .get(index)
            .map_or(0, |frame| self.gathered_members(&frame.types));
        self.charge_union_work(members);
    }

    /// SUBMILLI INTERVENTION (O-130): the frames the work since the last
    /// mark read, for an answer it keeps; `None` where it read none; one
    /// that never holds where the highest is no longer on the stack (no
    /// such note is known: a note past an analysis's end keeps only the
    /// frames below it); Go: checker/flow.go:getTypeAtFlowNode
    pub(crate) fn unfinished_dependency(&self) -> Option<FlowDependency> {
        let note = self.finished_loops.note.0?;
        let frame = self.flow_loop_stack.get(note.high);
        Some(FlowDependency {
            low: note.low,
            index: note.high,
            analysis: frame.map(|frame| frame.analysis),
            prefix: frame.and_then(|frame| frame.prefix),
        })
    }

    /// Every walk of this checker, which has checked nothing yet, types its
    /// loops as the pin's analysis does.
    pub(super) fn analyse_loops_as_the_pin(&mut self) {
        self.finished_loops.all_as_pin = true;
    }

    /// SUBMILLI INTERVENTION (O-130): whether the notes hold answers to
    /// the analyses they read: in `submilli` mode, until a limit latches
    /// or the pin's walk disables the flow analysis of the function
    /// (TS2563), where the program has its error; not in a walk that types
    /// a read as the pin does (`FinishedLoops::as_pin`); Go:
    /// checker/flow.go:getTypeAtFlowNode
    fn holds_to_analyses(&self) -> bool {
        self.compiler_options.submilli_scope().is_some()
            && !self.finished_loops.as_pin
            && !self.finished_loops.all_as_pin
            && !self.flow_analysis_disabled
            && self.ast.budget().failure().is_none()
    }

    /// SUBMILLI INTERVENTION (O-130): how the frame at `dependency`'s
    /// highest place is the one it read, if it is: pushed by the same
    /// pass, or with the same stack up to it; Go:
    /// checker/flow.go:getTypeAtFlowNode
    fn frame_holds(&self, dependency: FlowDependency) -> Option<FrameMatch> {
        let frame = self.flow_loop_stack.get(dependency.index)?;
        if dependency.analysis == Some(frame.analysis) {
            Some(FrameMatch::Same)
        } else if dependency.prefix.is_some() && frame.prefix == dependency.prefix {
            Some(FrameMatch::Alike)
        } else {
            None
        }
    }

    /// SUBMILLI INTERVENTION (O-130): whether an answer kept with
    /// `dependency` still holds: always in `pin` mode; in `submilli` mode
    /// where it read no loop's union, or the frames it read are there
    /// (`frame_holds`), whose reads the reader's note then holds (and
    /// the frames of a stack alike are marked read: the reads were of
    /// other frames of the same contents); Go:
    /// checker/flow.go:getTypeAtFlowNode
    pub(crate) fn holds_unfinished(&mut self, dependency: Option<FlowDependency>) -> bool {
        let Some(dependency) = dependency else {
            return true;
        };
        if !self.holds_to_analyses() {
            return true;
        }
        let Some(found) = self.frame_holds(dependency) else {
            return false;
        };
        self.note_read(dependency.low);
        self.note_read(dependency.index);
        if found == FrameMatch::Alike {
            for index in dependency.low..=dependency.index {
                self.mark_read(index);
            }
        }
        true
    }

    /// Whether an answer kept with `dependency` is one of the loops as they
    /// are now: it read no loop's union so far, or read those of analyses
    /// that still run ([`Checker::holds_unfinished`], noting no read).
    pub(super) fn is_of_now(&self, dependency: Option<FlowDependency>) -> bool {
        dependency.is_none_or(|dependency| self.frame_holds(dependency).is_some())
    }

    /// SUBMILLI INTERVENTION (O-130): the number given to `numbered`, the
    /// numbers forgotten first where `MAX_FRAME_NUMBERS` are remembered;
    /// Go: checker/flow.go:getTypeAtFlowLoopLabel
    fn frame_number(&mut self, numbered: FrameNumbered) -> NonZeroU64 {
        self.finished_loops
            .numbers
            .number_of(numbered, MAX_FRAME_NUMBERS)
    }

    /// SUBMILLI INTERVENTION (O-130): the number of the contents of the
    /// union so far `types` of `analysis`'s loop, which only grows by the
    /// types appended since the last number (`LoopAnalysis::counted`): a
    /// union is numbered from the one before it and the type added, so
    /// frames of the same key and the same types in the same order share
    /// it; none where the notes hold nothing back (`pin` mode, a latched
    /// limit, TS2563), where nothing reads it; Go:
    /// checker/flow.go:getTypeAtFlowLoopLabel
    pub(crate) fn frame_content(
        &mut self,
        analysis: &mut LoopAnalysis,
        types: &[TypeId],
    ) -> Option<NonZeroU64> {
        if !self.holds_to_analyses() {
            return None;
        }
        for &t in types.get(analysis.counted..).unwrap_or_default() {
            analysis.content =
                Some(self.frame_number(FrameNumbered::Contents(analysis.key, analysis.content, t)));
        }
        analysis.counted = types.len();
        let content = analysis.content?;
        if analysis.by_typescript.is_nil() {
            return Some(content);
        }
        let other = FrameNumbered::ByTypeScript(content, analysis.by_typescript);
        Some(self.frame_number(other))
    }

    /// SUBMILLI INTERVENTION (O-130): the number of the flow loop stack
    /// with a frame of `content` pushed on it: of the stack below (the top
    /// frame's prefix) and the frame; none where the frame has no number;
    /// Go: checker/flow.go:getTypeAtFlowLoopLabel
    pub(crate) fn frame_prefix(&mut self, content: Option<NonZeroU64>) -> Option<NonZeroU64> {
        let content = content?;
        let below = self.flow_loop_stack.last().and_then(|frame| frame.prefix);
        Some(self.frame_number(FrameNumbered::Prefix(below, content)))
    }

    /// SUBMILLI INTERVENTION (O-130): `frame`, popped, was `analysis`'s:
    /// where a read saw its union, the pass learns how many types that
    /// union had; Go: checker/flow.go:getTypeAtFlowLoopLabel
    pub(crate) fn fold_frame_read(analysis: &mut LoopAnalysis, frame: Option<&FlowLoopInfo>) {
        if let Some(frame) = frame.filter(|frame| frame.read) {
            let read = frame.types.len();
            analysis.least_read = Some(analysis.least_read.map_or(read, |least| least.min(read)));
        }
    }

    /// SUBMILLI INTERVENTION (O-130): a node of the flow walk with `flags`
    /// and `antecedents`, walked, charged within a charged analysis: a
    /// unit, `UNITS_PER_STEP` for each unit of the walk's weight
    /// (`enter_walk`) for a node that may narrow the reference's type (an
    /// assignment, a condition, a `case`, an array mutation), and a unit
    /// more for each antecedent a label joins; Go:
    /// checker/flow.go:getTypeAtFlowNode
    #[inline]
    pub(crate) fn charge_loop_step(&mut self, flags: FlowFlags, antecedents: usize) {
        if self.finished_loops.charged == 0 {
            return;
        }
        let narrows = FlowFlags::ASSIGNMENT
            | FlowFlags::CONDITION
            | FlowFlags::SWITCH_CLAUSE
            | FlowFlags::ARRAY_MUTATION;
        let units = if flags.intersects(narrows) {
            UNITS_PER_STEP.saturating_mul(self.finished_loops.walk.weight)
        } else if flags.intersects(FlowFlags::LABEL | FlowFlags::REDUCE_LABEL) {
            u64::try_from(antecedents)
                .unwrap_or(u64::MAX)
                .saturating_add(1)
        } else {
            1
        };
        self.charge_work(units);
        self.charge_new_types();
    }

    /// SUBMILLI INTERVENTION (O-130): an expression checked (not a cache
    /// hit), charged `UNITS_PER_EXPRESSION` within a charged analysis: the
    /// right side of an assignment, a condition's operands and the
    /// arguments of a call the walk asks about are checked again at each
    /// pass, and their checks cost with their size, which a step does not
    /// price (D-979); Go: checker/checker.go:checkExpressionEx
    #[inline]
    pub(crate) fn charge_checked_expression(&mut self) {
        if self.finished_loops.charged == 0 {
            return;
        }
        self.charge_work(UNITS_PER_EXPRESSION);
    }

    /// SUBMILLI INTERVENTION (O-130): a pair of types related, or an
    /// inference from one type to another, charged `UNITS_PER_RELATION`
    /// within a charged analysis (D-980); Go: checker/relater.go:isRelatedTo,
    /// checker/inference.go:inferFromTypes
    #[inline]
    pub(crate) fn charge_relation_step(&mut self) {
        if self.finished_loops.charged == 0 {
            return;
        }
        self.charge_work(UNITS_PER_RELATION);
    }

    /// SUBMILLI INTERVENTION (O-130): `members` types gathered for a
    /// union, a unit per `COMPARES_PER_UNIT`, charged within a charged
    /// analysis: a check that builds a union of large unions gathers and
    /// sorts all their members, the union found in the cache or not
    /// (D-980); Go: checker/checker.go:addTypesToUnion
    #[inline]
    pub(crate) fn charge_gathered_members(&mut self, members: usize) {
        if self.finished_loops.charged == 0 {
            return;
        }
        self.charge_work(u64::try_from(members / COMPARES_PER_UNIT).unwrap_or(u64::MAX));
    }

    /// SUBMILLI INTERVENTION (O-130): a step of the checker's about as
    /// costly as a node walked, a unit, charged within a charged analysis:
    /// a relation query (its fast paths too: a union's reduction by
    /// subtypes queries each pair of its members), or a member added to
    /// an intersection (D-980); Go: checker/relater.go:isTypeRelatedTo,
    /// checker/checker.go:addTypeToIntersection
    #[inline]
    pub(crate) fn charge_light_step(&mut self) {
        if self.finished_loops.charged == 0 {
            return;
        }
        self.charge_work(1);
    }

    /// SUBMILLI INTERVENTION (O-130): a step of the walk up to an
    /// expression's contextual type or const context,
    /// `UNITS_PER_CONTEXT_STEP`, charged within a charged analysis: a
    /// nested literal's checks walk up at each level, so its check costs
    /// the square of its depth (D-981); Go:
    /// checker/checker.go:getContextualType, isConstContext
    #[inline]
    pub(crate) fn charge_context_step(&mut self) {
        if self.finished_loops.charged == 0 {
            return;
        }
        self.charge_work(UNITS_PER_CONTEXT_STEP);
    }

    /// SUBMILLI INTERVENTION (O-130): `members` of a union visited by a
    /// walk that queries each (a union mapped or filtered, a property
    /// looked up in each member), `UNITS_PER_VISIT` each, charged within a
    /// charged analysis: a check against a union of many members visits
    /// them for each property of a literal (D-982); Go:
    /// checker/checker.go:mapTypeEx, filterType, checker/relater.go:isKnownProperty,
    /// getTypeOfPropertyInTypes
    #[inline]
    pub(crate) fn charge_member_visits(&mut self, members: usize) {
        if self.finished_loops.charged == 0 {
            return;
        }
        self.charge_work(
            u64::try_from(members)
                .unwrap_or(u64::MAX)
                .saturating_mul(UNITS_PER_VISIT),
        );
    }

    /// SUBMILLI INTERVENTION (O-130): `members` of a union a walk that
    /// tests or visits each by a callback visits (`for_each_type`,
    /// `some_type`, `every_type`, `every_contained_type`,
    /// `map_constituents`), a unit each, charged within a charged
    /// analysis: most of their callbacks test a type's flags, about a
    /// node walked; priced as `charge_member_visits`' walks, they refused
    /// rotations of a few small unions the pin's narrowing tests at each
    /// step (D-982); Go: checker/checker.go:forEachType, someType,
    /// everyType, everyContainedType, mapTypeWithAlias
    #[inline]
    pub(crate) fn charge_member_tests(&mut self, members: usize) {
        if self.finished_loops.charged == 0 {
            return;
        }
        self.charge_work(u64::try_from(members).unwrap_or(u64::MAX));
    }

    /// SUBMILLI INTERVENTION (O-130): `entries` of a mapper's list of
    /// sources compared, a unit per `COMPARES_PER_UNIT`, charged within a
    /// charged analysis: an inference's mapper scans the signature's type
    /// parameters for each type it maps, so a call to a function of many
    /// type parameters costs their square (D-982); Go:
    /// checker/mapper.go:(*ArrayTypeMapper).Map, (*ArrayToSingleTypeMapper).Map
    #[inline]
    pub(crate) fn charge_scanned_entries(&mut self, entries: usize) {
        if self.finished_loops.charged == 0 {
            return;
        }
        self.charge_work(u64::try_from(entries / COMPARES_PER_UNIT).unwrap_or(u64::MAX));
    }

    /// SUBMILLI INTERVENTION (O-130): a call's resolution about to try
    /// `candidates` overloads, `UNITS_PER_CANDIDATE` each, charged within
    /// a charged analysis (D-980); Go: checker/checker.go:chooseOverload
    #[inline]
    pub(crate) fn charge_overload_candidates(&mut self, candidates: usize) {
        if self.finished_loops.charged == 0 {
            return;
        }
        self.charge_work(
            u64::try_from(candidates)
                .unwrap_or(u64::MAX)
                .saturating_mul(UNITS_PER_CANDIDATE),
        );
    }

    /// SUBMILLI INTERVENTION (O-130): a lookup of the walk's shared nodes
    /// that compared `compared` kept types, a unit per
    /// `COMPARES_PER_UNIT` of them, charged within a charged analysis;
    /// Go: checker/flow.go:getTypeAtFlowNode
    #[inline]
    pub(crate) fn charge_loop_lookup(&mut self, compared: usize) {
        if self.finished_loops.charged == 0 {
            return;
        }
        self.charge_work(u64::try_from(compared / COMPARES_PER_UNIT).unwrap_or(u64::MAX));
    }

    /// SUBMILLI INTERVENTION (O-130): an assignment's reduction of the
    /// declared union `declared` by `assigned`, computed (not a cache
    /// hit): each member of the declared union related with each of the
    /// assigned type's, `UNITS_PER_PAIR` per pair, charged within a charged
    /// analysis: a state machine's passes reduce a growing union by the
    /// declared one, which the steps do not price (D-978); Go:
    /// checker/flow.go:getAssignmentReducedType
    pub(crate) fn charge_reduction_work(&mut self, declared: TypeId, assigned: TypeId) {
        if self.finished_loops.charged == 0 {
            return;
        }
        let pairs = self
            .union_member_count(declared)
            .saturating_mul(self.union_member_count(assigned).max(1));
        self.charge_work(
            u64::try_from(pairs)
                .unwrap_or(u64::MAX)
                .saturating_mul(UNITS_PER_PAIR),
        );
    }

    /// A union the walk built that gathered `members` members,
    /// `UNITS_PER_GATHERED` per member (gathering, sorting and reducing
    /// them), charged within a charged analysis.
    fn charge_union_work(&mut self, members: usize) {
        let units = u64::try_from(members)
            .unwrap_or(u64::MAX)
            .saturating_mul(UNITS_PER_GATHERED);
        self.charge_work(units);
    }

    /// The members a union of `types` gathers: each union's members, and
    /// each other type: a loop's types across its passes are unions that
    /// grow with each pass, so a pass of a state machine of k states
    /// gathers about k * k / 2 members, which the count of its types does
    /// not show (D-981).
    fn gathered_members(&self, types: &[TypeId]) -> usize {
        types.iter().fold(0usize, |members, &t| {
            members.saturating_add(self.union_member_count(t).max(1))
        })
    }

    /// `units` of the walk in `submilli` mode, within a charged analysis
    /// (`LoopAnalysis::charged`), spent (`spend_loop_work`); none once the
    /// budget failed: the program ends in that failure, and the walk is the
    /// pin's from there, so its steps pay no account (D-983).
    fn charge_work(&mut self, units: u64) {
        if self.finished_loops.charged == 0
            || self.compiler_options.submilli_scope().is_none()
            || self.ast.budget().failure().is_some()
        {
            return;
        }
        self.spend_loop_work(units);
    }

    /// SUBMILLI INTERVENTION (O-130): the passes an analysis of a variable
    /// of `declared_type` makes at most: `MAX_LOOP_PASSES`, or one more
    /// than the members of a larger declared union, since each pass but
    /// the last adds a type and a union assigned to holds only its
    /// members (a state machine of 100 states takes 101 passes); Go:
    /// checker/flow.go:getTypeAtFlowLoopLabel
    fn max_loop_passes(&self, declared_type: TypeId) -> u32 {
        u32::try_from(self.union_member_count(declared_type))
            .unwrap_or(u32::MAX)
            .saturating_add(1)
            .max(MAX_LOOP_PASSES)
    }

    /// The members of `t` where it is a union, none otherwise (an
    /// intersection's members bound no union of the walk's).
    fn union_member_count(&self, t: TypeId) -> usize {
        let ty = self.ty(t);
        if !ty.flags.intersects(TypeFlags::UNION) {
            return 0;
        }
        ty.data
            .as_union_or_intersection_type()
            .map_or(0, |union| union.types.len())
    }

    /// SUBMILLI INTERVENTION (O-130): the walk of `reference` at
    /// `declared_type` starts: in `submilli` mode its charges are located
    /// at the reference, and each of its steps that may narrow weighs one
    /// unit and one more per `MEMBERS_PER_UNIT` members of the declared
    /// union; the walk around it, to give back; Go:
    /// checker/flow.go:getFlowTypeOfReferenceEx
    pub(crate) fn enter_walk(&mut self, reference: Node, declared_type: TypeId) -> RunningWalk {
        let around = self.finished_loops.walk;
        if self.compiler_options.submilli_scope().is_some() {
            let members = self.union_member_count(declared_type);
            self.finished_loops.walk = RunningWalk {
                reference: Some(reference),
                weight: u64::try_from(members / MEMBERS_PER_UNIT)
                    .unwrap_or(u64::MAX)
                    .saturating_add(1),
                container: None,
            };
        }
        around
    }

    /// SUBMILLI INTERVENTION (O-130): a walk has ended: the walk around
    /// it, `around`, is the running one again; Go:
    /// checker/flow.go:getFlowTypeOfReferenceEx
    pub(crate) fn leave_walk(&mut self, around: RunningWalk) {
        self.finished_loops.walk = around;
    }

    /// The `scanned` shared nodes' types of a charged analysis's end, a unit
    /// per `COMPARES_PER_UNIT` (`charge_loop_lookup`'s price).
    fn charge_scan(&mut self, scanned: usize) {
        if self.compiler_options.submilli_scope().is_none() {
            return;
        }
        self.spend_loop_work(u64::try_from(scanned / COMPARES_PER_UNIT).unwrap_or(u64::MAX));
    }

    /// `units` spent by the running walk: first the growth of the most
    /// any container's account holds, of `Counter::FlowLoopWork`, then all
    /// of them, of `Counter::FlowLoopProgramWork` (D-980). In that order,
    /// an analysis past its passes, which spends all that is left
    /// (`analyse_loop_again`), meets the function's limit. A failure
    /// latches in the budget, which the program's boundary reports at the
    /// walk's reference; the walk goes on as the pin's, and the notes hold
    /// nothing back (`holds_to_analyses`).
    fn spend_loop_work(&mut self, units: u64) {
        if let Some(left) = self.finished_loops.note_work {
            self.finished_loops.note_work = Some(left.saturating_sub(units));
            return;
        }
        let container = self.walk_container();
        let account = self.finished_loops.accounts.entry(container).or_insert(0);
        *account = account.saturating_add(units);
        let account = *account;
        if let Some(more) = account
            .checked_sub(self.finished_loops.most)
            .filter(|&more| more > 0)
        {
            self.finished_loops.most = account;
            if !self.spend_on(Counter::FlowLoopWork, more) {
                return;
            }
        }
        self.spend_on(Counter::FlowLoopProgramWork, units);
    }

    /// `units` of `counter` charged at the running walk's reference, and
    /// whether they were: a failure, latched in the budget, forgets the
    /// walk's numbers, as the walk is the pin's from here and nothing is
    /// numbered again.
    fn spend_on(&mut self, counter: Counter, units: u64) -> bool {
        let ast = self.ast;
        let spent = match self.finished_loops.walk.reference {
            Some(reference) => ast
                .budget()
                .charge_at(counter, units, || node_span(ast, reference)),
            // A defence: charges are made within a walk.
            None => ast.budget().charge(counter, units),
        };
        if spent.is_err() {
            self.finished_loops.numbers.forget();
            return false;
        }
        true
    }

    /// The flow container of the running walk's reference, whose account
    /// its work is charged to: each function's work counts against the
    /// limit by itself, so that many functions each charged a little meet
    /// none, and the work a program spends grows with its functions only
    /// (D-979); none where no walk runs (a defence).
    fn walk_container(&mut self) -> Option<Node> {
        if let Some(container) = self.finished_loops.walk.container {
            return Some(container);
        }
        let reference = self.finished_loops.walk.reference?;
        let container = self.get_control_flow_container(reference);
        self.finished_loops.walk.container = Some(container);
        Some(container)
    }

    /// The types, symbols, mappers, inference contexts and signatures made
    /// since the charged work last counted them: `UNITS_PER_TYPE` a type
    /// and `UNITS_PER_MEMBER` more for each member of a union or an
    /// intersection made, `UNITS_PER_SYMBOL` a symbol, `UNITS_PER_MAPPER`
    /// a mapper and `UNITS_PER_MEMBER` more for each type of its list,
    /// `UNITS_PER_SYMBOL` an inference context and `UNITS_PER_INFERENCE`
    /// more for each of its type parameters, and `UNITS_PER_SYMBOL` a
    /// signature: the checks of a charged analysis make them at each pass
    /// (an object literal's type, a spread's with a symbol for each of its
    /// members, a call's inferences for each of its signature's type
    /// parameters), and the checker keeps them all, so the charge bounds
    /// its memory too (D-979, D-980, D-982). Each is counted once, so the
    /// count is linear in what was made.
    fn charge_new_types(&mut self) {
        let made = self.types.len();
        let first = self.finished_loops.types_seen;
        self.finished_loops.types_seen = made;
        let mut units: u64 = 0;
        for index in first..made {
            let Ok(index) = u32::try_from(index) else {
                break;
            };
            let members = self.union_or_intersection_member_count(TypeId(index));
            units = units.saturating_add(UNITS_PER_TYPE).saturating_add(
                u64::try_from(members)
                    .unwrap_or(u64::MAX)
                    .saturating_mul(UNITS_PER_MEMBER),
            );
        }
        let symbols = self
            .symbol_count
            .wrapping_sub(self.finished_loops.symbols_seen);
        self.finished_loops.symbols_seen = self.symbol_count;
        units = units.saturating_add(u64::from(symbols).saturating_mul(UNITS_PER_SYMBOL));
        let made = self.mappers.len();
        let first = self.finished_loops.mappers_seen;
        self.finished_loops.mappers_seen = made;
        for index in first..made {
            let Ok(index) = u32::try_from(index) else {
                break;
            };
            let listed = self.mapper_list_len(MapperId(index));
            units = units.saturating_add(UNITS_PER_MAPPER).saturating_add(
                u64::try_from(listed)
                    .unwrap_or(u64::MAX)
                    .saturating_mul(UNITS_PER_MEMBER),
            );
        }
        let made = self.inference_contexts.len();
        let first = self.finished_loops.contexts_seen;
        self.finished_loops.contexts_seen = made;
        for index in first..made {
            let Ok(index) = u32::try_from(index) else {
                break;
            };
            let inferences = self
                .inference_context(InferenceContextId(index))
                .inferences
                .len();
            units = units.saturating_add(UNITS_PER_SYMBOL).saturating_add(
                u64::try_from(inferences)
                    .unwrap_or(u64::MAX)
                    .saturating_mul(UNITS_PER_INFERENCE),
            );
        }
        let made = self.signatures.len();
        let signatures = made.saturating_sub(self.finished_loops.signatures_seen);
        self.finished_loops.signatures_seen = made;
        units = units.saturating_add(
            u64::try_from(signatures)
                .unwrap_or(u64::MAX)
                .saturating_mul(UNITS_PER_SYMBOL),
        );
        // The types read since the last count, a unit per `READS_PER_UNIT`,
        // the rest left to the next count (D-983).
        let reads = self
            .type_reads
            .get()
            .wrapping_sub(self.finished_loops.reads_seen);
        let read_units = reads / READS_PER_UNIT;
        self.finished_loops.reads_seen = self
            .finished_loops
            .reads_seen
            .wrapping_add(read_units.saturating_mul(READS_PER_UNIT));
        units = units.saturating_add(read_units);
        self.charge_work(units);
    }

    /// The types a mapper maps from a list holds (its targets, or its
    /// sources where it maps them to one type), none for another mapper.
    pub(crate) fn mapper_list_len(&self, m: MapperId) -> usize {
        match self.mapper(m) {
            TypeMapper::Array(d, _) => d.targets.len(),
            TypeMapper::ArrayToSingle(d) => d.sources.len(),
            _ => 0,
        }
    }

    /// The members of `t` where it is a union or an intersection, none
    /// otherwise.
    fn union_or_intersection_member_count(&self, t: TypeId) -> usize {
        self.ty(t)
            .data
            .as_union_or_intersection_type()
            .map_or(0, |made| made.types.len())
    }

    /// SUBMILLI INTERVENTION (O-130): whether the walks from here type
    /// their loops as the pin's analysis does (`FinishedLoops::as_pin`);
    /// gives what it was; Go: checker/flow.go:getTypeAtFlowLoopLabel
    pub(crate) fn walk_as_the_pin(&mut self, as_pin: bool) -> bool {
        std::mem::replace(&mut self.finished_loops.as_pin, as_pin)
    }

    /// Whether the walk is within a charged analysis
    /// (`Counter::FlowLoopWork`).
    pub(super) fn within_charged_analysis(&self) -> bool {
        self.finished_loops.charged > 0
    }

    /// The walks from here are for notes (`Checker::settle_walk_notes`):
    /// all their work, priced as a charged analysis's, is taken from an
    /// allowance of their own (`NOTE_WORK`), which no limit of the program
    /// counts.
    pub(super) fn start_note_work(&mut self) {
        self.start_charged();
        self.finished_loops.note_work = Some(NOTE_WORK);
    }

    /// The walks for notes have ended.
    pub(super) fn end_note_work(&mut self) {
        self.finished_loops.note_work = None;
        self.finished_loops.charged = self.finished_loops.charged.saturating_sub(1);
    }

    /// Whether the walks for notes have spent their allowance: each ends
    /// where it is, with no type, and no read has a note from there.
    #[inline]
    pub(crate) fn note_work_spent(&self) -> bool {
        self.finished_loops.note_work == Some(0)
    }

    /// The first charged analysis starts: what the checker makes from here
    /// (`charge_new_types`) is its work.
    fn start_charged(&mut self) {
        if self.finished_loops.charged == 0 {
            self.finished_loops.types_seen = self.types.len();
            self.finished_loops.symbols_seen = self.symbol_count;
            self.finished_loops.mappers_seen = self.mappers.len();
            self.finished_loops.contexts_seen = self.inference_contexts.len();
            self.finished_loops.signatures_seen = self.signatures.len();
            self.finished_loops.reads_seen = self.type_reads.get();
        }
        self.finished_loops.charged = self.finished_loops.charged.saturating_add(1);
    }

    /// SUBMILLI INTERVENTION (O-130): what an earlier analysis of the loop
    /// `key` left unfinished: where the stack below its frames is the one
    /// it read (the same prefix number at the same place), its type, as
    /// incomplete, its reads noted (the frames marked read) and its ends
    /// met, and counted as withheld where the pin would have cached the
    /// loop (`FinishedLoops::withheld_types`); where the analyses below are the same
    /// ones (the same lineage number), whose unions have only grown since,
    /// its type as the union to start from; nothing otherwise, and in
    /// `pin` mode, where none is kept; Go:
    /// checker/flow.go:getTypeAtFlowLoopLabel
    pub(crate) fn unfinished_loop_type(
        &mut self,
        f: &mut FlowState<'a>,
        key: FlowLoopKey,
    ) -> KeptLoop {
        if !self.holds_to_analyses() {
            return KeptLoop::Nothing;
        }
        let Some(kept) = self.finished_loops.unfinished.get(&key).cloned() else {
            return KeptLoop::Nothing;
        };
        let Some(below_index) = kept.top.checked_sub(1) else {
            return KeptLoop::Nothing;
        };
        let Some(below) = self.flow_loop_stack.get(below_index) else {
            return KeptLoop::Nothing;
        };
        if below.prefix != kept.prefix {
            return if below.lineage == kept.lineage {
                KeptLoop::Start(kept.flow_type, kept.by_typescript)
            } else {
                KeptLoop::Nothing
            };
        }
        let UnfinishedLoop {
            flow_type,
            floor,
            ends,
            by_typescript,
            ..
        } = kept;
        f.void_tests.other = by_typescript;
        self.note_read(floor);
        self.note_read(below_index);
        for index in floor..=below_index {
            self.mark_read(index);
        }
        f.ends.join(&ends);
        if self.finished_loops.withheld_loops.contains_key(&key) {
            self.finished_loops.withheld_types =
                self.finished_loops.withheld_types.saturating_add(1);
        }
        KeptLoop::Answer(self.new_flow_type(flow_type, true /*incomplete*/))
    }

    /// Keeps the first types that the analysis `analysis` of the check found
    /// for its loop, in the order of `types`, where the pin caches their
    /// union as the loop's and the check gives it another
    /// (`FinishedLoops::pinned`): the first analysis of the loop, asked for
    /// within none that the pin does not make (`FinishedLoops::again`).
    fn keep_pinned_loop(&mut self, f: &FlowState<'_>, analysis: &LoopAnalysis, types: &[TypeId]) {
        if analysis.key.walk != WalkKind::Reference
            || self.finished_loops.pinned.contains_key(&analysis.key)
        {
            return;
        }
        let first = analysis.first_pass.unwrap_or(types.len());
        let types: Rc<[TypeId]> = types.iter().copied().take(first).collect();
        let subsets = types
            .iter()
            .all(|&t| self.is_type_subset_of(t, f.initial_type));
        let reduction = if subsets {
            UnionReduction::LITERAL
        } else {
            UnionReduction::SUBTYPE
        };
        self.finished_loops
            .pinned
            .insert(analysis.key, PinnedLoop { types, reduction });
    }

    /// SUBMILLI INTERVENTION (O-130): the type cached for the loop `key` of
    /// the walk `f`. Within a note's walk of kind `WalkKind::Kept` it is
    /// what the check's first pass found, where it kept that
    /// (`FinishedLoops::pinned`), of a read that the walk's assignments ask
    /// about too, else the check's; Go:
    /// checker/flow.go:getTypeAtFlowLoopLabel
    pub(crate) fn cached_loop_type(
        &mut self,
        f: &mut FlowState<'a>,
        key: FlowLoopKey,
    ) -> Option<TypeId> {
        let cached = self.flow_loop_cache.get(&key).copied();
        let cached = cached.filter(|cached| cached.is_some());
        if !self.finished_loops.with_pinned
            || !matches!(key.walk, WalkKind::Reference | WalkKind::Kept)
        {
            return cached;
        }
        let checked = FlowLoopKey {
            walk: WalkKind::Reference,
            ..key
        };
        if let Some(PinnedLoop { types, reduction }) =
            self.finished_loops.pinned.get(&checked).cloned()
        {
            // (The check's own analysis noted what the loop's join dropped.)
            return Some(self.with_absorbing_held(|checker| {
                checker.get_union_or_evolving_array_type(f, &types, reduction)
            }));
        }
        let finished = self.flow_loop_cache.get(&checked).copied();
        cached.or(finished.filter(|finished| finished.is_some()))
    }

    /// Whether the walks from here take the types of loops from the check's
    /// first pass over them (`with`); whether they did.
    pub(super) fn take_pinned_loops(&mut self, with: bool) -> bool {
        std::mem::replace(&mut self.finished_loops.with_pinned, with)
    }

    /// SUBMILLI INTERVENTION (O-130): the analysis of the loop `key`
    /// starts, its frames to be pushed at the top of the flow loop stack:
    /// its note starts, it gets its number, and where it analyses again a
    /// loop whose type an earlier analysis left incomplete where the pin
    /// would have cached it (`FinishedLoops::withheld_loops`) it is
    /// counted, and charged past `FREE_ANALYSES_AGAIN` such analyses of
    /// the loop (D-978); Go: checker/flow.go:getTypeAtFlowLoopLabel
    pub(crate) fn start_loop_analysis(&mut self, key: FlowLoopKey) -> LoopAnalysis {
        let before = self.start_flow_question();
        self.finished_loops.analyses = self.finished_loops.analyses.saturating_add(1);
        let times = self
            .finished_loops
            .withheld_loops
            .get_mut(&key)
            .map(|times| {
                *times = times.saturating_add(1);
                *times
            });
        let again = times.is_some();
        if again {
            self.finished_loops.again = self.finished_loops.again.saturating_add(1);
        }
        let charged = times.is_some_and(|times| times > FREE_ANALYSES_AGAIN);
        if charged {
            self.start_charged();
        }
        let number = self.finished_loops.numbers.next();
        LoopAnalysis {
            key,
            before,
            own: self.flow_loop_stack.len(),
            number,
            lineage: number,
            passes: 1,
            charged,
            content: None,
            counted: 0,
            least_read: None,
            next: 0,
            first_pass: None,
            again,
            by_typescript: TypeId::NIL,
        }
    }

    /// Row `void-value-test` (O-661): the types of the loop of `analysis` are
    /// others from here (`hook_loop_void_tests`): what its reads saw is of
    /// none of them, so it makes another pass (`analyse_loop_again`).
    pub(super) fn start_types_again(&self, analysis: &mut LoopAnalysis) {
        analysis.content = None;
        analysis.counted = 0;
        analysis.least_read = Some(0);
    }

    /// SUBMILLI INTERVENTION (O-130): the union `start` an earlier analysis
    /// found is the first of the union's `types`, before any antecedent's
    /// (the vector is empty: each antecedent's type joins it after, unless
    /// there), reduced by subtypes where it holds a type that is no subset
    /// of the initial type, as each antecedent's type does; Go:
    /// checker/flow.go:getTypeAtFlowLoopLabel
    pub(crate) fn start_from(
        &mut self,
        f: &FlowState<'_>,
        analysis: &mut LoopAnalysis,
        (start, by_typescript): (TypeId, TypeId),
        types: &mut Vec<TypeId>,
        subtype_reduction: &mut bool,
    ) {
        types.push(start);
        analysis.by_typescript = by_typescript;
        if !self.is_type_subset_of(start, f.initial_type) {
            *subtype_reduction = true;
        }
    }

    /// SUBMILLI INTERVENTION (O-130): the next of a loop's `antecedents`
    /// whose type its analysis takes: each in turn, then the back edges
    /// again (the first is the path into the loop, whose type the union
    /// holds) while it makes another pass (`analyse_loop_again`, in
    /// `submilli` mode only, which a loop with no back edge never makes:
    /// no frame of it is read); `None` past the last; Go:
    /// checker/flow.go:getTypeAtFlowLoopLabel
    pub(crate) fn next_loop_antecedent(
        &mut self,
        f: &mut FlowState<'a>,
        analysis: &mut LoopAnalysis,
        antecedents: &[FlowNodeId],
        types: &[TypeId],
    ) -> Option<FlowNodeId> {
        if analysis.next >= antecedents.len() {
            if !self.analyse_loop_again(f, analysis, types) {
                return None;
            }
            analysis.next = 1;
        }
        let antecedent = antecedents.get(analysis.next).copied();
        analysis.next = analysis.next.saturating_add(1);
        antecedent
    }

    /// Whether the analysis makes another pass over its loop's back edges,
    /// from the union `types` it found: where a read of its frames in this
    /// pass saw fewer types than that union (`LoopAnalysis::least_read`)
    /// and a smaller union (the fewer types may make the same one: a
    /// `never`, or a literal of a type there), a type found from an
    /// unfinished union (an assignment's right side, which carries no
    /// mark, or a question about another reference) may be missing; not
    /// where the union holds the declared type, which none outgrows; never
    /// in `pin` mode. The two unions it compares are charged by the
    /// members they gather (`gathered_members`, D-981). The pass gets a
    /// new number (answers kept from the one before read its smaller
    /// union: no hit), and past `FREE_PASSES` the
    /// analysis is charged with all the work within it (D-978); past
    /// `max_loop_passes` the limit latches; Go:
    /// checker/flow.go:getTypeAtFlowLoopLabel
    fn analyse_loop_again(
        &mut self,
        f: &mut FlowState<'a>,
        analysis: &mut LoopAnalysis,
        types: &[TypeId],
    ) -> bool {
        let Some(least_read) = analysis.least_read.filter(|&read| read < types.len()) else {
            return false;
        };
        if !self.holds_to_analyses() || types.contains(&f.declared_type) {
            return false;
        }
        let read = types.get(..least_read).unwrap_or(types);
        if self.finished_loops.charged > 0 {
            let members = self
                .gathered_members(read)
                .saturating_add(self.gathered_members(types));
            self.charge_union_work(members);
        }
        let read_union = self.get_union_or_evolving_array_type(f, read, UnionReduction::LITERAL);
        if read_union == self.get_union_or_evolving_array_type(f, types, UnionReduction::LITERAL) {
            // The reads saw the final union: the pass is final.
            analysis.least_read = None;
            return false;
        }
        if analysis.passes >= self.max_loop_passes(f.declared_type) {
            self.spend_loop_work(u64::MAX);
            return false;
        }
        analysis.passes = analysis.passes.saturating_add(1);
        analysis.first_pass.get_or_insert(types.len());
        analysis.number = self.finished_loops.numbers.next();
        analysis.least_read = None;
        if analysis.passes > FREE_PASSES && !analysis.charged {
            analysis.charged = true;
            self.start_charged();
        }
        true
    }

    /// SUBMILLI INTERVENTION (O-130): whether the pin may keep another type
    /// for the loop of `analysis`, which found the union of `types`: an
    /// analysis left one incomplete where the pin caches it, or the first
    /// pass, the pin's only one, found fewer types; Go:
    /// checker/flow.go:getTypeAtFlowLoopLabel
    pub(crate) fn outgrows_the_pin(&self, analysis: &LoopAnalysis, types: &[TypeId]) -> bool {
        analysis.first_pass.is_some_and(|first| first < types.len())
            || self
                .finished_loops
                .withheld_loops
                .contains_key(&analysis.key)
    }

    /// SUBMILLI INTERVENTION (O-130): the analysis of a loop ended with
    /// the type a restarted analysis cached: its reads are dropped;
    /// Go: checker/flow.go:getTypeAtFlowLoopLabel
    pub(crate) fn drop_loop_analysis(&mut self, analysis: LoopAnalysis) {
        self.finished_loops.note = analysis.before;
        self.end_counts(analysis);
    }

    /// `analysis` no longer runs: it no longer counts as a charged one,
    /// nor as one running (`forget_frame_numbers`).
    fn end_counts(&mut self, analysis: LoopAnalysis) {
        if analysis.charged {
            self.charge_new_types();
            self.finished_loops.charged = self.finished_loops.charged.saturating_sub(1);
        }
        if analysis.again {
            self.finished_loops.again = self.finished_loops.again.saturating_sub(1);
        }
        self.forget_frame_numbers();
    }

    /// SUBMILLI INTERVENTION (O-130): the analysis of a loop has ended
    /// with `result`, the union of `types`, the walk's shared nodes from
    /// `f`'s start, the type before the loop `entry`: whether it read the
    /// union of a loop below its own frame (`submilli` mode only), in
    /// which case its type is no finished answer and the note carries the
    /// frames below on; its reads of its own frames end here. In
    /// `submilli` mode what it leaves is kept as far as it holds (the
    /// module's doc), where its last pass's reads all saw its final union:
    /// the shared nodes' types its last pass kept that read its frames
    /// hold, where it read nothing below and ended finished and is to be
    /// cached (`entry` complete), for good; otherwise while the analysis
    /// below its frames runs; and where it ended unfinished its type is
    /// kept with the stack below its frames. Its type is incomplete where
    /// the pin may have cached it (it ended unfinished with `entry`
    /// complete, or `entry` is `Withheld`): the loop is then one the pin
    /// would not analyse again (`FinishedLoops::withheld_loops`), and the type one
    /// withheld (`FinishedLoops::withheld_types`); Go:
    /// checker/flow.go:getTypeAtFlowLoopLabel
    pub(crate) fn end_loop_analysis(
        &mut self,
        f: &FlowState<'_>,
        analysis: LoopAnalysis,
        types: &[TypeId],
        result: TypeId,
        entry: LoopEntry,
    ) -> bool {
        // The union of its types, built while it is counted.
        if self.finished_loops.charged > 0 {
            let members = self.gathered_members(types);
            self.charge_union_work(members);
        }
        self.end_counts(analysis);
        let key = analysis.key;
        let own = analysis.own;
        let read_below = self
            .finished_loops
            .note
            .0
            .filter(|note| note.low < own)
            .zip(own.checked_sub(1));
        let unfinished = read_below.is_some();
        self.finished_loops.note = match read_below {
            Some((note, below)) => analysis.before.with(FlowNote(Some(NoteRange {
                low: note.low,
                high: note.high.min(below),
            }))),
            None => analysis.before,
        };
        if !self.holds_to_analyses() {
            return false;
        }
        if entry == LoopEntry::Complete
            && self.finished_loops.again == 0
            && (unfinished || analysis.first_pass.is_some_and(|first| first < types.len()))
        {
            self.keep_pinned_loop(f, &analysis, types);
        }
        if entry == LoopEntry::Withheld || (unfinished && entry == LoopEntry::Complete) {
            self.finished_loops.withheld_loops.entry(key).or_insert(0);
            self.finished_loops.withheld_types =
                self.finished_loops.withheld_types.saturating_add(1);
        }
        let start = usize::try_from(f.shared_flow_start).unwrap_or(usize::MAX);
        let final_union = analysis.least_read.is_none_or(|read| read >= types.len());
        let below = own.checked_sub(1).and_then(|index| {
            self.flow_loop_stack
                .get(index)
                .map(|frame| (index, frame.analysis, frame.prefix, frame.lineage))
        });
        if final_union {
            let held = below.map(|(index, analysis, prefix, _)| FlowDependency {
                low: index,
                index,
                analysis: Some(analysis),
                prefix,
            });
            let keeping = if !unfinished && entry == LoopEntry::Complete {
                Some(Keeping::ForGood(held))
            } else {
                held.map(Keeping::HeldTo)
            };
            if let Some(keeping) = keeping {
                let scanned = self.keep_shared_flows(start, own, analysis.number, keeping);
                // The scan is the analysis's work, charged where it is.
                if analysis.charged || self.finished_loops.charged > 0 {
                    self.charge_scan(scanned);
                }
            }
        }
        if let Some((note, _)) = read_below {
            if let Some((_, _, prefix, lineage)) = below {
                let kept = UnfinishedLoop {
                    flow_type: result,
                    floor: note.low,
                    top: own,
                    prefix,
                    lineage,
                    ends: f.ends.clone(),
                    by_typescript: f.void_tests.other,
                };
                self.finished_loops.unfinished.insert(key, kept);
            }
        }
        unfinished
    }

    /// SUBMILLI INTERVENTION (O-130): an analysis has ended: where no
    /// other runs (none below it, and none around the question that a
    /// cached expression's check asked with a stack of its own), the
    /// numbers given to contents and prefixes are forgotten (a later frame
    /// gets a new one, which no kept answer names: a miss, never a false
    /// hit), so they take memory for one outermost analysis at a time; Go:
    /// checker/flow.go:getTypeAtFlowLoopLabel
    fn forget_frame_numbers(&mut self) {
        self.finished_loops.analyses = self.finished_loops.analyses.saturating_sub(1);
        if self.finished_loops.analyses == 0 {
            self.finished_loops.numbers.forget();
        }
    }

    /// SUBMILLI INTERVENTION (O-130): the shared nodes' types from `start`
    /// that read the frames at `own` the pass `number` pushed, its last,
    /// whose reads all saw its final union, kept as `keeping` says; the
    /// entries scanned, which the caller charges within a charged analysis
    /// (D-978); Go: checker/flow.go:getTypeAtFlowLoopLabel
    fn keep_shared_flows(
        &mut self,
        start: usize,
        own: usize,
        number: NonZeroU64,
        keeping: Keeping,
    ) -> usize {
        let (for_good, held) = match keeping {
            Keeping::ForGood(held) => (true, held),
            Keeping::HeldTo(held) => (false, Some(held)),
        };
        let (silent_never, never) = (self.silent_never_type, self.never_type);
        let Some(entries) = self.shared_flows.get_mut(start..) else {
            return 0;
        };
        let scanned = entries.len();
        for entry in entries {
            let Some(dependency) = entry.dependency else {
                continue;
            };
            if dependency.index != own || dependency.analysis != Some(number) {
                continue;
            }
            if for_good && dependency.low >= own {
                entry.dependency = None;
                if entry.flow_type.t == silent_never {
                    entry.flow_type.t = never;
                }
                entry.flow_type.incomplete = false;
            } else if let Some(held) = held {
                entry.dependency = Some(FlowDependency {
                    low: dependency.low.min(held.index),
                    ..held
                });
            }
        }
        scanned
    }
}

#[cfg(test)]
mod tests {
    use super::{FrameNumbered, FrameNumbers};
    use std::num::NonZeroU64;

    fn prefix(of: u64) -> FrameNumbered {
        FrameNumbered::Prefix(None, NonZeroU64::new(of).unwrap_or(NonZeroU64::MIN))
    }

    #[test]
    fn a_number_forgotten_past_the_remembered_is_never_given_again() {
        let mut numbers = FrameNumbers::default();
        let [a, b, c] = [prefix(1), prefix(2), prefix(3)];
        let first = numbers.number_of(a, 2);
        let second = numbers.number_of(b, 2);
        assert_eq!((first.get(), second.get()), (1, 2));
        // (Remembered while fewer than two are.)
        assert_eq!(numbers.number_of(a, 2), first);
        assert_eq!(numbers.next().get(), 3);
        // (A third forgets the two: `a` gets a new number, not its old.)
        assert_eq!(numbers.number_of(c, 2).get(), 4);
        assert_eq!(numbers.number_of(a, 2).get(), 5);
        assert_eq!(numbers.number_of(c, 2).get(), 4);
        numbers.forget();
        assert_eq!(numbers.number_of(c, 2).get(), 6);
    }
}
