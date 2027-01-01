//! Which values may be where an object literal of no member is written (row
//! `empty-object-type`, O-26; PRF-403, D-1977).
//!
//! A `{}` written at a site is an object, and its type is assignable to
//! `object`, where a value typed `{}` is not: `const e: {} = 5` holds a number
//! at it. TypeScript gives the literal's own type to other values too, as its
//! unions keep one of two types of the same members:
//!
//! - to what is beside the literal: `h.n ??= {}` is a `h.n` that is there,
//!   `{ q: {}, ...s }` has the `q` of an `s: { q?: {} }`;
//! - to what another holder writes in its place: `ys[0] = 5` after
//!   `{ q: (ys = [{}]) }`;
//! - to a read of a variable of no written type, whatever it holds by then: a
//!   closure's `x = 5`, a member's `x.q = 5`, the `x = e` of another branch.
//!
//! So where the hook of the row takes a literal's own type for an object's and
//! cannot tell the literal from these ([`Checker::note_object_literal`]), the
//! site's value is related again ([`Checker::check_objects`]), at a type that
//! tells each value it may be apart (`values_apart`, [`Telling::Objects`]): a
//! place where a primitive may be is of the type `{}`, and one that only the
//! literal is at keeps the literal's. Only the row's own failure is the site's:
//! the other rows related the value at its own type.
//!
//! This module says what `values_apart` does not: what a literal is of where
//! something else holds it too ([`View`]), and the values of a name, of an
//! `await` and of a member read from what is written there. The values of a
//! name are those that a flow walk of its own finds, each assignment at the type
//! that tells it apart ([`WalkKind::Objects`]).
//!
//! What it does not own: a key that is any of several and may name the literal's
//! member (`{ q: {}, [k]: 5 }`, row `computed-key-over-member`), and a `{}` whose
//! type was widened (`const v = {}`), which the row refuses.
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

use super::WalkKind;
use super::member_variance::UNWIDENED_LITERAL;
use super::object_rewrites::{Given, Rewriter};
use super::object_uses::{Doing, Found, Hold, Link, Part};
use super::pattern_values::{Wanted, is_in_a_pattern, level_of};
use super::relations::{EMPTY_OBJECT_TYPE, Outcome, RunOf, Undecided};
use super::stability::{is_written, written_target};
use super::values_apart::{LEVELS, PlacedNodes};
use super::written_values::{is_value, past_non_null, past_transparent};
use crate::checker::flow::FlowState;
use crate::diagnostics::Message;
use crate::prelude::*;

/// Most names whose assignments are followed one within the other (`x = y`
/// after `y = z`), on the compile stack: past them a name may hold anything.
const NAMES: usize = 64;

/// Most names that one name of a site's value is followed through, each as often as it
/// is told anew: past them a name may hold anything, there and wherever a variable that
/// is being told then is read.
const STEPS: usize = 256;

/// Most times that the reads of one variable are told in part
/// ([`ObjectPlaces::told_in_part`]): past them one that a loop assigns what it holds
/// may hold anything.
const TOLD_IN_PART: usize = 1 << 10;

/// Most types at which other things hold one value: past them a primitive may be
/// written in each part of it.
const VIEWS: usize = 128;

/// Most parts of a type that are looked at for a primitive's place: one of more
/// has it.
const PARTS: usize = 256;

/// Most nodes of the flow that the reads of one variable are followed back
/// through: past them a read may have the value of any assignment.
pub(super) const FLOW_STEPS: usize = 1 << 18;

/// How many calls of a function are looked at for one of [`FLOW_STEPS`].
const CALLS_A_STEP: usize = 8;

/// Most nodes of the flow that are kept of the reads followed back: past them the
/// reads met again are followed anew.
const FLOWS_KEPT: usize = 1 << 20;

/// What a type that tells the parts of a value apart is asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Telling {
    /// The shapes of the operands of a union that dropped one
    /// (`values_apart`).
    Shapes,
    /// Where a value that may be no object is beside an object literal of no
    /// member, or in its place.
    Objects(Places),
}

/// Where the value that is told apart is, besides at its site.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(super) struct Places {
    /// What else holds it: a list of [`ObjectPlaces::views`], none where nothing
    /// does.
    views: Option<usize>,
    /// Whether the site takes the members of the value, and not the value
    /// itself: a spread's.
    pub(super) copied: bool,
    /// Whether a literal's own type is to be `object`, which a union of subtype
    /// reduction drops beside a `{}`: that of a name's assignment.
    pub(super) named: bool,
    /// Whether the site takes a part of the value that no write within it
    /// reaches (`r.q`, of a `q` that is a primitive or has no member): only the
    /// writes made before it are ones of that part.
    pub(super) read: bool,
    /// Whether a primitive in a literal's place is of the type `{}`, whatever it is.
    unnamed: bool,
}

impl Telling {
    /// How the operand of a spread is told, of a literal told so.
    pub(super) fn of_a_copy(self) -> Self {
        match self {
            Self::Shapes => self,
            Self::Objects(places) => Self::Objects(Places {
                copied: true,
                read: false,
                ..places
            }),
        }
    }
}

/// A type at which something else holds a part of a value, or writes one there.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct View {
    /// The part, from the value inwards.
    path: Vec<Part>,
    ty: TypeId,
    /// Whether it may replace the part: that is one of a writable place of what it
    /// holds, or a value of the type is written there.
    written: bool,
    /// Whether it holds a copy of the part: a write of a member of that does not
    /// reach the value, one within the member does.
    of_a_copy: bool,
    /// Whether the site has a copy of the value: so too.
    copied: bool,
}

/// The uses of a variable of no written type, each with the function it is in.
pub(super) struct Uses {
    pub(super) names: Vec<Node>,
    /// The assignments whose target it is.
    pub(super) assigned: Vec<(Node, Node)>,
    /// Its other writes: an update's, and those of a pattern.
    updated: Vec<Node>,
}

/// A use of a variable of no written type that may write a primitive within what it
/// holds.
struct Holder {
    name: Node,
    hold: Hold,
    /// The targets of the assignments whose value it may hold; none where that is
    /// any.
    of: Option<FxHashSet<Node>>,
    /// Whether it holds the value from its assignment on: something around that takes
    /// it too.
    from_the_start: bool,
    /// The access whose assignment it is (`x.q = v`), where it is no more.
    target: Option<Node>,
}

/// What the flow back from a read of a variable meets, up to the assignments that
/// give the value read.
#[derive(Default)]
pub(super) struct FlowBack {
    met: Met,
    /// The targets of these assignments.
    assigned: Vec<Node>,
    /// Whether it reaches the start of the function.
    starts: bool,
    /// Whether it goes on where a function around the name is written: past the last
    /// assignment of the variable, which TypeScript follows there too.
    leaves: bool,
    /// Whether a function may run between them and the read.
    calls: bool,
    /// Whether it meets a test.
    tested: bool,
}

/// A name, or an access of a member, whose values are asked: what each assignment of
/// it is told to be, and the number of the walk that finds them.
struct Asked {
    reference: Node,
    told: Rc<FxHashMap<Node, TypeId>>,
    walk: u32,
}

/// A name whose values are being told.
struct Teller {
    name: Node,
    variable: SymbolId,
    /// The reads told in part that a loop leads from back to it, and to none around
    /// it ([`ObjectPlaces::parts_told`]).
    parts: Vec<(Node, Places)>,
}

/// What the sites of a program ask of its object literals of no member.
#[derive(Default)]
pub(super) struct ObjectPlaces {
    /// The literals that a site took for objects by their own type, where
    /// another value may have it.
    pub(super) noted: PlacedNodes,
    /// The reads of a variable of no written type, whose type may be another value's than a
    /// literal's that it holds ([`Checker::note_automatic_read`]).
    reads: PlacedNodes,
    /// The nodes whose union keeps `object` and dropped a member
    /// ([`Checker::note_object_union`]).
    pub(super) dropped: PlacedNodes,
    /// By type: whether it has `object`, or a literal of no member, as a part.
    with_objects: FxHashMap<TypeId, bool>,
    /// By type of a place: whether it asks for an object ([`Checker::asks_for_objects`]).
    asking: FxHashMap<TypeId, bool>,
    /// By type: what a value of it is told as past a bound
    /// ([`Checker::widened_with_its_rests`]).
    widened: FxHashMap<TypeId, TypeId>,
    views: Vec<Rc<[View]>>,
    views_known: FxHashMap<Rc<[View]>, usize>,
    /// The names whose values are being told, one within the other.
    telling: Vec<Teller>,
    /// Which of these a value met since is, by a loop, whose own answer it so is a part
    /// of: a bit for each, the outermost's the lowest.
    cut: u64,
    /// Whether a name told since in part may hold a primitive in a literal's place, so
    /// that what the loop leads back to may too.
    doubted: bool,
    /// How many names the outermost one was followed through.
    steps: usize,
    /// By variable: how many times a read of it was told a part of what it holds, by a
    /// loop. Each is told anew where it is met again.
    told_in_part: FxHashMap<SymbolId, usize>,
    /// What each of these was told to be, with the names that the loop leads back to
    /// ([`ObjectPlaces::cut`]), for as long as the outermost of them is being told: the
    /// rest of what the read may hold is told there.
    parts_told: FxHashMap<(Node, Places), (Option<TypeId>, u64)>,
    /// By variable: what its uses do with what it holds.
    pub(super) found: FxHashMap<SymbolId, Rc<Found>>,
    /// By variable: whether one that has what it holds may do so
    /// ([`Checker::may_do`]).
    pub(super) doers: FxHashMap<(SymbolId, Doing), bool>,
    /// By function: what runs another in it, each with the flow it starts at.
    calls: FxHashMap<Node, Rc<[Start]>>,
    /// By a use of a variable: where it starts.
    starts: FxHashMap<Node, Start>,
    /// By function: the accesses that it writes, each with the flow it starts at.
    pub(super) written: FxHashMap<Node, Rc<[Start]>>,
    /// By variable: what may write within what it holds by another way to that
    /// ([`Checker::rewriters_of`]).
    pub(super) rewriters: FxHashMap<SymbolId, Rc<[Rewriter]>>,
    /// By variable: the variables whose value it is given, each with what it is of that.
    pub(super) givers: FxHashMap<SymbolId, Rc<[(SymbolId, Link)]>>,
    /// The same by an expression that gives it ([`Checker::given_within`]).
    pub(super) given_within: FxHashMap<Node, Rc<Given>>,
    /// By variable: what may write within what it holds, for those that are given that
    /// ([`Checker::writes_of_a_giver`]).
    pub(super) given_writes: FxHashMap<SymbolId, Rc<[Rewriter]>>,
    /// By variable: each variable that its value may be of ([`Checker::every_giver_of`]).
    pub(super) every_giver: FxHashMap<SymbolId, Rc<[SymbolId]>>,
    /// By variable, whether one of those whose value it is given may do this.
    pub(super) doing_givers: FxHashMap<(SymbolId, Doing), bool>,
    asked: Option<Asked>,
    /// Of the argument that the running site is of, where the spread of a tuple gives
    /// it: its position in that.
    pub(super) position_in_a_spread: Option<usize>,
    walks: u32,
    uses: FxHashMap<SymbolId, Rc<Uses>>,
    /// By variable: the uses of it that may write what it holds.
    holders: FxHashMap<SymbolId, Rc<[Holder]>>,
    /// By read of a variable: the flow back from it, of as many as [`FLOWS_KEPT`] says.
    flows: FxHashMap<Node, Option<Rc<FlowBack>>>,
    flows_kept: usize,
    /// By variable: how many nodes of the flow were met from its reads.
    flow_steps: FxHashMap<SymbolId, usize>,
    /// The same of the flow back to what assigned a member of it
    /// ([`Checker::is_rewritten`]).
    pub(super) steps_to_a_member: FxHashMap<SymbolId, usize>,
}

/// The bit of the name at `position` of those being told ([`ObjectPlaces::cut`]), of
/// which there are at most [`NAMES`].
fn bit_of(position: usize) -> u64 {
    u32::try_from(position)
        .ok()
        .and_then(|position| 1_u64.checked_shl(position))
        .unwrap_or(1)
}

