//! The ends of a narrowing that a flow walk meets, for the note of the
//! read it types (PRF-029, D-991): where a row makes the walk give a wider
//! type than TypeScript's, and which of the type's members came from
//! there.
//!
//! The walk of the check only tells that it met one, and of which kinds
//! (`WalkEnds`), and keeps the read (`Checker::note_walk_ends`): it asks
//! nothing for a note, and no note changes the check or spends a limit of
//! it. Once the check is over, for a file with a diagnostic
//! (`Checker::settle_walk_notes`), the read is walked again: by a walk that
//! no row ends, which gives TypeScript's type, and, where that is another,
//! by one that the rows end as they did the check's, which keeps the ends
//! it meets.
//!
//! A walk meets many: a call before the test that narrows again, one on
//! each branch of a join. The one a note must name is one whose members
//! reach the read and are not in the type TypeScript gives it. So an end
//! carries what it lets through (`WalkEnd::reach`): the declared type at a
//! call or a write, then, at each test between it and the read
//! (`Checker::narrow_walk_ends`), only the members the test keeps. The
//! first end whose members TypeScript's type lacks is noted.
//!
//! The kinds: a call that may run the reading function again (O-132), a `case`'s test
//! that assigns the variable (O-187), a `??` condition that narrows nothing
//! (O-128), a condition whose value may be its left operand's (O-205,
//! O-206, O-210, `left_ways`), a test of the value a variable had before the
//! condition assigned it (O-211), a `case` of a `switch (true)` whose value
//! may be truthy and not `true` (O-212, `case_truth`), a comparison with a
//! boolean of a value that may be another of its truth (O-587, `case_truth`),
//! a test of the value a variable had before a later operand wrote it (O-588,
//! `later_writes`), an `===` or a `case` with a value whose object may be of a
//! type TypeScript leaves out (O-253, O-585, `equal_objects`), a `typeof` for a
//! primitive's name of a literal type beside `void` (O-661, `void_members`), and a loop whose finished analysis gives a type that
//! TypeScript's lacks (O-130). TypeScript's type past a loop is what its
//! analysis's order left in its caches: the walk for a note, whose loops
//! the pin's analysis types with caches of their own, gives TypeScript's
//! where no other read's order changes it. Where it gives the check's, a
//! second takes each loop's type from the first pass the check itself made
//! over it, in the order of the check's questions (`WalkKind::Kept`). Both
//! may give a wider type than TypeScript's, for which no note is given.
//!
//! The walks for notes take their work from an allowance of their own
//! (`Checker::start_note_work`): past it no read has a note.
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

use super::RefusedNarrowing;
use super::finished_loops::LoopAnalysis;
use crate::prelude::*;

/// Most ends a walk for a note keeps: past them it keeps no other, and the
/// note names one of these.
const WALK_ENDS: usize = 8;

/// Most operands of a chain of `??` in a condition that
/// `Checker::pins_coalescing_type` reads: past them TypeScript's type is
/// not told, and the condition is no end.
const COALESCING_OPERANDS: usize = 16;

// The flow walk recurses once per join and test of a function, 2,000 deep,
// on the compile stack: what it does at an end is in functions of its own
// (`inline(never)`), so that their locals are in no frame of the walk.

/// Which walk of a reference a loop's cached type is of (`FlowLoopKey`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WalkKind {
    /// The one that types the reference, in `pin` mode the only one.
    #[default]
    Reference,
    /// A second one, which no row ends, made during the check for the pin's
    /// error of a walk past its limit (`Checker::note_walk_ends`).
    Unended,
    /// One made for a note after the check (`Checker::settle_walk_notes`),
    /// which no row ends and whose loops are typed as the pin's analysis
    /// types them (`FinishedLoops::as_pin`): it reports no error.
    Pinned,
    /// One made as `Pinned` is, whose loops have the types that the check's
    /// first pass over each found (`Checker::cached_loop_type`).
    Kept,
    /// One made for a note after the check, which the rows end as they
    /// ended the check's: it keeps the ends it meets, and reports no error.
    Noted,
    /// One that asks what a function's body shows of the value a type
    /// predicate names (`Checker::flow_type_of_predicate`), as `Reference`
    /// but for what a test of its truth leaves (O-190, D-1209).
    Predicate,
    /// One as `Predicate`, of a member of that value, which no row ends
    /// (`Checker::flow_type_past_calls`).
    PredicateMember,
    /// One that asks what the reference was before the tests that narrowed it
    /// (`Checker::type_before_tests`), as `Reference` but for what each leaves
    /// (O-435); it is noted nowhere.
    BeforeTests,
    /// One that asks which values the reference may have, each assigned one of the
    /// type that tells it apart (`Checker::name_told`, O-26), as `Reference` but
    /// for that; it is noted nowhere. By its number, as each is given types of its
    /// own.
    Objects(u32),
}

