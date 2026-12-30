//! What gives a value to the names by which a guard's body keeps an outcome
//! (PRF-133, D-1358; PRF-169, D-1438, D-1439): where each is assigned, and
//! which of them
//!
//! - **count** what is wrong (`let bad = 0`, `bad++`, then `bad === 0`), or
//!   gather it (`const errors: string[] = []`, `errors.push(…)`, then
//!   `errors.length === 0`): a [`Tally`], whose outcome is whether there is
//!   anything in it;
//! - are given their outcome by the function of a `forEach`, once for each
//!   element (`v.forEach((e) => { if (typeof e !== "string") ok = false; })`):
//!   a [`Turned`] call.
//!
//! A tally is one by all that the body does with its name: no other use of it
//! than those that are known here, by the name's spelling.
//!
//! What it does not own: what is supposed of a way back by such an outcome
//! (`supposed`), and what the function of a `forEach` shows (`elements`).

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

use super::{Members, operands_of, past_negations};
use crate::ast::{
    Ast, for_each_return_statement, get_containing_function, get_function_flags,
    is_assignment_target, is_block, is_function_like, is_iteration_statement, is_optional_chain,
    is_var_const, is_var_let, skip_outer_expressions, skip_parentheses,
};
use crate::predicate_rules::Rules;
use crate::prelude::{
    FlowFlags, FlowNode, FlowNodeId, Name, Node, OuterExpressionKinds, SymbolId, SyntaxKind,
    call_node_antecedent, get_flow_node_of_node,
};

/// The functions of `forEach`s, one within another, that a name is followed
/// through.
const NESTED: usize = 8;

/// How a name keeps whether there is anything.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::predicate_rules) enum Tally {
    /// A number that only goes up from a whole one, and is put back to one.
    Count,
    /// An array that only its declaration's name holds, to which elements are
    /// only added.
    List,
}

/// A name that the function of a `forEach` gives an outcome, in that function.
#[derive(Clone, Copy)]
pub(in crate::predicate_rules) struct Flag {
    pub(in crate::predicate_rules) symbol: SymbolId,
    /// The name of its declaration, by which the proof asks of it.
    pub(in crate::predicate_rules) name: Node,
    /// The one outcome that the function gives it.
    pub(in crate::predicate_rules) gives: bool,
    tally: Option<Tally>,
}

/// A call of `forEach` whose function gives a name an outcome.
#[derive(Clone, Copy)]
pub(super) struct Turned {
    pub(super) call: Node,
    /// The place where the function gives it, the first in the text: a test of
    /// it that the proof makes is one of the call's.
    pub(super) target: Node,
    pub(super) flag: Flag,
}

/// The names that the code of a body assigns past their declarations.
#[derive(Default)]
pub(super) struct Assigned {
    /// Those that a function within it does, but by a call of `turned`, or a
    /// `finally` that a way past it does not pass in the flow.
    within: FxHashSet<SymbolId>,
    /// Where each is, by the place in the text.
    at: FxHashMap<SymbolId, Vec<i32>>,
    /// How they are written.
    spelled: FxHashSet<Name>,
    tallies: FxHashMap<SymbolId, Tally>,
    /// The calls of `forEach` that give an outcome to a name of the body.
    turned: Vec<Turned>,
    /// The `break`s and `continue`s, by the function each is in.
    jumps: FxHashMap<Node, Vec<Node>>,
    /// The `try`s whose block or `catch` one of these leaves.
    left: FxHashSet<Node>,
}

impl Assigned {
    /// Whether the name of `symbol` is assigned past the place `from`, up to
    /// `to` where that is given.
    pub(super) fn is_between(&self, symbol: SymbolId, from: i32, to: Option<i32>) -> bool {
        self.at.get(&symbol).is_some_and(|places| {
            places
                .iter()
                .any(|&at| at >= from && to.is_none_or(|to| at < to))
        })
    }

    /// Whether a function within the body assigns the name of `symbol`, by no
    /// call that is followed, or a `finally` that a `break` runs.
    pub(super) fn is_assigned_within(&self, symbol: SymbolId) -> bool {
        self.within.contains(&symbol)
    }

    /// Whether a name assigned is written `name`.
    pub(super) fn is_spelled(&self, name: Name) -> bool {
        self.spelled.contains(&name)
    }

    pub(super) fn tally(&self, symbol: SymbolId) -> Option<Tally> {
        self.tallies.get(&symbol).copied()
    }

