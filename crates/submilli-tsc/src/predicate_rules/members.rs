//! What a body's tests of the members of a value show of the value
//! (D-1012): `typeof v === "object" && v !== null && "name" in v && typeof
//! v.name === "string"` narrows `v` to `object & Record<"name", unknown>`
//! and `v.name` to `string`, so `v` is a `{ name: string }`, though
//! TypeScript narrows no object by a test of a member that is no
//! discriminant. The rules ask it where the value's own type shows nothing:
//!
//! - **where the guard returns `true`** ([`Rules::shown`]): on each way the
//!   returned condition is true, the value is an object and each member of
//!   the predicate's type is of its type there;
//! - **where it returns `false`** ([`Rules::excluded`]): each way there
//!   passes a test that no value of the predicate's type fails.
//!
//! An array's elements are shown by `every` and a guard of an element, by
//! which TypeScript narrows the array (`this is S[]`), where a test, no cast,
//! shows it to be one ([`Rules::note_unfounded`]).
//!
//! A read of the value is its name, a `const` of it or of a member (`const o
//! = v as Record<string, unknown>`, a destructured one), and a property
//! path from one. What a cast says is no test: it is checked at run time
//! (O-40), and throws where the guard is to return `false`. The tests hold
//! where the body returns only if nothing between writes what they show
//! (`writes`): a walk back from a `return` ends at such a write.
//! A test that some ways to the `return` pass and others need not (`if
//! (o.tags !== undefined && !isTags(o.tags)) return false;`) is asked of each
//! way ([`Rules::is_shown_by_ways`]).
//!
//! What it does not own: which ways to a `return` no value takes, by what the
//! body tests again (`supposed`), the value's own narrowing
//! (`predicate_rules`), and the strict assignability, by which each member is compared.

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

mod assigned;
mod elements;
mod every;
mod finally;
mod indexed;
mod lists;
mod pairs;
mod supposed;

pub(super) use assigned::Flag;
use assigned::{Assigned, Tally};
pub(super) use assigned::{past_marks, past_written, turned_over, write_of};
use elements::Loop;
pub(super) use elements::Told;
pub(super) use every::Tests;
use finally::{Past, Ways};
pub(super) use lists::past_casts;
use lists::{Lists, may_be_a_list};
pub(super) use pairs::{as_it_is_used, uses_of};
use supposed::{Met, Supposition, TypeKey, met_by, passes_tests};

use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use super::writes::{Asking, Level, Writes};
use super::{Rules, Subject};
use crate::ast::{
    Ast, get_containing_function, is_function_like, is_optional_chain, is_var_const,
    skip_parentheses,
};
use crate::prelude::{
    FlowFlags, FlowNodeId, Name, Node, ObjectFlags, SignatureKind, SymbolFlags, SymbolId,
    SyntaxKind, TypeFacts, TypeFlags, TypeId, TypePredicateId, TypePredicateKind,
    get_flow_node_of_node,
};

/// The steps of the longest path of members read, and the depth of a
/// condition's operators taken apart.
const DEPTH: usize = 16;
/// The names, each given what the one before it is, whose types are asked of
/// what they are given.
const NAMES: usize = 4;
/// The ways a condition is true or false that are asked apart: past them,
/// the ways are joined, as the flow walk joins them.
const WAYS: usize = 64;
/// The flow nodes and types one function's questions ask of at most: past
/// them nothing is shown.
const STEPS: usize = 1 << 15;

/// The names of the members from the value to a read.
type Path = Rc<[Name]>;

/// Which writes and calls count as one that may have given the value another
/// member than the one a name was read of.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Replacers {
    /// Those that may be of a member of that name and of its type.
    OfItsType,
    /// Every one of a member of that name, and every call that is not followed.
    Any,
}

/// The level at each flow node of the writes that may replace what holds the
/// member at a path, of those that count; none where that is not told.
type Replacing = FxHashMap<(Path, Replacers), Option<FxHashMap<FlowNodeId, Level>>>;

/// The names of the value and of its parts in a body.
#[derive(Default)]
struct Names {
    paths: FxHashMap<SymbolId, Path>,
    /// The reads of the value that are no name ([`Subject::read_as`]).
    read_as: Rc<FxHashSet<Node>>,
    /// How they are written: no other identifier (a property's name, a
    /// key's) is looked up, which costs the names of the whole scope where
    /// there is none.
    spelled: FxHashSet<Name>,
    /// Of each name of a member that is read of another such name (`const t =
    /// u.t`, with `const u = v.u`), the declarations of both.
    read_of: Vec<(Node, Node)>,
}

/// What a body reads of the value its predicate names.
pub(super) struct Members {
    function: Node,
    subject: Subject,
    names: Names,
    /// The path of each read.
    paths: FxHashMap<Node, Path>,
    /// The declaration of the name of a member that each read starts at, if
    /// it starts at one: the member's value there.
    copies: FxHashMap<Node, Node>,
    /// The reads of each path, the first from each name of the value, in
    /// source order.
    reads: FxHashMap<Path, Vec<Node>>,
    /// The conditions asked apart, by the flow node made of each: the flow
    /// before it, the tested expression and its outcome.
    conditions: Conditions,
    /// The ways of the condition that a call asserts, by the call's flow node:
    /// what is right before it (`asserted`).
    asserted: Asserted,
    /// The names of the value whose type a cast says.
    cast: FxHashSet<SymbolId>,
    /// The paths of which an `every` is called that only a cast says is an
    /// array's: a value cast so has an `every` of its own, by which nothing
    /// is shown.
    unfounded: FxHashSet<Path>,
    /// The calls of `every` that narrow an array, with it.
    everies: Vec<(Node, Node)>,
    /// The loops of the body over the elements of what is a path of the value.
    loops: Vec<Loop>,
    /// The names of the lists of an object's members.
    lists: Lists,
    /// Whether a loop that ran over all elements is asked about too.
    asks_loops: bool,
    /// Where a walk back ends with nothing told: where the value of a loop's
    /// element is given to its name, or the test of a condition's name whose
    /// own tests are asked.
    given_at: Option<FlowNodeId>,
    /// The flow node past which the value is the one asked about, where no
    /// flow node gives it its value: a loop's element by its index.
    turn: Option<FlowNodeId>,
    /// The members that the body itself gives a value of a known type, each
    /// with the flow node past which it has it.
    given: Vec<(FlowNodeId, Path, TypeId)>,
    /// Whether the body declares a name, by which a condition may be tested.
    has_names: bool,
    /// The names that the body assigns, once they are asked; and whether what
    /// each `const` asked about is given may be another by then.
    assigned: Option<Rc<Assigned>>,
    changing: FxHashMap<Node, bool>,
    /// What is supposed of the ways back that are asked about now, how many
    /// suppositions were made, and the types found by them.
    supposed: Vec<Rc<Supposition>>,
    suppositions: usize,
    types_supposed: FxHashMap<TypeKey, TypeId>,
    /// What is known of the names at each place asked about where one was given
    /// its value, by the level of the writes that count (none where they are
    /// ignored) and the ways of a condition asked apart.
    names_at: FxHashMap<(FlowNodeId, Option<Level>, usize), Rc<[Rc<Supposition>]>>,
    /// The names that were given their values on the way to what is asked now,
    /// each within the question before.
    given_names: Vec<SymbolId>,
    /// The member of an element that no test shows, of the first loop, or function
    /// given to a call for each, that leaves one open.
    unshown_element: Option<Unshown>,
    /// Whether tests of the elements left two members open, each perhaps shown by
    /// the other: neither is named.
    are_two_unshown: bool,
    /// What the body's writes undo.
    pub(super) undone: Writes,
    /// The least level of a write that undoes what is asked now.
    floor: Level,
    /// The ways of one condition asked apart now: past them, its ways are
    /// joined; and whether some were.
    apart: usize,
    joined: bool,
    steps: usize,
    /// The steps left to what is supposed, which are its own: where they are
    /// spent, what no test shows without it stays open, and is named. And
    /// whether that is asked now.
    aside: usize,
    is_aside: bool,
}

/// The conditions asked apart, by the flow node made of each: the flow before
/// it, the tested expression and its outcome.
pub(super) type Conditions = FxHashMap<FlowNodeId, (FlowNodeId, Node, bool)>;

/// The ways of the conditions that calls assert, by each call's flow node.
pub(super) type Asserted = FxHashMap<FlowNodeId, Vec<FlowNodeId>>;

/// What the proof of a value lends to that of a part of it in the same function,
/// an element that a loop names, and has back.
pub(super) struct Shared<'e> {
    /// What the body's writes undo.
    pub(super) undone: Writes,
    /// The calls of `every` that narrow an array.
    pub(super) everies: &'e [(Node, Node)],
    pub(super) conditions: Conditions,
}

/// What leaves the value not shown to be of its type.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum Unshown {
    /// A member of it that no test shows to be of the type `wanted`, as a
    /// message names it (`v.name`).
    Member { member: String, wanted: TypeId },
    /// What in the body may write a member past its test.
    Writer(Node),
    /// A call of `every` where what it narrows is not relied on
    /// ([`Tests`]), for which the type the value has does not count.
    Enclosed(Node),
}

/// What the value is asked to be where a function returns.
#[derive(Clone, Copy)]
struct Asked<'p> {
    flow: FlowNodeId,
    /// Places on the way to `flow` that is asked about, whose tests hold at
    /// `flow` too: of the ways of the value's own test, and of those of a
    /// member's within it; none where every way is.
    past: [Option<FlowNodeId>; 2],
    path: &'p [Name],
    /// The type of the member by the types of the values that hold it.
    held: Option<TypeId>,
}

impl Asked<'_> {
    /// The places whose tests hold of the value.
    fn places(&self) -> impl Iterator<Item = FlowNodeId> + use<> {
        std::iter::once(self.flow).chain(self.past.into_iter().flatten())
    }
}

impl Members {
    /// Notes the member of an element that a test of the elements left open: the
    /// first, unless another test left another.
    fn note_unshown(&mut self, unshown: Option<Unshown>) {
        let Some(unshown) = unshown.filter(|_| !self.are_two_unshown) else {
            return;
        };
        match &self.unshown_element {
            None => self.unshown_element = Some(unshown),
            Some(known) if *known != unshown => {
                self.unshown_element = None;
                self.are_two_unshown = true;
            }
            Some(_) => {}
        }
    }

    /// The member noted, which is forgotten.
    fn take_unshown(&mut self) -> Option<Unshown> {
        self.are_two_unshown = false;
        self.unshown_element.take()
    }

    /// Whether the steps are spent, so that what is not shown may be so.
    pub(super) fn is_spent(&self) -> bool {
        self.steps == 0
    }

    /// Whether the steps of what supposes something of the ways back
    /// ([`Rules::aside`]) are.
    pub(super) fn is_spent_aside(&self) -> bool {
        self.aside == 0
    }