/// A read whose walk met an end, with what a walk of it needs
/// (`Checker::settle_walk_notes`).
#[derive(Clone, Debug)]
pub(crate) struct WalkNote {
    /// What the walk narrowed: the read, or the pattern whose variable it
    /// reads (`Checker::note_pattern_walk`).
    reference: Node,
    declared_type: TypeId,
    initial_type: TypeId,
    flow_container: Node,
    flow_node: FlowNodeId,
    /// The type the check's walk gave it.
    evolved: TypeId,
    /// Whether an end was a loop (`EndKind::Loop`).
    grown: bool,
    call_ends: Option<(Node, Rc<[Node]>)>,
}

/// What the walks for the notes found (`Checker::settle_walk_notes`).
#[derive(Debug, Default)]
pub struct SettledWalks {
    /// The reads whose walk met a loop that TypeScript may type otherwise, in
    /// order.
    pub grown: Vec<Node>,
    /// TypeScript's type of each read that was noted.
    pub pinned: FxHashMap<Node, TypeId>,
}

/// What ended a narrowing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndKind {
    /// A call that may run the reading function again (O-132).
    OwnCall,
    /// A write of the variable in a `case`'s test (O-187).
    CaseTest,
    /// A `??` in a condition, which narrows nothing (O-128).
    Coalescing,
    /// A condition whose value may be its left operand's, though TypeScript
    /// narrows by the right one (O-205) or gives the left one no such way
    /// (O-206, O-210).
    LeftOperand,
    /// A test, in an assignment, of the value the assigned variable had
    /// before it (O-211).
    OldValue,
    /// A `case` of a `switch (true)` that did not run, whose value may be
    /// truthy and not `true` (O-212).
    CaseValue,
    /// A comparison with `true` or `false` that did not find it, of a value
    /// that may be another of the same truth (O-587).
    BooleanComparison,
    /// A test, by the left side of an `&&` or an `||`, of the value a variable
    /// had before the right side wrote it (O-588).
    LaterWrite,
    /// An `===`, or a `case`, with a value whose object may be of a type that
    /// TypeScript leaves out (O-253, O-585).
    EqualObjects,
    /// A test by `typeof` for the name of a primitive type, of a value that is
    /// a literal type of it or `void` (O-661).
    VoidTest,
    /// A loop whose later turn gives the variable a type that TypeScript's
    /// analysis leaves out (O-130).
    Loop,
}

/// An end a walk met: its node, and the members of the type at the walk's
/// place that came from it.
#[derive(Clone, Copy, Debug)]
pub struct WalkEnd {
    at: Node,
    kind: EndKind,
    reach: TypeId,
}

/// SUBMILLI INTERVENTION (O-132): the ends a walk met, in a loop too, whose
/// cached type carries them (`Checker::flow_loop_ends`): of which kinds,
/// which every one is counted in, and, of a walk for a note
/// (`WalkKind::Noted`) alone, the first `WALK_ENDS`; none in `pin` mode;
/// Go: checker/flow.go:FlowState
#[derive(Clone, Debug, Default)]
pub struct WalkEnds {
    own_call: bool,
    grown: bool,
    other: bool,
    kept: Vec<WalkEnd>,
    /// While the walk narrows by a branch's condition, how many ends were
    /// kept before those met on the way to it.
    before_test: Option<usize>,
}

impl WalkEnds {
    /// The walk narrows by a branch's condition, the ends met since it kept
    /// `before` on the way to it; none once it has.
    pub(crate) fn test_past(&mut self, before: Option<usize>) {
        self.before_test = before;
    }

    /// Whether the walk met none.
    pub(crate) fn is_empty(&self) -> bool {
        !(self.own_call || self.grown || self.other)
    }

    /// The walk keeps no end past the first `kept`.
    pub(super) fn keep_first(&mut self, kept: usize) {
        self.kept.truncate(kept);
    }

    /// How many are kept.
    pub(crate) fn kept(&self) -> usize {
        self.kept.len()
    }

    /// Counts an end of `kind`.
    fn count(&mut self, kind: EndKind) {
        match kind {
            EndKind::OwnCall => self.own_call = true,
            EndKind::Loop => self.grown = true,
            EndKind::CaseTest
            | EndKind::Coalescing
            | EndKind::LeftOperand
            | EndKind::OldValue
            | EndKind::CaseValue
            | EndKind::BooleanComparison
            | EndKind::LaterWrite
            | EndKind::EqualObjects
            | EndKind::VoidTest => self.other = true,
        }
    }

    /// Counts and keeps `end`, unless it was met alike before or
    /// `WALK_ENDS` are kept.
    fn keep(&mut self, end: WalkEnd) {
        self.count(end.kind);
        if self.kept.len() < WALK_ENDS
            && !self
                .kept
                .iter()
                .any(|met| met.at == end.at && met.kind == end.kind && met.reach == end.reach)
        {
            self.kept.push(end);
        }
    }

