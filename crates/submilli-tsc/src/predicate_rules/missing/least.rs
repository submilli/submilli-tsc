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
//! `i < n` is `i <= n - 1`; but a number of the caller's that something is compared with
//! may be none (`numbers`).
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

use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use super::bounds::{Array, Part, Row, Taken};
use super::lengths::Far;
use super::runs::Runs;
use super::{Case, Passed, What, equality, function_around, sides};
use crate::asserted::tests_asserted;
use crate::ast::{
    Ast, is_assignment_target, is_iteration_statement, is_node_descendant_of, is_optional_chain,
    skip_parentheses,
};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{past_casts, past_marks, past_negations, uses_of, write_of};
use crate::prelude::{FlowNodeId, Node, SymbolId, SyntaxKind};

/// The questions asked one within another: of what an index is compared with.
pub(super) const NESTED: usize = 4;
/// The numbers and names that one index is written with.
const TERMS: usize = 8;
/// The times that more is asked at one place of a flow than before: a way round a
/// loop that asks for more at each turn never ends.
const AGAIN: usize = 8;

/// What holds a number that is compared with the length of the array that is read.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::predicate_rules) enum Holder {
    /// The value of this name: a whole number, or ([`Rules::name_of_number`]) the whole number
    /// no more than it.
    Symbol(SymbolId),
    /// Of such a name, the whole number no less than it.
    Above(SymbolId),
    /// The length of another array.
    Far(Far),
}

impl Holder {
    const fn symbol(self) -> Option<SymbolId> {
        match self {
            Self::Symbol(symbol) | Self::Above(symbol) => Some(symbol),
            Self::Far(_) => None,
        }
    }

    pub(super) const fn far(self) -> Option<Far> {
        match self {
            Self::Far(far) => Some(far),
            Self::Symbol(_) | Self::Above(_) => None,
        }
    }
}

/// What an expression of whole numbers starts from.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Base {
    Zero,
    Name(Holder),
    /// The length of the array that is read.
    Length,
}

/// A base and the whole number added to it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Sum {
    pub(super) base: Base,
    pub(super) add: i64,
}

const ZERO: Sum = Sum {
    base: Base::Zero,
    add: 0,
};

/// The length of the array that is read.
const LENGTH: Sum = Sum {
    base: Base::Length,
    add: 0,
};

/// When the names of an expression are read: before what the expression itself
/// steps (`v[i++]`), or past it (`while (i--)`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Read {
    Before,
    Past,
}

/// What a test, or a value that is given, tells.
#[derive(Clone, Copy)]
pub(super) enum Fact {
    /// The first is no more than the second.
    Most(Sum, Sum),
    /// They are not equal.
    Apart(Sum, Sum),
}

/// What is asked of a place in the flow.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::predicate_rules) enum Asked {
    /// The length less the name.
    Room(Holder),
    /// The name.
    Least(Holder),
    /// The name less the length: of one that was given the length, that the array has not
    /// grown since.
    Over(Holder),
    /// The first name less the second.
    Past(Holder, Holder),
    /// The length.
    Length,
}

/// That what is asked is no less than a whole number.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::predicate_rules) struct Demand {
    pub(super) asked: Asked,
    pub(super) least: i64,
}

/// A place in a flow, with the function it is in.
pub(super) type At = (FlowNodeId, Node);

/// The questions that have an answer, each by the read's array, the place and what is
/// asked there, by the read, where its own place tells, and by what runs its function.
pub(in crate::predicate_rules) type Answers =
    FxHashMap<(Array, FlowNodeId, Demand, Option<Node>, Runs), Answer>;

/// What a question was answered.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::predicate_rules) enum Answer {
    Met,
    Unmet,
    /// Not met as far as it was asked: a limit, or that it asked itself, ended it.
    Cut,
}

/// Of what is asked so at each place, the most that it is told to be no less than, and the least
/// that it is not, but by a limit: more than that is told by nothing either.
pub(in crate::predicate_rules) type Ends =
    FxHashMap<(Array, FlowNodeId, Asked, Option<Node>, Runs), (Option<i64>, Option<i64>)>;

