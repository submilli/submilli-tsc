//! The parts of a value that the targets of an assignment's pattern, and the
//! variable of a `for…of`, take (I-2004, D-1342).
//!
//! `[x] = [(s = { v: "c" })]` assigns to `x` what `x = (s = { v: "c" })` does,
//! and `s` holds it too. The pin relates the type of the part to the target's
//! and tells nothing of where the part is written, so the target's site has no
//! value whose assignments it could ask for ([`Checker::value_hold`]). This
//! module finds the values that a target may take, by the pattern and by what
//! is written on the right: through nested patterns and their defaults, the
//! literals, the ways out of an expression and the spreads. Of each, it finds
//! the objects that another place holds, and the slot of the target's type
//! that each comes to; each is related there at its own type, as an assignment
//! of it is. The literals around it are the target's alone, and a primitive is
//! a copy.
//!
//! Where the pin's type of the part fails by a hook, each value that the target
//! may take is related to it as an assignment of that value is, whoever holds
//! it: a name that a test narrowed is then of the type it had before too (row
//! `narrowed-reference-own-type`, I-1831).
//!
//! A rest's target takes a new array or object, which its own type tells of:
//! what is found for it are the members, or the elements, that the place of an
//! assignment holds too, each related at that place's type (I-3506, D-1945). Where
//! the value goes through another pattern, that one's targets are those places.
//!
//! What it does not own: how a held value is related (`relations`,
//! `member_variance`).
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
use super::member_variance::ValueHold;
use super::relations::{Outcome, Undecided};
use super::written_values::{object_ways, past_transparent};
use crate::diagnostics::Message;
use crate::prelude::*;

/// Most values that one target is followed to, of those that something else may
/// hold: past these, it is told by the value that the pattern around it takes
/// apart.
const WAYS: usize = 256;

/// Most values that a step of a pattern is followed through, and that are opened
/// for the slots of one target: past these, a value is related as a whole.
const STEPS: usize = 4096;

/// A value that a pattern or a target may take.
#[derive(Clone, Debug)]
pub(super) struct Taken {
    pub(super) value: Node,
    /// How many of its first elements a rest's pattern leaves out.
    skipped: usize,
    /// The part of the value that it takes, where that is not written: none
    /// where it takes the value itself.
    pub(super) unwritten: Vec<Step>,
    /// Whether another assignment, found first, is of it too.
    is_beyond: bool,
}

impl Taken {
    fn whole(value: Node) -> Self {
        Taken {
            value,
            skipped: 0,
            unwritten: Vec::new(),
            is_beyond: false,
        }
    }

    /// How many of its first elements a rest leaves out, and the steps to what the rest is
    /// of; none where it is of no rest.
    pub(super) fn before_a_rest(&self) -> Option<(usize, &[Step])> {
        match self.unwritten.split_last() {
            Some((&Step::Rest(from), steps)) => Some((from.saturating_add(self.skipped), steps)),
            Some((Step::Others, steps)) => Some((self.skipped, steps)),
            None => Some((self.skipped, &[])),
            Some(_) => None,
        }
    }

    /// The part that `step` takes of it, not followed.
    fn part(mut self, step: &Step) -> Self {
        if self.skipped > 0 {
            self.unwritten.push(Step::Rest(self.skipped));
            self.skipped = 0;
        }
        self.unwritten.push(step.clone());
        self
    }
}

/// A value, or what is copied of one, on its way to a slot of a target's type.
struct Slotted {
    value: Node,
    given: Given,
    slot: TypeId,
    /// Whether the site has related the value at the type of another place, or is of a
    /// rest's: it then asks only that one type serves the two.
    is_beyond: bool,
}

/// What of a value a slot is given.
#[derive(Clone)]
enum Given {
    Itself,
    /// Each of its elements, by a spread.
    Elements,
    /// Its elements from this position on, by a rest.
    ElementsFrom(usize),
    /// Its members but those of these names, by a spread.
    MembersBut(Rc<FxHashSet<Name>>),
}

/// How many elements a spread gives: at least so many, and no more where that
/// is exact.
#[derive(Clone, Copy, Default, PartialEq)]
struct Length {
    least: usize,
    is_exact: bool,
}

impl Length {
    fn exactly(least: usize) -> Self {
        Length {
            least,
            is_exact: true,
        }
    }

    fn and(self, next: Self) -> Self {
        let least = self.least.checked_add(next.least);
        Length {
            least: least.unwrap_or(self.least),
            is_exact: self.is_exact && next.is_exact && least.is_some(),
        }
    }

    /// The length of either.
    fn or(self, other: Self) -> Self {
        Length {
            least: self.least.min(other.least),
            is_exact: self.is_exact && self == other,
        }
    }
}

/// How a pattern's part takes its value of the pattern's.
#[derive(Clone, Debug)]
pub(super) enum Step {
    /// The element at this position.
    Element(usize),
    /// Each element from this position on, as a new array.
    Rest(usize),
    /// The member of this name; none: of any.
    Member(Option<Name>),
    /// The members that no other part names, as a new object.
    Others,
    /// Each element, one after the other.
    Each,
}

/// A target or a pattern around it, from the target out.
pub(super) struct Level {
    node: Node,
    /// What it takes besides a part of the pattern around it: the value of its
    /// assignment, its default or its loop.
    pub(super) own: Option<Own>,
    /// The part of the pattern around it that it is.
    pub(super) part: Option<Node>,
}

#[derive(Clone, Copy)]
pub(super) enum Own {
    Value(Node),
    ElementsOf(Node),
}

/// Which values a target's are asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Wanted {
    /// Those that something else holds by an assignment written in the value.
    Assigned,
    /// Every one.
    All,
}

/// The members an object literal gives, each by its place in the literal.
#[derive(Default)]
struct Members {
    named: FxHashMap<Name, (usize, Node)>,
    /// The spreads, and the members of a key that is any of several.
    open: Vec<(usize, Node)>,
}

/// What the questions of a program found.
#[derive(Default)]
pub(super) struct PatternValues {
    /// By pattern, and whether the files are checked (a spread's type is asked
    /// for then alone), and by which are asked for: the values that it takes
    /// apart.
    taken: FxHashMap<(Node, bool, Wanted), Rc<[Taken]>>,
    /// By value of a spread, and the same: how many elements it gives.
    lengths: FxHashMap<(Node, bool), Length>,
    /// By element of an array pattern: its position.
    positions: FxHashMap<Node, usize>,
    /// By array literal: the position of its first spread, or its length.
    listed: FxHashMap<Node, usize>,
    /// By object literal of a value.
    members: FxHashMap<Node, Rc<Members>>,
}

