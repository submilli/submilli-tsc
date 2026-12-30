//! What a copy of a class's instance leaves out (rows `this-spread`, O-158,
//! `this-mapped-spread`, O-162, `this-mapped-rest`, O-181, and
//! `object-instance-spread`, O-182): JavaScript copies the instance's own
//! fields, and TypeScript drops the members a class declares as methods and
//! accessors (`isSpreadableProperty`) from the copy's type only where the
//! value's type is the class's own. A mapped type over the instance
//! (`Pick<this, "m">`, `Readonly<P>`), and an object type the instance is
//! assignable to (`{ m: {} }`), keep them as properties.
//!
//! Each question is recorded by the types it is of: a program that copies
//! one value many times asks it once.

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

use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::ast::Ast;
use crate::prelude::{Checker, Name, Node, ObjectFlags, SymbolFlags, SymbolId, TypeFlags, TypeId};

/// The `this` types of the classes around `node`, the nearest first
/// (a value of a mapped type over an outer class's `this` may reach a
/// spread in an inner class's member).
pub(super) fn enclosing_this_types(
    checker: &mut Checker<'_>,
    ast: &Ast,
    node: Node,
) -> Vec<TypeId> {
    let mut found = Vec::new();
    let mut current = node.parent(ast);
    while current.is_some() {
        if crate::ast::is_class_like(ast, current) {
            let symbol = checker.get_symbol_of_declaration(current);
            if symbol.is_some() {
                let declared = checker.get_declared_type_of_symbol(symbol);
                if let Some(interface) = checker.ty(declared).data.as_interface_type() {
                    let this = interface.this_type();
                    if this.is_some() {
                        found.push(this);
                    }
                }
            }
        }
        current = current.parent(ast);
    }
    found
}

/// Values by name, in the order they were found (O-162's properties and
/// members, each side looked up in the other).
#[derive(Default)]
struct Named<T> {
    order: Vec<(Name, T)>,
    by_name: FxHashMap<Name, T>,
}

impl<T: Copy> Named<T> {
    /// Adds `value` of the name `name` (the first of a name kept).
    fn push(&mut self, name: Name, value: T) {
        if let std::collections::hash_map::Entry::Vacant(entry) = self.by_name.entry(name) {
            entry.insert(value);
            self.order.push((name, value));
        }
    }
}

/// The types [`Rules::holds_type`] visits per search at most (O-162).
const MAX_HELD_STEPS: usize = 256;

/// The recorded answers of what a copy of an instance leaves out.
#[derive(Default)]
pub(super) struct Instances {
    /// Of a mapped type a spread copies, its properties of a type that
    /// admits no `undefined` and not optional (O-162).
    spread_properties: FxHashMap<TypeId, Rc<Named<TypeId>>>,
    /// Of a class's `this` type, its instance's members that are not
    /// spreadable (O-162).
    unspreadable_members: FxHashMap<TypeId, Rc<Named<SymbolId>>>,
    /// Whether a mapped type keeps a member of the class of a `this` type
    /// that is not spreadable (the type, the `this`; O-162).
    unspreadable: FxHashMap<(TypeId, TypeId), bool>,
    /// Whether a property's type (the type, the `this`, the member) takes
    /// the instance's member (O-162, [`Instances::takes_member`]).
    takes_member: FxHashMap<(TypeId, TypeId, SymbolId), bool>,
    /// The classes of the caller's sources by the names of their instances'
    /// members that are not spreadable (O-182), once asked for.
    classes: Option<ClassesByMember>,
    /// The instance a value of a type may be whose member the copy lacks
    /// (O-182, [`Instances::instance_at`]).
    instances: FxHashMap<TypeId, Option<InstanceMember>>,
    /// The same of a mapped type over the instance itself.
    mapped: FxHashMap<TypeId, Option<InstanceMember>>,
}

/// Classes, each by its symbol, by a member's name.
type ClassesByMember = FxHashMap<Name, Vec<SymbolId>>;

/// A member of a class that is no own property of its instances.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct InstanceMember {
    pub(super) class: SymbolId,
    pub(super) member: SymbolId,
}

