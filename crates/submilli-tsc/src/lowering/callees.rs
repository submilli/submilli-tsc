//! Calls a value's type decides (INT-042): a call of a value of a union of
//! function types, and of a value of a type parameter whose bound is a
//! function type (or such a union).
//!
//! What a call of such a value means is JavaScript's: whatever function the
//! value holds is called with the arguments. Its type is the checker's: the
//! signature the call resolved to, which for a union is TypeScript's union
//! signature (`getUnionSignatures`: each parameter takes what every
//! member's takes there, the result is the union of theirs). The tree is
//! upstream's own form for such a call (`infer_call`): the callee, viewed
//! through its bound where it is a type parameter's
//! (`constraint_receiver`), cast with no check to the function type of the
//! call's signature where it is a union's (`cast_up_to_union_signature`),
//! then a `CallClosure` of it. Nothing is inferred here: the signature is
//! the checker's, lowered as any function type.
//!
//! A `new` of a value of a union of constructor types (INT-043, CD-015)
//! constructs by whatever constructor the value holds, through the
//! checker's union construct signature: a `MethodCall` of `Object`'s
//! construct signature on the value, which the back end constructs
//! through the receiver's own construct signature (upstream's SUB-2394),
//! as `Object`'s call signature calls a union with an interface member.

use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{ExprId, Member, Span, Type};

use super::calls::covered_view;
use super::script::{Lowerer, Step};
use super::validate::{Arity, MethodKey};
use crate::prelude::{Node, SignatureId, SignatureKind, TypeFlags, TypeId};

/// How a callee's value is called.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ByType {
    /// A value of a union of callable types (or of a type parameter whose
    /// bound is one): through the call's signature.
    Union,
    /// A value of a type parameter whose bound is one function type:
    /// through the bound.
    Bound,
}

/// Which signature of `Object` a call of a union's value goes through.
#[derive(Clone, Copy)]
enum ObjectSignature {
    /// A call: the value's call signature.
    Call,
    /// A `new`: the value's construct signature (CD-015).
    Construct,
}

impl Lowerer<'_, '_> {
    /// How a callee of the checker's type `ty` is called when its type
    /// decides it: a union's apparent type, or a type parameter.
    pub(super) fn call_by_type(&mut self, ty: TypeId) -> Option<ByType> {
        let apparent = self.checker.get_apparent_type_exported(ty);
        if self.checker.ty(apparent).flags.intersects(TypeFlags::UNION) {
            return Some(ByType::Union);
        }
        self.checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
            .then_some(ByType::Bound)
    }

    /// The call `node` of the value `callee`, which its type decides (see
    /// the module documentation): the callee first, then the
    /// arguments, as JavaScript evaluates them, bound to the signature's
    /// parameters (INT-037); a value of a generic function type is called
    /// at the call's type arguments (INT-038), and a union's signature or
    /// a bound with type parameters has no lowering (INT-048, INT-049).
    pub(super) fn lower_call_by_type(
        &mut self,
        node: Node,
        callee: Node,
    ) -> Step<(TypedExprKind, Type)> {
        let resolved = self.resolved_signature(node);
        // A union with a member that is no function type (an interface with
        // a call signature, `StringConstructor`) is called through the call
        // signature of whatever object the value is (upstream's
        // `union_has_interface_member`: a `MethodCall` of `Object`'s call
        // signature on the value), as the checker's union signature calls
        // it. (A union of function types the contract does not tell apart
        // is one function type: `((x: number) => number) | ((y: number) =>
        // number)`.)
        if let Some(callee_ty) = self.callee_type(callee)
            && matches!(callee_ty.peel(), Type::Union(_))
            && !is_union_of_functions(&callee_ty)
        {
            let lowered = match resolved {
                Some(signature) => self.lower_signature_type(signature, node)?,
                None => None,
            };
            let Some(signature) = lowered else {
                return Err(self.refuse_union_call(node, callee));
            };
            return self.lower_object_call(node, callee, &signature, ObjectSignature::Call);
        }
        // The callee (a type parameter's viewed through its bound, a level
        // above it, `lower_receiver`), cast to the union's signature a level
        // above that where it holds a union of function types. (A callee the
        // checker typed through its error recovery, a placeholder, INT-026,
        // has no function type: its refusal is covered by its error.)
        let ((value, value_ty), reached) = self.reach(|lowerer| lowerer.lower_receiver(callee))?;
        let (value, value_ty) =
            self.view_as_signature(node, callee, (value, value_ty, reached), resolved)?;
        let (generics, params, optional, has_rest) = match value_ty.peel() {
            // (A generic function type is written as the whole type of a
            // value only: a union's signature and a bound with type
            // parameters have no lowering, `lower_function_type`.)
            Type::Function {
                generics,
                params,
                optional,
                has_rest,
                ..
            } => (generics.clone(), params.clone(), *optional, *has_rest),
            _ => {
                let construct =
                    format!("a call of a value of type `{}`", self.recorded_text(callee));
                return Err(self.refuse(node, &construct));
            }
        };
        // A defence: the pin rejects type arguments to a function of none
        // (TS2558).
        if generics.is_empty() && !node.type_arguments(self.ast).is_empty() {
            return Err(self.refuse_kind(node));
        }
        // Its parameters bind the arguments (INT-037).
        let args = self.bind_by_function_type(node, &params, optional, has_rest, None)?;
        let ty = self.recorded_type(node)?;
        let type_args = self.value_call_type_arguments(node, &generics)?;
        Ok((
            TypedExprKind::CallClosure {
                callee: value,
                args,
                type_args,
            },
            ty,
        ))
    }

