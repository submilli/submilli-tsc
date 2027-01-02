//! The elements that an array has from where it is made (PRF-455, D-2104; PRF-463, D-2179): of
//! `const c = [[]]; c.push((b = []));` the first is that of the literal at each read, as what a
//! `push` puts in an array is past those that it has.
//!
//! How many a literal lists is told through what gives a variable, a parameter or a class's field
//! its value: another name, a call of a function that is known, and a literal that the array is
//! spread in. Of more than one value, as of a variable that is assigned again, each lists as many as
//! the one of the fewest. It is told only where nothing that is known moves the elements of the
//! array, and nothing gives another in its place.
//!
//! A bare `[]` that a `push` puts past those is the one that each read at its position has
//! ([`Checker::bare_at_its_position`]), where nothing takes an element out.
//!
//! What it does not own: which puts a read meets ([`super::assigned_members`]), and how the uses of
//! a variable move an array ([`super::object_uses`]).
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

use super::assigned_members::{MetMembers, Root, name_it_is_declared_as};
use super::given_by_calls::position_of;
use super::held_empties::{HeldPart, Holder};
use super::joint_types::Part;
use super::moved_elements::{Asked, Moved};
use super::object_uses;
use super::pattern_values::index_named;
use super::put_values::{is_put_at_a_key, is_put_at_the_end, method_named, put_of};
use super::read_once::names_a_member;
use super::shared_parts::{Way, rests};
use super::written_values::{gives_its_returns, past_non_null, past_transparent};
use crate::prelude::*;

/// Most values, each of a name's or a call's, that the elements of one array are told through: past
/// them none is.
const VALUES: usize = 32;

/// The methods of an array that leave its elements where they are and do not give it on.
const LEAVES_ITS_ELEMENTS: [&str; 9] = [
    "at",
    "concat",
    "includes",
    "indexOf",
    "join",
    "lastIndexOf",
    "push",
    "slice",
    "toString",
];

/// Those that do, but that give it to their callback as the third argument.
const CALLS_WITH_ITS_ELEMENTS: [&str; 8] = [
    "every",
    "filter",
    "find",
    "findIndex",
    "flatMap",
    "forEach",
    "map",
    "some",
];

/// The part `way` of a value, and the call whose function gives that, where one does.
type Listed = (Node, Way, Node);

/// The prelude's object whose functions read an object's members by no name, and these.
const OBJECT: &str = "Object";
const GIVES_THEM_ALL: [&str; 2] = ["values", "entries"];

/// See [`Checker::read_by_no_name`].
pub(super) type ReadByNoName = Option<Rc<[Node]>>;

