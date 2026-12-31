//! The ways back from a `return` that no value takes (PRF-133, D-1358). A
//! flow walk joins the ways to a place and forgets which of them go together:
//! past `if (k === "a") { … } if (k === "b") { … }` it finds a way through
//! neither test's type, and past a loop that sets `ok = false` one on which
//! `ok` is still `true`. What the body tests again tells them apart:
//!
//! - **a name of a condition** (`return ok`, `if (!found) return false`), a
//!   `let` or `const` that only the function's own code assigns: on the ways
//!   back from where it has an outcome, no value was given to it that has the
//!   other, and no test of it came out so ([`Rules::names_known`]);
//! - **a member that tells a union's types apart**, of each value that it may
//!   have ([`Rules::supposing_kind`]): no test of it fails for that value.
//!
//! Each is a [`Supposition`]: the flow nodes at which a walk back ends, or
//! goes on with less known. A walk of the flow graph reads them one by one
//! (`every_way`); the checker's ends at them, with the type that a walk from
//! there has ([`Rules::ends_supposed`]).
//!
//! What it does not own: what a test shows (`members`), and what a write
//! undoes (`writes`): a member's value is supposed only where nothing writes
//! a member that the type names.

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

use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use super::assigned::{
    Tally, Turned, added_to, assigned_by, constant, counted, is_method, past_marks, write_of,
};
use super::finally::{Past, Place, Ways};
use super::lists::past_casts;
use super::{Members, WAYS, operands_of, past_negations};
use crate::ast::{get_assignment_target, get_containing_function, skip_parentheses};
use crate::predicate_rules::Rules;
use crate::predicate_rules::writers::given_at;
use crate::predicate_rules::writes::Level;
use crate::prelude::{
    FlowFlags, FlowNodeId, Name, Node, SymbolId, SyntaxKind, TypeId, call_node_antecedent,
};

/// The names one way back is asked about.
const NAMES: usize = 16;

/// What a walk back does at a flow node, for what is supposed.
enum End {
    /// No value comes this way.
    RuledOut,
    /// The name is given its value here: the walk goes on from past each way
    /// that value has the outcome, with nothing known of the name before.
    Given(Vec<FlowNodeId>),
    /// The name keeps the outcome only where these tests have theirs
    /// (`ok = ok && isText(e)`): the walk goes on, past them.
    Passes(Vec<FlowNodeId>),
    /// The name has the outcome by one of these tests, or had it before.
    Either(Vec<FlowNodeId>),
}

/// What is supposed of the ways back from a place.
pub(super) struct Supposition {
    /// Which of its proof it is.
    id: usize,
    /// The name that has an outcome there; none of a member's value.
    name: Option<SymbolId>,
    outcome: bool,
    ends: FxHashMap<FlowNodeId, End>,
}

impl Supposition {
    /// Which of its proof it is.
    pub(super) const fn id(&self) -> usize {
        self.id
    }

    /// Whether a walk back does anything of its own at `at`.
    pub(super) fn ends_at(&self, at: FlowNodeId) -> bool {
        self.ends.contains_key(&at)
    }
}

/// What is supposed at one node of a walk.
pub(super) enum Met {
    Nothing,
    RuledOut,
    /// Go on from these with what is left supposed, and nowhere else.
    Given(Vec<FlowNodeId>, Vec<Rc<Supposition>>),
    /// Go on as ever, and from these too.
    Either(Vec<FlowNodeId>, Vec<Rc<Supposition>>),
    /// Go on as ever where none of these tests tells.
    Passes(Vec<FlowNodeId>),
}

/// What a type of a read at a flow node is kept by: the read, the value's
/// types, the node, the level of the writes that count (none where they are
/// ignored), and what is supposed.
pub(super) type TypeKey = (
    Node,
    (TypeId, TypeId),
    FlowNodeId,
    Option<Level>,
    Vec<usize>,
);

/// `held` without what it supposes of the name of `gone`.
fn without_name(held: &[Rc<Supposition>], gone: &Supposition) -> Vec<Rc<Supposition>> {
    held.iter()
        .filter(|one| one.name.is_none() || one.name != gone.name)
        .cloned()
        .collect()
}

/// What `held` supposes at `at`.
pub(super) fn met_by(held: &[Rc<Supposition>], at: FlowNodeId) -> Met {
    let mut found = Met::Nothing;
    for one in held {
        found = match one.ends.get(&at) {
            None => continue,
            Some(End::RuledOut) => return Met::RuledOut,
            Some(End::Given(past)) => Met::Given(past.clone(), without_name(held, one)),
            Some(End::Either(past)) => Met::Either(past.clone(), without_name(held, one)),
            Some(End::Passes(tests)) => Met::Passes(tests.clone()),
        };
    }
    found
}

/// Whether a walk by `held` may pass a test that is no flow node of the body's.
pub(super) fn passes_tests(held: &[Rc<Supposition>]) -> bool {
    held.iter()
        .any(|one| one.ends.values().any(|end| matches!(end, End::Passes(_))))
}

