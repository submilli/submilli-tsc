//! Which tests of a guard's body a write in it undoes (D-1269): a value is of
//! the predicate's type where the body returns only by what is tested past
//! the last write, on the way there, of a member the type names. So each
//! write ([`Act`]) has:
//!
//! - **a level** ([`Level`]): whether it writes a member of the type at all,
//!   may write anything (a call the search cannot follow), or writes a value
//!   that the type's member is not;
//! - **a place** ([`Writes::cuts`]): the flow node of the write, and each whose
//!   expression holds it (`if (typeof v.a === bump(v))`). A walk back from a
//!   `return` ends there, for what a write of its level undoes.
//!
//! What it undoes, by level: a test of a member (`members`), and a call of
//! `every` or of a written guard by which TypeScript narrows the value
//! itself ([`Rules::type_past_writes`]). TypeScript keeps those; a guard's is
//! kept past a call that only may write, as nothing shows that it does, and
//! past a write that cannot be of the value by its types: a member keeps the
//! type that its object is declared with, so what the value's declared type
//! already gives needs no test, and a value that it does not take is written
//! into another object ([`Rules::slots`]); an `every` is not kept past that
//! one, as a cast may hold the array at a wider type. Of several guards a
//! write undoes those whose own types name what it writes (`each_guard`).
//! What tells what the value is, whatever it holds (`typeof`, `instanceof`,
//! `Array.isArray`, a guard of a type that names no member), is undone by
//! none. A name of a condition tested before a write (`const ok = isA(v)`),
//! or of a member read before one, tells nothing past it.
//!
//! What it does not own: what writes (`writers`), and the walk (the
//! checker's `left_out_tests`).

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

mod again;
mod each_guard;
mod objects;

pub(super) use each_guard::Guards;

use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use super::members::{Flag, Tests, past_marks};
use super::writers::{Act, Doing, Effect, Key, PRIMITIVE, Value};
use super::{Rules, Subject};
use crate::ast::{Ast, is_access_expression, is_class_like, is_function_like, skip_parentheses};
use crate::prelude::{
    CaseWritesCovered, FlowFlags, FlowNodeId, LeftOutTests, Name, Node, SymbolFlags, SymbolId,
    SyntaxKind, TypeFlags, TypeId, call_node_antecedent, get_flow_node_of_node,
};

/// The parts of a predicate's type that writes are compared with: past them
/// it may name any member.
const PARTS: usize = 1 << 10;
/// The writes of one body that are told apart, and the flow nodes they end a
/// walk at: past them no test before any counts.
const WRITES: usize = 1 << 10;
const CUTS: usize = 1 << 12;

/// How far a write goes against the type of a predicate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Level {
    /// It writes no member the type names.
    #[default]
    None,
    /// It writes one, a value the type says it may be.
    Touches,
    /// It may write anything.
    May,
    /// It writes one, a value that is not of its type.
    Breaks,
}

/// How far the writes of one place go: for what is tested of the value itself,
/// and of its members. (What a call writes before it returns is before what it
/// tells of the value it is given; the member the value was read from may be
/// another by then.)
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Levels {
    value: Level,
    members: Level,
    /// Whether a write that is of the value may make it one of the predicate's
    /// type, where a test before found that it is none.
    fills: bool,
    /// Whether an element of an array may be moved or replaced, or be another's
    /// than it was: one that is added at the end moves none.
    moves: bool,
}

impl Levels {
    const fn both(level: Level) -> Self {
        Self {
            value: level,
            members: level,
            fills: matches!(level, Level::Breaks),
            moves: !matches!(level, Level::None),
        }
    }

    fn max(self, other: Self) -> Self {
        Self {
            value: self.value.max(other.value),
            members: self.members.max(other.members),
            fills: self.fills || other.fills,
            moves: self.moves || other.moves,
        }
    }

    fn is_none(self) -> bool {
        self == Self::default()
    }

    fn highest(self) -> Level {
        self.value.max(self.members)
    }
}

/// Where a type holds another.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// In the member of this name.
    Named(Name),
    /// In each element of an array.
    Element,
    /// In a member of whatever name.
    AnyName,
    /// In as many elements as a tuple has: the type of its `length`.
    Counted(TypeId),
}

/// A member that a predicate's type names.
#[derive(Clone, Copy)]
struct Slot {
    place: Place,
    /// The type of the predicate's, and whether the member may be missing.
    wanted: TypeId,
    may_lack: bool,
    /// Whether it is an element of a tuple, whose length says how many there
    /// are ([`Place::Counted`]).
    is_counted: bool,
    /// What the value's declared type gives it, where that is told.
    declared: Option<TypeId>,
    declared_may_lack: bool,
}

/// The members a type names, its own and those of its parts.
#[derive(Default)]
struct Slots {
    held: Vec<Slot>,
    /// Whether it has an array.
    arrays: bool,
    /// Whether it may name members that are not told (a type parameter), and
    /// that no test shows either.
    open: bool,
    /// Whether it has more than [`PARTS`].
    over: bool,
    /// The members compared that are not paid for yet.
    unpaid: usize,
    /// The declared type whose parts are compared, where it is a union.
    union: Option<TypeId>,
    /// The members of each type compared that are one value ([`Rules::kinds_of`]).
    kinds: FxHashMap<TypeId, Rc<[(Name, TypeId)]>>,
    /// The types of which a member that tells them from others is held, with it.
    told_apart: FxHashSet<(TypeId, Name)>,
    /// The types with the member by which every value of theirs is told from one
    /// of another of the union's, where that is held.
    told_by: FxHashSet<(TypeId, Name)>,
}

impl Slots {
    /// Whether no value that is none of the type is one with more elements in
    /// an array of it: a member that is missing is none's reason, nor how many
    /// there are.
    fn only_grows(&self, ast: &Ast) -> bool {
        !self.open
            && !self.over
            && self.held.iter().all(|slot| match slot.place {
                Place::Counted(_) => false,
                Place::Element => !slot.is_counted,
                Place::AnyName => true,
                Place::Named(name) => {
                    let name = ast.names.text(&name);
                    name != "length" && !is_index(name)
                }
            })
    }
}

/// What the writes of a body are asked about.
#[derive(Clone, Default)]
pub(super) struct Around {
    /// The name of the value, `NIL` for `this`; none where the body has none.
    pub(super) value: Option<SymbolId>,
    /// The name whose outcome is asked about where the body ends.
    pub(super) flag: Option<Flag>,
    /// The one exit that is asked about, where it is not every one.
    pub(super) ways: Option<Rc<Ways>>,
}

/// An exit of a body, with the ways there that a value may take.
pub(super) struct Ways {
    /// The flow node before it, and the returned expression, if any.
    pub(super) flow: FlowNodeId,
    pub(super) value: Option<Node>,
    /// The flow nodes that no value comes to.
    pub(super) ruled_out: FxHashSet<FlowNodeId>,
}

/// The members that a write is compared with: those the type names, and those
/// that the value's declared type leaves open.
struct Compared<'t> {
    named: &'t Slots,
    open: &'t Slots,
    /// Those that the value's declared type names itself, where one of the
    /// writes is of the value through a cast.
    own: Option<&'t Slots>,
    /// The name of the value.
    value: Option<SymbolId>,
}

/// A write of the body.
#[derive(Clone, Copy)]
struct Write {
    levels: Levels,
    /// As a message names it.
    node: Node,
    /// Where it is done ([`Act::at`]).
    at: Node,
    /// Whether the call at `at` does it before it returns, so that what it
    /// tells of its argument holds past it.
    before_result: bool,
    /// The flow node before it, where it has none of its own.
    from: Option<FlowNodeId>,
    /// Whether it may make the value one of the type, for all that is known of
    /// the object that it writes.
    may_fill: bool,
    /// Whether it may be of a member of the type's by what that is declared
    /// with ([`Rules::may_be_held`]).
    may_be_held: bool,
    doing: Doing,
    /// [`Act::through_cast`].
    through_cast: bool,
}

