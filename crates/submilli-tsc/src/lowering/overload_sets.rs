//! The value of an overloaded function or method of a package (CD-035,
//! INT-125): `const f = ask` of `submilli:human`'s `ask`, `Array.from`,
//! `Object.assign`, a dependency's function of several signatures.
//!
//! - **Its type** is the `Type::Intersection` of its signatures' function
//!   types, in the order TypeScript tries them, wherever the type is
//!   written (a value's, a member's, a parameter's, `typeof ask`). Only a
//!   package's function or method has one
//!   (`Lowerer::is_package_function_type`): a program's own overloads, and
//!   a type literal of several call signatures, are row `overloads`'
//!   (O-48, owner EXT-001).
//! - **Its value** is the function's `FunctionRef`, as one of a single
//!   signature is (`function_values`): the function has one
//!   implementation, which every signature calls.
//! - **A call** goes through the signature the checker resolved it to: the
//!   value viewed as that part of the intersection
//!   (`callees::resolved_function_part`), at the arguments the call
//!   passes: the one implementation may take a rest parameter's elements,
//!   or an argument left out, where the signature writes none, so the
//!   contract views the value as a function of no rest parameter and of
//!   the call's own argument count ([`Lowerer::overload_view`]). A
//!   call with a spread, whose count is known at run time alone, is one of
//!   `Object`'s call signature on the value, which passes the written
//!   arguments ([`Lowerer::overload_object_call`]).
//! - **A flow** to a function type of one signature passes the value as it
//!   is where no overload has type parameters. A set that has a generic
//!   one is converted ([`Lowerer::convert_overload_set`]): TypeScript
//!   relates the set to the target by the first overload that fits it
//!   (`signaturesRelatedTo`), which the value is viewed as, or
//!   instantiated at (`InstantiateFunction`), as a value of that one
//!   signature is (`generic_values`).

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

use submilli_front_end::compiler_limits::MAX_CLOSURE_ARITY;
use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{ExprId, GenericParameters, Type};

use super::callees::{ObjectSignature, function_parts};
use super::generic_values::Conversion;
use super::script::{Lowerer, Step, Stop};
use super::templates::Argument;
use super::types::{Lowered, TypeLimit, Walk};
use crate::generic_conversions::{RootConversion, Walked};
use crate::prelude::{InferenceContextId, Node, SignatureId, SignatureKind, SyntaxKind, TypeId};

/// The overload a value of an overload set is received as.
enum Received {
    /// One with no type parameters: the value viewed as it.
    Plain(SignatureId),
    /// One with type parameters: the value instantiated in the context of
    /// the target.
    Generic(SignatureId),
}

/// A call of an overloaded function's value by `Object`'s call signature
/// ([`Lowerer::overload_by_object`]).
pub(super) struct ObjectCall {
    /// The function type of the signature the call resolved to, at the
    /// call's type arguments, which binds its arguments.
    pub(super) signature: Type,
    /// The type parameters of the overload it instantiates, whose type
    /// arguments the call passes.
    pub(super) generics: GenericParameters,
}

impl Lowerer<'_, '_> {
    /// The type of the value of a function of the call signatures
    /// `signatures`: the intersection of their function types.
    pub(super) fn lower_overload_set(
        &mut self,
        signatures: &[SignatureId],
        depth: u32,
        walk: &mut Walk,
    ) -> Lowered {
        let below = depth.saturating_add(1);
        let mut functions = Vec::with_capacity(signatures.len());
        for signature in signatures {
            self.charge_nodes(walk, 1)?;
            functions.push(self.lower_overload_within(*signature, below, walk)?);
        }
        let set = Type::intersection(functions);
        self.note_ruled_set(signatures, &set);
        Ok(set)
    }

    /// The function type of `signature`, one of an overload set's, with
    /// its type parameters where it has some.
    fn lower_overload_within(
        &mut self,
        signature: SignatureId,
        depth: u32,
        walk: &mut Walk,
    ) -> Lowered {
        if self.checker.sig(signature).type_parameters.is_empty() {
            self.lower_function_type(signature, depth, walk)
        } else {
            self.lower_generic_function_type(signature, depth, walk)
        }
    }