/// How the questions of one walk back are asked.
#[derive(Clone, Copy)]
pub(super) struct Nested {
    /// The questions that may be asked within them.
    pub(super) left: usize,
    /// Whether the walk starts from the read itself. (What is told of another place is so of each
    /// read past it.)
    pub(super) is_from_read: bool,
}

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
    pub(super) const fn new(asked: Asked, least: i64) -> Self {
        Self { asked, least }
    }

    /// What is asked where `more` is added to the least.
    fn more(self, more: i64) -> Option<Self> {
        let least = self.least.checked_add(more)?;
        Some(Self { least, ..self })
    }

    /// What it is asked about, but the length of the array.
    pub(super) fn holders(self) -> impl Iterator<Item = Holder> {
        let holders = match self.asked {
            Asked::Room(name) | Asked::Least(name) | Asked::Over(name) => [Some(name), None],
            Asked::Past(name, other) => [Some(name), Some(other)],
            Asked::Length => [None, None],
        };
        holders.into_iter().flatten()
    }

    /// The names that are asked about.
    pub(super) fn names(self) -> impl Iterator<Item = SymbolId> {
        self.holders().filter_map(Holder::symbol)
    }

    /// Whether it is met whatever the length of an array is.
    const fn is_met_by_any(self) -> bool {
        matches!(self.asked, Asked::Length | Asked::Least(Holder::Far(_))) && self.least <= 0
    }

    /// Whether it is about names alone, which no write of an array changes.
    pub(super) const fn is_of_names(self) -> bool {
        matches!(self.asked, Asked::Least(_) | Asked::Past(..))
    }

    /// What is asked before `given`, a name it is about, is given `value`: nothing where
    /// that tells it.
    pub(super) fn before_given(self, given: Holder, value: Sum) -> Result<Option<Self>, Untold> {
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

/// The weight of a name that is added once to a value; a half of it, of one that is halved.
const ONCE: i64 = 1 << TERMS;
/// The values that one expression is followed as (`Math.max(a, b)` is one of two).
const EITHER: usize = 64;

/// A whole number that a name is given: the names that are added, each by its weight, and whether
/// what is added to them may be less than none.
#[derive(Default, Clone)]
pub(in crate::predicate_rules) struct Added {
    names: Vec<(SymbolId, i64)>,
    is_less: bool,
}

/// The values that each name is given.
type Given = FxHashMap<SymbolId, Rc<[Added]>>;

/// The whole number that `node` is written as, with its sign.
pub(super) fn number(ast: &Ast, node: Node) -> Option<i64> {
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
pub(super) fn stepped(ast: &Ast, node: Node) -> Option<(Node, i64, bool)> {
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
        let demands = self.demands_of(row, key, true);
        self.are_met(row, demands, NESTED)
    }

    /// Whether `key` is no more than the length of what `row` reads.
    pub(super) fn is_index_up_to_end(&mut self, row: &Row, key: Node) -> bool {
        let demands = self.demands_of(row, key, false);
        self.are_met(row, demands, NESTED)
    }

    /// Whether what `row` reads has `count` elements at least, where it is read.
    pub(super) fn has_as_many(&mut self, row: &Row, count: usize) -> bool {
        self.has_as_many_within(row, count, NESTED)
    }

    /// [`Self::has_as_many`], asked `nested` within others.
    pub(super) fn has_as_many_within(&mut self, row: &Row, count: usize, nested: usize) -> bool {
        let demands = i64::try_from(count)
            .ok()
            .map(|count| vec![Demand::new(Asked::Length, count)]);
        self.are_met(row, demands, nested)
    }

    fn are_met(&mut self, row: &Row, demands: Option<Vec<Demand>>, nested: usize) -> bool {
        let (Some(demands), Some(from)) = (demands, self.flow_of_root(row.node)) else {
            return false;
        };
        let at = (from, function_around(self.ast, row.node));
        demands
            .into_iter()
            .all(|demand| self.is_met(row, at, demand, nested))
    }

    /// What is asked for `key` to be an index within what `row` reads, or (not `is_within`)
    /// no more than its length; none where it is told of no such index.
    fn demands_of(&mut self, row: &Row, key: Node, is_within: bool) -> Option<Vec<Demand>> {
        let room = i64::from(is_within);
        let mut demands = Vec::new();
        if let Some(index) = self.sum_of(key, row, Read::Before) {
            match index.base {
                Base::Zero if is_within && index.add < 0 => return None,
                Base::Zero => {
                    demands.push(Demand::new(Asked::Length, index.add.checked_add(room)?));
                }
                // (`v[v.length - 1]` asks for as many as it takes off.)
                Base::Length if index.add.checked_add(room)? > 0 => return None,
                Base::Length => demands.push(Demand::new(Asked::Length, index.add.checked_neg()?)),
                Base::Name(name) => {
                    demands.push(Demand::new(Asked::Least(name), index.add.checked_neg()?));
                    demands.push(Demand::new(Asked::Room(name), index.add.checked_add(room)?));
                }
            }
        } else if let Some((from, less)) = self.reversed(key, row) {
            // (Where both grew to `Infinity`, it is `NaN`.)
            let has_grown = |base: Base| match base {
                Base::Name(Holder::Symbol(name)) => self.writers.grown.contains(&name),
                Base::Name(_) | Base::Length | Base::Zero => false,
            };
            if has_grown(from.base) && has_grown(Base::Name(less)) {
                return None;
            }
            // (`v[n - 1 - i]`: from the last, by no less than none.)
            demands.push(Demand::new(Asked::Least(less), 0));
            let least = from.add.checked_neg()?;
            let most = from.add.checked_add(room)?;
            match from.base {
                Base::Zero => return None,
                Base::Length if most > 0 => return None,
                Base::Length => demands.push(Demand::new(Asked::Room(less), least)),
                Base::Name(name) => {
                    demands.push(Demand::new(Asked::Past(name, less), least));
                    demands.push(Demand::new(Asked::Room(name), most));
                }
            }
        } else {
            // (No more than half of the length, which is an index where there is one.)
            let whole = self.halved(key, row)?;
            demands.push(Demand::new(Asked::Length, room));
            match whole.base {
                Base::Zero => return None,
                Base::Length if whole.add > 0 => return None,
                Base::Length => {
                    demands.push(Demand::new(Asked::Length, whole.add.checked_neg()?));
                }
                Base::Name(name) => {
                    demands.push(Demand::new(Asked::Least(name), whole.add.checked_neg()?));
                    demands.push(Demand::new(Asked::Room(name), whole.add));
                }
            }
        }
        Some(demands)
    }

    /// The sum and the name that is taken from it, which `node` is written as: `n - 1 - i`.
    fn reversed(&mut self, node: Node, row: &Row) -> Option<(Sum, Holder)> {
        let ast = self.ast;
        let mut add = 0_i64;
        let (mut base, mut less) = (None, None);
        let mut stack = vec![(node, false)];
        let mut left = TERMS;
        while let Some((node, is_less)) = stack.pop() {
            left = left.checked_sub(1)?;
            let node = skip_parentheses(ast, node);
            if let Some(alone) = number(ast, node) {
                add = if is_less {
                    add.checked_sub(alone)?
                } else {
                    add.checked_add(alone)?
                };
                continue;
            }
            if node.kind(ast) == SyntaxKind::BinaryExpression {
                let is_minus = match node.operator_token(ast).kind(ast) {
                    SyntaxKind::PlusToken => false,
                    SyntaxKind::MinusToken => true,
                    _ => return None,
                };
                stack.push((node.left(ast), is_less));
                stack.push((node.right(ast), is_less != is_minus));
                continue;
            }
            if stepped(ast, node).is_some() {
                return None;
            }
            let sum = self.sum_of(node, row, Read::Before)?;
            let of = if is_less { &mut less } else { &mut base };
            if of.replace(sum).is_some() {
                return None;
            }
        }
        let (base, less): (Sum, Sum) = (base?, less?);
        let Base::Name(less) = less.base else {
            return None;
        };
        Some((
            Sum {
                add,
                base: base.base,
            },
            less,
        ))
    }

    /// The sum that `node` is half of, or less, with no fraction: `Math.floor(v.length / 2)`,
    /// `v.length >> 1`.
    fn halved(&mut self, node: Node, row: &Row) -> Option<Sum> {
        let whole = halved_from(self.ast, node)?;
        if self.is_floor(node) {
            self.sum_of(whole, row, Read::Before)
        } else {
            None
        }
    }

    /// Whether `node`, if it is a call, is of `Math`'s own.
    fn is_floor(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let node = skip_parentheses(ast, node);
        node.kind(ast) != SyntaxKind::CallExpression || self.method_of_math(node).is_some()
    }

    /// The method of `Math` that `node` calls, with no argument that is spread.
    fn method_of_math(&mut self, node: Node) -> Option<&str> {
        let ast = self.ast;
        let method = super::bounds::method_of(ast, node)?;
        let of = skip_parentheses(ast, node.expression(ast)).expression(ast);
        let of = skip_parentheses(ast, of);
        let is_spread = node
            .arguments(ast)
            .iter()
            .any(|one| one.kind(ast) == SyntaxKind::SpreadElement);
        (!is_spread && self.is_global(of) && of.text(ast) == "Math").then_some(method)
    }

    /// The arguments of `node`, a call of the method `method` of `Math`; itself, if it is none.
    pub(super) fn each_given(&mut self, node: Node, method: &str) -> Vec<Node> {
        let ast = self.ast;
        let node = skip_parentheses(ast, node);
        // (Each of one is asked of each of another.)
        if self.method_of_math(node) == Some(method) && node.arguments(ast).len() <= TERMS {
            node.arguments(ast).iter().collect()
        } else {
            vec![node]
        }
    }

    /// Whether `demand` is met at `at`, asked once.
    pub(super) fn is_met(&mut self, row: &Row, at: At, demand: Demand, nested: usize) -> bool {
        if demand.is_met_by_any() {
            return true;
        }
        let Some(nested) = nested.checked_sub(1).filter(|_| self.pay(1)) else {
            self.writers.is_cut = true;
            return false;
        };
        let is_from_read = at.1 == row.function && self.flow_of_row(row) == Some(at.0);
        // (What is told by the place of the read in the text is told of it alone, as is what an
        // order that is met past a test tells of a name that may be `NaN`; what is asked again
        // where it is read, of each read of the array at that place, here the function.)
        let is_of_read = !row.hidden.is_empty()
            || !self.writers.no_number.is_empty()
            || self.is_run_again(row.node);
        let read = if is_of_read {
            Some(row.node)
        } else {
            is_from_read.then_some(row.function)
        };
        let key = (row.array.clone(), at.0, demand, read, row.runs.clone());
        if let Some(&known) = self.writers.least.get(&key) {
            self.writers.is_cut |= known == Answer::Cut;
            return known == Answer::Met;
        }
        let of_asked = (
            row.array.clone(),
            at.0,
            demand.asked,
            read,
            row.runs.clone(),
        );
        if let Some(&(most, least)) = self.writers.ends.get(&of_asked) {
            if most.is_some_and(|most| demand.least <= most) {
                return true;
            }
            if least.is_some_and(|least| demand.least >= least) {
                return false;
            }
        }
        // (One that asks itself is told by nothing.)
        self.writers.least.insert(key.clone(), Answer::Cut);
        let was_cut = std::mem::take(&mut self.writers.is_cut);
        let asking = Nested {
            left: nested,
            is_from_read,
        };
        let is_met = self.is_met_before(row, at, demand, asking);
        let is_cut = std::mem::replace(&mut self.writers.is_cut, was_cut);
        let answer = match (is_met, is_cut) {
            (true, _) => Answer::Met,
            (false, true) => Answer::Cut,
            (false, false) => Answer::Unmet,
        };
        self.writers.least.insert(key, answer);
        let (most, least) = self.writers.ends.entry(of_asked).or_default();
        match answer {
            Answer::Met => *most = (*most).max(Some(demand.least)),
            Answer::Unmet => {
                *least = Some(least.map_or(demand.least, |least| least.min(demand.least)));
            }
            // (What asks for more may be told where this was not.)
            Answer::Cut => self.writers.is_cut = true,
        }
        is_met
    }

    /// [`Self::is_met`], by the ways to `at`.
    fn is_met_before(&mut self, row: &Row, at: At, demand: Demand, asking: Nested) -> bool {
        // The most that was asked at each place, and how many times more was.
        let mut most: FxHashMap<(FlowNodeId, Asked), (i64, usize)> = FxHashMap::default();
        let mut steps = 0_usize;
        let mut stack = vec![(at, demand)];
        while let Some(((at, function), demand)) = stack.pop() {
            if demand.is_met_by_any() {
                continue;
            }
            if at.is_nil() || self.is_start(at) {
                // (Nothing is told before the module.)
                if function.is_nil() {
                    return false;
                }
                let Some(demand) = self.asked_before_method(function, demand, row) else {
                    continue;
                };
                if self.is_met_at_calls(function, demand, row, asking.left) {
                    continue;
                }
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
                self.writers.is_cut = true;
                return false;
            }
            steps = steps.saturating_add(1);
            if steps % 16 == 1 && !self.pay(1) {
                return false;
            }
            let passed = match self.passed_at(at) {
                Some(passed) => vec![passed],
                None => self.passed_asserted(row, (at, function), demand, asking),
            };
            let mut before = Some(demand);
            for passed in passed {
                let Some(demand) = before else {
                    break;
                };
                let asked = self.asked_before(row, (at, function), passed, demand, asking);
                let is_told = !matches!(asked, Ok(Some(asked)) if asked == demand);
                if is_told && !self.is_told_for(row, passed, demand) {
                    return false;
                }
                before = match asked {
                    Ok(asked) => asked,
                    Err(Untold) => return false,
                };
            }
            if let Some(before) = before {
                let flows = self.flows_before(at).into_iter();
                stack.extend(flows.map(|flow| ((flow, function), before)));
            }
        }
        true
    }

    /// The tests of the condition that the call whose flow node is `at` asserts, the last
    /// first: none where the call itself asks for another `demand` before it, which its own
    /// flow node says.
    fn passed_asserted(
        &mut self,
        row: &Row,
        (at, function): At,
        demand: Demand,
        nested: Nested,
    ) -> Vec<Passed> {
        let ast = self.ast;
        let data = at.get_flow(ast);
        let Some(condition) = self.condition_asserted(data) else {
            return Vec::new();
        };
        let called = Passed::Called(data.node);
        let before = self.asked_before(row, (at, function), called, demand, nested);
        if !matches!(before, Ok(Some(before)) if before == demand) {
            return Vec::new();
        }
        let tests = tests_asserted(ast, condition).into_iter().rev();
        tests
            .map(|(test, outcome)| Passed::Test(test, outcome))
            .collect()
    }

    /// Whether what `passed` tells of `demand` is so where `row` is read, by what no flow
    /// shows.
    fn is_told_for(&mut self, row: &Row, passed: Passed, demand: Demand) -> bool {
        let at = passed.node();
        let are_kept = demand
            .names()
            .all(|name| !self.checker.is_symbol_assigned(name));
        if demand.is_of_names() {
            return are_kept || !self.is_out_of_run(at, row.node);
        }
        self.is_still_so(row, at) && (are_kept || !self.is_out_of_run(at, row.node))
    }

    /// What is left of `demand` to ask before `function` is run, where a method runs it for each
    /// element of a list and gives it the index: nothing where that tells it.
    fn asked_before_method(&mut self, function: Node, demand: Demand, row: &Row) -> Option<Demand> {
        let ast = self.ast;
        let Some((listed, place)) = self.listed_for(function) else {
            return Some(demand);
        };
        let Some(parameter) = function
            .parameters(ast)
            .iter()
            .nth(place)
            .filter(|&one| is_plain_parameter(ast, one))
        else {
            return Some(demand);
        };
        let name = Sum {
            base: Base::Name(Holder::Symbol(parameter.symbol(ast))),
            add: 0,
        };
        if matches!(demand.left_by(Fact::Most(ZERO, name)), Left::Nothing) {
            return None;
        }
        let next = Sum { add: 1, ..name };
        // (The index is within another list, which is no longer than the one that is read.)
        if let Some(far) = self.far_length(listed, row) {
            let length = Sum {
                base: Base::Name(Holder::Far(far)),
                add: 0,
            };
            if let Left::Other(other) = demand.left_by(Fact::Most(next, length)) {
                return Some(other);
            }
        }
        let is_told = matches!(demand.left_by(Fact::Most(next, LENGTH)), Left::Nothing)
            && self.is_read_of(listed, row)
            && self.is_kept_around(row)
            && row
                .shorteners
                .iter()
                .map(|one| one.at)
                .chain(row.hidden.iter().map(|&(at, _)| at))
                .all(|at| !is_node_descendant_of(ast, at, function));
        Some(demand).filter(|_| !is_told)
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
            && self.are_far_kept_around(function, demand)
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
        nested: Nested,
    ) -> Result<Option<Demand>, Untold> {
        let ast = self.ast;
        if let Passed::Called(node) = passed
            && !self.is_kept_by_steps(node, demand)
        {
            return Err(Untold);
        }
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
            Passed::Grown(node) => {
                let facts: Vec<Fact> = self
                    .fact_of_element(row, node, demand)
                    .into_iter()
                    .collect();
                match self.left_by_facts(row, (at, function), facts, demand, nested) {
                    Some(demand) => Ok(self.asked_before_growth(row, node, demand)),
                    None => Ok(None),
                }
            }
            Passed::Case(case) => {
                let facts = self.facts_of_case(case, row);
                Ok(self.left_by_facts(row, (at, function), facts, demand, nested))
            }
            Passed::Given(target) => {
                self.asked_before_given(row, (at, function), target, demand, nested.left)
            }
            Passed::Test(test, outcome) => {
                let mut facts = self.facts_of(test, outcome, (at, function), row);
                facts.retain(|&fact| self.is_told_past_steps(test, fact));
                for fact in facts.clone() {
                    facts.extend(self.next_past(row, (at, function), fact, demand, nested.left));
                }
                Ok(self.left_by_facts(row, (at, function), facts, demand, nested))
            }
        }
    }

    /// What `facts`, that are so at `at`, leave of `demand` to ask; nothing where one tells it.
    fn left_by_facts(
        &mut self,
        row: &Row,
        at: At,
        facts: Vec<Fact>,
        demand: Demand,
        nested: Nested,
    ) -> Option<Demand> {
        let mut demand = demand;
        for fact in facts {
            match demand.left_by(fact) {
                Left::Nothing => return None,
                Left::Other(other)
                    if self.is_worth_asking(other)
                        && (self.is_met(row, at, other, nested.left)
                            || self.is_met_at_read(row, at, other, nested)) =>
                {
                    return None;
                }
                Left::Less(less) => demand = less,
                Left::Other(_) | Left::All => {}
            }
        }
        Some(demand)
    }

    /// Whether `demand` may be told by more than chance: one name less another is, where
    /// neither is given a value again.
    fn is_worth_asking(&mut self, demand: Demand) -> bool {
        // (Of a length that only numbers are told of, nothing here tells more.)
        let fars: Vec<_> = demand.holders().filter_map(Holder::far).collect();
        if !fars.into_iter().all(|far| self.is_related(far)) {
            return false;
        }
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
        at: At,
        target: Node,
        demand: Demand,
        nested: usize,
    ) -> Result<Option<Demand>, Untold> {
        let ast = self.ast;
        // (Each turn of a loop declares another.)
        if self.is_far_given(target, demand) {
            return Err(Untold);
        }
        let name = demand.names().find(|&name| self.is_given_to(target, name));
        if let Some(statement) = loop_of(ast, target) {
            for fact in self.facts_of_turn(statement, target, row) {
                match demand.left_by(fact) {
                    Left::Nothing => return Ok(None),
                    // (The index is one of another list.)
                    Left::Other(other)
                        if name.is_some_and(|name| other.names().all(|other| other != name)) =>
                    {
                        return Ok(Some(other));
                    }
                    Left::Other(_) | Left::Less(_) | Left::All => {}
                }
            }
        } else if let Some(name) = name {
            let given = Holder::Symbol(name);
            // (One that is no whole number is told of from its declaration on alone.)
            if demand.holders().any(|one| one == Holder::Above(name)) {
                return Err(Untold);
            }
            if let Some(value) = self.sum_given(target, name, row) {
                return demand.before_given(given, value);
            }
            if self.may_be_no_number(Base::Name(given)) {
                return Err(Untold);
            }
            // (A search gives a place of its list, or `-1`.)
            let search = value_given(ast, target)
                .map(|value| skip_parentheses(ast, value))
                .filter(|&value| self.searched_by(value).is_some());
            if let Some(search) = search {
                return match demand.asked {
                    Asked::Room(_) if demand.least <= 1 && self.is_place_in(search, row) => {
                        Ok(None)
                    }
                    Asked::Least(_) if demand.least < 0 => Ok(None),
                    _ => Err(Untold),
                };
            }
            return match self.two_given(target, given, row) {
                Some(two) => self.asked_before_two(row, at, (given, two), demand, nested),
                None => self.asked_before_math(row, (target, name), demand),
            };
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
                    demand.before_given(Holder::Symbol(name), value)
                }
                _ => Err(Untold),
            };
        }
        if demand.is_of_names() {
            return Ok(Some(demand));
        }
        if row.cuts.contains(&target) {
            return Err(Untold);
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
        let made = Some(target)
            .filter(|_| !row.is_member && target.kind(ast) == SyntaxKind::VariableDeclaration)
            .map(|target| target.initializer(ast))
            .filter(|made| made.is_some());
        // (One of the lists that it is made of may have as many.)
        if demand.asked == Asked::Length
            && let Some((made, count)) = made.zip(usize::try_from(demand.least).ok())
            && self.are_types_kept()
            && self.is_made_as_long(made, count, (&row.runs, nested))
        {
            return Ok(None);
        }
        if let Some(made) = made
            && let Some(length) = self.length_made(made, row)
        {
            return demand.before_made(length);
        }
        let count = made.and_then(|made| self.count_made(made));
        let is_told = demand.asked == Asked::Length
            && count
                .is_some_and(|count| i64::try_from(count).is_ok_and(|count| count >= demand.least));
        if is_told { Ok(None) } else { Err(Untold) }
    }

    /// What is asked before `target`, the name `name`, is given half of a length, or the least
    /// of some.
    fn asked_before_math(
        &mut self,
        row: &Row,
        (target, name): (Node, SymbolId),
        demand: Demand,
    ) -> Result<Option<Demand>, Untold> {
        let ast = self.ast;
        let value = value_given(ast, target).ok_or(Untold)?;
        if let Some(whole) = self.halved(value, row) {
            return match (demand.asked, whole.base) {
                (Asked::Least(_), Base::Length) if demand.least <= 0 => {
                    let least = whole.add.checked_neg().ok_or(Untold)?;
                    Ok(Some(Demand::new(Asked::Length, least)))
                }
                (Asked::Room(_), Base::Length) if demand.least <= 1 && whole.add <= 0 => {
                    Ok(Some(Demand::new(Asked::Length, demand.least)))
                }
                _ => Err(Untold),
            };
        }
        let each = self.each_given(value, "min");
        if each.len() < 2 {
            return Err(Untold);
        }
        let mut before = Vec::new();
        for one in each {
            let sum = self.sum_of(one, row, Read::Past).ok_or(Untold)?;
            before.push(demand.before_given(Holder::Symbol(name), sum));
        }
        match demand.asked {
            // (It is no more than any.)
            Asked::Room(_) => before.into_iter().find_map(Result::ok).ok_or(Untold),
            Asked::Least(_) => before
                .into_iter()
                .all(|one| match one {
                    Ok(None) => true,
                    Ok(Some(left)) => left.asked == Asked::Length && left.least <= 0,
                    Err(Untold) => false,
                })
                .then_some(None)
                .ok_or(Untold),
            _ => Err(Untold),
        }
    }

    /// The index of the element of what `row` reads that the assignment `node` gives a value.
    fn index_set(&mut self, row: &Row, node: Node) -> Option<Sum> {
        let ast = self.ast;
        let target = past_marks(ast, node.left(ast));
        let is_plain = target.kind(ast) == SyntaxKind::ElementAccessExpression
            && node.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
            && self.is_read_of(target.expression(ast), row);
        if !is_plain {
            return None;
        }
        // (The value may step the name, `v[i] = i++`.)
        let key = skip_parentheses(ast, target.argument_expression(ast));
        if stepped(ast, key).is_some()
            || !self.pay_walk(node.right(ast))
            || steps_within(ast, node.right(ast))
        {
            return None;
        }
        self.sum_of(key, row, Read::Past)
    }

    /// What is told past the assignment `node`, `v[i] = e`: that there is one at `i`. Not where
    /// it may have thrown.
    fn fact_of_element(&mut self, row: &Row, node: Node, demand: Demand) -> Option<Fact> {
        let ast = self.ast;
        if demand.is_of_names()
            || node.kind(ast) != SyntaxKind::BinaryExpression
            || is_out_of_try(ast, node, row)
        {
            return None;
        }
        let index = self.index_set(row, node)?;
        let add = index.add.checked_add(1)?;
        let length = Sum {
            base: Base::Length,
            add: 0,
        };
        (index.base != Base::Length).then_some(Fact::Most(Sum { add, ..index }, length))
    }

    /// What is asked before `node` adds to the array of `row`, where `demand` is asked
    /// past it: `v.push(e)`, or `v[v.length] = e`. Not where it may
    /// have thrown, which a way out of its `try` passes too.
    fn asked_before_growth(&mut self, row: &Row, node: Node, demand: Demand) -> Option<Demand> {
        let ast = self.ast;
        if demand.is_of_names() || is_out_of_try(ast, node, row) {
            return Some(demand);
        }
        if node.kind(ast) == SyntaxKind::BinaryExpression {
            // (`v[v.length] = e`.)
            let is_next = self
                .index_set(row, node)
                .is_some_and(|index| index.base == Base::Length && index.add == 0);
            return if is_next {
                demand.more(-1).or(Some(demand))
            } else {
                Some(demand)
            };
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
        let array = self.array_gone_over(over);
        let is_row = array.is_some_and(|array| self.is_read_of(array, row))
            && (!row.is_member || self.is_same_within(row, statement));
        let far = array
            .filter(|_| !is_row)
            .and_then(|array| self.far_length(array, row));
        let length = is_row.then_some(LENGTH).or(far.map(|far| Sum {
            base: Base::Name(Holder::Far(far)),
            add: 0,
        }));
        if let Some(length) = length {
            facts.push(Fact::Most(Sum { add: 1, ..ZERO }, length));
        }
        let name = Sum {
            base: Base::Name(Holder::Symbol(target.symbol(ast))),
            add: 0,
        };
        if let Some((least, _)) = numbers_of(ast, over) {
            facts.push(Fact::Most(Sum { add: least, ..ZERO }, name));
        } else if self.gives_indices(statement, target) {
            facts.push(Fact::Most(ZERO, name));
            if let Some(length) = length {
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
            base: Base::Name(Holder::Symbol(name)),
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
            } else if let Some(place) = self.place_tested(node, outcome, row)
                && !is_named
            {
                facts.extend(self.fact_of_place(node, place, row));
            } else if let Some(sum) = self.sum_tested(node, row, is_named) {
                let facts = if is_named {
                    &mut told_before
                } else {
                    &mut facts
                };
                // (`NaN` is no `0`, and is `false`.)
                if outcome || !self.may_read_no_number(sum.base, row) {
                    facts.extend(compared(sum, ZERO, !outcome));
                }
            } else if !is_named
                && node.kind(ast) == SyntaxKind::Identifier
                && let Some(value) = self.condition_kept(node, at, row)
            {
                stack.push((value, outcome, true));
            }
        }
        facts.extend(told_before.into_iter().filter_map(|fact| match fact {
            Fact::Most(low, _) => (low.base != Base::Length).then_some(fact),
            // (That it had one is so of a longer one too.)
            Fact::Apart(one, other) => match (one.base, other.base) {
                (Base::Length, Base::Zero) if one.add == other.add => Some(at_least_one(one)),
                (Base::Zero, Base::Length) if one.add == other.add => Some(at_least_one(other)),
                (Base::Length, _) | (_, Base::Length) => None,
                _ => Some(fact),
            },
        }));
        // (`i !== -1` of what a search gave.)
        let found: Vec<Fact> = facts
            .iter()
            .filter_map(|&fact| match fact {
                Fact::Apart(one, other) => self
                    .found_past(one, other)
                    .or_else(|| self.found_past(other, one)),
                Fact::Most(..) => None,
            })
            .collect();
        facts.extend(found);
        facts
    }

    /// What `one`, the place that a search gave, is told to be where it is not `none`, `-1`.
    fn found_past(&mut self, one: Sum, none: Sum) -> Option<Fact> {
        let Base::Name(Holder::Symbol(name)) = one.base else {
            return None;
        };
        let is_none = none.base == Base::Zero && none.add.checked_sub(one.add) == Some(-1);
        let found = is_none.then(|| self.value_of_const(name)).flatten()?;
        self.searched_by(found)?;
        Some(Fact::Most(ZERO, Sum { add: 0, ..one }))
    }

    /// What is told where the `switch` of `case` goes to its clauses: what it tests is equal to
    /// that of the one, or to none of the others.
    fn facts_of_case(&mut self, case: Case, row: &Row) -> Vec<Fact> {
        let ast = self.ast;
        let tested = case.statement.expression(ast);
        let Some(one) = self.sum_tested(tested, row, false) else {
            return Vec::new();
        };
        if has_step(ast, tested) {
            return Vec::new();
        }
        let clauses = case.statement.case_block(ast).clauses(ast).nodes(ast);
        // (`case v.pop():` takes from it past the length that is tested.)
        if self.holds_any(case.statement.case_block(ast), &row.shorteners)
            && clauses.iter().any(|clause| {
                clause.kind(ast) == SyntaxKind::CaseClause
                    && self.holds_any(clause.expression(ast), &row.shorteners)
            })
        {
            return Vec::new();
        }
        let (mut met, mut others) = (Vec::new(), Vec::new());
        let mut is_other = case.start == case.end;
        for (clause, index) in clauses.iter().zip(0_i32..) {
            let is_met = (case.start..case.end).contains(&index);
            if clause.kind(ast) == SyntaxKind::DefaultClause {
                is_other |= is_met;
            } else if is_met {
                met.push(clause.expression(ast));
            } else {
                others.push(clause.expression(ast));
            }
        }
        let mut facts = Vec::new();
        if is_other {
            for other in others {
                if let Some(other) = self.sum_tested(other, row, false) {
                    facts.extend(compared(one, other, false));
                }
            }
        } else if let [other] = met.as_slice()
            && let Some(other) = self.sum_tested(*other, row, false)
        {
            facts.extend(compared(one, other, true));
        }
        facts
    }

    /// The sum that `node` is, of a test: one that a name was given steps nothing, as
    /// its names are what they were.
    pub(super) fn sum_tested(&mut self, node: Node, row: &Row, is_named: bool) -> Option<Sum> {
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
            if let Some(place) = self.place_tested(node, outcome, row) {
                facts.extend(self.fact_of_place(node, place, row));
            }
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
        if let Some((is_equal, _)) = equality(operator, outcome) {
            if let Some((one, other)) = self.sums_compared((left, right), steps, row, is_named) {
                facts.extend(compared(one, other, is_equal));
            } else if is_equal && steps == 0 && self.are_types_kept() {
                for sides in [(left, right), (right, left)] {
                    facts.extend(self.facts_of_number(sides, false, row, is_named));
                }
            }
            return;
        }
        let (low, high, is_less) = match (operator, outcome) {
            (SyntaxKind::LessThanToken, true) | (SyntaxKind::GreaterThanEqualsToken, false) => {
                (left, right, true)
            }
            (SyntaxKind::LessThanEqualsToken, true) | (SyntaxKind::GreaterThanToken, false) => {
                (left, right, false)
            }
            (SyntaxKind::GreaterThanToken, true) | (SyntaxKind::LessThanEqualsToken, false) => {
                (right, left, true)
            }
            (SyntaxKind::GreaterThanEqualsToken, true) | (SyntaxKind::LessThanToken, false) => {
                (right, left, false)
            }
            _ => return,
        };
        // (`i < Math.min(v.length, 3)` is less than each.)
        let highs = self.each_given(high, "min");
        let lows = self.each_given(low, "max");
        // (Every test of `NaN` is `false`, which tells nothing.)
        if !operator_is_met(operator, outcome)
            && lows.iter().chain(&highs).any(|&side| {
                self.sum_tested(side, row, is_named)
                    .is_some_and(|sum| self.may_read_no_number(sum.base, row))
            })
        {
            return;
        }
        for low in lows {
            for &high in &highs {
                if let Some((low, high)) = self.sums_compared((low, high), steps, row, is_named) {
                    let next = low.add.checked_add(i64::from(is_less));
                    facts.extend(next.map(|add| Fact::Most(Sum { add, ..low }, high)));
                } else if steps == 0
                    && (operator_is_met(operator, outcome)
                        || self.are_numbers_told([low, high], row))
                {
                    facts.extend(self.facts_of_number((low, high), is_less, row, is_named));
                }
            }
        }
    }

    /// The sums that the sides `one` and `other` of a comparison are, of which `steps` step a
    /// name.
    fn sums_compared(
        &mut self,
        (one, other): (Node, Node),
        steps: usize,
        row: &Row,
        is_named: bool,
    ) -> Option<(Sum, Sum)> {
        let one = self.sum_tested(one, row, is_named)?;
        let other = self.sum_tested(other, row, is_named)?;
        // (`i > i--` reads the name before its step.)
        (steps == 0 || steps == 1 && one.base != other.base).then_some((one, other))
    }

    /// The place of the element of what `row` reads that the test `node` tells to be there, by
    /// its outcome `outcome` (`v[0] !== undefined`).
    fn place_tested(&mut self, node: Node, outcome: bool, row: &Row) -> Option<usize> {
        let ast = self.ast;
        let sides_of = if node.kind(ast) == SyntaxKind::BinaryExpression {
            [node.left(ast), node.right(ast)]
        } else {
            [node; 2]
        };
        sides_of.into_iter().find_map(|side| {
            let mut side = past_casts(ast, side);
            if side.kind(ast) == SyntaxKind::TypeOfExpression {
                side = past_casts(ast, side.expression(ast));
            }
            let place = (side.kind(ast) == SyntaxKind::ElementAccessExpression)
                .then(|| super::whole(ast, side.argument_expression(ast)))
                .flatten()?;
            self.tells_there(
                node,
                outcome,
                (What::Read(row, Part::Place(place)), super::Lack::Undefined),
            )
            .then_some(place)
        })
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
            || !self.is_still_so(row, value)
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
        if names.iter().any(|&name| self.is_stepped_in(value, name)) {
            return None;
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
                    if row.cuts.contains(&target)
                        || names.iter().any(|&name| self.is_given_to(target, name)) =>
                {
                    return None;
                }
                Some(Passed::Called(call))
                    if row.shorteners.iter().any(|one| self.holds(call, one.at))
                        || names.iter().any(|&name| self.is_stepped_in(call, name)) =>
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
    pub(super) fn sum_of(&mut self, node: Node, row: &Row, read: Read) -> Option<Sum> {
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
                        base: Base::Name(Holder::Symbol(name)),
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
                        base: Base::Name(Holder::Symbol(name)),
                        add,
                    });
                }
                SyntaxKind::PropertyAccessExpression => {
                    if node.name(ast).text(ast) != "length" || is_optional_chain(ast, node) {
                        return None;
                    }
                    let of = node.expression(ast);
                    let base = if self.is_read_of(of, row) {
                        Base::Length
                    } else {
                        Base::Name(Holder::Far(self.far_length(of, row)?))
                    };
                    return Some(Sum { base, add });
                }
                _ => return None,
            }
        }
    }

    /// The variable that `node` names, where each value that it has is a whole number
    /// that the flow of the function of `row` gives it, or that nothing gives it
    /// again; or where the call that runs that function gives it one.
    pub(super) fn whole_name(&mut self, node: Node, row: &Row) -> Option<SymbolId> {
        let ast = self.ast;
        let node = skip_parentheses(ast, node);
        if node.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.checker.get_resolved_symbol(node);
        (self.is_whole_in(symbol, row.function) || self.is_given_whole(symbol, &row.runs))
            .then_some(symbol)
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
        // (Where another function steps it, the flow that shows each call is that one's.)
        if function != declaring && !self.is_stepped_here_alone(symbol) {
            return false;
        }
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
    pub(super) fn is_whole(&mut self, symbol: SymbolId) -> bool {
        if let Some(&known) = self.writers.whole.get(&symbol) {
            return known;
        }
        let mut met = Given::default();
        let mut stack = vec![symbol];
        let mut is_whole = true;
        while let Some(symbol) = stack.pop() {
            // (One that is known is made of none that is not.)
            if met.contains_key(&symbol) || self.writers.whole.get(&symbol) == Some(&true) {
                continue;
            }
            match self.names_given(symbol).filter(|_| self.pay(1)) {
                Some(values) => {
                    stack.extend(names_in(&values));
                    met.insert(symbol, values);
                }
                None => {
                    is_whole = false;
                    break;
                }
            }
        }
        if is_whole {
            self.tell_grown(&met);
            self.writers
                .whole
                .extend(met.into_keys().map(|symbol| (symbol, true)));
        } else {
            self.writers.whole.insert(symbol, false);
        }
        is_whole
    }

    /// Finds which names of `given`, each with the values it is given, may grow to `Infinity`
    /// (`a += a`), and which are then no number: `Infinity` less another is `NaN`, which every
    /// test is `false` of.
    fn tell_grown(&mut self, given: &Given) {
        let mut grows = Vec::new();
        for (&symbol, values) in given {
            if values
                .iter()
                .any(|value| self.is_more_than_itself(symbol, value, given))
            {
                grows.push(symbol);
            }
        }
        let mut used_in: FxHashMap<SymbolId, Vec<SymbolId>> = FxHashMap::default();
        for (&symbol, values) in given {
            for name in names_in(values) {
                used_in.entry(name).or_default().push(symbol);
            }
        }
        // (With what was found of the names that these are made of.)
        let made_of = |from: Vec<SymbolId>, known: &mut FxHashSet<SymbolId>| {
            let mut stack = from;
            stack.extend(used_in.keys().filter(|name| known.contains(name)).copied());
            let mut met: FxHashSet<SymbolId> = FxHashSet::default();
            while let Some(name) = stack.pop() {
                if met.insert(name) {
                    stack.extend(used_in.get(&name).into_iter().flatten());
                }
            }
            known.extend(met);
        };
        let where_any = |is_one: &dyn Fn(&Added) -> bool| {
            given
                .iter()
                .filter(|(_, values)| values.iter().any(is_one))
                .map(|(&symbol, _)| symbol)
                .collect::<Vec<_>>()
        };
        let writers = &mut *self.writers;
        made_of(grows, &mut writers.grown);
        let fall =
            where_any(&|value| value.is_less || value.names.iter().any(|&(_, weight)| weight < 0));
        made_of(fall, &mut writers.falls);
        // (What is added to itself alone is of one sign.)
        let no_number = where_any(&|value| {
            let of_grown = || {
                value
                    .names
                    .iter()
                    .filter(|(name, _)| writers.grown.contains(name))
            };
            let first = of_grown().next();
            let is_one =
                of_grown().all(|&(name, _)| first.is_some_and(|&(first, _)| first == name));
            of_grown().nth(1).is_some()
                && (of_grown().any(|&(_, weight)| weight < 0)
                    || !is_one && of_grown().any(|(name, _)| writers.falls.contains(name)))
        });
        made_of(no_number, &mut writers.no_number);
    }

    /// Whether `value`, which `symbol` is given, may be greater than all that it is made of of
    /// what `symbol` was, but by a number: that the weights of those names are more than one.
    fn is_more_than_itself(&mut self, symbol: SymbolId, value: &Added, given: &Given) -> bool {
        let mut weights: FxHashMap<SymbolId, i64> = FxHashMap::default();
        for &(name, weight) in &value.names {
            let all = weights.entry(name).or_default();
            *all = all.saturating_add(weight);
        }
        let of_all = |weights: &FxHashMap<SymbolId, i64>| {
            weights.values().fold(0_i64, |all, weight| {
                all.saturating_add(weight.saturating_abs())
            })
        };
        if of_all(&weights) <= ONCE {
            return false;
        }
        weights.retain(|&name, _| self.is_made_of(name, symbol, given));
        of_all(&weights) > ONCE
    }

    /// Whether what `name` is given goes back to `symbol`.
    fn is_made_of(&mut self, name: SymbolId, symbol: SymbolId, given: &Given) -> bool {
        let mut met: FxHashSet<SymbolId> = FxHashSet::default();
        let mut stack = vec![name];
        while let Some(name) = stack.pop() {
            if name == symbol || !self.pay(1) {
                return true;
            }
            if met.insert(name)
                && let Some(values) = given.get(&name)
            {
                stack.extend(names_in(values));
            }
        }
        false
    }

    /// Whether `base` is a name that may be `NaN`.
    fn may_be_no_number(&self, base: Base) -> bool {
        matches!(base, Base::Name(Holder::Symbol(name)) if self.writers.no_number.contains(&name))
    }

    /// Whether `base` is a name that may be `NaN` where `row` is read: that no order is met there
    /// that it is a side of, which `NaN` has none of. Of a name that is given another value, that
    /// may be an order of the other.
    fn may_read_no_number(&mut self, base: Base, row: &Row) -> bool {
        let Base::Name(Holder::Symbol(name)) = base else {
            return false;
        };
        self.may_be_no_number(base)
            && (self.checker.is_symbol_assigned(name) || !self.is_number_told(name, row))
    }

    /// [`Self::names_added`], asked once.
    fn names_given(&mut self, symbol: SymbolId) -> Option<Rc<[Added]>> {
        if let Some(known) = self.writers.given.get(&symbol) {
            return known.clone();
        }
        let found = self.names_added(symbol).map(Rc::from);
        self.writers.given.insert(symbol, found.clone());
        found
    }

    /// The names whose values the variable of `symbol` is given, with whole numbers
    /// added, where it is given nothing else but whole numbers: those of each value.
    fn names_added(&mut self, symbol: SymbolId) -> Option<Vec<Added>> {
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
        let is_index =
            declaration.kind(ast) == SyntaxKind::Parameter && self.is_index_given(declaration);
        let given_at_calls = if is_index {
            None
        } else {
            self.names_at_calls(declaration)
        };
        let is_given_at_calls = given_at_calls.is_some();
        if let Some(statement) = loop_of(ast, declaration) {
            if !self.gives_indices(statement, declaration) {
                return None;
            }
            let numbers = numbers_of(ast, statement.expression(ast));
            names.push(Added {
                is_less: numbers.is_some_and(|(least, _)| least < 0),
                ..Added::default()
            });
        } else if is_index {
            // (A method gives it.)
        } else if let Some(given) = given_at_calls {
            names.extend(given);
        } else if declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.exclamation_token(ast).is_some()
        {
            return None;
        } else if declaration.initializer(ast).is_some() {
            names.extend(self.names_added_to(declaration.initializer(ast))?);
        }
        if !self.checker.is_symbol_assigned(symbol) {
            let is_given = is_index
                || is_given_at_calls
                || loop_of(ast, declaration).is_some()
                || declaration.initializer(ast).is_some();
            return is_given.then_some(names);
        }
        if !self.pay_walk(function) {
            return None;
        }
        let spelled = declaration.name(ast).text(ast);
        let mut leaves = FxHashMap::default();
        let stepped_by = |is_less: bool| Added {
            names: vec![(symbol, ONCE)],
            is_less,
        };
        for found in uses_of(ast, function.body(ast), spelled) {
            if !is_assignment_target(ast, found) || !self.is_name_of(found, symbol) {
                continue;
            }
            if function_around(ast, found) != function && self.steps_elsewhere(symbol).is_some() {
                names.push(stepped_by(true));
                continue;
            }
            // (The flow past a jump does not pass the `finally`.)
            if function_around(ast, found) != function
                || self.is_past_a_jump(found, function, &mut leaves)
            {
                return None;
            }
            let write = write_of(ast, found)?;
            if let Some((_, by, _)) = stepped(ast, write) {
                names.push(stepped_by(by < 0));
                continue;
            }
            if write.kind(ast) != SyntaxKind::BinaryExpression {
                return None;
            }
            let value = write.right(ast);
            match write.operator_token(ast).kind(ast) {
                SyntaxKind::EqualsToken => names.extend(self.names_added_to(value)?),
                SyntaxKind::PlusEqualsToken => {
                    names.extend(self.added_by(value, (symbol, ONCE), ONCE)?);
                }
                SyntaxKind::MinusEqualsToken => {
                    let by = ONCE.checked_neg()?;
                    names.extend(self.added_by(value, (symbol, ONCE), by)?);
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

    /// Whether `parameter` is the index that a method of a list gives the function it is of.
    fn is_index_given(&mut self, parameter: Node) -> bool {
        let ast = self.ast;
        let function = parameter.parent(ast);
        is_plain_parameter(ast, parameter)
            && self.listed_for(function).is_some_and(|(_, place)| {
                function.parameters(ast).iter().nth(place) == Some(parameter)
            })
    }

    /// What `value`, of whole numbers alone, is written with: each that it may be; none of another
    /// expression.
    pub(super) fn names_added_to(&mut self, value: Node) -> Option<Vec<Added>> {
        self.values_added(value, Added::default(), ONCE)
    }

    /// [`Self::names_added_to`], with `to` added, of `value` by the weight `by`.
    fn added_by(&mut self, value: Node, to: (SymbolId, i64), by: i64) -> Option<Vec<Added>> {
        let to = Added {
            names: vec![to],
            is_less: false,
        };
        self.values_added(value, to, by)
    }

    fn values_added(&mut self, value: Node, to: Added, by: i64) -> Option<Vec<Added>> {
        let ast = self.ast;
        let mut found = Vec::new();
        let mut values = vec![(to, vec![(value, by)], TERMS)];
        while let Some((mut added, mut stack, mut left)) = values.pop() {
            while let Some((node, by)) = stack.pop() {
                left = left.checked_sub(1)?;
                let node = skip_parentheses(ast, node);
                if self
                    .method_of_math(node)
                    .is_some_and(|of| matches!(of, "max" | "min"))
                {
                    let arguments: Vec<Node> = node.arguments(ast).iter().collect();
                    let all = found.len().saturating_add(values.len());
                    // (It is one of them. Of too many, no more than the sum.)
                    if all.saturating_add(arguments.len()) > EITHER {
                        stack.extend(arguments.into_iter().map(|one| (one, by)));
                        continue;
                    }
                    let mut others = arguments.into_iter().map(|one| {
                        let mut stack = stack.clone();
                        stack.push((one, by));
                        (added.clone(), stack, left)
                    });
                    let first = others.next();
                    values.extend(others);
                    let Some(first) = first else {
                        // (`Math.max()` is `-Infinity`.)
                        added.is_less = true;
                        continue;
                    };
                    (added, stack, left) = first;
                    continue;
                }
                self.add_term((node, by), &mut added, &mut stack)?;
            }
            found.push(added);
        }
        Some(found)
    }

    /// Adds `node`, by the weight `by`, to `added`, or its parts to `stack`; none of what may be
    /// no whole number.
    fn add_term(
        &mut self,
        (node, by): (Node, i64),
        added: &mut Added,
        stack: &mut Vec<(Node, i64)>,
    ) -> Option<()> {
        let ast = self.ast;
        let mut node = node;
        let is_less = |number: i64| number.signum() == by.signum().saturating_neg() && number != 0;
        if let Some(number) = number(ast, node) {
            added.is_less |= is_less(number);
            return Some(());
        }
        if let Some(whole) = halved_from(ast, node)
            && self.is_floor(node)
        {
            stack.push((whole, by.checked_div(2)?));
            return Some(());
        }
        if let Some((name, step, _)) = stepped(ast, node) {
            added.is_less |= is_less(step);
            node = name;
        }
        match node.kind(ast) {
            SyntaxKind::BinaryExpression => {
                let right = match node.operator_token(ast).kind(ast) {
                    SyntaxKind::PlusToken => by,
                    SyntaxKind::MinusToken => by.checked_neg()?,
                    _ => return None,
                };
                stack.extend([(node.left(ast), by), (node.right(ast), right)]);
            }
            SyntaxKind::Identifier => {
                let symbol = self.checker.get_resolved_symbol(node);
                let alone = self
                    .value_of_const(symbol)
                    .and_then(|value| number(ast, value));
                match alone {
                    Some(number) => added.is_less |= is_less(number),
                    None => added.names.push((symbol, by)),
                }
            }
            SyntaxKind::PropertyAccessExpression => {
                let of = node.expression(ast);
                let is_length = node.name(ast).text(ast) == "length"
                    && !is_optional_chain(ast, node)
                    && (self.is_array_value(of) || self.is_string_value(of));
                is_length.then_some(())?;
                added.is_less |= by < 0;
            }
            // (A place, or `-1`.)
            SyntaxKind::CallExpression if self.searched_by(node).is_some() => {
                added.is_less = true;
            }
            _ => return None,
        }
        Some(())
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

/// The names that `values` are made of.
pub(super) fn names_in(values: &[Added]) -> impl Iterator<Item = SymbolId> {
    values
        .iter()
        .flat_map(|value| value.names.iter().map(|&(name, _)| name))
}

/// A demand that nothing tells.
pub(super) struct Untold;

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

/// Whether `operator` of the outcome `outcome` tells an order that no `NaN` is in.
pub(super) const fn operator_is_met(operator: SyntaxKind, outcome: bool) -> bool {
    outcome
        && matches!(
            operator,
            SyntaxKind::LessThanToken
                | SyntaxKind::LessThanEqualsToken
                | SyntaxKind::GreaterThanToken
                | SyntaxKind::GreaterThanEqualsToken
        )
}

/// The value that `target`, a name that is given one by an `=` or its declaration, is given.
pub(super) fn value_given(ast: &Ast, target: Node) -> Option<Node> {
    if target.kind(ast) == SyntaxKind::Identifier {
        return write_of(ast, target)
            .filter(|write| {
                write.kind(ast) == SyntaxKind::BinaryExpression
                    && write.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
            })
            .map(|write| write.right(ast));
    }
    (target.kind(ast) == SyntaxKind::VariableDeclaration)
        .then(|| target.initializer(ast))
        .filter(|value| value.is_some())
}

/// Whether `operator` compares, by an order or as equals.
pub(super) const fn is_comparison(operator: SyntaxKind) -> bool {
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

/// Whether a way out of a `try` around `node`, that it throws in, may lead to the read of `row`:
/// not where the read is in the same block, with no loop around it.
fn is_out_of_try(ast: &Ast, node: Node, row: &Row) -> bool {
    let mut at = node;
    let mut is_shared = false;
    while at.is_some() && at != row.function {
        if at.kind(ast) == SyntaxKind::TryStatement {
            if !is_node_descendant_of(ast, row.node, at.try_block(ast)) {
                return true;
            }
            is_shared = true;
        }
        if is_shared && is_iteration_statement(ast, at, false) {
            return true;
        }
        at = at.parent(ast);
    }
    false
}

/// What `node` is no more than half of: of `Math.floor(e / 2)`, `e >> 1`.
fn halved_from(ast: &Ast, node: Node) -> Option<Node> {
    let mut node = skip_parentheses(ast, node);
    let is_floor = node.kind(ast) == SyntaxKind::CallExpression;
    if is_floor {
        if super::bounds::method_of(ast, node) != Some("floor") {
            return None;
        }
        node = skip_parentheses(ast, node.arguments(ast).first()?);
    }
    if node.kind(ast) != SyntaxKind::BinaryExpression {
        return None;
    }
    let by = number(ast, node.right(ast))?;
    let is_half = match node.operator_token(ast).kind(ast) {
        SyntaxKind::SlashToken => is_floor && by >= 2,
        SyntaxKind::GreaterThanGreaterThanToken
        | SyntaxKind::GreaterThanGreaterThanGreaterThanToken => (1..32).contains(&by),
        _ => false,
    };
    is_half.then(|| node.left(ast))
}

/// Whether an expression within `node` may step a name.
pub(super) fn steps_within(ast: &Ast, node: Node) -> bool {
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        if stepped(ast, node).is_some() || is_assignment_target(ast, node) {
            return true;
        }
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
    }
    false
}

/// Whether `parameter` is a name that holds what the function is given.
pub(super) fn is_plain_parameter(ast: &Ast, parameter: Node) -> bool {
    parameter.name(ast).kind(ast) == SyntaxKind::Identifier
        && parameter.initializer(ast).is_nil()
        && parameter.dot_dot_dot_token(ast).is_nil()
}

/// That `length`, which a number is added to, was not that number: the length is one or more.
const fn at_least_one(length: Sum) -> Fact {
    Fact::Most(Sum { add: 1, ..ZERO }, Sum { add: 0, ..length })
}
