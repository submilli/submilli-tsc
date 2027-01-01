//! What is read of an empty array, and who has to agree on what it holds (PRF-399,
//! I-3596): `const c = (o = []); const t: string = c[0]!;` of an `o: (string | number)[]`.
//!
//! TypeScript's type of an empty array literal is a `never[]`, whose elements are of any type.
//! [`super::held_empties`] finds the places that hold the array; this module says what a
//! program reads of it, at the types that such a place gives:
//!
//! - an element, read by an index, a loop or a pattern, as the tests on its way leave it
//!   ([`Checker::part_after_tests`]);
//! - what a call gives back, and what its callbacks are called with: what the same call gives
//!   of a value of the place's type ([`super::empty_calls`]).
//!
//! A type that TypeScript infers from the `never` itself, as that of a variable of no written
//! type, is no place's: what is read goes on through it ([`Checker::empties_of_a_variable`]).
//!
//! Where no assignment gives the array to a place (`const c = { x: [] }`), the variable alone
//! holds it, and its readers are its places: a type parameter stands for the element, and
//! each reader is related to those before it that may write the array, by what the tests on the
//! way to it leave of their types ([`Checker::apart_from_readers`]).
//!
//! Each error is one of row `array-invariance` (O-20), or of the row whose hook relates the
//! two types.
//!
//! A cast of an array, or of an element, is one that TypeScript takes of the holder's type too
//! ([`Checker::strict_check_cast_of_empties`]).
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

use super::fresh_values::Filled;
use super::held_empties::{HeldPart, Holder};
use super::joint_types::Part;
use super::member_variance::{ARRAY_INVARIANCE, ValueHold};
use super::pattern_values::index_named;
use super::relations::{CastValue, Outcome, PairPlace, RunOf};
use super::shared_parts::Way;
use super::walk_ends::WalkKind;
use super::written_values::{cast_value, past_transparent, returns_as_written};
use crate::diagnostics::Message;
use crate::prelude::*;

/// Most members of the type of an element that the tests on its way are asked of, each by
/// itself.
const MEMBERS: usize = 32;

/// How deep the types of what a call gives are compared.
pub(super) const DEPTH: usize = 16;

/// Most types at which the readers of one array are kept.
const VIEWS: usize = 64;

/// Most variables that are told of one value whose array each holds alone: a copy of a copy
/// has the elements of every one before it.
const READERS: usize = 16;

/// Most steps of the flow before a read that are looked at for the values that it is compared
/// with.
const TESTS: usize = 1024;

/// Where the error of a relation is reported, and its head.
type Place = (Node, Option<&'static Message>);

/// The empty arrays that variables hold, by the type parameter that stands for the element.
#[derive(Default)]
pub(super) struct Readers {
    arrays: FxHashMap<TypeId, NamedArray>,
    /// By type parameter that stands for the elements that passed a test: the one that stands
    /// for those before it, and the test.
    tested: FxHashMap<TypeId, (TypeId, Test)>,
    /// The other way round.
    passed: FxHashMap<(TypeId, Test), TypeId>,
}

/// A test on the way to an element.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Test {
    /// Those before this read of it.
    Flow(Node),
    /// A `!`, a `??`, an `||`.
    Facts(TypeFacts),
    /// The function of this signature, given to a `filter` or a `find`.
    Function(SignatureId),
}

/// What a site does with the elements of an array that no place holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Use {
    Reads,
    /// It has the array at a type at which it may write it too.
    Writes,
    /// It gives a generic function the array and a value for it: the function may add that.
    Adds,
}

/// An empty array that a variable of no written type holds, and no place of an assignment.
struct NamedArray {
    declaration: Node,
    views: Vec<View>,
}

/// How a site reads such an array.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct View {
    site: Node,
    /// The type at which it has the elements.
    element: TypeId,
    of: Use,
    /// The type parameter that stands for the elements that it has.
    reader: TypeId,
    /// Whether it is a cast: one that TypeScript takes from the type of another reader, or to
    /// it, the program takes on itself.
    is_cast: bool,
}

/// Two types that do not agree on a value.
#[derive(Clone, Copy, Debug)]
pub(super) enum Apart {
    /// Which a hook relates, of what other places hold.
    Held(TypeId, TypeId),
    /// Which TypeScript does not relate.
    Unassignable(TypeId, TypeId),
}

