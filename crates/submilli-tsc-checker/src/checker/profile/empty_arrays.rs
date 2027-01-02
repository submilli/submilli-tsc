//! Who holds an empty array (PRF-388, D-1966).
//!
//! TypeScript gives `[]` an array type of no element, and relates that to an array
//! of anything. Of a literal written where it is given that is right: nothing else
//! holds it. But `const o = { a: [] }` has the type in a member, and a function that
//! `o` is given to may put a `string` in the array that another reads numbers of
//! (I-3538). So row `array-invariance` (O-20) takes an array of the type for a new
//! one only where the site writes its `[]` ([`EmptyArrays`]), and of another it asks
//! what it asks of each array: no wider type may write it. Every other view of it is
//! right as long as none does.
//!
//! A `const` that holds one could have been declared at the type that its uses agree
//! on, which is what [`super::joint_types`] looks for. TypeScript says nothing of
//! what is in the array, so the program names no type by what it does with it; what
//! the module sees of such a `const` is told more closely here
//! ([`Checker::held_past_an_access`], [`Checker::only_place_after`]): a part of it
//! that is given somewhere, one that is returned, one that is stored, and what the
//! `const`s do that are other names of the value, of a part of it or of a copy
//! ([`Kept`]).
//!
//! An array that an assignment gave to a place (`const c = (o = [])`) is of the type of
//! that, and `held_empties` relates the place to all that read the array (D-1948). It is
//! left to that where the place may write it ([`Checker::with_placed_arrays`]), and typed
//! by the place where no site is related to it ([`Checker::of_its_only_place`], D-1971).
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

use super::joint_types::{DEPTH, Held, Kept, NotTold, Part, STEPS, Use, View, part_of_an_element};
use super::written_values::past_transparent;
use crate::prelude::*;

/// Where the empty arrays of a site's value are written.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(super) enum EmptyArrays {
    /// No value is asked about: two types are related by themselves, as TypeScript
    /// relates them.
    #[default]
    Unasked,
    /// Not in the value: another place holds each.
    Elsewhere,
    /// All in the value.
    Here,
    /// One in the value, and another may be in a part of it that is written
    /// elsewhere: their type is one, so which it is of is asked of a type built of
    /// the value (`fresh_values`).
    Both,
}

/// Where a value that a `const` holds goes on to another.
pub(super) enum Onward {
    Kept(Kept),
    /// The other holds nothing of it.
    Apart,
    /// Which part of it is not told.
    Untold,
}

impl Kept {
    /// The same of a literal that spreads the value, whose members of the names
    /// `over` are its own.
    pub(super) fn of_a_copy(self, over: Rc<FxHashSet<Name>>) -> Kept {
        Kept {
            over: Some(over),
            ..self
        }
    }

    /// How `next`, which holds a part of this variable's value, or a copy of that,
    /// holds the value that this one does.
    pub(super) fn kept_by(&self, next: &Kept) -> Onward {
        let shared = self.path.iter().zip(&next.part);
        for (ours, theirs) in shared {
            if ours != theirs {
                return match (ours, theirs) {
                    (Part::Member(_), Part::Member(_)) => Onward::Apart,
                    _ => Onward::Untold,
                };
            }
        }
        let mut path = next.path.clone();
        let mut part = self.part.clone();
        let mut over = next.over.clone();
        // (What is left of the one is a part of the other.)
        if let Some(rest) = self.path.get(next.part.len()..) {
            if let Some(first) = rest.first() {
                // (A copy's members are the value's own.)
                if over.take().is_some_and(|over| first.is_of(&over)) {
                    return Onward::Apart;
                }
                over = self.over.clone();
            } else if let Some(ours) = &self.over {
                over = Some(match over {
                    Some(theirs) => Rc::new(ours.union(&theirs).cloned().collect()),
                    None => Rc::clone(ours),
                });
            }
            path.extend_from_slice(rest);
        } else if let Some(rest) = next.part.get(self.path.len()..) {
            if let (Some(first), Some(ours)) = (rest.first(), &self.over)
                && first.is_of(ours)
            {
                return Onward::Apart;
            }
            part.extend_from_slice(rest);
        }
        if path.len() > DEPTH || part.len() > DEPTH {
            return Onward::Untold;
        }
        Onward::Kept(Kept {
            variable: next.variable,
            path,
            part,
            over,
        })
    }
}

