//! The type arguments the run time is given where a result is dropped
//! (INT-604, I-4197).
//!
//! TypeScript infers a type parameter from the result's place where nothing
//! else names it. A place that drops the result is `void`, so the type
//! parameter is `void` too: that of a generic function held at a type that
//! returns `void` (`const g: (v: unknown) => void = id` of an `id: <T>(v:
//! unknown) => T`), and of a call that such a place takes the value of
//! (`xs.forEach((x) => id(x))`). It stands for no type of a value: JavaScript
//! runs the function and nothing reads what it gives. A run-time test of the
//! type parameter (`v as T`, `session.get<T>(key)`) would take `undefined`
//! alone, so the run time is given `unknown` there, as upstream's front end
//! gives it.
//!
//! Which type arguments those are is TypeScript's own inference asked again
//! with a result that says nothing of them: one that is `void` then too is
//! the program's (an argument's `() => void`, a parameter's `void`, a call's
//! default), and is kept, as one it writes (`id<void>(x)`) is. A function
//! literal whose parameters the signature types (`(x) => {}`) says nothing
//! either. Nothing else of the tree changes: a call and an instance are of
//! the types TypeScript gives them, and `void` is kept where the instance at
//! `unknown` would not be of the one TypeScript chose (I-4231).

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

use super::script::Lowerer;
use crate::prelude::{
    InferenceContextId, InferenceFlags, InferencePriority, Node, SignatureId, SyntaxKind,
    TypeFlags, TypeId,
};

impl Lowerer<'_, '_> {
    /// The type arguments the call `node`, which resolved to the instance
    /// `resolved` of a generic signature, gives the run time: TypeScript's,
    /// but `unknown` for each that is `void` by the call's place alone. `None`
    /// where `resolved` is no such instance.
    pub(super) fn run_time_type_arguments(
        &mut self,
        node: Node,
        resolved: SignatureId,
    ) -> Option<Vec<TypeId>> {
        let arguments = self.checker.resolved_type_arguments(resolved)?.to_vec();
        if !self.any_is_void(&arguments) || !node.type_arguments(self.ast).is_empty() {
            return Some(arguments);
        }
        self.checker.begin_query();
        let source = self.checker.sig(resolved).target;
        let of_arguments = self.arguments_say(node, source);
        let given = self.without_dropped(&arguments, &of_arguments);
        if given == arguments {
            return Some(arguments);
        }
        // A result whose `void` is not its own (`{ v: T }`), or a parameter
        // the arguments would not fit, is of the program's `void`.
        let instance = self
            .checker
            .get_signature_instantiation(source, &given, &[], 0);
        let returned = self.checker.get_return_type_of_signature(resolved);
        let drops = self.checker.maybe_type_of_kind(returned, TypeFlags::VOID);
        let fits = self
            .checker
            .is_signature_assignable_to(instance, resolved, drops);
        Some(if fits { given } else { arguments })
    }

    /// The type arguments `arguments`, which TypeScript's relation
    /// instantiates the generic signature `source` at in the context of
    /// `target`, as the run time is given them: `unknown` for each that is
    /// `void` by `target`'s result alone.
    pub(super) fn run_time_instance_arguments(
        &mut self,
        (source, target): (SignatureId, SignatureId),
        arguments: &[TypeId],
    ) -> Vec<TypeId> {
        if !self.any_is_void(arguments) {
            return arguments.to_vec();
        }
        let unknown = self.checker.unknown_type;
        let silent = self.checker.clone_signature(target);
        let signature = self.checker.sig_mut(silent);
        signature.target = SignatureId::NIL;
        signature.composite = None;
        signature.resolved_return_type = unknown;
        let instance = self.checker.instantiate_signature_in_context_of(
            source,
            silent,
            InferenceContextId::NIL,
            None,
        );
        let Some(of_parameters) = self.checker.resolved_type_arguments(instance) else {
            return arguments.to_vec();
        };
        let given = self.without_dropped(arguments, &of_parameters);
        let instance = self
            .checker
            .get_signature_instantiation(source, &given, &[], 0);
        if self
            .checker
            .is_signature_assignable_to(instance, target, false)
        {
            given
        } else {
            arguments.to_vec()
        }
    }

    /// The type arguments TypeScript infers for the generic signature `source`
    /// from the arguments of the call `node` alone (`inferTypeArguments`, less
    /// its inference from the call's contextual type). A function literal
    /// whose parameters TypeScript types by the signature says nothing of it.
    /// As many inferences as the call has arguments.
    fn arguments_say(&mut self, node: Node, source: SignatureId) -> Vec<TypeId> {
        let ast = self.ast;
        let type_parameters = self.checker.sig(source).type_parameters.to_vec();
        let context = self.checker.new_inference_context(
            &type_parameters,
            source,
            InferenceFlags::NONE,
            None,
        );
        for (index, argument) in crate::call_like::written_arguments(ast, node) {
            let Ok(position) = i32::try_from(index) else {
                break;
            };
            let Some(given) = self.expression_facts(argument).map(|facts| facts.ty) else {
                continue;
            };
            if given.is_nil() || self.checker.is_context_sensitive(argument) {
                continue;
            }
            let taken = self.checker.get_type_at_position(source, position);
            self.checker
                .infer_types(context, given, taken, InferencePriority::NONE, false);
        }
        self.checker.get_inferred_types(context)
    }

    fn any_is_void(&self, arguments: &[TypeId]) -> bool {
        arguments.iter().any(|argument| self.is_void(*argument))
    }

    fn is_void(&self, ty: TypeId) -> bool {
        self.checker.ty(ty).flags.intersects(TypeFlags::VOID)
    }

    /// `arguments` with `unknown` for each that is `void` where
    /// `without_result`, the same type parameters' less what the result says,
    /// is not.
    fn without_dropped(&self, arguments: &[TypeId], without_result: &[TypeId]) -> Vec<TypeId> {
        arguments
            .iter()
            .zip(without_result)
            .map(|(argument, other)| {
                if self.is_void(*argument) && !self.is_void(*other) {
                    self.checker.unknown_type
                } else {
                    *argument
                }
            })
            .collect()
    }
}
