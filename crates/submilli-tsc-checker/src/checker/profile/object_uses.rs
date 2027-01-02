//! What the uses of a variable of no written type do with the value it holds (row
//! `empty-object-type`, O-26; PRF-403, D-1978): which parts of the value each may
//! write, and what at.
//!
//! A `{}` written in `r = { q: {}, n: 0 }` is an object at `r.q` for as long as
//! nothing writes a primitive there. `r.n += 1` writes another part, `r.q = {}` an
//! object, `r.m.length` nothing; `r.q = 5` does, and so may what else holds the
//! value, by the type it holds it at: `y = r` of a `y: { q: {} }`, a parameter. Where
//! that is a variable of no written type too (`const z = r`, `[t] = [r]`, a
//! callback's `v` of `r.forEach((v) => …)`), its uses are asked in turn.
//!
//! So a use gives [`Hold`]s, each of a part of the value ([`Part`]), and [`Link`]s,
//! each a variable that holds a part of the value, or the value as a part of what it
//! holds. The links are followed from one variable to the next
//! ([`Checker::holds_of`]), and what a variable's uses give is kept.
//!
//! What this module does not know (a method of no table, a value that a function of
//! no written type returns) may write every part that its type has.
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

use super::moved_elements::{Called, Move, Passed};
use super::only_read_walk::{Argument, Callback, Method, argument_of, callback, method};
use super::pattern_values::{index_named, is_pattern};
use super::stability::{is_written, written_target};
use super::written_values::{is_value, past_non_null, past_transparent};
use crate::prelude::*;

/// Most parts, one within the other, that a use is followed to: past them it may write
/// every part of the value, where any variable that has the value writes one.
pub(super) const LEVELS_OF_A_PART: usize = 8;

/// Most links followed from one use of a variable: past them the same.
pub(super) const LINKS: usize = 512;

/// Most variables that a value is followed to past these: past them one writes it.
pub(super) const VARIABLES: usize = 1 << 12;

/// Most levels of literals in a value that is written.
const LEVELS_WRITTEN: usize = 32;

/// The part of a value that another is.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Part {
    /// An element, at its position where that is known.
    Element(Option<usize>),
    /// A member, by its name where that is known.
    Member(Option<Name>),
}

impl Part {
    /// Whether the two may be one part of a value.
    pub(super) fn may_be(&self, other: &Part) -> bool {
        match (self, other) {
            (Part::Element(Some(at)), Part::Element(Some(other))) => at == other,
            (Part::Member(Some(name)), Part::Member(Some(other))) => name == other,
            (Part::Element(_), Part::Element(_)) | (Part::Member(_), Part::Member(_)) => true,
            _ => false,
        }
    }

    /// The part, of an array whose elements may be at others' positions.
    fn moved(&self) -> Self {
        match self {
            Part::Element(_) => Part::Element(None),
            Part::Member(_) => self.clone(),
        }
    }
}

/// What a use does with a part of the value: holds it at a type, or writes one there.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Hold {
    /// The part, from the value inwards.
    pub(super) path: Vec<Part>,
    pub(super) ty: TypeId,
    /// Whether a value of the type is written in the part's place.
    pub(super) written: bool,
    /// Whether it holds a copy of the part: a write of a member of that does not
    /// reach the value, one within the member does.
    pub(super) copied: bool,
}

impl Hold {
    /// What holds the whole value at the type `ty`.
    pub(super) fn of_the_whole(ty: TypeId) -> Self {
        Hold {
            path: Vec::new(),
            ty,
            written: false,
            copied: false,
        }
    }

    /// A write of a value of `ty` at the part `part` of what `way` holds, which is the
    /// value or a part of it.
    fn written_at(way: &Way, part: Part, ty: TypeId) -> Self {
        Hold {
            path: way.down.iter().cloned().chain([part]).collect(),
            ty,
            written: true,
            copied: false,
        }
    }
}

/// A variable that holds a part of the value, or the value within what it holds: its
/// part at `up` is the value's at `down`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Link {
    pub(super) variable: SymbolId,
    pub(super) up: Vec<Part>,
    pub(super) down: Vec<Part>,
    pub(super) copied: bool,
    /// Whether the value is put within an object that the variable has (`x.b = v`,
    /// `xs.push(v)`), which whatever gave it that has too.
    placed: bool,
}

/// `path`, of a value or, where it is `copied`, of a copy of that, whose elements may be at
/// others' positions.
fn past_a_copy(copied: bool, path: &[Part]) -> Vec<Part> {
    let mut path = path.to_vec();
    if copied && let Some(first) = path.first_mut() {
        *first = first.moved();
    }
    path
}

/// What uses do with a value.
#[derive(Clone, Default)]
pub(super) struct Found {
    pub(super) holds: Vec<Hold>,
    pub(super) links: Vec<Link>,
    /// Whether the elements of an array that the value is, has or is within may be at
    /// others' positions since (`reverse`, `shift`, a function that is given one it may
    /// write).
    moves: bool,
    /// The arrays whose own elements may be.
    pub(super) moved: Vec<Move>,
    /// The ways to those that an element is taken out of at the end.
    pub(super) shortened: Vec<Vec<Part>>,
    /// The parameters of the program's functions that are given the value, or a part of it, at a
    /// type that they state: what these move there.
    pub(super) taken: Vec<Link>,
    /// What something that is not known is given.
    pub(super) passed: Vec<Passed>,
    /// What a call of a parameter is given.
    pub(super) called: Vec<Called>,
}

/// What a variable, or one that its uses give what it holds, may do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Doing {
    /// It may write a primitive.
    Writes,
    /// It may move the elements of an array ([`Found::moves`]).
    Moves,
}

/// A value on its way from a use of a variable outwards: the part at `up` of the
/// expression `held` is the part at `down` of what the variable holds.
#[derive(Clone)]
pub(super) struct Way {
    pub(super) held: Node,
    pub(super) up: Vec<Part>,
    pub(super) down: Vec<Part>,
    /// Whether it is a copy of it.
    pub(super) copied: bool,
}

impl Way {
    /// The way on to the part `part` of what is held; none where that is no part of
    /// the value, nor has one.
    pub(super) fn step(mut self, part: Part) -> Option<Self> {
        match self.up.first() {
            Some(first) if first.may_be(&part) => {
                self.up = self.up.into_iter().skip(1).collect();
            }
            Some(_) => return None,
            None => {
                // (A copy may have it at another position.)
                self.down.push(match part {
                    Part::Element(_) if self.copied => Part::Element(None),
                    part => part,
                });
                self.copied = false;
            }
        }
        Some(self)
    }

    /// The way on to a new value that has what is held as its part `part`.
    pub(super) fn around(mut self, literal: Node, part: Part) -> Self {
        self.up = std::iter::once(part).chain(self.up).collect();
        self.held = literal;
        self
    }

    /// The way on to a copy of what is held, whose elements may be at others'
    /// positions.
    fn copy(mut self, copy: Node) -> Self {
        match self.up.first_mut() {
            Some(first) => {
                if matches!(first, Part::Element(_)) {
                    *first = Part::Element(None);
                }
            }
            None => self.copied = true,
        }
        self.held = copy;
        self
    }

