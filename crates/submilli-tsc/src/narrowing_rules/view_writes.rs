//! Row `narrowed-view-member-write` (the operator's O-195, D-995; from
//! PRF-028's review), STC0081: row `narrowed-this-member-write`'s write or
//! `delete` ([`super::this_writes`]) through any other value of a class
//! that a test narrowed (`"z" in c`, a guard `isZ(c)`): a member that the
//! class lacks and a class that extends it declares otherwise.
//! TypeScript types the member by the narrowing alone (`c: C` is `C &
//! Record<"z", unknown>`), so it accepts a value that the instance's class
//! does not.
//!
//! A test's type is told from one that a declaration states by following
//! the value back to the reads it comes from ([`super::view_origins`]): a
//! value whose annotation is an intersection (`c: C & { z: string }`) is
//! taken at its word (one that a guard's view was stored in is row
//! `narrowed-view-escape`'s, dropped: O-204, TypeScript's behavior).
//!
//! The lowering writes the member as TypeScript types it: this rule covers
//! no refusal of its own.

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

use super::parts;
use super::this_writes::subclass_at_class_parameters;
use super::view_origins::Origins;
use crate::ast::Ast;
use crate::prelude::{Checker, Node, ObjectFlags, SyntaxKind, TypeData, TypeFlags, TypeId};
use crate::sources::{Files, literal_text, port_text, text_of};
use crate::this_construct::instance_of_class;

/// A member that the target of a write or a `delete` names, of a value a
/// test narrowed.
pub(super) struct ViewWrite {
    /// The member's name.
    pub(super) name: String,
    /// The instances of classes the value may be, each of which lacks the
    /// member.
    pub(super) instances: Vec<TypeId>,
}

/// What the writes of one program ask of a type more than once.
#[derive(Default)]
pub(super) struct Views {
    /// Of a union, or another type, its members that are intersections.
    intersections: FxHashMap<TypeId, Rc<[TypeId]>>,
    /// Of a part of one, the instances of classes a value of it is.
    instances: FxHashMap<TypeId, Rc<[TypeId]>>,
    /// Of an intersection and a member's name, those of its parts' that
    /// lack the member ([`lacking_instances`]).
    lacking: FxHashMap<(TypeId, String), Rc<[TypeId]>>,
    /// Of a subclass and an instance of the class it extends, the subclass
    /// at that instance's type arguments ([`subclass_at_instance`]).
    subclasses: FxHashMap<(TypeId, TypeId), Option<TypeId>>,
    /// Which values a test narrowed.
    origins: Origins,
}

/// The names of the members that the access `target` may name: the
/// property's, or each literal that its key may be; none of a key that is
/// no literal.
pub(super) fn named_members(checker: &mut Checker<'_>, ast: &Ast, target: Node) -> Vec<String> {
    let facts = checker.typed_facts();
    if let Some(member) = facts.expression(target).and_then(|facts| facts.symbol) {
        return vec![text_of(ast.names.text(&checker.sym(member).name))];
    }
    // (A member that an index signature gives.)
    if target.kind(ast) == SyntaxKind::PropertyAccessExpression {
        return vec![text_of(target.name(ast).text(ast))];
    }
    let key = target.argument_expression(ast);
    let Some(mut key) = facts.expression(key).map(|facts| facts.ty) else {
        return Vec::new();
    };
    if checker.ty(key).flags.intersects(TypeFlags::INSTANTIABLE) {
        key = checker.get_base_constraint_of_type(key);
        if key.is_nil() {
            return Vec::new();
        }
    }
    let keys = match &checker.ty(key).data {
        TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
        _ => vec![key],
    };
    let mut seen = FxHashSet::default();
    keys.into_iter()
        .filter(|&key| {
            checker
                .ty(key)
                .flags
                .intersects(TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL)
        })
        .map(|key| literal_text(&checker.get_property_name_from_type_exported(key)))
        .filter(|name| seen.insert(name.clone()))
        .collect()
}

/// The members that the target of a write (or `delete` operand), the
/// access `target`, may name of a receiver that a test narrowed to an
/// instance of a class that lacks them.
pub(super) fn view_writes(
    checker: &mut Checker<'_>,
    ast: &Ast,
    files: &Files<'_>,
    known: &mut Views,
    target: Node,
) -> Vec<ViewWrite> {
    let receiver = past_commas(ast, target.expression(ast));
    let facts = checker.typed_facts();
    let Some(narrowed) = facts.expression(receiver).map(|facts| facts.ty) else {
        return Vec::new();
    };
    // (The members of a union, each an intersection a test may have made.)
    let views = intersections(checker, known, narrowed);
    if views.is_empty() {
        return Vec::new();
    }
    let mut writes = Vec::new();
    for name in named_members(checker, ast, target) {
        let mut instances = Vec::new();
        let mut seen: FxHashSet<TypeId> = FxHashSet::default();
        for &view in views.iter() {
            let lacking = lacking_instances(checker, known, view, &name);
            if lacking.iter().all(|instance| seen.contains(instance))
                || !known
                    .origins
                    .is_tested(checker, ast, files, (receiver, view), &name)
            {
                continue;
            }
            instances.extend(lacking.iter().copied().filter(|&found| seen.insert(found)));
        }
        if !instances.is_empty() {
            writes.push(ViewWrite { name, instances });
        }
    }
    writes
}

