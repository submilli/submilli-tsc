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
//! names of variables with no written type, each at the values that the flow leads
//! to the read ([`super::met_values`]), their patterns, members, literals, a class's
//! fields, the ways out of an expression, spreads and the functions that a call
//! surely runs. What it finds are the places of the
//! assignments there, by the part of the value that each holds; and the empty
//! arrays that a variable alone holds, whose readers have to agree on a type.
//!
//! What it does not own: an assignment that is the site's value itself, whose
//! place the site relates (`relations`); and what is read out of the array, or made
//! of it by a call, and how each is related to a place ([`super::empty_reads`]).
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

use super::assigned_members::{GivenThere, MetMembers, value_of_a_typed};
use super::empty_calls::CallHeld;
use super::empty_reads::Within;
use super::joint_types::Part;
use super::listed_elements::is_called_by_its_name;
use super::member_variance::ValueHold;
use super::met_values::is_a_field_of_no_type;
use super::operator_uses::operands_of;
use super::pattern_values::{Step, Wanted, index_named, is_a_rest, is_pattern, level_of};
use super::put_values::{is_put_at_a_key, put_of};
use super::relations::{Outcome, RunOf};
use super::shared_parts::{Way, is_a_default, is_checked_there, rests, target_of};
use super::written_values::{
    cast_value, is_value, object_ways, past_transparent, returns_as_written, values_of_returns,
};
use crate::diagnostics::Message;
use crate::prelude::*;
use std::collections::VecDeque;

/// Most values that one site's is followed through, and how deep. Past either, what
/// is found is all that is told.
pub(super) const STEPS: usize = 1024;
pub(super) const DEPTH: usize = 64;

/// Most variables and results that are followed one within another. Past them the
/// innermost is followed first, by itself, so that what is found of it is the same
/// whoever asks ([`Checker::empties_at`]).
const WITHIN: usize = 4;

/// Most times that what variables hold that take each other's values in a cycle is asked for.
/// Each time takes what one holds to all that are followed through it, so that few cycles
/// within one another need a third.
const ROUNDS: usize = 16;

/// Most values whose places are kept for the site that asks for them again.
const LAST: usize = 8;

/// Most places that are told of one value: those that names hold would multiply.
const PLACES: usize = 1024;

/// Most names of a computed one whose members are told apart.
const NAMES: usize = 32;

/// Most parts of a type that are asked for an empty array.
const PARTS: usize = 4096;

/// Most declared functions that give one another which an array is followed through.
const FUNCTIONS: u8 = 3;

/// Whose type a part of a value is held at.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Holder {
    /// A place's of an assignment.
    Place,
    /// None's yet: an empty array that is made there.
    NoOne,
    /// A variable's of no written type: its readers tell the type of its elements, for which
    /// this type parameter stands ([`super::empty_reads`]).
    Readers(TypeId),
}

/// A part of a value that is an empty array, or was read from one, and who holds that.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) struct HeldPart {
    pub(super) way: Way,
    pub(super) place: TypeId,
    /// TypeScript's type of what it holds.
    pub(super) own: TypeId,
    pub(super) holder: Holder,
    /// Whether the value is a new array of the elements that the place's has.
    pub(super) is_copied: bool,
    /// Whether the program names another type for the value by a cast: what is read of it, or
    /// copied, is of that type.
    pub(super) is_cast: bool,
    /// Whether the value is what a call gives, which has a part of the place's in it: what
    /// is around that part is not the place's.
    pub(super) is_given: bool,
    /// Whether the assignment is no pattern's and is written in the value asked for itself, not
    /// where that reads it by a name, a member or a call: where the value is an assignment too,
    /// the site of the one or the other relates the two places.
    pub(super) is_told_there: bool,
    /// Whether an assignment before the read may have given it another value, of which it is
    /// not told whether an empty array is in it: a use at no written type says nothing of it.
    pub(super) is_unsure: bool,
    /// Whether an operator made it of an element that TypeScript types `never`: the type that
    /// TypeScript gives the result (a `number`, of `c[0]! + 1`) is then of no value that is there.
    pub(super) is_made: bool,
    /// How many functions, each named by another that gives it, it is what they give of.
    pub(super) functions: u8,
}

impl HeldPart {
    /// The part `way`, of TypeScript's type `own`, that a place of an assignment holds at the
    /// type `place`.
    pub(super) fn of_a_place(way: Way, place: TypeId, own: TypeId) -> Self {
        HeldPart {
            way,
            place,
            own,
            holder: Holder::Place,
            is_copied: false,
            is_cast: false,
            is_given: false,
            is_told_there: false,
            is_unsure: false,
            is_made: false,
            functions: 0,
        }
    }

    /// What `call` gives of the type `place`, where TypeScript's is `own`.
    pub(super) fn of_a_call(call: &CallHeld, place: TypeId, own: TypeId) -> Self {
        HeldPart {
            holder: call.holder,
            is_copied: call.is_copied,
            is_given: true,
            is_unsure: call.is_unsure,
            is_made: call.is_made,
            ..HeldPart::of_a_place(Way::new(), place, own)
        }
    }

    /// The same, of a value of which this one's is the part `part`.
    pub(super) fn within(mut self, part: impl Into<Option<Part>>) -> Self {
        self.way = std::iter::once(part.into()).chain(self.way).collect();
        self
    }

    /// The type of the place, where it holds the whole of the value.
    pub(super) fn whole_place(&self) -> Option<TypeId> {
        (self.way.is_empty() && !self.is_copied && !self.is_cast).then_some(self.place)
    }
}

/// What the sites of a program asked.
#[derive(Default)]
pub(super) struct HeldEmpties {
    /// Whether a value with an empty array was given to the place of an assignment that is
    /// more than a statement, or to a variable of no written type: with none, no site has
    /// one to ask for.
    is_any_given: bool,
    /// By type, and whether the types that are not known yet were asked for: whether it has the
    /// type of an empty array literal in it.
    has_one: FxHashMap<(TypeId, bool), bool>,
    /// By variable, or function whose result is asked for: the places that hold a part of
    /// its value; nothing while they are looked for.
    known: FxHashMap<Node, Rc<[HeldPart]>>,
    /// The values that were asked for last where the files are checked, at most [`LAST`], each
    /// with the places of its empty arrays: a site asks for those of a value, and of what that
    /// reads, in turn and more than once.
    last: VecDeque<(Node, Rc<[HeldPart]>)>,
    /// Those that are being followed, one within another.
    following: Vec<Node>,
    /// The one that is to be followed before the others go on.
    awaited: Option<Node>,
    /// Those that take each other's values in a cycle.
    cycles: Cycles,
    /// By type of a value and type of a place: the first with its empty arrays at what the
    /// second says ([`Checker::with_empties_as`]).
    pub(super) filled: FxHashMap<(TypeId, TypeId), Option<TypeId>>,
    /// By call, instance of the function that it calls, and whether only the arguments with no
    /// empty array are asked for: whether that takes them ([`Checker::slot_of_an_argument`]).
    pub(super) taken: FxHashMap<(Node, SignatureId, bool), bool>,
    /// The places that an error of a holder's type was reported at, and the variables whose
    /// values they are in.
    pub(super) apart: FxHashSet<Node>,
    /// The walk of the flow that asks what the tests of an element leave, while it runs.
    pub(super) element_walk: Option<super::empty_reads::ElementWalk>,
    /// The types of objects with a part at the type of its holder ([`Checker::type_around`]).
    pub(super) made_around: FxHashSet<TypeId>,
    /// By operator: what it gives of the empty arrays that its operands read.
    pub(super) operations: FxHashMap<Node, super::operator_uses::Made>,
    /// Whether the checker is asked what an operation is at a holder's type: what the sites within
    /// take is asked by none of them again ([`Checker::asked_apart`]).
    pub(super) is_asking_apart: bool,
    /// Whether an operand is asked what else it is beside what an operator made.
    pub(super) is_asking_beside: bool,
    /// Whether any was made of an element whose array has readers: what it is of is what these
    /// put there, and it may be in all that is known.
    pub(super) is_any_made_of_readers: bool,
    /// The members of a value that the type of a place names, by the types of both.
    pub(super) members: super::empty_members::MembersGiven,
    /// By target of an assignment of a member or an element: what that gives.
    pub(super) gives: FxHashMap<Node, super::empty_reads::Gives>,
    /// Whether what one of them gives is being followed: that of no other is meanwhile.
    pub(super) is_asking_what_is_given: bool,
    /// The reads of what such an assignment gave, where it is not told which value they have.
    pub(super) unsure: FxHashSet<Node>,
    /// The casts that may be of an empty array, or of what was read or made of one.
    pub(super) casts: Vec<Node>,
    /// Those that have an error of a holder's type.
    pub(super) casts_told: FxHashSet<Node>,
    /// Those that the type of a holder does not prove.
    pub(super) unproven: FxHashSet<Node>,
    /// The functions whose flow is past the limit of a walk: no other walk of it is asked.
    pub(super) too_long: FxHashSet<Node>,
    /// The readers of the empty arrays that variables hold.
    pub(super) readers: super::empty_reads::Readers,
}

