//! The elements of an array that a guard's body tests one by one (PRF-110,
//! D-1270), where TypeScript narrows no array by it: a function written for
//! `every` or `some` that is no guard (`!v.some((e) => typeof e !==
//! "string")`), and a loop over all of them (`for (const e of v) { if (typeof
//! e !== "string") return false; }`, `for (let i = 0; i < v.length; i++)`).
//!
//! So does what a `filter` by such a function left (`v.filter((e) => typeof e
//! !== "string").length === 0`), the function of a `forEach` that gives a name
//! its outcome (`assigned`), and an array with no element (`v.length === 0`).
//!
//! An element is a value of its own: the function's parameter, asked about as
//! the parameter of a guard is ([`Rules::guard_returns`]), and the loop's
//! name, or its read by the index (`v[i]`), at each end of the loop's body. A
//! loop shows its array where it has ended and nothing in it writes what it
//! showed: a way out by a `break` or a `return` passes no such end.
//!
//! An object's own members are tested so too, for an index signature (row
//! `index-signature-by-values`, O-506; PRF-112): what `Object.values`,
//! `Object.entries` or `Object.keys` gives of the object is the list, and an
//! element is the member's value, a pair of its key and its value, or its key,
//! by which the value is read (`v[k]`; [`By`]); so is a name of a
//! `for (const k in v)`.
//!
//! What it does not own: that the array is one, by a test and no cast, and
//! what is written past the test (`members`, `writes`); what an expression goes
//! over (`lists`); how a loop goes by an index (`indexed`).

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

use super::assigned::{Flag, Tally, counted, filter_of, is_method, past_marks};
use super::indexed::{Indexed, Turning};
use super::lists::{By, Over, past_casts, second_assigned};
use super::pairs::uses_of;
use super::{Asked, Members, Shared, Unshown, past_negations};
use crate::ast::{
    Ast, get_containing_function, get_function_flags, is_assignment_target, is_function_like,
    is_node_descendant_of, is_optional_chain, skip_parentheses,
};
use crate::predicate_rules::writes::{Level, Writes};
use crate::predicate_rules::{Rules, Subject};
use crate::prelude::{
    FlowFlags, FlowNodeId, Node, SignatureKind, SymbolId, SyntaxKind, TypeFlags, TypeId,
    TypePredicateId, TypePredicateKind, get_flow_node_of_node,
};

/// The functions given to calls, one within another, that a proof follows.
const NESTED: usize = 8;

/// What a function says of an element of a type by its result.
#[derive(Clone, Default)]
pub(in crate::predicate_rules) struct Told {
    /// Where it gives the asked result, the element is of the type.
    shown: bool,
    /// Where it does not, the element is not.
    exact: bool,
    /// The member of it that is left open where it is not shown.
    unshown: Option<Rc<Unshown>>,
}

/// A loop over the elements of a path of the value: `for (const e of v.xs)`, or
/// by an index from the first to the last (`for (let i = 0; i < v.length;
/// i++)`); or over an object's own members (`for (const e of
/// Object.values(v))`).
pub(super) struct Loop {
    pub(super) statement: Node,
    /// The read of the array or object, and what is gone over of it.
    pub(super) over: Over,
    /// The flow node that a way out of the loop passes once every element had
    /// its turn: its label, or its condition's that is false.
    pub(super) ended_at: FlowNodeId,
    /// The one past which a turn has its element.
    pub(super) given_at: FlowNodeId,
    /// The label each turn starts at.
    pub(super) label: FlowNodeId,
    /// Where each turn ends that the next may follow.
    pub(super) turns: Vec<FlowNodeId>,
    /// What the condition asks besides, before what ends the loop and after it:
    /// true where the next turn starts, and the first where the loop ends too.
    pub(super) asked_first: Vec<Node>,
    pub(super) asked_last: Vec<Node>,
    /// The name of what is read by it (`v[k]`), where the names are gone over.
    pub(super) key: Option<SymbolId>,
    /// The name of the element, or a read of it by the index, and all these.
    pub(super) element: Node,
    pub(super) read_as: Rc<FxHashSet<Node>>,
    /// What the body reads of the element, once it is asked, by the type the
    /// array is known to have there.
    pub(super) members: Option<Box<Members>>,
}

/// The name that a loop gives each element, once it is found in the flow.
struct Named {
    statement: Node,
    over: Over,
    key: Option<SymbolId>,
    element: Node,
    read_as: Rc<FxHashSet<Node>>,
}

