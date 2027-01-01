//! Which of the values that a program assigns to a member, or to a class's field, a read of it may
//! meet (PRF-426, I-3776, I-3786; D-2082, D-2083): `const c = { x: (b = []) }; c.x = (o = []);`
//! holds the array of `o` past the assignment, and that of `b` before it.
//!
//! Who holds the array of a member is told by the literal that makes it, and of a field by its
//! initializer ([`super::held_empties`]). This module adds the assignments to it, each found by
//! its target. Those of the function that reads the member are met by the flow, as
//! those of a variable are ([`super::met_values`]), where the target names the member as the read
//! does (`c.x`, `this.xs`). Any other may run at any time, or be of the same object under another
//! name: a read meets it always. Of a field, which is one holder for all the instances of its
//! class, these are the assignments to it of any instance.
//!
//! A place of a written type is no holder of what it is given; but where TypeScript narrows one of
//! a union by an assignment, its type leaves out what an element of an empty array is, and a read
//! at the narrower type meets that ([`Checker::elements_narrowed_by`]).
//!
//! Of an object that outlives the function, what an earlier call assigned is met too (PRF-455,
//! I-3992; D-2103): `function f(k) { if (k) { c.x = (o = []); return; } … c.x[0]! … }`.
//!
//! What it does not own: which assignments are of the same object under another name
//! (`const d = c; d.x = …`, [`super::second_names`]), and what a call puts in a container
//! ([`super::put_values`]): both are met here as an assignment by the member's own name is.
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
use super::met_values::{
    Given, Leaves, Read, function_around, is_a_field_of_no_type, keeps_the_value_before, past_marks,
};
use super::object_uses;
use super::put_values::{Put, add_puts, is_put_at_the_end, put_of};
use super::second_names::{Known, LiteralsMember};
use super::shared_parts::{Way, rests};
use super::written_values::{cast_value, object_ways, past_non_null, past_transparent};
use crate::prelude::*;
use std::cell::OnceCell;

/// Most names, each of another's value, that the elements of a literal are told through: past them
/// none is.
const NAMES_TO_A_LITERAL: usize = 16;

/// Most assignments to the members of one variable, or to one field, that are told apart: of more,
/// none is told.
const PLACES: usize = 1024;

/// Most members that the name of a member goes through.
pub(super) const LEVELS: usize = 64;

/// The assignments of a program to members.
#[derive(Default)]
pub(super) struct AssignedMembers {
    /// The targets, by what the program writes there alone.
    targets: OnceCell<Targets>,
    /// By variable: those to a member of it, or to a part of one.
    of_variable: FxHashMap<Node, Rc<[Assigned]>>,
    /// The variables of which these are too many.
    untold: FxHashSet<Node>,
    /// By class's field: those to it, or to a part of it.
    of_field: FxHashMap<Node, Rc<[Assigned]>>,
    /// By target of an assignment: what it names.
    paths: FxHashMap<Node, Option<Path>>,
    /// By member as a function reads it, and what it is there: its number. (By one name a union's
    /// member is the field of one class past a test, and of another past its other branch.)
    numbers: FxHashMap<(Path, Of), Option<usize>>,
    /// By that number: what assigns it.
    given: Vec<Rc<GivenMember>>,
    /// By variable: the ways to what something else names of its values ([`super::other_names`]).
    pub(super) other_names: FxHashMap<Node, Option<Rc<FxHashSet<Way>>>>,
    /// The assignments by other names of what they assign.
    pub(super) second_names: Known,
}

/// What a read of a member reads, by its types.
#[derive(Clone, PartialEq, Eq, Hash, Default, Debug)]
struct Of {
    /// The class's field that it is.
    field: Option<Node>,
    /// The class's field that it is a part of, and the way to it from there.
    within: Option<(Node, Way)>,
    /// The members of object literals that it may be.
    literals: Vec<LiteralsMember>,
    /// Its type: nil where that is not asked for.
    ty: TypeId,
}

/// The targets of the assignments to members, by the text of the name that the program starts from
/// (none: `this`), and by that of each member on the way. An argument that a call puts in a
/// container is one of what it is called on ([`super::put_values`]).
#[derive(Default)]
pub(super) struct Targets {
    by_root: FxHashMap<Option<Name>, Vec<Node>>,
    by_member: FxHashMap<Name, Vec<Node>>,
    /// Each, in the order of the program.
    pub(super) all: Rc<Vec<Node>>,
}

/// The value that the name of a member starts from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Root {
    Variable(Node),
    This,
    /// Any other expression: each is another value.
    Other(Node),
}

/// A member as the program names it in the function `inside`: `c.x.y`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct Path {
    root: Root,
    way: Way,
    inside: Node,
}

/// What an array is, by the name of a variable ([`Checker::elements_that_stay`]).
enum Listed {
    /// As many elements as its literal lists.
    Elements(usize),
    /// The array at this way of another variable.
    OfAnother(Node, Way),
}

/// An assignment to a member.
#[derive(Clone, Debug)]
struct Assigned {
    place: Node,
    path: Path,
    /// What of the variable, or of the field, it is.
    way: Way,
}

/// What assigns a member, as one function reads it.
struct GivenMember {
    /// Those of the function itself, by the name that it reads, which its flow tells.
    there: Given,
    /// Those that a read meets wherever the flow leads to it.
    always: Vec<Node>,
    /// Those of the functions around it, which run before it or after it.
    around: Vec<Node>,
    /// Those of the function itself that its flow does not tell: a read meets each that is
    /// written before it.
    untold: Vec<Node>,
    /// Whether what it is a member of is there before a call of the function, and after.
    outlives: bool,
    /// Whether another function assigns what the member is a part of: that is met always too.
    is_the_whole_given: bool,
    /// By any of these: what of the member it gives, where it is no more than a part.
    parts: FxHashMap<Node, Way>,
    /// By any of these that a call puts in what the member is a part of: which part of that it is.
    within: FxHashMap<Node, Way>,
    /// Those by another name, or by a call: of an array that is made there and that no place holds,
    /// nothing is told.
    by_others: FxHashSet<Node>,
    /// Whether one of these was left out, as it gives such an array alone.
    is_any_left_out: bool,
}

/// What an assignment gives a member that is read.
#[derive(Clone, Debug)]
pub(super) struct GivenThere {
    /// Its target, or the argument that a call puts in a container.
    pub(super) place: Node,
    /// What of the member it gives.
    pub(super) part: Way,
    /// What of its value the member is.
    pub(super) within: Way,
    /// Whether it is by another name of the member's object, or by a call.
    pub(super) is_by_another: bool,
}

