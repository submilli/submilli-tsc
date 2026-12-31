//! Who holds the empty array that a site reads (PRF-384, I-3510, D-1948):
//! `const c = (o = []); const p: string[] = c;` of an `o: (string | number)[]`.
//!
//! TypeScript's type of an empty array literal is a `never[]` that any array
//! type takes, wherever the value goes: through the name of a variable, a member,
//! or the result of a function. That holds of a literal that no place has yet.
//! Where an assignment gave it to one, a later read of it at another type is a
//! second place of the same array, and row `array-invariance` (O-20) relates the
//! two: `p` is related to the type of `o`, as with `const p: string[] = (o = [])`.
//!
//! So where a site relates a value whose type has such an array, this module
//! follows the value back to where it is written ([`Checker::empties_of`]):
//! names of variables with no written type that nothing assigns again, their
//! patterns, members, literals, the ways out of an expression, spreads, the
//! functions that a call surely runs, and the arguments that one gives back. What
//! it finds are the places of the assignments there, by the part of the value that
//! each holds.
//!
//! What it does not own: an assignment that is the site's value itself, whose
//! place the site relates (`relations`); an array read element by element, at
//! `never`; and one that a call of any other function gives back (I-3596).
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

use super::joint_types::Part;
use super::member_variance::ValueHold;
use super::pattern_values::{Step, Wanted, index_named, is_a_rest, is_pattern, level_of};
use super::relations::{Outcome, RunOf};
use super::shared_parts::{Way, is_checked_there, rests, target_of};
use super::written_values::{is_value, object_ways, past_transparent, returns_as_written};
use crate::diagnostics::Message;
use crate::prelude::*;

/// Most values that one site's is followed through, and how deep. Past either, what
/// is found is all that is told.
const STEPS: usize = 1024;
const DEPTH: usize = 64;

/// Most variables and results that are followed one within another. Past them the
/// innermost is followed first, by itself, so that what is found of it is the same
/// whoever asks ([`Checker::empties_at`]).
const WITHIN: usize = 4;

/// Most places that are told of one value: those that names hold would multiply.
const PLACES: usize = 1024;

/// Most parts of a type that are asked for an empty array.
const PARTS: usize = 4096;

/// A place of an assignment that holds a part of a value.
#[derive(Clone, Debug)]
pub(super) struct HeldPart {
    pub(super) way: Way,
    pub(super) place: TypeId,
    /// TypeScript's type of what it holds.
    pub(super) own: TypeId,
    /// Whether the value is a new array of the elements that the place's has.
    is_copied: bool,
    /// Whether the assignment is no pattern's and is written in the value asked for itself, not
    /// where that reads it by a name, a member or a call: where the value is an assignment too,
    /// the site of the one or the other relates the two places.
    is_told_there: bool,
}

impl HeldPart {
    /// The type of the place, where it holds the whole of the value.
    pub(super) fn whole_place(&self) -> Option<TypeId> {
        (self.way.is_empty() && !self.is_copied).then_some(self.place)
    }
}

/// What the sites of a program asked.
#[derive(Default)]
pub(super) struct HeldEmpties {
    /// Whether a value with an empty array was given to the place of an assignment that is
    /// more than a statement: with none, no site has one to ask for.
    is_any_given: bool,
    /// By type: whether it has the type of an empty array literal in it.
    has_one: FxHashMap<TypeId, bool>,
    /// By variable, or function whose result is asked for: the places that hold a part of
    /// its value; nothing while they are looked for.
    known: FxHashMap<Node, Rc<[HeldPart]>>,
    /// How many of them are being followed, one within another.
    within: usize,
    /// The one that is to be followed before the others go on.
    awaited: Option<Node>,
    /// By type of a value and type of a place: the first with its empty arrays at what the
    /// second says ([`Checker::with_empties_as`]).
    pub(super) filled: FxHashMap<(TypeId, TypeId), Option<TypeId>>,
}

/// What is asked of a type that has more levels than are looked at.
#[derive(Clone, Copy, Debug)]
pub(super) struct PastItsLevels;