    /// The part of an overload set's type that is `signature`'s, as
    /// [`Self::lower_overload_set`] writes it.
    pub(super) fn lower_overload(
        &mut self,
        signature: SignatureId,
    ) -> Result<Option<Type>, TypeLimit> {
        self.lower_part(|lowerer, walk| lowerer.lower_overload_within(signature, 1, walk))
    }

    /// The call `node` of the expression `callee`, an overloaded
    /// function's value, where that is one of `Object`'s call signature
    /// ([`Self::overload_by_object`]); `None` for any other call. It passes
    /// no `this`: a call of the held `receiver` is one only of a package's
    /// function, which reads none.
    pub(super) fn overload_object_call(
        &mut self,
        node: Node,
        callee: Node,
        receiver: Option<&super::dispatch::Temporary>,
    ) -> Step<Option<(TypedExprKind, Type)>> {
        if receiver.is_some() {
            let ty = self.expression_facts(callee).map(|facts| facts.ty);
            if !ty.is_some_and(|ty| self.is_of_package_functions(ty)) {
                return Ok(None);
            }
        }
        let Some(callee_ty) = self.callee_type(callee) else {
            return Ok(None);
        };
        // (A union's call is `callees`'.)
        if matches!(callee_ty.peel(), Type::Union(_)) {
            return Ok(None);
        }
        let Some(ObjectCall {
            signature,
            generics,
        }) = self.overload_by_object(node, callee, &callee_ty)?
        else {
            return Ok(None);
        };
        let (value, _) = self.lower_receiver(callee)?;
        self.object_call(
            node,
            (callee, value),
            (&signature, &generics),
            ObjectSignature::Call,
            None,
        )
        .map(Some)
    }

    /// Whether every value of the checker's type `ty` (`undefined` and
    /// `null` aside) is a function a package declares.
    pub(super) fn is_of_package_functions(&mut self, ty: TypeId) -> bool {
        let present = self.checker.get_non_nullable_type(ty);
        crate::type_parts::union_members(self.checker, present)
            .into_iter()
            .all(|member| self.is_package_function_type(member))
    }

    /// How the call `node` calls the value of `callee`, of the lowered type
    /// `callee_ty`, by `Object`'s call signature, which passes the function
    /// the written arguments as they are. An overloaded function's value is
    /// called so where no function type of the contract has the call's
    /// argument count ([`Self::function_at_arguments`]), and where no one
    /// signature of it is the call's: a field's of a union's values, or of
    /// a union type, whose signature is the union's. `None` for a call that
    /// goes by a function type, and of any other value.
    pub(super) fn overload_by_object(
        &mut self,
        node: Node,
        callee: Node,
        callee_ty: &Type,
    ) -> Step<Option<ObjectCall>> {
        let is_overloaded =
            |ty: &Type| function_parts(ty.peel()).is_some_and(|parts| parts.len() > 1);
        let mut generics = GenericParameters::default();
        if is_overloaded(callee_ty) {
            match self.resolved_function_part(node, callee, callee_ty) {
                Some(part) => {
                    if let Some(view) = self.function_at_arguments(node, &part) {
                        self.call_view = Some((node, view));
                        return Ok(None);
                    }
                    if let Type::Function { generics: own, .. } = part.peel() {
                        generics = own.clone();
                    }
                }
                // (A signature of another part, an interface's, `calls`.)
                None if function_types(callee_ty).is_empty() => return Ok(None),
                None => {}
            }
        } else if !matches!(callee_ty.peel(), Type::Union(members) if members.iter().any(is_overloaded))
        {
            return Ok(None);
        }
        let Some(resolved) = self.resolved_signature(node) else {
            return Ok(None);
        };
        let signature = self.lower_signature_type(resolved, node)?;
        Ok(signature.map(|signature| ObjectCall {
            signature,
            generics,
        }))
    }

    /// The function type a value of `ty`, one of several function types, is
    /// viewed as where the call `node` of `callee` calls it: the part of the
    /// signature the call resolved to, at the arguments the call passes
    /// ([`Self::function_at_arguments`]), or itself where none is.
    pub(super) fn overload_view(&mut self, node: Node, callee: Node, ty: &Type) -> Option<Type> {
        // (As `overload_by_object` left it, of this call.)
        if let Some((_, view)) = self.call_view.take().filter(|(of, _)| *of == node) {
            return Some(view);
        }
        let function = self.resolved_function_part(node, callee, ty)?;
        Some(
            self.function_at_arguments(node, &function)
                .unwrap_or(function),
        )
    }

