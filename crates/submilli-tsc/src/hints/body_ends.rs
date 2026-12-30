//! The note of a refused narrowing at an error of a body's end (TS2366,
//! TS7030, TS2355, TS2534; PRF-241, I-2458): the checker reaches the end past a
//! `switch` whose clauses leave a value of what it tests, and where a row gave
//! that read a wider type than TypeScript's (`narrowing`), and the clauses leave
//! none of TypeScript's, the row is why. The error is at the function's result
//! type, so no refused read is in its statement.
//!
//! Which `switch` the end is reached past is asked of the flow graph, by a walk
//! from the end that goes as the checker's own does (`isReachableFlowNode`), but
//! past no `switch` that has a clause for every value in TypeScript. Where it
//! reaches the start so too, none of them is the cause.
//!
//! The walk is not the checker's: that one recurs at each join and walks again
//! what it cannot keep the answer of (below a `finally`), which costs nothing
//! where the first way it takes leads to the start, and here none may.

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

use super::Hinter;
use super::narrowing::{Refused, RefusedRead};
use super::rank::Work;
use crate::ast::Ast;
use crate::flow_walks::{FlowWalks, Visit};
use crate::prelude::{
    Checker, ExhaustiveState, FlowFlags, FlowNode, Node, SyntaxKind, TypeFlags, TypeId,
    TypePredicateKind, is_function_like, is_type_of_expression,
};
use crate::sources::text_of;

/// The errors of a body whose end is reached.
const CODES: [i32; 4] = [2366, 7030, 2355, 2534];

/// The `switch`es of refused reads that are asked about, a function's last:
/// each is a walk of the function.
const ASKED: usize = 8;

/// The flow nodes that the walks for one error visit: past them it has no note.
const STEPS: usize = 100_000;

/// The work of one of them.
const STEP: u64 = 32;

/// The bytes of a `switch` that asking for a clause for every value costs a
/// unit for.
const BYTES_PER_UNIT: i32 = 4;

/// The `switch`es of no refused read that the walks for one error ask the
/// checker about, where the check did not.
const QUERIES: usize = 64;

/// A `switch` that has a clause for every value in TypeScript, and the refused
/// reads it tests that make the difference.
struct Told<'r> {
    switch: Node,
    reads: Vec<&'r RefusedRead>,
}

impl Hinter<'_, '_, '_, '_> {
    /// The refused reads that the `switch`es test past which control reaches the
    /// end that the error of `code` at `node` is of: of the fewest that leave no
    /// way to the end in TypeScript, a later one before an earlier one that does
    /// alike, in the order of the source.
    pub(super) fn reads_before_end<'r>(
        &mut self,
        code: i32,
        node: Node,
        refused: &'r Refused,
    ) -> Vec<&'r RefusedRead> {
        let ast = self.ast;
        if !CODES.contains(&code) {
            return Vec::new();
        }
        let Some(function) = function_ended(ast, node) else {
            return Vec::new();
        };
        let mut switches = refused.switches_of(function).to_vec();
        switches.sort_unstable_by_key(|switch| std::cmp::Reverse(switch.pos(ast)));
        let mut told: Vec<Told<'r>> = Vec::new();
        for switch in switches {
            if told.len() == ASKED {
                break;
            }
            let length = switch.end(ast).saturating_sub(switch.pos(ast));
            let cost = u64::from((length / BYTES_PER_UNIT).unsigned_abs()).saturating_add(1);
            if !self.work.charge(cost) {
                return Vec::new();
            }
            let mut reads: Vec<&RefusedRead> = refused.tested_by(ast, switch).collect();
            reads.retain(|read| self.has_every_clause_of(switch, read));
            if !reads.is_empty() {
                told.push(Told { switch, reads });
            }
        }
        let mut walks = EndWalks {
            checker: self.checker,
            ast,
            work: &mut self.work,
            steps: STEPS,
            flows: FlowWalks::new(QUERIES),
        };
        if told.is_empty() || walks.end_is_reached(function, &told, None) {
            return Vec::new();
        }
        // (One that need not have every clause is no cause: the first of two
        // in a row, past which the second is reached.)
        let mut asked = told.len();
        while let Some(at) = asked.checked_sub(1) {
            asked = at;
            let without = told.get(at).map(|told| told.switch);
            if !walks.end_is_reached(function, &told, without) {
                told.retain(|told| Some(told.switch) != without);
            }
        }
        if walks.is_spent() {
            return Vec::new();
        }
        // (Their notes are in the order of the source.)
        told.into_iter().rev().flat_map(|told| told.reads).collect()
    }

    /// Whether the `switch` statement `switch`, which tests the refused read
    /// `read`, has a clause for every value of it in TypeScript: the checker's
    /// own answer (`computeExhaustiveSwitchStatement`) where the type of what is
    /// tested is TypeScript's. `false` where that is not known.
    fn has_every_clause_of(&mut self, switch: Node, read: &RefusedRead) -> bool {
        let ast = self.ast;
        let tested = switch.expression(ast);
        let operand = if is_type_of_expression(ast, tested) {
            tested.expression(ast)
        } else {
            tested
        };
        self.checker.begin_query();
        let Some(pinned) = pinned_type(self.checker, ast, operand, read) else {
            return false;
        };
        // (The type the check gave the operand is back after the question, which
        // keeps nothing it made of it.)
        let links = self.checker.type_node_links.get(operand);
        let ours = std::mem::replace(&mut links.resolved_type, pinned);
        let has_every = self.checker.compute_exhaustive_switch_statement(switch);
        self.checker.type_node_links.get(operand).resolved_type = ours;
        has_every
    }
}