    pub(super) fn at(mut self, held: Node) -> Self {
        self.held = held;
        self
    }

    /// The way on to the same array, its elements at others' positions.
    fn moved(mut self, held: Node) -> Self {
        if let Some(first) = self.up.first_mut() {
            *first = first.moved();
        }
        self.held = held;
        self
    }
}

impl Found {
    /// What is found, where no position of an element is known ([`Found::moves`]).
    fn moved(&self) -> Self {
        let moved = |path: &[Part]| path.iter().map(Part::moved).collect::<Vec<_>>();
        let holds = self.holds.iter().map(|hold| Hold {
            path: moved(&hold.path),
            ..hold.clone()
        });
        let links = self.links.iter().map(|link| Link {
            up: moved(&link.up),
            down: moved(&link.down),
            ..link.clone()
        });
        Found {
            holds: holds.collect(),
            links: links.collect(),
            moves: self.moves,
            moved: self.moved.clone(),
            shortened: self.shortened.clone(),
            taken: self.taken.clone(),
            passed: self.passed.clone(),
            called: self.called.clone(),
        }
    }
}

impl Link {
    /// What the variable's own link `next` is of the value.
    pub(super) fn followed_by(&self, next: &Link) -> Option<Link> {
        let mut inner = next.down.iter();
        let mut outer = self.up.iter();
        loop {
            match (inner.as_slice().first(), outer.as_slice().first()) {
                (Some(part), Some(other)) => {
                    if !part.may_be(other) {
                        return None;
                    }
                    inner.next();
                    outer.next();
                }
                // (The next holds a part of the value, or the value.)
                (_, None) => {
                    let rest = inner.as_slice();
                    let mut down = self.down.clone();
                    down.extend(past_a_copy(self.copied, rest));
                    return Some(Link {
                        variable: next.variable,
                        up: next.up.clone(),
                        down,
                        copied: next.copied || self.copied && rest.is_empty(),
                        placed: next.placed,
                    });
                }
                // (It holds something that has the value within.)
                (None, Some(_)) => {
                    let mut up = next.up.clone();
                    up.extend(past_a_copy(next.copied, outer.as_slice()));
                    return Some(Link {
                        variable: next.variable,
                        up,
                        down: self.down.clone(),
                        copied: self.copied,
                        placed: next.placed,
                    });
                }
            }
        }
    }

    /// What `giver`, whose value the variable is given as `given` says, has of the value: of
    /// one that is put within an object which the two have.
    fn in_its_giver(&self, giver: SymbolId, given: &Link) -> Option<Link> {
        // (A copy has members of its own, and the same objects as members.)
        let shared = given.up.len().saturating_add(usize::from(given.copied));
        if !self.placed || self.up.len() <= shared {
            return None;
        }
        self.followed_by(&Link {
            variable: giver,
            up: given.down.clone(),
            down: given.up.clone(),
            copied: given.copied,
            placed: true,
        })
    }

    pub(super) fn is_too_deep(&self) -> bool {
        self.up.len() > LEVELS_OF_A_PART || self.down.len() > LEVELS_OF_A_PART
    }
}

impl<'a> Checker<'a> {
    /// What the uses `found` of the variable `variable` may write a primitive by, those
    /// of the variables that they give the value to followed; and whether one of these
    /// gives it back to `variable` (`x = x ?? v`). Where any of them may move the elements
    /// of an array, no position of one is known.
    pub(super) fn holds_of(
        &mut self,
        found: Found,
        variable: SymbolId,
        whole: TypeId,
    ) -> (Vec<Hold>, bool) {
        let moves = self.may_do(variable, Doing::Moves);
        let found = if moves { found.moved() } else { found };
        let mut holds = found.holds;
        let mut pending = found.links;
        let mut seen: FxHashSet<Link> = FxHashSet::default();
        let mut again = false;
        while let Some(link) = pending.pop() {
            again |= link.variable == variable;
            if link.variable == variable && link.up == link.down || !seen.insert(link.clone()) {
                continue;
            }
            if seen.len() > LINKS || link.is_too_deep() {
                // (`r = { next: r }` has the value at every depth.)
                let mut variables: Vec<SymbolId> =
                    pending.iter().map(|link| link.variable).collect();
                variables.push(link.variable);
                let mut variables = variables.into_iter();
                if variables.any(|variable| self.may_do(variable, Doing::Writes)) {
                    holds.push(Hold::of_the_whole(whole));
                }
                again = true;
                break;
            }
            let mut next = self.found_of(link.variable);
            if moves {
                next = Rc::new(next.moved());
            }
            for hold in &next.holds {
                holds.extend(self.hold_by(&link, hold));
            }
            pending.extend(next.links.iter().filter_map(|next| link.followed_by(next)));
            if link.placed {
                let givers = self.givers_of(link.variable);
                let givers = givers.iter();
                pending
                    .extend(givers.filter_map(|(giver, given)| link.in_its_giver(*giver, given)));
            }
        }
        let mut known = FxHashSet::default();
        holds.retain(|hold| known.insert(hold.clone()));
        let holds = holds
            .into_iter()
            .filter(|hold| self.may_write_a_primitive(hold));
        let holds: Vec<Hold> = holds.collect();
        (holds, again)
    }

    /// Whether a use of `variable`, or of one that its uses give a part of what it holds
    /// or something that has it within, may do what `doing` says.
    pub(super) fn may_do(&mut self, variable: SymbolId, doing: Doing) -> bool {
        let mut pending = vec![variable];
        let mut seen = FxHashSet::default();
        while let Some(at) = pending.pop() {
            if !seen.insert(at) {
                continue;
            }
            let does = match self.strict_check.objects.doers.get(&(at, doing)) {
                Some(&does) => {
                    if !does {
                        continue;
                    }
                    true
                }
                None => {
                    let found = self.found_of(at);
                    for link in &found.links {
                        pending.push(link.variable);
                        if link.placed {
                            let givers = self.every_giver_of(link.variable);
                            pending.extend(givers.iter().copied());
                        }
                    }
                    seen.len() > VARIABLES
                        || match doing {
                            Doing::Moves => found.moves,
                            Doing::Writes => {
                                let mut holds = found.holds.iter();
                                holds.any(|hold| self.may_write_a_primitive(hold))
                            }
                        }
                }
            };
            if does {
                let doers = &mut self.strict_check.objects.doers;
                doers.insert((variable, doing), true);
                return true;
            }
        }
        // (What each of them gives the value to is among them.)
        let doers = &mut self.strict_check.objects.doers;
        doers.extend(seen.into_iter().map(|variable| ((variable, doing), false)));
        false
    }

    /// Whether `hold` may write a primitive, or a value that has one where another
    /// has an object.
    fn may_write_a_primitive(&mut self, hold: &Hold) -> bool {
        if hold.written {
            self.any_part(hold.ty, |c, part, _| c.takes_a_primitive(part), false)
        } else {
            self.writes_a_primitive(hold.ty)
        }
    }

