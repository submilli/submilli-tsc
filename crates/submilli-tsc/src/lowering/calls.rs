//! Calls into the global scope and of the script's generic functions
//! (INT-014, D-177).
//!
//! What a call names was resolved by the checker; the callee's signature
//! is the declaration's (`declared`), which holds what the back end needs
//! and the checker cannot carry. A call lowers to the dispatch kind the
//! back end reads (`docs/runtime-contract.md` §2.6):
//!
//! - a function of a package or of one of its namespaces (`parseInt`,
//!   `Math.floor`, an imported `v4`): `Call` of its mangled name;
//! - a method of an interface of the global scope (`s.toUpperCase()`,
//!   `console.log(…)`), or a value of an interface with a call signature
//!   (`String(x)`, `Member::CallSignature`): `MethodCall` with the
//!   declaring interface, or `GenericMethodCall` when a parameter or the result sits
//!   in the back end's erased slot, whose arguments are boxed at the
//!   call: `unknown`, a union or a type parameter for a method of an
//!   interface of no type parameter (upstream's `infer_method_call`), and
//!   what the declaration types by a type parameter for a method of a
//!   generic interface (`xs.indexOf(x)` of an array; upstream's
//!   `infer_generic_method_call`);
//! - `assert`, `JSON.parse`, `JSON.stringify`: `IntrinsicCall`;
//! - a generic function of the script: `GenericCall` with the call's type
//!   arguments, each argument's `is_generic` (its parameter's declared
//!   type sits in the erased slot, `Type::lowers_to_erased_slot`) and the
//!   `return_cast` of a result that does.
//!
//! The arguments are one per parameter: an omitted one is its parameter's
//! default, spliced, and the ones a rest parameter takes are packed into
//! an array; the call's `authored_arguments` keep the written ones. A
//! call's type and a rest parameter's element type are the checker's, of
//! the signature the call resolved to (INT-005): TypeScript's reading of
//! the declaration, at the receiver's type arguments.

use std::rc::Rc;

use submilli_front_end::type_size::check;
use submilli_front_end::typed_ast::{GenericArgument, Intrinsic, TypedArrayElement, TypedExprKind};
use submilli_front_end::{
    DefaultValue, ExprId, MangledName, Member, MemberKey, MethodSig, Param, Type, TypeKind,
    TypeSymbol, ValueKind, ValueSymbol, mangle,
};

use super::declared::{
    InterfaceMember, MemberKind, ParameterFacts, RestParameter, TypeDeclaration,
    generic_result_is_erased, needs_box, result_is_erased,
};
use super::members::shortened;
use super::script::{GenericSignature, Lowerer, Step, Stop};
use super::types::TypeLimit;
use super::validate::MethodKey;
use crate::prelude::{
    Node, ObjectFlags, SignatureId, SymbolFlags, SyntaxKind, TypeFlags, TypeId,
    is_entity_name_expression,
};
use crate::sources::text_of;

