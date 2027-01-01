//! The other names by which a program assigns to the members of an object (PRF-455, I-3987;
//! D-2105): of `const c = { x: (b = []) }; const d = c; d.x = (o = []);` a read of `c.x` meets the
//! array of `o`.
//!
//! What the target of an assignment is a member of is followed back through the names, the members,
//! the calls and the patterns that give it, and so is what a read reads it of: where both come to
//! a part of one variable, or of one class's field, the assignment is one to what is read
//! ([`Checker::names_of`]).
//!
//! Where a value comes from no such place (a callback's parameter, what a generic function gives),
//! TypeScript's own type of it says more: that of an object literal is the literal's own wherever
//! the value goes, so that two values of the type of one literal may be one object
//! ([`Checker::literals_member`]).
//!
//! Which of these assignments a read there meets, [`super::assigned_members`] tells, as of those by
//! the same name.
//!
//! What it does not own: a name of a written type of its own (`f(c)` of an
//! `e: { x: string[] | number[] }`), which TypeScript's relation of the two refuses at the call.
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

use super::assigned_members::{LEVELS, Targets};
use super::joint_types::Part;
use super::met_values::{Read, function_around, is_a_field_of_no_type};
use super::pattern_values::{Wanted, is_a_rest};
use super::put_values::{gives_its_container, put_of};
use super::shared_parts::{Way, is_a_default, rests};
use super::written_values::{
    cast_value, gives_its_returns, object_ways, past_non_null, past_transparent,
};
use crate::prelude::*;
use std::cell::OnceCell;

/// Most values that one is followed back through, and most of all that the targets of a program
/// are.
const STEPS: usize = 256;
const ALL_STEPS: usize = 1 << 17;

/// How many members deep the type of an object is asked for what another name may assign.
const DEPTH: usize = 4;

/// Most parts of the type of one that are asked for it.
const PARTS: usize = 256;

/// The methods of an array that give one of its elements, and those that call a function with each.
const ARRAYS: [&str; 2] = ["Array", "ReadonlyArray"];
const GIVES_AN_ELEMENT: [&str; 5] = ["at", "find", "findLast", "pop", "shift"];
const CALLS_WITH_EACH: [&str; 10] = [
    "forEach",
    "map",
    "filter",
    "find",
    "findIndex",
    "findLast",
    "findLastIndex",
    "some",
    "every",
    "flatMap",
];

/// A member of an object literal: the declaration of the property, and the symbol of the literal.
/// (A spread has the property of another's.)
pub(super) type LiteralsMember = (Node, SymbolId);

/// The assignments of a program, by what the objects that they assign a member of come from.
#[derive(Default)]
pub(super) struct SecondNames {
    /// By variable or class's field: each target, the way from there to what it assigns, and
    /// whether the variable is one of a function that a call is followed through.
    of_a_name: FxHashMap<Node, Vec<(Node, Way, bool)>>,
    /// By member of an object literal: each target of that type, the way from the member, and
    /// whether all that gives the target its object is known.
    of_a_literal: FxHashMap<LiteralsMember, Vec<(Node, Way, bool)>>,
}

/// What a value is, by the names of the program.
#[derive(Default)]
struct Names {
    /// The variables and the class's fields that it is a part of, the way to it from each, and
    /// whether it is one of a function that a call is followed through: another at each call.
    found: Vec<(Node, Way, bool)>,
    /// Whether there is no more: each other way leads to an object that the program makes there.
    is_all: bool,
}

/// A value on the way back: its part `way`, and the call whose function gives it.
type Given = (Node, Way, Node);

/// See [`SecondNames`], and whether it is being made.
#[derive(Default)]
pub(super) struct Known {
    names: OnceCell<Rc<SecondNames>>,
    is_asking: bool,
}

