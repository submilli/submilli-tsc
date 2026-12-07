//! The detectors of the causes of a predicate a function of the script
//! writes (`docs/divergences.md` §7): `assertion-predicates` and
//! `guard-false-branch` (both `Proposed`, INT-036).
//!
//! TypeScript holds no function to the predicate it writes: every read
//! a call of it narrows is typed by what the signature says, whoever
//! calls it and through whatever type (its own name, a function type or
//! an interface's method it is held at, of the script or of a package,
//! or a function that calls it and whose predicate TypeScript infers
//! from that call). So a detector's site is the function that writes
//! the predicate, not a call or a read.

use submilli_front_end::compiler_error::CompilerFailure;

use super::{Cause, Scan};
use crate::prelude::{
    ContextFlags, Node, SignatureKind, SyntaxKind, TypeId, TypePredicateId, TypePredicateKind,
};

impl Scan<'_, '_> {
    /// `assertion-predicates` (`Proposed`): a function of the script
    /// whose signature is an assertion (`asserts x is T`, `asserts x`;
    /// of `this` too, which the lowering writes with its `This` subject,
    /// D-751).
    /// TypeScript types the reads after a call of it by what it asserts,
    /// which nothing holds its body to; the row's rule would.
    ///
    /// `guard-false-branch` (`Proposed`): a function of the script whose
    /// signature is a type guard (`x is T`) that is not the predicate
    /// TypeScript infers from its body (`getTypePredicateFromBody`: of
    /// that parameter, that type, true for exactly the values of the
    /// type). TypeScript takes the guard's type out of a read where the
    /// guard returned false, and such a guard may return false for a
    /// value of its type (`x is string` of `typeof x === "string" &&
    /// x.length < 3`); the row's rule would hold the body to the test.
    /// (It may return true for a value outside its type too, which row
    /// `user-predicates`, O-43, ends.) A guard TypeScript infers is the
    /// test itself, and one a package declares is its declaration's, as
    /// every declared type is. (A guard of `this`, `this is T`, is none
    /// TypeScript infers: a site, of a function the lowering writes with
    /// the predicate's `This` subject, D-751.)
    ///
    /// The site is the predicate the function writes. A function
    /// TypeScript infers a guard for from a call of such a guard (`(x) =>
    /// isShort(x)`) is no site: the script holds `isShort`, which is.
    pub(super) fn written_predicates(&mut self) -> Result<(), CompilerFailure> {
        let functions: Vec<Node> = self
            .nodes
            .iter()
            .copied()
            .filter(|node| {
                matches!(
                    node.kind(self.ast),
                    SyntaxKind::FunctionDeclaration
                        | SyntaxKind::FunctionExpression
                        | SyntaxKind::ArrowFunction
                        | SyntaxKind::MethodDeclaration
                )
            })
            .collect();
        for function in functions {
            // (A signature with no body is an overload's: its
            // implementation is the function.)
            if function.body(self.ast).is_nil() {
                continue;
            }
            let signature = self.checker.get_signature_from_declaration(function);
            let predicate = self.checker.get_type_predicate_of_signature(signature);
            if predicate == TypePredicateId::NIL {
                continue;
            }
            let (kind, index, asserted) = {
                let predicate = self.checker.pred(predicate);
                (predicate.kind, predicate.parameter_index, predicate.t)
            };
            // (A defence, the function: an assertion is written, and so
            // is a guard that is not its body's.)
            let written = function.type_(self.ast);
            let site = if written.is_some() { written } else { function };
            let asserts = kind == TypePredicateKind::ASSERTS_IDENTIFIER
                || kind == TypePredicateKind::ASSERTS_THIS;
            if asserts {
                self.found(
                    Cause::AssertionPredicates,
                    site,
                    "the reads after a call of this function are typed by what it asserts"
                        .to_string(),
                )?;
            } else if !self.is_inferred_from_body(function, index, asserted) {
                self.found(
                    Cause::GuardFalseBranch,
                    site,
                    "this guard is not the test of its body: a read where it returned false is typed without its type".to_string(),
                )?;
            }
        }
        Ok(())
    }

    /// `guard-false-branch`, the other way a guard is not the test of
    /// what a call of it reads: an expression of the script whose type is
    /// a function type of a type guard, taken at a function type (a
    /// declared type, a parameter's, a member's) whose guard asserts
    /// another type. TypeScript takes a guard of a narrower type at one
    /// of a wider (`x is "a"` at `x is string`: a predicate's type is
    /// covariant), and a call through the wider one takes the wider type
    /// out of a read where the guard returned false for a value of it.
    /// The site is the expression.
    ///
    /// (An expression is read against the type it is taken at, its
    /// contextual type: a value of an object or an array type that holds
    /// such a function, taken at a wider such type, is not read.)
    pub(super) fn guards_taken_at_another_type(&mut self) -> Result<(), CompilerFailure> {
        for node in self.nodes.clone() {
            let Some(facts) = self.facts(node) else {
                continue;
            };
            let Some(own) = self.guarded_type(facts.ty) else {
                continue;
            };
            let taken_at = self.checker.get_contextual_type(node, ContextFlags::NONE);
            let Some(at) = self.guarded_type(taken_at) else {
                continue;
            };
            if !self.checker.is_type_identical_to(own, at) {
                let (own, at) = (
                    self.checker.type_to_string(own),
                    self.checker.type_to_string(at),
                );
                self.found(
                    Cause::GuardFalseBranch,
                    node,
                    format!("a guard of `{own}` is taken at a guard of `{at}`"),
                )?;
            }
        }
        Ok(())
    }

    /// The type the guard of `t` asserts, where `t` (or what of it is not
    /// `undefined` or `null`: an optional member's type) is a function
    /// type whose signature (its first: a script's function has one) is a
    /// type guard of a parameter. An assertion's type is none: a narrower
    /// assertion taken at a wider one asserts what holds. No type (an
    /// expression taken at none: a callee) is none, and is given to no
    /// query of the checker's.
    fn guarded_type(&mut self, t: TypeId) -> Option<TypeId> {
        if t.is_nil() {
            return None;
        }
        let t = self.checker.get_non_nullable_type(t);
        let signatures = self.checker.get_signatures_of_type(t, SignatureKind::CALL);
        let signature = signatures.iter().next()?;
        let predicate = self.checker.get_type_predicate_of_signature(*signature);
        if predicate == TypePredicateId::NIL {
            return None;
        }
        let predicate = self.checker.pred(predicate);
        (predicate.kind == TypePredicateKind::IDENTIFIER).then_some(predicate.t)
    }

    /// Whether TypeScript infers from the body of `function` the
    /// predicate of the parameter at `index` that asserts `asserted`.
    fn is_inferred_from_body(&mut self, function: Node, index: i32, asserted: TypeId) -> bool {
        let inferred = self.checker.get_type_predicate_from_body(function);
        if inferred == TypePredicateId::NIL {
            return false;
        }
        let (inferred_index, inferred_type) = {
            let inferred = self.checker.pred(inferred);
            (inferred.parameter_index, inferred.t)
        };
        inferred_index == index && self.checker.is_type_identical_to(inferred_type, asserted)
    }
}