impl Checker<'_> {
    /// How many elements the literals that `declaration`, of a variable or a class's field, is given
    /// list of the array at `way` of it, where nothing that is known moves the array's own elements
    /// or gives another in its place; none of any other.
    pub(super) fn elements_that_stay(&mut self, declaration: Node, way: &[Option<Part>]) -> usize {
        let array = (declaration, way.to_vec());
        self.elements_kept(array, &mut { VALUES })
            .unwrap_or_default()
    }

    /// See [`Checker::elements_that_stay`]; none where it is not told.
    fn elements_kept(
        &mut self,
        (declaration, way): (Node, Way),
        left: &mut usize,
    ) -> Option<usize> {
        *left = left.checked_sub(1)?;
        if self.out_of_work() {
            return None;
        }
        let is_a_field = declaration.kind(self.ast) == SyntaxKind::PropertyDeclaration;
        if !is_a_field && let Some((Some(Part::Member(name)), rest)) = way.split_first() {
            let symbol = self.get_symbol_of_declaration(declaration);
            let of = self.get_type_of_symbol(symbol);
            if let Some(field) = self.field_of_a_type(of, name) {
                return self.elements_kept((field, rest.to_vec()), left);
            }
        }
        if !self.stays_in_place((declaration, &way), Moved::ToAnotherOrOut) {
            return None;
        }
        let mut least = None;
        for (value, member) in self.values_it_has(declaration)? {
            let way = member.into_iter().chain(way.iter().cloned()).collect();
            let count = self.elements_listed((value, way, Node::NIL), left)?;
            least = Some(least.map_or(count, |least: usize| least.min(count)));
        }
        least
    }

    /// Whether nothing that is known moves the elements of the array at `way` of what `declaration`
    /// declares, as `moved` has it, and no assignment to a part of that gives another in its place.
    fn stays_in_place(
        &mut self,
        (declaration, way): (Node, &[Option<Part>]),
        moved: Moved,
    ) -> bool {
        let ast = self.ast;
        let gives_another = |place: Node, assigned: &[Option<Part>]| {
            (put_of(ast, place).is_none() || is_put_at_a_key(ast, place))
                && rests(way, assigned).is_some_and(|(_, beyond)| beyond.is_empty())
        };
        let own = self.ways_assigned(declaration);
        if own
            .iter()
            .any(|(place, assigned)| gives_another(*place, assigned))
        {
            return false;
        }
        if !way.is_empty() {
            let inside = super::met_values::function_around(ast, declaration);
            let start = (Some((declaration, way.to_vec())), inside);
            let others = self.assigned_by_other_names(start, (&[], TypeId::NIL));
            if (others.iter()).any(|(place, _, assigned)| gives_another(*place, assigned)) {
                return false;
            }
        }
        self.leaves_its_elements((declaration, way), (moved, None))
    }

    /// Whether nothing that is known moves the elements of the array at `way` of what `declaration`
    /// declares, as `moved` has it; where `read` is given, before that.
    pub(super) fn leaves_its_elements(
        &mut self,
        (declaration, way): (Node, &[Option<Part>]),
        (moved, read): (Moved, Option<Node>),
    ) -> bool {
        if declaration.kind(self.ast) == SyntaxKind::PropertyDeclaration {
            return way.is_empty() && self.stays_in_the_field(declaration);
        }
        let ast = self.ast;
        let symbol = self.get_symbol_of_declaration(declaration);
        // (A position is the name of an object's member too.)
        let mut is_one_of_two = false;
        let mut of_an_array = Vec::new();
        let mut of_an_object = Vec::new();
        for part in way {
            let (element, member) = match part {
                Some(Part::Member(name)) => {
                    let member = object_uses::Part::Member(Some(name.clone()));
                    let position = index_named(ast.names.text(name));
                    let element = position.map(|at| object_uses::Part::Element(Some(at)));
                    (element, Some(member))
                }
                Some(Part::Value(_)) => (None, Some(object_uses::Part::Member(None))),
                Some(Part::Element) => (Some(object_uses::Part::Element(None)), None),
                None => (
                    Some(object_uses::Part::Element(None)),
                    Some(object_uses::Part::Member(None)),
                ),
            };
            is_one_of_two |= element.is_some() && member.is_some();
            of_an_array.extend(element.clone().or_else(|| member.clone()));
            of_an_object.extend(member.or(element));
        }
        let is_by_unknown = moved == Moved::ToAnotherOrUnknown
            || way.iter().any(|part| matches!(part, Some(Part::Value(_))));
        let before = (read.filter(|_| way.is_empty()))
            .and_then(|read| self.read_in_order(declaration, read));
        let mut asked = Asked {
            variable: symbol,
            way: &of_an_array,
            moved,
            is_by_unknown,
            before,
        };
        if self.may_move_the_array(&asked) {
            return false;
        }
        asked.way = &of_an_object;
        !(is_one_of_two && self.may_move_the_array(&asked))
    }

    /// Makes those of `found`, of the array that `array` reads, that are at a position of it be of any
    /// element, where it may have moved them since. One that no place holds is told by its position
    /// alone, so that each has a type of its own. What a call
    /// reads (`at`, as `is_past_a_call` says), or what is past one, is of any too but where the array is its
    /// variable's own ([`Checker::has_its_own_literal`]).
    pub(super) fn leave_their_positions(
        &mut self,
        (array, is_past_a_call): (Node, bool),
        found: &mut [HeldPart],
    ) {
        let ast = self.ast;
        let is_past_a_call = is_past_a_call || self.is_past_a_call(array);
        let is_at_a_position = |held: &HeldPart| {
            (is_past_a_call || held.holder == Holder::Place)
                && matches!(held.way.first(), Some(Some(Part::Member(name)))
                if index_named(ast.names.text(name)).is_some())
        };
        if !found.iter().any(is_at_a_position) {
            return;
        }
        let own = self.type_of_value(array);
        if own.is_nil() {
            return;
        }
        let own = self.get_non_nullable_type(own);
        let is_kept = if is_past_a_call {
            self.is_its_variables_own(array)
        } else {
            self.leaves_those_of(array)
        };
        if !self.is_array_type(own) || is_kept {
            return;
        }
        for held in found.iter_mut().filter(|held| is_at_a_position(held)) {
            if let Some(first) = held.way.first_mut() {
                *first = Some(Part::Element);
            }
        }
    }

    /// Makes those of `found`, parts of what `access`, a call that gives an element, gives, be of any
    /// element of each array there that is not its variable's own: what another name has of it
    /// (`const d = c.at(0)!;`) is no more told.
    pub(super) fn leave_positions_past_a_call(&mut self, access: Node, found: &mut [HeldPart]) {
        let ast = self.ast;
        let is_a_position = |part: &Option<Part>| {
            matches!(part, Some(Part::Member(name))
                if index_named(ast.names.text(name)).is_some())
        };
        if !found.iter().any(|held| held.way.iter().any(is_a_position)) {
            return;
        }
        let named = match self.name_and_way(access) {
            Some((Root::Variable(declaration), way)) => Some((declaration, way)),
            _ => None,
        };
        for held in found {
            for at in 0..held.way.len() {
                let Some((before, [part, ..])) = held.way.split_at_checked(at) else {
                    break;
                };
                if !is_a_position(part) {
                    continue;
                }
                let is_kept = named.as_ref().is_some_and(|(declaration, way)| {
                    let array: Way = way.iter().chain(before).cloned().collect();
                    self.stays_in_its_literal((*declaration, &array))
                });
                if !is_kept && let Some(part) = held.way.get_mut(at) {
                    *part = Some(Part::Element);
                }
            }
        }
    }

    /// Whether `access` is, or goes by, a call that gives an element.
    fn is_past_a_call(&mut self, access: Node) -> bool {
        let ast = self.ast;
        let mut at = past_non_null(ast, access);
        while let Some((of, _)) = self.accessed_within(at) {
            if is_called_by_its_name(ast, at) {
                return true;
            }
            at = past_non_null(ast, of);
        }
        false
    }

    /// Whether the array that `array` names is its variable's own, and nothing that is known, or
    /// that is not, moves its elements or gives another in its place.
    pub(super) fn is_its_variables_own(&mut self, array: Node) -> bool {
        if self
            .field_accessed(past_transparent(self.ast, array))
            .is_some()
        {
            return self.leaves_those_of(array);
        }
        let Some((Root::Variable(declaration), way)) = self.name_and_way(array) else {
            return false;
        };
        self.stays_in_its_literal((declaration, &way))
    }

    /// Whether the array at `way` of the variable of `declaration` is its own, and stays there as it
    /// was written. Asked once for each, until the check comes to a further file.
    fn stays_in_its_literal(&mut self, (declaration, way): (Node, &[Option<Part>])) -> bool {
        let key = (declaration, way.to_vec());
        if let Some(known) = self.known_to_stay(&key) {
            return known;
        }
        // (What `set` puts in a `Map` in its place is told by the flow.)
        let is_of_a_map = way.iter().any(|part| matches!(part, Some(Part::Value(_))));
        let moved = Moved::ToAnotherOrUnknown;
        let stays = self.has_its_own_literal((declaration, way))
            && if is_of_a_map {
                self.leaves_its_elements((declaration, way), (moved, None))
            } else {
                self.stays_in_place((declaration, way), moved)
            };
        self.keep_what_stays(key, stays);
        stays
    }

    /// Whether the array at `way` of the variable of `declaration`, which nothing assigns again, is one
    /// that the variable's own value writes out: no other name had it before.
    pub(super) fn has_its_own_literal(
        &mut self,
        (declaration, way): (Node, &[Option<Part>]),
    ) -> bool {
        let ast = self.ast;
        let is_given_once = declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && (self.places_given(declaration)).is_some_and(|given| given.places == [declaration]);
        // (A loop's has no value of its own.)
        let value = declaration.initializer(ast);
        if !is_given_once || value.is_nil() {
            return false;
        }
        let mut at = past_transparent(ast, value);
        for part in way {
            let within = match (at.kind(ast), part) {
                (SyntaxKind::ObjectLiteralExpression, Some(Part::Member(name))) => {
                    self.listed_member(at, name)
                }
                (SyntaxKind::ArrayLiteralExpression, Some(Part::Member(name))) => {
                    let listed = self.listed_elements(at);
                    index_named(ast.names.text(name))
                        .filter(|&position| position < listed)
                        .and_then(|position| at.elements(ast).iter().nth(position))
                }
                (SyntaxKind::NewExpression, Some(Part::Value(Some(_)))) => {
                    self.value_written_at(at, part)
                }
                _ => None,
            };
            let Some(within) = within else {
                return false;
            };
            at = past_transparent(ast, within);
        }
        at.kind(ast) == SyntaxKind::ArrayLiteralExpression
    }

    /// The value that the entries which `call` makes a `Map` with have at the key `part`; none where
    /// it is not told.
    fn value_written_at(&mut self, call: Node, part: &Option<Part>) -> Option<Node> {
        // (The last of a key is its value; one that is not told may be of it.)
        for (key, value) in self.entries_written(call)?.into_iter().rev() {
            let at = Some(self.value_at(key));
            if at == *part {
                return Some(value);
            }
            if at == Some(Part::Value(None)) {
                return None;
            }
        }
        None
    }

    /// Whether nothing that is known moves the elements of the array that `array` names.
    fn leaves_those_of(&mut self, array: Node) -> bool {
        let named = self.name_and_way(array);
        if let Some(field) = self.field_accessed(past_transparent(self.ast, array)) {
            self.leaves_its_elements((field, &[]), (Moved::ToAnother, None))
        } else if let Some((Root::Variable(declaration), way)) = named {
            self.leaves_its_elements((declaration, &way), (Moved::ToAnother, Some(array)))
        } else {
            false
        }
    }

    /// The values that the program gives what `declaration` declares, and the member of each that it
    /// is, where a pattern names one; none where one of them is not told.
    fn values_it_has(&mut self, declaration: Node) -> Option<Vec<(Node, Option<Option<Part>>)>> {
        let ast = self.ast;
        match declaration.kind(ast) {
            SyntaxKind::PropertyDeclaration => {
                let value = declaration.initializer(ast);
                value.is_some().then(|| vec![(value, None)])
            }
            SyntaxKind::BindingElement => {
                let given = self.places_given(declaration)?;
                let named = self.value_taken_apart(declaration)?;
                (given.places == [declaration]).then(|| vec![named])
            }
            SyntaxKind::Parameter => {
                let given = self.places_given(declaration)?;
                let function = declaration.parent(ast);
                let index = position_of(ast, function, declaration)?;
                if given.places != [declaration] || declaration.dot_dot_dot_token(ast).is_some() {
                    return None;
                }
                let (values, is_all) = self.given_by_its_calls((function, index), &Way::new());
                let default = declaration.initializer(ast);
                let values = values.into_iter().map(|(value, _)| (value, None));
                let values = values.chain(default.is_some().then_some((default, None)));
                is_all.then(|| values.collect())
            }
            _ => {
                let given = self.places_given(declaration)?;
                let mut values = Vec::new();
                for &place in &given.places {
                    if self.out_of_work() {
                        return None;
                    }
                    if place.kind(ast) == SyntaxKind::VariableDeclaration {
                        // (One of no value is a loop's, or has none to read yet.)
                        let value = place.initializer(ast);
                        if value.is_nil() {
                            return None;
                        }
                        values.push((value, None));
                        continue;
                    }
                    values.push((self.value_assigned_to(place)?, None));
                }
                Some(values)
            }
        }
    }

    /// The value that an assignment gives its target `place` alone.
    fn value_assigned_to(&self, place: Node) -> Option<Node> {
        let ast = self.ast;
        let mut target = self.hook_marked_target(place);
        while target.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            target = target.parent(ast);
        }
        let assignment = target.parent(ast);
        (self.is_aliasing_assignment(assignment) && assignment.left(ast) == target)
            .then(|| assignment.right(ast))
    }

    /// The value that the pattern of `declaration`, a name of a variable's, takes apart, and the
    /// member of that which it names.
    fn value_taken_apart(&self, declaration: Node) -> Option<(Node, Option<Option<Part>>)> {
        let ast = self.ast;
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
        let value = pattern.parent(ast).initializer(ast);
        value.is_some().then_some((value, Some(member)))
    }

    /// How many elements the array at a way of a value has from the literal that makes it, and that
    /// stay where they are.
    fn elements_listed(&mut self, (value, way, call): Listed, left: &mut usize) -> Option<usize> {
        let ast = self.ast;
        let (mut at, mut call) = (past_transparent(ast, value), call);
        let mut way = way;
        loop {
            *left = left.checked_sub(1)?;
            if self.out_of_work() {
                return None;
            }
            match at.kind(ast) {
                SyntaxKind::ObjectLiteralExpression => {
                    let (Some(Part::Member(name)), rest) = way.split_first()? else {
                        return None;
                    };
                    let member = self.listed_member(at, name)?;
                    (at, way) = (past_transparent(ast, member), rest.to_vec());
                }
                SyntaxKind::ArrayLiteralExpression => {
                    let listed = self.listed_elements(at);
                    let Some((first, rest)) = way.split_first() else {
                        return self.elements_of_a_literal((at, listed), call, left);
                    };
                    let Some(Part::Member(name)) = first else {
                        return None;
                    };
                    let position = index_named(ast.names.text(name))?;
                    if position >= listed {
                        return None;
                    }
                    let element = at.elements(ast).iter().nth(position)?;
                    (at, way) = (past_transparent(ast, element), rest.to_vec());
                }
                SyntaxKind::NewExpression => {
                    let (key @ Some(Part::Value(Some(_))), rest) = way.split_first()? else {
                        return None;
                    };
                    let value = self.value_written_at(at, key)?;
                    (at, way) = (past_transparent(ast, value), rest.to_vec());
                }
                SyntaxKind::CallExpression if self.element_called(at).is_none() => {
                    let signature = self.signature_called(at)?;
                    let function = self.declared_as(signature);
                    let is_known = function.is_some()
                        && gives_its_returns(ast, function)
                        && self.is_surely(at.expression(ast), function);
                    if !is_known {
                        return None;
                    }
                    let mut least = None;
                    for &given in self.values_given(function).iter() {
                        let count = self.elements_listed((given, way.clone(), at), left)?;
                        least = Some(least.map_or(count, |least: usize| least.min(count)));
                    }
                    return least;
                }
                _ => {
                    if let Some(field) = self.field_accessed(at) {
                        return self.elements_kept((field, way), left);
                    }
                    let (root, before) = self.name_and_way(at)?;
                    let Root::Variable(declaration) = root else {
                        return None;
                    };
                    let whole: Way = before.into_iter().chain(way).collect();
                    let Some(argument) = self.given_by_the_call(declaration, call) else {
                        return self.elements_kept((declaration, whole), left);
                    };
                    if !self.stays_in_place((declaration, &whole), Moved::ToAnother) {
                        return None;
                    }
                    (at, way) = (past_transparent(ast, argument), whole);
                    call = Node::NIL;
                }
            }
        }
    }

    /// How many elements the array literal `literal` lists, `listed` before a spread, and those that
    /// the array of its first spread has.
    fn elements_of_a_literal(
        &mut self,
        (literal, listed): (Node, usize),
        call: Node,
        left: &mut usize,
    ) -> Option<usize> {
        let ast = self.ast;
        let Some(spread) = literal.elements(ast).iter().nth(listed) else {
            return Some(listed);
        };
        let of_the_spread = (spread.expression(ast), Way::new(), call);
        let count = self.elements_listed(of_the_spread, left);
        Some(listed.saturating_add(count.unwrap_or_default()))
    }

    /// What `call` gives the parameter `declaration` of the function that it calls, where nothing
    /// else gives it a value.
    fn given_by_the_call(&mut self, declaration: Node, call: Node) -> Option<Node> {
        let ast = self.ast;
        if call.is_nil() || declaration.kind(ast) != SyntaxKind::Parameter {
            return None;
        }
        let signature = self.resolved_call(call)?;
        let function = declaration.parent(ast);
        let index = position_of(ast, function, declaration)?;
        let is_given_once = self.declared_as(signature) == function
            && declaration.initializer(ast).is_nil()
            && declaration.dot_dot_dot_token(ast).is_nil()
            && (self.places_given(declaration)).is_some_and(|given| given.places == [declaration]);
        let mut before = call.arguments(ast).iter().take(index.saturating_add(1));
        if !is_given_once || before.any(|each| is_spread_element(ast, each)) {
            return None;
        }
        call.arguments(ast).iter().nth(index)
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

    /// Whether each use that the program has of a member of the name of the class's field `field`
    /// leaves the elements of its array where they are, and no subclass has another of that name.
    fn stays_in_the_field(&mut self, field: Node) -> bool {
        if let Some(&known) = self
            .strict_check
            .assigned_members
            .stay_in_fields
            .get(&field)
        {
            return known;
        }
        if self.has_keys_to_come() {
            return false;
        }
        let ast = self.ast;
        let name = field.name(ast);
        let text = name.text_name(ast);
        let mut stays = name.kind(ast) == SyntaxKind::Identifier
            && !self.is_quoted(&text)
            && !self.is_overridden(&text);
        let files: Vec<Node> = self.files.iter().copied().collect();
        for file in files {
            if !stays || self.out_of_work() {
                break;
            }
            // (A pattern's name is no member's.)
            let uses = self.named_within(file, &text);
            stays = uses.into_iter().all(|used| self.leaves_in_place(used));
        }
        if stays {
            let uses = self.member_names(&text);
            stays = (uses.into_iter()).all(|used| used == name || self.leaves_in_place(used))
                && !self.may_be_read_by_no_name(&text);
        }
        let known = &mut self.strict_check.assigned_members.stay_in_fields;
        known.insert(field, stays);
        stays
    }

    /// Each name of a member that the program writes as `text`, read or declared.
    fn member_names(&mut self, text: &Name) -> Vec<Node> {
        let ast = self.ast;
        let files = &self.files;
        let known = &mut self.strict_check.assigned_members.member_names;
        let names = known.get_or_insert_with(|| {
            let mut names: FxHashMap<Name, Vec<Node>> = FxHashMap::default();
            let is_written =
                |file: &Node| !with_source_file_info(ast, *file, |info| info.is_declaration_file);
            let mut pending: Vec<Node> = files.iter().copied().filter(is_written).collect();
            while let Some(node) = pending.pop() {
                if node.kind(ast) == SyntaxKind::Identifier && names_a_member(ast, node) {
                    names.entry(node.text_name(ast)).or_default().push(node);
                }
                node.for_each_child(ast, |child| {
                    pending.push(child);
                    false
                });
            }
            names
        });
        names.get(text).cloned().unwrap_or_default()
    }

    /// Whether the name `used`, of a member, is of an access that reads an element, puts one at the
    /// end or calls another method of an array that neither moves one nor gives the array on.
    fn leaves_in_place(&mut self, used: Node) -> bool {
        let ast = self.ast;
        let access = used.parent(ast);
        if access.kind(ast) != SyntaxKind::PropertyAccessExpression || access.name(ast) != used {
            // (A variable of the name is no member.)
            return matches!(
                access.kind(ast),
                SyntaxKind::VariableDeclaration | SyntaxKind::Parameter
            ) || is_expression_node(ast, used)
                && access.kind(ast) != SyntaxKind::ShorthandPropertyAssignment;
        }
        let mut at = access;
        while matches!(
            at.parent(ast).kind(ast),
            SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
        ) {
            at = at.parent(ast);
        }
        let around = at.parent(ast);
        match around.kind(ast) {
            SyntaxKind::ElementAccessExpression | SyntaxKind::PropertyAccessExpression => {
                let name = if around.kind(ast) == SyntaxKind::PropertyAccessExpression {
                    around.name(ast).text(ast)
                } else {
                    let key = past_transparent(ast, around.argument_expression(ast));
                    if !is_string_literal_like(ast, key) {
                        // (A key in a file to come is not asked for before the file is checked.)
                        if self.is_in_a_file_to_come(key) {
                            return false;
                        }
                        let of = self.type_of_value(key);
                        return around.expression(ast) == at
                            && of.is_some()
                            && self.ty(of).flags.intersects(TypeFlags::NUMBER_LIKE);
                    }
                    key.text(ast)
                };
                let call = around.parent(ast);
                let is_called =
                    call.kind(ast) == SyntaxKind::CallExpression && call.expression(ast) == around;
                if is_called {
                    LEAVES_ITS_ELEMENTS.contains(&name)
                        || CALLS_WITH_ITS_ELEMENTS.contains(&name)
                            && (call.arguments(ast).iter().next())
                                .is_some_and(|each| takes_no_array(ast, each))
                } else {
                    name == "length" && !is_assignment_target(ast, around)
                }
            }
            SyntaxKind::ForOfStatement => around.expression(ast) == at,
            _ => false,
        }
    }

    /// Whether the program may read a member of the name `text` by no name that it writes: of a value
    /// whose type may have one, each of its members (`Object.values(a)`) or one by a key.
    fn may_be_read_by_no_name(&mut self, text: &Name) -> bool {
        let Some(values) = self.read_by_no_name() else {
            return true;
        };
        let opaque = TypeFlags::ANY
            | TypeFlags::UNKNOWN
            | TypeFlags::INSTANTIABLE
            | TypeFlags::NON_PRIMITIVE;
        values.iter().any(|&value| {
            if self.out_of_work() || self.is_in_a_file_to_come(value) {
                return true;
            }
            let own = self.type_of_value(value);
            if own.is_nil() {
                return true;
            }
            self.union_members(own).into_iter().any(|member| {
                if self.ty(member).flags.intersects(opaque) {
                    return true;
                }
                if !self
                    .ty(member)
                    .flags
                    .intersects(TypeFlags::OBJECT | TypeFlags::INTERSECTION)
                    || self.is_array_type(member)
                    || self.is_tuple_type(member)
                {
                    return false;
                }
                let index = self.get_index_info_of_type(member, self.string_type);
                let has_objects = index.is_some() && {
                    let of = self.index_info(index).value_type;
                    !self
                        .union_members(of)
                        .into_iter()
                        .all(|each| self.ty(each).flags.intersects(TypeFlags::PRIMITIVE))
                };
                has_objects
                    || self.get_property_of_type(member, text).is_some()
                    || index.is_nil() && self.get_properties_of_type(member).is_empty()
            })
        })
    }

    /// The values that the program reads a member of by no name that it writes: what it gives
    /// `Object.values` or `Object.entries`, or reads at a key that is no text. None where it has one of
    /// these two functions, or `Object`, by another way than a call of it: these may be any.
    fn read_by_no_name(&mut self) -> ReadByNoName {
        if let Some(known) = &self.strict_check.assigned_members.read_by_no_name {
            return known.clone();
        }
        let found = self.find_read_by_no_name();
        self.strict_check.assigned_members.read_by_no_name = Some(found.clone());
        found
    }

    /// See [`Checker::read_by_no_name`].
    fn find_read_by_no_name(&mut self) -> ReadByNoName {
        let ast = self.ast;
        let mut found = Vec::new();
        let objects = self.names_that_may_be(OBJECT);
        let is_written =
            |file: &Node| !with_source_file_info(ast, *file, |info| info.is_declaration_file);
        let mut pending: Vec<Node> = self.files.iter().copied().filter(is_written).collect();
        while let Some(node) = pending.pop() {
            match node.kind(ast) {
                SyntaxKind::CallExpression => {
                    let is_of_all = method_named(ast, node)
                        .is_some_and(|(_, name)| GIVES_THEM_ALL.contains(&name));
                    found.extend((node.arguments(ast).iter().next()).filter(|_| is_of_all));
                }
                SyntaxKind::ElementAccessExpression => {
                    let key = past_transparent(ast, node.argument_expression(ast));
                    if !is_string_literal_like(ast, key)
                        && key.kind(ast) != SyntaxKind::NumericLiteral
                    {
                        found.push(node.expression(ast));
                    }
                }
                SyntaxKind::Identifier
                    if (node.text(ast) == OBJECT || objects.contains(&node.text_name(ast)))
                        && gives_its_functions(ast, node) =>
                {
                    return None;
                }
                _ => {}
            }
            node.for_each_child(ast, |child| {
                pending.push(child);
                false
            });
        }
        Some(Rc::from(found))
    }

    /// The bare `[]` that the access `access` of the type `own` reads at a position of an array
    /// that is past what its literal lists, where a `push` by the array's own name put it there and
    /// nothing takes an element out: each read at that position has the same.
    pub(super) fn bare_at_its_position(
        &mut self,
        access: Node,
        met: &MetMembers,
        own: TypeId,
    ) -> Option<HeldPart> {
        let ast = self.ast;
        // (What is put in the array itself, or assigned to a part of it, is another question.)
        let is_given_another = met.given.iter().any(|given| given.part.is_empty());
        if is_given_another || met.left_out.is_empty() || !self.is_of_never(own) {
            return None;
        }
        let (Root::Variable(declaration), way) = self.name_and_way(access)? else {
            return None;
        };
        let mut array = None;
        let of_the_whole = (met.left_out.iter()).filter(|(_, part)| part.is_empty());
        for (place, _) in of_the_whole {
            let (root, put) = self.name_and_way_assigned(*place)?;
            let (_, before) = put.split_last()?;
            let is_of_the_same = root == Root::Variable(declaration)
                && is_put_at_the_end(ast, *place)
                && way.starts_with(before)
                && array.as_ref().is_none_or(|array| array == before);
            if !is_of_the_same {
                return None;
            }
            array = Some(before.to_vec());
        }
        let array = array?;
        let Some(Part::Member(name)) = way.get(array.len())? else {
            return None;
        };
        let position = index_named(ast.names.text(name))?;
        let listed = self.elements_kept((declaration, array.clone()), &mut { VALUES })?;
        if position < listed || !self.stays_in_place((declaration, &array), Moved::ToAnotherOrOut) {
            return None;
        }
        let reader = self.reader_of((declaration, &way), declaration);
        Some(HeldPart {
            holder: Holder::Readers(reader),
            ..HeldPart::of_a_place(Way::new(), self.create_array_type(reader), own)
        })
    }
}

