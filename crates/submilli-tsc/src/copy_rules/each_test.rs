//! What each test before a copy rules out by itself (I-2547): the checker's
//! flow walk ([`crate::flow_walks::left_by_the_walk`]) narrows a value by all
//! its tests, one after the other, and trusts each more than a copy may. Here
//! the flow is walked back from the read, and each way must go through one test
//! that no value of the type passes, with nothing after it that may give the
//! read another value. So:
//!
//! - a test after another that tells nothing of the value is read (`if (isP(t))
//!   return t; if (t instanceof Twin) return t;`);
//! - so is one of a path (`o.v`, `ts[0]`), where no call and no write of what the
//!   path reads runs between it and the read;
//! - so is one of a member whose type is a primitive (`t.kind === "a"`, and a
//!   `switch` of it), which TypeScript asks of a union alone;
//! - and a call of a type predicate of the program tells what the body of its
//!   function does of the value, where its type is no proof: a function is an
//!   `object` to TypeScript, and none to `typeof v === "object"`.
//!
//! What it does not own: which names have the value ([`super::guards`]), and
//! where a path may be written with no node of the flow ([`super::fields`]).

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

use super::const_value;
use super::fields::name_accessed;
use super::guards::{ReadParameter, is_told_by_class, parameter_position};
use crate::asserted::condition_asserted;
use crate::ast::{
    Ast, for_each_return_statement, is_access_expression, is_function_like, skip_outer_expressions,
    skip_parentheses,
};
use crate::flow_walks::{At, FlowWalks, Visit};
use crate::prelude::{
    Checker, FlowFlags, FlowNode, FlowState, Name, Node, OuterExpressionKinds, SignatureId,
    SymbolFlags, SymbolId, SyntaxKind, TypeFlags, TypeId, TypePredicateId, call_node_antecedent,
};
use crate::type_parts::union_members;

/// The conditions, one within another or in the body of a predicate that one
/// calls, that are read. Past them a test tells nothing.
const MAX_WITHIN: usize = 64;

/// The conditions that all the questions of a program read at most: one that is
/// asked with both its outcomes, within another so asked, doubles them. Past
/// them a test tells nothing.
const MAX_CONDITIONS: usize = 1 << 18;

/// The questions that one test each asks the checker at most, for a program.
/// Past them a test tells nothing.
const MAX_ASKED: usize = 1 << 14;

/// What a call of a predicate takes of [`MAX_WITHIN`].
const WITHIN_A_CALL: usize = 16;

/// What an aliased condition (`const ok = isP(t)`) takes of [`MAX_WITHIN`].
const WITHIN_AN_ALIAS: usize = 8;

/// A read whose value the tests before it may tell.
#[derive(Clone, Copy, Debug)]
pub(super) struct Tested {
    pub(super) read: Node,
    /// The variable, where the read is of a name.
    pub(super) symbol: Option<SymbolId>,
    /// Whether no call and no write of another place gives it another value: of
    /// a name, and of a field that its class's constructor alone writes.
    pub(super) is_lasting: bool,
}

/// What asks.
struct Asker<'r, 'c, 'a> {
    checker: &'r mut Checker<'c>,
    ast: &'a Ast,
}

/// What an expression holds that a test of it alone does not tell.
#[derive(Clone, Copy, Debug, Default)]
struct Holds {
    /// A call of a type predicate.
    predicate: bool,
    /// What runs other code, or writes.
    effect: bool,
}

/// What a name is that is a condition.
enum Alias {
    /// No name of a condition.
    None,
    /// A `const` of the condition, which was of the value that is read.
    Of(Node),
    /// A `const` of one that may have been of another value.
    Untold,
}

/// The ways of the flow to the reads, by the variable read, the type asked and
/// the question of a predicate's body that asks: what a bound leaves out of one
/// is not left out of another.
type Walks = FlowWalks<(SymbolId, TypeId, usize)>;

/// The questions of each test of a program.
pub(super) struct EachTest {
    walks: Walks,
    tests: Tests,
}

/// What is known of a predicate's body, by what is left of [`MAX_WITHIN`] where
/// it is asked: the order of the questions tells nothing.
#[derive(Clone, Copy, Default)]
struct Known {
    /// It is so where as much is left.
    so_from: Option<usize>,
    /// It is not known to be so where no more is left.
    not_so_to: Option<usize>,
}