    /// Adds the ends `met` after its own.
    pub(crate) fn join(&mut self, met: &WalkEnds) {
        self.own_call |= met.own_call;
        self.grown |= met.grown;
        self.other |= met.other;
        for &end in &met.kept {
            self.keep(end);
        }
    }
}

impl<'a> FlowState<'a> {
    /// Whether the walk is one that no row ends.
    pub(crate) fn is_second(&self) -> bool {
        matches!(
            self.walk,
            WalkKind::Unended | WalkKind::Pinned | WalkKind::Kept | WalkKind::PredicateMember
        )
    }

    /// Whether the walk is one made for a note, after the check.
    pub(crate) fn is_for_a_note(&self) -> bool {
        matches!(
            self.walk,
            WalkKind::Pinned | WalkKind::Kept | WalkKind::Noted
        )
    }

    /// The walk meets an end of `kind` at `at`, which lets through `reach`;
    /// one that no row ends meets none.
    #[inline(never)]
    pub(crate) fn meet_end_at(&mut self, at: Node, kind: EndKind, reach: TypeId) {
        match self.walk {
            WalkKind::Reference | WalkKind::Predicate => self.ends.count(kind),
            // (Only a loop's end of the check's walk has no node.)
            WalkKind::Noted if at.is_some() => self.ends.keep(WalkEnd { at, kind, reach }),
            WalkKind::Noted => {}
            WalkKind::Unended
            | WalkKind::Pinned
            | WalkKind::Kept
            | WalkKind::PredicateMember
            | WalkKind::BeforeTests
            | WalkKind::Objects(_) => {}
        }
    }

    /// The walk enters a loop: the ends it meets there are noted apart from
    /// those it met before, until `join_loop_ends`.
    #[inline(never)]
    pub(crate) fn start_loop_ends(&mut self) {
        let before = std::mem::take(&mut self.ends);
        self.ends_before_loops.push(before);
    }

    /// The walk leaves the loop of the last `start_loop_ends`: the ends it
    /// met there follow those it met before.
    #[inline(never)]
    pub(crate) fn join_loop_ends(&mut self) {
        let before = self.ends_before_loops.pop().unwrap_or_default();
        let met = std::mem::replace(&mut self.ends, before);
        self.ends.join(&met);
    }
}

impl<'a> Checker<'a> {
    /// Whether the reset node `data` of a `switch`'s tests assigns the
    /// variable of the walk `f`, or an object of its path (row
    /// `case-test-assignment`): an end of the walk, met at the write. The
    /// walk no row ends passes it.
    #[inline(never)]
    pub(crate) fn meet_case_test_write(&mut self, f: &mut FlowState<'a>, data: &FlowNode) -> bool {
        if f.is_second() {
            return false;
        }
        let Some(at) = self.case_test_writes(f.reference, data) else {
            return false;
        };
        f.meet_end_at(at, EndKind::CaseTest, f.declared_type);
        true
    }

    /// `entry` takes the place of the shared node's entry at `stale`, which
    /// no longer holds, where that is still the node's (row
    /// `loop-incomplete-narrowing`), and is added otherwise. TypeScript
    /// keeps the type it had: the loop is an end where the new one is
    /// another.
    #[inline(never)]
    pub(crate) fn renew_shared_flow(
        &mut self,
        f: &mut FlowState<'a>,
        stale: usize,
        entry: SharedFlow,
    ) {
        let Some(old) = self
            .shared_flows
            .get_mut(stale)
            .filter(|old| old.flow == entry.flow)
        else {
            self.shared_flows.push(entry);
            return;
        };
        let kept = std::mem::replace(old, entry).flow_type.t;
        if kept != entry.flow_type.t {
            f.meet_end_at(Node::NIL, EndKind::Loop, entry.flow_type.t);
        }
    }

    /// The type of the loop at `at` in the walk `f`, whose analysis
    /// `analysis` found the union `result` of `types`: an end of the walk
    /// where TypeScript may keep another type for it (`outgrows_the_pin`).
    /// In the walk for a note, whose loops the pin's analysis types, the
    /// type is the check's, which its walk cached, and the loop is an end
    /// where that holds members the pin's lacks.
    #[inline(never)]
    pub(crate) fn meet_loops_end(
        &mut self,
        f: &mut FlowState<'a>,
        analysis: &LoopAnalysis,
        types: &[TypeId],
        at: Node,
        result: TypeId,
    ) -> TypeId {
        match f.walk {
            WalkKind::Reference
            | WalkKind::Predicate
            | WalkKind::BeforeTests
            | WalkKind::Objects(_) => {
                if self.outgrows_the_pin(analysis, types) {
                    f.meet_end_at(at, EndKind::Loop, result);
                }
                result
            }
            WalkKind::Unended | WalkKind::Pinned | WalkKind::Kept | WalkKind::PredicateMember => {
                result
            }
            WalkKind::Noted => {
                let key = FlowLoopKey {
                    walk: WalkKind::Reference,
                    ..analysis.key()
                };
                let Some(finished) = self.flow_loop_cache.get(&key).copied() else {
                    return result;
                };
                if finished.is_nil() || finished == result {
                    return result;
                }
                if let Some(reach) = self.members_beyond(finished, result) {
                    f.meet_end_at(at, EndKind::Loop, reach);
                }
                finished
            }
        }
    }