/// What the writes of a body undo, for the predicate of one type.
#[derive(Default)]
pub(super) struct Writes {
    writes: Vec<Write>,
    /// The flow nodes at which a write ends a walk.
    cuts: FxHashMap<FlowNodeId, Levels>,
    /// The flow nodes a proof makes, of the operands of a returned condition:
    /// the one before each, and its level.
    made: FxHashMap<FlowNodeId, (FlowNodeId, Level)>,
    /// The declarations of the names given a value before a write.
    names: FxHashMap<Node, Levels>,
    /// The level of a write of no place, which is before every `return`.
    everywhere: Levels,
    /// The least level that counts: another while a reason is searched.
    ignored: bool,
    /// The calls of guards of a type that names a member, and of `every`.
    guards: FxHashSet<Node>,
    everies: FxHashSet<Node>,
    /// The calls of `every` in the values of names given before a write.
    stale_everies: FxHashSet<Node>,
    /// Whether an `every` is called where the body's reads are not followed.
    enclosed: bool,
    /// The members that it deletes.
    removed: Vec<Key>,
    /// The members assigned whose object is another by then: it is read before
    /// what replaces it, in the value given ([`Rules::note_late`]).
    late: FxHashSet<Node>,
    /// The types at the cuts, by the walk that asks: whether it is of the
    /// members' proof, the value's type at its writes and at the start.
    types: FxHashMap<(Asking, Node, TypeId, TypeId, FlowNodeId), TypeId>,
}

/// What a type at a write is asked for.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Asking {
    /// By what tells of the value whatever it holds.
    Apart,
    /// By all but the calls of `every`.
    ButEveries,
    /// As `Apart`, for the proof by its members.
    Members,
}

impl Writes {
    /// Whether a write of `level` counts for what `floor` and more undo.
    fn counts(&self, level: Level, floor: Level) -> bool {
        !self.ignored && level >= floor
    }

    /// Whether a walk that goes back from past `flow` ends there for what
    /// writes of `floor` and more undo.
    pub(super) fn cuts(&self, flow: FlowNodeId, floor: Level) -> bool {
        let made = self.made.get(&flow).map(|&(_, level)| level);
        self.cuts
            .get(&flow)
            .map(|levels| levels.members)
            .max(made)
            .is_some_and(|level| self.counts(level, floor))
    }

    /// Whether an element may be moved at `flow`, whose own writes are asked.
    pub(super) fn moves(&self, flow: FlowNodeId) -> bool {
        let is_made = self
            .made
            .get(&flow)
            .is_some_and(|&(_, level)| self.counts(level, Level::Touches));
        !self.ignored && self.cuts.get(&flow).is_some_and(|levels| levels.moves) || is_made
    }

    /// Notes that the name `declaration` declares has a value that is from before
    /// a write of `level`.
    pub(super) fn note_stale(&mut self, declaration: Node, level: Level) {
        if level != Level::None {
            let known = self.names.entry(declaration).or_default();
            known.members = known.members.max(level);
        }
    }

    /// Whether what is tested anywhere in the body is undone by `floor` and
    /// more.
    pub(super) fn undoes_all(&self, floor: Level) -> bool {
        self.counts(self.everywhere.members, floor)
    }

    /// Whether the name `declaration` declares has the value it was given
    /// before a write of `floor` or more.
    pub(super) fn is_stale(&self, declaration: Node, floor: Level) -> bool {
        self.names
            .get(&declaration)
            .is_some_and(|levels| self.counts(levels.members, floor))
    }

    /// Whether the assignment to `target` may be of an object that the value no
    /// longer holds.
    pub(super) fn is_late(&self, target: Node) -> bool {
        self.late.contains(&target)
    }

    fn note_removed(&mut self, effect: Effect) {
        if effect.value == Value::Removed && !self.removed.contains(&effect.key) {
            self.removed.push(effect.key);
        }
    }

    /// Whether a member of the name `name` may be deleted.
    pub(super) fn removes(&self, name: Name) -> bool {
        !self.ignored
            && self
                .removed
                .iter()
                .any(|&key| matches!(key, Key::Any | Key::Element) || key == Key::Named(name))
    }

    /// The type of `read` right past the write at `at`, if it is known.
    pub(super) fn type_at(
        &self,
        asking: Asking,
        read: Node,
        (declared, initial): (TypeId, TypeId),
        at: FlowNodeId,
    ) -> Option<TypeId> {
        self.types
            .get(&(asking, read, declared, initial, at))
            .copied()
    }

    /// Notes [`Self::type_at`].
    pub(super) fn note_type(
        &mut self,
        asking: Asking,
        read: Node,
        (declared, initial): (TypeId, TypeId),
        at: FlowNodeId,
        ty: TypeId,
    ) {
        self.types.insert((asking, read, declared, initial, at), ty);
    }

    /// The writes by which tests are undone, in source order.
    pub(super) fn writers(&self) -> Vec<Node> {
        let mut writers: Vec<Node> = self
            .writes
            .iter()
            .filter(|write| write.levels.highest() >= Level::May)
            .map(|write| write.node)
            .collect();
        writers.sort_unstable();
        writers
    }

    /// Whether a write that may be of a member of the type's counts for what
    /// `floor` and more undo.
    pub(super) fn cuts_any(&self, floor: Level) -> bool {
        let is_cut = self
            .cuts
            .values()
            .any(|levels| self.counts(levels.members, floor));
        is_cut
            && (self.counts(self.everywhere.members, floor)
                || self
                    .writes
                    .iter()
                    .any(|write| write.may_be_held && self.counts(write.levels.members, floor)))
            || self
                .made
                .values()
                .any(|&(_, level)| self.counts(level, floor))
    }

    /// Whether every call that narrows the value itself counts where the body
    /// returns.
    pub(super) fn undoes_nothing(&self) -> bool {
        !self.enclosed && (self.ignored || self.writes.is_empty())
    }

    /// Whether no write counts now.
    pub(super) const fn is_ignored(&self) -> bool {
        self.ignored
    }

    /// Whether no write may make the value one of the predicate's type.
    pub(super) fn never_fills(&self) -> bool {
        !self.everywhere.fills && self.writes.iter().all(|write| !write.may_fill)
    }

    /// Whether a write that counts is between the places `from` and `to` of the
    /// text.
    pub(super) fn writes_between(&self, ast: &Ast, from: i32, to: i32) -> bool {
        self.writes
            .iter()
            .any(|write| write.at.pos(ast) >= from && write.at.end(ast) <= to)
    }

    /// The flow nodes of the writes, in order.
    pub(super) fn places(&self) -> Vec<FlowNodeId> {
        let mut places: Vec<FlowNodeId> = self.cuts.keys().copied().collect();
        places.sort_unstable();
        places
    }

    /// Counts no write (`ignored`), or every one again.
    pub(super) fn ignore(&mut self, ignored: bool) {
        self.ignored = ignored;
    }
}

/// Whether the member's name `name` is an element's.
fn is_index(name: &str) -> bool {
    name.parse::<u32>().is_ok()
}

