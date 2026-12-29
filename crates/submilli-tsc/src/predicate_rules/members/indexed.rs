//! The loops of a guard's body that go by an index over every element of an
//! array (PRF-110, D-1270; PRF-169, D-1440): `for (let i = 0; i < v.length;
//! i++)`, a `while` of the same, one that goes down (`for (let i = v.length -
//! 1; i >= 0; i--)`), each with whatever else its condition asks (`ok && i <
//! v.length`).
//!
//! Such a loop has had every element where its condition's one operand by the
//! index, the [`Bound`], is `false`. For that, the index is at the first
//! element where the loop starts, on every way there; each turn that goes on
//! takes one step; and nothing else assigns the index. An element is read by
//! the index (`v[i]`), before the turn's step alone, or past it alone where the
//! index is one past the element.
//!
//! What it does not own: what a turn shows of its element, and that no turn
//! moves the elements (`elements`).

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

use super::assigned::{assigned_by, turned_over, write_of};
use super::elements::Loop;
use super::lists::{By, Over, const_given};
use super::pairs::{as_it_is_used, uses_of};
use super::{Members, operands_of};
use crate::ast::{
    Ast, get_containing_function, is_assignment_target, is_node_descendant_of, skip_parentheses,
};
use crate::predicate_rules::Rules;
use crate::predicate_rules::writes::Level;
use crate::prelude::{FlowFlags, FlowNodeId, Node, SymbolId, SyntaxKind, get_flow_node_of_node};

/// The names that a length is given to, one after another, that are followed.
const NAMES: usize = 4;

/// Where an index goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    /// From the first element to the last.
    Up,
    /// From the last to the first.
    Down,
    /// From the last to the first, by an index one past the element until the
    /// turn's step (`let i = v.length; while (i > 0) { i--; … }`).
    DownPast,
    /// From the last to the first, by an index that the condition itself steps
    /// (`let i = v.length; while (i--) { … }`), and nothing else.
    DownAsked,
}

/// What ends a loop by an index, in its condition.
struct Bound {
    index: SymbolId,
    way: Way,
    /// The array whose length it is, or the list of an object's values; none of
    /// one that goes down, which starts by it.
    array: Option<Over>,
    /// Whether each turn asks that there is an element at the index, however
    /// many there are by then: `i < v.length` alone.
    is_asked_anew: bool,
}

/// A loop whose condition is by an index.
pub(super) struct Indexed {
    statement: Node,
    /// The operand of the condition that is false once the loop has ended.
    pub(super) operand: Node,
    bound: Bound,
    /// The operands before that one, and those after it.
    asked_first: Vec<Node>,
    asked_last: Vec<Node>,
}

/// The flow nodes of a loop by an index.
#[derive(Clone, Copy, Default)]
pub(super) struct Turning {
    /// Its label.
    pub(super) label: Option<FlowNodeId>,
    /// Its operand's that is true, and that is false.
    pub(super) given_at: Option<FlowNodeId>,
    pub(super) ended_at: Option<FlowNodeId>,
}

/// Where a body assigns each name, and where it reads an element by it
/// (`v[i]`), in the order of the text.
#[derive(Default)]
pub(super) struct Uses {
    assigned: FxHashMap<SymbolId, Vec<Node>>,
    read_by: FxHashMap<SymbolId, Vec<Node>>,
}

/// The assignments that step the index of a loop, and the reads of an element
/// by it.
struct Steps {
    steps: FxHashSet<Node>,
    /// The reads of the list by the index.
    asked: FxHashSet<Node>,
    /// What reads the element by them: the same, but of a list of keys or pairs.
    read_as: FxHashSet<Node>,
}

/// Whether `node` is the number `text`.
fn is_number(ast: &Ast, node: Node, text: &str) -> bool {
    let node = skip_parentheses(ast, node);
    node.kind(ast) == SyntaxKind::NumericLiteral && node.text(ast) == text
}