    /// What `hold`, of what the variable of `link` holds, is of the value.
    fn hold_by(&mut self, link: &Link, hold: &Hold) -> Option<Hold> {
        let mut inner = hold.path.iter();
        let mut outer = link.up.iter();
        while let (Some(part), Some(other)) = (inner.as_slice().first(), outer.as_slice().first()) {
            if !part.may_be(other) {
                return None;
            }
            inner.next();
            outer.next();
        }
        let rest = inner.as_slice();
        let mut path = link.down.clone();
        if let Some(within) = outer.as_slice().first() {
            // (What has the value within is held, or is replaced as a whole.)
            if hold.written {
                return None;
            }
            let mut ty = self.part_type_held(hold.ty, within)?.0;
            for part in outer.as_slice().iter().skip(1) {
                ty = self.part_type_held(ty, part)?.0;
            }
            return Some(Hold {
                path,
                ty,
                written: false,
                copied: link.copied,
            });
        }
        // (A write of the variable's own place, or of a copy's member.)
        if hold.written && (rest.is_empty() || rest.len() == 1 && link.copied) {
            return None;
        }
        path.extend(past_a_copy(link.copied, rest));
        Some(Hold {
            path,
            ty: hold.ty,
            written: hold.written,
            copied: hold.copied || link.copied && rest.is_empty(),
        })
    }

    /// What `hold`, of a value that the variable of `link` is given, is of what that
    /// variable holds: none where it replaces something that the value is within.
    pub(super) fn hold_through(&mut self, link: &Link, hold: &Hold) -> Option<Hold> {
        let mut inner = hold.path.iter();
        let mut outer = link.down.iter();
        while let (Some(part), Some(other)) = (inner.as_slice().first(), outer.as_slice().first()) {
            if !part.may_be(other) {
                return None;
            }
            inner.next();
            outer.next();
        }
        let rest = inner.as_slice();
        let mut ty = hold.ty;
        if !outer.as_slice().is_empty() && hold.written {
            return None;
        }
        for part in outer.as_slice() {
            ty = self.part_type_held(ty, part)?.0;
        }
        // (A copy has members of its own.)
        if hold.written && link.copied && rest.len() <= 1 {
            return None;
        }
        Some(Hold {
            path: link
                .up
                .iter()
                .cloned()
                .chain(past_a_copy(link.copied, rest))
                .collect(),
            ty,
            written: hold.written,
            copied: hold.copied || link.copied && rest.is_empty(),
        })
    }

    /// What the uses of `variable` do with what it holds.
    pub(super) fn found_of(&mut self, variable: SymbolId) -> Rc<Found> {
        if let Some(known) = self.strict_check.objects.found.get(&variable) {
            return Rc::clone(known);
        }
        let mut found = Found::default();
        let uses = self.uses_known(variable);
        for &name in &uses.names {
            if self.out_of_work() {
                break;
            }
            let used = match self.assignment_of(name) {
                Some(assignment) => self.used_at(assignment),
                None => self.used_at(name),
            };
            found.holds.extend(used.holds);
            found.links.extend(used.links);
            found.moves |= used.moves;
            found.moved.extend(used.moved);
            found.shortened.extend(used.shortened);
            found.taken.extend(used.taken);
            found.passed.extend(used.passed);
            found.called.extend(used.called);
        }
        let mut known = FxHashSet::default();
        found.holds.retain(|hold| known.insert(hold.clone()));
        let mut known = FxHashSet::default();
        found.links.retain(|link| known.insert(link.clone()));
        let mut known = FxHashSet::default();
        found.moved.retain(|moved| known.insert(moved.clone()));
        let mut known = FxHashSet::default();
        found.passed.retain(|passed| known.insert(passed.clone()));
        let found = Rc::new(found);
        let known = &mut self.strict_check.objects.found;
        known.insert(variable, Rc::clone(&found));
        found
    }

    /// What uses the value `value`, a name's or an assignment's, does with it: nothing
    /// where it reads a primitive of it, or an object of no member, or tests it.
    pub(super) fn used_at(&mut self, value: Node) -> Found {
        let mut found = Found::default();
        let way = Way {
            held: value,
            up: Vec::new(),
            down: Vec::new(),
            copied: false,
        };
        let mut way = Some(way);
        while let Some(at) = way {
            way = self.used_around(at, value, &mut found);
        }
        found
    }

