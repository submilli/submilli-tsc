//! The lengths that the length of the array that is read is told by (PRF-277, D-1678): that of
//! another array, which nothing makes longer or shorter while the function runs (`xs.length ===
//! ys.length`), that of a list that is made of another (`xs.map(f)`), and one that a length is
//! cut to (`xs.length = n`). One is told by the next of a chain of them, asked again where the row
//! is read (PRF-293, D-1727).
//!
//! What it does not own: how they are compared (`least`).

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

use rustc_hash::FxHashMap;
use std::rc::Rc;

use super::bounds::{Array, Part, Row, method_of, outermost_of, root_of};
use super::function_around;
use super::least::{Asked, At, Base, Demand, Holder, Nested, Sum, Untold, is_comparison, number};
use crate::ast::{
    Ast, get_source_file_of_node, is_iteration_statement, is_optional_chain, skip_parentheses,
};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{past_casts, uses_of};
use crate::prelude::{FlowNodeId, Node, SymbolId, SyntaxKind};

/// The questions asked of a length that is cut, one within another.
const NESTED: usize = 4;

/// The length of an array other than the one that is read, by its place in [`Lengths`].
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::predicate_rules) struct Far(usize);

/// The lengths of other arrays that something else is asked of in one function, each at every test
/// that tells of it.
const RELATED: usize = 16;
/// What is asked at one read of what was told before it.
const AT_READ: usize = 8;

/// The arrays whose lengths others are compared with.
#[derive(Default)]
pub(in crate::predicate_rules) struct Lengths {
    /// (Whether it is a text where it is read: a name of either may be both.)
    known: FxHashMap<(SymbolId, Rc<[Part]>, bool), Far>,
    /// Each, by the name it is read from, the names of its keys, and a read of it.
    arrays: Vec<(SymbolId, Rc<[Part]>, Node)>,
    /// Whether anything but a number is told of each, and how many are told of so in a function.
    related: FxHashMap<Far, bool>,
    told: FxHashMap<Node, usize>,
    /// Whether each is as long all through a run of a function.
    kept: FxHashMap<(Node, Far), bool>,
    /// What is asked at each read of what was told before it.
    at_reads: FxHashMap<(Array, FlowNodeId), Vec<Demand>>,
}

impl Demand {
    /// What is asked before the array is made, of a list that is as long as `length` at least.
    pub(super) fn before_made(self, length: Sum) -> Result<Option<Self>, Untold> {
        let least = self.least.checked_sub(length.add).ok_or(Untold)?;
        let Base::Name(made) = length.base else {
            return Err(Untold);
        };
        let asked = match self.asked {
            Asked::Length => Asked::Least(made),
            Asked::Room(name) if name == made => {
                return if least <= 0 { Ok(None) } else { Err(Untold) };
            }
            Asked::Room(name) => Asked::Past(made, name),
            Asked::Least(_) | Asked::Past(..) => return Ok(Some(self)),
            Asked::Over(_) => return Err(Untold),
        };
        Ok(Some(Self::new(asked, least)))
    }
}

