//! What an argument, and a value written to a field, gives where its place is
//! of a type parameter (row `object-assign-held-instance`, O-582): whether an
//! object literal makes each value that is one of its arguments, which is then
//! no class's instance; and, of each value that an argument is made of (`{ v:
//! new P() }` of an `o: { v: T }`), what it is and where (I-2549). TypeScript
//! infers one type of all, by which a copy of one of them is not told from a
//! copy of another.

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

use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use super::guards::{PartOf, Root, Step};
use super::instantiations::type_before_tests;
use super::is_made_by_literal;
use crate::ast::{Ast, for_each_return_statement, get_function_flags, skip_parentheses};
use crate::prelude::{
    Checker, FunctionFlags, Node, ObjectFlags, SignatureId, SignatureKind, SymbolFlags, SyntaxKind,
    TypeFlags, TypeId,
};
use crate::type_parts::{recorded_type, union_members};

/// The types within one another whose parts are followed into a literal. Past
/// them nothing is told.
const MAX_PARTS_WITHIN: usize = 8;

/// The values and the types of their places that one argument, or one write, is
/// looked into for: a type that is a union of itself in parts has no end of
/// them. Past them nothing is told.
const MAX_VISITS: usize = 1 << 12;

/// [`MAX_VISITS`] of all that a program gives.
const MAX_VISITS_OF_ALL: usize = 1 << 20;

/// What is known of the value that a call gives where a type parameter is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Giving {
    /// An object literal makes it: it is no class's instance, whatever its
    /// type is.
    Literal,
    /// It is of the type given, and no literal makes it.
    Held,
    /// Neither: a callback returns it, or a part of an argument is it.
    Untold,
}

impl Giving {
    /// Of a value that is given by `self` where a parameter is given by `next`.
    pub(super) fn then(self, next: Self) -> Self {
        match (self, next) {
            (Self::Literal, _) | (_, Self::Literal) => Self::Literal,
            (Self::Held, Self::Held) => Self::Held,
            _ => Self::Untold,
        }
    }
}

/// A value given that no literal makes.
#[derive(Clone, Debug)]
pub(super) struct HeldValue {
    pub(super) value: Node,
    pub(super) place: PartOf<Root>,
    /// The type of it where it has one that the type given does not tell.
    pub(super) own: TypeId,
    pub(super) giving: Giving,
}

/// Where a value is that gives one of a type parameter.
#[derive(Clone, Debug)]
struct Within {
    place: PartOf<Root>,
    /// Whether it is an argument, or an element of an array that is one: of these
    /// alone a type that an instance may be of tells one (D-1530). Of a part of
    /// an object, and of what a callback returns, its own class does.
    tells: bool,
}

impl Within {
    /// Where a part of the value is, by the step `step`.
    fn part(&self, step: Step, is_array: bool) -> Self {
        let path = self.place.path.iter().cloned();
        Self {
            place: PartOf {
                whole: self.place.whole,
                path: path.chain(std::iter::once(step)).collect(),
            },
            tells: self.tells && is_array,
        }
    }
}

/// What values give for type parameters.
pub(super) struct Givings {
    /// Whether a type (the first) is of a type parameter (the second).
    named: FxHashMap<(TypeId, TypeId), bool>,
    /// What is left of [`MAX_VISITS`], and of [`MAX_VISITS_OF_ALL`].
    left: usize,
    left_of_all: usize,
}

impl Default for Givings {
    fn default() -> Self {
        Self {
            named: FxHashMap::default(),
            left: 0,
            left_of_all: MAX_VISITS_OF_ALL,
        }
    }
}

