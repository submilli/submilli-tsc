//! Instantiation expressions of a value that is more than a generic
//! function (INT-101): `h<number>` where TypeScript instantiates a part of
//! the value's type and keeps the rest of it as it is
//! (`getInstantiationExpressionType`).
//!
//! - **Beside other values** (I-517, I-520): of a union, or of a generic
//!   value whose bound is one (`F extends typeof id | number`, `{ a: F; b:
//!   number }[K]`), TypeScript instantiates the member that is a generic
//!   function and keeps each other: `((x: number) => number) | number`. The
//!   value is held and told apart by its kind (`typeof #generic_n ===
//!   "function"`): a function is instantiated, any other value is what it is.
//!   A `void` member may be any value, a function among them (a `void`
//!   function's result), and so may an `object`, a `{}` or an unbounded type
//!   parameter's: beside one of these the function is instantiated as one of
//!   the signature and as any function (`(...args: never[]) => unknown`),
//!   which another function than the generic one is, and stays.
//! - **Of an intersection** (`F & Gen`, `typeof id & { tag: number }`), and of
//!   an interface with members beside its generic call signature (`{ <T>(x:
//!   T): T; tag: number }`): the value is viewed as the function type of that
//!   signature, instantiated, and viewed as TypeScript's instance, which
//!   keeps the other parts and members.
//!
//! What it does not own: a value of a generic function type alone, or beside
//! `null` and `undefined` (`generic_values`), and a union of several generic
//! function types, which the contract has no instantiation of (CD-033).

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

use rustc_hash::FxHashSet;
use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind, TypeofTagKind};
use submilli_front_end::{ExprId, Span, Type};

use super::dispatch::Temporary;
use super::script::{Lowerer, Step, Stop};
use crate::prelude::{Node, SignatureId, SignatureKind, TypeData, TypeFlags, TypeId};

/// The role of the value an instantiation expression holds to tell its
/// function from its other values (`#generic_<n>`; the validator tells it
/// by it).
pub(super) const GENERIC_TEMPORARY: &str = "generic";

/// The levels of the tree from the expression to the held value: the
/// `Sequence` and its `Const`.
const HELD_LEVELS: u32 = 2;

/// What an instantiation expression instantiates of a value.
#[derive(Clone, Copy)]
pub(super) struct InstantiatedPart {
    /// The part of the value's type (its bound's, of a generic value) that
    /// has the generic call signature.
    carrier: TypeId,
    /// That call signature.
    signature: SignatureId,
    /// Its instance: a plain call signature.
    instance: SignatureId,
    /// TypeScript's instance of the member of the value's type that the
    /// carrier is, or is a part of.
    member: TypeId,
    /// The other values, kept as they are; `None` where there are none.
    others: Option<TypeId>,
}

impl Lowerer<'_, '_> {
    /// The part of a value of the checker's type `ty` that an instantiation
    /// expression of the type `instantiated` instantiates, where this module
    /// lowers it (the module documentation); `None` for any other.
    pub(super) fn instantiated_part(
        &mut self,
        ty: TypeId,
        instantiated: TypeId,
    ) -> Option<InstantiatedPart> {
        let mut functions = Vec::new();
        let mut others = Vec::new();
        for member in self.union_members(ty) {
            self.sort_member(member, &mut functions, &mut others);
        }
        // (One function type written twice, `typeof id | U` of a `U extends
        // typeof id`, is one.)
        only_once(&mut functions);
        let [function] = functions.as_slice() else {
            return None;
        };
        if self.is_function_value(ty)
            && crate::generic_conversions::is_generic_function_type(self.checker, *function)
        {
            return None;
        }
        // The member of the instance that is none of the kept ones.
        let members = self.union_members(instantiated);
        let unchanged: FxHashSet<TypeId> = others.iter().copied().collect();
        let member = members.iter().copied().find(|member| {
            !unchanged.contains(member)
                && !self.has_primitive_part(*member)
                && !self
                    .checker
                    .get_signatures_of_type(*member, SignatureKind::CALL)
                    .is_empty()
        })?;
        let (instance, arguments) = self
            .checker
            .get_signatures_of_type(member, SignatureKind::CALL)
            .iter()
            .find_map(|signature| {
                let arguments = self.checker.resolved_type_arguments(*signature)?;
                Some((*signature, arguments.len()))
            })?;
        let (carrier, signature) = self.carrier_of(*function, arguments)?;
        // (TypeScript instantiates the signature of a branded primitive's
        // brand too, `string & Gen`: the kept values at its instance.)
        let kept: Vec<TypeId> = members.into_iter().filter(|kept| *kept != member).collect();
        let others = (!others.is_empty()).then(|| {
            let kept = if kept.is_empty() { others } else { kept };
            self.checker.get_union_type(&kept)
        });
        Some(InstantiatedPart {
            carrier,
            signature,
            instance,
            member,
            others,
        })
    }