    /// The value `value` of the callee `callee`, of the lowered type
    /// `value_ty`, which the call `node` calls: where it is a union of
    /// function types, cast with no
    /// check to the function type of `signature`, the checker's signature
    /// of the call, a level of the tree above the value, which was built
    /// at the current level and entered `reached` levels below it
    /// ([`Self::reach`]); as it is otherwise.
    pub(super) fn view_as_signature(
        &mut self,
        node: Node,
        callee: Node,
        (value, value_ty, reached): (ExprId, Type, u32),
        signature: Option<SignatureId>,
    ) -> Step<(ExprId, Type)> {
        if !is_union_of_functions(&value_ty) {
            return Ok((value, value_ty));
        }
        let lowered = match signature {
            Some(signature) => self.lower_signature_type(signature, node)?,
            None => None,
        };
        let Some(lowered) = lowered else {
            return Err(self.refuse_union_call(node, callee));
        };
        let span = self.span(callee)?;
        // The value sinks a level below the cast.
        self.sink(node, reached, 1)?;
        let cast = self.push_expr(
            TypedExprKind::Cast {
                value,
                target_ty: lowered.clone(),
                check: None,
            },
            span,
            lowered.clone(),
        )?;
        Ok((cast, lowered))
    }

    /// The one call signature of the checker's type `ty`, which for a
    /// union of function types is TypeScript's union signature
    /// (`getSignaturesOfType`); `None` where it has none or several.
    pub(super) fn only_call_signature(&mut self, ty: TypeId) -> Option<SignatureId> {
        match self
            .checker
            .get_signatures_of_type_exported(ty, SignatureKind::CALL)
            .as_slice()
        {
            [signature] => Some(*signature),
            _ => None,
        }
    }

    /// The lowered type of the value `callee` (of a type parameter, its
    /// base constraint: a callee that is no reference, `g()` of a `() => F`,
    /// is recorded as its type parameter, where TypeScript reads a reference
    /// of a union-bounded one as its bound, `getNarrowableTypeForReference`),
    /// `None` where the subset has none.
    fn callee_type(&mut self, callee: Node) -> Option<Type> {
        let ty = self
            .checker
            .typed_facts()
            .expression(callee)
            .map(|facts| facts.ty)?;
        let ty = if self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
        {
            self.checker.get_base_constraint_of_type(ty)
        } else {
            ty
        };
        // (A type parameter of no base constraint, a circular one, has no
        // union to call through.)
        if ty.is_nil() {
            return None;
        }
        self.lower_type(ty).ok().flatten()
    }

    /// `new C(…)` of a value `callee` of a union of constructor types (or
    /// of a type parameter whose bound is one): whatever constructor the
    /// value holds constructs it in JavaScript. Its type is the checker's:
    /// the construct signature the `new` resolved to, TypeScript's union
    /// signature (`resolveNewExpression`, `getUnionSignatures`), instantiated
    /// at the type arguments written or inferred (which JavaScript does not
    /// see), whose parameters bind the arguments; the tree is `Object`'s
    /// construct signature on the value (CD-015), the value first, then
    /// the arguments. A union with no construct signature (TS2351, or a
    /// union of call signatures returning `void` that TypeScript constructs
    /// as `any`, TS7009, each under a suppression) is refused, and so is
    /// a signature with no function type in the contract.
    pub(super) fn lower_union_new(
        &mut self,
        node: Node,
        callee: Node,
    ) -> Step<(TypedExprKind, Type)> {
        if !self.constructs(callee) {
            return Err(self.refuse_union_new(node, callee));
        }
        let lowered = match self.resolved_signature(node) {
            Some(signature) => self.lower_signature_type(signature, node)?,
            None => None,
        };
        let Some(signature) = lowered else {
            return Err(self.refuse_union_new(node, callee));
        };
        self.lower_object_call(node, callee, &signature, ObjectSignature::Construct)
    }