/// What is known of the tests.
struct Tests {
    /// What is left of [`MAX_CONDITIONS`].
    conditions_left: usize,
    /// What is left of [`MAX_ASKED`].
    asked_left: usize,
    /// Whether a bound left something out of the answer to the question asked.
    is_cut: bool,
    /// The question of a body that is asked, of none 0, and those asked so far.
    question: usize,
    questions: usize,
    holds: FxHashMap<Node, Holds>,
    /// By `switch`, whether the expression of a `case` runs code or writes.
    switches: FxHashMap<Node, bool>,
    /// Whether the function, a predicate's, never gives the outcome of a value
    /// of the type.
    bodies: FxHashMap<(Node, TypeId, bool), Known>,
    /// The read, in a predicate's body, of the parameter that it is of.
    parameters: FxHashMap<Node, Option<Tested>>,
}

impl Default for EachTest {
    fn default() -> Self {
        Self {
            // (The visits ask the checker no walk.)
            walks: FlowWalks::new(0),
            tests: Tests {
                conditions_left: MAX_CONDITIONS,
                asked_left: MAX_ASKED,
                is_cut: false,
                question: 0,
                questions: 0,
                holds: FxHashMap::default(),
                switches: FxHashMap::default(),
                bodies: FxHashMap::default(),
                parameters: FxHashMap::default(),
            },
        }
    }
}

impl EachTest {
    /// Whether each way to the read `tested` goes through a test that no value
    /// of the type `ty`, no union, passes, and whose value the read has.
    pub(super) fn rules_out(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        tested: Tested,
        ty: TypeId,
    ) -> bool {
        self.tests.is_ruled_out_at(
            &mut Asker { checker, ast },
            &mut self.walks,
            (tested, tested.read),
            ty,
            MAX_WITHIN,
        )
    }
}

impl Tests {
    /// [`EachTest::rules_out`] of the value of `tested` at the node `at`.
    fn is_ruled_out_at(
        &mut self,
        asker: &mut Asker<'_, '_, '_>,
        walks: &mut Walks,
        (tested, at): (Tested, Node),
        ty: TypeId,
        within: usize,
    ) -> bool {
        let start = at.flow_node(asker.ast);
        if start.is_nil() {
            return false;
        }
        let key = tested.symbol.map(|symbol| (symbol, ty, self.question));
        let ast = asker.ast;
        !walks.reaches(ast, start, key, &mut |walks, at| {
            self.visit(asker, walks, tested, ty, at, within)
        })
    }

    /// What a walk from `tested` does at a node: a way on which a value of the
    /// type `ty` may come from there is [`Visit::Found`].
    fn visit(
        &mut self,
        asker: &mut Asker<'_, '_, '_>,
        walks: &mut Walks,
        tested: Tested,
        ty: TypeId,
        At { data, .. }: At<'_>,
        within: usize,
    ) -> Visit {
        let flags = data.flags;
        let is_kept = tested.is_lasting || self.is_plain_assert(asker, data.node);
        let asserted = if is_kept {
            condition_asserted(asker.checker, asker.ast, data)
        } else {
            None
        };
        let gives_another = if flags.intersects(FlowFlags::START) {
            true
        } else if flags.intersects(FlowFlags::ASSIGNMENT) {
            is_write_of(asker, tested, data)
        } else {
            !is_kept
                && (call_node_antecedent(data).is_some()
                    || flags.intersects(FlowFlags::CALL | FlowFlags::ARRAY_MUTATION))
        };
        if gives_another {
            return Visit::Found;
        }
        let is_condition = flags.intersects(FlowFlags::CONDITION)
            && !flags.intersects(FlowFlags::SUBMILLI_LEFT_WAY)
            && data.node.is_some();
        let test = if is_condition {
            Some((data.node, flags.intersects(FlowFlags::TRUE_CONDITION)))
        } else {
            asserted.map(|condition| (condition, true))
        };
        if flags.intersects(FlowFlags::UNREACHABLE)
            || flags.intersects(FlowFlags::SWITCH_CLAUSE)
                && self.is_in_no_clause(asker, tested, ty, data)
            || test.is_some_and(|test| self.excludes(asker, walks, tested, ty, test, within))
        {
            Visit::Stop
        } else {
            Visit::Past
        }
    }

