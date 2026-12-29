//! What a pattern takes apart (PRF-245, D-1566): whether the part that it gives a name
//! may be missing (`for (const { r } of ws)`, `const [a] = s.split(",")`, a
//! parameter's), and what one that is assigned stores in a member
//! (`({ r: o.r } = q)`, `[v[0], v[1]] = [v[1], v[0]]`).
//!
//! What it does not own: what a guard stores (`stored`), and what a name was given
//! (`missing`).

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

use super::bounds::Held;
use super::function_around;
use super::least::loop_of;
use super::stored::{Place, Reading, Stored};
use crate::ast::{Ast, skip_parentheses};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{past_casts, past_marks};
use crate::predicate_rules::throws::Within;
use crate::predicate_rules::writers::given_at;
use crate::prelude::{Name, Node, SymbolId, SyntaxKind, TypeFlags, TypeId};

/// The patterns that one is followed through, each within the one before it.
const WITHIN: usize = 8;

/// The part of an object that `declaration`, of a pattern, takes: its name, and its
/// place in an array.
pub(super) fn part_taken(ast: &Ast, declaration: Node) -> Option<(Name, Option<usize>)> {
    let pattern = declaration.parent(ast);
    if declaration.initializer(ast).is_some() || declaration.dot_dot_dot_token(ast).is_some() {
        return None;
    }
    if pattern.kind(ast) == SyntaxKind::ArrayBindingPattern {
        let mut parts = pattern.elements(ast).iter();
        let place = parts.position(|part| part == declaration)?;
        return Some((ast.names.intern(&place.to_string()), Some(place)));
    }
    let named = declaration.property_name(ast);
    let name = if named.is_nil() {
        declaration.name(ast)
    } else {
        named
    };
    (name.kind(ast) == SyntaxKind::Identifier).then(|| (name.text_name(ast), None))
}

/// The member of what `write` is given that its pattern gives to `target`.
fn member_given(ast: &Ast, write: Node, target: Node) -> Option<Name> {
    let pattern = past_marks(ast, write.left(ast));
    if pattern.kind(ast) != SyntaxKind::ObjectLiteralExpression {
        return None;
    }
    pattern
        .properties(ast)
        .iter()
        .find(|part| {
            part.kind(ast) == SyntaxKind::PropertyAssignment
                && past_marks(ast, part.initializer(ast)) == target
        })
        .map(|part| part.name(ast))
        .filter(|name| name.kind(ast) == SyntaxKind::Identifier)
        .map(|name| name.text_name(ast))
}