/// TypeScript's type of `operand`, which is the refused read `read` or a member
/// of it (`o.kind`); `None` for another expression.
fn pinned_type(
    checker: &mut Checker<'_>,
    ast: &Ast,
    operand: Node,
    read: &RefusedRead,
) -> Option<TypeId> {
    let mut members = Vec::new();
    let mut at = operand;
    while at != read.at {
        match at.kind(ast) {
            SyntaxKind::ParenthesizedExpression => {}
            SyntaxKind::PropertyAccessExpression => members.push(at.name(ast)),
            _ => return None,
        }
        at = at.expression(ast);
    }
    let mut pinned = read.pinned?;
    for member in members.into_iter().rev() {
        let name = text_of(member.text(ast));
        pinned = checker.get_type_of_property_of_type_exported(pinned, &name);
        if pinned.is_nil() {
            return None;
        }
    }
    Some(pinned)
}

/// The function whose body's end an error at `node` is of: the one that
/// `node`, its result type or its own name, is of. (A function type within the
/// result type has no body. The error is at no node of the body: TypeScript has
/// TS7030 at a `return` with no value too, but without `strictNullChecks`
/// alone.)
fn function_ended(ast: &Ast, node: Node) -> Option<Node> {
    let mut at = node;
    while at.is_some() {
        if is_function_like(ast, at) && at.body(ast).is_some() {
            return Some(at);
        }
        at = at.parent(ast);
    }
    None
}

/// The walks from the end of a function for one error.
struct EndWalks<'h, 'c> {
    checker: &'h mut Checker<'c>,
    ast: &'h Ast,
    work: &'h mut Work,
    /// The flow nodes they may still visit.
    steps: usize,
    flows: FlowWalks<()>,
}

impl EndWalks<'_, '_> {
    const fn is_spent(&self) -> bool {
        self.steps == 0
    }

    /// Whether the end of `function` is reached where no value passes the
    /// clauses of the `switch`es `told`, but for `without`; `true` too where the
    /// walk meets a limit.
    fn end_is_reached(&mut self, function: Node, told: &[Told<'_>], without: Option<Node>) -> bool {
        let Self {
            checker,
            ast,
            work,
            steps,
            flows,
        } = self;
        let ast: &Ast = ast;
        let end = function.end_flow_node(ast);
        flows.reaches(ast, end, None, &mut |flows, at| {
            *steps = steps.saturating_sub(1);
            if *steps == 0 || !work.charge(STEP) {
                *steps = 0;
                return Visit::Found;
            }
            let flags = at.data.flags;
            if flags.intersects(FlowFlags::START) {
                return Visit::Found;
            }
            let is_passed = if flags.intersects(FlowFlags::UNREACHABLE) {
                false
            } else if flags.intersects(FlowFlags::CALL) {
                !never_returns(checker, ast, at.data.node)
            } else if flags.intersects(FlowFlags::SWITCH_CLAUSE) {
                let switch = at.data.node;
                let is_told =
                    Some(switch) != without && told.iter().any(|told| told.switch == switch);
                !has_no_clause(at.data, ast) || !is_told && !is_exhaustive(checker, flows, switch)
            } else {
                true
            };
            if is_passed { Visit::Past } else { Visit::Stop }
        })
    }
}

/// Whether the `switch` clause's node of `data` is that of a value that no
/// clause has.
fn has_no_clause(data: &FlowNode, ast: &Ast) -> bool {
    data.as_flow_switch_clause_data(ast).is_empty()
}

/// Whether the checker finds a clause for every value of `switch`, which it is
/// asked again where the check did not ask it, if `flows` may.
fn is_exhaustive(checker: &mut Checker<'_>, flows: &mut FlowWalks<()>, switch: Node) -> bool {
    let state = checker.switch_statement_links.get(switch).exhaustive_state;
    if state == ExhaustiveState::UNKNOWN && !flows.take_query() {
        return false;
    }
    checker.begin_query();
    // (The check is over: a function it left out of its flow analysis stays so,
    // and no other becomes one.)
    let disabled = std::mem::replace(&mut checker.flow_analysis_disabled, false);
    let is_exhaustive = checker.is_exhaustive_switch_statement(switch);
    checker.flow_analysis_disabled = disabled;
    is_exhaustive
}

/// Whether nothing after the call `call` runs, as `isReachableFlowNode` tells:
/// it returns `never`, or asserts what is `false`.
fn never_returns(checker: &mut Checker<'_>, ast: &Ast, call: Node) -> bool {
    checker.begin_query();
    let signature = checker.get_effects_signature(call);
    if signature.is_nil() {
        return false;
    }
    let predicate = checker.get_type_predicate_of_signature(signature);
    if predicate.is_some() {
        let predicate = checker.pred(predicate);
        let asserts =
            predicate.kind == TypePredicateKind::ASSERTS_IDENTIFIER && predicate.t.is_nil();
        let index = usize::try_from(predicate.parameter_index).ok();
        let arguments = call.arguments(ast);
        if let Some(index) = index.filter(|&index| asserts && index < arguments.len())
            && checker.is_false_expression(arguments.get(index))
        {
            return true;
        }
    }
    let returned = checker.get_return_type_of_signature(signature);
    checker.ty(returned).flags.intersects(TypeFlags::NEVER)
}
