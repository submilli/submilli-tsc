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
use submilli_front_end::{ExprId, GenericArgument, GenericParameters, Member, Span, Type};

use super::calls::{ValueCall, covered_view};
use super::script::{Lowerer, Step};
use super::validate::{Arity, MethodKey};
use crate::generic_conversions::ConditionalCallee;
use crate::prelude::{
    FxHashMap, Node, SignatureId, SignatureKind, SyntaxKind, TypeFlags, TypeId, UnionReduction,
};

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
pub(super) enum ObjectSignature {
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
        self.is_generic_callee_type(ty).then_some(ByType::Bound)
    }

    /// Whether the checker's type `ty` of a callee is a type parameter's
    /// or a generic intersection's (`F & {}`, `NonNullable<F>`, the type of
    /// `g!`; `F & { tag?: 1 }`), which TypeScript calls through its
    /// apparent type, its base constraint's (I-213), or a generic indexed
    /// access's (`c[k]()` of an `I[K]`, `K extends "m"`, I-363), or a deferred
    /// conditional type's (`Exclude<F, string>`, I-598).
    pub(super) fn is_generic_callee_type(&mut self, ty: TypeId) -> bool {
        self.checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
            || self.is_generic_intersection(ty)
            || self.is_bounded_indexed_access(ty)
            || self.is_bounded_conditional(ty)
    }

    /// The view of `value_ty`, the lowered type of a callee `at` of the
    /// checker's type `ty`, a generic callee's
    /// ([`Self::is_generic_callee_type`]): a type parameter's refinement by
    /// its bound, a generic intersection's
    /// ([`Self::intersection_callee_view`]).
    pub(super) fn generic_callee_view(
        &mut self,
        at: Node,
        ty: TypeId,
        value_ty: Type,
    ) -> Step<Type> {
        if self.is_generic_intersection(ty) {
            self.intersection_callee_view(at, ty, value_ty)
        } else {
            self.refined_by_bound(at, ty, value_ty)
        }
    }

    /// The call `node` of the value `callee`, which its type decides (see
    /// the module documentation): the callee first, then the
    /// arguments, as JavaScript evaluates them, bound to the signature's
    /// parameters (INT-037); a value of a generic function type is called
    /// at the call's type arguments (INT-038), a conditional callee with a
    /// generic branch through its instances ([`Self::conditional_callee`],
    /// INT-048), a bound of a generic function type at the call's type
    /// arguments (INT-049), and a union-typed callee with a generic member
    /// is row `generic-value-conversions`' STC0036.
    pub(super) fn lower_call_by_type(
        &mut self,
        node: Node,
        callee: Node,
        receiver: Option<&super::dispatch::Temporary>,
    ) -> Step<(TypedExprKind, Type)> {
        if let Some(call) = self.overload_object_call(node, callee, receiver)? {
            return Ok(call);
        }
        let resolved = self.resolved_signature(node);
        // A union with a member that is no function type (an interface with
        // a call signature, `StringConstructor`) is called through the call
        // signature of whatever object the value is (upstream's
        // `union_has_interface_member`: a `MethodCall` of `Object`'s call
        // signature on the value), as the checker's union signature calls
        // it. (A union of function types the contract does not tell apart
        // is one function type: `((x: number) => number) | ((y: number) =>
        // number)`.)
        // A defence: a union with a member of a type parameter bounded by a
        // generic function type is called through its plain union
        // signature, which would call that member with no type arguments
        // (INT-050's review, round 9; the base ran it so).
        if self.has_generic_bounded_member(callee) {
            return Err(self.refuse_union_call(node, callee));
        }
        if let Some(callee_ty) = self.callee_type(callee)
            && matches!(callee_ty.peel(), Type::Union(_))
            && (!is_union_of_functions(&callee_ty) || self.spreads_an_unknown_count(node)?)
        {
            let lowered = match resolved {
                Some(signature) => self.lower_signature_type(signature, node)?,
                None => None,
            };
            let Some(signature) = lowered else {
                return Err(self.refuse_union_call(node, callee));
            };
            // Where the call passes a receiver (a chain's `o.m?.()`), the
            // value is viewed as the union signature's function type and
            // called with it, as an interface's value is
            // ([`Self::lower_signature_view_call`]): `Object`'s
            // `MethodCall` passes no `this` (I-350).
            if let (Some(receiver), Some(resolved)) = (receiver, resolved) {
                return self.lower_signature_view_call(node, callee, resolved, receiver);
            }
            return self.lower_object_call(node, callee, &signature, ObjectSignature::Call);
        }
        // The callee (a type parameter's viewed through its bound, a level
        // above it, `lower_receiver`), cast to the union's signature a level
        // above that where it holds a union of function types. (A callee the
        // checker typed through its error recovery, a placeholder, INT-026,
        // has no function type: its refusal is covered by its error.)
        let registered = self.conditional_callee(callee, resolved);
        let lowered = match self.generic_intersection_callee(callee) {
            Some(ty) => self.reach(|lowerer| lowerer.lower_intersection_callee(callee, ty)),
            None => self.reach(|lowerer| lowerer.lower_receiver(callee)),
        };
        for registered in registered.iter().flatten() {
            self.callee_instances.remove(registered);
            self.retyped.remove(registered);
        }
        let ((value, value_ty), reached) = lowered?;
        let ((value, value_ty), reached) = self.reach_view(reached, |lowerer| {
            lowerer.view_as_signature(node, callee, (value, value_ty, reached), resolved)
        })?;
        let (value, value_ty) = self.at_passed_arguments(node, (value, value_ty), reached)?;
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
        // (TS2558); those of a conditional callee instantiate its generic
        // branches.
        if generics.is_empty() && !node.type_arguments(self.ast).is_empty() && registered.is_none()
        {
            return Err(self.refuse_kind(node));
        }
        // Its parameters bind the arguments (INT-037).
        let receiver = self.receiver_read(node, receiver)?;
        let ValueCall {
            args,
            ty,
            type_args,
        } = self.bind_value_call(node, (&params, optional, has_rest), &generics)?;
        Ok((
            TypedExprKind::CallClosure {
                callee: value,
                receiver,
                args,
                type_args,
            },
            ty,
        ))
    }

    /// The value `value` of an interface with the call signature
    /// `signature`, built at the current level and entered `reached`
    /// levels below it, viewed as the signature's function type (a `Cast`
    /// with no check a level above it, at `span`): the value is the
    /// function the interface describes, which a `CallClosure` calls with
    /// a receiver (CD-020 (b), I-271; `dispatch`'s
    /// `interface_signature_view`, [`Self::lower_signature_view_call`]).
    /// Gives the view and the function type.
    pub(super) fn signature_view(
        &mut self,
        node: Node,
        span: Span,
        (value, reached): (ExprId, u32),
        signature: SignatureId,
    ) -> Step<(ExprId, Type)> {
        // A defence: a call signature lowers to a function type.
        let Some(function) = self.lower_signature_type(signature, node)? else {
            return Err(self.refuse_kind(node));
        };
        // The value sinks a level below the view.
        self.sink(node, reached, 1)?;
        let view = self.push_expr(
            TypedExprKind::Cast {
                value,
                target_ty: function.clone(),
                check: None,
            },
            span,
            function.clone(),
        )?;
        Ok((view, function))
    }

    /// The call `node` of the value `callee` of an interface with the call
    /// signature `signature`, passing the held `receiver` as `this`: the
    /// value viewed (a `Cast` with no check) as the signature's function
    /// type, which a `CallClosure` with the receiver calls, as `dispatch`'s
    /// `interface_signature_view` does for a dispatched group's held
    /// function (CD-020 (b), I-271). Its parameters bind the arguments.
    pub(super) fn lower_signature_view_call(
        &mut self,
        node: Node,
        callee: Node,
        signature: SignatureId,
        receiver: &super::dispatch::Temporary,
    ) -> Step<(TypedExprKind, Type)> {
        let ((value, value_ty), reached) =
            self.reach(|lowerer| lowerer.lower_expression(callee))?;
        // A defence: the callee is a chain's held value viewed as present
        // (its only caller), never a placeholder of the checker's error
        // recovery (INT-026).
        if value_ty == Type::Error {
            return Err(super::script::Stop::Covered);
        }
        let span = self.span(callee)?;
        let ((view, function), reached) = self.reach_view(reached, |lowerer| {
            lowerer.signature_view(node, span, (value, reached), signature)
        })?;
        let (view, function) = self.at_passed_arguments(node, (view, function), reached)?;
        // A defence: a signature's view is of a function type.
        let Type::Function {
            generics,
            params,
            optional,
            has_rest,
            ..
        } = function
        else {
            return Err(self.refuse_kind(node));
        };
        let receiver = self.receiver_read(node, Some(receiver))?;
        let ValueCall {
            args,
            ty,
            type_args,
        } = self.bind_value_call(node, (&params, optional, has_rest), &generics)?;
        Ok((
            TypedExprKind::CallClosure {
                callee: view,
                receiver,
                args,
                type_args,
            },
            ty,
        ))
    }

    /// The conditional callee `callee` of a call that resolved to
    /// `resolved`, a branch of which is a value of a generic function type
    /// (INT-048, row `generic-value-conversions`), instantiated as
    /// `generic_conversions::conditional_callee` reads it: records each
    /// conditional's type and each generic branch's instance for the
    /// callee's lowering and gives the nodes recorded, which the caller
    /// removes after it; `None` for any other callee.
    fn conditional_callee(
        &mut self,
        callee: Node,
        resolved: Option<SignatureId>,
    ) -> Option<Vec<Node>> {
        let ConditionalCallee {
            type_args,
            unions,
            instances,
        } = crate::generic_conversions::conditional_callee(
            self.checker,
            self.ast,
            callee,
            resolved,
        )?;
        let mut registered = Vec::with_capacity(unions.len().saturating_add(instances.len()));
        for (conditional, union) in unions {
            self.retyped.insert(conditional, union);
            registered.push(conditional);
        }
        for (branch, instance) in instances {
            self.callee_instances
                .insert(branch, (type_args.clone(), instance));
            registered.push(branch);
        }
        Some(registered)
    }

    /// The checker's type of the callee `callee` (in parentheses or not)
    /// where it is a generic intersection's (I-213).
    pub(super) fn generic_intersection_callee(&mut self, callee: Node) -> Option<TypeId> {
        let callee = super::expressions::skip_parentheses(self.ast, callee);
        let ty = self.expression_facts(callee)?.ty;
        self.is_generic_intersection(ty).then_some(ty)
    }

    /// The callee `callee` (in parentheses or not), a value of the generic
    /// intersection `ty` (`F & {}`, `NonNullable<F>`, the type of `g!` of
    /// an `F extends ((x: number) => number) | undefined`; `F & { tag?: 1
    /// }`; I-213), viewed through its base constraint, as TypeScript calls
    /// it through its apparent type: a `Cast` with no check, a level of the
    /// tree above the value, to the value's refinement by the constraint,
    /// as a type parameter's value is viewed through its bound
    /// (`lower_receiver`).
    pub(super) fn lower_intersection_callee(
        &mut self,
        callee: Node,
        ty: TypeId,
    ) -> Step<(ExprId, Type)> {
        let callee = super::expressions::skip_parentheses(self.ast, callee);
        self.enter(callee)?;
        let viewed = self.lower_expression(callee).and_then(|(value, value_ty)| {
            covered_view(&value_ty)?;
            let refined = self.intersection_callee_view(callee, ty, value_ty)?;
            let span = self.span(callee)?;
            let cast = self.push_expr(
                TypedExprKind::Cast {
                    value,
                    target_ty: refined.clone(),
                    check: None,
                },
                span,
                refined.clone(),
            )?;
            Ok((cast, refined))
        });
        self.leave();
        viewed
    }

    /// The view of `value_ty`, the lowered type of the callee `callee` of
    /// the generic intersection `ty`: its refinement by the base
    /// constraint where that lowers to a function type (`F & {}` of an `F
    /// extends ((x: number) => number) | undefined`, whose constraint is
    /// the function type); otherwise by the function type of the
    /// constraint's one call signature, through which TypeScript calls it
    /// (`F & { tag?: 1 }`, whose constraint is the function type's
    /// intersection with the object type).
    pub(super) fn intersection_callee_view(
        &mut self,
        callee: Node,
        ty: TypeId,
        value_ty: Type,
    ) -> Step<Type> {
        let refined = self.refined_by_bound(callee, ty, value_ty.clone())?;
        if matches!(refined.peel(), Type::Function { .. }) {
            return Ok(refined);
        }
        let signature = self
            .generic_constraint(ty)
            .and_then(|constraint| self.only_call_signature(constraint));
        let function = match signature {
            // A generic one (`<U>(x: U) => U`, I-254) is the generic
            // function type of it, called at the call's type arguments.
            Some(signature) if !self.checker.sig(signature).type_parameters.is_empty() => {
                self.lower_generic_signature_type(signature, callee)?
            }
            Some(signature) => self.lower_signature_type(signature, callee)?,
            None => None,
        };
        let Some(function) = function else {
            // (The intersection's own text: of a dispatch group's field,
            // `callee` is the call, review round 10.)
            let construct = format!("a call of a value of type `{}`", self.type_text(ty));
            return Err(self.refuse(callee, &construct));
        };
        let refined = Type::Refined {
            original: Box::new(value_ty),
            ty: Box::new(function),
        };
        self.check_view(callee, &refined)?;
        Ok(refined)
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
        // A value of an intersection of one function type and object types
        // (a property's, I-249), or of a type parameter viewed through
        // such a bound, is called as its function.
        if function_parts(value_ty.peel()).is_some() {
            return self.view_function_part(node, callee, (value, value_ty, reached));
        }
        // (A union with a type parameter's member, `F | G` or `F | (() =>
        // R)` of a dispatch group's field, is called so too, INT-050; and
        // one the contract's union reduces to a type parameter, `F | (F &
        // { tag?: 1 })` to `F`, I-253, viewed as the signature's function
        // type through its bound.)
        // (Only a type parameter's own value: one viewed through its bound
        // already, `lower_receiver`, is called by what the bound is.)
        let union = is_union_of_callables(&value_ty);
        let collapsed = !union && matches!(super::elements::unlabeled(&value_ty), Type::TypeVar(_));
        if !union && !collapsed {
            return Ok((value, value_ty));
        }
        // A defence: a member of a type parameter's type whose bound has a
        // generic call signature is a generic function, which the union's
        // plain signature would call with no type arguments (INT-050's
        // review, round 9; the rule's `generic_member` reads the members'
        // own types).
        if self.has_generic_bounded_member(callee) {
            return Err(self.refuse_union_call(node, callee));
        }
        let lowered = match signature {
            Some(signature) => self.lower_signature_type(signature, node)?,
            None => None,
        };
        let Some(lowered) = lowered else {
            return Err(self.refuse_union_call(node, callee));
        };
        let lowered = if collapsed {
            Type::Refined {
                original: Box::new(value_ty),
                ty: Box::new(lowered),
            }
        } else {
            lowered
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

    /// The value `value` of the callee `callee`, of the lowered type
    /// `value_ty`, which the call `node` calls: where it is an
    /// intersection of one function type and object types
    /// ([`function_part`]: `((x: number) => number) & { tag?: 1 }`,
    /// I-249), viewed as its function, through which TypeScript calls it:
    /// a `Cast` with no check to the intersection's refinement by that
    /// part, a level of the tree above the value, which was built at the
    /// current level and entered `reached` levels below it (the back end
    /// calls a hybrid as the closure it holds); as it is otherwise.
    pub(super) fn view_function_part(
        &mut self,
        node: Node,
        callee: Node,
        (value, value_ty, reached): (ExprId, Type, u32),
    ) -> Step<(ExprId, Type)> {
        let function = match function_part(value_ty.peel()) {
            Some(function) if self.has_one_call_signature(callee) => function.clone(),
            // Where the callee's type has several call signatures (overloads:
            // several function types, `((x: number) => number) & ((x:
            // string) => string)`, or another part's, an interface's, `F &
            // StrFn`), TypeScript calls it by the one the arguments fit: the
            // function type whose signature the checker resolved the call to
            // (I-249). (One of an interface is called through it, `calls`.)
            // One of several function types is viewed at the call's
            // arguments (`overload_sets`).
            sole => {
                let view = if sole.is_some() {
                    self.resolved_function_part(node, callee, &value_ty)
                } else {
                    self.overload_view(node, callee, &value_ty)
                };
                match view {
                    Some(function) => function,
                    None => return Ok((value, value_ty)),
                }
            }
        };
        let viewed = Type::Refined {
            original: Box::new(value_ty.clone()),
            ty: Box::new(function),
        };
        // (Not of an intersection the program writes, whose view may be past
        // the limit where its type is not: I-2044.)
        let own = self.expression_facts(callee).map(|facts| facts.ty);
        if own.is_some_and(|own| self.is_of_package_functions(own)) {
            self.check_view(callee, &viewed)?;
        }
        let span = self.span(callee)?;
        self.sink(node, reached, 1)?;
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

    /// The function part of `value_ty`, the lowered type of the callee
    /// `callee` of the call `node`, an intersection of function types and
    /// parts that are not generic values, of several call signatures
    /// (overloads: `((x: number) => number) & ((x: string) => string)`, `F &
    /// StrFn`, I-249), through which TypeScript calls it: the part that lowers the
    /// checker's part of the intersection whose call signatures hold the
    /// one the call resolved to (`chooseOverload` picks one of
    /// `getSignaturesOfType`'s, each a part's). `None` where no one part
    /// does (a signature of another part, an interface's, an instance the
    /// call made). The intersection has as many parts as the checker made,
    /// each looked at once.
    pub(super) fn resolved_function_part(
        &mut self,
        node: Node,
        callee: Node,
        value_ty: &Type,
    ) -> Option<Type> {
        let parts = function_parts(value_ty.peel())?;
        let signature = self.resolved_signature(node)?;
        let callee = super::expressions::skip_parentheses(self.ast, callee);
        let ty = self.expression_facts(callee)?.ty;
        // (A value of a type parameter is called through its bound, which
        // its view holds: `f(1)` of an `F extends ((x: number) => number) &
        // ((x: string) => number)`, I-395.)
        let ty = if self
            .checker
            .ty(ty)
            .flags
            .intersects(crate::prelude::TypeFlags::TYPE_PARAMETER)
        {
            self.generic_constraint(ty)?
        } else {
            ty
        };
        // (Of `f?.(x)`, the type of the value that is called.)
        let ty = self.checker.get_non_nullable_type(ty);
        let constituents = match &self.checker.ty(ty).data {
            crate::prelude::TypeData::Intersection(intersection) => {
                intersection.union_or_intersection.types.to_vec()
            }
            // An overloaded function's own type (`overload_sets`).
            _ => vec![ty],
        };
        // The signature itself; where no part has it, the one of its
        // declaration: a call of an optional chain resolves to the
        // checker's copy of the signature (`getOptionalCallSignature`), and
        // one of a generic signature to its instance. Two
        // parts of one declaration (instances of one generic alias,
        // `G<number> & G<string>`) are told apart by the signature only.
        let declaration = self.checker.sig(signature).declaration;
        let mut held = Vec::new();
        let mut declared = Vec::new();
        for constituent in constituents {
            let signatures = self
                .checker
                .get_signatures_of_type(constituent, SignatureKind::CALL);
            let overloaded = signatures.len() > 1;
            for own in signatures.iter() {
                let found = (constituent, overloaded.then_some(*own));
                if *own == signature {
                    held.push(found);
                } else if declaration.is_some() && self.checker.sig(*own).declaration == declaration
                {
                    declared.push(found);
                }
            }
        }
        let (part, overload) = match (held.as_slice(), declared.as_slice()) {
            ([one], _) | ([], [one]) => *one,
            // Several parts of one signature or declaration: no one part.
            _ => return None,
        };
        // (The part was lowered with the callee's type: no refusal here.)
        let lowered = match overload {
            Some(own) => self.lower_overload(own).ok().flatten()?,
            None => self.lower_type(part).ok().flatten()?,
        };
        parts
            .into_iter()
            .find(|part| **part == lowered || *part.peel() == lowered)
            .cloned()
    }

    /// Whether the checker's type of the callee `callee` (in parentheses
    /// or not) has exactly one call signature (`getSignaturesOfType` of
    /// its apparent type).
    fn has_one_call_signature(&mut self, callee: Node) -> bool {
        let callee = super::expressions::skip_parentheses(self.ast, callee);
        let Some(ty) = self.expression_facts(callee).map(|facts| facts.ty) else {
            return false;
        };
        let apparent = self.checker.get_apparent_type(ty);
        self.checker
            .get_signatures_of_type(apparent, SignatureKind::CALL)
            .len()
            == 1
    }

    /// Whether the checker's type of the callee `callee` is a union with a
    /// member of a type parameter's (or a generic intersection's) type
    /// whose base constraint has a call signature with type parameters, or
    /// is a union that has one.
    fn has_generic_bounded_member(&mut self, callee: Node) -> bool {
        let callee = super::expressions::skip_parentheses(self.ast, callee);
        let Some(ty) = self.expression_facts(callee).map(|facts| facts.ty) else {
            // A defence: an unrecorded callee may be anything.
            return true;
        };
        // (A type parameter's value alone is called through its bound at the
        // call's type arguments, INT-049.)
        let members = match &self.checker.ty(ty).data {
            crate::prelude::TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => return false,
        };
        for member in members {
            // (Any type built from a type parameter: an indexed access, a
            // conditional type, read by its base constraint, review round
            // 10.)
            let instantiable = self
                .checker
                .ty(member)
                .flags
                .intersects(TypeFlags::INSTANTIABLE);
            if !instantiable && !self.is_generic_callee_type(member) {
                continue;
            }
            let constraint = self.checker.get_base_constraint_of_type(member);
            if constraint.is_nil() {
                return true;
            }
            let parts = match &self.checker.ty(constraint).data {
                crate::prelude::TypeData::Union(union) => {
                    union.union_or_intersection.types.to_vec()
                }
                _ => vec![constraint],
            };
            for part in parts {
                let generic = self
                    .checker
                    .get_signatures_of_type_exported(part, SignatureKind::CALL)
                    .iter()
                    .any(|signature| !self.checker.sig(*signature).type_parameters.is_empty());
                if generic {
                    return true;
                }
            }
        }
        false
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
    pub(super) fn callee_type(&mut self, callee: Node) -> Option<Type> {
        let ty = self.expression_facts(callee).map(|facts| facts.ty)?;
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
    /// as `any`, TS7009, each covering the refusal) is refused, and so is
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
        let Some(ty) = self.expression_facts(callee).map(|facts| facts.ty) else {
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
    /// call's signature ([`Self::object_call`]), the callee first, then the
    /// arguments.
    fn lower_object_call(
        &mut self,
        node: Node,
        callee: Node,
        signature: &Type,
        kind: ObjectSignature,
    ) -> Step<(TypedExprKind, Type)> {
        let (receiver, receiver_ty) = self.lower_receiver(callee)?;
        covered_view(&receiver_ty)?;
        let plain = GenericParameters::default();
        self.object_call(node, (callee, receiver), (signature, &plain), kind, None)
    }

    /// The call `node` of the value `receiver` (of the expression `callee`)
    /// by `signature`, the function type its arguments bind: a `MethodCall`
    /// of `Object`'s call signature on the value (upstream's
    /// `union_has_interface_member`); for a `new` of a union of constructor
    /// types, of `Object`'s construct signature (CD-015). Of an overload set
    /// (`overload_sets`), `generics` are the type parameters of the
    /// signature the call resolved to, whose type arguments it passes.
    /// `held` the temporaries of the written arguments, where they are held.
    pub(super) fn object_call(
        &mut self,
        node: Node,
        (callee, receiver): (Node, ExprId),
        (signature, generics): (&Type, &GenericParameters),
        kind: ObjectSignature,
        held: Option<&[super::dispatch::Temporary]>,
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
        // Its parameters bind the arguments (INT-037).
        let args = self.bind_by_function_type(node, params, *optional, *has_rest, &[], held)?;
        let type_args = self.value_call_type_arguments(node, generics)?;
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
                type_arguments: type_args.len(),
                predicate: false,
                defaults_to_array: false,
            });
        let ty = self.recorded_type(node)?;
        let call = if type_args.is_empty() {
            TypedExprKind::MethodCall {
                private_name: None,
                receiver,
                iface,
                member,
                args,
                type_predicate: None,
            }
        } else {
            let args = args.into_iter().map(|expr| GenericArgument {
                expr,
                is_generic: false,
            });
            TypedExprKind::GenericMethodCall {
                private_name: None,
                receiver,
                iface,
                member,
                type_args,
                args: args.collect(),
                return_cast: None,
                type_predicate: None,
            }
        };
        Ok((call, ty))
    }

    /// The checker's signature `signature` lowered as a function type, or
    /// `None` where it has none in the contract; a type limit is at
    /// `node`.
    pub(super) fn lower_signature_type(
        &mut self,
        signature: SignatureId,
        node: Node,
    ) -> Step<Option<Type>> {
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

    /// The generic function type of `signature`, a call signature with
    /// type parameters (`generic_values`), its type limit failing at
    /// `node`; `None` where it has no lowering.
    pub(super) fn lower_generic_signature_type(
        &mut self,
        signature: SignatureId,
        node: Node,
    ) -> Step<Option<Type>> {
        let lowered = self
            .lower_part(|lowerer, walk| lowerer.lower_generic_function_type(signature, 1, walk));
        match lowered {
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
    /// a `this` parameter (O-60's rejection, `receivers`) is refused where
    /// the script writes it; a package's function type has none.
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

/// Whether `ty` is a union each member of which is a function type, a
/// generic value whose bound gives its calls (`F | G`, `F | (() => R)`,
/// INT-050) or an intersection with one function part (INT-053): called
/// through the call's union signature.
fn is_union_of_callables(ty: &Type) -> bool {
    matches!(ty.peel(), Type::Union(members)
    if members.iter().all(|member| {
        matches!(member.peel(), Type::Function { .. })
            || super::validate::is_generic_value(member)
            || function_part(member.peel()).is_some()
    }))
}

/// The function parts of `ty`, an intersection (aliases' labels aside) of
/// function types (one at least) and parts that are not generic values: a
/// value of it is called as its function part ([`function_part`]) or, of
/// several call signatures, as the part the call resolved to
/// (`resolved_function_part`, I-249). `None` for any other type.
pub(super) fn function_parts(ty: &Type) -> Option<Vec<&Type>> {
    let Type::Intersection(parts) = super::elements::unlabeled(ty) else {
        return None;
    };
    let functions: Vec<&Type> = parts
        .iter()
        .filter(|part| matches!(part.peel(), Type::Function { .. }))
        .collect();
    let plain = parts
        .iter()
        .all(|part| !super::validate::is_generic_value(part));
    (!functions.is_empty() && plain).then_some(functions)
}

/// The function part of `ty`, an intersection (aliases' labels aside) of
/// exactly one function type and parts that are neither a function type
/// nor a generic value (`((x: number) => number) & { tag?: 1 }`, I-249): a
/// value of it is called as that function. `None` for any other type (a
/// generic intersection is viewed through its constraint,
/// `intersection_callee_view`).
pub(super) fn function_part(ty: &Type) -> Option<&Type> {
    let Type::Intersection(parts) = super::elements::unlabeled(ty) else {
        return None;
    };
    let mut functions = parts
        .iter()
        .filter(|part| matches!(part.peel(), Type::Function { .. }));
    let function = functions.next()?;
    let plain = parts
        .iter()
        .all(|part| !super::validate::is_generic_value(part));
    (functions.next().is_none() && plain).then_some(function)
}
