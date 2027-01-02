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

use super::ends_of_calls::{Ends, is_called_unseen};
use super::given_by_calls::Calls;
use super::held_empties::{HeldPart, Holder};
use super::joint_types::Part;
use super::listed_elements::{ReadByNoName, is_called_by_its_name};
use super::map_values::{is_an_access, may_be_accessed_within};
use super::met_values::{
    Given, Leaves, Read, function_around, is_a_field_of_no_type, keeps_the_value_before, past_marks,
};
use super::moved_elements::{Moved, Moves};
use super::object_uses;
use super::pattern_values::index_named;
use super::put_values::{Put, add_puts, is_put_at_the_end, put_of};
use super::second_names::{Known, LiteralsMember};
use super::shared_parts::{Way, rests};
use super::written_values::{cast_value, object_ways, past_non_null, past_transparent};
use crate::prelude::*;
use std::cell::OnceCell;

/// Most names, each of another's value, that a constant is told through.
const NAMES: usize = 16;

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
    /// The calls of each function ([`super::given_by_calls`]).
    pub(super) calls: Calls,
    /// By function: the flow at its ends ([`super::ends_of_calls`]).
    pub(super) ends: FxHashMap<(Node, Ends), Option<Rc<[FlowNodeId]>>>,
    /// By text: the names of members that the program writes.
    pub(super) member_names: Option<FxHashMap<Name, Vec<Node>>>,
    /// The values whose members the program reads by no name that it writes; none where these may be
    /// any.
    pub(super) read_by_no_name: Option<ReadByNoName>,
    /// By class's field: whether the elements of its array stay where they are
    /// ([`super::listed_elements`]).
    pub(super) stay_in_fields: FxHashMap<Node, bool>,
    /// Whether the elements of an array may be moved ([`super::moved_elements`]).
    pub(super) moves: Moves,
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
    /// By the text of a name: those of the constants that are declared as no more than its value.
    by_value: FxHashMap<Name, Vec<Name>>,
    /// Each, by file, in the order of the program.
    pub(super) by_file: Rc<Vec<(Node, Vec<Node>)>>,
    /// Whether the program declares a member that is called where no call is written
    /// ([`super::ends_of_calls`]).
    pub(super) calls_unseen: bool,
    /// The calls of each file, and where it makes an instance of a class.
    pub(super) calls: Rc<Vec<(Node, Vec<Node>)>>,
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
    /// Those that were left out, as they give such an array alone, and what of the member each gives.
    left_out: Vec<(Node, Way)>,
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
    /// What may give it, or a part of it, an array that no place holds, by another name or by a call:
    /// each with that part.
    pub(super) left_out: Vec<(Node, Way)>,
}

/// By what an assignment names, what assigns that, and which of it a read there would meet: of the
/// assignments that one read asks of.
type Ended = FxHashMap<(Root, Way), Option<(Rc<GivenMember>, FxHashSet<Node>)>>;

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

impl Names {
    /// What of the member that is read it gives, where it may give any.
    fn part_given(self) -> Option<Way> {
        match self {
            Names::Itself | Names::TheWhole(_) => Some(Way::new()),
            Names::APart(way) => Some(way),
            Names::Another => None,
        }
    }
}

