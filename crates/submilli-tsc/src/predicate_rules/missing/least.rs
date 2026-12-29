//! What a guard's body tells of an index and of the length of an array where it
//! reads one by the other (PRF-245, D-1565). What is asked is one of three
//! [`Demand`]s: that so many places are left between an index and the length, that
//! an index is no less than a number, or that the length is not. It is followed back
//! by the flow, on each way to the read: a test that tells it ends the way (`i <
//! v.length`), a step or a value given to the index changes what is asked before it
//! (`i++`, `const last = v.length - 1`), and so does what takes one element away
//! or adds one (`v.pop()`, `v.push(e)`).
//!
//! A way that comes back to a place where as much was asked already (the turn of a
//! loop) asks nothing more: what holds there the first time, and past each turn,
//! holds each time. One that asks for more at each turn is refused.
//!
//! Each name asked about holds whole numbers alone ([`Rules::whole_name`]), so that
//! `i < n` is `i <= n - 1`.
//!
//! What it does not own: what is read by the index, and what may shorten it
//! (`bounds`).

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

use super::bounds::{Array, Row, Taken};
use super::{Passed, equality, function_around, sides};
use crate::ast::{Ast, is_assignment_target, is_optional_chain, skip_parentheses};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{past_marks, past_negations, uses_of, write_of};
use crate::prelude::{FlowNodeId, Node, SymbolId, SyntaxKind};

/// The questions asked one within another: of what an index is compared with.
const NESTED: usize = 4;
/// The times that more is asked at one place of a flow than before: a way round a
/// loop that asks for more at each turn never ends.
const AGAIN: usize = 8;

/// What an expression of whole numbers starts from.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Base {
    Zero,
    /// The value of this name.
    Name(SymbolId),
    /// The length of the array that is read.
    Length,
}

/// A base and the whole number added to it.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Sum {
    base: Base,
    add: i64,
}

const ZERO: Sum = Sum {
    base: Base::Zero,
    add: 0,
};

/// When the names of an expression are read: before what the expression itself
/// steps (`v[i++]`), or past it (`while (i--)`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Read {
    Before,
    Past,
}

/// What a test, or a value that is given, tells.
#[derive(Clone, Copy)]
enum Fact {
    /// The first is no more than the second.
    Most(Sum, Sum),
    /// They are not equal.
    Apart(Sum, Sum),
}

/// What is asked of a place in the flow.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Asked {
    /// The length less the name.
    Room(SymbolId),
    /// The name.
    Least(SymbolId),
    /// The name less the length: of one that was given the length, that the array has not
    /// grown since.
    Over(SymbolId),
    /// The first name less the second.
    Past(SymbolId, SymbolId),
    /// The length.
    Length,
}

/// That what is asked is no less than a whole number.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::predicate_rules) struct Demand {
    asked: Asked,
    least: i64,
}

/// A place in a flow, with the function it is in.
type At = (FlowNodeId, Node);

/// The questions that have an answer, each by the read's array, the place and what is
/// asked there.
pub(in crate::predicate_rules) type Answers = FxHashMap<(Array, FlowNodeId, Demand), bool>;

/// What one fact makes of a demand.
enum Left {
    /// It says nothing of it.
    All,
    /// The demand is met.
    Nothing,
    /// It is met where this one is.
    Other(Demand),
    /// No less than this is left of it to ask.
    Less(Demand),
}

impl Demand {
    const fn new(asked: Asked, least: i64) -> Self {
        Self { asked, least }
    }

    /// What is asked where `more` is added to the least.
    fn more(self, more: i64) -> Option<Self> {
        let least = self.least.checked_add(more)?;
        Some(Self { least, ..self })
    }

    /// The names that are asked about.
    fn names(self) -> impl Iterator<Item = SymbolId> {
        let names = match self.asked {
            Asked::Room(name) | Asked::Least(name) | Asked::Over(name) => [Some(name), None],
            Asked::Past(name, other) => [Some(name), Some(other)],
            Asked::Length => [None, None],
        };
        names.into_iter().flatten()
    }

    /// Whether it is about names alone, which no write of an array changes.
    const fn is_of_names(self) -> bool {
        matches!(self.asked, Asked::Least(_) | Asked::Past(..))
    }

    /// What is asked before `given`, a name it is about, is given `value`: nothing where
    /// that tells it.
    fn before_given(self, given: SymbolId, value: Sum) -> Result<Option<Self>, Untold> {
        let (asked, by) = match (self.asked, value.base) {
            (Asked::Past(name, other), Base::Name(of)) if given == name => (
                (of != other).then_some(Asked::Past(of, other)),
                value.add.checked_neg(),
            ),
            (Asked::Past(name, other), Base::Length) if given == name => {
                (Some(Asked::Room(other)), value.add.checked_neg())
            }
            (Asked::Past(name, _), Base::Zero) if given == name => return Err(Untold),
            (Asked::Past(name, _), base) => {
                let asked = match base {
                    Base::Name(of) if of == name => None,
                    Base::Name(of) => Some(Asked::Past(name, of)),
                    Base::Length => Some(Asked::Over(name)),
                    Base::Zero => Some(Asked::Least(name)),
                };
                (asked, Some(value.add))
            }
            (Asked::Length, _) => return Ok(Some(self)),
            (Asked::Room(_), Base::Zero) => (Some(Asked::Length), Some(value.add)),
            (Asked::Room(_), Base::Name(name)) => (Some(Asked::Room(name)), Some(value.add)),
            (Asked::Least(_), Base::Length) => (Some(Asked::Length), value.add.checked_neg()),
            (Asked::Least(_), Base::Name(name)) => {
                (Some(Asked::Least(name)), value.add.checked_neg())
            }
            (Asked::Over(_), Base::Name(name)) => {
                (Some(Asked::Over(name)), value.add.checked_neg())
            }
            (Asked::Over(_), Base::Zero) => return Err(Untold),
            (Asked::Room(_), Base::Length) => (None, Some(value.add)),
            (Asked::Least(_), Base::Zero) | (Asked::Over(_), Base::Length) => {
                (None, value.add.checked_neg())
            }
        };
        let least = by.and_then(|by| self.least.checked_add(by)).ok_or(Untold)?;
        match asked {
            Some(asked) => Ok(Some(Self { asked, least })),
            None if least <= 0 => Ok(None),
            None => Err(Untold),
        }
    }