    /// The ends the walk `f`, one for a note, kept since it held `from` of
    /// them reach past a test that narrows the type `before` to `after`:
    /// each lets through the members of `after` it let through before.
    #[inline(never)]
    pub(crate) fn narrow_walk_ends(
        &mut self,
        f: &mut FlowState<'a>,
        from: usize,
        before: TypeId,
        after: TypeId,
    ) {
        if before == after {
            return;
        }
        for index in from..f.ends.kept.len() {
            let Some(end) = f.ends.kept.get(index).copied() else {
                return;
            };
            let reach = if end.reach == before {
                after
            } else {
                self.shared_members(after, end.reach)
            };
            if let Some(end) = f.ends.kept.get_mut(index) {
                end.reach = reach;
            }
        }
    }

    /// The walk `f` meets an end of `kind` at the test of `node`, which
    /// narrows its type `t` no more, though TypeScript narrows it by `node` itself, in
    /// the branch `assume_true`: what an end before it lets through reaches
    /// past it only where TypeScript's test keeps it, and the rest is this
    /// end's. A test that tells TypeScript nothing of the reference is no end.
    #[inline(never)]
    pub(crate) fn meet_test_end(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        (at, node): (Node, Node),
        assume_true: bool,
        kind: EndKind,
    ) {
        if f.walk == WalkKind::Noted {
            let met = f.ends.kept.len();
            let pinned = self.narrow_type(f, t, node, assume_true);
            // (An end within the test: TypeScript's test told more.)
            let told = pinned != t || f.ends.kept.len() > met;
            f.ends.kept.truncate(met);
            if !told {
                return;
            }
            if let Some(before) = f.ends.before_test
                && before < met
            {
                self.narrow_walk_ends(f, before, t, pinned);
            }
        }
        f.meet_end_at(at, kind, t);
    }

    /// The tests of row `void-value-test` (O-661) that the walk `f`, one for a
    /// note, kept since it held `from` ends let through what is in `t`, the
    /// type of a join that `void` comes to, alone: their primitive types are
    /// the literal ones there again.
    #[inline(never)]
    pub(super) fn end_void_tests(&mut self, f: &mut FlowState<'a>, from: usize, t: TypeId) {
        for index in from..f.ends.kept.len() {
            let Some(end) = f.ends.kept.get(index).copied() else {
                return;
            };
            if end.kind != EndKind::VoidTest {
                continue;
            }
            let reach = self.shared_members(t, end.reach);
            if let Some(end) = f.ends.kept.get_mut(index) {
                end.reach = reach;
            }
        }
    }

    /// The members of `t` that are members of `of`.
    fn shared_members(&mut self, t: TypeId, of: TypeId) -> TypeId {
        self.filter_type(t, &mut |c: &mut Checker, member| {
            c.is_type_subset_of(member, of)
        })
    }

    /// The members of `t` that are no members of `of`; `None` where there
    /// is none.
    fn members_beyond(&mut self, t: TypeId, of: TypeId) -> Option<TypeId> {
        let beyond = self.filter_type(t, &mut |c: &mut Checker, member| {
            !c.is_type_subset_of(member, of)
        });
        (!self.ty(beyond).flags.intersects(TypeFlags::NEVER)).then_some(beyond)
    }

    /// The type TypeScript gives the reference of `f` in the branch
    /// `assume_true` of the condition `node`, a `??` that narrows nothing
    /// in `submilli` mode (O-128), from the type `t` before it: TypeScript
    /// binds it as `||`, so each operand's test narrows in turn. `None` past
    /// `COALESCING_OPERANDS`.
    fn pins_coalescing_type(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        node: Node,
        assume_true: bool,
    ) -> Option<TypeId> {
        let ast = self.ast;
        // (The operands, from the last: each `??`'s left may be another.)
        let mut operands = Vec::new();
        let mut at = node;
        while is_coalescing(ast, at) {
            if operands.len() >= COALESCING_OPERANDS {
                return None;
            }
            operands.push(at.right(ast));
            at = skip_parentheses(ast, at.left(ast));
        }
        operands.push(at);
        let mut rest = t;
        let mut held = Vec::new();
        for &operand in operands.iter().rev() {
            // (A step of the walk each, as the pin's node of each is.)
            self.charge_loop_step(FlowFlags::CONDITION, 0);
            if assume_true {
                held.push(self.narrow_type(f, rest, operand, true));
            }
            rest = self.narrow_type(f, rest, operand, false);
        }
        Some(if assume_true {
            self.get_union_type(&held)
        } else {
            rest
        })
    }