impl Checker<'_> {
    /// After the site of an assignability to `target` held at `error_node`:
    /// where that is a target that takes a part of a value, the relation of each
    /// object of the part that another place holds to the slot of `target` that
    /// it comes to. The types of the parts are asked for where the files are
    /// checked: until then, a target with such a part is undecided.
    pub(super) fn strict_check_parts_taken(
        &mut self,
        target: TypeId,
        place: (Node, Option<&'static Message>),
        mut output: Option<&mut Vec<Diagnostic>>,
    ) -> Outcome {
        let (error_node, _) = place;
        let Some(parts) = self.values_taken(error_node, Wanted::Assigned) else {
            return Outcome::Held;
        };
        let is_a_rest = is_a_rest(self.ast, error_node);
        let mut pending = Vec::new();
        for part in parts.iter() {
            if self.value_hold(&[part.value]) == ValueHold::Here {
                continue;
            }
            if !self.strict_check.deciding {
                return Outcome::Undecided;
            }
            if is_a_rest {
                match self.strict_check_rest_taken(part, target, place, output.as_deref_mut()) {
                    Ok(slotted) => pending.extend(slotted),
                    Err(outcome) => return outcome,
                }
                continue;
            }
            if part.unwritten.is_empty() {
                pending.push(Slotted {
                    value: part.value,
                    given: Given::Itself,
                    slot: target,
                    is_beyond: part.is_beyond,
                });
                continue;
            }
            let ty = self.type_of_part(part);
            let pairs = if part.is_beyond {
                self.pairs_beyond(part, ty, target)
            } else {
                let assigned = self.part_assigned(part, ty, target);
                [(ty, target)].into_iter().chain(assigned).collect()
            };
            for pair in pairs {
                let outcome =
                    self.relate_held(part.value, pair, true, place, output.as_deref_mut());
                if outcome != Outcome::Held {
                    return outcome;
                }
            }
        }
        pending.reverse();
        let mut steps: usize = 0;
        while let Some(at) = pending.pop() {
            steps = steps.saturating_add(1);
            let value = past_transparent(self.ast, at.value);
            if at.slot.is_nil() || value.is_nil() || self.value_hold(&[value]) == ValueHold::Here {
                continue;
            }
            let at = Slotted { value, ..at };
            if steps <= STEPS && self.open_value(&at, &mut pending) {
                continue;
            }
            let outcome = self.relate_slotted(&at, place, output.as_deref_mut());
            if outcome != Outcome::Held {
                return outcome;
            }
            // (An assignment is of its value, whose parts others may hold.)
            if self.is_aliasing_assignment(value) {
                pending.push(Slotted {
                    value: value.right(self.ast),
                    is_beyond: true,
                    ..at
                });
            }
        }
        Outcome::Held
    }

    /// The relation to `target`, the type of a rest's target, of the members or the
    /// elements that the rest takes of `taken`, each at the type at which the place of the
    /// assignment that `taken` is a part of holds it. (The site relates the new value's own
    /// type.) What is written there is given back, to be opened.
    fn strict_check_rest_taken(
        &mut self,
        taken: &Taken,
        target: TypeId,
        place: (Node, Option<&'static Message>),
        mut output: Option<&mut Vec<Diagnostic>>,
    ) -> Result<Option<Slotted>, Outcome> {
        let (rest, _) = place;
        // (How many elements the rest leaves of the value itself; none of a part of it, whose
        // type leaves them out.)
        let from = match taken.unwritten.as_slice() {
            [] | [Step::Others] => Some(taken.skipped),
            &[Step::Rest(from)] => Some(from),
            _ => None,
        };
        let given = if rest.parent(self.ast).kind(self.ast) == SyntaxKind::SpreadAssignment {
            Given::MembersBut(Rc::new(self.names_beside(rest)))
        } else {
            Given::ElementsFrom(from.unwrap_or_default())
        };
        if from.is_some() {
            return Ok(Some(Slotted {
                value: taken.value,
                given,
                slot: target,
                is_beyond: true,
            }));
        }
        let Some(held) = self.place_of_part(taken) else {
            return Ok(None);
        };
        let own = self.type_of_part(taken);
        for (own, held, slot) in self.parts_given(&given, (own, held), target) {
            let Some(pair) = self.pair_apart(held, own, slot) else {
                continue;
            };
            let outcome = self.relate_held(taken.value, pair, true, place, output.as_deref_mut());
            if outcome != Outcome::Held {
                return Err(outcome);
            }
        }
        Ok(None)
    }

    /// The parts that `given` gives of a value of the type `own` that a place holds at the
    /// type `held`: each at both, with its slot of `target`.
    fn parts_given(
        &mut self,
        given: &Given,
        (own, held): (TypeId, TypeId),
        target: TypeId,
    ) -> Vec<(TypeId, TypeId, TypeId)> {
        if own.is_nil() || held.is_nil() {
            return Vec::new();
        }
        let mut found = Vec::new();
        match given {
            Given::Itself => found.push((own, held, target)),
            Given::MembersBut(but) => {
                for member in self.union_members(own) {
                    for property in self.get_properties_of_type(member).to_vec() {
                        let name = self.sym(property).name.clone();
                        if but.contains(&name) {
                            continue;
                        }
                        let own = self.get_type_of_symbol(property);
                        let held = self.member_type(held, &name);
                        found.push((own, held, self.member_type(target, &name)));
                    }
                }
            }
            Given::Elements | Given::ElementsFrom(_) => {
                let from = match given {
                    Given::ElementsFrom(from) => *from,
                    _ => 0,
                };
                let count = if self.is_tuple_type(own) {
                    self.get_type_arguments(own).len()
                } else {
                    0
                };
                // (Each of a tuple at its position, or any of an array.)
                let mut positions: Vec<Option<usize>> = (from..count).map(Some).collect();
                if positions.is_empty() && count == 0 {
                    positions.push(None);
                }
                for position in positions {
                    let own = self.element_type(own, position);
                    let held = self.element_type(held, position);
                    let slot = match given {
                        // (A spread's slot is that of each of its elements.)
                        Given::Elements => target,
                        _ => {
                            let position = position.and_then(|at| at.checked_sub(from));
                            self.element_type(target, position)
                        }
                    };
                    found.push((own, held, slot));
                }
            }
        }
        found
    }

    /// The pair to relate besides of `taken`, a part of the type `ty` of an
    /// assignment's value, which the assignment's place holds too: the part's type
    /// there and `target`, in the order that TypeScript relates them.
    fn part_assigned(
        &mut self,
        taken: &Taken,
        ty: TypeId,
        target: TypeId,
    ) -> Option<(TypeId, TypeId)> {
        let part = self.place_of_part(taken)?;
        self.pair_assigned(part, ty, target)
            .or_else(|| self.pair_apart(part, ty, target))
    }

    /// The type at which the place of an assignment holds `taken`, a part of its value; none
    /// where that is not known.
    fn place_of_part(&mut self, taken: &Taken) -> Option<TypeId> {
        let ValueHold::Assigned(place) = self.value_hold(&[taken.value]) else {
            return None;
        };
        let whole = self.type_of_value(taken.value);
        let place = self.members_of_a_value(place, whole);
        let place = self.part_of_type(place, &taken.unwritten);
        place.is_some().then_some(place)
    }

    /// The pairs to relate of `taken`, a part of the type `ty` of a value that the site has
    /// related at the type of another place, and the target's type `target`.
    fn pairs_beyond(&mut self, taken: &Taken, ty: TypeId, target: TypeId) -> Vec<(TypeId, TypeId)> {
        if self.is_a_patterns_value(taken.value) {
            let (way, is_whole) = self.way_unwritten(&taken.unwritten);
            if !is_whole {
                return Vec::new();
            }
            let mut held = self.places_of_the_targets(past_transparent(self.ast, taken.value));
            held = held
                .iter()
                .filter_map(|held| self.part_held(held, &way))
                .collect();
            return self.pairs_of_places(held, target);
        }
        let held = match self.value_hold(&[taken.value]) {
            ValueHold::Assigned(_) => match self.place_of_part(taken) {
                Some(held) => held,
                None => return Vec::new(),
            },
            _ => ty,
        };
        self.pair_beyond(held, ty, target).into_iter().collect()
    }

    /// Whether `value` is that of an assignment to a pattern: its targets hold the parts of
    /// it, and nothing holds the value.
    fn is_a_patterns_value(&self, value: Node) -> bool {
        let value = past_transparent(self.ast, value);
        self.is_aliasing_assignment(value) && is_pattern(self.ast, value.left(self.ast))
    }

    /// The pairs to relate, which fail, of a value at `slot` and of each place of `held`,
    /// which hold it or a part of it.
    fn pairs_of_places(&mut self, held: Vec<HeldPart>, slot: TypeId) -> Vec<(TypeId, TypeId)> {
        let mut pairs = Vec::new();
        for held in held {
            let way = held.way.into_iter().collect::<Option<Vec<Part>>>();
            if let Some(slot) = way.and_then(|way| self.type_of_the_part(slot, &way)) {
                pairs.extend(self.pair_apart(held.place, held.own, slot));
            }
        }
        pairs
    }

    /// The pair to relate of a value of the type `ty` that a place holds at the type `held`,
    /// that of the value where none is known, and the site at `slot`; none where one of the two
    /// serves.
    fn pair_beyond(&mut self, held: TypeId, ty: TypeId, slot: TypeId) -> Option<(TypeId, TypeId)> {
        // (A place that does not list a member, as one of `unknown`, does not see it.)
        if ty.is_nil() || slot.is_nil() || held.is_nil() {
            return None;
        }
        // (A place that says no more than the value's own type is that type's.)
        if held != ty {
            return self.pair_apart(held, ty, slot);
        }
        // (An empty array is asked for where it is read.)
        let filled = self.with_empties_as(ty, slot).ok()?;
        Some((filled.unwrap_or(ty), slot))
    }

    /// The pair to relate, which fails, of the types `held` and `target` at which two places
    /// hold a value of the type `ty`; none where one of the two serves both.
    pub(super) fn pair_apart(
        &mut self,
        held: TypeId,
        ty: TypeId,
        target: TypeId,
    ) -> Option<(TypeId, TypeId)> {
        if held.is_nil() || ty.is_nil() || target.is_nil() || self.is_all_primitive(ty) {
            return None;
        }
        let held = self.members_of_a_value(held, ty);
        let target = self.members_of_a_value(target, ty);
        if self.is_held_as(held, target) || self.is_held_as(target, held) {
            return None;
        }
        if let Some(pair) = self.pair_assigned(held, ty, target) {
            return Some(pair);
        }
        // (TypeScript relates an array that is only read to none that is written: the
        // value's own type then tells which of the two does not serve it.)
        let own = self.with_empties_as(ty, target).ok()?.unwrap_or(ty);
        [(own, held), (own, target), (ty, held), (ty, target)]
            .into_iter()
            .find(|&(own, view)| {
                self.is_type_assignable_to(own, view) && !self.is_held_as(own, view)
            })
    }

    /// The pair to relate of the types `held` and `target` at which two places hold a value of
    /// the type `ty`, in the order that TypeScript relates them; none of a primitive, and where
    /// it relates neither.
    pub(super) fn pair_assigned(
        &mut self,
        held: TypeId,
        ty: TypeId,
        target: TypeId,
    ) -> Option<(TypeId, TypeId)> {
        if held.is_nil() || ty.is_nil() || target.is_nil() || self.is_all_primitive(ty) {
            return None;
        }
        let held = self.members_of_a_value(held, ty);
        let target = self.members_of_a_value(target, ty);
        [(held, target), (target, held)]
            .into_iter()
            .find(|&(source, target)| self.is_type_assignable_to(source, target))
    }

    /// Where a hook made the relation of a part's type to `target`, that of the
    /// target `error_node`, fail: whether each value that it may take is
    /// assignable to `target`, as the value of an assignment of its own is; not
    /// known until the files are checked. One that another place holds too is at
    /// a type that serves all of them ([`super::shared_parts`]).
    pub(super) fn takes_each_value(
        &mut self,
        target: TypeId,
        error_node: Node,
    ) -> Result<bool, Undecided> {
        if !self.strict_check.deciding {
            return Err(Undecided);
        }
        let Some(parts) = self.parts_taken(error_node, Wanted::All) else {
            return Ok(false);
        };
        if parts.is_empty() {
            return Ok(false);
        }
        let has_default = has_default(self.ast, error_node);
        let mut steps: usize = 0;
        for part in parts.iter() {
            if part.skipped > 0 {
                return Ok(false);
            }
            if !part.unwritten.is_empty() {
                if !self.takes_the_part(target, error_node, part)? {
                    return Ok(false);
                }
                continue;
            }
            let mut pending = vec![part.value];
            while let Some(value) = pending.pop() {
                steps = steps.saturating_add(1);
                // (Each way out of it alone, as the target takes its default,
                // whose own site relates it, for an `undefined`.)
                if has_default && steps <= STEPS {
                    let value = past_transparent(self.ast, value);
                    if value.is_some() && object_ways(self.ast, value, &mut pending) {
                        continue;
                    }
                }
                let mut ty = self.type_of_value(value);
                if ty.is_nil() {
                    return Ok(false);
                }
                if has_default {
                    ty = self.get_type_with_facts(ty, TypeFacts::NE_UNDEFINED);
                    if self.ty(ty).flags.intersects(TypeFlags::NEVER) {
                        continue;
                    }
                }
                if !self.is_type_assignable_to(ty, target) {
                    return Ok(false);
                }
                let Some(place) = self.place_of_all((ty, target), error_node, (value, &[]))? else {
                    return Ok(false);
                };
                if place == ty {
                    continue;
                }
                let hold = self.value_hold(&[value]);
                let mut errors = Vec::new();
                let outcome = self.strict_check_part_taken(
                    (ty, place),
                    (error_node, None),
                    Some(&mut errors),
                    (value, hold),
                );
                match outcome {
                    Outcome::Held => {}
                    Outcome::Reported => return Ok(false),
                    Outcome::Undecided => return Err(Undecided),
                }
            }
        }
        Ok(true)
    }

    /// [`Checker::takes_each_value`] of `taken`, a part that is not written: by the
    /// type of it that the value makes, where nothing else holds it
    /// (`({ x: a } = make())`). It is a member, or one of what a loop goes over: of an
    /// array that is made, one element may be another too (`new Array(2).fill({ v: "a" })`),
    /// which matters where two targets take them.
    fn takes_the_part(
        &mut self,
        target: TypeId,
        error_node: Node,
        taken: &Taken,
    ) -> Result<bool, Undecided> {
        let is_alone = taken
            .unwritten
            .iter()
            .enumerate()
            .all(|(at, step)| match step {
                Step::Member(name) => name.is_some(),
                Step::Each => at == 0 && is_looped_over(self.ast, taken.value),
                Step::Element(_) | Step::Rest(_) | Step::Others => false,
            });
        if !is_alone || self.value_hold(&[taken.value]) != ValueHold::Here {
            return Ok(false);
        }
        let facts = if has_default(self.ast, error_node) {
            TypeFacts::NE_UNDEFINED
        } else {
            TypeFacts::ALL
        };
        let ty = self.type_of_part(taken);
        if ty.is_nil() {
            return Ok(false);
        }
        let ty = self.get_type_with_facts(ty, facts);
        // (The value gives none: a default on the way does, whose own site relates it.)
        if self.ty(ty).flags.intersects(TypeFlags::NEVER) {
            return Ok(true);
        }
        if !self.is_type_assignable_to(ty, target) {
            return Ok(false);
        }
        let of = (taken.value, taken.unwritten.as_slice());
        let Some(place) = self.place_of_all((ty, target), error_node, of)? else {
            return Ok(false);
        };
        if place == ty {
            return Ok(true);
        }
        let made = self.literal_as_named(taken.value);
        let site = self.enter_no_site();
        let related = made.into_iter().any(|whole| {
            let part = self.part_of_type(whole, &taken.unwritten);
            part.is_some() && {
                let part = self.get_type_with_facts(part, facts);
                self.is_strictly_related(part, place)
            }
        });
        self.leave_no_site(site);
        Ok(related)
    }

    /// Whether `value` is none of those that `wanted` asks for.
    fn is_unwanted(&mut self, value: Node, wanted: Wanted) -> bool {
        wanted == Wanted::Assigned && self.value_hold(&[value]) == ValueHold::Here
    }

    /// Adds what the value of `at` is made of, each with its slot, to
    /// `pending`: the ways out of it and the parts of a literal. Whether it is
    /// one of these; not a literal whose slot may be any of several types.
    fn open_value(&mut self, at: &Slotted, pending: &mut Vec<Slotted>) -> bool {
        let ast = self.ast;
        let value = at.value;
        let mut ways = Vec::new();
        if object_ways(ast, value, &mut ways) {
            pending.extend(ways.into_iter().map(|value| Slotted {
                is_beyond: at.is_beyond,
                value,
                given: at.given.clone(),
                slot: at.slot,
            }));
            return true;
        }
        match value.kind(ast) {
            SyntaxKind::ArrayLiteralExpression => {
                let elements = value.elements(ast);
                let slot = match at.given {
                    Given::Itself => match self.slot_of_literal(at.slot, value) {
                        Some(slot) => slot,
                        None => return false,
                    },
                    Given::Elements | Given::ElementsFrom(_) => at.slot,
                    Given::MembersBut(_) => return true,
                };
                let from = match at.given {
                    Given::ElementsFrom(from) => from,
                    _ => 0,
                };
                let mut next = Some(0_usize);
                for element in elements.iter() {
                    let position = next;
                    let given = if element.kind(ast) == SyntaxKind::SpreadElement {
                        self.length_given(past_transparent(ast, element.expression(ast)))
                    } else {
                        Length::exactly(1)
                    };
                    next = next
                        .filter(|_| given.is_exact)
                        .and_then(|at| at.checked_add(given.least));
                    if self.value_hold(&[element]) == ValueHold::Here
                        || position.is_some_and(|position| position < from)
                    {
                        continue;
                    }
                    let slot = match at.given {
                        Given::ElementsFrom(_) => {
                            let position = position.and_then(|at| at.checked_sub(from));
                            self.element_type(slot, position)
                        }
                        Given::Itself if element.kind(ast) == SyntaxKind::SpreadElement => {
                            self.element_type(slot, None)
                        }
                        Given::Itself => self.element_type(slot, position),
                        _ => slot,
                    };
                    let (value, given) = if element.kind(ast) == SyntaxKind::SpreadElement {
                        (element.expression(ast), Given::Elements)
                    } else {
                        (element, Given::Itself)
                    };
                    pending.push(Slotted {
                        value,
                        given,
                        slot,
                        is_beyond: at.is_beyond,
                    });
                }
                true
            }
            SyntaxKind::ObjectLiteralExpression => {
                let mut written = match &at.given {
                    Given::Itself => FxHashSet::default(),
                    Given::MembersBut(names) => FxHashSet::clone(names),
                    Given::Elements | Given::ElementsFrom(_) => return true,
                };
                let Some(slot) = self.slot_of_literal(at.slot, value) else {
                    return false;
                };
                let first = pending.len();
                // (The last one of a name is the member's value.)
                for property in value.properties(ast).iter().rev() {
                    if property.kind(ast) == SyntaxKind::SpreadAssignment {
                        let value = property.expression(ast);
                        if self.value_hold(&[value]) != ValueHold::Here {
                            pending.push(Slotted {
                                value,
                                given: Given::MembersBut(Rc::new(written.clone())),
                                slot,
                                is_beyond: at.is_beyond,
                            });
                        }
                        continue;
                    }
                    let Some(name) = self.name_it_writes(property) else {
                        // (Any member's, as the relation of the literal has it.)
                        pending.truncate(first);
                        return false;
                    };
                    if !written.insert(name.clone()) {
                        continue;
                    }
                    if let Some(value) = value_written(ast, property) {
                        let slot = self.member_type(slot, &name);
                        pending.push(Slotted {
                            value,
                            given: Given::Itself,
                            slot,
                            is_beyond: at.is_beyond,
                        });
                    }
                }
                true
            }
            _ => false,
        }
    }

    /// The relation of what `at` gives, of a value that another place holds, at
    /// its slot.
    fn relate_slotted(
        &mut self,
        at: &Slotted,
        place: (Node, Option<&'static Message>),
        mut output: Option<&mut Vec<Diagnostic>>,
    ) -> Outcome {
        let ty = self.type_of_value(at.value);
        if matches!(at.given, Given::Itself) && !at.is_beyond {
            return self.relate_held(at.value, (ty, at.slot), false, place, output);
        }
        if at.is_beyond && self.is_a_patterns_value(at.value) {
            let held = self.places_of_the_targets(past_transparent(self.ast, at.value));
            let held = self.held_as_given(held, &at.given);
            for pair in self.pairs_of_places(held, at.slot) {
                let outcome = self.relate_held(at.value, pair, true, place, output.as_deref_mut());
                if outcome != Outcome::Held {
                    return outcome;
                }
            }
            return Outcome::Held;
        }
        // (At its own type, and at that of the assignment's place.)
        let assigned = match self.value_hold(&[at.value]) {
            ValueHold::Assigned(assigned) => self.members_of_a_value(assigned, ty),
            _ => ty,
        };
        for (own, held, slot) in self.parts_given(&at.given, (ty, assigned), at.slot) {
            // (What a literal spreads is related at its own type too.)
            let pairs = if at.is_beyond {
                [self.pair_beyond(held, own, slot), None]
            } else {
                let assigned = (held != own).then(|| self.pair_assigned(held, own, slot));
                [Some((own, slot)), assigned.flatten()]
            };
            for pair in pairs.into_iter().flatten() {
                let outcome = self.relate_held(at.value, pair, true, place, output.as_deref_mut());
                if outcome != Outcome::Held {
                    return outcome;
                }
            }
        }
        Outcome::Held
    }

    /// What `given` gives of a value whose parts are held as `held` says, by the way within
    /// what a slot takes.
    fn held_as_given(&mut self, held: Vec<HeldPart>, given: &Given) -> Vec<HeldPart> {
        let mut found = Vec::new();
        for mut held in held {
            match given {
                Given::Itself => found.push(held),
                Given::MembersBut(but) => found.extend(self.members_held(held, but)),
                Given::ElementsFrom(from) => found.extend(self.elements_held(held, *from)),
                // (The slot is that of each element.)
                Given::Elements => {
                    if !held.way.is_empty() {
                        held.way = held.way.into_iter().skip(1).collect();
                        found.push(held);
                    }
                }
            }
        }
        found
    }

    /// The relation of a value of `ty`, `value` or a `part` of it, that another
    /// place holds, to the slot `slot`. None is asked of a primitive, a copy.
    fn relate_held(
        &mut self,
        value: Node,
        (ty, slot): (TypeId, TypeId),
        part: bool,
        place: (Node, Option<&'static Message>),
        output: Option<&mut Vec<Diagnostic>>,
    ) -> Outcome {
        if ty.is_nil() || slot.is_nil() || self.is_all_primitive(ty) {
            return Outcome::Held;
        }
        let hold = if part {
            ValueHold::Aliased
        } else {
            self.value_hold(&[value])
        };
        self.strict_check_part_taken((ty, slot), place, output, (value, hold))
    }

    /// The type of the part that `taken` is of its value; nil where the value
    /// has none.
    pub(super) fn type_of_part(&mut self, taken: &Taken) -> TypeId {
        let ty = self.type_of_value(taken.value);
        self.part_of_type(ty, &taken.unwritten)
    }

    /// The type of the part that `steps` lead to of a value of the type `whole`; nil
    /// where it has none, `never` where the steps end at an `undefined` or a `null`, for
    /// which a pattern takes its default or throws.
    pub(super) fn part_of_type(&mut self, whole: TypeId, steps: &[Step]) -> TypeId {
        let mut ty = whole;
        for step in steps {
            if ty.is_nil() {
                break;
            }
            ty = self.get_type_with_facts(ty, TypeFacts::NE_UNDEFINED_OR_NULL);
            if self.ty(ty).flags.intersects(TypeFlags::NEVER) {
                break;
            }
            ty = match step {
                Step::Element(position) => self.element_type(ty, Some(*position)),
                Step::Each => self.element_type(ty, None),
                Step::Rest(position) if self.is_tuple_type(ty) => match i32::try_from(*position) {
                    Ok(position) => self.slice_tuple_type(ty, position, 0),
                    Err(_) => ty,
                },
                Step::Member(Some(name)) => self.member_type(ty, name),
                Step::Member(None) => self.get_index_type_of_type(ty, self.string_type),
                Step::Rest(_) | Step::Others => ty,
            };
        }
        ty
    }

    /// The one type of the slot's that the literal `value` is of; none where it
    /// may be of several.
    fn slot_of_literal(&mut self, slot: TypeId, value: Node) -> Option<TypeId> {
        let ty = self.type_of_value(value);
        let slot = self.members_of_a_value(slot, ty);
        (!self.ty(slot).flags.intersects(TypeFlags::UNION)).then_some(slot)
    }

    /// The type of the element of `ty` at `position`, or of any; nil where it
    /// has none.
    pub(super) fn element_type(&mut self, ty: TypeId, position: Option<usize>) -> TypeId {
        let index = match position.map(u32::try_from) {
            Some(Ok(position)) => {
                self.get_number_literal_type(crate::jsnum::Number::new(f64::from(position)))
            }
            _ => self.number_type,
        };
        if self.is_array_like_type(ty) {
            return self.get_indexed_access_type_or_undefined(
                ty,
                index,
                AccessFlags::NONE,
                Node::NIL,
                None,
            );
        }
        let sent = self.undefined_type;
        self.get_iterated_type_or_element_type(
            IterationUse::DESTRUCTURING,
            ty,
            sent,
            Node::NIL,
            false,
        )
    }

    /// The type of the member `name` of `ty`, or of its index signature; nil
    /// where it has none.
    fn member_type(&mut self, ty: TypeId, name: &Name) -> TypeId {
        self.get_type_of_property_or_index_signature_of_type(ty, name)
    }

    /// The types of the part that `target`, one of an assignment's pattern or a loop's, takes
    /// of each value on its way that tells its operands apart
    /// ([`Checker::type_of_operands_apart`]): TypeScript's type of the part may be that of a
    /// literal beside a value that another place holds (I-3507, D-1946). None of a rest, a
    /// new value of which TypeScript marks nothing a literal's. Each with the value it is of.
    pub(super) fn parts_apart_taken(
        &mut self,
        target: Node,
    ) -> Result<Vec<(Node, TypeId)>, Undecided> {
        let ast = self.ast;
        let mut found = Vec::new();
        if is_a_rest(ast, target) {
            return Ok(found);
        }
        let facts = if has_default(ast, target) {
            TypeFacts::NE_UNDEFINED
        } else {
            TypeFacts::ALL
        };
        // (From the inside out.)
        let mut steps: Vec<Step> = Vec::new();
        let mut node = target;
        while let Some(level) = level_of(ast, node) {
            let own = match level.own {
                Some(Own::Value(value)) => Some((value, None)),
                Some(Own::ElementsOf(value)) => Some((value, Some(Step::Each))),
                None => None,
            };
            if let Some((value, each)) = own
                && self.type_of_operands_apart(value)?.is_some()
            {
                let way: Vec<Step> = each
                    .into_iter()
                    .chain(steps.iter().rev().cloned())
                    .collect();
                // (Into the literals: one within a member is of that member's value alone.)
                let mut taken = vec![Taken::whole(value)];
                for step in &way {
                    taken = self.follow(step, &taken, Wanted::All);
                }
                for Taken {
                    value, unwritten, ..
                } in taken
                {
                    for (value, apart) in self.operands_apart(value)? {
                        let part = self.part_of_type(apart, &unwritten);
                        if part.is_some() {
                            found.push((value, self.get_type_with_facts(part, facts)));
                        }
                    }
                }
            }
            let Some(part) = level.part else { break };
            steps.push(self.step_to(part));
            node = part.parent(ast);
        }
        Ok(found)
    }

    /// The type of `value` that tells its operands apart, the pin's where that does.
    fn type_told_apart(&mut self, value: Node) -> Result<TypeId, Undecided> {
        Ok(match self.type_of_operands_apart(value)? {
            Some(apart) => apart,
            None => self.type_of_value(value),
        })
    }

    /// The ways out of `value`, each with its type told apart: who holds the one says nothing
    /// of the other. `value` itself where they are more than [`WAYS`].
    fn operands_apart(&mut self, value: Node) -> Result<Vec<(Node, TypeId)>, Undecided> {
        let ast = self.ast;
        let mut found = Vec::new();
        let mut pending = vec![value];
        while let Some(at) = pending.pop() {
            let at = past_transparent(ast, at);
            if at.is_nil() || object_ways(ast, at, &mut pending) {
                continue;
            }
            if found.len() >= WAYS {
                return Ok(vec![(value, self.type_told_apart(value)?)]);
            }
            found.push((at, self.type_told_apart(at)?));
        }
        Ok(found)
    }

    /// [`Checker::values_taken`], none where `target` takes what no other place
    /// holds, a rest.
    fn parts_taken(&mut self, target: Node, wanted: Wanted) -> Option<Rc<[Taken]>> {
        if is_a_rest(self.ast, target) {
            return None;
        }
        self.values_taken(target, wanted)
    }

    /// The values that `target` may take, where it is one of an assignment's
    /// pattern, or a `for…of`'s variable, of those that `wanted` asks for; none
    /// where it is neither. A rest's are those whose parts it takes.
    pub(super) fn values_taken(&mut self, target: Node, wanted: Wanted) -> Option<Rc<[Taken]>> {
        let ast = self.ast;
        let deciding = self.strict_check.deciding;
        let mut levels = Vec::new();
        let mut taken: Rc<[Taken]> = Rc::from([]);
        let mut known = false;
        let mut node = target;
        while let Some(level) = level_of(ast, node) {
            let part = level.part;
            levels.push(level);
            let Some(part) = part else { break };
            node = part.parent(ast);
            if let Some(found) = self
                .strict_check
                .pattern_values
                .taken
                .get(&(node, deciding, wanted))
            {
                taken = Rc::clone(found);
                known = true;
                break;
            }
        }
        if !known {
            // (Past the outermost value, the literal is one, no pattern.)
            let outermost = levels.iter().rposition(|level| level.own.is_some())?;
            levels.truncate(outermost.saturating_add(1));
            if let Some(level) = levels.last_mut() {
                level.part = None;
            }
        }
        for level in levels.iter().rev() {
            let mut values = match level.part {
                Some(part) => {
                    let step = self.step_to(part);
                    self.follow(&step, &taken, wanted)
                }
                None => Vec::new(),
            };
            match level.own {
                Some(Own::Value(value)) => values.push(Taken::whole(value)),
                Some(Own::ElementsOf(value)) => {
                    values.extend(self.follow(&Step::Each, &[Taken::whole(value)], wanted));
                }
                None => {}
            }
            taken = Rc::from(values);
            if level.node != target {
                self.strict_check
                    .pattern_values
                    .taken
                    .insert((level.node, deciding, wanted), Rc::clone(&taken));
            }
        }
        Some(taken)
    }

    /// How `part`, an element or a property of a pattern, takes its value.
    fn step_to(&mut self, part: Node) -> Step {
        let ast = self.ast;
        match part.kind(ast) {
            SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment => {
                Step::Member(self.name_it_writes(part))
            }
            SyntaxKind::SpreadAssignment => Step::Others,
            SyntaxKind::SpreadElement => Step::Rest(self.position_of(part)),
            _ => Step::Element(self.position_of(part)),
        }
    }

    /// The position of `element` in its array pattern.
    pub(super) fn position_of(&mut self, element: Node) -> usize {
        if let Some(&position) = self.strict_check.pattern_values.positions.get(&element) {
            return position;
        }
        let elements = element.parent(self.ast).elements(self.ast);
        let mut found = 0;
        for (position, node) in elements.iter().enumerate() {
            self.strict_check
                .pattern_values
                .positions
                .insert(node, position);
            if node == element {
                found = position;
            }
        }
        found
    }

    /// The values that `step` takes of each of `taken`, of those that `wanted`
    /// asks for; where they are more than [`WAYS`], or asked of more than
    /// [`STEPS`], the parts of `taken` themselves, not followed.
    fn follow(&mut self, step: &Step, taken: &[Taken], wanted: Wanted) -> Vec<Taken> {
        let ast = self.ast;
        let mut found = Found {
            values: Vec::new(),
            steps: 0,
            wanted,
        };
        let mut pending: Vec<(Taken, Step)> = taken
            .iter()
            .map(|from| (from.clone(), step.clone()))
            .collect();
        while let Some((from, step)) = pending.pop() {
            found.steps = found.steps.saturating_add(1);
            if found.is_past_the_bounds() {
                break;
            }
            let value = past_transparent(ast, from.value);
            if value.is_nil() || self.is_unwanted(value, wanted) {
                continue;
            }
            if !from.unwritten.is_empty() {
                found.values.push(from.part(&step));
                continue;
            }
            let mut ways = Vec::new();
            if object_ways(ast, value, &mut ways) {
                pending.extend(ways.into_iter().map(|value| {
                    let from = Taken {
                        value,
                        ..from.clone()
                    };
                    (from, step.clone())
                }));
                continue;
            }
            // (Another assignment within its value holds a part of it too.)
            if wanted == Wanted::Assigned && self.is_aliasing_assignment(value) {
                let value = value.right(ast);
                pending.push((
                    Taken {
                        value,
                        is_beyond: true,
                        ..from.clone()
                    },
                    step.clone(),
                ));
            }
            let is_beyond = from.is_beyond;
            let first = (found.values.len(), pending.len());
            match value.kind(ast) {
                SyntaxKind::ArrayLiteralExpression => {
                    self.follow_elements((value, from.skipped), &step, &mut found, &mut pending);
                }
                SyntaxKind::ObjectLiteralExpression => {
                    self.follow_members(value, &step, &mut found, &mut pending);
                }
                _ => found.values.push(Taken { value, ..from }.part(&step)),
            }
            if is_beyond {
                let values = found.values.iter_mut().skip(first.0);
                let further = pending.iter_mut().skip(first.1).map(|(from, _)| from);
                for part in values.chain(further) {
                    part.is_beyond = true;
                }
            }
        }
        if found.is_past_the_bounds() {
            return taken.iter().map(|from| from.clone().part(step)).collect();
        }
        found.values
    }

    /// [`Checker::follow`] of the array literal `literal` past its first
    /// `skipped` elements: what `step` finds, and what is to be followed
    /// further.
    fn follow_elements(
        &mut self,
        (literal, skipped): (Node, usize),
        step: &Step,
        found: &mut Found,
        pending: &mut Vec<(Taken, Step)>,
    ) {
        let ast = self.ast;
        let elements = literal.elements(ast);
        let step = match step {
            Step::Member(Some(name)) => match index_named(ast.names.text(name)) {
                Some(position) => &Step::Element(position),
                // (Its length, or a method.)
                None => return,
            },
            step => step,
        };
        let (first, mut wanted) = match *step {
            Step::Element(position) => {
                let position = position.saturating_add(skipped);
                let listed = self.listed_elements(literal);
                if position < listed {
                    found.values.push(Taken::whole(elements.get(position)));
                    return;
                }
                // (One of those that a spread gives or moves.)
                (listed, position.checked_sub(listed))
            }
            Step::Rest(position) => {
                found.values.push(Taken {
                    skipped: position.saturating_add(skipped),
                    ..Taken::whole(literal)
                });
                return;
            }
            Step::Member(_) | Step::Each => (0, None),
            Step::Others => return,
        };
        for position in first..elements.len() {
            found.steps = found.steps.saturating_add(1);
            if found.is_past_the_bounds() {
                return;
            }
            let element = elements.get(position);
            let spread = (element.kind(ast) == SyntaxKind::SpreadElement)
                .then(|| past_transparent(ast, element.expression(ast)));
            // (The position is known up to a spread of a value whose length is
            // not.)
            if let Some(left) = wanted {
                let length = match spread {
                    None => Length::exactly(1),
                    Some(value) => self.length_given(value),
                };
                if left < length.least {
                    match spread {
                        Some(value) => pending.push((Taken::whole(value), Step::Element(left))),
                        None => found.values.push(Taken::whole(element)),
                    }
                    return;
                }
                wanted = left.checked_sub(length.least).filter(|_| length.is_exact);
                if wanted.is_some() {
                    continue;
                }
            }
            match spread {
                Some(value) => pending.push((Taken::whole(value), Step::Each)),
                None if self.is_unwanted(element, found.wanted) => {}
                None => found.values.push(Taken::whole(element)),
            }
        }
    }

    /// How many elements a spread of `value` gives, by what is written, and by the
    /// tuple type of what is not, which is asked for where the files are checked.
    fn length_given(&mut self, value: Node) -> Length {
        let ast = self.ast;
        let deciding = self.strict_check.deciding;
        let mut pending = vec![value];
        while let Some(&node) = pending.last() {
            if self
                .strict_check
                .pattern_values
                .lengths
                .contains_key(&(node, deciding))
            {
                pending.pop();
                continue;
            }
            let mut parts = Vec::new();
            let is_literal = node.kind(ast) == SyntaxKind::ArrayLiteralExpression;
            let mut own = Length::default();
            if is_literal {
                let elements = node.elements(ast);
                parts.extend(
                    elements
                        .iter()
                        .filter(|element| element.kind(ast) == SyntaxKind::SpreadElement)
                        .map(|element| element.expression(ast)),
                );
                own = Length::exactly(elements.len().saturating_sub(parts.len()));
            } else if !object_ways(ast, node, &mut parts) && deciding {
                own = self.length_of_tuples(node);
            }
            // (An empty string on the left of an `&&` gives no element.)
            if node.kind(ast) == SyntaxKind::BinaryExpression
                && node.operator_token(ast).kind(ast) == SyntaxKind::AmpersandAmpersandToken
            {
                parts.push(node.left(ast));
            }
            for part in &mut parts {
                *part = past_transparent(ast, *part);
            }
            let lengths = &self.strict_check.pattern_values.lengths;
            let asked = pending.len();
            pending.extend(
                parts
                    .iter()
                    .copied()
                    .filter(|&part| !lengths.contains_key(&(part, deciding))),
            );
            if pending.len() > asked {
                continue;
            }
            let given = parts
                .iter()
                .map(|&part| lengths.get(&(part, deciding)).copied().unwrap_or_default());
            let length = if is_literal {
                given.fold(own, Length::and)
            } else {
                given.reduce(Length::or).unwrap_or(own)
            };
            self.strict_check
                .pattern_values
                .lengths
                .insert((node, deciding), length);
            pending.pop();
        }
        let lengths = &self.strict_check.pattern_values.lengths;
        lengths.get(&(value, deciding)).copied().unwrap_or_default()
    }

    /// The length of the tuple type of `value`, or of each of a union that may be
    /// spread.
    fn length_of_tuples(&mut self, value: Node) -> Length {
        let ty = self.type_of_value(value);
        if ty.is_nil() {
            return Length::default();
        }
        let mut length: Option<Length> = None;
        for member in self.union_members(ty) {
            // (A spread of `null` or `undefined` throws.)
            if self.ty(member).flags.intersects(TypeFlags::NULLABLE) {
                continue;
            }
            if !self.is_tuple_type(member) {
                return Length::default();
            }
            let tuple = self.target_tuple_type(member);
            // (What a variable element gives may be none.)
            let least = tuple.min_length.min(tuple.fixed_length);
            let own = Length {
                least: usize::try_from(least).unwrap_or_default(),
                is_exact: !tuple.combined_flags.intersects(ElementFlags::VARIABLE)
                    && tuple.min_length == tuple.fixed_length,
            };
            length = Some(length.map_or(own, |length| length.or(own)));
        }
        length.unwrap_or_default()
    }

    /// The position of the first spread of the array literal `literal`, or its
    /// length.
    pub(super) fn listed_elements(&mut self, literal: Node) -> usize {
        if let Some(&listed) = self.strict_check.pattern_values.listed.get(&literal) {
            return listed;
        }
        let elements = literal.elements(self.ast);
        let listed = elements
            .iter()
            .position(|element| element.kind(self.ast) == SyntaxKind::SpreadElement)
            .unwrap_or(elements.len());
        self.strict_check
            .pattern_values
            .listed
            .insert(literal, listed);
        listed
    }

    /// [`Checker::follow_elements`] of an object literal.
    fn follow_members(
        &mut self,
        literal: Node,
        step: &Step,
        found: &mut Found,
        pending: &mut Vec<(Taken, Step)>,
    ) {
        let ast = self.ast;
        let name = match step {
            Step::Member(name) => name,
            Step::Others => {
                found.values.push(Taken::whole(literal));
                return;
            }
            // (No array.)
            Step::Element(_) | Step::Rest(_) | Step::Each => return,
        };
        let members = self.members_written(literal);
        let own = name.as_ref().and_then(|name| members.named.get(name));
        let given: Vec<Node> = if name.is_some() {
            let after =
                members.open.iter().rev().take_while(|&&(position, _)| {
                    own.is_none_or(|&(written, _)| written < position)
                });
            own.into_iter()
                .chain(after)
                .map(|&(_, property)| property)
                .take(STEPS)
                .collect()
        } else {
            literal.properties(ast).iter().collect()
        };
        for property in given {
            found.steps = found.steps.saturating_add(1);
            if found.is_past_the_bounds() {
                return;
            }
            if property.kind(ast) == SyntaxKind::SpreadAssignment {
                let value = property.expression(ast);
                pending.push((Taken::whole(value), step.clone()));
                continue;
            }
            match value_written(ast, property) {
                Some(value) if !self.is_unwanted(value, found.wanted) => {
                    found.values.push(Taken::whole(value));
                }
                // (What a method or an accessor gives is not written.)
                None if found.wanted == Wanted::All => {
                    found.values.push(Taken::whole(literal).part(step));
                }
                Some(_) | None => {}
            }
        }
    }

    /// The members that the object literal `literal` of a value gives.
    fn members_written(&mut self, literal: Node) -> Rc<Members> {
        if let Some(members) = self.strict_check.pattern_values.members.get(&literal) {
            return Rc::clone(members);
        }
        let mut members = Members::default();
        for (position, property) in literal.properties(self.ast).iter().enumerate() {
            match self.name_it_writes(property) {
                Some(name) => {
                    members.named.insert(name, (position, property));
                }
                None => members.open.push((position, property)),
            }
        }
        let members = Rc::new(members);
        self.strict_check
            .pattern_values
            .members
            .insert(literal, Rc::clone(&members));
        members
    }
}

/// What a walk of [`Checker::follow`] found, how many values it asked of, and
/// which it is to find.
struct Found {
    values: Vec<Taken>,
    steps: usize,
    wanted: Wanted,
}

impl Found {
    fn is_past_the_bounds(&self) -> bool {
        self.steps > STEPS || self.values.len() > WAYS
    }
}

/// The value that `property` of an object literal writes for its member; none
/// of a method and an accessor.
fn value_written(ast: &Ast, property: Node) -> Option<Node> {
    match property.kind(ast) {
        SyntaxKind::PropertyAssignment => Some(property.initializer(ast)),
        SyntaxKind::ShorthandPropertyAssignment => Some(property.name(ast)),
        _ => None,
    }
}

/// Whether the target `target` is a rest's.
pub(super) fn is_a_rest(ast: &Ast, target: Node) -> bool {
    let parent = target.parent(ast);
    parent.is_some()
        && matches!(
            parent.kind(ast),
            SyntaxKind::SpreadElement | SyntaxKind::SpreadAssignment
        )
}

/// Whether `value` is what a `for…of` goes over.
fn is_looped_over(ast: &Ast, value: Node) -> bool {
    let mut at = value;
    let mut parent = at.parent(ast);
    while parent.is_some()
        && matches!(
            parent.kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::SatisfiesExpression
        )
    {
        at = parent;
        parent = at.parent(ast);
    }
    parent.is_some()
        && parent.kind(ast) == SyntaxKind::ForOfStatement
        && parent.expression(ast) == at
}

/// Whether `target`, one that a pattern gives a part, has a default beside it.
fn has_default(ast: &Ast, target: Node) -> bool {
    let parent = target.parent(ast);
    if parent.is_nil() {
        return false;
    }
    match parent.kind(ast) {
        SyntaxKind::BinaryExpression => {
            parent.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                && parent.left(ast) == target
        }
        SyntaxKind::ShorthandPropertyAssignment => {
            parent.object_assignment_initializer(ast).is_some()
        }
        _ => false,
    }
}

/// `node`, a target or a pattern, with the value it takes and the part of a
/// pattern that it is; none where it is neither one's.
pub(super) fn level_of(ast: &Ast, node: Node) -> Option<Level> {
    let mut outer = node;
    let mut parent = node.parent(ast);
    let mut own = None;
    if parent.is_some()
        && parent.kind(ast) == SyntaxKind::BinaryExpression
        && parent.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
        && parent.left(ast) == node
    {
        // (The value of a target that is no pattern is its assignment's, whose
        // own site relates it.)
        own = is_pattern(ast, node).then(|| Own::Value(parent.right(ast)));
        outer = parent;
        parent = parent.parent(ast);
    }
    if parent.is_nil() {
        return own.is_some().then_some(Level {
            node,
            own,
            part: None,
        });
    }
    let part = match parent.kind(ast) {
        SyntaxKind::ForOfStatement if parent.initializer(ast) == node => {
            own = Some(Own::ElementsOf(parent.expression(ast)));
            None
        }
        SyntaxKind::ArrayLiteralExpression => Some(outer),
        SyntaxKind::SpreadElement
            if parent.parent(ast).kind(ast) == SyntaxKind::ArrayLiteralExpression =>
        {
            Some(parent)
        }
        SyntaxKind::SpreadAssignment => Some(parent),
        SyntaxKind::PropertyAssignment if parent.initializer(ast) == outer => Some(parent),
        SyntaxKind::ShorthandPropertyAssignment if parent.name(ast) == outer => Some(parent),
        _ => None,
    };
    (own.is_some() || part.is_some()).then_some(Level { node, own, part })
}

/// Whether `node` is a target of an assignment's or a loop's pattern, with its
/// default where it has one.
pub(super) fn is_in_a_pattern(ast: &Ast, node: Node) -> bool {
    let mut level = level_of(ast, node);
    while let Some(Level { own, part, .. }) = level {
        if own.is_some() {
            return true;
        }
        level = part.and_then(|part| level_of(ast, part.parent(ast)));
    }
    false
}

/// The index of an array that `text` is, as JavaScript writes one.
pub(super) fn index_named(text: &str) -> Option<usize> {
    let index = text.parse::<usize>().ok()?;
    (index.to_string() == text).then_some(index)
}

pub(super) fn is_pattern(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::ArrayLiteralExpression | SyntaxKind::ObjectLiteralExpression
    )
}