impl Checker<'_> {
    /// Notes that the place `place` takes a value of the type `source`, where that is an
    /// assignment's.
    pub(super) fn note_empty_given(&mut self, place: Node, source: TypeId) {
        let ast = self.ast;
        if self.strict_check.held_empties.is_any_given {
            return;
        }
        let mut around = place.parent(ast);
        let is_a_part = level_of(ast, place).is_some();
        if !is_a_part && (around.is_nil() || !self.is_aliasing_assignment(around)) {
            return;
        }
        while around.is_some()
            && matches!(
                around.kind(ast),
                SyntaxKind::BinaryExpression | SyntaxKind::ParenthesizedExpression
            )
        {
            around = around.parent(ast);
        }
        let is_a_statement =
            around.is_some() && around.kind(ast) == SyntaxKind::ExpressionStatement;
        if !is_a_statement && self.may_have_an_empty_array(source) {
            self.strict_check.held_empties.is_any_given = true;
        }
    }

    /// Whether `value` may have an empty array that a place of an assignment holds, by the
    /// syntax.
    pub(super) fn may_hold_an_empty_array(&self, value: Node) -> bool {
        is_value(self.ast, value)
            && self.strict_check.held_empties.is_any_given
            && self.may_be_held_before(value)
    }

    /// The relation to `target`, by a run for what goes with it, of the type of each place that
    /// holds an empty array of the site's `value`, or of the part of `value` that `steps` lead
    /// to. Told where the files are checked.
    pub(super) fn strict_check_empties(
        &mut self,
        target: (TypeId, RunOf),
        (value, steps): (Node, &[Step]),
        place: (Node, Option<&'static Message>),
        output: Option<&mut Vec<Diagnostic>>,
    ) -> Outcome {
        if !self.may_hold_an_empty_array(value) {
            return Outcome::Held;
        }
        if !self.strict_check.deciding {
            return Outcome::Undecided;
        }
        let (way, is_whole) = self.way_unwritten(steps);
        if !is_whole {
            return Outcome::Held;
        }
        let found = self.empties_at(value);
        // (A generic function's argument is of the type that the call infers. An operand of a
        // `??` has its own error.)
        let is_told = self.is_aliasing_assignment(past_transparent(self.ast, value))
            && value.parent(self.ast).kind(self.ast) != SyntaxKind::CallExpression
            || self.is_reported_within(value);
        let found = found
            .iter()
            .filter(|held| !(is_told && held.is_told_there))
            .filter_map(|held| self.part_held(held, &way))
            .collect();
        self.strict_check_held_empties(target, (value, found), place, output)
    }

    /// The relation to `target`, by a run for `of`, of the type of each place of `found`, those
    /// that hold an empty array of `value`.
    fn strict_check_held_empties(
        &mut self,
        (target, of): (TypeId, RunOf),
        (value, found): (Node, Vec<HeldPart>),
        place: (Node, Option<&'static Message>),
        mut output: Option<&mut Vec<Diagnostic>>,
    ) -> Outcome {
        for held in found {
            let Some(pair) = self.failing_pair((target, of), &held) else {
                continue;
            };
            let outcome = self.strict_check_part_taken(
                pair,
                place,
                output.as_deref_mut(),
                (value, ValueHold::Aliased),
            );
            if outcome != Outcome::Held {
                return outcome;
            }
        }
        Outcome::Held
    }

    /// [`Checker::strict_check_empties`] of each value that `error_node`, a target of a pattern
    /// or a loop's, may take, or of its part.
    pub(super) fn strict_check_empties_taken(
        &mut self,
        target: TypeId,
        place: (Node, Option<&'static Message>),
        mut output: Option<&mut Vec<Diagnostic>>,
    ) -> Outcome {
        let (error_node, _) = place;
        if !self.strict_check.held_empties.is_any_given {
            return Outcome::Held;
        }
        let is_a_rest = is_a_rest(self.ast, error_node);
        let Some(parts) = self.values_taken(error_node, Wanted::All) else {
            return Outcome::Held;
        };
        for part in parts.iter() {
            if !self.may_be_held_before(part.value) {
                continue;
            }
            if !self.strict_check.deciding {
                return Outcome::Undecided;
            }
            let outcome = if is_a_rest {
                let Some((from, steps)) = part.before_a_rest() else {
                    continue;
                };
                let value = (part.value, steps);
                let found = self.empties_left(error_node, value, from);
                let value = (part.value, found);
                let target = (target, RunOf::Plain);
                self.strict_check_held_empties(target, value, place, output.as_deref_mut())
            } else {
                let value = (part.value, part.unwritten.as_slice());
                let target = (target, RunOf::Plain);
                self.strict_check_empties(target, value, place, output.as_deref_mut())
            };
            if outcome != Outcome::Held {
                return outcome;
            }
        }
        Outcome::Held
    }

    /// The places that hold an empty array of what the rest `rest` takes of the part of `value`
    /// that `steps` lead to, whose first `from` elements an array's leaves.
    fn empties_left(
        &mut self,
        rest: Node,
        (value, steps): (Node, &[Step]),
        from: usize,
    ) -> Vec<HeldPart> {
        let (way, is_whole) = self.way_unwritten(steps);
        if !is_whole || !is_value(self.ast, value) {
            return Vec::new();
        }
        let is_of_members = rest.parent(self.ast).kind(self.ast) == SyntaxKind::SpreadAssignment;
        let beside = self.names_beside(rest);
        let mut found = Vec::new();
        for held in self.empties_at(value) {
            let Some(held) = self.part_held(&held, &way) else {
                continue;
            };
            found.extend(if is_of_members {
                self.members_held(held, &beside)
            } else {
                self.elements_held(held, from)
            });
        }
        found
    }

    /// The pair to relate, which fails, of a value that is held at `held` and at `target`; none
    /// where the two agree.
    fn failing_pair(
        &mut self,
        (target, of): (TypeId, RunOf),
        held: &HeldPart,
    ) -> Option<(TypeId, TypeId)> {
        let own = held.own;
        let way = held.way.iter().cloned().collect::<Option<Vec<Part>>>()?;
        let slot = self.type_of_the_part(target, &way)?;
        if self
            .ty(slot)
            .flags
            .intersects(TypeFlags::ANY_OR_UNKNOWN | TypeFlags::TYPE_VARIABLE)
            || !self.has_an_empty_array(own)
        {
            return None;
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
            // (Of two types that TypeScript relates neither way, the array's own at the site; at
            // one that only reads, which takes that, the array's own at the place.)
            let pair = self.pair_assigned(place, own, slot).unwrap_or((own, slot));
            if self.is_held_as(pair.0, pair.1) {
                return self.pair_apart(place, own, slot);
            }
            return Some(pair);
        }
        self.pair_apart(place, own, slot)
    }

    /// Whether the slot `slot` says no more of a value of the type `own` than TypeScript, which
    /// gives an empty array no element: a call infers it from the argument.
    fn is_of_no_element(&mut self, slot: TypeId, own: TypeId) -> bool {
        slot == own
            || self.is_type_assignable_to(slot, own)
            || self.is_empty_array_literal_type(own) && {
                let element = self.element_type(slot, None);
                element.is_some() && self.ty(element).flags.intersects(TypeFlags::NEVER)
            }
    }

    /// The places that the pattern of `assignment` gives a part of its value to.
    pub(super) fn places_of_the_targets(&mut self, assignment: Node) -> Vec<HeldPart> {
        let own = self.type_of_value(assignment);
        let mut found = Vec::new();
        if own.is_some() {
            let pattern = assignment.left(self.ast);
            let bounds = (&mut { STEPS }, DEPTH);
            self.places_of_a_pattern((pattern, own), &mut Vec::new(), bounds, &mut found);
        }
        found
    }

    /// Whether the type of an empty array literal is `ty` or a part of it, of the types of
    /// literals.
    pub(super) fn has_an_empty_array(&mut self, ty: TypeId) -> bool {
        self.find_an_empty_array(ty, true)
    }

    /// Whether [`Checker::has_an_empty_array`] may be so of `ty`, by what is known of it while
    /// the program is checked: the type of a member that nothing asked for yet is not, for
    /// that could find a circularity that TypeScript does not have (TS7022).
    fn may_have_an_empty_array(&mut self, ty: TypeId) -> bool {
        self.find_an_empty_array(ty, false)
    }

    /// See [`Checker::has_an_empty_array`]; where not `asks`, a type that is not known is
    /// taken to have one.
    fn find_an_empty_array(&mut self, ty: TypeId, asks: bool) -> bool {
        if let Some(&known) = self.strict_check.held_empties.has_one.get(&ty) {
            return known;
        }
        let mut met: FxHashSet<TypeId> = FxHashSet::default();
        let mut pending = vec![ty];
        let mut found = false;
        while let Some(ty) = pending.pop() {
            if ty.is_nil() || !met.insert(ty) {
                continue;
            }
            if self.is_empty_array_literal_type(ty) {
                found = true;
                break;
            }
            if met.len() > PARTS {
                break;
            }
            if self.ty(ty).flags.intersects(TypeFlags::UNION) {
                pending.extend(self.union_members(ty));
            } else if self.is_array_type(ty) || self.is_tuple_type(ty) {
                pending.extend(self.get_type_arguments(ty).iter().copied());
            } else if self
                .ty(ty)
                .object_flags
                .intersects(ObjectFlags::OBJECT_LITERAL | ObjectFlags::OBJECT_REST_TYPE)
            {
                for property in self.get_properties_of_type(ty).to_vec() {
                    let known = self
                        .value_symbol_links
                        .try_get_without_id(property)
                        .map(|links| links.resolved_type)
                        .filter(|known| known.is_some());
                    match known {
                        Some(known) => pending.push(known),
                        None if asks => pending.push(self.get_type_of_symbol(property)),
                        None => return true,
                    }
                }
            }
        }
        self.strict_check.held_empties.has_one.insert(ty, found);
        found
    }

    /// Whether `value` may have an array that is written elsewhere, by its syntax.
    fn may_be_held_before(&self, value: Node) -> bool {
        let ast = self.ast;
        let mut pending = vec![value];
        while let Some(value) = pending.pop() {
            let value = past_transparent(ast, value);
            if value.is_nil() || object_ways(ast, value, &mut pending) {
                continue;
            }
            match value.kind(ast) {
                SyntaxKind::ArrayLiteralExpression => {
                    pending.extend(value.elements(ast).iter().map(|element| {
                        if element.kind(ast) == SyntaxKind::SpreadElement {
                            element.expression(ast)
                        } else {
                            element
                        }
                    }));
                }
                SyntaxKind::ObjectLiteralExpression => {
                    for property in value.properties(ast).iter() {
                        match property.kind(ast) {
                            SyntaxKind::PropertyAssignment => {
                                pending.push(property.initializer(ast));
                            }
                            SyntaxKind::SpreadAssignment => {
                                pending.push(property.expression(ast));
                            }
                            SyntaxKind::ShorthandPropertyAssignment => return true,
                            _ => {}
                        }
                    }
                }
                SyntaxKind::Identifier
                | SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
                | SyntaxKind::CallExpression => return true,
                SyntaxKind::BinaryExpression if self.is_aliasing_assignment(value) => return true,
                _ => {}
            }
        }
        false
    }

    /// The places that hold an empty array of `value`, a site's.
    pub(super) fn empties_at(&mut self, value: Node) -> Vec<HeldPart> {
        // (Those that are followed by themselves, each for the one before it.)
        let mut first: Vec<Node> = Vec::new();
        loop {
            let mut found = Vec::new();
            match first.last() {
                Some(&declaration) => {
                    self.strict_check.held_empties.known.remove(&declaration);
                    self.empties_declared(declaration);
                }
                None => self.empties_of(value, (&mut { STEPS }, DEPTH), &mut found),
            }
            if let Some(awaited) = self.strict_check.held_empties.awaited.take() {
                // (One that is asked for by itself again gives nothing, as in a cycle.)
                for &declaration in &first {
                    let known = &mut self.strict_check.held_empties.known;
                    known.entry(declaration).or_insert_with(|| Rc::from([]));
                }
                first.push(awaited);
            } else if first.pop().is_none() {
                return found;
            }
        }
    }

    /// The places that hold an empty array of what `declaration` declares: a variable, or a
    /// function whose result is asked for. Nothing where another is awaited.
    fn empties_declared(&mut self, declaration: Node) -> Rc<[HeldPart]> {
        if let Some(known) = self.strict_check.held_empties.known.get(&declaration) {
            return Rc::clone(known);
        }
        let nothing: Rc<[HeldPart]> = Rc::from([]);
        let held = &mut self.strict_check.held_empties;
        if held.within >= WITHIN {
            held.awaited = Some(declaration);
            return nothing;
        }
        held.within = held.within.saturating_add(1);
        held.known.insert(declaration, Rc::clone(&nothing));
        let found = if is_function_like(self.ast, declaration) {
            self.empties_of_a_result(declaration)
        } else {
            self.empties_of_a_variable(declaration)
        };
        let held = &mut self.strict_check.held_empties;
        held.within = held.within.saturating_sub(1);
        if held.awaited.is_some() {
            held.known.remove(&declaration);
            return nothing;
        }
        let found: Rc<[HeldPart]> = Rc::from(found);
        held.known.insert(declaration, Rc::clone(&found));
        found
    }

    /// Adds the places that hold an empty array of `value` to `found`.
    fn empties_of(
        &mut self,
        value: Node,
        (steps, depth): (&mut usize, usize),
        found: &mut Vec<HeldPart>,
    ) {
        let ast = self.ast;
        let value = past_transparent(ast, value);
        let Some((left, depth)) = steps.checked_sub(1).zip(depth.checked_sub(1)) else {
            return;
        };
        *steps = left;
        let is_awaiting = self.strict_check.held_empties.awaited.is_some();
        if value.is_nil() || found.len() >= PLACES || is_awaiting {
            return;
        }
        let mut ways = Vec::new();
        if object_ways(ast, value, &mut ways) {
            for way in ways {
                self.empties_of(way, (&mut *steps, depth), found);
            }
            found.truncate(PLACES);
            return;
        }
        match value.kind(ast) {
            SyntaxKind::BinaryExpression if self.is_aliasing_assignment(value) => {
                let own = self.type_of_value(value);
                if own.is_nil() || !self.has_an_empty_array(own) {
                    return;
                }
                let place = value.left(ast);
                if is_pattern(ast, place) {
                    let mut way = Vec::new();
                    self.places_of_a_pattern((place, own), &mut way, (&mut *steps, depth), found);
                } else if let Some(&place) = self.strict_check.assignment_targets.get(&value) {
                    found.push(HeldPart {
                        way: Vec::new(),
                        place,
                        own,
                        is_copied: false,
                        is_told_there: true,
                    });
                }
                self.empties_of(value.right(ast), (steps, depth), found);
            }
            SyntaxKind::Identifier | SyntaxKind::CallExpression => {
                if let Some(known) = self.empties_read(value) {
                    found.extend(known.iter().map(read_elsewhere));
                }
                for argument in self.arguments_given_back(value) {
                    let mut inner = Vec::new();
                    self.empties_of(argument, (&mut *steps, depth), &mut inner);
                    found.extend(inner.iter().map(read_elsewhere));
                }
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                let part = [self.member_accessed(value)];
                let whole = past_transparent(ast, value.expression(ast));
                let around = self.empties_read(whole).unwrap_or_else(|| {
                    let mut around = Vec::new();
                    self.empties_of(whole, (steps, depth), &mut around);
                    Rc::from(around)
                });
                for held in around.iter() {
                    let held = self.part_held(held, &part);
                    found.extend(held.as_ref().map(read_elsewhere));
                }
            }
            SyntaxKind::ArrayLiteralExpression => {
                self.empties_of_elements(value, (steps, depth), found);
            }
            SyntaxKind::ObjectLiteralExpression => {
                self.empties_of_members(value, (steps, depth), found);
            }
            _ => {}
        }
        found.truncate(PLACES);
    }

    /// The arguments of `value` that it gives back, where that is a call of a function that
    /// does nothing else with them (`<X>(x: X): X => x`), whose result may have an empty array.
    pub(super) fn arguments_given_back(&mut self, value: Node) -> Vec<Node> {
        let ast = self.ast;
        if value.kind(ast) != SyntaxKind::CallExpression {
            return Vec::new();
        }
        let declaration = self
            .resolved_call(value)
            .map_or(Node::NIL, |signature| self.declared_as(signature));
        if declaration.is_nil() || !self.is_surely(value.expression(ast), declaration) {
            return Vec::new();
        }
        let ty = self.type_of_value(value);
        let Some(positions) = self.gives_back_alone(declaration) else {
            return Vec::new();
        };
        let arguments: Vec<Node> = value.arguments(ast).iter().collect();
        let is_spread = |&argument: &Node| is_spread_element(ast, argument);
        if !self.holds_an_empty_array(ty) || arguments.iter().any(is_spread) {
            return Vec::new();
        }
        let given = |&position: &usize| arguments.get(position).copied();
        positions.iter().filter_map(given).collect()
    }

    /// The places that hold an empty array of what `value`, a name or a call, reads; none
    /// where it is neither, or what it reads is not surely known.
    fn empties_read(&mut self, value: Node) -> Option<Rc<[HeldPart]>> {
        let ast = self.ast;
        if value.is_nil() {
            return None;
        }
        match value.kind(ast) {
            SyntaxKind::Identifier => {
                let mut names = self.written_names();
                names.follow_aliases();
                let symbol = self.sure_value(value, &mut names)?;
                let declaration = self.sym(symbol).value_declaration;
                // (A function's name is the function, not what it returns.)
                let is_its_first = declaration.is_some()
                    && !is_function_like(ast, declaration)
                    && (is_var_const(ast, get_root_declaration(ast, declaration))
                        || self.is_never_assigned(symbol));
                is_its_first.then(|| self.empties_declared(declaration))
            }
            SyntaxKind::CallExpression => {
                let signature = self.resolved_call(value)?;
                let declaration = self.declared_as(signature);
                let is_known = declaration.is_some()
                    && returns_as_written(ast, declaration)
                    && self.is_surely(value.expression(ast), declaration);
                is_known.then(|| self.empties_declared(declaration))
            }
            _ => None,
        }
    }

    /// See [`Checker::empties_of`], of the elements of the array literal `literal`.
    fn empties_of_elements(
        &mut self,
        literal: Node,
        (steps, depth): (&mut usize, usize),
        found: &mut Vec<HeldPart>,
    ) {
        let ast = self.ast;
        let listed = self.listed_elements(literal);
        for (position, element) in literal.elements(ast).iter().enumerate() {
            let mut inner = Vec::new();
            if element.kind(ast) == SyntaxKind::SpreadElement {
                self.empties_of(element.expression(ast), (&mut *steps, depth), &mut inner);
                for mut held in inner {
                    match held.way.first_mut() {
                        Some(first) => *first = Some(Part::Element),
                        None => held.is_copied = true,
                    }
                    found.push(held);
                }
                continue;
            }
            let part = if position < listed {
                self.element_at(position)
            } else {
                Part::Element
            };
            self.empties_of(element, (&mut *steps, depth), &mut inner);
            found.extend(
                inner
                    .into_iter()
                    .map(|held| within(Some(part.clone()), held)),
            );
        }
    }

    /// See [`Checker::empties_of`], of the members of the object literal `literal`.
    fn empties_of_members(
        &mut self,
        literal: Node,
        (steps, depth): (&mut usize, usize),
        found: &mut Vec<HeldPart>,
    ) {
        let ast = self.ast;
        // (The last one of a name is the member's value.)
        let mut written: FxHashSet<Name> = FxHashSet::default();
        for property in literal.properties(ast).iter().rev() {
            let mut inner = Vec::new();
            if property.kind(ast) == SyntaxKind::SpreadAssignment {
                self.empties_of(property.expression(ast), (&mut *steps, depth), &mut inner);
                for held in inner {
                    found.extend(self.members_held(held, &written));
                }
                continue;
            }
            let name = self.name_it_writes(property);
            if name.clone().is_some_and(|name| !written.insert(name)) {
                continue;
            }
            let value = match property.kind(ast) {
                SyntaxKind::PropertyAssignment => property.initializer(ast),
                SyntaxKind::ShorthandPropertyAssignment => property.name(ast),
                _ => continue,
            };
            self.empties_of(value, (&mut *steps, depth), &mut inner);
            let part = name.map(Part::Member);
            found.extend(inner.into_iter().map(|held| within(part.clone(), held)));
        }
    }

    /// What of `held`, of an object, a copy of its members but those of the names `but` has.
    pub(super) fn members_held(&mut self, held: HeldPart, but: &FxHashSet<Name>) -> Vec<HeldPart> {
        if let Some(first) = held.way.first() {
            let is_left = matches!(first, Some(Part::Member(name)) if but.contains(name));
            return if is_left { Vec::new() } else { vec![held] };
        }
        let mut found = Vec::new();
        for member in self.objects_of(held.own) {
            for property in self.get_properties_of_type(member).to_vec() {
                let part = Part::Member(self.sym(property).name.clone());
                let own = self.get_type_of_symbol(property);
                if !matches!(&part, Part::Member(name) if but.contains(name))
                    && let Some(place) =
                        self.type_of_the_part(held.place, std::slice::from_ref(&part))
                {
                    found.push(HeldPart {
                        way: vec![Some(part)],
                        place,
                        own,
                        is_copied: false,
                        is_told_there: held.is_told_there,
                    });
                }
            }
        }
        found
    }

    /// What of `held`, of an array, a new one of its elements from the position `from` on.
    pub(super) fn elements_held(&mut self, mut held: HeldPart, from: usize) -> Vec<HeldPart> {
        if let Some(first) = held.way.first_mut() {
            if let Some(Part::Member(name)) = first
                && let Some(position) = index_named(self.ast.names.text(name))
            {
                let Some(position) = position.checked_sub(from) else {
                    return Vec::new();
                };
                *first = Some(self.element_at(position));
            }
            return vec![held];
        }
        let positions: Vec<Option<usize>> = if self.is_tuple_type(held.own) {
            let count = self.get_type_arguments(held.own).len();
            (from..count).map(Some).collect()
        } else {
            vec![None]
        };
        let mut found = Vec::new();
        for position in positions {
            let part = match position.and_then(|position| position.checked_sub(from)) {
                Some(position) => self.element_at(position),
                None => Part::Element,
            };
            found.push(HeldPart {
                way: vec![Some(part)],
                place: self.element_type(held.place, position),
                own: self.element_type(held.own, position),
                is_copied: false,
                is_told_there: held.is_told_there,
            });
        }
        found
    }

    /// Adds the place of each target of the pattern `pattern`, which takes the part `way`, of the
    /// type `whole`, of a value, to `found`.
    fn places_of_a_pattern(
        &mut self,
        (pattern, whole): (Node, TypeId),
        way: &mut Way,
        (steps, depth): (&mut usize, usize),
        found: &mut Vec<HeldPart>,
    ) {
        let ast = self.ast;
        let Some(depth) = depth.checked_sub(1) else {
            return;
        };
        let is_of_members = pattern.kind(ast) == SyntaxKind::ObjectLiteralExpression;
        let parts: Vec<Node> = if is_of_members {
            pattern.properties(ast).iter().collect()
        } else {
            pattern.elements(ast).iter().collect()
        };
        let last = parts.last().copied();
        for (position, part) in parts.into_iter().enumerate() {
            let Some(left) = steps.checked_sub(1) else {
                return;
            };
            *steps = left;
            if !is_checked_there(ast, part, last) {
                continue;
            }
            let Some(target) = target_of(ast, part) else {
                continue;
            };
            let place = self.strict_check.shared_parts.targets.get(&target).copied();
            if is_a_rest(ast, target) {
                let Some(place) = place else { continue };
                let own = if is_of_members {
                    whole
                } else {
                    self.part_of_type(whole, &[Step::Rest(position)])
                };
                let held = HeldPart {
                    way: Vec::new(),
                    place,
                    own,
                    is_copied: false,
                    is_told_there: false,
                };
                if is_of_members {
                    for mut held in self.members_held(held, &FxHashSet::default()) {
                        held.way = way.iter().cloned().chain(held.way).collect();
                        found.push(held);
                    }
                } else {
                    // (Its own elements, each past those that the pattern takes before it.)
                    for mut held in self.elements_held(held, 0) {
                        let part = match held.way.first() {
                            Some(Some(Part::Member(name))) => {
                                index_named(self.ast.names.text(name)).map_or(Part::Element, |at| {
                                    self.element_at(at.saturating_add(position))
                                })
                            }
                            _ => Part::Element,
                        };
                        held.way = way.iter().cloned().chain([Some(part)]).collect();
                        found.push(held);
                    }
                }
                continue;
            }
            let step = if is_of_members {
                self.name_it_writes(part).map(Part::Member)
            } else {
                Some(self.element_at(position))
            };
            // (A part that the value does not have, or of a name that is not known.)
            let Some(own) = step
                .as_ref()
                .and_then(|step| self.type_of_the_part(whole, std::slice::from_ref(step)))
            else {
                continue;
            };
            way.push(step);
            if is_pattern(ast, target) {
                self.places_of_a_pattern((target, own), way, (&mut *steps, depth), found);
            } else if let Some(place) = place {
                found.push(HeldPart {
                    way: way.clone(),
                    place,
                    own,
                    is_copied: false,
                    is_told_there: false,
                });
            }
            way.pop();
        }
    }

    /// The places that hold an empty array of the variable of no written type that
    /// `declaration`, one or a name of its pattern, declares, by its initializer.
    fn empties_of_a_variable(&mut self, declaration: Node) -> Vec<HeldPart> {
        let ast = self.ast;
        let (steps, depth) = (&mut { STEPS }, DEPTH);
        let mut found = Vec::new();
        // (The way from the pattern's value to the name, from the inside out.)
        let mut inner: Way = Vec::new();
        let mut at = declaration;
        let mut rest = None;
        while at.kind(ast) == SyntaxKind::BindingElement {
            let default = at.initializer(ast);
            if default.is_some() {
                let mut held = Vec::new();
                self.empties_of(default, (&mut *steps, depth), &mut held);
                let way: Way = inner.iter().rev().cloned().collect();
                for held in held {
                    found.extend(self.part_held(&held, &way));
                }
            }
            let pattern = at.parent(ast);
            let is_of_members = pattern.kind(ast) == SyntaxKind::ObjectBindingPattern;
            if at.dot_dot_dot_token(ast).is_some() {
                rest = Some(at);
            } else if is_of_members {
                let written = at.property_name(ast);
                let name = if written.is_some() {
                    written
                } else {
                    at.name(ast)
                };
                let is_known =
                    name.kind(ast) == SyntaxKind::Identifier || is_string_literal_like(ast, name);
                inner.push(is_known.then(|| Part::Member(name.text_name(ast))));
            } else {
                let position = pattern
                    .elements(ast)
                    .iter()
                    .position(|element| element == at);
                inner.push(position.map(|position| self.element_at(position)));
            }
            at = pattern.parent(ast);
        }
        if at.kind(ast) == SyntaxKind::VariableDeclaration
            && at.type_(ast).is_nil()
            && at.initializer(ast).is_some()
        {
            let mut held = Vec::new();
            self.empties_of(at.initializer(ast), (steps, depth), &mut held);
            let way: Way = inner.iter().rev().cloned().collect();
            for held in held {
                let Some(held) = self.part_held(&held, &way) else {
                    continue;
                };
                match rest {
                    None => found.push(held),
                    // (A new object of the members it leaves.)
                    Some(rest)
                        if rest.parent(ast).kind(ast) == SyntaxKind::ObjectBindingPattern =>
                    {
                        found.extend(self.members_held(held, &FxHashSet::default()));
                    }
                    Some(rest) => {
                        let elements = rest.parent(ast).elements(ast);
                        let from = elements.iter().position(|element| element == rest);
                        found.extend(self.elements_held(held, from.unwrap_or_default()));
                    }
                }
            }
        }
        found
    }

    /// The places that hold an empty array of what the function `declaration` returns.
    fn empties_of_a_result(&mut self, declaration: Node) -> Vec<HeldPart> {
        let (steps, depth) = (&mut { STEPS }, DEPTH);
        let mut found = Vec::new();
        for &value in self.values_given(declaration).iter() {
            self.empties_of(value, (&mut *steps, depth), &mut found);
        }
        found
    }

    /// What of `held`, a place that holds a part of a value, holds the part `way` of the same
    /// value, or a part of that; none where it holds nothing of it.
    pub(super) fn part_held(&mut self, held: &HeldPart, way: &[Option<Part>]) -> Option<HeldPart> {
        if way.is_empty() {
            return Some(held.clone());
        }
        let (left, beyond) = rests(&held.way, way)?;
        if beyond.is_empty() {
            return Some(HeldPart {
                way: left.to_vec(),
                ..held.clone()
            });
        }
        let beyond = beyond.iter().cloned().collect::<Option<Vec<Part>>>()?;
        let place = self.type_of_the_part(held.place, &beyond)?;
        let own = self.type_of_the_part(held.own, &beyond)?;
        Some(HeldPart {
            way: Vec::new(),
            place,
            own,
            is_copied: false,
            is_told_there: held.is_told_there,
        })
    }
}

/// `held`, of a value that is read.
fn read_elsewhere(held: &HeldPart) -> HeldPart {
    HeldPart {
        is_told_there: false,
        ..held.clone()
    }
}

/// `held`, of a value that is the part `part` of another.
fn within(part: Option<Part>, mut held: HeldPart) -> HeldPart {
    held.way = std::iter::once(part).chain(held.way).collect();
    held
}