/// The defaults of the names of the pattern that the object literal `literal` is a
/// default of (`{ xs = [] } = {}`): TypeScript gives the literal's type the members
/// that it lacks, of the types of those.
pub(super) fn defaults_of_its_pattern(ast: &Ast, literal: Node) -> Vec<Node> {
    let holder = literal.parent(ast);
    if !matches!(
        holder.kind(ast),
        SyntaxKind::BindingElement | SyntaxKind::Parameter | SyntaxKind::VariableDeclaration
    ) || holder.initializer(ast) != literal
        || holder.name(ast).kind(ast) != SyntaxKind::ObjectBindingPattern
    {
        return Vec::new();
    }
    let mut defaults = Vec::new();
    let mut patterns = vec![holder.name(ast)];
    while let Some(pattern) = patterns.pop() {
        for element in pattern.elements(ast).iter() {
            // (A hole has no name.)
            if element.kind(ast) != SyntaxKind::BindingElement || element.name(ast).is_nil() {
                continue;
            }
            if element.initializer(ast).is_some() {
                defaults.push(element.initializer(ast));
            } else if is_binding_pattern(ast, element.name(ast)) {
                patterns.push(element.name(ast));
            }
        }
    }
    defaults
}

/// What the read of the part `part` of a value sees of that, whatever is done with
/// it: that it is there. None of the value itself.
pub(super) fn read_of_the_part(part: &[Part]) -> Option<View> {
    let around = |view, part: &Part| View::PartAs(part.clone(), Rc::new(view));
    (!part.is_empty()).then(|| part.iter().rev().fold(View::There, around))
}

/// The object or the array literal that a statement `access = …;` writes, which
/// nothing else holds.
fn written_alone(ast: &Ast, access: Node) -> Option<Node> {
    let assignment = access.parent(ast);
    if assignment.kind(ast) != SyntaxKind::BinaryExpression
        || assignment.parent(ast).kind(ast) != SyntaxKind::ExpressionStatement
    {
        return None;
    }
    let value = past_transparent(ast, assignment.right(ast));
    matches!(
        value.kind(ast),
        SyntaxKind::ObjectLiteralExpression | SyntaxKind::ArrayLiteralExpression
    )
    .then_some(value)
}

impl Part {
    /// Whether it is the member of one of `names`.
    fn is_of(&self, names: &FxHashSet<Name>) -> bool {
        matches!(self, Part::Member(name) if names.contains(name))
    }
}

impl View {
    /// The type of the place that sees the value, or the part of it, where there is
    /// one.
    pub(super) fn place(&self) -> Option<TypeId> {
        match self {
            View::Alone(ty) | View::OnlyRead(ty) => Some(*ty),
            View::Own(place) | View::Copied(place, _) => *place,
            View::Part(..) | View::Written(..) | View::There => None,
            View::PartAs(_, view) => view.place(),
        }
    }
}

/// What is left of the ways to a value's arrays, each with the type of the place that has it.
type Ways = Vec<(Vec<Part>, TypeId)>;