impl Rules<'_, '_, '_> {
    /// The length of `of`, an array that is not the one that `row` reads, where it is the same
    /// all through each function from the one that reads `row` to the one that `of` is in.
    pub(super) fn far_length(&mut self, of: Node, row: &Row) -> Option<Far> {
        let ast = self.ast;
        let of = past_casts(ast, of);
        let (root, path) = self.path_read(of)?;
        if root == SymbolId::NIL
            || self.checker.is_symbol_assigned(root)
            || self.is_read_of(of, row)
        {
            return None;
        }
        let is_plain = path.iter().all(|part| match *part {
            Part::By(key) => !self.checker.is_symbol_assigned(key),
            // (A getter may give another each time.)
            Part::Member(name) => self.implicit().getters_of(Some(name)).is_empty(),
            Part::Place(_) => true,
        });
        let is_text = path.is_empty() && self.is_string_value(of);
        if !is_plain || !is_text && !self.is_array_value(of) {
            return None;
        }
        let path: Rc<[Part]> = path.into();
        let lengths = &mut self.writers.lengths;
        let far = *lengths
            .known
            .entry((root, Rc::clone(&path), is_text))
            .or_insert_with(|| {
                lengths.arrays.push((root, path, of));
                Far(lengths.arrays.len().saturating_sub(1))
            });
        if is_text {
            return Some(far);
        }
        let own = function_around(ast, of);
        let mut at = row.function;
        loop {
            if at.is_nil() || !self.is_as_long_in(at, far) {
                return None;
            }
            if at == own {
                return Some(far);
            }
            if !self.is_run_at_once(at) {
                return None;
            }
            at = function_around(ast, at);
        }
    }

    /// Whether the array of `far` is as long all through a run of `function`: nothing that it
    /// runs may write it, or another in its place.
    fn is_as_long_in(&mut self, function: Node, far: Far) -> bool {
        if let Some(&known) = self.writers.lengths.kept.get(&(function, far)) {
            return known;
        }
        let is_kept = self.is_as_long_now(function, far);
        self.writers.lengths.kept.insert((function, far), is_kept);
        is_kept
    }

    fn is_as_long_now(&mut self, function: Node, far: Far) -> bool {
        let Some(&(_, ref path, of)) = self.writers.lengths.arrays.get(far.0) else {
            return false;
        };
        if path.is_empty() && self.is_string_value(of) {
            return true;
        }
        let Some(row) = self.row_of(of, of, function).filter(|row| row.is_still) else {
            return false;
        };
        let elements = self
            .type_of(of)
            .and_then(|list| self.elements_of(list))
            .map(|(_, of_all)| of_all);
        self.growers_by(&row, elements)
            .is_some_and(|growers| growers.is_empty())
            && !self.runs_unshown(function)
    }

    /// Whether something of the function around may tell the length of `far` by another length
    /// or a name: it is compared with one, given to one, or a list is made of it. Of the first
    /// [`RELATED`] alone.
    pub(super) fn is_related(&mut self, far: Far) -> bool {
        if let Some(&known) = self.writers.lengths.related.get(&far) {
            return known;
        }
        let is_related = self.is_related_now(far);
        self.writers.lengths.related.insert(far, is_related);
        is_related
    }

    fn is_related_now(&mut self, far: Far) -> bool {
        let ast = self.ast;
        let Some(&(root, _, of)) = self.writers.lengths.arrays.get(far.0) else {
            return false;
        };
        let scope = outermost_of(ast, of).unwrap_or_else(|| get_source_file_of_node(ast, of));
        let spelled = root_of(ast, of).text(ast);
        let is_told = self.pay_walk(scope)
            && uses_of(ast, scope, spelled)
                .into_iter()
                .any(|used| self.is_name_of(used, root) && is_length_used(ast, used));
        if !is_told {
            return false;
        }
        let told = self.writers.lengths.told.entry(scope).or_default();
        *told = told.saturating_add(1);
        *told <= RELATED
    }

    /// Whether each length that `demand` is about, of another array, is around `function` what it
    /// is within.
    pub(super) fn are_far_kept_around(&mut self, function: Node, demand: Demand) -> bool {
        let fars: Vec<Far> = demand.holders().filter_map(Holder::far).collect();
        fars.is_empty() || {
            let around = function_around(self.ast, function);
            around.is_some()
                && self.is_run_at_once(function)
                && fars.into_iter().all(|far| self.is_as_long_in(around, far))
        }
    }

    /// Whether `target`, which is given a value, is what one of the arrays that `demand` is about
    /// is read by: it is another past it.
    pub(super) fn is_far_given(&mut self, target: Node, demand: Demand) -> bool {
        let fars = demand.holders().filter_map(Holder::far);
        let names: Vec<SymbolId> = fars.flat_map(|far| self.names_of_far(far)).collect();
        names.into_iter().any(|name| self.is_given_to(target, name))
    }

    /// Whether `demand`, asked at `at` on a way to the read of `row`, is met at the read itself,
    /// where all that it is about is there what it was: a test past `at` may tell it
    /// (`ys.length === zs.length` past `xs.length === ys.length`).
    pub(super) fn is_met_at_read(
        &mut self,
        row: &Row,
        at: At,
        demand: Demand,
        nested: Nested,
    ) -> bool {
        let from = self.flow_of_row(row).filter(|&from| from != at.0);
        nested.is_from_read
            && self.are_types_kept()
            && at.1 == row.function
            && from.is_some_and(|from| {
                self.is_among_asked((row.array.clone(), from), demand)
                    && self.is_same_until_read(row, demand)
                    && self.is_met(row, (from, row.function), demand, nested.left)
            })
    }

    /// The place in the flow that `row` is read at: of one that a call gives on, before the call.
    pub(super) fn flow_of_row(&self, row: &Row) -> Option<FlowNodeId> {
        let ast = self.ast;
        self.flow_of_root(if row.node.kind(ast) == SyntaxKind::CallExpression {
            row.node.expression(ast)
        } else {
            row.node
        })
    }

    /// Whether `demand` is one of the first [`AT_READ`] that are asked at the read `read` of what
    /// was told before it: each test on the way there may ask another.
    fn is_among_asked(&mut self, read: (Array, FlowNodeId), demand: Demand) -> bool {
        let asked = self.writers.lengths.at_reads.entry(read).or_default();
        if asked.contains(&demand) {
            return true;
        }
        let is_among = asked.len() < AT_READ;
        if is_among {
            asked.push(demand);
        } else {
            self.writers.is_cut = true;
        }
        is_among
    }

    /// Whether what `demand` is about is the same all through a run of the function of `row`:
    /// each name is given one value there, in no loop, and the array that `row` reads, if it is
    /// about that, is as long.
    fn is_same_until_read(&mut self, row: &Row, demand: Demand) -> bool {
        let mut names: Vec<SymbolId> = demand.names().collect();
        for far in demand.holders().filter_map(Holder::far) {
            names.extend(self.names_of_far(far));
        }
        let is_of_length = !demand.is_of_names();
        if is_of_length {
            names.extend(row.root.iter().chain(&row.keys));
        }
        names.into_iter().all(|name| {
            !self.checker.is_symbol_assigned(name) && self.is_declared_once_in(name, row.function)
        }) && (!is_of_length
            || row.is_still
                && self
                    .growers_of(row)
                    .is_some_and(|growers| growers.is_empty()))
    }

    /// Whether a run of `function` declares the variable of `name` once at most.
    fn is_declared_once_in(&self, name: SymbolId, function: Node) -> bool {
        let ast = self.ast;
        let mut at = self.checker.sym(name).value_declaration;
        while at.is_some() && at != function {
            if is_iteration_statement(ast, at, false) {
                return false;
            }
            at = at.parent(ast);
        }
        true
    }

    /// The names that the array of `far` is read by.
    fn names_of_far(&self, far: Far) -> Vec<SymbolId> {
        let Some((root, path, _)) = self.writers.lengths.arrays.get(far.0) else {
            return Vec::new();
        };
        let keys = path.iter().filter_map(|part| match *part {
            Part::By(key) => Some(key),
            Part::Member(_) | Part::Place(_) => None,
        });
        std::iter::once(*root).chain(keys).collect()
    }

    /// The length of another array that `made`, a list that is made of that, has at least:
    /// `xs.map(f)`, `xs.slice()`, `[...xs]`.
    pub(super) fn length_made(&mut self, made: Node, row: &Row) -> Option<Sum> {
        let ast = self.ast;
        let made = past_casts(ast, made);
        let (of, add) = match made.kind(ast) {
            SyntaxKind::CallExpression => (self.copied_by(made)?, 0),
            SyntaxKind::ArrayLiteralExpression => {
                let elements = || made.elements(ast).iter();
                let mut spreads =
                    elements().filter(|one| one.kind(ast) == SyntaxKind::SpreadElement);
                let of = spreads.next()?.expression(ast);
                // (Another adds what it has.)
                let others = elements()
                    .filter(|one| one.kind(ast) != SyntaxKind::SpreadElement)
                    .count();
                (self.is_array_value(of).then_some(of)?, others)
            }
            _ => return None,
        };
        let far = self.far_length(of, row)?;
        Some(Sum {
            base: Base::Name(Holder::Far(far)),
            add: i64::try_from(add).ok()?,
        })
    }

    /// The array that the call `call` of a method of the prelude's gives another of, as long.
    pub(super) fn copied_by(&mut self, call: Node) -> Option<Node> {
        let ast = self.ast;
        if is_optional_chain(ast, call) {
            return None;
        }
        let count = call.arguments(ast).len();
        let is_one = match method_of(ast, call)? {
            "map" => count == 1,
            "slice" | "toReversed" | "toSorted" => count == 0,
            _ => false,
        };
        let callee = skip_parentheses(ast, call.expression(ast));
        let of = is_one.then(|| callee.expression(ast))?;
        (self.is_builtin_member(callee) && self.is_array_value(of)).then_some(of)
    }

    /// Whether `value`, which the length of an array is given at `target`, is no more than that:
    /// a number or a name that is told to be, its length with some taken off, or the least of it
    /// and others.
    pub(super) fn is_no_longer(&mut self, target: Node, value: Node) -> bool {
        let ast = self.ast;
        let value = skip_parentheses(ast, value);
        if super::whole(ast, value) == Some(0) {
            return true;
        }
        let Some(row) = self.row_cut(target) else {
            return false;
        };
        if value.kind(ast) == SyntaxKind::BinaryExpression
            && value.operator_token(ast).kind(ast) == SyntaxKind::MinusToken
            && self.is_length_of(value.left(ast), &row)
        {
            return self.is_no_less_than_none(target, value.right(ast));
        }
        if self
            .each_given(value, "min")
            .into_iter()
            .any(|one| self.is_length_of(one, &row))
        {
            return true;
        }
        self.row_cut_by(target).is_some_and(|row| {
            self.is_index_up_to_end(&row, value) || self.is_found_or_less(&row, value, true)
        })
    }

    /// The array whose length `target` is, with what may shorten it not asked.
    fn row_cut(&mut self, target: Node) -> Option<Row> {
        let ast = self.ast;
        let function = function_around(ast, target);
        let array = past_casts(ast, target.expression(ast));
        function
            .is_some()
            .then(|| self.row_unasked(target, array, function))
            .flatten()
    }

    /// Whether `value`, which is taken from the length `target`, is told to be no less than none.
    pub(super) fn is_no_less_than_none(&mut self, target: Node, value: Node) -> bool {
        let ast = self.ast;
        if super::whole(ast, value).is_some() {
            return true;
        }
        // (What shortens it counts: a length may tell the name.)
        let Some(row) = self.row_cut_by(target) else {
            return false;
        };
        let name = self
            .whole_name(value, &row)
            .or_else(|| self.name_of_number(value));
        let (Some(name), Some(flow)) = (name, self.flow_of_root(target)) else {
            return false;
        };
        let demand = Demand::new(Asked::Least(Holder::Symbol(name)), 0);
        self.is_met(&row, (flow, row.function), demand, NESTED)
    }
}

