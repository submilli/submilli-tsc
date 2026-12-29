//! A comparison of a value with `true` or `false` that did not find it, in
//! `submilli` mode: a `case` of a `switch (true)` that did not run (PRF-035,
//! D-1118; row `switch-true-truthy-case`, O-212), and the other branch of
//! `c === true` and `c === false` (PRF-159, D-1513; row
//! `boolean-comparison-truthiness`, O-587). TypeScript narrows past each as
//! past an `if`, by the value being falsy where it is not `true`, and truthy
//! where it is not `false`, though a truthy one that is another value (`b ||
//! q` of a string `q`) is not `true`, and a falsy one that is another (`b &&
//! q` of a `b` that is `null`) is not `false`.
//!
//! So a value that is a `boolean`, or of the truth TypeScript takes it for,
//! narrows as in TypeScript; and one that may be another of the other truth
//! narrows by each part that tells: of an `&&` and an `||` the ways of its
//! operands, of a variable or a property that is the value itself the type but
//! `true`, or but `false`.
//!
//! What it does not own: the branch where the comparison found its boolean,
//! which TypeScript's narrowing gets right; an operand that a later one
//! writes ([`super::later_writes`]); and the types stated for what a test
//! reads ([`super::stated_types`]).
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

use super::left_ways::Outcome;
use super::stated_types::{Stated, Truth};
use super::walk_ends::EndKind;
use crate::prelude::*;

/// Most constants whose first value stands for a test, one in another: as
/// TypeScript's own narrowing (`narrow_type`).
const INLINED: i32 = 5;

/// The boolean that a value was compared with and is not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Missed {
    True,
    False,
}

impl Missed {
    /// What the comparison leaves open: a value that is not this boolean
    /// though it is of its truth.
    fn another(self) -> Truth {
        match self {
            Self::True => Truth::Other,
            Self::False => Truth::OtherFalsy,
        }
    }

    fn outcome(self) -> Outcome {
        match self {
            Self::True => Outcome::NotTrue,
            Self::False => Outcome::NotFalse,
        }
    }

    /// Whether TypeScript takes the value for a truthy one.
    fn is_truthy_in_the_pin(self) -> bool {
        self == Self::False
    }

    /// The operator whose value is of this boolean's truth only where it is
    /// the last operand's: a truthy `&&`'s, a falsy `||`'s.
    fn operator_of_the_last(self) -> SyntaxKind {
        match self {
            Self::True => SyntaxKind::AmpersandAmpersandToken,
            Self::False => SyntaxKind::BarBarToken,
        }
    }
}

impl<'a> Checker<'a> {
    /// The type of the reference of `f`, a `t` before it, where `test`, that
    /// of a `case` of a `switch (true)`, is not `true`.
    #[inline(never)]
    pub(crate) fn narrow_type_past_case(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        test: Node,
    ) -> TypeId {
        let missed = Missed::True;
        self.narrow_type_past_comparison(f, t, (test, test), missed, EndKind::CaseValue)
    }

    /// `narrowTypeByBooleanComparison` of the comparison `at` of the value of
    /// `value` with `true`, or with `false` where `with_true` is not set, in
    /// the branch where the two are equal or in the other.
    #[inline(never)]
    pub(crate) fn hook_boolean_comparison(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        (at, value): (Node, Node),
        with_true: bool,
        are_equal: bool,
    ) -> TypeId {
        if are_equal {
            return self.narrow_type(f, t, value, with_true);
        }
        let missed = if with_true {
            Missed::True
        } else {
            Missed::False
        };
        self.narrow_type_past_comparison(f, t, (at, value), missed, EndKind::BooleanComparison)
    }

    /// The type of the reference of `f`, a `t` before it, where the comparison
    /// `at` found that `value` is not `missed`: an end of the walk, of the
    /// kind `end`, where that tells less than TypeScript takes from it.
    fn narrow_type_past_comparison(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        (at, value): (Node, Node),
        missed: Missed,
        end: EndKind,
    ) -> TypeId {
        let assume_true = missed.is_truthy_in_the_pin();
        if self.compiler_options.submilli_scope().is_none()
            || f.is_the_pins()
            || !self.may_be_another(value, missed)
        {
            return self.narrow_type(f, t, value, assume_true);
        }
        self.meet_test_end(f, t, (at, value), assume_true, end);
        self.narrow_type_by_not(f, t, value, missed)
    }