impl ObjectPlaces {
    /// The innermost name being told is told: whether by a part of what it holds.
    fn end_telling(&mut self) -> bool {
        let ended = self.telling.pop();
        for part in ended.into_iter().flat_map(|ended| ended.parts) {
            self.parts_told.remove(&part);
        }
        self.cut &= bit_of(self.telling.len()).wrapping_sub(1);
        self.cut != 0
    }

    /// Keeps what the read `asked` of `variable` was told to be in part.
    fn keep_part(&mut self, variable: SymbolId, asked: (Node, Places), told: Option<TypeId>) {
        let times = self.told_in_part.entry(variable).or_default();
        *times = times.saturating_add(1);
        let outermost = usize::try_from(self.cut.trailing_zeros()).ok();
        if let Some(teller) = outermost.and_then(|at| self.telling.get_mut(at)) {
            teller.parts.push(asked);
            self.parts_told.insert(asked, (told, self.cut));
        }
    }
}

impl Holder {
    /// Whether it may hold the value that the assignment of `target` gives.
    fn holds(&self, target: Node) -> bool {
        self.of.as_ref().is_none_or(|of| of.contains(&target))
    }
}

impl<'a> Checker<'a> {
    /// The hook of row `empty-object-type` took `source`, an object literal's
    /// fresh type, for an object's: the literal is noted, where it is one of no
    /// member that the running site's value does not tell from the other values
    /// there ([`Checker::is_told_from_others`]).
    pub(super) fn note_object_literal(&mut self, source: TypeId) {
        let ast = self.ast;
        let Some(literal) = self.object_literal_of(source) else {
            return;
        };
        let may_be_empty = literal
            .properties(ast)
            .iter()
            .all(|property| property.kind(ast) == SyntaxKind::SpreadAssignment);
        // (`values_apart` tells no element that a loop or an argument's spread takes.)
        let is_taken_apart = self.strict_check.site_values.iter().any(|&value| {
            self.is_looped_over(value)
                || value.is_some() && is_spread_element(ast, argument_written(ast, value))
        });
        if may_be_empty
            && (is_taken_apart
                || !(self.is_written_literal(literal) && self.is_told_from_others(literal)))
        {
            self.strict_check.objects.noted.insert(ast, literal);
        }
    }

    /// The check of `node`, a name of a variable of no written type, gave it the type
    /// `read`: of a union of its assignments' types that keeps `object`, TypeScript drops a
    /// literal's of no member, and so what may be in that one's place.
    pub(super) fn note_automatic_read(&mut self, node: Node, read: TypeId) {
        let mut members = self.union_members(read).into_iter();
        if !members.all(|member| self.ty(member).flags.intersects(TypeFlags::PRIMITIVE)) {
            self.strict_check.objects.reads.insert(self.ast, node);
        }
    }

    /// The union `union` that is made at `node` dropped a member: where it keeps `object`,
    /// that may be a literal's of no member.
    pub(super) fn note_object_union(&mut self, node: Node, union: TypeId) {
        let mut members = self.union_members(union).into_iter();
        if members.any(|member| self.ty(member).flags.intersects(TypeFlags::NON_PRIMITIVE)) {
            self.strict_check.objects.dropped.insert(self.ast, node);
        }
    }

    /// The strict check of the running site's value, of the pin's type `source`
    /// which the rows relate to `target`, where a literal noted
    /// ([`Checker::note_object_literal`]) may be a part of it: whether each value
    /// that may be there is an object where `target` asks for one. Reported at
    /// `place`, as [`Checker::strict_check_at`] reports.
    pub(super) fn check_objects(
        &mut self,
        source: TypeId,
        target: TypeId,
        place: (Node, Node, Option<&'static Message>),
        output: Option<&mut Vec<Diagnostic>>,
    ) -> Outcome {
        let mut told = match self.site_told((source, target), Places::default()) {
            Ok(Some(told)) => told,
            Ok(None) => return Outcome::Held,
            Err(Undecided) => return Outcome::Undecided,
        };
        let kind = RelationKind::Assignable;
        let unhooked = std::mem::replace(&mut self.strict_check.unhooked, true);
        let mut run = self.run_strict(told, target, kind, RunOf::Objects, None, None, None);
        if !run.related && !run.undecided && run.fired.is_none() {
            // (A value that TypeScript refuses there, as a `number`: it is in the
            // place of a literal, so the error names what holds both.)
            told = self.get_widened_type(source);
            run = self.run_strict(told, target, kind, RunOf::Objects, None, None, None);
            // (That type says nothing of a literal's place where the pin left the literal
            // out, and that of a rest is not widened.)
            let unnamed = Places {
                unnamed: true,
                ..Places::default()
            };
            if run.related
                && let Ok(Some(again)) = self.site_told((source, target), unnamed)
            {
                told = again;
                run = self.run_strict(told, target, kind, RunOf::Objects, None, None, None);
            }
        }
        let outcome = match run.fired {
            _ if run.undecided => Outcome::Undecided,
            Some(fired) if !run.related && fired.row == EMPTY_OBJECT_TYPE => {
                let of = (kind, RunOf::Objects);
                self.report_strict_failure((told, target), of, place, &fired, output)
            }
            _ => Outcome::Held,
        };
        self.strict_check.unhooked = unhooked;
        outcome
    }

    /// The type of the running site's value, of the pin's type `source`, that
    /// tells which values may be in a noted literal's place; none where no such
    /// literal may be a part of it, or where that is the pin's: told at `places`, where the
    /// files are checked.
    fn site_told(
        &mut self,
        (source, target): (TypeId, TypeId),
        places: Places,
    ) -> Result<Option<TypeId>, Undecided> {
        if !self.may_share_a_literal(source, target) {
            return Ok(None);
        }
        if !self.strict_check.deciding {
            return Err(Undecided);
        }
        let telling = Telling::Objects(places);
        let values = self.strict_check.site_values.clone();
        let Some(&value) = values.first() else {
            return Ok(None);
        };
        if let Some(told) = self.part_taken_told(value, LEVELS, telling) {
            return Ok(Some(told));
        }
        let argument = argument_written(self.ast, value);
        if argument != value && is_spread_element(self.ast, argument) {
            return Ok(self.argument_spread_told(argument, source, telling));
        }
        let own = self.type_of_value(value);
        let telling = self.told_as_given(value, telling);
        if values.len() == 1 && self.is_the_sites_type(own, source) {
            if is_spread_element(self.ast, value) {
                // (An argument that each element of it is.)
                let spread = value.expression(self.ast);
                let told = self.type_apart(spread, LEVELS, telling.of_a_copy());
                return Ok(told.and_then(|told| self.elements_spread(told)));
            }
            return Ok(self.type_apart(value, LEVELS, telling));
        }
        if self.is_looped_over(value) {
            let read = self.is_flat(value);
            let telling = Telling::Objects(Places { read, ..places });
            let told = self.type_apart(value, LEVELS, telling);
            return Ok(told.and_then(|told| self.elements_spread(told)));
        }
        // (A rest's arguments, packed into an array of the call's; else a part
        // that a pattern takes, asked of its target.)
        if !self.is_array_type(source) && !self.is_tuple_type(source) {
            return Ok(None);
        }
        Ok(self.elements_apart((source, false), &values, LEVELS, telling))
    }

    /// How the running site's `value` is told, of one told as `telling`: a site has the
    /// value of an assignment for the assignment's own (`o = (r = (a = v))`), which each
    /// target on the way holds.
    fn told_as_given(&mut self, value: Node, telling: Telling) -> Telling {
        let ast = self.ast;
        let (mut given, mut telling) = (value, telling);
        while let Telling::Objects(places) = telling {
            let around = given.parent(ast);
            if around.is_nil() {
                break;
            }
            if past_transparent(ast, around) == past_transparent(ast, given) {
                given = around;
            } else if self.is_aliasing_assignment(around) && around.right(ast) == given {
                telling = self.told_as_assigned(around, places);
                given = around;
            } else {
                break;
            }
        }
        telling
    }

    /// The type of an argument of the pin's type `source`, that the spread `argument` of
    /// a tuple gives: of the element at its position there
    /// ([`Checker::position_in_a_spread`]).
    fn argument_spread_told(
        &mut self,
        argument: Node,
        source: TypeId,
        telling: Telling,
    ) -> Option<TypeId> {
        let spread = argument.expression(self.ast);
        let told = self.type_apart(spread, LEVELS, telling.of_a_copy())?;
        let own = self.type_of_value(spread);
        if self.is_tuple_type(own) && self.is_tuple_type(told) {
            let stated = self.get_type_arguments(own).to_vec();
            let told = self.get_type_arguments(told).to_vec();
            if stated.len() == told.len() {
                let position = self.strict_check.objects.position_in_a_spread;
                let mut given = Vec::new();
                for (index, (stated, told)) in stated.into_iter().zip(told).enumerate() {
                    if position.is_none_or(|position| position == index)
                        && self.is_the_sites_type(stated, source)
                    {
                        given.push(told);
                    }
                }
                return (!given.is_empty()).then(|| self.told_apart(&given, telling));
            }
        }
        self.elements_spread(told)
    }

    /// Where among the elements of a tuple that is spread the argument of `args` at
    /// `position` is, which that gives; none of another argument.
    pub(super) fn position_in_a_spread(&self, args: &[Node], position: usize) -> Option<usize> {
        let ast = self.ast;
        let &argument = args.get(position)?;
        let spread = argument_written(ast, argument);
        if spread == argument {
            return None;
        }
        let of_the_spread = |&&before: &&Node| argument_written(ast, before) == spread;
        Some(args.iter().take(position).filter(of_the_spread).count())
    }

    /// Whether a noted literal may be a part of the running site's value, of the
    /// pin's type `source`, or one that the type says nothing of where `target` asks for an
    /// object.
    pub(super) fn may_share_a_literal(&mut self, source: TypeId, target: TypeId) -> bool {
        let ast = self.ast;
        let objects = &self.strict_check.objects;
        let is_noted = !objects.noted.is_empty();
        let is_dropped = !objects.dropped.is_empty();
        if !is_noted && !is_dropped && objects.reads.is_empty() {
            return false;
        }
        let holds_a_literal = is_noted && self.holds_a_literal(source);
        let values = self.strict_check.site_values.clone();
        let values: Vec<Node> = values
            .into_iter()
            .filter(|value| value.is_some())
            .map(|value| argument_written(ast, value))
            .collect();
        // (One that is written elsewhere is a part by a name or a pattern.)
        if holds_a_literal
            && values.iter().any(|&value| {
                let noted = self.strict_check.objects.noted.within(ast, value);
                !noted.is_empty() || self.takes_from_elsewhere(value)
            })
        {
            return true;
        }
        let (given, asked) = (self.may_have_objects(source), self.may_have_objects(target));
        if !given || !asked {
            return false;
        }
        let may_be_told = values.into_iter().any(|value| {
            let taken_of = pattern_around(ast, value);
            let objects = &self.strict_check.objects;
            !objects.reads.within(ast, taken_of).is_empty()
                || !objects.dropped.within(ast, taken_of).is_empty()
                || is_noted && taken_of != value
                || (is_noted || is_dropped) && self.reads_a_declared_part(value)
        });
        // (To ask the type's parts resolves them: where the files are checked.)
        may_be_told
            && (!self.strict_check.deciding
                || self.has_objects(source) && self.asks_for_objects(target))
    }

    /// Whether a value of `ty` may be an object or have one, as its type says without its
    /// parts.
    fn may_have_objects(&self, ty: TypeId) -> bool {
        self.union_members(ty).into_iter().any(|member| {
            !self
                .ty(member)
                .flags
                .intersects(TypeFlags::PRIMITIVE | TypeFlags::ANY_OR_UNKNOWN)
        })
    }

    /// Whether a place of the type `ty` takes an object where a part of it is `object`; of a
    /// generic type that is no array's (`Iterable<object>`), whose parts do not say, it may.
    fn asks_for_objects(&mut self, ty: TypeId) -> bool {
        if let Some(&known) = self.strict_check.objects.asking.get(&ty) {
            return known;
        }
        let asks = self.any_part(
            ty,
            |c, part, _| {
                c.ty(part).flags.intersects(TypeFlags::NON_PRIMITIVE)
                    || c.ty(part).object_flags.intersects(ObjectFlags::REFERENCE)
                        && !c.is_array_type(part)
                        && !c.is_tuple_type(part)
            },
            false,
        );
        self.strict_check.objects.asking.insert(ty, asks);
        asks
    }

    /// Whether `ty` has `object` as a part, or the own type of an object literal of no
    /// member.
    pub(super) fn has_objects(&mut self, ty: TypeId) -> bool {
        if let Some(&known) = self.strict_check.objects.with_objects.get(&ty) {
            return known;
        }
        let has = self.any_part(
            ty,
            |c, part, _| {
                c.ty(part).flags.intersects(TypeFlags::NON_PRIMITIVE)
                    || c.is_of_an_empty_literal(part)
            },
            false,
        );
        self.strict_check.objects.with_objects.insert(ty, has);
        has
    }

    /// Whether `value` reads a variable whose declaration tells what it holds
    /// ([`Checker::is_told_by_its_declaration`]).
    fn reads_a_declared_part(&mut self, value: Node) -> bool {
        self.names_in(value, |c, name| {
            // (To ask the variable's type resolves it: where the files are checked.)
            if c.strict_check.deciding {
                c.is_told_by_its_declaration(name)
            } else {
                c.declaration_that_tells(name).is_some()
            }
        })
    }

    /// Whether a name that `value` has, but in a function or a class, is as `is_so` says.
    fn names_in(&mut self, value: Node, is_so: impl Fn(&mut Self, Node) -> bool) -> bool {
        let ast = self.ast;
        let mut pending = vec![value];
        while let Some(node) = pending.pop() {
            if node.kind(ast) == SyntaxKind::Identifier && is_so(self, node) {
                return true;
            }
            if !is_function_like(ast, node) && !is_class_like(ast, node) {
                node.for_each_child(ast, |child| {
                    pending.push(child);
                    false
                });
            }
        }
        false
    }

    /// Whether `value` is what a `for…of` takes each element of.
    fn is_looped_over(&self, value: Node) -> bool {
        let ast = self.ast;
        let parent = value.parent(ast);
        parent.is_some()
            && parent.kind(ast) == SyntaxKind::ForOfStatement
            && parent.expression(ast) == value
    }

    /// Whether the site's `value` may be of a literal written elsewhere: it is a
    /// target that takes a part of a value, or reads a variable of no written type.
    fn takes_from_elsewhere(&mut self, value: Node) -> bool {
        let ast = self.ast;
        if is_in_a_pattern(ast, value) || self.is_a_loops_target(value) {
            return true;
        }
        self.names_in(value, |c, name| c.reads_automatic_variable(name))
    }

    /// Whether `target` is what a `for…of` assigns each element to.
    fn is_a_loops_target(&self, target: Node) -> bool {
        let ast = self.ast;
        let parent = target.parent(ast);
        parent.is_some()
            && parent.kind(ast) == SyntaxKind::ForOfStatement
            && parent.initializer(ast) == target
    }

    /// The type of what `target`, one that takes a part of a value, may take.
    fn part_taken_told(&mut self, target: Node, depth: usize, telling: Telling) -> Option<TypeId> {
        if !is_in_a_pattern(self.ast, target) && !self.is_a_loops_target(target) {
            return None;
        }
        let taken = self.values_taken(target, Wanted::All)?;
        let rest = rest_of_members(self.ast, target);
        let telling = if rest.is_some() {
            telling.of_a_copy()
        } else {
            telling
        };
        let mut types = Vec::with_capacity(taken.len());
        for part in taken.iter() {
            let own = self.type_of_value(part.value);
            let telling = match telling {
                Telling::Objects(places) if !part.unwritten.is_empty() => {
                    let taken = self.part_of_type(own, &part.unwritten);
                    let read = taken.is_some() && self.is_a_leaf(taken);
                    Telling::Objects(Places { read, ..places })
                }
                _ => telling,
            };
            let told = self.type_apart(part.value, depth, telling).unwrap_or(own);
            let mut ty = self.part_of_type(told, &part.unwritten);
            if ty.is_some()
                && let Some((others, symbol)) = &rest
            {
                ty = self.get_rest_type(ty, others, *symbol);
            }
            if ty.is_some() {
                // (The pin related what is missing, or gave the default.)
                types.push(self.get_type_with_facts(ty, TypeFacts::NE_UNDEFINED));
            }
        }
        if let Some(default) = default_of(self.ast, target) {
            let told = self.type_apart(default, depth, telling);
            types.push(told.unwrap_or_else(|| self.type_of_value(default)));
        }
        (!types.is_empty()).then(|| self.told_apart(&types, telling))
    }

    /// A value begins to be told: whether one before it was cut short, to give to
    /// [`Checker::is_told_whole`].
    pub(super) fn start_telling(&mut self) -> u64 {
        std::mem::take(&mut self.strict_check.objects.cut)
    }

    /// Whether the value told since [`Checker::start_telling`] is told whole: not
    /// by the values of a variable that are being told around it.
    pub(super) fn is_told_whole(&mut self, around: u64) -> bool {
        let objects = &mut self.strict_check.objects;
        let whole = objects.cut == 0;
        objects.cut |= around;
        whole
    }

    /// What is being told ends at a bound, and is not kept.
    pub(super) fn note_cut_short(&mut self) {
        let objects = &mut self.strict_check.objects;
        if !objects.telling.is_empty() {
            objects.cut |= bit_of(0);
        }
    }

    /// The type of `value`, too deep to be told apart: a primitive may be in it. (Not
    /// kept: a shorter way to the value may tell it.)
    pub(super) fn untold_type(&mut self, value: Node, telling: Telling) -> Option<TypeId> {
        if telling == Telling::Shapes {
            return None;
        }
        self.note_cut_short();
        let own = self.type_of_value(value);
        Some(self.widened_with_its_rests(own))
    }

    /// The widened type of a value of `ty`, and of each rest within it, whose type has the
    /// members of a literal and not the mark that widens one.
    pub(super) fn widened_with_its_rests(&mut self, ty: TypeId) -> TypeId {
        self.widened_within(ty, LEVELS)
    }

    /// See [`Checker::widened_with_its_rests`]; `{}`, which is no `object`, of a type of more
    /// than `depth` levels.
    fn widened_within(&mut self, ty: TypeId, depth: usize) -> TypeId {
        if let Some(&widened) = self.strict_check.objects.widened.get(&ty) {
            return widened;
        }
        let widened = self.get_widened_type(ty);
        let mut types = Vec::new();
        for member in self.union_members(widened) {
            let has_a_rest =
                self.any_part(member, |c, part, _| c.is_of_an_empty_literal(part), false);
            types.push(match depth.checked_sub(1) {
                _ if !has_a_rest => member,
                None => self.empty_object_type,
                Some(depth) => self.members_widened(member, depth),
            });
        }
        let widened = match types.as_slice() {
            &[ty] => ty,
            _ => self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL),
        };
        self.strict_check.objects.widened.insert(ty, widened);
        widened
    }