/// What a read of a member meets.
#[derive(Default)]
pub(super) struct MetMembers {
    pub(super) given: Vec<GivenThere>,
    /// Whether it may be what it was where the value that it is a member of was made or given.
    pub(super) is_as_made: bool,
    /// Whether another name, or a call, may give it an array that no place holds.
    pub(super) is_any_left_out: bool,
}

/// By what an assignment names, what assigns that, and which of it a read there would meet: of the
/// assignments that one read asks of.
type Ends = FxHashMap<(Root, Way), Option<(Rc<GivenMember>, FxHashSet<Node>)>>;

/// How an assignment's target names the member that is read.
enum Names {
    Itself,
    /// A part of it.
    APart(Way),
    /// What it is this part of.
    TheWhole(Way),
    /// Another, or it is not told.
    Another,
}

impl Checker<'_> {
    /// What `reference`, a name or an access of a member, meets of the assignments to it, to a part
    /// of it, and to what it is a part of; where `field` is the class's field that it reads, of
    /// every assignment to that.
    pub(super) fn members_met(&mut self, reference: Node, field: Option<Node>) -> MetMembers {
        let as_made = MetMembers {
            given: Vec::new(),
            is_as_made: true,
            is_any_left_out: false,
        };
        if self.member_targets().is_empty() {
            return as_made;
        }
        let Some(path) = self.member_path(reference) else {
            return as_made;
        };
        let whole = get_source_file_of_node(self.ast, reference);
        let of = self.what_is_read(reference, field);
        let Some((number, given)) = self.what_assigns((path, whole), of) else {
            return as_made;
        };
        let met = self.places_met(reference, Read::Member(number), &given.there);
        let is_as_made = given.is_the_whole_given || met.contains(&whole);
        let mut ends = Ends::default();
        let mut places = Vec::new();
        for &place in met.iter().filter(|&&met| met != whole) {
            // (Of a part, a later assignment to that may have ended it.)
            if (given.parts.get(&place).filter(|part| !part.is_empty()))
                .is_none_or(|part| self.is_part_met(reference, (place, part), whole, &mut ends))
            {
                places.push(place);
            }
        }
        if is_as_made {
            places.extend(given.around.iter().copied());
        }
        places.extend(given.always.iter().copied());
        places.extend(self.untold_before(reference, &given));
        let root = self.member_path(reference).map(|path| path.root);
        places.retain(|&place| {
            !self.is_ended_by_its_own_name((reference, root), place, whole, &mut ends)
        });
        let met = places
            .into_iter()
            .map(|place| GivenThere {
                place,
                part: given.parts.get(&place).cloned().unwrap_or_default(),
                within: given.within.get(&place).cloned().unwrap_or_default(),
                is_by_another: given.by_others.contains(&place),
            })
            .collect();
        MetMembers {
            given: met,
            is_as_made,
            is_any_left_out: given.is_any_left_out,
        }
    }

    /// Whether the assignment to `place`, of the `part` of what `reference` names, is one that a
    /// read of that part there would meet.
    fn is_part_met(
        &mut self,
        reference: Node,
        (place, part): (Node, &[Option<Part>]),
        whole: Node,
        ends: &mut Ends,
    ) -> bool {
        let Some(mut path) = self.member_path(reference) else {
            return true;
        };
        path.way.extend(part.iter().cloned());
        // (By another name of the object, which its type alone told, it is none of these.)
        self.is_met_there(reference, (path, place), whole, ends) != Some(false)
    }

    /// Whether a read of what `path` names, where `reference` is, would meet the assignment to
    /// `place`; none where that is none that the flow tells of it.
    fn is_met_there(
        &mut self,
        reference: Node,
        (path, place): (Path, Node),
        whole: Node,
        ends: &mut Ends,
    ) -> Option<bool> {
        let key = (path.root, path.way.clone());
        if !ends.contains_key(&key) {
            let asked = self.what_assigns((path, whole), Of::default());
            let asked = asked.map(|(number, given)| {
                let met = self.places_met(reference, Read::Member(number), &given.there);
                (given, met.iter().copied().collect())
            });
            ends.insert(key.clone(), asked);
        }
        let (given, met) = ends.get(&key)?.as_ref()?;
        given.there.has(place).then(|| met.contains(&place))
    }

    /// What `reference`, which is `field` where that is a class's, reads by its types.
    fn what_is_read(&mut self, reference: Node, field: Option<Node>) -> Of {
        let ast = self.ast;
        let access = past_non_null(ast, reference);
        let mut literals = Vec::new();
        let is_an_access = matches!(
            access.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        );
        if field.is_none()
            && is_an_access
            && let Some(Part::Member(name)) = self.member_accessed(access)
        {
            let of = self.type_of_value(past_transparent(ast, access.expression(ast)));
            literals = self.literals_member(of, &name);
        }
        let mut within = None;
        let mut way = Way::new();
        let mut at = access;
        while way.len() < LEVELS
            && matches!(
                at.kind(ast),
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
            )
        {
            if let Some(field) = self.field_accessed(at) {
                way.reverse();
                within = Some((field, way));
                break;
            }
            way.push(self.part_accessed(at));
            at = past_non_null(ast, at.expression(ast));
        }
        Of {
            field,
            within,
            literals,
            ty: self.type_of_value(access),
        }
    }

    /// Those of `given` that the flow does not tell of, and that may have run before `reference`:
    /// each that is written before it, or in a loop with it, and all where the object is there
    /// before the function is called.
    fn untold_before(&self, reference: Node, given: &GivenMember) -> Vec<Node> {
        let ast = self.ast;
        let is_before = |place: Node| {
            given.outlives
                || place.pos(ast) < reference.pos(ast)
                || find_ancestor(ast, place, |around| {
                    is_iteration_statement(ast, around, false)
                        && is_node_descendant_of(ast, reference, around)
                })
                .is_some()
        };
        (given.untold.iter().copied())
            .filter(|&place| is_before(place))
            .collect()
    }

    /// Whether the assignment to `place`, of a member by another name than `reference` has, is one
    /// that a later one by that other name has surely ended: where that is a constant's, and the
    /// member is its own.
    fn is_ended_by_its_own_name(
        &mut self,
        (reference, root): (Node, Option<Root>),
        place: Node,
        whole: Node,
        ends: &mut Ends,
    ) -> bool {
        let ast = self.ast;
        if put_of(ast, place).is_some()
            || !is_told_by_the_flow(ast, place)
            || function_around(ast, place) != function_around(ast, reference)
        {
            return false;
        }
        let Some(path) = self.path_named(place) else {
            return false;
        };
        let (Root::Variable(declaration), [Some(Part::Member(_))]) = (path.root, &*path.way) else {
            return false;
        };
        // (Nothing of a name that assigns once may have ended it.)
        if root == Some(path.root)
            || !is_var_const(ast, declaration)
            || self.assigned_to_members_of(declaration).len() < 2
        {
            return false;
        }
        self.is_met_there(reference, (path, place), whole, ends) == Some(false)
    }

    /// The assignments to a part of the variable, or of the member, that `value` names, wherever
    /// they run: a place that holds the object sees each, but one that another has ended before.
    pub(super) fn parts_given_to(&mut self, value: Node) -> Vec<GivenThere> {
        let Some(path) = self.member_path(value) else {
            return Vec::new();
        };
        if self.member_targets().is_empty() || path.root == Root::This {
            return Vec::new();
        }
        let ast = self.ast;
        let whole = get_source_file_of_node(ast, value);
        let reference = past_non_null(ast, value);
        let inside = path.inside;
        let of = self.what_is_read(reference, None);
        let Some((_, given)) = self.what_assigns((path, whole), of) else {
            return Vec::new();
        };
        let mut parts: Vec<(Node, Way)> = (given.parts.iter())
            .map(|(&place, way)| (place, way.clone()))
            .collect();
        parts.sort_unstable_by_key(|(place, _)| {
            (get_source_file_of_node(ast, *place), place.pos(ast))
        });
        let mut ends = Ends::default();
        parts.retain(|(place, way)| {
            let is_before = function_around(ast, *place) == inside
                && place.pos(ast) < reference.pos(ast)
                && is_told_by_the_flow(ast, *place);
            !is_before || self.is_part_met(reference, (*place, way), whole, &mut ends)
        });
        parts
            .into_iter()
            .map(|(place, part)| GivenThere {
                place,
                part,
                within: Way::new(),
                is_by_another: false,
            })
            .collect()
    }

    /// The assignments to the class's field `field`, or to a part of it, and what of it each gives.
    pub(super) fn assignments_of_a_field(&mut self, field: Node) -> Vec<GivenThere> {
        self.assigned_to_field(field)
            .iter()
            .map(|assigned| GivenThere {
                place: assigned.place,
                part: assigned.way.clone(),
                within: Way::new(),
                is_by_another: false,
            })
            .collect()
    }

    /// See [`Checker::members_met`]; none where nothing assigns the member.
    fn what_assigns(
        &mut self,
        (path, whole): (Path, Node),
        of: Of,
    ) -> Option<(usize, Rc<GivenMember>)> {
        let key = (path, of);
        if let Some(&number) = self.strict_check.assigned_members.numbers.get(&key) {
            let number = number?;
            let given = self.strict_check.assigned_members.given.get(number)?;
            return Some((number, Rc::clone(given)));
        }
        let (path, of) = &key;
        let given = self.find_what_assigns((path, whole), of);
        let members = &mut self.strict_check.assigned_members;
        let found = given.map(|given| {
            let given = Rc::new(given);
            members.given.push(Rc::clone(&given));
            (members.given.len().saturating_sub(1), given)
        });
        let number = found.as_ref().map(|(number, _)| *number);
        members.numbers.insert(key, number);
        found
    }

    /// See [`Checker::what_assigns`].
    fn find_what_assigns(&mut self, (path, whole): (&Path, Node), of: &Of) -> Option<GivenMember> {
        let (found, root) = self.assigned_by_name(path.root);
        let of_the_field =
            (of.field).map_or_else(|| Rc::from([]), |field| self.assigned_to_field(field));
        let start = match (&of.within, path.root) {
            (Some((field, way)), _) => Some((*field, way.clone())),
            (None, Root::Variable(start) | Root::Other(start)) => Some((start, path.way.clone())),
            (None, Root::This) => None,
        };
        // (Of a variable whose own are too many to tell apart, no other name's is told either, nor
        // is its own by another name: none of those would be seen to end it.)
        let mut by_others = if self.is_untold(path.root) {
            Vec::new()
        } else {
            self.assigned_by_other_names((start, path.inside), (&of.literals, of.ty))
        };
        by_others.retain(|(place, ..)| {
            let named = self.path_named(*place);
            !named.is_some_and(|named| self.is_untold(named.root))
        });
        if by_others.len() > PLACES {
            by_others.clear();
        }
        if found.is_empty() && of_the_field.is_empty() && by_others.is_empty() {
            return None;
        }
        let ast = self.ast;
        let mut known: FxHashMap<Node, Leaves> = FxHashMap::default();
        let outlives = self.outlives_a_call(path);
        let mut given = GivenMember {
            there: Given::of_a_member(ast, (whole, Vec::new()), FxHashMap::default()),
            always: Vec::new(),
            around: Vec::new(),
            untold: Vec::new(),
            outlives,
            is_the_whole_given: false,
            parts: FxHashMap::default(),
            within: FxHashMap::default(),
            by_others: FxHashSet::default(),
            is_any_left_out: false,
        };
        let mut named: FxHashSet<Node> = FxHashSet::default();
        let mut kept: FxHashMap<(Node, usize), usize> = FxHashMap::default();
        for assigned in found.iter() {
            let is_there = assigned.path.inside == path.inside;
            // (`this` is another value in another function.)
            if path.root == Root::This && !is_there {
                continue;
            }
            let place = assigned.place;
            let is_put = put_of(ast, place).is_some();
            if is_put && self.gives_what_no_place_holds(place) {
                given.is_any_left_out = true;
                continue;
            }
            if is_put {
                given.by_others.insert(place);
            }
            if is_put
                && let Root::Variable(declaration) = path.root
                && self.is_past_the_read(
                    (declaration, &path.way),
                    (place, &assigned.way),
                    &mut kept,
                )
            {
                named.insert(place);
                continue;
            }
            let leaves = match names(&path.way, &assigned.path.way) {
                Names::Itself if is_put => {
                    given.parts.insert(place, Way::new());
                    Leaves::TheValue
                }
                Names::Itself => self.left_by_a_member_s(place, &assigned.path),
                Names::APart(way) => {
                    given.parts.insert(place, way);
                    Leaves::TheValue
                }
                // (A source of `Object.assign` may lack the member.)
                Names::TheWhole(left) if is_put => {
                    given.within.insert(place, left);
                    Leaves::TheValue
                }
                Names::TheWhole(_) => Leaves::TheWhole,
                Names::Another => continue,
            };
            named.insert(place);
            let is_around =
                !is_there && is_node_descendant_of(ast, path.inside, assigned.path.inside);
            if is_there && is_told_by_the_flow(ast, place) {
                known.insert(place, leaves);
            } else if leaves == Leaves::TheWhole {
                // (What the member is a part of has it.)
                given.is_the_whole_given |= !is_around;
            } else if is_around {
                given.around.push(place);
            } else if is_there {
                given.untold.push(place);
            } else {
                given.always.push(place);
            }
        }
        for &place in &root {
            let inside = function_around(ast, place);
            given.is_the_whole_given |=
                inside != path.inside && !is_node_descendant_of(ast, path.inside, inside);
            known.insert(place, Leaves::TheWhole);
        }
        for assigned in of_the_field.iter() {
            let place = assigned.place;
            if named.contains(&place) || self.are_of_two_values(path, &assigned.path) {
                continue;
            }
            named.insert(place);
            if put_of(ast, place).is_some() {
                given.by_others.insert(place);
            }
            if !assigned.way.is_empty() || put_of(ast, place).is_some() {
                given.parts.insert(place, assigned.way.clone());
            }
            given.always.push(place);
        }
        for (place, (name, read), assigned) in by_others {
            if named.contains(&place)
                || name.is_some()
                    && self.is_past_the_read((name, &read), (place, &assigned), &mut kept)
            {
                continue;
            }
            if self.gives_what_no_place_holds(place) {
                given.is_any_left_out = true;
                continue;
            }
            given.by_others.insert(place);
            match names(&read, &assigned) {
                Names::Itself => {
                    if put_of(ast, place).is_some() {
                        given.parts.insert(place, Way::new());
                    }
                }
                Names::APart(way) => {
                    given.parts.insert(place, way);
                }
                Names::TheWhole(left) if put_of(ast, place).is_some() => {
                    given.within.insert(place, left);
                }
                Names::TheWhole(_) => {
                    given.is_the_whole_given = true;
                    continue;
                }
                Names::Another => continue,
            }
            named.insert(place);
            let inside = function_around(ast, place);
            if inside == path.inside && is_told_by_the_flow(ast, place) {
                known.insert(place, Leaves::TheValue);
            } else if inside == path.inside {
                given.untold.push(place);
            } else if is_node_descendant_of(ast, path.inside, inside) {
                given.around.push(place);
            } else {
                given.always.push(place);
            }
        }
        let mut before_the_start: Vec<Node> = Vec::new();
        if outlives {
            before_the_start.extend(known.keys());
            before_the_start.retain(|&place| !self.gives_what_no_place_holds(place));
        }
        given.there = Given::of_a_member(ast, (whole, before_the_start), known);
        Some(given)
    }

    /// Whether what `place` gives a member, or a container, has an empty array, and each that it
    /// has is made there and held by no place (`d.x = []`, `c.push({ x: [] })`). TypeScript has no
    /// type of its elements but by the casts of its readers, and those of another object, element or
    /// call may be of another array that the same literal made: of such a one, what assigns it by
    /// the member's own name alone is told.
    fn gives_what_no_place_holds(&mut self, place: Node) -> bool {
        let ast = self.ast;
        let value = if put_of(ast, place).is_some() {
            place
        } else {
            let assignment = place.parent(ast);
            if assignment.kind(ast) != SyntaxKind::BinaryExpression || assignment.left(ast) != place
            {
                return false;
            }
            assignment.right(ast)
        };
        let mut is_any = false;
        let mut pending = vec![value];
        while let Some(value) = pending.pop() {
            let value = past_transparent(ast, value);
            if let Some(operand) = cast_value(ast, value) {
                pending.push(operand);
                continue;
            }
            if object_ways(ast, value, &mut pending) {
                continue;
            }
            match value.kind(ast) {
                SyntaxKind::ArrayLiteralExpression => {
                    let elements = value.elements(ast);
                    is_any |= elements.is_empty();
                    pending.extend(elements.iter());
                }
                SyntaxKind::ObjectLiteralExpression => {
                    for property in value.properties(ast).iter() {
                        match property.kind(ast) {
                            SyntaxKind::PropertyAssignment => {
                                pending.push(property.initializer(ast));
                            }
                            SyntaxKind::ShorthandPropertyAssignment => {
                                pending.push(property.name(ast));
                            }
                            SyntaxKind::SpreadAssignment => {
                                pending.push(property.expression(ast));
                            }
                            _ => {}
                        }
                    }
                }
                SyntaxKind::SpreadElement => pending.push(value.expression(ast)),
                _ if self.may_hold_an_empty_array(value) => return false,
                _ => {}
            }
        }
        is_any
    }

    /// The variable and the way from it that the collection `collection` is told by, where a
    /// constant names it and nothing that the program gives it may be another array of no place.
    pub(super) fn collection_named(&mut self, collection: Node) -> Option<(Node, Way)> {
        let ast = self.ast;
        let path = self.member_path(collection)?;
        let Root::Variable(declaration) = path.root else {
            return None;
        };
        if !is_var_const(ast, declaration) {
            return None;
        }
        let at = past_non_null(ast, collection);
        let met = self.members_met(at, None);
        (met.given.is_empty() && !met.is_any_left_out).then_some((declaration, path.way))
    }

    /// Whether what `place` puts at the end of an array, at the way `put` of the variable
    /// `declaration`, is past the element that is read at `read` of it: one of those that
    /// [`Checker::elements_that_stay`] counts, by how far along `read` the array is in `kept`.
    fn is_past_the_read(
        &mut self,
        (declaration, read): (Node, &[Option<Part>]),
        (place, put): (Node, &[Option<Part>]),
        kept: &mut FxHashMap<(Node, usize), usize>,
    ) -> bool {
        let Some((_, array)) = put.split_last() else {
            return false;
        };
        let (Some(Some(Part::Member(name))), true) =
            (read.get(array.len()), read.starts_with(array))
        else {
            return false;
        };
        let Ok(position) = self.ast.names.text(name).parse::<usize>() else {
            return false;
        };
        if !is_put_at_the_end(self.ast, place) {
            return false;
        }
        let count = match kept.get(&(declaration, array.len())) {
            Some(&known) => known,
            None => {
                let count = self.elements_that_stay(declaration, array);
                kept.insert((declaration, array.len()), count);
                count
            }
        };
        position < count
    }

    /// How many elements the literal that the variable `declaration` is given, by its own name or by
    /// that of another variable, lists of the array at `way` of it, where nothing that is known
    /// moves the array's own elements, and no assignment to one of the variables or to its members
    /// gives another in its place; none of any other.
    fn elements_that_stay(&mut self, declaration: Node, way: &[Option<Part>]) -> usize {
        let mut named = (declaration, way.to_vec());
        for _ in 0..NAMES_TO_A_LITERAL {
            match self.listed_by((named.0, &named.1)) {
                Some(Listed::Elements(count)) => return count,
                Some(Listed::OfAnother(declaration, way)) => named = (declaration, way),
                None => return 0,
            }
        }
        0
    }

    /// See [`Checker::elements_that_stay`], by the variable's own name.
    fn listed_by(&mut self, (declaration, way): (Node, &[Option<Part>])) -> Option<Listed> {
        let ast = self.ast;
        let all = self.assigned_to_members_of(declaration);
        let given = self.places_given(declaration)?;
        let is_kept = given.places == [declaration]
            && all.iter().all(|other| {
                put_of(ast, other.place).is_some()
                    || rests(way, &other.way).is_none_or(|(_, beyond)| !beyond.is_empty())
            });
        if !is_kept {
            return None;
        }
        let symbol = self.get_symbol_of_declaration(declaration);
        let members = way.iter().map(|part| match part {
            Some(Part::Member(name)) => object_uses::Part::Member(Some(name.clone())),
            _ => object_uses::Part::Member(None),
        });
        if self.may_move_the_array(symbol, &members.collect::<Vec<_>>()) {
            return None;
        }
        let (value, member) = self.value_named_by(declaration)?;
        let mut at = past_transparent(ast, value);
        let mut left: Vec<&Option<Part>> = member.iter().chain(way).rev().collect();
        loop {
            match at.kind(ast) {
                SyntaxKind::Identifier
                | SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression => {
                    let path = self.member_path(at)?;
                    let Root::Variable(another) = path.root else {
                        return None;
                    };
                    let rest = left.into_iter().rev().cloned();
                    let way = path.way.into_iter().chain(rest).collect();
                    return Some(Listed::OfAnother(another, way));
                }
                SyntaxKind::ObjectLiteralExpression => {
                    let Some(Some(Part::Member(name))) = left.pop() else {
                        return None;
                    };
                    at = past_transparent(ast, self.listed_member(at, name)?);
                }
                SyntaxKind::ArrayLiteralExpression if left.is_empty() => {
                    return Some(Listed::Elements(self.listed_elements(at)));
                }
                _ => return None,
            }
        }
    }

    /// The value that the variable `declaration` is given where it is declared, and the member of
    /// that which it is, where a pattern names one.
    fn value_named_by(&self, declaration: Node) -> Option<(Node, Option<Option<Part>>)> {
        let ast = self.ast;
        let (value, member) = if declaration.kind(ast) == SyntaxKind::BindingElement {
            let pattern = declaration.parent(ast);
            if pattern.kind(ast) != SyntaxKind::ObjectBindingPattern
                || declaration.initializer(ast).is_some()
                || declaration.dot_dot_dot_token(ast).is_some()
                || pattern.parent(ast).kind(ast) != SyntaxKind::VariableDeclaration
            {
                return None;
            }
            let written = declaration.property_name(ast);
            let name = if written.is_some() {
                written
            } else {
                declaration.name(ast)
            };
            if name.kind(ast) != SyntaxKind::Identifier {
                return None;
            }
            let member = Some(Part::Member(name.text_name(ast)));
            (pattern.parent(ast).initializer(ast), Some(member))
        } else {
            (declaration.initializer(ast), None)
        };
        value.is_some().then_some((value, member))
    }

    /// The value of the member `name` that the object literal `literal` lists, where each that it
    /// has is listed.
    fn listed_member(&mut self, literal: Node, name: &Name) -> Option<Node> {
        let ast = self.ast;
        let mut value = None;
        for property in literal.properties(ast).iter() {
            let given = match property.kind(ast) {
                SyntaxKind::PropertyAssignment => property.initializer(ast),
                SyntaxKind::ShorthandPropertyAssignment => property.name(ast),
                _ => return None,
            };
            if self.name_it_writes(property).as_ref() == Some(name) {
                value = Some(given);
            }
        }
        value
    }

    /// Whether what `path` starts from is there before a call of the function that names it, and
    /// after: a variable of a function around it, or the instance that a method is called on.
    fn outlives_a_call(&self, path: &Path) -> bool {
        let ast = self.ast;
        let inside = path.inside;
        match path.root {
            Root::Variable(declaration) => function_around(ast, declaration) != inside,
            Root::This => {
                inside.is_some()
                    && is_function_like(ast, inside)
                    && inside.kind(ast) != SyntaxKind::Constructor
            }
            Root::Other(_) => false,
        }
    }

    /// The assignments to members of what `root` is, by a name of it; and what gives that itself a
    /// value, where it is a variable.
    fn assigned_by_name(&mut self, root: Root) -> (Rc<[Assigned]>, Vec<Node>) {
        match root {
            Root::Variable(declaration) => {
                let found = self.assigned_to_members_of(declaration);
                let given = if is_var_const(self.ast, get_root_declaration(self.ast, declaration)) {
                    vec![declaration]
                } else {
                    self.places_given(declaration)
                        .map_or_else(Vec::new, |given| given.places.clone())
                };
                (found, given)
            }
            Root::This => (self.assigned_to_members_of(Node::NIL), Vec::new()),
            Root::Other(_) => (Rc::from([]), Vec::new()),
        }
    }

    /// What the assignment to `place`, by the name that is read, whose members are `way`, leaves of
    /// what was there: nothing, where its value is surely told, and no other name of the object
    /// may give the member another.
    fn left_by_a_member_s(&mut self, place: Node, path: &Path) -> Leaves {
        let way = &path.way;
        // (Which element of an array it is, a method of that may change.)
        let is_surely_told = way.iter().all(|part| matches!(part, Some(Part::Member(_))))
            && !self.is_within_an_array(place)
            && !keeps_the_value_before(self.ast, place)
            && {
                let own = self.type_of_value(place);
                own.is_some() && self.has_an_empty_array(own) || self.is_given_a_plain_value(place)
            };
        if !is_surely_told {
            return Leaves::TheValue;
        }
        // (A read of a class's field meets each assignment to it, by whatever name.)
        let is_the_last = self.field_accessed(past_marks(self.ast, place)).is_some()
            || match path.root {
                Root::Variable(declaration) => self.is_named_by_it_alone(declaration, way),
                _ => false,
            };
        if is_the_last {
            Leaves::Nothing
        } else {
            Leaves::AsMade
        }
    }

    /// Whether the two paths, to the same field of the same class, are surely of two instances: each
    /// of a constant that the program makes one for.
    fn are_of_two_values(&self, one: &Path, other: &Path) -> bool {
        let ast = self.ast;
        let is_made = |path: &Path| match path.root {
            Root::Variable(declaration) if path.way.len() == 1 => {
                let value = declaration.initializer(ast);
                (is_var_const(ast, declaration)
                    && value.is_some()
                    && past_transparent(ast, value).kind(ast) == SyntaxKind::NewExpression)
                    .then_some(declaration)
            }
            _ => None,
        };
        matches!((is_made(one), is_made(other)), (Some(one), Some(other)) if one != other)
    }

    /// The member that `reference`, a name or an access, names, and the function that does.
    fn member_path(&mut self, reference: Node) -> Option<Path> {
        let ast = self.ast;
        let mut way: Way = Vec::new();
        let mut at = past_non_null(ast, reference);
        while matches!(
            at.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            if way.len() >= LEVELS {
                return None;
            }
            way.push(self.part_accessed(at));
            at = past_non_null(ast, at.expression(ast));
        }
        way.reverse();
        let root = match at.kind(ast) {
            SyntaxKind::ThisKeyword => Root::This,
            SyntaxKind::Identifier => self
                .variable_named(at)
                .map_or(Root::Other(at), Root::Variable),
            _ => Root::Other(at),
        };
        Some(Path {
            root,
            way,
            inside: function_around(ast, reference),
        })
    }

    /// See [`Checker::path_assigned`], found once.
    fn path_named(&mut self, place: Node) -> Option<Path> {
        if let Some(known) = self.strict_check.assigned_members.paths.get(&place) {
            return known.clone();
        }
        let path = self.path_assigned(place);
        let known = &mut self.strict_check.assigned_members.paths;
        known.insert(place, path.clone());
        path
    }

    /// Whether what `root` is has more assignments to its members than are told apart.
    fn is_untold(&mut self, root: Root) -> bool {
        let Root::Variable(declaration) = root else {
            return false;
        };
        self.assigned_to_members_of(declaration);
        let members = &self.strict_check.assigned_members;
        members.untold.contains(&declaration)
    }

    /// The member that `place` assigns: what a target names, or what of a container a call puts
    /// its argument in.
    fn path_assigned(&mut self, place: Node) -> Option<Path> {
        let Some(put) = put_of(self.ast, place) else {
            return self.member_path(place);
        };
        let (container, way) = self.container_of(&put)?;
        let mut path = self.member_path(container)?;
        path.way.extend(way);
        path.inside = function_around(self.ast, place);
        Some(path)
    }

    /// What the program gives the parts of the variable of `declaration` by the name of that, each
    /// with the way to it: the value of an assignment, or what a call puts in a container.
    pub(super) fn values_given_to_members(&mut self, declaration: Node) -> Vec<(Node, Way)> {
        let ast = self.ast;
        let mut found = Vec::new();
        for assigned in self.assigned_to_members_of(declaration).iter() {
            let place = assigned.place;
            if put_of(ast, place).is_some() {
                // (Each element of a spread is one.)
                if !is_spread_element(ast, place) {
                    found.push((place, assigned.way.clone()));
                }
                continue;
            }
            let mut target = self.hook_marked_target(place);
            while target.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
                target = target.parent(ast);
            }
            let assignment = target.parent(ast);
            if self.is_aliasing_assignment(assignment) && assignment.left(ast) == target {
                found.push((assignment.right(ast), assigned.way.clone()));
            }
        }
        found
    }

    /// What `put` puts its argument in, and the way to it from there.
    fn container_of(&mut self, put: &Put) -> Option<(Node, Way)> {
        let way = self.way_of_a_put(put)?;
        Some((put.container, way))
    }

    /// The declaration of the variable, or the parameter, that `name` surely names.
    pub(super) fn variable_named(&mut self, name: Node) -> Option<Node> {
        let mut names = self.written_names();
        names.follow_aliases();
        let symbol = self.sure_value(name, &mut names)?;
        let declaration = self.sym(symbol).value_declaration;
        // (A function's name is the function, not what it returns.)
        (declaration.is_some()
            && matches!(
                declaration.kind(self.ast),
                SyntaxKind::VariableDeclaration
                    | SyntaxKind::BindingElement
                    | SyntaxKind::Parameter
            ))
        .then_some(declaration)
    }

    /// The assignments to a member of the variable that `declaration` declares, or to a part of
    /// one, in the order of the program; of `this`, where it is nil.
    fn assigned_to_members_of(&mut self, declaration: Node) -> Rc<[Assigned]> {
        if let Some(known) = self
            .strict_check
            .assigned_members
            .of_variable
            .get(&declaration)
        {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let name = if declaration.is_nil() {
            None
        } else {
            let name = declaration.name(ast);
            if name.kind(ast) != SyntaxKind::Identifier {
                return Rc::from([]);
            }
            Some(name.text_name(ast))
        };
        let root = if declaration.is_nil() {
            Root::This
        } else {
            Root::Variable(declaration)
        };
        let places = self.member_targets().by_root.get(&name).cloned();
        let mut found = Vec::new();
        for place in places.unwrap_or_default() {
            if let Some(path) = self.path_assigned(place)
                && path.root == root
            {
                found.push(Assigned {
                    place,
                    way: path.way.clone(),
                    path,
                });
            }
        }
        // (Each `this` is asked for by the function that it is in.)
        let is_untold = declaration.is_some() && found.len() > PLACES;
        if is_untold {
            found.retain(|assigned| put_of(ast, assigned.place).is_none());
            if found.len() > PLACES {
                found.clear();
            }
        }
        let found: Rc<[Assigned]> = Rc::from(found);
        let members = &mut self.strict_check.assigned_members;
        if is_untold {
            members.untold.insert(declaration);
        }
        members.of_variable.insert(declaration, Rc::clone(&found));
        found
    }

    /// The assignments to the class's field `field`, or to a part of it, of any instance, in the
    /// order of the program.
    fn assigned_to_field(&mut self, field: Node) -> Rc<[Assigned]> {
        if let Some(known) = self.strict_check.assigned_members.of_field.get(&field) {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let name = field.name(ast).text_name(ast);
        let places = self.member_targets().by_member.get(&name).cloned();
        let mut found = Vec::new();
        let mut is_any_left_out = false;
        for place in places.unwrap_or_default() {
            let mut at = place;
            let mut beyond: Way = Vec::new();
            if let Some(put) = put_of(ast, place) {
                if is_any_left_out {
                    continue;
                }
                let Some((container, way)) = self.container_of(&put) else {
                    continue;
                };
                at = past_non_null(ast, container);
                beyond = way;
            }
            while matches!(
                at.kind(ast),
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
            ) {
                if self.field_accessed(at) == Some(field) {
                    beyond.reverse();
                    if let Some(mut path) = self.member_path(at) {
                        path.inside = function_around(ast, place);
                        found.push(Assigned {
                            place,
                            path,
                            way: beyond,
                        });
                    }
                    break;
                }
                beyond.push(self.part_accessed(at));
                at = past_non_null(ast, at.expression(ast));
            }
            // (Past that none of what calls put there is told, and then nothing.)
            if found.len() > PLACES && !is_any_left_out {
                is_any_left_out = true;
                found.retain(|assigned: &Assigned| put_of(ast, assigned.place).is_none());
            }
            if found.len() > PLACES {
                found.clear();
                break;
            }
        }
        let found: Rc<[Assigned]> = Rc::from(found);
        let members = &mut self.strict_check.assigned_members;
        members.of_field.insert(field, Rc::clone(&found));
        found
    }

    /// Whether TypeScript took the type of the variable, the parameter or the member that `site`
    /// gives a value from what an operator made of a `never` ([`HeldPart::is_made`]): the program
    /// writes none, and the value it starts with is that, or there is none.
    pub(super) fn is_typed_by_what_was_made(&mut self, site: Node) -> bool {
        let ast = self.ast;
        let mut place = past_marks(ast, site);
        let around = place.parent(ast);
        if matches!(
            around.kind(ast),
            SyntaxKind::VariableDeclaration
                | SyntaxKind::Parameter
                | SyntaxKind::PropertyDeclaration
        ) && around.name(ast) == place
        {
            place = around;
        }
        let (declaration, way) = match place.kind(ast) {
            SyntaxKind::VariableDeclaration
            | SyntaxKind::Parameter
            | SyntaxKind::PropertyDeclaration => (place, Way::new()),
            _ => {
                let is_an_access = matches!(
                    place.kind(ast),
                    SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                );
                let field = is_an_access.then(|| self.field_accessed(place)).flatten();
                if let Some(field) = field {
                    (field, Way::new())
                } else if let Some(path) = self.member_path(place)
                    && let Root::Variable(declaration) = path.root
                {
                    (declaration, path.way)
                } else {
                    return false;
                }
            }
        };
        if !matches!(
            declaration.kind(ast),
            SyntaxKind::VariableDeclaration
                | SyntaxKind::Parameter
                | SyntaxKind::PropertyDeclaration
        ) || declaration.type_(ast).is_some()
        {
            return false;
        }
        let value = declaration.initializer(ast);
        if value.is_nil() {
            return declaration.kind(ast) != SyntaxKind::Parameter;
        }
        self.empties_at(value).iter().any(|held| {
            held.is_made
                && self
                    .part_held(held, &way)
                    .is_some_and(|held| held.way.is_empty())
        })
    }

    /// The class's field of no written type that `access` reads, or writes.
    pub(super) fn field_accessed(&mut self, access: Node) -> Option<Node> {
        let ast = self.ast;
        if let Some(field) = super::held_empties::private_field(ast, access) {
            return Some(field);
        }
        let Some(Part::Member(name)) = self.member_accessed(access) else {
            return None;
        };
        let of = self.type_of_value(past_transparent(ast, access.expression(ast)));
        self.field_of_a_type(of, &name)
    }

    /// The class's field of no written type that the member `name` of a value of the type `ty` is.
    pub(super) fn field_of_a_type(&mut self, ty: TypeId, name: &Name) -> Option<Node> {
        if ty.is_nil() {
            return None;
        }
        let object = self.get_non_nullable_type(ty);
        let object = self.get_apparent_type(object);
        let property = self.get_property_of_type(object, name);
        if property.is_nil() {
            return None;
        }
        let field = self.sym(property).value_declaration;
        is_a_field_of_no_type(self.ast, field).then_some(field)
    }

    /// See [`AssignedMembers::targets`], found once.
    pub(super) fn member_targets(&self) -> &Targets {
        let ast = self.ast;
        self.strict_check.assigned_members.targets.get_or_init(|| {
            let mut targets = Targets::default();
            let mut all: Vec<Node> = Vec::new();
            let is_written =
                |file: &Node| !with_source_file_info(ast, *file, |info| info.is_declaration_file);
            let mut pending: Vec<Node> = self.files.iter().copied().filter(is_written).collect();
            pending.reverse();
            while let Some(node) = pending.pop() {
                if matches!(
                    node.kind(ast),
                    SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                ) && get_assignment_target_kind(ast, self.hook_marked_target(node))
                    != AssignmentKind::NONE
                {
                    targets.add(ast, node, node);
                    all.push(node);
                }
                if node.kind(ast) == SyntaxKind::CallExpression {
                    let first = all.len();
                    add_puts(ast, node, &mut all);
                    for &place in all.get(first..).unwrap_or_default() {
                        if let Some(put) = put_of(ast, place) {
                            targets.add(ast, past_non_null(ast, put.container), place);
                        }
                    }
                }
                let from = pending.len();
                node.for_each_child(ast, |child| {
                    pending.push(child);
                    false
                });
                if let Some(children) = pending.get_mut(from..) {
                    children.reverse();
                }
            }
            targets.all = Rc::new(all);
            targets
        })
    }

    /// What `target`, of an assignment to a member, gives the name of its empty arrays to, and its
    /// type there ([`Checker::name_empties`]).
    pub(super) fn holder_of_a_member(&mut self, target: Node) -> (Node, TypeId) {
        let ast = self.ast;
        let own = self.type_of_value(target);
        let mut at = target;
        while matches!(
            at.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            if let Some(field) = self.field_accessed(at) {
                return (field, own);
            }
            at = past_non_null(ast, at.expression(ast));
        }
        let declaration = if at.kind(ast) == SyntaxKind::Identifier {
            self.variable_named(at)
        } else {
            None
        };
        (declaration.unwrap_or(Node::NIL), own)
    }
}

// The places of a written type.
impl Checker<'_> {
    /// Who holds the element of an empty array that an assignment gave what `reference` reads, a
    /// variable or a member of the type `declared`, which the program writes: where TypeScript
    /// narrowed the type by the assignment (`const s: string | number = w ? c[0]! : "b";`), it
    /// says nothing of the element.
    pub(super) fn elements_narrowed_by(
        &mut self,
        reference: Node,
        declared: TypeId,
    ) -> Vec<HeldPart> {
        let own = self.type_of_value(reference);
        if own.is_nil()
            || own == declared
            || !self.ty(declared).flags.intersects(TypeFlags::UNION)
            || !self.is_any_given()
            || self.is_type_assignable_to(declared, own)
        {
            return Vec::new();
        }
        let places = self.places_that_narrow(reference);
        let mut found: Vec<HeldPart> = Vec::new();
        for place in places {
            for held in self.empties_declared(place).iter() {
                let is_an_element = held.way.is_empty()
                    && self.is_never(held.own)
                    && held.holder != Holder::NoOne
                    && !held.is_cast;
                if !is_an_element {
                    continue;
                }
                let mut held = held.clone();
                if held.holder == Holder::Place {
                    held.place = self.get_assignment_reduced_type(declared, held.place);
                }
                if !found.contains(&held) {
                    found.push(held);
                }
            }
        }
        found
            .into_iter()
            .filter_map(|held| self.part_after_tests(reference, held))
            .collect()
    }

    /// Whether the target `place` starts from what `reference` starts from.
    fn is_by_the_name(&mut self, reference: Node, place: Node) -> bool {
        let paths = (self.member_path(reference), self.member_path(place));
        matches!(paths, (Some(one), Some(other)) if one.root == other.root)
    }

    /// The assignments, by what each is followed from ([`Checker::empties_declared`]), that the
    /// flow leads from to `reference`, of a variable or a member of a written type.
    fn places_that_narrow(&mut self, reference: Node) -> Vec<Node> {
        let ast = self.ast;
        let name = past_non_null(ast, reference);
        let inside = function_around(ast, reference);
        if name.kind(ast) != SyntaxKind::Identifier {
            return self
                .members_met(reference, None)
                .given
                .into_iter()
                .filter(|given| {
                    given.part.is_empty()
                        && function_around(ast, given.place) == inside
                        && put_of(ast, given.place).is_none()
                        && self.is_by_the_name(name, given.place)
                })
                .map(|given| given.place)
                .collect();
        }
        let Some(declaration) = self.variable_named(name) else {
            return Vec::new();
        };
        let Some(given) = self.places_given(declaration) else {
            return Vec::new();
        };
        let met = self.places_met(name, Read::Variable(declaration), &given);
        // (What another function gives it, TypeScript does not narrow it by.)
        met.iter()
            .filter(|&&place| {
                let given = function_around(ast, place);
                given == inside || is_node_descendant_of(ast, inside, given)
            })
            .map(|&place| value_of_a_typed(ast, place))
            .collect()
    }
}