/// Whether a length that is read of `used` is more than compared with a number, or a list is made
/// of what it names.
fn is_length_used(ast: &Ast, used: Node) -> bool {
    let mut at = used;
    loop {
        let around = at.parent(ast);
        if around.is_nil() {
            return false;
        }
        let is_past = match around.kind(ast) {
            SyntaxKind::AsExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression => true,
            SyntaxKind::ElementAccessExpression => around.expression(ast) == at,
            SyntaxKind::PropertyAccessExpression if around.name(ast).text(ast) == "length" => {
                return !is_compared_with_number(ast, around);
            }
            // (`xs.map(f)`, `xs.keys()`.)
            SyntaxKind::PropertyAccessExpression
                if around.parent(ast).kind(ast) == SyntaxKind::CallExpression =>
            {
                return around.expression(ast) == at;
            }
            SyntaxKind::PropertyAccessExpression => around.expression(ast) == at,
            SyntaxKind::ForOfStatement | SyntaxKind::SpreadElement => return true,
            _ => return false,
        };
        if !is_past {
            return false;
        }
        at = around;
    }
}

/// Whether `length` is a side of a comparison whose other is a number that is written.
fn is_compared_with_number(ast: &Ast, length: Node) -> bool {
    let mut at = length;
    while at.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
        at = at.parent(ast);
    }
    let around = at.parent(ast);
    around.kind(ast) == SyntaxKind::BinaryExpression
        && is_comparison(around.operator_token(ast).kind(ast))
        && [around.left(ast), around.right(ast)]
            .into_iter()
            .any(|side| number(ast, side).is_some())
}
