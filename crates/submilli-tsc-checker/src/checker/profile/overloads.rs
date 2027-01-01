//! An overload's compatibility with its implementation as a site of the
//! strict check (PRF-023, I-793): the rows of the strict assignability
//! (`method-parameter-variance`, O-23; the member and container rows) at
//! the relation a call through an overload runs. Row
//! `rest-and-overrides` (O-35) holds for a callback's signatures there,
//! not at the overload's own: a call through the overload is lowered to
//! the implementation's signature, whose slots its arguments fill, so no
//! rest is packed by the overload's type (D-936).
//!
//! A call that resolves to an overload runs the implementation's body with
//! the overload's arguments, so the pin checks that each overload is
//! compatible with its implementation (`checkFunctionOrConstructorSymbol`,
//! TS2394): the return types related either way, then the implementation's
//! erased signature assignable to the overload's, return types ignored
//! (`isImplementationCompatibleWithOverload` → `isSignatureAssignableTo`).
//! That relation is the pin's and runs no hook (`SignatureHooks::Pin`), so
//! `m(x: string | number): string; m(x: string): string { … }` passes a
//! number where the body reads a string, and `f(cb: (x: number) => number);
//! f(cb: (...xs: number[]) => number) { return cb(1, 2); }` calls a fixed
//! callback with more arguments than it declares.
//!
//! Where the pin finds every overload compatible, the strict check relates
//! each overload again with its type parameters kept (its canonical
//! signature, as the pin's `compareSignaturesRelated` relates a generic
//! target), from the implementation's (a generic one at the instance the
//! overload's infers, [`Checker::implementation_at`], or else at its base
//! signature), by the strict assignability's signature comparison
//! ([`Checker::strict_check_overloads`]); the first a hook rejects gets the
//! pin's TS2394 naming the hook's row, with the hook's reason and the
//! pin's note at the implementation. The return types keep the pin's
//! answer: the pin relates them either way, which a hook that turns one
//! way false does not decide. The pin's erasure takes a type parameter as
//! `any`, which every hook passes: `f<T extends number[]>(x: T): void;
//! f(x: (number | string)[]): void { x.push("s"); }` would let the body
//! push a string into the caller's `number[]`; a type parameter kept is
//! every value a call can pass, in every position (a callback's `(v: T)
//! => void` takes no `string` a body passes it, a `T[]` no `number` it
//! pushes; D-952). A generic implementation
//! is taken at the type arguments the overload's parameters infer for it,
//! as the pin's `compareSignaturesRelated` instantiates a generic source
//! (`instantiateSignatureInContextOf`): its body is parametric in them
//! (`f<V>(x: List<V>)` under `f(x: List<number>)` writes a `number` into
//! `x.data`, if anything), and an inferred type argument the strict check
//! rejects at its constraint is the constraint, as at a call (D-907):
//! `f<U extends unknown[]>(x: U)` under `f(x: number[])` pushes a string
//! into the caller's array.
//!
//! A failure no hook explains is row `overload-type-parameter-erasure`'s
//! (the operator's O-193, D-948; PRF-024, D-950, D-952): the pin's own
//! relation of the generic signatures, which its erasure skips, so a function's parameter at a
//! wider constraint (`h<T extends string | number>(x: T): void; h(x:
//! string): void { … }`, whose `h(1)` runs a body that reads a string) gets
//! the pin's TS2394 too, its chain the relation's own elaboration (`Types
//! of parameters 'x' and 'x' are incompatible.`). Only a generic pair can
//! fail so: of no type parameters, the strict relation of the pin's
//! signatures is the pin's, which held; of a circular constraint, which
//! the pin reports (TS2313), the pin's answer is kept.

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

use super::relations::{DeferredSite, Outcome, RunOf, Undecided};
use super::{SignatureHooks, Strictness};
use crate::diagnostics::Message;
use crate::prelude::*;
use smallvec::SmallVec;

/// Row `overload-type-parameter-erasure` (O-193).
const OVERLOAD_TYPE_PARAMETER_ERASURE: &str = "overload-type-parameter-erasure";