    /// Whether a value of `ty` is, beside `null` and `undefined`, one a
    /// function type or a generic value (or one made non-nullable) names,
    /// which `generic_values` instantiates: no union of others, no other
    /// intersection, and no conditional type's (`F extends typeof id ? F :
    /// never`), which is read through its constraint here only.
    fn is_function_value(&mut self, ty: TypeId) -> bool {
        let absent = TypeFlags::NULL | TypeFlags::UNDEFINED;
        let mut present = self.union_members(ty);
        present.retain(|member| !self.checker.ty(*member).flags.intersects(absent));
        let [value] = present.as_slice() else {
            return false;
        };
        let value = *value;
        if self.has_conditional_part(value) {
            return false;
        }
        let whole = matches!(self.checker.ty(value).data, TypeData::Intersection(_))
            && self.non_nullable_generic_constraint(value).is_none();
        if whole {
            return false;
        }
        let bound = self.checker.get_base_constraint_of_type(value);
        bound.is_nil()
            || self.union_members(bound).into_iter().all(|member| {
                self.checker.ty(member).flags.intersects(absent)
                    || self.has_generic_signature(member)
            })
    }

    /// Whether `ty` is a primitive or an intersection with one (`string &
    /// Gen`): a value of it is that primitive, and no function.
    fn has_primitive_part(&self, ty: TypeId) -> bool {
        self.has_part_of(ty, TypeFlags::PRIMITIVE)
    }

    /// Whether a value of `others`, the values beside the function, may be a
    /// function too, of any parameters: one of a `void` (what a `void`
    /// function gives may be any value), of an object type or of a type
    /// parameter of no bound; and none of a primitive or an array, or of a
    /// type parameter of one's bound.
    fn may_be_function(&mut self, others: TypeId) -> bool {
        self.union_members(others).into_iter().any(|other| {
            if self.has_part_of(other, TypeFlags::VOID) {
                return true;
            }
            let bound = self.checker.get_base_constraint_of_type(other);
            let bound = if bound.is_nil() { other } else { bound };
            self.union_members(bound).into_iter().any(|member| {
                self.has_part_of(member, TypeFlags::VOID)
                    || !(self.has_part_of(member, TypeFlags::PRIMITIVE | TypeFlags::NEVER)
                        || self.checker.is_array_or_tuple_type(member))
            })
        })
    }

    /// How many members of `ty`, each generic one read through its base
    /// constraint, have a generic call signature: functions, and primitives
    /// whose brand has it.
    pub(super) fn generic_members(&mut self, ty: TypeId) -> (usize, usize) {
        let mut functions = Vec::new();
        let mut others = Vec::new();
        for member in self.union_members(ty) {
            self.sort_member(member, &mut functions, &mut others);
        }
        only_once(&mut functions);
        let mut branded = 0usize;
        for other in others {
            let bound = self.checker.get_base_constraint_of_type(other);
            let bound = if bound.is_nil() { other } else { bound };
            branded = branded.saturating_add(usize::from(
                self.has_primitive_part(bound) && self.has_generic_signature(bound),
            ));
        }
        (functions.len(), branded)
    }