    /// Whether `call` is one of the prelude's `assert` that runs nothing of the
    /// program and writes nothing, so a path has the value past it that it had.
    fn is_plain_assert(&mut self, asker: &mut Asker<'_, '_, '_>, call: Node) -> bool {
        let ast = asker.ast;
        if call.is_nil()
            || call.kind(ast) != SyntaxKind::CallExpression
            || call.parent(ast).kind(ast) != SyntaxKind::ExpressionStatement
        {
            return false;
        }
        let signature = asker.checker.get_effects_signature(call);
        if signature.is_nil() {
            return false;
        }
        let function = asker.checker.sig(signature).declaration;
        is_of_prelude(asker.checker, function)
            && !call
                .arguments(ast)
                .iter()
                .any(|argument| self.holds(asker, argument).effect)
    }

    /// Whether the condition `test`, an expression and its outcome, is so of no
    /// value of the type `ty` that `tested` reads.
    fn excludes(
        &mut self,
        asker: &mut Asker<'_, '_, '_>,
        walks: &mut Walks,
        tested: Tested,
        ty: TypeId,
        (condition, outcome): (Node, bool),
        within: usize,
    ) -> bool {
        let (Some(within), Some(left)) =
            (within.checked_sub(1), self.conditions_left.checked_sub(1))
        else {
            self.is_cut = true;
            return false;
        };
        self.conditions_left = left;
        let ast = asker.ast;
        let condition = skip_parentheses(ast, condition);
        match condition.kind(ast) {
            SyntaxKind::TrueKeyword => !outcome,
            SyntaxKind::FalseKeyword => outcome,
            SyntaxKind::ConditionalExpression => {
                let test = condition.condition(ast);
                let ways = [
                    (true, condition.when_true(ast)),
                    (false, condition.when_false(ast)),
                ];
                ways.into_iter().all(|(way, value)| {
                    self.excludes(asker, walks, tested, ty, (value, outcome), within)
                        || self.excludes(asker, walks, tested, ty, (test, way), within)
                })
            }
            SyntaxKind::NonNullExpression | SyntaxKind::SatisfiesExpression => {
                let test = (condition.expression(ast), outcome);
                self.excludes(asker, walks, tested, ty, test, within)
            }
            SyntaxKind::PrefixUnaryExpression
                if condition.operator(ast) == SyntaxKind::ExclamationToken =>
            {
                let test = (condition.operand(ast), !outcome);
                self.excludes(asker, walks, tested, ty, test, within)
            }
            SyntaxKind::BinaryExpression => {
                let is_and = match condition.operator_token(ast).kind(ast) {
                    SyntaxKind::AmpersandAmpersandToken => true,
                    SyntaxKind::BarBarToken => false,
                    _ => return self.is_narrowed_away(asker, tested, ty, (condition, outcome)),
                };
                let left = (condition.left(ast), outcome);
                let right = (condition.right(ast), outcome);
                // (An `&&` is true where both are, and a `||` false.)
                let needs_both = is_and == outcome;
                let first = self.excludes(asker, walks, tested, ty, left, within);
                if first == needs_both {
                    return first;
                }
                self.excludes(asker, walks, tested, ty, right, within)
            }
            SyntaxKind::Identifier => match self.alias(asker, tested, condition) {
                Alias::None => self.is_narrowed_away(asker, tested, ty, (condition, outcome)),
                Alias::Of(initializer) => {
                    let within = within.saturating_sub(WITHIN_AN_ALIAS);
                    self.excludes(asker, walks, tested, ty, (initializer, outcome), within)
                }
                Alias::Untold => false,
            },
            SyntaxKind::CallExpression => {
                self.is_excluded_by_call(asker, walks, tested, ty, (condition, outcome), within)
            }
            _ => self.is_narrowed_away(asker, tested, ty, (condition, outcome)),
        }
    }

    /// What the name `condition` is of a test of the value that `tested` reads.
    fn alias(&self, asker: &mut Asker<'_, '_, '_>, tested: Tested, condition: Node) -> Alias {
        if asker.checker.is_matching_reference(tested.read, condition) {
            return Alias::None;
        }
        let Some((_, initializer)) = const_value(asker.checker, asker.ast, condition) else {
            return Alias::None;
        };
        // (A path may be written between its test and the name of it.)
        if tested.is_lasting && asker.checker.is_constant_reference(tested.read) {
            Alias::Of(initializer)
        } else {
            Alias::Untold
        }
    }

