//! What a `Map` has at a key, as a part of it (PRF-463, I-4046, I-4047; D-2177): of
//! `const m = new Map([["a", (b = [])]]); m.set("b", (o = []));` the array at `"b"` is that of `o`,
//! and the one at `"a"` that of `b`.
//!
//! TypeScript's type of a `Map` has one type for the values at all its keys. Who holds the empty
//! array at one of them is told by the key, where that is of a literal's type: the entries that a
//! `Map` is made with ([`Checker::empties_of_entries`]) and what `set` puts in it
//! ([`super::put_values`]) each have the part of their key, and a `get` reads that of its own
//! ([`Checker::element_called`]). Of a key that is not known it is any. A `get`, and an array's `at`,
//! is so an access of a part as one in brackets is, on the way to what is read, assigned or put.
//!
//! An array at a key that no place holds is told by what reads it there; where another may be there
//! too, by a place that holds one at any key of the `Map`, or by nothing.
//!
//! What it does not own: what a method of a `Map` gives of all its values, which its type says
//! ([`super::empty_calls`]).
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

use super::held_empties::{HeldPart, Holder};
use super::joint_types::Part;
use super::pattern_values::index_named;
use super::put_values::method_named;
use super::shared_parts::{Way, rests};
use super::written_values::{past_non_null, past_transparent};
use crate::prelude::*;

/// The prelude's types that have a value at each key, by `get` and `set`.
const MAPS: [&str; 3] = ["Map", "ReadonlyMap", "WeakMap"];

/// The position among their type arguments of the type of a value.
const VALUE: usize = 1;

/// The methods whose call is an access of a part.
const GIVES_A_PART: [&str; 2] = ["get", "at"];