    /// `ty`, with the elements or the members that [`Checker::widened_within`] gives.
    fn members_widened(&mut self, ty: TypeId, depth: usize) -> TypeId {
        if self.is_array_type(ty) || self.is_tuple_type(ty) {
            let element = self.get_index_type_of_type(ty, self.number_type);
            let element = self.widened_within(element, depth);
            return self.create_array_type(element);
        }
        if !self.ty(ty).object_flags.intersects(ObjectFlags::ANONYMOUS) {
            return self.empty_object_type;
        }
        let members = self.symbols.new_table();
        for property in self.get_properties_of_type(ty) {
            let held = self.get_type_of_symbol(property);
            let held = self.widened_within(held, depth);
            let member = self.create_symbol_with_type(property, held);
            let name = self.sym(property).name.clone();
            self.symbols.set(members, &name, member);
        }
        let symbol = self.ty(ty).symbol;
        let infos = self.get_index_infos_of_type(ty);
        self.new_anonymous_type(symbol, members, &[], &[], &infos)
    }

    /// [`Checker::has_its_error`] of the union that `value` makes.
    fn is_a_union_with_its_error(&mut self, value: Node) -> bool {
        let union = self.type_of_value(value);
        self.has_its_error(value, union)
    }

    /// Whether what may be no object in `value` has its error there, where a union of the type
    /// `union` dropped it (D-924). Not of a union that has a literal's type of no member: it
    /// kept what it dropped for that.
    fn has_its_error(&mut self, value: Node, union: TypeId) -> bool {
        self.is_reported_within(value)
            && !self.any_part(union, |c, part, _| c.is_of_an_empty_literal(part), false)
    }

    /// What `value` is told to be, where `values_apart` does not say: an object
    /// literal of no member, and a value that is written nowhere; none of any
    /// other, and within, none where that is the pin's type.
    pub(super) fn object_told(
        &mut self,
        value: Node,
        depth: usize,
        places: Places,
    ) -> Option<Option<TypeId>> {
        let ast = self.ast;
        let told = match value.kind(ast) {
            SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::ConditionalExpression
            | SyntaxKind::BinaryExpression
                if self.is_a_union_with_its_error(value) =>
            {
                None
            }
            SyntaxKind::ObjectLiteralExpression => {
                let ty = self.type_of_value(value);
                if !self.is_of_an_empty_literal(ty) {
                    return None;
                }
                let mut types = self.put_in_its_place(places);
                if types.is_empty() {
                    places.named.then_some(self.non_primitive_type)
                } else {
                    types.push(self.non_primitive_type);
                    Some(self.told_apart(&types, Telling::Objects(places)))
                }
            }
            SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::ConditionalExpression
            | SyntaxKind::BinaryExpression
            | SyntaxKind::NonNullExpression => return None,
            _ if is_const_assertion(ast, value) => return None,
            SyntaxKind::Identifier => self.name_told(value, depth, places),
            SyntaxKind::AwaitExpression => {
                let telling = Telling::Objects(places);
                let promised = self.type_apart(value.expression(ast), depth, telling);
                promised.map(|promised| self.get_awaited_type(promised))
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                self.read_told(value, depth, places)
            }
            _ => None,
        };
        Some(told.filter(|told| told.is_some()))
    }

    /// The type of the member or the element that `access` reads of a value whose
    /// parts are told; none where its type is no literal's.
    fn read_told(&mut self, access: Node, depth: usize, places: Places) -> Option<TypeId> {
        let ast = self.ast;
        let own = self.type_of_value(access);
        if !self.holds_a_literal(own) && !(self.is_of_a_told_name(access) && self.has_objects(own))
        {
            return None;
        }
        let telling = Telling::Objects(Places {
            named: places.named,
            read: self.is_a_leaf(own),
            unnamed: places.unnamed,
            ..Places::default()
        });
        let receiver = past_non_null(ast, access.expression(ast));
        let Some(receiver) = self.type_apart(receiver, depth, telling) else {
            return self.seen_within(own, None, places);
        };
        let names = self.names_read(access);
        let mut types = Vec::new();
        for member in self.union_members(receiver) {
            if !self.ty(member).flags.intersects(TypeFlags::OBJECT) {
                continue;
            }
            let found: Vec<SymbolId> = names
                .iter()
                .map(|name| self.get_property_of_type(member, name))
                .filter(|property| property.is_some())
                .collect();
            if !names.is_empty() && found.len() == names.len() {
                for property in found {
                    types.push(self.get_type_of_symbol(property));
                }
                continue;
            }
            // (Of every key, whichever is read.)
            let element = if self.is_array_type(member) || self.is_tuple_type(member) {
                self.get_index_type_of_type(member, self.number_type)
            } else {
                self.get_index_type_of_type(member, self.string_type)
            };
            if element.is_some() {
                types.push(element);
            }
        }
        if types.is_empty() {
            return None;
        }
        let told = self.told_apart(&types, telling);
        let told = self.told_after_its_tests(access, told, depth);
        let told = self.told_unnamed(own, told, places);
        self.seen_within(own, Some(told), places)
    }

