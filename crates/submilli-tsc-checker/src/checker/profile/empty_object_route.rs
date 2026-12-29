//! Row `empty-object-route-truthiness` (the operator's O-190, D-920; PRF-010,
//! D-1209): the routes by which a primitive reaches an object type that none is
//! assignable to, which `hook_object_type_truthiness` asks about:
//!
//! - **`{}`**, which holds any primitive. It is assignable to no type whose
//!   members are known in `submilli` mode: a weak type (`{ a?: number }`), to
//!   which TypeScript assigns it, takes none (row `optional-member-width`,
//!   O-33), nor does a class (row `nominal-classes`, O-30) or a type of index
//!   signatures (row `routed-primitive-view`, O-597,
//!   [`Checker::hook_empty_object_at_index`]), so their facts are TypeScript's.
//!   A mapped type of optional members of a type parameter does (`Partial<T>`);
//! - **a type parameter**, of which the relation knows no instance: a
//!   homomorphic mapped type of a primitive is the primitive (`Readonly<T>` at
//!   `T = number`), a mapped type of keys that may be none is `{}` (`Pick<T, K>`
//!   at `K = never`), an intersection with one is its instance's (`T & W`), and
//!   a type whose members name one may be of the primitive's
//!   shape at some type (`interface Box<T> { valueOf(): T }`). It is asked of
//!   the type parameter's constraint, and of any type where it has none, as
//!   TypeScript's permissive instantiation asks what a deferred conditional
//!   type may be.
//!
//! A type reached so may be falsy, and `typeof` says of it what TypeScript says:
//! it keeps its object facts, so an `else` of `typeof x === "object"` loses it
//! as before. What a type predicate's body shows is asked without the row (a
//! walk of its own, [`WalkKind::Predicate`]).
//!
//! An intersection with a primitive (`string & { a?: number }`) is no route: in
//! `submilli` mode it is not assignable to its object member's type.
//!
//! What it does not own: a value a cast says is of the type (a brand).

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

use std::cell::RefCell;
use std::rc::Rc;

use super::relations::{FiredArgs, ROUTED_PRIMITIVE_VIEW};
use super::{HeldPrimitive, PRIMITIVE_BITS, WalkKind};
use crate::prelude::*;

/// What a generic mapped type may be at a primitive ([`Checker::mapped_instance`]).
#[derive(Clone, Copy)]
pub(super) enum MappedInstance {
    /// The primitive, where this type parameter is one.
    Of(TypeId),
    /// A type that holds these primitives ([`PRIMITIVE_BITS`]).
    Held(u8),
}

/// How many mapped types, one over another, a type parameter's constraint is
/// read through ([`Checker::is_view_of`]).
const VIEWS: usize = 8;