    /// Whether the checker's apparent type of the value `callee` has a
    /// construct signature (`getSignaturesOfType`; for a union, its union
    /// signatures).
    fn constructs(&mut self, callee: Node) -> bool {
        let Some(ty) = self
            .checker
            .typed_facts()
            .expression(callee)
            .map(|facts| facts.ty)
        else {
            return false;
        };
        let apparent = self.checker.get_apparent_type_exported(ty);
        !self
            .checker
            .get_signatures_of_type_exported(apparent, SignatureKind::CONSTRUCT)
            .is_empty()
    }

    /// The refusal of `new C(…)` of a value `callee` of a union type whose
    /// construct signature has no function type in the contract.
    fn refuse_union_new(&mut self, node: Node, callee: Node) -> super::script::Stop {
        let construct = format!(
            "a `new` of a value of the union type `{}`",
            self.recorded_text(callee)
        );
        self.refuse(node, &construct)
    }

    /// The call `node` of the value `callee` of a union with a member that
    /// is no function type, through `signature`, the function type of the
    /// call's signature: a `MethodCall` of `Object`'s call signature on the
    /// value (upstream's `union_has_interface_member`), the callee first,
    /// then the arguments; for a `new` of a union of constructor types,
    /// of `Object`'s construct signature (CD-015).
    fn lower_object_call(
        &mut self,
        node: Node,
        callee: Node,
        signature: &Type,
        kind: ObjectSignature,
    ) -> Step<(TypedExprKind, Type)> {
        // (A defence: the signature is a function type, `lower_function_type`.)
        let Type::Function {
            params,
            optional,
            has_rest,
            ..
        } = signature.peel()
        else {
            return Err(match kind {
                ObjectSignature::Call => self.refuse_union_call(node, callee),
                ObjectSignature::Construct => self.refuse_union_new(node, callee),
            });
        };
        let span = self.span(callee)?;
        let (receiver, receiver_ty) = self.lower_receiver(callee)?;
        covered_view(&receiver_ty)?;
        // Its parameters bind the arguments (INT-037).
        let args = self.bind_by_function_type(node, params, *optional, *has_rest, None)?;
        let iface = submilli_front_end::mangle::prelude("Object");
        let (key, member) = match kind {
            ObjectSignature::Call => (MethodKey::Call, Member::CallSignature(span)),
            ObjectSignature::Construct => (MethodKey::Construct, Member::ConstructSignature(span)),
        };
        self.externals
            .methods
            .entry((iface.clone(), key))
            .or_default()
            .insert(Arity {
                params: params.len(),
                packs_rest: *has_rest,
                type_arguments: 0,
                predicate: false,
                defaults_to_array: false,
            });
        let ty = self.recorded_type(node)?;
        Ok((
            TypedExprKind::MethodCall {
                receiver,
                iface,
                member,
                args,
                type_predicate: None,
            },
            ty,
        ))
    }

    /// The checker's signature `signature` lowered as a function type, or
    /// `None` where it has none in the contract; a type limit is at
    /// `node`.
    fn lower_signature_type(&mut self, signature: SignatureId, node: Node) -> Step<Option<Type>> {
        match self.lower_part(|lowerer, walk| lowerer.lower_function_type(signature, 1, walk)) {
            Ok(lowered) => Ok(lowered),
            Err(exceeded) => {
                let span = self.span(node)?;
                Err(super::script::Stop::Failed(
                    exceeded.into_failure(Some(span)),
                ))
            }
        }
    }

    /// The refusal of the call `node` of a value of a union type whose
    /// signature has no function type in the contract. A defence: the
    /// call resolves to an instantiated signature, and a member type with
    /// a `this` parameter (INT-039) is refused where the script writes it;
    /// a package's function type has none.
    fn refuse_union_call(&mut self, node: Node, callee: Node) -> super::script::Stop {
        let construct = format!(
            "a call of a value of the union type `{}`",
            self.recorded_text(callee)
        );
        self.refuse(node, &construct)
    }
}

/// Whether a value of `ty` is a union's every member of which is a
/// function type (aliases' labels aside).
fn is_union_of_functions(ty: &Type) -> bool {
    matches!(ty.peel(), Type::Union(members)
        if members.iter().all(|member| matches!(member.peel(), Type::Function { .. })))
}