impl Givings {
    /// The values that `value`, given at `root` of the type `ty`, is made of
    /// where that is of the type parameter `parameter`, which no literal makes
    /// and whose types tell more than `given`, what the parameter is there: of
    /// each that a literal may be thought to make (`is_literal`), and of an
    /// instance of a class whose copy lacks what the type given has.
    pub(super) fn held_by(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        (root, ty, value): (Root, TypeId, Node),
        (parameter, given, is_literal): (TypeId, TypeId, bool),
    ) -> Vec<HeldValue> {
        if !self.names(checker, ty, parameter) {
            return Vec::new();
        }
        self.left = MAX_VISITS.min(self.left_of_all);
        let mut values = Vec::new();
        let within = Within {
            place: PartOf {
                whole: root,
                path: Rc::default(),
            },
            tells: true,
        };
        self.values_of(checker, ast, (ty, value), parameter, within, &mut values);
        let mut found = Vec::new();
        let mut seen = FxHashSet::default();
        let members = union_members(checker, given);
        for (value, within) in values {
            let own = recorded_type(checker, value).unwrap_or_default();
            let own = if own.is_some() && checker.ty(own).flags.intersects(TypeFlags::NEVER) {
                type_before_tests(checker, ast, value).unwrap_or_default()
            } else {
                own
            };
            if own.is_nil() {
                continue;
            }
            for own in union_members(checker, own) {
                let is_instance = checker.is_class_instance(own);
                let is_told = if members.contains(&own) {
                    is_literal
                } else if is_instance {
                    members
                        .iter()
                        .any(|&member| lacks_a_member_of(checker, own, member))
                } else {
                    // (Of an interface's value, by the type that its name has.)
                    within.tells
                        && checker.ty(own).flags.intersects(TypeFlags::OBJECT)
                        && members
                            .iter()
                            .any(|&member| checker.is_type_assignable_to(member, own))
                };
                let own = if is_told {
                    own
                } else if is_literal && within.tells && !is_instance {
                    given
                } else {
                    continue;
                };
                if seen.insert((own, within.place.path.clone())) {
                    found.push(HeldValue {
                        value,
                        place: within.place.clone(),
                        own,
                        giving: if within.tells {
                            Giving::Held
                        } else {
                            Giving::Untold
                        },
                    });
                }
            }
        }
        found
    }

    /// Whether one more value may be looked into, and takes it.
    fn take_one(&mut self) -> bool {
        let (Some(left), Some(left_of_all)) =
            (self.left.checked_sub(1), self.left_of_all.checked_sub(1))
        else {
            return false;
        };
        (self.left, self.left_of_all) = (left, left_of_all);
        true
    }

    /// Adds to `found` the values of `parameter` that `value`, at a place of the
    /// type `ty`, is made of, which no literal makes.
    fn values_of(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        (ty, value): (TypeId, Node),
        parameter: TypeId,
        within: Within,
        found: &mut Vec<(Node, Within)>,
    ) {
        for part in union_members(checker, ty) {
            if !self.take_one() {
                return;
            }
            if is_all_of(checker, part, parameter) {
                if !is_made_by_literal(checker, ast, value) {
                    found.push((value, within.clone()));
                }
            } else if within.place.path.len() < MAX_PARTS_WITHIN
                && self.names(checker, part, parameter)
            {
                self.values_within(checker, ast, (part, value), parameter, &within, found);
            }
        }
    }

    /// [`Self::values_of`] of a place of the type `ty`, no union, that is of
    /// `parameter` in part.
    fn values_within(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        (ty, value): (TypeId, Node),
        parameter: TypeId,
        within: &Within,
        found: &mut Vec<(Node, Within)>,
    ) {
        let value = skip_parentheses(ast, value);
        if checker.is_array_or_tuple_type(ty) {
            if value.kind(ast) != SyntaxKind::ArrayLiteralExpression {
                return;
            }
            let is_array = checker.is_array_type(ty);
            let of_elements = checker.get_type_arguments(ty).to_vec();
            for (at, element) in value.elements(ast).iter().enumerate() {
                // (Past a spread no element is at the place that the text tells.)
                if element.kind(ast) == SyntaxKind::SpreadElement {
                    return;
                }
                if let Some(&ty) = of_elements.get(if is_array { 0 } else { at }) {
                    let within = within.part(Step::element(at), is_array);
                    self.values_of(checker, ast, (ty, element), parameter, within, found);
                }
            }
            return;
        }
        if value.kind(ast) == SyntaxKind::ObjectLiteralExpression {
            for property in value.properties(ast).iter() {
                self.values_of_property(checker, ast, (ty, property), parameter, within, found);
            }
            return;
        }
        let calls = checker.get_signatures_of_type(ty, SignatureKind::CALL);
        if let &[call] = &calls[..]
            && let Some(returned) = values_returned(ast, value)
        {
            let ty = checker.get_return_type_of_signature(call);
            for value in returned {
                let within = within.part(Step::Returned, false);
                self.values_of(checker, ast, (ty, value), parameter, within, found);
            }
        }
    }

    /// [`Self::values_of`] of the property `property` of an object literal at a
    /// place of the type `ty`.
    fn values_of_property(
        &mut self,
        checker: &mut Checker<'_>,
        ast: &Ast,
        (ty, property): (TypeId, Node),
        parameter: TypeId,
        within: &Within,
        found: &mut Vec<(Node, Within)>,
    ) {
        let value = match property.kind(ast) {
            SyntaxKind::PropertyAssignment => property.initializer(ast),
            SyntaxKind::ShorthandPropertyAssignment => property.name(ast),
            // (`{ get() { return new P(); } }`)
            SyntaxKind::MethodDeclaration => property,
            _ => return,
        };
        let name = property.name(ast);
        if name.kind(ast) == SyntaxKind::ComputedPropertyName {
            return;
        }
        let name = name.text_name(ast);
        let mut of_property = checker.get_type_of_property_of_type(ty, &name);
        if of_property.is_nil() {
            let string = checker.string_type;
            of_property = checker.get_index_type_of_type(ty, string);
        }
        if of_property.is_some() {
            let within = within.part(Step::Member(name), false);
            self.values_of(checker, ast, (of_property, value), parameter, within, found);
        }
    }