/// The part of a flow graph that a walk back meets.
#[derive(Default)]
struct Region {
    ends: FxHashMap<FlowNodeId, End>,
    /// The places that each place leads to.
    after: FxHashMap<Place, Vec<Place>>,
    /// The places a value may come from.
    sources: Vec<Place>,
    met: FxHashSet<Place>,
    ways: Ways,
}

impl Region {
    /// The ends of the walks back from `from`, with each node that values come
    /// to from none that is not ruled out.
    fn closed(mut self, from: FlowNodeId) -> FxHashMap<FlowNodeId, End> {
        if !self.ends.values().any(|end| matches!(end, End::RuledOut)) {
            return self.ends;
        }
        let mut reached: FxHashSet<Place> = FxHashSet::default();
        let mut stack = std::mem::take(&mut self.sources);
        while let Some(at) = stack.pop() {
            if let Some(after) = self.after.get(&at).filter(|_| !reached.contains(&at)) {
                stack.extend(after.iter().cloned());
            }
            reached.insert(at);
        }
        // (A node is no value's where it is none whichever way it is passed.)
        let nodes: FxHashSet<FlowNodeId> = reached.iter().map(|&(at, _)| at).collect();
        // (A walk meets those that lead to one it may be at, first.)
        for place in &self.met {
            let (at, _) = *place;
            let is_first = at == from
                || self
                    .after
                    .get(place)
                    .is_some_and(|after| after.iter().any(|next| reached.contains(next)));
            if is_first && !nodes.contains(&at) {
                self.ends.insert(at, End::RuledOut);
            }
        }
        self.ends
    }
}

impl Members {
    fn supposition(
        &mut self,
        name: Option<(SymbolId, bool)>,
        ends: FxHashMap<FlowNodeId, End>,
    ) -> Supposition {
        self.suppositions = self.suppositions.saturating_add(1);
        Supposition {
            id: self.suppositions,
            name: name.map(|(symbol, _)| symbol),
            outcome: name.is_some_and(|(_, outcome)| outcome),
            ends,
        }
    }
}