impl Checker<'_> {
    /// The type of the values of `ty`, where that is a `Map` of the prelude's.
    pub(super) fn value_of_a_map(&mut self, ty: TypeId) -> Option<TypeId> {
        let map = self.map_within(ty)?;
        self.get_type_arguments(map).get(VALUE).copied()
    }

    /// The `Map` of the prelude's that `ty` is, or that it has beside another type
    /// (`Object.assign(m, { .. })`).
    fn map_within(&mut self, ty: TypeId) -> Option<TypeId> {
        if self.ty(ty).flags.intersects(TypeFlags::INTERSECTION) {
            let members = self.ty(ty).types_list();
            return members
                .iter()
                .copied()
                .find(|&each| self.is_a_maps_type(each));
        }
        self.is_a_maps_type(ty).then_some(ty)
    }

    /// Whether `ty` is one of [`MAPS`].
    fn is_a_maps_type(&mut self, ty: TypeId) -> bool {
        let is_a_reference = (self.ty(ty).object_flags).intersects(ObjectFlags::REFERENCE);
        if !is_a_reference || !self.is_prelude_type(ty) {
            return false;
        }
        let symbol = self.ty(ty).symbol;
        let name = self.sym(symbol).name.clone();
        MAPS.contains(&self.ast.names.text(&name))
    }

    /// The type of a `Map` as `ty` is, whose values are of the type `value`.
    pub(super) fn map_of_values(&mut self, ty: TypeId, value: TypeId) -> Option<TypeId> {
        let map = self.map_within(ty)?;
        let mut arguments = self.get_type_arguments(map).to_vec();
        *arguments.get_mut(VALUE)? = value;
        let target = self.reference_target(map)?;
        let of_values = self.create_type_reference(target, &arguments);
        if map == ty {
            return Some(of_values);
        }
        let members = self.ty(ty).types_list();
        let members: Vec<TypeId> = (members.iter())
            .map(|&each| if each == map { of_values } else { each })
            .collect();
        Some(self.get_intersection_type(&members))
    }

    /// Whether the value `value` is a `Map` of the prelude's.
    pub(super) fn is_a_map(&mut self, value: Node) -> bool {
        let ty = self.type_of_value(value);
        ty.is_some() && {
            let ty = self.get_non_nullable_type(ty);
            self.value_of_a_map(ty).is_some()
        }
    }

    /// The part that a `Map` has at the key that the expression `key` is.
    pub(super) fn value_at(&mut self, key: Node) -> Part {
        let ty = self.type_of_a_key(key);
        let literals = TypeFlags::STRING_LITERAL | TypeFlags::NUMBER_LITERAL;
        if ty.is_nil() || !self.ty(ty).flags.intersects(literals) {
            return Part::Value(None);
        }
        // (A member of an enum is the value that it has.)
        let value = self.ty(ty).as_literal_type().value().cloned();
        Part::Value(match value {
            Some(LiteralValue::String(text)) => Some(self.get_string_literal_type_owned(text)),
            Some(LiteralValue::Number(number)) => Some(self.get_number_literal_type(number)),
            _ => None,
        })
    }

    /// What `call` reads a part of, and the part, where it is a `get` of a `Map`, or an `at` of an
    /// array by a position from its start that is written out.
    pub(super) fn element_called(&mut self, call: Node) -> Option<(Node, Part)> {
        let ast = self.ast;
        if call.kind(ast) != SyntaxKind::CallExpression {
            return None;
        }
        let receiver = may_be_accessed_within(ast, call)?;
        if !self.may_be_asked_for(call) {
            return None;
        }
        if method_named(ast, call).is_none() && !self.is_called_by_a_constant(call) {
            return None;
        }
        let key = call.arguments(ast).iter().next()?;
        let signature = self.signature_called(call)?;
        let method = self.declared_as(signature);
        if method.is_nil() || !self.is_prelude_declaration(method) {
            return None;
        }
        let (owner, name) = self.names_of_a_librarys(method)?;
        let is_of_a_map = MAPS.contains(&owner);
        if name == "get" {
            return (is_of_a_map && self.is_a_map(receiver))
                .then(|| (receiver, self.value_at(key)));
        }
        let key = past_transparent(ast, key);
        if !matches!(owner, "Array" | "ReadonlyArray")
            || key.kind(ast) != SyntaxKind::NumericLiteral
        {
            return None;
        }
        let position = index_named(key.text(ast))?;
        Some((receiver, self.element_at(position)))
    }

    /// Whether the method that `call` calls in brackets, by a key that is no text there, is one of
    /// [`GIVES_A_PART`]: the key's type is that text's (`const g = "get"; m[g]("a")`).
    fn is_called_by_a_constant(&mut self, call: Node) -> bool {
        let ast = self.ast;
        let callee = past_transparent(ast, call.expression(ast));
        let key = self.type_of_a_key(callee.argument_expression(ast));
        key.is_some()
            && self.ty(key).flags.intersects(TypeFlags::STRING_LITERAL)
            && matches!(
                self.ty(key).as_literal_type().value(),
                Some(LiteralValue::String(text)) if GIVES_A_PART.contains(&text.as_ref())
            )
    }

    /// What `at` reads a part of, and the part where that is told: of an access of a member or an
    /// element, or of a call that is one ([`Checker::element_called`]); none of any other value.
    pub(super) fn accessed_within(&mut self, at: Node) -> Option<(Node, Option<Part>)> {
        if is_an_access(self.ast, at) {
            let part = self.part_accessed(at);
            return Some((at.expression(self.ast), part));
        }
        let (receiver, part) = self.element_called(at)?;
        Some((receiver, Some(part)))
    }

    /// The way from a `Map` to the part of it that `way` leads to by what each of its steps is, a
    /// key and a value: as [`Part::Value`] says it.
    pub(super) fn way_by_an_entry(&mut self, way: Way) -> Way {
        let [Some(Part::Element), Some(Part::Member(name)), rest @ ..] = way.as_slice() else {
            return way;
        };
        if self.ast.names.text(name) != "1" {
            return way;
        }
        let value = std::iter::once(Some(Part::Value(None)));
        value.chain(rest.iter().cloned()).collect()
    }

    /// The way from a `Map` to the part `way` of what the method `name` of `owner` gives of it, where
    /// that is its values, or its entries.
    pub(super) fn way_by_values(&self, (owner, name): (&str, &str), way: &Way) -> Option<Way> {
        if is_a_maps((owner, name), "entries") {
            return Some(way.clone());
        }
        let (Some(Part::Element), rest) = way.split_first()? else {
            return None;
        };
        is_a_maps((owner, name), "values").then(|| {
            let value = std::iter::once(Some(Part::Value(None)));
            value.chain(rest.iter().cloned()).collect()
        })
    }

    /// Adds to `found` the places that hold an empty array of the entries that `call` makes a `Map`
    /// with, where each is written out, by its key; whether they are.
    pub(super) fn empties_of_entries(
        &mut self,
        call: Node,
        (steps, depth): (&mut usize, usize),
        found: &mut Vec<HeldPart>,
    ) -> bool {
        let Some(entries) = self.entries_written(call) else {
            return false;
        };
        // (Where another entry's type says what the array is of, the call is typed again.)
        let own = self.type_of_value(call);
        let is_told = (self.value_of_a_map(own)).is_none_or(|own| !self.has_an_empty_array(own));
        if is_told {
            return false;
        }
        // (What is given to a call is no declaration's, which would name its arrays.)
        let is_given = is_within_an_argument(self.ast, call);
        let mut written: FxHashSet<TypeId> = FxHashSet::default();
        for (key, value) in entries.into_iter().rev() {
            if self.out_of_work() {
                break;
            }
            let part = self.value_at(key);
            // (The last of a key is its value.)
            let Part::Value(at) = part else { continue };
            if at.is_some_and(|at| !written.insert(at)) {
                continue;
            }
            let mut inner = Vec::new();
            self.empties_of(value, (&mut *steps, depth), &mut inner);
            // (Those of two keys that are not known are two.)
            inner.retain(|held| at.is_some() || held.holder != Holder::NoOne);
            let mut inner: Vec<_> = (inner.into_iter())
                .map(|held| held.within(part.clone()))
                .collect();
            if is_given {
                self.name_empties((call, call), own, &mut inner);
            }
            found.append(&mut inner);
        }
        true
    }

    /// The key and the value of each entry that `call` makes a `Map` with, in an array literal of
    /// literals.
    pub(super) fn entries_written(&mut self, call: Node) -> Option<Vec<(Node, Node)>> {
        let ast = self.ast;
        if call.kind(ast) != SyntaxKind::NewExpression || !self.is_a_map(call) {
            return None;
        }
        let list = past_transparent(ast, call.arguments(ast).iter().next()?);
        if list.kind(ast) != SyntaxKind::ArrayLiteralExpression {
            return None;
        }
        let entries = list.elements(ast).iter().map(|entry| {
            let entry = past_transparent(ast, entry);
            if entry.kind(ast) != SyntaxKind::ArrayLiteralExpression {
                return None;
            }
            let mut parts = entry.elements(ast).iter();
            let entry = (parts.next()?, parts.next()?);
            let is_spread = is_spread_element(ast, entry.0) || is_spread_element(ast, entry.1);
            (!is_spread).then_some(entry)
        });
        entries.collect()
    }

    /// `held`, of a part of a `Map`, as its steps give it: within an entry, by the value of that.
    pub(super) fn within_an_entry(&mut self, held: &HeldPart) -> HeldPart {
        let rest = held.way.get(1..).unwrap_or_default();
        HeldPart {
            way: std::iter::once(Some(self.element_at(VALUE)))
                .chain(rest.iter().cloned())
                .collect(),
            ..held.clone()
        }
    }

    /// `held`, of the value `value` that the program casts, as what the `Map` is that has it at a key,
    /// or as the value itself where that is at one: a cast of a `Map` names a type for what it has at
    /// all its keys, which the one of a part alone does not say. None of any other value.
    pub(super) fn within_its_map(&mut self, value: Node, held: &HeldPart) -> Option<HeldPart> {
        let ast = self.ast;
        if held.holder != Holder::Place || held.way.is_empty() {
            return None;
        }
        let value = past_transparent(ast, value);
        let is_at_a_key = matches!(
            self.element_called(past_non_null(ast, value)),
            Some((_, Part::Value(_)))
        );
        let at = if is_at_a_key {
            0
        } else {
            let mut way = held.way.iter();
            way.position(|part| matches!(part, Some(Part::Value(_))))?
        };
        let (before, rest) = held.way.split_at_checked(at)?;
        let before = before.iter().cloned().collect::<Option<Vec<Part>>>()?;
        let own = self.type_of_value(value);
        let own = self.type_of_the_part(own, &before)?;
        let part = HeldPart {
            way: rest.to_vec(),
            ..held.clone()
        };
        let around = self.around_held(own, &part)?;
        Some(HeldPart {
            way: held.way.get(..at)?.to_vec(),
            place: around.at_the_holders,
            own,
            ..held.clone()
        })
    }

    /// `held`, of what a call gives of a part: where TypeScript has no type of that, `undefined`
    /// beside it.
    pub(super) fn or_missing(&mut self, held: HeldPart) -> HeldPart {
        if !held.way.is_empty() || !self.is_never(held.own) {
            return held;
        }
        let missing = self.undefined_type;
        HeldPart {
            place: self.get_union_type(&[held.place, missing]),
            ..held
        }
    }

    /// Leaves out of `found`, of the `Map` that `collection` gives and that is read at `part`, those
    /// at another key, and where no place holds any of them, those that it was made with and that
    /// `set` may have put another in the place of; of a key that is not told, all are named as one
    /// that it was made with alone.
    pub(super) fn leave_those_of_another(
        &mut self,
        collection: Node,
        part: &Option<Part>,
        found: &mut Vec<HeldPart>,
    ) {
        let Some(Part::Value(Some(_))) = part else {
            self.name_by_its_collection(collection, found);
            return;
        };
        let is_placed = |held: &HeldPart| held.holder == Holder::Place;
        let is_any_placed = found.iter().any(is_placed);
        found.retain(|held| rests(&held.way, std::slice::from_ref(part)).is_some());
        if is_any_placed || found.is_empty() {
            return;
        }
        let collection = past_non_null(self.ast, collection);
        let met = self.members_met(collection, None);
        let named = self.name_and_way(collection).map(|(root, _)| root);
        let mut is_put_again = false;
        // (Of a part of what it has there, and of a `Map` that a call gives, it is not told either.)
        let mut is_by_its_own_name = found.iter().all(|held| held.way.len() != 1);
        for (place, at) in met.left_out.iter().filter(|(_, at)| at.len() == 1) {
            if self.out_of_work() {
                break;
            }
            is_put_again |= rests(at, std::slice::from_ref(part)).is_some();
            let root = self.name_and_way_assigned(*place).map(|(root, _)| root);
            is_by_its_own_name |= root == named;
        }
        // (By other names alone, which of the two a read has is no more told.)
        if is_put_again
            && is_by_its_own_name
            && !(self.empties_of_the_members(&met.given).iter()).any(is_placed)
        {
            found.clear();
        }
    }

    /// Whether nothing tells what `collection` has at the key `part`, where `held` is what is known
    /// of it: nothing, or only an array that it was made with in a call (`id(new Map(..))`), where it
    /// may have another that no place holds; or one that no place holds, where a parameter has the
    /// `Map` too, whose own reads of it are not told.
    pub(super) fn is_untold_at_its_key(
        &mut self,
        held: &[HeldPart],
        (collection, part): (Node, &[Option<Part>]),
    ) -> bool {
        if held.is_empty() {
            return true;
        }
        let [Some(part @ Part::Value(_))] = part else {
            return false;
        };
        if held.iter().all(|held| held.holder != Holder::Place)
            && self.is_a_parameters_too(collection)
        {
            return true;
        }
        // (A part of an object that it has there is named by no key.)
        let is_within = |c: &Self, held: &HeldPart| !c.is_array_type(held.place);
        held.iter()
            .all(|held| self.reader_of_a_collections(held).is_some())
            && (held.iter().any(|held| is_within(self, held))
                || self.collection_named(collection, Some(part)).is_none())
    }

    /// Whether the variable `collection` is a parameter, or a function of the program is given it.
    fn is_a_parameters_too(&mut self, collection: Node) -> bool {
        let ast = self.ast;
        let name = past_non_null(ast, collection);
        if name.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let Some(declaration) = self.variable_named(name) else {
            return false;
        };
        if declaration.kind(ast) == SyntaxKind::Parameter {
            return true;
        }
        let variable = self.get_symbol_of_declaration(declaration);
        let found = self.found_of(variable);
        !(found.taken.is_empty() && found.called.is_empty())
    }

    /// What is read at `part` of what `collection` gives, by a call, where nothing tells what it has
    /// there (`m.set("k", [])`, twice), of the empty arrays `around` that it was made with: its type
    /// is the one that the program has for each, so those that a place holds at another key, or
    /// those at any position of an array.
    pub(super) fn empties_at_another(
        &mut self,
        collection: Node,
        (part, around): (&[Option<Part>], &[HeldPart]),
    ) -> Vec<HeldPart> {
        let [Some(part)] = part else {
            return Vec::new();
        };
        let Part::Value(key) = part else {
            let any = [Some(Part::Element)];
            let held = around.iter().filter_map(|held| self.part_held(held, &any));
            return held.collect();
        };
        if key.is_none() {
            return Vec::new();
        }
        let met = self.members_met(past_non_null(self.ast, collection), None);
        let mut placed = self.empties_of_the_members(&met.given);
        placed.extend_from_slice(around);
        let any = [Some(Part::Value(None))];
        placed.retain(|held| {
            held.holder == Holder::Place
                && matches!(held.way.first(), Some(Some(Part::Value(Some(_)))))
        });
        let held = placed.iter().filter_map(|held| self.part_held(held, &any));
        held.collect()
    }
}