    /// Whether `access` reads a part of what a variable holds whose values are told
    /// ([`Checker::name_told`]).
    fn is_of_a_told_name(&mut self, access: Node) -> bool {
        let ast = self.ast;
        let mut root = access;
        while matches!(
            root.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            root = past_non_null(ast, root.expression(ast));
        }
        root.kind(ast) == SyntaxKind::Identifier
            && (self.reads_automatic_variable(root) || self.is_told_by_its_declaration(root))
    }

    /// The type `told` of a value of the pin's type `own`, where a primitive that is none of
    /// that is to be unnamed ([`Places`]): of the type `{}`.
    fn told_unnamed(&mut self, own: TypeId, told: TypeId, places: Places) -> TypeId {
        if !places.unnamed || self.has_a_primitive(own) || !self.has_a_primitive(told) {
            return told;
        }
        let mut types = vec![self.empty_type_literal_type];
        types.extend(
            self.union_members(told)
                .into_iter()
                .filter(|&member| !self.has_a_primitive(member)),
        );
        self.told_apart(&types, Telling::Objects(places))
    }

    /// The type `told` of what the access `access` reads, as the tests of it before the
    /// read leave it, and an assignment of it where nothing else may write it since
    /// (`x.q = {}`).
    fn told_after_its_tests(&mut self, access: Node, told: TypeId, depth: usize) -> TypeId {
        let ast = self.ast;
        if !self.may_hold_no_object(told) && !self.has_a_primitive(told)
            || access.flow_node(ast).is_nil()
            || is_written(ast, access)
        {
            return told;
        }
        let given = self.assignments_of_a_member(access, depth);
        let objects = &mut self.strict_check.objects;
        objects.walks = objects.walks.wrapping_add(1);
        let asked = Asked {
            reference: access,
            told: Rc::new(given),
            walk: objects.walks,
        };
        let around = objects.asked.replace(asked);
        let ty = self.elaborating_quietly(|c| {
            c.get_flow_type_of_reference_ex(access, told, told, Node::NIL, FlowNodeId::NIL)
        });
        self.strict_check.objects.asked = around;
        ty
    }

    /// The type of what each assignment of the member that `access` reads of a variable
    /// of no written type gives it, by its target: none where something else may write
    /// that.
    fn assignments_of_a_member(&mut self, access: Node, depth: usize) -> FxHashMap<Node, TypeId> {
        let ast = self.ast;
        let mut given = FxHashMap::default();
        let (name, path) = self.part_named(access);
        if name.kind(ast) != SyntaxKind::Identifier || !self.reads_automatic_variable(name) {
            return given;
        }
        let variable = self.get_resolved_symbol(name);
        let own = self.type_of_value(name);
        for holder in self.holders_of(variable).iter() {
            let hold = &holder.hold;
            // (A write of this variable names its place, whatever moves elsewhere.)
            let named = match holder.target {
                Some(target) => Some(self.part_named(target).1),
                None => None,
            };
            let at_its_place = named.as_ref().unwrap_or(&hold.path);
            // (`r.b.q = 5` writes `r.a.q` where the two have one object; and an element at
            // a place that is not known is no reference that the walk meets.)
            let is_on_the_way = at_its_place
                .iter()
                .zip(&path)
                .all(|(held, at)| held.may_be(at));
            let is_of_its_name = path.len() > 1
                && at_its_place
                    .last()
                    .zip(path.last())
                    .is_some_and(|(held, at)| held.may_be(at));
            if !(is_on_the_way || is_of_its_name)
                || !self.is_reached(own, &hold.path, hold.ty, hold.written)
            {
                continue;
            }
            let is_known = at_its_place
                .iter()
                .all(|part| !matches!(part, Part::Element(None) | Part::Member(None)));
            if holder.target.is_none()
                || !is_on_the_way
                || !is_known
                || self.get_control_flow_container(holder.name)
                    != self.get_control_flow_container(name)
            {
                return FxHashMap::default();
            }
        }
        let uses = self.uses_known(variable);
        let reader = self.get_control_flow_container(name);
        let mut functions = uses.assigned.iter().map(|&(_, function)| function);
        let mut updated = uses.updated.iter().copied();
        // (What another function assigns the variable has a member of its own.)
        let is_elsewheres =
            functions.any(|function| function != reader) || updated.any(|at| at != reader);
        if is_elsewheres {
            let back = self.flow_back(name, variable);
            if back.is_none_or(|back| back.calls || back.starts || back.leaves) {
                return given;
            }
        }
        for &name in &uses.names {
            let Some(target) = target_within(ast, name) else {
                continue;
            };
            let assignment = target.parent(ast);
            if self.is_aliasing_assignment(assignment) {
                let value = assignment.right(ast);
                let telling = Telling::Objects(Places {
                    named: true,
                    ..Places::default()
                });
                let told = self.type_apart(value, depth, telling);
                let ty = told.unwrap_or_else(|| self.type_of_value(value));
                given.insert(target, ty);
            }
        }
        if !given.is_empty() && self.is_rewritten(access, (name, variable), &path) {
            return FxHashMap::default();
        }
        given
    }

    /// The name that `access` reads or writes a part of, past every access, and where in
    /// what that holds the part is.
    pub(super) fn part_named(&mut self, access: Node) -> (Node, Vec<Part>) {
        let ast = self.ast;
        let mut path = Vec::new();
        let mut name = past_non_null(ast, access);
        while matches!(
            name.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            path.push(self.accessed_part(name));
            name = past_non_null(ast, past_transparent(ast, name.expression(ast)));
        }
        path.reverse();
        (name, path)
    }

    /// The type of a value of the pin's type `own`, `told` what it is, held at
    /// `places` too, whose own places are not followed: with what these may put in
    /// its place, and its widened type where they may write within it.
    fn seen_within(&mut self, own: TypeId, told: Option<TypeId>, places: Places) -> Option<TypeId> {
        if places.views.is_none() {
            return told;
        }
        if !self.is_a_leaf(own) {
            let views = self.held_at(places);
            let mut views = views.iter();
            let writes = views.any(|view| self.is_reached(own, &view.path, view.ty, view.written));
            return if writes {
                Some(self.get_widened_type(own))
            } else {
                told
            };
        }
        let mut types = self.put_in_its_place(places);
        if types.is_empty() {
            return told;
        }
        types.push(told.unwrap_or(own));
        Some(self.told_apart(&types, Telling::Objects(places)))
    }

    /// Whether what writes a value of `ty` in the part at `path` of a value of `own`
    /// (where it is `written`), or holds that at it, may write a primitive where an
    /// object literal of no member is.
    pub(super) fn is_reached(
        &mut self,
        own: TypeId,
        path: &[Part],
        ty: TypeId,
        written: bool,
    ) -> bool {
        let mut at = own;
        for part in path {
            match self.part_type_held(at, part) {
                Some((held, _)) => at = held,
                None => break,
            }
        }
        let is_there = self.any_part(at, |c, part, _| c.is_of_an_empty_literal(part), false);
        is_there
            && if written {
                self.any_part(ty, |c, part, _| c.takes_a_primitive(part), false)
            } else {
                self.writes_a_primitive(ty)
            }
    }

    /// The type of what the name `name` may hold where it is read, of a variable
    /// of no written type; none of another name, and where that is the pin's.
    fn name_told(&mut self, name: Node, depth: usize, places: Places) -> Option<TypeId> {
        let own = self.type_of_value(name);
        let is_of_its_assignments = self.reads_automatic_variable(name);
        if !(is_of_its_assignments || self.is_told_by_its_declaration(name))
            || !self.holds_a_literal(own) && !self.has_objects(own)
        {
            return None;
        }
        let variable = self.get_resolved_symbol(name);
        let objects = &mut self.strict_check.objects;
        let mut told = objects.telling.iter();
        if let Some(position) = told.position(|teller| teller.name == name) {
            objects.cut |= bit_of(position);
            return self.seen_within(own, None, places);
        }
        let asked = (name, places);
        if let Some(&(told, cut)) = objects.parts_told.get(&asked) {
            objects.cut |= cut;
            return told;
        }
        if objects.telling.is_empty() {
            objects.steps = 0;
        }
        objects.steps = objects.steps.saturating_add(1);
        if objects.steps > STEPS {
            for teller in &objects.telling {
                objects.told_in_part.insert(teller.variable, usize::MAX);
            }
        }
        let in_part = objects.told_in_part.get(&variable);
        if objects.telling.len() >= NAMES
            || objects.steps > STEPS
            || in_part.is_some_and(|&times| times > TOLD_IN_PART)
        {
            return self.untold_type(name, Telling::Objects(places));
        }
        let read = places.read || places.copied && self.is_flat(name);
        let places = Places {
            copied: false,
            named: true,
            read,
            ..places
        };
        let objects = &mut self.strict_check.objects;
        objects.telling.push(Teller {
            name,
            variable,
            parts: Vec::new(),
        });
        let doubted = std::mem::take(&mut objects.doubted);
        let back = self.flow_back(name, variable);
        let told = self.assignments_told((name, variable), &back, depth, places);
        let objects = &mut self.strict_check.objects;
        let in_part = objects.end_telling();
        objects.doubted = doubted || in_part && objects.doubted;
        let telling = Telling::Objects(places);
        let mut types = Vec::new();
        types.extend(self.written_at_a_call(name, variable, &told, &back));
        types.push(self.type_assigned(name, &told, &back, (telling, in_part)));
        let told = self.told_apart(&types, telling);
        let told = Some(self.told_unnamed(own, told, places));
        if in_part {
            self.strict_check.objects.keep_part(variable, asked, told);
        }
        told
    }

    /// The type of what the assignments `told` give `name`, of the flow `back`: of
    /// all they give, or, where that has a primitive that a test before the name may
    /// leave out, by a flow walk, but for a name that is told in part.
    fn type_assigned(
        &mut self,
        name: Node,
        told: &Rc<FxHashMap<Node, TypeId>>,
        back: &Option<Rc<FlowBack>>,
        (telling, in_part): (Telling, bool),
    ) -> TypeId {
        let is_followed = back.as_ref().is_some_and(|back| {
            let mut assigned = back.assigned.iter();
            assigned.all(|target| told.contains_key(target))
        });
        let is_tested = back.as_ref().is_none_or(|back| back.tested);
        if is_followed || in_part {
            let mut types: Vec<TypeId> = told.values().copied().collect();
            types.sort_unstable();
            let is_told = in_part
                || !is_tested
                || !types.iter().any(|&ty| {
                    self.may_hold_no_object(ty)
                        || self
                            .union_members(ty)
                            .into_iter()
                            .any(|member| self.ty(member).flags.intersects(TypeFlags::PRIMITIVE))
                });
            if is_told && !types.is_empty() {
                return self.told_apart(&types, telling);
            }
        }
        self.type_by_its_walk(name, told)
    }

    /// The type of `name` by a flow walk in which each assignment of it is of its
    /// type in `told`.
    fn type_by_its_walk(&mut self, name: Node, told: &Rc<FxHashMap<Node, TypeId>>) -> TypeId {
        let objects = &mut self.strict_check.objects;
        objects.walks = objects.walks.wrapping_add(1);
        let asked = Asked {
            reference: name,
            told: Rc::clone(told),
            walk: objects.walks,
        };
        let around = objects.asked.replace(asked);
        let ty = self.check_again(name, None);
        self.strict_check.objects.asked = around;
        ty
    }

    /// The walk that a question of the values of `reference` is
    /// ([`Checker::hook_walk_before_tests`]).
    pub(super) fn walk_of_objects(&self, reference: Node) -> Option<WalkKind> {
        let asked = self.strict_check.objects.asked.as_ref()?;
        (asked.reference == reference).then_some(WalkKind::Objects(asked.walk))
    }

    /// Row `empty-object-type` (O-26): the type of what the assignment of `node`
    /// gives the reference of the walk `f`, a variable of no written type or a member
    /// of one, in the walk that asks which values it may have; of a member, the type
    /// that is asked of where the assignment is not told. None in any other walk, and
    /// where that is the pin's.
    #[inline]
    pub(crate) fn hook_told_assignment(&self, f: &FlowState<'a>, node: Node) -> Option<TypeId> {
        if !matches!(f.walk, WalkKind::Objects(_)) {
            return None;
        }
        let asked = self.strict_check.objects.asked.as_ref()?;
        let told = asked.told.get(&node).copied();
        told.or((f.reference_kind != SyntaxKind::Identifier).then_some(f.declared_type))
    }