    /// `function` with one parameter for each argument of the call `node`:
    /// without those the call leaves out, and with an element of its rest
    /// parameter for each argument that takes. `None` where a type of no
    /// rest parameter cannot say so ([`Self::overload_object_call`]).
    fn function_at_arguments(&mut self, node: Node, function: &Type) -> Option<Type> {
        let arguments = self.call_arguments(node);
        let spread = arguments.iter().any(|argument| {
            matches!(argument, Argument::Written(written)
                if written.kind(self.ast) == SyntaxKind::SpreadElement)
        });
        if spread || arguments.len() > MAX_CLOSURE_ARITY {
            return None;
        }
        let Type::Function {
            generics,
            params,
            optional,
            ret,
            has_rest,
            predicate,
        } = function.peel()
        else {
            return None;
        };
        let (fixed, element) = match params.split_last() {
            Some((rest, fixed)) if *has_rest => match rest.peel() {
                Type::Array(element) => (fixed, Some(element.as_ref())),
                _ => return None,
            },
            _ => (params.as_slice(), None),
        };
        let left_out = fixed.len().saturating_sub(arguments.len());
        let mut passed: Vec<Type> = fixed.iter().take(arguments.len()).cloned().collect();
        if let Some(element) = element {
            passed.resize(arguments.len(), element.clone());
        }
        Some(Type::Function {
            generics: generics.clone(),
            params: passed,
            optional: optional.saturating_sub(left_out),
            ret: ret.clone(),
            has_rest: false,
            predicate: predicate.clone(),
        })
    }

    /// The expression `node`, lowered to `value` of the type `ty`, an
    /// overload set with a generic overload ([`is_generic_overload_set`]),
    /// where it flows: at a function type of one signature with no type
    /// parameters, the value received as its overload that TypeScript
    /// relates to it; as it is, or refused, by
    /// `check_nested_generic_flow` anywhere else. `reached` and
    /// `walked_since` are `convert_generic_value`'s.
    pub(super) fn convert_overload_set(
        &mut self,
        node: Node,
        (value, ty): (ExprId, Type),
        reached: u32,
        walked_since: Option<usize>,
    ) -> Step<(ExprId, Type)> {
        // (The operand of an instantiation expression, which instantiates it.)
        if self.deferred_conversions.contains(&node) {
            return Ok((value, ty));
        }
        let own = crate::generic_conversions::value_type_of(self.checker, self.ast, node);
        let Some(own) = own.filter(|own| self.is_package_function_type(*own)) else {
            self.check_nested_generic_flow(node, &ty)?;
            return Ok((value, ty));
        };
        let (member, target) = match self.root_conversion_of(node) {
            RootConversion::Instantiate { member, signature }
                if !self.is_part_of_left_out(node) =>
            {
                (member, signature)
            }
            RootConversion::Unrelated { .. } if self.covering().has_errors() => {
                return self.rejected_flow(node, walked_since);
            }
            _ => {
                self.check_nested_generic_flow(node, &ty)?;
                return Ok((value, ty));
            }
        };
        match self.overload_received(own, (member, target)) {
            Some(Received::Plain(overload)) => {
                // (A part of a type lowered already: no refusal here.)
                let Some(function) = self.lower_overload(overload).ok().flatten() else {
                    return Err(self.refuse_unconverted(node, member));
                };
                self.view_as_overload(node, (value, ty, reached), function)
            }
            Some(Received::Generic(overload)) => {
                self.refuse_misruled_flow(node, overload, (member, target))?;
                match self.instantiation(node, overload, (member, target))? {
                    Conversion::Instantiate {
                        mut type_args,
                        target,
                    } => {
                        // (The one implementation has the type parameters of
                        // the overload of most: those this one has not are
                        // `unknown` to it.)
                        let own = function_types(&ty)
                            .iter()
                            .filter_map(|function| match function {
                                Type::Function { generics, .. } => Some(generics.names.len()),
                                _ => None,
                            })
                            .max();
                        let count = own.unwrap_or_default().max(type_args.len());
                        type_args.resize(count, Type::Unknown);
                        self.push_instantiation(node, (value, reached), type_args, target)
                    }
                    _ => Err(self.refuse_unconverted(node, member)),
                }
            }
            // (One no overload fits is the checker's error, as above.)
            None if self.covering().has_errors() => self.rejected_flow(node, walked_since),
            None => Err(self.refuse_unconverted(node, member)),
        }
    }