    /// Puts `member`, a member of the type of an instantiated value, among
    /// `functions` (it has a generic call signature) or `others`. A generic
    /// value's are its base constraint's, which TypeScript instantiates in
    /// its place where it instantiates any of them, and it is itself kept
    /// otherwise.
    fn sort_member(
        &mut self,
        member: TypeId,
        functions: &mut Vec<TypeId>,
        others: &mut Vec<TypeId>,
    ) {
        let through_bound = self
            .checker
            .ty(member)
            .flags
            .intersects(TypeFlags::INSTANTIABLE_NON_PRIMITIVE | TypeFlags::INTERSECTION);
        let bound = if through_bound {
            self.checker.get_base_constraint_of_type(member)
        } else {
            member
        };
        let parts = if bound.is_nil() {
            Vec::new()
        } else {
            self.union_members(bound)
        };
        let (generic, kept): (Vec<TypeId>, Vec<TypeId>) = parts
            .into_iter()
            .partition(|part| self.has_generic_signature(*part) && !self.has_primitive_part(*part));
        if generic.is_empty() {
            others.push(member);
        } else {
            functions.extend(generic);
            others.extend(kept);
        }
    }

    /// Whether `ty` is a conditional type, or an intersection with one.
    fn has_conditional_part(&self, ty: TypeId) -> bool {
        self.has_part_of(ty, TypeFlags::CONDITIONAL)
    }

    /// Whether `ty`, or a part of it, an intersection, is of `flags`.
    fn has_part_of(&self, ty: TypeId, flags: TypeFlags) -> bool {
        match &self.checker.ty(ty).data {
            TypeData::Intersection(intersection) => intersection
                .union_or_intersection
                .types
                .iter()
                .any(|part| self.checker.ty(*part).flags.intersects(flags)),
            _ => self.checker.ty(ty).flags.intersects(flags),
        }
    }

    /// Whether `ty` has a call signature with type parameters, and no
    /// construct signature (a class's value is row `class-values`').
    fn has_generic_signature(&mut self, ty: TypeId) -> bool {
        self.checker
            .get_signatures_of_type(ty, SignatureKind::CONSTRUCT)
            .is_empty()
            && self
                .checker
                .get_signatures_of_type(ty, SignatureKind::CALL)
                .iter()
                .any(|signature| !self.checker.sig(*signature).type_parameters.is_empty())
    }

    /// The part of `function` (itself, or a part of an intersection) whose
    /// one call signature takes `arguments` type arguments, and that
    /// signature.
    fn carrier_of(&mut self, function: TypeId, arguments: usize) -> Option<(TypeId, SignatureId)> {
        let parts = match &self.checker.ty(function).data {
            TypeData::Intersection(intersection) => {
                intersection.union_or_intersection.types.to_vec()
            }
            _ => vec![function],
        };
        parts.into_iter().find_map(|part| {
            let signatures = self
                .checker
                .get_signatures_of_type(part, SignatureKind::CALL);
            let [signature] = signatures.as_ref() else {
                return None;
            };
            (self.checker.sig(*signature).type_parameters.len() == arguments)
                .then_some((part, *signature))
        })
    }

    /// The instantiation expression `node` of the value `inner`, at `part`.
    pub(super) fn lower_instantiated_part(
        &mut self,
        node: Node,
        inner: Node,
        part: InstantiatedPart,
    ) -> Step<(TypedExprKind, Type)> {
        // The expression flows to the instantiation, which converts it.
        let deferred = self.deferred_conversions.insert(inner);
        let lowered = match part.others {
            None => self.instance_of_part(node, inner, part, |lowerer| {
                let (value, value_ty) = lowerer.lower_expression(inner)?;
                super::calls::covered_view(&value_ty)?;
                Ok((value, value_ty))
            }),
            Some(others) => self.lower_told_apart(node, inner, part, others),
        };
        if deferred {
            self.deferred_conversions.remove(&inner);
        }
        lowered
    }