/// What has told of each element of an array, or of each member of an object.
struct Tested {
    over: Over,
    /// The function that was given each; none where there is no element.
    callback: Option<Node>,
    /// The result that `callback` gave of each element (`true` of `every`), or
    /// the outcome it left `flag`.
    kept: bool,
    /// The name that a `forEach`'s gives an outcome.
    flag: Option<Flag>,
}

/// Whether `node` is a function where it is written.
fn is_function_written(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
    )
}

impl Rules<'_, '_, '_> {
    /// Those of `statements`, the loops of the body, that go over each element
    /// of a path of the value.
    pub(super) fn loops_over(&mut self, members: &Members, statements: &[Node]) -> Vec<Loop> {
        let ast = self.ast;
        // The name of each loop's element by the node that declares it.
        let mut names: FxHashMap<Node, Named> = FxHashMap::default();
        let mut indexed: FxHashMap<Node, (Indexed, Turning)> = FxHashMap::default();
        for &statement in statements {
            if !matches!(
                statement.kind(ast),
                SyntaxKind::ForOfStatement | SyntaxKind::ForInStatement
            ) {
                if let Some(by) = self.indexed_loop(members, statement) {
                    indexed.insert(statement, (by, Turning::default()));
                }
                continue;
            }
            let (over, declared) = self.element_declared(members, statement);
            if !members.paths.contains_key(&over.read) {
                continue;
            }
            names.extend(self.given_name(members, statement, over));
            for declaration in declared {
                if let Some((declaration, named)) =
                    self.named_by(members, statement, over, declaration)
                {
                    names.insert(declaration, named);
                }
            }
        }
        let mut loops = Vec::new();
        if names.is_empty() && indexed.is_empty() {
            return loops;
        }
        let ends: FxHashMap<Node, Node> = indexed
            .iter()
            .map(|(&statement, (by, _))| (by.operand, statement))
            .collect();
        let exits = self.exits(members.function, members.subject.flag);
        let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
        let mut stack: Vec<FlowNodeId> = exits.iter().map(|exit| exit.flow).collect();
        while let Some(at) = stack.pop() {
            if at.is_nil() || !met.insert(at) {
                continue;
            }
            let data = at.get_flow(ast);
            if data.flags.intersects(FlowFlags::ASSIGNMENT)
                && let Some(named) = names.get(&data.node)
                && let Some(label) = self.label_before(at, named.statement)
            {
                let turns = label.get_flow(ast).antecedents.get(1..);
                loops.push(Loop {
                    statement: named.statement,
                    over: named.over,
                    ended_at: label,
                    given_at: at,
                    label,
                    turns: turns.unwrap_or_default().to_vec(),
                    asked_first: Vec::new(),
                    asked_last: Vec::new(),
                    key: named.key,
                    element: named.element,
                    read_as: Rc::clone(&named.read_as),
                    members: None,
                });
            }
            if data.flags.intersects(FlowFlags::LOOP_LABEL)
                && let Some((_, turning)) = indexed.get_mut(&data.node)
            {
                turning.label = Some(at);
            }
            if data.flags.intersects(FlowFlags::CONDITION)
                && !data.flags.intersects(FlowFlags::SUBMILLI_LEFT_WAY)
                && let Some(statement) = ends.get(&skip_parentheses(ast, data.node))
                && let Some((_, turning)) = indexed.get_mut(statement)
            {
                if data.flags.intersects(FlowFlags::TRUE_CONDITION) {
                    turning.given_at = Some(at);
                } else {
                    turning.ended_at = Some(at);
                }
            }
            stack.extend(self.flows_before(at));
        }
        if indexed.is_empty() {
            return loops;
        }
        let uses = self.uses_in(members.function);
        // (In the order of the text, as each is asked about.)
        for statement in statements {
            if let Some((by, turning)) = indexed.remove(statement) {
                loops.extend(self.loop_by(members, &uses, by, turning));
            }
        }
        loops
    }

    /// How the loop `statement` over `over` names each element by
    /// `declaration`, with the declaration that its flow assigns.
    fn named_by(
        &mut self,
        members: &Members,
        statement: Node,
        over: Over,
        declaration: Node,
    ) -> Option<(Node, Named)> {
        let ast = self.ast;
        let (declaration, by) = self.value_named(declaration, over.by)?;
        let name = declaration.name(ast);
        let symbol = declaration.symbol(ast);
        if self.checker.is_symbol_assigned(symbol) {
            return None;
        }
        if by == By::Entry && !self.is_pair_read_alone(name, statement.statement(ast)) {
            return None;
        }
        let (mut element, mut read_as) = (name, FxHashSet::default());
        if by == By::Key {
            read_as = self.reads_by(members, over.read, symbol, statement.statement(ast));
            element = read_as.iter().copied().min()?;
        }
        let named = Named {
            statement,
            over: Over { by, ..over },
            key: (by == By::Key).then_some(symbol),
            element,
            read_as: Rc::new(read_as),
        };
        Some((declaration, named))
    }

    /// How the loop `statement` over `over` names each element by a variable that
    /// is declared before it (`for (x of v)`, `for ([k, x] of Object.entries(v))`),
    /// which nothing else in the loop assigns, and no function within the body; with
    /// the node that its flow assigns. (What the name is before a turn and past the last is no matter:
    /// it is asked about within one.)
    fn given_name(
        &mut self,
        members: &Members,
        statement: Node,
        over: Over,
    ) -> Option<(Node, Named)> {
        let ast = self.ast;
        let target = statement.initializer(ast);
        let name = past_marks(ast, target);
        let is_pair = name.kind(ast) == SyntaxKind::ArrayLiteralExpression;
        let (target, name, by) = if is_pair {
            let value = second_assigned(ast, name)?;
            let by = if over.by == By::Entry {
                By::EntryValue
            } else {
                let pairs = self.gone_over(members, statement.expression(ast));
                self.array_of_entries(pairs).map(|_| By::Element)?
            };
            (value, value, by)
        } else {
            (target, name, over.by)
        };
        let over = Over { by, ..over };
        if name.kind(ast) != SyntaxKind::Identifier
            || over.by == By::Entry && !self.is_pair_read_alone(name, statement.statement(ast))
            || !self.pay_walk(members.function)
        {
            return None;
        }
        let symbol = self.checker.get_resolved_symbol(name);
        let declarations = self.checker.sym(symbol).declarations.clone();
        let is_of_body = !declarations.is_empty()
            && declarations.iter().all(|&declaration| {
                get_containing_function(ast, declaration) == members.function
                    && !is_node_descendant_of(ast, declaration, statement)
            });
        if !is_of_body {
            return None;
        }
        let mut read_as = FxHashSet::default();
        for found in uses_of(ast, members.function.body(ast), name.text(ast)) {
            let is_within = get_containing_function(ast, found) != members.function;
            if is_assignment_target(ast, found) {
                let is_apart = !is_within && !is_node_descendant_of(ast, found, statement);
                if found != name && !is_apart && self.is_name_of(found, symbol) {
                    return None;
                }
            } else if !is_within
                && is_node_descendant_of(ast, found, statement.statement(ast))
                && self.is_name_of(found, symbol)
            {
                read_as.insert(found);
            }
        }
        if over.by == By::Key {
            read_as = self.reads_by(members, over.read, symbol, statement.statement(ast));
        }
        let named = Named {
            statement,
            over,
            key: (over.by == By::Key).then_some(symbol),
            element: read_as.iter().copied().min()?,
            read_as: Rc::new(read_as),
        };
        Some((target, named))
    }

    /// The declaration, `declaration` or the second of the pattern `[key,
    /// value]` that it is of an entry, that names what is asked about of each of
    /// what is gone over by `by`, and by what then.
    pub(super) fn value_named(&self, declaration: Node, by: By) -> Option<(Node, By)> {
        let ast = self.ast;
        let name = declaration.name(ast);
        match name.kind(ast) {
            SyntaxKind::Identifier => Some((declaration, by)),
            SyntaxKind::ArrayBindingPattern if by == By::Entry => {
                let value = name.elements(ast).iter().nth(1)?;
                (value.kind(ast) == SyntaxKind::BindingElement
                    && value.name(ast).is_some()
                    && value.name(ast).kind(ast) == SyntaxKind::Identifier
                    && value.initializer(ast).is_nil()
                    && value.dot_dot_dot_token(ast).is_nil())
                .then_some((value, By::EntryValue))
            }
            _ => None,
        }
    }

    /// What the `for (… of …)` or `for (… in …)` `statement` goes over, with the
    /// declarations by one of which its element may be named: `const e of v`, or
    /// the second of the pairs of `v.entries()`.
    fn element_declared(&mut self, members: &Members, statement: Node) -> (Over, Vec<Node>) {
        let ast = self.ast;
        let mut over = self.gone_over(members, statement.expression(ast));
        if statement.kind(ast) == SyntaxKind::ForInStatement {
            // (Every name of the object's own, and of what it inherits.)
            over = Over {
                read: past_casts(ast, statement.expression(ast)),
                by: By::Key,
                named: None,
            };
        }
        let initializer = statement.initializer(ast);
        if statement.await_modifier(ast).is_some() {
            return (over, Vec::new());
        }
        let is_list = initializer.kind(ast) == SyntaxKind::VariableDeclarationList;
        let declared: Vec<Node> = if is_list {
            initializer.declarations(ast).nodes(ast).to_vec()
        } else {
            Vec::new()
        };
        // (A name of a pair as a whole is no element's.)
        let is_named =
            is_list || past_marks(ast, initializer).kind(ast) == SyntaxKind::ArrayLiteralExpression;
        let Some(array) = self.array_of_entries(over).filter(|_| is_named) else {
            return (over, declared);
        };
        let over = Over {
            read: array,
            ..over
        };
        let mut second = Vec::new();
        for declaration in declared {
            let pair = declaration.name(ast);
            if pair.kind(ast) != SyntaxKind::ArrayBindingPattern {
                continue;
            }
            // (With no default, nothing is run between the turn's start and it.)
            let is_plain = pair.elements(ast).iter().all(|part| {
                part.kind(ast) == SyntaxKind::OmittedExpression
                    || part.initializer(ast).is_nil()
                        && part.dot_dot_dot_token(ast).is_nil()
                        && (part.name(ast).is_nil()
                            || part.name(ast).kind(ast) == SyntaxKind::Identifier)
            });
            second.extend(
                pair.elements(ast)
                    .iter()
                    .nth(1)
                    .filter(|element| is_plain && element.kind(ast) == SyntaxKind::BindingElement)
                    .filter(|element| element.name(ast).is_some()),
            );
        }
        (over, second)
    }

    /// The array whose elements the loop over `over` has beside their indices
    /// (`v.entries()`).
    fn array_of_entries(&mut self, over: Over) -> Option<Node> {
        let ast = self.ast;
        let call = over.read;
        if over.by != By::Element || call.kind(ast) != SyntaxKind::CallExpression {
            return None;
        }
        let callee = skip_parentheses(ast, call.expression(ast));
        (callee.kind(ast) == SyntaxKind::PropertyAccessExpression
            && callee.name(ast).text(ast) == "entries"
            && !is_optional_chain(ast, call)
            && self.is_builtin_member(callee))
        .then(|| past_casts(ast, callee.expression(ast)))
    }

    /// The label of the loop `statement`, where the flow node `at`, which gives
    /// its element's name a value, is past that of no more than the names
    /// declared with it.
    fn label_before(&self, at: FlowNodeId, statement: Node) -> Option<FlowNodeId> {
        let ast = self.ast;
        let declared = statement.initializer(ast);
        let mut before = at.get_flow(ast).antecedent;
        // (Of a pair, one name is before it.)
        for _ in 0..2 {
            if before.is_nil() {
                return None;
            }
            let data = before.get_flow(ast);
            if data.flags.intersects(FlowFlags::LOOP_LABEL) {
                return Some(before);
            }
            if !data.flags.intersects(FlowFlags::ASSIGNMENT)
                || !is_node_descendant_of(ast, data.node, declared)
            {
                return None;
            }
            before = data.antecedent;
        }
        None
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
            if self.is_each_shown(members, asked, element, false) {
                return true;
            }
        }
        false
    }

    /// Whether each own enumerable member of the value asked about, an object,
    /// is of the type `value` by a test of each, which counts as each of an
    /// index signature's (row `index-signature-by-values`, O-506).
    pub(super) fn is_shown_by_values(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        value: TypeId,
    ) -> bool {
        self.is_each_shown(members, asked, value, true)
    }

    /// Whether each way to a place asked about passes a test that shows each
    /// element of the value asked about, or, `of_object`, each own member, to
    /// be of the type `element`.
    fn is_each_shown(
        &mut self,
        members: &mut Members,
        asked: Asked<'_>,
        element: TypeId,
        of_object: bool,
    ) -> bool {
        let asks = std::mem::replace(&mut members.asks_loops, true);
        let is_shown = asked.places().any(|flow| {
            self.every_way(members, flow, &mut |rules, members, at, tested, outcome| {
                let is_asked = |members: &Members, over: Over| {
                    (over.by != By::Element) == of_object
                        && members.is_told_now(over)
                        && members
                            .path(over.read)
                            .is_some_and(|of| **of == *asked.path)
                };
                if let Some(index) = members
                    .loops
                    .iter()
                    .position(|over| over.ended_at == at && over.statement == tested)
                {
                    let over = members.loops.get(index).map(|over| over.over);
                    return over.is_some_and(|over| {
                        is_asked(members, over) && {
                            let element = rules.each_wanted(over.by, element);
                            rules.loop_shows(members, index, element)
                        }
                    });
                }
                rules
                    .element_tests(members, tested, outcome)
                    .into_iter()
                    .any(|test| {
                        is_asked(members, test.over) && {
                            let element = rules.each_wanted(test.over.by, element);
                            test.callback.is_none() || {
                                let told = rules.callback_tells(members, &test, element);
                                members.note_unshown(told.unshown.as_deref().cloned());
                                told.shown
                            }
                        }
                    })
            })
        });
        members.asks_loops = asks;
        is_shown
    }

    /// What each of what is gone over by `by` is of, where the element or
    /// member is of the type `value`.
    fn each_wanted(&mut self, by: By, value: TypeId) -> TypeId {
        if by == By::Entry {
            let key = self.checker.string_type;
            return self.checker.create_tuple_type(&[key, value]);
        }
        value
    }

    /// The type of each of what is gone over by `by` of a value of the type
    /// `ty`; none where it is no array and its elements are asked.
    fn each_of(&mut self, by: By, ty: TypeId) -> Option<TypeId> {
        if by == By::Element {
            return self.element_of(ty);
        }
        let value = self.value_of(ty);
        Some(self.each_wanted(by, value))
    }

    /// The type of the own members of a value of the type `ty`: its `string`
    /// index signature's, else `unknown`, as it may have one its type does not
    /// name.
    fn value_of(&mut self, ty: TypeId) -> TypeId {
        let string = self.checker.string_type;
        let mut values = Vec::new();
        for part in self.parts_of(ty, TypeFlags::UNION) {
            let infos = self.checker.get_index_infos_of_type(part);
            let value = infos.iter().find_map(|&info| {
                let info = self.checker.index_info(info);
                (info.key_type == string).then_some(info.value_type)
            });
            values.push(value.unwrap_or(self.checker.unknown_type));
        }
        if values.is_empty() {
            return self.checker.unknown_type;
        }
        self.checker.get_union_type(&values)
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
        // (A call of `every` that is `false` has the other outcome. One of an
        // element, `row.every(…)`, is a test of that.)
        if let Some(test) = self.element_test(members, tested, outcome.map(|outcome| !outcome))
            && members.paths.contains_key(&test.over.read)
            && members.is_told_now(test.over)
        {
            let element = self
                .left_at(members, test.over.read, at, ty)
                .and_then(|of| self.each_of(test.over.by, of));
            return element
                .is_some_and(|element| self.callback_tells(members, &test, element).exact);
        }
        let ast = self.ast;
        let within: Vec<(usize, Over, FlowNodeId)> = members
            .loops
            .iter()
            .enumerate()
            .filter(|(_, over)| {
                over.statement.pos(ast) <= tested.pos(ast)
                    && tested.end(ast) <= over.statement.end(ast)
                    && over.statement != tested
                    && members.is_told_now(over.over)
            })
            .map(|(index, over)| (index, over.over, over.given_at))
            .collect();
        within.into_iter().any(|(index, over, given_at)| {
            // (Nothing is written between the element's turn and its test.)
            if !self.is_unwritten_between(members, &[at], given_at, members.floor) {
                return false;
            }
            let before = get_flow_node_of_node(ast, over.read);
            let Some(element) = self
                .left_at(members, over.read, before, ty)
                .and_then(|of| self.each_of(over.by, of))
            else {
                return false;
            };
            self.of_element(members, index, |rules, inner| {
                rules.refutes(inner, at, (tested, outcome), element)
            })
            .unwrap_or(false)
        })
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
                SyntaxKind::Identifier => match self.element_test(members, at, outcome) {
                    Some(test) => tests.push(test),
                    None => stack.extend(self.tested_by(members, at).map(|at| (at, outcome))),
                },
                SyntaxKind::BinaryExpression => {
                    let every = match at.operator_token(ast).kind(ast) {
                        SyntaxKind::AmpersandAmpersandToken => Some(true),
                        SyntaxKind::BarBarToken => Some(false),
                        _ => {
                            tests.extend(self.element_test(members, at, outcome));
                            continue;
                        }
                    };
                    if outcome == every {
                        stack.extend([(at.left(ast), outcome), (at.right(ast), outcome)]);
                    }
                }
                _ => tests.extend(self.element_test(members, at, outcome)),
            }
        }
        tests
    }

    /// What tells of every element of an array where the test `tested` has the
    /// outcome `outcome`: a call of `every` or `some`, what a `filter` left, or
    /// the length of the array itself; or a `forEach` that `tested` stands for
    /// ([`Assigned::turned_by`](super::assigned::Assigned::turned_by)).
    fn element_test(
        &mut self,
        members: &mut Members,
        tested: Node,
        outcome: Option<bool>,
    ) -> Option<Tested> {
        let ast = self.ast;
        let (tested, outcome) = past_negations(ast, tested, outcome);
        let outcome = outcome?;
        let (call, method, kept, flag) = match tested.kind(ast) {
            SyntaxKind::Identifier => {
                if !members.has_names {
                    return None;
                }
                let turned = self.assigned(members).turned_by(tested)?;
                (
                    turned.call,
                    "forEach",
                    !turned.flag.gives,
                    Some(turned.flag),
                )
            }
            SyntaxKind::CallExpression => {
                let every = is_method(ast, tested, "every");
                let method = if every { "every" } else { "some" };
                (tested, method, every, None)
            }
            // (What a name was given: there is something in it, or nothing.)
            SyntaxKind::VariableDeclaration => (
                filter_of(ast, tested.initializer(ast))?,
                "filter",
                false,
                None,
            ),
            _ => {
                let (length, is_any) = counted(ast, tested, outcome)?;
                if let Some(call) = self.filter_named(members, length) {
                    return (!is_any)
                        .then(|| self.given_each(members, call, "filter", false, None))
                        .flatten();
                }
                if length.kind(ast) != SyntaxKind::PropertyAccessExpression {
                    return None;
                }
                let Some(call) = filter_of(ast, length) else {
                    return (!is_any).then(|| Tested {
                        over: self.gone_over(members, length.expression(ast)),
                        callback: None,
                        kept: false,
                        flag: None,
                    });
                };
                if is_any {
                    return None;
                }
                return self.given_each(members, call, "filter", false, None);
            }
        };
        if outcome != kept {
            return None;
        }
        self.given_each(members, call, method, kept, flag)
    }

    /// The call of `filter` that gives its value to the `const` whose count or
    /// length `counted` is, to which nothing is added and which no write is past.
    fn filter_named(&mut self, members: &mut Members, counted: Node) -> Option<Node> {
        let ast = self.ast;
        let name = if counted.kind(ast) == SyntaxKind::PropertyAccessExpression {
            skip_parentheses(ast, counted.expression(ast))
        } else {
            counted
        };
        if name.kind(ast) != SyntaxKind::Identifier || members.paths.contains_key(&name) {
            return None;
        }
        let symbol = self.checker.get_resolved_symbol(name);
        let declaration = self.checker.sym(symbol).value_declaration;
        let tally = if name == counted {
            Tally::Count
        } else {
            Tally::List
        };
        let assigned = self.assigned(members);
        if assigned.tally(symbol) != Some(tally)
            || assigned.is_between(symbol, 0, None)
            || declaration.is_nil()
            || declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || get_containing_function(ast, declaration) != members.function
            || members.undone.is_stale(declaration, members.floor)
        {
            return None;
        }
        filter_of(ast, declaration.initializer(ast))
    }

    /// The test that the call `call` of the prelude's `method` is, where the
    /// function it gives each element is written there, or is the name of a guard
    /// of an object's values.
    fn given_each(
        &mut self,
        members: &Members,
        call: Node,
        method: &str,
        kept: bool,
        flag: Option<Flag>,
    ) -> Option<Tested> {
        let ast = self.ast;
        if !is_method(ast, call, method) {
            return None;
        }
        let callee = skip_parentheses(ast, call.expression(ast));
        let callback = skip_parentheses(ast, call.arguments(ast).iter().next()?);
        if !self.is_builtin_member(callee) {
            return None;
        }
        let mut over = self.gone_over(members, callee.expression(ast));
        if is_function_written(ast, callback) {
            if !get_function_flags(ast, callback).is_empty() {
                return None;
            }
            let parameter = callback.parameters(ast).iter().next()?;
            (_, over.by) = self.value_named(parameter, over.by)?;
        } else if over.by != By::Value
            && !(over.by == By::Entry && self.leaves_each(callback, By::Entry))
        {
            // (A guard given by its name: of an array, TypeScript narrows it.)
            return None;
        }
        Some(Tested {
            over,
            callback: Some(callback),
            kept,
            flag,
        })
    }

    /// What the function of `test` says of an element by its result: whether
    /// it is of the type `element`.
    fn callback_tells(&mut self, members: &mut Members, test: &Tested, element: TypeId) -> Told {
        let Some(callback) = test.callback else {
            return Told::default();
        };
        if !is_function_written(self.ast, callback) {
            return self.guard_tells(callback, test.kept, element);
        }
        let Some(mut subject) = self.subject_of(members, callback, test.over) else {
            return Told::default();
        };
        subject.declared = self.element_at(members, test.over);
        subject.flag = test.flag;
        let flag = test.flag.map_or(SymbolId::NIL, |flag| flag.symbol);
        let key = (callback, subject.declared, element, test.kept, flag);
        if let Some(known) = self.callbacks.get(&key) {
            return known.clone();
        }
        if self.nested >= NESTED || !self.pay_walk(callback) {
            return Told::default();
        }
        if !self.leaves_what_it_is_given(callback, test.over.by) {
            self.callbacks.insert(key, Told::default());
            return Told::default();
        }
        self.nested = self.nested.saturating_add(1);
        let returns = self.guard_returns(callback, &subject, element, test.kept);
        self.nested = self.nested.saturating_sub(1);
        let told = returns.map_or(Told::default(), |returns| Told {
            shown: returns.wide.is_empty(),
            exact: returns.missed.is_empty(),
            unshown: returns.unshown.map(Rc::new),
        });
        self.callbacks.insert(key, told.clone());
        told
    }

    /// What the guard `callback` says of an element, where a call `kept` it: it is of the
    /// guard's type where every one passes, and is none where one does not.
    fn guard_tells(&mut self, callback: Node, kept: bool, element: TypeId) -> Told {
        let signatures = self
            .type_of(callback)
            .map(|ty| {
                self.checker
                    .get_signatures_of_type(ty, SignatureKind::CALL)
                    .to_vec()
            })
            .unwrap_or_default();
        let &[signature] = signatures.as_slice() else {
            return Told::default();
        };
        let predicate = self.checker.get_type_predicate_of_signature(signature);
        if predicate == TypePredicateId::NIL || !kept {
            return Told::default();
        }
        let predicate = self.checker.pred(predicate);
        if predicate.kind != TypePredicateKind::IDENTIFIER || predicate.parameter_index != 0 {
            return Told::default();
        }
        let guarded = predicate.t;
        Told {
            shown: self.is_of(guarded, element),
            exact: self.is_of(element, guarded),
            unshown: None,
        }
    }

    /// The element of what `over` goes over that the function `callback` is
    /// given, as its body reads it.
    fn subject_of(&mut self, members: &Members, callback: Node, over: Over) -> Option<Subject> {
        let ast = self.ast;
        let body = callback.body(ast);
        match over.by {
            By::Element | By::Value | By::Entry => {
                let mut subject = self.parameter_of(callback, 0).ok()?;
                // (By the index that it is given too: `v.every((_, i) => typeof
                // v[i] === "string")`.)
                if over.by == By::Element
                    && let Some(index) = self.name_given(callback, 1)
                {
                    let read = self.reads_by(members, over.read, index, body);
                    subject.read_as = Rc::new(read);
                }
                Some(subject)
            }
            By::EntryValue => {
                let parameter = callback.parameters(ast).iter().next()?;
                if parameter.initializer(ast).is_some()
                    || parameter.dot_dot_dot_token(ast).is_some()
                {
                    return None;
                }
                let (value, _) = self.value_named(parameter, By::Entry)?;
                let symbol = value.symbol(ast);
                if self.checker.is_symbol_assigned(symbol) {
                    return None;
                }
                Some(Subject {
                    name: value.name(ast).text(ast).to_string(),
                    reference: Some(value.name(ast)),
                    read_as: Rc::default(),
                    declared: self.checker.unknown_type,
                    flag: None,
                })
            }
            By::Key => {
                let key = self.name_given(callback, 0)?;
                let read = self.reads_by(members, over.read, key, body);
                let reference = read.iter().copied().min()?;
                Some(Subject {
                    name: crate::quoting::quoted_source(ast, self.root, reference),
                    reference: Some(reference),
                    read_as: Rc::new(read),
                    declared: self.checker.unknown_type,
                    flag: None,
                })
            }
        }
    }

    /// The name of the parameter `index` of `function`, which is what it is
    /// given.
    fn name_given(&mut self, function: Node, index: usize) -> Option<SymbolId> {
        let ast = self.ast;
        let parameter = function.parameters(ast).iter().nth(index)?;
        let symbol = parameter.symbol(ast);
        (parameter.name(ast).kind(ast) == SyntaxKind::Identifier
            && parameter.initializer(ast).is_nil()
            && parameter.dot_dot_dot_token(ast).is_nil()
            && !self.checker.is_symbol_assigned(symbol))
        .then_some(symbol)
    }

    /// The reads within `within`, no function of its own, of what `read`, a path
    /// of the value, has by the name `key` (`v[key]`).
    pub(super) fn reads_by(
        &mut self,
        members: &Members,
        read: Node,
        key: SymbolId,
        within: Node,
    ) -> FxHashSet<Node> {
        let ast = self.ast;
        let mut reads = FxHashSet::default();
        if !members.paths.contains_key(&read) {
            return reads;
        }
        let mut stack = vec![within];
        while let Some(node) = stack.pop() {
            if is_function_like(ast, node) {
                continue;
            }
            if node.kind(ast) == SyntaxKind::ElementAccessExpression
                && self.is_name_of(node.argument_expression(ast), key)
            {
                if self.is_same_path(members, node.expression(ast), read) {
                    reads.insert(node);
                }
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        reads
    }

    /// Whether `of` reads the path of the value that `read` does.
    pub(super) fn is_same_path(&mut self, members: &Members, of: Node, read: Node) -> bool {
        let Some(path) = members.paths.get(&read) else {
            return false;
        };
        let of = skip_parentheses(self.ast, of);
        let root = self.root_of(read, &members.names);
        root != SymbolId::NIL
            && self
                .path_of(of, false, &members.names, true)
                .is_some_and(|of| of == *path)
            && self.root_of(of, &members.names) == root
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
        if !self.is_unmoved_between(members, &turns, label) {
            return false;
        }
        let turns = self.turns_gone_on(members, index, turns);
        let mut each = self.supposed_each_turn(members, label, &turns);
        each.extend(self.supposing_own(members, index, label, &turns));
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
                members.note_unshown(unshown);
                false
            }
            None => false,
        }
    }

    /// The ends `turns` of the turns of the loop `index`, each past what the
    /// condition of the loop asks before it goes on, where that is known of the
    /// last turn too.
    fn turns_gone_on(
        &mut self,
        members: &mut Members,
        index: usize,
        turns: Vec<FlowNodeId>,
    ) -> Vec<FlowNodeId> {
        let Some((mut asked, last)) = members
            .loops
            .get(index)
            .map(|over| (over.asked_first.clone(), over.asked_last.clone()))
        else {
            return turns;
        };
        asked.extend(
            last.into_iter()
                .filter(|&operand| self.is_supposed(members, operand)),
        );
        let mut gone_on = Vec::new();
        for turn in turns {
            let mut at = turn;
            for &operand in &asked {
                at = self.condition(members, at, operand, true);
            }
            gone_on.push(at);
        }
        gone_on
    }

    /// Whether nothing on the ways back from `from` to `to` moves an element of
    /// an array; one that is added at the end moves none.
    fn is_unmoved_between(
        &mut self,
        members: &mut Members,
        from: &[FlowNodeId],
        to: FlowNodeId,
    ) -> bool {
        self.is_none_between(members, from, to, &|undone, at| undone.moves(at))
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
        self.is_none_between(members, from, to, &|undone, at| undone.cuts(at, floor))
    }

    fn is_none_between(
        &mut self,
        members: &mut Members,
        from: &[FlowNodeId],
        to: FlowNodeId,
        is_one: &dyn Fn(&Writes, FlowNodeId) -> bool,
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
            if !members.take() || is_one(&members.undone, at) {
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
        let (given_at, gone_over) = (over.given_at, over.over);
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
                    declared: self.element_at(members, gone_over),
                    flag: members.subject.flag,
                };
                let shared = Shared {
                    undone: std::mem::take(&mut members.undone),
                    everies: &members.everies,
                    conditions: std::mem::take(&mut members.conditions),
                };
                let mut inner = self.members_of(members.function, &subject, shared);
                members.undone = std::mem::take(&mut inner.undone);
                members.conditions = std::mem::take(&mut inner.conditions);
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

    /// The type of each of what `over` goes over, as the tests before it show
    /// it: `unknown` where they show no array.
    fn element_at(&mut self, members: &mut Members, over: Over) -> TypeId {
        let flow = get_flow_node_of_node(self.ast, over.read);
        let held = self.held_at(members, over.read, flow);
        match held {
            Some(held) => self.each_of(over.by, held),
            None if over.by == By::Element => None,
            None => {
                let unknown = self.checker.unknown_type;
                Some(self.each_wanted(over.by, unknown))
            }
        }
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