impl Instances {
    /// O-162: whether the mapped type `ty` gives a property, not optional
    /// nor of a type that admits `undefined`, that takes a member of the
    /// instance of a class of the `this` types `this_types` that is not
    /// spreadable: TypeScript's own criterion, `isSpreadableProperty` (a
    /// method or an accessor a class declares), of the instance's member of
    /// the property's name ([`Self::takes_member`]: `Readonly<this>`,
    /// `Pick<this, "m">`, `{ [K in "m"]: this[K] }`, `DeepReadonly<this>`).
    /// The copy JavaScript makes holds the instance's own fields only. Each
    /// type is judged once per class, the smaller of its properties and
    /// the class's members looked up in the other by name, so a spread
    /// costs a record's lookup per class around it. A rest's pattern reads
    /// the names `left_out`, which its copy leaves out.
    pub(super) fn keeps_unspreadable(
        &mut self,
        checker: &mut Checker<'_>,
        ty: TypeId,
        this_types: &[TypeId],
        left_out: &FxHashSet<Name>,
    ) -> bool {
        this_types
            .iter()
            .any(|&this| self.keeps_unspreadable_of(checker, ty, this, left_out))
    }

    /// [`Self::keeps_unspreadable`] of the class of one `this` type:
    /// the smaller of the type's properties and the class's members
    /// looked up in the other by name. Recorded per type and `this`.
    fn keeps_unspreadable_of(
        &mut self,
        checker: &mut Checker<'_>,
        ty: TypeId,
        this: TypeId,
        left_out: &FxHashSet<Name>,
    ) -> bool {
        if left_out.is_empty()
            && let Some(&known) = self.unspreadable.get(&(ty, this))
        {
            return known;
        }
        let properties = self.spread_properties(checker, ty);
        let members = self.unspreadable_members(checker, this);
        let pairs: Vec<(Name, TypeId, SymbolId)> = if properties.order.len() <= members.order.len()
        {
            properties
                .order
                .iter()
                .filter_map(|&(name, property)| {
                    members
                        .by_name
                        .get(&name)
                        .map(|&member| (name, property, member))
                })
                .collect()
        } else {
            members
                .order
                .iter()
                .filter_map(|&(name, member)| {
                    properties
                        .by_name
                        .get(&name)
                        .map(|&property| (name, property, member))
                })
                .collect()
        };
        let answer = pairs
            .into_iter()
            .filter(|(name, _, _)| !left_out.contains(name))
            .any(|(_, property, member)| self.takes_member(checker, property, this, member));
        if left_out.is_empty() {
            self.unspreadable.insert((ty, this), answer);
        }
        answer
    }

    /// The properties of the type `ty` a spread's copy must hold: not
    /// optional, and of a type that admits no `undefined` (one that admits
    /// it holds JavaScript's absent member too: `{ [K in keyof this]:
    /// this[K] | undefined }`). Recorded per type.
    fn spread_properties(&mut self, checker: &mut Checker<'_>, ty: TypeId) -> Rc<Named<TypeId>> {
        if let Some(known) = self.spread_properties.get(&ty) {
            return Rc::clone(known);
        }
        let mut found = Named::default();
        for property in checker.get_properties_of_type(ty).iter().copied() {
            let data = checker.sym(property);
            if data.flags.intersects(SymbolFlags::OPTIONAL) {
                continue;
            }
            let name = data.name;
            let property_type = checker.get_type_of_symbol(property);
            if !checker.maybe_type_of_kind(property_type, TypeFlags::UNDEFINED) {
                found.push(name, property_type);
            }
        }
        let found = Rc::new(found);
        self.spread_properties.insert(ty, Rc::clone(&found));
        found
    }

    /// The members of the instance of the class of the `this` type `this`
    /// that are not spreadable, with their names. Recorded per class.
    fn unspreadable_members(
        &mut self,
        checker: &mut Checker<'_>,
        this: TypeId,
    ) -> Rc<Named<SymbolId>> {
        if let Some(known) = self.unspreadable_members.get(&this) {
            return Rc::clone(known);
        }
        let instance = checker.get_constraint_of_type_parameter(this);
        let mut found = Named::default();
        if instance.is_some() {
            for member in checker.get_properties_of_type(instance).iter().copied() {
                if !checker.is_spreadable_property(member) {
                    found.push(checker.sym(member).name, member);
                }
            }
        }
        let found = Rc::new(found);
        self.unspreadable_members.insert(this, Rc::clone(&found));
        found
    }

