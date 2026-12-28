//! The elements of an array that a guard's body tests one by one (PRF-110,
//! D-1270), where TypeScript narrows no array by it: a function written for
//! `every` or `some` that is no guard (`!v.some((e) => typeof e !==
//! "string")`), and a loop over all of them (`for (const e of v) { if (typeof
//! e !== "string") return false; }`, `for (let i = 0; i < v.length; i++)`).
//!
//! An element is a value of its own: the function's parameter, asked about as
//! the parameter of a guard is ([`Rules::guard_returns`]), and the loop's
//! name, or its read by the index (`v[i]`), at each end of the loop's body. A
//! loop shows its array where it has ended and nothing in it writes what it
//! showed: a way out by a `break` or a `return` passes no such end.
//!
//! What it does not own: that the array is one, by a test and no cast, and
//! what is written past the test (`members`, `writes`).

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

use super::{Asked, Members, past_negations};
use crate::ast::{
    get_containing_function, get_function_flags, is_assignment_target, is_function_like,
    is_node_descendant_of, is_var_let, skip_parentheses,
};
use crate::predicate_rules::writes::Level;
use crate::predicate_rules::{Rules, Subject};
use crate::prelude::{
    FlowFlags, FlowNodeId, Node, SymbolId, SyntaxKind, TypeFlags, TypeId, get_flow_node_of_node,
};

/// The functions given to calls, one within another, that a proof follows.
const NESTED: usize = 8;

/// What a function says of an element of a type by its result.
#[derive(Clone, Copy, Default)]
pub(in crate::predicate_rules) struct Told {
    /// Where it gives the asked result, the element is of the type.
    shown: bool,
    /// Where it does not, the element is not.
    exact: bool,
}

/// A loop over the elements of a path of the value: `for (const e of v.xs)`, or
/// by an index from the first to the last (`for (let i = 0; i < v.length;
/// i++)`).
pub(super) struct Loop {
    pub(super) statement: Node,
    /// The read of the array.
    array: Node,
    /// The flow node that a way out of the loop passes once every element had
    /// its turn: its label, or its condition's that is false.
    pub(super) ended_at: FlowNodeId,
    /// The one past which a turn has its element.
    pub(super) given_at: FlowNodeId,
    /// The label each turn starts at.
    label: FlowNodeId,
    /// Where each turn ends that the next may follow.
    turns: Vec<FlowNodeId>,
    /// The name of the element, or a read of it by the index, and all these.
    element: Node,
    read_as: Rc<FxHashSet<Node>>,
    /// What the body reads of the element, once it is asked, by the type the
    /// array is known to have there.
    members: Option<Box<Members>>,
}

/// How a loop goes by an index: the index, the read of the array that ends it, a
/// read of the element, and all of them.
struct Indexed {
    index: SymbolId,
    array: Node,
    element: Node,
    read_as: Rc<FxHashSet<Node>>,
}

/// A call of `every` or `some` that has told of each element.
struct Tested {
    array: Node,
    callback: Node,
    /// The result that `callback` gave of each element: `true` of `every`.
    kept: bool,
}