impl Checker<'_> {
    /// What `reference`, a name or an access of a member, meets of the assignments to it, to a part
    /// of it, and to what it is a part of; where `field` is the class's field that it reads, of
    /// every assignment to that.
    pub(super) fn members_met(&mut self, reference: Node, field: Option<Node>) -> MetMembers {
        let as_made = MetMembers {
            given: Vec::new(),
            is_as_made: true,
            left_out: Vec::new(),
        };
        if self.member_targets().is_empty() {
            return as_made;
        }
        let Some(path) = self.member_path(reference) else {
            return as_made;
        };
        let whole = get_source_file_of_node(self.ast, reference);
        let of = self.what_is_read(reference, field);
        let Some((number, given)) = self.what_assigns((path.clone(), whole), of) else {
            return as_made;
        };
        let met = self.places_met(reference, Read::Member(number), &given.there);
        let is_as_made = given.is_the_whole_given || met.contains(&whole);
        let mut ends = Ended::default();
        let mut places = Vec::new();
        for &place in met.iter().filter(|&&met| met != whole) {
            // (Of a part, a later assignment to that may have ended it.)
            if (given.parts.get(&place).filter(|part| !part.is_empty())).is_none_or(|part| {
                self.is_part_met((reference, &path), (place, part), whole, &mut ends)
            }) {
                places.push(place);
            }
        }
        if is_as_made {
            places.extend(given.around.iter().copied());
        }
        places.extend(given.always.iter().copied());
        places.extend(self.untold_before(reference, &given));
        places.retain(|&place| {
            !self.is_ended_by_its_own_name((reference, path.root), place, whole, &mut ends)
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
            left_out: given.left_out.clone(),
        }
    }

    /// Whether the assignment to `place`, of the `part` of what `path` is, which `reference` names, is
    /// one that a read of that part there would meet.
    fn is_part_met(
        &mut self,
        (reference, path): (Node, &Path),
        (place, part): (Node, &[Option<Part>]),
        whole: Node,
        ends: &mut Ended,
    ) -> bool {
        let mut path = path.clone();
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
        ends: &mut Ended,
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
            && let Some((of, part)) = self.accessed_within(at)
        {
            if let Some(field) = self.field_accessed(at) {
                way.reverse();
                within = Some((field, way));
                break;
            }
            way.push(part);
            at = past_non_null(ast, of);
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
        (reference, root): (Node, Root),
        place: Node,
        whole: Node,
        ends: &mut Ended,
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
        if root == path.root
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
        let Some((_, given)) = self.what_assigns((path.clone(), whole), of) else {
            return Vec::new();
        };
        let mut parts: Vec<(Node, Way)> = (given.parts.iter())
            .map(|(&place, way)| (place, way.clone()))
            .collect();
        parts.sort_unstable_by_key(|(place, _)| {
            (get_source_file_of_node(ast, *place), place.pos(ast))
        });
        let mut ends = Ended::default();
        parts.retain(|(place, way)| {
            let is_before = function_around(ast, *place) == inside
                && place.pos(ast) < reference.pos(ast)
                && is_told_by_the_flow(ast, *place);
            !is_before || self.is_part_met((reference, &path), (*place, way), whole, &mut ends)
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
            there: Given::of_a_member(ast, whole, FxHashMap::default()),
            always: Vec::new(),
            around: Vec::new(),
            untold: Vec::new(),
            outlives,
            is_the_whole_given: false,
            parts: FxHashMap::default(),
            within: FxHashMap::default(),
            by_others: FxHashSet::default(),
            left_out: Vec::new(),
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
                let part = names(&path.way, &assigned.path.way).part_given();
                given.left_out.extend(part.map(|part| (place, part)));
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
                let part = names(&read, &assigned).part_given();
                given.left_out.extend(part.map(|part| (place, part)));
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
        given.there = Given::of_a_member(ast, whole, known);
        if outlives {
            let before = self.left_by_earlier_calls(path, &given.there);
            given.there.starts_with(before);
        }
        Some(given)
    }

    /// Those of the places of `given`, of what `path` names, that an earlier call of the function
    /// that reads it may have left there. (Of an array that no place holds, TypeScript has no type
    /// but by its readers: that is told of a constant's object alone, which is one at each call, and
    /// by the ends of the function that the program writes.)
    fn left_by_earlier_calls(&mut self, path: &Path, given: &Given) -> Vec<Node> {
        let (bare, mut held): (Vec<Node>, Vec<Node>) = (given.places.iter().copied().skip(1))
            .partition(|&place| self.gives_what_no_place_holds(place));
        if !held.is_empty() {
            let left = self.left_at_the_ends(path.inside, given, Ends::Any);
            held.retain(|place| left.contains(place));
        }
        let is_of_one = matches!(path.root, Root::Variable(declaration)
            if is_var_const(self.ast, declaration));
        if is_of_one && !bare.is_empty() {
            let left = self.left_at_the_ends(path.inside, given, Ends::Written);
            let is_left = |place: &Node| left.contains(place) && put_of(self.ast, *place).is_none();
            held.extend(bare.into_iter().filter(is_left));
        }
        held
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
    /// constant names it and nothing that the program gives it at the key `at`, or at any, may be
    /// another array of no place.
    pub(super) fn collection_named(
        &mut self,
        collection: Node,
        at: Option<&Part>,
    ) -> Option<(Node, Way)> {
        let ast = self.ast;
        let path = self.member_path(collection)?;
        let Root::Variable(declaration) = path.root else {
            return None;
        };
        if !is_var_const(ast, declaration) {
            return None;
        }
        self.has_as_made(collection, at)
            .then_some((declaration, path.way))
    }

    /// Whether nothing that a read of `collection` meets gives it another value at the key `part`, or
    /// at any, than what it was made with: what is put in one of its values is not one.
    pub(super) fn has_as_made(&mut self, collection: Node, part: Option<&Part>) -> bool {
        let met = self.members_met(past_non_null(self.ast, collection), None);
        let is_at_another = |given: &Way| {
            part.is_some_and(|part| {
                rests(given, std::slice::from_ref(&Some(part.clone()))).is_none()
            })
        };
        let is_within_a_value = |part: &Way| part.len() > 1 || is_at_another(part);
        met.given.iter().all(|given| is_within_a_value(&given.part))
            && (met.left_out.iter()).all(|(_, part)| is_within_a_value(part))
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
        let mut by_a_call = Vec::new();
        while let Some((of, part)) = self.accessed_within(at) {
            if way.len() >= LEVELS {
                return None;
            }
            if at.kind(ast) == SyntaxKind::CallExpression && matches!(part, Some(Part::Member(_))) {
                by_a_call.push((way.len(), is_called_by_its_name(ast, at)));
            }
            way.push(part);
            at = past_non_null(ast, of);
        }
        way.reverse();
        let root = match at.kind(ast) {
            SyntaxKind::ThisKeyword => Root::This,
            SyntaxKind::Identifier => match self.variable_named(at) {
                Some(declaration) => Root::Variable(self.variable_behind(declaration)),
                None => Root::Other(at),
            },
            _ => Root::Other(at),
        };
        // (An `at`, and each position past one, is of any element where the program may move those
        // of its array.)
        let past = |from_the_end: usize| way.len().saturating_sub(from_the_end.saturating_add(1));
        let by_a_call: Vec<(usize, bool)> = (by_a_call.iter())
            .map(|&(from_the_end, by_its_name)| (past(from_the_end), by_its_name))
            .collect();
        let first = by_a_call.last().map_or(way.len(), |&(first, _)| first);
        // (From the root on.)
        let mut is_past_a_named = false;
        for position in first..way.len() {
            let called = by_a_call.iter().find(|(at, _)| *at == position);
            is_past_a_named |= called.is_some_and(|&(_, by_its_name)| by_its_name);
            let moved = match called {
                _ if is_past_a_named => Moved::ToAnotherOrUnknown,
                Some(_) => Moved::ToAnother,
                None => continue,
            };
            let array = way.get(..position).unwrap_or_default();
            let is_told = matches!(way.get(position), Some(Some(Part::Member(name)))
                if index_named(ast.names.text(name)).is_some());
            if !is_told || !self.may_be_moved_at(root, array, moved) {
                continue;
            }
            if let Some(part) = way.get_mut(position) {
                *part = Some(Part::Element);
            }
        }
        Some(Path {
            root,
            way,
            inside: function_around(ast, reference),
        })
    }

    /// Whether the program may move the elements of the array at `way` of what `root` has, as `moved` has
    /// it: of one that no variable names, it may.
    fn may_be_moved_at(&mut self, root: Root, way: &[Option<Part>], moved: Moved) -> bool {
        let Root::Variable(declaration) = root else {
            return true;
        };
        // (What is put in a `Map`'s array is there at each of its positions that is not told, and the
        // base does not follow it there.)
        if moved == Moved::ToAnother || way.iter().any(|part| matches!(part, Some(Part::Value(_))))
        {
            return !self.leaves_its_elements((declaration, way), (Moved::ToAnother, None));
        }
        !self.has_its_own_literal((declaration, way))
            || !self.leaves_its_elements((declaration, way), (moved, None))
    }

    /// The variable whose value the constant of `declaration` is no more than another name of
    /// (`const d = c;`), where nothing gives that another: the two are one.
    fn variable_behind(&mut self, declaration: Node) -> Node {
        let ast = self.ast;
        let mut declaration = declaration;
        for _ in 0..NAMES {
            let Some(name) = name_it_is_declared_as(ast, declaration) else {
                break;
            };
            let Some(another) = self.variable_named(name) else {
                break;
            };
            let is_given_once = is_var_const(ast, get_root_declaration(ast, another))
                || (self.places_given(another)).is_some_and(|given| given.places == [another]);
            if !is_given_once {
                break;
            }
            declaration = another;
        }
        declaration
    }

    /// The names of what the name `of` is of, and of each constant that is declared as no more than
    /// that.
    pub(super) fn names_that_may_be(&self, of: &str) -> FxHashSet<Name> {
        let ast = self.ast;
        let by_value = &self.member_targets().by_value;
        let mut met: FxHashSet<Name> = FxHashSet::default();
        let first = by_value.keys().find(|&key| ast.names.text(key) == of);
        let mut pending: Vec<&Name> = first.into_iter().collect();
        while let Some(at) = pending.pop() {
            if met.insert(at.clone()) {
                pending.extend(by_value.get(at).into_iter().flatten());
            }
        }
        met
    }

    /// The targets that start from the name `name`, or from that of a constant which may be another
    /// of the same value, in the order of the program.
    fn targets_from(&self, name: Option<&Name>) -> Vec<Node> {
        let ast = self.ast;
        let targets = self.member_targets();
        let own = targets.by_root.get(&name.cloned()).cloned();
        let mut found = own.unwrap_or_default();
        let Some(name) = name.filter(|name| targets.by_value.contains_key(name)) else {
            return found;
        };
        let mut met: FxHashSet<&Name> = FxHashSet::from_iter([name]);
        let mut pending = vec![name];
        while let Some(name) = pending.pop() {
            for other in targets.by_value.get(name).into_iter().flatten() {
                if met.insert(other) {
                    found.extend(
                        targets
                            .by_root
                            .get(&Some(other.clone()))
                            .into_iter()
                            .flatten(),
                    );
                    pending.push(other);
                }
            }
        }
        found.sort_unstable_by_key(|place| (get_source_file_of_node(ast, *place), place.pos(ast)));
        found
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

    /// What the name of a member starts from, and the way from there to what it names.
    pub(super) fn name_and_way(&mut self, reference: Node) -> Option<(Root, Way)> {
        self.member_path(reference)
            .map(|path| (path.root, path.way))
    }

    /// The same of what `place` assigns, or of where a call puts it.
    pub(super) fn name_and_way_assigned(&mut self, place: Node) -> Option<(Root, Way)> {
        self.path_named(place).map(|path| (path.root, path.way))
    }

    /// The assignments to a part of the variable, or of the class's field, that `declaration`
    /// declares, each with the way to that.
    pub(super) fn ways_assigned(&mut self, declaration: Node) -> Vec<(Node, Way)> {
        let assigned = if declaration.kind(self.ast) == SyntaxKind::PropertyDeclaration {
            self.assigned_to_field(declaration)
        } else {
            self.assigned_to_members_of(declaration)
        };
        let ways = assigned.iter();
        ways.map(|assigned| (assigned.place, assigned.way.clone()))
            .collect()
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
        let mut found = Vec::new();
        for place in self.targets_from(name.as_ref()) {
            if let Some(path) = self.path_named(place)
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
            while let Some((of, part)) = self.accessed_within(at) {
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
                beyond.push(part);
                at = past_non_null(ast, of);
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
        if !is_an_access(ast, access) {
            return None;
        }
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
            let mut by_file: Vec<(Node, Vec<Node>)> = Vec::new();
            let mut all: Vec<Node> = Vec::new();
            let mut calls: Vec<(Node, Vec<Node>)> = Vec::new();
            let is_written =
                |file: &Node| !with_source_file_info(ast, *file, |info| info.is_declaration_file);
            let mut pending: Vec<Node> = self.files.iter().copied().filter(is_written).collect();
            pending.reverse();
            while let Some(node) = pending.pop() {
                if let Some((_, known)) = by_file.last_mut() {
                    known.append(&mut all);
                }
                if matches!(
                    node.kind(ast),
                    SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                ) && get_assignment_target_kind(ast, self.hook_marked_target(node))
                    != AssignmentKind::NONE
                {
                    targets.add(ast, node, node);
                    all.push(node);
                }
                targets.calls_unseen |= is_called_unseen(ast, node);
                if node.kind(ast) == SyntaxKind::SourceFile {
                    calls.push((node, Vec::new()));
                    by_file.push((node, Vec::new()));
                }
                if is_call_or_new_expression(ast, node)
                    && let Some((_, calls)) = calls.last_mut()
                {
                    calls.push(node);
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
                if let Some(value) = name_it_is_declared_as(ast, node) {
                    let names = targets.by_value.entry(value.text_name(ast)).or_default();
                    names.push(node.name(ast).text_name(ast));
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
            if let Some((_, known)) = by_file.last_mut() {
                known.append(&mut all);
            }
            targets.by_file = Rc::new(by_file);
            targets.calls = Rc::new(calls);
            targets
        })
    }

    /// What `target`, of an assignment to a member, gives the name of its empty arrays to, and its
    /// type there ([`Checker::name_empties`]).
    pub(super) fn holder_of_a_member(&mut self, target: Node) -> (Node, TypeId) {
        let ast = self.ast;
        let own = self.type_of_value(target);
        let mut at = target;
        while let Some((of, _)) = self.accessed_within(at) {
            if let Some(field) = self.field_accessed(at) {
                return (field, own);
            }
            at = past_non_null(ast, of);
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

/// The name that the constant of `declaration`, of no written type, is declared as no more than the
/// value of.
pub(super) fn name_it_is_declared_as(ast: &Ast, declaration: Node) -> Option<Node> {
    if declaration.kind(ast) != SyntaxKind::VariableDeclaration
        || declaration.type_(ast).is_some()
        || declaration.initializer(ast).is_nil()
        || declaration.name(ast).kind(ast) != SyntaxKind::Identifier
        || !is_var_const(ast, declaration)
    {
        return None;
    }
    let value = past_non_null(ast, declaration.initializer(ast));
    (value.kind(ast) == SyntaxKind::Identifier).then_some(value)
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
        while let Some(of) = may_be_accessed_within(ast, at) {
            if met.len() >= LEVELS {
                return;
            }
            let name = if at.kind(ast) == SyntaxKind::PropertyAccessExpression {
                Some(at.name(ast).text_name(ast))
            } else if at.kind(ast) == SyntaxKind::CallExpression {
                None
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
            at = past_non_null(ast, of);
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