    /// The type of the reference of `f`, a `t` before it, where the value of
    /// `test` is not `missed`. (It goes as deep as the parentheses, constants
    /// and right operands of the test nest, as `narrow_type` does.)
    fn narrow_type_by_not(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        test: Node,
        missed: Missed,
    ) -> TypeId {
        let ast = self.ast;
        if !self.may_be_another(test, missed) {
            return self.narrow_type(f, t, test, missed.is_truthy_in_the_pin());
        }
        match test.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression => {
                self.narrow_type_by_not(f, t, test.expression(ast), missed)
            }
            SyntaxKind::Identifier => match self.condition_named(f, test) {
                Some(condition) => {
                    let level = self.inline_level;
                    self.inline_level = level.saturating_add(1);
                    let narrowed = self.narrow_type_by_not(f, t, condition, missed);
                    self.inline_level = level;
                    narrowed
                }
                None => self.type_but(f, t, test, missed),
            },
            SyntaxKind::ThisKeyword
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression => self.type_but(f, t, test, missed),
            // (A guard's result is a `boolean`; that of a chain, which may
            // not have called it, may be `undefined`.)
            SyntaxKind::CallExpression if is_call_chain(ast, test) => t,
            SyntaxKind::CallExpression => {
                self.narrow_type(f, t, test, missed.is_truthy_in_the_pin())
            }
            SyntaxKind::BinaryExpression => {
                let operator = test.operator_token(ast).kind(ast);
                match operator {
                    SyntaxKind::CommaToken => {
                        self.narrow_type_by_not(f, t, test.right(ast), missed)
                    }
                    SyntaxKind::AmpersandAmpersandToken | SyntaxKind::BarBarToken
                        if operator == missed.operator_of_the_last() =>
                    {
                        self.narrow_type_by_an_end(f, t, test, missed)
                    }
                    SyntaxKind::AmpersandAmpersandToken | SyntaxKind::BarBarToken => {
                        self.narrow_type_by_the_first(f, t, test, missed)
                    }
                    SyntaxKind::EqualsToken
                    | SyntaxKind::BarBarEqualsToken
                    | SyntaxKind::AmpersandAmpersandEqualsToken
                    | SyntaxKind::QuestionQuestionEqualsToken => {
                        let written = (test, operator);
                        let past_right =
                            if self.right_side_is_silent(f, t, written, missed.outcome()) {
                                t
                            } else {
                                self.narrow_type_by_not(f, t, test.right(ast), missed)
                            };
                        self.type_but(f, past_right, test.left(ast), missed)
                    }
                    _ => t,
                }
            }
            _ => t,
        }
    }

    /// [`Self::narrow_type_by_not`] of a chain of `&&` that is not `true`, or
    /// of `||` that is not `false`: one of its operands ended it with the
    /// other truth, or the last is not `missed`.
    fn narrow_type_by_an_end(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        test: Node,
        missed: Missed,
    ) -> TypeId {
        let (first, last) = operands_of(self.ast, test, missed.operator_of_the_last());
        let mut held = Vec::with_capacity(first.len());
        for operand in first {
            // (A step of the walk each, as the pin's node of each is.)
            self.charge_loop_step(FlowFlags::CONDITION, 0);
            held.push(self.narrow_type(f, t, operand, missed.is_truthy_in_the_pin()));
        }
        held.push(self.narrow_type_by_not(f, t, last, missed));
        self.get_union_type(&held)
    }

    /// [`Self::narrow_type_by_not`] of a chain of `||` that is not `true`, or
    /// of `&&` that is not `false`: its value is that of the first operand of
    /// the truth of `missed`, or the last's.
    fn narrow_type_by_the_first(
        &mut self,
        f: &mut FlowState<'a>,
        t: TypeId,
        test: Node,
        missed: Missed,
    ) -> TypeId {
        let operator = test.operator_token(self.ast).kind(self.ast);
        let (first, last) = operands_of(self.ast, test, operator);
        let truthy = missed.is_truthy_in_the_pin();
        // (Past an operand that writes the reference, what those before it
        // tested is another value.)
        let writes: Vec<bool> = first
            .iter()
            .map(|&operand| self.operand_writes(f, operand))
            .collect();
        let mut later_writes = writes.iter().filter(|&&writes| writes).count();
        let last_writes = self.operand_writes(f, last);
        let mut rest = t;
        let mut held = Vec::with_capacity(first.len());
        for (operand, writes) in first.into_iter().zip(writes) {
            self.charge_loop_step(FlowFlags::CONDITION, 0);
            if writes {
                rest = t;
                later_writes = later_writes.saturating_sub(1);
            }
            if self.may_be_another(operand, missed) && !self.is_guard(f, operand) {
                let past = self.narrow_type(f, rest, operand, !truthy);
                held.push(past);
                // (What is left past it is of the same members at most, but
                // past a write.)
                if past == rest && later_writes == 0 && !last_writes {
                    return self.get_union_type(&held);
                }
            }
            rest = self.narrow_type(f, rest, operand, truthy);
        }
        if last_writes {
            rest = t;
        }
        held.push(self.narrow_type_by_not(f, rest, last, missed));
        self.get_union_type(&held)
    }

    /// Whether `operand` calls a type guard of the reference of `f`, whose
    /// result is a `boolean` whether or not its type is told: TypeScript asks
    /// the same where it narrows by the call (`narrowTypeByCallExpression`).
    fn is_guard(&mut self, f: &FlowState<'a>, operand: Node) -> bool {
        let call = skip_parentheses(self.ast, operand);
        if call.kind(self.ast) != SyntaxKind::CallExpression
            || is_call_chain(self.ast, call)
            || !self.has_matching_argument(call, f.reference)
        {
            return false;
        }
        let signature = self.get_effects_signature(call);
        if signature.is_nil() {
            return false;
        }
        let predicate = self.get_type_predicate_of_signature(signature);
        predicate.is_some()
            && matches!(
                self.pred(predicate).kind,
                TypePredicateKind::THIS | TypePredicateKind::IDENTIFIER
            )
    }

    /// The type of the reference of `f`, a `t` before it, where `read`, a
    /// variable or a property, is not `missed`: `t` without it where it is that
    /// reference, and all of it otherwise.
    fn type_but(&mut self, f: &mut FlowState<'a>, t: TypeId, read: Node, missed: Missed) -> TypeId {
        if !self.may_be_another(read, missed) {
            return self.narrow_type_by_truthiness(f, t, read, missed.is_truthy_in_the_pin());
        }
        if !self.is_matching_flow_reference(f, read) {
            return t;
        }
        self.filter_type(t, &mut |c: &mut Checker, member| {
            !c.is_boolean(member, missed)
        })
    }

    /// Whether `t` is the type of `value`.
    fn is_boolean(&self, t: TypeId, value: Missed) -> bool {
        match value {
            Missed::True => t == self.true_type || t == self.regular_true_type,
            Missed::False => t == self.false_type || t == self.regular_false_type,
        }
    }

    /// The condition that `name` stands for in a test, as TypeScript reads
    /// it (`narrow_type`): the first value of a constant of no written type,
    /// where the reference of `f` cannot have changed since.
    fn condition_named(&mut self, f: &mut FlowState<'a>, name: Node) -> Option<Node> {
        let ast = self.ast;
        if self.is_matching_flow_reference(f, name) || self.inline_level >= INLINED {
            return None;
        }
        let symbol = self.get_resolved_symbol(name);
        if !self.is_constant_variable(symbol) {
            return None;
        }
        let declaration = self.sym(symbol).value_declaration;
        (declaration.is_some()
            && is_variable_declaration(ast, declaration)
            && declaration.type_(ast).is_nil()
            && declaration.initializer(ast).is_some()
            && self.is_constant_reference(f.reference))
        .then(|| declaration.initializer(ast))
    }

    /// Whether the value of `expression` may be truthy and not `true`
    /// ([`Self::may_be_another`]).
    pub(super) fn may_be_truthy_and_not_true(&mut self, expression: Node) -> bool {
        self.may_be_another(expression, Missed::True)
    }

    /// Whether the value of `expression` may be falsy and not `false`.
    pub(super) fn may_be_falsy_and_not_false(&mut self, expression: Node) -> bool {
        self.may_be_another(expression, Missed::False)
    }

    /// Whether the value of `expression` may be another than `missed` of the
    /// same truth, by its form and the types of what it reads
    /// ([`Self::operand_may`]); kept by the expression once it is told.
    fn may_be_another(&mut self, expression: Node, missed: Missed) -> bool {
        let truth = missed.another();
        if let Some(&known) = self.left_ways.other_truths.get(&(expression, truth)) {
            return known;
        }
        let ast = self.ast;
        let mut is_told = true;
        let mut may = false;
        // (The expressions whose value may be that of the whole.)
        let mut pending = vec![expression];
        while let Some(at) = pending.pop() {
            if let Some(&known) = self.left_ways.other_truths.get(&(at, truth)) {
                if known {
                    may = true;
                    break;
                }
                continue;
            }
            // (One left open has no operand whose value is its own.)
            let stated = if self.is_left_open(at, truth) {
                Some(Stated::Untold)
            } else {
                self.pass_value(at, missed, &mut pending)
            };
            if let Some(stated) = stated {
                let other = self.operand_may(at, |_| stated, truth);
                may |= other.unwrap_or(true);
                is_told &= other.is_some();
            }
            if may {
                break;
            }
        }
        if is_told {
            self.left_ways.other_truths.insert((expression, truth), may);
        }
        may
    }

    /// Adds to `pending` the operands whose value may be that of
    /// `expression` where it is of the truth of `missed`; or gives the type
    /// stated for one that has no such operand, a `boolean` for a test.
    fn pass_value(
        &mut self,
        expression: Node,
        missed: Missed,
        pending: &mut Vec<Node>,
    ) -> Option<Stated> {
        let ast = self.ast;
        let stated = match expression.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression => {
                pending.push(expression.expression(ast));
                return None;
            }
            SyntaxKind::ConditionalExpression => {
                pending.push(expression.when_true(ast));
                pending.push(expression.when_false(ast));
                return None;
            }
            SyntaxKind::BinaryExpression => match expression.operator_token(ast).kind(ast) {
                SyntaxKind::CommaToken | SyntaxKind::EqualsToken => {
                    pending.push(expression.right(ast));
                    return None;
                }
                // (A truthy `&&`'s is the right one's, and so is a falsy
                // `||`'s.)
                operator @ (SyntaxKind::AmpersandAmpersandToken
                | SyntaxKind::AmpersandAmpersandEqualsToken
                | SyntaxKind::BarBarToken
                | SyntaxKind::BarBarEqualsToken
                | SyntaxKind::QuestionQuestionToken
                | SyntaxKind::QuestionQuestionEqualsToken) => {
                    let is_the_last = match operator {
                        SyntaxKind::AmpersandAmpersandToken
                        | SyntaxKind::AmpersandAmpersandEqualsToken => missed == Missed::True,
                        SyntaxKind::BarBarToken | SyntaxKind::BarBarEqualsToken => {
                            missed == Missed::False
                        }
                        _ => false,
                    };
                    if !is_the_last {
                        pending.push(expression.left(ast));
                    }
                    pending.push(expression.right(ast));
                    return None;
                }
                operator if is_test_operator(operator) => Stated::Type(self.boolean_type),
                _ => Stated::None,
            },
            SyntaxKind::PrefixUnaryExpression
                if expression.operator(ast) == SyntaxKind::ExclamationToken =>
            {
                Stated::Type(self.boolean_type)
            }
            SyntaxKind::TrueKeyword | SyntaxKind::FalseKeyword | SyntaxKind::DeleteExpression => {
                Stated::Type(self.boolean_type)
            }
            SyntaxKind::NullKeyword | SyntaxKind::VoidExpression => {
                Stated::Type(self.undefined_type)
            }
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                if !is_const_assertion(ast, expression) =>
            {
                self.type_written_as(expression.type_(ast))
            }
            _ => self.type_stated_of(expression),
        };
        Some(stated)
    }

    /// Whether a value of the type `stated` may be truthy and not `true`.
    pub(super) fn has_other_truth(&mut self, stated: TypeId) -> bool {
        self.has_another(stated, Missed::True, TypeFacts::TRUTHY)
    }

    /// Whether a value of the type `stated` may be falsy and not `false`.
    pub(super) fn has_other_falsity(&mut self, stated: TypeId) -> bool {
        self.has_another(stated, Missed::False, TypeFacts::FALSY)
    }

    /// Whether a value of the type `stated` may pass a test for `facts` and be
    /// another than `boolean`.
    fn has_another(&mut self, stated: TypeId, boolean: Missed, facts: TypeFacts) -> bool {
        let stated = self.get_base_constraint_or_type(stated);
        let passing = self.get_type_with_facts(stated, facts);
        let other = self.filter_type(passing, &mut |c: &mut Checker, member| {
            !c.is_boolean(member, boolean)
        });
        !self.ty(other).flags.intersects(TypeFlags::NEVER)
    }
}