    /// Row `empty-object-type` (O-26): the type that is asked of, in the walk that asks
    /// which values the reference of `f` may have, where the assignment of `node` gives
    /// what that is a part of: past a `!` too (`t = [r]`, of `t[0]!.q`), which the pin's
    /// comparison stops at, so that what `t[0]!.q = {}` gave before would be the value of
    /// the new one. None in any other walk.
    #[inline]
    pub(crate) fn hook_told_around_assignment(
        &mut self,
        f: &FlowState<'a>,
        node: Node,
    ) -> Option<TypeId> {
        if !matches!(f.walk, WalkKind::Objects(_)) {
            return None;
        }
        let ast = self.ast;
        let mut source = f.reference;
        while matches!(
            source.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            source = past_non_null(ast, past_transparent(ast, source.expression(ast)));
            if self.is_matching_reference(source, node) {
                return Some(f.declared_type);
            }
        }
        None
    }

    /// Row `empty-object-type` (O-26): how the walk `f` makes the union of what the ways into a
    /// join give, which the pin makes by `reduction`. In the walk that asks which values the
    /// reference may have each is kept: the pin has an object literal's `{}` and a `{}` that
    /// may be a number as subtypes of each other, and keeps one of the two.
    #[inline]
    pub(crate) fn hook_union_of_told(
        f: &FlowState<'a>,
        reduction: UnionReduction,
    ) -> UnionReduction {
        if matches!(f.walk, WalkKind::Objects(_)) {
            UnionReduction::LITERAL
        } else {
            reduction
        }
    }