    /// Whether a property of the type `property` takes the instance's
    /// member `member` (of the class of the `this` type `this`): the type
    /// is over `this` (its instantiation at the instance is another type),
    /// holds there the member's own type ([`Self::holds_type`]: `this[K]`,
    /// a mapping of it, `this[K] | null`; not a copy the checker makes of a
    /// type of another class declared in a body, which it instantiates
    /// though it names no `this`), and the member's type is assignable to
    /// it (or, generic, `(this & T)["m"]`, to its base constraint, which the
    /// checker relates the instance to): the instance, whose member is its
    /// prototype's, may be the value. Of `{ [K in "m"]: this }`, `() =>
    /// this`, the instance cannot be, so the value holds the property as
    /// its own. Recorded per type, `this` and member.
    fn takes_member(
        &mut self,
        checker: &mut Checker<'_>,
        property: TypeId,
        this: TypeId,
        member: SymbolId,
    ) -> bool {
        if let Some(&known) = self.takes_member.get(&(property, this, member)) {
            return known;
        }
        let instance = checker.get_constraint_of_type_parameter(this);
        let answer = instance.is_some() && {
            let mapper = checker.new_type_mapper(&[this], &[instance]);
            let at_instance = checker.instantiate_type(property, mapper);
            let member_type = checker.get_type_of_symbol(member);
            at_instance != property
                && holds_type(checker, at_instance, member_type)
                && (checker.is_type_assignable_to(member_type, at_instance) || {
                    let constraint = checker.get_base_constraint_or_type(at_instance);
                    constraint != at_instance
                        && checker.is_type_assignable_to(member_type, constraint)
                })
        };
        self.takes_member.insert((property, this, member), answer);
        answer
    }

    /// O-182: the member of a class that a property of the object type `ty`,
    /// a mapped type, has from it (`Readonly<P>` of a class `P`, `Pick<T,
    /// "m">` of a `T extends P`): not optional, and of a type that takes the
    /// member's, so a value of `ty` may be the instance; none of the names
    /// `left_out`.
    pub(super) fn mapped_instance(
        &mut self,
        checker: &mut Checker<'_>,
        ty: TypeId,
        left_out: &FxHashSet<Name>,
    ) -> Option<InstanceMember> {
        let first = if let Some(&known) = self.mapped.get(&ty) {
            known
        } else {
            let found = self.mapped_instance_of(checker, ty, &FxHashSet::default());
            self.mapped.insert(ty, found);
            found
        }?;
        if !left_out.contains(&checker.sym(first.member).name) {
            return Some(first);
        }
        self.mapped_instance_of(checker, ty, left_out)
    }

    /// [`Self::mapped_instance`], which is not recorded.
    fn mapped_instance_of(
        &mut self,
        checker: &mut Checker<'_>,
        ty: TypeId,
        left_out: &FxHashSet<Name>,
    ) -> Option<InstanceMember> {
        if !checker.ty(ty).object_flags.intersects(ObjectFlags::MAPPED) {
            return None;
        }
        let modifiers = checker.get_modifiers_type_from_mapped_type(ty);
        if modifiers.is_nil() || modifiers == ty {
            return None;
        }
        // (Of `Readonly<T>` given a value, `T` is an object type made from the
        // value's.)
        let source = checker
            .reverse_mapped_source(modifiers)
            .unwrap_or_else(|| checker.get_base_constraint_or_type(modifiers));
        let properties = self.spread_properties(checker, ty);
        for &(name, property) in &properties.order {
            if left_out.contains(&name) {
                continue;
            }
            let member = checker.get_property_of_type(source, &name);
            if member.is_some()
                && !checker.is_spreadable_property(member)
                && takes(checker, property, member)
            {
                let class = checker.sym(member).parent;
                return Some(InstanceMember { class, member });
            }
        }
        None
    }

    /// O-182: the class of the sources `roots` whose instance a value of the
    /// object type `ty` may be, with the member of it that a property of
    /// `ty` takes and the copy lacks: the first by the type's properties and
    /// the order the classes are declared in, of none of the names
    /// `left_out`. A generic class is asked at any type arguments.
    pub(super) fn instance_at(
        &mut self,
        checker: &mut Checker<'_>,
        (ast, roots): (&Ast, &[Node]),
        ty: TypeId,
        left_out: &FxHashSet<Name>,
    ) -> Option<InstanceMember> {
        let first = if let Some(&known) = self.instances.get(&ty) {
            known
        } else {
            let none = FxHashSet::default();
            let found = self.instance_among(checker, (ast, roots), (ty, &none), |_, _| true);
            self.instances.insert(ty, found);
            found
        }?;
        if !left_out.contains(&checker.sym(first.member).name) {
            return Some(first);
        }
        self.instance_among(checker, (ast, roots), (ty, left_out), |_, _| true)
    }