impl Rules<'_, '_, '_> {
    /// Those of `statements`, the loops of the body, that go over each element
    /// of a path of the value.
    pub(super) fn loops_over(&mut self, members: &Members, statements: &[Node]) -> Vec<Loop> {
        let ast = self.ast;
        let mut names: FxHashMap<Node, (Node, Node)> = FxHashMap::default();
        let mut indexed: FxHashMap<Node, Indexed> = FxHashMap::default();
        for &statement in statements {
            if statement.kind(ast) == SyntaxKind::ForStatement {
                if let Some(by) = self.indexed_loop(members, statement) {
                    indexed.insert(statement.condition(ast), by);
                }
                continue;
            }
            let array = skip_parentheses(ast, statement.expression(ast));
            let initializer = statement.initializer(ast);
            if !members.paths.contains_key(&array)
                || statement.await_modifier(ast).is_some()
                || initializer.kind(ast) != SyntaxKind::VariableDeclarationList
            {
                continue;
            }
            for declaration in initializer.declarations(ast).nodes(ast).iter() {
                let name = declaration.name(ast);
                if name.kind(ast) == SyntaxKind::Identifier
                    && !self.checker.is_symbol_assigned(declaration.symbol(ast))
                {
                    names.insert(declaration, (statement, name));
                }
            }
        }
        let mut loops = Vec::new();
        if names.is_empty() && indexed.is_empty() {
            return loops;
        }
        let exits = self.exits(members.function);
        let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
        let mut stack: Vec<FlowNodeId> = exits.iter().map(|exit| exit.flow).collect();
        // The flow nodes of the conditions of the loops by an index.
        let mut turned: FxHashMap<Node, FlowNodeId> = FxHashMap::default();
        let mut ended: Vec<(Node, FlowNodeId)> = Vec::new();
        while let Some(at) = stack.pop() {
            if at.is_nil() || !met.insert(at) {
                continue;
            }
            let data = at.get_flow(ast);
            if data.flags.intersects(FlowFlags::ASSIGNMENT)
                && let Some(&(statement, name)) = names.get(&data.node)
                && data.antecedent.is_some()
                && data
                    .antecedent
                    .get_flow(ast)
                    .flags
                    .intersects(FlowFlags::LOOP_LABEL)
            {
                let label = data.antecedent;
                let turns = label.get_flow(ast).antecedents.get(1..);
                loops.push(Loop {
                    statement,
                    array: skip_parentheses(ast, statement.expression(ast)),
                    ended_at: label,
                    given_at: at,
                    label,
                    turns: turns.unwrap_or_default().to_vec(),
                    element: name,
                    read_as: Rc::default(),
                    members: None,
                });
            }
            if data.flags.intersects(FlowFlags::CONDITION) && indexed.contains_key(&data.node) {
                if data.flags.intersects(FlowFlags::TRUE_CONDITION) {
                    turned.insert(data.node, at);
                } else {
                    ended.push((data.node, at));
                }
            }
            stack.extend(self.flows_before(at));
        }
        for (condition, ended_at) in ended {
            let label = ended_at.get_flow(ast).antecedent;
            let Some((by, turns)) = indexed
                .remove(&condition)
                .and_then(|by| self.turns_of(label, by.index).map(|turns| (by, turns)))
            else {
                continue;
            };
            loops.push(Loop {
                statement: condition.parent(ast),
                array: by.array,
                ended_at,
                // (With no way back to a turn, no element is asked about.)
                given_at: turned.get(&condition).copied().unwrap_or(ended_at),
                label,
                turns,
                element: by.element,
                read_as: by.read_as,
                members: None,
            });
        }
        loops
    }

    /// The loop `statement`, where it goes by an index over every element of a
    /// path of the value and reads it (`v[i]`).
    fn indexed_loop(&mut self, members: &Members, statement: Node) -> Option<Indexed> {
        let ast = self.ast;
        let initializer = statement.initializer(ast);
        let condition = statement.condition(ast);
        let step = statement.incrementor(ast);
        if initializer.is_nil()
            || initializer.kind(ast) != SyntaxKind::VariableDeclarationList
            || condition.is_nil()
            || condition.kind(ast) != SyntaxKind::BinaryExpression
            || step.is_nil()
        {
            return None;
        }
        let (index, end) = match condition.operator_token(ast).kind(ast) {
            SyntaxKind::LessThanToken => (condition.left(ast), condition.right(ast)),
            SyntaxKind::GreaterThanToken => (condition.right(ast), condition.left(ast)),
            _ => return None,
        };
        let index = skip_parentheses(ast, index);
        if index.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let index = self.checker.get_resolved_symbol(index);
        // (From the first.)
        let from_first = initializer
            .declarations(ast)
            .nodes(ast)
            .iter()
            .any(|declaration| {
                let from = declaration.initializer(ast);
                declaration.symbol(ast) == index
                    && is_var_let(ast, declaration)
                    && from.is_some()
                    && from.kind(ast) == SyntaxKind::NumericLiteral
                    && from.text(ast) == "0"
            });
        if !from_first || !self.is_step_of_one(step, index) || !self.pay_walk(members.function) {
            return None;
        }
        let array = self.array_of_length(members, end, statement)?;
        let path = Rc::clone(members.paths.get(&array)?);
        // The reads of an element, and that nothing else moves the index.
        let mut read_as = FxHashSet::default();
        let mut element = Node::NIL;
        // (Each part, and whether it is of a turn.)
        let mut stack = vec![(initializer, false), (statement.statement(ast), true)];
        while let Some((node, in_turn)) = stack.pop() {
            if node.kind(ast) == SyntaxKind::Identifier
                && is_assignment_target(ast, node)
                && self.checker.get_resolved_symbol(node) == index
            {
                return None;
            }
            if in_turn
                && node.kind(ast) == SyntaxKind::ElementAccessExpression
                && self.is_name_of(node.argument_expression(ast), index)
                && members
                    .paths
                    .get(&skip_parentheses(ast, node.expression(ast)))
                    .is_some_and(|of| *of == path)
            {
                read_as.insert(node);
                element = node;
            }
            node.for_each_child(ast, |child| {
                stack.push((child, in_turn));
                false
            });
        }
        (element.is_some()).then(|| Indexed {
            index,
            array,
            element,
            read_as: Rc::new(read_as),
        })
    }

    /// Whether `node` is the name of `symbol`.
    fn is_name_of(&mut self, node: Node, symbol: SymbolId) -> bool {
        let node = skip_parentheses(self.ast, node);
        node.kind(self.ast) == SyntaxKind::Identifier
            && self.checker.get_resolved_symbol(node) == symbol
    }

    /// Whether `step` adds one to the name of `index`.
    fn is_step_of_one(&mut self, step: Node, index: SymbolId) -> bool {
        let ast = self.ast;
        match step.kind(ast) {
            SyntaxKind::PostfixUnaryExpression | SyntaxKind::PrefixUnaryExpression => {
                step.operator(ast) == SyntaxKind::PlusPlusToken
                    && self.is_name_of(step.operand(ast), index)
            }
            SyntaxKind::BinaryExpression => {
                let by = skip_parentheses(ast, step.right(ast));
                step.operator_token(ast).kind(ast) == SyntaxKind::PlusEqualsToken
                    && by.kind(ast) == SyntaxKind::NumericLiteral
                    && by.text(ast) == "1"
                    && self.is_name_of(step.left(ast), index)
            }
            _ => false,
        }
    }

    /// The array of which `end` is the length, as the loop `statement` starts:
    /// `v.length`, or a name that is only given it, past which no element is
    /// moved.
    fn array_of_length(&mut self, members: &Members, end: Node, statement: Node) -> Option<Node> {
        let ast = self.ast;
        let mut end = skip_parentheses(ast, end);
        if end.kind(ast) == SyntaxKind::Identifier {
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
        if end.kind(ast) != SyntaxKind::PropertyAccessExpression
            || end.name(ast).text(ast) != "length"
        {
            return None;
        }
        let array = skip_parentheses(ast, end.expression(ast));
        members.paths.contains_key(&array).then_some(array)
    }

    /// Whether the body writes nothing the type names between `declaration` and
    /// the first turn of the loop `statement`, by their places.
    fn is_unwritten_since(&self, members: &Members, declaration: Node, statement: Node) -> bool {
        let ast = self.ast;
        let header = statement.initializer(ast);
        members.undone.undoes_nothing()
            || !members.undone.is_stale(declaration, Level::Touches)
            // (What a turn writes is asked of the turns.)
            || is_node_descendant_of(ast, declaration, header)
                && !members
                    .undone
                    .writes_between(ast, declaration.pos(ast), header.end(ast))
    }

    /// Where the turns of the loop at `label` end, each where the index `index`
    /// goes on; `None` where another way leads there.
    fn turns_of(&mut self, label: FlowNodeId, index: SymbolId) -> Option<Vec<FlowNodeId>> {
        let ast = self.ast;
        let data = label.get_flow(ast);
        if !data.flags.intersects(FlowFlags::LOOP_LABEL) {
            return None;
        }
        let mut turns = Vec::new();
        for step in data.antecedents.get(1..).unwrap_or_default() {
            let step = step.get_flow(ast);
            if !step.flags.intersects(FlowFlags::ASSIGNMENT) || !self.is_name_of(step.node, index) {
                return None;
            }
            turns.push(step.antecedent);
        }
        Some(turns)
    }

    /// Whether the value asked about, of each of the types `held`, is an
    /// array of one of the types `targets` by a test of each element.
    pub(super) fn is_shown_by_elements(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        held: &[TypeId],
        targets: &[TypeId],
    ) -> bool {
        if !held.iter().any(|&held| self.is_array(held)) {
            return false;
        }
        for &target in targets {
            if !self.checker.is_array_or_tuple_type(target) || self.checker.is_tuple_type(target) {
                continue;
            }
            let Some(element) = self.element_of(target) else {
                continue;
            };
            let asks = std::mem::replace(&mut members.asks_loops, true);
            let is_shown = asked.places().any(|flow| {
                self.every_way(members, flow, &mut |rules, members, at, tested, outcome| {
                    if let Some(index) = members
                        .loops
                        .iter()
                        .position(|over| over.ended_at == at && over.statement == tested)
                    {
                        let array = members.loops.get(index).map(|over| over.array);
                        return array
                            .and_then(|array| members.path(array))
                            .is_some_and(|of| **of == *asked.path)
                            && rules.loop_shows(members, index, element);
                    }
                    rules
                        .element_tests(members, tested, outcome)
                        .into_iter()
                        .any(|test| {
                            members
                                .path(test.array)
                                .is_some_and(|of| **of == *asked.path)
                                && rules.callback_tells(members, &test, element).shown
                        })
                })
            });
            members.asks_loops = asks;
            if is_shown {
                return true;
            }
        }
        false
    }

    /// Whether no value of the type `ty` gives the test `tested` of an
    /// element the outcome it has at `at`.
    pub(super) fn elements_refute(
        &mut self,
        members: &mut Members,
        at: FlowNodeId,
        (tested, outcome): (Node, Option<bool>),
        ty: TypeId,
    ) -> bool {
        // (A call of `every` that is `false` has the other outcome.)
        if let Some(test) = self.element_test(tested, outcome.map(|outcome| !outcome)) {
            let element = self
                .left_at(members, test.array, at, ty)
                .and_then(|array| self.element_of(array));
            return element
                .is_some_and(|element| self.callback_tells(members, &test, element).exact);
        }
        let ast = self.ast;
        let within = members.loops.iter().position(|over| {
            over.statement.pos(ast) <= tested.pos(ast)
                && tested.end(ast) <= over.statement.end(ast)
                && over.statement != tested
        });
        let Some(index) = within else {
            return false;
        };
        let Some((array, given_at)) = members
            .loops
            .get(index)
            .map(|over| (over.array, over.given_at))
        else {
            return false;
        };
        // (Nothing is written between the element's turn and its test.)
        if !self.is_unwritten_between(members, &[at], given_at, members.floor) {
            return false;
        }
        let before = get_flow_node_of_node(ast, array);
        let Some(element) = self
            .left_at(members, array, before, ty)
            .and_then(|array| self.element_of(array))
        else {
            return false;
        };
        self.of_element(members, index, |rules, inner| {
            rules.refutes(inner, at, (tested, outcome), element)
        })
        .unwrap_or(false)
    }

    /// The calls of `every` and `some` that tell of every element where
    /// `tested` has the outcome `outcome`: itself, those of the condition its
    /// name holds, and those of each operand that has an outcome then.
    fn element_tests(
        &mut self,
        members: &mut Members,
        tested: Node,
        outcome: Option<bool>,
    ) -> Vec<Tested> {
        let ast = self.ast;
        let mut tests = Vec::new();
        let mut stack = vec![(tested, outcome)];
        while let Some((within, outcome)) = stack.pop() {
            let (at, outcome) = past_negations(ast, within, outcome);
            // (The test itself is a step of the walk that met it.)
            if within != tested && !members.take() {
                break;
            }
            match at.kind(ast) {
                SyntaxKind::Identifier => {
                    stack.extend(self.tested_by(members, at).map(|at| (at, outcome)));
                }
                SyntaxKind::BinaryExpression => {
                    let every = match at.operator_token(ast).kind(ast) {
                        SyntaxKind::AmpersandAmpersandToken => Some(true),
                        SyntaxKind::BarBarToken => Some(false),
                        _ => continue,
                    };
                    if outcome == every {
                        stack.extend([(at.left(ast), outcome), (at.right(ast), outcome)]);
                    }
                }
                _ => tests.extend(self.element_test(at, outcome)),
            }
        }
        tests
    }

    /// The call of `every` or `some` that the test `tested` of the outcome
    /// `outcome` is, where it tells of every element of its array.
    fn element_test(&mut self, tested: Node, outcome: Option<bool>) -> Option<Tested> {
        let ast = self.ast;
        let (call, outcome) = past_negations(ast, tested, outcome);
        if call.kind(ast) != SyntaxKind::CallExpression {
            return None;
        }
        let callee = skip_parentheses(ast, call.expression(ast));
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return None;
        }
        let kept = match callee.name(ast).text(ast) {
            "every" => true,
            "some" => false,
            _ => return None,
        };
        let callback = skip_parentheses(ast, call.arguments(ast).iter().next()?);
        if outcome != Some(kept)
            || !matches!(
                callback.kind(ast),
                SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
            )
            || !get_function_flags(ast, callback).is_empty()
            || !self.is_builtin_member(callee)
        {
            return None;
        }
        Some(Tested {
            array: skip_parentheses(ast, callee.expression(ast)),
            callback,
            kept,
        })
    }

    /// What the function of `test` says of an element by its result: whether
    /// it is of the type `element`.
    fn callback_tells(&mut self, members: &mut Members, test: &Tested, element: TypeId) -> Told {
        let ast = self.ast;
        let Ok(mut subject) = self.parameter_of(test.callback, 0) else {
            return Told::default();
        };
        subject.declared = self.element_at(members, test.array);
        let key = (test.callback, subject.declared, element, test.kept);
        if let Some(&known) = self.callbacks.get(&key) {
            return known;
        }
        if self.nested >= NESTED || !self.pay_walk(test.callback) {
            return Told::default();
        }
        self.nested = self.nested.saturating_add(1);
        subject.read_as = Rc::new(self.elements_read(members, test));
        let returns = self.guard_returns(test.callback, &subject, element, test.kept);
        self.nested = self.nested.saturating_sub(1);
        let told = returns.map_or(Told::default(), |returns| Told {
            shown: returns.wide.is_empty(),
            exact: returns.missed.is_empty(),
        });
        self.callbacks.insert(key, told);
        told
    }

    /// The reads, in the function of `test`, of the element that it is given, by
    /// the index that it is given too (`v.every((_, i) => typeof v[i] ===
    /// "string")`).
    fn elements_read(&mut self, members: &Members, test: &Tested) -> FxHashSet<Node> {
        let ast = self.ast;
        let mut read = FxHashSet::default();
        let Some(index) = test.callback.parameters(ast).iter().nth(1) else {
            return read;
        };
        let symbol = index.symbol(ast);
        let Some(path) = members.paths.get(&test.array) else {
            return read;
        };
        if index.name(ast).kind(ast) != SyntaxKind::Identifier
            || index.initializer(ast).is_some()
            || index.dot_dot_dot_token(ast).is_some()
            || self.checker.is_symbol_assigned(symbol)
        {
            return read;
        }
        let root = self.root_of(test.array, &members.names);
        let mut stack = vec![test.callback.body(ast)];
        while let Some(node) = stack.pop() {
            if is_function_like(ast, node) {
                continue;
            }
            if node.kind(ast) == SyntaxKind::ElementAccessExpression
                && self.is_name_of(node.argument_expression(ast), symbol)
            {
                let array = skip_parentheses(ast, node.expression(ast));
                if root != SymbolId::NIL
                    && self
                        .path_of(array, false, &members.names, false)
                        .is_some_and(|of| of == *path)
                    && self.root_of(array, &members.names) == root
                {
                    read.insert(node);
                }
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        read
    }

    /// Whether the loop `index` of `members`, once it has ended, has shown each
    /// element to be of the type `element`.
    fn loop_shows(&mut self, members: &mut Members, index: usize, element: TypeId) -> bool {
        let Some((label, turns)) = members
            .loops
            .get(index)
            .map(|over| (over.label, over.turns.clone()))
        else {
            return false;
        };
        // (Nor does any move an element, which a later turn then misses.)
        if !self.is_unwritten_between(members, &turns, label, Level::Touches) {
            return false;
        }
        let each = self.supposed_each_turn(members, label, &turns);
        let held = std::mem::replace(&mut members.supposed, each);
        let is_shown = self.of_element(members, index, |rules, inner| {
            turns.iter().find_map(|&turn| {
                let unshown = rules.shown(inner, turn, None, element).err()?;
                Some(unshown)
            })
        });
        members.supposed = held;
        match is_shown {
            Some(None) => true,
            Some(Some(unshown)) => {
                // (What a repair names: the first element's member left open.)
                if members.unshown_element.is_none() {
                    members.unshown_element = unshown;
                }
                false
            }
            None => false,
        }
    }

    /// Whether nothing on the ways back from `from` to `to` writes what goes
    /// so far as `floor` against the type.
    fn is_unwritten_between(
        &mut self,
        members: &mut Members,
        from: &[FlowNodeId],
        to: FlowNodeId,
        floor: Level,
    ) -> bool {
        if members.undone.undoes_nothing() {
            return true;
        }
        let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
        let mut stack = from.to_vec();
        while let Some(at) = stack.pop() {
            if at.is_nil() || at == to || !met.insert(at) {
                continue;
            }
            if !members.take() || members.undone.cuts(at, floor) {
                return false;
            }
            // (The proof's own nodes are none of the body's.)
            match members.conditions.get(&at) {
                Some(&(before, ..)) => stack.push(before),
                None => stack.extend(self.flows_before(at)),
            }
        }
        true
    }

    /// What `ask` tells of the element the loop `index` of `members` names, by
    /// what its body reads of it.
    fn of_element<T>(
        &mut self,
        members: &mut Members,
        index: usize,
        ask: impl FnOnce(&mut Self, &mut Members) -> T,
    ) -> Option<T> {
        let ast = self.ast;
        let over = members.loops.get_mut(index)?;
        let known = over.members.take();
        let (element, read_as) = (over.element, Rc::clone(&over.read_as));
        let (given_at, array) = (over.given_at, over.array);
        let mut inner = match known {
            Some(inner) => inner,
            // (What the whole body reads is read for each loop.)
            None if !self.pay_walk(members.function) => return None,
            None => {
                let is_indexed = !read_as.is_empty();
                let subject = Subject {
                    name: if is_indexed {
                        crate::quoting::quoted_source(ast, self.root, element)
                    } else {
                        element.text(ast).to_string()
                    },
                    reference: Some(element),
                    read_as,
                    declared: self.element_at(members, array),
                };
                let undone = std::mem::take(&mut members.undone);
                let mut inner =
                    self.members_of(members.function, &subject, undone, &members.everies);
                members.undone = std::mem::take(&mut inner.undone);
                inner.given_at = Some(given_at);
                inner.turn = is_indexed.then_some(given_at);
                Box::new(inner)
            }
        };
        // (The nodes made of the tests on the way are asked about in both.)
        std::mem::swap(&mut inner.undone, &mut members.undone);
        std::mem::swap(&mut inner.conditions, &mut members.conditions);
        inner.steps = members.steps;
        inner.aside = members.aside;
        inner.is_aside = members.is_aside;
        inner.floor = members.floor;
        inner.supposed.clone_from(&members.supposed);
        inner.suppositions = members.suppositions;
        let told = ask(self, &mut inner);
        members.steps = inner.steps;
        members.aside = inner.aside;
        members.suppositions = inner.suppositions;
        std::mem::swap(&mut inner.undone, &mut members.undone);
        std::mem::swap(&mut inner.conditions, &mut members.conditions);
        if let Some(over) = members.loops.get_mut(index) {
            over.members = Some(inner);
        }
        Some(told)
    }

    /// The type of the elements of `array`, a read of a path of the value, as
    /// the tests before it show it: `unknown` where they show no array.
    fn element_at(&mut self, members: &mut Members, array: Node) -> TypeId {
        let flow = get_flow_node_of_node(self.ast, array);
        self.held_at(members, array, flow)
            .and_then(|held| self.element_of(held))
            .unwrap_or(self.checker.unknown_type)
    }

    /// The type of the elements of `ty`, if every value of it is an array.
    fn element_of(&mut self, ty: TypeId) -> Option<TypeId> {
        if !self.is_array(ty) {
            return None;
        }
        let unknown = self.checker.unknown_type;
        let mut elements = Vec::new();
        for part in self.parts_of(ty, TypeFlags::UNION) {
            // (Of several, `readonly string[] & any[]`, one that says
            // something of an element.)
            let mut said = unknown;
            for part in self.parts_of(part, TypeFlags::INTERSECTION) {
                if said != unknown || !self.checker.is_array_or_tuple_type(part) {
                    continue;
                }
                let of = self.checker.type_arguments_of(part).to_vec();
                let of = self.checker.get_union_type(&of);
                if !self.checker.ty(of).flags.intersects(TypeFlags::ANY) {
                    said = of;
                }
            }
            elements.push(said);
        }
        Some(self.checker.get_union_type(&elements))
    }
}