impl Checker<'_> {
    /// The relation to `target`, by a run for `of`, of the type of each holder of `found`,
    /// those of an empty array of `value` or of what was read of one.
    pub(super) fn strict_check_held_empties(
        &mut self,
        (target, of): (TypeId, RunOf),
        (value, found): (Node, Vec<HeldPart>),
        place: Place,
        mut output: Option<&mut Vec<Diagnostic>>,
    ) -> Outcome {
        for held in &found {
            self.forget_views(held.holder, place.0);
        }
        for held in found {
            let output = output.as_deref_mut();
            let outcome = self.relate_held_empty((target, of), (value, held), place, output);
            if outcome != Outcome::Held {
                return outcome;
            }
        }
        Outcome::Held
    }

    /// See [`Checker::strict_check_held_empties`], of one part, whose site was not asked for
    /// before, or was forgotten ([`Checker::forget_views`]).
    pub(super) fn relate_held_empty(
        &mut self,
        (target, of): (TypeId, RunOf),
        (value, held): (Node, HeldPart),
        place: Place,
        output: Option<&mut Vec<Diagnostic>>,
    ) -> Outcome {
        let way = held.way.iter().cloned().collect::<Option<Vec<Part>>>();
        let Some(slot) = way.and_then(|way| self.type_of_the_part(target, &way)) else {
            return Outcome::Held;
        };
        match held.holder {
            Holder::NoOne => Outcome::Held,
            Holder::Place => match self.apart((slot, of), &held, DEPTH) {
                Some(apart) => self.report_apart(apart, value, place, output),
                None => Outcome::Held,
            },
            Holder::Readers(reader) => {
                self.strict_check_reader((slot, of), (value, &held, reader), place, output)
            }
        }
    }

    /// Reports `apart`, of the site's `value`, at `place`.
    pub(super) fn report_apart(
        &mut self,
        apart: Apart,
        value: Node,
        place: Place,
        output: Option<&mut Vec<Diagnostic>>,
    ) -> Outcome {
        let (source, target) = match apart {
            Apart::Held(source, target) => {
                let mut reported = Vec::new();
                let outcome = self.strict_check_part_taken(
                    (source, target),
                    place,
                    Some(&mut reported),
                    (value, ValueHold::Aliased),
                );
                self.report_of_an_empty_array(reported, None, output);
                return outcome;
            }
            Apart::Unassignable(source, target) => (source, target),
        };
        let (error_node, head_message) = place;
        let mut reported = Vec::new();
        let run = self.run_strict(
            source,
            target,
            RelationKind::Assignable,
            RunOf::Plain,
            Some(error_node),
            head_message,
            Some(&mut reported),
        );
        if run.related {
            return Outcome::Held;
        }
        self.report_of_an_empty_array(reported, Some(ARRAY_INVARIANCE), output);
        Outcome::Reported
    }

    /// Reports `reported`, the errors of a relation of an empty array or of what was read of one,
    /// of the row `row`, or each of its own.
    fn report_of_an_empty_array(
        &mut self,
        reported: Vec<Diagnostic>,
        row: Option<&'static str>,
        mut output: Option<&mut Vec<Diagnostic>>,
    ) {
        for mut diagnostic in reported {
            diagnostic.is_of_an_empty_array = true;
            match row.or(diagnostic.submilli_rule) {
                Some(row) => self.report_strict(vec![diagnostic], row, output.as_deref_mut()),
                None => self.report_diagnostic(diagnostic, output.as_deref_mut()),
            }
        }
    }

    /// The check of the cast `cast`, which TypeScript takes of an empty array, or of its
    /// elements: of each place that holds the array it takes the type too, or
    /// its error is reported. Where a variable alone holds it, the cast is one of its readers.
    pub(super) fn strict_check_cast_of_empties(&mut self, cast: Node) {
        let target = self.get_type_from_type_node(cast.type_(self.ast));
        let head = Some(diag::Conversion_of_type_0_to_type_1_may_be_a_mistake_because_neither_type_sufficiently_overlaps_with_the_other_If_this_was_intentional_convert_the_expression_to_unknown_first);
        let place = (cast, head);
        // (A cast within this one is a reader too, by itself.)
        let mut operand = cast.expression(self.ast);
        while let Some(inner) = cast_value(self.ast, past_transparent(self.ast, operand)) {
            operand = inner;
        }
        let mut found = self.empties_at(operand);
        found.retain(|held| held.holder != Holder::NoOne);
        for held in found {
            if let Holder::Readers(reader) = held.holder {
                if self.strict_check_cast_reader(target, (&held, reader), place) != Outcome::Held {
                    return;
                }
                continue;
            }
            let of_its_own = HeldPart {
                place: held.own,
                ..held.clone()
            };
            // (TypeScript has the error of a cast that it refuses.)
            if held.is_cast && self.is_never(held.own)
                || self.is_cast_to(&held, target)
                || !self.is_cast_to(&of_its_own, target)
            {
                continue;
            }
            let way = held.way.iter().cloned().collect::<Option<Vec<Part>>>();
            let Some(slot) = way.and_then(|way| self.type_of_the_part(target, &way)) else {
                continue;
            };
            if self.report_cast(held.place, slot, place) != Outcome::Held {
                return;
            }
        }
    }

    /// Reports the cast at `place` of a value of the type `source` to the type `target`, which
    /// TypeScript does not take.
    fn report_cast(&mut self, source: TypeId, target: TypeId, (cast, head): Place) -> Outcome {
        let mut reported = Vec::new();
        let run = self.run_strict(
            source,
            target,
            RelationKind::Comparable,
            RunOf::Cast(CastValue::Source),
            Some(cast),
            head,
            Some(&mut reported),
        );
        if run.related {
            return Outcome::Held;
        }
        self.report_of_an_empty_array(reported, Some(ARRAY_INVARIANCE), None);
        Outcome::Reported
    }

    /// Whether TypeScript takes a cast to the type `target` of a value with the part `held`, as
    /// far as its place's type of that says.
    pub(super) fn is_cast_to(&mut self, held: &HeldPart, target: TypeId) -> bool {
        let way = held.way.iter().cloned().collect::<Option<Vec<Part>>>();
        way.and_then(|way| self.type_of_the_part(target, &way))
            .is_none_or(|slot| {
                self.says_nothing(slot)
                    || self.is_type_comparable_to(slot, held.place)
                    || self.is_type_comparable_to(held.place, slot)
            })
    }

    /// The two types that do not agree of a value that is held as `held` says and at the
    /// type `slot`; none where they do. Of what a call gives, each part of it that was the
    /// holder's.
    pub(super) fn apart(
        &mut self,
        (slot, of): (TypeId, RunOf),
        held: &HeldPart,
        depth: usize,
    ) -> Option<Apart> {
        let own = self.array_of_never(held.own);
        let depth = depth.checked_sub(1)?;
        if self.says_nothing(slot) || self.is_missing(slot) || !self.has_an_empty_array(own) {
            return None;
        }
        // (Another array of the same call, which is told by itself.)
        let place = self.array_of_never(held.place);
        if self.is_never(place) || self.is_of_never(place) {
            return None;
        }
        if held.is_cast && (held.is_copied || self.is_never(own)) {
            return None;
        }
        if self.is_never(own) {
            // (A slot of `never`, which a call infers, says no more than TypeScript.)
            return (!self.is_never(slot))
                .then(|| self.apart_of_an_element(held.place, (slot, of)))?;
        }
        if held.is_given && !self.is_of_never(own) {
            return self
                .parts_of_never(held)
                .into_iter()
                .find_map(|(part, held)| {
                    let slot = self.type_of_the_part(slot, std::slice::from_ref(&part))?;
                    self.apart((slot, of), &held, depth)
                });
        }
        let slot = self.members_of_a_value(slot, own);
        let place = self.members_of_a_value(held.place, own);
        // (An empty array that both places only read stays so for them.)
        let is_only_read = self.is_readonly_array_type(place) && self.is_readonly_array_type(slot);
        if is_only_read || self.is_of_no_element(slot, own) {
            return None;
        }
        // (What only reads the array takes the elements that its place gives it, D-1923.)
        if matches!(of, RunOf::OnlyRead) && self.is_only_read_as(place, slot) {
            return None;
        }
        if held.is_copied {
            let element = self.type_of_the_part(place, &[Part::Element])?;
            let into = self.type_of_the_part(slot, &[Part::Element])?;
            if self.is_type_assignable_to(element, into) {
                return None;
            }
            return Some(Apart::Unassignable(
                self.create_array_type(element),
                self.create_array_type(into),
            ));
        }
        let (source, target) = self.pair_apart(place, own, slot)?;
        Some(if source == own {
            self.pair_of_two(place, own, slot)
        } else {
            Apart::Held(source, target)
        })
    }

    /// How `place` and `slot`, which do not agree on a value of the type `own`, are told: by the
    /// one that TypeScript relates to the other, or as its own error.
    fn pair_of_two(&mut self, place: TypeId, own: TypeId, slot: TypeId) -> Apart {
        let (place, slot) = (self.as_written_to(place), self.as_written_to(slot));
        match self.pair_assigned(place, own, slot) {
            Some((source, target)) => Apart::Held(source, target),
            None => Apart::Unassignable(place, slot),
        }
    }

    /// The array type `ty`, where it is `readonly`, as that of an array that is written.
    pub(super) fn as_written_to(&mut self, ty: TypeId) -> TypeId {
        if !self.is_readonly_array_type(ty) {
            return ty;
        }
        let element = self.element_type(ty, None);
        self.create_array_type(element)
    }

    /// [`Checker::apart`] of an element, of the type `element` at its holder.
    fn apart_of_an_element(
        &mut self,
        element: TypeId,
        (slot, of): (TypeId, RunOf),
    ) -> Option<Apart> {
        if !self.is_type_assignable_to(element, slot) {
            return Some(Apart::Unassignable(element, slot));
        }
        let agrees = self.is_all_primitive(element)
            || if matches!(of, RunOf::OnlyRead) {
                self.is_only_read_as(element, slot)
            } else {
                self.is_held_as(element, slot)
            };
        (!agrees).then_some(Apart::Held(element, slot))
    }

    /// The parts of `held`, of an object or an array around what was the holder's, that say
    /// nothing of what they hold.
    fn parts_of_never(&mut self, held: &HeldPart) -> Vec<(Part, HeldPart)> {
        let mut parts = Vec::new();
        for object in self.objects_of(held.own) {
            let around: Vec<Part> = if self.is_tuple_type(object) {
                let count = self.get_type_arguments(object).len();
                (0..count)
                    .map(|position| self.element_at(position))
                    .collect()
            } else if self.is_array_type(object) {
                vec![Part::Element]
            } else if self.is_prelude_type(object) {
                Vec::new()
            } else {
                let properties = self.get_properties_of_type(object).to_vec();
                properties
                    .into_iter()
                    .map(|property| Part::Member(self.sym(property).name.clone()))
                    .collect()
            };
            for part in around {
                let step = std::slice::from_ref(&part);
                let own = self.type_of_the_part(object, step);
                let place = self.type_of_the_part(held.place, step);
                if let (Some(own), Some(place)) = (own, place)
                    && self.has_an_empty_array(own)
                {
                    let held = HeldPart {
                        way: Vec::new(),
                        place,
                        own,
                        ..held.clone()
                    };
                    parts.push((part, held));
                }
            }
        }
        parts
    }

    /// Whether the object type `ty` is one that the prelude declares.
    fn is_prelude_type(&mut self, ty: TypeId) -> bool {
        let symbol = self.ty(ty).symbol;
        symbol.is_some()
            && self
                .sym(symbol)
                .declarations
                .first()
                .copied()
                .is_some_and(|declaration| self.is_prelude_declaration(declaration))
    }

    /// Whether the slot `slot` takes a value of any type, as a `void` result does, or of one that
    /// is told elsewhere.
    fn says_nothing(&self, slot: TypeId) -> bool {
        self.ty(slot)
            .flags
            .intersects(TypeFlags::ANY_OR_UNKNOWN | TypeFlags::TYPE_VARIABLE | TypeFlags::VOID)
    }

    /// Whether the slot `slot` is of `undefined` or `null` alone. TypeScript infers it from an
    /// element of an array that has none (`let s = c.pop()`), and what is read there is of no
    /// use as anything else.
    fn is_missing(&self, slot: TypeId) -> bool {
        self.union_members(slot)
            .into_iter()
            .all(|member| self.ty(member).flags.intersects(TypeFlags::NULLABLE))
    }

    fn is_never(&self, ty: TypeId) -> bool {
        self.ty(ty).flags.intersects(TypeFlags::NEVER)
    }

    /// Whether `ty` is an array of which TypeScript says that it has no element.
    pub(super) fn is_of_never(&mut self, ty: TypeId) -> bool {
        self.is_array_type(ty)
            && self
                .get_type_arguments(ty)
                .first()
                .copied()
                .is_some_and(|element| self.is_never(element))
    }

    /// Whether `held` is the array that the place took, and not what was read or made of it.
    pub(super) fn is_the_array(&mut self, held: &HeldPart) -> bool {
        let own = self.array_of_never(held.own);
        !held.is_given && !held.is_copied && self.is_of_never(own)
    }

    /// The member of the type `ty` that is an array of which it says that it has no element,
    /// where all others are primitives, as `undefined` is; else the type.
    fn array_of_never(&mut self, ty: TypeId) -> TypeId {
        match self.objects_of(ty).as_slice() {
            &[only] if self.is_of_never(only) => only,
            _ => ty,
        }
    }

    /// Whether the slot `slot` says no more of a value of the type `own` than TypeScript, which
    /// gives an empty array no element: a call infers it from the argument.
    fn is_of_no_element(&mut self, slot: TypeId, own: TypeId) -> bool {
        slot == own
            || self.is_type_assignable_to(slot, own)
            || self.is_of_never(own) && {
                let element = self.element_type(slot, None);
                element.is_some() && self.is_never(element)
            }
    }
}