impl Checker<'_> {
    /// The assignments by other names to the part of a value that `start` says, to a part of that, or
    /// to what it is a part of: each with what both come from, the way from there to what is read and the
    /// one to what it assigns. And those to one of the `members` of object literals, where that is one, or to
    /// what a value of its type `ty` has. They are asked for where the function `inside` reads it.
    pub(super) fn assigned_by_other_names(
        &mut self,
        (start, inside): (Option<(Node, Way)>, Node),
        (members, ty): (&[LiteralsMember], TypeId),
    ) -> Vec<(Node, (Node, Way), Way)> {
        let known = self.second_names();
        let mut found = Vec::new();
        // (By each name that the two share, the same.)
        let mut met: FxHashSet<(Node, usize, usize)> = FxHashSet::default();
        let names = match start {
            Some(start) => self.names_of(start, &mut { STEPS }),
            None => Names::default(),
        };
        for (name, way, is_of_a_call) in &names.found {
            for (place, assigned, is_anothers) in known.of_a_name.get(name).into_iter().flatten() {
                let Some((left, beyond)) = rests(way, assigned) else {
                    continue;
                };
                // (What a function itself assigns to what it returns, the value that is returned
                // has: `return c;` reads it.)
                // An object that the function makes is another at each call, and its caller assigns
                // to it past that: no read of the function's own meets it.
                let is_made_at_each_call = names.is_all
                    && name.kind(self.ast) != SyntaxKind::Parameter
                    && function_around(self.ast, *name) == inside;
                let is_told = if *is_of_a_call {
                    *is_anothers
                        || function_around(self.ast, *place) == function_around(self.ast, *name)
                } else {
                    *is_anothers && is_made_at_each_call
                };
                if !is_told && met.insert((*place, left.len(), beyond.len())) {
                    found.push((*place, (*name, way.clone()), assigned.clone()));
                }
            }
        }
        if known.of_a_literal.is_empty() {
            return found;
        }
        let mut parts: Vec<(Way, LiteralsMember)> = Vec::new();
        parts.extend(members.iter().map(|&member| (Way::new(), member)));
        if ty.is_some() {
            parts.extend(self.literals_members_within(ty));
        }
        for (way, member) in parts {
            for (place, beyond, is_all) in known.of_a_literal.get(&member).into_iter().flatten() {
                if !(*is_all && names.is_all) {
                    let assigned = way.iter().chain(beyond).cloned().collect();
                    found.push((*place, (Node::NIL, Way::new()), assigned));
                }
            }
        }
        found
    }

    /// See [`SecondNames`], found once.
    fn second_names(&mut self) -> Rc<SecondNames> {
        let known = &mut self.strict_check.assigned_members.second_names;
        if let Some(names) = known.names.get() {
            return Rc::clone(names);
        }
        // (What gives a value may ask for an assignment itself.)
        if std::mem::replace(&mut known.is_asking, true) {
            return Rc::default();
        }
        let found = Rc::new(self.find_second_names());
        let known = &mut self.strict_check.assigned_members.second_names;
        known.is_asking = false;
        Rc::clone(known.names.get_or_init(|| found))
    }

    /// See [`SecondNames`].
    fn find_second_names(&mut self) -> SecondNames {
        let places = Rc::clone(&self.member_targets().all);
        let mut names = SecondNames::default();
        let mut steps = ALL_STEPS;
        for &place in places.iter() {
            self.begin_query();
            let Some((container, last)) = self.assigned_within(place) else {
                continue;
            };
            let mut left = steps.min(STEPS);
            let before = left;
            let of = self.names_of((container, last.clone()), &mut left);
            steps = steps.saturating_sub(before.saturating_sub(left));
            for (name, way, is_of_a_call) in of.found {
                let known = names.of_a_name.entry(name).or_default();
                known.push((place, way, is_of_a_call));
            }
            // (Of what the object is a part of too: `d.y.x = …` of a `c.y`.)
            let mut beyond = last;
            beyond.reverse();
            let mut at = container;
            for _ in 0..LEVELS {
                let is_an_access = matches!(
                    at.kind(self.ast),
                    SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
                );
                // (The last part is the target's own.)
                if let Some(Some(Part::Member(name))) = beyond.last() {
                    let name = name.clone();
                    let ty = self.type_of_value(at);
                    let rest = beyond.split_last().map_or(&[][..], |(_, rest)| rest);
                    let rest: Way = rest.iter().rev().cloned().collect();
                    for member in self.literals_member(ty, &name) {
                        let known = names.of_a_literal.entry(member).or_default();
                        known.push((place, rest.clone(), of.is_all));
                    }
                }
                if !is_an_access {
                    break;
                }
                beyond.push(self.part_accessed(at));
                at = past_non_null(self.ast, at.expression(self.ast));
            }
        }
        names
    }

    /// What the target `place` of an assignment assigns a part of, and the way to that part; of a
    /// call, what it puts its argument in.
    fn assigned_within(&mut self, place: Node) -> Option<(Node, Way)> {
        let ast = self.ast;
        if let Some(put) = put_of(ast, place) {
            let way = self.way_of_a_put(&put)?;
            return Some((past_non_null(ast, put.container), way));
        }
        let part = self.part_accessed(place);
        Some((past_non_null(ast, place.expression(ast)), vec![part]))
    }

    /// The members of object literals that the member `name` of a value of the type `ty` is.
    pub(super) fn literals_member(&mut self, ty: TypeId, name: &Name) -> Vec<LiteralsMember> {
        if ty.is_nil() {
            return Vec::new();
        }
        let mut found = Vec::new();
        for object in self.objects_of(ty) {
            let literal = self.ty(object).symbol;
            if !self.is_a_literals_type(object) {
                continue;
            }
            let property = self.get_property_of_type(object, name);
            if property.is_some() {
                let declaration = self.sym(property).value_declaration;
                if declaration.is_some() {
                    found.push((declaration, literal));
                }
            }
        }
        found
    }

    /// Whether `ty` is that of an object literal of the program's.
    fn is_a_literals_type(&self, ty: TypeId) -> bool {
        let symbol = self.ty(ty).symbol;
        symbol.is_some()
            && (self.sym(symbol).flags).intersects(SymbolFlags::OBJECT_LITERAL)
            && (self.ty(ty).object_flags).intersects(ObjectFlags::ANONYMOUS)
    }

    /// The members of object literals that a value of the type `ty` has within it, each by the way
    /// to it.
    fn literals_members_within(&mut self, ty: TypeId) -> Vec<(Way, LiteralsMember)> {
        let mut found = Vec::new();
        let mut pending = vec![(ty, Way::new())];
        let mut met: FxHashSet<TypeId> = FxHashSet::default();
        while let Some((ty, way)) = pending.pop() {
            if way.len() > DEPTH || met.len() >= PARTS {
                continue;
            }
            for object in self.objects_of(ty) {
                if !met.insert(object) {
                    continue;
                }
                let within = |part: Part| way.iter().cloned().chain([Some(part)]).collect::<Way>();
                if self.is_array_type(object) {
                    let element = self.element_type(object, None);
                    pending.push((element, within(Part::Element)));
                    continue;
                }
                if !self.is_a_literals_type(object) {
                    continue;
                }
                let literal = self.ty(object).symbol;
                for property in self.get_properties_of_type(object).to_vec() {
                    let ty = self.get_type_of_symbol(property);
                    if !self.has_an_empty_array(ty) {
                        continue;
                    }
                    let symbol = self.sym(property);
                    let way = within(Part::Member(symbol.name.clone()));
                    found.push((way.clone(), (symbol.value_declaration, literal)));
                    pending.push((ty, way));
                }
            }
        }
        found
    }

    /// The variables and the class's fields that the part `way` of `value`, or of the variable that
    /// it declares, is a part of.
    fn names_of(&mut self, (value, way): (Node, Way), steps: &mut usize) -> Names {
        let mut names = Names {
            found: Vec::new(),
            is_all: true,
        };
        let mut met: FxHashSet<Given> = FxHashSet::default();
        let mut pending: Vec<Given> = vec![(value, way, Node::NIL)];
        while let Some(given) = pending.pop() {
            let Some(left) = steps.checked_sub(1) else {
                names.is_all = false;
                break;
            };
            *steps = left;
            if given.1.len() > LEVELS || !met.insert(given.clone()) {
                names.is_all &= given.1.len() <= LEVELS;
                continue;
            }
            if self.follow_back(given, &mut names, &mut pending).is_none() {
                names.is_all = false;
            }
        }
        names
    }

    /// Adds what gives the part `way` of `value` to `pending`, and what names it to `names`; none
    /// where that is not all told.
    fn follow_back(
        &mut self,
        (value, way, call): Given,
        names: &mut Names,
        pending: &mut Vec<Given>,
    ) -> Option<()> {
        let ast = self.ast;
        if value.is_nil() {
            return None;
        }
        if matches!(
            value.kind(ast),
            SyntaxKind::VariableDeclaration
                | SyntaxKind::BindingElement
                | SyntaxKind::Parameter
                | SyntaxKind::PropertyDeclaration
        ) {
            return self.follow_a_variable((value, way, call), None, names, pending);
        }
        let value = past_transparent(ast, value);
        let mut ways = Vec::new();
        if object_ways(ast, value, &mut ways) {
            pending.extend(ways.into_iter().map(|value| (value, way.clone(), call)));
            return Some(());
        }
        if let Some(operand) = cast_value(ast, value) {
            pending.push((operand, way, call));
            return Some(());
        }
        match value.kind(ast) {
            SyntaxKind::Identifier => {
                let declaration = self.variable_named(value)?;
                self.follow_a_variable((declaration, way, call), Some(value), names, pending)
            }
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                if let Some(field) = self.field_accessed(value) {
                    return self.follow_a_variable((field, way, call), None, names, pending);
                }
                let part = self.part_accessed(value);
                let way = std::iter::once(part).chain(way).collect();
                pending.push((value.expression(ast), way, call));
                Some(())
            }
            SyntaxKind::ObjectLiteralExpression => {
                self.follow_a_literal((value, way, call), pending)
            }
            SyntaxKind::ArrayLiteralExpression => {
                let Some((first, rest)) = way.split_first() else {
                    return Some(());
                };
                let listed = self.listed_elements(value);
                for (position, element) in value.elements(ast).iter().enumerate() {
                    if element.kind(ast) == SyntaxKind::SpreadElement {
                        let way = std::iter::once(Some(Part::Element)).chain(rest.iter().cloned());
                        pending.push((element.expression(ast), way.collect(), call));
                        continue;
                    }
                    let is_another = position < listed
                        && matches!(first, Some(part @ Part::Member(_)) if *part != self.element_at(position));
                    if !is_another {
                        pending.push((element, rest.to_vec(), call));
                    }
                }
                Some(())
            }
            SyntaxKind::BinaryExpression if self.is_aliasing_assignment(value) => {
                pending.push((value.right(ast), way, call));
                Some(())
            }
            SyntaxKind::CallExpression => self.follow_a_call((value, way), pending),
            // (Another object at each: what it has, its class's fields say.)
            SyntaxKind::NewExpression => way.is_empty().then_some(()),
            _ => None,
        }
    }

    /// See [`Checker::follow_back`], of an object literal.
    fn follow_a_literal(
        &mut self,
        (literal, way, call): Given,
        pending: &mut Vec<Given>,
    ) -> Option<()> {
        let ast = self.ast;
        let Some((first, rest)) = way.split_first() else {
            return Some(());
        };
        for property in literal.properties(ast).iter().rev() {
            match property.kind(ast) {
                // (What is assigned to a member of the new object is not the other's.)
                SyntaxKind::SpreadAssignment => {
                    if !rest.is_empty() {
                        pending.push((property.expression(ast), way.clone(), call));
                    }
                    continue;
                }
                SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment => {}
                _ => continue,
            }
            let written = self.name_it_writes(property).map(Part::Member);
            let may_be = match (first, &written) {
                (Some(Part::Member(one)), Some(Part::Member(other))) => one == other,
                _ => true,
            };
            if !may_be {
                continue;
            }
            let value = if property.kind(ast) == SyntaxKind::PropertyAssignment {
                property.initializer(ast)
            } else {
                property.name(ast)
            };
            pending.push((value, rest.to_vec(), call));
            // (The last of a name is the member's value.)
            if first.is_some() && written.is_some() {
                break;
            }
        }
        Some(())
    }

    /// See [`Checker::follow_back`], of a call: what a function that is surely known returns, or the
    /// element that a method of an array gives.
    fn follow_a_call(&mut self, (call, way): (Node, Way), pending: &mut Vec<Given>) -> Option<()> {
        let ast = self.ast;
        let callee = call.expression(ast);
        let signature = self.signature_called(call)?;
        if let Some(method) = self.method_of_the_library(call) {
            let (owner, name) = self.names_of_a_librarys(method)?;
            let is_an_element = ARRAYS.contains(&owner) && GIVES_AN_ELEMENT.contains(&name);
            let receiver = self.receiver_of(call)?;
            let way = if is_an_element {
                std::iter::once(Some(Part::Element)).chain(way).collect()
            } else if gives_its_container(ast, call)
                || (self.fills_an_array(method))
                    .is_some_and(super::fresh_values::Filled::is_receiver)
            {
                way
            } else {
                return None;
            };
            pending.push((receiver, way, Node::NIL));
            return Some(());
        }
        let declaration = self.declared_as(signature);
        let is_known = declaration.is_some()
            && gives_its_returns(ast, declaration)
            && self.is_surely(callee, declaration);
        if !is_known {
            return None;
        }
        for &value in self.values_given(declaration).iter() {
            pending.push((value, way.clone(), call));
        }
        Some(())
    }

    /// See [`Checker::follow_back`], of the variable, the parameter or the field that `declaration`
    /// declares, as `read` reads it.
    fn follow_a_variable(
        &mut self,
        (declaration, way, call): Given,
        read: Option<Node>,
        names: &mut Names,
        pending: &mut Vec<Given>,
    ) -> Option<()> {
        let ast = self.ast;
        let is_of_the_call = call.is_some()
            && self.resolved_call(call).is_some_and(|signature| {
                let function = self.declared_as(signature);
                function.is_some() && is_node_descendant_of(ast, declaration, function)
            });
        // (A name of no more than another's value is told by that.)
        let value = declaration.initializer(ast);
        let is_anothers = declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && value.is_some()
            && is_var_const(ast, declaration)
            && past_non_null(ast, value).kind(ast) == SyntaxKind::Identifier;
        if !is_anothers {
            names.found.push((declaration, way.clone(), is_of_the_call));
        }
        // (A member of what is assigned to a part of it is that value's.)
        if way.len() > 1 {
            for (value, assigned) in self.values_given_to_members(declaration) {
                if let Some((left, [])) = rests(&way, &assigned)
                    && left.len() < way.len()
                    && !left.is_empty()
                {
                    pending.push((value, left.to_vec(), call));
                }
            }
        }
        if declaration.kind(ast) == SyntaxKind::PropertyDeclaration
            || is_a_field_of_no_type(ast, declaration)
        {
            pending.push((declaration.initializer(ast), way, Node::NIL));
            return None;
        }
        let root = get_root_declaration(ast, declaration);
        if root == declaration
            && root.kind(ast) == SyntaxKind::VariableDeclaration
            && !is_var_const(ast, root)
        {
            return self.follow_what_is_given((declaration, way, call), read, pending);
        }
        // (The way from the pattern's value to the name, from the inside out.)
        let mut way = way;
        let mut at = declaration;
        while at.kind(ast) == SyntaxKind::BindingElement {
            let pattern = at.parent(ast);
            let is_of_members = pattern.kind(ast) == SyntaxKind::ObjectBindingPattern;
            if at.initializer(ast).is_some() {
                pending.push((at.initializer(ast), way.clone(), call));
            }
            if at.dot_dot_dot_token(ast).is_some() {
                // (A new object, or array, of what the value has.)
                let (_, rest) = way.split_first()?;
                if rest.is_empty() {
                    return Some(());
                }
                if !is_of_members {
                    way = std::iter::once(Some(Part::Element))
                        .chain(rest.iter().cloned())
                        .collect();
                }
            } else {
                let part = if is_of_members {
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
                    is_known.then(|| Part::Member(name.text_name(ast)))
                } else {
                    let position = (pattern.elements(ast).iter()).position(|element| element == at);
                    position.map(|position| self.element_at(position))
                };
                way = std::iter::once(part).chain(way).collect();
            }
            at = pattern.parent(ast);
        }
        if at.kind(ast) == SyntaxKind::Parameter {
            return self.follow_a_parameter((at, way, call), pending);
        }
        if at.kind(ast) != SyntaxKind::VariableDeclaration {
            return None;
        }
        if at.initializer(ast).is_some() {
            pending.push((at.initializer(ast), way, call));
            return Some(());
        }
        let turn = at.parent(ast).parent(ast);
        if turn.is_nil() || turn.kind(ast) != SyntaxKind::ForOfStatement {
            return None;
        }
        let way = std::iter::once(Some(Part::Element)).chain(way).collect();
        pending.push((turn.expression(ast), way, call));
        Some(())
    }

    /// See [`Checker::follow_back`], of a parameter: what the call gives it, or what a method of an
    /// array calls the function with that it is given.
    fn follow_a_parameter(
        &mut self,
        (parameter, way, call): Given,
        pending: &mut Vec<Given>,
    ) -> Option<()> {
        let ast = self.ast;
        let function = parameter.parent(ast);
        let index = (function.parameters(ast).iter()).position(|each| each == parameter)?;
        if parameter.initializer(ast).is_some() {
            pending.push((parameter.initializer(ast), way.clone(), call));
        }
        if parameter.dot_dot_dot_token(ast).is_some() {
            return None;
        }
        if call.is_some() {
            let signature = self.resolved_call(call)?;
            if self.declared_as(signature) == function {
                let arguments = call.arguments(ast);
                if arguments.iter().any(|each| is_spread_element(ast, each)) {
                    return None;
                }
                let argument = arguments.iter().nth(index)?;
                pending.push((argument, way, Node::NIL));
                return Some(());
            }
        }
        let mut argument = function;
        while argument.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            argument = argument.parent(ast);
        }
        let around = argument.parent(ast);
        if around.kind(ast) != SyntaxKind::CallExpression
            || around.arguments(ast).iter().next() != Some(argument)
            || index != 0
        {
            return None;
        }
        self.signature_called(around)?;
        let method = self.method_of_the_library(around)?;
        let (owner, name) = self.names_of_a_librarys(method)?;
        if !ARRAYS.contains(&owner) || !CALLS_WITH_EACH.contains(&name) {
            return None;
        }
        let receiver = self.receiver_of(around)?;
        let way = std::iter::once(Some(Part::Element)).chain(way).collect();
        pending.push((receiver, way, Node::NIL));
        Some(())
    }

    /// See [`Checker::follow_back`], of a variable that something may assign again: what gives it a
    /// value that `read` may meet.
    fn follow_what_is_given(
        &mut self,
        (declaration, way, call): Given,
        read: Option<Node>,
        pending: &mut Vec<Given>,
    ) -> Option<()> {
        let ast = self.ast;
        let given = self.places_given(declaration)?;
        let places = match read {
            Some(read) => self.places_met(read, Read::Variable(declaration), &given),
            None => Rc::from(given.places.as_slice()),
        };
        let mut is_all = true;
        for &place in places.iter() {
            if place.kind(ast) == SyntaxKind::VariableDeclaration {
                // (One of no value has none that a member of is assigned.)
                let value = place.initializer(ast);
                let turn = place.parent(ast).parent(ast);
                if value.is_some() {
                    pending.push((value, way.clone(), call));
                } else if turn.is_some() && turn.kind(ast) == SyntaxKind::ForOfStatement {
                    let way = std::iter::once(Some(Part::Element)).chain(way.clone());
                    pending.push((turn.expression(ast), way.collect(), call));
                }
                continue;
            }
            let mut whole = self.hook_marked_target(place);
            while whole.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
                whole = whole.parent(ast);
            }
            let assignment = whole.parent(ast);
            if assignment.kind(ast) == SyntaxKind::BinaryExpression
                && assignment.left(ast) == whole
                && !is_a_default(ast, assignment)
            {
                pending.push((assignment.right(ast), way.clone(), call));
                continue;
            }
            let parts = (!is_a_rest(ast, place))
                .then(|| self.values_taken(place, Wanted::All))
                .flatten();
            let Some(parts) = parts else {
                is_all = false;
                continue;
            };
            for part in parts.iter() {
                let (before, is_whole) = self.way_unwritten(&part.unwritten);
                is_all &= is_whole;
                if is_whole {
                    let way = before.into_iter().chain(way.iter().cloned()).collect();
                    pending.push((part.value, way, call));
                }
            }
        }
        is_all.then_some(())
    }
}

impl Targets {
    /// Whether the program assigns no member, and puts nothing in a container.
    pub(super) fn is_empty(&self) -> bool {
        self.all.is_empty()
    }
}