    /// Whether TypeScript narrows a value of the type `ty` to `never` by the
    /// test, which holds no other that it trusts more than a copy may.
    fn is_narrowed_away(
        &mut self,
        asker: &mut Asker<'_, '_, '_>,
        tested: Tested,
        ty: TypeId,
        (condition, outcome): (Node, bool),
    ) -> bool {
        let holds = self.holds(asker, condition);
        if holds.predicate || holds.effect && !tested.is_lasting {
            return false;
        }
        let ast = asker.ast;
        // (A class may say itself what is an instance of it.)
        if condition.kind(ast) == SyntaxKind::BinaryExpression
            && condition.operator_token(ast).kind(ast) == SyntaxKind::InstanceOfKeyword
            && asker.checker.get_effects_signature(condition).is_some()
        {
            return false;
        }
        self.is_never_where(asker, (tested.read, ty), (condition, outcome))
            || self.is_told_by_member(asker, tested, ty, (condition, outcome))
    }

    /// Whether the test is of a member of the value that `tested` reads whose
    /// own type is of no value that has the outcome: a primitive that the type
    /// `ty` says (`t.kind === "a"`). TypeScript asks so of a union alone.
    fn is_told_by_member(
        &mut self,
        asker: &mut Asker<'_, '_, '_>,
        tested: Tested,
        ty: TypeId,
        (condition, outcome): (Node, bool),
    ) -> bool {
        let ast = asker.ast;
        let sides = if condition.kind(ast) == SyntaxKind::BinaryExpression {
            [condition.left(ast), condition.right(ast)]
        } else {
            [condition, Node::NIL]
        };
        sides.into_iter().any(|side| {
            member_told(asker, tested, ty, side)
                .is_some_and(|told| self.is_never_where(asker, told, (condition, outcome)))
        })
    }

    /// Whether no clause of the `switch` of the flow's node `data` is that of a
    /// value of the type `ty` that `tested` reads, by a member of it.
    fn is_in_no_clause(
        &mut self,
        asker: &mut Asker<'_, '_, '_>,
        tested: Tested,
        ty: TypeId,
        data: &FlowNode,
    ) -> bool {
        let clauses = data.as_flow_switch_clause_data(asker.ast);
        let switch = clauses.switch_statement;
        if switch.is_nil() {
            return false;
        }
        let Some((_, told)) = member_told(asker, tested, ty, switch.expression(asker.ast)) else {
            return false;
        };
        // (The member is read before a `case` runs what may write the path.)
        if !tested.is_lasting && self.writes_in_a_case(asker, switch) {
            return false;
        }
        if !self.take_one() {
            return false;
        }
        asker.checker.begin_query();
        let left = asker
            .checker
            .narrow_type_by_switch_on_discriminant(told, &clauses);
        asker.checker.ty(left).flags.intersects(TypeFlags::NEVER)
    }

    /// Whether the expression of a `case` of `switch` runs other code or writes.
    fn writes_in_a_case(&mut self, asker: &mut Asker<'_, '_, '_>, switch: Node) -> bool {
        if let Some(&known) = self.switches.get(&switch) {
            return known;
        }
        let ast = asker.ast;
        let clauses = switch.case_block(ast).clauses(ast).nodes(ast);
        let writes = clauses
            .iter()
            .filter(|clause| clause.kind(ast) == SyntaxKind::CaseClause)
            .any(|clause| self.holds(asker, clause.expression(ast)).effect);
        self.switches.insert(switch, writes);
        writes
    }

    /// Whether one more question may be asked of the checker, and takes it.
    fn take_one(&mut self) -> bool {
        let next = self.asked_left.checked_sub(1);
        self.asked_left = next.unwrap_or(0);
        self.is_cut |= next.is_none();
        next.is_some()
    }

    /// Whether TypeScript narrows a value of the type `ty` that `read` reads to
    /// `never` where the test has its outcome.
    fn is_never_where(
        &mut self,
        asker: &mut Asker<'_, '_, '_>,
        (read, ty): (Node, TypeId),
        (condition, outcome): (Node, bool),
    ) -> bool {
        if !self.take_one() {
            return false;
        }
        let mut state = FlowState {
            reference: read,
            reference_kind: read.kind(asker.ast),
            declared_type: ty,
            initial_type: ty,
            ..FlowState::default()
        };
        asker.checker.begin_query();
        let left = asker
            .checker
            .narrow_type(&mut state, ty, condition, outcome);
        asker.checker.ty(left).flags.intersects(TypeFlags::NEVER)
    }