    /// Whether the walk `f` goes past the condition node `data` with no
    /// step of its own: the condition is a `??`, which narrows nothing (row
    /// `coalesce-condition-narrowing`), an end of the walk. The check's walk
    /// asks nothing of it. A walk for a note does: where TypeScript's
    /// narrowing leaves members of the declared type out, the end lets those
    /// through, and the walk no row ends stops there and gets TypeScript's
    /// type (`pinned_condition_type`).
    #[inline(never)]
    pub(crate) fn passes_coalescing(&mut self, f: &mut FlowState<'a>, data: &FlowNode) -> bool {
        let node = data.node;
        if self.compiler_options.submilli_scope().is_none()
            || node.is_nil()
            || !is_coalescing(self.ast, node)
        {
            return false;
        }
        let declared = f.declared_type;
        if !f.is_for_a_note() {
            f.meet_end_at(node, EndKind::Coalescing, declared);
            return true;
        }
        let assume_true = data.flags.intersects(FlowFlags::TRUE_CONDITION);
        let Some(pinned) = self.pins_coalescing_type(f, declared, node, assume_true) else {
            return true;
        };
        let Some(reach) = self.members_beyond(declared, pinned) else {
            return true;
        };
        if f.is_second() {
            return false;
        }
        f.meet_end_at(node, EndKind::Coalescing, reach);
        true
    }

    /// The type of the walk `f` past the condition `node`, which narrows
    /// `flow_type` to itself, in its branch `assume_true`: that, or
    /// TypeScript's where the condition is a `??`, at which only the walk
    /// for a note that no row ends stops (`passes_coalescing`).
    #[inline(never)]
    pub(crate) fn pinned_condition_type(
        &mut self,
        f: &mut FlowState<'a>,
        flow_type: FlowType,
        node: Node,
        assume_true: bool,
    ) -> FlowType {
        if !(f.is_second() && f.is_for_a_note()) || node.is_nil() || !is_coalescing(self.ast, node)
        {
            return flow_type;
        }
        match self.pins_coalescing_type(f, flow_type.t, node, assume_true) {
            Some(pinned) => self.new_flow_type(pinned, flow_type.incomplete),
            None => flow_type,
        }
    }

    /// Keeps the read whose walk `f` from `flow_node` met an end, which
    /// typed it `evolved`, for its note (`settle_walk_notes`). Where a call
    /// ended the walk, a second one, which no row ends, reports the pin's
    /// error of a walk past its limit. A question asked within a loop's
    /// analysis is noted where its own statement asks it, and none within
    /// an analysis charged against `Counter::FlowLoopWork`.
    #[inline(never)]
    pub(crate) fn note_walk_ends(
        &mut self,
        f: &FlowState<'a>,
        flow_node: FlowNodeId,
        evolved: TypeId,
    ) {
        let note = WalkNote {
            reference: f.reference,
            declared_type: f.declared_type,
            initial_type: f.initial_type,
            flow_container: f.flow_container,
            flow_node,
            evolved,
            grown: f.ends.grown,
            call_ends: f.call_ends.clone(),
        };
        if f.ends.own_call {
            self.walk_again(&note, WalkKind::Unended);
        }
        if self.flow_loop_stack.is_empty() && !self.within_charged_analysis() {
            self.walk_notes.insert(f.reference, note);
        }
    }

    /// The walk of the pattern `pattern` typed the read `read` of a variable
    /// it binds: the ends it met are the read's to note (I-1258). None in
    /// `pin` mode, which keeps no note.
    pub(crate) fn note_pattern_walk(&mut self, pattern: Node, read: Node) {
        if let Some(note) = self.walk_notes.remove(&pattern) {
            self.walk_notes.insert(read, note);
        }
    }