/// Whether `access` is a call of a method by its name after a dot: one in brackets is no access of an
/// element at the base, which leaves what it gives as it is.
pub(super) fn is_called_by_its_name(ast: &Ast, access: Node) -> bool {
    access.kind(ast) == SyntaxKind::CallExpression
        && past_transparent(ast, access.expression(ast)).kind(ast)
            == SyntaxKind::PropertyAccessExpression
}

/// Whether `function`, the callback of an array's method, has no name for the array.
fn takes_no_array(ast: &Ast, function: Node) -> bool {
    let is_rest = |each: Node| each.dot_dot_dot_token(ast).is_some();
    function.kind(ast) == SyntaxKind::ArrowFunction
        && function.parameters(ast).iter().count() <= 2
        && !function.parameters(ast).iter().any(is_rest)
}

/// Whether the use `used` of a name, if that is of `Object`, gives `Object.values` or
/// `Object.entries` to another name, or the whole of it: not where it calls a function of it, reads
/// another, or declares a constant that is no more than it.
fn gives_its_functions(ast: &Ast, used: Node) -> bool {
    if !is_expression_node(ast, used) {
        return false;
    }
    let mut value = used;
    while matches!(
        value.parent(ast).kind(ast),
        SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
    ) {
        value = value.parent(ast);
    }
    let around = value.parent(ast);
    match around.kind(ast) {
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
            if around.expression(ast) != value {
                return true;
            }
            let name = if around.kind(ast) == SyntaxKind::PropertyAccessExpression {
                around.name(ast)
            } else {
                past_transparent(ast, around.argument_expression(ast))
            };
            let is_told = around.kind(ast) == SyntaxKind::PropertyAccessExpression
                || is_string_literal_like(ast, name);
            let is_called = around.parent(ast).kind(ast) == SyntaxKind::CallExpression
                && around.parent(ast).expression(ast) == around;
            !is_told || !is_called && GIVES_THEM_ALL.contains(&name.text(ast))
        }
        SyntaxKind::VariableDeclaration => {
            let names = around.name(ast);
            if names.kind(ast) != SyntaxKind::ObjectBindingPattern {
                return name_it_is_declared_as(ast, around).is_none();
            }
            names.elements(ast).iter().any(|element| {
                let written = element.property_name(ast);
                let name = if written.is_some() {
                    written
                } else {
                    element.name(ast)
                };
                element.dot_dot_dot_token(ast).is_some()
                    || name.kind(ast) != SyntaxKind::Identifier
                    || GIVES_THEM_ALL.contains(&name.text(ast))
            })
        }
        SyntaxKind::BinaryExpression => {
            around.operator_token(ast).kind(ast) != SyntaxKind::InstanceOfKeyword
        }
        SyntaxKind::CallExpression | SyntaxKind::NewExpression => around.expression(ast) != value,
        _ => true,
    }
}