// What is read of an element.
impl Checker<'_> {
    /// `held` where `reference` reads it: what the tests of an element before the read leave
    /// of its type. TypeScript's own walk of the read tells that, asked of each member of the
    /// type by itself, as the assignment that the walk ends at is of a `never`.
    pub(super) fn part_after_tests(
        &mut self,
        reference: Node,
        mut held: HeldPart,
    ) -> Option<HeldPart> {
        if !held.way.is_empty() || !self.is_never(held.own) || held.holder == Holder::NoOne {
            return Some(held);
        }
        if let Holder::Readers(_) = held.holder {
            return Some(self.past_test(held, Test::Flow(reference)));
        }
        held.place = self.left_by(Test::Flow(reference), held.place);
        (!self.is_never(held.place)).then_some(held)
    }

    /// `held` where what it is of passed a test of `facts`: a `!`, or the left operand of a
    /// `??` or an `||`.
    pub(super) fn part_with_facts(
        &mut self,
        mut held: HeldPart,
        facts: TypeFacts,
    ) -> Option<HeldPart> {
        if held.way.is_empty() && self.is_never(held.own) && held.holder != Holder::NoOne {
            if let Holder::Readers(_) = held.holder {
                return Some(self.past_test(held, Test::Facts(facts)));
            }
            held.place = self.left_by(Test::Facts(facts), held.place);
        }
        (!self.is_never(held.place) || !self.is_never(held.own)).then_some(held)
    }
}