/// The variables and results that take each other's values in a cycle (`a = c; c = d; d = a;`),
/// while a site asks for one: what is found through one that is being followed may lack some of
/// what that holds, and is asked for again until nothing is added to any.
#[derive(Default)]
struct Cycles {
    /// Whether a site is asking.
    is_asking: bool,
    /// Those that are to be followed by themselves, each for the one before it.
    first: Vec<Node>,
    /// Whether one that is being followed was asked for.
    is_met: bool,
    /// Those that were found since.
    partial: Vec<Node>,
    /// What each was found to hold the last time.
    before: FxHashMap<Node, Rc<[HeldPart]>>,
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
        if matches!(
            place.kind(ast),
            SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
        ) && place.type_(ast).is_nil()
        {
            // (Of `const xs = []`, TypeScript tells the type by what the program adds.)
            // (A loop's has no initializer.)
            let given = past_transparent(ast, place.initializer(ast));
            let is_evolving = place.kind(ast) == SyntaxKind::VariableDeclaration
                && given.is_some()
                && is_empty_array_literal(ast, given);
            self.strict_check.held_empties.is_any_given =
                !is_evolving && self.may_have_an_empty_array(source);
            return;
        }
        let mut around = place.parent(ast);
        let is_a_part = level_of(ast, place).is_some();
        if !is_a_part && (around.is_nil() || !self.is_aliasing_assignment(around)) {
            return;
        }
        let mut is_given_on = false;
        while around.is_some()
            && matches!(
                around.kind(ast),
                SyntaxKind::BinaryExpression | SyntaxKind::ParenthesizedExpression
            )
        {
            // (To a place that may be of no written type: `c = (o = [])`, `this.xs = (o = [])`.)
            is_given_on |=
                around.kind(ast) == SyntaxKind::BinaryExpression && around != place.parent(ast);
            around = around.parent(ast);
        }
        let is_a_statement =
            !is_given_on && around.is_some() && around.kind(ast) == SyntaxKind::ExpressionStatement;
        if !is_a_statement && self.may_have_an_empty_array(source) {
            self.strict_check.held_empties.is_any_given = true;
        }
    }

    /// Whether `value` may have an empty array that a place of an assignment holds, by the
    /// syntax.
    pub(super) fn may_hold_an_empty_array(&self, value: Node) -> bool {
        is_value(self.ast, value) && self.is_any_given() && self.may_be_held_before(value)
    }

    /// Whether the program gives an empty array to anything whose reads are asked for it. (None is
    /// asked for in `pin` mode.)
    pub(super) fn is_any_given(&self) -> bool {
        let held = &self.strict_check.held_empties;
        self.compiler_options.submilli_scope().is_some()
            && !held.is_asking_apart
            && (held.is_any_given || self.is_any_unnamed())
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
        self.strict_check_empties_given(target, (value, steps, None), place, output)
    }

    /// [`Checker::strict_check_empties`] of a `value` that is the argument at a position of a
    /// call, where `argument` says so: of a generic function's parameter, by its type for each
    /// holder of the array ([`Checker::slot_of_an_argument`]).
    pub(super) fn strict_check_empties_given(
        &mut self,
        target: (TypeId, RunOf),
        (value, steps, argument): (Node, &[Step], Option<(Node, i32)>),
        place: (Node, Option<&'static Message>),
        mut output: Option<&mut Vec<Diagnostic>>,
    ) -> Outcome {
        if !self.may_hold_an_empty_array(value) || self.has_no_written_type(place.0, target.0) {
            return Outcome::Held;
        }
        if !self.strict_check.deciding {
            return Outcome::Undecided;
        }
        let (way, is_whole) = self.way_unwritten(steps);
        if !is_whole {
            return Outcome::Held;
        }
        let (target, of) = target;
        let mut fields = Vec::new();
        let (found, target) = match self.function_it_is(value) {
            // (What the function gives to a call by the type of the site.)
            Some(function) => {
                let slot = self.get_non_nullable_type(target);
                let called = self.get_single_call_signature(slot);
                if called.is_nil() {
                    return Outcome::Held;
                }
                let result = self.get_return_type_of_signature(called);
                let found = self.once_followed(|c| c.empties_declared(function).to_vec());
                (found, result)
            }
            None => {
                let of = self.type_of_value(value);
                fields = self.once_followed(|c| c.empties_of_fields(of, &way));
                if of.is_some() && way.is_empty() {
                    fields.extend(self.once_followed(|c| c.empties_of_members_given((of, target))));
                }
                // (Another place that keeps the object sees what its members are given later: a
                // call is past it then.)
                if argument.is_none() && of.is_some() && self.has_an_empty_array(of) {
                    let given = self.parts_given_to(value);
                    let later = self.once_followed(|c| c.empties_of_the_members(&given));
                    fields.extend(later.iter().filter_map(|held| self.part_held(held, &way)));
                }
                (self.empties_at(value), target)
            }
        };
        // (A generic function's argument is of the type that the call infers. An operand of a
        // `??` has its own error.)
        let is_told = self.is_aliasing_assignment(past_transparent(self.ast, value))
            && value.parent(self.ast).kind(self.ast) != SyntaxKind::CallExpression
            || self.is_reported_within(value);
        let mut asked: Vec<(TypeId, HeldPart)> =
            fields.into_iter().map(|held| (target, held)).collect();
        for held in found {
            if is_told && held.is_told_there {
                continue;
            }
            let slot = match argument {
                Some(at) => self.slot_of_an_argument(at, (value, &held), target),
                None => target,
            };
            if let Some(held) = self.part_held(&held, &way) {
                asked.push((slot, held));
            }
        }
        self.leave_arrays_where_inferred(&mut asked, |(_, held)| held, (place.0, argument));
        for (_, held) in &asked {
            self.forget_views(held.holder, place.0);
        }
        let is_any_made = asked.iter().any(|(_, held)| held.is_made);
        // (`flat` takes its `this` at the type that TypeScript infers from it.)
        let access = value.parent(self.ast);
        let is_a_receiver = argument.is_none()
            && access.kind(self.ast) == SyntaxKind::PropertyAccessExpression
            && access.expression(self.ast) == value;
        let is_by_a_made =
            is_any_made && (is_a_receiver || self.is_typed_by_what_was_made(place.0));
        for (slot, held) in asked {
            // (The type of the target is then no more the program's than that of the value.)
            if is_by_a_made && held.is_made && (is_a_receiver || held.way.is_empty()) {
                continue;
            }
            let of_none = self.strict_check_written_nevers(
                (slot, &held),
                (value, argument),
                place,
                output.as_deref_mut(),
            );
            let outcome = match of_none {
                Some(outcome) => outcome,
                None => {
                    let output = output.as_deref_mut();
                    self.relate_held_empty((slot, of), (value, held), place, output)
                }
            };
            if outcome != Outcome::Held {
                return outcome;
            }
        }
        Outcome::Held
    }

    /// Whether `declaration`, or the name of one, is of a variable or a parameter whose type
    /// TypeScript takes from its value: that, `target`, says nothing of the value, whose holders
    /// its reads have ([`Checker::empties_of_a_variable`]).
    fn has_no_written_type(&mut self, declaration: Node, target: TypeId) -> bool {
        let ast = self.ast;
        if self.is_widening_site(declaration) {
            return true;
        }
        let root = get_root_declaration(ast, declaration);
        let is_a_name = root.is_some()
            && matches!(
                declaration.kind(ast),
                SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement
            );
        is_a_name
            && root.kind(ast) == SyntaxKind::VariableDeclaration
            && root.type_(ast).is_nil()
            && !self.is_of_a_type_beside_a_default(declaration, target)
    }

    /// Whether a default is on the way to the name, or the pattern, `element` of a pattern, whose
    /// type `target` is not all the empty array's that the default gives: the pattern's value
    /// says it (`const { z = c } = given()`).
    fn is_of_a_type_beside_a_default(&mut self, element: Node, target: TypeId) -> bool {
        let ast = self.ast;
        let mut around = element;
        while around.kind(ast) == SyntaxKind::BindingElement && around.initializer(ast).is_nil() {
            around = around.parent(ast).parent(ast);
        }
        around.kind(ast) == SyntaxKind::BindingElement && !self.has_an_empty_array(target)
    }

    /// Leaves of `asked` the arrays alone that the places took, where the type of `site`, or of
    /// the parameter of a call's argument, is one that TypeScript inferred from such an array or
    /// beside it: for what is read or made of the array it would have had the type of the place,
    /// had it told that of the array.
    fn leave_arrays_where_inferred<T>(
        &mut self,
        asked: &mut Vec<T>,
        held: impl Fn(&T) -> &HeldPart,
        (site, argument): (Node, Option<(Node, i32)>),
    ) {
        let are_arrays = asked.iter().all(|each| self.is_the_array(held(each)));
        if are_arrays || !self.is_named_in_a_pattern(site) && !self.took_in_a_part(site, argument) {
            return;
        }
        asked.retain(|each| self.is_the_array(held(each)));
    }

    /// Whether `declaration` is a name, or a pattern, in the pattern of a variable of no written
    /// type: TypeScript's type of it has that of a default too.
    fn is_named_in_a_pattern(&self, declaration: Node) -> bool {
        let root = get_root_declaration(self.ast, declaration);
        declaration.kind(self.ast) == SyntaxKind::BindingElement
            && root.kind(self.ast) == SyntaxKind::VariableDeclaration
            && root.type_(self.ast).is_nil()
    }

    /// Whether the type of what `site` gives a value to, the target of an assignment or the
    /// receiver of the call that it is an argument of, is TypeScript's of a value that has a part
    /// of an empty array in it (`const r = [p]; r.push(p);`).
    fn took_in_a_part(&mut self, site: Node, argument: Option<(Node, i32)>) -> bool {
        let ast = self.ast;
        let mut place = match argument {
            Some((call, _)) if call.kind(ast) == SyntaxKind::CallExpression => {
                let Some(receiver) = self.receiver_of(call) else {
                    return false;
                };
                receiver
            }
            None if is_assignment_target(ast, site) => site,
            _ => return false,
        };
        loop {
            place = past_transparent(ast, place);
            place = match place.kind(ast) {
                SyntaxKind::PropertyAccessExpression
                    if past_transparent(ast, place.expression(ast)).kind(ast)
                        == SyntaxKind::ThisKeyword =>
                {
                    let this = self.type_of_value(place.expression(ast));
                    let name = place.name(ast).text_name(ast);
                    let field = if this.is_some() {
                        self.get_property_of_type(this, &name)
                    } else {
                        SymbolId::NIL
                    };
                    return self.is_first_given_a_part(field);
                }
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    place.expression(ast)
                }
                SyntaxKind::CallExpression if self.empties_at(place).is_empty() => {
                    match self.receiver_of(place) {
                        Some(receiver) => receiver,
                        None => return false,
                    }
                }
                SyntaxKind::Identifier => {
                    let symbol = self.get_resolved_symbol(place);
                    return self.is_first_given_a_part(symbol);
                }
                _ => return !self.empties_at(place).is_empty(),
            };
        }
    }

    /// Whether the variable, the parameter or the field `symbol` has no written type, and a part
    /// of an empty array in the value that its declaration gives it.
    fn is_first_given_a_part(&mut self, symbol: SymbolId) -> bool {
        let ast = self.ast;
        if symbol.is_nil() {
            return false;
        }
        let declaration = self.sym(symbol).value_declaration;
        if declaration.is_nil() {
            return false;
        }
        let root = get_root_declaration(ast, declaration);
        matches!(
            root.kind(ast),
            SyntaxKind::VariableDeclaration
                | SyntaxKind::Parameter
                | SyntaxKind::PropertyDeclaration
        ) && root.type_(ast).is_nil()
            && root.initializer(ast).is_some()
            && !self.empties_at(root.initializer(ast)).is_empty()
    }

    /// The function that `value` is, written there with no type of its result.
    pub(super) fn function_of_no_result_type(&self, value: Node) -> Option<Node> {
        let function = past_transparent(self.ast, value);
        (matches!(
            function.kind(self.ast),
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
        ) && returns_as_written(self.ast, function))
        .then_some(function)
    }

    /// See [`Checker::function_of_no_result_type`]; of a name, the function that it surely names.
    /// (A site alone asks: functions that give one another would be followed within each other.)
    pub(super) fn function_it_is(&mut self, value: Node) -> Option<Node> {
        let name = past_transparent(self.ast, value);
        if name.is_nil() || name.kind(self.ast) != SyntaxKind::Identifier {
            return self.function_of_no_result_type(value);
        }
        self.function_named(name)
    }

    /// The function of no written result that `name` surely names, where it is declared alone.
    fn function_named(&mut self, name: Node) -> Option<Node> {
        let ast = self.ast;
        let mut names = self.written_names();
        names.follow_aliases();
        let symbol = self.sure_value(name, &mut names)?;
        let function = self.sym(symbol).value_declaration;
        (function.is_some()
            && function.kind(ast) == SyntaxKind::FunctionDeclaration
            && self.sym(symbol).declarations.len() == 1
            && returns_as_written(ast, function))
        .then_some(function)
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
        if !self.is_any_given() || self.has_no_written_type(error_node, target) {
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
                let mut found = self.empties_left(error_node, value, from);
                self.leave_arrays_where_inferred(&mut found, |held| held, (error_node, None));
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
    pub(super) fn empties_left(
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
        if let Some(&known) = self.strict_check.held_empties.has_one.get(&(ty, asks)) {
            return known;
        }
        let mut met: FxHashSet<TypeId> = FxHashSet::default();
        let mut pending = vec![ty];
        let mut found = false;
        while let Some(ty) = pending.pop() {
            if self.out_of_work() {
                return false;
            }
            if ty.is_nil() || !met.insert(ty) {
                continue;
            }
            // (`never` is what TypeScript reads of an empty array.)
            if self.ty(ty).flags.intersects(TypeFlags::NEVER)
                || self.is_empty_array_literal_type(ty)
            {
                found = true;
                break;
            }
            if met.len() > PARTS {
                break;
            }
            if self
                .ty(ty)
                .flags
                .intersects(TypeFlags::UNION_OR_INTERSECTION)
            {
                pending.extend(self.ty(ty).types_list().iter().copied());
            } else if self.is_array_type(ty) || self.is_tuple_type(ty) {
                pending.extend(self.get_type_arguments(ty).iter().copied());
            } else if asks
                && !self.has_members_of_its_own(ty)
                && self.ty(ty).object_flags.intersects(ObjectFlags::REFERENCE)
            {
                // (Such as the iterator that a method of an array gives.)
                pending.extend(self.get_type_arguments(ty).iter().copied());
            } else if self.has_members_of_its_own(ty) || asks && self.is_an_objects_type(ty) {
                if asks && let Some(unlisted) = self.type_of_the_unlisted(ty) {
                    pending.push(self.without_the_missing(unlisted));
                }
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
        self.strict_check
            .held_empties
            .has_one
            .insert((ty, asks), found);
        found
    }

    /// `ty`, of what an index signature gives: of an `undefined` alone, as TypeScript has the
    /// `T | undefined` of an element of an empty array (`Object.fromEntries`), a `never`.
    pub(super) fn without_the_missing(&self, ty: TypeId) -> TypeId {
        if self.ty(ty).flags.intersects(TypeFlags::UNDEFINED) {
            self.never_type
        } else {
            ty
        }
    }

    /// The type that the object type `ty` gives the members that it does not list, by its index
    /// signature.
    pub(super) fn type_of_the_unlisted(&mut self, ty: TypeId) -> Option<TypeId> {
        let infos = self.get_index_infos_of_type(ty);
        infos.first().map(|&info| self.index_info(info).value_type)
    }

    /// Whether `ty` is of an object literal, or of what a pattern leaves of one.
    fn has_members_of_its_own(&self, ty: TypeId) -> bool {
        self.ty(ty)
            .object_flags
            .intersects(ObjectFlags::OBJECT_LITERAL | ObjectFlags::OBJECT_REST_TYPE)
    }

    /// Whether `ty` is written as the type of an object (`{ v: X }`, `Record<string, X>`), and of
    /// no function.
    fn is_an_objects_type(&mut self, ty: TypeId) -> bool {
        self.ty(ty)
            .object_flags
            .intersects(ObjectFlags::ANONYMOUS | ObjectFlags::MAPPED)
            && !self.is_function_object_type(ty)
    }

    /// Whether `value` may have an array that is written elsewhere, by its syntax.
    fn may_be_held_before(&self, value: Node) -> bool {
        let ast = self.ast;
        let mut pending = vec![value];
        let mut steps = STEPS;
        while let Some(value) = pending.pop() {
            // (A sum of more is asked at each of its operators.)
            let Some(left) = steps.checked_sub(1) else {
                return true;
            };
            steps = left;
            let value = past_transparent(ast, value);
            if value.is_nil() || object_ways(ast, value, &mut pending) {
                continue;
            }
            match value.kind(ast) {
                SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => {
                    if returns_as_written(ast, value) {
                        pending.extend(values_of_returns(ast, value));
                    }
                }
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
                            SyntaxKind::MethodDeclaration if returns_as_written(ast, property) => {
                                pending.extend(values_of_returns(ast, property));
                            }
                            _ => {}
                        }
                    }
                }
                SyntaxKind::Identifier
                | SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
                | SyntaxKind::CallExpression
                | SyntaxKind::NewExpression => return true,
                SyntaxKind::BinaryExpression if self.is_aliasing_assignment(value) => return true,
                SyntaxKind::BinaryExpression
                | SyntaxKind::PrefixUnaryExpression
                | SyntaxKind::PostfixUnaryExpression => {
                    pending.extend(operands_of(ast, value));
                }
                _ => pending.extend(cast_value(ast, value)),
            }
        }
        false
    }

    /// The places that hold an empty array of `value`, a site's.
    pub(super) fn empties_at(&mut self, value: Node) -> Vec<HeldPart> {
        let last = &self.strict_check.held_empties.last;
        if let Some((_, found)) = last.iter().find(|(asked, _)| *asked == value) {
            return found.to_vec();
        }
        let found = self.once_followed(|c| {
            let mut found = Vec::new();
            c.empties_of(value, (&mut { STEPS }, DEPTH), &mut found);
            found
        });
        if self.strict_check.deciding {
            let last = &mut self.strict_check.held_empties.last;
            if last.len() >= LAST {
                last.pop_front();
            }
            last.push_back((value, Rc::from(found.as_slice())));
        }
        found
    }

    /// Those of [`Checker::empties_at`] that the place of an assignment holds.
    pub(super) fn placed_empties_at(&mut self, value: Node) -> Vec<HeldPart> {
        let mut found = self.empties_at(value);
        found.retain(|held| held.holder == Holder::Place);
        found
    }

    /// Forgets what operators made of the elements of arrays with readers, which are of the types
    /// that are put there, once one puts another: and all that was found by way of it.
    pub(super) fn forget_what_was_made(&mut self) {
        let held = &mut self.strict_check.held_empties;
        if !held.is_any_made_of_readers || !held.following.is_empty() {
            return;
        }
        held.is_any_made_of_readers = false;
        held.operations.clear();
        held.known.clear();
        held.last.clear();
        held.members = super::empty_members::MembersGiven::default();
        self.strict_check.met_values.forget_what_is_held();
    }

    /// The call `call` of a site as each holder of an empty array sees it.
    pub(super) fn calls_held_there(&mut self, call: Node) -> Vec<CallHeld> {
        self.once_followed(|c| c.calls_held((call, None), (&mut { STEPS }, DEPTH), None))
    }

    /// What `ask` finds, once the variables and the results that it awaits are followed, and
    /// those of them that take each other's values hold all that any of these does.
    pub(super) fn once_followed<R>(&mut self, ask: impl Fn(&mut Self) -> R) -> R {
        // (A question within another is a part of it.)
        if self.strict_check.held_empties.cycles.is_asking {
            return ask(self);
        }
        self.strict_check.held_empties.cycles = Cycles {
            is_asking: true,
            ..Cycles::default()
        };
        let mut found = self.followed_in_turn(&ask);
        for _ in 1..ROUNDS {
            if !self.is_any_added() {
                break;
            }
            found = self.followed_in_turn(&ask);
        }
        self.strict_check.held_empties.cycles = Cycles::default();
        found
    }

    /// See [`Checker::once_followed`]: what `ask` finds once.
    fn followed_in_turn<R>(&mut self, ask: impl Fn(&mut Self) -> R) -> R {
        loop {
            let mut found = None;
            match self.strict_check.held_empties.cycles.first.last() {
                Some(&declaration) => {
                    self.strict_check.held_empties.known.remove(&declaration);
                    self.empties_declared(declaration);
                }
                None => found = Some(ask(self)),
            }
            let held = &mut self.strict_check.held_empties;
            if let Some(awaited) = held.awaited.take() {
                // (One that is asked for by itself again gives what is known of it, as in a
                // cycle.)
                for &declaration in &held.cycles.first {
                    let before = held.cycles.before.get(&declaration);
                    held.known
                        .entry(declaration)
                        .or_insert_with(|| before.map_or_else(|| Rc::from([]), Rc::clone));
                }
                held.cycles.first.push(awaited);
            } else if let Some(found) = found {
                return found;
            } else {
                held.cycles.first.pop();
            }
        }
    }

    /// Whether the last time that they were followed added anything to what those hold that take
    /// each other's values in a cycle: they are then no longer known, but as what was found
    /// before.
    fn is_any_added(&mut self) -> bool {
        let held = &mut self.strict_check.held_empties;
        let partial = std::mem::take(&mut held.cycles.partial);
        if !std::mem::take(&mut held.cycles.is_met) {
            return false;
        }
        let is_added = partial.iter().any(|declaration| {
            let before: FxHashSet<&HeldPart> = held
                .cycles
                .before
                .get(declaration)
                .map_or_else(FxHashSet::default, |before| before.iter().collect());
            held.known
                .get(declaration)
                .is_some_and(|found| found.iter().any(|part| !before.contains(part)))
        });
        if is_added {
            for declaration in partial {
                if let Some(found) = held.known.remove(&declaration) {
                    held.cycles.before.insert(declaration, found);
                }
            }
        }
        is_added
    }

    /// Whether `call` may be of an empty array that a place holds, its receiver or an argument,
    /// by the syntax.
    pub(super) fn may_be_of_an_empty_array(&self, call: Node) -> bool {
        self.is_any_given()
            && (self
                .receiver_of(call)
                .is_some_and(|receiver| self.may_be_held_before(receiver))
                || call
                    .arguments(self.ast)
                    .iter()
                    .any(|argument| self.may_be_held_before(argument)))
    }

    /// Whether what is found now may not be all: another variable is being followed, or is to be
    /// before the site asks again, or one was asked for while it was.
    pub(super) fn is_following(&self) -> bool {
        let held = &self.strict_check.held_empties;
        !held.following.is_empty()
            || held.awaited.is_some()
            || held.cycles.is_met
            || held.is_asking_beside
    }

    /// Whether what `declaration` declares is being followed.
    pub(super) fn is_being_followed(&self, declaration: Node) -> bool {
        self.strict_check
            .held_empties
            .following
            .contains(&declaration)
    }

    /// The places that hold an empty array of what `declaration` declares: a variable, or a
    /// function whose result is asked for. Nothing where another is awaited.
    pub(super) fn empties_declared(&mut self, declaration: Node) -> Rc<[HeldPart]> {
        let held = &mut self.strict_check.held_empties;
        if let Some(known) = held.known.get(&declaration) {
            held.cycles.is_met |=
                held.following.contains(&declaration) || held.cycles.first.contains(&declaration);
            return Rc::clone(known);
        }
        let nothing: Rc<[HeldPart]> = Rc::from([]);
        if held.following.len() >= WITHIN {
            held.awaited = Some(declaration);
            return nothing;
        }
        held.following.push(declaration);
        let before = held.cycles.before.get(&declaration).unwrap_or(&nothing);
        held.known.insert(declaration, Rc::clone(before));
        let mut found = if is_function_like(self.ast, declaration) {
            self.empties_of_a_result(declaration)
        } else {
            self.empties_of_a_variable(declaration)
        };
        let held = &mut self.strict_check.held_empties;
        held.following.pop();
        let mut met: FxHashSet<HeldPart> = FxHashSet::default();
        found.retain(|part| met.insert(part.clone()));
        if held.awaited.is_some() {
            held.known.remove(&declaration);
            return nothing;
        }
        if held.cycles.is_met {
            held.cycles.partial.push(declaration);
        }
        let found: Rc<[HeldPart]> = Rc::from(found);
        held.known.insert(declaration, Rc::clone(&found));
        found
    }

    /// Adds the places that hold an empty array of `value` to `found`.
    pub(super) fn empties_of(
        &mut self,
        value: Node,
        bounds: (&mut usize, usize),
        found: &mut Vec<HeldPart>,
    ) {
        self.empties_of_what((value, false), bounds, found);
    }

    /// See [`Checker::empties_of`]; of a value that is asked for a part alone, where
    /// `is_of_a_part`, the assignments to its parts are left out: that part asks for its own.
    fn empties_of_what(
        &mut self,
        (value, is_of_a_part): (Node, bool),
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
        if value.is_nil() || found.len() >= PLACES || is_awaiting || self.out_of_work() {
            return;
        }
        let mut ways = Vec::new();
        if object_ways(ast, value, &mut ways) {
            for way in ways {
                let mut inner = Vec::new();
                // (What a part of `m.get("k")!` asks of, it asks of what that reads.)
                let is_of_a_part = is_of_a_part
                    && value.kind(ast) == SyntaxKind::NonNullExpression
                    && self.element_called(past_transparent(ast, way)).is_some();
                let whole = (past_transparent(ast, way), is_of_a_part);
                self.empties_of_what(whole, (&mut *steps, depth), &mut inner);
                match left_by(ast, value, way) {
                    Some(facts) => found.extend(
                        inner
                            .into_iter()
                            .filter_map(|held| self.part_with_facts(held, facts)),
                    ),
                    None => found.append(&mut inner),
                }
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
                let before = found.len();
                let place = value.left(ast);
                if is_pattern(ast, place) {
                    let mut way = Vec::new();
                    self.places_of_a_pattern((place, own), &mut way, (&mut *steps, depth), found);
                } else if let Some(&place) = self.strict_check.assignment_targets.get(&value) {
                    found.push(HeldPart {
                        is_told_there: true,
                        ..HeldPart::of_a_place(Vec::new(), place, own)
                    });
                }
                // (An empty array that is made there, one of these places holds.)
                let mut given = Vec::new();
                self.empties_of(value.right(ast), (steps, depth), &mut given);
                given.retain(|made| {
                    made.holder != Holder::NoOne || !self.is_held_by_one(made, found, before)
                });
                found.append(&mut given);
                let held: Vec<HeldPart> = found.iter().skip(before).cloned().collect();
                found.truncate(before);
                found.extend(self.without_onlookers(held));
            }
            SyntaxKind::BinaryExpression
            | SyntaxKind::PrefixUnaryExpression
            | SyntaxKind::PostfixUnaryExpression
                if !operands_of(ast, value).is_empty() =>
            {
                self.empties_of_an_operation(value, (steps, depth), found);
            }
            SyntaxKind::Identifier => {
                if let Some(known) = self.empties_read(value) {
                    for held in known.iter() {
                        found.extend(self.part_after_tests(value, read_elsewhere(held)));
                    }
                } else if let Some(function) = self.function_named(value) {
                    self.empties_of_a_function_named(function, found);
                }
                let own = self.type_of_value(value);
                if !is_of_a_part && own.is_some() && self.has_an_empty_array(own) {
                    let given = self.members_met(value, None).given;
                    found.extend(self.empties_of_the_members(&given));
                }
            }
            SyntaxKind::CallExpression if self.element_called(value).is_some() => {
                self.empties_of_an_access((value, is_of_a_part), (steps, depth), found);
                self.name_by_the_key(value, found);
            }
            SyntaxKind::NewExpression
                if self.empties_of_entries(value, (&mut *steps, depth), found) => {}
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                if let Some(known) = self.empties_read(value) {
                    found.extend(known.iter().map(read_elsewhere));
                }
                if value.kind(ast) == SyntaxKind::NewExpression {
                    self.empties_of_an_operation(value, (&mut *steps, depth), found);
                }
                self.empties_past_a_question(value, (&mut *steps, depth), found);
                self.empties_of_a_call(value, (steps, depth), found);
                self.name_by_the_key(value, found);
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                let bounds = (&mut *steps, depth);
                self.empties_of_an_access((value, is_of_a_part), bounds, found);
                if value.kind(ast) == SyntaxKind::ElementAccessExpression {
                    self.empties_of_an_operation(value, (steps, depth), found);
                }
            }
            SyntaxKind::ArrayLiteralExpression => {
                self.empties_of_elements(value, (steps, depth), found);
            }
            SyntaxKind::ObjectLiteralExpression => {
                self.empties_of_members(value, (steps, depth), found);
            }
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => {
                if let Some(function) = self.function_of_no_result_type(value) {
                    self.empties_of_a_function(function, found);
                }
            }
            _ => {
                if let Some(operand) = cast_value(ast, value) {
                    self.empties_cast((operand, value), (steps, depth), found);
                }
            }
        }
        found.truncate(PLACES);
    }

    /// See [`Checker::empties_of_what`], of what reads a part of another value.
    fn empties_of_an_access(
        &mut self,
        (value, is_of_a_part): (Node, bool),
        (steps, depth): (&mut usize, usize),
        found: &mut Vec<HeldPart>,
    ) {
        let Some((whole, _)) = self.accessed_within(value) else {
            return;
        };
        let whole = past_transparent(self.ast, whole);
        let mut around = Vec::new();
        let asks = self.asks_its_assignments(value);
        self.empties_of_what((whole, asks), (&mut *steps, depth), &mut around);
        self.empties_of_a_member((value, is_of_a_part), &around, found);
        self.empties_past_a_question(value, (steps, depth), found);
    }

    /// Adds to `found` the declared function `function`, as [`Checker::empties_of_a_function`] does:
    /// of those that give one another, what the last gives through a few alone.
    fn empties_of_a_function_named(&mut self, function: Node, found: &mut Vec<HeldPart>) {
        let mut given = Vec::new();
        self.empties_of_a_function(function, &mut given);
        found.extend(given.into_iter().filter_map(|held| {
            let functions = held.functions.checked_add(1)?;
            (functions <= FUNCTIONS).then_some(HeldPart { functions, ..held })
        }));
    }

    /// Adds to `found` the `undefined` that the chain `chain` gives of an element of an empty array
    /// before a `?.` whose holder's type has one, where TypeScript's type of the chain has none.
    fn empties_past_a_question(
        &mut self,
        chain: Node,
        (steps, depth): (&mut usize, usize),
        found: &mut Vec<HeldPart>,
    ) {
        let ast = self.ast;
        if !is_optional_chain(ast, chain) || !is_outermost_optional_chain(ast, chain) {
            return;
        }
        let mut at = chain;
        while is_optional_chain(ast, at) && at.question_dot_token(ast).is_nil() {
            at = at.expression(ast);
        }
        if !is_optional_chain(ast, at) {
            return;
        }
        let missing = self.undefined_type;
        let before = at.expression(ast);
        let (own, given) = (self.type_of_value(before), self.type_of_value(chain));
        if own.is_nil()
            || given.is_nil()
            || self.is_type_assignable_to(missing, given)
            || self.is_type_assignable_to(missing, own)
        {
            return;
        }
        let mut inner = Vec::new();
        self.empties_of(before, (steps, depth), &mut inner);
        for held in inner {
            if !self.is_an_element(&held) {
                continue;
            }
            let places = self.types_of_an_element(&held, own);
            let may_be_missing = places.into_iter().any(|place| {
                (self.union_members(place).into_iter())
                    .any(|member| self.ty(member).flags.intersects(TypeFlags::NULLABLE))
            });
            if may_be_missing {
                let never = self.never_type;
                found.push(HeldPart {
                    is_given: true,
                    ..HeldPart::of_a_place(Vec::new(), missing, never)
                });
                return;
            }
        }
    }

    /// `found`, the holders of an assignment's value, but for each place that only reads an array
    /// (`readonly T[]`) which one of them writes that its type agrees with: that one says what
    /// the array has.
    fn without_onlookers(&mut self, mut found: Vec<HeldPart>) -> Vec<HeldPart> {
        let mut written: FxHashMap<Way, TypeId> = FxHashMap::default();
        for held in &found {
            if held.holder == Holder::Place
                && self.is_array_type(held.place)
                && !self.is_readonly_array_type(held.place)
            {
                written.insert(held.way.clone(), held.place);
            }
        }
        found.retain(|held| {
            let is_an_onlooker =
                held.holder == Holder::Place && self.is_readonly_array_type(held.place);
            !is_an_onlooker
                || written
                    .get(&held.way)
                    .is_none_or(|&place| !self.is_type_assignable_to(place, held.place))
        });
        found
    }

    /// Whether one of the places of `found` past the first `from` says what the empty array
    /// `made` holds, and may write it.
    fn is_held_by_one(&mut self, made: &HeldPart, found: &[HeldPart], from: usize) -> bool {
        found.iter().skip(from).any(|held| {
            held.holder == Holder::Place
                && self.part_held(held, &made.way).is_some_and(|held| {
                    held.way.is_empty()
                        && self.is_array_type(held.place)
                        && !self.is_readonly_array_type(held.place)
                })
        })
    }

    /// See [`Checker::empties_of`], of the operand `operand` of the cast `cast`: an assignment
    /// written there (`(o = []) as string[]`) gives its place an array that is made for it, and
    /// that holds it under any type that the program names for it, but for one that the cast is
    /// refused of. Of any other value, the program takes the type on itself, as of a variable of
    /// a written type; and of an array that a variable alone holds, the cast is a reader
    /// ([`Checker::strict_check_cast_of_empties`]).
    fn empties_cast(
        &mut self,
        (operand, cast): (Node, Node),
        bounds: (&mut usize, usize),
        found: &mut Vec<HeldPart>,
    ) {
        let named = self.type_of_value(cast);
        // (By way of `unknown`, the program takes the type on itself.)
        if named.is_nil() || self.ty(named).flags.intersects(TypeFlags::ANY_OR_UNKNOWN) {
            return;
        }
        let mut inner = Vec::new();
        self.empties_of(operand, bounds, &mut inner);
        // (A `never` names no type: what the value is, its holder says as before.)
        if self.is_never(named) {
            found.extend(
                inner
                    .iter()
                    .filter(|held| self.is_an_element(held))
                    .cloned(),
            );
            return;
        }
        inner.retain(|held| {
            held.holder == Holder::Place
                && held.is_told_there
                && !held.is_copied
                && !self.ty(held.own).flags.intersects(TypeFlags::NEVER)
                && self.is_cast_to(held, named)
        });
        found.extend(inner.into_iter().map(|held| HeldPart {
            is_cast: true,
            ..held
        }));
    }

    /// Whether the type `ty` of a value lists the member that `part` is, by its name.
    fn is_a_listed_member(&mut self, ty: TypeId, part: &[Option<Part>]) -> bool {
        let [Some(Part::Member(name))] = part else {
            return false;
        };
        ty.is_some() && {
            let object = self.get_apparent_type(ty);
            self.get_property_of_type(object, name).is_some()
        }
    }

    /// The part of its operand that `access` reads: any element, by a number that is not known.
    pub(super) fn part_accessed(&mut self, access: Node) -> Option<Part> {
        let part = self.member_accessed(access);
        if part.is_some() || access.kind(self.ast) != SyntaxKind::ElementAccessExpression {
            return part;
        }
        let key = self.type_of_value(access.argument_expression(self.ast));
        self.ty(key)
            .flags
            .intersects(TypeFlags::NUMBER_LIKE)
            .then_some(Part::Element)
    }

    /// The type of `key`, at which a `Map` has a value or by which a method is called in brackets. In a
    /// file that the program's check has not come to it is not checked, for a name there may be of a
    /// declaration that is typed by what this is a part of: it is that of what is written, of the key
    /// or of the variable that it names, and none of any other.
    pub(super) fn type_of_a_key(&mut self, key: Node) -> TypeId {
        let ast = self.ast;
        if !self.is_in_a_file_to_come(key) {
            return self.type_of_value(key);
        }
        let mut written = past_transparent(ast, key);
        if written.kind(ast) == SyntaxKind::Identifier {
            let mut names = self.written_names();
            let Some(variable) = self.sure_value(written, &mut names) else {
                return TypeId::NIL;
            };
            let declaration = self.sym(variable).value_declaration;
            let is_typed = declaration.is_some()
                && matches!(
                    declaration.kind(ast),
                    SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
                )
                && declaration.type_(ast).is_some();
            if is_typed {
                return self.get_type_of_symbol(variable);
            }
            let Some(value) = self.value_of_variable(written) else {
                return TypeId::NIL;
            };
            written = value;
        }
        let is_a_literal =
            is_string_literal_like(ast, written) || written.kind(ast) == SyntaxKind::NumericLiteral;
        if is_a_literal {
            self.type_of_value(written)
        } else {
            TypeId::NIL
        }
    }

    /// Whether the places of what `access` reads are asked of the assignments that name it
    /// ([`Checker::empties_of_a_member`]), so that what it is a part of need not tell them.
    fn asks_its_assignments(&mut self, access: Node) -> bool {
        let Some((whole, Some(part))) = self.accessed_within(access) else {
            return false;
        };
        // (Of an `at` of an array that may be moved, what it is a part of tells them too, as at the base.)
        if matches!(part, Part::Member(_))
            && is_called_by_its_name(self.ast, access)
            && !self.is_its_variables_own(whole)
        {
            return false;
        }
        let of = self.type_of_value(past_transparent(self.ast, whole));
        self.field_accessed(access).is_some()
            || of.is_some()
                && self
                    .part_type_of_each(of, &part)
                    .is_some_and(|ty| self.has_an_empty_array(ty))
    }

    /// Adds to `found` the places that hold an empty array of what `access`, of a member or an
    /// element, reads of a value whose own are `around`.
    pub(super) fn empties_of_a_member(
        &mut self,
        (access, is_of_a_part): (Node, bool),
        around: &[HeldPart],
        found: &mut Vec<HeldPart>,
    ) {
        let ast = self.ast;
        let Some((whole, part)) = self.accessed_within(access) else {
            return;
        };
        let is_a_call = access.kind(ast) == SyntaxKind::CallExpression;
        let of = self.type_of_value(past_transparent(ast, whole));
        let mut bare = Vec::new();
        let all = around;
        let around = if matches!(part, Some(Part::Value(_))) {
            bare.extend_from_slice(around);
            self.leave_those_of_another(whole, &part, &mut bare);
            bare.as_slice()
        } else {
            around
        };
        let mut moved = around.to_vec();
        let is_by_its_name = is_called_by_its_name(ast, access);
        self.leave_their_positions((whole, is_by_its_name), &mut moved);
        let around = moved.as_slice();
        let part = [part];
        let declared = match &part {
            [Some(part)] if of.is_some() => self.part_type_of_each(of, part),
            _ => None,
        };
        let field = self.field_accessed(access);
        let mut met = if field.is_some() || declared.is_some_and(|ty| self.has_an_empty_array(ty)) {
            self.members_met(access, field)
        } else {
            MetMembers {
                is_as_made: true,
                ..MetMembers::default()
            }
        };
        if is_of_a_part {
            // (What a call puts in the whole of it, its part asks for too; not what it puts in the
            // place of that.)
            met.given.retain(|given| {
                given.part.is_empty()
                    && (put_of(ast, given.place).is_none() || is_put_at_a_key(ast, given.place))
            });
        }
        let mut held = self.empties_of_the_members(&met.given);
        let assigned = held.len();
        if met.is_as_made {
            match field {
                Some(field) => held.extend(self.empties_declared(field).iter().cloned()),
                None => held.extend(self.empties_of_fields(of, &part)),
            }
            let is_listed = self.is_a_listed_member(of, &part);
            // (`length`, or a method of an array, is none of its elements.)
            let is_no_element = matches!(&part, [Some(Part::Member(name))]
                if index_named(self.ast.names.text(name)).is_none())
                && self.is_of_an_array(of);
            for around in around {
                // (`{ [k]: c[0]!, z: "a" }.z` is its own member, and no one that `k` names.)
                let first = around.way.first();
                if !(is_listed && first == Some(&None)
                    || is_no_element && first == Some(&Some(Part::Element)))
                {
                    held.extend(self.part_held(around, &part));
                }
            }
        }
        if is_a_call && self.is_untold_at_its_key(&held, (whole, &part)) {
            held.extend(self.empties_at_another(whole, (&part, all)));
        }
        if is_by_its_name {
            // (What is assigned within a `Map`'s array is at the position that is written: the base does
            // not follow it there.)
            let is_of_a_map = matches!(part, [Some(Part::Value(_))]);
            let past = if is_of_a_map { assigned } else { 0 };
            let held = held.get_mut(past..).unwrap_or_default();
            self.leave_positions_past_a_call(access, held);
        }
        let mut known: FxHashSet<HeldPart> = FxHashSet::default();
        for held in held {
            let held = read_elsewhere(&held);
            if !known.insert(held.clone()) {
                continue;
            }
            if is_a_call {
                found.push(self.or_missing(held));
            } else {
                found.extend(self.part_after_tests(access, held));
            }
        }
        if is_a_call {
            return;
        }
        if let Some(own) = declared {
            found.extend(self.bare_at_its_position(access, &met, own));
        }
        if let Some(declared) = declared {
            found.extend(self.elements_narrowed_by(access, declared));
        }
    }

    /// The places that hold an empty array of what the assignments `given` give a member.
    pub(super) fn empties_of_the_members(&mut self, given: &[GivenThere]) -> Vec<HeldPart> {
        let mut found = Vec::new();
        let mut known: FxHashSet<HeldPart> = FxHashSet::default();
        for given in given {
            let GivenThere {
                place,
                part,
                within,
                is_by_another,
            } = given;
            let is_a_function = is_function_like(self.ast, *place);
            let held = if is_a_function {
                // (By its own name there is what it returns.)
                Rc::from(self.empties_put(*place))
            } else {
                self.empties_declared(*place)
            };
            for held in held.iter() {
                if *is_by_another && self.is_held_by_no_place(*place, held) {
                    continue;
                }
                let Some(held) = self.part_held(held, within) else {
                    continue;
                };
                let held = HeldPart {
                    way: part.iter().chain(&held.way).cloned().collect(),
                    ..read_elsewhere(&held)
                };
                if known.insert(held.clone()) {
                    found.push(held);
                }
            }
        }
        found
    }

    /// The places that hold an empty array of what `value`, a name or a call, reads; none
    /// where it is neither, or what it reads is not surely known.
    pub(super) fn empties_read(&mut self, value: Node) -> Option<Rc<[HeldPart]>> {
        let ast = self.ast;
        if value.is_nil() {
            return None;
        }
        match value.kind(ast) {
            SyntaxKind::Identifier => {
                let declaration = self.variable_named(value)?;
                Some(self.empties_named((value, declaration)))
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
                self.name_by_its_collection(element.expression(ast), &mut inner);
                found.extend(inner.into_iter().filter_map(|held| self.part_spread(held)));
                continue;
            }
            let part = if position < listed {
                self.element_at(position)
            } else {
                Part::Element
            };
            self.empties_of(element, (&mut *steps, depth), &mut inner);
            found.extend(inner.into_iter().map(|held| held.within(part.clone())));
        }
        found.extend(self.made_empty(literal));
    }

    /// The array that `value` makes, where TypeScript's type of it says nothing of its
    /// elements: no one holds it there.
    pub(super) fn made_empty(&mut self, value: Node) -> Option<HeldPart> {
        let own = self.type_of_value(value);
        (own.is_some() && self.is_of_never(own)).then(|| HeldPart {
            holder: Holder::NoOne,
            ..HeldPart::of_a_place(Vec::new(), own, own)
        })
    }

    /// What of `held`, of an array or an iterator, an array has that it is spread in.
    pub(super) fn part_spread(&mut self, mut held: HeldPart) -> Option<HeldPart> {
        if let Some(Some(Part::Value(_))) = held.way.first() {
            return Some(self.within_an_entry(&held).within(Part::Element));
        }
        if let Some(first) = held.way.first_mut() {
            *first = Some(Part::Element);
            return Some(held);
        }
        if held.holder == Holder::NoOne {
            return None;
        }
        if !self.is_never(held.own) && self.is_array_like_type(held.own) {
            held.is_copied = true;
            return Some(held);
        }
        self.element_held(&held)
            .map(|held| held.within(Part::Element))
    }

    /// What of `held`, of what the callback of a `flatMap` returns, the array that this makes has:
    /// what an array that is spread has, or the value itself as an element.
    pub(super) fn part_flattened(&mut self, held: HeldPart) -> Option<HeldPart> {
        let is_of_an_array = match held.way.first() {
            Some(Some(Part::Member(name))) => self.ast.names.text(name).parse::<u32>().is_ok(),
            Some(_) => true,
            None => held.holder == Holder::NoOne || self.is_array_like_type(held.own),
        };
        if is_of_an_array {
            self.part_spread(held)
        } else {
            Some(held.within(Part::Element))
        }
    }

    /// The type of what a loop over a value of the type `ty` has at each step; nil where it is
    /// not iterated.
    pub(super) fn type_of_a_step(&mut self, ty: TypeId) -> TypeId {
        if self.is_array_like_type(ty) {
            return self.element_type(ty, None);
        }
        let sent = self.undefined_type;
        self.get_iterated_type_or_element_type(IterationUse::FOR_OF, ty, sent, Node::NIL, false)
    }

    /// What of `held`, of an array or an iterator, each element is that it gives.
    pub(super) fn element_held(&mut self, held: &HeldPart) -> Option<HeldPart> {
        if let Some(Some(Part::Value(_))) = held.way.first() {
            return Some(self.within_an_entry(held));
        }
        if !held.way.is_empty() {
            return self.part_held(held, &[Some(Part::Element)]);
        }
        if let Some(held) = self.part_of_a_reader(held, Within::Part(Part::Element)) {
            return Some(held);
        }
        let place = self.type_of_a_step(held.place);
        let own = self.type_within(held.own, |c, own| Some(c.type_of_a_step(own)))?;
        (place.is_some() && own.is_some()).then(|| HeldPart {
            place,
            own,
            is_copied: false,
            ..held.clone()
        })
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
                let value = property.expression(ast);
                self.empties_of(value, (&mut *steps, depth), &mut inner);
                for held in inner {
                    if held.way.is_empty() && self.is_never(held.own) {
                        found.extend(self.members_of_an_element(literal, &held, &written));
                    } else {
                        found.extend(self.members_held(held, &written));
                    }
                }
                // (It writes over those of an earlier spread that its type requires.)
                let ty = self.type_of_value(value);
                written.extend(self.surely_spread(ty));
                continue;
            }
            let name = self.name_it_writes(property);
            if name.clone().is_some_and(|name| !written.insert(name)) {
                continue;
            }
            let value = match property.kind(ast) {
                SyntaxKind::PropertyAssignment => property.initializer(ast),
                SyntaxKind::ShorthandPropertyAssignment => property.name(ast),
                SyntaxKind::MethodDeclaration => {
                    if returns_as_written(ast, property) {
                        self.empties_of_a_function(property, &mut inner);
                    }
                    let part = name.map(Part::Member);
                    found.extend(inner.into_iter().map(|held| held.within(part.clone())));
                    continue;
                }
                _ => continue,
            };
            self.empties_of(value, (&mut *steps, depth), &mut inner);
            if inner.is_empty() {
                continue;
            }
            for part in self.parts_it_may_write(property, name) {
                found.extend(inner.iter().cloned().map(|held| held.within(part.clone())));
            }
        }
    }

    /// The parts that `property` of an object literal may write: that of its `name`, each that a
    /// computed one of a few lists, or none that is told.
    fn parts_it_may_write(&mut self, property: Node, name: Option<Name>) -> Vec<Option<Part>> {
        if name.is_none()
            && let Some(key) = self.computed_key(property)
        {
            let names = self.union_members(key);
            let are_told = names.len() <= NAMES
                && names
                    .iter()
                    .all(|&name| self.is_type_usable_as_property_name(name));
            if are_told {
                return names
                    .into_iter()
                    .map(|name| {
                        let name = self.get_property_name_from_type_as_name(name);
                        Some(Part::Member(name))
                    })
                    .collect();
            }
        }
        vec![name.map(Part::Member)]
    }

    /// What of `held`, of an element that TypeScript has as a `never`, the object literal `literal`
    /// has that it is spread in: of the members that its type lists, but those of the names `but`.
    fn members_of_an_element(
        &mut self,
        literal: Node,
        held: &HeldPart,
        but: &FxHashSet<Name>,
    ) -> Vec<HeldPart> {
        let whole = self.type_of_value(literal);
        let mut found = Vec::new();
        for object in self.objects_of(whole) {
            for property in self.get_properties_of_type(object).to_vec() {
                let name = self.sym(property).name.clone();
                if but.contains(&name) {
                    continue;
                }
                let part = Part::Member(name);
                let member = self.part_held(held, &[Some(part.clone())]);
                found.extend(member.map(|member| member.within(part)));
            }
        }
        found
    }

    /// What of `held`, of an object, a copy of its members but those of the names `but` has.
    pub(super) fn members_held(&mut self, held: HeldPart, but: &FxHashSet<Name>) -> Vec<HeldPart> {
        if let Some(first) = held.way.first() {
            let is_left = match first {
                Some(Part::Member(name)) => but.contains(name),
                // (What a `Map` has is no member of it.)
                Some(Part::Value(_)) => true,
                _ => false,
            };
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
                        ..held
                    });
                }
            }
        }
        found
    }

    /// What of `held`, of an array, a new one of its elements from the position `from` on.
    pub(super) fn elements_held(&mut self, mut held: HeldPart, from: usize) -> Vec<HeldPart> {
        if let Some(Some(Part::Value(_))) = held.way.first() {
            return vec![self.within_an_entry(&held).within(Part::Element)];
        }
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
                ..held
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
                let held = HeldPart::of_a_place(Vec::new(), place, own);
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
                found.push(HeldPart::of_a_place(way.clone(), place, own));
            }
            way.pop();
        }
    }

    /// The places that hold an empty array of what `read` reads, a name of the variable, or the
    /// parameter, that `declaration` declares.
    fn empties_named(&mut self, (read, declaration): (Node, Node)) -> Rc<[HeldPart]> {
        let ast = self.ast;
        let root = get_root_declaration(ast, declaration);
        if root.type_(ast).is_some() {
            let symbol = self.get_symbol_of_declaration(declaration);
            let declared = self.get_type_of_symbol(symbol);
            return Rc::from(self.elements_narrowed_by(read, declared));
        }
        if is_var_const(ast, root) || !self.is_assigned_again(declaration) {
            return self.empties_declared(declaration);
        }
        self.empties_met(read, declaration)
    }

    /// The places that hold an empty array of what `place` gives a variable of no written type,
    /// or a class's field: its declaration, a name of its pattern, or the target of an
    /// assignment; and its readers, of one that no place holds.
    fn empties_of_a_variable(&mut self, place: Node) -> Vec<HeldPart> {
        let ast = self.ast;
        let bounds = (&mut { STEPS }, DEPTH);
        let mut found = Vec::new();
        if put_of(ast, place).is_some() {
            return self.empties_put(place);
        }
        let declaration = match place.kind(ast) {
            SyntaxKind::PropertyDeclaration => {
                self.empties_of(place.initializer(ast), bounds, &mut found);
                place
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                self.empties_of_a_target(place, bounds, &mut found);
                let (holder, whole) = self.holder_of_a_member(place);
                if whole.is_some() {
                    self.name_empties((place, holder), whole, &mut found);
                }
                return found;
            }
            // (A variable of a written type holds nothing: `elements_narrowed_by` asks.)
            SyntaxKind::Identifier if value_of_a_typed(ast, place.parent(ast)) == place => {
                let value = place.parent(ast).initializer(ast);
                self.empties_of(value, bounds, &mut found);
                return found;
            }
            SyntaxKind::Identifier => {
                self.empties_of_a_target(place, bounds, &mut found);
                let symbol = self.get_resolved_symbol(place);
                // (Of an exported one, the local symbol has no declaration.)
                let symbol = self.get_export_symbol_of_value_symbol_if_exported(symbol);
                self.sym(symbol).value_declaration
            }
            _ => {
                self.empties_first_given(place, bounds, &mut found);
                place
            }
        };
        if declaration.is_nil() {
            return found;
        }
        let symbol = self.get_symbol_of_declaration(declaration);
        let whole = self.get_type_of_symbol(symbol);
        self.name_empties((place, declaration), whole, &mut found);
        found
    }

    /// Whether something assigns the variable that `declaration` declares after it.
    fn is_assigned_again(&mut self, declaration: Node) -> bool {
        let symbol = self.get_symbol_of_declaration(declaration);
        if get_root_declaration(self.ast, declaration).kind(self.ast) == SyntaxKind::Parameter {
            self.is_symbol_assigned(symbol)
        } else if self.is_parameter_or_mutable_local_variable(symbol) {
            !self.is_never_assigned(symbol)
        } else {
            // (TypeScript marks no assignment of one that is exported, or a script's.)
            self.places_given(declaration)
                .is_none_or(|given| given.places.len() > 1)
        }
    }

    /// Adds the places that hold an empty array of what `declaration` first gives its name.
    fn empties_first_given(
        &mut self,
        declaration: Node,
        (steps, depth): (&mut usize, usize),
        found: &mut Vec<HeldPart>,
    ) {
        let ast = self.ast;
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
                let is_known = matches!(
                    name.kind(ast),
                    SyntaxKind::Identifier | SyntaxKind::NumericLiteral
                ) || is_string_literal_like(ast, name);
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
        let way: Way = inner.iter().rev().cloned().collect();
        let mut held = Vec::new();
        for whole in self.empties_of_the_whole(at, (steps, depth)) {
            held.extend(self.part_held(&whole, &way));
        }
        if at != declaration {
            let of = self.type_taken_apart(at);
            held.extend(self.empties_of_fields(of, &way));
        }
        for held in held {
            match rest {
                None => found.push(held),
                // (A new object of the members it leaves.)
                Some(rest) if rest.parent(ast).kind(ast) == SyntaxKind::ObjectBindingPattern => {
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

    /// The places that hold an empty array of the value that `declaration`, a variable's or a
    /// parameter's of no written type, takes: its initializer's, that of each step of its loop,
    /// or what the call that a callback is given to calls it with.
    fn empties_of_the_whole(
        &mut self,
        declaration: Node,
        (steps, depth): (&mut usize, usize),
    ) -> Vec<HeldPart> {
        let ast = self.ast;
        let mut held = Vec::new();
        let is_a_parameter = declaration.kind(ast) == SyntaxKind::Parameter;
        if !is_a_parameter && declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.type_(ast).is_some()
        {
            return held;
        }
        if declaration.initializer(ast).is_some() {
            self.empties_of(
                declaration.initializer(ast),
                (&mut *steps, depth),
                &mut held,
            );
        }
        if is_a_parameter {
            held.extend(self.empties_of_a_parameter(declaration, (steps, depth)));
            return held;
        }
        let turn = declaration.parent(ast).parent(ast);
        if turn.is_some()
            && turn.kind(ast) == SyntaxKind::ForOfStatement
            && turn.initializer(ast) == declaration.parent(ast)
        {
            let mut iterated = Vec::new();
            self.empties_of(turn.expression(ast), (steps, depth), &mut iterated);
            self.name_by_its_collection(turn.expression(ast), &mut iterated);
            held.extend(iterated.iter().filter_map(|held| self.element_held(held)));
        }
        held
    }

    /// The places that hold an empty array of what the function `declaration` returns.
    fn empties_of_a_result(&mut self, declaration: Node) -> Vec<HeldPart> {
        let (steps, depth) = (&mut { STEPS }, DEPTH);
        let mut found = Vec::new();
        for &value in self.values_given(declaration).iter() {
            self.empties_of(value, (&mut *steps, depth), &mut found);
        }
        self.leave_function(declaration, &mut found);
        found
    }

    /// Whether one of the objects that `ty` is of is an array.
    fn is_of_an_array(&mut self, ty: TypeId) -> bool {
        self.objects_of(ty)
            .into_iter()
            .any(|object| self.is_array_or_tuple_type(object))
    }

    /// What `within` finds in TypeScript's type `own`: of an element of an empty array, a
    /// `never`, there is no more to tell (`const h = w ? c[0]! : { v: "a" }; h.v`).
    fn type_within(
        &mut self,
        own: TypeId,
        within: impl FnOnce(&mut Self, TypeId) -> Option<TypeId>,
    ) -> Option<TypeId> {
        if self.is_never(own) {
            Some(own)
        } else {
            within(self, own)
        }
    }

    /// The part `beyond` of `held`, an element of an array whose elements its readers tell.
    fn part_read_of_a_reader(&mut self, held: &HeldPart, beyond: &[Part]) -> Option<HeldPart> {
        let mut held = HeldPart {
            way: Vec::new(),
            ..held.clone()
        };
        for part in beyond {
            held = self.part_of_a_reader(&held, Within::Part(part.clone()))?;
        }
        Some(held)
    }

    /// The type of the part `path` of what a holder has at the type `place`: of an element, which
    /// TypeScript has as `own` there, that may be of any of several objects, of each.
    pub(super) fn type_at_the_holder(
        &mut self,
        (place, own): (TypeId, TypeId),
        path: &[Part],
    ) -> Option<TypeId> {
        if let Some(found) = self.type_of_the_part(place, path) {
            return Some(found);
        }
        if !self.is_never(own) {
            return None;
        }
        path.iter()
            .try_fold(place, |ty, part| self.part_type_of_each(ty, part))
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
        if let Some(held) = self.part_read_of_a_reader(held, &beyond) {
            return Some(held);
        }
        if beyond == [Part::Element] {
            return self.element_held(&HeldPart {
                way: Vec::new(),
                ..held.clone()
            });
        }
        let own = self.type_within(held.own, |c, own| c.type_of_the_part(own, &beyond))?;
        let own = if held.is_given {
            self.without_the_missing(own)
        } else {
            own
        };
        let place = self.type_at_the_holder((held.place, own), &beyond)?;
        // (An element of a copy is what the array has; a member around a copy is that copy.)
        let is_an_element = self.is_of_an_array(held.own);
        Some(HeldPart {
            way: Vec::new(),
            place,
            own,
            is_copied: held.is_copied && !is_an_element,
            ..held.clone()
        })
    }
}

/// What the way out `way` of `value` leaves of what it may be: of the left operand of a `??`
/// or an `||`, and of a `!`'s.
fn left_by(ast: &Ast, value: Node, way: Node) -> Option<TypeFacts> {
    match value.kind(ast) {
        SyntaxKind::NonNullExpression => Some(TypeFacts::NE_UNDEFINED_OR_NULL),
        SyntaxKind::BinaryExpression if value.left(ast) == way => {
            match value.operator_token(ast).kind(ast) {
                SyntaxKind::QuestionQuestionToken => Some(TypeFacts::NE_UNDEFINED_OR_NULL),
                SyntaxKind::BarBarToken => Some(TypeFacts::TRUTHY),
                _ => None,
            }
        }
        _ => None,
    }
}

/// The field of no written type that `access` names by its private name, of the class around it
/// that has one of that name.
pub(super) fn private_field(ast: &Ast, access: Node) -> Option<Node> {
    if access.kind(ast) != SyntaxKind::PropertyAccessExpression
        || access.name(ast).kind(ast) != SyntaxKind::PrivateIdentifier
    {
        return None;
    }
    let text = access.name(ast).text_name(ast);
    let mut at = access.parent(ast);
    while at.is_some() {
        if is_class_like(ast, at) {
            let members = at.members(ast);
            let named = members.iter().find(|member| {
                let name = member.name(ast);
                name.is_some()
                    && name.kind(ast) == SyntaxKind::PrivateIdentifier
                    && name.text_name(ast) == text
            });
            if let Some(member) = named {
                return is_a_field_of_no_type(ast, member).then_some(member);
            }
        }
        at = at.parent(ast);
    }
    None
}

/// `held`, of a value that is read.
fn read_elsewhere(held: &HeldPart) -> HeldPart {
    HeldPart {
        is_told_there: false,
        ..held.clone()
    }
}
