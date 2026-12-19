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
//! each overload's base signature again (its type parameters at their
//! constraints, `getBaseSignature`), from the implementation's (a generic
//! one at the instance the overload's infers,
//! [`Checker::implementation_at`]), by the strict assignability's
//! signature comparison
//! ([`Checker::strict_check_overloads`]); the first a hook rejects gets the
//! pin's TS2394 naming the hook's row, with the hook's reason and the
//! pin's note at the implementation. The return types keep the pin's
//! answer: the pin relates them either way, which a hook that turns one
//! way false does not decide. The pin's erasure takes a type parameter as
//! `any`, which every hook passes: `f<T extends number[]>(x: T): void;
//! f(x: (number | string)[]): void { x.push("s"); }` would let the body
//! push a string into the caller's `number[]`; at its constraint the
//! overload's parameter is what a call can pass. A generic implementation
//! is taken at the type arguments the overload's parameters infer for it,
//! as the pin's `compareSignaturesRelated` instantiates a generic source
//! (`instantiateSignatureInContextOf`): its body is parametric in them
//! (`f<V>(x: List<V>)` under `f(x: List<number>)` writes a `number` into
//! `x.data`, if anything), and an inferred type argument the strict check
//! rejects at its constraint is the constraint, as at a call (D-907):
//! `f<U extends unknown[]>(x: U)` under `f(x: number[])` pushes a string
//! into the caller's array.

use super::relations::{DeferredSite, Outcome, RunOf, Undecided};
use super::{SignatureHooks, Strictness};
use crate::prelude::*;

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
    /// overload a hook rejects gets the pin's TS2394 (its diagnostic of
    /// `checkFunctionOrConstructorSymbol`, copied over the strict check so
    /// that the pin's function stays the pin's) naming the hook's row, and
    /// no other is checked, as the pin reports one; nothing is reported
    /// where a hook is undecided.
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
            let base_overload = self.get_base_signature(overload);
            let Ok(source) = self.implementation_at(implementation, base_overload) else {
                return Outcome::Undecided;
            };
            let run = self.run_strict_by(RunOf::Plain, |c| {
                c.strict_signature_assignable(source, base_overload)
            });
            if run.related {
                continue;
            }
            if run.undecided {
                return Outcome::Undecided;
            }
            // (A failure no hook explains is not reported.)
            let Some(fired) = run.fired else {
                continue;
            };
            let error_node = self.sig(overload).declaration;
            let chain = ErrorChain {
                next: Some(Rc::new(self.fired_reason(&fired))),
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
                self.report_strict(vec![diagnostic], fired.row, None);
            }
            return Outcome::Reported;
        }
        Outcome::Held
    }

    /// The implementation `implementation` as the overload `overload` (a
    /// base signature) calls it: a generic one at the type arguments the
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
            .strict_inferred_instance(generic, mapper)?
            .unwrap_or(instance))
    }

    /// The pin's `isSignatureAssignableTo(source, target, true)` by a
    /// strict relater of assignability, with its signature hooks: whether
    /// `source` is assignable to `target`, return types ignored. A relation
    /// the relater gave up on (its complexity) holds, as no hook explains
    /// it.
    fn strict_signature_assignable(&mut self, source: SignatureId, target: SignatureId) -> bool {
        let relation = self
            .relater_relation(RelationKind::Assignable, Strictness::Strict)
            .clone();
        // (A relation or a pooled relater borrowed here would be a defect
        // of the caller; the relation then keeps the pin's answer.)
        let Ok(relation_size) = relation.try_borrow().map(|relation| relation.size()) else {
            return true;
        };
        let r = self.get_relater();
        if let Ok(mut rb) = r.try_borrow_mut() {
            rb.kind = RelationKind::Assignable;
            rb.error_node = Node::NIL;
            rb.relation_count = 16_000_000_i32.saturating_sub(relation_size) / 8;
            rb.strictness = Strictness::Strict;
        } else {
            // (Not given back: the pool's `put_relater` borrows it.)
            return true;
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
        let saved = self.strict_check.overload_pair.replace((source, target));
        let related = self.compare_signatures_related(
            source,
            target,
            SignatureCheckMode::IGNORE_RETURN_TYPES,
            false, /*reportErrors*/
            None,
            compare_types,
            MapperId::NIL,
            SignatureHooks::Assignable,
        ) != Ternary::FALSE;
        self.strict_check.overload_pair = saved;
        let overflow = r.try_borrow().map_or(true, |rb| rb.overflow);
        self.put_relater(r);
        related || overflow
    }
}
