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
//! What it does not own: an assignment of the object under a second name (`const d = c; d.x = …`
//! of a literal's member), which TypeScript's own narrowing does not see either.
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
use super::shared_parts::Way;
use super::written_values::{past_non_null, past_transparent};
use crate::prelude::*;
use std::cell::OnceCell;

/// Most assignments to the members of one variable, or to one field, that are told apart: of more,
/// none is told.
const PLACES: usize = 1024;

/// Most members that the name of a member goes through.
const LEVELS: usize = 64;

/// The assignments of a program to members.
#[derive(Default)]
pub(super) struct AssignedMembers {
    /// The targets, by what the program writes there alone.
    targets: OnceCell<Targets>,
    /// By variable: those to a member of it, or to a part of one.
    of_variable: FxHashMap<Node, Rc<[Assigned]>>,
    /// By class's field: those to it, or to a part of it.
    of_field: FxHashMap<Node, Rc<[Assigned]>>,
    /// By member as a function reads it, and the class's field that it is there: its number. (By
    /// one name a union's member is the field of one class past a test, and of another past its
    /// other branch.)
    numbers: FxHashMap<(Path, Option<Node>), usize>,
    /// By that number: what assigns it.
    given: Vec<Rc<GivenMember>>,
    /// By variable: the ways to what something else names of its values ([`super::other_names`]).
    pub(super) other_names: FxHashMap<Node, Option<Rc<FxHashSet<Way>>>>,
}

/// The targets of the assignments to members, by the text of the name that the program starts from
/// (none: `this`), and by that of each member on the way.
#[derive(Default)]
struct Targets {
    by_root: FxHashMap<Option<Name>, Vec<Node>>,
    by_member: FxHashMap<Name, Vec<Node>>,
}

/// The value that the name of a member starts from.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Root {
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
    /// Whether another function assigns what the member is a part of: that is met always too.
    is_the_whole_given: bool,
    /// By any of these: what of the member it gives, where it is no more than a part.
    parts: FxHashMap<Node, Way>,
}

/// What a read of a member meets.
#[derive(Default)]
pub(super) struct MetMembers {
    /// The targets of the assignments, and what of the member each gives.
    pub(super) given: Vec<(Node, Way)>,
    /// Whether it may be what it was where the value that it is a member of was made or given.
    pub(super) is_as_made: bool,
}

