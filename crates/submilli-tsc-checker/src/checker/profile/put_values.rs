//! The values that a program puts in a container by a call (PRF-455, I-3991; D-2104): of
//! `c.push((o = []))`, `m.set("k", (o = []))` and `Object.assign(c, { x: (o = []) })` the
//! container has the array of `o` from there on, as it has what an assignment gives a member.
//!
//! TypeScript's type of a container of empty arrays (`never[][]`) says nothing of what is put in
//! it later, so that a call is a place as the target of an assignment is: each argument that is
//! put is one, by what holds it ([`Checker::empties_put`]) and by the way to it from the container
//! ([`Checker::way_of_a_put`]). Which reads meet it, [`super::assigned_members`] tells.
//!
//! An array has each of its elements by a way of its own. What a `Map` or a `Set` has is told by
//! its type alone, whichever key it is put at: a read at any key may meet it.
//!
//! What it does not own: what a container is made with ([`super::empty_calls`]), and another name
//! that it is put in by ([`super::second_names`]).
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

use super::held_empties::{DEPTH, HeldPart, Holder, STEPS};
use super::joint_types::Part;
use super::relations::{Outcome, RunOf};
use super::shared_parts::Way;
use super::written_values::past_transparent;
use crate::prelude::*;

/// The methods that put their arguments in what they are called on, and the first that they do:
/// `fill` that one alone.
const PUTS: [(&str, usize); 6] = [
    ("push", 0),
    ("unshift", 0),
    ("splice", 2),
    ("fill", 0),
    ("set", 0),
    ("add", 0),
];

/// Most arguments of a call that are told apart by their position.
const TOLD: usize = 2;

/// An argument of a call that may put it in a container, by the syntax.
#[derive(Clone, Copy, Debug)]
pub(super) struct Put {
    pub(super) call: Node,
    pub(super) container: Node,
    /// Its position among the arguments, of the first [`TOLD`]: none of the others is told apart.
    position: usize,
    /// Whether what it has is written over what the container has (`Object.assign`).
    is_assigned: bool,
}

/// What `call` calls a method of, and the name of that, by a dot or as a text in brackets; of a
/// function that is called by its own name, that alone.
pub(super) fn method_named(ast: &Ast, call: Node) -> Option<(Node, &str)> {
    let callee = past_transparent(ast, call.expression(ast));
    match callee.kind(ast) {
        SyntaxKind::PropertyAccessExpression => {
            Some((callee.expression(ast), callee.name(ast).text(ast)))
        }
        SyntaxKind::ElementAccessExpression => {
            let key = past_transparent(ast, callee.argument_expression(ast));
            is_string_literal_like(ast, key).then(|| (callee.expression(ast), key.text(ast)))
        }
        SyntaxKind::Identifier => Some((Node::NIL, callee.text(ast))),
        _ => None,
    }
}

/// The argument that `place` is of a call that may put it in a container; none of any other node.
pub(super) fn put_of(ast: &Ast, place: Node) -> Option<Put> {
    let call = place.parent(ast);
    if call.is_nil() || call.kind(ast) != SyntaxKind::CallExpression {
        return None;
    }
    if call.expression(ast) == place {
        return None;
    }
    let (owner, name) = method_named(ast, call)?;
    let first = call.arguments(ast).iter().take(TOLD);
    let position = (first.into_iter().position(|each| each == place)).unwrap_or(TOLD);
    if name == "assign" {
        let container = call.arguments(ast).iter().next()?;
        // (By a name of its own, `const { assign } = Object`, its signature tells it.)
        let is_told = (owner.is_nil()
            || owner.kind(ast) == SyntaxKind::Identifier && owner.text(ast) == "Object")
            && !is_spread_element(ast, container);
        return (is_told && position > 0).then_some(Put {
            call,
            container,
            position,
            is_assigned: true,
        });
    }
    if owner.is_nil() {
        return None;
    }
    let &(_, from) = PUTS.iter().find(|(known, _)| *known == name)?;
    (position >= from && (name != "fill" || position == from)).then_some(Put {
        call,
        container: owner,
        position,
        is_assigned: false,
    })
}

/// Whether the method that the argument `place` is put by leaves each element at its position.
pub(super) fn is_put_at_the_end(ast: &Ast, place: Node) -> bool {
    put_of(ast, place)
        .and_then(|put| method_named(ast, put.call))
        .is_some_and(|(_, name)| name == "push")
}