    /// Whether `target` is in a `finally` of `function` whose `try` or `catch` a
    /// `break` or a `continue` leaves: the flow that leaves so does not pass the
    /// `finally`, which runs then too. (What a `return` gives is evaluated before.)
    fn is_past_a_jump(&self, ast: &Ast, target: Node, function: Node) -> bool {
        let mut within = target;
        while !self.left.is_empty() && within.is_some() && within != function {
            let around = within.parent(ast);
            if self.left.contains(&around) && around.finally_block(ast) == within {
                return true;
            }
            within = around;
        }
        false
    }

    /// What the call `call` gives the name of `symbol`.
    pub(super) fn turned_at(&self, call: Node, symbol: SymbolId) -> Option<Turned> {
        self.turned
            .iter()
            .find(|turned| turned.call == call && turned.flag.symbol == symbol)
            .copied()
    }

    /// The call that a test of its `target` stands for.
    pub(super) fn turned_by(&self, target: Node) -> Option<Turned> {
        self.turned
            .iter()
            .find(|turned| turned.target == target)
            .copied()
    }
}

/// Whether the whole number that the literal `node` is, if it is one, is other
/// than 0.
fn is_whole_any(ast: &Ast, node: Node) -> Option<bool> {
    if node.is_nil() {
        return None;
    }
    let node = skip_parentheses(ast, node);
    if node.kind(ast) != SyntaxKind::NumericLiteral {
        return None;
    }
    let text = node.text(ast);
    (!text.is_empty() && text.bytes().all(|digit| digit.is_ascii_digit())).then(|| text != "0")
}

/// What `value` is, where it is written `true` or `false`.
pub(super) fn constant(ast: &Ast, value: Node) -> Option<bool> {
    match skip_parentheses(ast, value).kind(ast) {
        SyntaxKind::TrueKeyword => Some(true),
        SyntaxKind::FalseKeyword => Some(false),
        _ => None,
    }
}

/// What a test of a count or a length is about, and whether there is anything
/// where the test has the outcome `outcome`: `n === 0`, `n > 0`,
/// `errors.length`.
pub(super) fn counted(ast: &Ast, tested: Node, outcome: bool) -> Option<(Node, bool)> {
    let tested = skip_parentheses(ast, tested);
    if tested.kind(ast) != SyntaxKind::BinaryExpression {
        let is_length = tested.kind(ast) == SyntaxKind::PropertyAccessExpression
            && tested.name(ast).text(ast) == "length";
        return is_length.then_some((tested, outcome));
    }
    let operator = tested.operator_token(ast).kind(ast);
    let (left, right) = (tested.left(ast), tested.right(ast));
    let literal = |node: Node| {
        let node = skip_parentheses(ast, node);
        (node.kind(ast) == SyntaxKind::NumericLiteral).then(|| node.text(ast))
    };
    // (As if the number were on the right.)
    let (of, number, operator) = match (literal(left), literal(right)) {
        (None, Some(number)) => (left, number, operator),
        (Some(number), None) => (right, number, turned_over(operator)),
        _ => return None,
    };
    let is_any = match (operator, number) {
        (SyntaxKind::EqualsEqualsEqualsToken | SyntaxKind::EqualsEqualsToken, "0")
        | (SyntaxKind::LessThanToken, "1")
        | (SyntaxKind::LessThanEqualsToken, "0") => !outcome,
        (SyntaxKind::ExclamationEqualsEqualsToken | SyntaxKind::ExclamationEqualsToken, "0")
        | (SyntaxKind::GreaterThanToken, "0")
        | (SyntaxKind::GreaterThanEqualsToken, "1") => outcome,
        _ => return None,
    };
    Some((skip_parentheses(ast, of), is_any))
}

/// The comparison that `operator` is with its sides exchanged.
pub(in crate::predicate_rules) const fn turned_over(operator: SyntaxKind) -> SyntaxKind {
    match operator {
        SyntaxKind::LessThanToken => SyntaxKind::GreaterThanToken,
        SyntaxKind::LessThanEqualsToken => SyntaxKind::GreaterThanEqualsToken,
        SyntaxKind::GreaterThanToken => SyntaxKind::LessThanToken,
        SyntaxKind::GreaterThanEqualsToken => SyntaxKind::LessThanEqualsToken,
        other => other,
    }
}