    /// The type of what `note` keeps by the walk `walk`, one
    /// of those after the first, and the ends it kept.
    fn walk_again(&mut self, note: &WalkNote, walk: WalkKind) -> (TypeId, Vec<WalkEnd>) {
        // (The shared flows are back at the first walk's start.)
        let start = self.shared_flows.len();
        let mut f = FlowState {
            reference: note.reference,
            reference_kind: note.reference.kind(self.ast),
            declared_type: note.declared_type,
            initial_type: note.initial_type,
            flow_container: note.flow_container,
            shared_flow_start: i32::try_from(start).unwrap_or(i32::MAX),
            walk,
            ..FlowState::default()
        };
        if walk == WalkKind::Noted {
            f.call_ends = note.call_ends.clone();
        }
        let around = self.walk_as_the_pin(f.is_for_a_note());
        let pinned = self.take_pinned_loops(walk == WalkKind::Kept);
        // (Its steps weigh as the first walk's: `charge_loop_step`.)
        let outer = self.enter_walk(note.reference, note.declared_type);
        let t = self.get_type_at_flow_node(&mut f, note.flow_node).t;
        self.leave_walk(outer);
        self.take_pinned_loops(pinned);
        self.walk_as_the_pin(around);
        self.shared_flows.truncate(start);
        (t, f.ends.kept)
    }

    /// The type of `reference` at the flow node `flow` of the function
    /// `container`, of a value of the type `initial` at its start and
    /// `declared` where the flow writes it, by a walk that no row ends
    /// (`WalkKind::PredicateMember`): for the layer's rules of a written type
    /// predicate (O-43, O-138), which ask it after the check, and end it where
    /// a call or a write may change the member (`swap_left_out_tests`). It
    /// reads a test through more than TypeScript's
    /// ([`Checker::is_boolean_call`], `Checker::proves_members`). `None` where
    /// the walk meets the pin's limit.
    pub fn flow_type_past_calls(
        &mut self,
        reference: Node,
        (declared, initial): (TypeId, TypeId),
        container: Node,
        flow: FlowNodeId,
    ) -> Option<TypeId> {
        let proves_members = std::mem::replace(&mut self.proves_members, true);
        let t = self.flow_type_of_tests(reference, (declared, initial), container, flow);
        self.proves_members = proves_members;
        t
    }

    /// The type [`Checker::flow_type_past_calls`] gives, by a walk that reads
    /// each test as TypeScript's own does: for the lowering, which asks what
    /// the ways to a read leave of it (INT-117, D-1596).
    pub fn flow_type_of_tests(
        &mut self,
        reference: Node,
        (declared, initial): (TypeId, TypeId),
        container: Node,
        flow: FlowNodeId,
    ) -> Option<TypeId> {
        // (The shared flows are the walk's own, as `flow_walk`'s are.)
        let start = self.shared_flows.len();
        let mut f = FlowState {
            reference,
            reference_kind: reference.kind(self.ast),
            declared_type: declared,
            initial_type: initial,
            flow_container: container,
            shared_flow_start: i32::try_from(start).unwrap_or(i32::MAX),
            walk: WalkKind::PredicateMember,
            ..FlowState::default()
        };
        let disabled = std::mem::replace(&mut self.flow_analysis_disabled, false);
        let around = self.walk_as_the_pin(false);
        let outer = self.enter_walk(reference, declared);
        let t = self.get_type_at_flow_node(&mut f, flow).t;
        self.leave_walk(outer);
        self.walk_as_the_pin(around);
        self.shared_flows.truncate(start);
        let limited = std::mem::replace(&mut self.flow_analysis_disabled, disabled);
        (!limited).then(|| self.finalize_evolving_array_type(t))
    }

    /// Notes each read of the source files `files` whose walk met an end
    /// (`note_walk_ends`) and that TypeScript types otherwise, with the end
    /// that makes the difference (`Checker::refused_narrowings`): once the
    /// check is over, for the hints. TypeScript's type is that of a walk
    /// which no row ends and whose loops the pin's analysis types. A
    /// question the walks ask may meet the pin's limit of a walk: the
    /// function's flow analysis stays as the check left it, and the error
    /// is none of the program's, whose diagnostics are already taken. None
    /// where a limit stopped the check. Where a loop is met that TypeScript
    /// may type otherwise ([`SettledWalks::grown`]), it may type other reads
    /// of the function otherwise too, by the order in which its own check
    /// asks them ([`Checker::note_reads_by_order`]).
    pub fn settle_walk_notes(&mut self, files: &FxHashSet<Node>) -> SettledWalks {
        let ast = self.ast;
        let mut settled = SettledWalks::default();
        let mut notes: Vec<(Node, WalkNote)> = std::mem::take(&mut self.walk_notes)
            .into_iter()
            .filter(|&(read, _)| files.contains(&get_source_file_of_node(ast, read)))
            .collect();
        if notes.is_empty() || ast.budget().failure().is_some() {
            return settled;
        }
        notes.sort_unstable_by_key(|&(read, _)| read);
        self.start_note_work();
        for (read, note) in notes {
            self.begin_query();
            let disabled = std::mem::replace(&mut self.flow_analysis_disabled, false);
            let end = self.end_of_note(read, &note);
            self.flow_analysis_disabled = disabled;
            if self.note_work_spent() {
                break;
            }
            if let Some((end, pinned)) = end {
                self.refused_narrowings.entry(read).or_insert(end.cause());
                settled.pinned.insert(read, pinned);
            }
            if note.grown {
                settled.grown.push(read);
            }
        }
        self.end_note_work();
        settled
    }