    /// The uses of the variable `variable` in its scope, but its declaration.
    pub(super) fn uses_known(&mut self, variable: SymbolId) -> Rc<Uses> {
        if let Some(known) = self.strict_check.objects.uses.get(&variable) {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let data = self.sym(variable);
        let (declaration, text) = (data.value_declaration, data.name.clone());
        let mut uses = Uses {
            names: Vec::new(),
            assigned: Vec::new(),
            updated: Vec::new(),
        };
        if declaration.is_some() {
            let scope = get_enclosing_block_scope_container(ast, declaration);
            for name in self.named_within(scope, &text) {
                // (A name that declares another variable is resolved to none.)
                if !self.is_a_use(name) || self.get_resolved_symbol(name) != variable {
                    continue;
                }
                uses.names.push(name);
                let function = self.get_control_flow_container(name);
                if let Some(assignment) = self.assignment_of(name) {
                    uses.assigned.push((assignment, function));
                } else if is_written(ast, name) {
                    uses.updated.push(function);
                }
            }
        }
        let uses = Rc::new(uses);
        let known = &mut self.strict_check.objects.uses;
        known.insert(variable, Rc::clone(&uses));
        uses
    }

    /// The type of what each assignment of `variable` gives it (`x = v`), by its
    /// target, where a literal is a part of it: each value held at `places`, and at
    /// the uses of the variable that hold it where `name` reads it, of the flow
    /// `back`.
    fn assignments_told(
        &mut self,
        (name, variable): (Node, SymbolId),
        back: &Option<Rc<FlowBack>>,
        depth: usize,
        places: Places,
    ) -> Rc<FxHashMap<Node, TypeId>> {
        let ast = self.ast;
        let holders = self.holders_of(variable);
        let before: Vec<bool> = holders
            .iter()
            .map(|holder| {
                !places.read
                    || holder.from_the_start
                    || self.is_before(holder.name, (name, variable), back)
            })
            .collect();
        let places = Places {
            read: false,
            ..places
        };
        let mut told = FxHashMap::default();
        let mut circular = Vec::new();
        let reader = self.get_control_flow_container(name);
        let uses = self.uses_known(variable);
        let own = self.type_of_value(name);
        let mut is_doubted = holders
            .iter()
            .map(|holder| &holder.hold)
            .any(|hold| self.is_reached(own, &hold.path, hold.ty, hold.written))
            || uses.updated.iter().any(|&function| function != reader);
        // (One that gives the name no value tells nothing of it.)
        let mut assigned: Vec<Node> = Vec::new();
        if let Some(back) = back {
            assigned.extend(back.assigned.iter());
        }
        let all = back.is_none();
        let is_elsewheres = |back: &FlowBack| !back.leaves && (back.calls || back.starts);
        if all || back.as_deref().is_some_and(is_elsewheres) {
            let given = uses.assigned.iter();
            let given = given.filter(|&&(_, function)| all || function != reader);
            assigned.extend(given.map(|&(assignment, _)| assignment.left(ast)));
        }
        // (A variable that its declaration tells is of that one's value, wherever it is read.)
        let declared = self.declaration_that_tells(name);
        if let Some(declaration) = declared
            && !assigned.contains(&declaration)
            && back
                .as_ref()
                .is_none_or(|back| back.starts || back.assigned.is_empty())
        {
            assigned.push(declaration);
        }
        for target in assigned {
            let is_elsewhere = self.get_control_flow_container(target) != reader;
            let held = holders.iter().zip(&before);
            let held = held.filter(|&(holder, &before)| before && holder.holds(target));
            let held = self.seen_at(places, held.map(|(holder, _)| &holder.hold), own);
            let assignment = target.parent(ast);
            let held = Telling::Objects(held);
            let around = self.start_telling();
            let (value, ty) = if declared == Some(target) {
                let told = self.declaration_told(target, depth, held);
                (name, told)
            } else if !is_in_a_pattern(ast, target) && self.is_aliasing_assignment(assignment) {
                let value = assignment.right(ast);
                (value, self.type_apart(value, depth, held))
            } else {
                let taken = self.part_taken_told(target, depth, held);
                (target, taken)
            };
            if self.strict_check.objects.cut != 0 {
                circular.push((target, value));
            }
            self.strict_check.objects.cut |= around;
            let given = match ty {
                Some(_) if self.has_its_error(value, own) => self.type_of_value(value),
                Some(ty) => ty,
                None if value == target => continue,
                None => self.type_of_value(value),
            };
            // (A function reads the variable itself so: it may give what it holds.)
            let given = if self.ty(given).flags.intersects(TypeFlags::ANY_OR_UNKNOWN) {
                circular.push((target, name));
                let own = self.type_of_value(name);
                self.get_widened_type(own)
            } else {
                given
            };
            is_doubted |=
                self.may_hold_no_object(given) || is_elsewhere && self.has_a_primitive(given);
            told.insert(target, given);
        }
        // (A value that is one of the name's own, by a loop, `x = x ?? v`, is what
        // the other assignments give, here and of each name on the way.)
        is_doubted |= self.strict_check.objects.doubted;
        self.strict_check.objects.doubted = is_doubted;
        for (target, value) in circular.into_iter().filter(|_| is_doubted) {
            let own = self.type_of_value(value);
            told.insert(target, self.get_widened_type(own));
        }
        Rc::new(told)
    }

    /// Whether a value of `ty`, or a part of it that an object literal wrote, may be
    /// a primitive where its type has no member.
    fn may_hold_no_object(&mut self, ty: TypeId) -> bool {
        self.any_part(ty, |c, part, _| c.may_be_no_object(part), true)
    }

    /// Whether what holds a value at the type `ty` may write a primitive within it:
    /// a writable place there takes one. (One of `unknown` lists no such place.)
    pub(super) fn writes_a_primitive(&mut self, ty: TypeId) -> bool {
        self.any_part(
            ty,
            |c, part, is_writable| is_writable && c.takes_a_primitive(part),
            false,
        )
    }

    /// Whether a place of the type `ty` takes a primitive, but `null` and
    /// `undefined`.
    pub(super) fn takes_a_primitive(&mut self, ty: TypeId) -> bool {
        let ty = self.get_base_constraint_or_type(ty);
        self.union_members(ty).into_iter().any(|member| {
            self.ty(member).flags.intersects(TypeFlags::ANY_OR_UNKNOWN)
                || self.has_a_primitive(member)
                || self.may_be_no_object(member)
        })
    }

    /// Whether a member of `ty`, or of an element or a member of one at any level
    /// (of an object literal's alone, where `of_literals`), is as `is_so` says,
    /// which takes too whether it is a writable place's within `ty`; also where
    /// these are more than [`PARTS`].
    pub(super) fn any_part(
        &mut self,
        ty: TypeId,
        is_so: impl Fn(&mut Self, TypeId, bool) -> bool,
        of_literals: bool,
    ) -> bool {
        let mut seen = FxHashSet::default();
        let ty = self.get_base_constraint_or_type(ty);
        let members = self.union_members(ty);
        let mut pending: Vec<_> = members.into_iter().map(|part| (part, false)).collect();
        while let Some(asked) = pending.pop() {
            if !seen.insert(asked) {
                continue;
            }
            let (part, is_writable) = asked;
            if seen.len() > PARTS || is_so(self, part, is_writable) {
                return true;
            }
            if self.is_array_type(part) || self.is_tuple_type(part) {
                let element = self.get_index_type_of_type(part, self.number_type);
                let is_writable = !self.is_a_readonly_list(part);
                let elements = self.union_members(element);
                pending.extend(elements.into_iter().map(|part| (part, is_writable)));
            } else if self.ty(part).flags.intersects(TypeFlags::OBJECT)
                && (!of_literals || self.object_literal_of(part).is_some())
            {
                for property in self.get_properties_of_type(part) {
                    if self
                        .sym(property)
                        .flags
                        .intersects(SymbolFlags::METHOD | SymbolFlags::PROTOTYPE)
                    {
                        continue;
                    }
                    let is_writable = !self.is_readonly_symbol(property);
                    let held = self.get_type_of_symbol(property);
                    let held = self.union_members(held);
                    pending.extend(held.into_iter().map(|part| (part, is_writable)));
                }
                for key in [self.string_type, self.number_type] {
                    let info = self.get_index_info_of_type(part, key);
                    if info.is_some() {
                        let info = self.index_info(info);
                        let (held, is_writable) = (info.value_type, !info.is_readonly);
                        let held = self.union_members(held);
                        pending.extend(held.into_iter().map(|part| (part, is_writable)));
                    }
                }
            }
        }
        false
    }

    /// Whether `ty`, an array's or a tuple's, is a read-only one.
    fn is_a_readonly_list(&mut self, ty: TypeId) -> bool {
        if self.is_tuple_type(ty) {
            self.target_tuple_type(ty).readonly
        } else {
            self.is_readonly_array_type(ty)
        }
    }

    /// Whether a value of `ty` may be a primitive, but `null` and `undefined`.
    fn has_a_primitive(&self, ty: TypeId) -> bool {
        self.union_members(ty).into_iter().any(|member| {
            let flags = self.ty(member).flags;
            flags.intersects(TypeFlags::PRIMITIVE) && !flags.intersects(TypeFlags::NULLABLE)
        })
    }

    /// The assignment (`x = v`, `x ??= v`) whose target the name `name` is.
    pub(super) fn assignment_of(&self, name: Node) -> Option<Node> {
        let ast = self.ast;
        let target = written_target(ast, name);
        let assignment = target.parent(ast);
        (assignment.is_some()
            && self.is_aliasing_assignment(assignment)
            && assignment.left(ast) == target)
            .then_some(assignment)
    }

    /// The types of what the functions that `name` is not read in may have
    /// assigned to its variable since the assignment that its type is of, where a
    /// call was made since: each of its type in `told`, and `{}` for a primitive.
    fn written_at_a_call(
        &mut self,
        name: Node,
        variable: SymbolId,
        told: &FxHashMap<Node, TypeId>,
        back: &Option<Rc<FlowBack>>,
    ) -> Vec<TypeId> {
        let ast = self.ast;
        let reader = self.get_control_flow_container(name);
        let mut types = Vec::new();
        if back.as_ref().is_some_and(|back| !back.calls || back.leaves) {
            return types;
        }
        let uses = self.uses_known(variable);
        // (An update's number, or a part of what a pattern takes apart.)
        let is_updated = |&function: &Node| back.is_none() || function != reader;
        if uses.updated.iter().any(is_updated) {
            types.push(self.empty_type_literal_type);
        }
        for &(assignment, function) in &uses.assigned {
            if function == reader {
                continue;
            }
            let ty = match told.get(&assignment.left(ast)) {
                Some(&ty) => ty,
                None => self.type_of_value(assignment.right(ast)),
            };
            for member in self.union_members(ty) {
                if self.has_a_primitive(member) {
                    types.push(self.empty_type_literal_type);
                } else if !self.ty(member).flags.intersects(TypeFlags::NULLABLE) {
                    types.push(member);
                }
            }
        }
        types
    }

    /// The flow back from the read `name` of `variable`; none where it is too long
    /// to follow ([`FLOW_STEPS`]).
    fn flow_back(&mut self, name: Node, variable: SymbolId) -> Option<Rc<FlowBack>> {
        if let Some(known) = self.strict_check.objects.flows.get(&name) {
            return known.clone();
        }
        let back = self.find_flow_back(name, variable).map(Rc::new);
        let nodes = back.as_ref().map_or(1, |back| back.met.len());
        let objects = &mut self.strict_check.objects;
        objects.flows_kept = objects.flows_kept.saturating_add(nodes);
        if objects.flows_kept > FLOWS_KEPT {
            objects.flows.clear();
            objects.flows_kept = nodes;
        }
        objects.flows.insert(name, back.clone());
        back
    }

    /// See [`Checker::flow_back`].
    fn find_flow_back(&mut self, name: Node, variable: SymbolId) -> Option<FlowBack> {
        let ast = self.ast;
        let met = &self.strict_check.objects.flow_steps;
        let mut steps = met.get(&variable).copied().unwrap_or(0);
        let is_last = self.is_past_last_assignment(variable, name);
        let declared = self.declaration_that_tells(name);
        let mut back = FlowBack::default();
        let mut f = FlowState {
            reference: name,
            ..FlowState::default()
        };
        let mut pending = vec![(name.flow_node(ast), false)];
        while let Some((flow, is_turned)) = pending.pop() {
            if flow.is_nil() {
                continue;
            }
            let (is_to_follow, is_new) = back.met.meets(flow, is_turned);
            if !is_to_follow {
                continue;
            }
            steps = steps.saturating_add(usize::from(is_new));
            if steps > FLOW_STEPS {
                break;
            }
            let mut guard = None;
            let data = self.flow_data(&mut f, flow, &mut guard);
            back.tested |= data
                .flags
                .intersects(FlowFlags::CONDITION | FlowFlags::SWITCH_CLAUSE);
            if data.flags.intersects(FlowFlags::START) {
                if is_last && data.node.is_some() {
                    back.leaves = true;
                    pending.push((data.node.flow_node(ast), is_turned));
                } else {
                    back.starts = true;
                }
                continue;
            }
            if let Some(ways) = back.met.ways_back(flow, data, is_turned) {
                pending.extend(ways);
                continue;
            }
            let (flags, node, antecedent) = (data.flags, data.node, data.antecedent);
            if flags.intersects(FlowFlags::ASSIGNMENT) && self.name_assigned(node, variable) {
                let target = written_target(ast, past_transparent(ast, node));
                if is_new {
                    back.assigned.push(target);
                }
            } else if declared == Some(node) {
                if is_new {
                    back.assigned.push(node);
                }
            } else {
                pending.push((antecedent, is_turned));
            }
        }
        let reader = self.get_control_flow_container(name);
        let uses = self.uses_known(variable);
        let is_used_elsewhere = |&used: &Node| self.get_control_flow_container(used) != reader;
        if uses.names.iter().any(is_used_elsewhere) {
            let calls = self.calls_known(reader);
            // (Each is a look at its flow: less than a step of the walk.)
            steps = steps.saturating_add(calls.len() / CALLS_A_STEP);
            back.calls = calls
                .iter()
                .any(|call| may_run_since(ast, call, name, &back.met));
        }
        let is_whole = steps <= FLOW_STEPS;
        self.strict_check.objects.flow_steps.insert(variable, steps);
        is_whole.then_some(back)
    }

    /// What runs a function in the function (or the file) `within`, but in those within
    /// it: a call, an accessor's read or write, what takes an iterator's elements or makes a
    /// text of an object; and an `await` and a `yield`, at which others run.
    pub(super) fn calls_known(&mut self, within: Node) -> Rc<[Start]> {
        if let Some(known) = self.strict_check.objects.calls.get(&within) {
            return Rc::clone(known);
        }
        let calls = self.starts_in(within, |c, node| {
            c.runs_a_function(node).then(|| flow_at(c.ast, node))
        });
        let known = &mut self.strict_check.objects.calls;
        known.insert(within, Rc::clone(&calls));
        calls
    }

    /// The nodes of the function (or the file) `within`, but of those within it, that
    /// `flow_of` gives the flow they start at.
    pub(super) fn starts_in(
        &mut self,
        within: Node,
        flow_of: impl Fn(&mut Self, Node) -> Option<FlowNodeId>,
    ) -> Rc<[Start]> {
        let ast = self.ast;
        let mut starts = Vec::new();
        let mut pending = vec![within];
        while let Some(node) = pending.pop() {
            if node != within && (is_function_like(ast, node) || is_class_like(ast, node)) {
                continue;
            }
            if let Some(flow) = flow_of(self, node) {
                starts.push(Start::of(ast, node, flow));
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        Rc::from(starts)
    }

    /// See [`Checker::calls_known`].
    fn runs_a_function(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let iterated = match node.kind(ast) {
            SyntaxKind::CallExpression
            | SyntaxKind::NewExpression
            | SyntaxKind::TaggedTemplateExpression
            | SyntaxKind::AwaitExpression
            | SyntaxKind::YieldExpression => return true,
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                let receiver = self.type_of_value(node.expression(ast));
                let names = self.names_read(node);
                return self.has_an_accessor(receiver, &names);
            }
            SyntaxKind::BindingElement | SyntaxKind::SpreadAssignment => {
                return self.takes_by_an_accessor(node);
            }
            SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment => {
                let pattern = node.parent(ast);
                return is_in_a_pattern(ast, pattern) && self.takes_by_an_accessor(node);
            }
            SyntaxKind::TemplateSpan => {
                let ty = self.type_of_value(node.expression(ast));
                return self.has_an_object(ty);
            }
            SyntaxKind::BinaryExpression => {
                let operator = node.operator_token(ast).kind(ast);
                return matches!(
                    operator,
                    SyntaxKind::PlusToken | SyntaxKind::PlusEqualsToken
                ) && [node.left(ast), node.right(ast)]
                    .into_iter()
                    .any(|operand| {
                        let ty = self.type_of_value(operand);
                        self.has_an_object(ty)
                    });
            }
            SyntaxKind::ForOfStatement | SyntaxKind::SpreadElement => node.expression(ast),
            _ => return false,
        };
        let ty = self.type_of_value(iterated);
        self.union_members(ty).into_iter().any(|member| {
            !self.is_array_type(member)
                && !self.is_tuple_type(member)
                && !self.ty(member).flags.intersects(TypeFlags::PRIMITIVE)
        })
    }

    /// Whether a value of `ty` has an accessor of one of `names`, or any where there are
    /// none.
    fn has_an_accessor(&mut self, ty: TypeId, names: &[Name]) -> bool {
        let ty = self.get_non_nullable_type(ty);
        let ty = self.get_base_constraint_or_type(ty);
        for member in self.union_members(ty) {
            let properties = if !names.is_empty() {
                let found = names.iter();
                let found = found.map(|name| self.get_property_of_type(member, name));
                found.filter(|property| property.is_some()).collect()
            } else if self.is_array_type(member)
                || self.is_tuple_type(member)
                || !self.ty(member).flags.intersects(TypeFlags::OBJECT)
            {
                continue;
            } else {
                self.get_properties_of_type(member).to_vec()
            };
            let is_an_accessor =
                |&found: &SymbolId| self.sym(found).flags.intersects(SymbolFlags::ACCESSOR);
            if properties.iter().any(is_an_accessor) {
                return true;
            }
        }
        false
    }

    /// Whether `part`, one of an object pattern or the spread of an object literal, takes a
    /// member by an accessor.
    fn takes_by_an_accessor(&mut self, part: Node) -> bool {
        let ast = self.ast;
        let pattern = part.parent(ast);
        let (wholes, name) = match part.kind(ast) {
            SyntaxKind::BindingElement => {
                if pattern.kind(ast) != SyntaxKind::ObjectBindingPattern {
                    return false;
                }
                let whole = self.elaborating_quietly(|c| {
                    let declaration = pattern.parent(c.ast);
                    c.get_type_for_binding_element_parent(declaration, CheckMode::NORMAL)
                });
                let name = part
                    .dot_dot_dot_token(ast)
                    .is_nil()
                    .then(|| self.name_of_a_key(part.property_name_or_name(ast)));
                (vec![whole], name.flatten())
            }
            _ if is_in_a_pattern(ast, pattern) => {
                let taken = self.values_taken(pattern, Wanted::All).unwrap_or_default();
                let wholes = taken.iter().map(|taken| self.type_of_part(taken)).collect();
                (wholes, self.name_it_writes(part))
            }
            _ => (vec![self.type_of_value(part.expression(ast))], None),
        };
        let names: Vec<Name> = name.into_iter().collect();
        wholes
            .into_iter()
            .any(|whole| whole.is_some() && self.has_an_accessor(whole, &names))
    }

    /// Whether a value of `ty` may be an object.
    fn has_an_object(&self, ty: TypeId) -> bool {
        self.union_members(ty)
            .into_iter()
            .any(|member| !self.ty(member).flags.intersects(TypeFlags::PRIMITIVE))
    }

    /// Whether the assignment that the flow has at `node` is of `variable`.
    pub(super) fn name_assigned(&mut self, node: Node, variable: SymbolId) -> bool {
        let name = past_transparent(self.ast, node);
        name.kind(self.ast) == SyntaxKind::Identifier && self.get_resolved_symbol(name) == variable
    }

    /// Whether the use `used` of a variable may run before the read `name` of it,
    /// of the flow `back`, and after the assignment that gives the value read.
    fn is_before(
        &mut self,
        used: Node,
        (name, variable): (Node, SymbolId),
        back: &Option<Rc<FlowBack>>,
    ) -> bool {
        let ast = self.ast;
        let Some(back) = back else {
            return true;
        };
        if self.get_control_flow_container(used) != self.get_control_flow_container(name) {
            return back.calls || back.starts || back.leaves;
        }
        // (A function that reads a variable of another may have run before.)
        let declaration = self.sym(variable).value_declaration;
        if (back.starts || back.leaves)
            && self.get_control_flow_container(declaration) != self.get_control_flow_container(name)
        {
            return true;
        }
        let known = &mut self.strict_check.objects.starts;
        let start = known
            .entry(used)
            .or_insert_with(|| Start::of(ast, used, used.flow_node(ast)));
        may_run_since(ast, start, name, &back.met)
    }

    /// What the uses of `variable` may write a primitive by, within what it holds.
    fn holders_of(&mut self, variable: SymbolId) -> Rc<[Holder]> {
        if let Some(known) = self.strict_check.objects.holders.get(&variable) {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let mut holders = Vec::new();
        let uses = self.uses_known(variable);
        let declaration = self.sym(variable).value_declaration;
        let declared_in = self.get_control_flow_container(declaration);
        let mut held_again = false;
        let mut used = Vec::new();
        for &name in &uses.names {
            let assignment = self.assignment_of(name);
            let value = assignment.unwrap_or(name);
            let found = self.used_at(value);
            let whole = self.type_of_value(value);
            let whole = self.get_widened_type(whole);
            let (holds, again) = self.holds_of(found, variable, whole);
            held_again |= again;
            used.push((name, assignment, holds));
        }
        for (name, assignment, holds) in used.into_iter().filter(|used| !used.2.is_empty()) {
            let within = self.get_control_flow_container(name);
            let of: Option<FxHashSet<Node>> = if let Some(assignment) = assignment {
                // (A logical one's may be the value that was there.)
                let is_plain = assignment.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken;
                (is_plain && !held_again).then(|| FxHashSet::from_iter([assignment.left(ast)]))
            } else if within == declared_in && !held_again {
                // (What it holds again is of an assignment before the last one, and what
                // another function assigned it may have.)
                self.flow_back(name, variable).map(|back| {
                    let elsewhere = uses.assigned.iter();
                    let elsewhere = elsewhere.filter(|&&(_, function)| function != within);
                    let elsewhere = elsewhere.map(|&(assignment, _)| assignment.left(ast));
                    back.assigned.iter().copied().chain(elsewhere).collect()
                })
            } else {
                None
            };
            let target = if assignment.is_none() && within == declared_in {
                target_within(ast, name)
            } else {
                None
            };
            for hold in holds {
                holders.push(Holder {
                    name,
                    hold,
                    of: of.clone(),
                    from_the_start: assignment.is_some(),
                    target,
                });
            }
        }
        let holders: Rc<[Holder]> = Rc::from(holders);
        let known = &mut self.strict_check.objects.holders;
        known.insert(variable, Rc::clone(&holders));
        holders
    }

    /// `places` with `holds`, what else holds a part of the value, which is of the type
    /// `own`.
    fn seen_at<'h>(
        &mut self,
        places: Places,
        holds: impl Iterator<Item = &'h Hold>,
        own: TypeId,
    ) -> Places {
        let views = self.held_at(places);
        let mut known: FxHashSet<View> = views.iter().cloned().collect();
        let mut views = views.to_vec();
        for hold in holds {
            let view = View {
                path: hold.path.clone(),
                ty: hold.ty,
                written: hold.written,
                of_a_copy: hold.copied,
                copied: places.copied,
            };
            if known.insert(view.clone()) {
                views.push(view);
            }
            if views.len() > VIEWS {
                views = vec![View {
                    path: Vec::new(),
                    ty: self.get_widened_type(own),
                    written: true,
                    of_a_copy: false,
                    copied: false,
                }];
                break;
            }
        }
        self.at_views(places, views)
    }

    fn held_at(&self, places: Places) -> Rc<[View]> {
        places
            .views
            .and_then(|views| self.strict_check.objects.views.get(views))
            .cloned()
            .unwrap_or_default()
    }

    fn at_views(&mut self, places: Places, views: Vec<View>) -> Places {
        if views.is_empty() {
            return Places {
                views: None,
                ..places
            };
        }
        let objects = &mut self.strict_check.objects;
        let views: Rc<[View]> = Rc::from(views);
        let known = objects.views.len();
        let known = *objects
            .views_known
            .entry(Rc::clone(&views))
            .or_insert(known);
        if known == objects.views.len() {
            objects.views.push(views);
        }
        Places {
            views: Some(known),
            ..places
        }
    }

    /// How the value of `assignment` is told, itself told at `places`: its target
    /// holds it too, at its own type, or at the value's where it has none.
    pub(super) fn told_as_assigned(&mut self, assignment: Node, places: Places) -> Telling {
        if places.read {
            // (It is read before anything else is written.)
            return Telling::Objects(places);
        }
        let ast = self.ast;
        let target = past_non_null(ast, assignment.left(ast));
        if target.kind(ast) == SyntaxKind::Identifier && self.reads_automatic_variable(target) {
            let variable = self.get_resolved_symbol(target);
            let own = self.type_of_value(assignment.right(ast));
            let target = assignment.left(ast);
            let holders = self.holders_of(variable);
            let holders = holders.iter().filter(|holder| holder.holds(target));
            let holds = holders.map(|holder| &holder.hold);
            return Telling::Objects(self.seen_at(places, holds, own));
        }
        let known = &self.strict_check.assignment_targets;
        let ty = match known.get(&assignment).copied() {
            Some(ty) => ty,
            None => {
                let own = self.type_of_value(assignment.right(ast));
                self.get_widened_type(own)
            }
        };
        let hold = Hold::of_the_whole(ty);
        Telling::Objects(self.seen_at(places, std::iter::once(&hold), ty))
    }

    /// How the element of an array literal is told, of one told as `telling`: at
    /// its position, where no spread is before it.
    pub(super) fn told_as_element(&mut self, telling: Telling, position: Option<usize>) -> Telling {
        match telling {
            Telling::Shapes => telling,
            Telling::Objects(places) => {
                Telling::Objects(self.within(places, &Part::Element(position)))
            }
        }
    }

    /// How the value of `property` of an object literal is told, of one told as
    /// `telling`.
    pub(super) fn told_as_property(&mut self, telling: Telling, property: Node) -> Telling {
        match telling {
            Telling::Shapes => telling,
            Telling::Objects(places) => {
                let name = if places.views.is_some() {
                    self.name_it_writes(property)
                } else {
                    None
                };
                Telling::Objects(self.within(places, &Part::Member(name)))
            }
        }
    }

    /// The places of the part `part` of a value held at `places`.
    fn within(&mut self, places: Places, part: &Part) -> Places {
        let mut views = Vec::new();
        for view in self.held_at(places).iter() {
            views.extend(self.view_of_part(view, part));
        }
        let within = Places {
            copied: false,
            read: false,
            ..places
        };
        self.at_views(within, views)
    }

    /// How a value is told whose part `part` is told as `telling`.
    pub(super) fn told_around(&mut self, telling: Telling, part: &Part) -> Telling {
        let Telling::Objects(places) = telling else {
            return telling;
        };
        let views = self.held_at(places);
        let views = views.iter().map(|view| View {
            path: std::iter::once(part).chain(&view.path).cloned().collect(),
            ..view.clone()
        });
        let views = views.collect();
        Telling::Objects(self.at_views(places, views))
    }

    /// What `view` is of the part `part` of the value it is of; none where it does not
    /// reach that.
    fn view_of_part(&mut self, view: &View, part: &Part) -> Option<View> {
        if let Some((first, rest)) = view.path.split_first() {
            let is_of_the_copy = rest.is_empty() && view.written && view.copied;
            return (first.may_be(part) && !is_of_the_copy).then(|| View {
                path: rest.to_vec(),
                copied: false,
                ..view.clone()
            });
        }
        let (ty, is_writable) = self.part_type_held(view.ty, part)?;
        Some(View {
            path: Vec::new(),
            ty,
            written: view.written || is_writable && !view.copied && !view.of_a_copy,
            of_a_copy: false,
            copied: false,
        })
    }

    /// The type of the part `part` of what is held at the type `ty`, and whether it is
    /// of a writable place there; none where the type lists no such part.
    pub(super) fn part_type_held(&mut self, ty: TypeId, part: &Part) -> Option<(TypeId, bool)> {
        let mut types = Vec::new();
        let mut writable = false;
        for held in self.union_members(ty) {
            let flags = self.ty(held).flags;
            if flags.intersects(TypeFlags::ANY_OR_UNKNOWN) {
                types.push(held);
                continue;
            }
            let (ty, readonly) = match part {
                Part::Element(position) => {
                    if !self.is_array_type(held) && !self.is_tuple_type(held) {
                        continue;
                    }
                    let at = position.filter(|_| self.is_tuple_type(held));
                    let at = at.and_then(|at| self.get_type_arguments(held).get(at).copied());
                    let ty =
                        at.unwrap_or_else(|| self.get_index_type_of_type(held, self.number_type));
                    (ty, self.is_a_readonly_list(held))
                }
                Part::Member(name) => {
                    let property = name
                        .as_ref()
                        .map(|name| self.get_property_of_type(held, name))
                        .filter(|property| property.is_some());
                    match property {
                        Some(property) => (
                            self.get_type_of_symbol(property),
                            self.is_readonly_symbol(property),
                        ),
                        None => {
                            let info = self.get_index_info_of_type(held, self.string_type);
                            if info.is_nil() {
                                continue;
                            }
                            let info = self.index_info(info);
                            (info.value_type, info.is_readonly)
                        }
                    }
                }
            };
            if ty.is_some() {
                types.push(ty);
                writable |= !readonly;
            }
        }
        if types.is_empty() {
            return None;
        }
        let ty = self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL);
        Some((ty, writable))
    }

    /// The types of the primitives, and of what may be one, that something which
    /// holds the value at `places` too may put in its place.
    fn put_in_its_place(&mut self, places: Places) -> Vec<TypeId> {
        let mut types = Vec::new();
        let views = self.held_at(places);
        for view in views
            .iter()
            .filter(|view| view.written && view.path.is_empty())
        {
            let ty = self.get_base_constraint_or_type(view.ty);
            for member in self.union_members(ty) {
                let flags = self.ty(member).flags;
                if flags.intersects(TypeFlags::ANY_OR_UNKNOWN) {
                    types.push(self.empty_type_literal_type);
                } else if self.may_be_no_object(member) {
                    types.push(member);
                } else if self.has_a_primitive(member) {
                    types.push(if places.unnamed {
                        self.empty_type_literal_type
                    } else {
                        member
                    });
                }
            }
        }
        types
    }

    /// Whether `ty` is a type of no member that no literal gives, which a
    /// primitive may be of.
    pub(super) fn may_be_no_object(&mut self, ty: TypeId) -> bool {
        let of = self.ty(ty);
        if !of.flags.intersects(TypeFlags::OBJECT) || of.object_flags.contains(UNWIDENED_LITERAL) {
            return false;
        }
        let declared = self.get_target_type(ty);
        !self
            .ty(declared)
            .object_flags
            .intersects(ObjectFlags::CLASS)
            && self.is_empty_object_type(ty)
    }

    /// Whether `ty` is the own type of an object literal of no member.
    pub(super) fn is_of_an_empty_literal(&mut self, ty: TypeId) -> bool {
        self.ty(ty).object_flags.contains(UNWIDENED_LITERAL)
            && self.object_literal_of(ty).is_some()
            && self.is_empty_object_type(ty)
    }

    /// Whether `ty` is of a literal that the pin has not widened, or holds one.
    pub(super) fn holds_a_literal(&self, ty: TypeId) -> bool {
        self.union_members(ty).into_iter().any(|member| {
            self.ty(member)
                .object_flags
                .intersects(ObjectFlags::CONTAINS_OBJECT_OR_ARRAY_LITERAL)
        })
    }

    /// The types that `ty`, an object literal's, is made of: its own, but where the
    /// spread of a union or of a type parameter gives a union or an intersection of
    /// several.
    pub(super) fn written_parts(&self, ty: TypeId) -> Vec<TypeId> {
        let mut parts = Vec::new();
        for member in self.union_members(ty) {
            if self.ty(member).flags.intersects(TypeFlags::INTERSECTION) {
                parts.extend(self.ty(member).types_list().iter().copied());
            } else {
                parts.push(member);
            }
        }
        parts
    }

    /// `ty`, of the parts [`Checker::written_parts`] gives, each that `made` has as
    /// the type it is there.
    pub(super) fn with_parts(&mut self, ty: TypeId, made: &FxHashMap<TypeId, TypeId>) -> TypeId {
        let with = |part: TypeId| made.get(&part).copied().unwrap_or(part);
        let mut members = Vec::new();
        for member in self.union_members(ty) {
            if self.ty(member).flags.intersects(TypeFlags::INTERSECTION) {
                let parts = self.ty(member).types_list();
                let parts: Vec<TypeId> = parts.iter().copied().map(with).collect();
                members.push(self.get_intersection_type(&parts));
            } else {
                members.push(with(member));
            }
        }
        match members.as_slice() {
            &[member] => member,
            _ => self.get_union_type_ex(&members, UnionReduction::LITERAL, None, TypeId::NIL),
        }
    }

    /// The type of the elements that a spread of a value of `ty`, an array's or a
    /// union of arrays', gives; none where a member is no array.
    pub(super) fn elements_spread(&mut self, ty: TypeId) -> Option<TypeId> {
        let mut types = Vec::new();
        for member in self.union_members(ty) {
            if !self.is_array_type(member) && !self.is_tuple_type(member) {
                return None;
            }
            types.push(self.get_index_type_of_type(member, self.number_type));
        }
        Some(self.get_union_type_ex(&types, UnionReduction::LITERAL, None, TypeId::NIL))
    }

    /// The types of the elements of a tuple that an array literal of `elements` is,
    /// each of its type in `parts`: those that the spread of a tuple gives one by
    /// one, and an array's as one.
    pub(super) fn elements_of_a_tuple(
        &mut self,
        elements: &[Node],
        parts: &[TypeId],
    ) -> Vec<TypeId> {
        let mut types = Vec::with_capacity(parts.len());
        for (&element, &part) in elements.iter().zip(parts) {
            if !is_spread_element(self.ast, element) {
                types.push(part);
            } else if self.is_tuple_type(part) {
                types.extend(self.get_type_arguments(part).iter().copied());
            } else {
                types.extend(self.elements_spread(part));
            }
        }
        types
    }
}

/// The argument that is written where the call has `value`: the spread, of an element
/// that the call takes of a tuple.
fn argument_written(ast: &Ast, value: Node) -> Node {
    if is_synthetic_expression(ast, value) {
        value.parent(ast)
    } else {
        value
    }
}

/// Whether a loop has both `node` and `other`, of one function.
fn is_in_a_loop_with(ast: &Ast, node: Node, other: Node) -> bool {
    let (pos, end) = (other.pos(ast), other.end(ast));
    let found = find_ancestor_or_quit(ast, node, |around| {
        if is_function_like(ast, around) {
            return FindAncestorResult::FIND_ANCESTOR_QUIT;
        }
        let has_both = is_iteration_statement(ast, around, false)
            && around.pos(ast) <= pos
            && end <= around.end(ast);
        if has_both {
            FindAncestorResult::FIND_ANCESTOR_TRUE
        } else {
            FindAncestorResult::FIND_ANCESTOR_FALSE
        }
    });
    found.is_some()
}

/// The flow nodes that a walk back from a read meets.
#[derive(Default)]
pub(super) struct Met {
    nodes: FxHashSet<FlowNodeId>,
    /// Those that it meets on a way around a loop: in an earlier turn.
    turned: FxHashSet<FlowNodeId>,
    /// By the label of a `finally`: the ways into it that lead on to where the walk left the
    /// `finally` by ([`Met::ways_back`]).
    reduced: FxHashMap<FlowNodeId, Vec<FlowNodeId>>,
}

impl Met {
    /// Whether the walk meets `flow` for the first time, or for the first time on a way around
    /// a loop (`is_turned`); and whether it has met it on no way before.
    pub(super) fn meets(&mut self, flow: FlowNodeId, is_turned: bool) -> (bool, bool) {
        let is_new = self.nodes.insert(flow);
        if is_turned {
            (self.turned.insert(flow), is_new)
        } else {
            (is_new, is_new)
        }
    }