    /// What is left of it by `fact`.
    fn left_by(self, fact: Fact) -> Left {
        let left = match fact {
            Fact::Most(low, high) => self.left_by_most(low, high),
            Fact::Apart(one, other) => self
                .left_by_apart(one, other)
                .or_else(|| self.left_by_apart(other, one)),
        };
        left.unwrap_or(Left::All)
    }

    /// [`Self::left_by`] where `low` is no more than `high`.
    fn left_by_most(self, low: Sum, high: Sum) -> Option<Left> {
        // (`low.base <= high.base + by`.)
        let by = high.add.checked_sub(low.add)?;
        let asked = match (self.asked, low.base, high.base) {
            (Asked::Room(name), Base::Name(of), end) if of == name => match end {
                Base::Length => None,
                Base::Zero => Some(Asked::Length),
                Base::Name(other) => Some(Asked::Room(other)),
            },
            (Asked::Least(name), start, Base::Name(of)) if of == name => match start {
                Base::Zero => None,
                Base::Length => Some(Asked::Length),
                Base::Name(other) => Some(Asked::Least(other)),
            },
            (Asked::Over(name), start, Base::Name(of)) if of == name => match start {
                Base::Length => None,
                Base::Name(other) => Some(Asked::Over(other)),
                Base::Zero => return None,
            },
            (Asked::Past(name, other), Base::Name(low), Base::Name(high))
                if (low, high) == (other, name) =>
            {
                None
            }
            // (The name is another, and what it is over that.)
            (Asked::Least(name), Base::Zero, Base::Name(other)) => Some(Asked::Past(name, other)),
            // (The name is the length, and what it is over it.)
            (Asked::Least(name), Base::Zero, Base::Length) => Some(Asked::Over(name)),
            (Asked::Length, start, Base::Length) => match start {
                Base::Zero => None,
                Base::Name(other) => Some(Asked::Least(other)),
                Base::Length => return None,
            },
            // (The length is what is left past the name, and the name.)
            (Asked::Length, Base::Zero, Base::Name(other)) => Some(Asked::Room(other)),
            _ => return None,
        };
        let least = self.least.checked_add(by)?;
        Some(match asked {
            Some(asked) => Left::Other(Self { asked, least }),
            None if least <= 0 => Left::Nothing,
            None => Left::All,
        })
    }

    /// [`Self::left_by`] where `one` is not `other`: a number that is no less than
    /// one that it is not is no less than the next.
    fn left_by_apart(self, one: Sum, other: Sum) -> Option<Left> {
        // (What is asked about is not `by`.)
        let by = match (self.asked, one.base, other.base) {
            (Asked::Room(name), Base::Length, Base::Name(of))
            | (Asked::Least(name), Base::Name(of), Base::Zero)
                if of == name =>
            {
                other.add.checked_sub(one.add)?
            }
            (Asked::Length, Base::Length, Base::Zero) => other.add.checked_sub(one.add)?,
            _ => return None,
        };
        let less = self.more(-1)?;
        (by == less.least).then_some(Left::Less(less))
    }
}

/// The whole number that `node` is written as, with its sign.
fn number(ast: &Ast, node: Node) -> Option<i64> {
    let node = skip_parentheses(ast, node);
    if node.kind(ast) == SyntaxKind::PrefixUnaryExpression
        && node.operator(ast) == SyntaxKind::MinusToken
    {
        return number_alone(ast, skip_parentheses(ast, node.operand(ast)))?.checked_neg();
    }
    number_alone(ast, node)
}

fn number_alone(ast: &Ast, node: Node) -> Option<i64> {
    let whole = super::whole(ast, node)?;
    i64::from(u32::try_from(whole).ok()?).into()
}

/// The name that `node` steps by one, by how much, and whether it gives the value
/// before the step.
fn stepped(ast: &Ast, node: Node) -> Option<(Node, i64, bool)> {
    let is_postfix = node.kind(ast) == SyntaxKind::PostfixUnaryExpression;
    if !is_postfix && node.kind(ast) != SyntaxKind::PrefixUnaryExpression {
        return None;
    }
    let by = match node.operator(ast) {
        SyntaxKind::PlusPlusToken => 1,
        SyntaxKind::MinusMinusToken => -1,
        _ => return None,
    };
    Some((skip_parentheses(ast, node.operand(ast)), by, is_postfix))
}

/// The numbers written in the array that the loop over `node` goes over, if each is
/// one: the least and the greatest.
fn numbers_of(ast: &Ast, node: Node) -> Option<(i64, i64)> {
    let node = skip_parentheses(ast, node);
    if node.kind(ast) != SyntaxKind::ArrayLiteralExpression {
        return None;
    }
    let mut ends: Option<(i64, i64)> = None;
    for element in node.elements(ast).iter() {
        let value = number(ast, element)?;
        ends = Some(ends.map_or((value, value), |(low, high)| {
            (low.min(value), high.max(value))
        }));
    }
    ends
}