    /// The next step of `way`, outwards from `value`; none where it ends, with what is
    /// done there in `found`.
    pub(super) fn used_around(&mut self, way: Way, value: Node, found: &mut Found) -> Option<Way> {
        let ast = self.ast;
        let held = way.held;
        let around = held.parent(ast);
        match around.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::AwaitExpression => return Some(way.at(around)),
            SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                if is_const_assertion(ast, around) =>
            {
                return Some(way.at(around));
            }
            SyntaxKind::ExpressionStatement
            | SyntaxKind::VoidExpression
            | SyntaxKind::TypeOfExpression
            | SyntaxKind::DeleteExpression
            | SyntaxKind::PrefixUnaryExpression
            | SyntaxKind::TemplateSpan
            | SyntaxKind::IfStatement
            | SyntaxKind::WhileStatement
            | SyntaxKind::DoStatement
            | SyntaxKind::ForStatement
            | SyntaxKind::ForInStatement
            | SyntaxKind::SwitchStatement
            | SyntaxKind::CaseClause => return None,
            SyntaxKind::ConditionalExpression => {
                return (around.condition(ast) != held).then(|| way.at(around));
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                if around.expression(ast) != held {
                    return None;
                }
                return self.accessed(way, value, found);
            }
            SyntaxKind::CallExpression | SyntaxKind::NewExpression
                if around.expression(ast) == held =>
            {
                return None;
            }
            SyntaxKind::VariableDeclaration if around.type_(ast).is_nil() => {
                let flags = get_combined_modifier_flags(ast, around);
                if flags.intersects(ModifierFlags::EXPORT) {
                    self.hold_as_its_own(&way, value, found);
                } else {
                    self.given_to(around.name(ast), way, value, found);
                }
                return None;
            }
            SyntaxKind::ForOfStatement => {
                if around.expression(ast) == held {
                    self.looped_over(around, way, value, found);
                }
                return None;
            }
            SyntaxKind::SpreadElement | SyntaxKind::SpreadAssignment => {
                return self.spread_into(way, value, found);
            }
            SyntaxKind::BinaryExpression => return self.operated_on(way, value, found),
            SyntaxKind::ReturnStatement | SyntaxKind::ArrowFunction => {
                let function = if around.kind(ast) == SyntaxKind::ArrowFunction {
                    around
                } else {
                    get_containing_function(ast, around)
                };
                match self.takes_what_it_returns(function) {
                    Some((_, Callback::Dropped)) => return None,
                    Some((call, Callback::Mapped)) => {
                        return Some(way.around(call, Part::Element(None)));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        if around.kind(ast) == SyntaxKind::CallExpression
            && let Some(argument) = self.argument_of_the_library(around, held)
        {
            match argument {
                Argument::Reads => return None,
                Argument::Assigns => return self.assigned_from(around, way, value, found),
                Argument::Writes => {
                    self.members_assigned(around, &way, value, found);
                    return Some(way.at(around));
                }
                Argument::Maps(callback) if around.arguments(ast).len() <= callback => {
                    let list = self.type_of_value(held);
                    if self.is_array_type(list) || self.is_tuple_type(list) {
                        return Some(way.copy(around));
                    }
                }
                // (The rest is told by the type of the parameter.)
                _ => {}
            }
        }
        let place = if self.is_of_no_stated_result(held)
            || is_in_a_default_of_no_type(ast, held)
            || is_given_to_a_pattern(ast, held)
        {
            TypeId::NIL
        } else {
            // (A pattern states no type: what it takes is followed.)
            self.get_contextual_type(held, ContextFlags::SKIP_BINDING_PATTERNS)
        };
        if self.is_a_stated_place(place) {
            let before = found.mark();
            self.hold_at(&way, place, found);
            // (Which of them a function that is known moves, its own uses say.)
            if self.taken_in_an_argument(&way, found) {
                found.back_to(before);
            }
            return None;
        }
        // (A literal that goes to no written type is what goes on.)
        match around.kind(ast) {
            // (A default: what declares a member of the class, or what another module
            // may write, has uses that are not known.)
            SyntaxKind::BindingElement | SyntaxKind::Parameter
                if is_in_a_default_of_no_type(ast, held) =>
            {
                let of_others = ModifierFlags::EXPORT | ModifierFlags::PARAMETER_PROPERTY_MODIFIER;
                if get_combined_modifier_flags(ast, around).intersects(of_others) {
                    self.hold_as_its_own(&way, value, found);
                } else {
                    self.given_to(around.name(ast), way, value, found);
                }
                None
            }
            SyntaxKind::ArrayLiteralExpression => {
                let elements = around.elements(ast);
                let before = elements.iter().take_while(|&element| element != held);
                let spread = before.clone().any(|before| is_spread_element(ast, before));
                let position = (!spread).then(|| before.count());
                Some(way.around(around, Part::Element(position)))
            }
            SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment => {
                let name = self.name_it_writes(around);
                Some(way.around(around.parent(ast), Part::Member(name)))
            }
            // (A method of the library that takes any value only reads it, but one that
            // adds it to an array.)
            SyntaxKind::CallExpression => {
                if !self.added_to(around, &way, found)
                    && !(place.is_some()
                        && self.ty(place).flags.intersects(TypeFlags::ANY)
                        && self.method_of_the_library(around).is_some())
                {
                    let before = found.mark();
                    self.hold_as_its_own(&way, value, found);
                    if self.is_given_to_a_parameter(around, &way, found) {
                        found.back_to(before);
                    }
                }
                None
            }
            _ => {
                self.hold_as_its_own(&way, value, found);
                None
            }
        }
    }

    /// Whether `place`, the type that a value's place has, says what may be written
    /// within the value there: not where the program states none, or a type parameter,
    /// which a call may give back.
    fn is_a_stated_place(&self, place: TypeId) -> bool {
        place.is_some()
            && !self
                .ty(place)
                .flags
                .intersects(TypeFlags::ANY | TypeFlags::TYPE_PARAMETER | TypeFlags::NEVER)
    }

    /// The value is held at the type `ty`.
    fn hold_at(&mut self, way: &Way, ty: TypeId, found: &mut Found) {
        let mut ty = ty;
        for part in &way.up {
            match self.part_type_held(ty, part) {
                Some((part_type, is_writable)) => {
                    found.moves |= is_writable && matches!(part, Part::Element(_));
                    ty = part_type;
                }
                None => return found.pass(way, false),
            }
        }
        let element = self.part_type_held(ty, &Part::Element(None));
        let is_told = element.is_some() && !self.ty(ty).flags.intersects(TypeFlags::ANY_OR_UNKNOWN);
        found.pass(way, is_told);
        if element.is_some_and(|(_, is_writable)| is_writable) {
            found.moves = true;
            if !way.copied {
                found.moved.push(Move {
                    path: way.down.clone(),
                    at: way.held,
                });
            }
        }
        found.holds.push(Hold {
            path: way.down.clone(),
            ty,
            written: false,
            copied: way.copied,
        });
    }

    /// The value is held at its own type, by something not known: it may write every
    /// part it has.
    fn hold_as_its_own(&mut self, way: &Way, value: Node, found: &mut Found) {
        if way.up.is_empty() {
            let own = self.type_of_value(way.held);
            let own = self.get_widened_type(own);
            self.hold_at(way, own, found);
        } else {
            found.pass(way, false);
            let whole = self.type_of_value(value);
            found
                .holds
                .push(Hold::of_the_whole(self.get_widened_type(whole)));
        }
    }

    /// The way on from what is held to its member or element that is accessed.
    fn accessed(&mut self, way: Way, value: Node, found: &mut Found) -> Option<Way> {
        let ast = self.ast;
        let access = way.held.parent(ast);
        let mut callee = access;
        while matches!(
            callee.parent(ast).kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
        ) {
            callee = callee.parent(ast);
        }
        let user = callee.parent(ast);
        if user.kind(ast) == SyntaxKind::CallExpression && user.expression(ast) == callee {
            return self.called_on(way, user, value, found);
        }
        if user.kind(ast) == SyntaxKind::TaggedTemplateExpression && user.tag(ast) == callee {
            self.hold_as_its_own(&way, value, found);
            return None;
        }
        let part = self.accessed_part(access);
        let (is_a_container, is_a_copy) = (!way.up.is_empty(), way.copied);
        // (An array that is made shorter has others at the positions past that.)
        let is_cut = is_written(ast, access)
            && matches!(&part, Part::Member(Some(name)) if ast.names.text(name) == "length");
        if is_cut {
            found.move_elements(&way);
        }
        let way = way.step(part)?;
        if is_written(ast, access) {
            // (What has the value within, or a copy, is written, and not the value.)
            if !is_a_container && !is_a_copy {
                let ty = self.type_written_at(access);
                found.holds.push(Hold {
                    path: way.down,
                    ty,
                    written: true,
                    copied: false,
                });
            }
            return None;
        }
        self.on_to(way.at(access))
    }

    /// `way`, but none where what is held has no part to write within.
    fn on_to(&mut self, way: Way) -> Option<Way> {
        let read = self.type_of_value(way.held);
        (!way.up.is_empty() || !self.is_a_leaf(read)).then_some(way)
    }

    /// The part of its receiver that `access` reads or writes.
    pub(super) fn accessed_part(&mut self, access: Node) -> Part {
        let ast = self.ast;
        let receiver = self.type_of_value(access.expression(ast));
        let receiver = self.get_non_nullable_type(receiver);
        let is_a_list = access.kind(ast) == SyntaxKind::ElementAccessExpression
            && self
                .union_members(receiver)
                .into_iter()
                .any(|member| self.is_array_type(member) || self.is_tuple_type(member));
        let mut names = self.names_read(access);
        let name = if names.len() == 1 { names.pop() } else { None };
        if is_a_list {
            Part::Element(name.and_then(|name| ast.names.text(&name).parse().ok()))
        } else {
            Part::Member(name)
        }
    }

    /// The type of what the write of `target`, an access, leaves there: a literal's own
    /// where no other value may have it.
    pub(super) fn type_written_at(&mut self, target: Node) -> TypeId {
        let ast = self.ast;
        let target = written_target(ast, target);
        let assignment = target.parent(ast);
        if assignment.kind(ast) == SyntaxKind::BinaryExpression
            && assignment.left(ast) == target
            && assignment.operator_token(ast).kind(ast) != SyntaxKind::EqualsToken
            && !self.is_aliasing_assignment(assignment)
            || matches!(
                assignment.kind(ast),
                SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression
            )
        {
            return self.type_of_value(assignment);
        }
        if !self.is_aliasing_assignment(assignment) || assignment.left(ast) != target {
            let own = self.type_of_value(target);
            return self.get_widened_type(own);
        }
        let given = assignment.right(ast);
        let is_alone = assignment.parent(ast).kind(ast) == SyntaxKind::ExpressionStatement;
        self.type_given(given, is_alone)
    }

    /// The type of the value `given`, which `is_alone` says that nothing else holds
    /// where it is a literal.
    fn type_given(&mut self, given: Node, is_alone: bool) -> TypeId {
        let own = self.type_of_value(given);
        if is_alone && self.is_as_written(given, LEVELS_WRITTEN) {
            own
        } else {
            self.get_widened_type(own)
        }
    }

    /// Whether no value within `given` has a literal's type of no member but that
    /// literal.
    fn is_as_written(&mut self, given: Node, levels: usize) -> bool {
        let ast = self.ast;
        let given = past_transparent(ast, given);
        let own = self.type_of_value(given);
        if !self.holds_a_literal(own) {
            return true;
        }
        let Some(levels) = levels.checked_sub(1) else {
            return false;
        };
        match given.kind(ast) {
            SyntaxKind::ObjectLiteralExpression => {
                let properties: Vec<Node> = given.properties(ast).iter().collect();
                properties.into_iter().all(|property| {
                    property.kind(ast) == SyntaxKind::PropertyAssignment
                        && self.is_as_written(property.initializer(ast), levels)
                })
            }
            // (These are of one type, so each is a literal's.)
            SyntaxKind::ArrayLiteralExpression => {
                let elements: Vec<Node> = given.elements(ast).iter().collect();
                self.are_literals(&elements, levels)
            }
            SyntaxKind::ConditionalExpression => {
                self.are_literals(&[given.when_true(ast), given.when_false(ast)], levels)
            }
            _ => false,
        }
    }

    /// Whether each of `values` is written as a literal, as
    /// [`Checker::is_as_written`] says.
    fn are_literals(&mut self, values: &[Node], levels: usize) -> bool {
        let ast = self.ast;
        values.iter().all(|&value| {
            matches!(
                past_transparent(ast, value).kind(ast),
                SyntaxKind::ObjectLiteralExpression | SyntaxKind::ConditionalExpression
            ) && self.is_as_written(value, levels)
        })
    }

    /// The way on from a method of what is held that `call` calls, to what it gives of
    /// it.
    fn called_on(&mut self, way: Way, call: Node, value: Node, found: &mut Found) -> Option<Way> {
        self.type_of_value(call);
        let Some(declaration) = self.method_of_the_library(call) else {
            if self.may_write_its_receiver(call) {
                let before = found.mark();
                self.hold_as_its_own(&way, value, found);
                self.moved_in_brackets((call, &way), before, found);
            }
            return None;
        };
        let known = self
            .names_of_a_librarys(declaration)
            .filter(|&(owner, _)| matches!(owner, "Array" | "ReadonlyArray"))
            .and_then(|(owner, name)| {
                Some((
                    method(owner, name)?,
                    callback(owner, name, 0),
                    known_method(name),
                    moves_elements(name),
                ))
            });
        let Some((method, takes, name, moves)) = known else {
            let before = found.mark();
            self.hold_as_its_own(&way, value, found);
            self.moved_in_a_map((call, declaration), way, before, found);
            return None;
        };
        if let Some(takes) = takes {
            self.given_to_a_callback(call, (takes, name), &way, value, found);
        }
        let way = if moves {
            if !self.has_primitives_alone(way.held) {
                found.moves = true;
                found.move_elements(&way);
            }
            let list = way.held;
            way.moved(list)
        } else {
            way
        };
        if let Some((_, name)) = self.names_of_a_librarys(declaration) {
            found.shorten(&way, name);
        }
        let of_elements = |way: Way| way.step(Part::Element(None));
        match method {
            Method::Tells => None,
            Method::Gives | Method::Takes => {
                let way = of_elements(way)?.at(call);
                self.on_to(way)
            }
            Method::Lists => {
                self.hold_as_its_own(&way, value, found);
                None
            }
            Method::Copies if matches!(name, Known::Nested) => {
                self.hold_as_its_own(&way, value, found);
                None
            }
            Method::Copies => Some(way.copy(call)),
            Method::TakesSome => {
                self.adds(call, name, &way, found);
                Some(way.copy(call))
            }
            Method::Orders => {
                self.adds(call, name, &way, found);
                matches!(name, Known::Orders | Known::Fill).then(|| way.at(call))
            }
        }
    }

    /// What a method of the library that `call` calls does with its argument `held`;
    /// none where that is not known.
    fn argument_of_the_library(&mut self, call: Node, held: Node) -> Option<Argument> {
        let ast = self.ast;
        let arguments = call.arguments(ast);
        let position = arguments.iter().position(|argument| argument == held)?;
        let mut before = arguments.iter().take(position);
        if before.any(|before| is_spread_element(ast, before)) {
            return None;
        }
        self.type_of_value(call);
        let declaration = self.method_of_the_library(call)?;
        let (owner, name) = self.names_of_a_librarys(declaration)?;
        argument_of(owner, name, position)
    }

    /// The way on from a source of the `Object.assign` that `call` is: its first
    /// argument, which it gives, has a copy of each member.
    fn assigned_from(
        &mut self,
        call: Node,
        way: Way,
        value: Node,
        found: &mut Found,
    ) -> Option<Way> {
        let ast = self.ast;
        let way = way.copy(call);
        let into = call.arguments(ast).iter().next()?;
        if past_transparent(ast, into).kind(ast) != SyntaxKind::ObjectLiteralExpression {
            self.assigned_to(into, way.clone(), value, found);
        }
        Some(way)
    }

    /// What is held is the first argument of the `Object.assign` that `call` is: each
    /// member of the others is written to it.
    fn members_assigned(&mut self, call: Node, way: &Way, value: Node, found: &mut Found) {
        let ast = self.ast;
        if !way.up.is_empty() || way.copied {
            return;
        }
        let into = self.type_of_value(way.held);
        let is_into_a_list = self
            .union_members(into)
            .into_iter()
            .any(|member| self.is_array_type(member) || self.is_tuple_type(member));
        let sources: Vec<Node> = call.arguments(ast).iter().skip(1).collect();
        for source in sources {
            let given = self.type_given(source, true);
            let is_known = self.is_a_literals_alone(source);
            for member in self.union_members(given) {
                let flags = self.ty(member).flags;
                if flags.intersects(TypeFlags::NULLABLE) {
                    continue;
                }
                if self.is_array_type(member) || self.is_tuple_type(member) {
                    let part = if is_into_a_list {
                        Part::Element(None)
                    } else {
                        Part::Member(None)
                    };
                    let element = self.get_index_type_of_type(member, self.number_type);
                    found.holds.push(Hold::written_at(way, part, element));
                    continue;
                }
                let index = self.get_index_info_of_type(member, self.string_type);
                if is_spread_element(ast, source)
                    || !flags.intersects(TypeFlags::OBJECT)
                    || index.is_some()
                    || !is_known && self.may_be_no_object(member)
                {
                    self.hold_as_its_own(way, value, found);
                    return;
                }
                for property in self.get_properties_of_type(member) {
                    let name = self.sym(property).name.clone();
                    let part = if is_into_a_list {
                        match index_named(ast.names.text(&name)) {
                            Some(position) => Part::Element(Some(position)),
                            None => continue,
                        }
                    } else {
                        Part::Member(Some(name))
                    };
                    let ty = self.get_type_of_symbol(property);
                    found.holds.push(Hold::written_at(way, part, ty));
                }
            }
        }
    }

    /// Whether `value` is a `const` that an object literal is the value of: its members are
    /// those of the type, where another value of the type may have more.
    fn is_a_literals_alone(&mut self, value: Node) -> bool {
        let ast = self.ast;
        let value = past_non_null(ast, value);
        if value.kind(ast) != SyntaxKind::Identifier {
            return false;
        }
        let variable = self.get_resolved_symbol(value);
        let declaration = self.sym(variable).value_declaration;
        self.is_constant_variable(variable)
            && declaration.is_some()
            && declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && declaration.type_(ast).is_nil()
            && declaration.initializer(ast).is_some()
            && past_transparent(ast, declaration.initializer(ast)).kind(ast)
                == SyntaxKind::ObjectLiteralExpression
    }

    /// Whether `list` is of arrays of primitives alone, whichever element is where.
    fn has_primitives_alone(&mut self, list: Node) -> bool {
        let own = self.type_of_value(list);
        let element = self.part_type_held(own, &Part::Element(None));
        element.is_some_and(|(element, _)| {
            let mut members = self.union_members(element).into_iter();
            members.all(|member| self.ty(member).flags.intersects(TypeFlags::PRIMITIVE))
        })
    }

    /// The call of a method of an array that `function` is the callback of, and what
    /// it does with what that returns: none of another function, and of a method that
    /// puts the elements of that into what it gives.
    fn takes_what_it_returns(&mut self, function: Node) -> Option<(Node, Callback)> {
        let ast = self.ast;
        if function.is_nil() || has_syntactic_modifier(ast, function, ModifierFlags::ASYNC) {
            return None;
        }
        let mut given = function;
        while given.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            given = given.parent(ast);
        }
        let call = given.parent(ast);
        if call.kind(ast) != SyntaxKind::CallExpression
            || call.arguments(ast).iter().next() != Some(given)
        {
            return None;
        }
        self.type_of_value(call);
        let declaration = self.method_of_the_library(call)?;
        let (owner, name) = self
            .names_of_a_librarys(declaration)
            .filter(|&(owner, name)| {
                matches!(owner, "Array" | "ReadonlyArray") && name != "flatMap"
            })?;
        Some((call, callback(owner, name, 0)?))
    }

    /// Whether `held` is in a literal that the callback of a `map` returns, whose type
    /// is so what the method infers of it.
    fn is_of_no_stated_result(&mut self, held: Node) -> bool {
        let ast = self.ast;
        let mut within = held;
        let function = loop {
            let around = within.parent(ast);
            match around.kind(ast) {
                SyntaxKind::ParenthesizedExpression
                | SyntaxKind::ObjectLiteralExpression
                | SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::PropertyAssignment
                | SyntaxKind::ShorthandPropertyAssignment
                | SyntaxKind::ConditionalExpression => within = around,
                SyntaxKind::ArrowFunction => break around,
                SyntaxKind::ReturnStatement => break get_containing_function(ast, around),
                _ => return false,
            }
        };
        within != held
            && function.is_some()
            && function.type_(ast).is_nil()
            && self
                .takes_what_it_returns(function)
                .is_some_and(|(call, takes)| {
                    takes == Callback::Mapped && call.type_arguments(ast).is_empty()
                })
    }

    /// What `call` of the method `name` adds to the array that is held.
    fn adds(&mut self, call: Node, name: Known, way: &Way, found: &mut Found) {
        let ast = self.ast;
        if !way.up.is_empty() || way.copied {
            return;
        }
        let arguments = call.arguments(ast);
        let added: Vec<Node> = match name {
            Known::Adds => arguments.iter().collect(),
            Known::Fill => arguments.iter().take(1).collect(),
            Known::Splice => arguments.iter().skip(2).collect(),
            Known::Orders | Known::Nested | Known::Reads => return,
        };
        for argument in added {
            let ty = if is_spread_element(ast, argument) {
                let spread = self.type_given(argument.expression(ast), true);
                match self.elements_spread(spread) {
                    Some(elements) => elements,
                    None => self.empty_type_literal_type,
                }
            } else {
                self.type_given(argument, true)
            };
            found
                .holds
                .push(Hold::written_at(way, Part::Element(None), ty));
        }
    }

    /// Whether the function that `call` calls, a member of a value, may write that
    /// value: it reads `this`, or is not known.
    fn may_write_its_receiver(&mut self, call: Node) -> bool {
        let ast = self.ast;
        let declaration = self
            .resolved_call(call)
            .map(|signature| self.sig(signature).declaration)
            .filter(|declaration| declaration.is_some());
        let Some(declaration) = declaration else {
            return true;
        };
        match declaration.kind(ast) {
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionType => false,
            _ => {
                let body = declaration.body(ast);
                body.is_nil() || reads_this(ast, body)
            }
        }
    }

    /// The array that is held gives its elements, and itself, to the callback of the
    /// method `name` that `call` calls.
    fn given_to_a_callback(
        &mut self,
        call: Node,
        (takes, name): (Callback, Known),
        way: &Way,
        value: Node,
        found: &mut Found,
    ) {
        let ast = self.ast;
        let Some(given) = call.arguments(ast).iter().next() else {
            return;
        };
        let given = past_transparent(ast, given);
        // (A comparison is given two elements; a fold what it has so far, which may
        // be one, and an element.)
        let elements = match (takes, name) {
            (Callback::Folded, _) | (_, Known::Orders) => 2,
            _ => 1,
        };
        let is_begun = takes == Callback::Folded && call.arguments(ast).len() > 1;
        let part_of = |position: usize| -> Option<Way> {
            if position == 0 && is_begun {
                None
            } else if position < elements {
                way.clone().step(Part::Element(None))
            } else if position == elements {
                None
            } else {
                Some(way.clone())
            }
        };
        if is_function_expression_or_arrow_function(ast, given) {
            let parameters: Vec<Node> = given.parameters(ast).iter().collect();
            for (position, parameter) in parameters.into_iter().enumerate() {
                if parameter.dot_dot_dot_token(ast).is_some() {
                    self.hold_as_its_own(way, value, found);
                    return;
                }
                let Some(way) = part_of(position) else {
                    continue;
                };
                if parameter.type_(ast).is_nil() {
                    self.given_to(parameter.name(ast), way, value, found);
                } else {
                    let symbol = self.get_symbol_of_declaration(parameter);
                    let ty = self.get_type_of_symbol(symbol);
                    self.hold_at(&way, ty, found);
                }
            }
            return;
        }
        let ty = self.type_of_value(given);
        let signatures = self.get_signatures_of_type(ty, SignatureKind::CALL);
        let &[signature] = &*signatures else {
            self.hold_as_its_own(way, value, found);
            return;
        };
        let signature = self.sig(signature);
        if signature
            .flags
            .intersects(SignatureFlags::HAS_REST_PARAMETER)
        {
            self.hold_as_its_own(way, value, found);
            return;
        }
        let parameters = signature.parameters.to_vec();
        for (position, parameter) in parameters.into_iter().enumerate() {
            if let Some(way) = part_of(position) {
                let ty = self.get_type_of_symbol(parameter);
                if self.is_a_stated_place(ty) {
                    self.hold_at(&way, ty, found);
                } else {
                    self.hold_as_its_own(&way, value, found);
                }
            }
        }
    }

    /// Each element of what is held is given to what `loop_` declares or assigns.
    fn looped_over(&mut self, loop_: Node, way: Way, value: Node, found: &mut Found) {
        let ast = self.ast;
        let iterated = self.type_of_value(way.held);
        let is_a_list = self
            .union_members(iterated)
            .into_iter()
            .all(|member| self.is_array_type(member) || self.is_tuple_type(member));
        if !is_a_list {
            self.hold_as_its_own(&way, value, found);
            return;
        }
        let Some(way) = way.step(Part::Element(None)) else {
            return;
        };
        let taker = loop_.initializer(ast);
        if taker.kind(ast) == SyntaxKind::VariableDeclarationList {
            for declaration in taker.declarations(ast).nodes(ast) {
                self.given_to(declaration.name(ast), way.clone(), value, found);
            }
        } else {
            self.assigned_to(taker, way, value, found);
        }
    }

    /// The way on from a spread of what is held.
    fn spread_into(&mut self, way: Way, value: Node, found: &mut Found) -> Option<Way> {
        let ast = self.ast;
        let spread = way.held.parent(ast);
        let into = spread.parent(ast);
        // (The entries of a `Map` are no parts of it that are told.)
        if way.up.is_empty() && self.may_be_a_map(way.held) {
            found.pass(&way, false);
        }
        if way.up.is_empty() && self.is_flat(way.held) {
            return None;
        }
        match into.kind(ast) {
            SyntaxKind::ObjectLiteralExpression | SyntaxKind::ArrayLiteralExpression => {
                Some(way.copy(into))
            }
            _ => {
                // (The arguments of a call: a tuple's elements are one each.)
                let arguments = self.get_effective_call_arguments(into);
                let mut position: usize = 0;
                for (index, argument) in arguments.iter().enumerate() {
                    let element = if argument == spread {
                        None
                    } else if argument.parent(ast) == spread {
                        let at = Some(position);
                        position = position.saturating_add(1);
                        at
                    } else {
                        continue;
                    };
                    let place = i32::try_from(index).map_or(TypeId::NIL, |index| {
                        self.get_contextual_type_for_argument_at_index(into, index)
                    });
                    let Some(way) = way.clone().step(Part::Element(element)) else {
                        continue;
                    };
                    if self.is_a_stated_place(place) {
                        self.hold_at(&way, place, found);
                    } else {
                        self.hold_as_its_own(&way, value, found);
                    }
                }
                None
            }
        }
    }

    /// The way on from what is held as an operand.
    fn operated_on(&mut self, way: Way, value: Node, found: &mut Found) -> Option<Way> {
        let ast = self.ast;
        let around = way.held.parent(ast);
        let is_right = around.right(ast) == way.held;
        match around.operator_token(ast).kind(ast) {
            SyntaxKind::QuestionQuestionToken | SyntaxKind::BarBarToken => Some(way.at(around)),
            SyntaxKind::AmpersandAmpersandToken | SyntaxKind::CommaToken => {
                is_right.then(|| way.at(around))
            }
            _ if is_right && self.is_aliasing_assignment(around) => {
                self.assigned_to(around.left(ast), way.clone(), value, found);
                Some(way.at(around))
            }
            _ => None,
        }
    }

    /// What is held is given to the variable or the pattern `name` that a declaration
    /// of no written type declares.
    pub(super) fn given_to(&mut self, name: Node, way: Way, value: Node, found: &mut Found) {
        let ast = self.ast;
        match name.kind(ast) {
            SyntaxKind::Identifier => {
                let variable = self.get_symbol_of_declaration(name.parent(ast));
                found.links.push(Link {
                    variable,
                    up: way.up,
                    down: way.down,
                    copied: way.copied,
                    placed: false,
                });
            }
            SyntaxKind::ArrayBindingPattern | SyntaxKind::ObjectBindingPattern => {
                let elements: Vec<Node> = name.elements(ast).iter().collect();
                for (position, element) in elements.into_iter().enumerate() {
                    if element.kind(ast) != SyntaxKind::BindingElement {
                        continue;
                    }
                    let taken = element.name(ast);
                    // (A hole is an element of no name.)
                    if taken.is_nil() {
                        continue;
                    }
                    if element.dot_dot_dot_token(ast).is_some() {
                        self.given_to(taken, way.clone().copy(way.held), value, found);
                        continue;
                    }
                    let part = if name.kind(ast) == SyntaxKind::ArrayBindingPattern {
                        Part::Element(Some(position))
                    } else {
                        let key = element.property_name(ast);
                        let key = if key.is_some() { key } else { taken };
                        Part::Member(self.name_of_a_key(key))
                    };
                    if let Some(way) = way.clone().step(part) {
                        self.given_to(taken, way, value, found);
                    }
                }
            }
            _ => self.hold_as_its_own(&way, value, found),
        }
    }

    /// The name that `key`, of a pattern's element, is; none where it is computed.
    pub(super) fn name_of_a_key(&self, key: Node) -> Option<Name> {
        matches!(
            key.kind(self.ast),
            SyntaxKind::Identifier | SyntaxKind::StringLiteral | SyntaxKind::NumericLiteral
        )
        .then(|| key.text_name(self.ast))
    }

    /// What is held is assigned to `target`: a name, a place within another value, or a
    /// pattern of these.
    fn assigned_to(&mut self, target: Node, way: Way, value: Node, found: &mut Found) {
        let ast = self.ast;
        let target = past_non_null(ast, past_transparent(ast, target));
        match target.kind(ast) {
            SyntaxKind::ArrayLiteralExpression => {
                let elements: Vec<Node> = target.elements(ast).iter().collect();
                for (position, element) in elements.into_iter().enumerate() {
                    if is_spread_element(ast, element) {
                        let copy = way.clone().copy(way.held);
                        self.assigned_to(element.expression(ast), copy, value, found);
                    } else if let Some(way) = way.clone().step(Part::Element(Some(position))) {
                        self.assigned_to(element, way, value, found);
                    }
                }
                return;
            }
            SyntaxKind::ObjectLiteralExpression => {
                let properties: Vec<Node> = target.properties(ast).iter().collect();
                for property in properties {
                    let taken = match property.kind(ast) {
                        SyntaxKind::PropertyAssignment => property.initializer(ast),
                        SyntaxKind::ShorthandPropertyAssignment => property.name(ast),
                        SyntaxKind::SpreadAssignment => {
                            let copy = way.clone().copy(way.held);
                            self.assigned_to(property.expression(ast), copy, value, found);
                            continue;
                        }
                        _ => continue,
                    };
                    let part = Part::Member(self.name_it_writes(property));
                    if let Some(way) = way.clone().step(part) {
                        self.assigned_to(taken, way, value, found);
                    }
                }
                return;
            }
            // (A target with a default.)
            SyntaxKind::BinaryExpression => {
                self.assigned_to(target.left(ast), way, value, found);
                return;
            }
            _ => {}
        }
        if self.placed_in_a_target(target, (&way, false), found) {
            return;
        }
        let place = self.type_of_value(target);
        if self.is_a_stated_place(place) {
            let place = self.get_widened_type(place);
            self.hold_at(&way, place, found);
        } else {
            self.hold_as_its_own(&way, value, found);
        }
    }

    /// Whether `target` is a variable of no written type, or a place within what one
    /// holds, which holds what is held from then on: within what the target has already, where
    /// it `is_within` that.
    fn placed_in_a_target(
        &mut self,
        target: Node,
        (way, is_within): (&Way, bool),
        found: &mut Found,
    ) -> bool {
        let ast = self.ast;
        let mut up = Vec::new();
        let mut root = target;
        while matches!(
            root.kind(ast),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
        ) {
            up.push(self.accessed_part(root));
            root = past_non_null(ast, past_transparent(ast, root.expression(ast)));
        }
        if root.kind(ast) != SyntaxKind::Identifier || !self.reads_automatic_variable(root) {
            return false;
        }
        up.reverse();
        let placed = is_within || !up.is_empty();
        up.extend_from_slice(&way.up);
        found.links.push(Link {
            variable: self.get_resolved_symbol(root),
            up,
            down: way.down.clone(),
            copied: way.copied,
            placed,
        });
        true
    }

    /// Whether `call` adds what is held to an array that a variable of no written type
    /// holds, or that is within what one holds (`xs.push(v)`).
    fn added_to(&mut self, call: Node, way: &Way, found: &mut Found) -> bool {
        let ast = self.ast;
        let callee = past_non_null(ast, call.expression(ast));
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return false;
        }
        let adds = matches!(
            known_method(callee.name(ast).text(ast)),
            Known::Adds | Known::Fill | Known::Splice
        );
        let receiver = self.type_of_value(callee.expression(ast));
        if !adds || !self.is_array_type(receiver) {
            return false;
        }
        let way = way.clone().around(call, Part::Element(None));
        self.placed_in_a_target(
            past_non_null(ast, past_transparent(ast, callee.expression(ast))),
            (&way, true),
            found,
        )
    }

    /// The uses of `variable`, each a name, that `found` tells the holds of.
    pub(super) fn is_a_use(&self, name: Node) -> bool {
        is_value(self.ast, name) && !is_in_type_query(self.ast, name)
    }

    /// Whether `value` has no part that is not a leaf ([`Checker::is_a_leaf`]): what
    /// takes its parts writes within none.
    pub(super) fn is_flat(&mut self, value: Node) -> bool {
        let own = self.type_of_value(value);
        for member in self.union_members(own) {
            if self.is_array_type(member) || self.is_tuple_type(member) {
                let element = self.get_index_type_of_type(member, self.number_type);
                if !self.is_a_leaf(element) {
                    return false;
                }
                continue;
            }
            for property in self.get_properties_of_type(member) {
                let part = self.get_type_of_symbol(property);
                if !self.is_a_leaf(part) {
                    return false;
                }
            }
        }
        true
    }

    /// Whether a value of `ty` has nothing within to write: a primitive, or an
    /// object of a type of no member.
    pub(super) fn is_a_leaf(&mut self, ty: TypeId) -> bool {
        self.union_members(ty).into_iter().all(|member| {
            self.ty(member).flags.intersects(TypeFlags::PRIMITIVE)
                || self.is_of_an_empty_literal(member)
                || self.may_be_no_object(member)
        })
    }
}

/// What a method of an array does with what it is given, by its name.
#[derive(Clone, Copy)]
enum Known {
    /// It adds each argument.
    Adds,
    /// It writes its first argument to each place.
    Fill,
    /// It adds those from the third on, and gives what it takes out.
    Splice,
    /// It gives its receiver, or a copy, in another order.
    Orders,
    /// What it gives has the elements in another place than an element's.
    Nested,
    Reads,
}

/// See [`Known`].
fn known_method(name: &str) -> Known {
    match name {
        "push" | "unshift" => Known::Adds,
        "fill" => Known::Fill,
        "splice" => Known::Splice,
        "sort" | "reverse" | "copyWithin" | "toSorted" | "toReversed" => Known::Orders,
        "flat" | "keys" | "values" => Known::Nested,
        _ => Known::Reads,
    }
}

/// Whether the method `name` of an array may leave an element at another position.
pub(super) fn moves_elements(name: &str) -> bool {
    matches!(
        name,
        "copyWithin" | "reverse" | "shift" | "sort" | "splice" | "unshift"
    )
}

/// Whether `body` reads the `this` of the function it is of.
fn reads_this(ast: &Ast, body: Node) -> bool {
    let mut pending = vec![body];
    while let Some(node) = pending.pop() {
        match node.kind(ast) {
            SyntaxKind::ThisKeyword => return true,
            SyntaxKind::FunctionExpression
            | SyntaxKind::FunctionDeclaration
            | SyntaxKind::ClassExpression
            | SyntaxKind::ClassDeclaration => {}
            _ => {
                node.for_each_child(ast, |child| {
                    pending.push(child);
                    false
                });
            }
        }
    }
    false
}

/// Whether `held` is the default of a parameter or of a pattern's element, or a part of a
/// literal that is, where the declaration has no written type: the type that the checker
/// asks of it there is that of another value, which states nothing.
fn is_in_a_default_of_no_type(ast: &Ast, held: Node) -> bool {
    let mut within = held;
    loop {
        let around = within.parent(ast);
        match around.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::ShorthandPropertyAssignment
            | SyntaxKind::ConditionalExpression => within = around,
            SyntaxKind::BindingElement | SyntaxKind::Parameter => {
                return around.initializer(ast) == within
                    && get_root_declaration(ast, around).type_(ast).is_nil();
            }
            _ => return false,
        }
    }
}

/// Whether `held` is the value that an assignment's pattern takes apart, or a part of a
/// literal that is: the type that the checker asks of it there is made of the targets', as
/// they are before the assignment.
fn is_given_to_a_pattern(ast: &Ast, held: Node) -> bool {
    let mut within = held;
    loop {
        let around = within.parent(ast);
        match around.kind(ast) {
            SyntaxKind::ParenthesizedExpression
            | SyntaxKind::ObjectLiteralExpression
            | SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::PropertyAssignment
            | SyntaxKind::ShorthandPropertyAssignment
            | SyntaxKind::ConditionalExpression => within = around,
            SyntaxKind::BinaryExpression => match around.operator_token(ast).kind(ast) {
                SyntaxKind::QuestionQuestionToken
                | SyntaxKind::BarBarToken
                | SyntaxKind::AmpersandAmpersandToken => within = around,
                SyntaxKind::EqualsToken => {
                    return around.right(ast) == within && is_pattern(ast, around.left(ast));
                }
                _ => return false,
            },
            _ => return false,
        }
    }
}
