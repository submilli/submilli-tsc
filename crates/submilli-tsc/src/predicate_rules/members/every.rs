//! The calls of a guard's body by which TypeScript narrows the value itself
//! as what it holds is tested (INT-160, D-1020; PRF-110, D-1269): an array
//! by `every` and a guard of an element (`this is S[]`), and any value by a
//! guard or an assertion of a type that names a member. TypeScript keeps
//! that past a write of the member, the callback's first; the rule asks
//! which of them a write undoes (`writes`).
//!
//! What it does not own: what else a write undoes, and what writes
//! (`writes`, `writers`), and the walk itself
//! (`Checker::swap_left_out_tests`).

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
use crate::predicate_rules::writes::Around;
use crate::predicate_rules::{Proof, Rules, Subject};
use crate::prelude::{FlowNodeId, Node, SyntaxKind, TypeId, TypePredicateId, TypePredicateKind};

/// The calls that narrow a value by what it holds, in the flow of a body.
#[derive(Default)]
pub(in crate::predicate_rules) struct Tests {
    /// Each call of `every`, and the array it narrows where it is true.
    pub(in crate::predicate_rules) everies: Vec<(Node, Node)>,
    /// The first of them in a function called where it is written, in a class
    /// or in a parameter's default, if any is: the flow of the body runs
    /// through it, though nothing else in it is read, so what it narrows is
    /// not relied on.
    pub(in crate::predicate_rules) enclosed: Option<Node>,
    /// The calls of the guards and assertions of a type that names a member,
    /// each with that type.
    pub(in crate::predicate_rules) guards: Vec<(Node, TypeId)>,
    /// What the body's writes are asked about.
    pub(in crate::predicate_rules) around: Around,
}

impl Rules<'_, '_, '_> {
    /// The calls of the body of `function`, and of what is within it that its
    /// flow runs through, that narrow a value by what it holds; `around` is
    /// what its writes are asked about.
    pub(in crate::predicate_rules) fn tests_in(&mut self, function: Node, around: Around) -> Tests {
        let ast = self.ast;
        let mut tests = Tests {
            around,
            ..Tests::default()
        };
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
                tests.everies.push((node, array));
                // (The last in source order is met first.)
                if enclosed {
                    tests.enclosed = Some(node);
                }
            } else if let Some(ty) = self.guarded_by(node) {
                tests.guards.push((node, ty));
            }
            node.for_each_child(ast, |child| {
                stack.push((child, enclosed));
                false
            });
        }
        tests
    }

    /// The type that names a member of which `node` says a value is, where it is
    /// a call of a guard or an assertion of one.
    fn guarded_by(&mut self, node: Node) -> Option<TypeId> {
        if node.kind(self.ast) != SyntaxKind::CallExpression {
            return None;
        }
        let signature = self.checker.get_resolved_signature_exported(node);
        let predicate = self.checker.get_type_predicate_of_signature(signature);
        if predicate == TypePredicateId::NIL {
            return None;
        }
        let ty = self.checker.pred(predicate).t;
        (ty.is_some() && !self.names_no_member(ty)).then_some(ty)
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
    /// has its outcome, is of the type `ty` there by the tests of the value itself
    /// that no write undoes.
    pub(in crate::predicate_rules) fn is_narrowed(
        &mut self,
        proof: &mut Proof,
        held: TypeId,
        (function, subject): (Node, &Subject),
        (flow, condition): (FlowNodeId, Option<(Node, bool)>),
        ty: TypeId,
    ) -> bool {
        // (What is left without some tests is no narrower.)
        if !self.is_of(held, ty) {
            return false;
        }
        let undone = proof.undone();
        if undone.undoes_nothing() {
            return true;
        }
        let Some(held) =
            self.type_past_writes(undone, function, subject, subject.declared, flow, condition)
        else {
            return false;
        };
        if self.is_of(held, ty) {
            return true;
        }
        let mut types = self.types_by_each_guard(
            (&mut proof.guards, &proof.tests),
            function,
            (subject, proof.declared),
            (subject.declared, true),
            (flow, condition),
        );
        types.retain(|&shown| shown != subject.declared && shown != held);
        if types.is_empty() {
            return false;
        }
        types.push(held);
        self.joined(types).is_some_and(|held| self.is_of(held, ty))
    }

    /// Whether the guards that no write past them undoes, each asked apart,
    /// leave no value of the type `guarded` at the flow node of an exit that
    /// says that the value is none of `ty`, where a walk of them all leaves
    /// `left`.
    pub(in crate::predicate_rules) fn excluded_by_guards(
        &mut self,
        proof: &mut Proof,
        (function, subject): (Node, &Subject),
        (flow, condition): (FlowNodeId, Option<(Node, bool)>),
        (guarded, left, ty): (TypeId, TypeId, TypeId),
    ) -> bool {
        if proof.undone().undoes_nothing() {
            return false;
        }
        let mut types = self.types_by_each_guard(
            (&mut proof.guards, &proof.tests),
            function,
            (subject, proof.declared),
            (guarded, false),
            (flow, condition),
        );
        types.retain(|&shown| shown != guarded && shown != left);
        if types.is_empty() {
            return false;
        }
        types.push(left);
        let Some(left) = self.joined(types) else {
            return false;
        };
        let left = self.but_array_records(left, ty);
        self.is_never(left)
    }
}
