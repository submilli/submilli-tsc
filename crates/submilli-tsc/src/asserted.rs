//! The condition that a call asserts (PRF-134, D-1802): past the statement
//! `assert(typeof v.a === "string");` it was true, as past `if (!(…)) throw …`.
//! The pin's flow walk narrows by it; here the walks that go back over the
//! tests of a body meet it as a test of its own: of the prelude's `assert`
//! (CD-147), and of each function that `asserts c`, which row
//! `assertion-predicates` holds to it.
//!
//! The flow has one node for the whole call, past all of its arguments. So a
//! call is a test only where nothing written in its arguments gives a name, a
//! member or a list another value: past `assert(ok, (ok = false, "no"))` the
//! name is `false`. (What the functions they call write is asked where the
//! test is.)
//!
//! The rules of the predicates (`predicate_rules`) and of the copies
//! (`copy_rules`) ask it. What it does not own: what a test tells, and an
//! assertion `x is T`, which narrows alone.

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

use crate::ast::{
    Ast, is_assignment_target, is_function_like, is_property_access_expression,
    is_push_or_unshift_identifier, skip_parentheses,
};
use crate::prelude::{
    Checker, FlowFlags, FlowNode, Name, Node, SymbolId, SyntaxKind, TypePredicateId,
    TypePredicateKind,
};

/// The condition that was true once the call whose flow node `data` is had
/// returned, if it asserts one and its arguments write nothing.
pub(crate) fn condition_asserted(
    checker: &mut Checker<'_>,
    ast: &Ast,
    data: &FlowNode,
) -> Option<Node> {
    let call = data.node;
    if !data.flags.intersects(FlowFlags::CALL) || call.is_nil() {
        return None;
    }
    let signature = checker.get_effects_signature(call);
    if signature.is_nil() {
        return None;
    }
    let predicate = checker.get_type_predicate_of_signature(signature);
    if predicate == TypePredicateId::NIL {
        return None;
    }
    let predicate = checker.pred(predicate);
    if predicate.kind != TypePredicateKind::ASSERTS_IDENTIFIER || predicate.t.is_some() {
        return None;
    }
    let index = usize::try_from(predicate.parameter_index).ok()?;
    let arguments = call.arguments(ast);
    let condition = arguments.iter().nth(index)?;
    // (Past an argument that is spread, which one a parameter has is not told.)
    let is_followed = arguments
        .iter()
        .all(|argument| argument.kind(ast) != SyntaxKind::SpreadElement && !writes(ast, argument));
    is_followed.then_some(condition)
}

/// Whether anything within `node`, a function's body included, is written to
/// give something a value: an assignment, a step, a `delete`, or a `push`.
fn writes(ast: &Ast, node: Node) -> bool {
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        let is_write = match node.kind(ast) {
            SyntaxKind::BinaryExpression => is_assignment_target(ast, node.left(ast)),
            SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => matches!(
                node.operator(ast),
                SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken
            ),
            SyntaxKind::DeleteExpression => true,
            // (A loop of a function's body may give a name each element.)
            SyntaxKind::ForInStatement | SyntaxKind::ForOfStatement => {
                node.initializer(ast).kind(ast) != SyntaxKind::VariableDeclarationList
            }
            SyntaxKind::CallExpression => {
                let callee = skip_parentheses(ast, node.expression(ast));
                is_property_access_expression(ast, callee)
                    && is_push_or_unshift_identifier(ast, callee.name(ast))
            }
            _ => false,
        };
        if is_write {
            return true;
        }
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
    }
    false
}

/// The names that a call of a type predicate in `function`, or of a function that
/// asserts a condition, both tests and writes: past such a call TypeScript narrows
/// the new value by the test of the old one (row `guard-argument-write`). None where
/// a call has no signature to tell.
///
/// `isP(v = q)` tests what it writes, and `assert(q !== null, String(v = q))` tests
/// nothing of `v`: neither is one.
pub(crate) fn names_written_past_their_test(
    checker: &mut Checker<'_>,
    ast: &Ast,
    function: Node,
) -> Option<FxHashSet<SymbolId>> {
    let mut found = FxHashSet::default();
    let mut stack = vec![function];
    while let Some(node) = stack.pop() {
        if node.kind(ast) == SyntaxKind::CallExpression
            && !matches!(tested_by(checker, ast, node)?, Tested::Nothing)
        {
            written_past_their_test_in(checker, ast, node, &mut found)?;
            continue;
        }
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
    }
    Some(found)
}

/// What the call of a predicate tests.
pub(crate) enum Tested {
    /// No predicate is called.
    Nothing,
    Part(Node),
    /// Which argument it has is not told: one is spread.
    Any,
}