/// The name of the index that `operand`, of a loop's condition, steps down where
/// it is true of each element's index and of no other: `i--`, `i-- > 0`, by the
/// index before the step, or `--i >= 0`, by that past it.
fn stepped_in(ast: &Ast, operand: Node) -> Option<Node> {
    let step_of = |node: Node| {
        let node = skip_parentheses(ast, node);
        let is_past = match node.kind(ast) {
            SyntaxKind::PrefixUnaryExpression => true,
            SyntaxKind::PostfixUnaryExpression => false,
            _ => return None,
        };
        let index = skip_parentheses(ast, node.operand(ast));
        (node.operator(ast) == SyntaxKind::MinusMinusToken
            && index.kind(ast) == SyntaxKind::Identifier)
            .then_some((index, is_past))
    };
    if operand.kind(ast) != SyntaxKind::BinaryExpression {
        return step_of(operand)
            .filter(|&(_, is_past)| !is_past)
            .map(|(index, _)| index);
    }
    let operator = operand.operator_token(ast).kind(ast);
    let (left, right) = (operand.left(ast), operand.right(ast));
    let (step, operator, end) = match (step_of(left), step_of(right)) {
        (Some(step), None) => (step, operator, right),
        (None, Some(step)) => (step, turned_over(operator), left),
        _ => return None,
    };
    let (index, is_past) = step;
    let is_unequal = matches!(
        operator,
        SyntaxKind::ExclamationEqualsEqualsToken | SyntaxKind::ExclamationEqualsToken
    );
    let is_more = is_unequal || operator == SyntaxKind::GreaterThanToken;
    let is_least = operator == SyntaxKind::GreaterThanEqualsToken;
    let is_bound = if is_past {
        is_more && is_before_first(ast, end) || is_least && is_number(ast, end, "0")
    } else {
        is_more && is_number(ast, end, "0") || is_least && is_number(ast, end, "1")
    };
    is_bound.then_some(index)
}

/// Whether `node` is `-1`.
fn is_before_first(ast: &Ast, node: Node) -> bool {
    let node = skip_parentheses(ast, node);
    node.kind(ast) == SyntaxKind::PrefixUnaryExpression
        && node.operator(ast) == SyntaxKind::MinusToken
        && is_number(ast, node.operand(ast), "1")
}

/// The read of the value of the pair that `pair` reads (`pair[1]`).
fn value_of_pair(ast: &Ast, pair: Node) -> Option<Node> {
    let used = as_it_is_used(ast, pair)?;
    let around = used.parent(ast);
    (around.kind(ast) == SyntaxKind::ElementAccessExpression
        && around.expression(ast) == used
        && is_number(ast, around.argument_expression(ast), "1"))
    .then_some(around)
}

/// The condition of the loop `statement`.
fn condition_of(ast: &Ast, statement: Node) -> Node {
    if statement.kind(ast) == SyntaxKind::ForStatement {
        statement.condition(ast)
    } else {
        statement.expression(ast)
    }
}

/// Whether `one` and `other` are of one array, or of one list.
fn is_same(members: &Members, one: Over, other: Over) -> bool {
    one.named == other.named && members.paths.get(&one.read) == members.paths.get(&other.read)
}