    /// Notes each of `reads` that has no note and whose narrowed type holds a
    /// member that TypeScript's own check does not give it: a check of
    /// `files` (the program's, in the order they were checked) by a second
    /// checker whose loops are typed as the pin types them, in the order it
    /// asks (I-862). A read whose declared type the two checks give apart is
    /// no such one: the read that gave it that is. The second check has a
    /// budget of its own (`Budget::try_out`) and the allowance of the notes'
    /// walks (`Checker::start_note_work`: the pin's analysis of nested loops
    /// may be exponential, I-845), and where it meets either nothing is
    /// noted.
    pub fn note_reads_by_order(&mut self, reads: &[Node], files: &[Node]) {
        let program = self.program;
        let Some(typed) = self
            .ast
            .budget()
            .try_out(|| types_with_the_pins_loops(program, reads, files))
            .flatten()
        else {
            return;
        };
        let ours = self.texts_of_reads(reads);
        let mut grown: FxHashMap<(usize, usize), bool> = FxHashMap::default();
        for ((&read, ours_at), pinned_at) in reads.iter().zip(ours.reads).zip(typed.reads) {
            let (Some(ours_at), Some(pinned_at)) = (ours_at, pinned_at) else {
                continue;
            };
            let grown = *grown.entry((ours_at, pinned_at)).or_insert_with(|| {
                ours.texts
                    .get(ours_at)
                    .zip(typed.texts.get(pinned_at))
                    .is_some_and(|(ours, pinned)| {
                        ours.declared == pinned.declared && !ours.members.is_subset(&pinned.members)
                    })
            });
            if !grown {
                continue;
            }
            let around = enclosing_loop(self.ast, read);
            let at = if around.is_some() {
                around
            } else {
                loop_before(self.ast, read)
            };
            if at.is_some() {
                self.refused_narrowings
                    .entry(read)
                    .or_insert(RefusedNarrowing::LaterTurn { at });
            }
        }
    }

    /// The types the check gave each of `reads`, as text, each pair of
    /// types once.
    fn texts_of_reads(&mut self, reads: &[Node]) -> TypesRead {
        let mut found = TypesRead::default();
        let mut known: FxHashMap<(TypeId, TypeId), usize> = FxHashMap::default();
        for &read in reads {
            let types = self
                .typed_facts
                .expression(read)
                .and_then(|facts| Some((facts.ty, facts.symbol?)));
            // (It typed none, or found no declaration.)
            let Some((ty, symbol)) = types else {
                found.reads.push(None);
                continue;
            };
            let declared = self.get_type_of_symbol(symbol);
            let at = if let Some(&at) = known.get(&(declared, ty)) {
                at
            } else {
                let at = found.texts.len();
                found.texts.push(self.texts_of(declared, ty));
                known.insert((declared, ty), at);
                at
            };
            found.reads.push(Some(at));
        }
        found
    }

    /// The text of the declared type `declared` and of each member of the
    /// type `ty`.
    fn texts_of(&mut self, declared: TypeId, ty: TypeId) -> ReadTexts {
        let ty = self.get_regular_type_of_literal_type(ty);
        let members = if self.ty(ty).flags.intersects(TypeFlags::UNION) {
            self.ty(ty).types().to_vec()
        } else {
            vec![ty]
        };
        ReadTexts {
            declared: self.type_to_string_exported(declared),
            members: members
                .into_iter()
                .map(|member| self.type_to_string_exported(member))
                .collect(),
        }
    }

    /// The end that gives the read `read` of `note` its type where
    /// TypeScript gives another, if one does, and that other.
    fn end_of_note(&mut self, read: Node, note: &WalkNote) -> Option<(WalkEnd, TypeId)> {
        // (TypeScript's type of a loop is what the first question of it found:
        // in the walk's own order, or else in the check's.)
        let (mut pinned, _) = self.walk_again(note, WalkKind::Pinned);
        if pinned == note.evolved && note.grown {
            (pinned, _) = self.walk_again(note, WalkKind::Kept);
        }
        // (The error type is no type: the walk met its limit.)
        if pinned == note.evolved || pinned == self.error_type {
            return None;
        }
        // (A literal of the first pass may be a fresh one, no other type.)
        let evolved = self.get_regular_type_of_literal_type(note.evolved);
        let pinned = self.get_regular_type_of_literal_type(pinned);
        self.members_beyond(evolved, pinned)?;
        let (_, ends) = self.walk_again(note, WalkKind::Noted);
        if let Some(end) = self.end_beyond(&ends, note.evolved, pinned) {
            return Some((end, pinned));
        }
        // (A read in a loop, whose own question kept no finished type.)
        let at = enclosing_loop(self.ast, read);
        (note.grown && at.is_some())
            .then(|| self.members_beyond(note.evolved, pinned))
            .flatten()
            .map(|reach| {
                let kind = EndKind::Loop;
                (WalkEnd { at, kind, reach }, pinned)
            })
    }

