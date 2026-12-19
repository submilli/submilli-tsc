//! Row `shared-type-parameter-assignment` (the operator's O-185, D-920;
//! PRF-021, D-935), a hook of the strict assignability (D-906).
//!
//! TypeScript relates a signature of no type parameters of its own to a
//! generic one with the generic signature's type parameters as they are
//! (`compareSignaturesRelated` instantiates only a generic source): a
//! function declared where a generic function's `T` is in scope and typed
//! with it (`const f = (y: T): T => x` inside `function id<T>(x: T): T`)
//! is assignable to `typeof id`, though a call of the generic type
//! instantiates its `T` anew (`b("s")` of `const b: typeof id = f` is
//! typed `string` and returns `id`'s `x`). In the strict assignability,
//! such a target is related as a signature of fresh type parameters of its
//! own (its instance at clones of them, as the pin's
//! `instantiateSignature` makes for a generic source): a source that holds
//! one of the target's type parameters free then relates it to another
//! type parameter, and fails; a source that holds none relates as the
//! pin's, the clones standing for the originals. Where the relation to
//! the fresh instance fails and the pin's own relation of the pair holds,
//! the row fired.
//!
//! What it does not own: a function literal typed by the generic
//! signature itself, which takes its type parameters as its own
//! (`assignContextualParameterTypes`) and is row
//! `shared-contextual-type-parameters`' (O-143, STC0073, a rule after the
//! check); a cast's proof (D-919) and the comparability, which keep the
//! pin's answer.
//!
//! The module is Submilli's, with no counterpart in the pin; its hook's
//! call in the pin's code is marked and listed in `docs/interventions.md`.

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

use super::SignatureHooks;
use super::relations::FiredArgs;
use crate::prelude::*;

/// Row `shared-type-parameter-assignment` (O-185).
pub(super) const SHARED_TYPE_PARAMETER_ASSIGNMENT: &str = "shared-type-parameter-assignment";