/// Whether the method `name` of the library's `owner` is the one of a `Map` of the name `of`.
pub(super) fn is_a_maps((owner, name): (&str, &str), of: &str) -> bool {
    MAPS.contains(&owner) && name == of
}

/// Whether `at` is an access of a member or an element.
pub(super) fn is_an_access(ast: &Ast, at: Node) -> bool {
    matches!(
        at.kind(ast),
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
    )
}

/// What `at` may read a part of, by the syntax: see [`Checker::accessed_within`].
pub(super) fn may_be_accessed_within(ast: &Ast, at: Node) -> Option<Node> {
    if is_an_access(ast, at) {
        return Some(at.expression(ast));
    }
    if at.kind(ast) != SyntaxKind::CallExpression {
        return None;
    }
    let Some((receiver, name)) = method_named(ast, at) else {
        // (Another key in brackets may be one of them: [`Checker::is_called_by_a_constant`].)
        let callee = past_transparent(ast, at.expression(ast));
        return (callee.kind(ast) == SyntaxKind::ElementAccessExpression)
            .then(|| callee.expression(ast));
    };
    (receiver.is_some() && GIVES_A_PART.contains(&name)).then_some(receiver)
}

/// Whether `value` is an argument of a call, or a part of the literal that one is.
fn is_within_an_argument(ast: &Ast, value: Node) -> bool {
    let mut at = value;
    loop {
        let around = at.parent(ast);
        match around.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::ArrayLiteralExpression => at = around,
            kind => {
                return kind == SyntaxKind::CallExpression && around.expression(ast) != at;
            }
        }
    }
}
