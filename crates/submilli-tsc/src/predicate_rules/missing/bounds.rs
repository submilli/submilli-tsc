//! Whether what an index reads of an array, a string or a record is there (D-1561):
//! where a test on each way to the read tells that the index is within it, and
//! nothing that is run since may take an element away. `v[i]` past `i < v.length`
//! of an `i` that starts at a whole number and only goes up, or past `i >= 0` of
//! one that starts at the last element and only goes down, each as far before or
//! past `i` as the test allows (`v[i - 1]`, `i < v.length - 1`); `v[0]` past
//! `v.length > 0`, and `v[v.length - 1]`; an index or a key that a loop takes of
//! the value itself (`v.keys()`, `Object.keys(m)`, a `for`-`in`); and what is
//! written with that many elements (`["a", "b"]`, `text.split(",")`).
//!
//! What it does not own: a name that is given such an element (`missing`), and what
//! an element that is there holds: one that was given a missing value is not told.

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

use rustc_hash::FxHashMap;

use super::{NAMES, Passed, equality, sides, whole};
use crate::ast::{
    Ast, get_containing_function, get_source_file_of_node, is_access_expression,
    is_assignment_target, is_node_descendant_of, is_optional_chain, skip_parentheses,
};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{past_casts, past_marks, past_negations, uses_of, write_of};
use crate::predicate_rules::throws::Within;
use crate::predicate_rules::writers::{Doing, Effect, Key, Value, is_writer};
use crate::prelude::{Node, SymbolId, SyntaxKind};

/// The calls of a function that may take an element from an array, where it is
/// told of each when it is run.
pub(in crate::predicate_rules) type Shorteners = Rc<[Node]>;

/// A read by an index.
struct Row {
    /// The read.
    node: Node,
    /// What is read, past marks: a name or a member of one.
    array: Node,
    /// The function that reads it.
    function: Node,
    /// Whether it is a member, which a write may give another value.
    is_member: bool,
    /// The calls of the function that may shorten it.
    shorteners: Shorteners,
}

/// How the variable of an index goes over an array.
#[derive(Clone, Copy)]
enum Way {
    /// From this whole number, only up.
    Up(usize),
    /// From so many before the length, only down.
    Down(usize),
}

/// An index as it is written: a variable, and how far past or before it.
#[derive(Clone, Copy)]
struct Index {
    name: Node,
    past: usize,
    before: usize,
}

/// Whether `effect` may take an element from an array, or give the member that
/// holds one another.
fn may_shorten(ast: &Ast, effect: &Effect, is_member: bool) -> bool {
    if effect.adds {
        return false;
    }
    let is_told = !matches!(effect.value, Value::Moved | Value::Removed);
    match effect.key {
        Key::Named(name) => is_member || !is_told || ast.names.text(&name) == "length",
        Key::Element => !is_told,
        _ => true,
    }
}

/// Whether `node` calls a method that leaves an array as long as it is, or longer.
fn only_orders(ast: &Ast, node: Node) -> bool {
    node.kind(ast) == SyntaxKind::CallExpression && {
        let callee = skip_parentheses(ast, node.expression(ast));
        callee.kind(ast) == SyntaxKind::PropertyAccessExpression
            && matches!(
                callee.name(ast).text(ast),
                "sort" | "reverse" | "fill" | "copyWithin"
            )
    }
}

/// The name, and the whole number that is added to it or (`before`) taken from it,
/// that `node` is written as.
fn index_of(ast: &Ast, node: Node) -> Option<Index> {
    let node = skip_parentheses(ast, node);
    if node.kind(ast) == SyntaxKind::Identifier {
        return Some(Index {
            name: node,
            past: 0,
            before: 0,
        });
    }
    if node.kind(ast) != SyntaxKind::BinaryExpression {
        return None;
    }
    let name = skip_parentheses(ast, node.left(ast));
    let by = whole(ast, node.right(ast))?;
    let (past, before) = match node.operator_token(ast).kind(ast) {
        SyntaxKind::PlusToken => (by, 0),
        SyntaxKind::MinusToken => (0, by),
        _ => return None,
    };
    (name.kind(ast) == SyntaxKind::Identifier).then_some(Index { name, past, before })
}

/// The comparison by order that holds where one by `operator` has the outcome
/// `outcome`.
fn order(operator: SyntaxKind, outcome: bool) -> SyntaxKind {
    match (operator, outcome) {
        (SyntaxKind::LessThanToken, false) => SyntaxKind::GreaterThanEqualsToken,
        (SyntaxKind::LessThanEqualsToken, false) => SyntaxKind::GreaterThanToken,
        (SyntaxKind::GreaterThanToken, false) => SyntaxKind::LessThanEqualsToken,
        (SyntaxKind::GreaterThanEqualsToken, false) => SyntaxKind::LessThanToken,
        (operator, _) => operator,
    }
}