impl Checker<'_> {
    /// The type `ty` of `value`, a name, a member or a call, with each empty array that a
    /// place of an assignment holds marked as one that is asked for there
    /// ([`Checker::strict_check_empties`]); none where there is none. Each that reads one is
    /// related to the place, so that all agree on it, whatever other array the value may
    /// be there.
    pub(super) fn with_placed_arrays(
        &mut self,
        value: Node,
        ty: TypeId,
        is_filled: bool,
    ) -> Option<TypeId> {
        if !matches!(
            value.kind(self.ast),
            SyntaxKind::Identifier
                | SyntaxKind::PropertyAccessExpression
                | SyntaxKind::ElementAccessExpression
                | SyntaxKind::CallExpression
        ) || !self.may_hold_an_empty_array(value)
            || !self.holds_an_empty_array(ty)
        {
            return None;
        }
        // (The one name of what the assignment gives agrees with no other but the place.)
        let is_alone = value.kind(self.ast) == SyntaxKind::Identifier
            && self.read_once(value).is_some_and(|given| {
                self.is_aliasing_assignment(past_transparent(self.ast, given))
            });
        let mut ways = Ways::new();
        for held in self.placed_empties_at(value) {
            // (A way that is not known leads to none that the site is related to.)
            let place = held.place;
            if let Some(way) = held.way.into_iter().collect() {
                self.ways_to_the_placed((held.own, place), is_alone, way, &mut ways);
            }
        }
        // (The array itself is asked for by its place alone, whose error names the two.)
        let is_filled = is_filled && !self.is_empty_array_literal_type(ty);
        self.placed_within(ty, &ways, is_filled)
    }

    /// Adds to `ways` those to the empty arrays of a value of the type `own`, itself at `way`,
    /// that a place of the type `place` may write, or all of them where the site `is_alone`.
    /// One that the place only reads, or has at no one array type, agrees there with others
    /// that write it at types of their own.
    fn ways_to_the_placed(
        &mut self,
        (own, place): (TypeId, TypeId),
        is_alone: bool,
        way: Vec<Part>,
        ways: &mut Ways,
    ) {
        let mut pending = vec![(own, place, way)];
        let mut steps = STEPS;
        while let Some((own, place, way)) = pending.pop() {
            let Some(left) = steps.checked_sub(1) else {
                return;
            };
            steps = left;
            if way.len() > DEPTH || !self.holds_an_empty_array(own) {
                continue;
            }
            let place = self.members_of_a_value(place, own);
            if self.is_empty_array_literal_type(own) {
                if is_alone || self.is_array_type(place) && !self.is_readonly_array_type(place) {
                    ways.push((way, place));
                }
                continue;
            }
            for part in self.parts_with_an_empty_array(own) {
                let own = self.type_of_the_part(own, std::slice::from_ref(&part));
                let place = self.type_of_the_part(place, std::slice::from_ref(&part));
                if let Some((own, place)) = own.zip(place) {
                    let way = way.iter().cloned().chain([part]).collect();
                    pending.push((own, place, way));
                }
            }
        }
    }

    /// The parts of the type `ty`, of a value of literals, that have an empty array.
    fn parts_with_an_empty_array(&mut self, ty: TypeId) -> Vec<Part> {
        let mut parts = Vec::new();
        for object in self.union_members(ty) {
            if self.is_array_type(object) {
                parts.push(Part::Element);
                continue;
            }
            for property in self.literal_members(object) {
                let member = self.get_type_of_symbol(property);
                if self.holds_an_empty_array(member) {
                    parts.push(Part::Member(self.sym(property).name.clone()));
                }
            }
        }
        parts
    }

    /// The members of `ty`, where it is of an object literal, or of the rest of one. (A
    /// variable's type is that of its literal, widened, which TypeScript marks as neither.)
    fn literal_members(&mut self, ty: TypeId) -> Vec<SymbolId> {
        let of_a_literal =
            ObjectFlags::ANONYMOUS | ObjectFlags::OBJECT_LITERAL | ObjectFlags::OBJECT_REST_TYPE;
        if self.ty(ty).object_flags.intersects(of_a_literal) {
            self.get_properties_of_object_type(ty).to_vec()
        } else {
            Vec::new()
        }
    }

    /// The type `ty` with the empty arrays that `ways` lead to marked, or of the types of
    /// their places where it `is_filled`, by which a member that has one is written; none where
    /// they lead to none.
    fn placed_within(&mut self, ty: TypeId, ways: &Ways, is_filled: bool) -> Option<TypeId> {
        if ways.is_empty() || !self.holds_an_empty_array(ty) {
            return None;
        }
        if self.is_empty_array_literal_type(ty) {
            let mut places = ways.iter().filter(|(way, _)| way.is_empty());
            let &(_, place) = places.next()?;
            let are_one = places.all(|&(_, other)| self.is_type_identical_to(place, other));
            if is_filled {
                return are_one.then_some(place);
            }
            let placed = self.clone_type_reference(ty);
            self.ty_mut(placed).object_flags |= ObjectFlags::HELD_HERE;
            return Some(placed);
        }
        if self.ty(ty).flags.intersects(TypeFlags::UNION) {
            let mut is_changed = false;
            let mut members = self.ty(ty).types_list().to_vec();
            for member in &mut members {
                if let Some(placed) = self.placed_within(*member, ways, is_filled) {
                    (*member, is_changed) = (placed, true);
                }
            }
            return is_changed.then(|| {
                self.get_union_type_ex(&members, UnionReduction::LITERAL, None, TypeId::NIL)
            });
        }
        let mut below: FxHashMap<Part, Ways> = FxHashMap::default();
        for (way, place) in ways {
            if let Some((first, rest)) = way.split_first() {
                let below = below.entry(first.clone()).or_default();
                below.push((rest.to_vec(), *place));
            }
        }
        if self.is_array_type(ty) {
            // (Of an array's elements a way by position is one's, and the type all of theirs.)
            let element = self.get_type_arguments(ty).first().copied()?;
            let placed = self.placed_within(element, below.get(&Part::Element)?, is_filled)?;
            return Some(self.create_array_type_ex(placed, self.is_readonly_array_type(ty)));
        }
        let mut members = FxHashMap::default();
        for property in self.literal_members(ty) {
            let Some(ways) = below.get(&Part::Member(self.sym(property).name.clone())) else {
                continue;
            };
            let member = self.get_type_of_symbol(property);
            if let Some(placed) = self.placed_within(member, ways, is_filled) {
                members.insert(property, placed);
            }
        }
        (!members.is_empty()).then(|| self.object_of_the_copies(ty, &members))
    }

    /// The type `ty` of `value` with the empty arrays in it of the type of the place of an
    /// assignment that holds and writes the whole of it; none where there is none, where several
    /// do, at types of their own, or where one holds a part.
    pub(super) fn of_its_only_place(&mut self, value: Node, ty: TypeId) -> Option<TypeId> {
        if !self.may_hold_an_empty_array(value) || !self.holds_an_empty_array(ty) {
            return None;
        }
        let mut only = None;
        for held in self.placed_empties_at(value) {
            let place = held.whole_place()?;
            // (Its type is then that of each that writes the array.)
            if self.has_a_part(place, |c, part| c.is_readonly_array_type(part)) {
                return None;
            }
            match only {
                None => only = Some(place),
                Some(only) if self.is_type_identical_to(only, place) => {}
                Some(_) => return None,
            }
        }
        self.with_empties_as(ty, only?).ok().flatten()
    }

    /// Whether an array of the type `source` is an empty literal that a place besides
    /// the running site holds.
    pub(super) fn is_empty_array_elsewhere(&mut self, source: TypeId) -> bool {
        matches!(
            self.strict_check.empty_arrays,
            EmptyArrays::Elsewhere | EmptyArrays::Both
        ) && !self
            .ty(source)
            .object_flags
            .intersects(ObjectFlags::HELD_HERE)
            && !self.is_of_held_source(source)
            && self.is_empty_array_literal_type(source)
    }

    /// Whether a value of the type `source`, which is at `target` for TypeScript, is
    /// not there for what may be put in an empty array that it holds, and for that
    /// alone: the note of an error says so.
    pub fn fails_by_an_empty_array(&mut self, source: TypeId, target: TypeId) -> bool {
        let mut found = false;
        let mut met: FxHashSet<(TypeId, TypeId)> = FxHashSet::default();
        let mut pending = vec![(source, target, false)];
        while let Some((source, target, is_written)) = pending.pop() {
            if !met.insert((source, target)) {
                continue;
            }
            if met.len() > STEPS {
                return false;
            }
            if self.is_empty_array_literal_type(source) {
                found = true;
                continue;
            }
            if !self.holds_an_empty_array(source) {
                let is_related = self.is_type_assignable_in_profile(source, target)
                    && (!is_written || self.is_type_assignable_in_profile(target, source));
                if !is_related {
                    return false;
                }
                continue;
            }
            let (Some(own), Some(seen)) = (self.only_object(source), self.only_object(target))
            else {
                return false;
            };
            if self.is_array_type(own) {
                let element = Part::Element;
                let elements = self
                    .part_type(own, &element)
                    .zip(self.part_type(seen, &element));
                let Some((own, seen)) = elements else {
                    return false;
                };
                pending.push((own, seen, false));
                continue;
            }
            for property in self.get_properties_of_type(own) {
                let name = self.sym(property).name.clone();
                let view = self.get_property_of_type(seen, &name);
                let is_written = view.is_nil() || !self.is_readonly_symbol(view);
                if let Some(expected) = self.part_type(seen, &Part::Member(name)) {
                    let member = self.get_type_of_symbol(property);
                    pending.push((member, expected, is_written));
                }
            }
        }
        found
    }

    /// Where the empty arrays are of a value whose spine, that of `values`, writes one
    /// and has a part that is written elsewhere. The members of a type are asked for
    /// where the files are checked alone: before, a part of no primitive may hold one.
    pub(super) fn empty_arrays_beside(&mut self, values: &[Node]) -> EmptyArrays {
        let is_deciding = self.strict_check.deciding;
        let values = values.iter().filter(|value| value.is_some());
        let parts: Vec<Node> = values
            .flat_map(|&value| self.parts_elsewhere(value))
            .collect();
        for part in parts {
            // (What a getter gives is told by its literal's type.)
            let holds = if part.kind(self.ast) == SyntaxKind::GetAccessor {
                true
            } else if is_deciding {
                let ty = self.type_of_value(part);
                self.holds_an_empty_array(ty)
            } else {
                !self
                    .type_node_links
                    .try_get(part)
                    .map(|links| links.resolved_type)
                    .is_some_and(|kept| kept.is_some() && self.is_all_primitive(kept))
            };
            if holds {
                return EmptyArrays::Both;
            }
        }
        EmptyArrays::Here
    }

    /// Whether `ty`, or a part of it at any depth, is the type of an empty array
    /// literal.
    pub(super) fn holds_an_empty_array(&mut self, ty: TypeId) -> bool {
        if let Some(&known) = self.strict_check.holding_empty_arrays.get(&ty) {
            return known;
        }
        let found = self.has_a_part(ty, |c, part| c.is_empty_array_literal_type(part));
        self.strict_check.holding_empty_arrays.insert(ty, found);
        found
    }

    /// Whether the pin's type of `value` holds an empty array.
    pub(super) fn is_of_an_empty_array(&mut self, value: Node) -> bool {
        let ty = self.type_of_value(value);
        self.holds_an_empty_array(ty)
    }

    /// Whether the variable `variable`, of no written type, is a `const` that is
    /// another name of `value`, which holds an empty array: what its reads do is
    /// done to that.
    pub(super) fn names_an_empty_array(&mut self, value: Node, variable: Node) -> bool {
        let ast = self.ast;
        variable.name(ast).kind(ast) == SyntaxKind::Identifier
            && is_var_const(ast, variable)
            && !self.holds_its_literal(variable)
            && self.is_of_an_empty_array(value)
    }

    /// How the name that the pattern's `element` declares holds the part `part` of
    /// the value taken apart, where that holds an empty array.
    pub(super) fn kept_by_an_element(&mut self, element: Node, part: &Part) -> Option<Kept> {
        let ast = self.ast;
        let name = element.name(ast);
        if element.initializer(ast).is_some()
            || name.kind(ast) != SyntaxKind::Identifier
            || !is_var_const(ast, element)
        {
            return None;
        }
        let ty = self.get_type_of_symbol(element.symbol(ast));
        self.holds_an_empty_array(ty).then(|| Kept {
            variable: element,
            path: Vec::new(),
            part: vec![part.clone()],
            over: None,
        })
    }

    /// Whether the access `access` of the array `array` is of a method that takes
    /// elements out of it or moves them, in a statement that drops the result: no
    /// element is read or written by its type. A comparer of `sort` reads them.
    pub(super) fn is_a_removal(&mut self, access: Node, array: Node) -> bool {
        let ast = self.ast;
        let call = access.parent(ast);
        if access.kind(ast) != SyntaxKind::PropertyAccessExpression
            || call.kind(ast) != SyntaxKind::CallExpression
            || call.expression(ast) != access
            || call.parent(ast).kind(ast) != SyntaxKind::ExpressionStatement
        {
            return false;
        }
        let arguments = call.arguments(ast);
        let is_one = match &*access.name(ast).text(ast) {
            "pop" | "shift" | "reverse" | "sort" => arguments.is_empty(),
            "splice" => arguments.len() <= 2,
            _ => false,
        };
        let ty = self.type_of_value(array);
        is_one
            && self.is_array_type(ty)
            && !arguments
                .iter()
                .any(|each| each.kind(ast) == SyntaxKind::SpreadElement)
            && self.calls_the_library(call)
    }

    /// Whether a value of the type `joint` is there, and of the kind that `own`, the
    /// pin's type of it, says: a spread of an array takes no `null`, and no number.
    pub(super) fn is_there_as(&mut self, joint: TypeId, own: TypeId) -> bool {
        let known = self.union_members(own);
        self.union_members(joint).into_iter().all(|member| {
            if self.ty(member).flags.intersects(TypeFlags::ANY) {
                return known.contains(&member);
            }
            let is_array = self.is_array_or_tuple_type(member);
            self.is_an_object(member)
                && known.iter().any(|&each| {
                    self.is_an_object(each) && self.is_array_or_tuple_type(each) == is_array
                })
                || self.is_type_assignable_to(member, own)
        })
    }

    /// Whether each value of `ty` is an object.
    fn is_an_object(&mut self, ty: TypeId) -> bool {
        self.ty(ty)
            .flags
            .intersects(TypeFlags::OBJECT | TypeFlags::NON_PRIMITIVE)
            && !self.is_empty_object_type(ty)
    }

    /// How the read `access` of a part of a `const`'s value holds the value, `view`
    /// by the part alone: where the part holds an empty array, as the place of the
    /// access holds that. Of a part of a part (`o.a.length`), at most `accesses` are
    /// followed.
    pub(super) fn held_past_an_access(
        &mut self,
        access: Node,
        view: View,
        accesses: usize,
    ) -> Held {
        let View::Part(part, used) = &view else {
            return Held::By(view);
        };
        if *used == Use::Write
            && let Some(value) = written_alone(self.ast, access)
        {
            return Held::By(View::Written(part.clone(), value));
        }
        if *used != Use::Read {
            return Held::By(view);
        }
        let Some(accesses) = accesses.checked_sub(1) else {
            return Held::By(view);
        };
        if !self.is_of_an_empty_array(access) {
            return Held::By(view);
        }
        match self.held_within(access, accesses) {
            Held::By(inner) => Held::By(View::PartAs(part.clone(), Rc::new(inner))),
            Held::Kept(kept) => {
                let part = std::iter::once(part.clone()).chain(kept.part).collect();
                Held::Kept(Kept { part, ..kept })
            }
        }
    }

    /// What `view`, of a value that `kept` holds a part of or a copy, sees of that
    /// value; none where it is nothing of it.
    pub(super) fn view_of_the_kept(&mut self, kept: &Kept, view: View) -> Option<View> {
        let view = match &kept.over {
            None => view,
            Some(over) => match view {
                View::Alone(ty) | View::OnlyRead(ty) | View::Own(Some(ty)) => {
                    View::Copied(self.only_object(ty), Rc::clone(over))
                }
                View::Own(None) => View::Copied(None, Rc::clone(over)),
                View::Copied(ty, others) => {
                    View::Copied(ty, Rc::new(over.union(&others).cloned().collect()))
                }
                // (A write changes the copy.)
                View::Part(_, Use::Write) | View::Written(..) => return None,
                View::Part(part, _) if part.is_of(over) => return None,
                View::PartAs(part, _) if part.is_of(over) => return None,
                View::Part(part, _) => View::Part(part, Use::Read),
                View::PartAs(..) | View::There => view,
            },
        };
        let around = |view, part: &Part| View::PartAs(part.clone(), Rc::new(view));
        Some(kept.part.iter().rev().fold(view, around))
    }

    /// The view of a whole value that asks what `view`, of a part of it, does of
    /// that: at a type that reads the part and says nothing else; none of another
    /// view, or where it asks no type.
    pub(super) fn type_of_a_part_s_view(&mut self, view: &View) -> Option<View> {
        let View::PartAs(part, view) = view else {
            return None;
        };
        let inner = self.type_of_a_part_s_view(view);
        match inner.as_ref().unwrap_or(view) {
            View::Alone(ty) | View::Own(Some(ty)) => {
                Some(View::Alone(self.type_that_reads(part, *ty)))
            }
            View::OnlyRead(ty) => Some(View::OnlyRead(self.type_that_reads(part, *ty))),
            // (A copy holds the elements, or the members, and writes none there.)
            View::Copied(Some(ty), over) => {
                let copied = self.type_that_copies(*ty, over);
                Some(View::Alone(self.type_that_reads(part, copied)))
            }
            _ => None,
        }
    }

    /// The type of a value whose part `part` is read at the type `ty`, which says
    /// nothing else of it.
    fn type_that_reads(&mut self, part: &Part, ty: TypeId) -> TypeId {
        match part {
            Part::Member(name) => self.type_of_read_members(&[(name.clone(), ty)]),
            // (No `const`'s read is of what a `Map` has.)
            Part::Element | Part::Value(_) => self.create_array_type_ex(ty, true),
        }
    }

    /// The type of a value of which a place of the object type `ty` holds a copy
    /// with the members of the names `over` its own.
    fn type_that_copies(&mut self, ty: TypeId, over: &FxHashSet<Name>) -> TypeId {
        if self.is_array_type(ty) {
            return match self.part_type(ty, &Part::Element) {
                Some(element) => self.create_array_type_ex(element, true),
                None => ty,
            };
        }
        let mut members = Vec::new();
        for property in self.get_properties_of_type(ty) {
            let name = self.sym(property).name.clone();
            // (One that the value may lack is asked of no type here.)
            if !over.contains(&name) && !self.sym(property).flags.intersects(SymbolFlags::OPTIONAL)
            {
                members.push((name, self.get_type_of_symbol(property)));
            }
        }
        self.type_of_read_members(&members)
    }

    /// An object type of the members `read`, each of a name and a type, that says
    /// that they are only read.
    fn type_of_read_members(&mut self, read: &[(Name, TypeId)]) -> TypeId {
        let members = self.symbols.new_table();
        for (name, ty) in read {
            let member =
                self.new_symbol_ex(SymbolFlags::PROPERTY, name.clone(), CheckFlags::READONLY);
            self.value_symbol_links
                .get_by_id(&self.symbols, member)
                .resolved_type = *ty;
            self.symbols.set(members, name, member);
        }
        self.new_anonymous_type(SymbolId::NIL, members, &[], &[], &[])
    }

    /// The expression that the name `name` is another name of the value of, where it
    /// is a `const` of no written type that holds an empty array, and the part of
    /// that value which it is ([`Checker::names_an_empty_array`],
    /// [`Checker::kept_by_an_element`]).
    pub(super) fn aliased_empty_array(&mut self, name: Node) -> Option<(Node, Option<Part>)> {
        let ast = self.ast;
        let mut names = self.written_names();
        let symbol = self.sure_value(name, &mut names)?;
        let bound = self.sym(symbol).value_declaration;
        if bound.is_nil() {
            return None;
        }
        if bound.kind(ast) == SyntaxKind::VariableDeclaration {
            let value = bound.initializer(ast);
            let is_named = bound.type_(ast).is_nil()
                && value.is_some()
                && self.names_an_empty_array(value, bound);
            return is_named.then_some((value, None));
        }
        if bound.kind(ast) != SyntaxKind::BindingElement {
            return None;
        }
        let pattern = bound.parent(ast);
        let declaration = pattern.parent(ast);
        if declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || declaration.type_(ast).is_some()
            || declaration.initializer(ast).is_nil()
        {
            return None;
        }
        let part = part_of_an_element(ast, bound)?;
        self.kept_by_an_element(bound, &part)?;
        Some((declaration.initializer(ast), Some(part)))
    }

    /// The type at which the reads of the `const` that `name` is another name of the
    /// value of, or of a part of it, hold that ([`Checker::joint_type`]).
    pub(super) fn joint_type_of_an_alias(&mut self, name: Node) -> Result<Option<TypeId>, NotTold> {
        let ast = self.ast;
        let mut path = Vec::new();
        let mut at = name;
        // (Each name is of one declared before it, or the program has an error.)
        for _ in 0..DEPTH {
            let Some((value, part)) = self.aliased_empty_array(at) else {
                let joint = self.joint_type(at)?;
                path.reverse();
                return Ok(joint.and_then(|joint| {
                    path.iter()
                        .try_fold(joint, |ty, part| self.part_type(ty, part))
                }));
            };
            path.extend(part);
            at = past_transparent(ast, value);
            while matches!(
                at.kind(ast),
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
            ) {
                let View::Part(part, Use::Read) = self.part_read(at) else {
                    return Ok(None);
                };
                path.push(part);
                at = past_transparent(ast, at.expression(ast));
            }
            if at.kind(ast) != SyntaxKind::Identifier {
                return Ok(None);
            }
        }
        Ok(None)
    }

    /// The type of the place of `value`, `place`, where the value holds an empty array
    /// and is seen at that type alone: what is, or is written in, the expression `at`,
    /// which a function of a written return type returns, or a statement assigns.
    pub(super) fn only_place_after(
        &mut self,
        value: Node,
        at: Node,
        place: TypeId,
    ) -> Option<TypeId> {
        let ast = self.ast;
        let parent = at.parent(ast);
        let function = match parent.kind(ast) {
            SyntaxKind::ReturnStatement => get_containing_function(ast, parent),
            SyntaxKind::ArrowFunction if parent.body(ast) == at => parent,
            SyntaxKind::BinaryExpression
                if parent.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                    && parent.right(ast) == at
                    && parent.parent(ast).kind(ast) == SyntaxKind::ExpressionStatement =>
            {
                Node::NIL
            }
            _ => return None,
        };
        let ty = self.type_of_value(value);
        if !self.holds_an_empty_array(ty) {
            return None;
        }
        if function.is_nil() {
            return Some(place);
        }
        let flags = get_function_flags(ast, function);
        if function.type_(ast).is_nil() || flags.intersects(FunctionFlags::GENERATOR) {
            return None;
        }
        // (An `async` function may return a promise of the type too.)
        if flags.intersects(FunctionFlags::ASYNC) {
            return Some(self.get_awaited_type_no_alias(place)).filter(|ty| ty.is_some());
        }
        Some(place)
    }
}