impl Rules<'_, '_, '_> {
    /// The loop `statement`, a `for` or a `while`, where its condition is by an
    /// index.
    pub(super) fn indexed_loop(&mut self, members: &Members, statement: Node) -> Option<Indexed> {
        let ast = self.ast;
        let condition = condition_of(ast, statement);
        if condition.is_nil() {
            return None;
        }
        let condition = skip_parentheses(ast, condition);
        let operands = operands_of(ast, condition, SyntaxKind::AmpersandAmpersandToken);
        let (at, bound) = operands
            .iter()
            .enumerate()
            .find_map(|(at, &operand)| Some((at, self.bound_of(members, operand, statement)?)))?;
        let asks = |rules: &mut Self, operands: Option<&[Node]>| -> Vec<Node> {
            // (One that reads the index asks of another element.)
            let operands = operands.unwrap_or_default().iter().copied();
            operands
                .filter(|&operand| !rules.names(operand, bound.index))
                .collect()
        };
        let asked_first = asks(self, operands.get(..at));
        let asked_last = asks(self, operands.get(at.saturating_add(1)..));
        Some(Indexed {
            statement,
            operand: skip_parentheses(ast, operands.get(at).copied()?),
            bound,
            asked_first,
            asked_last,
        })
    }

    /// Whether `node` holds the name of `symbol`.
    fn names(&mut self, node: Node, symbol: SymbolId) -> bool {
        let ast = self.ast;
        let mut stack = vec![node];
        while let Some(node) = stack.pop() {
            if node.kind(ast) == SyntaxKind::Identifier && self.is_name_of(node, symbol) {
                return true;
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        false
    }

    /// Whether `node` is the name of `symbol`.
    pub(in crate::predicate_rules) fn is_name_of(&mut self, node: Node, symbol: SymbolId) -> bool {
        let node = skip_parentheses(self.ast, node);
        node.kind(self.ast) == SyntaxKind::Identifier
            && self.checker.get_resolved_symbol(node) == symbol
    }

    /// The end of the loop `statement` that `operand` of its condition is.
    fn bound_of(&mut self, members: &Members, operand: Node, statement: Node) -> Option<Bound> {
        let ast = self.ast;
        let operand = skip_parentheses(ast, operand);
        if let Some(index) = stepped_in(ast, operand) {
            let index = self.checker.get_resolved_symbol(index);
            return self.is_own_variable(members, index).then_some(Bound {
                index,
                way: Way::DownAsked,
                array: None,
                is_asked_anew: false,
            });
        }
        if operand.kind(ast) != SyntaxKind::BinaryExpression {
            return None;
        }
        let operator = operand.operator_token(ast).kind(ast);
        let (left, right) = (operand.left(ast), operand.right(ast));
        [
            (left, operator, right),
            (right, turned_over(operator), left),
        ]
        .into_iter()
        .find_map(|(index, operator, end)| {
            let index = skip_parentheses(ast, index);
            if index.kind(ast) != SyntaxKind::Identifier {
                return None;
            }
            let end = skip_parentheses(ast, end);
            let is_before_first = is_before_first(ast, end);
            let is_unequal = matches!(
                operator,
                SyntaxKind::ExclamationEqualsEqualsToken | SyntaxKind::ExclamationEqualsToken
            );
            let is_down = operator == SyntaxKind::GreaterThanEqualsToken
                && is_number(ast, end, "0")
                || (operator == SyntaxKind::GreaterThanToken || is_unequal) && is_before_first;
            let is_past = operator == SyntaxKind::GreaterThanToken && is_number(ast, end, "0")
                || operator == SyntaxKind::GreaterThanEqualsToken && is_number(ast, end, "1");
            let array = match operator {
                _ if is_down || is_past => None,
                SyntaxKind::LessThanToken => {
                    Some(self.array_of_length(members, end, false, statement)?)
                }
                _ if is_unequal => Some(self.array_of_length(members, end, false, statement)?),
                SyntaxKind::LessThanEqualsToken => {
                    Some(self.array_of_length(members, end, true, statement)?)
                }
                _ => return None,
            };
            let index = self.checker.get_resolved_symbol(index);
            self.is_own_variable(members, index).then_some(Bound {
                index,
                way: match (is_down, is_past) {
                    (true, _) => Way::Down,
                    (_, true) => Way::DownPast,
                    _ => Way::Up,
                },
                array,
                is_asked_anew: array.is_some() && !is_unequal && !self.is_kept_length(end),
            })
        })
    }

    /// Whether `symbol` is a variable that the function itself declares.
    fn is_own_variable(&self, members: &Members, symbol: SymbolId) -> bool {
        let ast = self.ast;
        let declaration = self.checker.sym(symbol).value_declaration;
        declaration.is_some()
            && declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && get_containing_function(ast, declaration) == members.function
    }

    /// Whether the length `end` is one that a name was given before.
    fn is_kept_length(&self, end: Node) -> bool {
        let ast = self.ast;
        let mut end = skip_parentheses(ast, end);
        if end.kind(ast) == SyntaxKind::BinaryExpression {
            end = skip_parentheses(ast, end.left(ast));
        }
        end.kind(ast) == SyntaxKind::Identifier
    }

    /// The array of which `end` is the length, or (`less`) one less, as the
    /// loop `statement` starts: `v.length`, or a name that is only given it, past
    /// which no element is moved.
    fn array_of_length(
        &mut self,
        members: &Members,
        end: Node,
        less: bool,
        statement: Node,
    ) -> Option<Over> {
        let ast = self.ast;
        let mut end = skip_parentheses(ast, end);
        let mut less = less;
        for _ in 0..NAMES {
            match end.kind(ast) {
                SyntaxKind::Identifier => {
                    let symbol = self.checker.get_resolved_symbol(end);
                    let declaration = self.checker.sym(symbol).value_declaration;
                    if declaration.is_nil()
                        || declaration.kind(ast) != SyntaxKind::VariableDeclaration
                        || self.checker.is_symbol_assigned(symbol)
                        || get_containing_function(ast, declaration) != members.function
                        || declaration.initializer(ast).is_nil()
                        || !self.is_unwritten_since(members, declaration, statement)
                    {
                        return None;
                    }
                    end = skip_parentheses(ast, declaration.initializer(ast));
                }
                SyntaxKind::BinaryExpression
                    if less
                        && end.operator_token(ast).kind(ast) == SyntaxKind::MinusToken
                        && is_number(ast, end.right(ast), "1") =>
                {
                    less = false;
                    end = skip_parentheses(ast, end.left(ast));
                }
                SyntaxKind::PropertyAccessExpression
                    if !less && end.name(ast).text(ast) == "length" =>
                {
                    return self.array_read(members, end.expression(ast));
                }
                _ => return None,
            }
        }
        None
    }

    /// The array, a path of the value, that `node` reads, or the list of an
    /// object's values that it names, whose element at an index is one of what is
    /// gone over.
    fn array_read(&mut self, members: &Members, node: Node) -> Option<Over> {
        let over = self.gone_over(members, node);
        // (A list that is made anew at each step is the same one while nothing is
        // written.)
        let is_list = match over.by {
            By::Element => true,
            By::Value | By::Entry | By::Key => {
                over.named.is_some() || members.undone.undoes_nothing()
            }
            By::EntryValue => false,
        };
        (is_list && members.paths.contains_key(&over.read)).then_some(over)
    }

    /// Whether the body writes nothing the type names between `declaration` and
    /// the first turn of the loop `statement`, by their places.
    fn is_unwritten_since(&self, members: &Members, declaration: Node, statement: Node) -> bool {
        let ast = self.ast;
        if members.undone.undoes_nothing() || !members.undone.is_stale(declaration, Level::Touches)
        {
            return true;
        }
        // (What a turn writes is asked of the turns.)
        if statement.kind(ast) != SyntaxKind::ForStatement {
            return false;
        }
        let header = statement.initializer(ast);
        header.is_some()
            && is_node_descendant_of(ast, declaration, header)
            && !members
                .undone
                .writes_between(ast, declaration.pos(ast), header.end(ast))
    }

    /// The loop `by`, whose flow nodes are `at`, where it goes over every element
    /// of a path of the value and reads it (`v[i]`).
    pub(super) fn loop_by(
        &mut self,
        members: &Members,
        uses: &Uses,
        by: Indexed,
        at: Turning,
    ) -> Option<Loop> {
        let ast = self.ast;
        let (label, ended_at) = (at.label?, at.ended_at?);
        // (With no way back to a turn, no element is asked about.)
        let given_at = at.given_at.unwrap_or(ended_at);
        let antecedents = label.get_flow(ast).antecedents.clone();
        let (&start, back) = antecedents.split_first()?;
        let over = self.array_from(members, &by, start)?;
        let Steps {
            steps,
            asked,
            read_as,
        } = self.steps_of(members, uses, &by, over)?;
        let element = read_as.iter().copied().max()?;
        let is_read_right = if by.bound.way == Way::DownPast {
            asked.iter().all(|&read| {
                self.flow_of_read(read)
                    .is_some_and(|at| self.steps_by(at, given_at, (&steps, true), &|_| false))
            })
        } else {
            self.are_read_first(&asked, given_at, &steps)
        };
        if !is_read_right {
            return None;
        }
        let mut turns = Vec::new();
        for &end in back {
            // (Where an element is taken out, there may be none at the index.)
            let is_moved = |at| !by.bound.is_asked_anew && members.undone.moves(at);
            let is_stepped = by.bound.way != Way::DownAsked;
            if !self.steps_by(end, given_at, (&steps, is_stepped), &is_moved) {
                return None;
            }
            let data = end.get_flow(ast);
            let is_step = assigned_by(ast, data).is_some_and(|target| steps.contains(&target));
            turns.push(if is_step { data.antecedent } else { end });
        }
        let over = Over {
            by: match over.by {
                By::Entry => By::EntryValue,
                by => by,
            },
            ..over
        };
        Some(Loop {
            statement: by.statement,
            over,
            key: None,
            ended_at,
            given_at,
            label,
            turns,
            asked_first: by.asked_first,
            asked_last: by.asked_last,
            element,
            read_as: Rc::new(read_as),
            members: None,
        })
    }

    /// The array that the loop `by` goes over, where its index is at the first
    /// element of its way at `start`, the flow before the loop.
    fn array_from(&mut self, members: &Members, by: &Indexed, start: FlowNodeId) -> Option<Over> {
        let ast = self.ast;
        let mut array = by.bound.array;
        let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
        let mut stack = vec![start];
        while let Some(at) = stack.pop() {
            // (On this way it has no value.)
            if at.is_nil() {
                return None;
            }
            if !met.insert(at) {
                continue;
            }
            let data = at.get_flow(ast);
            // (Elements that are moved once the last was counted.)
            if data.flags.intersects(FlowFlags::START)
                || by.bound.way != Way::Up && members.undone.cuts(at, Level::Touches)
            {
                return None;
            }
            let Some(target) = assigned_by(ast, data) else {
                stack.extend(self.flows_before(at));
                continue;
            };
            let value = match target.kind(ast) {
                SyntaxKind::VariableDeclaration if target.symbol(ast) == by.bound.index => {
                    target.initializer(ast)
                }
                SyntaxKind::Identifier if self.is_name_of(target, by.bound.index) => {
                    let write = write_of(ast, target).filter(|write| {
                        write.kind(ast) == SyntaxKind::BinaryExpression
                            && write.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                    })?;
                    write.right(ast)
                }
                _ => {
                    stack.extend(self.flows_before(at));
                    continue;
                }
            };
            if value.is_nil() {
                return None;
            }
            match by.bound.way {
                Way::Up if is_number(ast, value, "0") => {}
                Way::Up => return None,
                way => {
                    let is_less = way == Way::Down;
                    let of = self.array_of_length(members, value, is_less, by.statement)?;
                    if let Some(array) = array
                        && !is_same(members, array, of)
                    {
                        return None;
                    }
                    array = Some(of);
                }
            }
        }
        if !self.pay(met.len() / 16) {
            return None;
        }
        array
    }

    /// What the body of `function` uses its names for, read once.
    pub(super) fn uses_in(&mut self, function: Node) -> Uses {
        let ast = self.ast;
        let mut uses = Uses::default();
        let mut stack = vec![function.body(ast)];
        while let Some(node) = stack.pop() {
            let (name, of) = match node.kind(ast) {
                SyntaxKind::Identifier if is_assignment_target(ast, node) => {
                    (node, &mut uses.assigned)
                }
                SyntaxKind::ElementAccessExpression => (
                    skip_parentheses(ast, node.argument_expression(ast)),
                    &mut uses.read_by,
                ),
                _ => (Node::NIL, &mut uses.read_by),
            };
            if name.is_some() && name.kind(ast) == SyntaxKind::Identifier {
                let symbol = self.checker.get_resolved_symbol(name);
                of.entry(symbol).or_default().push(node);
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
        uses
    }

    /// The steps of the index of the loop `by`, and the reads by it of an
    /// element of the array `over`; none where the body assigns the index in
    /// another way within the loop, or a function within it does.
    fn steps_of(
        &mut self,
        members: &Members,
        uses: &Uses,
        by: &Indexed,
        over: Over,
    ) -> Option<Steps> {
        let ast = self.ast;
        let index = by.bound.index;
        let is_for = by.statement.kind(ast) == SyntaxKind::ForStatement;
        let body = by.statement.statement(ast);
        let is_in = |node: Node, part: Node| {
            part.is_some() && part.pos(ast) <= node.pos(ast) && node.end(ast) <= part.end(ast)
        };
        let (assigned, read_by) = (uses.assigned.get(&index), uses.read_by.get(&index));
        let count = |nodes: Option<&Vec<Node>>| nodes.map_or(0, Vec::len);
        if !self.pay(count(assigned).saturating_add(count(read_by)) / 16) {
            return None;
        }
        let mut found = Steps {
            steps: FxHashSet::default(),
            asked: FxHashSet::default(),
            read_as: FxHashSet::default(),
        };
        for &node in read_by.into_iter().flatten() {
            if is_in(node, body)
                && let Some(array) = self.array_read(members, node.expression(ast))
                && is_same(members, array, over)
            {
                found.asked.insert(node);
                found
                    .read_as
                    .extend(self.values_read_by(members, over, node, body));
            }
        }
        for &node in assigned.into_iter().flatten() {
            let is_asked = is_in(node, condition_of(ast, by.statement));
            if get_containing_function(ast, node) != members.function
                || is_asked && !(by.bound.way == Way::DownAsked && is_in(node, by.operand))
            {
                return None;
            }
            if is_asked {
                continue;
            }
            // (What gives it its first value is met on the way to the loop.)
            if !is_in(node, by.statement) || is_for && is_in(node, by.statement.initializer(ast)) {
                continue;
            }
            if by.bound.way == Way::DownAsked || !self.is_step(node, index, by.bound.way) {
                return None;
            }
            found.steps.insert(node);
        }
        Some(found)
    }

    /// The reads within `body` of the value that `read` tells of, an element of the list
    /// `over`: `read` itself, `v[keys[i]]` by a key, `pairs[i][1]` of a pair; each by a
    /// `const` that is given it too.
    fn values_read_by(
        &mut self,
        members: &Members,
        over: Over,
        read: Node,
        body: Node,
    ) -> Vec<Node> {
        let ast = self.ast;
        if matches!(over.by, By::Element | By::Value | By::EntryValue) {
            return vec![read];
        }
        if let Some(declaration) = const_given(ast, read) {
            let name = declaration.name(ast);
            let is_named = name.kind(ast) == SyntaxKind::Identifier;
            if over.by == By::Key {
                if !is_named {
                    return Vec::new();
                }
                let key = declaration.symbol(ast);
                return self
                    .reads_by(members, over.read, key, body)
                    .into_iter()
                    .collect();
            }
            if is_named {
                let pairs = self.uses_of_name(name, declaration.symbol(ast), body);
                return pairs
                    .into_iter()
                    .filter_map(|pair| value_of_pair(ast, pair))
                    .collect();
            }
            let Some((value, _)) = self.value_named(declaration, By::Entry) else {
                return Vec::new();
            };
            return self.uses_of_name(value.name(ast), value.symbol(ast), body);
        }
        if over.by == By::Entry {
            return value_of_pair(ast, read).into_iter().collect();
        }
        let used = as_it_is_used(ast, read);
        let around = used.map(|used| used.parent(ast)).filter(|around| {
            around.kind(ast) == SyntaxKind::ElementAccessExpression
                && Some(around.argument_expression(ast)) == used
                && self.is_same_path(members, around.expression(ast), over.read)
        });
        around.into_iter().collect()
    }

    /// The uses of `name`, the variable of `symbol`, within `body`, but where it is
    /// declared and in the functions within.
    fn uses_of_name(&mut self, name: Node, symbol: SymbolId, body: Node) -> Vec<Node> {
        let ast = self.ast;
        let function = get_containing_function(ast, body);
        let mut uses = uses_of(ast, body, name.text(ast));
        uses.retain(|&found| {
            found != name
                && get_containing_function(ast, found) == function
                && self.is_name_of(found, symbol)
        });
        uses
    }

    /// Whether the assignment to `target`, the name of `index`, takes it one
    /// further on `way`.
    fn is_step(&mut self, target: Node, index: SymbolId, way: Way) -> bool {
        let ast = self.ast;
        let Some(write) = write_of(ast, target) else {
            return false;
        };
        let (by_one, assigned, operator) = match way {
            Way::Up => (
                SyntaxKind::PlusPlusToken,
                SyntaxKind::PlusEqualsToken,
                SyntaxKind::PlusToken,
            ),
            Way::Down | Way::DownPast | Way::DownAsked => (
                SyntaxKind::MinusMinusToken,
                SyntaxKind::MinusEqualsToken,
                SyntaxKind::MinusToken,
            ),
        };
        if write.kind(ast) != SyntaxKind::BinaryExpression {
            return write.operator(ast) == by_one;
        }
        let given = skip_parentheses(ast, write.right(ast));
        match write.operator_token(ast).kind(ast) {
            of if of == assigned => is_number(ast, given, "1"),
            SyntaxKind::EqualsToken => {
                given.kind(ast) == SyntaxKind::BinaryExpression
                    && given.operator_token(ast).kind(ast) == operator
                    && self.is_name_of(given.left(ast), index)
                    && is_number(ast, given.right(ast), "1")
            }
            _ => false,
        }
    }

    /// Whether each of `reads`, of an element, is before any of `steps` in its
    /// turn, which starts at `given_at`.
    fn are_read_first(
        &mut self,
        reads: &FxHashSet<Node>,
        given_at: FlowNodeId,
        steps: &FxHashSet<Node>,
    ) -> bool {
        let ast = self.ast;
        let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
        let Some(mut stack) = reads
            .iter()
            .map(|&read| self.flow_of_read(read))
            .collect::<Option<Vec<FlowNodeId>>>()
        else {
            return false;
        };
        while let Some(at) = stack.pop() {
            if at.is_nil() {
                return false;
            }
            if at == given_at || !met.insert(at) {
                continue;
            }
            let data = at.get_flow(ast);
            if data.flags.intersects(FlowFlags::START)
                || assigned_by(ast, data).is_some_and(|target| steps.contains(&target))
            {
                return false;
            }
            stack.extend(self.flows_before(at));
        }
        self.pay(met.len() / 16)
    }

    /// The flow that the element `read` is read at. (Where the operand of a `&&`
    /// is, it may be on no way to the turn's end: the binder joins none that
    /// assigns nothing.)
    fn flow_of_read(&self, read: Node) -> Option<FlowNodeId> {
        let flow = get_flow_node_of_node(self.ast, read);
        if flow.is_some() {
            Some(flow)
        } else {
            self.flow_of_root(read)
        }
    }

    /// Whether each way to `end`, where a turn that starts at `given_at` ends,
    /// takes one of `steps`, where `is_stepped` says so, and no more, and passes
    /// no node that `is_ruled_out` says of.
    fn steps_by(
        &mut self,
        end: FlowNodeId,
        given_at: FlowNodeId,
        (steps, is_one_taken): (&FxHashSet<Node>, bool),
        is_ruled_out: &dyn Fn(FlowNodeId) -> bool,
    ) -> bool {
        let ast = self.ast;
        // Each node, and whether a step is past it.
        let mut met: FxHashSet<(FlowNodeId, bool)> = FxHashSet::default();
        let mut stack = vec![(end, false)];
        while let Some((at, is_stepped)) = stack.pop() {
            if at.is_nil() || is_ruled_out(at) {
                return false;
            }
            if !met.insert((at, is_stepped)) {
                continue;
            }
            if at == given_at {
                if is_stepped != is_one_taken {
                    return false;
                }
                continue;
            }
            let data = at.get_flow(ast);
            let is_step = assigned_by(ast, data).is_some_and(|target| steps.contains(&target));
            if data.flags.intersects(FlowFlags::START) || is_step && is_stepped {
                return false;
            }
            let is_stepped = is_stepped || is_step;
            let before = self.flows_before(at).into_iter();
            stack.extend(before.map(|before| (before, is_stepped)));
        }
        self.pay(met.len() / 16)
    }
}