/// What the flow node `data` assigns, a declaration or an expression, past the
/// parentheses and the `!` that the binder's node of `(i) = 1` or `i! = 1` holds
/// it with; none of a node that assigns nothing.
pub(super) fn assigned_by(ast: &Ast, data: &FlowNode) -> Option<Node> {
    data.flags
        .intersects(FlowFlags::ASSIGNMENT)
        .then(|| past_marks(ast, data.node))
}

/// `node` past its parentheses and `!`s, by which a target is the same one.
pub(in crate::predicate_rules) fn past_marks(ast: &Ast, node: Node) -> Node {
    let kinds =
        OuterExpressionKinds::OEK_PARENTHESES | OuterExpressionKinds::OEK_NON_NULL_ASSERTIONS;
    skip_outer_expressions(ast, node, kinds)
}

/// [`past_marks`], and past each `satisfies` too: what is written by
/// `(o.r satisfies T) = e`.
pub(in crate::predicate_rules) fn past_written(ast: &Ast, node: Node) -> Node {
    let kinds = OuterExpressionKinds::OEK_PARENTHESES
        | OuterExpressionKinds::OEK_NON_NULL_ASSERTIONS
        | OuterExpressionKinds::OEK_SATISFIES;
    skip_outer_expressions(ast, node, kinds)
}

/// The expression that assigns `target` whole, past its parentheses and `!`s;
/// none of a pattern or a loop.
pub(in crate::predicate_rules) fn write_of(ast: &Ast, target: Node) -> Option<Node> {
    let mut write = target.parent(ast);
    while matches!(
        write.kind(ast),
        SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
    ) {
        write = write.parent(ast);
    }
    match write.kind(ast) {
        SyntaxKind::BinaryExpression => {
            (past_marks(ast, write.left(ast)) == target).then_some(write)
        }
        SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => Some(write),
        _ => None,
    }
}

/// Whether there is anything in the count `target` past the place that gives
/// it a value: a step up, or a whole number.
fn count_given(ast: &Ast, target: Node) -> Option<bool> {
    let write = write_of(ast, target)?;
    if write.kind(ast) != SyntaxKind::BinaryExpression {
        return (write.operator(ast) == SyntaxKind::PlusPlusToken).then_some(true);
    }
    let by = is_whole_any(ast, write.right(ast));
    match write.operator_token(ast).kind(ast) {
        SyntaxKind::EqualsToken => by,
        SyntaxKind::PlusEqualsToken => by.filter(|&is_any| is_any),
        _ => None,
    }
}

/// The array of the call `call` of `push` or `unshift` that surely adds to it.
pub(super) fn added_to(ast: &Ast, call: Node) -> Option<Node> {
    if call.kind(ast) != SyntaxKind::CallExpression || is_optional_chain(ast, call) {
        return None;
    }
    let callee = call.expression(ast);
    (callee.kind(ast) == SyntaxKind::PropertyAccessExpression
        && matches!(callee.name(ast).text(ast), "push" | "unshift")
        && call
            .arguments(ast)
            .iter()
            .any(|argument| argument.kind(ast) != SyntaxKind::SpreadElement))
    .then(|| callee.expression(ast))
}

/// Whether `call` calls the method `name` of a value that is there.
pub(super) fn is_method(ast: &Ast, call: Node, name: &str) -> bool {
    if call.kind(ast) != SyntaxKind::CallExpression || is_optional_chain(ast, call) {
        return false;
    }
    let callee = skip_parentheses(ast, call.expression(ast));
    callee.kind(ast) == SyntaxKind::PropertyAccessExpression && callee.name(ast).text(ast) == name
}

/// The call of `filter` whose result, or the length of it, `value` is.
pub(super) fn filter_of(ast: &Ast, value: Node) -> Option<Node> {
    let mut call = skip_parentheses(ast, value);
    if call.kind(ast) == SyntaxKind::PropertyAccessExpression
        && call.name(ast).text(ast) == "length"
    {
        call = skip_parentheses(ast, call.expression(ast));
    }
    is_method(ast, call, "filter").then_some(call)
}