    /// [`Self::excludes`] of the call `condition`.
    fn is_excluded_by_call(
        &mut self,
        asker: &mut Asker<'_, '_, '_>,
        walks: &mut Walks,
        tested: Tested,
        ty: TypeId,
        (condition, outcome): (Node, bool),
        within: usize,
    ) -> bool {
        let ast = asker.ast;
        let Some((signature, predicate)) = predicate_of(asker.checker, condition) else {
            return self.is_narrowed_away(asker, tested, ty, (condition, outcome));
        };
        let holds_other = condition
            .arguments(ast)
            .iter()
            .chain(std::iter::once(condition.expression(ast)))
            .any(|part| {
                let holds = self.holds(asker, part);
                holds.predicate || holds.effect
            });
        if holds_other {
            return false;
        }
        let function = asker.checker.sig(signature).declaration;
        // (The body of another may write the path before it answers.)
        if !tested.is_lasting && !is_of_prelude(asker.checker, function) {
            return false;
        }
        if self.is_never_where(asker, (tested.read, ty), (condition, outcome))
            && is_told_of_each(asker.checker, ty, predicate)
        {
            return true;
        }
        let within = within.saturating_sub(WITHIN_A_CALL);
        let argument = parameter_position(asker.checker, predicate)
            .and_then(|position| condition.arguments(ast).iter().nth(position));
        let is_of_value = argument.is_some_and(|argument| {
            let argument = skip_parentheses(ast, argument);
            asker.checker.is_matching_reference(tested.read, argument)
        });
        is_of_value
            && is_function_called(asker.checker, ast, condition, function)
            && self.is_excluded_by_body(asker, walks, (function, predicate), ty, outcome, within)
    }

    /// Whether the body of `function`, of the type predicate `predicate`, gives
    /// `outcome` of no value of the type `ty`.
    fn is_excluded_by_body(
        &mut self,
        asker: &mut Asker<'_, '_, '_>,
        walks: &mut Walks,
        (function, predicate): (Node, TypePredicateId),
        ty: TypeId,
        outcome: bool,
        within: usize,
    ) -> bool {
        let key = (function, ty, outcome);
        let known = self.bodies.get(&key).copied().unwrap_or_default();
        if known.so_from.is_some_and(|from| from <= within) {
            return true;
        }
        if known.not_so_to.is_some_and(|to| within <= to) {
            // (Whether for a bound: of what asks this no more is known.)
            self.is_cut |= known.not_so_to != Some(usize::MAX);
            return false;
        }
        let Some(tested) = self.parameter_read_in(asker, function, predicate) else {
            return false;
        };
        self.questions = self.questions.saturating_add(1);
        let around = (self.question, self.is_cut);
        (self.question, self.is_cut) = (self.questions, false);
        let answer = self.never_returns(asker, walks, (function, tested), ty, outcome, within);
        let is_cut = self.is_cut;
        (self.question, self.is_cut) = (around.0, around.1 || is_cut && !answer);
        let known = self.bodies.entry(key).or_default();
        if answer {
            known.so_from = Some(within);
        } else {
            known.not_so_to = Some(if is_cut { within } else { usize::MAX });
        }
        answer
    }

    /// [`parameter_read_in`], recorded.
    fn parameter_read_in(
        &mut self,
        asker: &mut Asker<'_, '_, '_>,
        function: Node,
        predicate: TypePredicateId,
    ) -> Option<Tested> {
        if let Some(&known) = self.parameters.get(&function) {
            return known;
        }
        let found = parameter_read_in(asker.checker, asker.ast, function, predicate);
        self.parameters.insert(function, found);
        found
    }