    /// The steps left, or as many again.
    pub(super) fn renew(&mut self, steps: Option<usize>) -> usize {
        std::mem::replace(&mut self.steps, steps.unwrap_or(STEPS))
    }

    /// The path of the read `node`, unless a write came between it and what
    /// is asked.
    fn path(&self, node: Node) -> Option<&Path> {
        self.paths.get(&node).filter(|_| !self.is_stale(node))
    }

    /// Whether `node` reads the value a name was given of a member before a
    /// write.
    fn is_stale(&self, node: Node) -> bool {
        self.copies
            .get(&node)
            .is_some_and(|&copy| self.undone.is_stale(copy, self.floor))
    }

    /// The loop over elements that has ended at the flow node `at`, where such
    /// loops are asked about.
    fn loop_ended_at(&self, at: FlowNodeId) -> Option<Node> {
        self.loops
            .iter()
            .find(|over| self.asks_loops && over.ended_at == at)
            .map(|over| over.statement)
    }

    fn take(&mut self) -> bool {
        let left = self.steps.checked_sub(1);
        self.steps = left.unwrap_or(0);
        left.is_some()
    }
}

impl Rules<'_, '_, '_> {
    /// What the body of `function` reads of `subject`, with what the proof
    /// that asks about it lends.
    pub(super) fn members_of(
        &mut self,
        function: Node,
        subject: &Subject,
        shared: Shared<'_>,
    ) -> Members {
        let ast = self.ast;
        let parameter = subject
            .reference
            .filter(|reference| {
                reference.kind(ast) == SyntaxKind::Identifier
                    && !subject.read_as.contains(reference)
            })
            .map(|reference| reference.parent(ast).symbol(ast));
        let is_this = subject
            .reference
            .is_some_and(|reference| reference.kind(ast) == SyntaxKind::ThisKeyword);
        let mut names = Names {
            read_as: Rc::clone(&subject.read_as),
            ..Names::default()
        };
        if let Some(parameter) = parameter {
            self.name(&mut names, parameter, Rc::from([]));
        }
        let mut members = Members {
            function,
            subject: subject.clone(),
            names: Names::default(),
            paths: FxHashMap::default(),
            reads: FxHashMap::default(),
            conditions: shared.conditions,
            asserted: Asserted::default(),
            cast: FxHashSet::default(),
            unfounded: FxHashSet::default(),
            copies: FxHashMap::default(),
            everies: shared.everies.to_vec(),
            loops: Vec::new(),
            lists: Lists::default(),
            asks_loops: false,
            given_at: None,
            turn: None,
            given: Vec::new(),
            has_names: subject.flag.is_some(),
            assigned: None,
            changing: FxHashMap::default(),
            supposed: Vec::new(),
            suppositions: 0,
            types_supposed: FxHashMap::default(),
            names_at: FxHashMap::default(),
            given_names: Vec::new(),
            unshown_element: None,
            are_two_unshown: false,
            undone: shared.undone,
            floor: Level::May,
            apart: WAYS,
            joined: false,
            steps: STEPS,
            aside: STEPS,
            is_aside: false,
        };
        if subject.reference.is_none() {
            return members;
        }
        // (Parents before children in source order; a declaration's names
        // are read past it, and a path's expression is asked below.)
        let mut met: FxHashSet<(SymbolId, Path)> = FxHashSet::default();
        let mut loops = Vec::new();
        let mut lists = Vec::new();
        let mut stack = vec![function.body(ast)];
        while let Some(node) = stack.pop() {
            if is_function_like(ast, node) || crate::ast::is_class_like(ast, node) {
                continue;
            }
            if node.kind(ast) == SyntaxKind::VariableDeclaration {
                members.has_names |= node.name(ast).kind(ast) == SyntaxKind::Identifier;
                if may_be_a_list(ast, node) {
                    lists.push(node);
                }
                if is_var_const(ast, node) {
                    self.name_parts(node, is_this, &mut names, &mut members.cast);
                }
            }
            if matches!(
                node.kind(ast),
                SyntaxKind::ForInStatement
                    | SyntaxKind::ForOfStatement
                    | SyntaxKind::ForStatement
                    | SyntaxKind::WhileStatement
            ) {
                loops.push(node);
            }
            if let Some(path) = self.path_of(node, is_this, &names, false) {
                members.paths.insert(node, Rc::clone(&path));
                let root = self.root_of(node, &names);
                if root != SymbolId::NIL
                    && names.paths.get(&root).is_some_and(|root| !root.is_empty())
                {
                    let declaration = self.checker.sym(root).value_declaration;
                    members.copies.insert(node, declaration);
                }
                if met.insert((root, Rc::clone(&path))) {
                    members.reads.entry(path).or_default().push(node);
                }
            }
            let at = stack.len();
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            if let Some(children) = stack.get_mut(at..) {
                children.reverse();
            }
        }
        members.names = names;
        let mut replacing = Replacing::default();
        let stale = self.note_read_of_stale(&mut members, &mut replacing);
        members.given = self.members_given(&members, &stale, &mut replacing);
        members.lists = self.lists_named(&members, &lists);
        members.loops = self.loops_over(&members, &loops);
        members.asserted = self.ways_asserted(&mut members);
        self.note_unfounded(&mut members);
        members
    }

    /// The ways of each condition that a call of the body asserts, by which a walk
    /// back passes its tests.
    fn ways_asserted(&mut self, members: &mut Members) -> Asserted {
        let ast = self.ast;
        let mut asserted = Asserted::default();
        let steps = members.renew(None);
        // (By the writes that any question counts: the ways are for all of them.)
        let floor = std::mem::replace(&mut members.floor, Level::Touches);
        let exits = self.exits(members.function, members.subject.flag);
        let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
        let mut stack: Vec<FlowNodeId> = exits.iter().map(|exit| exit.flow).collect();
        while let Some(at) = stack.pop() {
            if at.is_nil() || !met.insert(at) {
                continue;
            }
            let data = at.get_flow(ast);
            if let Some(condition) = self.condition_asserted(data) {
                let ways = self.ways(members, data.antecedent, condition, true, 0);
                asserted.insert(at, ways);
            }
            stack.extend(self.flows_before(at));
        }
        members.floor = floor;
        members.joined = false;
        members.renew(Some(steps));
        if !self.pay(met.len() / 16) {
            asserted.clear();
        }
        asserted
    }

    /// The names of members that were given their value of another name's (`const
    /// t = u.t`), each with the level of the writes past which the value may hold
    /// another object than that one by then: they are as those given it before
    /// such a write (I-1916). What is returned counts every write
    /// ([`Replacers::Any`]), as what is written by a name asks.
    fn note_read_of_stale(
        &mut self,
        members: &mut Members,
        replacing: &mut Replacing,
    ) -> FxHashMap<Node, Level> {
        let ast = self.ast;
        let mut stale: FxHashMap<Node, Level> = FxHashMap::default();
        let mut stale_by_any: FxHashMap<Node, Level> = FxHashMap::default();
        if members.names.read_of.is_empty() || members.undone.undoes_nothing() {
            return stale_by_any;
        }
        let mut declared: FxHashMap<Node, FlowNodeId> = FxHashMap::default();
        let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
        let exits = self.exits(members.function, members.subject.flag);
        let mut stack: Vec<FlowNodeId> = exits.iter().map(|exit| exit.flow).collect();
        while let Some(at) = stack.pop() {
            if at.is_nil() || !met.insert(at) {
                continue;
            }
            let data = at.get_flow(ast);
            if data.flags.intersects(FlowFlags::ASSIGNMENT) {
                declared.insert(data.node, at);
            }
            stack.extend(self.flows_before(at));
        }
        // (In the order of the text: what a name is read of is before it.)
        for (name, of) in std::mem::take(&mut members.names.read_of) {
            let Some(&at) = declared.get(&name) else {
                continue;
            };
            for (stale, by) in [
                (&mut stale, Replacers::OfItsType),
                (&mut stale_by_any, Replacers::Any),
            ] {
                let level = self
                    .replaced_since(members, replacing, (of, at), by)
                    .max(stale.get(&of).copied().unwrap_or_default());
                stale.insert(name, level);
            }
            let level = stale.get(&name).copied().unwrap_or_default();
            members.undone.note_stale(name, level);
        }
        stale_by_any
    }

    /// The type of each member on the way `path` from a value declared with the
    /// type `declared`, where that tells one.
    fn held_on(&mut self, declared: TypeId, path: &[Name]) -> Vec<Option<TypeId>> {
        let mut holder = Some(declared);
        path.iter()
            .map(|name| {
                holder = holder.and_then(|holder| self.member_of(holder, *name));
                holder
            })
            .collect()
    }

    /// The level of the writes between the declaration `of`, of a name of a
    /// member, and the flow node `at`, by which the value may hold another
    /// object there than that name does: those of a member on the way to it, of
    /// which `by` says what counts.
    fn replaced_since(
        &mut self,
        members: &Members,
        replacing: &mut Replacing,
        (of, at): (Node, FlowNodeId),
        by: Replacers,
    ) -> Level {
        let ast = self.ast;
        let Some(path) = members.names.paths.get(&of.symbol(ast)) else {
            return Level::Breaks;
        };
        let key = (Rc::clone(path), by);
        if !replacing.contains_key(&key) {
            let held = match by {
                Replacers::OfItsType => Some(self.held_on(members.subject.declared, path)),
                Replacers::Any => None,
            };
            let levels = self.levels_of(&members.undone, path, held.as_deref());
            replacing.insert(key.clone(), levels);
        }
        let Some(Some(levels)) = replacing.get(&key) else {
            return Level::Breaks;
        };
        let mut level = Level::None;
        let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
        let mut stack = self.flows_before(at);
        while let Some(at) = stack.pop() {
            if at.is_nil() || !met.insert(at) {
                continue;
            }
            level = level.max(levels.get(&at).copied().unwrap_or_default());
            let data = at.get_flow(ast);
            if !data.flags.intersects(FlowFlags::ASSIGNMENT) || data.node != of {
                stack.extend(self.flows_before(at));
            }
        }
        if self.pay(met.len() / 16) {
            level
        } else {
            Level::Breaks
        }
    }

    /// The members of the value that the body assigns by a path of it, where
    /// the write undoes no test of the type ([`Level::Touches`]) and the type of
    /// what is written is known; `stale` are the names of members whose own value
    /// was replaced ([`Self::note_read_of_stale`]).
    fn members_given(
        &mut self,
        members: &Members,
        stale: &FxHashMap<Node, Level>,
        replacing: &mut Replacing,
    ) -> Vec<(FlowNodeId, Path, TypeId)> {
        let ast = self.ast;
        let mut given = Vec::new();
        for at in members.undone.places() {
            let data = at.get_flow(ast);
            if !data.flags.intersects(FlowFlags::ASSIGNMENT) {
                continue;
            }
            let write = data.node.parent(ast);
            if let Some(path) = members.paths.get(&data.node)
                && !members.undone.is_late(past_marks(ast, data.node))
                && write.kind(ast) == SyntaxKind::BinaryExpression
                && write.left(ast) == data.node
                && write.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                && let Some(ty) = self.type_of(write.right(ast))
                && !self.checker.ty(ty).flags.intersects(TypeFlags::ANY)
                // (The value may hold another object by then than the one that
                // a name was given of it, by a write of another type too: one of
                // an `unknown`, or past a cast.)
                && members.copies.get(&data.node).is_none_or(|copy| {
                    stale.get(copy).is_none_or(|&level| level == Level::None)
                        && self.replaced_since(members, replacing, (*copy, at), Replacers::Any)
                            == Level::None
                })
            {
                given.push((at, Rc::clone(path), ty));
            }
        }
        given
    }

    /// Notes which of the arrays an `every` narrows no test
    /// shows to be arrays where they are read.
    fn note_unfounded(&mut self, members: &mut Members) {
        let mut unfounded = FxHashSet::default();
        for (_, array) in members.everies.clone() {
            let Some(path) = members.paths.get(&array).cloned() else {
                continue;
            };
            // (With no cast, what has the prelude's `every` is an array.)
            if !self.is_cast(array, &members.cast) {
                continue;
            }
            let flow = get_flow_node_of_node(self.ast, array);
            let is_array = self
                .held_at(members, array, flow)
                .is_some_and(|held| self.is_array(held));
            if !is_array {
                unfounded.insert(path);
            }
        }
        members.unfounded = unfounded;
    }

    /// Whether `guarded` is what a guard says of an array whatever it holds
    /// (`Array.isArray`), which a `readonly` one is too.
    fn is_any_array(&mut self, guarded: TypeId) -> bool {
        self.checker.is_array_type(guarded)
            && self
                .checker
                .type_arguments_of(guarded)
                .to_vec()
                .into_iter()
                .all(|element| {
                    self.checker
                        .ty(element)
                        .flags
                        .intersects(TypeFlags::ANY_OR_UNKNOWN)
                })
    }

    /// Whether every value of the type `ty` is an array.
    fn is_array(&mut self, ty: TypeId) -> bool {
        self.parts_of(ty, TypeFlags::UNION).into_iter().all(|part| {
            self.parts_of(part, TypeFlags::INTERSECTION)
                .into_iter()
                .any(|part| self.checker.is_array_or_tuple_type(part))
        })
    }

    /// Adds the name `symbol` of what is at `path` of the value.
    fn name(&self, names: &mut Names, symbol: SymbolId, path: Path) {
        names.spelled.insert(self.checker.sym(symbol).name);
        names.paths.insert(symbol, path);
    }

    /// Adds the names that the `const` declaration `declaration` gives the
    /// value or parts of it.
    fn name_parts(
        &mut self,
        declaration: Node,
        this: bool,
        names: &mut Names,
        cast: &mut FxHashSet<SymbolId>,
    ) {
        let ast = self.ast;
        let value = declaration.initializer(ast);
        let Some(path) = self.path_of(value, this, names, true) else {
            return;
        };
        let is_cast = self.is_cast(value, cast);
        let of = self.root_of(value, names);
        let of = (of != SymbolId::NIL && names.paths.get(&of).is_some_and(|of| !of.is_empty()))
            .then(|| self.checker.sym(of).value_declaration);
        let mut stack = vec![(declaration, path)];
        while let Some((declaration, path)) = stack.pop() {
            let name = declaration.name(ast);
            if name.kind(ast) == SyntaxKind::Identifier {
                names.read_of.extend(of.map(|of| (declaration, of)));
                self.name(names, declaration.symbol(ast), path);
                if is_cast {
                    cast.insert(declaration.symbol(ast));
                }
                continue;
            }
            if path.len() >= DEPTH {
                continue;
            }
            // (An array's pattern takes what an array has at each place; another
            // iterable's own members are none of what it gives.)
            if name.kind(ast) == SyntaxKind::ArrayBindingPattern {
                if declaration.initializer(ast) == value && self.is_all_array(value) {
                    for (place, element) in name.elements(ast).iter().enumerate() {
                        if element.kind(ast) == SyntaxKind::BindingElement
                            && element.name(ast).is_some()
                            && element.dot_dot_dot_token(ast).is_nil()
                            && element.initializer(ast).is_nil()
                        {
                            let part = ast.names.intern(&place.to_string());
                            stack.push((element, path.iter().copied().chain([part]).collect()));
                        }
                    }
                }
                continue;
            }
            if name.kind(ast) != SyntaxKind::ObjectBindingPattern {
                continue;
            }
            for element in name.elements(ast).iter() {
                if element.dot_dot_dot_token(ast).is_some() || element.initializer(ast).is_some() {
                    continue;
                }
                let (part, known) = self.checker.get_accessed_property_name(element);
                if known {
                    stack.push((element, path.iter().copied().chain([part]).collect()));
                }
            }
        }
    }

    /// Whether the type of the expression `value` is an array's or a tuple's.
    fn is_all_array(&mut self, value: Node) -> bool {
        self.type_of(value)
            .is_some_and(|ty| self.checker.is_array_or_tuple_type(ty))
    }

    /// Whether the type of the path `value` is what a cast says, of it, of
    /// what holds it, or of one of the names `cast` it starts at.
    fn is_cast(&mut self, value: Node, cast: &FxHashSet<SymbolId>) -> bool {
        let ast = self.ast;
        let mut at = value;
        loop {
            match at.kind(ast) {
                SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => return true,
                SyntaxKind::Identifier => {
                    let symbol = self.checker.get_resolved_symbol(at);
                    return cast.contains(&symbol);
                }
                SyntaxKind::ThisKeyword => return false,
                _ => at = at.expression(ast),
            }
        }
    }

    /// The path of the expression `node` from the value, if it is one:
    /// through the parentheses, `!` and casts of what a member is read of,
    /// and, for the value of a `const` (`through`), those around it too.
    fn path_of(&mut self, node: Node, this: bool, names: &Names, through: bool) -> Option<Path> {
        let ast = self.ast;
        let mut parts = Vec::new();
        let mut at = node;
        let root = loop {
            if at.is_nil() || parts.len() > DEPTH {
                return None;
            }
            if names.read_as.contains(&at) {
                break Rc::from([]);
            }
            match at.kind(ast) {
                SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
                    if at != node || through =>
                {
                    at = at.expression(ast);
                }
                SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SatisfiesExpression
                    if at != node || through =>
                {
                    at = at.expression(ast);
                }
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    let (name, known) = self.checker.get_accessed_property_name(at);
                    if !known {
                        return None;
                    }
                    parts.push(name);
                    at = at.expression(ast);
                }
                SyntaxKind::ThisKeyword if this => break Rc::from([]),
                SyntaxKind::Identifier => {
                    // (A property's name is written as a name may be.)
                    let parent = at.parent(ast);
                    if !names.spelled.contains(&at.text_name(ast))
                        || (parent.kind(ast) == SyntaxKind::PropertyAccessExpression
                            && parent.name(ast) == at)
                    {
                        return None;
                    }
                    let symbol = self.checker.get_resolved_symbol(at);
                    break Rc::clone(names.paths.get(&symbol)?);
                }
                _ => return None,
            }
        };
        if parts.is_empty() {
            return Some(root);
        }
        let path: Path = root
            .iter()
            .copied()
            .chain(parts.into_iter().rev())
            .collect();
        (path.len() <= DEPTH).then_some(path)
    }

    /// The symbol of the name the path `read` starts at; none of `this`, nor of
    /// a read of the value that is no name.
    fn root_of(&mut self, read: Node, names: &Names) -> SymbolId {
        let ast = self.ast;
        let mut at = read;
        while !matches!(
            at.kind(ast),
            SyntaxKind::Identifier | SyntaxKind::ThisKeyword
        ) {
            if names.read_as.contains(&at) {
                return SymbolId::NIL;
            }
            at = at.expression(ast);
        }
        if at.kind(ast) == SyntaxKind::ThisKeyword {
            return SymbolId::NIL;
        }
        self.checker.get_resolved_symbol(at)
    }

    /// Whether the value is of the type `ty` on each way to `flow` past
    /// which `value` has its outcome (where it is given); otherwise the first
    /// member that is not shown to be of its type, if one is to be named.
    pub(super) fn shown(
        &mut self,
        members: &mut Members,
        flow: FlowNodeId,
        value: Option<(Node, bool)>,
        ty: TypeId,
    ) -> Result<(), Option<Unshown>> {
        if members.paths.is_empty() {
            return Err(None);
        }
        // (What a write puts in a member that is of its type, is.)
        members.floor = Level::May;
        if members.undone.undoes_all(members.floor) {
            let reads_member = members.reads.keys().any(|path| !path.is_empty());
            let writer = members
                .undone
                .writers()
                .first()
                .copied()
                .filter(|_| reads_member);
            return Err(writer.map(Unshown::Writer));
        }
        // (Each `||` of a chain of `&&` doubles the ways, which most types
        // need not be asked of apart: joined first.)
        members.joined = false;
        members.apart = 1;
        let joined = self.is_shown_on_each_way(members, flow, value, ty);
        members.apart = WAYS;
        if joined.is_ok() || !members.joined {
            return joined;
        }
        self.is_shown_on_each_way(members, flow, value, ty)
    }

    fn is_shown_on_each_way(
        &mut self,
        members: &mut Members,
        flow: FlowNodeId,
        value: Option<(Node, bool)>,
        ty: TypeId,
    ) -> Result<(), Option<Unshown>> {
        let ways = match value {
            Some((value, outcome)) => self.ways(members, flow, value, outcome, 0),
            None => ways_joined(self.ast, flow, members),
        };
        for flow in ways {
            let asked = Asked {
                flow,
                past: [None; 2],
                path: &[],
                held: None,
            };
            let Err(unshown) = self.is_shown(members, asked, ty, false) else {
                continue;
            };
            // (What the body tests again may rule out what is left, and what is
            // left then is what no test shows.)
            let element = members.take_unshown();
            let by_names = self.aside(members, |rules, members| {
                let known = rules.names_known(members, flow);
                if known.is_empty() {
                    return Err(None);
                }
                let shown = rules.supposing(members, known, |rules, members| {
                    rules.is_shown(members, asked, ty, false)
                });
                // (Where the steps are spent, what is left is none that no test shows.)
                if members.is_spent() {
                    members.take_unshown();
                }
                shown.map_err(|left| left.filter(|_| !members.is_spent()))
            });
            if let Err(left) = by_names
                && !self.is_ruled_out(members, flow)
            {
                let by_names = members.take_unshown();
                return Err(by_names.or(left).or(element).or(unshown));
            }
        }
        Ok(())
    }

    /// What `ask`, which supposes something of the ways back, tells by the steps
    /// left to that.
    fn aside<T>(
        &mut self,
        members: &mut Members,
        ask: impl FnOnce(&mut Self, &mut Members) -> T,
    ) -> T {
        if members.is_aside {
            return ask(self, members);
        }
        members.is_aside = true;
        std::mem::swap(&mut members.steps, &mut members.aside);
        let told = ask(self, members);
        std::mem::swap(&mut members.steps, &mut members.aside);
        members.is_aside = false;
        told
    }

    /// What `ask` tells where `known` is supposed too.
    fn supposing<T>(
        &mut self,
        members: &mut Members,
        known: Vec<Rc<Supposition>>,
        ask: impl FnOnce(&mut Self, &mut Members) -> T,
    ) -> T {
        let held = members.supposed.clone();
        members.supposed.extend(known);
        let told = ask(self, members);
        members.supposed = held;
        told
    }

    /// Whether the value or member asked about is of the type `ty`, or, an
    /// `optional` member, is absent.
    fn is_shown(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        ty: TypeId,
        optional: bool,
    ) -> Result<(), Option<Unshown>> {
        let unshown = match self.is_shown_there(members, asked, ty) {
            Ok(()) => return Ok(()),
            Err(unshown) => unshown,
        };
        if optional && self.is_there(members, asked, false)
            || self.checker.ty(ty).flags.intersects(TypeFlags::UNKNOWN)
                && self.is_there(members, asked, true)
            || self.is_shown_by_ways(members, asked, ty, optional)
        {
            return Ok(());
        }
        Err(unshown)
    }

    /// Whether each way to the flow asked about passes a test of the value or
    /// member asked about, or of a member of it, by which it is of one of
    /// the types the union `ty` joins, or absent, with what the tests every
    /// way passes show.
    fn is_shown_by_ways(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        ty: TypeId,
        optional: bool,
    ) -> bool {
        if !optional
            && !self.checker.ty(ty).flags.intersects(TypeFlags::UNION)
            && !passes_tests(&members.supposed)
        {
            return false;
        }
        // (Each way that passes the first place passes one of the second.)
        let first = asked.past[0];
        if asked.past[1].is_some() {
            return false;
        }
        // (A loop that has ended tells of an array.)
        let asks_loops = std::mem::replace(&mut members.asks_loops, true);
        let held: Vec<usize> = members.supposed.iter().map(|one| one.id()).collect();
        let is_shown = self.every_way(members, asked.flow, &mut |rules, members, at, tested, _| {
            // (The flow asked about is asked again too: only what is supposed
            // at both, and not what is known of a name on the way.)
            members.supposed.retain(|one| held.contains(&one.id()));
            rules.reads(members, tested, asked.path)
                && rules
                    .is_shown(
                        members,
                        Asked {
                            past: match first {
                                None => [Some(at), None],
                                Some(_) => [first, Some(at)],
                            },
                            ..asked
                        },
                        ty,
                        optional,
                    )
                    .is_ok()
        });
        members.asks_loops = asks_loops;
        is_shown
    }

    /// Whether the expression `tested` reads the member `path` of the value,
    /// or a member of it, or asks whether it is there (`"id" in v`).
    fn reads(&mut self, members: &mut Members, tested: Node, path: &[Name]) -> bool {
        let ast = self.ast;
        let mut tested = tested;
        // (What a `forEach` gave the name `tested`.)
        if tested.kind(ast) == SyntaxKind::Identifier
            && members.has_names
            && let Some(turned) = self.assigned(members).turned_by(tested)
        {
            tested = turned.call;
        }
        let mut stack = vec![tested];
        while let Some(node) = stack.pop() {
            if is_function_like(ast, node) || !members.take() {
                continue;
            }
            // (The name of a list stands for the object that it was made of.)
            let read = self
                .list_named(members, node)
                .map_or(node, |list| list.read);
            if members
                .path(read)
                .is_some_and(|read| read.starts_with(path))
                || path
                    .split_last()
                    .is_some_and(|(name, holder)| self.asks_for(members, node, name, holder))
            {
                return true;
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        false
    }

    /// The types that the value or member asked about has at the places asked
    /// about, by each read of it.
    fn held_there(&mut self, members: &mut Members, asked: Asked<'_>, ty: TypeId) -> Vec<TypeId> {
        let mut held: Vec<TypeId> = asked.held.into_iter().collect();
        let reads = members.reads.get(asked.path).cloned().unwrap_or_default();
        for flow in asked.places() {
            for &read in &reads {
                if let Some(ty) = self.held_at(members, read, flow) {
                    held.push(ty);
                }
            }
            if asked.path.is_empty()
                && let Some(reference) = members.subject.reference
            {
                let declared = members.subject.declared;
                held.extend(self.walked(members, reference, (declared, declared), flow));
            }
        }
        if !asked.path.is_empty() && self.checker.ty(ty).flags.intersects(TypeFlags::UNKNOWN) {
            // (A read of a member that is missing is `undefined`.)
            held.retain(|&held| !self.checker.has_type_facts(held, TypeFacts::EQ_UNDEFINED));
        }
        held
    }

    /// Whether what is held at the places asked about is of the type `ty`.
    fn is_shown_there(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        ty: TypeId,
    ) -> Result<(), Option<Unshown>> {
        let ast = self.ast;
        let mut held = self.held_there(members, asked, ty);
        if held.iter().any(|&held| self.is_of(held, ty)) {
            return Ok(());
        }
        let mut member = members.subject.name.clone();
        for part in asked.path {
            member.push('.');
            member.push_str(ast.names.text(part));
        }
        let unshown = (!asked.path.is_empty()).then_some(Unshown::Member { member, wanted: ty });
        if asked.path.len() >= DEPTH {
            return Err(unshown);
        }
        if !held.iter().any(|&held| self.is_object(held)) {
            // (`u !== null` leaves an `unknown` that may be `undefined`; an
            // `unknown` that nothing tested stays one.)
            let present = held.iter().find_map(|&held| {
                if self.checker.ty(held).flags.intersects(TypeFlags::UNKNOWN) {
                    return None;
                }
                let present = self.checker.get_non_nullable_type(held);
                self.is_object(present).then_some(present)
            });
            match present {
                Some(present) if self.is_read_through(members, asked) => held.push(present),
                _ => return Err(unshown),
            }
        }
        let targets = self.parts_of(ty, TypeFlags::UNION);
        if targets
            .iter()
            .any(|&target| self.is_tuple_by_elements(members, asked, &held, target))
        {
            return Ok(());
        }
        if self.is_shown_by_elements(members, asked, &held, &targets) {
            return Ok(());
        }
        let one = targets.len() == 1;
        let mut first = None;
        for &target in &targets {
            match self.has_parts(members, asked, &held, target, None) {
                Ok(()) => return Ok(()),
                // (Of several types, none is the one the body means.)
                Err(inner) if one => first = inner,
                Err(_) => {}
            }
        }
        if !one
            && (self.is_shown_by_kinds(members, asked, &held, &targets)
                || self.is_shown_of_each(members, asked, &held, &targets))
        {
            return Ok(());
        }
        Err(first.or(unshown))
    }

    /// Whether the value asked about, of each of the types `held`, is of the
    /// tuple `ty`, of required elements alone, by its length and each element.
    fn is_tuple_by_elements(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        held: &[TypeId],
        ty: TypeId,
    ) -> bool {
        if !self.checker.is_tuple_type(ty)
            || !held.iter().any(|&held| self.is_array(held))
            || asked.path.len() >= DEPTH
        {
            return false;
        }
        let elements = self.checker.type_arguments_of(ty).to_vec();
        let length = self.ast.names.intern("length");
        let counted = self.member_of(ty, length);
        let Some(counted) = counted.filter(|&counted| {
            self.checker
                .ty(counted)
                .flags
                .intersects(TypeFlags::NUMBER_LITERAL)
        }) else {
            return false;
        };
        let mut parts = vec![(length, counted)];
        for (index, element) in elements.into_iter().enumerate() {
            let name = self.ast.names.intern(&index.to_string());
            parts.push((name, element));
        }
        parts.into_iter().all(|(name, wanted)| {
            let path: Vec<Name> = asked.path.iter().copied().chain([name]).collect();
            let known = held.iter().find_map(|&held| self.known_member(held, name));
            let part = Asked {
                path: &path,
                held: known,
                ..asked
            };
            // (An element is there by the length.)
            members.take()
                && (self.checker.ty(wanted).flags.intersects(TypeFlags::UNKNOWN)
                    || self.is_shown(members, part, wanted, false).is_ok())
        })
    }

    /// Whether each way to a place asked about passes a test that reads a
    /// member of the value asked about (`typeof u.id === "number"`), which
    /// throws where it is `null` or `undefined`: `u?.id` does not.
    fn is_read_through(&mut self, members: &mut Members, asked: Asked<'_>) -> bool {
        let ast = self.ast;
        asked.places().any(|flow| {
            self.every_way(members, flow, &mut |_, members, _, tested, _| {
                let mut stack = vec![tested];
                while let Some(node) = stack.pop() {
                    if !members.take() {
                        return false;
                    }
                    match node.kind(ast) {
                        SyntaxKind::ParenthesizedExpression | SyntaxKind::TypeOfExpression => {
                            stack.push(node.expression(ast));
                        }
                        SyntaxKind::PrefixUnaryExpression => stack.push(node.operand(ast)),
                        // (Both sides are read.)
                        SyntaxKind::BinaryExpression
                            if matches!(
                                node.operator_token(ast).kind(ast),
                                SyntaxKind::EqualsEqualsEqualsToken
                                    | SyntaxKind::ExclamationEqualsEqualsToken
                                    | SyntaxKind::EqualsEqualsToken
                                    | SyntaxKind::ExclamationEqualsToken
                            ) =>
                        {
                            stack.push(node.left(ast));
                            stack.push(node.right(ast));
                        }
                        SyntaxKind::PropertyAccessExpression
                        | SyntaxKind::ElementAccessExpression
                            if !is_optional_chain(ast, node)
                                && members
                                    .path(node.expression(ast))
                                    .is_some_and(|of| **of == *asked.path) =>
                        {
                            return true;
                        }
                        _ => {}
                    }
                }
                false
            })
        })
    }

    /// Whether the value asked about, an object of each of the types `held`,
    /// is of each type that `target` intersects, its member `but` aside.
    fn has_parts(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        held: &[TypeId],
        target: TypeId,
        but: Option<Name>,
    ) -> Result<(), Option<Unshown>> {
        for part in self.parts_of(target, TypeFlags::INTERSECTION) {
            if !held.iter().any(|&held| self.is_of(held, part)) {
                self.has_members(members, asked, held, part, but)?;
            }
        }
        Ok(())
    }

    /// Whether the value asked about is of one of the types `targets` by
    /// each value a member that tells them apart may have there (`case "a":
    /// case "b":` of the `kind` of two types): for each, one of the types
    /// that has it, by its other members.
    fn is_shown_by_kinds(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        held: &[TypeId],
        targets: &[TypeId],
    ) -> bool {
        let Some(&first) = targets.first() else {
            return false;
        };
        for property in self.checker.get_properties_of_type(first).to_vec() {
            let wanted = self.checker.get_type_of_symbol(property);
            if !self.checker.ty(wanted).flags.intersects(TypeFlags::UNIT) {
                continue;
            }
            let name = self.checker.sym(property).name;
            let path: Path = asked.path.iter().copied().chain([name]).collect();
            let reads = members.reads.get(&path).cloned().unwrap_or_default();
            for (flow, read) in asked
                .places()
                .flat_map(|flow| reads.iter().map(move |&read| (flow, read)))
            {
                let Some(told) = self.held_at(members, read, flow) else {
                    continue;
                };
                let kinds = self.parts_of(told, TypeFlags::UNION);
                if kinds.iter().all(|&kind| {
                    self.checker.ty(kind).flags.intersects(TypeFlags::UNIT)
                        && self.is_shown_of_kind(members, asked, held, targets, (name, kind))
                }) {
                    return true;
                }
            }
        }
        false
    }

    /// Whether the value asked about is of one of the types `targets` whichever
    /// member it is of a union that one of `held` is (`(A | B) & { id: string }`
    /// of an `A | B` by a test of its `id`), by what this one gives and the
    /// tests.
    fn is_shown_of_each(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        held: &[TypeId],
        targets: &[TypeId],
    ) -> bool {
        // (Of what tests alone make a union, each member tells no more.)
        let declared = if asked.path.is_empty() {
            Some(members.subject.declared)
        } else {
            asked.held
        };
        let Some(declared) = declared else {
            return false;
        };
        let declared = self.parts_of(declared, TypeFlags::UNION);
        held.iter().any(|&union| {
            let parts = self.parts_of(union, TypeFlags::UNION);
            parts.len() > 1
                && parts.iter().all(|part| declared.contains(part))
                && parts.into_iter().all(|part| {
                    let mut alone = held.to_vec();
                    alone.retain(|&other| other != union);
                    alone.push(part);
                    targets.iter().any(|&target| {
                        members.take()
                            && self.checker.are_types_comparable(part, target)
                            && self.has_parts(members, asked, &alone, target, None).is_ok()
                    })
                })
        })
    }

    /// Whether the value asked about is of one of the types `targets`, by its
    /// other members, where its member `name` is the one value `kind`: by the
    /// tests on every way there, or on those that such a value takes.
    fn is_shown_of_kind(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        held: &[TypeId],
        targets: &[TypeId],
        (name, kind): (Name, TypeId),
    ) -> bool {
        let mut of_kind = Vec::new();
        for &target in targets {
            if !members.take() {
                return false;
            }
            if self
                .member_of(target, name)
                .is_some_and(|of| self.is_of(kind, of))
            {
                of_kind.push(target);
            }
        }
        let mut has_one = |rules: &mut Self, members: &mut Members| {
            of_kind.iter().any(|&target| {
                rules
                    .has_parts(members, asked, held, target, Some(name))
                    .is_ok()
            })
        };
        if has_one(self, members) {
            return true;
        }
        let path: Path = asked.path.iter().copied().chain([name]).collect();
        self.aside(members, |rules, members| {
            rules
                .supposing_kind(members, asked.flow, &path, kind)
                .is_some_and(|known| rules.supposing(members, vec![known], has_one))
        })
    }

    /// Whether each member of the object type `ty`, but one named `but`, is
    /// shown of the value asked about, an object of each of the types
    /// `held`.
    fn has_members(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        held: &[TypeId],
        ty: TypeId,
        but: Option<Name>,
    ) -> Result<(), Option<Unshown>> {
        let Some(properties) = self.members_beside(members, asked, held, ty) else {
            return Err(None);
        };
        for property in properties {
            if !members.take() {
                return Err(None);
            }
            let data = self.checker.sym(property);
            let (name, optional) = (data.name, data.flags.intersects(SymbolFlags::OPTIONAL));
            if but == Some(name) {
                continue;
            }
            let wanted = self.checker.get_type_of_symbol(property);
            // (Any value is an `unknown`: what is asked is that there is one.)
            if self.checker.ty(wanted).flags.intersects(TypeFlags::UNKNOWN)
                && (optional || held.iter().any(|&held| self.declares(held, name)))
            {
                continue;
            }
            let known = held.iter().find_map(|&held| self.known_member(held, name));
            let path: Vec<Name> = asked.path.iter().copied().chain([name]).collect();
            let member = Asked {
                path: &path,
                held: known,
                ..asked
            };
            self.is_shown(members, member, wanted, optional)?;
            // (A member that is deleted reads as an `undefined` that its type
            // may take, and is not there.)
            if !optional
                && members.undone.removes(name)
                && self.checker.has_type_facts(wanted, TypeFacts::EQ_UNDEFINED)
                && !self.is_there(members, member, true)
            {
                let of = members.subject.name.clone();
                let member = path.iter().fold(of, |member, part| {
                    format!("{member}.{}", self.ast.names.text(part))
                });
                return Err(Some(Unshown::Member { member, wanted }));
            }
        }
        Ok(())
    }

    /// The members by which an object of each of the types `held` is of the
    /// object type `ty`: every one of a type that is its members alone; of
    /// an interface that extends another type, its own and its bases', but
    /// those of a base that one of `held` already is (`interface Failed
    /// extends Error { code: string }`, of an `Error`). None where no
    /// members make a value of the type.
    fn members_beside(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        held: &[TypeId],
        ty: TypeId,
    ) -> Option<Vec<SymbolId>> {
        let mut properties = Vec::new();
        let mut bases = vec![ty];
        while let Some(at) = bases.pop() {
            if !members.take() {
                return None;
            }
            if at != ty && held.iter().any(|&held| self.is_of(held, at)) {
                continue;
            }
            if !self.has_only_members(at) || !self.has_index_values(members, asked, held, at) {
                return None;
            }
            let all = self.checker.get_properties_of_type(at).to_vec();
            if !self.has_apart_member(at) {
                properties.extend(all);
                continue;
            }
            let data = self.checker.ty(at);
            let symbol = data.symbol;
            if !data.object_flags.intersects(ObjectFlags::INTERFACE)
                || !self.checker.type_arguments_of(at).is_empty()
            {
                return None;
            }
            properties.extend(
                all.into_iter()
                    .filter(|&property| self.checker.sym(property).parent == symbol),
            );
            bases.extend(self.checker.get_base_types(at));
        }
        Some(properties)
    }

    /// Whether `node` asks whether the member `holder` of the value has one
    /// named `name`.
    fn asks_for(&self, members: &Members, node: Node, name: &Name, holder: &[Name]) -> bool {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::BinaryExpression
            || node.operator_token(ast).kind(ast) != SyntaxKind::InKeyword
        {
            return false;
        }
        let key = skip_parentheses(ast, node.left(ast));
        let mut of = skip_parentheses(ast, node.right(ast));
        while matches!(
            of.kind(ast),
            SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SatisfiesExpression
        ) {
            of = skip_parentheses(ast, of.expression(ast));
        }
        matches!(
            key.kind(ast),
            SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
        ) && key.text(ast) == ast.names.text(name)
            && members.path(of).is_some_and(|of| **of == *holder)
    }

    /// Whether each way to a place asked about passes a test that what holds
    /// the member asked about has one of its name (`"name" in v`), `there`,
    /// or has none.
    fn is_there(&mut self, members: &mut Members, asked: Asked<'_>, there: bool) -> bool {
        let Some((name, holder)) = asked.path.split_last() else {
            return false;
        };
        asked.places().any(|flow| {
            self.every_way(members, flow, &mut |rules, members, _, tested, outcome| {
                let (at, outcome) = past_negations(rules.ast, tested, outcome);
                outcome == Some(there) && rules.asks_for(members, at, name, holder)
            })
        })
    }

    /// Whether each way to `flow` past which `value` has its outcome (where
    /// they are given) passes a test that no value of the
    /// type `ty` passes so, or is one `is_empty` says no such value takes.
    pub(super) fn excluded(
        &mut self,
        members: &mut Members,
        flow: FlowNodeId,
        value: Option<(Node, bool)>,
        ty: TypeId,
        is_empty: &mut dyn FnMut(&mut Self, &mut Writes, FlowNodeId) -> bool,
    ) -> bool {
        // (A write of a value of the member's type may make the value one of
        // the predicate's, where a test before it found none.)
        members.floor = Level::Touches;
        if members.paths.is_empty() {
            return false;
        }
        if self.excluded_past(members, flow, value, ty, is_empty) {
            return true;
        }
        // (Where no write makes it one, a value that is one past them all was
        // one at each test.)
        if members.undone.is_ignored()
            || members.undone.undoes_nothing()
            || !members.undone.never_fills()
        {
            return false;
        }
        members.undone.ignore(true);
        let is_excluded = self.excluded_past(members, flow, value, ty, is_empty);
        members.undone.ignore(false);
        is_excluded
    }

    /// [`Self::excluded`], by what the writes that count now leave.
    fn excluded_past(
        &mut self,
        members: &mut Members,
        flow: FlowNodeId,
        value: Option<(Node, bool)>,
        ty: TypeId,
        is_empty: &mut dyn FnMut(&mut Self, &mut Writes, FlowNodeId) -> bool,
    ) -> bool {
        if members.undone.undoes_all(members.floor) {
            return false;
        }
        let ways = match value {
            Some((value, outcome)) => self.ways(members, flow, value, outcome, 0),
            None => vec![flow],
        };
        let parts = self.parts_of(ty, TypeFlags::UNION);
        let (objects, rest): (Vec<TypeId>, Vec<TypeId>) = parts
            .into_iter()
            .partition(|&part| self.checker.ty(part).flags.intersects(TypeFlags::OBJECT));
        let mut asked = objects;
        if !rest.is_empty() {
            asked.push(self.checker.get_union_type(&rest));
        }
        ways.into_iter().all(|flow| {
            let is_refuted = |rules: &mut Self, members: &mut Members| {
                asked.iter().all(|&ty| {
                    rules.every_way(members, flow, &mut |rules, members, at, tested, outcome| {
                        rules.refutes(members, at, (tested, outcome), ty)
                    })
                })
            };
            if is_refuted(self, members) || is_empty(self, &mut members.undone, flow) {
                return true;
            }
            self.aside(members, |rules, members| {
                let known = rules.names_known(members, flow);
                !known.is_empty() && rules.supposing(members, known, is_refuted)
            })
        })
    }

    /// The type of what `read`, a path of the value, is at `at`, where the
    /// value is of the type `ty`.
    fn left_at(
        &mut self,
        members: &mut Members,
        read: Node,
        at: FlowNodeId,
        ty: TypeId,
    ) -> Option<TypeId> {
        let path = members.path(read).cloned()?;
        let mut said = ty;
        for (index, &name) in path.iter().enumerate() {
            said = match self.member_of(said, name) {
                Some(member) => member,
                // (What holds it may be `null`, or of a type without it,
                // that the tests of it rule out at `at`.)
                None => {
                    let holder = path.get(..index)?;
                    said = self.left_by_reads(members, holder, said, at)?;
                    self.member_of(said, name)?
                }
            };
        }
        let left = self.left_by_reads(members, &path, said, at)?;
        // (An array is none of its records: row `record-guard-array`, O-208.)
        Some(self.but_array_records(left, said))
    }

    /// What the tests of each read of `path` leave at `at` of a value of the
    /// type `said`.
    fn left_by_reads(
        &mut self,
        members: &mut Members,
        path: &[Name],
        said: TypeId,
        at: FlowNodeId,
    ) -> Option<TypeId> {
        let mut left = said;
        for read in members.reads.get(path).cloned().unwrap_or_default() {
            if self.is_never(left) {
                break;
            }
            if members.is_stale(read) {
                continue;
            }
            left = self.left_by_read(members, read, left, at)?;
        }
        Some(left)
    }

    /// What the tests of `read` leave at `at` of a value of the type `said`.
    /// A walk of a union that meets the declaration of the name read takes
    /// out the members its initializer's type is not assignable to, though
    /// the value may be one (a `string` that `x as {}` holds): there each
    /// member is asked apart, which is reduced by no declaration.
    fn left_by_read(
        &mut self,
        members: &mut Members,
        read: Node,
        said: TypeId,
        at: FlowNodeId,
    ) -> Option<TypeId> {
        if !self.is_reduced_where_declared(read, said) {
            return self.walked(members, read, (said, said), at);
        }
        let mut left = Vec::new();
        for part in self.parts_of(said, TypeFlags::UNION) {
            left.push(self.walked(members, read, (part, part), at)?);
        }
        Some(self.checker.get_union_type(&left))
    }

    /// Whether the declaration of the name `read` may take a member out of
    /// the union `said`: not where it is a `const` of no written type whose
    /// value's type leaves the union as it is, nor of a parameter.
    fn is_reduced_where_declared(&mut self, read: Node, said: TypeId) -> bool {
        let ast = self.ast;
        if read.kind(ast) != SyntaxKind::Identifier
            || !self.checker.ty(said).flags.intersects(TypeFlags::UNION)
        {
            return false;
        }
        let symbol = self.checker.get_resolved_symbol(read);
        let declaration = self.checker.sym(symbol).value_declaration;
        if declaration.is_nil() || declaration.kind(ast) == SyntaxKind::Parameter {
            return false;
        }
        if declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.type_(ast).is_some()
        {
            return true;
        }
        let given = self.checker.get_type_of_symbol(symbol);
        self.checker.get_assignment_reduced_type(said, given) != said
    }

    /// Whether no value of the type `ty` gives the test `tested` the outcome
    /// it has at `at`, the flow after it.
    fn refutes(
        &mut self,
        members: &mut Members,
        at: FlowNodeId,
        (tested, outcome): (Node, Option<bool>),
        ty: TypeId,
    ) -> bool {
        let ast = self.ast;
        if self.elements_refute(members, at, (tested, outcome), ty) {
            return true;
        }
        // (A guard is `false` of no value of its type, and every object is
        // of a type that says nothing of one, `isRecord(v)`, which
        // TypeScript takes out of no interface.)
        if let Some((argument, guarded)) = self.guard_of(tested, outcome)
            && let Some(left) = self.left_at(members, argument, at, ty)
            && (self.is_of(left, guarded) || self.is_any_array(guarded) && self.is_array(left))
        {
            return true;
        }
        let (named, outcome) = past_negations(ast, tested, outcome);
        if named.kind(ast) == SyntaxKind::Identifier
            && let Some(outcome) = outcome
            && let Some(condition) = self.tested_by(members, named)
        {
            // (Each way the condition of that name has the outcome, asked
            // of its own tests alone.)
            let ways = self.ways(members, at, condition, outcome, 1);
            let given_at = members.given_at.replace(at);
            let is_refuted = ways.into_iter().all(|flow| {
                self.every_way(members, flow, &mut |rules, members, at, tested, outcome| {
                    rules.refutes(members, at, (tested, outcome), ty)
                })
            });
            members.given_at = given_at;
            return is_refuted;
        }
        let mut stack = vec![tested];
        while let Some(node) = stack.pop() {
            if is_function_like(ast, node) {
                continue;
            }
            if self
                .left_at(members, node, at, ty)
                .is_some_and(|left| self.is_never(left))
                || self.is_no_key(members, node, at)
            {
                return true;
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        false
    }

    /// Whether the tests before `at` leave nothing of the name `read`, which
    /// the pattern that names the value asked about gives the key beside it
    /// (`([key, value]) => typeof key === "string" && ...` of
    /// `Object.entries(v)`).
    fn is_no_key(&mut self, members: &mut Members, read: Node, at: FlowNodeId) -> bool {
        let ast = self.ast;
        let Some(value) = members
            .subject
            .reference
            .map(|reference| reference.parent(ast))
            .filter(|value| value.kind(ast) == SyntaxKind::BindingElement)
        else {
            return false;
        };
        if read.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let symbol = self.checker.get_resolved_symbol(read);
        let key = self.checker.sym(symbol).value_declaration;
        if key.is_nil()
            || key == value
            || key.parent(ast) != value.parent(ast)
            || self.checker.is_symbol_assigned(symbol)
        {
            return false;
        }
        let of_key = self.checker.get_type_of_symbol(symbol);
        self.walked(members, read, (of_key, of_key), at)
            .is_some_and(|left| self.is_never(left))
    }

    /// The argument and the type of the guard whose call the test `tested` of
    /// the outcome `outcome` is, where the guard is `false`.
    fn guard_of(&mut self, tested: Node, outcome: Option<bool>) -> Option<(Node, TypeId)> {
        let ast = self.ast;
        let (call, outcome) = past_negations(ast, tested, outcome);
        if outcome != Some(false) || call.kind(ast) != SyntaxKind::CallExpression {
            return None;
        }
        let signature = self.checker.get_resolved_signature_exported(call);
        let predicate = self.checker.get_type_predicate_of_signature(signature);
        if predicate == TypePredicateId::NIL {
            return None;
        }
        let predicate = self.checker.pred(predicate);
        if predicate.kind != TypePredicateKind::IDENTIFIER {
            return None;
        }
        let guarded = predicate.t;
        let index = usize::try_from(predicate.parameter_index).ok()?;
        let argument = call.arguments(ast).iter().nth(index)?;
        Some((skip_parentheses(ast, argument), guarded))
    }

    /// Whether each way from the function's start to `flow` passes a test
    /// `tells` says yes of: given the flow node past the test, the tested
    /// expression, and its outcome (none of a `switch`'s; nor of a loop over
    /// elements that has ended, which is asked about by `asks_loops`).
    fn every_way(
        &mut self,
        members: &mut Members,
        flow: FlowNodeId,
        tells: &mut dyn FnMut(&mut Self, &mut Members, FlowNodeId, Node, Option<bool>) -> bool,
    ) -> bool {
        let ast = self.ast;
        let held = members.supposed.clone();
        // (Each node, with the `finally`s passed, whether it is met within the
        // loop whose start it is, and what is supposed there.)
        let mut asked: Vec<Vec<Rc<Supposition>>> = vec![held.clone()];
        let mut indexes: FxHashMap<Vec<usize>, usize> = FxHashMap::default();
        let mut met_at: FxHashSet<(FlowNodeId, Past, bool, usize)> = FxHashSet::default();
        let mut ways = Ways::default();
        let mut stack = vec![(flow, Past::default(), false, 0)];
        let mut is_told = true;
        while let Some((at, ended, within, index)) = stack.pop() {
            if !met_at.insert((at, ended.clone(), within, index)) {
                continue;
            }
            let known = asked.get(index).cloned().unwrap_or_default();
            let mut index_of = |fewer: Vec<Rc<Supposition>>| {
                let next = asked.len();
                let ids = fewer.iter().map(|one| one.id()).collect();
                let index = *indexes.entry(ids).or_insert(next);
                if index == next {
                    asked.push(fewer);
                }
                index
            };
            match met_by(&known, at) {
                Met::RuledOut => continue,
                // (A write right past the name's value, or in it.)
                _ if members.undone.cuts(at, members.floor) => {}
                Met::Nothing => {}
                Met::Given(past, fewer) => {
                    for past in past {
                        let held = index_of(self.with_names(members, past, &fewer));
                        stack.push((past, ended.clone(), false, held));
                    }
                    continue;
                }
                Met::Either(past, fewer) => {
                    let fewer = index_of(fewer);
                    let past = past.into_iter();
                    stack.extend(past.map(|past| (past, ended.clone(), false, fewer)));
                }
                Met::Passes(tests) => {
                    members.supposed.clone_from(&known);
                    let is_past = tests.into_iter().any(|test| {
                        members.conditions.get(&test).copied().is_some_and(
                            |(_, tested, outcome)| {
                                tells(self, members, test, tested, Some(outcome))
                            },
                        )
                    });
                    if is_past {
                        continue;
                    }
                }
            }
            if members.given_at == Some(at) {
                is_told = false;
                break;
            }
            // (What was tested before a write is undone.)
            if at.is_nil() || !members.take() || members.undone.cuts(at, members.floor) {
                is_told = false;
                break;
            }
            members.supposed = known;
            if let Some(&(before, tested, outcome)) = members.conditions.get(&at) {
                if !tells(self, members, at, tested, Some(outcome)) {
                    stack.push((before, ended, false, index));
                }
                continue;
            }
            let data = at.get_flow(ast);
            let flags = data.flags;
            if flags.intersects(FlowFlags::UNREACHABLE) {
                continue;
            }
            if flags.intersects(FlowFlags::START) {
                is_told = false;
                break;
            }
            if flags.intersects(FlowFlags::LABEL) {
                if !within
                    && let Some(statement) = members.loop_ended_at(at)
                    && tells(self, members, at, statement, None)
                {
                    continue;
                }
                let before = self
                    .places_before(members, (at, &ended), &mut ways)
                    .into_iter();
                stack.extend(before.map(|(before, ended)| (before, ended, false, index)));
                continue;
            }
            // (The way of a left operand that is falsy: its node is no test
            // that came out so.)
            let tested = if flags.intersects(FlowFlags::SUBMILLI_LEFT_WAY) {
                if !self.checker.has_left_way(data) {
                    continue;
                }
                None
            } else if flags.intersects(FlowFlags::CONDITION) {
                Some((data.node, Some(flags.intersects(FlowFlags::TRUE_CONDITION))))
            } else if flags.intersects(FlowFlags::SWITCH_CLAUSE) {
                let switch = data.as_flow_switch_clause_data(ast).switch_statement;
                Some((switch.expression(ast), None))
            } else {
                None
            };
            let tested = match members.loop_ended_at(at) {
                Some(statement) => Some((statement, None)),
                None => tested,
            };
            let told = tested.is_some_and(|(tested, outcome)| {
                tested.is_some() && tells(self, members, at, tested, outcome)
            });
            if !told {
                // (Of a pair, another name may be given its value between.)
                let within = within || members.loops.iter().any(|over| over.given_at == at);
                let before = self
                    .places_before(members, (at, &ended), &mut ways)
                    .into_iter();
                stack.extend(before.map(|(before, ended)| (before, ended, within, index)));
            }
        }
        members.supposed = held;
        is_told
    }

    /// The flow past `tested`, evaluated at `flow`, where it is `outcome`.
    fn condition(
        &mut self,
        members: &mut Members,
        flow: FlowNodeId,
        tested: Node,
        outcome: bool,
    ) -> FlowNodeId {
        let flags = if outcome {
            FlowFlags::TRUE_CONDITION
        } else {
            FlowFlags::FALSE_CONDITION
        };
        // (`every_way` reads the walk's own nodes from `conditions`, and a
        // place of no flow node, `NIL`, as the function's start.)
        let from = self.flow_or_start(flow);
        let made = self.checker.new_synthetic_flow_node(flags, tested, from);
        members.conditions.insert(made, (flow, tested, outcome));
        self.cut_at_test(&mut members.undone, (made, flow), tested);
        made
    }

    /// The ways the condition `value`, evaluated at `flow`, is `outcome`: a
    /// flow node of each, which together are every way. `a && b` is false
    /// where `a` is, and where `a` is true and `b` false; past the ways asked
    /// apart ([`WAYS`] at most) or [`DEPTH`], one flow stands for all.
    fn ways(
        &mut self,
        members: &mut Members,
        flow: FlowNodeId,
        value: Node,
        outcome: bool,
        depth: usize,
    ) -> Vec<FlowNodeId> {
        let ast = self.ast;
        let value = skip_parentheses(ast, value);
        if depth >= DEPTH || !members.take() {
            return vec![self.condition(members, flow, value, outcome)];
        }
        let within = depth.saturating_add(1);
        match value.kind(ast) {
            SyntaxKind::TrueKeyword | SyntaxKind::FalseKeyword => {
                if (value.kind(ast) == SyntaxKind::TrueKeyword) == outcome {
                    vec![flow]
                } else {
                    Vec::new()
                }
            }
            SyntaxKind::PrefixUnaryExpression
                if value.operator(ast) == SyntaxKind::ExclamationToken =>
            {
                self.ways(members, flow, value.operand(ast), !outcome, within)
            }
            SyntaxKind::ConditionalExpression => {
                let tested = value.condition(ast);
                let mut ways = Vec::new();
                for (taken, branch) in
                    [(true, value.when_true(ast)), (false, value.when_false(ast))]
                {
                    let mut pasts = self.ways(members, flow, tested, taken, within);
                    if pasts.len() > members.apart {
                        members.joined = true;
                        pasts = vec![self.condition(members, flow, tested, taken)];
                    }
                    let mut of_branch = Vec::new();
                    for past in pasts {
                        of_branch.extend(self.ways(members, past, branch, outcome, within));
                        if of_branch.len() > members.apart {
                            break;
                        }
                    }
                    if of_branch.len() > members.apart {
                        members.joined = true;
                        let past = self.condition(members, flow, tested, taken);
                        of_branch = vec![self.condition(members, past, branch, outcome)];
                    }
                    ways.extend(of_branch);
                }
                ways
            }
            // (Where nothing writes a member between, what the value of the
            // name tested holds where the name is.)
            SyntaxKind::Identifier => match self.tested_by(members, value) {
                Some(tested) => self.ways(members, flow, tested, outcome, within),
                None => vec![self.condition(members, flow, value, outcome)],
            },
            SyntaxKind::BinaryExpression
                if matches!(
                    value.operator_token(ast).kind(ast),
                    SyntaxKind::AmpersandAmpersandToken | SyntaxKind::BarBarToken
                ) =>
            {
                let operator = value.operator_token(ast).kind(ast);
                // (The outcome that every operand has where the whole has
                // it.)
                let every = operator == SyntaxKind::AmpersandAmpersandToken;
                let operands = operands_of(ast, value, operator);
                if outcome == every {
                    self.ways_of_all(members, flow, &operands, outcome, within)
                } else {
                    let mut ways = Vec::new();
                    let mut at = flow;
                    for operand in operands {
                        ways.extend(self.ways(members, at, operand, outcome, within));
                        at = self.condition(members, at, operand, !outcome);
                    }
                    ways
                }
            }
            _ => vec![self.condition(members, flow, value, outcome)],
        }
    }

    /// The condition that the name `name` holds, a `const` of no written type
    /// that the function declares (`const ok = typeof v.id === "string"`):
    /// not a name of the value or of a member of it (`const o = v as Partial<T>
    /// | null; return !!o && …`), which is tested itself.
    fn tested_by(&mut self, members: &mut Members, name: Node) -> Option<Node> {
        let ast = self.ast;
        if members.paths.contains_key(&name) {
            return None;
        }
        let symbol = self.checker.get_resolved_symbol(name);
        let declaration = self.checker.sym(symbol).value_declaration;
        // (A tally's outcome is no test's of what it was given.)
        if self.assigned(members).tally(symbol).is_some() {
            return None;
        }
        (declaration.is_some()
            && !members.undone.is_stale(declaration, members.floor)
            && declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && is_var_const(ast, declaration)
            && declaration.name(ast).kind(ast) == SyntaxKind::Identifier
            && declaration.type_(ast).is_nil()
            && declaration.initializer(ast).is_some()
            && get_containing_function(ast, declaration) == members.function
            // (Its own value is followed from where it is given then.)
            && !self.reads_what_changes(members, declaration))
        .then(|| declaration.initializer(ast))
    }

    /// The ways each of `operands`, evaluated in order from `flow`, is
    /// `outcome`.
    fn ways_of_all(
        &mut self,
        members: &mut Members,
        flow: FlowNodeId,
        operands: &[Node],
        outcome: bool,
        depth: usize,
    ) -> Vec<FlowNodeId> {
        let mut ways = vec![flow];
        for &operand in operands {
            let mut next = Vec::new();
            for &at in &ways {
                next.extend(self.ways(members, at, operand, outcome, depth));
                if next.len() > members.apart {
                    break;
                }
            }
            if next.len() > members.apart {
                members.joined = true;
                next.clear();
                for &at in &ways {
                    next.push(self.condition(members, at, operand, outcome));
                }
            }
            ways = next;
        }
        ways
    }

    /// The type of the read `read` at `flow`: of a name of the value, its
    /// declared type once the flow passed its declaration, `unknown` where a
    /// cast says that type; of a member, its type by what holds it; each as
    /// the tests of it narrow it.
    fn held_at(&mut self, members: &mut Members, read: Node, flow: FlowNodeId) -> Option<TypeId> {
        self.held_past_names(members, read, flow, NAMES)
    }

    /// The type of the name `symbol` of the value where `declaration` gives it
    /// its value, in a body with a write that counts: TypeScript's is by tests
    /// that the write may have undone, so it is asked of what the name is given;
    /// past `names` such names, and of a pattern's, it is what the value's
    /// declared type says.
    fn held_by_name(
        &mut self,
        members: &mut Members,
        symbol: SymbolId,
        declaration: Node,
        names: usize,
    ) -> Option<TypeId> {
        let ast = self.ast;
        let given = declaration.initializer(ast);
        let is_named = declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && declaration.name(ast).kind(ast) == SyntaxKind::Identifier;
        if let Some(names) = names.checked_sub(1)
            && is_named
            && members.paths.contains_key(&given)
        {
            let flow = get_flow_node_of_node(ast, given);
            // (A name read of one given before a write tells of its value no
            // more, but the member is of its declared type.)
            if flow.is_some()
                && let Some(ty) = self.held_past_names(members, given, flow, names)
            {
                return Some(ty);
            }
        }
        let path = members.names.paths.get(&symbol).cloned()?;
        let mut ty = members.subject.declared;
        for &name in &*path {
            let Some(member) = self.member_of(ty, name) else {
                return Some(self.checker.unknown_type);
            };
            ty = member;
        }
        Some(ty)
    }

    /// [`Self::held_at`], through `names` names of the value.
    fn held_past_names(
        &mut self,
        members: &mut Members,
        read: Node,
        flow: FlowNodeId,
        names: usize,
    ) -> Option<TypeId> {
        let ast = self.ast;
        let unknown = self.checker.unknown_type;
        if members.is_stale(read) {
            return None;
        }
        // (From the whole path's root on, each step's type gives the
        // next's.)
        let mut steps = Vec::new();
        let mut at = read;
        while members.paths.contains_key(&at)
            || matches!(
                at.kind(ast),
                SyntaxKind::ParenthesizedExpression
                    | SyntaxKind::NonNullExpression
                    | SyntaxKind::AsExpression
                    | SyntaxKind::TypeAssertionExpression
                    | SyntaxKind::SatisfiesExpression
            )
        {
            if members.paths.contains_key(&at) {
                steps.push(at);
            }
            if matches!(
                at.kind(ast),
                SyntaxKind::Identifier | SyntaxKind::ThisKeyword
            ) || members.subject.read_as.contains(&at)
            {
                break;
            }
            at = at.expression(ast);
        }
        let mut ty = None;
        for step in steps.into_iter().rev() {
            let types = match step.kind(ast) {
                _ if members.subject.read_as.contains(&step) => {
                    (members.subject.declared, members.subject.declared)
                }
                SyntaxKind::Identifier | SyntaxKind::ThisKeyword => {
                    let own = members.subject.reference.is_some_and(|reference| {
                        reference.kind(ast) == step.kind(ast)
                            && (step.kind(ast) == SyntaxKind::ThisKeyword
                                || self.checker.get_resolved_symbol(step)
                                    == reference.parent(ast).symbol(ast))
                    });
                    if own {
                        (members.subject.declared, members.subject.declared)
                    } else {
                        let symbol = self.checker.get_resolved_symbol(step);
                        let declaration = self.checker.sym(symbol).value_declaration;
                        let declared = if members.cast.contains(&symbol) {
                            unknown
                        } else if members.undone.is_stale(declaration, members.floor) {
                            // (The type its declaration gives is by tests
                            // that a write undid.)
                            let declared = members.subject.declared;
                            if self.checker.ty(declared).flags.intersects(TypeFlags::UNION) {
                                return None;
                            }
                            declared
                        } else if members.undone.cuts_any(members.floor) {
                            self.held_by_name(members, symbol, declaration, names)?
                        } else {
                            self.checker.get_type_of_symbol(symbol)
                        };
                        (declared, unknown)
                    }
                }
                _ => {
                    let (name, _) = self.checker.get_accessed_property_name(step);
                    let member = ty
                        .and_then(|ty| self.member_of(ty, name))
                        .unwrap_or(unknown);
                    (member, member)
                }
            };
            // (A cast's name is of `unknown`, which such a call narrows.)
            let is_unfounded = members
                .paths
                .get(&step)
                .is_some_and(|path| members.unfounded.contains(path));
            ty = Some(if is_unfounded {
                types.1
            } else {
                self.walked(members, step, types, flow)?
            });
        }
        ty
    }

    /// The type a flow walk gives `read` at `flow`, of a value of the types
    /// `types` where it is written and at the function's start.
    fn walked(
        &mut self,
        members: &mut Members,
        read: Node,
        types: (TypeId, TypeId),
        flow: FlowNodeId,
    ) -> Option<TypeId> {
        let cuts = self.cuts_before(&members.undone, flow, members.floor);
        let supposed = self.ends_supposed(members, read, types, flow)?;
        let mut given: Vec<(FlowNodeId, TypeId)> =
            members.paths.get(&read).map_or_else(Vec::new, |path| {
                let given = members.given.iter().filter(|(_, of, _)| of == path);
                given.map(|&(at, _, ty)| (at, ty)).collect()
            });
        // (Of what a value of the predicate's type may be there, `types`, a write
        // leaves what is of both.)
        if members.floor == Level::Touches {
            for (_, ty) in &mut given {
                let of_both = self.checker.get_narrowed_type(*ty, types.1, true, false);
                *ty = self.checker.get_reduced_type(of_both);
            }
        }
        if cuts.is_empty()
            && supposed.is_empty()
            && given.is_empty()
            && members.turn.is_none()
            && members.undone.undoes_nothing()
        {
            return self.walked_through(members, read, types, flow);
        }
        // (A write leaves of the value itself what tells of it whatever it
        // holds; of a member, what holds it says.)
        let is_value = members.paths.get(&read).is_none_or(|path| path.is_empty());
        let mut ends: FxHashMap<FlowNodeId, TypeId> = given.into_iter().collect();
        ends.extend(members.turn.map(|at| (at, types.1)));
        for at in cuts {
            let ty = if is_value {
                self.walked_to_write(members, read, types, at)?
            } else {
                types.1
            };
            ends.insert(at, ty);
        }
        ends.extend(supposed);
        let mut tests = self.tests_past(&members.undone, members.floor, false, ends);
        self.without(&mut tests, |rules| {
            rules.walked_through(members, read, types, flow)
        })
    }

    /// What tells of `read`, the value itself, whatever it holds, right past
    /// the write at `at`.
    fn walked_to_write(
        &mut self,
        members: &mut Members,
        read: Node,
        types: (TypeId, TypeId),
        at: FlowNodeId,
    ) -> Option<TypeId> {
        if let Some(known) = members.undone.type_at(Asking::Members, read, types, at) {
            return Some(known);
        }
        let start = members.turn.map(|at| (at, types.1)).into_iter().collect();
        let mut tests = self.tests_apart(&members.undone, start);
        let ty = self.without(&mut tests, |rules| {
            rules.walked_through(members, read, types, at)
        })?;
        members
            .undone
            .note_type(Asking::Members, read, types, at, ty);
        Some(ty)
    }

    /// [`Self::walked`] of a walk that nothing ends.
    fn walked_through(
        &mut self,
        members: &mut Members,
        read: Node,
        types: (TypeId, TypeId),
        flow: FlowNodeId,
    ) -> Option<TypeId> {
        if !members.take() || !self.pay_walk(members.function) {
            return None;
        }
        let flow = self.flow_or_start(flow);
        self.checker.begin_query();
        let ty = self
            .checker
            .flow_type_past_calls(read, types, members.function, flow)?;
        let ty = self.checker.get_reduced_type(ty);
        Some(self.at_known_arguments(ty, types.1))
    }

    /// The type of the member `name` of a value of the type `held`, where that
    /// says something of it.
    fn known_member(&mut self, held: TypeId, name: Name) -> Option<TypeId> {
        self.member_of(held, name).filter(|&known| {
            !self
                .checker
                .ty(known)
                .flags
                .intersects(TypeFlags::ANY_OR_UNKNOWN)
        })
    }

    /// The type of the member `name` that the type `ty` declares: none of
    /// an index signature, which says nothing of a member that is missing;
    /// `unknown` for `any`.
    fn member_of(&mut self, ty: TypeId, name: Name) -> Option<TypeId> {
        if self.is_never(ty) {
            return Some(ty);
        }
        let member = self.checker.get_type_of_property_of_type(ty, &name);
        if member.is_nil() {
            return None;
        }
        if self.checker.ty(member).flags.intersects(TypeFlags::ANY) {
            return Some(self.checker.unknown_type);
        }
        Some(member)
    }

    /// Whether every value of the type `ty` has a member `name`.
    fn declares(&mut self, ty: TypeId, name: Name) -> bool {
        let member = self.checker.get_property_of_type(ty, &name);
        member != SymbolId::NIL
            && !self
                .checker
                .sym(member)
                .flags
                .intersects(SymbolFlags::OPTIONAL)
    }

    /// Whether every value of the type `ty` is an object.
    fn is_object(&mut self, ty: TypeId) -> bool {
        let mut ty = ty;
        if self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::INSTANTIABLE)
        {
            ty = self.checker.get_base_constraint_of_type(ty);
            if ty.is_nil() {
                return false;
            }
        }
        self.parts_of(ty, TypeFlags::UNION).into_iter().all(|part| {
            self.parts_of(part, TypeFlags::INTERSECTION)
                .iter()
                .any(|&member| {
                    self.checker
                        .ty(member)
                        .flags
                        .intersects(TypeFlags::NON_PRIMITIVE | TypeFlags::OBJECT)
                })
        })
    }

    /// Whether the object type `ty` says of a value its members alone, its
    /// own or a base's: it is no class's (row `nominal-classes`) nor the
    /// prelude's (a value of the runtime's own), with no signature. (What its
    /// index signatures say is asked by [`Self::has_index_values`].)
    fn has_only_members(&mut self, ty: TypeId) -> bool {
        if !self.checker.ty(ty).flags.intersects(TypeFlags::OBJECT)
            || self.checker.is_array_or_tuple_type(ty)
        {
            return false;
        }
        let symbol = self.checker.ty(ty).symbol;
        if symbol.is_some() && self.is_declared_apart(symbol) {
            return false;
        }
        [SignatureKind::CALL, SignatureKind::CONSTRUCT]
            .into_iter()
            .all(|kind| self.checker.get_signatures_of_type(ty, kind).is_empty())
    }

    /// Whether the value asked about has what each index signature of `ty`
    /// says of a member, where it says more than `unknown`: by a test of each
    /// of its own enumerable members, which are those of a name (row
    /// `index-signature-by-values`, O-506). A value of the types `held` that may
    /// be a primitive is of no type of index signatures (row
    /// `routed-primitive-view`, O-597), but where a member of `ty` tells, which
    /// is shown apart.
    fn has_index_values(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        held: &[TypeId],
        ty: TypeId,
    ) -> bool {
        let infos = self.checker.get_index_infos_of_type(ty).to_vec();
        if infos.is_empty() {
            return true;
        }
        if held
            .iter()
            .all(|&held| self.checker.may_be_a_primitive(held))
            && !self.checker.requires_a_member_of_no_primitive(ty)
        {
            return false;
        }
        infos.into_iter().all(|info| {
            let info = self.checker.index_info(info);
            let (key, value) = (info.key_type, info.value_type);
            self.checker.ty(value).flags.intersects(TypeFlags::UNKNOWN)
                || !self.checker.ty(key).flags.intersects(TypeFlags::ES_SYMBOL)
                    && self.is_shown_by_values(members, asked, value)
        })
    }

    /// Whether a member of `ty` is one of a class or of an interface of the
    /// prelude's, which makes no value one of it.
    fn has_apart_member(&mut self, ty: TypeId) -> bool {
        self.checker
            .get_properties_of_type(ty)
            .iter()
            .copied()
            .any(|property| {
                let parent = self.checker.sym(property).parent;
                parent.is_some() && self.is_declared_apart(parent)
            })
    }

    /// Whether `symbol` is a class, or an interface the prelude declares.
    pub(super) fn is_declared_apart(&mut self, symbol: SymbolId) -> bool {
        let data = self.checker.sym(symbol);
        if data.flags.intersects(SymbolFlags::CLASS) {
            return true;
        }
        if !data.flags.intersects(SymbolFlags::INTERFACE) {
            return false;
        }
        let declarations = data.declarations.clone();
        declarations
            .iter()
            .any(|&declaration| self.checker.is_prelude_declaration(declaration))
    }
}

/// The ways that the flow node `flow` joins, where it is a label of a branch
/// (`if (a || b) return true`) or a call that asserts (`assert(a || b)`): each of
/// its antecedents, and theirs, up to a write; past [`WAYS`], the label for all.
fn ways_joined(ast: &Ast, flow: FlowNodeId, members: &Members) -> Vec<FlowNodeId> {
    let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
    let mut ways = Vec::new();
    let mut stack = vec![flow];
    while let Some(at) = stack.pop() {
        if at.is_nil() || met.len() > WAYS {
            return vec![flow];
        }
        if !met.insert(at) {
            continue;
        }
        // (One that the proof made joins none.)
        if members.conditions.contains_key(&at) {
            ways.push(at);
            continue;
        }
        let data = at.get_flow(ast);
        let joined = match members.asserted.get(&at) {
            Some(asserted) => asserted.as_slice(),
            None if data.flags.intersects(FlowFlags::BRANCH_LABEL) => data.antecedents.as_slice(),
            None => &[],
        };
        // (A call may give a name that is supposed its outcome.)
        if !joined.is_empty()
            && !members.undone.cuts(at, members.floor)
            && !members.supposed.iter().any(|one| one.ends_at(at))
        {
            stack.extend(joined.iter().copied());
        } else {
            ways.push(at);
        }
    }
    ways
}

/// The test `tested` past its parentheses and `!`s, with the outcome it has
/// where the whole has `outcome`.
pub(super) fn past_negations(
    ast: &Ast,
    tested: Node,
    outcome: Option<bool>,
) -> (Node, Option<bool>) {
    let mut at = skip_parentheses(ast, tested);
    let mut outcome = outcome;
    while at.kind(ast) == SyntaxKind::PrefixUnaryExpression
        && at.operator(ast) == SyntaxKind::ExclamationToken
    {
        at = skip_parentheses(ast, at.operand(ast));
        outcome = outcome.map(|outcome| !outcome);
    }
    (at, outcome)
}

/// The operands of the chain of `operator` that `value` is, in order.
fn operands_of(ast: &Ast, value: Node, operator: SyntaxKind) -> Vec<Node> {
    let mut operands = Vec::new();
    let mut at = value;
    while at.kind(ast) == SyntaxKind::BinaryExpression
        && at.operator_token(ast).kind(ast) == operator
    {
        operands.push(at.right(ast));
        at = skip_parentheses(ast, at.left(ast));
    }
    operands.push(at);
    operands.reverse();
    operands
}