impl Rules<'_, '_, '_> {
    /// The names that the body assigns, read once.
    pub(super) fn assigned(&mut self, members: &mut Members) -> Rc<Assigned> {
        if let Some(known) = &members.assigned {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let mut assigned = Assigned::default();
        // How the tallies are written, and what each is that is one yet.
        let mut spelled: FxHashSet<Name> = FxHashSet::default();
        let mut names: Vec<Node> = Vec::new();
        if let Some((flag, tally)) = members
            .subject
            .flag
            .and_then(|flag| Some((flag, flag.tally?)))
        {
            assigned.tallies.insert(flag.symbol, tally);
            spelled.insert(flag.name.text_name(ast));
        }
        let mut stack = vec![members.function.body(ast)];
        while let Some(node) = stack.pop() {
            if node.kind(ast) == SyntaxKind::Identifier {
                names.push(node);
            }
            if matches!(
                node.kind(ast),
                SyntaxKind::BreakStatement | SyntaxKind::ContinueStatement
            ) {
                let function = get_containing_function(ast, node);
                let jumps = assigned.jumps.entry(function).or_default();
                jumps.push(node);
                note_left(ast, node, &mut assigned.left);
            }
            if node.kind(ast) == SyntaxKind::VariableDeclaration
                && let Some(tally) = self.tally_declared(node)
            {
                assigned.tallies.insert(node.symbol(ast), tally);
                spelled.insert(node.name(ast).text_name(ast));
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        // (In the order of the text.)
        names.sort_unstable_by_key(|name| name.pos(ast));
        let mut given: FxHashMap<SymbolId, Vec<Node>> = FxHashMap::default();
        for name in names {
            let is_target = is_assignment_target(ast, name);
            let is_tally = spelled.contains(&name.text_name(ast));
            if !is_target && !(is_tally && self.is_added_to(name)) {
                if is_tally && !self.is_tally_read(name) {
                    // (By its spelling, whichever it is a name of.)
                    let text = name.text_name(ast);
                    let checker = &*self.checker;
                    assigned.tallies.retain(|&symbol, &mut tally| {
                        tally == Tally::Count || checker.sym(symbol).name != text
                    });
                }
                continue;
            }
            let symbol = self.checker.get_resolved_symbol(name);
            if is_target
                && assigned
                    .tallies
                    .get(&symbol)
                    .is_some_and(|&tally| tally == Tally::List || count_given(ast, name).is_none())
            {
                assigned.tallies.remove(&symbol);
            }
            // (What is added to an array that is no tally gives its name
            // nothing.)
            if is_target || assigned.tallies.get(&symbol) == Some(&Tally::List) {
                given.entry(symbol).or_default().push(name);
            }
        }
        for (symbol, targets) in given {
            if assigned.tallies.get(&symbol).is_none()
                && !targets.iter().all(|&at| is_assignment_target(ast, at))
            {
                continue;
            }
            self.note_turned(members, &mut assigned, symbol, &targets);
            if let Some(target) = targets.first() {
                assigned.spelled.insert(target.text_name(ast));
            }
            let places = targets.iter().map(|target| target.pos(ast)).collect();
            assigned.at.insert(symbol, places);
        }
        assigned.turned.sort_by_key(|turned| turned.target.pos(ast));
        let assigned = Rc::new(assigned);
        members.assigned = Some(Rc::clone(&assigned));
        assigned
    }

    /// What `declaration` is given that a tally starts by.
    fn tally_declared(&mut self, declaration: Node) -> Option<Tally> {
        let ast = self.ast;
        if declaration.name(ast).kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let value = declaration.initializer(ast);
        if is_whole_any(ast, value).is_some() {
            return Some(Tally::Count);
        }
        let is_kept = is_var_const(ast, declaration)
            || is_var_let(ast, declaration)
                && !self.checker.is_symbol_assigned(declaration.symbol(ast));
        if value.is_nil() || !is_kept {
            return None;
        }
        let value = skip_parentheses(ast, value);
        // (What it left is a new array.)
        if let Some(call) = filter_of(ast, value) {
            let is_list = call == value;
            return self
                .is_builtin_member(skip_parentheses(ast, call.expression(ast)))
                .then_some(if is_list { Tally::List } else { Tally::Count });
        }
        (value.kind(ast) == SyntaxKind::ArrayLiteralExpression
            && value
                .elements(ast)
                .iter()
                .all(|element| element.kind(ast) != SyntaxKind::SpreadElement))
        .then_some(Tally::List)
    }

    /// Whether `name` is of the array that a statement surely adds to.
    fn is_added_to(&mut self, name: Node) -> bool {
        let ast = self.ast;
        let callee = name.parent(ast);
        let call = callee.parent(ast);
        callee.kind(ast) == SyntaxKind::PropertyAccessExpression
            && call.is_some()
            && added_to(ast, call) == Some(name)
            && call.expression(ast) == callee
            && self.is_builtin_member(callee)
    }

    /// Whether `name`, spelled as a tally's, is no use of it that may make it
    /// another: a declaration's or a member's name, or a read that neither
    /// changes the array nor gives it to anything.
    fn is_tally_read(&mut self, name: Node) -> bool {
        let ast = self.ast;
        let parent = name.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::VariableDeclaration if parent.name(ast) == name => return true,
            SyntaxKind::PropertyAccessExpression if parent.expression(ast) == name => {
                let of = parent.parent(ast);
                let is_called =
                    of.kind(ast) == SyntaxKind::CallExpression && of.expression(ast) == parent;
                let member = parent.name(ast).text(ast);
                if is_called {
                    if crate::predicate_rules::writers::is_writer(member) {
                        return false;
                    }
                } else if member != "length"
                    || is_assignment_target(ast, parent)
                    || of.kind(ast) == SyntaxKind::DeleteExpression
                {
                    return false;
                }
            }
            SyntaxKind::ElementAccessExpression if parent.expression(ast) == name => {
                if is_assignment_target(ast, parent)
                    || parent.parent(ast).kind(ast) == SyntaxKind::DeleteExpression
                    || parent.parent(ast).kind(ast) == SyntaxKind::CallExpression
                        && parent.parent(ast).expression(ast) == parent
                {
                    return false;
                }
            }
            _ => {}
        }
        self.is_only_read_of(name)
    }

    /// Notes in `assigned` which of `targets`, all the places that give the name
    /// of `symbol` a value past its declaration, are in functions within the
    /// body, and the calls of `forEach` that run these; and whether one is where
    /// the flow does not follow it ([`Assigned::is_past_a_jump`]).
    fn note_turned(
        &mut self,
        members: &Members,
        assigned: &mut Assigned,
        symbol: SymbolId,
        targets: &[Node],
    ) {
        let ast = self.ast;
        let mut turned: Vec<Turned> = Vec::new();
        for &target in targets {
            if get_containing_function(ast, target) == members.function {
                if assigned.is_past_a_jump(ast, target, members.function) {
                    assigned.within.insert(symbol);
                    assigned.tallies.remove(&symbol);
                    return;
                }
                continue;
            }
            let found = self.turned_of(members, assigned, symbol, target);
            let Some(found) = found.filter(|found| {
                turned
                    .iter()
                    .all(|other| other.flag.gives == found.flag.gives)
            }) else {
                assigned.within.insert(symbol);
                assigned.tallies.remove(&symbol);
                return;
            };
            if turned.iter().all(|other| other.call != found.call) {
                turned.push(found);
            }
        }
        assigned.turned.extend(turned);
    }

    /// The call of `forEach` in the body whose function, or one of a `forEach`
    /// within it, gives the name of `symbol` a value at `target`.
    fn turned_of(
        &mut self,
        members: &Members,
        assigned: &Assigned,
        symbol: SymbolId,
        target: Node,
    ) -> Option<Turned> {
        let ast = self.ast;
        let tally = assigned.tally(symbol);
        let declaration = self.checker.sym(symbol).value_declaration;
        if declaration.is_nil() || declaration.kind(ast) != SyntaxKind::VariableDeclaration {
            return None;
        }
        let gives = match tally {
            Some(Tally::List) => true,
            Some(Tally::Count) => count_given(ast, target).filter(|&is_any| is_any)?,
            None => self.one_outcome(symbol, target)?,
        };
        let mut at = target.parent(ast);
        while !is_function_like(ast, at) {
            if at.is_nil() {
                return None;
            }
            at = at.parent(ast);
        }
        for _ in 0..NESTED {
            let mut call = at.parent(ast);
            while call.kind(ast) == SyntaxKind::ParenthesizedExpression {
                call = call.parent(ast);
            }
            let function = get_containing_function(ast, call);
            if !self.is_run_for_each(call, at)
                || !(is_body_of(ast, call, function)
                    || self
                        .statement_run(call, function)
                        .is_some_and(|(statement, is_in_try)| {
                            is_run_with_its_block(ast, statement, function, declaration)
                                || !is_in_try
                                    && self.is_run_by_ways_of_its_own(
                                        assigned,
                                        (call.parent(ast), statement),
                                        function,
                                    )
                        }))
            {
                return None;
            }
            if function == members.function {
                return Some(Turned {
                    call,
                    target,
                    flag: Flag {
                        symbol,
                        name: declaration.name(ast),
                        gives,
                        tally,
                    },
                });
            }
            at = function;
        }
        None
    }

    /// The one outcome that the assignment to `target`, the name of `symbol`,
    /// may give it where it had the other: `ok = false`, `ok = ok && t`.
    fn one_outcome(&mut self, symbol: SymbolId, target: Node) -> Option<bool> {
        let ast = self.ast;
        let write = write_of(ast, target)?;
        if write.kind(ast) != SyntaxKind::BinaryExpression {
            return None;
        }
        let value = skip_parentheses(ast, write.right(ast));
        match write.operator_token(ast).kind(ast) {
            SyntaxKind::AmpersandAmpersandEqualsToken => Some(false),
            SyntaxKind::BarBarEqualsToken => Some(true),
            SyntaxKind::EqualsToken => constant(ast, value)
                .or_else(|| {
                    let joined = [
                        (SyntaxKind::AmpersandAmpersandToken, false),
                        (SyntaxKind::BarBarToken, true),
                    ];
                    let mut joined = joined.into_iter();
                    let by = joined.find(|&(operator, _)| {
                        let operands = operands_of(ast, value, operator);
                        operands.len() > 1
                            && operands
                                .into_iter()
                                .any(|operand| self.is_name_of(operand, symbol))
                    });
                    by.map(|(_, gives)| gives)
                })
                .or_else(|| self.had_where_written(symbol, write).map(|had| !had)),
            _ => None,
        }
    }

    /// What the name of `symbol` is right before `write` gives it a value, where
    /// this is the first that an `if` of the name alone does (`if (ok) ok = t;`).
    fn had_where_written(&mut self, symbol: SymbolId, write: Node) -> Option<bool> {
        let ast = self.ast;
        let statement = write.parent(ast);
        if statement.kind(ast) != SyntaxKind::ExpressionStatement {
            return None;
        }
        let mut branch = statement;
        let block = statement.parent(ast);
        if block.kind(ast) == SyntaxKind::Block
            && block.statements(ast).iter().next() == Some(statement)
        {
            branch = block;
        }
        let tested = branch.parent(ast);
        if tested.kind(ast) != SyntaxKind::IfStatement || tested.then_statement(ast) != branch {
            return None;
        }
        let (named, outcome) = past_negations(ast, tested.expression(ast), Some(true));
        outcome.filter(|_| self.is_name_of(named, symbol))
    }

    /// Whether `call` is a call of the prelude's `forEach` that runs the
    /// function `callback`, written there, for each element and nothing else
    /// runs it.
    fn is_run_for_each(&mut self, call: Node, callback: Node) -> bool {
        let ast = self.ast;
        if call.kind(ast) != SyntaxKind::CallExpression
            || is_optional_chain(ast, call)
            || call.arguments(ast).len() != 1
            || !matches!(
                callback.kind(ast),
                SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
            )
            || callback.kind(ast) == SyntaxKind::FunctionExpression && callback.name(ast).is_some()
            || !get_function_flags(ast, callback).is_empty()
        {
            return false;
        }
        // (What a `return` evaluates is past the flow it is asked at.)
        let body = callback.body(ast);
        if is_block(ast, body)
            && for_each_return_statement(ast, body, |statement| statement.expression(ast).is_some())
        {
            return false;
        }
        let is_given = call
            .arguments(ast)
            .iter()
            .any(|argument| skip_parentheses(ast, argument) == callback);
        is_given
            && is_method(ast, call, "forEach")
            && self.is_builtin_member(skip_parentheses(ast, call.expression(ast)))
    }

    /// The statement by which the call `call` is run wherever the flow goes on
    /// past it: its own, or the outermost `try` that is one with it
    /// ([`Self::is_run_through`]), of whose block it is a statement; and whether a
    /// `try` that is none is around it in `function`.
    fn statement_run(&mut self, call: Node, function: Node) -> Option<(Node, bool)> {
        let ast = self.ast;
        let mut statement = call.parent(ast);
        if statement.is_nil() || statement.kind(ast) != SyntaxKind::ExpressionStatement {
            return None;
        }
        loop {
            let block = statement.parent(ast);
            let around = block.parent(ast);
            if block.kind(ast) != SyntaxKind::Block
                || around.kind(ast) != SyntaxKind::TryStatement
                || around.try_block(ast) != block
                || !self.is_run_through(around, function)
            {
                break;
            }
            statement = around;
        }
        let mut within = statement;
        let mut around = within.parent(ast);
        while around.is_some() && around != function {
            let is_passed = around.kind(ast) != SyntaxKind::TryStatement
                || around.try_block(ast) == within && self.is_run_through(around, function);
            if !is_passed {
                return Some((statement, true));
            }
            within = around;
            around = within.parent(ast);
        }
        Some((statement, false))
    }

    /// Whether the flow goes on past the `try` `node` of `function` only by the
    /// end of its block: its `catch` never runs, and no jump in its `finally` ends
    /// what threw.
    fn is_run_through(&mut self, node: Node, function: Node) -> bool {
        let ast = self.ast;
        let caught = node.catch_clause(ast);
        let last = node.finally_block(ast);
        (last.is_nil() || self.pay_walk(last) && !self.jumps(last))
            && (caught.is_nil() || self.is_past_no_throw(caught.block(ast), function))
    }

    /// Whether the statement `run`, of which the call's own is `own`, runs in a
    /// branch or a loop of `function`
    /// whose ways the flow tells from those that pass it by, so that no way to
    /// the binder's node of the call is one of these: the binder has one node
    /// for two ways that differ by nothing but their calls. A test, an
    /// assignment or a place where ways join is before the call in its block, or
    /// is what begins the block (the test of the `if`, the variable of the
    /// loop), and past any jump that leaves the block before the call.
    fn is_run_by_ways_of_its_own(
        &mut self,
        assigned: &Assigned,
        (own, run): (Node, Node),
        function: Node,
    ) -> bool {
        let ast = self.ast;
        let block = run.parent(ast);
        let is_in_block = block.kind(ast) == SyntaxKind::Block;
        let branch = if is_in_block { block } else { run };
        let first = if is_in_block {
            block.statements(ast).iter().next()
        } else {
            Some(run)
        };
        let Some(first) = first else {
            return false;
        };
        let start = self.past_calls(get_flow_node_of_node(ast, first));
        let before = self.past_calls(get_flow_node_of_node(ast, own));
        let (Some(start), Some(before)) = (start, before) else {
            return false;
        };
        let jumps = assigned.jumps.get(&function).into_iter().flatten();
        let left = jumps.filter(|&jump| {
            let at = jump.pos(ast);
            at >= branch.pos(ast) && at < own.pos(ast)
        });
        for &jump in left {
            if !self.pay(1) {
                return false;
            }
            // (A way that leaves by it, as one that ends past the call.)
            let from = self.past_calls(get_flow_node_of_node(ast, jump));
            if from.is_none_or(|from| from == before) {
                return false;
            }
        }
        start != before || is_begun_by(ast, branch, start)
    }

    /// The flow node `at` past the binder's nodes of calls; none where the work
    /// is not paid for, or there is no flow.
    fn past_calls(&mut self, mut at: FlowNodeId) -> Option<FlowNodeId> {
        let ast = self.ast;
        let mut passed = 0_usize;
        while at.is_some() {
            let Some(before) = call_node_antecedent(at.get_flow(ast)) else {
                return Some(at);
            };
            at = before;
            passed = passed.saturating_add(1);
            if passed.is_multiple_of(64) && !self.pay(1) {
                return None;
            }
        }
        None
    }

    /// Whether there is anything in the tally of `symbol` past `target`, the
    /// place that gives it a value: its declaration, a step, or what is added;
    /// none of what a `filter` left.
    pub(super) fn tally_given(
        &self,
        assigned: &Assigned,
        target: Node,
        symbol: SymbolId,
    ) -> Option<bool> {
        let ast = self.ast;
        let tally = assigned.tally(symbol)?;
        if target.kind(ast) != SyntaxKind::VariableDeclaration {
            return match tally {
                Tally::Count => count_given(ast, target),
                Tally::List => Some(true),
            };
        }
        let value = target.initializer(ast);
        match tally {
            Tally::Count => is_whole_any(ast, value),
            Tally::List => {
                let value = skip_parentheses(ast, value);
                (value.kind(ast) == SyntaxKind::ArrayLiteralExpression)
                    .then(|| !value.elements(ast).is_empty())
            }
        }
    }
}

/// Whether `call` is all that the arrow function `function` does.
fn is_body_of(ast: &Ast, call: Node, function: Node) -> bool {
    // (`(row) => row.forEach(…)`.)
    function.is_some() && skip_parentheses(ast, function.body(ast)) == call
}

/// Whether the statement `run` runs on every way to where the name that
/// `declaration` declares is asked about: it is one of the statements of the
/// body of `function`, or of the block of the declaration.
fn is_run_with_its_block(ast: &Ast, run: Node, function: Node, declaration: Node) -> bool {
    let block = run.parent(ast);
    block.kind(ast) == SyntaxKind::Block
        && (function.is_some() && function.body(ast) == block
            || is_var_block_scoped(ast, declaration)
                && declaration.parent(ast).parent(ast).kind(ast) == SyntaxKind::VariableStatement
                && declaration.parent(ast).parent(ast).parent(ast) == block)
}

/// Notes in `left` the `try`s that the `break` or the `continue` `jump` goes on
/// out of, by their blocks or their `catch`es.
fn note_left(ast: &Ast, jump: Node, left: &mut FxHashSet<Node>) {
    let is_break = jump.kind(ast) == SyntaxKind::BreakStatement;
    let label = jump.label(ast);
    let mut within = jump;
    let mut at = jump.parent(ast);
    while at.is_some() && !is_function_like(ast, at) && !is_target_of(ast, at, label, is_break) {
        if at.kind(ast) == SyntaxKind::TryStatement && at.finally_block(ast) != within {
            left.insert(at);
        }
        within = at;
        at = within.parent(ast);
    }
}

/// Whether a `break` (`is_break`) or a `continue` within the statement `at`, to
/// `label` if that is one, goes to it.
fn is_target_of(ast: &Ast, at: Node, label: Node, is_break: bool) -> bool {
    if label.is_some() {
        return at.kind(ast) == SyntaxKind::LabeledStatement
            && at.label(ast).text(ast) == label.text(ast);
    }
    is_iteration_statement(ast, at, false)
        || is_break && at.kind(ast) == SyntaxKind::SwitchStatement
}

fn is_var_block_scoped(ast: &Ast, declaration: Node) -> bool {
    is_var_const(ast, declaration) || is_var_let(ast, declaration)
}

/// Whether the flow node `start`, at which the statement `branch` of an `if` or
/// a loop starts, is one that only the ways into it pass: of an outcome of the
/// statement's own test, or of the variable that the loop gives a value.
fn is_begun_by(ast: &Ast, branch: Node, start: FlowNodeId) -> bool {
    let of = branch.parent(ast);
    let tested = match of.kind(ast) {
        SyntaxKind::IfStatement | SyntaxKind::WhileStatement => of.expression(ast),
        SyntaxKind::ForStatement => of.condition(ast),
        SyntaxKind::ForOfStatement | SyntaxKind::ForInStatement => {
            let data = start.get_flow(ast);
            let given = of.initializer(ast);
            return data.flags.intersects(FlowFlags::ASSIGNMENT)
                && data.node.is_some()
                && data.node.pos(ast) >= given.pos(ast)
                && data.node.end(ast) <= given.end(ast);
        }
        _ => return false,
    };
    // (A test of its own for each operand of `&&` and `||`.)
    let mut tests: FxHashSet<Node> = FxHashSet::default();
    let mut stack = vec![tested];
    while let Some(at) = stack.pop() {
        if at.is_nil() {
            return false;
        }
        let at = skip_parentheses(ast, at);
        let kind = at.kind(ast);
        if kind == SyntaxKind::PrefixUnaryExpression
            && at.operator(ast) == SyntaxKind::ExclamationToken
        {
            stack.push(at.operand(ast));
        } else if kind == SyntaxKind::BinaryExpression
            && matches!(
                at.operator_token(ast).kind(ast),
                SyntaxKind::AmpersandAmpersandToken | SyntaxKind::BarBarToken
            )
        {
            stack.extend([at.left(ast), at.right(ast)]);
        }
        tests.insert(at);
    }
    let is_outcome = |at: FlowNodeId| {
        let data = at.get_flow(ast);
        let conditions = FlowFlags::TRUE_CONDITION | FlowFlags::FALSE_CONDITION;
        data.flags.intersects(conditions)
            && data.node.is_some()
            && tests.contains(&skip_parentheses(ast, data.node))
    };
    let data = start.get_flow(ast);
    is_outcome(start)
        || data.flags.intersects(FlowFlags::BRANCH_LABEL)
            && !data.antecedents.is_empty()
            && data.antecedents.iter().all(|&at| is_outcome(at))
}