/// Whether the value of a binary expression of `operator` is a `boolean`.
fn is_test_operator(operator: SyntaxKind) -> bool {
    matches!(
        operator,
        SyntaxKind::EqualsEqualsToken
            | SyntaxKind::ExclamationEqualsToken
            | SyntaxKind::EqualsEqualsEqualsToken
            | SyntaxKind::ExclamationEqualsEqualsToken
            | SyntaxKind::LessThanToken
            | SyntaxKind::LessThanEqualsToken
            | SyntaxKind::GreaterThanToken
            | SyntaxKind::GreaterThanEqualsToken
            | SyntaxKind::InstanceOfKeyword
            | SyntaxKind::InKeyword
    )
}

/// The operands of the chain of `operator` `test`, all but the last in
/// order, and the last.
fn operands_of(ast: &Ast, test: Node, operator: SyntaxKind) -> (Vec<Node>, Node) {
    let mut first = Vec::new();
    let mut at = test.left(ast);
    loop {
        let inner = skip_parentheses(ast, at);
        if inner.kind(ast) != SyntaxKind::BinaryExpression
            || inner.operator_token(ast).kind(ast) != operator
        {
            break;
        }
        first.push(inner.right(ast));
        at = inner.left(ast);
    }
    first.push(at);
    first.reverse();
    (first, test.right(ast))
}