/// What `call` tests, if it calls a predicate. None where it has no signature.
pub(crate) fn tested_by(checker: &mut Checker<'_>, ast: &Ast, call: Node) -> Option<Tested> {
    let facts = checker.typed_facts().expression(call);
    let signature = facts.and_then(|facts| facts.signature)?;
    let predicate = checker.get_type_predicate_of_signature_exported(signature);
    if predicate.is_nil() {
        return Some(Tested::Nothing);
    }
    let arguments = call.arguments(ast);
    if arguments
        .iter()
        .any(|argument| argument.kind(ast) == SyntaxKind::SpreadElement)
    {
        return Some(Tested::Any);
    }
    let tested = match usize::try_from(checker.pred(predicate).parameter_index) {
        Ok(index) => arguments.iter().nth(index),
        Err(_) => None,
    };
    Some(match tested {
        Some(argument)
            if !matches!(
                checker.pred(predicate).kind,
                TypePredicateKind::THIS | TypePredicateKind::ASSERTS_THIS
            ) =>
        {
            Tested::Part(argument)
        }
        _ => Tested::Part(call.expression(ast)),
    })
}

/// Adds the names of [`names_written_past_their_test`] in `call`, which calls a
/// predicate: those that it writes past a place where it tests them.
fn written_past_their_test_in(
    checker: &mut Checker<'_>,
    ast: &Ast,
    call: Node,
    found: &mut FxHashSet<SymbolId>,
) -> Option<()> {
    // (What a function within writes is written at any time: past them all.)
    let mut last_written: FxHashMap<Name, FxHashMap<SymbolId, i32>> = FxHashMap::default();
    let mut tested: Vec<Node> = Vec::new();
    // (Each node with whether a predicate tests it, whether it is in a function
    // within, and the name that the assignment around it gives its value: `isP(v =
    // next(v))` tests no value that `v` had.)
    let mut stack = vec![(call, false, false, None)];
    while let Some((node, is_tested, is_later, given)) = stack.pop() {
        let is_later = is_later || is_function_like(ast, node);
        let mut part = None;
        let mut given_within = None;
        match node.kind(ast) {
            SyntaxKind::Identifier => {
                let name = node.text_name(ast);
                if is_assignment_target(ast, node) {
                    let symbol = checker.get_resolved_symbol_or_nil(node);
                    let at = if is_later { i32::MAX } else { node.end(ast) };
                    let last = last_written
                        .entry(name)
                        .or_default()
                        .entry(symbol)
                        .or_insert(at);
                    *last = at.max(*last);
                }
                if is_tested && given != Some(name) {
                    tested.push(node);
                }
            }
            SyntaxKind::CallExpression => part = Some(tested_by(checker, ast, node)?),
            SyntaxKind::BinaryExpression
                if node.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken =>
            {
                let left = skip_parentheses(ast, node.left(ast));
                if left.kind(ast) == SyntaxKind::Identifier {
                    given_within = Some((node.right(ast), left.text_name(ast)));
                }
            }
            _ => {}
        }
        node.for_each_child(ast, |child| {
            let is_part = match part {
                Some(Tested::Part(tested)) => tested == child,
                Some(Tested::Any) => true,
                Some(Tested::Nothing) | None => false,
            };
            let given = match given_within {
                Some((right, name)) if right == child => Some(name),
                _ => given,
            };
            stack.push((child, is_tested || is_part, is_later, given));
            false
        });
    }
    for name in tested {
        // (A property's name is no name of a value: the check resolved none.)
        let Some(written) = last_written.get(&name.text_name(ast)) else {
            continue;
        };
        let symbol = checker.get_resolved_symbol_or_nil(name);
        if symbol.is_some()
            && written
                .get(&symbol)
                .is_some_and(|&last| last > name.end(ast))
        {
            found.insert(symbol);
        }
    }
    Some(())
}

/// The outermost function around the node `at`, or its file where none is.
pub(crate) fn outermost_around(ast: &Ast, at: Node) -> Node {
    let (mut function, mut last) = (None, at);
    let mut around = at.parent(ast);
    while around.is_some() {
        if is_function_like(ast, around) {
            function = Some(around);
        }
        last = around;
        around = around.parent(ast);
    }
    function.unwrap_or(last)
}

/// The tests that each have the outcome beside them where `condition` is
/// true, in their order: both operands of a `&&`, and of a `||` that is false.
pub(crate) fn tests_asserted(ast: &Ast, condition: Node) -> Vec<(Node, bool)> {
    let mut tests = Vec::new();
    let mut stack = vec![(condition, true)];
    while let Some((tested, outcome)) = stack.pop() {
        let tested = skip_parentheses(ast, tested);
        if tested.kind(ast) == SyntaxKind::PrefixUnaryExpression
            && tested.operator(ast) == SyntaxKind::ExclamationToken
        {
            stack.push((tested.operand(ast), !outcome));
            continue;
        }
        let every = if outcome {
            SyntaxKind::AmpersandAmpersandToken
        } else {
            SyntaxKind::BarBarToken
        };
        if tested.kind(ast) == SyntaxKind::BinaryExpression
            && tested.operator_token(ast).kind(ast) == every
        {
            stack.push((tested.right(ast), outcome));
            stack.push((tested.left(ast), outcome));
        } else {
            tests.push((tested, outcome));
        }
    }
    tests
}