    /// The ways back from the node `flow`, of `data`, a label or what reduces one; none of any
    /// other. Each has whether it is one around a loop: each into a loop's label but the
    /// first, where the binder puts the way into the loop.
    pub(super) fn ways_back(
        &mut self,
        flow: FlowNodeId,
        data: &FlowNode,
        is_turned: bool,
    ) -> Option<Vec<(FlowNodeId, bool)>> {
        if data.flags.intersects(FlowFlags::LABEL) {
            let is_a_loops = data.flags.intersects(FlowFlags::LOOP_LABEL);
            let ways = self.reduced.get(&flow).unwrap_or(&data.antecedents);
            let ways = ways.iter().enumerate();
            let ways = ways.map(|(position, &way)| (way, is_turned || is_a_loops && position > 0));
            return Some(ways.collect());
        }
        // (What leaves a `finally` at its end has come into it by some of the ways alone.)
        if !data.flags.intersects(FlowFlags::REDUCE_LABEL) {
            return None;
        }
        let mut ways = vec![(data.antecedent, is_turned)];
        if let [label, reduced @ ..] = data.antecedents.as_slice() {
            self.reduced.entry(*label).or_default().extend(reduced);
            if self.nodes.contains(label) {
                ways.extend(reduced.iter().map(|&way| (way, is_turned)));
            }
        }
        Some(ways)
    }