    /// [`Self::instance_at`] of the classes whose instances' types `is_asked`
    /// takes, which is not recorded.
    pub(super) fn instance_among<'a>(
        &mut self,
        checker: &mut Checker<'a>,
        (ast, roots): (&Ast, &[Node]),
        (ty, left_out): (TypeId, &FxHashSet<Name>),
        mut is_asked: impl FnMut(&mut Checker<'a>, TypeId) -> bool,
    ) -> Option<InstanceMember> {
        let properties = self.spread_properties(checker, ty);
        let classes = self
            .classes
            .take()
            .unwrap_or_else(|| classes_by_member(checker, ast, roots));
        let is_kept = |(name, _): &&(Name, TypeId)| !left_out.contains(name);
        let mut asked = properties.order.iter().filter(is_kept);
        let found = asked.find_map(|&(name, property)| {
            classes.get(&name)?.iter().find_map(|&class| {
                let instance = instance_of_any(checker, class);
                let member = checker.get_property_of_type(instance, &name);
                checker.begin_query();
                (member.is_some()
                    && takes(checker, property, member)
                    && checker.is_type_assignable_in_profile(instance, ty)
                    && is_asked(checker, instance))
                .then_some(InstanceMember { class, member })
            })
        });
        self.classes = Some(classes);
        found
    }
}

/// Whether a property of the type `property` takes the member `member` of an
/// instance: its type is assignable to it or, of a generic one (`T["m"]`), to
/// its bound.
pub(super) fn takes(checker: &mut Checker<'_>, property: TypeId, member: SymbolId) -> bool {
    let member = checker.get_type_of_symbol(member);
    let bound = checker.get_base_constraint_or_type(property);
    checker.is_type_assignable_to(member, property)
        || bound != property && checker.is_type_assignable_to(member, bound)
}

/// The type of the instances of `class`, a generic one's at `any` for each
/// type argument.
fn instance_of_any(checker: &mut Checker<'_>, class: SymbolId) -> TypeId {
    let declared = checker.get_declared_type_of_symbol(class);
    let parameters = checker.get_local_type_parameters_of_class_or_interface_or_type_alias(class);
    if parameters.is_empty() {
        return declared;
    }
    let any = vec![checker.any_type; parameters.len()];
    let mapper = checker.new_type_mapper(&parameters, &any);
    checker.instantiate_type(declared, mapper)
}

/// The classes that the sources `roots` declare, by the name of each member
/// of their instances, inherited ones too, that is not spreadable.
fn classes_by_member(checker: &mut Checker<'_>, ast: &Ast, roots: &[Node]) -> ClassesByMember {
    let mut found = ClassesByMember::default();
    for &root in roots {
        let mut classes = Vec::new();
        // An explicit stack: a source nests as deep as the parser allows.
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
            if crate::ast::is_class_like(ast, node) {
                classes.push(node);
            }
        }
        classes.sort_unstable_by_key(|class| class.pos(ast));
        for class in classes {
            let symbol = checker.get_symbol_of_declaration(class);
            if symbol.is_nil() {
                continue;
            }
            let instance = checker.get_declared_type_of_symbol(symbol);
            for member in checker.get_properties_of_type(instance).iter().copied() {
                if !checker.is_spreadable_property(member) {
                    let name = checker.sym(member).name;
                    found.entry(name).or_default().push(symbol);
                }
            }
        }
    }
    found
}

/// Whether the type `ty` holds the type `target`: is it, or holds it
/// as a union's member, an intersection's part, an alias's or a
/// reference's type argument, or in its base constraint (of a generic
/// type), each type once. Past [`MAX_HELD_STEPS`] types, held (the
/// fail-safe: the rule's other tests still decide).
fn holds_type(checker: &mut Checker<'_>, ty: TypeId, target: TypeId) -> bool {
    let mut pending = vec![ty];
    let mut seen = FxHashSet::default();
    while let Some(current) = pending.pop() {
        if current == target {
            return true;
        }
        if !seen.insert(current) {
            continue;
        }
        if seen.len() > MAX_HELD_STEPS {
            return true;
        }
        let data = checker.ty(current);
        if let Some(alias) = &data.alias {
            pending.extend(alias.type_arguments.iter().copied());
        }
        let flags = data.flags;
        if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
            pending.extend(data.types().iter().copied());
        } else if data.object_flags.intersects(ObjectFlags::REFERENCE) {
            pending.extend(checker.get_type_arguments(current).iter().copied());
        } else if flags.intersects(TypeFlags::INSTANTIABLE) {
            let constraint = checker.get_base_constraint_of_type(current);
            if constraint.is_some() {
                pending.push(constraint);
            }
        }
    }
    false
}
