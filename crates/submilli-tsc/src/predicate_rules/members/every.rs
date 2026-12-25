//! What a guard's exit is without the body's `every` (INT-160, D-1020):
//! TypeScript narrows an array by `every` and a guard of an element (`this
//! is S[]`), and keeps that past a write of an element, the callback's
//! first. So where the body may write, an exit's type is the one a flow
//! walk gives with those calls left out ([`Rules::is_narrowed`]): a body
//! that calls `every` on its way to `false` (`log.push(v.every(isText));
//! return false;`) is a guard by its other tests.
//!
//! And in any body such a type is as true as the narrower one: an
//! `unknown[]` that `every` narrows to a `string[]` on the way is still the
//! `unknown[]` its guard says, which no `string[]` is (O-20).
//!
//! What it does not own: what else a write undoes (`members`, which shows
//! nothing of a body that writes), what writes (`writers`), and the walk
//! itself (`Checker::swap_left_out_calls`).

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

use crate::ast::{
    get_immediately_invoked_function_expression, is_access_expression, is_class_like,
    is_function_like, skip_parentheses,
};
use crate::predicate_rules::{MembersRead, Rules, Subject};
use crate::prelude::{
    FlowNodeId, LeftOutCalls, Node, SyntaxKind, TypeId, TypePredicateId, TypePredicateKind,
};

/// The calls of `every` that narrow an array in the flow of a body.
#[derive(Default)]
pub(super) struct Everies {
    /// Each call, and the array it narrows where it is true.
    pub(super) narrowed: Vec<(Node, Node)>,
    /// The first in a function called where it is written, in a class or in a
    /// parameter's default, if any is: the flow of the body runs through it,
    /// though nothing else in it is read, so what it narrows is not relied on.
    pub(super) enclosed: Option<Node>,
}

impl Rules<'_, '_, '_> {
    /// What the body of `function` reads of `subject`, read at once where it
    /// calls an `every` by which TypeScript narrows an array.
    pub(in crate::predicate_rules) fn members_by_every(
        &mut self,
        function: Node,
        subject: &Subject,
    ) -> MembersRead {
        let everies = self.everies_in(function);
        (!everies.narrowed.is_empty()).then(|| self.members_of(function, subject))
    }

    /// The calls of `every` in the body of `function`, and in what is within
    /// it that its flow runs through.
    pub(super) fn everies_in(&mut self, function: Node) -> Everies {
        let ast = self.ast;
        let mut everies = Everies::default();
        // Each node, and whether it is enclosed in a function or class.
        // (A parameter's default runs before the body, in its flow.)
        let mut stack = vec![(function.body(ast), false)];
        stack.extend(function.parameters(ast).iter().map(|part| (part, true)));
        while let Some((node, enclosed)) = stack.pop() {
            let is_function = is_function_like(ast, node);
            if is_function && get_immediately_invoked_function_expression(ast, node).is_nil() {
                continue;
            }
            let enclosed = enclosed || is_function || is_class_like(ast, node);
            if let Some(array) = self.narrowed_by_every(node) {
                everies.narrowed.push((node, array));
                // (The last in source order is met first.)
                if enclosed {
                    everies.enclosed = Some(node);
                }
            }
            node.for_each_child(ast, |child| {
                stack.push((child, enclosed));
                false
            });
        }
        everies
    }

    /// The array that `node` narrows where it is true: a call of the
    /// prelude's `every` (its one method that says what `this` is) with a
    /// type guard of an element, however its name is written.
    fn narrowed_by_every(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::CallExpression {
            return None;
        }
        let callee = skip_parentheses(ast, node.expression(ast));
        if !is_access_expression(ast, callee) {
            return None;
        }
        let signature = self.checker.get_resolved_signature_exported(node);
        let predicate = self.checker.get_type_predicate_of_signature(signature);
        if predicate == TypePredicateId::NIL
            || self.checker.pred(predicate).kind != TypePredicateKind::THIS
        {
            return None;
        }
        let declaration = self.checker.sig(signature).declaration;
        (declaration.is_nil() || self.checker.is_prelude_declaration(declaration))
            .then(|| callee.expression(ast))
    }

    /// Whether the value `subject` in `function`, which TypeScript narrows to
    /// `held` at the flow node of an exit past which its expression, if any,
    /// is `true`, is of the type `ty` there by the tests of the value itself:
    /// by that type, unless an `every` may have given it that a write undoes or
    /// whose body is not read,
    /// or by the one it has without any (`members` is what the body reads).
    pub(in crate::predicate_rules) fn is_narrowed(
        &mut self,
        members: &mut MembersRead,
        held: TypeId,
        (function, subject): (Node, &Subject),
        (flow, value): (FlowNodeId, Option<Node>),
        ty: TypeId,
    ) -> bool {
        let (everies, may_be_undone) = match members {
            Some(Ok(members)) => (&mut members.everies, members.enclosed.is_some()),
            Some(Err(unread)) => (&mut unread.everies, true),
            None => return self.is_of(held, ty),
        };
        if everies.is_empty() {
            return self.is_of(held, ty);
        }
        if !may_be_undone && self.is_of(held, ty) {
            return true;
        }
        let condition = value.map(|value| (value, true));
        self.without(everies, |rules| {
            rules.type_at(function, subject, subject.declared, flow, condition)
        })
        .is_some_and(|held| self.is_of(held, ty))
    }

    /// Where the value, which TypeScript narrows to `held`, is of the type `ty`
    /// so, the first call of `every` that is where nothing else is read, for
    /// which that type is not relied on (another call may have given it).
    pub(in crate::predicate_rules) fn enclosed_every(
        &mut self,
        members: &MembersRead,
        held: TypeId,
        ty: TypeId,
    ) -> Option<Node> {
        let enclosed = match members {
            Some(Ok(members)) => members.enclosed,
            Some(Err(unread)) => unread.enclosed,
            None => None,
        }?;
        self.is_of(held, ty).then_some(enclosed)
    }

    /// What `ask` tells where the calls `everies` narrow nothing.
    pub(super) fn without<T>(
        &mut self,
        everies: &mut LeftOutCalls,
        ask: impl FnOnce(&mut Self) -> T,
    ) -> T {
        self.checker.swap_left_out_calls(everies);
        let told = ask(self);
        self.checker.swap_left_out_calls(everies);
        told
    }
}