/// Whether `node` is written `-1`.
fn is_minus_one(ast: &Ast, node: Node) -> bool {
    let node = skip_parentheses(ast, node);
    node.kind(ast) == SyntaxKind::PrefixUnaryExpression
        && node.operator(ast) == SyntaxKind::MinusToken
        && whole(ast, node.operand(ast)) == Some(1)
}

/// The outermost function around `node`, if one is.
fn outermost_of(ast: &Ast, node: Node) -> Option<Node> {
    let mut outermost = None;
    let mut at = get_containing_function(ast, node);
    while at.is_some() {
        outermost = Some(at);
        at = get_containing_function(ast, at);
    }
    outermost
}

/// The name that `node`, a name or a member of one, starts from.
fn root_of(ast: &Ast, node: Node) -> Node {
    let mut root = node;
    while root.kind(ast) == SyntaxKind::PropertyAccessExpression {
        root = past_casts(ast, root.expression(ast));
    }
    root
}

impl Rules<'_, '_, '_> {
    /// Whether the read `node` by an index meets an element that is there: of a
    /// parameter that is given what its type says, in a guard that writes nothing,
    /// so that no element was given what is missing.
    pub(in crate::predicate_rules) fn is_element_there(
        &mut self,
        node: Node,
        within: &Within,
    ) -> bool {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::ElementAccessExpression {
            return false;
        }
        let root = root_of(ast, past_casts(ast, node.expression(ast)));
        if root.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let symbol = self.checker.get_resolved_symbol(root);
        let declaration = self.checker.sym(symbol).value_declaration;
        let is_given = declaration.is_some()
            && declaration.kind(ast) == SyntaxKind::Parameter
            && declaration.initializer(ast).is_nil()
            && declaration.name(ast).kind(ast) == SyntaxKind::Identifier
            // (The first is the guard, whose own caller gives what its types say.)
            && within
                .iter()
                .skip(1)
                .all(|&(function, _)| function != declaration.parent(ast));
        let Some(outermost) = outermost_of(ast, node).filter(|_| is_given) else {
            return false;
        };
        let effects = self.effects_of(outermost);
        !effects.unknown && effects.writes.is_empty() && self.is_within_bounds(node)
    }

    /// Whether the read `node` by an index is within what it reads: by a test on
    /// each way to it.
    pub(super) fn is_within_bounds(&mut self, node: Node) -> bool {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::ElementAccessExpression {
            return false;
        }
        let array = past_casts(ast, node.expression(ast));
        let key = skip_parentheses(ast, node.argument_expression(ast));
        let function = get_containing_function(ast, node);
        if function.is_nil() {
            return false;
        }
        if let Some(place) = whole(ast, key)
            && self.is_made_with(array, place, function)
        {
            return true;
        }
        let Some(row) = self.row_of(node, array, function) else {
            return false;
        };
        if self.is_key_of_loop(&row, key) {
            return true;
        }
        if !self.is_array_value(array) && !self.is_string_value(array) {
            return false;
        }
        let place = whole(ast, key).or_else(|| {
            let by = self.less_than_length(key, &row)?;
            by.checked_sub(1)
        });
        if let Some(place) = place {
            // (`v[v.length - 1]` asks for as many as it takes off.)
            return self.has_place(&row, place);
        }
        index_of(ast, key).is_some_and(|index| self.is_index_within(&row, index))
    }

    /// The read `node` of `array` in `function`, where the name it starts from is
    /// given nothing else and the flow tells what may shorten it.
    fn row_of(&mut self, node: Node, array: Node, function: Node) -> Option<Row> {
        let ast = self.ast;
        let root = root_of(ast, array);
        let is_member = root != array;
        let is_name = root.kind(ast) == SyntaxKind::Identifier;
        let symbol = is_name.then(|| self.checker.get_resolved_symbol(root));
        if symbol.map_or(root.kind(ast) != SyntaxKind::ThisKeyword, |symbol| {
            self.checker.is_symbol_assigned(symbol)
        }) {
            return None;
        }
        let shorteners = if !is_member && self.is_string_value(array) {
            Rc::from([])
        } else {
            let of_all = self.shorteners_of(function, is_member)?;
            match symbol {
                Some(symbol) => {
                    let own = self.own_shorteners(symbol, function)?;
                    if own.is_empty() {
                        of_all
                    } else {
                        of_all.iter().chain(own.iter()).copied().collect()
                    }
                }
                None => of_all,
            }
        };
        Some(Row {
            node,
            array,
            function,
            is_member,
            shorteners,
        })
    }

    /// Whether `array` is written with an element at `place`, or is a `const` of
    /// what is, which nothing shortens: a literal, or a text split by another.
    fn is_made_with(&mut self, array: Node, place: usize, function: Node) -> bool {
        let ast = self.ast;
        let mut made = array;
        if array.kind(ast) == SyntaxKind::Identifier {
            let symbol = self.checker.get_resolved_symbol(array);
            let Some(value) = self.value_of_const(symbol) else {
                return false;
            };
            made = past_casts(ast, value);
            let is_kept = if made.kind(ast) == SyntaxKind::ArrayLiteralExpression {
                self.is_held_here(array, function)
            } else {
                let declaration = self.checker.sym(symbol).value_declaration;
                get_containing_function(ast, declaration) == function
                    && self
                        .shorteners_of(function, false)
                        .is_some_and(|calls| calls.is_empty())
            };
            if !is_kept
                || self
                    .own_shorteners(symbol, function)
                    .is_none_or(|calls| !calls.is_empty())
            {
                return false;
            }
        }
        match made.kind(ast) {
            SyntaxKind::ArrayLiteralExpression => {
                // (As many as are no spread of another's, which may have none.)
                let elements = || made.elements(ast).iter();
                let count = elements()
                    .filter(|one| one.kind(ast) != SyntaxKind::SpreadElement)
                    .count();
                count > place
                    && elements().all(|one| one.kind(ast) != SyntaxKind::OmittedExpression)
            }
            SyntaxKind::CallExpression => {
                let callee = skip_parentheses(ast, made.expression(ast));
                let arguments: Vec<Node> = made.arguments(ast).iter().collect();
                place == 0
                    && callee.kind(ast) == SyntaxKind::PropertyAccessExpression
                    && callee.name(ast).text(ast) == "split"
                    && !is_optional_chain(ast, made)
                    && matches!(arguments.as_slice(), [by] if by.kind(ast) == SyntaxKind::StringLiteral
                        && !by.text(ast).is_empty())
                    && self.is_string_value(callee.expression(ast))
            }
            _ => false,
        }
    }

    /// Whether `key` is an index or a key that a loop takes of what `row` reads, and
    /// nothing took an element away since.
    fn is_key_of_loop(&mut self, row: &Row, key: Node) -> bool {
        let ast = self.ast;
        if key.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let symbol = self.checker.get_resolved_symbol(key);
        let declaration = self.checker.sym(symbol).value_declaration;
        if declaration.is_nil() || self.checker.is_symbol_assigned(symbol) {
            return false;
        }
        // (`for (const [i, e] of v.entries())`.)
        let is_part = declaration.kind(ast) == SyntaxKind::BindingElement;
        let whole = if is_part {
            let pattern = declaration.parent(ast);
            let is_first = pattern.kind(ast) == SyntaxKind::ArrayBindingPattern
                && pattern.elements(ast).iter().next() == Some(declaration)
                && declaration.initializer(ast).is_nil()
                && declaration.dot_dot_dot_token(ast).is_nil();
            if !is_first {
                return false;
            }
            pattern.parent(ast)
        } else {
            declaration
        };
        if whole.kind(ast) != SyntaxKind::VariableDeclaration || whole.initializer(ast).is_some() {
            return false;
        }
        let statement = whole.parent(ast).parent(ast);
        let of = match statement.kind(ast) {
            SyntaxKind::ForInStatement => Some(statement.expression(ast)),
            SyntaxKind::ForOfStatement => {
                let method = if is_part { "entries" } else { "keys" };
                self.asked_for_keys(statement.expression(ast), method)
            }
            _ => None,
        };
        if !of.is_some_and(|of| self.is_same_read(of, row.array)) {
            return false;
        }
        let is_kept = self.is_kept_around(row);
        self.is_told_before(row.node, is_kept, &mut |rules, passed| match passed {
            Passed::Given(target) => (target == declaration).then_some(true),
            Passed::Called(call) => rules.holds_one(call, &row.shorteners).then_some(false),
            Passed::Test(..) => None,
        })
    }

    /// What the call `node` takes the keys of by `method`: `v` of `v.keys()` and of
    /// `Object.keys(v)`.
    fn asked_for_keys(&mut self, node: Node, method: &str) -> Option<Node> {
        let ast = self.ast;
        let node = skip_parentheses(ast, node);
        if node.kind(ast) != SyntaxKind::CallExpression || is_optional_chain(ast, node) {
            return None;
        }
        let callee = skip_parentheses(ast, node.expression(ast));
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression
            || callee.name(ast).text(ast) != method
        {
            return None;
        }
        let of = skip_parentheses(ast, callee.expression(ast));
        if self.is_global(of) {
            return node
                .arguments(ast)
                .first()
                .filter(|_| of.text(ast) == "Object");
        }
        self.is_array_value(of).then_some(of)
    }

    /// Whether `index` is within what `row` reads.
    fn is_index_within(&mut self, row: &Row, index: Index) -> bool {
        let ast = self.ast;
        let symbol = self.checker.get_resolved_symbol(index.name);
        let Some(way) = self.way_of_index(symbol, row) else {
            return false;
        };
        if let Way::Down(by) = way {
            return self.is_index_down_within(row, index, (symbol, by));
        }
        if let Way::Up(first) = way
            && index.before > first
            && !self.is_at_least(row, symbol, index.before)
        {
            return false;
        }
        // (Below a number written there, which the length is to be as great as.)
        let mut below = 0;
        let is_tested = self.is_told_before(row.node, false, &mut |rules, passed| match passed {
            Passed::Given(target) => rules.is_given_to(target, symbol).then_some(false),
            Passed::Called(call) => rules.holds_one(call, &row.shorteners).then_some(false),
            Passed::Test(test, outcome) => {
                if rules.is_test_of_index(test, outcome, (symbol, index), row) {
                    return Some(true);
                }
                let end = rules.end_told(test, outcome, symbol)?;
                below = below.max(end.checked_add(index.past)?);
                Some(true)
            }
        });
        is_tested
            && below
                .checked_sub(1)
                .is_none_or(|last| self.has_place(row, last))
    }

    /// [`Self::is_index_within`] of an index by the variable of `symbol`, which starts
    /// `by` before the length and only goes down.
    fn is_index_down_within(
        &mut self,
        row: &Row,
        index: Index,
        (symbol, by): (SymbolId, usize),
    ) -> bool {
        let ast = self.ast;
        // (How far before the length what is read is, where the variable starts.)
        let Some(short) = by
            .checked_add(index.before)
            .and_then(|short| short.checked_sub(index.past))
            .filter(|&short| short > 0)
        else {
            return false;
        };
        // (`const last = v.length - 1`.)
        if row.shorteners.is_empty() && !self.checker.is_symbol_assigned(symbol) {
            let place = short.saturating_sub(1);
            return self.has_place(row, place) || self.is_at_least(row, symbol, index.before);
        }
        // (The element that it starts at is one of the array since.)
        self.is_at_least(row, symbol, index.before)
            && (row.shorteners.is_empty()
                || self.is_told_before(row.node, false, &mut |rules, passed| match passed {
                    Passed::Given(target) => (target.kind(ast) == SyntaxKind::VariableDeclaration
                        && target.symbol(ast) == symbol)
                        .then_some(true),
                    Passed::Called(call) => rules.holds_one(call, &row.shorteners).then_some(false),
                    Passed::Test(..) => None,
                }))
    }

    /// Whether the variable of `symbol` is no less than `least` where `row` is read, by
    /// a test on each way there since it was given a value.
    fn is_at_least(&mut self, row: &Row, symbol: SymbolId, least: usize) -> bool {
        self.is_told_before(row.node, false, &mut |rules, passed| match passed {
            Passed::Given(target) => rules.is_given_to(target, symbol).then_some(false),
            Passed::Called(_) => None,
            Passed::Test(test, outcome) => rules
                .least_told(test, outcome, symbol)
                .is_some_and(|told| told >= least)
                .then_some(true),
        })
    }

    /// The whole number that the variable of `symbol` is no less than where `test` has
    /// the outcome `outcome`, if it tells one.
    fn least_told(&mut self, test: Node, outcome: bool, symbol: SymbolId) -> Option<usize> {
        let ast = self.ast;
        let (test, outcome) = past_negations(ast, test, Some(outcome));
        let outcome = outcome?;
        if test.kind(ast) != SyntaxKind::BinaryExpression {
            return None;
        }
        sides(ast, test)
            .into_iter()
            .find_map(|(one, operator, end)| {
                let tested = index_of(ast, one).filter(|tested| tested.before == 0)?;
                let least = match order(operator, outcome) {
                    SyntaxKind::GreaterThanEqualsToken => whole(ast, end)?,
                    SyntaxKind::GreaterThanToken if is_minus_one(ast, end) => 0,
                    SyntaxKind::GreaterThanToken => whole(ast, end)?.checked_add(1)?,
                    _ => return None,
                };
                let least = least.checked_sub(tested.past)?;
                self.is_name_of(tested.name, symbol).then_some(least)
            })
    }

    /// Whether `target`, which is given a value, is the variable of `symbol`.
    fn is_given_to(&mut self, target: Node, symbol: SymbolId) -> bool {
        let is_declared = target.kind(self.ast) == SyntaxKind::VariableDeclaration
            && target.symbol(self.ast) == symbol;
        is_declared || self.is_name_of(target, symbol)
    }

    /// Whether what `row` reads has an element at `place`, by a test on each way there
    /// since the last call that may shorten it.
    fn has_place(&mut self, row: &Row, place: usize) -> bool {
        let is_kept = self.is_kept_around(row);
        self.is_told_before(row.node, is_kept, &mut |rules, passed| match passed {
            Passed::Called(call) => rules.holds_one(call, &row.shorteners).then_some(false),
            // (One that shortens it may do so past its read of it.)
            Passed::Test(test, outcome) if !rules.holds_one(test, &row.shorteners) => {
                let least = rules.least_length(test, outcome, row)?;
                (least > place).then_some(true)
            }
            _ => None,
        })
    }

    /// Whether `node` is or holds one of `calls`.
    fn holds_one(&self, node: Node, calls: &[Node]) -> bool {
        calls.iter().any(|&call| self.holds(node, call))
    }

    /// The whole number that the variable of `index` is below where `test` has the
    /// outcome `outcome`, if it tells one.
    fn end_told(&mut self, test: Node, outcome: bool, index: SymbolId) -> Option<usize> {
        let ast = self.ast;
        let (test, outcome) = past_negations(ast, test, Some(outcome));
        let outcome = outcome?;
        if test.kind(ast) != SyntaxKind::BinaryExpression {
            return None;
        }
        sides(ast, test)
            .into_iter()
            .find_map(|(one, operator, end)| {
                let end = match order(operator, outcome) {
                    SyntaxKind::LessThanToken => whole(ast, end)?,
                    SyntaxKind::LessThanEqualsToken => whole(ast, end)?.checked_add(1)?,
                    _ => return None,
                };
                self.is_name_of(one, index).then_some(end)
            })
    }

    /// Whether `test`, of the outcome `outcome`, tells that `index`, by the variable of
    /// `symbol`, is less than the length of what `row` reads.
    fn is_test_of_index(
        &mut self,
        test: Node,
        outcome: bool,
        (symbol, index): (SymbolId, Index),
        row: &Row,
    ) -> bool {
        let ast = self.ast;
        let (test, Some(outcome)) = past_negations(ast, test, Some(outcome)) else {
            return false;
        };
        test.kind(ast) == SyntaxKind::BinaryExpression
            && sides(ast, test).into_iter().any(|(one, operator, end)| {
                let tested = index_of(ast, one).filter(|tested| tested.before == 0);
                let Some(tested) = tested.filter(|tested| self.is_name_of(tested.name, symbol))
                else {
                    return false;
                };
                // (How far past it the length is at least, and what is read.)
                let past = match order(operator, outcome) {
                    SyntaxKind::LessThanToken => Some(index.past),
                    SyntaxKind::LessThanEqualsToken => index.past.checked_add(1),
                    _ => None,
                };
                let short = self
                    .less_than_length(end, row)
                    .and_then(|by| by.checked_add(tested.past)?.checked_add(index.before));
                past.zip(short).is_some_and(|(past, short)| past <= short)
            })
    }

    /// The calls of `function` that may take an element from an array, or
    /// (`is_member`) give the member that holds one another; none where the flow
    /// does not tell when one is run, or another write may.
    fn shorteners_of(&mut self, function: Node, is_member: bool) -> Option<Shorteners> {
        if let Some(known) = self.writers.shorteners.get(&(function, is_member)) {
            return known.clone();
        }
        let ast = self.ast;
        let mut found = Some(Vec::new());
        let mut leaves = FxHashMap::default();
        for act in self.acts_of(function).iter() {
            if matches!(act.doing, Doing::Writes(_)) && only_orders(ast, act.node) {
                continue;
            }
            let is_one = !self.pay(1)
                || self
                    .writes_of(act.doing, act.through_cast)
                    .is_none_or(|effects| {
                        effects
                            .iter()
                            .any(|effect| may_shorten(ast, effect, is_member))
                    });
            if !is_one {
                continue;
            }
            let at = act.at.filter(|&at| {
                at.kind(ast) == SyntaxKind::CallExpression
                    && !self.is_past_a_jump(at, function, &mut leaves)
            });
            found = found.zip(at).map(|(mut calls, at)| {
                calls.push(at);
                calls
            });
            if found.is_none() {
                break;
            }
        }
        let found: Option<Shorteners> = found.map(Rc::from);
        self.writers
            .shorteners
            .insert((function, is_member), found.clone());
        found
    }

    /// The calls of `function` that may shorten the array that the `const` of `symbol`
    /// is given where it is written, or a member of it: what is written into an
    /// object that one name alone holds is no act of a function
    /// (`Rules::acts_of`). None where another function, or no call, may.
    fn own_shorteners(&mut self, symbol: SymbolId, function: Node) -> Option<Shorteners> {
        let ast = self.ast;
        let is_made = self.value_of_const(symbol).is_some_and(|value| {
            matches!(
                past_casts(ast, value).kind(ast),
                SyntaxKind::ArrayLiteralExpression
                    | SyntaxKind::ObjectLiteralExpression
                    | SyntaxKind::NewExpression
            )
        });
        if !is_made {
            return Some(Rc::from([]));
        }
        if let Some(known) = self.writers.own_shorteners.get(&(symbol, function)) {
            return known.clone();
        }
        let declaration = self.checker.sym(symbol).value_declaration;
        let scope = outermost_of(ast, declaration)
            .unwrap_or_else(|| get_source_file_of_node(ast, declaration));
        let mut found = self.pay_walk(scope).then(Vec::new);
        let mut leaves = FxHashMap::default();
        for used in uses_of(ast, scope, declaration.name(ast).text(ast)) {
            let Some(calls) = &mut found else {
                break;
            };
            if used.parent(ast) == declaration || !self.is_name_of(used, symbol) {
                continue;
            }
            match written_by(ast, used) {
                Written::Not => {}
                Written::Call(call)
                    if get_containing_function(ast, used) == function
                        && !self.is_past_a_jump(call, function, &mut leaves) =>
                {
                    calls.push(call);
                }
                Written::Call(_) | Written::Else => found = None,
            }
        }
        let found: Option<Shorteners> = found.map(Rc::from);
        self.writers
            .own_shorteners
            .insert((symbol, function), found.clone());
        found
    }

    /// Whether nothing that the functions around that of `row` run may take an element
    /// from an array: what one of them tells of its length is so where the
    /// function, a value, is called.
    fn is_kept_around(&mut self, row: &Row) -> bool {
        // (What a module tells, any function may undo.)
        let outermost = outermost_of(self.ast, row.node).filter(|&one| one != row.function);
        row.shorteners.is_empty()
            && outermost.is_some_and(|outermost| {
                self.shorteners_of(outermost, row.is_member)
                    .is_some_and(|calls| calls.is_empty())
            })
    }

    /// The way that the variable of `index`, which the function of `row` itself
    /// declares, goes within what `row` reads, if it goes one.
    fn way_of_index(&mut self, index: SymbolId, row: &Row) -> Option<Way> {
        let ast = self.ast;
        let declaration = self.checker.sym(index).value_declaration;
        if declaration.is_nil() || get_containing_function(ast, declaration) != row.function {
            return None;
        }
        if let Some(first) = self.least_of(index, NAMES) {
            return Some(Way::Up(first));
        }
        let start = (declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && declaration.initializer(ast).is_some())
        .then(|| declaration.initializer(ast))?;
        let by = self.less_than_length(start, row)?;
        self.is_only_stepped(index, false).then_some(Way::Down(by))
    }

    /// The whole number that the variable of `index` starts at, or one that is no
    /// more, where it only goes up: through at most `names` others.
    fn least_of(&mut self, index: SymbolId, names: usize) -> Option<usize> {
        let ast = self.ast;
        let declaration = self.checker.sym(index).value_declaration;
        if declaration.is_nil()
            || declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.initializer(ast).is_nil()
        {
            return None;
        }
        let start = skip_parentheses(ast, declaration.initializer(ast));
        let least = match whole(ast, start) {
            Some(least) => least,
            // (`let j = i + 1`.)
            None => {
                let from = index_of(ast, start).filter(|from| from.before == 0)?;
                let symbol = self.checker.get_resolved_symbol(from.name);
                let names = names.checked_sub(1)?;
                self.least_of(symbol, names)?.checked_add(from.past)?
            }
        };
        self.is_only_stepped(index, true).then_some(least)
    }

    /// Whether each assignment to the variable of `index` is of the function that
    /// declares it, and is a step up by a whole number, or (not `is_up`) down.
    fn is_only_stepped(&mut self, index: SymbolId, is_up: bool) -> bool {
        let ast = self.ast;
        let declaration = self.checker.sym(index).value_declaration;
        if let Some(&known) = self.writers.stepped.get(&(index, is_up)) {
            return known;
        }
        let function = get_containing_function(ast, declaration);
        if function.is_nil() || !self.pay_walk(function) {
            return false;
        }
        let name = declaration.name(ast).text(ast);
        let is_so = uses_of(ast, function.body(ast), name)
            .into_iter()
            .filter(|&found| is_assignment_target(ast, found))
            .all(|found| {
                !self.is_name_of(found, index)
                    || get_containing_function(ast, found) == function
                        && self.is_step_of(found, index, is_up)
            });
        self.writers.stepped.insert((index, is_up), is_so);
        is_so
    }

    /// Whether the assignment to `target`, the name of `index`, adds a whole number
    /// to it, or (not `is_up`) takes one from it.
    fn is_step_of(&mut self, target: Node, index: SymbolId, is_up: bool) -> bool {
        let ast = self.ast;
        let Some(write) = write_of(ast, target) else {
            return false;
        };
        let (by_one, assigned, operator) = if is_up {
            (
                SyntaxKind::PlusPlusToken,
                SyntaxKind::PlusEqualsToken,
                SyntaxKind::PlusToken,
            )
        } else {
            (
                SyntaxKind::MinusMinusToken,
                SyntaxKind::MinusEqualsToken,
                SyntaxKind::MinusToken,
            )
        };
        if write.kind(ast) != SyntaxKind::BinaryExpression {
            return write.operator(ast) == by_one;
        }
        let given = skip_parentheses(ast, write.right(ast));
        match write.operator_token(ast).kind(ast) {
            of if of == assigned => whole(ast, given).is_some(),
            SyntaxKind::EqualsToken => {
                given.kind(ast) == SyntaxKind::BinaryExpression
                    && given.operator_token(ast).kind(ast) == operator
                    && self.is_name_of(given.left(ast), index)
                    && whole(ast, given.right(ast)).is_some()
            }
            _ => false,
        }
    }

    /// How much less than the length of what `row` reads `node` is: the length, or a
    /// name that is only given it where nothing may shorten it since, less a
    /// whole number.
    fn less_than_length(&mut self, node: Node, row: &Row) -> Option<usize> {
        let ast = self.ast;
        let node = skip_parentheses(ast, node);
        if node.kind(ast) == SyntaxKind::BinaryExpression
            && node.operator_token(ast).kind(ast) == SyntaxKind::MinusToken
        {
            let by = whole(ast, node.right(ast))?;
            return self.is_length_of(node.left(ast), row).then_some(by);
        }
        self.is_length_of(node, row).then_some(0)
    }

    /// Whether `node` is the length of what `row` reads, or such a name.
    fn is_length_of(&mut self, node: Node, row: &Row) -> bool {
        let ast = self.ast;
        let mut node = skip_parentheses(ast, node);
        if node.kind(ast) == SyntaxKind::Identifier {
            let symbol = self.checker.get_resolved_symbol(node);
            let declaration = self.checker.sym(symbol).value_declaration;
            if declaration.is_nil()
                || declaration.kind(ast) != SyntaxKind::VariableDeclaration
                || declaration.initializer(ast).is_nil()
                || self.checker.is_symbol_assigned(symbol)
            {
                return false;
            }
            // (Told by another function, it is so where that shortens nothing.)
            let is_own = get_containing_function(ast, declaration) == row.function;
            if !row.shorteners.is_empty() || !is_own && !self.is_kept_around(row) {
                return false;
            }
            node = skip_parentheses(ast, declaration.initializer(ast));
        }
        node.kind(ast) == SyntaxKind::PropertyAccessExpression
            && node.name(ast).text(ast) == "length"
            && !is_optional_chain(ast, node)
            && self.is_same_read(node.expression(ast), row.array)
    }

    /// Whether `one` and `other` read one member of one name.
    fn is_same_read(&mut self, one: Node, other: Node) -> bool {
        let ast = self.ast;
        let (mut one, mut other) = (past_casts(ast, one), past_casts(ast, other));
        while one.kind(ast) == SyntaxKind::PropertyAccessExpression
            && other.kind(ast) == SyntaxKind::PropertyAccessExpression
        {
            if one.name(ast).text(ast) != other.name(ast).text(ast) {
                return false;
            }
            one = past_casts(ast, one.expression(ast));
            other = past_casts(ast, other.expression(ast));
        }
        match (one.kind(ast), other.kind(ast)) {
            (SyntaxKind::ThisKeyword, SyntaxKind::ThisKeyword) => true,
            (SyntaxKind::Identifier, SyntaxKind::Identifier) => {
                let symbol = self.checker.get_resolved_symbol(one);
                self.is_name_of(other, symbol)
            }
            _ => false,
        }
    }

    /// The least length that what `row` reads has where `test` has the outcome
    /// `outcome`, if it tells one: by its length, by an index that is within it, or
    /// by an element that the test reads a member of.
    fn least_length(&mut self, test: Node, outcome: bool, row: &Row) -> Option<usize> {
        let ast = self.ast;
        let (test, outcome) = past_negations(ast, test, Some(outcome));
        let outcome = outcome?;
        if test.kind(ast) != SyntaxKind::BinaryExpression {
            return (outcome && self.is_length_of(test, row)).then_some(1);
        }
        sides(ast, test)
            .into_iter()
            .find_map(|(one, operator, other)| {
                if let Some(place) = self.place_read_through(one, row.array) {
                    return place.checked_add(1);
                }
                let by_index = self.least_by_index(one, (test, outcome), row);
                if by_index.is_some() {
                    return by_index;
                }
                let number = whole(ast, other)?;
                let least = match order(operator, outcome) {
                    SyntaxKind::GreaterThanToken => number.checked_add(1)?,
                    SyntaxKind::GreaterThanEqualsToken => number,
                    _ => match equality(operator, outcome)? {
                        (true, _) => number,
                        (false, _) if number == 0 => 1,
                        _ => return None,
                    },
                };
                self.is_length_of(one, row).then_some(least)
            })
    }

    /// [`Self::least_length`] by `one`, a side of the test, that is an index of the
    /// array.
    fn least_by_index(
        &mut self,
        one: Node,
        (test, outcome): (Node, bool),
        row: &Row,
    ) -> Option<usize> {
        let index = index_of(self.ast, one).filter(|index| index.past == 0 && index.before == 0)?;
        let symbol = self.checker.get_resolved_symbol(index.name);
        match self.way_of_index(symbol, row)? {
            Way::Up(first) => self
                .is_test_of_index(test, outcome, (symbol, index), row)
                .then(|| first.checked_add(1))
                .flatten(),
            Way::Down(by) => {
                let least = self.least_told(test, outcome, symbol)?;
                row.shorteners
                    .is_empty()
                    .then(|| least.checked_add(by))
                    .flatten()
            }
        }
    }

    /// The place of the element of `array` that `node`, which is evaluated, reads a
    /// member of: it throws where there is none.
    fn place_read_through(&mut self, node: Node, array: Node) -> Option<usize> {
        let ast = self.ast;
        let node = past_casts(ast, node);
        if node.kind(ast) != SyntaxKind::PropertyAccessExpression || is_optional_chain(ast, node) {
            return None;
        }
        let element = past_casts(ast, node.expression(ast));
        if element.kind(ast) != SyntaxKind::ElementAccessExpression
            || is_optional_chain(ast, element)
            || !self.is_same_read(element.expression(ast), array)
        {
            return None;
        }
        whole(ast, element.argument_expression(ast))
    }
}