    /// The placeholder of the value `node`, whose flow the checker rejected:
    /// its error covers it (INT-026). What the walk kept since
    /// `walked_since` is taken back.
    fn rejected_flow(&mut self, node: Node, walked_since: Option<usize>) -> Step<(ExprId, Type)> {
        if let Some(mark) = walked_since {
            self.discard_since(mark);
        }
        self.expression_placeholder(node)
    }

    /// The overload of the set `own` that a value of it is received as at
    /// the plain function type `member` of the signature `target`: the
    /// first that fits it, as TypeScript's relation takes the first
    /// (`signaturesRelatedTo`), a generic one instantiated in the context
    /// of `target`. The relation erases an overload's type parameters to
    /// `any`; one that fits only so has no instance the program means.
    /// `None` too where the walk of row `generic-value-conversions` finds a
    /// form of it below the pair.
    fn overload_received(
        &mut self,
        own: TypeId,
        (member, target): (TypeId, SignatureId),
    ) -> Option<Received> {
        let overloads = self
            .checker
            .get_signatures_of_type(own, SignatureKind::CALL);
        for overload in overloads.iter().copied() {
            let generic = !self.checker.sig(overload).type_parameters.is_empty();
            let instance = if generic {
                self.checker.instantiate_signature_in_context_of(
                    overload,
                    target,
                    InferenceContextId::NIL,
                    None,
                )
            } else {
                overload
            };
            let instance = self.checker.get_or_create_type_from_signature(instance);
            if !self.checker.is_type_assignable_to(instance, member) {
                continue;
            }
            let walked = crate::generic_conversions::pair_outcome(
                self.checker,
                self.ast,
                &mut self.rule_memo,
                (instance, member),
            );
            if walked != Walked::Clean {
                return None;
            }
            return Some(if generic {
                Received::Generic(overload)
            } else {
                Received::Plain(overload)
            });
        }
        None
    }

    /// The value `value` of `node`, of the overload set `ty`, viewed as its
    /// overload of the type `function`: a `Cast` with no check, a level
    /// above the value, whose lowering entered `reached` levels below the
    /// current one.
    fn view_as_overload(
        &mut self,
        node: Node,
        (value, ty, reached): (ExprId, Type, u32),
        function: Type,
    ) -> Step<(ExprId, Type)> {
        let viewed = Type::Refined {
            original: Box::new(ty),
            ty: Box::new(function),
        };
        self.check_view(node, &viewed)?;
        self.sink(node, reached, 1)?;
        let span = self.span(node)?;
        let cast = self.push_expr(
            TypedExprKind::Cast {
                value,
                target_ty: viewed.clone(),
                check: None,
            },
            span,
            viewed.clone(),
        )?;
        Ok((cast, viewed))
    }

    /// The type limit of `viewed`, the type of the cast that views the value
    /// `node` as a part of its own, at `node`: the two are written in one.
    pub(super) fn check_view(&mut self, node: Node, viewed: &Type) -> Step<()> {
        submilli_front_end::type_size::check(viewed).or_else(|exceeded| {
            let span = self.span(node)?;
            Err(Stop::Failed(
                TypeLimit::from(exceeded).into_failure(Some(span)),
            ))
        })
    }
}

/// The function types a value of `ty` is called as: itself, a function
/// type, or the parts of an overload set's, an intersection of function
/// types alone (aliases' labels and refinements aside); none of any other
/// type.
pub(super) fn function_types(ty: &Type) -> &[Type] {
    match ty.peel() {
        one @ Type::Function { .. } => std::slice::from_ref(one),
        Type::Intersection(parts)
            if parts
                .iter()
                .all(|part| matches!(part, Type::Function { .. })) =>
        {
            parts
        }
        _ => &[],
    }
}

/// Whether `ty` is an overload set's type ([`function_types`]) with an
/// overload that has type parameters.
pub(super) fn is_generic_overload_set(ty: &Type) -> bool {
    let functions = function_types(ty);
    functions.len() > 1 && functions.iter().any(Type::is_generic_function)
}