impl Checker<'_> {
    /// The signature the strict assignability, of `hooks`, relates the
    /// source `source` to in place of `target` (row
    /// `shared-type-parameter-assignment`, O-185): where `source` has no
    /// type parameters of its own and `target` has, `target`'s instance at
    /// fresh clones of its type parameters, made once per target
    /// signature; else none, and `target` is related as the pin relates
    /// it. A target declared with no body (a function type, a method
    /// signature, an overload) has type parameters no value is declared
    /// in the scope of: a source holds one only as an inference gives it
    /// (`const g: <U>(u: U) => U = pipe(id)`, whose call infers `pipe`'s
    /// type arguments from `g`'s `U`), which is row
    /// `generic-value-conversions`' (STC0036), not this row's. A target of
    /// no declaration is a class's default construct signature
    /// (`getDefaultConstructSignatures`), whose type parameters are the
    /// class's, scoping its members' values: the row's.
    pub(crate) fn hook_shared_type_parameters(
        &mut self,
        hooks: SignatureHooks,
        source: SignatureId,
        target: SignatureId,
    ) -> Option<SignatureId> {
        let declaration = self.sig(target).declaration;
        if hooks == SignatureHooks::Pin
            || self.strict_check.proving_cast
            || self.strict_check.pin_signatures
            || !self.sig(source).type_parameters.is_empty()
            || self.sig(target).type_parameters.is_empty()
            || (!declaration.is_nil() && declaration.body(self.ast).is_nil())
        {
            return None;
        }
        if let Some(&fresh) = self.strict_check.fresh_instances.get(&target) {
            return Some(fresh);
        }
        let originals = self.sig(target).type_parameters.clone();
        let clones: Vec<TypeId> = originals
            .iter()
            .map(|&original| self.clone_type_parameter(original))
            .collect();
        let mapper = self.new_type_mapper(&originals, &clones);
        // (As `instantiateSignature` does for the fresh type parameters it
        // makes: a clone's constraint is its original's, instantiated.)
        for &clone in &clones {
            if let TypeData::TypeParameter(parameter) = &mut self.ty_mut(clone).data {
                parameter.mapper = mapper;
            }
        }
        let fresh =
            self.instantiate_signature_ex(target, mapper, true /*eraseTypeParameters*/);
        self.strict_check.fresh_instances.insert(target, fresh);
        Some(fresh)
    }

    /// The pin's relation of a pair whose fresh instance failed begins
    /// ([`Checker::note_shared_type_parameters`]): O-185's hook is inert
    /// until [`Checker::leave_pin_signatures`], so a nested signature's
    /// pair is related as the pin relates it, once (not fresh and again
    /// at each level, which doubles per level). The state to give back.
    pub(crate) fn enter_pin_signatures(&mut self) -> bool {
        std::mem::replace(&mut self.strict_check.pin_signatures, true)
    }

    /// After [`Checker::enter_pin_signatures`].
    pub(crate) fn leave_pin_signatures(&mut self, saved: bool) {
        self.strict_check.pin_signatures = saved;
    }

    /// The relation of a pair to a generic target's fresh instance
    /// ([`Checker::hook_shared_type_parameters`]) begins: a nested pair
    /// whose fresh instance fails until [`Checker::leave_fresh_instance`]
    /// asks no pin relation of its own, as this pair's decides for both
    /// (each level's own would relate the levels below it again: work of
    /// the cube of the depth). The state to give back: whether an
    /// enclosing pair's relation is running.
    pub(crate) fn enter_fresh_instance(&mut self) -> bool {
        std::mem::replace(&mut self.strict_check.in_fresh_instance, true)
    }

    /// After [`Checker::enter_fresh_instance`].
    pub(crate) fn leave_fresh_instance(&mut self, saved: bool) {
        self.strict_check.in_fresh_instance = saved;
    }

    /// A site's error naming `row` is reported to the checker's
    /// diagnostics: where the row is this one's, the site's values are
    /// noted (I-814, [`Checker::is_shared_type_parameter_value`]).
    pub(super) fn note_shared_type_parameter_values(&mut self, row: &'static str) {
        if row != SHARED_TYPE_PARAMETER_ASSIGNMENT {
            return;
        }
        let ast = self.ast;
        let check = &mut self.strict_check;
        for &value in &check.site_values {
            if value.is_some() {
                check
                    .shared_type_parameter_values
                    .insert(skip_parentheses(ast, value));
            }
        }
    }

    /// Whether `node` (through parentheses) is the value of a site where
    /// row `shared-type-parameter-assignment` reported its error, as the
    /// check of its source file ends: a call TypeScript infers there from
    /// the target's own type parameters (`const g: typeof id = pipe(id)`)
    /// is that error's cause, which row `generic-value-conversions`
    /// (STC0036) leaves to it, one error of one cause (I-814).
    pub fn is_shared_type_parameter_value(&self, node: Node) -> bool {
        self.strict_check
            .shared_type_parameter_values
            .contains(&skip_parentheses(self.ast, node))
    }

    /// The relation of `source` to `fresh`, the fresh instance of `target`
    /// ([`Checker::hook_shared_type_parameters`]), failed: where the pin's
    /// relation of `source` to `target` itself holds (`pin_holds`, related
    /// apart, its findings dropped), the source holds one of the target's
    /// type parameters, and the row fired.
    pub(crate) fn note_shared_type_parameters(
        &mut self,
        source: SignatureId,
        target: SignatureId,
        pin_holds: bool,
        report_errors: bool,
    ) {
        if !pin_holds {
            return;
        }
        let source_type = self.get_or_create_type_from_signature(source);
        let target_type = self.get_or_create_type_from_signature(target);
        self.fire(
            SHARED_TYPE_PARAMETER_ASSIGNMENT,
            diag::Type_0_is_not_assignable_to_type_1,
            FiredArgs::Types(source_type, target_type),
            report_errors,
        );
    }
}