impl Checker<'_> {
    /// I-793: in `submilli` mode, the strict check of the overloads
    /// `overloads` of the implementation `implementation`, declared by
    /// `body`, that the pin finds compatible with it; where a hook is
    /// undecided, checked again when the file's check ends.
    pub(crate) fn strict_check_overloads(
        &mut self,
        body: Node,
        implementation: SignatureId,
        overloads: &[SignatureId],
    ) {
        if self.compiler_options.submilli_scope().is_none() {
            return;
        }
        if self.strict_check_overloads_at(body, implementation, overloads) == Outcome::Undecided {
            self.strict_check.deferred.push(DeferredSite::Overloads {
                body,
                implementation,
                overloads: overloads.to_vec(),
            });
        }
    }

    /// The strict check of [`Checker::strict_check_overloads`]: the first
    /// overload the strict relation rejects gets the pin's TS2394 (its
    /// diagnostic of `checkFunctionOrConstructorSymbol`, copied over the
    /// strict check so that the pin's function stays the pin's) naming the
    /// hook's row, with the hook's reason, or, where no hook explains the
    /// failure of a generic pair, row O-193's, with the relation's own
    /// elaboration; no other is checked, as the pin reports one; nothing is
    /// reported where a hook is undecided.
    pub(super) fn strict_check_overloads_at(
        &mut self,
        body: Node,
        implementation: SignatureId,
        overloads: &[SignatureId],
    ) -> Outcome {
        if self.defers_nested(body) {
            return Outcome::Undecided;
        }
        for &overload in overloads {
            if self.has_circular_type_parameter(overload) {
                continue;
            }
            let target = self.get_canonical_signature(overload);
            let Ok(source) = self.implementation_at(implementation, target) else {
                return Outcome::Undecided;
            };
            let run = self.run_strict_by(RunOf::Plain, |c| {
                c.strict_signature_assignable(source, target)
            });
            if run.related {
                continue;
            }
            if run.undecided {
                return Outcome::Undecided;
            }
            match self.implementation_at_base_relates(implementation, target) {
                Ok(true) => continue,
                Ok(false) => {}
                Err(Undecided) => return Outcome::Undecided,
            }
            let error_node = self.sig(overload).declaration;
            let (row, reason) = match run.fired {
                Some(fired) => (fired.row, Some(Rc::new(self.fired_reason(&fired)))),
                // (A defence: of no type parameters, the relation is the
                // pin's, which held.)
                None if self.sig(overload).type_parameters.is_empty()
                    && self.sig(implementation).type_parameters.is_empty() =>
                {
                    continue;
                }
                None => (
                    OVERLOAD_TYPE_PARAMETER_ERASURE,
                    self.strict_signature_elaboration(source, target, error_node),
                ),
            };
            let chain = ErrorChain {
                next: reason,
                message: diag::This_overload_signature_is_not_compatible_with_its_implementation_signature,
                args: args![],
            };
            let related = create_diagnostic_for_node(
                self.ast,
                body,
                diag::The_implementation_signature_is_declared_here,
                args![],
            );
            if let Some(diagnostic) = create_diagnostic_chain_from_error_chain(
                self.ast,
                Some(&chain),
                error_node,
                &[related],
            ) {
                self.report_strict(vec![diagnostic], row, None);
            }
            return Outcome::Reported;
        }
        Outcome::Held
    }

    /// Whether a type parameter of `overload` has a circular constraint
    /// (`T extends U, U extends T`), which the pin reports (TS2313): the
    /// site keeps the pin's answer there, no relation of a constraint it
    /// cannot resolve adding a second error.
    fn has_circular_type_parameter(&mut self, overload: SignatureId) -> bool {
        let type_parameters: SmallVec<[TypeId; 8]> =
            self.sig(overload).type_parameters.iter().copied().collect();
        type_parameters
            .into_iter()
            .any(|type_parameter| !self.has_non_circular_base_constraint(type_parameter))
    }

    /// Whether a generic implementation at its base signature
    /// (`getBaseSignature`: each type parameter at its constraint, an
    /// instance its body is checked for) takes the overload `overload`'s
    /// parameters by the strict relation, where its instance the overload
    /// infers does not: `f(x: string, y: number)` over `f<T extends string
    /// | number>(x: T, y: T)` infers `T` as `string`, though the
    /// implementation at `string | number` takes every call (behavior and
    /// rust review round 2). A hook's failure there is no relation, an
    /// undecided hook `Undecided`; of no type parameters, `false` (the
    /// implementation is its own base).
    fn implementation_at_base_relates(
        &mut self,
        implementation: SignatureId,
        overload: SignatureId,
    ) -> Result<bool, Undecided> {
        if self.sig(implementation).type_parameters.is_empty() {
            return Ok(false);
        }
        let source = self.get_base_signature(implementation);
        let run = self.run_strict_by(RunOf::Plain, |c| {
            c.strict_signature_assignable(source, overload)
        });
        if run.undecided {
            return Err(Undecided);
        }
        Ok(run.related)
    }

    /// The implementation `implementation` as the overload `overload` (its
    /// canonical signature, its type parameters kept) calls it: a generic one at the type arguments the
    /// overload's parameters (and result) infer for it
    /// (`instantiateSignatureInContextOf`, as the pin's
    /// `compareSignaturesRelated` instantiates a generic source), each that
    /// the strict check does not relate to its constraint taken as the
    /// constraint (`strict_inferred_instance`, D-907); `Undecided` where a
    /// hook is.
    fn implementation_at(
        &mut self,
        implementation: SignatureId,
        overload: SignatureId,
    ) -> Result<SignatureId, Undecided> {
        if self.sig(implementation).type_parameters.is_empty() {
            return Ok(implementation);
        }
        let instance = self.instantiate_signature_in_context_of(
            implementation,
            overload,
            InferenceContextId::NIL,
            None,
        );
        let generic = self.sig(instance).target;
        let mapper = self.sig(instance).mapper;
        if generic.is_nil() || mapper.is_nil() {
            return Ok(instance);
        }
        Ok(self
            .strict_inferred_instance((Node::NIL, generic), mapper)?
            .unwrap_or(instance))
    }

    /// The pin's `isSignatureAssignableTo(source, target, true)` by a
    /// strict relater of assignability, with its signature hooks: whether
    /// `source` is assignable to `target`, return types ignored. A relation
    /// the relater gave up on (its complexity) holds, as no hook explains
    /// it.
    fn strict_signature_assignable(&mut self, source: SignatureId, target: SignatureId) -> bool {
        self.strict_signature_related(source, target, None).0
    }

    /// The elaboration of the failed relation of
    /// [`Checker::strict_signature_assignable`] from `source` to `target`,
    /// reported at `error_node`: the chain the relater reports (`Types of
    /// parameters 'x' and 'x' are incompatible.`, and its parts), in a run
    /// of the strict check of its own; none where it reports nothing.
    fn strict_signature_elaboration(
        &mut self,
        source: SignatureId,
        target: SignatureId,
        error_node: Node,
    ) -> Option<Rc<ErrorChain>> {
        let mut chain = None;
        self.run_strict_by(RunOf::Plain, |c| {
            let (related, reported) = c.strict_signature_related(source, target, Some(error_node));
            chain = reported;
            related
        });
        chain
    }

    /// [`Checker::strict_signature_assignable`], reported at `error_node`
    /// where it is some: whether `source` is assignable to `target`, and
    /// the chain of errors the relation reported.
    fn strict_signature_related(
        &mut self,
        source: SignatureId,
        target: SignatureId,
        error_node: Option<Node>,
    ) -> (bool, Option<Rc<ErrorChain>>) {
        let relation = self
            .relater_relation(RelationKind::Assignable, Strictness::Strict)
            .clone();
        // (A relation or a pooled relater borrowed here would be a defect
        // of the caller; the relation then keeps the pin's answer.)
        let Ok(relation_size) = relation.try_borrow().map(|relation| relation.size()) else {
            return (true, None);
        };
        let r = self.get_relater();
        if let Ok(mut rb) = r.try_borrow_mut() {
            rb.kind = RelationKind::Assignable;
            rb.error_node = error_node.unwrap_or(Node::NIL);
            rb.relation_count = 16_000_000_i32.saturating_sub(relation_size) / 8;
            rb.strictness = Strictness::Strict;
        } else {
            // (Not given back: the pool's `put_relater` borrows it.)
            return (true, None);
        }
        let relater = r.clone();
        let compare_types: TypeComparer = Rc::new(
            move |c: &mut Checker, source: TypeId, target: TypeId, report_errors: bool| {
                c.is_related_to_ex(
                    &relater,
                    source,
                    target,
                    RecursionFlags::BOTH,
                    report_errors,
                    None, /*headMessage*/
                    IntersectionState::NONE,
                )
            },
        );
        let reporting = r.clone();
        let mut report = |c: &mut Checker, message: &'static Message, args: Vec<String>| {
            c.report_error(&reporting, message, args);
        };
        let saved = self.strict_check.overload_pair.replace((source, target));
        let related = self.compare_signatures_related(
            source,
            target,
            SignatureCheckMode::IGNORE_RETURN_TYPES,
            error_node.is_some(), /*reportErrors*/
            error_node.is_some().then_some(&mut report as ErrorReporter),
            compare_types,
            MapperId::NIL,
            SignatureHooks::Assignable,
        ) != Ternary::FALSE;
        self.strict_check.overload_pair = saved;
        let (overflow, chain) = r
            .try_borrow_mut()
            .map_or((true, None), |mut rb| (rb.overflow, rb.error_chain.take()));
        self.put_relater(r);
        (related || overflow, chain)
    }
}