    /// Whether no `return` of `function` gives `outcome` of a value of the type
    /// `ty` that `tested`, a read of its parameter, has.
    fn never_returns(
        &mut self,
        asker: &mut Asker<'_, '_, '_>,
        walks: &mut Walks,
        (function, tested): (Node, Tested),
        ty: TypeId,
        outcome: bool,
        within: usize,
    ) -> bool {
        let ast = asker.ast;
        let body = function.body(ast);
        if body.kind(ast) != SyntaxKind::Block {
            return self.excludes(asker, walks, tested, ty, (body, outcome), within);
        }
        if function.end_flow_node(ast).is_some() {
            return false;
        }
        let mut returns = Vec::new();
        for_each_return_statement(ast, body, |statement| {
            returns.push(statement);
            false
        });
        returns.into_iter().all(|statement| {
            let value = statement.expression(ast);
            if value.is_nil() {
                return false;
            }
            self.excludes(asker, walks, tested, ty, (value, outcome), within)
                || self.is_ruled_out_at(asker, walks, (tested, statement), ty, within)
        })
    }

    /// What `expression` holds, but within a function in it.
    fn holds(&mut self, asker: &mut Asker<'_, '_, '_>, expression: Node) -> Holds {
        if let Some(&known) = self.holds.get(&expression) {
            return known;
        }
        let ast = asker.ast;
        let mut found = Holds::default();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![expression];
        while let Some(node) = stack.pop() {
            if is_function_like(ast, node) {
                continue;
            }
            if node.kind(ast) == SyntaxKind::CallExpression {
                found.predicate |= predicate_of(asker.checker, node).is_some();
            }
            found.effect |= runs_or_writes(ast, node);
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        self.holds.insert(expression, found);
        found
    }
}

/// The member of the value that `tested` reads which `side` reads, with its type
/// in the type `ty`, where that is of primitives alone.
fn member_told(
    asker: &mut Asker<'_, '_, '_>,
    tested: Tested,
    ty: TypeId,
    side: Node,
) -> Option<(Node, TypeId)> {
    let ast = asker.ast;
    if side.is_nil() {
        return None;
    }
    let side = skip_parentheses(ast, side);
    if !is_access_expression(ast, side)
        || !asker
            .checker
            .is_matching_reference(tested.read, side.expression(ast))
    {
        return None;
    }
    let name = name_accessed(ast, side)?;
    let told = asker.checker.get_type_of_property_of_type(ty, &name);
    let is_primitive = told.is_some()
        && union_members(asker.checker, told)
            .into_iter()
            .all(|member| {
                let flags = asker.checker.ty(member).flags;
                flags.intersects(TypeFlags::PRIMITIVE)
            });
    is_primitive.then_some((side, told))
}

/// Whether the class of each value of the type `ty` tells what the predicate
/// `predicate` answers of it. (Of a primitive the rule of a guard's body does.)
fn is_told_of_each(checker: &mut Checker<'_>, ty: TypeId, predicate: TypePredicateId) -> bool {
    let claimed = checker.pred(predicate).type_();
    claimed.is_some()
        && union_members(checker, claimed).into_iter().all(|claimed| {
            checker.ty(claimed).flags.intersects(TypeFlags::PRIMITIVE)
                || is_told_by_class(checker, ty, claimed)
        })
}

/// The signature and the type predicate of the call `call`, where it has one.
fn predicate_of(checker: &mut Checker<'_>, call: Node) -> Option<(SignatureId, TypePredicateId)> {
    let facts = checker.typed_facts().expression(call);
    let signature = facts.and_then(|facts| facts.signature)?;
    let predicate = checker.get_type_predicate_of_signature_exported(signature);
    predicate.is_some().then_some((signature, predicate))
}

/// Whether the prelude declares `function`.
fn is_of_prelude(checker: &mut Checker<'_>, function: Node) -> bool {
    if function.is_nil() {
        return false;
    }
    let symbol = checker.get_symbol_of_declaration(function);
    symbol.is_some() && checker.is_declared_by_prelude(symbol)
}

/// Whether the call `call` runs the body of `function` whatever happens before
/// it: by the name of a function's declaration, or of a `const` that it is the
/// value of.
fn is_function_called(checker: &mut Checker<'_>, ast: &Ast, call: Node, function: Node) -> bool {
    let callee = skip_parentheses(ast, call.expression(ast));
    if function.is_nil()
        || function.body(ast).is_nil()
        || callee.kind(ast) != SyntaxKind::Identifier
    {
        return false;
    }
    let named = checker.get_resolved_symbol(callee);
    if named.is_nil() {
        return false;
    }
    let symbol = if checker.sym(named).flags.intersects(SymbolFlags::ALIAS) {
        checker.skip_alias(named)
    } else {
        named
    };
    if symbol.is_nil() {
        return false;
    }
    let declaration = checker.sym(symbol).value_declaration;
    if declaration == function {
        return function.kind(ast) == SyntaxKind::FunctionDeclaration;
    }
    declaration.is_some()
        && declaration.kind(ast) == SyntaxKind::VariableDeclaration
        && crate::ast::is_var_const(ast, declaration)
        && declaration.initializer(ast).is_some()
        && skip_parentheses(ast, declaration.initializer(ast)) == function
}

/// The first read, in the body of `function`, of the parameter that its type
/// predicate `predicate` is of, which nothing assigns and that has no default.
fn parameter_read_in(
    checker: &mut Checker<'_>,
    ast: &Ast,
    function: Node,
    predicate: TypePredicateId,
) -> Option<Tested> {
    let position = parameter_position(checker, predicate)?;
    let parameter = function.parameters(ast).iter().nth(position)?;
    ReadParameter::declared(ast, parameter)?;
    let name = parameter.name(ast);
    let symbol = checker.get_symbol_of_declaration(parameter);
    if symbol.is_nil() || checker.is_symbol_assigned(symbol) {
        return None;
    }
    let text = name.text_name(ast);
    let mut stack = vec![function.body(ast)];
    while let Some(node) = stack.pop() {
        if node.kind(ast) == SyntaxKind::Identifier
            && node.text_name(ast) == text
            && checker.get_resolved_symbol_or_nil(node) == symbol
        {
            return Some(Tested {
                read: node,
                symbol: Some(symbol),
                is_lasting: true,
            });
        }
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
    }
    None
}

/// Whether the assignment's node `data` may give `tested` another value.
fn is_write_of(asker: &mut Asker<'_, '_, '_>, tested: Tested, data: &FlowNode) -> bool {
    let ast = asker.ast;
    if data.node.is_nil() {
        return true;
    }
    let target = skip_outer_expressions(ast, data.node, OuterExpressionKinds::OEK_ALL);
    if tested.symbol.is_none() && tested.is_lasting {
        return false;
    }
    if asker.checker.is_matching_reference(tested.read, target)
        || asker
            .checker
            .contains_matching_reference(tested.read, target)
    {
        return true;
    }
    if tested.is_lasting || !is_access_expression(ast, target) {
        return false;
    }
    // (By another name of the object, or by a key that may be any.)
    let Some(written) = key_of(ast, target) else {
        return true;
    };
    let mut step = tested.read;
    loop {
        step = skip_parentheses(ast, step);
        if is_access_expression(ast, step) {
            if key_of(ast, step).is_none_or(|key| key == written) {
                return true;
            }
        } else if step.kind(ast) != SyntaxKind::NonNullExpression {
            return false;
        }
        step = step.expression(ast);
    }
}

/// The name of the member that the access `access` names, where its text tells.
fn key_of(ast: &Ast, access: Node) -> Option<Name> {
    let key = if access.kind(ast) == SyntaxKind::PropertyAccessExpression {
        access.name(ast)
    } else {
        access.argument_expression(ast)
    };
    let is_told = access.kind(ast) == SyntaxKind::PropertyAccessExpression
        || matches!(
            key.kind(ast),
            SyntaxKind::StringLiteral
                | SyntaxKind::NoSubstitutionTemplateLiteral
                | SyntaxKind::NumericLiteral
        );
    is_told.then(|| key.text_name(ast))
}

/// Whether `node` itself runs other code or writes.
fn runs_or_writes(ast: &Ast, node: Node) -> bool {
    match node.kind(ast) {
        SyntaxKind::CallExpression
        | SyntaxKind::NewExpression
        | SyntaxKind::TaggedTemplateExpression
        | SyntaxKind::DeleteExpression
        | SyntaxKind::AwaitExpression
        | SyntaxKind::YieldExpression
        | SyntaxKind::PostfixUnaryExpression => true,
        SyntaxKind::PrefixUnaryExpression => matches!(
            node.operator(ast),
            SyntaxKind::PlusPlusToken | SyntaxKind::MinusMinusToken
        ),
        SyntaxKind::BinaryExpression => {
            crate::prelude::is_assignment_operator(node.operator_token(ast).kind(ast))
        }
        _ => false,
    }
}