impl Rules<'_, '_, '_> {
    /// What the writes of the body of `function` undo of a proof that a value
    /// declared with the type `declared` is of the type `ty`; `tests` are its
    /// calls that narrow the value.
    pub(super) fn writes_in(
        &mut self,
        function: Node,
        (declared, ty): (TypeId, TypeId),
        tests: &Tests,
    ) -> Writes {
        let mut undone = Writes {
            guards: tests.guards.iter().map(|&(call, _)| call).collect(),
            everies: tests.everies.iter().map(|&(call, _)| call).collect(),
            enclosed: tests.enclosed.is_some(),
            ..Writes::default()
        };
        let acts = self.acts_of(function);
        if acts.is_empty() {
            return undone;
        }
        let named = self.slots(None, ty);
        let open = self.slots(Some(declared), ty);
        let is_recast = acts.iter().any(|act| {
            self.writes_of(act.doing, act.through_cast)
                .unwrap_or_default()
                .iter()
                .any(|effect| effect.is_cast_of(tests.around.value))
        });
        let own = is_recast.then(|| self.slots(None, declared));
        let compared = Compared {
            named: &named,
            open: &open,
            own: own.as_ref(),
            value: tests.around.value,
        };
        let mut leaves = FxHashMap::default();
        let mut apart = FxHashMap::default();
        let mut levels_known = Vec::with_capacity(acts.len());
        for act in acts.iter() {
            levels_known.push(self.levels_of_act(act, &compared));
        }
        self.leave_written_again(&acts, &mut levels_known, (tests.around.value, ty));
        self.note_late(&mut undone, &acts, &mut levels_known);
        for (act, &(levels, may_fill)) in acts.iter().zip(&levels_known) {
            if levels.is_none() {
                continue;
            }
            for effect in self
                .writes_of(act.doing, act.through_cast)
                .unwrap_or_default()
            {
                undone.note_removed(effect);
            }
            let may_be_held = self.may_be_held(act, &named, &mut apart);
            let from = act.at.and_then(|at| self.flow_before(at));
            match act.at {
                Some(at)
                    if undone.writes.len() < WRITES
                        && from != Some(FlowNodeId::NIL)
                        && !self.is_past_a_jump(at, function, &mut leaves) =>
                {
                    undone.writes.push(Write {
                        levels,
                        node: act.node,
                        at,
                        before_result: !act.given
                            && matches!(at.kind(self.ast), SyntaxKind::CallExpression)
                            && !self.is_unproved_guard(act),
                        from,
                        may_fill,
                        may_be_held,
                        doing: act.doing,
                        through_cast: act.through_cast,
                    });
                }
                _ => {
                    undone.everywhere = undone.everywhere.max(levels);
                    undone.writes.push(Write {
                        levels,
                        node: act.node,
                        at: act.node,
                        before_result: false,
                        from: None,
                        may_fill,
                        may_be_held,
                        doing: act.doing,
                        through_cast: act.through_cast,
                    });
                }
            }
            if undone.writes.len() > WRITES {
                undone.everywhere = Levels::both(Level::Breaks);
                return undone;
            }
        }
        if !undone.writes.is_empty() {
            self.place(&mut undone, function, &tests.around);
        }
        undone
    }

    /// Whether `at` is in a `finally` that runs past a `return`, a `break` or
    /// a `continue` of its `try`: the flow that leaves by one does not pass
    /// the `finally`. `known` are the `try`s that were asked about.
    pub(super) fn is_past_a_jump(
        &self,
        at: Node,
        function: Node,
        known: &mut FxHashMap<Node, bool>,
    ) -> bool {
        let ast = self.ast;
        let mut within = at;
        while within.is_some() && within != function {
            let parent = within.parent(ast);
            // (What is in no function is within none.)
            if parent.is_nil() {
                return false;
            }
            if parent.kind(ast) == SyntaxKind::TryStatement
                && parent.finally_block(ast) == within
                && *known.entry(parent).or_insert_with(|| {
                    self.jumps(parent.try_block(ast)) || self.jumps(parent.catch_clause(ast))
                })
            {
                return true;
            }
            within = parent;
        }
        false
    }

    /// Whether `block` has a `return`, a `break` or a `continue`.
    pub(super) fn jumps(&self, block: Node) -> bool {
        let ast = self.ast;
        let mut stack = vec![block];
        while let Some(node) = stack.pop() {
            if node.is_nil() || is_function_like(ast, node) {
                continue;
            }
            if matches!(
                node.kind(ast),
                SyntaxKind::ReturnStatement
                    | SyntaxKind::BreakStatement
                    | SyntaxKind::ContinueStatement
            ) {
                return true;
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        false
    }

    /// Whether `act` runs a function whose predicate is not written: this
    /// rule holds none to what it says past what it writes.
    fn is_unproved_guard(&self, act: &Act) -> bool {
        let ast = self.ast;
        let Doing::Runs(function) = act.doing else {
            return false;
        };
        let symbol = function.symbol(ast);
        let is_written = |function: &Node| {
            let result = function.type_(ast);
            result.is_some() && result.kind(ast) == SyntaxKind::TypePredicate
        };
        !is_class_like(ast, function)
            && !is_written(&function)
            // (An overload's, of one that has several.)
            && (symbol == SymbolId::NIL
                || !self.checker.sym(symbol).declarations.iter().any(is_written))
    }

    /// How far `act` goes against a type of the members `compared`, and whether
    /// it may make the value one of the type for all that is known of what it
    /// writes ([`Write::may_fill`]).
    fn levels_of_act(&mut self, act: &Act, compared: &Compared<'_>) -> (Levels, bool) {
        let Compared { named, open, .. } = *compared;
        let (members, _) = self.level_of(act, compared, false);
        let (value, fills) = self.level_of(act, compared, true);
        // (An array that is none of the type is none with more elements.)
        let adds = self.only_adds(act);
        let never_fills = adds && named.only_grows(self.ast);
        let levels = Levels {
            value,
            members,
            fills: fills && !never_fills,
            moves: members != Level::None && !(adds && members == Level::Touches),
        };
        let may_fill = !never_fills
            && (fills
                || matches!(value, Level::Touches | Level::May)
                || (act.of.is_none() || act.of != compared.value) && self.may_fill(act, named));
        (levels, may_fill)
    }

    /// What `doing` writes, each through a cast where the call `through_cast`
    /// gives it a value so; none where it may write anything.
    pub(super) fn writes_of(&mut self, doing: Doing, through_cast: bool) -> Option<Vec<Effect>> {
        match doing {
            Doing::Unknown => None,
            Doing::Writes(effect) => Some(vec![effect]),
            Doing::Runs(function) => {
                let effects = self.effects_of(function);
                let writes = effects.writes.iter().map(|&effect| Effect {
                    through_cast: effect.through_cast || through_cast,
                    ..effect
                });
                (!effects.unknown).then(|| writes.collect())
            }
        }
    }

    /// How far `act` goes against a type of the members `compared`: for what is
    /// tested of the value itself (`of_value`), or of a member. And whether it may
    /// make the value one of the type ([`Levels::fills`]).
    fn level_of(&mut self, act: &Act, compared: &Compared<'_>, of_value: bool) -> (Level, bool) {
        let Some(writes) = self.writes_of(act.doing, act.through_cast) else {
            return (Level::May, false);
        };
        let mut level = Level::None;
        let mut fills = false;
        for effect in writes {
            let (at, also) = self.level_of_write(effect, compared, of_value);
            level = level.max(at);
            fills |= also;
        }
        // (What a function given to `every` moves in the array may never be
        // given to it.)
        if act.given && compared.named.arrays && level == Level::Touches && !self.only_adds(act) {
            return (Level::May, fills);
        }
        (level, fills)
    }

    /// Whether all that `act` writes are elements at the end of an array.
    fn only_adds(&mut self, act: &Act) -> bool {
        self.writes_of(act.doing, act.through_cast)
            .is_some_and(|writes| writes.iter().all(|effect| effect.adds))
    }

    /// Whether `act` may give a value a member that is of the type of its own of
    /// `named`, whatever the declared types say of the object written: a cast
    /// that is not followed may say another (`set(v as Other)`).
    fn may_fill(&mut self, act: &Act, named: &Slots) -> bool {
        let Some(effects) = self.writes_of(act.doing, act.through_cast) else {
            return true;
        };
        effects.into_iter().any(|effect| {
            let (level, fills) = self.level_against(effect, named, true);
            fills || matches!(level, Level::Touches | Level::May)
        })
    }

    fn level_of_write(
        &mut self,
        effect: Effect,
        compared: &Compared<'_>,
        of_value: bool,
    ) -> (Level, bool) {
        // (Through a cast, the value itself may be given what its declared type
        // does not take: this tells nothing of its members then.)
        let is_kept = !of_value
            || !effect.is_cast_of(compared.value)
            || compared
                .own
                .is_some_and(|own| self.level_against(effect, own, false).0 != Level::Breaks);
        // (Past the parts compared, no declared type gives any.)
        let slots = if of_value && is_kept && !compared.open.over {
            compared.open
        } else {
            compared.named
        };
        self.level_against(effect, slots, of_value)
    }

    /// How far `effect` goes against the members `slots`.
    fn level_against(&mut self, effect: Effect, slots: &Slots, of_value: bool) -> (Level, bool) {
        if slots.over {
            return (Level::Breaks, true);
        }
        let mut level = if slots.open {
            Level::Touches
        } else {
            Level::None
        };
        // (Elements are read where they were not.)
        if slots.arrays && self.moves_elements(effect.key) {
            level = Level::Touches;
        }
        let mut fills = false;
        for slot in &slots.held {
            let (at, also) = self.level_at(effect, *slot, of_value);
            level = level.max(at);
            fills |= also;
        }
        (level, fills)
    }

    /// Whether a write of `key` may change how many elements an array has, or
    /// their order.
    fn moves_elements(&self, key: Key) -> bool {
        match key {
            Key::Named(name) => {
                let text = self.ast.names.text(&name);
                text == "length" || is_index(text)
            }
            Key::Element | Key::Any => true,
        }
    }

    /// How far `effect` goes against the one member `slot`, and whether it may
    /// give it a value of its type.
    fn level_at(&mut self, effect: Effect, slot: Slot, of_value: bool) -> (Level, bool) {
        let ast = self.ast;
        let is_moved = self.moves_elements(effect.key);
        // (The elements that are left may be all of the type, or as many as
        // it has.)
        if let Some(held) = effect.cut
            && matches!(slot.place, Place::Element | Place::Counted(_))
        {
            let is_other = !self.is_told_later(held)
                && !self.is_told_later(slot.wanted)
                && !self.checker.are_types_comparable(held, slot.wanted)
                // (An array of such elements alone was one before.)
                || slot.place == Place::Element
                    && !effect.through_cast
                    && effect.cast_from.is_none()
                    && self.is_known_of(held, slot.wanted);
            return match slot.place {
                // (No tuple is as long as is written: `errors.length = 0`.)
                Place::Counted(length) => {
                    let is_as_long = match effect.value {
                        Value::Told(written) => {
                            self.is_told_later(written)
                                || self.checker.are_types_comparable(written, length)
                        }
                        Value::Moved | Value::Removed | Value::Unknown => true,
                    };
                    (Level::Breaks, !is_other && is_as_long)
                }
                _ => (Level::Touches, !is_other && !slot.is_counted),
            };
        }
        let is_length =
            matches!(slot.place, Place::Named(name) if ast.names.text(&name) == "length");
        // (An element that is written may be one more.)
        let is_cut = matches!(effect.key, Key::Named(name) if ast.names.text(&name) == "length")
            && matches!(slot.place, Place::Named(name) if is_index(ast.names.text(&name)));
        let counts = is_moved
            && (matches!(slot.place, Place::Counted(_))
                || is_length
                    && !matches!(effect.key, Key::Named(name) if slot.place == Place::Named(name)));
        let is_met = counts
            || is_cut
            || match (effect.key, slot.place) {
                (_, Place::Counted(_)) => false,
                (Key::Any, _) => true,
                (Key::Named(name), Place::Named(named)) => name == named,
                (Key::Named(_), Place::AnyName)
                | (Key::Element, Place::Element | Place::AnyName) => true,
                (Key::Named(name), Place::Element) => is_index(ast.names.text(&name)),
                (Key::Element, Place::Named(named)) => is_index(ast.names.text(&named)),
            };
        if !is_met {
            return (Level::None, false);
        }
        let value = match effect.value {
            _ if is_length && counts => Value::Told(self.checker.number_type),
            // (Fewer elements than there were.)
            _ if is_cut => Value::Moved,
            value => value,
        };
        let is_kept = !matches!(slot.place, Place::Counted(_))
            && match value {
                Value::Told(value) => self.is_known_of(value, slot.wanted),
                Value::Moved => matches!(slot.place, Place::Element | Place::AnyName),
                Value::Removed => {
                    slot.may_lack
                        || slot.place == Place::AnyName
                        || slot.place == Place::Element
                            && self.is_known_of(self.checker.undefined_type, slot.wanted)
                }
                Value::Unknown => self.says_all(slot.wanted),
            };
        if !of_value {
            let level = if is_kept {
                Level::Touches
            } else {
                Level::Breaks
            };
            return (level, true);
        }
        // (Its declared type takes no such value: the object is another, or is
        // held at a wider type through a cast, which an `every` is not kept
        // past.)
        if let Some(declared) = slot.declared
            && !effect.through_cast
        {
            let is_taken = match value {
                Value::Told(value) => {
                    self.is_told_later(value)
                        || self.is_told_later(declared)
                        || self.is_known_of(value, declared)
                }
                Value::Removed => slot.declared_may_lack,
                Value::Moved | Value::Unknown => true,
            };
            if !is_taken {
                return (Level::May, false);
            }
        }
        // (No object has a member of both types, but where it has none.)
        if let Some(target) = effect.target.filter(|_| !is_cut && !(is_length && counts))
            && !self.is_told_later(target)
            && !self.is_told_later(slot.wanted)
            && !self.checker.are_types_comparable(target, slot.wanted)
            && !self.may_share_enum_value(target, slot.wanted)
        {
            return match slot.place {
                Place::Named(_) if !slot.may_lack => (Level::None, false),
                _ if is_kept => (Level::Touches, false),
                _ => (Level::May, false),
            };
        }
        if is_kept {
            return (Level::Touches, true);
        }
        let fills = match value {
            Value::Told(value) => {
                self.is_told_later(value) || self.checker.are_types_comparable(value, slot.wanted)
            }
            Value::Removed => slot.may_lack,
            Value::Moved | Value::Unknown => true,
        };
        (Level::Breaks, fills)
    }

    /// Whether a value of the type `value` is surely of the type `wanted`.
    fn is_known_of(&mut self, value: TypeId, wanted: TypeId) -> bool {
        self.says_all(wanted)
            || !self.checker.ty(value).flags.intersects(TypeFlags::ANY)
                && self.checker.is_read_as_in_profile(value, wanted)
    }

    /// Whether `ty` is `unknown` or `any`.
    fn says_all(&self, ty: TypeId) -> bool {
        self.checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::ANY_OR_UNKNOWN)
    }

    /// Whether what `ty` is, is told by a caller or not at all.
    pub(super) fn is_told_later(&mut self, ty: TypeId) -> bool {
        self.says_all(ty) || self.checker.could_contain_type_variables(ty)
    }

    /// Whether a value of the type `ty` is one whatever is written into it:
    /// the type names no member.
    pub(super) fn names_no_member(&mut self, ty: TypeId) -> bool {
        let slots = self.slots(None, ty);
        !slots.open && !slots.over && slots.held.is_empty()
    }

    /// The members that `ty` names, its own and its parts'. (A class's
    /// instance, or a value of an interface of the prelude's, is one whatever
    /// is written into it.) Of a value declared with the type `declared`, only
    /// those that this does not give already: none of a type that is `ty`'s
    /// (`User` of a `User | Bot`), whose objects keep it whatever is written
    /// (O-20, O-21), and none of one that has no value in common with it (`Bot`).
    fn slots(&mut self, declared: Option<TypeId>, ty: TypeId) -> Slots {
        const PARTED: TypeFlags = TypeFlags::OBJECT
            .union(TypeFlags::UNION_OR_INTERSECTION)
            .union(TypeFlags::INSTANTIABLE);
        let mut slots = Slots::default();
        let mut met: FxHashSet<(Option<TypeId>, TypeId)> = FxHashSet::default();
        let mut stack = vec![(declared, ty)];
        while let Some((declared, ty)) = stack.pop() {
            let declared = declared.filter(|&declared| !self.says_all(declared));
            // (A primitive names none.)
            if !self.checker.ty(ty).flags.intersects(PARTED) || !met.insert((declared, ty)) {
                continue;
            }
            if met.len() > PARTS || !self.pay(usize::from(met.len() % 16 == 0)) {
                slots.over = true;
                break;
            }
            let Some(declared) = declared else {
                self.slots_of(&mut slots, None, &FxHashSet::default(), ty, &mut stack);
                continue;
            };
            let all = self.parts_of(declared, TypeFlags::UNION);
            // (Kept, as each part of each type asks for them.)
            let mut named: FxHashSet<Name> = FxHashSet::default();
            if all.len() > 1 {
                for &part in &all {
                    for property in self.checker.get_properties_of_type(part).to_vec() {
                        named.insert(self.checker.sym(property).name);
                    }
                }
            }
            slots.union = (all.len() > 1).then_some(declared);
            slots.told_apart.clear();
            slots.told_by.clear();
            for &part in &all {
                if self.checker.is_read_as_in_profile(part, ty) {
                    continue;
                }
                if all.len() > 1 {
                    // (None is one of the type but by a write of the member that
                    // says so.)
                    let is_told = self.hold_kinds(&mut slots, (declared, part), ty);
                    if !self.pay_for(&mut slots) {
                        return slots;
                    }
                    if is_told {
                        continue;
                    }
                    if !self.is_told_later(part)
                        && !self.is_told_later(ty)
                        && !self.checker.are_types_comparable(part, ty)
                    {
                        self.hold_each_kind(&mut slots, (declared, part), ty);
                        continue;
                    }
                }
                self.slots_of(&mut slots, Some(part), &named, ty, &mut stack);
                if slots.over {
                    return slots;
                }
            }
        }
        slots
    }

    /// The members that `ty` names, of a value of the type `declared`, one of
    /// a union whose types name the members `named`, and to `stack` what they
    /// hold.
    fn slots_of(
        &mut self,
        slots: &mut Slots,
        declared: Option<TypeId>,
        named: &FxHashSet<Name>,
        ty: TypeId,
        stack: &mut Vec<(Option<TypeId>, TypeId)>,
    ) {
        let ast = self.ast;
        let mut parts = vec![ty];
        while let Some(ty) = parts.pop() {
            let flags = self.checker.ty(ty).flags;
            if flags.intersects(TypeFlags::UNION | TypeFlags::INTERSECTION) {
                let is_union = flags.intersects(TypeFlags::UNION);
                for part in self.parts_of(ty, TypeFlags::UNION | TypeFlags::INTERSECTION) {
                    // (A value of another kind is none of the part, but by a
                    // write of the member that says so.)
                    if is_union
                        && let Some(declared) = declared
                        && let Some(union) = slots.union
                        && let Some((name, kind)) = self.kind_told(slots, declared, part)
                    {
                        if slots.told_apart.insert((part, name)) {
                            self.hold_kind(slots, union, part, name, kind);
                        }
                        continue;
                    }
                    parts.push(part);
                }
                if !self.pay_for(slots) {
                    return;
                }
                continue;
            }
            if flags.intersects(TypeFlags::INSTANTIABLE) {
                slots.open |= !flags.intersects(TypeFlags::STRING_LIKE);
                continue;
            }
            if !flags.intersects(TypeFlags::OBJECT) {
                continue;
            }
            if self.checker.is_array_or_tuple_type(ty) {
                slots.arrays = true;
                let elements = self.checker.type_arguments_of(ty).to_vec();
                let given = declared.and_then(|declared| self.elements_of(declared));
                if !self.checker.is_array_type(ty) {
                    let length = ast.names.intern("length");
                    let length = self.checker.get_property_of_type(ty, &length);
                    let length = if length == SymbolId::NIL {
                        self.checker.number_type
                    } else {
                        self.checker.get_type_of_symbol(length)
                    };
                    slots.held.push(Slot {
                        place: Place::Counted(length),
                        wanted: self.checker.get_union_type(&elements),
                        may_lack: false,
                        is_counted: false,
                        declared: None,
                        declared_may_lack: true,
                    });
                }
                for (index, &wanted) in elements.iter().enumerate() {
                    // (Of a tuple of as many, the one at its place.)
                    let given = given.as_ref().and_then(|(given, of_all)| {
                        if given.len() == elements.len() {
                            given.get(index).copied()
                        } else {
                            Some(*of_all)
                        }
                    });
                    if !self.says_all(wanted) {
                        slots.held.push(Slot {
                            place: Place::Element,
                            wanted,
                            may_lack: false,
                            is_counted: !self.checker.is_array_type(ty),
                            declared: given,
                            declared_may_lack: true,
                        });
                    }
                    stack.push((given, wanted));
                }
                continue;
            }
            let symbol = self.checker.ty(ty).symbol;
            if symbol != SymbolId::NIL && self.is_declared_apart(symbol) {
                continue;
            }
            let properties = self.checker.get_properties_of_type(ty).to_vec();
            slots.unpaid = slots.unpaid.saturating_add(properties.len());
            if !self.pay_for(slots) {
                return;
            }
            for property in properties {
                let name = self.checker.sym(property).name;
                let wanted = self.checker.get_type_of_symbol(property);
                let may_lack = self.is_optional(property);
                let mut given = None;
                let mut given_may_lack = true;
                if let Some(declared) = declared {
                    let own = self.checker.get_property_of_type(declared, &name);
                    if own != SymbolId::NIL {
                        given = Some(self.checker.get_type_of_symbol(own));
                        given_may_lack = self.is_optional(own);
                    } else if is_index(ast.names.text(&name)) {
                        given = self.elements_of(declared).map(|(_, of_all)| of_all);
                    }
                    // (As `in` has it: the types of the union that name the
                    // member are those that have it.)
                    if given.is_none() && named.contains(&name) {
                        continue;
                    }
                }
                // (What the declared type gives of the type, no write takes.)
                if (may_lack || !given_may_lack)
                    && given.is_some_and(|given| {
                        self.says_all(wanted)
                            || !self.says_all(given)
                                && self.checker.is_read_as_in_profile(given, wanted)
                    })
                {
                    continue;
                }
                slots.held.push(Slot {
                    place: Place::Named(name),
                    wanted,
                    may_lack,
                    is_counted: false,
                    declared: given,
                    declared_may_lack: given_may_lack,
                });
                stack.push((given, wanted));
            }
            for info in self.checker.get_index_infos_of_type(ty).to_vec() {
                let wanted = self.checker.index_info(info).value_type;
                let key = self.checker.index_info(info).key_type;
                let given = declared
                    .map(|declared| self.checker.get_index_info_of_type(declared, key))
                    .filter(|given| given.is_some())
                    .map(|given| self.checker.index_info(given).value_type);
                if !self.says_all(wanted) {
                    slots.held.push(Slot {
                        place: Place::AnyName,
                        wanted,
                        may_lack: true,
                        is_counted: false,
                        declared: given,
                        declared_may_lack: true,
                    });
                }
                stack.push((given, wanted));
            }
        }
    }

    /// Pays for what was read of the types of `slots`; it is over where that is
    /// not paid for.
    fn pay_for(&mut self, slots: &mut Slots) -> bool {
        if slots.unpaid >= 64 {
            if !self.pay(slots.unpaid / 64) {
                slots.over = true;
                return false;
            }
            slots.unpaid = 0;
        }
        true
    }

    /// Whether a member of one value tells every value of the type `ty` from
    /// those of the type `part` of the union `declared`. It is held in `slots`,
    /// of any of the kinds of `ty`: a value that is written another of them is
    /// still one of the union, and so of `ty`.
    fn hold_kinds(
        &mut self,
        slots: &mut Slots,
        (declared, part): (TypeId, TypeId),
        ty: TypeId,
    ) -> bool {
        let all = self.parts_of(ty, TypeFlags::UNION);
        let of_part = self.kinds_known(slots, part);
        for &(name, kind) in &*of_part {
            slots.unpaid = slots.unpaid.saturating_add(all.len());
            let tells_all = all.iter().all(|&of| {
                let of = self.kinds_known(slots, of);
                of.iter()
                    .any(|&(other, of_other)| name == other && kind != of_other)
            });
            if tells_all {
                if slots.told_by.insert((ty, name)) {
                    let kinds = self.checker.get_type_of_property_of_type(ty, &name);
                    self.hold_kind(slots, declared, ty, name, kinds);
                }
                return true;
            }
        }
        false
    }

    /// To the members `slots`, the one that tells each type of `ty` from the
    /// type `part` of the union `declared`, where no one tells all.
    fn hold_each_kind(
        &mut self,
        slots: &mut Slots,
        (declared, part): (TypeId, TypeId),
        ty: TypeId,
    ) {
        for of in self.parts_of(ty, TypeFlags::UNION) {
            if let Some((name, kind)) = self.kind_told(slots, part, of)
                && slots.told_apart.insert((of, name))
            {
                self.hold_kind(slots, declared, of, name, kind);
            }
        }
    }

    /// To the members `slots`, the one that tells the values of the type `ty` of
    /// the union `declared` from its others: its `name`, of the type `kind`.
    fn hold_kind(
        &mut self,
        slots: &mut Slots,
        declared: TypeId,
        ty: TypeId,
        name: Name,
        kind: TypeId,
    ) {
        let given = self.checker.get_type_of_property_of_type(declared, &name);
        slots.held.push(Slot {
            place: Place::Named(name),
            wanted: kind,
            may_lack: false,
            is_counted: false,
            declared: given.is_some().then_some(given),
            declared_may_lack: false,
        });
    }

    /// The member that tells a value of the type `declared` from one of the type
    /// `ty`, one value in each, with that of `ty`.
    fn kind_told(
        &mut self,
        slots: &mut Slots,
        declared: TypeId,
        ty: TypeId,
    ) -> Option<(Name, TypeId)> {
        let [of_declared, of_type] = [declared, ty].map(|ty| self.kinds_known(slots, ty));
        slots.unpaid = slots.unpaid.saturating_add(1);
        of_type.iter().copied().find(|&(name, kind)| {
            of_declared
                .iter()
                .any(|&(other, of_other)| name == other && kind != of_other)
        })
    }

    /// [`Self::kinds_of`], kept in `slots`.
    fn kinds_known(&mut self, slots: &mut Slots, ty: TypeId) -> Rc<[(Name, TypeId)]> {
        if let Some(known) = slots.kinds.get(&ty) {
            return Rc::clone(known);
        }
        let kinds: Rc<[(Name, TypeId)]> = Rc::from(self.kinds_of(ty));
        slots.unpaid = slots.unpaid.saturating_add(kinds.len());
        slots.kinds.insert(ty, Rc::clone(&kinds));
        kinds
    }

    /// The members of the type `ty` that are one string, number or boolean, each
    /// with that.
    fn kinds_of(&mut self, ty: TypeId) -> Vec<(Name, TypeId)> {
        let properties = self.checker.get_properties_of_type(ty).to_vec();
        let names = properties.iter().map(|&one| self.checker.sym(one).name);
        let names: Vec<Name> = names.collect();
        names
            .into_iter()
            .filter_map(|name| Some((name, self.kind_of(ty, name)?)))
            .collect()
    }

    /// The one string, number or boolean that the member `name` of the type `ty`
    /// is, if it is one: no value is two of these. (An enum's member is a number
    /// too.)
    fn kind_of(&mut self, ty: TypeId, name: Name) -> Option<TypeId> {
        const LITERAL: TypeFlags = TypeFlags::STRING_LITERAL
            .union(TypeFlags::NUMBER_LITERAL)
            .union(TypeFlags::BOOLEAN_LITERAL);
        let of = self.checker.get_type_of_property_of_type(ty, &name);
        if of.is_nil() {
            return None;
        }
        let of = self.checker.get_regular_type_of_literal_type(of);
        let flags = self.checker.ty(of).flags;
        (flags.intersects(LITERAL) && !flags.intersects(TypeFlags::ENUM_LITERAL)).then_some(of)
    }

    /// The types of the elements of the array `ty` is, by their places in a
    /// tuple, and the type of them all.
    pub(super) fn elements_of(&mut self, ty: TypeId) -> Option<(Vec<TypeId>, TypeId)> {
        let array = self
            .parts_of(ty, TypeFlags::INTERSECTION)
            .into_iter()
            .find(|&part| self.checker.is_array_or_tuple_type(part))?;
        let elements = self.checker.type_arguments_of(array).to_vec();
        let of_all = self.checker.get_union_type(&elements);
        Some((elements, of_all))
    }

    fn is_optional(&self, property: SymbolId) -> bool {
        self.checker
            .sym(property)
            .flags
            .intersects(SymbolFlags::OPTIONAL)
    }

    /// The flow node before the write `at`, where the binder makes none of
    /// its own: none of a call, or of a target that TypeScript narrows, which
    /// have theirs; `NIL` where the place is not told.
    fn flow_before(&self, at: Node) -> Option<FlowNodeId> {
        let ast = self.ast;
        let target = match at.kind(ast) {
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => return None,
            // (A pattern's first: the binder goes over them in order.)
            SyntaxKind::BinaryExpression => {
                let left = past_marks(ast, at.left(ast));
                match super::writers::members_assigned(ast, left).first() {
                    Some(&(target, _)) if target != left => {
                        return self.flow_of_root(target);
                    }
                    _ => at.left(ast),
                }
            }
            SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => {
                at.operand(ast)
            }
            SyntaxKind::DeleteExpression => at.expression(ast),
            SyntaxKind::TaggedTemplateExpression => return None,
            // (A loop's target, which each turn gives its value.)
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => at,
            _ => return Some(FlowNodeId::NIL),
        };
        if crate::binder::is_narrowable_reference(ast, target)
            && is_access_expression(ast, past_marks(ast, target))
        {
            return None;
        }
        self.flow_of_root(target)
    }

    /// The flow node of the name that the access `target` starts from, or that is
    /// called for what it starts from.
    pub(super) fn flow_of_root(&self, target: Node) -> Option<FlowNodeId> {
        let ast = self.ast;
        let mut root = target;
        loop {
            match root.kind(ast) {
                SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
                | SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SatisfiesExpression => root = root.expression(ast),
                // (Of names alone, a call tests nothing before it is run.)
                SyntaxKind::CallExpression
                    if root
                        .arguments(ast)
                        .iter()
                        .all(|argument| argument.kind(ast) == SyntaxKind::Identifier) =>
                {
                    root = root.expression(ast);
                }
                SyntaxKind::Identifier | SyntaxKind::ThisKeyword => {
                    return Some(get_flow_node_of_node(ast, root));
                }
                _ => return Some(FlowNodeId::NIL),
            }
        }
    }

    /// Finds the flow nodes of the writes of `undone` on the ways to the
    /// `return`s of `function`, or on those of `around` alone, and the names given a value
    /// before one.
    fn place(&mut self, undone: &mut Writes, function: Node, around: &Around) {
        let ast = self.ast;
        let ways = around.ways.as_deref();
        let exits: Vec<(FlowNodeId, Option<Node>)> = match ways {
            Some(ways) => vec![(ways.flow, ways.value)],
            None => {
                let exits = self.exits(function, around.flag);
                exits.iter().map(|exit| (exit.flow, exit.value)).collect()
            }
        };
        let is_ruled_out = |at| ways.is_some_and(|ways| ways.ruled_out.contains(&at));
        let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
        let mut stack: Vec<FlowNodeId> = exits.iter().map(|&(flow, _)| flow).collect();
        let mut declared: Vec<Node> = Vec::new();
        let mut switches = FxHashMap::default();
        while let Some(at) = stack.pop() {
            if at.is_nil() || is_ruled_out(at) || !met.insert(at) {
                continue;
            }
            let levels = self.levels_at(undone, at, &mut switches);
            if !levels.is_none() {
                undone.cuts.insert(at, levels);
            }
            let data = at.get_flow(ast);
            if data.flags.intersects(FlowFlags::ASSIGNMENT)
                && matches!(
                    data.node.kind(ast),
                    SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement
                )
            {
                declared.push(data.node);
            }
            stack.extend(self.flows_before(at));
        }
        if !self.pay(met.len() / 16) || undone.cuts.len() > CUTS {
            undone.everywhere = Levels::both(Level::Breaks);
            return;
        }
        if let Some(run) = self.reached(&met) {
            undone.cuts.retain(|at, _| run.contains(at));
        }
        if declared.is_empty() {
            return;
        }
        // Each pass: one level of one kind.
        let mut passes = vec![Levels {
            fills: true,
            ..Levels::default()
        }];
        for level in [Level::Breaks, Level::May, Level::Touches] {
            passes.push(Levels {
                value: level,
                ..Levels::default()
            });
            passes.push(Levels {
                members: level,
                ..Levels::default()
            });
        }
        for pass in passes {
            let is_asked = |levels: Levels| {
                pass.fills && levels.fills
                    || pass.value != Level::None && pass.value == levels.value
                    || pass.members != Level::None && pass.members == levels.members
            };
            // (A name's own value may be a test before a write in it.)
            let mut before: Vec<FlowNodeId> = undone
                .cuts
                .iter()
                .filter(|&(_, &levels)| is_asked(levels))
                .flat_map(|(&at, _)| match at.get_flow(ast).flags {
                    flags if flags.intersects(FlowFlags::ASSIGNMENT) => self.flows_before(at),
                    _ => vec![at],
                })
                .collect();
            // (One that has no node of its own is right past the node it has.)
            before.extend(
                undone
                    .writes
                    .iter()
                    .filter(|write| is_asked(write.levels))
                    .filter_map(|write| write.from)
                    .filter(|from| ways.is_none() || met.contains(from)),
            );
            for &(flow, value) in &exits {
                if value.is_some_and(|value| is_asked(self.levels_within(undone, value))) {
                    before.push(flow);
                }
            }
            let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
            while let Some(at) = before.pop() {
                if at.is_nil() || !met.insert(at) {
                    continue;
                }
                let data = at.get_flow(ast);
                if data.flags.intersects(FlowFlags::ASSIGNMENT)
                    && matches!(
                        data.node.kind(ast),
                        SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement
                    )
                {
                    let known = undone.names.entry(data.node).or_default();
                    *known = known.max(pass);
                }
                before.extend(self.flows_before(at));
            }
        }
        for name in declared {
            let levels = self.levels_within(undone, name.initializer(ast));
            if !levels.is_none() {
                let known = undone.names.entry(name).or_default();
                *known = levels.max(*known);
            }
        }
        let mut held: Vec<Node> = undone
            .names
            .iter()
            .filter(|(_, levels)| levels.value >= Level::May)
            .map(|(&name, _)| name.initializer(ast))
            .filter(|held| held.is_some())
            .collect();
        // (One within another, of a function called where it is written, adds
        // nothing to it.)
        held.sort_unstable_by_key(|held| (held.pos(ast), std::cmp::Reverse(held.end(ast))));
        held.dedup_by(|within, held| within.end(ast) <= held.end(ast));
        undone.stale_everies = undone
            .everies
            .iter()
            .copied()
            .filter(|&every| {
                let next = held.partition_point(|held| held.pos(ast) <= every.pos(ast));
                next.checked_sub(1)
                    .and_then(|index| held.get(index))
                    .is_some_and(|&held| self.holds(held, every))
            })
            .collect();
    }

    /// The flow nodes of the body on the ways back from `from`, with them.
    fn all_before(&self, undone: &Writes, from: Vec<FlowNodeId>) -> FxHashSet<FlowNodeId> {
        let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
        let mut stack = from;
        while let Some(at) = stack.pop() {
            if at.is_nil() {
                continue;
            }
            // (One that a proof made is none of the body's.)
            if let Some(&(before, _)) = undone.made.get(&at) {
                stack.push(before);
            } else if met.insert(at) {
                stack.extend(self.flows_before(at));
            }
        }
        met
    }

    /// The flow nodes right before `at`.
    pub(super) fn flows_before(&self, at: FlowNodeId) -> Vec<FlowNodeId> {
        let data = at.get_flow(self.ast);
        // (Of these the other words are the clauses, and the ways of a
        // `finally` past which a label is read.)
        let mut before = if data
            .flags
            .intersects(FlowFlags::SWITCH_CLAUSE | FlowFlags::REDUCE_LABEL)
        {
            Vec::new()
        } else if let Some((holder, _)) = CaseWritesCovered::of_reset(data) {
            // (Past the tests of a `switch`: by none of their writes, or by those that the
            // holder has. The other word says how many.)
            vec![holder]
        } else {
            data.antecedents.to_vec()
        };
        if data.antecedent.is_some() {
            before.push(data.antecedent);
        }
        before
    }

    /// The levels of the writes done at the flow node `at`: those its
    /// expression holds, and one that has no node of its own right past it.
    /// `switches` are those of the tests of the `switch`es that were met.
    fn levels_at(
        &mut self,
        undone: &Writes,
        at: FlowNodeId,
        switches: &mut FxHashMap<Node, Levels>,
    ) -> Levels {
        let ast = self.ast;
        let data = at.get_flow(ast);
        let flags = data.flags;
        let highest = |is_done: &dyn Fn(&Write) -> bool| {
            let done = undone.writes.iter().filter(|write| is_done(write));
            done.fold(Levels::default(), |levels, write| levels.max(write.levels))
        };
        let from = highest(&|write| write.from == Some(at));
        if flags.intersects(FlowFlags::START) {
            return from;
        }
        if flags.intersects(FlowFlags::SWITCH_CLAUSE) {
            let switch = data.as_flow_switch_clause_data(ast).switch_statement;
            let levels = switches.entry(switch).or_insert_with(|| {
                let clauses = switch.case_block(ast).clauses(ast).nodes(ast);
                clauses
                    .iter()
                    .map(|clause| self.levels_within(undone, clause.expression(ast)))
                    .fold(
                        self.levels_within(undone, switch.expression(ast)),
                        Levels::max,
                    )
            });
            return from.max(*levels);
        }
        if data.node.is_nil() {
            return from;
        }
        // (Of a condition that a call asserts, what writes before it gives its result
        // is before the test, as where an `if` asks it.)
        if let Some(condition) = self.condition_asserted(data) {
            let of_call = highest(&|write| {
                self.holds(data.node, write.at) && !self.holds(condition, write.at)
            });
            return from.max(of_call).max(self.levels_within(undone, condition));
        }
        if flags.intersects(FlowFlags::CONDITION | FlowFlags::CALL) {
            return from.max(self.levels_within(undone, data.node));
        }
        let is_call = call_node_antecedent(data).is_some();
        let is_write = flags.intersects(FlowFlags::ASSIGNMENT | FlowFlags::ARRAY_MUTATION);
        from.max(highest(&|write| {
            (is_call || is_write) && self.holds(data.node, write.at)
                || is_write
                    && write.from.is_none()
                    && write.at.kind(ast) != SyntaxKind::CallExpression
                    && self.holds(write.at, data.node)
        }))
    }

    /// The level, at each flow node where it has one, of the writes of `undone`
    /// that may be of a member named in `path`, whichever object holds it; none
    /// where they are too many to ask. With `held`, the members' own types where
    /// those are told, only what may be of a member of that type counts.
    pub(super) fn levels_of(
        &mut self,
        undone: &Writes,
        path: &[Name],
        held: Option<&[Option<TypeId>]>,
    ) -> Option<FxHashMap<FlowNodeId, Level>> {
        let mut writes = Vec::new();
        for write in &undone.writes {
            let is_one = self
                .writes_of(write.doing, write.through_cast)
                .is_none_or(|effects| {
                    effects
                        .into_iter()
                        .any(|effect| self.may_be_of(effect, path, held))
                });
            if is_one {
                writes.push(*write);
            }
        }
        let some = Writes {
            writes,
            ..Writes::default()
        };
        let asked = undone.cuts.len().saturating_mul(some.writes.len());
        if !self.pay(asked / 256) {
            return None;
        }
        let mut switches = FxHashMap::default();
        let mut levels = FxHashMap::default();
        for &at in undone.cuts.keys() {
            let level = self.levels_at(&some, at, &mut switches).members;
            if level != Level::None {
                levels.insert(at, level);
            }
        }
        Some(levels)
    }

    /// The levels of the writes within the expression `tested`, by which what
    /// it tells may be undone: what it tells of the value itself, not by one
    /// that the call whose outcome it is does before it returns.
    fn levels_within(&self, undone: &Writes, tested: Node) -> Levels {
        let mut levels = Levels::default();
        if undone.writes.is_empty() {
            return levels;
        }
        let result = self.result_of(tested);
        for write in &undone.writes {
            if !self.holds(tested, write.at) {
                continue;
            }
            levels.members = levels.members.max(write.levels.members);
            if !(write.before_result && Some(write.at) == result) {
                levels.value = levels.value.max(write.levels.value);
                levels.fills |= write.levels.fills;
            }
        }
        levels
    }

    /// The expression whose outcome the test `tested` is, but for its `!`s.
    fn result_of(&self, tested: Node) -> Option<Node> {
        let ast = self.ast;
        if tested.is_nil() {
            return None;
        }
        let mut result = skip_parentheses(ast, tested);
        while result.kind(ast) == SyntaxKind::PrefixUnaryExpression
            && result.operator(ast) == SyntaxKind::ExclamationToken
        {
            result = skip_parentheses(ast, result.operand(ast));
        }
        Some(result)
    }

    /// Whether the range of `node` holds that of `other`.
    pub(super) fn holds(&self, node: Node, other: Node) -> bool {
        let ast = self.ast;
        node.is_some() && node.pos(ast) <= other.pos(ast) && other.end(ast) <= node.end(ast)
    }

    /// Notes that the test `tested`, whose outcome is the flow node `made`
    /// past `flow`, may hold a write.
    pub(super) fn cut_at_test(
        &self,
        undone: &mut Writes,
        (made, flow): (FlowNodeId, FlowNodeId),
        tested: Node,
    ) {
        if !undone.writes.is_empty() {
            let level = self.levels_within(undone, tested).members;
            undone.made.insert(made, (flow, level));
        }
    }

    /// The type of `subject` as [`Rules::type_at`] gives it, by the tests of
    /// the value itself that no write of the body undoes.
    pub(super) fn type_past_writes(
        &mut self,
        undone: &mut Writes,
        function: Node,
        subject: &Subject,
        initial: TypeId,
        flow: FlowNodeId,
        condition: Option<(Node, bool)>,
    ) -> Option<TypeId> {
        let within = condition.map_or(Levels::default(), |(value, _)| {
            self.levels_within(undone, value)
        });
        let level = undone.everywhere.value.max(within.value);
        if undone.counts(level, Level::Breaks) {
            return self.type_apart(undone, function, subject, initial, flow, condition);
        }
        let by_everies = !undone.enclosed && !undone.counts(level, Level::May);
        let mut cuts = self.cuts_of(undone, Level::May);
        let mut ends = FxHashMap::default();
        // (What the returned call writes before it returns.)
        if undone.counts(within.members, Level::May) && !flow.is_nil() {
            cuts.push((flow, within.members));
        }
        for (at, level) in cuts {
            if level == Level::May && !by_everies {
                continue;
            }
            let asking = if level == Level::Breaks {
                Asking::Apart
            } else {
                Asking::ButEveries
            };
            ends.insert(
                at,
                self.type_at_write(undone, asking, function, subject, initial, at)?,
            );
        }
        self.type_but(
            undone,
            !by_everies,
            ends,
            function,
            subject,
            initial,
            flow,
            condition,
        )
    }

    /// The type of `subject`, of a value of the type `initial` at the
    /// function's start, by the tests that a write which may make it one of the
    /// predicate's type does not undo.
    pub(super) fn type_past_fills(
        &mut self,
        undone: &mut Writes,
        function: Node,
        subject: &Subject,
        initial: TypeId,
        flow: FlowNodeId,
        condition: Option<(Node, bool)>,
    ) -> Option<TypeId> {
        let ast = self.ast;
        if undone.writes.iter().all(|write| !write.levels.fills) {
            return self.type_at(function, subject, initial, flow, condition);
        }
        let within = condition.map_or(Levels::default(), |(value, _)| {
            self.levels_within(undone, value)
        });
        if undone.everywhere.fills || within.fills {
            return self.type_apart(undone, function, subject, initial, flow, condition);
        }
        // (Only the writes on the way there count, and the names given a value
        // before one of them.)
        if !self.pay_walk(function) {
            return None;
        }
        let mut cuts: Vec<FlowNodeId> = self
            .all_before(undone, vec![flow])
            .into_iter()
            .filter(|at| undone.cuts.get(at).is_some_and(|levels| levels.fills))
            .collect();
        cuts.sort_unstable();
        let named_before = self.all_before(undone, cuts.clone());
        let mut ends = FxHashMap::default();
        for at in cuts {
            ends.insert(
                at,
                self.type_at_write(undone, Asking::Apart, function, subject, initial, at)?,
            );
        }
        let names = named_before
            .iter()
            .filter(|at| at.get_flow(ast).flags.intersects(FlowFlags::ASSIGNMENT))
            .map(|at| at.get_flow(ast).node)
            .filter(|name| undone.names.get(name).is_some_and(|levels| levels.fills))
            .collect();
        let mut tests = LeftOutTests::new(ast, &FxHashSet::default(), false, &names, ends);
        self.without(&mut tests, |rules| {
            rules.type_at(function, subject, initial, flow, condition)
        })
    }

    /// The cuts of `floor` and more for what is tested of the value itself, in
    /// order.
    fn cuts_of(&self, undone: &Writes, floor: Level) -> Vec<(FlowNodeId, Level)> {
        let mut cuts: Vec<(FlowNodeId, Level)> = undone
            .cuts
            .iter()
            .filter(|(_, levels)| undone.counts(levels.value, floor))
            .map(|(&at, levels)| (at, levels.value))
            .collect();
        cuts.sort_unstable();
        cuts
    }

    /// The cuts of `floor` and more for what is tested of a member, that a
    /// walk back from past `flow` may meet, in order.
    pub(super) fn cuts_before(
        &self,
        undone: &Writes,
        flow: FlowNodeId,
        floor: Level,
    ) -> Vec<FlowNodeId> {
        let mut cuts: Vec<FlowNodeId> = undone
            .cuts
            .iter()
            .filter(|(_, levels)| undone.counts(levels.members, floor))
            .map(|(&at, _)| at)
            .collect();
        let mut at = flow;
        while let Some(&(before, level)) = undone.made.get(&at) {
            if undone.counts(level, floor) {
                cuts.push(at);
            }
            at = before;
        }
        cuts.sort_unstable();
        cuts
    }

    /// The type of `subject` right past the write at `at`.
    fn type_at_write(
        &mut self,
        undone: &mut Writes,
        asking: Asking,
        function: Node,
        subject: &Subject,
        initial: TypeId,
        at: FlowNodeId,
    ) -> Option<TypeId> {
        let Some(reference) = subject.reference else {
            return Some(initial);
        };
        let types = (subject.declared, initial);
        if let Some(known) = undone.type_at(asking, reference, types, at) {
            return Some(known);
        }
        let ty = match asking {
            Asking::Apart | Asking::Members => {
                self.type_apart(undone, function, subject, initial, at, None)?
            }
            Asking::ButEveries => {
                let mut ends = FxHashMap::default();
                for (before, _) in self.cuts_of(undone, Level::Breaks) {
                    ends.insert(
                        before,
                        self.type_at_write(
                            undone,
                            Asking::Apart,
                            function,
                            subject,
                            initial,
                            before,
                        )?,
                    );
                }
                self.type_but(undone, true, ends, function, subject, initial, at, None)?
            }
        };
        undone.note_type(asking, reference, types, at, ty);
        Some(ty)
    }

    /// The type of `subject` by the tests that tell of the value whatever it
    /// holds.
    fn type_apart(
        &mut self,
        undone: &Writes,
        function: Node,
        subject: &Subject,
        initial: TypeId,
        flow: FlowNodeId,
        condition: Option<(Node, bool)>,
    ) -> Option<TypeId> {
        let mut tests = self.tests_apart(undone, FxHashMap::default());
        self.without(&mut tests, |rules| {
            rules.type_at(function, subject, initial, flow, condition)
        })
    }

    /// The tests that tell of what a value holds, left out of a walk that ends
    /// at `ends`.
    pub(super) fn tests_apart(
        &self,
        undone: &Writes,
        ends: FxHashMap<FlowNodeId, TypeId>,
    ) -> LeftOutTests {
        let calls = undone.guards.union(&undone.everies).copied().collect();
        let names = undone.names.keys().copied().collect();
        LeftOutTests::new(self.ast, &calls, true, &names, ends)
    }

    /// The tests a walk leaves out for what writes of `floor` and more undo
    /// (of the value itself by [`Level::Breaks`], of a member by less), and
    /// for `but_everies` all calls of `every`; it ends at `ends`.
    pub(super) fn tests_past(
        &self,
        undone: &Writes,
        floor: Level,
        but_everies: bool,
        ends: FxHashMap<FlowNodeId, TypeId>,
    ) -> LeftOutTests {
        let ast = self.ast;
        let names: FxHashSet<Node> = undone
            .names
            .iter()
            .filter(|(_, levels)| {
                let level = if floor == Level::Breaks {
                    levels.value
                } else {
                    levels.members
                };
                undone.counts(level, floor)
            })
            .map(|(&name, _)| name)
            .collect();
        let calls: FxHashSet<Node> = undone
            .everies
            .iter()
            .copied()
            .filter(|&every| {
                but_everies
                    || undone.enclosed
                    || !undone.ignored && undone.stale_everies.contains(&every)
            })
            .collect();
        LeftOutTests::new(ast, &calls, false, &names, ends)
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "what is left out, and the question of `type_at`"
    )]
    fn type_but(
        &mut self,
        undone: &Writes,
        but_everies: bool,
        ends: FxHashMap<FlowNodeId, TypeId>,
        function: Node,
        subject: &Subject,
        initial: TypeId,
        flow: FlowNodeId,
        condition: Option<(Node, bool)>,
    ) -> Option<TypeId> {
        let mut tests = self.tests_past(undone, Level::Breaks, but_everies, ends);
        self.without(&mut tests, |rules| {
            rules.type_at(function, subject, initial, flow, condition)
        })
    }

    /// What `ask` tells where the walks leave `tests` out.
    pub(super) fn without<T>(
        &mut self,
        tests: &mut LeftOutTests,
        ask: impl FnOnce(&mut Self) -> T,
    ) -> T {
        self.checker.swap_left_out_tests(tests);
        let told = ask(self);
        self.checker.swap_left_out_tests(tests);
        told
    }
}