    /// The end of `ends` that gives a read its type `evolved` where TypeScript gives
    /// `pinned`: the first that is no loop's and lets through a member
    /// `pinned` lacks, else the first loop that does; where no end's reach
    /// tells (a member that a loop's later pass found), the first that is
    /// no loop's, else the first loop where `evolved` holds more.
    fn end_beyond(&mut self, ends: &[WalkEnd], evolved: TypeId, pinned: TypeId) -> Option<WalkEnd> {
        let mut loops = None;
        for end in ends.iter().copied() {
            if self.is_type_subset_of(end.reach, pinned) {
                continue;
            }
            if end.kind != EndKind::Loop {
                return Some(end);
            }
            loops = loops.or(Some(end));
        }
        if loops.is_some() {
            return loops;
        }
        let other = ends.iter().copied().find(|end| end.kind != EndKind::Loop);
        if other.is_some() || self.members_beyond(evolved, pinned).is_none() {
            return other;
        }
        ends.first().copied()
    }
}

impl WalkEnd {
    /// The cause the hints note.
    fn cause(self) -> RefusedNarrowing {
        let at = self.at;
        match self.kind {
            EndKind::OwnCall => RefusedNarrowing::UndoneByCall { call: at },
            EndKind::CaseTest => RefusedNarrowing::CaseTestWrite { at },
            EndKind::Coalescing => RefusedNarrowing::CoalescingCondition { at },
            EndKind::LeftOperand => RefusedNarrowing::LeftOperandValue { at },
            EndKind::OldValue => RefusedNarrowing::OldValue { at },
            EndKind::CaseValue => RefusedNarrowing::CaseValue { at },
            EndKind::BooleanComparison => RefusedNarrowing::BooleanComparison { at },
            EndKind::LaterWrite => RefusedNarrowing::LaterWrite { at },
            EndKind::EqualObjects => RefusedNarrowing::EqualObjects { at },
            EndKind::VoidTest => RefusedNarrowing::VoidTest { at },
            EndKind::Loop => RefusedNarrowing::LaterTurn { at },
        }
    }
}

/// The types of a read as text: what two checkers have in common.
struct ReadTexts {
    /// The declared type of what it reads.
    declared: String,
    /// The members of its narrowed type.
    members: FxHashSet<String>,
}

/// The types a check gave some reads.
#[derive(Default)]
struct TypesRead {
    texts: Vec<ReadTexts>,
    /// By read, in order: its types' place in `texts`, where it has any.
    reads: Vec<Option<usize>>,
}

/// The types that a check of `files` gives `reads`, by a checker whose loops
/// are typed as the pin types them; none where it spent the notes'
/// allowance.
fn types_with_the_pins_loops(
    program: &Program,
    reads: &[Node],
    files: &[Node],
) -> Option<TypesRead> {
    let mut checker = Box::new(Checker::new(program, 0));
    checker.analyse_loops_as_the_pin();
    checker.start_note_work();
    for &file in files {
        checker.check_source_file(file, false);
        if checker.note_work_spent() {
            return None;
        }
    }
    checker.end_note_work();
    Some(checker.texts_of_reads(reads))
}

/// The last loop statement that ends before `node` in its function or its
/// file, nil where there is none: of the statements before each one around
/// it, the nearest first.
fn loop_before(ast: &Ast, node: Node) -> Node {
    let mut at = node;
    while at.is_some() && !is_function_like_kind(at.kind(ast)) {
        let holder = at.parent(ast);
        if holder.is_some()
            && matches!(
                holder.kind(ast),
                SyntaxKind::Block | SyntaxKind::SourceFile | SyntaxKind::ModuleBlock
            )
        {
            let mut found = Node::NIL;
            for statement in holder.statements(ast) {
                if statement == at {
                    break;
                }
                if is_iteration_statement(ast, statement, true) {
                    found = statement;
                }
            }
            if found.is_some() {
                return found;
            }
        }
        at = holder;
    }
    Node::NIL
}

/// The innermost loop statement around `node` in its function, nil where
/// there is none.
pub(super) fn enclosing_loop(ast: &Ast, node: Node) -> Node {
    let mut at = node;
    while at.is_some() && !is_function_like_kind(at.kind(ast)) {
        if is_iteration_statement(ast, at, false) {
            return at;
        }
        at = at.parent(ast);
    }
    Node::NIL
}

/// Whether `node` is a `??`.
fn is_coalescing(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::BinaryExpression
        && node.operator_token(ast).kind(ast) == SyntaxKind::QuestionQuestionToken
}
