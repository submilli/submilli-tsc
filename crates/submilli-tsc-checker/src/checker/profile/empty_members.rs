//! What a member holds of an empty array where the object around it goes to a type that names it
//! (PRF-426, I-3778; D-2085): `class A { xs = []; } const a = new A(); const p: { readonly xs:
//! readonly string[] } = a;`.
//!
//! An access of the member finds who holds the array of a field of no written type, by the
//! class's declaration of it ([`super::met_values`]). A site that gives the whole object to a
//! place names the member by the place's type: so for each member of that type which the value's
//! type has from such a declaration, a field's, a getter's or a method's, the site is related by
//! what that holds.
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

use super::held_empties::HeldPart;
use super::joint_types::Part;
use super::met_values::{is_a_field_of_no_type, is_a_getter_of_no_type};
use super::shared_parts::Way;
use super::written_values::returns_as_written;
use crate::prelude::*;

/// Most pairs of types that are looked at for the members of one site, and how many members deep.
const PAIRS: usize = 256;
const LEVELS: usize = 4;

/// By type of a value and type of a place: the members of the value, by the way to each, that the
/// place's type names, and that a class declares with no written type.
pub(super) type MembersGiven = FxHashMap<(TypeId, TypeId), Rc<[(Way, Node)]>>;

impl Checker<'_> {
    /// The places that hold an empty array of those members of a value of the type `own` that a
    /// place of the type `target` has too, and a class declares with no written type.
    pub(super) fn empties_of_members_given(
        &mut self,
        (own, target): (TypeId, TypeId),
    ) -> Vec<HeldPart> {
        let mut found = Vec::new();
        for (way, member) in self.members_given(own, target).iter() {
            let mut held = Vec::new();
            if member.kind(self.ast) == SyntaxKind::MethodDeclaration {
                self.empties_of_a_function(*member, &mut held);
            } else {
                held = self.empties_of_a_field(*member);
            }
            found.extend(held.into_iter().map(|held| HeldPart {
                way: way.iter().chain(&held.way).cloned().collect(),
                ..held
            }));
        }
        found
    }

    /// See [`MembersGiven`].
    fn members_given(&mut self, own: TypeId, target: TypeId) -> Rc<[(Way, Node)]> {
        if let Some(known) = self.strict_check.held_empties.members.get(&(own, target)) {
            return Rc::clone(known);
        }
        let mut found = Vec::new();
        let mut met: FxHashSet<(TypeId, TypeId)> = FxHashSet::default();
        let mut pending = vec![(own, target, Way::new())];
        while let Some((own, target, way)) = pending.pop() {
            if own.is_nil() || target.is_nil() || own == target || !met.insert((own, target)) {
                continue;
            }
            if met.len() > PAIRS || way.len() >= LEVELS {
                continue;
            }
            for object in self.objects_of(own) {
                for (part, own, member) in self.parts_listed(object) {
                    let step = std::slice::from_ref(&part);
                    let Some(slot) = self.type_of_the_part(target, step) else {
                        continue;
                    };
                    let mut way = way.clone();
                    way.push(Some(part));
                    if !self.is_a_member_of_no_type(member) {
                        pending.push((own, slot, way));
                    } else if own != slot && self.may_give_an_empty_array(own) {
                        found.push((way, member));
                    }
                }
            }
        }
        let found: Rc<[(Way, Node)]> = Rc::from(found);
        let known = &mut self.strict_check.held_empties.members;
        known.insert((own, target), Rc::clone(&found));
        found
    }

    /// The parts of a value of the object type `object` that its type names, each with its type,
    /// and its declaration, where it has one: nothing of a type of the prelude's.
    fn parts_listed(&mut self, object: TypeId) -> Vec<(Part, TypeId, Node)> {
        if self.is_tuple_type(object) {
            let elements = self.get_type_arguments(object).to_vec();
            return (elements.into_iter().enumerate())
                .map(|(position, element)| (self.element_at(position), element, Node::NIL))
                .collect();
        }
        if self.is_array_type(object) {
            return vec![(Part::Element, self.element_type(object, None), Node::NIL)];
        }
        if self.is_prelude_type(object) {
            return Vec::new();
        }
        let properties = self.get_properties_of_type(object).to_vec();
        properties
            .into_iter()
            .map(|property| {
                let ty = self.get_type_of_symbol(property);
                let symbol = self.sym(property);
                let part = Part::Member(symbol.name.clone());
                (part, ty, symbol.value_declaration)
            })
            .collect()
    }

    /// Whether `member` is a field, a getter or a method of a class whose type TypeScript takes
    /// from a value.
    fn is_a_member_of_no_type(&self, member: Node) -> bool {
        let ast = self.ast;
        is_a_field_of_no_type(ast, member)
            || is_a_getter_of_no_type(ast, member)
            || member.is_some()
                && member.kind(ast) == SyntaxKind::MethodDeclaration
                && is_class_like(ast, member.parent(ast))
                && returns_as_written(ast, member)
    }

    /// Whether a member of the type `ty`, or what it returns, may be an empty array.
    fn may_give_an_empty_array(&mut self, ty: TypeId) -> bool {
        let given = self.result_of(ty).unwrap_or(ty);
        self.has_an_empty_array(given)
    }
}