/// The loop whose turn gives `declaration` its value.
pub(super) fn loop_of(ast: &Ast, declaration: Node) -> Option<Node> {
    let mut whole = declaration;
    if whole.kind(ast) == SyntaxKind::BindingElement {
        whole = whole.parent(ast).parent(ast);
    }
    if whole.kind(ast) != SyntaxKind::VariableDeclaration || whole.initializer(ast).is_some() {
        return None;
    }
    let statement = whole.parent(ast).parent(ast);
    matches!(
        statement.kind(ast),
        SyntaxKind::ForOfStatement | SyntaxKind::ForInStatement
    )
    .then_some(statement)
}

impl Rules<'_, '_, '_> {
    /// Whether `key` is an index within what `row` reads, by a test or a value on
    /// each way to the read.
    pub(super) fn is_index_within(&mut self, row: &Row, key: Node) -> bool {
        let ast = self.ast;
        let Some(index) = self.sum_of(key, row, Read::Before) else {
            return false;
        };
        let demands = match index.base {
            Base::Zero if index.add < 0 => None,
            Base::Zero => index
                .add
                .checked_add(1)
                .map(|least| [Demand::new(Asked::Length, least); 2]),
            // (`v[v.length - 1]` asks for as many as it takes off.)
            Base::Length if index.add >= 0 => None,
            Base::Length => index
                .add
                .checked_neg()
                .map(|least| [Demand::new(Asked::Length, least); 2]),
            Base::Name(name) => {
                index
                    .add
                    .checked_add(1)
                    .zip(index.add.checked_neg())
                    .map(|(room, least)| {
                        [
                            Demand::new(Asked::Least(name), least),
                            Demand::new(Asked::Room(name), room),
                        ]
                    })
            }
        };
        let (Some(demands), Some(from)) = (demands, self.flow_of_root(row.node)) else {
            return false;
        };
        let at = (from, function_around(ast, row.node));
        demands
            .into_iter()
            .all(|demand| self.is_met(row, at, demand, NESTED))
    }

    /// Whether `demand` is met at `at`, asked once.
    fn is_met(&mut self, row: &Row, at: At, demand: Demand, nested: usize) -> bool {
        if demand.asked == Asked::Length && demand.least <= 0 {
            return true;
        }
        let Some(nested) = nested.checked_sub(1).filter(|_| self.pay(1)) else {
            return false;
        };
        let key = (row.array.clone(), at.0, demand);
        if let Some(&known) = self.writers.least.get(&key) {
            return known;
        }
        // (One that asks itself is told by nothing.)
        self.writers.least.insert(key.clone(), false);
        let is_met = self.is_met_before(row, at, demand, nested);
        self.writers.least.insert(key, is_met);
        is_met
    }

    /// [`Self::is_met`], by the ways to `at`.
    fn is_met_before(&mut self, row: &Row, at: At, demand: Demand, nested: usize) -> bool {
        let ast = self.ast;
        // The most that was asked at each place, and how many times more was.
        let mut most: FxHashMap<(FlowNodeId, Asked), (i64, usize)> = FxHashMap::default();
        let mut steps = 0_usize;
        let mut stack = vec![(at, demand)];
        while let Some(((at, function), demand)) = stack.pop() {
            if demand.asked == Asked::Length && demand.least <= 0 {
                continue;
            }
            if at.is_nil() || self.is_start(at) {
                let Some(before) = self.around_kept(function, demand, row) else {
                    return false;
                };
                stack.push((before, demand));
                continue;
            }
            let (known, times) = most.entry((at, demand.asked)).or_insert((i64::MIN, 0));
            if *known >= demand.least {
                continue;
            }
            *known = demand.least;
            *times = times.saturating_add(1);
            if *times > AGAIN {
                return false;
            }
            steps = steps.saturating_add(1);
            if steps % 16 == 1 && !self.pay(1) {
                return false;
            }
            let before = match self.passed_at(at) {
                Some(passed) => {
                    match self.asked_before(row, (at, function), passed, demand, nested) {
                        Ok(Some(before)) => before,
                        Ok(None) => continue,
                        Err(Untold) => return false,
                    }
                }
                None => demand,
            };
            let flows = self.flows_before(at).into_iter();
            stack.extend(flows.map(|flow| ((flow, function), before)));
        }
        true
    }

    /// Where a way back goes on from the start of `function`, a function that is
    /// written as a value: around it, where nothing that `demand` is about may change
    /// before it is called.
    fn around_kept(&mut self, function: Node, demand: Demand, row: &Row) -> Option<At> {
        let ast = self.ast;
        // (A callback that is run in place reads the names as they were there.)
        let is_name_kept = demand
            .names()
            .all(|name| !self.checker.is_symbol_assigned(name))
            || self.is_run_at_once(function);
        let is_kept = is_name_kept
            && match demand.asked {
                Asked::Least(_) | Asked::Past(..) => true,
                Asked::Over(_) => false,
                Asked::Room(_) | Asked::Length => self.is_kept_around(row),
            };
        if !is_kept {
            return None;
        }
        super::around(ast, function).map(|flow| (flow, function_around(ast, function)))
    }

    /// What is asked before the flow node `at` passes `passed`, where `demand` is
    /// asked past it: nothing where that tells it.
    fn asked_before(
        &mut self,
        row: &Row,
        (at, function): At,
        passed: Passed,
        demand: Demand,
        nested: usize,
    ) -> Result<Option<Demand>, Untold> {
        let ast = self.ast;
        if matches!(demand.asked, Asked::Over(_)) {
            let growers = self.growers_of(row).ok_or(Untold)?;
            // (`[v[0]] = [e]`, `v[0] ??= e`.)
            if let Passed::Given(target) = passed
                && growers.iter().any(|one| one.at == target)
            {
                return Err(Untold);
            }
            if let Passed::Called(node) | Passed::Grown(node) = passed {
                return if self.holds_any(node, &growers) {
                    Err(Untold)
                } else {
                    Ok(Some(demand))
                };
            }
        }
        match passed {
            Passed::Called(call) => {
                let taken = row
                    .shorteners
                    .iter()
                    .filter(|one| self.holds(call, one.at))
                    .map(|one| {
                        if one.at == call {
                            one.taken
                        } else {
                            Taken::Any
                        }
                    })
                    .try_fold(0_i64, |all, taken| match taken {
                        Taken::One => all.checked_add(1),
                        Taken::Some | Taken::Any => None,
                    });
                if demand.is_of_names() || taken == Some(0) {
                    return Ok(Some(demand));
                }
                taken
                    .and_then(|taken| demand.more(taken))
                    .map(Some)
                    .ok_or(Untold)
            }
            Passed::Grown(node) => Ok(self.asked_before_growth(row, node, demand)),
            Passed::Given(target) => self.asked_before_given(row, target, demand),
            Passed::Test(test, outcome) => {
                let mut demand = demand;
                let mut facts = self.facts_of(test, outcome, (at, function), row);
                for fact in facts.clone() {
                    facts.extend(self.next_past(row, (at, function), fact, demand, nested));
                }
                for fact in facts {
                    match demand.left_by(fact) {
                        Left::Nothing => return Ok(None),
                        Left::Other(other)
                            if self.is_worth_asking(other)
                                && self.is_met(row, (at, function), other, nested) =>
                        {
                            return Ok(None);
                        }
                        Left::Less(less) => demand = less,
                        Left::Other(_) | Left::All => {}
                    }
                }
                Ok(Some(demand))
            }
        }
    }

    /// Whether `demand` may be told by more than chance: one name less another is, where
    /// neither is given a value again.
    fn is_worth_asking(&mut self, demand: Demand) -> bool {
        !matches!(demand.asked, Asked::Past(..))
            || demand
                .names()
                .all(|name| !self.checker.is_symbol_assigned(name))
    }

    /// What `fact`, that a name or the length is not a number, tells where it is no less:
    /// that it is no less than the next. Asked only where `demand` may use it.
    fn next_past(
        &mut self,
        row: &Row,
        at: At,
        fact: Fact,
        demand: Demand,
        nested: usize,
    ) -> Option<Fact> {
        let Fact::Apart(one, other) = fact else {
            return None;
        };
        let (of, number) = match (one.base, other.base) {
            (_, Base::Zero) => (one, other),
            (Base::Zero, _) => (other, one),
            _ => return None,
        };
        let asked = match (demand.asked, of.base) {
            (Asked::Length, Base::Name(name)) => Asked::Least(name),
            (Asked::Least(asked), Base::Name(name))
                if self.is_worth_asking(Demand::new(Asked::Past(asked, name), 0)) =>
            {
                Asked::Least(name)
            }
            (Asked::Least(_), Base::Length) => Asked::Length,
            _ => return None,
        };
        let least = number.add.checked_sub(of.add)?;
        let next = least.checked_add(1)?;
        self.is_met(row, at, Demand::new(asked, least), nested)
            .then_some(Fact::Most(Sum { add: next, ..ZERO }, Sum { add: 0, ..of }))
    }

    /// What is asked before `target` is given its value, where `demand` is asked past
    /// it.
    fn asked_before_given(
        &mut self,
        row: &Row,
        target: Node,
        demand: Demand,
    ) -> Result<Option<Demand>, Untold> {
        let ast = self.ast;
        let name = demand.names().find(|&name| self.is_given_to(target, name));
        if let Some(statement) = loop_of(ast, target) {
            for fact in self.facts_of_turn(statement, target, row) {
                if matches!(demand.left_by(fact), Left::Nothing) {
                    return Ok(None);
                }
            }
        } else if let Some(name) = name {
            let value = self.sum_given(target, name, row).ok_or(Untold)?;
            return demand.before_given(name, value);
        }
        if let Some(name) = name {
            // (`for (const i of [0, 1])`, of which the length may be told before.)
            let numbers = loop_of(ast, target)
                .and_then(|statement| numbers_of(ast, statement.expression(ast)));
            return match (demand.asked, numbers) {
                (Asked::Room(_), Some((_, greatest))) => {
                    let value = Sum {
                        add: greatest,
                        ..ZERO
                    };
                    demand.before_given(name, value)
                }
                _ => Err(Untold),
            };
        }
        if demand.is_of_names() {
            return Ok(Some(demand));
        }
        if row.keys.iter().any(|&key| self.is_given_to(target, key)) {
            return Err(Untold);
        }
        let is_array = row
            .root
            .is_some_and(|root| is_declared(ast, target) && target.symbol(ast) == root);
        if !is_array {
            return Ok(Some(demand));
        }
        let count = Some(target)
            .filter(|_| !row.is_member && target.kind(ast) == SyntaxKind::VariableDeclaration)
            .map(|target| target.initializer(ast))
            .filter(|made| made.is_some())
            .and_then(|made| self.count_made(made));
        let is_told = demand.asked == Asked::Length
            && count
                .is_some_and(|count| i64::try_from(count).is_ok_and(|count| count >= demand.least));
        if is_told { Ok(None) } else { Err(Untold) }
    }

    /// What is asked before `node` adds to the array of `row`, where `demand` is asked
    /// past it: `v.push(e)`, or `v[0] = e`, past which there is one. Not where it may
    /// have thrown, which a way out of its `try` passes too.
    fn asked_before_growth(&mut self, row: &Row, node: Node, demand: Demand) -> Option<Demand> {
        let ast = self.ast;
        if demand.is_of_names() || is_in_try(ast, node, row.function) {
            return Some(demand);
        }
        if node.kind(ast) == SyntaxKind::BinaryExpression {
            let target = past_marks(ast, node.left(ast));
            let is_first = target.kind(ast) == SyntaxKind::ElementAccessExpression
                && number(ast, target.argument_expression(ast)) == Some(0)
                && self.is_read_of(target.expression(ast), row);
            return Some(demand).filter(|demand| {
                !(is_first && demand.asked == Asked::Length && demand.least <= 1)
            });
        }
        let callee = node.expression(ast);
        if is_optional_chain(ast, node) || !self.is_read_of(callee.expression(ast), row) {
            return Some(demand);
        }
        let added = node
            .arguments(ast)
            .iter()
            .filter(|argument| argument.kind(ast) != SyntaxKind::SpreadElement)
            .count();
        let less = i64::try_from(added).ok().and_then(i64::checked_neg);
        less.and_then(|less| demand.more(less)).or(Some(demand))
    }

    /// What is told where the loop `statement` gives `target` an element, an index or a
    /// pair: that there is one, and of an index, that it is within the array.
    fn facts_of_turn(&mut self, statement: Node, target: Node, row: &Row) -> Vec<Fact> {
        let ast = self.ast;
        let mut facts = Vec::new();
        if statement.kind(ast) == SyntaxKind::ForInStatement {
            return facts;
        }
        let over = statement.expression(ast);
        let is_row = self
            .array_gone_over(over)
            .is_some_and(|array| self.is_read_of(array, row))
            && (!row.is_member || self.is_same_within(row, statement));
        let length = Sum {
            base: Base::Length,
            add: 0,
        };
        if is_row {
            facts.push(Fact::Most(Sum { add: 1, ..ZERO }, length));
        }
        let name = Sum {
            base: Base::Name(target.symbol(ast)),
            add: 0,
        };
        if let Some((least, _)) = numbers_of(ast, over) {
            facts.push(Fact::Most(Sum { add: least, ..ZERO }, name));
        } else if self.gives_indices(statement, target) {
            facts.push(Fact::Most(ZERO, name));
            if is_row {
                facts.push(Fact::Most(Sum { add: 1, ..name }, length));
            }
        }
        facts
    }

    /// What `target`, the name `name`, is given: of the values before it.
    fn sum_given(&mut self, target: Node, name: SymbolId, row: &Row) -> Option<Sum> {
        let ast = self.ast;
        if target.kind(ast) == SyntaxKind::Identifier {
            return self.sum_assigned(target, name, row);
        }
        let value = (target.kind(ast) == SyntaxKind::VariableDeclaration)
            .then(|| target.initializer(ast))
            .filter(|value| value.is_some())?;
        self.sum_of(value, row, Read::Past)
    }

    /// What the assignment to `target`, the name `name`, gives it: of the values
    /// before it.
    fn sum_assigned(&mut self, target: Node, name: SymbolId, row: &Row) -> Option<Sum> {
        let ast = self.ast;
        let write = write_of(ast, target)?;
        let by = |add| Sum {
            base: Base::Name(name),
            add,
        };
        if let Some((_, step, _)) = stepped(ast, write) {
            return Some(by(step));
        }
        if write.kind(ast) != SyntaxKind::BinaryExpression {
            return None;
        }
        let value = write.right(ast);
        match write.operator_token(ast).kind(ast) {
            SyntaxKind::EqualsToken => self.sum_of(value, row, Read::Past),
            SyntaxKind::PlusEqualsToken => number(ast, value).map(by),
            SyntaxKind::MinusEqualsToken => number(ast, value)?.checked_neg().map(by),
            _ => None,
        }
    }

    /// The array whose elements, indices or pairs a loop over `node` takes.
    fn array_gone_over(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let of = ["keys", "entries", "values"]
            .into_iter()
            .find_map(|method| self.asked_for_keys(node, method));
        match of {
            // (`Object.keys(v)` is of another list.)
            Some(of) if of.parent(ast).kind(ast) == SyntaxKind::PropertyAccessExpression => {
                Some(of)
            }
            Some(_) => None,
            None => self.is_array_value(node).then_some(node),
        }
    }

    /// What `test` tells where it has the outcome `outcome` at `at`: a comparison of
    /// two sums, a sum alone, each of a `&&` that is true or a `||` that is false,
    /// and what a `const` was given that is tested by its name.
    fn facts_of(&mut self, test: Node, outcome: bool, at: At, row: &Row) -> Vec<Fact> {
        let ast = self.ast;
        let mut facts = Vec::new();
        // (Of what was told before, the array may have grown since.)
        let mut told_before = Vec::new();
        let mut stack = vec![(test, outcome, false)];
        while let Some((node, outcome, is_named)) = stack.pop() {
            let (node, Some(outcome)) = past_negations(ast, node, Some(outcome)) else {
                continue;
            };
            let every = (node.kind(ast) == SyntaxKind::BinaryExpression)
                .then(|| node.operator_token(ast).kind(ast));
            match every {
                Some(SyntaxKind::AmpersandAmpersandToken) if outcome => {
                    stack
                        .extend([node.left(ast), node.right(ast)].map(|one| (one, true, is_named)));
                    continue;
                }
                Some(SyntaxKind::BarBarToken) if !outcome => {
                    stack.extend(
                        [node.left(ast), node.right(ast)].map(|one| (one, false, is_named)),
                    );
                    continue;
                }
                // (Of any other logical one, the right side may not be run.)
                Some(operator) => {
                    if is_comparison(operator) {
                        let facts = if is_named {
                            &mut told_before
                        } else {
                            &mut facts
                        };
                        self.facts_compared(node, outcome, (row, is_named), facts);
                    }
                    continue;
                }
                None => {}
            }
            if let Some(place) = self.place_read_through(node, row)
                && !is_named
            {
                facts.extend(self.fact_of_place(node, place, row));
            } else if let Some(sum) = self.sum_tested(node, row, is_named) {
                let facts = if is_named {
                    &mut told_before
                } else {
                    &mut facts
                };
                facts.extend(compared(sum, ZERO, !outcome));
            } else if !is_named
                && node.kind(ast) == SyntaxKind::Identifier
                && let Some(value) = self.condition_kept(node, at, row)
            {
                stack.push((value, outcome, true));
            }
        }
        facts.extend(told_before.into_iter().filter(|fact| match fact {
            Fact::Most(low, _) => low.base != Base::Length,
            Fact::Apart(one, other) => ![one.base, other.base].contains(&Base::Length),
        }));
        facts
    }

    /// The sum that `node` is, of a test: one that a name was given steps nothing, as
    /// its names are what they were.
    fn sum_tested(&mut self, node: Node, row: &Row, is_named: bool) -> Option<Sum> {
        let is_step = stepped(self.ast, skip_parentheses(self.ast, node)).is_some();
        (!(is_named && is_step))
            .then(|| self.sum_of(node, row, Read::Past))
            .flatten()
    }

    /// Adds to `facts` what the comparison `node` tells where it has the outcome
    /// `outcome`.
    fn facts_compared(
        &mut self,
        node: Node,
        outcome: bool,
        (row, is_named): (&Row, bool),
        facts: &mut Vec<Fact>,
    ) {
        let ast = self.ast;
        let sides_of = sides(ast, node);
        if !is_named {
            for (one, ..) in sides_of {
                if let Some(place) = self.place_read_through(one, row) {
                    facts.extend(self.fact_of_place(node, place, row));
                }
            }
        }
        let [(left, operator, right), _] = sides_of;
        let steps = [left, right]
            .into_iter()
            .filter(|&side| has_step(ast, side))
            .count();
        let (Some(one), Some(other)) = (
            self.sum_tested(left, row, is_named),
            self.sum_tested(right, row, is_named),
        ) else {
            return;
        };
        // (`i > i--` reads the name before its step.)
        if steps > 0 && one.base == other.base || steps > 1 {
            return;
        }
        if let Some((is_equal, _)) = equality(operator, outcome) {
            facts.extend(compared(one, other, is_equal));
            return;
        }
        let next = |sum: Sum| {
            Some(Sum {
                add: sum.add.checked_add(1)?,
                ..sum
            })
        };
        let fact = match (operator, outcome) {
            (SyntaxKind::LessThanToken, true) | (SyntaxKind::GreaterThanEqualsToken, false) => {
                next(one).map(|one| Fact::Most(one, other))
            }
            (SyntaxKind::LessThanEqualsToken, true) | (SyntaxKind::GreaterThanToken, false) => {
                Some(Fact::Most(one, other))
            }
            (SyntaxKind::GreaterThanToken, true) | (SyntaxKind::LessThanEqualsToken, false) => {
                next(other).map(|other| Fact::Most(other, one))
            }
            (SyntaxKind::GreaterThanEqualsToken, true) | (SyntaxKind::LessThanToken, false) => {
                Some(Fact::Most(other, one))
            }
            _ => None,
        };
        facts.extend(fact);
    }

    /// What the test `test`, which reads a member of the element at `place`, tells of
    /// the length: not where it may shorten the array past its read.
    fn fact_of_place(&mut self, test: Node, place: usize, row: &Row) -> Option<Fact> {
        if row.shorteners.iter().any(|one| self.holds(test, one.at)) {
            return None;
        }
        let add = i64::try_from(place).ok()?.checked_add(1)?;
        let length = Sum {
            base: Base::Length,
            add: 0,
        };
        Some(Fact::Most(Sum { add, ..ZERO }, length))
    }

    /// The condition that the `const` `name` was given, where nothing that it is
    /// about has changed on the ways from there to `at`.
    fn condition_kept(&mut self, name: Node, at: At, row: &Row) -> Option<Node> {
        let ast = self.ast;
        let symbol = self.checker.get_resolved_symbol(name);
        let value = self.value_of_const(symbol)?;
        let declaration = self.checker.sym(symbol).value_declaration;
        if function_around(ast, declaration) != row.function
            || value.kind(ast) == SyntaxKind::Identifier
            || !self.pay_walk(value)
            || self.holds_any(value, &row.shorteners)
        {
            return None;
        }
        let mut names = row.keys.to_vec();
        let mut stack = vec![value];
        while let Some(node) = stack.pop() {
            // (`i < v.length && i++ > 0`: what its first part told may be so no more.)
            if stepped(ast, node).is_some() || is_assignment_target(ast, node) {
                return None;
            }
            if node.kind(ast) == SyntaxKind::Identifier {
                names.push(self.checker.get_resolved_symbol(node));
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
        let mut stack = self.flows_before(at.0);
        while let Some(at) = stack.pop() {
            if at.is_nil() || self.is_start(at) {
                return None;
            }
            if !met.insert(at) {
                continue;
            }
            if met.len() % 16 == 1 && !self.pay(1) {
                return None;
            }
            match self.passed_at(at) {
                Some(Passed::Given(target)) if target == declaration => continue,
                Some(Passed::Given(target))
                    if names.iter().any(|&name| self.is_given_to(target, name)) =>
                {
                    return None;
                }
                Some(Passed::Called(call))
                    if row.shorteners.iter().any(|one| self.holds(call, one.at)) =>
                {
                    return None;
                }
                _ => stack.extend(self.flows_before(at)),
            }
        }
        Some(value)
    }

    /// The sum that `node` is written as: a number, a name of whole numbers or a
    /// length of what `row` reads, with numbers added to it or taken from it. Its
    /// names are read at `read`.
    fn sum_of(&mut self, node: Node, row: &Row, read: Read) -> Option<Sum> {
        let ast = self.ast;
        let mut add = 0_i64;
        let mut node = skip_parentheses(ast, node);
        loop {
            if let Some(alone) = number(ast, node) {
                return Some(Sum {
                    base: Base::Zero,
                    add: add.checked_add(alone)?,
                });
            }
            match node.kind(ast) {
                SyntaxKind::BinaryExpression => {
                    let (left, right) = (node.left(ast), node.right(ast));
                    let (by, rest) = match (
                        node.operator_token(ast).kind(ast),
                        number(ast, left),
                        number(ast, right),
                    ) {
                        (SyntaxKind::PlusToken, _, Some(by)) => (by, left),
                        (SyntaxKind::PlusToken, Some(by), None) => (by, right),
                        (SyntaxKind::MinusToken, _, Some(by)) => (by.checked_neg()?, left),
                        _ => return None,
                    };
                    add = add.checked_add(by)?;
                    node = skip_parentheses(ast, rest);
                }
                SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => {
                    let (name, by, is_before) = stepped(ast, node)?;
                    // (`i--` is one more than `i` past it, `--i` one less than before.)
                    let by = match (read, is_before) {
                        (Read::Past, true) => by.checked_neg()?,
                        (Read::Before, false) => by,
                        (Read::Past, false) | (Read::Before, true) => 0,
                    };
                    add = add.checked_add(by)?;
                    let name = self.whole_name(name, row)?;
                    return Some(Sum {
                        base: Base::Name(name),
                        add,
                    });
                }
                SyntaxKind::Identifier => {
                    let symbol = self.checker.get_resolved_symbol(node);
                    if let Some(value) = self.value_of_const(symbol)
                        && let Some(alone) = number(ast, value)
                    {
                        return Some(Sum {
                            base: Base::Zero,
                            add: add.checked_add(alone)?,
                        });
                    }
                    let name = self.whole_name(node, row)?;
                    return Some(Sum {
                        base: Base::Name(name),
                        add,
                    });
                }
                SyntaxKind::PropertyAccessExpression => {
                    let is_length = node.name(ast).text(ast) == "length"
                        && !is_optional_chain(ast, node)
                        && self.is_read_of(node.expression(ast), row);
                    return is_length.then_some(Sum {
                        base: Base::Length,
                        add,
                    });
                }
                _ => return None,
            }
        }
    }

    /// The variable that `node` names, where each value that it has is a whole number
    /// that the flow of the function of `row` gives it, or that nothing gives it
    /// again.
    fn whole_name(&mut self, node: Node, row: &Row) -> Option<SymbolId> {
        let ast = self.ast;
        let node = skip_parentheses(ast, node);
        if node.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.checker.get_resolved_symbol(node);
        self.is_whole_in(symbol, row.function).then_some(symbol)
    }

    /// Whether the variable of `symbol` holds whole numbers alone, which the flow of
    /// `function` gives it, or that of one that runs it in place, or nothing gives it
    /// again.
    pub(super) fn is_whole_in(&mut self, symbol: SymbolId, function: Node) -> bool {
        let declaration = self.checker.sym(symbol).value_declaration;
        if !self.is_whole(symbol) {
            return false;
        }
        if !self.checker.is_symbol_assigned(symbol) {
            return true;
        }
        let declaring = function_around(self.ast, declaration);
        let mut at = function;
        while at != declaring {
            if at.is_nil() || !self.is_run_at_once(at) {
                return false;
            }
            at = function_around(self.ast, at);
        }
        true
    }

    /// Whether the variable of `symbol` holds whole numbers alone, each given to it by
    /// the function that declares it: a number written there, a length, the index of
    /// an element, or another such variable, with numbers added.
    fn is_whole(&mut self, symbol: SymbolId) -> bool {
        if let Some(&known) = self.writers.whole.get(&symbol) {
            return known;
        }
        let mut met: FxHashSet<SymbolId> = FxHashSet::default();
        let mut stack = vec![symbol];
        let mut is_whole = true;
        while let Some(symbol) = stack.pop() {
            if !met.insert(symbol) || self.writers.whole.get(&symbol) == Some(&true) {
                continue;
            }
            match self.names_given(symbol) {
                Some(names) => stack.extend(names),
                None => {
                    is_whole = false;
                    break;
                }
            }
        }
        if is_whole {
            self.writers
                .whole
                .extend(met.into_iter().map(|symbol| (symbol, true)));
        } else {
            self.writers.whole.insert(symbol, false);
        }
        is_whole
    }

    /// The names whose values the variable of `symbol` is given, with whole numbers
    /// added, where it is given nothing else but whole numbers.
    fn names_given(&mut self, symbol: SymbolId) -> Option<Vec<SymbolId>> {
        let ast = self.ast;
        let declaration = self.checker.sym(symbol).value_declaration;
        if symbol == SymbolId::NIL || declaration.is_nil() {
            return None;
        }
        let function = function_around(ast, declaration);
        if function.is_nil() || declaration.name(ast).kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let mut names = Vec::new();
        if let Some(statement) = loop_of(ast, declaration) {
            if !self.gives_indices(statement, declaration) {
                return None;
            }
        } else if declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.exclamation_token(ast).is_some()
        {
            return None;
        } else if declaration.initializer(ast).is_some() {
            names.extend(self.name_added_to(declaration.initializer(ast))?);
        }
        if !self.checker.is_symbol_assigned(symbol) {
            let is_given =
                loop_of(ast, declaration).is_some() || declaration.initializer(ast).is_some();
            return is_given.then_some(names);
        }
        if !self.pay_walk(function) {
            return None;
        }
        let spelled = declaration.name(ast).text(ast);
        let mut leaves = FxHashMap::default();
        for found in uses_of(ast, function.body(ast), spelled) {
            if !is_assignment_target(ast, found) || !self.is_name_of(found, symbol) {
                continue;
            }
            // (The flow past a jump does not pass the `finally`.)
            if function_around(ast, found) != function
                || self.is_past_a_jump(found, function, &mut leaves)
            {
                return None;
            }
            let write = write_of(ast, found)?;
            if stepped(ast, write).is_some() {
                continue;
            }
            if write.kind(ast) != SyntaxKind::BinaryExpression {
                return None;
            }
            let value = write.right(ast);
            match write.operator_token(ast).kind(ast) {
                SyntaxKind::EqualsToken => names.extend(self.name_added_to(value)?),
                SyntaxKind::PlusEqualsToken | SyntaxKind::MinusEqualsToken => {
                    number(ast, value)?;
                }
                _ => return None,
            }
        }
        Some(names)
    }

    /// Whether each turn of the loop `statement` gives `declaration` a whole number:
    /// one that is written there, or the index of an element of an array.
    fn gives_indices(&mut self, statement: Node, declaration: Node) -> bool {
        let ast = self.ast;
        if statement.kind(ast) != SyntaxKind::ForOfStatement {
            return false;
        }
        let over = statement.expression(ast);
        let method = if declaration.kind(ast) == SyntaxKind::BindingElement {
            if !super::bounds::is_first_of_pair(ast, declaration) {
                return false;
            }
            "entries"
        } else if numbers_of(ast, over).is_some() {
            return true;
        } else {
            "keys"
        };
        self.asked_for_keys(over, method)
            .is_some_and(|of| of.parent(ast).kind(ast) == SyntaxKind::PropertyAccessExpression)
    }

    /// The name that `value`, a sum of whole numbers, starts from, if it does from
    /// one; none of another expression.
    #[expect(
        clippy::option_option,
        reason = "a number that starts from no name is not what is no number"
    )]
    fn name_added_to(&mut self, value: Node) -> Option<Option<SymbolId>> {
        let ast = self.ast;
        let mut node = skip_parentheses(ast, value);
        loop {
            if number(ast, node).is_some() {
                return Some(None);
            }
            if let Some((name, ..)) = stepped(ast, node) {
                node = name;
            }
            match node.kind(ast) {
                SyntaxKind::BinaryExpression => {
                    let (left, right) = (node.left(ast), node.right(ast));
                    let is_plus = node.operator_token(ast).kind(ast) == SyntaxKind::PlusToken;
                    let is_minus = node.operator_token(ast).kind(ast) == SyntaxKind::MinusToken;
                    node = if (is_plus || is_minus) && number(ast, right).is_some() {
                        left
                    } else if is_plus && number(ast, left).is_some() {
                        right
                    } else {
                        return None;
                    };
                    node = skip_parentheses(ast, node);
                }
                SyntaxKind::Identifier => {
                    let symbol = self.checker.get_resolved_symbol(node);
                    if let Some(value) = self.value_of_const(symbol)
                        && number(ast, value).is_some()
                    {
                        return Some(None);
                    }
                    return Some(Some(symbol));
                }
                SyntaxKind::PropertyAccessExpression => {
                    let of = node.expression(ast);
                    let is_length = node.name(ast).text(ast) == "length"
                        && !is_optional_chain(ast, node)
                        && (self.is_array_value(of) || self.is_string_value(of));
                    return is_length.then_some(None);
                }
                _ => return None,
            }
        }
    }

    /// Whether `target`, which is given a value, is the variable of `symbol`.
    pub(super) fn is_given_to(&mut self, target: Node, symbol: SymbolId) -> bool {
        match target.kind(self.ast) {
            SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement => {
                target.symbol(self.ast) == symbol
            }
            _ => self.is_name_of(target, symbol),
        }
    }
}