    /// Whether the type `ty` is of `parameter`, itself or in a part.
    pub(super) fn names(
        &mut self,
        checker: &mut Checker<'_>,
        ty: TypeId,
        parameter: TypeId,
    ) -> bool {
        if ty == parameter {
            return true;
        }
        if !checker.could_contain_type_variables(ty) {
            return false;
        }
        if let Some(&known) = self.named.get(&(ty, parameter)) {
            return known;
        }
        let unknown = checker.unknown_type;
        let mapper = checker.new_type_mapper(&[parameter], &[unknown]);
        checker.begin_query();
        let names = checker.instantiate_type(ty, mapper) != ty;
        self.named.insert((ty, parameter), names);
        names
    }
}

/// What the arguments of `call`, resolved to an instance of `declared`, give
/// where the parameters are of the type parameter `parameter`.
pub(super) fn given_in(
    checker: &mut Checker<'_>,
    ast: &Ast,
    call: Node,
    declared: SignatureId,
    parameter: TypeId,
) -> Giving {
    let mut found = None;
    for (position, argument) in (0_i32..).zip(call.arguments(ast).iter()) {
        if argument.kind(ast) == SyntaxKind::SpreadElement {
            // (Its elements are at no position that the text tells.)
            return Giving::Untold;
        }
        if position >= checker.get_parameter_count(declared)
            && !checker.signature_has_rest_parameter(declared)
        {
            break;
        }
        let ty = checker.get_type_at_position(declared, position);
        let mut values = Vec::new();
        for part in union_members(checker, ty) {
            if is_all_of(checker, part, parameter) {
                values.push(argument);
            } else if checker.is_array_type(part) {
                let element = checker.get_type_arguments(part).first().copied();
                if element.is_some_and(|element| is_all_of(checker, element, parameter)) {
                    let array = skip_parentheses(ast, argument);
                    if array.kind(ast) == SyntaxKind::ArrayLiteralExpression {
                        values.extend(array.elements(ast).iter());
                    } else {
                        values.push(array);
                    }
                }
            }
        }
        for value in values {
            if !is_made_by_literal(checker, ast, value) {
                return Giving::Held;
            }
            found = Some(Giving::Literal);
        }
    }
    found.unwrap_or(Giving::Untold)
}

/// Whether the instances of the class type `own` have a member of the type
/// `given`, for sure in it, as a method or an accessor.
fn lacks_a_member_of(checker: &mut Checker<'_>, own: TypeId, given: TypeId) -> bool {
    let properties = checker.get_properties_of_type(given);
    properties.iter().any(|&property| {
        let data = checker.sym(property);
        let (name, flags) = (data.name, data.flags);
        let member = checker.get_property_of_type(own, &name);
        !flags.intersects(SymbolFlags::OPTIONAL)
            && member.is_some()
            && !checker.is_spreadable_property(member)
    })
}

/// The expressions that the function `value` returns, where it is one written
/// there that gives its value at once, no promise and no generator.
fn values_returned(ast: &Ast, value: Node) -> Option<Vec<Node>> {
    if !matches!(
        value.kind(ast),
        SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression | SyntaxKind::MethodDeclaration
    ) || get_function_flags(ast, value) != FunctionFlags::NORMAL
    {
        return None;
    }
    let body = value.body(ast);
    if body.kind(ast) != SyntaxKind::Block {
        return Some(vec![body]);
    }
    let mut found = Vec::new();
    for_each_return_statement(ast, body, |statement| {
        let value = statement.expression(ast);
        if value.is_some() {
            found.push(value);
        }
        false
    });
    Some(found)
}

/// Whether a value of the type `ty` is one of the type parameter `parameter`:
/// it is a part of the type, or a mapped type of each member (`Readonly<T>`).
pub(super) fn is_all_of(checker: &mut Checker<'_>, ty: TypeId, parameter: TypeId) -> bool {
    let data = checker.ty(ty);
    if data.flags.intersects(TypeFlags::INTERSECTION) {
        return data.types().contains(&parameter);
    }
    ty == parameter
        || data.object_flags.intersects(ObjectFlags::MAPPED)
            && checker.get_homomorphic_type_variable(ty) == parameter
}
