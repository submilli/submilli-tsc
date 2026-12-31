//! What an assignment gives on of the value of another assignment within it
//! (PRF-384, I-3511, D-1947): `const d = ({ n } = (s = { x: ["a"], n: 1 }))`.
//!
//! An assignment is of its value. So `d` holds the object that `s` does, and a
//! write through `s`, at the type of its place, is one that `d` sees at its own.
//! With no other assignment between them, the site of `d` relates the place of `s`
//! (`member_variance`, I-766). Here the value is that of the assignment between:
//! this module follows it from `s` out, through the literals it is written in
//! and the other assignments, to what holds it at the end
//! ([`Checker::part_that_goes_on`]), and asks whether one type serves both: of the
//! part that goes on, or of the elements or members of one that is copied there.
//!
//! What it does not own: what the targets of the patterns take, which their own
//! sites relate to the type of the place of `s` ([`super::pattern_values`]); an
//! assignment with no other around it, and the place that the assignments of a
//! chain without a pattern are given to (`relations`); and an empty array, which
//! is related where it is read ([`super::held_empties`]).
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

use super::held_empties::PastItsLevels;
use super::joint_types::Part;
use super::pattern_values::is_pattern;
use super::relations::Undecided;
use super::shared_parts::{Uses, Way, is_a_default, rests};
use crate::prelude::*;

/// How deep the empty arrays of a type are filled ([`Checker::with_empties_as`]).
const DEPTH: usize = 64;

/// Another holder of the value of an assignment, or of a part of it.
struct Holder {
    /// The part of the assignment's value that it holds, or that has all it holds.
    way: Vec<Part>,
    /// The type of its place; none where it holds the value at TypeScript's type for it.
    place: Option<TypeId>,
    /// Whether it holds a copy of that part, an array's or an object's: what they share are
    /// the elements or the members.
    is_copied: bool,
}

/// Where the value of an assignment is copied on its way to a holder.
#[derive(Clone, Copy, Default)]
struct Copied {
    /// Whether the value itself is, by a spread in the literals around it.
    within: bool,
    /// Whether the part is that the holder's place takes, by a spread or a method there.
    at_the_end: bool,
}

/// The methods of an array that give neither it nor a view of it: an element, a new array of
/// its elements, or what a callback makes of them. (The array that a callback is given besides
/// is not told of.)
const COPYING_METHODS: [&str; 25] = [
    "at",
    "concat",
    "every",
    "filter",
    "find",
    "findIndex",
    "findLast",
    "findLastIndex",
    "flat",
    "flatMap",
    "forEach",
    "includes",
    "indexOf",
    "join",
    "keys",
    "lastIndexOf",
    "map",
    "reduce",
    "reduceRight",
    "slice",
    "some",
    "toReversed",
    "toSorted",
    "toSpliced",
    "with",
];