/// What a use of a name does to the object that it holds.
enum Written {
    /// It takes no element away.
    Not,
    /// This call may.
    Call(Node),
    /// Something else may.
    Else,
}

/// What the use `used` of a name does to the object it holds, or to a member of it.
fn written_by(ast: &Ast, used: Node) -> Written {
    let mut at = used;
    loop {
        let around = at.parent(ast);
        let is_read = is_access_expression(ast, around) && around.expression(ast) == at;
        if !is_read && past_marks(ast, around) == around {
            break;
        }
        at = around;
    }
    let around = at.parent(ast);
    if around.kind(ast) == SyntaxKind::CallExpression
        && around.expression(ast) == at
        && at.kind(ast) == SyntaxKind::PropertyAccessExpression
    {
        let method = at.name(ast).text(ast);
        let is_kept =
            !is_writer(method) || matches!(method, "push" | "unshift") || only_orders(ast, around);
        return if is_kept {
            Written::Not
        } else {
            Written::Call(around)
        };
    }
    let is_removed = around.kind(ast) == SyntaxKind::DeleteExpression;
    if at == used || !is_removed && !is_assignment_target(ast, at) {
        return Written::Not;
    }
    // (`v[0] = "a"` leaves it as long, or makes it longer.)
    let is_element = at.kind(ast) == SyntaxKind::ElementAccessExpression
        && past_marks(ast, at.expression(ast)) == used;
    if is_element && !is_removed {
        Written::Not
    } else {
        Written::Else
    }
}