/// A demand that nothing tells.
struct Untold;

/// Whether `target` is a declaration.
fn is_declared(ast: &Ast, target: Node) -> bool {
    matches!(
        target.kind(ast),
        SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement
    )
}

/// What is told of `one` and `other` where they are equal (`true`), or are not.
fn compared(one: Sum, other: Sum, is_equal: bool) -> Vec<Fact> {
    if is_equal {
        vec![Fact::Most(one, other), Fact::Most(other, one)]
    } else {
        vec![Fact::Apart(one, other)]
    }
}

/// Whether `operator` compares, by an order or as equals.
const fn is_comparison(operator: SyntaxKind) -> bool {
    matches!(
        operator,
        SyntaxKind::LessThanToken
            | SyntaxKind::LessThanEqualsToken
            | SyntaxKind::GreaterThanToken
            | SyntaxKind::GreaterThanEqualsToken
            | SyntaxKind::EqualsEqualsEqualsToken
            | SyntaxKind::ExclamationEqualsEqualsToken
            | SyntaxKind::EqualsEqualsToken
            | SyntaxKind::ExclamationEqualsToken
    )
}

/// Whether the side `node` of a comparison, a sum, steps its name.
fn has_step(ast: &Ast, node: Node) -> bool {
    let mut at = skip_parentheses(ast, node);
    while at.kind(ast) == SyntaxKind::BinaryExpression {
        let left = skip_parentheses(ast, at.left(ast));
        at = if number(ast, left).is_some() {
            skip_parentheses(ast, at.right(ast))
        } else {
            left
        };
    }
    stepped(ast, at).is_some()
}

/// Whether `node` is within a `try` of `function`.
fn is_in_try(ast: &Ast, node: Node, function: Node) -> bool {
    let mut at = node;
    while at.is_some() && at != function {
        if at.kind(ast) == SyntaxKind::TryStatement {
            return true;
        }
        at = at.parent(ast);
    }
    false
}