impl Checker<'_> {
    /// Whether the type `target` of the place `place` of an assignment, whose value is of
    /// the type `source`, serves what holds that value past another assignment around it. Told
    /// where the files are checked.
    pub(super) fn serves_what_is_given_on(
        &mut self,
        (source, target): (TypeId, TypeId),
        place: Node,
    ) -> Result<bool, Undecided> {
        let ast = self.ast;
        let assignment = place.parent(ast);
        if assignment.is_nil()
            || !self.is_aliasing_assignment(assignment)
            || assignment.left(ast) != place
            || is_pattern(ast, place)
            || is_a_default(ast, assignment)
            || !self.is_of_anothers_value(assignment) && !self.is_within_anothers_value(assignment)
        {
            return Ok(true);
        }
        if !self.strict_check.deciding {
            return Err(Undecided);
        }
        if self.is_all_primitive(source) {
            return Ok(true);
        }
        let site = self.enter_no_site();
        // (Of a type of more levels, nothing is told.)
        let Ok(filled) = self.with_empties_as(source, target) else {
            self.leave_no_site(site);
            return Ok(true);
        };
        let own = filled.unwrap_or(source);
        let held = self.members_of_a_value(target, own);
        let serves = filled.is_none() && self.is_held_as(own, held)
            || self
                .holders_past_others(assignment)
                .iter()
                .all(|holder| self.serves_both((own, held), holder));
        self.leave_no_site(site);
        Ok(serves)
    }

    /// Whether the value of `assignment` is another assignment.
    fn is_of_anothers_value(&self, assignment: Node) -> bool {
        self.is_aliasing_assignment(skip_parentheses(self.ast, assignment.right(self.ast)))
    }

    /// Whether `assignment` is, by the syntax, a part of the value of another assignment.
    fn is_within_anothers_value(&self, assignment: Node) -> bool {
        let ast = self.ast;
        let mut at = assignment;
        loop {
            let parent = at.parent(ast);
            if parent.is_nil() {
                return false;
            }
            match parent.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::SatisfiesExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::ConditionalExpression
                | SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::ObjectLiteralExpression
                | SyntaxKind::PropertyAssignment
                | SyntaxKind::SpreadElement
                | SyntaxKind::SpreadAssignment => {}
                SyntaxKind::BinaryExpression => {
                    if self.is_aliasing_assignment(parent) && parent.right(ast) == at {
                        return !is_a_default(ast, parent);
                    }
                }
                _ => return false,
            }
            at = parent;
        }
    }

    /// What holds the value of `assignment` past the first other one that is of it, or of a
    /// value it is a part of.
    fn holders_past_others(&mut self, assignment: Node) -> Vec<Holder> {
        let ast = self.ast;
        let mut holders = Vec::new();
        // (The way to it within the value of `at`, from the inside out.)
        let mut inner: Way = Vec::new();
        let mut at = assignment;
        let mut is_past = self.is_of_anothers_value(assignment);
        let mut is_past_a_pattern = false;
        // (What `??=` gives may be what its place had, and what a conditional does the other
        // way out: it is of the type of both. An empty array in it is asked for where it is
        // read.)
        let is_a_choice = |around: Node| match around.kind(ast) {
            SyntaxKind::ConditionalExpression => true,
            SyntaxKind::BinaryExpression => !matches!(
                around.operator_token(ast).kind(ast),
                SyntaxKind::EqualsToken | SyntaxKind::CommaToken
            ),
            _ => false,
        };
        let mut is_past_a_choice = is_a_choice(assignment);
        let mut copied = Copied::default();
        loop {
            let parent = at.parent(ast);
            if parent.is_some() && self.is_aliasing_assignment(parent) && parent.right(ast) == at {
                let place = parent.left(ast);
                if is_pattern(ast, place) {
                    is_past_a_pattern = true;
                } else if is_past && (is_past_a_pattern || !inner.is_empty()) {
                    let place = self.get_contextual_type(at, ContextFlags::NONE);
                    self.add_holder((&[], &inner), Some(place), copied, &mut holders);
                }
                if is_a_default(ast, parent) {
                    return holders;
                }
                is_past = true;
                is_past_a_choice |= is_a_choice(parent);
                at = parent;
                continue;
            }
            copied.within |= inner.is_empty() && is_spread(ast, parent);
            is_past_a_choice |= parent.is_some() && is_a_choice(parent);
            match self.step_out(at, &mut inner) {
                Some(around) => at = around,
                None => break,
            }
        }
        if !is_past {
            return holders;
        }
        let choice = is_past_a_choice
            .then(|| self.type_of_value(at))
            .filter(|&choice| choice.is_some() && !self.has_an_empty_array(choice));
        let mut uses = Uses::default();
        if let Some((way, end)) = self.part_that_goes_on(at, &mut uses) {
            let place = self.type_of_its_place(end);
            let place = place.or_else(|| self.type_of_a_part(choice?, &way));
            // (The site of a place that takes a chain asks for each place in it.)
            if place.is_none() || is_past_a_pattern || !inner.is_empty() {
                let at_the_end = self.is_copied_there(end);
                let copied = Copied {
                    at_the_end,
                    ..copied
                };
                self.add_holder((&way, &inner), place, copied, &mut holders);
            }
        }
        // (What the names of a declaration's pattern hold is a part of what it takes.)
        let declared = uses
            .declared
            .and_then(|value| self.type_of_its_place(value));
        let copied = Copied {
            at_the_end: uses.has_a_rest,
            ..copied
        };
        for way in uses.by_names {
            let place = declared
                .or(choice)
                .and_then(|place| self.type_of_a_part(place, &way));
            if place.is_none() || is_past_a_pattern || !inner.is_empty() {
                self.add_holder((&way, &inner), place, copied, &mut holders);
            }
        }
        holders
    }

    /// Whether what takes `value` has a copy of it, or its elements, and not the value: a
    /// spread, or a method of an array that does not give the array back.
    fn is_copied_there(&mut self, value: Node) -> bool {
        let ast = self.ast;
        let mut at = value;
        let mut parent = at.parent(ast);
        while parent.is_some() && parent.kind(ast) == SyntaxKind::ParenthesizedExpression {
            at = parent;
            parent = at.parent(ast);
        }
        if parent.is_nil() || is_spread(ast, parent) {
            return parent.is_some();
        }
        let method = skip_parentheses(ast, value);
        if parent.kind(ast) != SyntaxKind::CallExpression
            || parent.expression(ast) != at
            || method.kind(ast) != SyntaxKind::PropertyAccessExpression
            || !COPYING_METHODS.contains(&ast.names.text(&method.name(ast).text_name(ast)))
        {
            return false;
        }
        let receiver = self.type_of_value(method.expression(ast));
        receiver.is_some() && (self.is_array_type(receiver) || self.is_tuple_type(receiver))
    }

    /// The type of the place that takes `value`, where it alone sees it.
    fn type_of_its_place(&mut self, value: Node) -> Option<TypeId> {
        self.is_of_its_places_type(value)
            .then(|| self.get_contextual_type(value, ContextFlags::NONE))
    }

    /// The type of the part `way` of a value of the type `ty`; none where that is not known.
    fn type_of_a_part(&mut self, ty: TypeId, way: &[Option<Part>]) -> Option<TypeId> {
        let way = way.iter().cloned().collect::<Option<Vec<Part>>>()?;
        self.type_of_the_part(ty, &way)
    }

    /// Adds what holds the part `used` of a value at the type `place` to `holders`, by what it
    /// has of the part of that value that `inner` leads to, from the inside out.
    fn add_holder(
        &mut self,
        (used, inner): (&[Option<Part>], &[Option<Part>]),
        place: Option<TypeId>,
        copied: Copied,
        holders: &mut Vec<Holder>,
    ) {
        // (A type parameter's place, or an automatic variable's, says nothing of the type.)
        let place = place.filter(|&place| {
            place.is_some()
                && !self
                    .ty(place)
                    .flags
                    .intersects(TypeFlags::ANY | TypeFlags::TYPE_VARIABLE)
        });
        if place.is_some_and(|place| self.ty(place).flags.intersects(TypeFlags::UNKNOWN)) {
            return;
        }
        let way: Way = inner.iter().rev().cloned().collect();
        let Some((left, beyond)) = rests(used, &way) else {
            return;
        };
        let known = |way: &[Option<Part>]| way.iter().cloned().collect::<Option<Vec<Part>>>();
        let (Some(left), Some(beyond)) = (known(left), known(beyond)) else {
            holders.push(Holder {
                way: Vec::new(),
                place: None,
                is_copied: false,
            });
            return;
        };
        let place = place.and_then(|place| {
            self.type_of_the_part(place, &beyond)
                .or_else(|| self.type_in_a_tuple(place, &beyond))
        });
        let is_copied = copied.within && left.is_empty() || copied.at_the_end && beyond.is_empty();
        holders.push(Holder {
            way: left,
            place,
            is_copied,
        });
    }

    /// The type of the part `way` of a value of the type `ty`, where the way goes by an element
    /// of a tuple at a position that a spread leaves untold: that of any of them.
    fn type_in_a_tuple(&mut self, ty: TypeId, way: &[Part]) -> Option<TypeId> {
        let at = way.iter().position(|part| *part == Part::Element)?;
        let (before, after) = way.split_at_checked(at)?;
        let tuple = self.type_of_the_part(ty, before)?;
        let tuple = self.objects_of(tuple).into_iter().next()?;
        if !self.is_tuple_type(tuple) {
            return None;
        }
        let element = self.element_type(tuple, None);
        self.type_of_the_part(element, after.get(1..)?)
    }

    /// Whether the place that takes `value` alone sees it, at the type it gives: a variable's, an
    /// assignment's, a parameter's or a written result's, and the literals within one.
    fn is_of_its_places_type(&mut self, value: Node) -> bool {
        let ast = self.ast;
        let mut at = value;
        loop {
            let parent = at.parent(ast);
            if parent.is_nil() {
                return false;
            }
            match parent.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::ConditionalExpression
                | SyntaxKind::PropertyAssignment
                | SyntaxKind::ObjectLiteralExpression
                | SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::SpreadElement
                | SyntaxKind::SpreadAssignment => {}
                SyntaxKind::BinaryExpression => {
                    match parent.operator_token(ast).kind(ast) {
                        SyntaxKind::CommaToken
                        | SyntaxKind::BarBarToken
                        | SyntaxKind::QuestionQuestionToken
                        | SyntaxKind::AmpersandAmpersandToken => {}
                        // (An assignment that is used is of its value's own type.)
                        _ => {
                            return self.is_aliasing_assignment(parent)
                                && !is_pattern(ast, parent.left(ast))
                                && self
                                    .part_that_goes_on(parent, &mut Uses::default())
                                    .is_none();
                        }
                    }
                }
                SyntaxKind::VariableDeclaration
                | SyntaxKind::Parameter
                | SyntaxKind::PropertyDeclaration => return parent.type_(ast).is_some(),
                SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                    return parent.expression(ast) != at;
                }
                SyntaxKind::ArrowFunction => return self.declares_its_result(parent),
                SyntaxKind::ReturnStatement => {
                    let function = get_containing_function(ast, parent);
                    return function.is_some() && self.declares_its_result(function);
                }
                _ => return false,
            }
            at = parent;
        }
    }

    /// Whether one type serves a place of the type `held` and `holder` of a value of the
    /// type `own`: that of the holder's place, or one that the rows relate both of.
    fn serves_both(&mut self, (own, held): (TypeId, TypeId), holder: &Holder) -> bool {
        let Some(part) = self.type_of_the_part(own, &holder.way) else {
            return false;
        };
        if !holder.is_copied {
            return self.serves_the_part((own, held), (&holder.way, part), holder.place);
        }
        self.parts_copied(part).into_iter().all(|step| {
            let steps = std::slice::from_ref(&step);
            let Some(part) = self.type_of_the_part(part, steps) else {
                return true;
            };
            let place = match holder.place {
                // (A place that does not list the member does not see it.)
                Some(place) => match self.type_of_the_part(place, steps) {
                    Some(place) => Some(place),
                    None => return true,
                },
                None => None,
            };
            let way: Vec<Part> = holder.way.iter().cloned().chain([step]).collect();
            self.serves_the_part((own, held), (&way, part), place)
        })
    }

    /// The parts that a copy of a value of the type `ty` shares with it.
    fn parts_copied(&mut self, ty: TypeId) -> Vec<Part> {
        let mut parts = Vec::new();
        for object in self.objects_of(ty) {
            if self.is_tuple_type(object) {
                let count = self.get_type_arguments(object).len();
                parts.extend((0..count).map(|position| self.element_at(position)));
            } else {
                parts.extend(self.parts_held(object));
            }
        }
        parts
    }

    /// Whether one type serves a place of the type `held` of a value of the type `own` and
    /// what holds the part `way` of it, of the type `part`, at the type `place`, or at
    /// TypeScript's where that is none.
    fn serves_the_part(
        &mut self,
        (own, held): (TypeId, TypeId),
        (way, part): (&[Part], TypeId),
        place: Option<TypeId>,
    ) -> bool {
        if self.is_all_primitive(part) {
            return true;
        }
        let place = place.map(|place| self.members_of_a_value(place, part));
        // (No one else holds what is around the part, whose slots the place alone writes.)
        let (own, held, way) = match self.type_of_the_part(held, way) {
            Some(held) => (part, self.members_of_a_value(held, part), &[][..]),
            None => (own, held, way),
        };
        if way.is_empty()
            && let Some(place) = place
            && (self.is_held_as(held, place) || self.is_held_as(place, held))
        {
            return true;
        }
        [own, held]
            .into_iter()
            .chain(self.types_for(own, &[held]))
            .any(|joint| {
                self.is_seen_as(joint, joint, held)
                    && self.type_of_the_part(joint, way).is_some_and(|joint| {
                        let joint = self.members_of_a_value(joint, part);
                        match place {
                            Some(place) => self.is_seen_as(joint, joint, place),
                            None => self.is_seen_as_its_own(joint, part),
                        }
                    })
            })
    }

    /// The type `own` with each empty array in it at the type that `held`, a type of the same
    /// value, has there: TypeScript's, `never[]`, says nothing of one, and what reads it is
    /// asked for. None where it has none; an error where it has more levels than are filled.
    pub(super) fn with_empties_as(
        &mut self,
        own: TypeId,
        held: TypeId,
    ) -> Result<Option<TypeId>, PastItsLevels> {
        self.with_empties_within(own, held, DEPTH)
    }

    /// See [`Checker::with_empties_as`]. (Each pair once: a type may be a part of many.)
    fn with_empties_within(
        &mut self,
        own: TypeId,
        held: TypeId,
        depth: usize,
    ) -> Result<Option<TypeId>, PastItsLevels> {
        let pair = (own, held);
        if let Some(&known) = self.strict_check.held_empties.filled.get(&pair) {
            return Ok(known);
        }
        let depth = depth.checked_sub(1).ok_or(PastItsLevels)?;
        let filled = self.fill_empties(own, held, depth)?;
        self.strict_check.held_empties.filled.insert(pair, filled);
        Ok(filled)
    }

    /// See [`Checker::with_empties_as`].
    fn fill_empties(
        &mut self,
        own: TypeId,
        held: TypeId,
        depth: usize,
    ) -> Result<Option<TypeId>, PastItsLevels> {
        if self.ty(own).flags.intersects(TypeFlags::UNION) {
            let mut is_changed = false;
            let mut members = Vec::new();
            for member in self.union_members(own) {
                let filled = self.with_empties_within(member, held, depth)?;
                is_changed |= filled.is_some();
                members.push(filled.unwrap_or(member));
            }
            return Ok(is_changed.then(|| self.get_union_type(&members)));
        }
        let held = self.members_of_a_value(held, own);
        let is_empty = self.is_empty_array_literal_type(own);
        if is_empty || self.is_array_type(own) {
            let Some(slot) = self.type_of_the_part(held, &[Part::Element]) else {
                return Ok(None);
            };
            let element = if is_empty {
                self.is_array_like_type(held).then_some(slot)
            } else {
                match self.type_of_the_part(own, &[Part::Element]) {
                    Some(element) => self.with_empties_within(element, slot, depth)?,
                    None => None,
                }
            };
            return Ok(element.map(|element| self.create_array_type(element)));
        }
        if self.is_tuple_type(own) {
            return self.with_elements_as(own, held, depth);
        }
        let is_a_literals = self
            .ty(own)
            .object_flags
            .intersects(ObjectFlags::OBJECT_LITERAL);
        if !is_a_literals || !self.get_index_infos_of_type(own).is_empty() {
            return Ok(None);
        }
        let mut is_changed = false;
        let mut properties = Vec::new();
        for property in self.get_properties_of_type(own).to_vec() {
            let name = self.sym(property).name.clone();
            let ty = self.get_type_of_symbol(property);
            let filled = match self.type_of_the_part(held, &[Part::Member(name.clone())]) {
                Some(slot) => self.with_empties_within(ty, slot, depth)?,
                None => None,
            };
            is_changed |= filled.is_some();
            properties.push((name, property, filled));
        }
        if !is_changed {
            return Ok(None);
        }
        let members = self.symbols.new_table();
        for (name, property, filled) in properties {
            let member = filled.map_or(property, |filled| {
                self.create_symbol_with_type(property, filled)
            });
            self.symbols.set(members, &name, member);
        }
        Ok(Some(self.new_anonymous_type(
            SymbolId::NIL,
            members,
            &[],
            &[],
            &[],
        )))
    }

    /// [`Checker::with_empties_as`] of the tuple `own`.
    fn with_elements_as(
        &mut self,
        own: TypeId,
        held: TypeId,
        depth: usize,
    ) -> Result<Option<TypeId>, PastItsLevels> {
        let mut is_changed = false;
        let mut elements = Vec::new();
        let types = self.get_type_arguments(own).to_vec();
        for (position, ty) in types.into_iter().enumerate() {
            let slot = self.element_type(held, Some(position));
            let filled = if slot.is_some() {
                self.with_empties_within(ty, slot, depth)?
            } else {
                None
            };
            is_changed |= filled.is_some();
            elements.push(filled.unwrap_or(ty));
        }
        let target = self.ty(own).target();
        Ok(is_changed.then(|| self.create_type_reference(target, &elements)))
    }
}

/// Whether `node` spreads a value into a literal.
fn is_spread(ast: &Ast, node: Node) -> bool {
    node.is_some()
        && matches!(
            node.kind(ast),
            SyntaxKind::SpreadElement | SyntaxKind::SpreadAssignment
        )
}