/// What the receiver `node` is through parentheses, `satisfies`, `!` and
/// commas.
fn past_commas(ast: &Ast, node: Node) -> Node {
    let mut at = node;
    loop {
        match at.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::NonNullExpression => at = at.expression(ast),
            SyntaxKind::BinaryExpression
                if at.operator_token(ast).kind(ast) == SyntaxKind::CommaToken =>
            {
                at = at.right(ast);
            }
            _ => return at,
        }
    }
}

/// The members of the union `ty`, or `ty` alone, that are intersections.
fn intersections(checker: &Checker<'_>, known: &mut Views, ty: TypeId) -> Rc<[TypeId]> {
    if let Some(found) = known.intersections.get(&ty) {
        return Rc::clone(found);
    }
    let members = if checker.ty(ty).flags.intersects(TypeFlags::UNION) {
        parts(checker, ty)
    } else {
        vec![ty]
    };
    let found: Rc<[TypeId]> = members
        .into_iter()
        .filter(|&member| checker.ty(member).flags.intersects(TypeFlags::INTERSECTION))
        .collect();
    known.intersections.insert(ty, Rc::clone(&found));
    found
}

/// The instances of classes that `view`, an intersection a test made, is
/// of, none of which has the member `name`: none where one of its parts
/// that is a class's has it (its own declaration checks the write), or
/// where two are of classes neither of which extends the other (no value
/// is of both).
fn lacking_instances(
    checker: &mut Checker<'_>,
    known: &mut Views,
    view: TypeId,
    name: &str,
) -> Rc<[TypeId]> {
    let key = (view, name.to_string());
    if let Some(found) = known.lacking.get(&key) {
        return Rc::clone(found);
    }
    let found: Rc<[TypeId]> = lacking_parts(checker, known, view, name).into();
    known.lacking.insert(key, Rc::clone(&found));
    found
}

fn lacking_parts(
    checker: &mut Checker<'_>,
    known: &mut Views,
    view: TypeId,
    name: &str,
) -> Vec<TypeId> {
    let mut found: Vec<TypeId> = Vec::new();
    for part in parts(checker, view) {
        let instances = class_instances(checker, known, part);
        for &instance in instances.iter() {
            let apparent = checker.get_apparent_type_exported(instance);
            if !checker
                .get_property_of_type_exported(apparent, &port_text(name))
                .is_nil()
            {
                return Vec::new();
            }
        }
        // (A part that is a type parameter of a union's constraint may be
        // of any of its members: no two of them are one value's.)
        if let ([instance], [other]) = (&*instances, found.as_slice())
            && !are_related(checker, *instance, *other)
        {
            return Vec::new();
        }
        found.extend(instances.iter().copied());
    }
    found
}

/// Whether the class of one of the instances `one` and `other` is the
/// other's or extends it.
fn are_related(checker: &mut Checker<'_>, one: TypeId, other: TypeId) -> bool {
    let one_class = checker.get_target_type(one);
    let other_class = checker.get_target_type(other);
    instance_of_class(checker, one, other_class).is_some()
        || instance_of_class(checker, other, one_class).is_some()
}

/// The instances of classes that a value of `ty` is: itself, or those of
/// its constraint (a type parameter's, a `this`'s) and of the parts of
/// either.
fn class_instances(checker: &mut Checker<'_>, known: &mut Views, ty: TypeId) -> Rc<[TypeId]> {
    if let Some(found) = known.instances.get(&ty) {
        return Rc::clone(found);
    }
    let of = ty;
    let mut found = Vec::new();
    let mut seen: FxHashSet<TypeId> = FxHashSet::default();
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        if ty.is_nil() || !seen.insert(ty) {
            continue;
        }
        let flags = checker.ty(ty).flags;
        if flags.intersects(TypeFlags::INSTANTIABLE) {
            pending.push(checker.get_base_constraint_of_type(ty));
        } else if flags.intersects(TypeFlags::UNION_OR_INTERSECTION) {
            pending.extend(parts(checker, ty));
        } else if flags.intersects(TypeFlags::OBJECT) {
            let class = checker.get_target_type(ty);
            if checker
                .ty(class)
                .object_flags
                .intersects(ObjectFlags::CLASS)
            {
                found.push(ty);
            }
        }
    }
    let found: Rc<[TypeId]> = found.into();
    known.instances.insert(of, Rc::clone(&found));
    found
}

/// The class `sub`, a declared type, as `instance`, an instance of the
/// class it extends whose declared type is `class`, may be one of it: with
/// the type parameters that its `extends` passes on alone at `instance`'s
/// type arguments; `None` where no instance of `sub` is of `instance`'s
/// type (`class E extends C<string>` at a `C<number>`).
pub(super) fn subclass_at_instance(
    checker: &mut Checker<'_>,
    known: &mut Views,
    sub: TypeId,
    class: TypeId,
    instance: TypeId,
) -> Option<TypeId> {
    if let Some(&found) = known.subclasses.get(&(sub, instance)) {
        return found;
    }
    let mapped = subclass_at_class_parameters(checker, sub, class);
    let parameters = checker
        .ty(class)
        .data
        .as_interface_type()
        .map(|interface| interface.type_parameters().to_vec())
        .unwrap_or_default();
    let arguments = checker.type_arguments_of(instance).to_vec();
    let mapped = match arguments.get(..parameters.len()) {
        Some(arguments) if !parameters.is_empty() => {
            let mapper = checker.new_type_mapper(&parameters, arguments);
            checker.instantiate_type(mapped, mapper)
        }
        _ => mapped,
    };
    let found = checker
        .is_type_assignable_in_profile(mapped, instance)
        .then_some(mapped);
    known.subclasses.insert((sub, instance), found);
    found
}
