//! A `case` of a `switch (true)` that did not run (PRF-035, D-1118), in
//! `submilli` mode, row `switch-true-truthy-case` (O-212): TypeScript
//! narrows past it as past an `if`, by its test being falsy, though the
//! clause runs where the test is `true` itself, so a truthy one that is
//! another value (`case (b || q):` of a string `q`) runs none.
//!
//! So a test whose value is a `boolean`, or `null` or `undefined`, narrows as
//! in TypeScript; and one whose value may be another truthy one narrows by
//! each part that tells: of an `&&` and an `||` the ways of its operands, of
//! a variable or a property that is the test itself the type but `true`.
//!
//! What it does not own: the clause that does run, which TypeScript's
//! narrowing gets right, as `true` is truthy; and the types stated for what
//! a test reads ([`super::stated_types`]).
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
        if self.compiler_options.submilli_scope().is_none()
            || f.is_the_pins()
            || !self.may_be_truthy_and_not_true(test)
        {
            return self.narrow_type(f, t, test, false);
        }
        self.meet_test_end(f, t, (test, test), false, EndKind::CaseValue);
        self.narrow_type_by_not_true(f, t, test)
    }

    /// The type of the reference of `f`, a `t` before it, where the value of
    /// `test` is not `true`. (It goes as deep as the parentheses, constants
    /// and right operands of the test nest, as `narrow_type` does.)
    fn narrow_type_by_not_true(&mut self, f: &mut FlowState<'a>, t: TypeId, test: Node) -> TypeId {
        let ast = self.ast;
        if !self.may_be_truthy_and_not_true(test) {
            return self.narrow_type(f, t, test, false);
        }
        match test.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression => {
                self.narrow_type_by_not_true(f, t, test.expression(ast))
            }
            SyntaxKind::Identifier => match self.condition_named(f, test) {
                Some(condition) => {
                    let level = self.inline_level;
                    self.inline_level = level.saturating_add(1);
                    let narrowed = self.narrow_type_by_not_true(f, t, condition);
                    self.inline_level = level;
                    narrowed
                }
                None => self.type_but_true(f, t, test),
            },
            SyntaxKind::ThisKeyword
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression => self.type_but_true(f, t, test),
            // (A call tells of what it is given by a guard, a `boolean`.)
            SyntaxKind::CallExpression => self.narrow_type(f, t, test, false),
            SyntaxKind::BinaryExpression => {
                let operator = test.operator_token(ast).kind(ast);
                match operator {
                    SyntaxKind::CommaToken => self.narrow_type_by_not_true(f, t, test.right(ast)),
                    SyntaxKind::AmpersandAmpersandToken => self.narrow_type_past_and(f, t, test),
                    SyntaxKind::BarBarToken => self.narrow_type_past_or(f, t, test),
                    SyntaxKind::EqualsToken
                    | SyntaxKind::BarBarEqualsToken
                    | SyntaxKind::AmpersandAmpersandEqualsToken
                    | SyntaxKind::QuestionQuestionEqualsToken => {
                        let written = (test, operator);
                        let past_right =
                            if self.right_side_is_silent(f, t, written, Outcome::NotTrue) {
                                t
                            } else {
                                self.narrow_type_by_not_true(f, t, test.right(ast))
                            };
                        self.type_but_true(f, past_right, test.left(ast))
                    }
                    _ => t,
                }
            }
            _ => t,
        }
    }

    /// [`Self::narrow_type_by_not_true`] of the chain of `&&` `test`: one of
    /// its operands is falsy, or the last is not `true`.
    fn narrow_type_past_and(&mut self, f: &mut FlowState<'a>, t: TypeId, test: Node) -> TypeId {
        let (first, last) = operands_of(self.ast, test, SyntaxKind::AmpersandAmpersandToken);
        let mut held = Vec::with_capacity(first.len());
        for operand in first {
            // (A step of the walk each, as the pin's node of each is.)
            self.charge_loop_step(FlowFlags::CONDITION, 0);
            held.push(self.narrow_type(f, t, operand, false));
        }
        held.push(self.narrow_type_by_not_true(f, t, last));
        self.get_union_type(&held)
    }

    /// [`Self::narrow_type_by_not_true`] of the chain of `||` `test`: its
    /// value is that of the first operand that is truthy, or the last's.
    fn narrow_type_past_or(&mut self, f: &mut FlowState<'a>, t: TypeId, test: Node) -> TypeId {
        let (first, last) = operands_of(self.ast, test, SyntaxKind::BarBarToken);
        let mut rest = t;
        let mut held = Vec::with_capacity(first.len());
        for operand in first {
            self.charge_loop_step(FlowFlags::CONDITION, 0);
            if self.may_be_truthy_and_not_true(operand) && !self.is_guard(f, operand) {
                let past = self.narrow_type(f, rest, operand, true);
                held.push(past);
                // (What is left past it is of the same members at most.)
                if past == rest {
                    return self.get_union_type(&held);
                }
            }
            rest = self.narrow_type(f, rest, operand, false);
        }
        held.push(self.narrow_type_by_not_true(f, rest, last));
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
    /// variable or a property, is not `true`: `t` without it where it is that
    /// reference, and all of it otherwise.
    fn type_but_true(&mut self, f: &mut FlowState<'a>, t: TypeId, read: Node) -> TypeId {
        if !self.may_be_truthy_and_not_true(read) {
            return self.narrow_type_by_truthiness(f, t, read, false);
        }
        if !self.is_matching_flow_reference(f, read) {
            return t;
        }
        self.filter_type(t, &mut |c: &mut Checker, member| !c.is_true(member))
    }

    /// Whether `t` is `true`.
    fn is_true(&self, t: TypeId) -> bool {
        t == self.true_type || t == self.regular_true_type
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

    /// Whether the value of `expression` may be truthy and not `true`, by its
    /// form and the types of what it reads ([`Self::operand_may`]); kept by the
    /// expression once it is told.
    pub(super) fn may_be_truthy_and_not_true(&mut self, expression: Node) -> bool {
        if let Some(&known) = self.left_ways.other_truths.get(&expression) {
            return known;
        }
        let ast = self.ast;
        let mut is_told = true;
        let mut may = false;
        // (The expressions whose value may be that of the whole.)
        let mut pending = vec![expression];
        while let Some(at) = pending.pop() {
            if let Some(&known) = self.left_ways.other_truths.get(&at) {
                if known {
                    may = true;
                    break;
                }
                continue;
            }
            // (One left open has no operand whose value is its own.)
            let stated = if self.is_left_open(at, Truth::Other) {
                Some(Stated::Untold)
            } else {
                self.pass_value(at, &mut pending)
            };
            if let Some(stated) = stated {
                let other = self.operand_may(at, |_| stated, Truth::Other);
                may |= other.unwrap_or(true);
                is_told &= other.is_some();
            }
            if may {
                break;
            }
        }
        if is_told {
            self.left_ways.other_truths.insert(expression, may);
        }
        may
    }

    /// Adds to `pending` the operands whose value may be that of
    /// `expression`; or gives the type stated for one that has no such
    /// operand, a `boolean` for a test.
    fn pass_value(&mut self, expression: Node, pending: &mut Vec<Node>) -> Option<Stated> {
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
                SyntaxKind::CommaToken
                | SyntaxKind::EqualsToken
                | SyntaxKind::AmpersandAmpersandToken
                | SyntaxKind::AmpersandAmpersandEqualsToken => {
                    pending.push(expression.right(ast));
                    return None;
                }
                SyntaxKind::BarBarToken
                | SyntaxKind::QuestionQuestionToken
                | SyntaxKind::BarBarEqualsToken
                | SyntaxKind::QuestionQuestionEqualsToken => {
                    pending.push(expression.left(ast));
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
        let stated = self.get_base_constraint_or_type(stated);
        let truthy = self.get_type_with_facts(stated, TypeFacts::TRUTHY);
        let other = self.filter_type(truthy, &mut |c: &mut Checker, member| !c.is_true(member));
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