impl<'l> Lowerer<'l, '_> {
    /// The call `node` of the name `callee`, which resolved to `symbol`, a
    /// name the script does not declare.
    pub(super) fn lower_named_call(
        &mut self,
        node: Node,
        callee: Node,
        symbol: crate::prelude::SymbolId,
    ) -> Step<(TypedExprKind, Type)> {
        if let Some(intrinsic) = self.intrinsic(symbol) {
            return self.lower_intrinsic_call(node, intrinsic);
        }
        match self.declared_value(symbol) {
            Some(value) if matches!(value.kind, ValueKind::Function { .. }) => {
                self.lower_function_call(node, value)
            }
            // A value of the global scope that is called (`String(x)`).
            Some(_) => self.lower_value_call(node, callee),
            None => {
                let name = text_of(callee.text(self.ast));
                Err(self.refuse(callee, &format!("the reference to `{name}`")))
            }
        }
    }

    /// The call `node` of the member `callee` (`a.b(…)`).
    pub(super) fn lower_member_call(
        &mut self,
        node: Node,
        callee: Node,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        if callee.question_dot_token(ast).is_some() {
            return Err(self.refuse_syntax(node, "an optional chain"));
        }
        let left = callee.expression(ast);
        let member = self
            .checker
            .typed_facts()
            .expression(callee)
            .and_then(|facts| facts.symbol);
        let Some(member) = member else {
            // A member of a value the checker reads as `never` is none.
            if self.is_never(left) {
                return Err(self.refuse_of_never(node, left, "a member"));
            }
            return Err(self.refuse(node, "a call of a callee that is not a name"));
        };
        // A member of a namespace or of a package's namespace binding is
        // named, not read: its left side has no value and no effect.
        let named = is_entity_name_expression(ast, left);
        if let Some(intrinsic) = self.intrinsic(member)
            && named
        {
            return self.lower_intrinsic_call(node, intrinsic);
        }
        if let Some(value) = self.declared_value(member) {
            if !named {
                return Err(self.refuse(node, "a call of a callee that is not a name"));
            }
            return match value.kind {
                ValueKind::Function { .. } => self.lower_function_call(node, value),
                _ => self.lower_value_call(node, callee),
            };
        }
        // A method that is not one interface's own for every value of the
        // receiver is decided by the value (INT-019), but one the
        // receiver's interface inherits from a base that is no interface.
        let found = match self.member_not_of_one_interface(left, member) {
            None => self
                .interface_member(member)
                .or_else(|| self.receiver_entry_member(left, member)),
            Some(why) => match self.receiver_entry_member(left, member) {
                Some(found) => Some(found),
                None => return Err(self.refuse_member_not_of_one_interface(callee, why)),
            },
        };
        match found {
            Some(InterfaceMember {
                owner,
                kind: MemberKind::Method(key, sig),
            }) => {
                // `BigInt.fromString`, which the prelude declares as a
                // method since SUB-2202 for front ends to read, is the back
                // end's intrinsic (upstream's `Intrinsic::BigIntFromString`):
                // no host function has its name (INT-020 lowers it).
                if key == MemberKey::Named("fromString")
                    && owner.mangled_name == mangle::prelude("BigIntConstructor")
                {
                    return Err(self.refuse(node, "a call of `BigInt.fromString`"));
                }
                let method = Method {
                    owner,
                    key,
                    sig,
                    at: callee.name(ast),
                };
                self.lower_method_call(node, left, &method)
            }
            // A property that holds a function, or a member of the
            // script's own types (INT-019).
            _ => Err(self.refuse(node, "a call of a callee that is not a name")),
        }
    }

    /// Whether the checker recorded `never` for `node`.
    pub(super) fn is_never(&self, node: Node) -> bool {
        self.checker
            .typed_facts()
            .expression(node)
            .is_some_and(|facts| self.checker.ty(facts.ty).flags.intersects(TypeFlags::NEVER))
    }

    /// The refusal of `node`, `what` ("a member", "a call") of `value`,
    /// which the checker reads as `never`: no member and no signature
    /// resolves there, so nothing says what to read or call. TypeScript
    /// reports no error for it. Where no value reaches the place the code
    /// never runs, and the repair is to remove it; where one does, the
    /// `never` is the type of an unfinished flow analysis of the pin's
    /// (row `loop-incomplete-narrowing`, whose decision is PRF-005's).
    /// The note names both, with the repairs that row names.
    pub(super) fn refuse_of_never(&mut self, node: Node, value: Node, what: &str) -> Stop {
        let text = self.source_text(value);
        let note = format!(
            "the type checker reads `{text}` as `never` here, so to TypeScript no value reaches this place. If none does, this code never runs: remove it. If one does, TypeScript's flow analysis lost it (it can, for a variable that a loop assigns): copy the variable into a `const` inside the loop and use the `const`, and give the function a return type if it has none"
        );
        self.refuse_with_note(node, &format!("{what} of a value of type `never`"), note)
    }

    /// The call signature of the entry of the interface `ty` (an instance
    /// of a script's or the global scope's interface), where its call
    /// signature is declared by no call signature of an interface.
    fn inherited_call_member(&mut self, ty: TypeId) -> Option<InterfaceMember<'l>> {
        let owner = self.interface_entry_of(ty)?;
        let TypeKind::Interface { call, .. } = &owner.kind else {
            return None;
        };
        Some(InterfaceMember {
            owner,
            kind: MemberKind::Method(MemberKey::Call, call.as_ref()?),
        })
    }

    /// The entry of the interface `ty` is an instance of (a script's or
    /// the global scope's), if it is one.
    pub(super) fn interface_entry_of(&mut self, ty: TypeId) -> Option<&'l TypeSymbol> {
        let (flags, object_flags, symbol) = {
            let data = self.checker.ty(ty);
            (data.flags, data.object_flags, data.symbol)
        };
        if !flags.intersects(TypeFlags::OBJECT) || symbol.is_nil() {
            return None;
        }
        let is_interface = object_flags.intersects(ObjectFlags::INTERFACE)
            || (object_flags.intersects(ObjectFlags::REFERENCE)
                && self
                    .checker
                    .sym(symbol)
                    .flags
                    .intersects(SymbolFlags::INTERFACE));
        if !is_interface {
            return None;
        }
        match self.type_declaration(symbol) {
            TypeDeclaration::Declared(owner, _)
                if matches!(owner.kind, TypeKind::Interface { .. }) =>
            {
                Some(owner)
            }
            _ => None,
        }
    }

    /// The call `node` of the value `callee`, whose type is an interface
    /// of the global scope with a call signature (`String(x)`): a call
    /// through its call signature on the value. Any other callee is outside the
    /// subset.
    pub(super) fn lower_value_call(
        &mut self,
        node: Node,
        callee: Node,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        // A value of a union of types is called by the signature of the
        // type it has at run time, where the checker's union signature
        // carries the first member's declaration (INT-021).
        let callee_ty = self
            .checker
            .typed_facts()
            .expression(callee)
            .map(|facts| facts.ty);
        let callee_is_union = callee_ty.is_some_and(|ty| {
            let apparent = self.checker.get_apparent_type_exported(ty);
            self.checker.ty(apparent).flags.intersects(TypeFlags::UNION)
        });
        if callee_is_union {
            let construct = format!(
                "a call of a value of the union type `{}`",
                self.recorded_text(callee)
            );
            return Err(self.refuse(node, &construct));
        }
        let declaration = self
            .resolved_signature(node)
            .map(|signature| self.checker.sig(signature).declaration)
            .filter(|declaration| {
                declaration.is_some() && declaration.kind(ast) == SyntaxKind::CallSignature
            });
        let member = match declaration {
            // A call signature of an interface, or one an interface
            // inherits from an alias of an object type (its type
            // literal's): its entry's call signature.
            Some(declaration) => self
                .declared_member(declaration)
                .or_else(|| callee_ty.and_then(|ty| self.inherited_call_member(ty))),
            // A call signature an interface inherits from a base that is no
            // interface (an alias of a function type, CD-005): its entry's
            // call signature, the interface's own in the contract.
            None => callee_ty.and_then(|ty| self.inherited_call_member(ty)),
        };
        match member {
            // A call signature's member is the entry's `call` (`declared`).
            Some(InterfaceMember {
                owner,
                kind: MemberKind::Method(key, sig),
            }) => {
                let method = Method {
                    owner,
                    key,
                    sig,
                    at: callee,
                };
                self.lower_method_call(node, callee, &method)
            }
            // A name that holds a value the lowering does not call: one
            // of a type parameter, called through its bound (INT-021).
            _ if is_entity_name_expression(ast, callee) => {
                // A value the checker reads as `never` has no signature.
                if self.is_never(callee) {
                    return Err(self.refuse_of_never(node, callee, "a call"));
                }
                let construct =
                    format!("a call of a value of type `{}`", self.recorded_text(callee));
                Err(self.refuse(node, &construct))
            }
            _ => Err(self.refuse(node, "a call of a callee that is not a name")),
        }
    }

    /// The signature the checker resolved the call `node` to.
    fn resolved_signature(&self, node: Node) -> Option<SignatureId> {
        self.checker
            .typed_facts()
            .expression(node)
            .and_then(|facts| facts.signature)
    }

    /// A call of the function `value` of a package: `Call` of its mangled
    /// name. A generic function and a type guard are outside the subset.
    fn lower_function_call(
        &mut self,
        node: Node,
        value: &'l ValueSymbol,
    ) -> Step<(TypedExprKind, Type)> {
        let ValueKind::Function {
            generics,
            params,
            ret,
            type_predicate,
            ..
        } = &value.kind
        else {
            // A defence: the callers pass a function.
            return Err(self.refuse_kind(node));
        };
        if !generics.is_empty() {
            let construct = format!(
                "a call of the generic function `{}`",
                shortened(&value.name)
            );
            return Err(self.refuse(node, &construct));
        }
        if type_predicate.is_some() {
            let construct = format!("a call of the type guard `{}`", shortened(&value.name));
            return Err(self.refuse(node, &construct));
        }
        self.refuse_type_arguments(node)?;
        let facts = self.parameter_facts(params);
        let args = self.bind_arguments(node, params, &facts)?;
        let ty = self.recorded_type(node)?;
        let ty = self.value_type(node, ret, ty)?;
        self.externals
            .functions
            .entry(value.mangled_name.clone())
            .or_default()
            .insert(facts.arity(params));
        Ok((
            TypedExprKind::Call {
                mangled: value.mangled_name.clone(),
                args,
                type_predicate: None,
            },
            ty,
        ))
    }

    /// A call of the method `method` on the value `receiver`: `MethodCall`
    /// with the interface that declares the method. Where a parameter or
    /// the result sits in the back end's erased slot (`unknown`, a union),
    /// it is a `GenericMethodCall` whose flags box those arguments, as the
    /// back end's wrapper takes them (upstream's `infer_method_call`). A
    /// method with its own type parameters, an optional method and a type
    /// guard are outside the subset.
    fn lower_method_call(
        &mut self,
        node: Node,
        receiver: Node,
        method: &Method<'l>,
    ) -> Step<(TypedExprKind, Type)> {
        let (owner, sig) = (method.owner, method.sig);
        // What a call of the method cannot be yet: the adjective of a
        // method's refusal, as it names a method and a signature.
        let refusal = if !sig.overloads.is_empty() {
            // A caller's method of several signatures (the contract keeps
            // them since the re-pin of INT-017): the call names one
            // `MethodSig`, the first, whatever signature the checker
            // resolved (row `overloads`).
            Some(("overloaded method", "overloaded call signature"))
        } else if !sig.generics.is_empty() {
            Some(("generic method", "generic call signature"))
        } else if sig.predicate.is_some() {
            Some(("type guard", "call signature that is a type guard"))
        } else if sig.optional {
            // A defence: the pin rejects a plain call of a method that may
            // be absent (TS2722), and `m?.()` is an optional call.
            Some(("optional method", "optional call signature"))
        } else {
            None
        };
        if let Some((of_method, of_signature)) = refusal {
            let owner = shortened(&owner.name);
            let construct = match method.key {
                MemberKey::Named(name) => {
                    format!(
                        "a call of the {of_method} `{}` of `{owner}`",
                        shortened(name)
                    )
                }
                MemberKey::Call | MemberKey::Construct => {
                    format!("a call of the {of_signature} of `{owner}`")
                }
            };
            return Err(self.refuse(node, &construct));
        }
        self.refuse_type_arguments(node)?;
        let (receiver, _) = self.lower_receiver(receiver)?;
        let facts = self.parameter_facts(&sig.params);
        let args = self.bind_arguments(node, &sig.params, &facts)?;
        let ty = self.recorded_type(node)?;
        let member = match method.key {
            MemberKey::Named(_) => Member::Named(self.ident(method.at)?),
            // A signature has no name in the source: the callee's span.
            MemberKey::Call => Member::CallSignature(self.span(method.at)?),
            MemberKey::Construct => Member::ConstructSignature(self.span(method.at)?),
        };
        let iface = owner.mangled_name.clone();
        self.externals
            .methods
            .entry((iface.clone(), MethodKey::from(method.key)))
            .or_default()
            .insert(facts.arity(&sig.params));
        // A method of a generic interface boxes what its declaration
        // types by a type parameter (upstream's
        // `infer_generic_method_call`); one of an interface of no type
        // parameter what sits in the erased slot (`infer_method_call`).
        let of_generic =
            matches!(&owner.kind, TypeKind::Interface { generics, .. } if !generics.is_empty());
        let (boxed, boxes, boxed_result) = if of_generic {
            (&facts.erased, facts.erases, result_is_erased(&sig.ret))
        } else {
            (&facts.boxed, facts.boxes, needs_box(&sig.ret))
        };
        if !boxed_result && !boxes {
            return Ok((
                TypedExprKind::MethodCall {
                    receiver,
                    iface,
                    member,
                    args,
                    type_predicate: None,
                },
                ty,
            ));
        }
        let args = args
            .into_iter()
            .zip(boxed.iter().copied())
            .map(|(expr, is_generic)| GenericArgument { expr, is_generic })
            .collect();
        // The result comes back in the erased slot and is cast to the
        // declared type, which is the call's (`declared_call_type`).
        let return_cast = if boxed_result { Some(ty.clone()) } else { None };
        Ok((
            TypedExprKind::GenericMethodCall {
                receiver,
                iface,
                member,
                type_args: Vec::new(),
                args,
                return_cast,
                type_predicate: None,
            },
            ty,
        ))
    }

    /// `assert(…)`, `JSON.parse(…)` or `JSON.stringify(…)`.
    fn lower_intrinsic_call(
        &mut self,
        node: Node,
        intrinsic: Intrinsic,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        self.refuse_type_arguments(node)?;
        let args = match intrinsic {
            // The message a call leaves out is the parameter's default.
            // An intrinsic's parameters are the contract's, one or two.
            Intrinsic::Assert | Intrinsic::JsonParse => {
                let params = intrinsic.params();
                self.bind_arguments(node, &params, &ParameterFacts::of(&params))?
            }
            Intrinsic::JsonStringify => {
                // The written arguments, as the back end reads them
                // (upstream's `infer_json_stringify_call`): the value,
                // the replacer (`null` or `undefined`, as the internal
                // file declares it) and the indent. Every value:
                // JavaScript gives `undefined` for a function and for
                // `undefined`, at the type `string` TypeScript gives the
                // call (row `json-stringify-undefined`).
                let arguments = node.arguments(ast);
                // A defence: the pin rejects a call of another arity
                // (TS2554).
                if arguments.is_empty() || arguments.len() > 3 {
                    return Err(self.refuse_kind(node));
                }
                let mut args = Vec::with_capacity(arguments.len());
                for argument in arguments.iter() {
                    args.push(self.lower_expression(argument)?.0);
                }
                args
            }
            // A defence: the internal file declares no other intrinsic.
            _ => return Err(self.refuse_kind(node)),
        };
        let ty = self.recorded_type(node)?;
        Ok((
            TypedExprKind::IntrinsicCall {
                kind: intrinsic,
                args,
            },
            ty,
        ))
    }

    /// A call of the script's generic function `mangled`, of the signature
    /// `signature`: `GenericCall` with the type arguments the checker
    /// inferred or the call wrote.
    pub(super) fn lower_generic_call(
        &mut self,
        node: Node,
        mangled: MangledName,
        signature: &Rc<GenericSignature>,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let arguments = node.arguments(ast);
        // A defence: the pin rejects a call of another arity (TS2554).
        if arguments.len() != signature.params.len() {
            return Err(self.refuse_kind(node));
        }
        // The call's type arguments, one per type parameter of its
        // callee, as the check resolved them: read where they are kept,
        // each lowered in its turn, so a call refused at one has read no
        // other.
        let type_arguments = self
            .resolved_signature(node)
            .and_then(|resolved| self.checker.resolved_type_arguments(resolved))
            .filter(|resolved| resolved.len() == signature.type_parameters);
        // A defence: a generic call resolves to an instantiated signature
        // of its callee, which has the callee's type parameters.
        let Some(type_arguments) = type_arguments else {
            return Err(self.refuse_kind(node));
        };
        let span = self.span(node)?;
        // The arguments first: one that reads a declaration refused
        // elsewhere is that error's, and the type argument inferred from
        // it no second one.
        let mut args = Vec::new();
        for (argument, param) in arguments.iter().zip(&signature.params) {
            let (expr, _) = self.lower_expression(argument)?;
            args.push(GenericArgument {
                expr,
                is_generic: param.lowers_to_erased_slot(),
            });
        }
        let mut type_args = Vec::new();
        for type_argument in type_arguments.iter() {
            let lowered = self.lower_type_at(*type_argument, node)?;
            // Tested where the callee asks.
            self.record_runtime_type_test(&lowered, span)?;
            type_args.push(lowered);
        }
        let ty = self.recorded_type(node)?;
        // A result declared as a type parameter, as `unknown`, as a union
        // or as a refinement of one of them comes back in the erased slot.
        let erased = generic_result_is_erased(&signature.ret);
        let return_cast = if erased { Some(ty.clone()) } else { None };
        Ok((
            TypedExprKind::GenericCall {
                mangled,
                type_args,
                args,
                return_cast,
                type_predicate: None,
            },
            ty,
        ))
    }

    /// The receiver of a member, `node`, lowered. A value whose type is a
    /// type parameter is viewed through the parameter's bound: a `Cast` to
    /// the refinement of the parameter by the bound, with no check, as the
    /// bound is proven. Gives the receiver and its type.
    pub(super) fn lower_receiver(&mut self, node: Node) -> Step<(ExprId, Type)> {
        let receiver = super::expressions::skip_parentheses(self.ast, node);
        let recorded = self
            .checker
            .typed_facts()
            .expression(receiver)
            .map(|facts| facts.ty);
        let generic = recorded.filter(|ty| {
            self.checker
                .ty(*ty)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
        });
        let Some(parameter) = generic else {
            return self.lower_expression(receiver);
        };
        // The view is a level of the tree above the value.
        self.enter(receiver)?;
        let viewed = self.lower_bound_view(receiver, parameter);
        self.leave();
        viewed
    }

    fn lower_bound_view(&mut self, receiver: Node, parameter: TypeId) -> Step<(ExprId, Type)> {
        let (value, value_ty) = self.lower_expression(receiver)?;
        let refined = self.refined_by_bound(receiver, parameter, value_ty)?;
        let span = self.span(receiver)?;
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
    }

    /// The refinement of `value_ty`, the lowered type parameter
    /// `parameter` of the value `receiver`, by the parameter's bound, which
    /// the value's members are read from.
    pub(super) fn refined_by_bound(
        &mut self,
        receiver: Node,
        parameter: TypeId,
        value_ty: Type,
    ) -> Step<Type> {
        // A bound that is itself a type parameter (`U extends T`) has its
        // bound's members: the view is through the first bound that is
        // none, which the checker resolves.
        let bound = self.checker.get_base_constraint_of_type(parameter);
        // A defence: the pin finds no member on a type parameter of no
        // bound (TS2339).
        if bound.is_nil()
            || self
                .checker
                .ty(bound)
                .flags
                .intersects(TypeFlags::TYPE_PARAMETER)
        {
            return Err(self.refuse_kind(receiver));
        }
        let lowered = self.lower_type_at(bound, receiver)?;
        let refined = Type::Refined {
            original: Box::new(value_ty),
            ty: Box::new(lowered),
        };
        // The refinement is a level above its bound: every type of the
        // tree is within the contract's limits.
        if let Err(exceeded) = check(&refined) {
            let span = self.span(receiver)?;
            return Err(Stop::Failed(
                TypeLimit::from(exceeded).into_failure(Some(span)),
            ));
        }
        Ok(refined)
    }

    /// A defence: the pin rejects type arguments to a callee of no type
    /// parameter (TS2558).
    fn refuse_type_arguments(&mut self, node: Node) -> Step<()> {
        if node.type_arguments(self.ast).is_empty() {
            Ok(())
        } else {
            Err(self.refuse_kind(node))
        }
    }

    /// The arguments of the call `node` for the declared parameters
    /// `params`, one per parameter (upstream's `bind_param_call_args`):
    /// the written ones in order, then each omitted parameter's default,
    /// and the ones past the fixed parameters packed into the rest
    /// parameter's array. The written arguments are recorded as the call's
    /// `authored_arguments` when the call has a rest parameter or leaves
    /// an argument out.
    fn bind_arguments(
        &mut self,
        node: Node,
        params: &[Param],
        facts: &ParameterFacts,
    ) -> Step<Vec<ExprId>> {
        let ast = self.ast;
        let arguments = node.arguments(ast);
        let fixed = facts.fixed;
        let rest_element = match facts.rest {
            RestParameter::None => None,
            RestParameter::Packed => {
                // The element type is the checker's, of the signature the
                // call resolved to: a generic interface's method has it by
                // the receiver's type arguments (`push` of a `string[]`).
                let element = self.rest_element_type(node, fixed)?;
                Some(element)
            }
            RestParameter::Unpacked => {
                let construct = format!(
                    "a call that packs its arguments into `{}`",
                    self.parameter_text(node, fixed)
                );
                return Err(self.refuse(node, &construct));
            }
        };
        // A defence: the pin rejects a call of another arity (TS2554,
        // TS2555).
        let count = arguments.len();
        if count < facts.required || (rest_element.is_none() && count > fixed) {
            return Err(self.refuse_kind(node));
        }
        let mut args = Vec::with_capacity(count);
        for (index, argument) in arguments.iter().enumerate() {
            // An argument of the rest parameter is below its array.
            let packed = index >= fixed;
            if packed {
                self.enter(argument)?;
            }
            let lowered = self.lower_expression(argument);
            if packed {
                self.leave();
            }
            args.push(lowered?.0);
        }
        let span = self.span(node)?;
        if rest_element.is_some() || args.len() < params.len() {
            let authored = args.iter().copied().map(TypedArrayElement::Value).collect();
            self.keep_authored_arguments(span, authored);
        }
        let omitted = params
            .iter()
            .zip(&facts.undefined_when_omitted)
            .take(fixed)
            .skip(args.len());
        for (param, undefined_when_omitted) in omitted {
            let (kind, ty) = self.default_argument(node, param, *undefined_when_omitted)?;
            args.push(self.push_spliced(node, kind, ty)?);
        }
        if let Some(element) = rest_element {
            // The array keeps its element type beside its own.
            let elements = args
                .iter()
                .skip(fixed)
                .copied()
                .map(TypedArrayElement::Value)
                .collect();
            args.truncate(fixed);
            let array = self.push_spliced(
                node,
                TypedExprKind::ArrayLiteral {
                    elements,
                    element_ty: element.clone(),
                },
                Type::Array(Box::new(element)),
            )?;
            args.push(array);
        }
        Ok(args)
    }

    /// The type of the elements of the rest parameter, the parameter
    /// `index`, of the signature the call `node` resolved to; of an
    /// intrinsic, which has none, the refusal of the call.
    fn rest_element_type(&mut self, node: Node, index: usize) -> Step<Type> {
        let parameter = self
            .resolved_signature(node)
            .and_then(|signature| self.checker.sig(signature).parameters.get(index).copied());
        // A defence: a call's signature has the parameters its
        // declaration renders, the rest parameter an array.
        let Some(parameter) = parameter else {
            return Err(self.refuse_kind(node));
        };
        let rest = self.checker.get_type_of_symbol(parameter);
        match self.lower_type_at(rest, node)?.peel() {
            Type::Array(element) => Ok((**element).clone()),
            _ => Err(self.refuse_kind(node)),
        }
    }

    /// The value an omitted argument of `param` has (upstream's
    /// `synthesize_default_arg`): its default, a literal of the literal's
    /// own type, or `undefined` for a parameter of no default that is
    /// optional or accepts `void` (`undefined_when_omitted`,
    /// `ParameterFacts`). A default that is an array, an object, an enum
    /// member or a global is outside the subset (INT-021).
    fn default_argument(
        &mut self,
        node: Node,
        param: &Param,
        undefined_when_omitted: bool,
    ) -> Step<(TypedExprKind, Type)> {
        Ok(match &param.default {
            Some(DefaultValue::Number(number))
            | Some(DefaultValue::OmittedNumber {
                omitted: number, ..
            }) => (TypedExprKind::Number(*number), Type::Number),
            Some(DefaultValue::String(text)) | Some(DefaultValue::OmittedString(text)) => {
                (TypedExprKind::String(text.clone()), Type::String)
            }
            Some(DefaultValue::Boolean(value)) => (TypedExprKind::Boolean(*value), Type::Boolean),
            Some(DefaultValue::Null) => (TypedExprKind::Null, Type::Null),
            Some(DefaultValue::Undefined) => (TypedExprKind::Undefined, Type::Undefined),
            None if undefined_when_omitted => (TypedExprKind::Undefined, Type::Undefined),
            Some(
                DefaultValue::EmptyArray
                | DefaultValue::EmptyObject
                | DefaultValue::GlobalConst(_)
                | DefaultValue::EnumVariant { .. },
            ) => {
                let construct = format!(
                    "a call that leaves out the argument `{}`",
                    shortened(&param.name)
                );
                return Err(self.refuse(node, &construct));
            }
            // A defence: the pin rejects a call that leaves out a required
            // argument (TS2554), checked above.
            None => return Err(self.refuse_kind(node)),
        })
    }

    /// The checker's text of the type of the parameter `index` of the
    /// signature the call `node` resolved to, which it shortens, for a
    /// refusal's phrase.
    fn parameter_text(&mut self, node: Node, index: usize) -> String {
        let parameter = self
            .resolved_signature(node)
            .and_then(|signature| self.checker.sig(signature).parameters.get(index).copied());
        match parameter {
            Some(parameter) => {
                let ty = self.checker.get_type_of_symbol(parameter);
                self.type_text(ty)
            }
            // A defence: a call's signature has the parameters its
            // declaration renders.
            None => "?".to_string(),
        }
    }

    /// A node the lowering makes for the call `node` (a default argument,
    /// the rest parameter's array): a level of the tree below the call,
    /// with the call's span.
    fn push_spliced(&mut self, node: Node, kind: TypedExprKind, ty: Type) -> Step<ExprId> {
        self.enter(node)?;
        let pushed = self
            .span(node)
            .and_then(|span| self.push_expr(kind, span, ty));
        self.leave();
        pushed
    }
}

/// A method of an interface of the global scope as a call names it.
struct Method<'d> {
    owner: &'d TypeSymbol,
    key: MemberKey<'d>,
    sig: &'d MethodSig,
    /// The node of the member's span: the name's, or the callee's for the
    /// call signature.
    at: Node,
}