    pub(super) fn len(&self) -> usize {
        self.nodes.len().saturating_add(self.turned.len())
    }

    /// Whether what starts at `flow`, which may not be known, is on the way back, or is on one
    /// in an earlier turn (`is_turned`).
    fn has(&self, flow: FlowNodeId, is_turned: bool) -> bool {
        match (flow.is_nil(), is_turned) {
            (true, true) => !self.turned.is_empty(),
            (true, false) => true,
            (false, true) => self.turned.contains(&flow),
            (false, false) => self.nodes.contains(&flow),
        }
    }
}

/// The access of the variable `name`, or of a part of what it holds, that is the target
/// of a write (`name.q = v`, `name.a[0]++`).
pub(super) fn target_within(ast: &Ast, name: Node) -> Option<Node> {
    let mut held = name;
    let mut access = None;
    loop {
        let around = held.parent(ast);
        match around.kind(ast) {
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression => {}
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                if around.expression(ast) == held =>
            {
                access = Some(around);
            }
            _ => break,
        }
        held = around;
    }
    let access = access?;
    is_written(ast, access).then(|| written_target(ast, access))
}

/// The flow that `node` starts at; nil where that is not known.
pub(super) fn flow_at(ast: &Ast, node: Node) -> FlowNodeId {
    let mut at = node;
    loop {
        let flow = at.flow_node(ast);
        let first = first_child(ast, at);
        if flow.is_some() || first.is_nil() {
            return flow;
        }
        at = first;
    }
}

fn first_child(ast: &Ast, node: Node) -> Node {
    let mut first = Node::NIL;
    node.for_each_child(ast, |child| {
        first = child;
        true
    });
    first
}

/// Where a node of a function starts.
pub(super) struct Start {
    pub(super) node: Node,
    flow: FlowNodeId,
    /// The flows of the expressions around it that run a part of theirs or not, each with the
    /// innermost that starts at it. The binder drops the flow of the operands of a conditional
    /// or a logical operator, and of what an optional chain runs, where none has an effect
    /// that it knows: these may run where that one starts.
    around: Vec<(Node, FlowNodeId)>,
}

impl Start {
    /// That of `node`, which starts at `flow`.
    pub(super) fn of(ast: &Ast, node: Node, flow: FlowNodeId) -> Self {
        let mut flows: Vec<(Node, FlowNodeId)> = Vec::new();
        let mut within = node;
        let mut starts = flow_at(ast, node);
        let mut around = node.parent(ast);
        while around.is_some() && !is_function_like(ast, around) && !is_statement(ast, around) {
            let own = around.flow_node(ast);
            if own.is_some() {
                starts = own;
            } else {
                // (A long chain of operators starts where its left operand does.)
                let first = first_child(ast, around);
                if first != within {
                    starts = flow_at(ast, first);
                }
            }
            let may_drop = matches!(
                around.kind(ast),
                SyntaxKind::ConditionalExpression
                    | SyntaxKind::BinaryExpression
                    | SyntaxKind::CallExpression
                    | SyntaxKind::PropertyAccessExpression
                    | SyntaxKind::ElementAccessExpression
            );
            if may_drop && flows.last().is_none_or(|&(_, last)| last != starts) {
                flows.push((around, starts));
            }
            within = around;
            around = around.parent(ast);
        }
        Start {
            node,
            flow,
            around: flows,
        }
    }
}

/// Whether what is written after a read runs before it.
enum RunFirst {
    /// Right before it, with no assignment of a variable between.
    AtOnce,
    /// Where the flow back from the read comes to it.
    OnTheWay,
    /// It does not, or is written before it.
    AsWritten,
}

/// Whether `other` runs before the read `name` by the order of its syntax: the value that a
/// pattern takes apart before the pattern's defaults and keys, the body of a `for` before its
/// incrementor, and the tests of a `switch` before the statements of its `default`.
fn run_first(ast: &Ast, other: Node, name: Node) -> RunFirst {
    let has_it = |node: Node| {
        node.is_some() && node.pos(ast) <= other.pos(ast) && other.end(ast) <= node.end(ast)
    };
    let mut within = name;
    let mut around = name.parent(ast);
    while around.is_some() && !is_function_like(ast, around) {
        let (taken_to, value) = match around.kind(ast) {
            SyntaxKind::VariableDeclaration | SyntaxKind::BindingElement => {
                (around.name(ast), around.initializer(ast))
            }
            SyntaxKind::ForOfStatement | SyntaxKind::ForInStatement => {
                (around.initializer(ast), around.expression(ast))
            }
            SyntaxKind::BinaryExpression
                if matches!(
                    around.left(ast).kind(ast),
                    SyntaxKind::ObjectLiteralExpression | SyntaxKind::ArrayLiteralExpression
                ) =>
            {
                (around.left(ast), around.right(ast))
            }
            _ => (Node::NIL, Node::NIL),
        };
        if taken_to == within && has_it(value) {
            return RunFirst::AtOnce;
        }
        let is_first = match around.kind(ast) {
            SyntaxKind::ForStatement => {
                around.incrementor(ast) == within && has_it(around.statement(ast))
            }
            SyntaxKind::CaseBlock => is_of_a_later_test(ast, around, within, has_it),
            _ => false,
        };
        if is_first {
            return RunFirst::OnTheWay;
        }
        within = around;
        around = around.parent(ast);
    }
    RunFirst::AsWritten
}

/// Whether the test of a clause after `clause`, of the `switch` of the clauses `block`, is as
/// `has_it` says, and the statements of `clause` may run after it: it is the `default`, or one
/// after that, which falls through.
fn is_of_a_later_test(ast: &Ast, block: Node, clause: Node, has_it: impl Fn(Node) -> bool) -> bool {
    let mut clauses = block.clauses(ast).nodes(ast).iter();
    let mut is_default = false;
    for at in clauses.by_ref() {
        is_default |= at.kind(ast) == SyntaxKind::DefaultClause;
        if at == clause {
            break;
        }
    }
    is_default && clauses.any(|at| has_it(at.expression(ast)))
}

/// Whether what starts at `start` may run before the read `name`, whose flow back has `met`.
pub(super) fn may_run_since(ast: &Ast, start: &Start, name: Node, met: &Met) -> bool {
    // (What takes the value read, or is written after it, runs before the read only in an
    // earlier turn of a loop; and so does what one of these does not run beside the read.)
    let is_later = match run_first(ast, start.node, name) {
        RunFirst::AtOnce => return true,
        RunFirst::OnTheWay => false,
        RunFirst::AsWritten => start.node.end(ast) > name.pos(ast),
    };
    if is_later && !is_in_a_loop_with(ast, name, start.node) {
        return false;
    }
    let has_the_read =
        |around: Node| around.pos(ast) <= name.pos(ast) && name.end(ast) <= around.end(ast);
    met.has(start.flow, is_later)
        || start
            .around
            .iter()
            .any(|&(around, flow)| met.has(flow, is_later || has_the_read(around)))
}

/// The assignment or the loop whose pattern or target `value` is in; else `value`.
fn pattern_around(ast: &Ast, value: Node) -> Node {
    let mut at = value;
    while let Some(level) = level_of(ast, at) {
        let Some(part) = level.part else {
            return if level.own.is_some() {
                at.parent(ast)
            } else {
                value
            };
        };
        at = part.parent(ast);
    }
    value
}

/// The default of `target`, one of an assignment's pattern (`[x = v]`, `{ x = v }`).
fn default_of(ast: &Ast, target: Node) -> Option<Node> {
    let parent = target.parent(ast);
    let default = match parent.kind(ast) {
        SyntaxKind::BinaryExpression if parent.left(ast) == target => parent.right(ast),
        SyntaxKind::ShorthandPropertyAssignment => parent.object_assignment_initializer(ast),
        _ => return None,
    };
    default.is_some().then_some(default)
}

/// Of the rest of an object pattern of an assignment that `target` takes, the names that the
/// pattern takes beside it, and its symbol.
fn rest_of_members(ast: &Ast, target: Node) -> Option<(Vec<Node>, SymbolId)> {
    let rest = target.parent(ast);
    if rest.is_nil() || rest.kind(ast) != SyntaxKind::SpreadAssignment {
        return None;
    }
    let pattern = rest.parent(ast);
    let others = pattern.properties(ast).iter();
    let others = others.filter(|&other| other != rest);
    Some((
        others.map(|other| other.name(ast)).collect(),
        pattern.symbol(ast),
    ))
}