// The tests on the way to an element.
impl Checker<'_> {
    /// What `test` leaves of a value of the type `ty`: of each of its members by itself.
    fn left_by(&mut self, test: Test, ty: TypeId) -> TypeId {
        if let Test::Function(signature) = test {
            return self.left_by_a_function(signature, ty);
        }
        let members = self.union_members(ty);
        if members.len() > MEMBERS {
            return ty;
        }
        // (One walk tells of most reads that no test is on their way.)
        if let Test::Flow(reference) = test
            && members.len() > 1
            && self.left_by_the_flow(reference, ty) == ty
        {
            return ty;
        }
        let left: Vec<TypeId> = members
            .iter()
            .map(|&member| match test {
                Test::Flow(reference) => self.left_by_the_flow(reference, member),
                Test::Facts(facts) => self.get_type_with_facts(member, facts),
                Test::Function(_) => member,
            })
            .collect();
        if left == members {
            ty
        } else {
            self.get_union_type(&left)
        }
    }

    /// See [`Checker::left_by`], of the tests on the way to `reference`: by a walk of the flow
    /// that reports nothing, notes nothing, and leaves the type where it is past the pin's
    /// limit, as TypeScript's own walk, of a `never`, ends sooner.
    fn left_by_the_flow(&mut self, reference: Node, ty: TypeId) -> TypeId {
        self.walk_apart(reference, ty, |c| {
            c.get_flow_type_of_reference(reference, ty)
        })
    }

    /// What `walk`, one of the flow before `reference`, of the type `ty`, leaves of that: see
    /// [`Checker::left_by_the_flow`].
    fn walk_apart(
        &mut self,
        reference: Node,
        ty: TypeId,
        walk: impl FnOnce(&mut Self) -> TypeId,
    ) -> TypeId {
        let note = self.walk_notes.remove(&reference);
        let is_disabled = std::mem::replace(&mut self.flow_analysis_disabled, false);
        self.next_walk = WalkKind::Noted;
        let left = walk(self);
        self.next_walk = WalkKind::Reference;
        self.flow_analysis_disabled = is_disabled;
        match note {
            Some(note) => self.walk_notes.insert(reference, note),
            None => self.walk_notes.remove(&reference),
        };
        if left == self.error_type { ty } else { left }
    }

    /// See [`Checker::left_by`], of the function that a `filter` or a `find` is given.
    fn left_by_a_function(&mut self, signature: SignatureId, ty: TypeId) -> TypeId {
        if let Some(said) = self.type_that_a_guard_says(signature) {
            // (Of a type that the elements are not of, TypeScript gives them as they are, and
            // of one that none of them is of, nothing.)
            return if self.is_type_assignable_to(said, ty) {
                said
            } else if self.is_type_comparable_to(said, ty) {
                ty
            } else {
                self.never_type
            };
        }
        let members = self.union_members(ty);
        if members.len() > MEMBERS {
            return ty;
        }
        let left: Vec<TypeId> = members
            .iter()
            .map(|&member| self.type_left_by_the_body(signature, member))
            .collect();
        if left == members {
            ty
        } else {
            self.get_union_type(&left)
        }
    }

    /// The type that the function of `signature` says its first parameter is of where it gives
    /// `true`.
    fn type_that_a_guard_says(&mut self, signature: SignatureId) -> Option<TypeId> {
        let predicate = self.get_type_predicate_of_signature(signature);
        if predicate.is_nil() {
            return None;
        }
        let predicate = self.pred(predicate);
        (predicate.kind == TypePredicateKind::IDENTIFIER
            && predicate.parameter_index == 0
            && predicate.t.is_some())
        .then_some(predicate.t)
    }

    /// What the one value that the function of `signature` returns, where it is true, leaves of
    /// its first parameter's type, where that is `ty`.
    fn type_left_by_the_body(&mut self, signature: SignatureId, ty: TypeId) -> TypeId {
        let Some((function, name, value)) = self.body_of_a_test(signature) else {
            return ty;
        };
        let mut flow = self.flow_before(value);
        if flow.is_nil() {
            flow = self.new_synthetic_flow_node(FlowFlags::START, Node::NIL, FlowNodeId::NIL);
        }
        let tested = self.new_synthetic_flow_node(FlowFlags::TRUE_CONDITION, value, flow);
        self.walk_apart(name, ty, |c| {
            c.get_flow_type_of_reference_ex(name, ty, ty, function, tested)
        })
    }

    /// The function of `signature`, the name of its first parameter, and the one value that it
    /// returns.
    fn body_of_a_test(&mut self, signature: SignatureId) -> Option<(Node, Node, Node)> {
        let ast = self.ast;
        let function = self.sig(signature).declaration;
        if function.is_nil() || !returns_as_written(ast, function) {
            return None;
        }
        let name = function.parameters(ast).iter().next()?.name(ast);
        let &[value] = &*self.values_given(function) else {
            return None;
        };
        (name.kind(ast) == SyntaxKind::Identifier).then_some((function, name, value))
    }

    /// The flow before `value`, a read or what a `return` gives; none where it has none.
    fn flow_before(&self, value: Node) -> FlowNodeId {
        let ast = self.ast;
        let flow = value.flow_node(ast);
        if flow.is_nil() && value.parent(ast).kind(ast) == SyntaxKind::ReturnStatement {
            value.parent(ast).flow_node(ast)
        } else {
            flow
        }
    }

    /// Whether `test` compares what it is of with a value of a type of its own (`v !== "none"`),
    /// which it leaves out of a type that names it, and of no other: that is asked of the types
    /// of the last such values, as the reader that names one may be met later.
    fn leaves_out_a_value(&mut self, test: Test) -> bool {
        let ast = self.ast;
        let mut compared: Vec<TypeId> = Vec::new();
        let (tested, flow) = match test {
            Test::Flow(reference) => (reference, self.flow_before(reference)),
            Test::Facts(_) => return false,
            Test::Function(signature) => {
                let Some((_, name, value)) = self.body_of_a_test(signature) else {
                    return false;
                };
                self.values_compared((name, value), &mut compared);
                (name, self.flow_before(value))
            }
        };
        let mut met: FxHashSet<FlowNodeId> = FxHashSet::default();
        let mut pending = vec![flow];
        while let Some(flow) = pending.pop() {
            if compared.len() >= MEMBERS || met.len() > TESTS {
                break;
            }
            if flow.is_nil() || !met.insert(flow) {
                continue;
            }
            let data = flow.get_flow(ast);
            pending.push(data.antecedent);
            if data.flags.intersects(FlowFlags::SWITCH_CLAUSE) {
                let switch = data.as_flow_switch_clause_data(ast).switch_statement;
                if self.is_matching_reference(tested, switch.expression(ast)) {
                    let clauses = switch.case_block(ast).clauses(ast).nodes(ast);
                    for clause in clauses.iter() {
                        self.add_a_value_s_type(clause.expression(ast), &mut compared);
                    }
                }
            } else if data.flags.intersects(FlowFlags::START) {
                // (A function within another goes on where it is written.)
                if data.node.is_some() {
                    pending.push(data.node.flow_node(ast));
                }
            } else {
                if data.flags.intersects(FlowFlags::CONDITION) {
                    self.values_compared((tested, data.node), &mut compared);
                }
                pending.extend(data.antecedents.iter().copied());
            }
        }
        compared.truncate(MEMBERS);
        if compared.is_empty() {
            return false;
        }
        let ty = self.get_union_type(&compared);
        let left = match test {
            Test::Flow(reference) => self.left_by_the_flow(reference, ty),
            Test::Facts(_) => ty,
            Test::Function(signature) => self.type_left_by_the_body(signature, ty),
        };
        left != ty
    }

    /// Adds the types of those values that `condition`, or a constant that it is, compares
    /// `tested` with.
    fn values_compared(&mut self, (tested, condition): (Node, Node), compared: &mut Vec<TypeId>) {
        let ast = self.ast;
        let mut met: FxHashSet<Node> = FxHashSet::default();
        let mut conditions = vec![condition];
        while let Some(condition) = conditions.pop() {
            if condition.is_nil() {
                continue;
            }
            let condition = past_transparent(ast, condition);
            match condition.kind(ast) {
                SyntaxKind::BinaryExpression => {
                    let sides = [condition.left(ast), condition.right(ast)];
                    match condition.operator_token(ast).kind(ast) {
                        SyntaxKind::AmpersandAmpersandToken | SyntaxKind::BarBarToken => {
                            conditions.extend(sides);
                        }
                        SyntaxKind::EqualsEqualsToken
                        | SyntaxKind::EqualsEqualsEqualsToken
                        | SyntaxKind::ExclamationEqualsToken
                        | SyntaxKind::ExclamationEqualsEqualsToken => {
                            let [left, right] = sides;
                            for (side, value) in [(left, right), (right, left)] {
                                if self.is_matching_reference(tested, side) {
                                    self.add_a_value_s_type(value, compared);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                SyntaxKind::PrefixUnaryExpression => conditions.push(condition.operand(ast)),
                SyntaxKind::Identifier => {
                    let symbol = self.get_resolved_symbol(condition);
                    let declaration = self.sym(symbol).value_declaration;
                    if declaration.is_some()
                        && declaration.kind(ast) == SyntaxKind::VariableDeclaration
                        && met.insert(declaration)
                    {
                        conditions.push(declaration.initializer(ast));
                    }
                }
                _ => {}
            }
        }
    }

    /// Adds the type of `value` to `compared`, where it is of that one value.
    fn add_a_value_s_type(&mut self, value: Node, compared: &mut Vec<TypeId>) {
        if value.is_nil() {
            return;
        }
        let ty = self.type_of_value(value);
        if ty.is_some() && self.ty(ty).flags.intersects(TypeFlags::UNIT) {
            compared.push(self.get_regular_type_of_literal_type(ty));
        }
    }

    /// `held`, an element of an array that a variable alone holds, past `test`: what that
    /// leaves is known where its readers are.
    pub(super) fn past_test(&mut self, mut held: HeldPart, test: Test) -> HeldPart {
        let Holder::Readers(reader) = held.holder else {
            held.place = self.left_by(test, held.place);
            return held;
        };
        let passed = self.reader_past(reader, test);
        let members: Vec<TypeId> = self
            .union_members(held.place)
            .into_iter()
            .map(|member| {
                if member == reader {
                    passed
                } else {
                    self.left_by(test, member)
                }
            })
            .collect();
        held.place = self.get_union_type(&members);
        held.holder = Holder::Readers(passed);
        held
    }

    /// The type parameter that stands for those elements that `reader` stands for which pass
    /// `test`: itself where the test asks nothing of them.
    fn reader_past(&mut self, reader: TypeId, test: Test) -> TypeId {
        if let Some(&passed) = self.readers().passed.get(&(reader, test)) {
            return passed;
        }
        let mut asked = vec![self.unknown_type];
        let of_each_kind = [
            self.string_type,
            self.number_type,
            self.bigint_type,
            self.boolean_type,
            self.es_symbol_type,
            self.non_primitive_type,
            self.undefined_type,
            self.null_type,
        ];
        asked.push(self.get_union_type(&of_each_kind));
        let root = self.array_read(reader);
        if let Some(array) = self.readers().arrays.get(&root) {
            for view in &array.views {
                if !asked.contains(&view.element) {
                    asked.push(view.element);
                }
            }
        }
        let asks = asked.into_iter().any(|ty| self.left_by(test, ty) != ty)
            || self.leaves_out_a_value(test);
        let passed = if asks {
            let passed = self.new_type_parameter(SymbolId::NIL);
            self.ty_mut(passed).as_type_parameter_mut().constraint = self.no_constraint_type;
            let tested = &mut self.strict_check.held_empties.readers.tested;
            tested.insert(passed, (reader, test));
            passed
        } else {
            reader
        };
        let known = &mut self.strict_check.held_empties.readers.passed;
        known.insert((reader, test), passed);
        passed
    }

    fn readers(&self) -> &Readers {
        &self.strict_check.held_empties.readers
    }

    /// The array of whose elements `reader` stands for those that passed some tests.
    fn array_read(&self, mut reader: TypeId) -> TypeId {
        while let Some(&(before, _)) = self.readers().tested.get(&reader) {
            reader = before;
        }
        reader
    }

    /// The elements that `reader` stands for, where the array has those of the type `element`.
    pub(super) fn elements_read(&mut self, mut reader: TypeId, element: TypeId) -> TypeId {
        let mut tests = Vec::new();
        while let Some(&(before, test)) = self.readers().tested.get(&reader) {
            tests.push(test);
            reader = before;
        }
        tests
            .into_iter()
            .rev()
            .fold(element, |left, test| self.left_by(test, left))
    }
}

// The readers of an empty array that a variable alone holds.
impl Checker<'_> {
    /// Gives each empty array of `found` that no one holds to the variable, or the parameter,
    /// that `declaration` declares, where TypeScript says nothing of its elements there.
    pub(super) fn name_empties(&mut self, declaration: Node, found: &mut Vec<HeldPart>) {
        if found.iter().all(|held| held.holder != Holder::NoOne) {
            return;
        }
        let symbol = self.get_symbol_of_declaration(declaration);
        let whole = self.get_type_of_symbol(symbol);
        let mut named: Vec<(Way, TypeId)> = Vec::new();
        let unnamed = std::mem::take(found);
        for mut held in unnamed {
            if held.holder == Holder::NoOne {
                let Some(way) = held.way.iter().cloned().collect::<Option<Vec<Part>>>() else {
                    continue;
                };
                let is_told = self
                    .type_of_the_part(whole, &way)
                    .is_none_or(|own| !self.is_of_never(own));
                if is_told {
                    continue;
                }
                let known = named.iter().find(|(known, _)| *known == held.way);
                let reader = match known {
                    // (Another way out of the same value.)
                    Some(_) => continue,
                    None => self.new_reader(declaration),
                };
                named.push((held.way.clone(), reader));
                held.place = self.create_array_type(reader);
                held.holder = Holder::Readers(reader);
            }
            found.push(held);
        }
        let mut left = READERS;
        found.retain(|held| {
            let is_a_copy =
                matches!(held.holder, Holder::Readers(_)) && held.is_copied && held.way.is_empty();
            let is_left = !is_a_copy || left > 0;
            left = left.saturating_sub(usize::from(is_a_copy));
            is_left
        });
    }

    /// A type parameter that stands for the element of an empty array of `declaration`'s.
    fn new_reader(&mut self, declaration: Node) -> TypeId {
        let reader = self.new_type_parameter(SymbolId::NIL);
        self.ty_mut(reader).as_type_parameter_mut().constraint = self.no_constraint_type;
        self.strict_check.held_empties.readers.arrays.insert(
            reader,
            NamedArray {
                declaration,
                views: Vec::new(),
            },
        );
        reader
    }

    /// What `found`, of what the function `function` returns, is to its caller: a variable of
    /// the function's is another at each call, so what it alone held no one holds.
    pub(super) fn leave_function(&self, function: Node, found: &mut [HeldPart]) {
        for held in found {
            if let Holder::Readers(reader) = held.holder
                && let Some(array) = self.readers().arrays.get(&self.array_read(reader))
                && is_node_descendant_of(self.ast, array.declaration, function)
            {
                held.holder = Holder::NoOne;
                held.place = held.own;
            }
        }
    }

    /// Leaves out what `site` was found to read of the array of `reader`: it is asked again.
    pub(super) fn forget_views(&mut self, holder: Holder, site: Node) {
        let Holder::Readers(reader) = holder else {
            return;
        };
        let array = self.array_read(reader);
        let arrays = &mut self.strict_check.held_empties.readers.arrays;
        if let Some(array) = arrays.get_mut(&array) {
            array.views.retain(|view| view.site != site);
        }
    }

    /// The relation of the site at `slot` that reads `held`, of the empty array of `reader`, to
    /// the sites that read it before ([`Checker::apart_from_readers`]).
    fn strict_check_reader(
        &mut self,
        (slot, of): (TypeId, RunOf),
        (value, held, reader): (Node, &HeldPart, TypeId),
        place: Place,
        output: Option<&mut Vec<Diagnostic>>,
    ) -> Outcome {
        if let Some((_, apart)) = self.apart_from_readers((slot, of), held, reader) {
            let outcome = self.report_apart(apart, value, place, output);
            if outcome != Outcome::Held {
                return outcome;
            }
        }
        let views = self.views_at((slot, of), (held, reader));
        self.note_views(reader, views, (place.0, false));
        Outcome::Held
    }

    /// The first site that read the empty array of `reader` before the one at `slot`, which
    /// reads `held`, and does not agree with it, by its type of the elements; and how the two
    /// are apart. To each that may write the array, or adds a value, this one is related as to
    /// a place that holds it; and each that reads it takes what this one may write.
    pub(super) fn apart_from_readers(
        &mut self,
        (slot, of): (TypeId, RunOf),
        held: &HeldPart,
        reader: TypeId,
    ) -> Option<(TypeId, Apart)> {
        let array = self.array_read(reader);
        let before = self.readers().arrays.get(&array)?.views.clone();
        if before.is_empty() {
            return None;
        }
        let mut leaves = Vec::new();
        self.leaves_at(slot, held, DEPTH, &mut leaves);
        for (slot, held) in leaves {
            let Some(view) = self.use_of((slot, of), (&held, reader)) else {
                continue;
            };
            for &earlier in &before {
                let apart = match earlier.of {
                    _ if earlier.is_cast => self.apart_as_casts(earlier, (view.0, reader)),
                    Use::Reads => self.written_apart(view, earlier),
                    // (Two that add values say nothing of each other's.)
                    Use::Adds if view.1 == Use::Adds => None,
                    Use::Adds | Use::Writes => {
                        let elements = self.elements_read(reader, earlier.element);
                        let mapper = self.new_simple_type_mapper(reader, elements);
                        let held = HeldPart {
                            place: self.instantiate_type(held.place, mapper),
                            is_copied: held.is_copied || earlier.of == Use::Adds,
                            ..held.clone()
                        };
                        let slot = self.instantiate_type(slot, mapper);
                        self.apart((slot, of), &held, DEPTH)
                    }
                };
                if let Some(apart) = apart {
                    return Some((earlier.element, apart));
                }
            }
        }
        None
    }

    /// Notes that a site reads the empty array of `reader` as `views` say; the site, and whether
    /// it is a cast.
    fn note_views(
        &mut self,
        reader: TypeId,
        views: Vec<(TypeId, Use)>,
        (site, is_cast): (Node, bool),
    ) {
        let array = self.array_read(reader);
        let arrays = &mut self.strict_check.held_empties.readers.arrays;
        let Some(array) = arrays.get_mut(&array) else {
            return;
        };
        for (element, of) in views {
            let view = View {
                site,
                element,
                of,
                reader,
                is_cast,
            };
            let is_known = array
                .views
                .iter()
                .any(|known| View { site, ..*known } == view);
            if !is_known && array.views.len() < VIEWS {
                array.views.push(view);
            }
        }
    }

    /// The relation of a cast to the type `target` of a value with `held`, of the empty array of
    /// `reader`, to the readers before it: as TypeScript takes a cast of each one's type.
    fn strict_check_cast_reader(
        &mut self,
        target: TypeId,
        (held, reader): (&HeldPart, TypeId),
        place: Place,
    ) -> Outcome {
        let (site, _) = place;
        self.forget_views(held.holder, site);
        let way = held.way.iter().cloned().collect::<Option<Vec<Part>>>();
        let Some(slot) = way.and_then(|way| self.type_of_the_part(target, &way)) else {
            return Outcome::Held;
        };
        let mut views = self.views_at((slot, RunOf::Plain), (held, reader));
        views.retain(|_| !self.is_never(held.own));
        let arrays = &self.readers().arrays;
        let array = self.array_read(reader);
        let before = arrays
            .get(&array)
            .map_or_else(Vec::new, |array| array.views.clone());
        for earlier in before {
            for &(element, _) in &views {
                if let Some(Apart::Unassignable(source, target) | Apart::Held(source, target)) =
                    self.apart_as_casts(earlier, (element, reader))
                    && self.report_cast(source, target, place) != Outcome::Held
                {
                    return Outcome::Reported;
                }
            }
        }
        self.note_views(reader, views, (site, true));
        Outcome::Held
    }

    /// The arrays of the elements of `earlier` and of `element`, at which `reader` has them,
    /// where TypeScript takes no cast from the one to the other. Each is of the elements that
    /// pass the tests of both: past one that none passes there is nothing to cast.
    fn apart_as_casts(
        &mut self,
        earlier: View,
        (element, reader): (TypeId, TypeId),
    ) -> Option<Apart> {
        let before = self.elements_read(reader, earlier.element);
        let element = self.elements_read(earlier.reader, element);
        let is_cast = self.is_type_comparable_to(element, before)
            || self.is_type_comparable_to(before, element);
        (!is_cast).then(|| {
            Apart::Unassignable(
                self.create_array_type(before),
                self.create_array_type(element),
            )
        })
    }

    /// The array that the view `view` may write a value to that the site `earlier`, which has
    /// the elements before it, does not take.
    fn written_apart(&mut self, (written, of): (TypeId, Use), earlier: View) -> Option<Apart> {
        if of == Use::Reads {
            return None;
        }
        let element = earlier.element;
        let read = self.elements_read(earlier.reader, written);
        if self.is_type_assignable_to(read, element) {
            return None;
        }
        let (read, written) = (
            self.create_array_type(element),
            self.create_array_type(written),
        );
        Some(if self.is_type_assignable_to(read, written) {
            Apart::Held(read, written)
        } else {
            Apart::Unassignable(written, read)
        })
    }

    /// The types at which a site of the type `slot` has the elements of the array of `reader`
    /// in `held`, and what it does with them.
    fn views_at(
        &mut self,
        (slot, of): (TypeId, RunOf),
        (held, reader): (&HeldPart, TypeId),
    ) -> Vec<(TypeId, Use)> {
        let mut leaves = Vec::new();
        self.leaves_at(slot, held, DEPTH, &mut leaves);
        leaves
            .iter()
            .filter_map(|(slot, held)| self.use_of((*slot, of), (held, reader)))
            .collect()
    }

    /// Adds the parts of `held`, at a site of the type `slot`, that are an empty array or were
    /// read from one, with the type of each there.
    fn leaves_at(
        &mut self,
        slot: TypeId,
        held: &HeldPart,
        depth: usize,
        leaves: &mut Vec<(TypeId, HeldPart)>,
    ) {
        let own = self.array_of_never(held.own);
        let Some(depth) = depth.checked_sub(1) else {
            return;
        };
        if self.is_never(own) || self.is_of_never(own) {
            let held = HeldPart {
                own,
                ..held.clone()
            };
            leaves.push((slot, held));
            return;
        }
        if self.says_nothing(slot) || !self.has_an_empty_array(own) {
            return;
        }
        for (part, held) in self.parts_of_never(held) {
            if let Some(slot) = self.type_of_the_part(slot, std::slice::from_ref(&part)) {
                self.leaves_at(slot, &held, depth, leaves);
            }
        }
    }

    /// See [`Checker::views_at`], of the one of [`Checker::leaves_at`]'s that `held` is.
    fn use_of(
        &mut self,
        (slot, of): (TypeId, RunOf),
        (held, reader): (&HeldPart, TypeId),
    ) -> Option<(TypeId, Use)> {
        if self.says_nothing(slot) || self.is_missing(slot) {
            return None;
        }
        if self.is_never(held.own) {
            // (Of a type argument that is inferred from the element, no more is said.)
            let is_read = self.union_members(held.place).contains(&reader)
                && !self.union_members(slot).contains(&reader)
                && !self.is_never(slot);
            return is_read.then_some((slot, Use::Reads));
        }
        let slot = self.members_of_a_value(slot, held.own);
        let element = self.element_type(slot, None);
        if element.is_nil() || self.is_never(element) {
            return None;
        }
        let is_written = !held.is_copied
            && !matches!(of, RunOf::OnlyRead)
            && !self.is_readonly_array_type(slot)
            && self.is_array_type(slot);
        // (A type argument that is inferred from the array, and from what goes in it.)
        let members = self.union_members(element);
        if members.contains(&reader) {
            let added: Vec<TypeId> = members.into_iter().filter(|&each| each != reader).collect();
            return (is_written && !added.is_empty())
                .then(|| (self.get_union_type(&added), Use::Adds));
        }
        let is_unknown = self.ty(element).flags.intersects(TypeFlags::UNKNOWN);
        if self.says_nothing(element) && !(is_unknown && is_written) {
            return None;
        }
        let of = if is_written { Use::Writes } else { Use::Reads };
        Some((element, of))
    }
}