/// What the value of `place`, which gives a variable of a written type one, is followed from: of its
/// declaration, its name.
pub(super) fn value_of_a_typed(ast: &Ast, place: Node) -> Node {
    if place.kind(ast) == SyntaxKind::VariableDeclaration && place.type_(ast).is_some() {
        place.name(ast)
    } else {
        place
    }
}

impl Targets {
    /// Adds `place`, which assigns what the access `target` names, or a part of it.
    fn add(&mut self, ast: &Ast, target: Node, place: Node) {
        let mut met: Vec<Name> = Vec::new();
        let mut at = target;
        while matches!(
            at.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            if met.len() >= LEVELS {
                return;
            }
            let name = if at.kind(ast) == SyntaxKind::PropertyAccessExpression {
                Some(at.name(ast).text_name(ast))
            } else {
                let key = past_transparent(ast, at.argument_expression(ast));
                is_string_literal_like(ast, key).then(|| key.text_name(ast))
            };
            if let Some(name) = name
                && !met.contains(&name)
            {
                self.by_member.entry(name.clone()).or_default().push(place);
                met.push(name);
            }
            at = past_non_null(ast, at.expression(ast));
        }
        let root = match at.kind(ast) {
            SyntaxKind::Identifier => Some(at.text_name(ast)),
            SyntaxKind::ThisKeyword => None,
            _ => return,
        };
        self.by_root.entry(root).or_default().push(place);
    }
}