impl Rules<'_, '_, '_> {
    /// The flow nodes before `at`, one that the proof made included.
    fn before(&self, members: &Members, at: FlowNodeId) -> Vec<FlowNodeId> {
        match members.conditions.get(&at) {
            Some(&(before, ..)) => vec![before],
            None => match members.asserted.get(&at) {
                Some(ways) => ways.clone(),
                None => self.flows_before(at),
            },
        }
    }

    /// The test whose outcome the flow node `at` is, if it is one's.
    fn test_at(&self, members: &Members, at: FlowNodeId) -> Option<(Node, Option<bool>)> {
        if let Some(&(_, tested, outcome)) = members.conditions.get(&at) {
            return Some((tested, Some(outcome)));
        }
        let data = at.get_flow(self.ast);
        let flags = data.flags;
        if flags.intersects(FlowFlags::SUBMILLI_LEFT_WAY) {
            None
        } else if flags.intersects(FlowFlags::CONDITION) {
            Some((data.node, Some(flags.intersects(FlowFlags::TRUE_CONDITION))))
        } else if flags.intersects(FlowFlags::SWITCH_CLAUSE) {
            let switch = data.as_flow_switch_clause_data(self.ast).switch_statement;
            Some((switch.expression(self.ast), None))
        } else {
            None
        }
    }

    /// The name whose outcome the flow node `at` is, with it, where what it is
    /// given is followed ([`Self::is_followed`]).
    fn name_tested(&mut self, members: &mut Members, at: FlowNodeId) -> Option<(SymbolId, bool)> {
        let (tested, outcome) = self.test_at(members, at)?;
        self.name_of(members, tested, outcome)
    }

    /// Whether it is supposed now of the name that `tested` asks about that this
    /// is true.
    pub(super) fn is_supposed(&mut self, members: &mut Members, tested: Node) -> bool {
        self.name_of(members, tested, Some(true))
            .is_some_and(|(symbol, outcome)| {
                let mut held = members.supposed.iter();
                held.any(|one| one.name == Some(symbol) && one.outcome == outcome)
            })
    }

    /// The name that the test `tested` asks about, with the outcome it has where
    /// the test has `outcome`.
    fn name_of(
        &mut self,
        members: &mut Members,
        tested: Node,
        outcome: Option<bool>,
    ) -> Option<(SymbolId, bool)> {
        let ast = self.ast;
        let (named, outcome) = past_negations(ast, tested, outcome);
        let outcome = outcome?;
        // (By the name of its declaration, only the proof asks.)
        if let Some(flag) = members.subject.flag.filter(|flag| flag.name == named) {
            return Some((flag.symbol, outcome));
        }
        if named.kind(ast) == SyntaxKind::Identifier {
            if members.paths.contains_key(&named) {
                return None;
            }
            let symbol = self.checker.get_resolved_symbol(named);
            // (An array is there whatever it holds.)
            let is_told = self.is_followed(members, symbol) && {
                let assigned = self.assigned(members);
                assigned.tally(symbol) != Some(Tally::List) || assigned.turned_by(named).is_some()
            };
            return is_told.then_some((symbol, outcome));
        }
        let (of, is_any) = counted(ast, named, outcome)?;
        let (name, tally) = if of.kind(ast) == SyntaxKind::PropertyAccessExpression {
            (skip_parentheses(ast, of.expression(ast)), Tally::List)
        } else {
            (of, Tally::Count)
        };
        if name.kind(ast) != SyntaxKind::Identifier || members.paths.contains_key(&name) {
            return None;
        }
        let symbol = self.checker.get_resolved_symbol(name);
        (self.is_followed(members, symbol) && self.assigned(members).tally(symbol) == Some(tally))
            .then_some((symbol, is_any))
    }

    /// Whether every value of the name of `symbol` is given to it by the code
    /// of the function itself, or of a `forEach` that it calls: a variable that
    /// it declares, and that no other function within it assigns.
    fn is_followed(&mut self, members: &mut Members, symbol: SymbolId) -> bool {
        let ast = self.ast;
        if symbol == SymbolId::NIL {
            return false;
        }
        let is_flag = members
            .subject
            .flag
            .is_some_and(|flag| flag.symbol == symbol);
        let declaration = self.checker.sym(symbol).value_declaration;
        if !is_flag
            && (declaration.is_nil()
                || declaration.kind(ast) != SyntaxKind::VariableDeclaration
                || declaration.name(ast).kind(ast) != SyntaxKind::Identifier
                || get_containing_function(ast, declaration) != members.function)
        {
            return false;
        }
        !self.assigned(members).is_assigned_within(symbol)
    }

    /// Whether the value of the `const` `declaration` reads a name that the
    /// body may assign once it is given (`const before = ok; ok = false;`), so
    /// that it tells nothing of what the name is where the `const` is read.
    pub(super) fn reads_what_changes(&mut self, members: &mut Members, declaration: Node) -> bool {
        if let Some(&known) = members.changing.get(&declaration) {
            return known;
        }
        let ast = self.ast;
        let assigned = self.assigned(members);
        let mut stack = vec![declaration.initializer(ast)];
        let mut is_changing = false;
        while let Some(node) = stack.pop() {
            // (What runs between the `const` and a use of it is past it in the
            // text: the next turn of a loop around both declares it again.)
            if node.kind(ast) == SyntaxKind::Identifier && assigned.is_spelled(node.text_name(ast))
            {
                let symbol = self.checker.get_resolved_symbol(node);
                if assigned.is_between(symbol, declaration.pos(ast), None) {
                    is_changing = true;
                    break;
                }
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        members.changing.insert(declaration, is_changing);
        is_changing
    }

    /// Whether the flow node `at` is one that the proof made of an expression
    /// that assigns the name of `symbol` (`(ok = isText(v)) && ok`): the
    /// binder's own nodes, of which it stands for none, tell of the others.
    fn is_assigned_in(&mut self, members: &mut Members, at: FlowNodeId, symbol: SymbolId) -> bool {
        let Some(&(_, tested, _)) = members.conditions.get(&at) else {
            return false;
        };
        // (A name alone, by which the proof asks of it, gives it nothing.)
        if tested.kind(self.ast) == SyntaxKind::Identifier {
            return false;
        }
        let assigned = self.assigned(members);
        assigned.is_between(symbol, tested.pos(self.ast), Some(tested.end(self.ast)))
    }

    /// The place where the flow node `at` gives the name of `symbol` a value, or
    /// adds to the tally it is.
    pub(super) fn assigned_at(
        &mut self,
        members: &mut Members,
        at: FlowNodeId,
        symbol: SymbolId,
    ) -> Option<Node> {
        let ast = self.ast;
        let data = at.get_flow(ast);
        if data.flags.intersects(FlowFlags::ARRAY_MUTATION) {
            let array = added_to(ast, data.node)?;
            return (array.kind(ast) == SyntaxKind::Identifier
                && self.checker.get_resolved_symbol(array) == symbol
                && self.assigned(members).tally(symbol) == Some(Tally::List))
            .then_some(array);
        }
        let target = assigned_by(ast, data)?;
        let is_named = match target.kind(ast) {
            SyntaxKind::Identifier => self.checker.get_resolved_symbol(target) == symbol,
            SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement => {
                target.symbol(ast) == symbol
            }
            _ => false,
        };
        is_named.then_some(target)
    }

    /// The call of `forEach` that the flow node `at` is past, where its function
    /// may give the name of `symbol` an outcome.
    fn turned_at(
        &mut self,
        members: &mut Members,
        at: FlowNodeId,
        symbol: SymbolId,
    ) -> Option<Turned> {
        let data = at.get_flow(self.ast);
        call_node_antecedent(data)?;
        self.assigned(members).turned_at(data.node, symbol)
    }

    /// What is known of the names of conditions at `from`, a place on a way
    /// back from a `return`: of each that a test on every way there tells,
    /// past which nothing assigns it.
    pub(super) fn names_known(
        &mut self,
        members: &mut Members,
        from: FlowNodeId,
    ) -> Vec<Rc<Supposition>> {
        if !members.has_names {
            return Vec::new();
        }
        let mut tested: Vec<(SymbolId, bool)> = Vec::new();
        let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
        let mut stack = vec![from];
        while let Some(at) = stack.pop() {
            if at.is_nil() || !met.insert(at) {
                continue;
            }
            if let Some(name) = self.name_tested(members, at)
                && !tested.contains(&name)
            {
                tested.push(name);
            }
            stack.extend(self.before(members, at));
        }
        tested.truncate(NAMES);
        let mut known: Vec<Rc<Supposition>> = Vec::new();
        // (What one name is may tell another: where `if (bad) ok = false` left
        // `ok` as it was, `bad` is `false`. Asked again while one does.)
        loop {
            let before = known.len();
            for &(symbol, outcome) in &tested {
                if known.iter().any(|one| one.name == Some(symbol)) {
                    continue;
                }
                if !self.pay(met.len() / 16) {
                    return known;
                }
                if self.outcome_by(members, from, symbol, &known) == Some(outcome) {
                    known.push(Rc::new(self.supposing_name(members, from, symbol, outcome)));
                }
            }
            if known.len() == before || before == 0 && known.len() == tested.len() {
                return known;
            }
        }
    }

    /// `held`, with what is known of other names at `from`, where the name that
    /// is supposed was given its value: not of one that was given its own on the
    /// way here, within a question that is still asked, which would ask itself.
    pub(super) fn with_names(
        &mut self,
        members: &mut Members,
        from: FlowNodeId,
        held: &[Rc<Supposition>],
    ) -> Vec<Rc<Supposition>> {
        if members.given_names.len() > NAMES {
            return held.to_vec();
        }
        // (By all that a name's outcome is told by: which writes count, and how
        // many ways of a condition are asked apart.)
        let floor = (!members.undone.is_ignored()).then_some(members.floor);
        let key = (from, floor, members.apart);
        let known = match members.names_at.get(&key) {
            Some(known) => Rc::clone(known),
            None => {
                let known: Rc<[Rc<Supposition>]> = Rc::from(self.names_known(members, from));
                members.names_at.insert(key, Rc::clone(&known));
                known
            }
        };
        let mut all = held.to_vec();
        for one in known.iter() {
            if one
                .name
                .is_some_and(|name| members.given_names.contains(&name))
            {
                continue;
            }
            if held.iter().all(|other| other.name != one.name) {
                all.push(Rc::clone(one));
            }
        }
        all
    }

    /// The outcome that the name of `symbol` has at `from`, where a test on every
    /// way there tells it, past which nothing assigns it.
    fn outcome_known(
        &mut self,
        members: &mut Members,
        from: FlowNodeId,
        symbol: SymbolId,
    ) -> Option<bool> {
        self.outcome_by(members, from, symbol, &[])
    }

    /// [`Self::outcome_known`], on the ways that are left where `known` is
    /// supposed at `from`.
    fn outcome_by(
        &mut self,
        members: &mut Members,
        from: FlowNodeId,
        symbol: SymbolId,
        known: &[Rc<Supposition>],
    ) -> Option<bool> {
        let mut told_by = None;
        // (Each place, and which of the names supposed have the value there that
        // they have at `from`.)
        let mut met: FxHashSet<(Place, [bool; NAMES])> = FxHashSet::default();
        let mut ways = Ways::default();
        let mut stack = vec![((from, Past::default()), [true; NAMES])];
        while let Some((place, holds)) = stack.pop() {
            let (at, ref past) = place;
            if at.is_nil() {
                return None;
            }
            if !met.insert((place.clone(), holds)) {
                continue;
            }
            let mut holds = holds;
            let mut is_ruled_out = false;
            for (one, holds) in known.iter().zip(&mut holds) {
                match one.ends.get(&at).filter(|_| *holds) {
                    Some(End::RuledOut) => is_ruled_out = true,
                    Some(End::Given(_) | End::Either(_)) => *holds = false,
                    Some(End::Passes(_)) | None => {}
                }
            }
            if is_ruled_out {
                continue;
            }
            // (Paid for as it is asked, whatever is told.)
            if met.len() % 16 == 1 && !self.pay(1) {
                return None;
            }
            match self.name_tested(members, at) {
                Some((name, told)) if name == symbol => {
                    if told_by.is_some_and(|other| other != told) {
                        return None;
                    }
                    told_by = Some(told);
                    continue;
                }
                _ => {}
            }
            let is_made = members.conditions.contains_key(&at);
            let is_unknown = if is_made {
                self.is_assigned_in(members, at, symbol)
            } else {
                self.assigned_at(members, at, symbol).is_some()
                    || self.turned_at(members, at, symbol).is_some()
                    || at.get_flow(self.ast).flags.intersects(FlowFlags::START)
            };
            if is_unknown {
                return None;
            }
            let before = self.places_before(members, (at, past), &mut ways);
            stack.extend(before.into_iter().map(|before| (before, holds)));
        }
        told_by
    }

    /// The ways back from `from` where the name of `symbol` has the outcome
    /// `outcome` there.
    fn supposing_name(
        &mut self,
        members: &mut Members,
        from: FlowNodeId,
        symbol: SymbolId,
        outcome: bool,
    ) -> Supposition {
        let mut region = Region::default();
        let mut stack = vec![(from, Past::default())];
        while let Some((at, past)) = stack.pop() {
            if at.is_nil() || !region.met.insert((at, past.clone())) {
                continue;
            }
            // (Nothing is known where the work is not paid for.)
            if region.met.len() % 16 == 0 && !self.pay(1) {
                return members.supposition(Some((symbol, outcome)), FxHashMap::default());
            }
            if self
                .name_tested(members, at)
                .is_some_and(|(name, told)| name == symbol && told != outcome)
            {
                region.ends.insert(at, End::RuledOut);
                continue;
            }
            // (A value that is not followed.)
            if self.is_assigned_in(members, at, symbol) {
                region.sources.push((at, past));
                region.ends.insert(at, End::Given(self.before(members, at)));
                continue;
            }
            let is_made = members.conditions.contains_key(&at);
            // (The turn of a `forEach` that gives the name its outcome is one
            // where it had the other.)
            if !is_made
                && at.get_flow(self.ast).flags.intersects(FlowFlags::START)
                && members
                    .subject
                    .flag
                    .is_some_and(|flag| flag.symbol == symbol && flag.gives == outcome)
            {
                region.ends.insert(at, End::RuledOut);
                continue;
            }
            let turned = if is_made {
                None
            } else {
                self.turned_at(members, at, symbol)
            };
            let target = if is_made {
                None
            } else {
                self.assigned_at(members, at, symbol)
            };
            let given = turned.map(|turned| turned.call).or(target);
            let end = if given.is_some_and(|given| self.is_past_no_throw(given, members.function)) {
                // (In a `catch` that never runs.)
                Some(End::RuledOut)
            } else if let Some(turned) = turned {
                Some(self.end_at_turned(members, at, turned, outcome))
            } else if let Some(target) = target {
                Some(self.end_at(members, (at, target), symbol, outcome))
            } else {
                None
            };
            if let Some(end) = end {
                match &end {
                    End::RuledOut | End::Passes(_) => {}
                    End::Given(_) | End::Either(_) => region.sources.push((at, past.clone())),
                }
                let goes_on = matches!(end, End::Passes(_) | End::Either(_));
                region.ends.insert(at, end);
                if !goes_on {
                    continue;
                }
            }
            self.go_back(members, &mut region, (at, past), &mut stack);
        }
        members.supposition(Some((symbol, outcome)), region.closed(from))
    }

    /// Adds the nodes before `at` to `stack`, and notes in `region` that they
    /// lead to it.
    fn go_back(
        &self,
        members: &Members,
        region: &mut Region,
        place: Place,
        stack: &mut Vec<Place>,
    ) {
        let (at, ref past) = place;
        let before = self.places_before(members, (at, past), &mut region.ways);
        let is_first = !members.conditions.contains_key(&at)
            && at.get_flow(self.ast).flags.intersects(FlowFlags::START);
        if is_first || before.iter().any(|(before, _)| before.is_nil()) {
            region.sources.push(place.clone());
        }
        for before in before {
            let after = region.after.entry(before.clone()).or_default();
            after.push(place.clone());
            stack.push(before);
        }
    }

    /// What a walk back does at `at`, past the call `turned`, where the name
    /// that it may give an outcome has the outcome `outcome`: each turn left it
    /// as it was, or one gave it.
    fn end_at_turned(
        &mut self,
        members: &mut Members,
        at: FlowNodeId,
        turned: Turned,
        outcome: bool,
    ) -> End {
        let mut tests = Vec::new();
        for before in self.flows_before(at) {
            let made = self.condition(members, before, turned.target, outcome);
            // (What the call writes undoes what it tells.)
            self.cut_at_test(&mut members.undone, (made, before), turned.call);
            tests.push(made);
        }
        if outcome == turned.flag.gives {
            End::Either(tests)
        } else {
            End::Passes(tests)
        }
    }

    /// What a walk back does at `at`, which gives the name of `symbol` a value
    /// at `target`, where the name has the outcome `outcome` past it.
    fn end_at(
        &mut self,
        members: &mut Members,
        (at, target): (FlowNodeId, Node),
        symbol: SymbolId,
        outcome: bool,
    ) -> End {
        let ast = self.ast;
        let before = at.get_flow(ast).antecedent;
        let assigned = self.assigned(members);
        if let Some(is_any) = self.tally_given(&assigned, target, symbol) {
            return if is_any == outcome {
                End::Given(vec![before])
            } else {
                End::RuledOut
            };
        }
        // (What a `filter` left: its declaration stands for its test.)
        if assigned.tally(symbol).is_some() && target.kind(ast) == SyntaxKind::VariableDeclaration {
            return End::Given(vec![self.condition(members, before, target, outcome)]);
        }
        let write = write_of(ast, target);
        // The value given, or what one operator joins to the one before.
        let (value, joined) = match target.kind(ast) {
            SyntaxKind::VariableDeclaration => (target.initializer(ast), None),
            SyntaxKind::Identifier
                if let Some(write) =
                    write.filter(|write| write.kind(ast) == SyntaxKind::BinaryExpression) =>
            {
                match write.operator_token(ast).kind(ast) {
                    SyntaxKind::EqualsToken => (write.right(ast), None),
                    SyntaxKind::AmpersandAmpersandEqualsToken => (write.right(ast), Some(true)),
                    SyntaxKind::BarBarEqualsToken => (write.right(ast), Some(false)),
                    _ => (Node::NIL, None),
                }
            }
            // (Of a pattern, only what no other part of it may change.)
            SyntaxKind::Identifier => {
                let write = get_assignment_target(ast, target);
                let given = (write.is_some() && write.kind(ast) == SyntaxKind::BinaryExpression)
                    .then(|| given_at(ast, past_marks(ast, write.left(ast)), write, target))
                    .flatten()
                    .filter(|&given| constant(ast, given).is_some());
                (given.unwrap_or(Node::NIL), None)
            }
            _ => (Node::NIL, None),
        };
        // (A `&&` is `true` where each operand is, a `||` `false` where each is.)
        let mut others = vec![value];
        let mut every = joined;
        if value.is_some() && joined.is_none() {
            let whole = skip_parentheses(ast, value);
            for (operator, all) in [
                (SyntaxKind::AmpersandAmpersandToken, true),
                (SyntaxKind::BarBarToken, false),
            ] {
                let operands = operands_of(ast, whole, operator);
                let (own, rest): (Vec<Node>, Vec<Node>) =
                    operands.into_iter().partition(|&operand| {
                        let operand = skip_parentheses(ast, operand);
                        operand.kind(ast) == SyntaxKind::Identifier
                            && self.checker.get_resolved_symbol(operand) == symbol
                    });
                // (`ok = ok` leaves it as it was, whatever that is.)
                if rest.is_empty() {
                    return End::Passes(Vec::new());
                }
                if !own.is_empty() {
                    others = rest;
                    every = Some(all);
                    break;
                }
            }
        }
        if value.is_nil() {
            return End::Given(vec![before]);
        }
        // (`if (ok) ok = t` is `ok = ok && t`, `if (bad) … else bad = t` is `bad
        // = bad || t`.)
        if every.is_none() && target.kind(ast) == SyntaxKind::Identifier {
            let given = constant(ast, value);
            if given.is_none_or(|given| given == outcome) {
                let had = self.outcome_known(members, before, symbol);
                // (`if (!ok) ok = false` leaves it as it was.)
                if given.is_some() && had == given {
                    return End::Passes(Vec::new());
                }
                every = had.filter(|_| given.is_none());
            }
        }
        let joined = members.joined;
        let end = match every {
            // (`ok = ok && false` leaves none `true`.)
            Some(all)
                if all == outcome
                    && others
                        .iter()
                        .any(|&other| constant(ast, other) == Some(!outcome)) =>
            {
                End::RuledOut
            }
            Some(all) if all == outcome => {
                let mut tests = Vec::new();
                let mut at = before;
                for other in others {
                    at = self.condition(members, at, other, outcome);
                    tests.push(at);
                }
                End::Passes(tests)
            }
            Some(_) => {
                let mut ways = Vec::new();
                for other in others {
                    ways.extend(self.ways(members, before, other, outcome, 1));
                }
                if ways.len() > WAYS {
                    ways = vec![before];
                }
                End::Either(ways)
            }
            None => match self.ways(members, before, value, outcome, 1) {
                ways if ways.is_empty() => End::RuledOut,
                // (A union of as many types narrowed by another is work that no
                // step counts: such a value tells nothing.)
                ways if ways.len() > WAYS => End::Given(vec![before]),
                ways => End::Given(ways),
            },
        };
        members.joined = joined;
        end
    }

    /// The ways back from `from` of a value whose member `path` is of the one
    /// value `kind` there: none that passes a test of it which that value
    /// fails. `None` where a write on the way may be of a member the type names.
    pub(super) fn supposing_kind(
        &mut self,
        members: &mut Members,
        from: FlowNodeId,
        path: &[Name],
        kind: TypeId,
    ) -> Option<Rc<Supposition>> {
        // (What a name is where it is asked of says nothing of the places on
        // the way that are before it is given its value.)
        let held = members.supposed.clone();
        members.supposed.retain(|one| one.name.is_none());
        let known = self.supposing_kind_alone(members, from, path, kind);
        members.supposed = held;
        known
    }

    fn supposing_kind_alone(
        &mut self,
        members: &mut Members,
        from: FlowNodeId,
        path: &[Name],
        kind: TypeId,
    ) -> Option<Rc<Supposition>> {
        let ast = self.ast;
        let mut region = Region::default();
        let mut stack = vec![(from, Past::default())];
        while let Some((at, past)) = stack.pop() {
            if at.is_nil() || !region.met.insert((at, past.clone())) {
                continue;
            }
            if !members.take() || members.undone.cuts(at, Level::Touches) {
                return None;
            }
            // (A loop's element is another before its turn.)
            if members.given_at == Some(at) {
                region.sources.push((at, past));
                continue;
            }
            if let Some((tested, _)) = self.test_at(members, at) {
                let (named, _) = past_negations(ast, tested, None);
                let read = if named.kind(ast) == SyntaxKind::Identifier {
                    self.tested_by(members, named).unwrap_or(tested)
                } else {
                    tested
                };
                if self.reads(members, read, path)
                    && self
                        .left_by_reads(members, path, kind, at)
                        .is_some_and(|left| self.is_never(left))
                {
                    region.ends.insert(at, End::RuledOut);
                    continue;
                }
            }
            self.go_back(members, &mut region, (at, past), &mut stack);
        }
        let ends = region.closed(from);
        (!ends.is_empty()).then(|| Rc::new(members.supposition(None, ends)))
    }

    /// What is supposed at the end of a loop that is so at the end of each of
    /// its turns, those that end at `turns` of the one at `label`: not that a
    /// name has an outcome which a turn may give it anew (`ok = isText(e)` tells
    /// of the last element alone).
    pub(super) fn supposed_each_turn(
        &self,
        members: &Members,
        label: FlowNodeId,
        turns: &[FlowNodeId],
    ) -> Vec<Rc<Supposition>> {
        let mut held = members.supposed.clone();
        if held.is_empty() {
            return held;
        }
        let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
        met.insert(label);
        let mut stack = turns.to_vec();
        while let Some(at) = stack.pop() {
            if at.is_nil() || !met.insert(at) {
                continue;
            }
            held.retain(|one| !matches!(one.ends.get(&at), Some(End::Given(_) | End::Either(_))));
            stack.extend(self.before(members, at));
        }
        held
    }

    /// The ways of the loop `index` of `members`, from the ends `turns` of its
    /// turns to its `label`, on which its key names a member of the object's own:
    /// a turn past `Object.hasOwn(v, k)` that is `false` is one of a member that
    /// it inherits, which is none of those that count (row
    /// `index-signature-by-values`, O-506).
    pub(super) fn supposing_own(
        &mut self,
        members: &mut Members,
        index: usize,
        label: FlowNodeId,
        turns: &[FlowNodeId],
    ) -> Option<Rc<Supposition>> {
        let (over, key) = members
            .loops
            .get(index)
            .and_then(|over| Some((over.over, over.key?)))?;
        let mut ends = FxHashMap::default();
        let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
        met.insert(label);
        let mut stack = turns.to_vec();
        while let Some(at) = stack.pop() {
            if at.is_nil() || !met.insert(at) {
                continue;
            }
            if !members.take() {
                return None;
            }
            if let Some((tested, outcome)) = self.test_at(members, at) {
                let (tested, outcome) = past_negations(self.ast, tested, outcome);
                if outcome == Some(false) && self.is_test_of_own(members, tested, over.read, key) {
                    ends.insert(at, End::RuledOut);
                    continue;
                }
            }
            stack.extend(self.before(members, at));
        }
        (!ends.is_empty()).then(|| Rc::new(members.supposition(None, ends)))
    }

    /// Whether `call` asks whether the object that `read` reads has a member of
    /// its own of the name `key`: `Object.hasOwn(v, k)`.
    fn is_test_of_own(&mut self, members: &Members, call: Node, read: Node, key: SymbolId) -> bool {
        let ast = self.ast;
        if !is_method(ast, call, "hasOwn") {
            return false;
        }
        let holder = skip_parentheses(
            ast,
            skip_parentheses(ast, call.expression(ast)).expression(ast),
        );
        let mut arguments = call.arguments(ast).iter();
        let (Some(object), Some(name)) = (arguments.next(), arguments.next()) else {
            return false;
        };
        let object = past_casts(ast, object);
        holder.kind(ast) == SyntaxKind::Identifier
            && holder.text(ast) == "Object"
            && self.is_global(holder)
            && self.is_name_of(name, key)
            && members.paths.get(&object).is_some()
            && members.paths.get(&object) == members.paths.get(&read)
            && self.root_of(object, &members.names) == self.root_of(read, &members.names)
    }

    /// Whether no value comes to `flow`, by the tests of one member there
    /// (`k === "a"`, then `k === "b"`).
    pub(super) fn is_ruled_out(&mut self, members: &mut Members, flow: FlowNodeId) -> bool {
        let reads: Vec<Node> = members
            .reads
            .values()
            .filter_map(|reads| reads.first().copied())
            .collect();
        // (What a member was before a write of any value says nothing.)
        let floor = std::mem::replace(&mut members.floor, Level::Touches);
        let is_ruled_out = reads.into_iter().any(|read| {
            self.held_at(members, read, flow)
                .is_some_and(|held| self.is_never(held))
        });
        members.floor = floor;
        is_ruled_out
    }

    /// The flow nodes at which a walk back from `flow` ends for what is
    /// supposed, those that it comes to, each with where it goes on; none
    /// where no value comes to it.
    fn ends_met(
        &self,
        members: &Members,
        held: &[Rc<Supposition>],
        flow: FlowNodeId,
    ) -> Vec<(FlowNodeId, Option<(usize, Vec<FlowNodeId>)>)> {
        let mut ends = Vec::new();
        let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
        let mut stack = vec![flow];
        while let Some(at) = stack.pop() {
            if at.is_nil() || !met.insert(at) {
                continue;
            }
            let here = || {
                held.iter()
                    .enumerate()
                    .filter_map(|(index, one)| one.ends.get(&at).map(|end| (index, end)))
            };
            if here().any(|(_, end)| matches!(end, End::RuledOut)) {
                ends.push((at, None));
                continue;
            }
            // (A write right past the name's value, or in it.)
            if members.undone.cuts(at, members.floor) {
                continue;
            }
            let past = here().find_map(|(index, end)| match end {
                End::RuledOut | End::Passes(_) => None,
                End::Given(past) => Some((index, past.clone())),
                // (No less than what it is where nothing is known.)
                End::Either(_) => Some((index, self.flows_before(at))),
            });
            if past.is_some() {
                ends.push((at, past));
                continue;
            }
            stack.extend(self.before(members, at));
        }
        ends
    }

    /// The flow nodes at which the checker's walk of `read` from `flow` ends for
    /// what is supposed, each with the type the read has there, of a value of
    /// the types `types`.
    pub(super) fn ends_supposed(
        &mut self,
        members: &mut Members,
        read: Node,
        types: (TypeId, TypeId),
        flow: FlowNodeId,
    ) -> Option<Vec<(FlowNodeId, TypeId)>> {
        if members.supposed.is_empty() {
            return Some(Vec::new());
        }
        if !members.take() || !self.pay_walk(members.function) {
            return None;
        }
        let held = members.supposed.clone();
        let mut ends = Vec::new();
        for (at, past) in self.ends_met(members, &held, flow) {
            let Some((index, past)) = past else {
                ends.push((at, self.checker.never_type));
                continue;
            };
            let fewer = held
                .get(index)
                .map(|one| without_name(&held, one))
                .unwrap_or_default();
            let given = held.get(index).and_then(|one| one.name);
            members.given_names.extend(given);
            // (The first that is not told ends it: the steps may be spent.)
            let parts: Option<Vec<TypeId>> = past
                .into_iter()
                .map(|flow| {
                    members.supposed = self.with_names(members, flow, &fewer);
                    self.walked_once(members, read, types, flow)
                })
                .collect();
            members.supposed.clone_from(&held);
            if given.is_some() {
                members.given_names.pop();
            }
            ends.push((at, self.checker.get_union_type(&parts?)));
        }
        Some(ends)
    }

    /// [`Self::walked`], once for each question.
    fn walked_once(
        &mut self,
        members: &mut Members,
        read: Node,
        types: (TypeId, TypeId),
        flow: FlowNodeId,
    ) -> Option<TypeId> {
        let held = members.supposed.iter().map(|one| one.id).collect();
        let floor = (!members.undone.is_ignored()).then_some(members.floor);
        let key = (read, types, flow, floor, held);
        if let Some(&known) = members.types_supposed.get(&key) {
            return Some(known);
        }
        let ty = self.walked(members, read, types, flow)?;
        members.types_supposed.insert(key, ty);
        Some(ty)
    }

    /// The flow nodes that no value on a way to `flow`, past which `condition`
    /// has its outcome, comes to, by the names of conditions.
    pub(in crate::predicate_rules) fn ruled_out_before(
        &mut self,
        members: &mut Members,
        flow: FlowNodeId,
        condition: Option<(Node, bool)>,
    ) -> FxHashSet<FlowNodeId> {
        let way = match condition {
            Some((value, outcome)) => self.condition(members, flow, value, outcome),
            None => flow,
        };
        let mut ruled_out = FxHashSet::default();
        for one in self.names_known(members, way) {
            // Each node met, and whether the name still has its outcome there:
            // before it is given the value, a way may pass a test of the other.
            let mut met: FxHashSet<(Place, bool)> = FxHashSet::default();
            let mut before_given: FxHashSet<FlowNodeId> = FxHashSet::default();
            let mut ways = Ways::default();
            let mut stack = vec![((way, Past::default()), true)];
            while let Some((place, holds)) = stack.pop() {
                let (at, ref past) = place;
                if at.is_nil() || !met.insert((place.clone(), holds)) {
                    continue;
                }
                if !holds {
                    before_given.insert(at);
                }
                match one.ends.get(&at).filter(|_| holds) {
                    Some(End::RuledOut) => continue,
                    Some(End::Given(given)) => {
                        stack.extend(given.iter().map(|&at| ((at, past.clone()), false)));
                        continue;
                    }
                    Some(End::Either(given)) => {
                        stack.extend(given.iter().map(|&at| ((at, past.clone()), false)));
                    }
                    Some(End::Passes(_)) | None => {}
                }
                let before = self.places_before(members, (at, past), &mut ways);
                stack.extend(before.into_iter().map(|before| (before, holds)));
            }
            if !self.pay(met.len() / 16) {
                return FxHashSet::default();
            }
            let ends = one.ends.iter();
            ruled_out.extend(
                ends.filter(|&(&at, end)| {
                    matches!(end, End::RuledOut) && !before_given.contains(&at)
                })
                .map(|(&at, _)| at),
            );
        }
        ruled_out
    }
}