impl Checker<'_> {
    /// The flow type of `reference`, the parameter a type predicate names or
    /// `this`, at `flow` in its function `container`, of a value of the type
    /// `initial` at its start: what the body shows of it. The walk is one of
    /// its own (`WalkKind::Predicate`) in `submilli` mode, in which row
    /// `empty-object-route-truthiness` (O-190) makes no guard inexact
    /// ([`Checker::hook_truth_in_walk`]).
    pub fn flow_type_of_predicate(
        &mut self,
        reference: Node,
        (declared, initial): (TypeId, TypeId),
        container: Node,
        flow: FlowNodeId,
    ) -> TypeId {
        if self.compiler_options.submilli_scope().is_some() {
            self.next_walk = WalkKind::Predicate;
        }
        let t = self.get_flow_type_of_reference_ex(reference, declared, initial, container, flow);
        self.next_walk = WalkKind::Reference;
        t
    }

    /// Row `empty-object-route-truthiness` (O-190, D-1209): whether
    /// `true_type`, what the test of a function's returned expression leaves of
    /// its parameter `param`, an `init_type`, at `flow` in `function`, is
    /// `never` by TypeScript's facts alone: the parameter may be there with the
    /// row's (`(y: Record<string, unknown>) => !y` at `""`), so no type
    /// predicate (`y is never`) is inferred. TypeScript infers none either,
    /// as the expression's type is `false` to it.
    pub(crate) fn hook_refines_to_nothing(
        &mut self,
        true_type: TypeId,
        param: Node,
        init_type: TypeId,
        (function, flow): (Node, FlowNodeId),
    ) -> bool {
        if self.compiler_options.submilli_scope().is_none()
            || !self.ty(true_type).flags.intersects(TypeFlags::NEVER)
        {
            return false;
        }
        let name = param.name(self.ast);
        let left = self.get_flow_type_of_reference_ex(name, init_type, init_type, function, flow);
        !self.ty(left).flags.intersects(TypeFlags::NEVER)
    }

    /// Row `empty-object-route-truthiness` (O-190, D-1209): the facts `truth`
    /// asked of a tested value or member in the walk `f`, without what the row
    /// adds (`TypeFacts::OF_PREDICATE`) where the walk is of what a type
    /// predicate's body shows: a test leaves what TypeScript says it does, so
    /// `!!v && typeof v === "object"` of a `v is Record<string, unknown>` is
    /// exact and `rs.filter((r) => !!r.data)` keeps its members.
    pub(crate) const fn hook_truth_in_walk(
        &self,
        f: &FlowState<'_>,
        truth: TypeFacts,
    ) -> TypeFacts {
        match f.walk {
            WalkKind::Predicate | WalkKind::PredicateMember => truth.union(TypeFacts::OF_PREDICATE),
            _ => truth,
        }
    }

    /// Row `empty-object-route-truthiness` (O-190): the type facts, of those
    /// `caller_only_needs`, of the intersection `t` of object types and type
    /// variables (`T & { a?: number }`), where its instance at a primitive's
    /// type may hold that primitive: those of its base constraint, which has
    /// lost the type variable, and may be falsy. `None` where the constraint's
    /// own facts are the answer. In `submilli` mode only.
    pub(crate) fn hook_type_parameter_intersection(
        &mut self,
        t: TypeId,
        caller_only_needs: TypeFacts,
    ) -> Option<TypeFacts> {
        self.compiler_options.submilli_scope()?;
        if caller_only_needs.intersects(TypeFacts::OF_PREDICATE)
            || !self.needs_facts_of_an_object(caller_only_needs)
        {
            return None;
        }
        let mut variables = None;
        let mut objects = Vec::new();
        for member in self.ty(t).types().to_vec() {
            if self.is_related_object(member) {
                objects.push(member);
            } else if self.ty(member).flags.intersects(TypeFlags::INSTANTIABLE) {
                let held = self.primitives_of_variable(member);
                variables = Some(variables.unwrap_or(0b1111) & held);
            } else {
                return None;
            }
        }
        let variables = variables.filter(|&held| held != 0)?;
        // (Of type variables alone (`T & U`) the constraint tells: of none,
        // it is `unknown`, which has every fact.)
        if objects.is_empty() {
            return None;
        }
        self.primitive_held_by_all(&objects, Some(variables))?;
        let constraint = self.get_base_constraint_of_type(t);
        if constraint.is_nil() {
            return None;
        }
        Some(self.get_type_facts(constraint, caller_only_needs) | TypeFacts::FALSY)
    }

    /// The primitives ([`PRIMITIVE_BITS`]) that a type argument of the type
    /// variable `variable` may be though its constraint names none: of no
    /// constraint, of `unknown` or `{}`, or of an object type one is of.
    fn primitives_of_variable(&mut self, variable: TypeId) -> u8 {
        let constraint = self.get_base_constraint_of_type(variable);
        if constraint.is_nil() {
            return 0b1111;
        }
        let mut held = 0;
        for member in self.members_of_union(constraint) {
            if self.ty(member).flags.intersects(TypeFlags::ANY_OR_UNKNOWN) {
                return 0b1111;
            }
            if self.is_related_object(member) {
                let fit = self.primitive_fit(member);
                held |= fit.assignable | fit.instance;
            }
        }
        held
    }

    /// The members of `t`, a union; else `t` alone.
    fn members_of_union(&self, t: TypeId) -> Vec<TypeId> {
        if self.ty(t).flags.intersects(TypeFlags::UNION) {
            self.ty(t).types().to_vec()
        } else {
            vec![t]
        }
    }

    /// Whether a value of the type `t` may be a primitive in `submilli` mode: `t`
    /// is one, or an `unknown`, or a type that one is assignable to (`{}`, `{
    /// toString(): string }`) or that is a primitive's at some type argument
    /// (`Readonly<T>`); a union where a member may, an intersection where each
    /// may.
    pub fn may_be_a_primitive(&mut self, t: TypeId) -> bool {
        self.may_be_a_primitive_within(t, VIEWS)
    }

    fn may_be_a_primitive_within(&mut self, t: TypeId, depth: usize) -> bool {
        let Some(depth) = depth.checked_sub(1) else {
            return true;
        };
        let flags = self.ty(t).flags;
        if flags.intersects(TypeFlags::INSTANTIABLE) {
            let constraint = self.get_base_constraint_of_type(t);
            return constraint.is_nil()
                || constraint == t
                || self.may_be_a_primitive_within(constraint, depth);
        }
        if flags.intersects(TypeFlags::UNION) {
            let members = self.ty(t).types().to_vec();
            return members
                .into_iter()
                .any(|member| self.may_be_a_primitive_within(member, depth));
        }
        if flags.intersects(TypeFlags::INTERSECTION) {
            // (A weak type takes a primitive beside a type that is one's.)
            let members = self.ty(t).types().to_vec();
            return members.into_iter().all(|member| {
                self.is_weak_type(member) || self.may_be_a_primitive_within(member, depth)
            });
        }
        if flags.intersects(TypeFlags::OBJECT) {
            return self.held_primitive(t).is_some();
        }
        !flags.intersects(TypeFlags::NON_PRIMITIVE | TypeFlags::NEVER)
    }

    /// Whether the object type `t` requires a member that no primitive has, so
    /// that a value with `t`'s members is none.
    pub fn requires_a_member_of_no_primitive(&mut self, t: TypeId) -> bool {
        let properties = self.get_properties_of_type(t).to_vec();
        properties.into_iter().any(|property| {
            let property = self.sym(property);
            let (name, flags) = (property.name, property.flags);
            !flags.intersects(SymbolFlags::OPTIONAL)
                && self.primitives().into_iter().all(|primitive| {
                    let apparent = self.get_apparent_type(primitive);
                    self.get_property_of_type(apparent, &name).is_nil()
                })
        })
    }

    /// Whether the type parameter `parameter` has no constraint, or `unknown`.
    fn takes_any_type(&mut self, parameter: TypeId) -> bool {
        let constraint = self.get_base_constraint_of_type(parameter);
        constraint.is_nil() || self.ty(constraint).flags.intersects(TypeFlags::UNKNOWN)
    }

    /// Row `routed-primitive-view` (O-597, D-1330): whether a strict
    /// assignability of `source` to `target`, a type of index signatures,
    /// turns false where the pin asks each index signature of `source`'s
    /// members alone: an empty object type (`{}`, `Object`, an empty
    /// interface, a type parameter whose constraint is one), which may hold a
    /// primitive, has none to break one. An object literal's own type is an
    /// object's, where the value is held here alone, and so is `object`'s
    /// apparent type (`unapparent` is `source` before it), and an empty
    /// class's (row `nominal-classes`, O-30).
    pub(crate) fn hook_empty_object_at_index(
        &mut self,
        r: &Rc<RefCell<Relater>>,
        (unapparent, source): (TypeId, TypeId),
        target: TypeId,
        report_errors: bool,
    ) -> bool {
        if !self.member_hooks_run(r)
            || self.get_index_infos_of_type(target).is_empty()
            || !self.ty(source).flags.intersects(TypeFlags::OBJECT)
            || self
                .ty(unapparent)
                .flags
                .intersects(TypeFlags::NON_PRIMITIVE | TypeFlags::PRIMITIVE)
            || self.is_class_instance(source)
            || source != self.global_object_type && !self.is_empty_object_type(source)
            || self.is_held_here(source)
        {
            return false;
        }
        self.fire(
            ROUTED_PRIMITIVE_VIEW,
            diag::Type_0_is_not_assignable_to_type_1,
            FiredArgs::Types(source, target),
            report_errors,
        );
        true
    }

    /// Whether `{}` has what the object type `t` requires of its members, the
    /// structural step of `submilli` mode's assignability before it reads a
    /// member's type: each property of `t`, an optional one too (row
    /// `optional-member-width`, O-33), is one that every object has, `t` has no
    /// signature nor index signature (row `routed-primitive-view`, O-597), and
    /// it is no class's (row `nominal-classes`, O-30).
    pub(super) fn takes_empty_object(&mut self, t: TypeId) -> bool {
        let empty_object = self.empty_type_literal_type;
        !self.is_class_instance(t)
            && (self.is_generic_mapped_type(t) || self.get_index_infos_of_type(t).is_empty())
            && !self
                .get_unmatched_property(empty_object, t, true, false)
                .is_some()
            && !self.type_has_call_or_construct_signatures(t)
    }

    /// The primitives ([`PRIMITIVE_BITS`]) that an instance of `t`, a generic
    /// mapped type, may hold; `None` of any other type. One of `keyof` a type
    /// parameter (`Readonly<T>`) is the primitive at a primitive. One of other
    /// keys (`Pick<T, K>`, `{ [P in K]: V }`) is `{}` at `never`, which holds
    /// any, but for the keys it names (`K | "host"`), which the primitive has to
    /// have; and so may one be whose keys are renamed (`as`).
    pub(super) fn mapped_instance(&mut self, t: TypeId) -> Option<MappedInstance> {
        if !self.is_generic_mapped_type(t) {
            return None;
        }
        if self.get_name_type_from_mapped_type(t).is_some() {
            return Some(MappedInstance::Held(0b1111));
        }
        let parameter = self.get_homomorphic_type_variable(t);
        if parameter.is_some() {
            return Some(MappedInstance::Of(parameter));
        }
        let keys = self.get_constraint_type_from_mapped_type(t);
        let mut held = 0b1111;
        for key in self.members_of_union(keys) {
            if !self
                .ty(key)
                .flags
                .intersects(TypeFlags::STRING_OR_NUMBER_LITERAL)
            {
                continue;
            }
            let name = self.get_property_name_from_type_as_name(key);
            for (primitive, bit) in self.primitives().into_iter().zip(PRIMITIVE_BITS) {
                let apparent = self.get_apparent_type(primitive);
                if self.get_property_of_type(apparent, &name).is_nil() {
                    held &= !bit;
                }
            }
        }
        Some(MappedInstance::Held(held))
    }

    /// The primitives, as [`PRIMITIVE_BITS`] lists them.
    pub(super) const fn primitives(&self) -> [TypeId; 4] {
        [
            self.number_type,
            self.string_type,
            self.boolean_type,
            self.bigint_type,
        ]
    }

    /// The primitives ([`PRIMITIVE_BITS`]) that `parameter`, whose properties
    /// `mapped` maps, may be an instance at, by its constraint.
    pub(super) fn primitives_an_instance_holds(&mut self, parameter: TypeId, mapped: TypeId) -> u8 {
        let constraint = self.get_base_constraint_of_type(parameter);
        if constraint.is_nil() {
            return 0b1111;
        }
        let mut held = 0;
        for member in self.members_of_union(constraint) {
            // (`T extends Readonly<T> | string`: what it lets through is told
            // of the whole, `primitives_of_own_view`.)
            if member == mapped {
                continue;
            }
            let flags = self.ty(member).flags;
            if flags.intersects(TypeFlags::ANY_OR_UNKNOWN) {
                return 0b1111;
            }
            if self.is_empty_anonymous_object_type(member)
                || flags.intersects(TypeFlags::OBJECT) && self.held_primitive(member).is_some()
            {
                return 0b1111;
            }
            held |= self.primitives_of_kind(member);
        }
        held | self.primitives_of_own_view(parameter)
    }

    /// The primitives ([`PRIMITIVE_BITS`]) that the constraint of
    /// `parameter` lets through as its own view: all of them, as `T extends
    /// Readonly<T>` bounds nothing (`Readonly<number>` is `number`, I-1469);
    /// of an intersection with that view (`Readonly<T> & { a?: number }`),
    /// those each other part takes (I-1735). (Read as it is written: the
    /// constraint at a primitive, which the program does not ask for, may be
    /// an error of its own.)
    fn primitives_of_own_view(&mut self, parameter: TypeId) -> u8 {
        let constraint = self.get_constraint_of_type_parameter(parameter);
        if constraint.is_nil() {
            return 0;
        }
        let mut held = 0;
        for member in self.members_of_union(constraint) {
            let parts = if self.ty(member).flags.intersects(TypeFlags::INTERSECTION) {
                self.ty(member).types().to_vec()
            } else {
                vec![member]
            };
            let (views, others): (Vec<TypeId>, Vec<TypeId>) = parts
                .into_iter()
                .partition(|&part| self.is_view_of(part, parameter));
            if views.is_empty() {
                continue;
            }
            held |= others.into_iter().fold(0b1111, |held, part| {
                held & self.primitives_a_part_takes(part)
            });
        }
        held
    }

    /// The primitives ([`PRIMITIVE_BITS`]) that `part`, of an intersection
    /// whose other parts each one is of, takes: a weak type takes one it
    /// shares no property with, as the relation to an intersection has it.
    /// None of a type variable, or a view of one, which is not told: to ask
    /// would go from one parameter's bound to the next, however many.
    fn primitives_a_part_takes(&mut self, part: TypeId) -> u8 {
        if self.is_generic_mapped_type(part) {
            return 0;
        }
        if !self.is_related_object(part) {
            return self.primitives_of_kind(part);
        }
        let fit = self.primitive_fit(part);
        let unshared = if fit.weak { !fit.common & 0b1111 } else { 0 };
        fit.assignable | fit.instance | unshared
    }

    /// Whether `t` is a mapped type over the properties of `parameter`, or
    /// over such a one, that renames none: a primitive's is the primitive.
    fn is_view_of(&mut self, t: TypeId, parameter: TypeId) -> bool {
        let mut at = t;
        for _ in 0..VIEWS {
            if !self.is_generic_mapped_type(at)
                || !self.is_mapped_type_with_keyof_constraint_declaration(at)
                || self.get_name_type_from_mapped_type(at).is_some()
            {
                return false;
            }
            at = self.get_modifiers_type_from_mapped_type(at);
            if at == parameter {
                return true;
            }
        }
        false
    }

    /// The primitives whose type the type `t` is of: a literal, an enum or a
    /// brand of one too.
    fn primitives_of_kind(&mut self, t: TypeId) -> u8 {
        if self.ty(t).flags.intersects(TypeFlags::NEVER) {
            return 0;
        }
        let mut held = 0;
        for (primitive, bit) in self.primitives().into_iter().zip(PRIMITIVE_BITS) {
            if self.is_type_assignable_to(t, primitive) {
                held |= bit;
            }
        }
        held
    }

    /// Whether `primitive`, not assignable to the object type `t`, is
    /// assignable to an instance of it: to `t` with each type parameter it
    /// names at its constraint, or at any type where it has none.
    pub(super) fn is_assignable_to_an_instance(&mut self, primitive: TypeId, t: TypeId) -> bool {
        if !self.could_contain_type_variables(t) || self.is_generic_mapped_type(t) {
            return false;
        }
        let at_constraints =
            self.new_function_type_mapper(Rc::new(|c: &mut Checker, parameter: TypeId| {
                if !c.ty(parameter).flags.intersects(TypeFlags::TYPE_PARAMETER) {
                    return parameter;
                }
                if c.takes_any_type(parameter) {
                    c.wildcard_type
                } else {
                    c.get_base_constraint_of_type(parameter)
                }
            }));
        let instance = self.instantiate_type(t, at_constraints);
        instance != t && self.is_type_assignable_to(primitive, instance)
    }
}