/// How a target that goes the way `assigned` from a value names the member that is the way `read`
/// from the same.
fn names(read: &[Option<Part>], assigned: &[Option<Part>]) -> Names {
    let Some((left, beyond)) = super::shared_parts::rests(read, assigned) else {
        return Names::Another;
    };
    if !left.is_empty() {
        Names::TheWhole(left.to_vec())
    } else if beyond.is_empty() {
        Names::Itself
    } else {
        Names::APart(beyond.to_vec())
    }
}

/// Whether the flow has a node of its own for an assignment to `target`: not where a key on the way
/// is no literal and no name; or for the call that puts that in a container.
fn is_told_by_the_flow(ast: &Ast, target: Node) -> bool {
    if let Some(put) = put_of(ast, target) {
        return !is_optional_chain(ast, put.call);
    }
    let mut at = past_marks(ast, target);
    loop {
        match at.kind(ast) {
            SyntaxKind::ElementAccessExpression => {
                let key = at.argument_expression(ast);
                let is_a_literal =
                    is_string_literal_like(ast, key) || key.kind(ast) == SyntaxKind::NumericLiteral;
                if !is_a_literal && !is_entity_name_expression(ast, key) {
                    return false;
                }
                at = at.expression(ast);
            }
            SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression => at = at.expression(ast),
            SyntaxKind::Identifier | SyntaxKind::ThisKeyword => return true,
            _ => return false,
        }
    }
}