    /// [`Self::lower_instantiated_part`] of a value that may be one of
    /// `others`: `Sequence { const #generic_n = value; typeof #generic_n ===
    /// "function" ? <instance> : <the value, viewed as the others> }`.
    fn lower_told_apart(
        &mut self,
        node: Node,
        inner: Node,
        part: InstantiatedPart,
        others: TypeId,
    ) -> Step<(TypedExprKind, Type)> {
        let target = self.recorded_type(node)?;
        let span = self.span(inner)?;
        let (value, value_ty) =
            self.below(node, HELD_LEVELS, |lowerer| lowerer.lower_expression(inner))?;
        super::calls::covered_view(&value_ty)?;
        let name = self.temporary(GENERIC_TEMPORARY, span);
        // (Of a function that may be any, as `unknown`, which the back end
        // views as another type with no test of its own.)
        let ty = if self.may_be_function(others) {
            Type::Unknown
        } else {
            value_ty
        };
        let held = Temporary { name, ty };
        self.enter(node)?;
        let branches = self.told_apart_branches(node, inner, (part, others), &held);
        self.leave();
        let (cond, then_, else_) = branches?;
        let result = self.push_expr(
            TypedExprKind::Ternary { cond, then_, else_ },
            span,
            target.clone(),
        )?;
        let declared = self.push_stmt(
            TypedStmtKind::Const {
                name: held.name,
                ty: held.ty,
                value,
                doc: None,
            },
            span,
        )?;
        let sequence = TypedExprKind::Sequence {
            stmts: vec![declared],
            result,
        };
        Ok((sequence, target))
    }

    /// The test of the held value `held` for a function, its instance and
    /// itself as `others`, each a level below the `Ternary` they are of,
    /// whose level is the current one.
    fn told_apart_branches(
        &mut self,
        node: Node,
        inner: Node,
        (part, others): (InstantiatedPart, TypeId),
        held: &Temporary,
    ) -> Step<(ExprId, ExprId, ExprId)> {
        let span = self.span(inner)?;
        let may_be_any = held.ty == Type::Unknown;
        self.enter(node)?;
        let built = self.below(node, 1, |lowerer| lowerer.read_temporary(span, held));
        let built = built.and_then(|tested| {
            let cond = self.push_expr(
                TypedExprKind::TypeofTag {
                    value: tested,
                    tag: TypeofTagKind::Function,
                },
                span,
                Type::Boolean,
            )?;
            let read = |lowerer: &mut Self| {
                // (A read of a temporary is a level of its own, which an
                // expression's lowering counts itself.)
                let read = lowerer.below(node, 1, |lowerer| lowerer.read_temporary(span, held))?;
                Ok((read, held.ty.clone()))
            };
            let (instance, instance_ty) = if may_be_any {
                self.instance_of_any_function(node, inner, part, read)?
            } else {
                self.instance_of_part(node, inner, part, read)?
            };
            let then_ = self.push_expr(instance, span, instance_ty)?;
            let others = self.lower_type_at(others, inner)?;
            let (kept, kept_ty) = self.below(node, 1, |lowerer| {
                Ok((lowerer.read_temporary(span, held)?, held.ty.clone()))
            })?;
            let else_ = if may_be_any {
                self.view_any_value(span, kept, others)?
            } else {
                self.view_held_as(inner, (kept, kept_ty), others)?.0
            };
            Ok((cond, then_, else_))
        });
        self.leave();
        built
    }

    /// The held value `value`, of the type `unknown`, viewed as `ty`: a type
    /// its test told it is of, with no check.
    fn view_any_value(&mut self, span: Span, value: ExprId, ty: Type) -> Step<ExprId> {
        self.push_expr(
            TypedExprKind::Cast {
                value,
                target_ty: ty.clone(),
                check: None,
            },
            span,
            ty,
        )
    }

    /// The value that `read` gives, the held read of a function that may be
    /// one of the other values (`(a: number, b: number) => number` of a
    /// `typeof id | object`), instantiated: viewed, from `unknown`, as a
    /// function of `part`'s signature and as any function
    /// ([`any_function`]), which each such value is, and instantiated as the
    /// two. A function of no type parameters keeps none of the type
    /// arguments.
    fn instance_of_any_function(
        &mut self,
        node: Node,
        inner: Node,
        part: InstantiatedPart,
        read: impl FnOnce(&mut Self) -> Step<(ExprId, Type)>,
    ) -> Step<(TypedExprKind, Type)> {
        // Defences: the signatures lower where the value's type does, and an
        // instance has the arguments it was made at.
        let signature = self.lower_generic_signature_type(part.signature, inner)?;
        let instance = self.lower_signature_type(part.instance, node)?;
        let arguments = self
            .checker
            .resolved_type_arguments(part.instance)
            .map(|arguments| arguments.to_vec());
        let (Some(signature), Some(instance), Some(arguments)) = (signature, instance, arguments)
        else {
            return Err(self.refuse_kind(node));
        };
        let span = self.span(inner)?;
        let function = Type::intersection(vec![signature, any_function()]);
        let instance = Type::intersection(vec![instance, any_function()]);
        // (The function's view is above the read.)
        let (value, _) = self.below(node, 1, read)?;
        let value = self.view_any_value(span, value, function.clone())?;
        let kind = self.instantiation_of(node, (value, &function), &arguments, &instance)?;
        Ok((kind, instance))
    }