impl Rules<'_, '_, '_> {
    /// Whether the part that `declaration`, of a pattern, takes of an object may be
    /// missing: not one that the object's type names, or the first of a text that is
    /// split, where none is stored there.
    pub(super) fn may_a_part_be_missing(&mut self, declaration: Node, within: &Within) -> bool {
        let ast = self.ast;
        let whole = declaration.parent(ast).parent(ast);
        let Some((name, place)) = part_taken(ast, declaration) else {
            return true;
        };
        if let Some(place) = place {
            if let Some(may) = self.may_a_pair_lack(whole, place, within) {
                return may;
            }
            // (A tuple may be shortened by another name, of a wider type.)
            let function = function_around(ast, whole);
            let is_kept = function.is_some()
                && self
                    .shorteners_of(function, Held::Name)
                    .is_some_and(|calls| calls.is_empty());
            if !is_kept {
                return true;
            }
            let made = (whole.kind(ast) == SyntaxKind::VariableDeclaration)
                .then(|| whole.initializer(ast))
                .filter(|made| made.is_some());
            if let Some(made) = made
                && self.count_made(made).is_some_and(|count| count > place)
            {
                return self.may_an_element_be_missing(made, within);
            }
        }
        let Some(of) = self.taken_apart(whole, within, WITHIN) else {
            return true;
        };
        let Some(ty) = of.ty.and_then(|ty| self.member_type(ty, name)) else {
            return true;
        };
        let stores = self.stores_of(within);
        let reading = Reading {
            place: if self.is_of_members(whole) {
                Place::Any
            } else {
                Place::named(ast, name)
            },
            ty: Some(ty),
            of: of.ty,
            ..of
        };
        // (An object that a pattern within one names may be another too.)
        let from = self.taken_from(whole);
        self.may_be_stored(&stores, reading)
            || self.may_lack_unseen(reading, from, within)
            || self.may_a_whole_be_another(whole, from, within)
    }

    /// The expression that the pattern of `whole` takes apart, or that it is within, or
    /// goes over; none of a parameter's.
    fn taken_from(&self, whole: Node) -> Option<Node> {
        let ast = self.ast;
        let mut whole = whole;
        while whole.kind(ast) == SyntaxKind::BindingElement {
            whole = whole.parent(ast).parent(ast);
        }
        if whole.kind(ast) != SyntaxKind::VariableDeclaration {
            return None;
        }
        let value = whole.initializer(ast);
        if value.is_some() {
            Some(value)
        } else {
            loop_of(ast, whole).map(|statement| statement.expression(ast))
        }
    }

    /// Whether an object that a pattern around `whole` takes apart, from the value of `from`,
    /// may be one that is stored there by a type that asks for less.
    fn may_a_whole_be_another(&mut self, whole: Node, from: Option<Node>, within: &Within) -> bool {
        let ast = self.ast;
        let mut whole = whole;
        while whole.kind(ast) == SyntaxKind::BindingElement {
            whole = whole.parent(ast).parent(ast);
            let Some(of) = self.taken_apart(whole, within, WITHIN) else {
                return true;
            };
            if self.may_lack_unseen(of, from, within) {
                return true;
            }
        }
        false
    }

    /// Whether `whole` takes apart what lists the members of an object: `Object.entries(o)`.
    fn is_of_members(&mut self, whole: Node) -> bool {
        let ast = self.ast;
        let Some(of) = self.taken_from(whole).map(|of| past_casts(ast, of)) else {
            return false;
        };
        of.kind(ast) == SyntaxKind::CallExpression && {
            let callee = skip_parentheses(ast, of.expression(ast));
            callee.kind(ast) == SyntaxKind::PropertyAccessExpression
                && self.is_global(callee.expression(ast))
        }
    }

    /// Whether an element of `of`, that a pattern names, may be missing.
    fn may_an_element_lack(&mut self, of: Node, within: &Within) -> bool {
        let of = past_casts(self.ast, of);
        let ty = self.type_of(of).and_then(|ty| self.elements_of(ty));
        let reading = self.reading(Place::Element, ty.map(|(_, of_all)| of_all), of, within);
        self.may_an_element_be_missing(of, within)
            || self.may_lack_unseen(reading, Some(of), within)
    }

    /// The type of the member `name` of each value of the type `ty`.
    pub(super) fn member_type(&mut self, ty: TypeId, name: Name) -> Option<TypeId> {
        let mut types = Vec::new();
        for part in self.parts_of(ty, TypeFlags::UNION) {
            let member = self.checker.get_property_of_type(part, &name);
            if member == SymbolId::NIL {
                return None;
            }
            types.push(self.checker.get_type_of_symbol(member));
        }
        Some(self.checker.get_union_type(&types))
    }

    /// Whether the part at `place` of the pair that a turn of a loop gives `whole` may be
    /// missing: of an index and an element, or of a key and a value of a `Map`; none of
    /// another.
    fn may_a_pair_lack(&mut self, whole: Node, place: usize, within: &Within) -> Option<bool> {
        let ast = self.ast;
        let statement =
            loop_of(ast, whole).filter(|one| one.kind(ast) == SyntaxKind::ForOfStatement)?;
        let over = statement.expression(ast);
        if let Some(of) = self.asked_for_keys(over, "entries")
            && of.parent(ast).kind(ast) == SyntaxKind::PropertyAccessExpression
        {
            let may = match place {
                0 => false,
                1 => self.may_an_element_lack(of, within),
                _ => true,
            };
            return Some(may);
        }
        let ty = self.type_of(skip_parentheses(ast, over))?;
        let is_map = self.is_prelude_type(ty, &["Map", "ReadonlyMap"]);
        // (A `Map` is told apart from no other by what is stored in it.)
        is_map.then(|| place > 1 || self.may_an_element_lack(over, within))
    }

    /// What the pattern of `whole`, a declaration, takes apart, as the object that is
    /// read: its type is `ty`.
    fn taken_apart(&mut self, whole: Node, within: &Within, left: usize) -> Option<Reading> {
        let ast = self.ast;
        let left = left.checked_sub(1)?;
        match whole.kind(ast) {
            SyntaxKind::VariableDeclaration if whole.initializer(ast).is_some() => {
                let of = past_casts(ast, whole.initializer(ast));
                let ty = self.type_of(of);
                Some(self.reading(Place::Any, ty, of, within))
            }
            SyntaxKind::VariableDeclaration => {
                let statement = loop_of(ast, whole)
                    .filter(|one| one.kind(ast) == SyntaxKind::ForOfStatement)?;
                let over = past_casts(ast, statement.expression(ast));
                let (_, ty) = self.type_of(over).and_then(|ty| self.elements_of(ty))?;
                let reading = self.reading(Place::Any, Some(ty), over, within);
                Some(Reading {
                    is_callers: false,
                    held: None,
                    ..reading
                })
            }
            SyntaxKind::Parameter => {
                let function = whole.parent(ast);
                let is_lacking = whole.initializer(ast).is_some()
                    || whole.dot_dot_dot_token(ast).is_some()
                    || within.contains(&(function, false));
                if is_lacking {
                    return None;
                }
                let is_callers = within.first().is_some_and(|&(guard, _)| guard == function);
                Some(Reading {
                    place: Place::Any,
                    ty: Some(self.checker.get_type_of_symbol(whole.symbol(ast))),
                    is_callers,
                    is_callers_unless_stored: is_callers,
                    of: None,
                    held: None,
                })
            }
            SyntaxKind::BindingElement => {
                let (name, _) = part_taken(ast, whole)?;
                let of = self.taken_apart(whole.parent(ast).parent(ast), within, left)?;
                let ty = of.ty.and_then(|ty| self.member_type(ty, name))?;
                Some(Reading {
                    ty: Some(ty),
                    is_callers: false,
                    held: None,
                    ..of
                })
            }
            _ => None,
        }
    }

    /// What the assignment `write`, to a pattern, stores in its part `target`.
    pub(super) fn stored_by_pattern(&self, write: Node, target: Node) -> Stored {
        let ast = self.ast;
        if let Some(value) = given_at(ast, past_marks(ast, write.left(ast)), write, target) {
            return Stored::Value(value);
        }
        member_given(ast, write, target).map_or(Stored::Typed(target), |name| {
            Stored::Member(past_casts(ast, write.right(ast)), name)
        })
    }

    /// Whether the member `name` of the value of `of` may be missing.
    pub(super) fn may_a_member_be_missing(
        &mut self,
        of: Node,
        name: Name,
        within: &Within,
    ) -> bool {
        let Some(ty) = self.type_of(of).and_then(|ty| self.member_type(ty, name)) else {
            return true;
        };
        let stores = self.stores_of(within);
        let place = Place::named(self.ast, name);
        let reading = self.reading(place, Some(ty), of, within);
        self.may_be_stored(&stores, reading)
    }
}