/// How an assignment's target names the member that is read.
enum Names {
    Itself,
    /// A part of it.
    APart(Way),
    /// What it is a part of.
    TheWhole,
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
        };
        if field.is_none() && !self.is_any_member_given(reference) {
            return as_made;
        }
        let Some(path) = self.member_path(reference) else {
            return as_made;
        };
        let whole = get_source_file_of_node(self.ast, reference);
        let Some((number, given)) = self.what_assigns((path, whole), field) else {
            return as_made;
        };
        let met = self.places_met(reference, Read::Member(number), &given.there);
        let is_as_made = given.is_the_whole_given || met.contains(&whole);
        let mut places = Vec::new();
        for &place in met.iter().filter(|&&met| met != whole) {
            // (Of a part, a later assignment to that may have ended it.)
            if given
                .parts
                .get(&place)
                .is_none_or(|part| self.is_part_met(reference, (place, part), whole))
            {
                places.push(place);
            }
        }
        if is_as_made {
            places.extend(given.around.iter().copied());
        }
        places.extend(given.always.iter().copied());
        let given = places
            .into_iter()
            .map(|place| {
                let part = given.parts.get(&place).cloned().unwrap_or_default();
                (place, part)
            })
            .collect();
        MetMembers { given, is_as_made }
    }

    /// Whether the assignment to `place`, of the `part` of what `reference` names, is one that a
    /// read of that part there would meet.
    fn is_part_met(
        &mut self,
        reference: Node,
        (place, part): (Node, &[Option<Part>]),
        whole: Node,
    ) -> bool {
        let Some(mut path) = self.member_path(reference) else {
            return true;
        };
        path.way.extend(part.iter().cloned());
        let Some((number, given)) = self.what_assigns((path, whole), None) else {
            return true;
        };
        let met = self.places_met(reference, Read::Member(number), &given.there);
        met.contains(&place)
    }

    /// The assignments to a part of the variable, or of the member, that `value` names, wherever
    /// they run: a place that holds the object sees each, but one that another has ended before.
    pub(super) fn parts_given_to(&mut self, value: Node) -> Vec<(Node, Way)> {
        let Some(path) = self.member_path(value) else {
            return Vec::new();
        };
        let Root::Variable(declaration) = path.root else {
            return Vec::new();
        };
        let ast = self.ast;
        let whole = get_source_file_of_node(ast, value);
        let reference = past_non_null(ast, value);
        let mut found = Vec::new();
        for assigned in self.assigned_to_members_of(declaration).iter() {
            let Names::APart(way) = names(&path.way, &assigned.way) else {
                continue;
            };
            let place = assigned.place;
            let is_before = assigned.path.inside == path.inside
                && place.pos(ast) < reference.pos(ast)
                && is_told_by_the_flow(ast, place);
            if !is_before || self.is_part_met(reference, (place, &way), whole) {
                found.push((place, way));
            }
        }
        found
    }

    /// The assignments to the class's field `field`, or to a part of it, and what of it each gives.
    pub(super) fn assignments_of_a_field(&mut self, field: Node) -> Vec<(Node, Way)> {
        self.assigned_to_field(field)
            .iter()
            .map(|assigned| (assigned.place, assigned.way.clone()))
            .collect()
    }

    /// See [`Checker::members_met`]; none where nothing assigns the member.
    fn what_assigns(
        &mut self,
        (path, whole): (Path, Node),
        field: Option<Node>,
    ) -> Option<(usize, Rc<GivenMember>)> {
        let key = (path, field);
        if let Some(&number) = self.strict_check.assigned_members.numbers.get(&key) {
            let given = self.strict_check.assigned_members.given.get(number)?;
            return Some((number, Rc::clone(given)));
        }
        let (path, _) = &key;
        let (found, root) = self.assigned_by_name(path.root);
        let of_the_field =
            field.map_or_else(|| Rc::from([]), |field| self.assigned_to_field(field));
        if found.is_empty() && of_the_field.is_empty() {
            return None;
        }
        let ast = self.ast;
        let mut known: FxHashMap<Node, Leaves> = FxHashMap::default();
        let mut given = GivenMember {
            there: Given::of_a_member(ast, whole, FxHashMap::default()),
            always: Vec::new(),
            around: Vec::new(),
            is_the_whole_given: false,
            parts: FxHashMap::default(),
        };
        let mut named: FxHashSet<Node> = FxHashSet::default();
        for assigned in found.iter() {
            let is_there = assigned.path.inside == path.inside;
            // (`this` is another value in another function.)
            if path.root == Root::This && !is_there {
                continue;
            }
            let place = assigned.place;
            let leaves = match names(&path.way, &assigned.path.way) {
                Names::Itself => self.left_by_a_member_s(place, &assigned.path),
                Names::APart(way) => {
                    given.parts.insert(place, way);
                    Leaves::TheValue
                }
                Names::TheWhole => Leaves::TheWhole,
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
            if !assigned.way.is_empty() {
                given.parts.insert(place, assigned.way.clone());
            }
            given.always.push(place);
        }
        given.there = Given::of_a_member(ast, whole, known);
        let given = Rc::new(given);
        let members = &mut self.strict_check.assigned_members;
        let number = members.given.len();
        members.given.push(Rc::clone(&given));
        members.numbers.insert(key, number);
        Some((number, given))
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

    /// Whether the program assigns a member of what the name `reference` starts from, by its text.
    fn is_any_member_given(&self, reference: Node) -> bool {
        let ast = self.ast;
        let mut at = past_non_null(ast, reference);
        while matches!(
            at.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            at = past_non_null(ast, at.expression(ast));
        }
        let root = match at.kind(ast) {
            SyntaxKind::Identifier => Some(at.text_name(ast)),
            SyntaxKind::ThisKeyword => None,
            _ => return false,
        };
        self.member_targets().by_root.contains_key(&root)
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
            if let Some(path) = self.member_path(place)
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
        if declaration.is_some() && found.len() > PLACES {
            found.clear();
        }
        let found: Rc<[Assigned]> = Rc::from(found);
        let members = &mut self.strict_check.assigned_members;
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
        for place in places.unwrap_or_default() {
            let mut at = place;
            let mut beyond: Way = Vec::new();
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
    fn member_targets(&self) -> &Targets {
        let ast = self.ast;
        self.strict_check.assigned_members.targets.get_or_init(|| {
            let mut targets = Targets::default();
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
                    targets.add(ast, node);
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
                .filter(|(place, part)| part.is_empty() && function_around(ast, *place) == inside)
                .map(|(place, _)| place)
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
    /// Adds the access `target`.
    fn add(&mut self, ast: &Ast, target: Node) {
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
                self.by_member.entry(name.clone()).or_default().push(target);
                met.push(name);
            }
            at = past_non_null(ast, at.expression(ast));
        }
        let root = match at.kind(ast) {
            SyntaxKind::Identifier => Some(at.text_name(ast)),
            SyntaxKind::ThisKeyword => None,
            _ => return,
        };
        self.by_root.entry(root).or_default().push(target);
    }
}

/// How a target that goes the way `assigned` from a value names the member that is the way `read`
/// from the same.
fn names(read: &[Option<Part>], assigned: &[Option<Part>]) -> Names {
    let Some((left, beyond)) = super::shared_parts::rests(read, assigned) else {
        return Names::Another;
    };
    if !left.is_empty() {
        Names::TheWhole
    } else if beyond.is_empty() {
        Names::Itself
    } else {
        Names::APart(beyond.to_vec())
    }
}

/// Whether the flow has a node of its own for an assignment to `target`: not where a key on the way
/// is no literal and no name.
fn is_told_by_the_flow(ast: &Ast, target: Node) -> bool {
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