    /// The value `value` that `read` gives (`inner`'s, or the held read of
    /// it) viewed as the function type of `part`'s signature, instantiated,
    /// and viewed as TypeScript's instance of the whole member where that is
    /// another type: the node of the current level and its type, `read` as
    /// many levels below it as there are nodes between.
    fn instance_of_part(
        &mut self,
        node: Node,
        inner: Node,
        part: InstantiatedPart,
        read: impl FnOnce(&mut Self) -> Step<(ExprId, Type)>,
    ) -> Step<(TypedExprKind, Type)> {
        let carrier = self.lower_type_at(part.carrier, inner)?;
        let member = self.lower_type_at(part.member, node)?;
        // A defence: a plain call signature lowers to a function type where
        // the instance's type does.
        let Some(instance) = self.lower_signature_type(part.instance, node)? else {
            return Err(self.refuse_kind(node));
        };
        let is_function = matches!(carrier.peel(), Type::Function { .. });
        // (An intersection's or an interface's instance keeps its other
        // parts and members: a view above the function's instance.)
        let viewed_above = member != instance;
        let between = 1u32
            .saturating_add(u32::from(viewed_above))
            .saturating_add(u32::from(!is_function));
        let value = self.below(node, between, read)?;
        let value = self.view_held_as(inner, value, carrier)?;
        let value = if is_function {
            value
        } else {
            self.interface_signature_value(node, inner, value, part.signature)?
        };
        let arguments = self
            .checker
            .resolved_type_arguments(part.instance)
            .map(|arguments| arguments.to_vec());
        let Some(arguments) = arguments else {
            return Err(self.refuse_kind(node));
        };
        let kind = self.instantiation_of(node, (value.0, &value.1), &arguments, &instance)?;
        if !viewed_above {
            return Ok((kind, instance));
        }
        let span = self.span(node)?;
        let value = self.push_expr(kind, span, instance)?;
        let view = TypedExprKind::Cast {
            value,
            target_ty: member.clone(),
            check: None,
        };
        Ok((view, member))
    }

    /// The value `value` of `inner` viewed as `ty`, a part of its type or of
    /// its bound that it was told to be: a `Cast` with no check to the
    /// refinement of its own type; as it is where it is of the type `ty`.
    fn view_held_as(
        &mut self,
        inner: Node,
        (value, value_ty): (ExprId, Type),
        ty: Type,
    ) -> Step<(ExprId, Type)> {
        if value_ty == ty {
            return Ok((value, value_ty));
        }
        let refined = Type::Refined {
            original: Box::new(value_ty),
            ty: Box::new(ty),
        };
        // (The refinement is a level above its parts: every type of the tree
        // is within the contract's limits.)
        let span = self.span(inner)?;
        if let Err(exceeded) = submilli_front_end::type_size::check(&refined) {
            return Err(Stop::Failed(
                super::types::TypeLimit::from(exceeded).into_failure(Some(span)),
            ));
        }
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
}

/// Leaves each type of `types` once, in its first place.
fn only_once(types: &mut Vec<TypeId>) {
    let mut seen = FxHashSet::default();
    types.retain(|ty| seen.insert(*ty));
}

/// The type every function is of: `(...args: never[]) => unknown`.
pub(super) fn any_function() -> Type {
    Type::Function {
        generics: submilli_front_end::GenericParameters::default(),
        params: vec![Type::Array(Box::new(Type::Never))],
        optional: 0,
        ret: Box::new(Type::Unknown),
        predicate: None,
        has_rest: true,
    }
}