/// Whether the argument `place` of a call is put in a `Map` at a key, in the place of what is there.
pub(super) fn is_put_at_a_key(ast: &Ast, place: Node) -> bool {
    put_of(ast, place)
        .and_then(|put| method_named(ast, put.call))
        .is_some_and(|(_, name)| name == "set")
}

/// Whether `call`, of a method that puts its arguments in a container, gives that container.
pub(super) fn gives_its_container(ast: &Ast, call: Node) -> bool {
    let callee = past_transparent(ast, call.expression(ast));
    callee.kind(ast) == SyntaxKind::PropertyAccessExpression
        && matches!(callee.name(ast).text(ast), "set" | "add" | "fill")
}

/// Adds the arguments of `call` that it may put in a container to `places`.
pub(super) fn add_puts(ast: &Ast, call: Node, places: &mut Vec<Node>) {
    let arguments = call.arguments(ast).iter();
    places.extend(arguments.filter(|&argument| put_of(ast, argument).is_some()));
}

/// How deep in what is put an array is told: containers put in one another have as many ways to it
/// as each has elements, at each level.
const LEVELS: usize = 4;

impl Checker<'_> {
    /// The way from the container to what `put` puts there: to an element of an array, and of any
    /// other to what it is itself, which has all that is put in it. None of a method of the
    /// program's.
    pub(super) fn way_of_a_put(&mut self, put: &Put) -> Option<Way> {
        // (One of a function by its own name, which may be the program's, or of a method in brackets
        // is not checked before its file's turn, but where its names tell it all.)
        let ast = self.ast;
        let callee = past_transparent(ast, put.call.expression(ast));
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression
            && self.is_in_a_file_to_come(put.call)
        {
            let is_by_its_own_name = callee.kind(ast) == SyntaxKind::Identifier;
            let arguments = put.call.arguments(ast).iter();
            let mut parts = std::iter::once(put.container).chain(arguments);
            if is_by_its_own_name || !parts.all(|part| self.may_be_asked_for(part)) {
                return None;
            }
        }
        let signature = self.signature_called(put.call)?;
        if put.is_assigned {
            return self.is_object_assign(signature).then(Way::new);
        }
        let declaration = self.declared_as(signature);
        if declaration.is_nil() || !self.is_prelude_declaration(declaration) {
            return None;
        }
        if self.is_put_in_an_array(put) {
            return Some(vec![Some(Part::Element)]);
        }
        if self.is_put_at_a_key(put) {
            let key = put.call.arguments(self.ast).iter().next()?;
            return Some(vec![Some(self.value_at(key))]);
        }
        // (A key of no such array says nothing of the values.)
        if put.position == 0 && self.is_a_map(put.container) {
            let key = put.call.arguments(self.ast).iter().next()?;
            let ty = self.type_of_value(key);
            if ty.is_nil() || !self.has_an_empty_array(ty) {
                return None;
            }
        }
        self.argument_of_a_collection(put).map(|_| Way::new())
    }

    /// Whether `put` is the value that a `Map` is given at a key ([`super::map_values`]).
    fn is_put_at_a_key(&mut self, put: &Put) -> bool {
        put.position == 1 && self.is_a_map(put.container)
    }

    /// Whether the container of `put` is an array.
    fn is_put_in_an_array(&mut self, put: &Put) -> bool {
        let ty = self.type_of_value(put.container);
        ty.is_some() && {
            let ty = self.get_non_nullable_type(ty);
            (self.union_members(ty).into_iter()).any(|member| {
                // (`Object.assign(c, { .. })` gives the same array.)
                if self.ty(member).flags.intersects(TypeFlags::INTERSECTION) {
                    let parts = self.ty(member).types_list();
                    return parts.iter().any(|&part| self.is_array_or_tuple_type(part));
                }
                self.is_array_or_tuple_type(member)
            })
        }
    }

    /// The type of the `Map` or the `Set` that `put` puts its argument in, and the position of the
    /// type argument that says what it is there.
    fn argument_of_a_collection(&mut self, put: &Put) -> Option<(TypeId, usize)> {
        let ty = self.type_of_value(put.container);
        if ty.is_nil() || put.position >= TOLD {
            return None;
        }
        let ty = self.get_non_nullable_type(ty);
        let &[object] = self.objects_of(ty).as_slice() else {
            return None;
        };
        let is_a_reference = self
            .ty(object)
            .object_flags
            .intersects(ObjectFlags::REFERENCE);
        (is_a_reference && self.get_type_arguments(object).len() > put.position)
            .then_some((object, put.position))
    }

    /// The places that hold an empty array of what the argument `place` of a call puts in its
    /// container: by the way from there on that [`Checker::way_of_a_put`] tells.
    pub(super) fn empties_put(&mut self, place: Node) -> Vec<HeldPart> {
        self.empties_put_within(place, (&mut { STEPS }, DEPTH))
    }

    /// See [`Checker::empties_put`], in the `bounds` of the value that asks for it.
    fn empties_put_within(&mut self, place: Node, bounds: (&mut usize, usize)) -> Vec<HeldPart> {
        let ast = self.ast;
        let Some(put) = put_of(ast, place) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        let is_spread = is_spread_element(ast, place);
        let value = if is_spread {
            place.expression(ast)
        } else {
            place
        };
        self.empties_of(value, bounds, &mut found);
        let mut whole = self.type_of_value(value);
        if whole.is_nil() {
            return Vec::new();
        }
        if is_spread {
            self.name_by_its_collection(value, &mut found);
            let elements = found.iter().filter_map(|held| self.element_held(held));
            found = elements.collect();
            whole = self.type_of_a_step(whole);
        }
        // (Of one that no place holds, each element may have another: none is told.)
        found.retain(|held| held.holder != Holder::NoOne && held.way.len() <= LEVELS);
        if put.is_assigned {
            return found;
        }
        if self.is_put_in_an_array(&put) {
            // (An element of an empty array in another is asked of where it is put:
            // `super::empty_uses`.)
            let container = self.type_of_value(put.container);
            let container = self.array_of_never(container);
            if self.is_of_never(container) {
                found.retain(|held| !held.way.is_empty() || !self.is_never(held.own));
            }
            return found;
        }
        if self.is_put_at_a_key(&put) {
            return found;
        }
        let Some((collection, position)) = self.argument_of_a_collection(&put) else {
            return Vec::new();
        };
        found
            .into_iter()
            .filter_map(|held| self.held_by_a_collection(held, whole, (collection, position)))
            .collect()
    }

    /// Adds to `found` what `call`, which gives the container that it puts its arguments in, puts
    /// there (`new Map().set("k", (o = []))`).
    pub(super) fn empties_put_by(
        &mut self,
        call: Node,
        (steps, depth): (&mut usize, usize),
        found: &mut Vec<HeldPart>,
    ) {
        let ast = self.ast;
        if call.kind(ast) != SyntaxKind::CallExpression || !gives_its_container(ast, call) {
            return;
        }
        let mut places = Vec::new();
        add_puts(ast, call, &mut places);
        for place in places {
            let Some(way) = put_of(ast, place).and_then(|put| self.way_of_a_put(&put)) else {
                continue;
            };
            let held = self.empties_put_within(place, (&mut *steps, depth));
            found.extend(held.into_iter().map(|held| HeldPart {
                way: way.iter().chain(&held.way).cloned().collect(),
                is_told_there: false,
                ..held
            }));
        }
    }

    /// The relation of the places that hold an empty array of `value`, a source of a call of
    /// `Object.assign`, to the members of its target that they are written to: TypeScript goes on
    /// typing these as they are (row `object-assign-member-type`).
    pub(super) fn strict_check_empties_assigned(
        &mut self,
        (value, error_node): (Node, Node),
    ) -> Outcome {
        let Some(put) = put_of(self.ast, value).filter(|put| put.is_assigned) else {
            return Outcome::Held;
        };
        if self.way_of_a_put(&put).is_none() {
            return Outcome::Held;
        }
        let target = self.type_of_value(put.container);
        if target.is_nil() {
            return Outcome::Held;
        }
        let target = (target, RunOf::Plain);
        self.strict_check_empties(target, (value, &[]), (error_node, None), None)
    }

    /// `held`, of a value of the type `whole`, as the collection of the type `collection` has it, by
    /// its type argument at `position`.
    fn held_by_a_collection(
        &mut self,
        held: HeldPart,
        whole: TypeId,
        (collection, position): (TypeId, usize),
    ) -> Option<HeldPart> {
        let around = self.around_held(whole, &held)?;
        let target = self.ty(collection).target();
        let arguments = self.get_type_arguments(collection).to_vec();
        let mut with = |argument: TypeId| {
            let mut arguments = arguments.clone();
            *arguments.get_mut(position)? = argument;
            Some(self.create_type_reference(target, &arguments))
        };
        let (place, own) = (with(around.at_the_holders)?, with(around.own)?);
        Some(HeldPart {
            way: Way::new(),
            place,
            own,
            is_given: true,
            ..held
        })
    }
}
