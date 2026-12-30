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
use super::least::loop_of;
use super::origins::Origin;
use super::stored::{Place, Reading, Stored, Stores};
use super::{NAMES, function_around, wider::is_written_on};
use crate::ast::{Ast, skip_parentheses};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{past_casts, past_marks};
use crate::predicate_rules::throws::Within;
use crate::predicate_rules::writers::given_at;
use crate::prelude::{Name, Node, SymbolId, SyntaxKind, TypeFlags, TypeId};

/// The patterns that one is followed through, each within the one before it.
const WITHIN: usize = 8;

/// The part of an object that `declaration`, of a pattern, takes with no default: its name,
/// and its place in an array.
pub(super) fn part_taken(ast: &Ast, declaration: Node) -> Option<(Name, Option<usize>)> {
    part_named(ast, declaration).filter(|_| declaration.initializer(ast).is_nil())
}

/// [`part_taken`], of one with a default too.
fn part_named(ast: &Ast, declaration: Node) -> Option<(Name, Option<usize>)> {
    let pattern = declaration.parent(ast);
    if declaration.dot_dot_dot_token(ast).is_some() {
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
        let Some((name, place)) = part_named(ast, declaration) else {
            return true;
        };
        let default = declaration.initializer(ast);
        if default.is_some() {
            return self.may_be_missing(default, within)
                || self.may_part_be_null(whole, name, within);
        }
        if let Some(place) = place {
            if let Some(may) = self.may_a_pair_lack(whole, place, within) {
                return may;
            }
            // (A tuple may be shortened by another name, of a wider type.)
            let function = function_around(ast, whole);
            let is_kept = function.is_some()
                && self
                    .shorteners_of(function, Held::Name)
                    .is_some_and(|calls| calls.is_empty())
                && self
                    .hidden_of(function, Held::Name)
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
        let from = self.taken_from(whole);
        let stores = match from {
            Some(from) => self.stores_for(from, within),
            None => self.stores_of(within),
        };
        let Some(of) = self.taken_apart(whole, (&stores, within), WITHIN) else {
            return true;
        };
        let Some(ty) = of.ty.and_then(|ty| self.member_type(ty, name)) else {
            return true;
        };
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
        // (What such a function does to an object is not told of by a pattern.)
        let lacking = TypeFlags::NULLABLE.union(TypeFlags::VOID);
        if self.is_part_cast(declaration, lacking)
            || reading.held.is_none() && self.is_past_call(whole, within)
        {
            return true;
        }
        // (An object that a pattern within one names may be another too.)
        self.may_be_stored(&stores, reading)
            || self.may_be_lacking(&stores, reading, from)
            || from.is_some_and(|from| self.is_stranger(from))
            || self.may_getter_named_give_missing(name, Some(ty), within)
            || self.may_a_whole_be_another(whole, from, (&stores, within))
    }

    /// Whether a cast of what the pattern around `declaration` takes apart, or of what a `const`
    /// that it names is given, says that the part is there where the type of what is cast says
    /// that it may be one of `lacking`.
    fn is_part_cast(&mut self, declaration: Node, lacking: TypeFlags) -> bool {
        let ast = self.ast;
        // The parts that lead to it, from the last.
        let mut parts = Vec::new();
        let mut whole = declaration;
        while whole.kind(ast) == SyntaxKind::BindingElement {
            let Some((name, place)) = part_named(ast, whole).filter(|_| parts.len() <= WITHIN)
            else {
                return true;
            };
            parts.push((name, place));
            whole = whole.parent(ast).parent(ast);
        }
        let Some(mut at) = self.taken_from(whole) else {
            return false;
        };
        let is_element = whole.initializer(ast).is_nil();
        for _ in 0..NAMES {
            while is_written_on(ast, at) {
                let is_cast = matches!(
                    at.kind(ast),
                    SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
                );
                at = at.expression(ast);
                if is_cast && self.may_a_part_lack((at, is_element), &parts, lacking) {
                    return true;
                }
            }
            let value = self
                .symbol_named(at)
                .and_then(|symbol| self.value_of_const(symbol));
            match value {
                Some(value) => at = value,
                None => return false,
            }
        }
        // (By more names than are followed.)
        true
    }

    /// Whether the type of `of`, or (`is_element`) of its elements, says that the part that
    /// `parts` lead to, from the last, may be one of `lacking`. (One that says nothing of it is
    /// no such.)
    fn may_a_part_lack(
        &mut self,
        (of, is_element): (Node, bool),
        parts: &[(Name, Option<usize>)],
        lacking: TypeFlags,
    ) -> bool {
        let mut at = self.type_of(of);
        if is_element {
            at = at
                .and_then(|ty| self.elements_of(ty))
                .map(|(_, of_all)| of_all);
        }
        for &(name, place) in parts.iter().rev() {
            let Some(ty) = at else {
                return false;
            };
            // (Nothing is taken apart of `null`: that throws.)
            let there: Vec<TypeId> = self
                .parts_of(ty, TypeFlags::UNION)
                .into_iter()
                .filter(|&part| !self.checker.ty(part).flags.intersects(TypeFlags::NULLABLE))
                .collect();
            let ty = self.checker.get_union_type(&there);
            let untold = TypeFlags::ANY_OR_UNKNOWN | TypeFlags::INSTANTIABLE;
            if self.checker.ty(ty).flags.intersects(untold) {
                return false;
            }
            let next = match place.and_then(|_| self.elements_of(ty)) {
                Some((_, of_all)) => Some(of_all),
                None => self.member_type(ty, name),
            };
            let Some(next) = next else {
                return lacking.intersects(TypeFlags::UNDEFINED);
            };
            at = Some(next);
        }
        at.is_some_and(|ty| {
            self.parts_of(ty, TypeFlags::UNION)
                .into_iter()
                .any(|part| self.checker.ty(part).flags.intersects(lacking))
        })
    }

    /// Whether `declaration`, of a pattern, has a default that is there: what it names is not
    /// `undefined`, though it may be `null`.
    pub(super) fn is_default_there(&mut self, declaration: Node, within: &Within) -> bool {
        let default = declaration.initializer(self.ast);
        declaration.kind(self.ast) == SyntaxKind::BindingElement
            && default.is_some()
            && !self.may_be_missing(default, within)
    }

    /// Whether what `declaration` names, where it is of a pattern, may be `null`.
    pub(super) fn may_part_named_be_null(&mut self, declaration: Node, within: &Within) -> bool {
        let ast = self.ast;
        declaration.kind(ast) == SyntaxKind::BindingElement
            && (self.is_part_cast(declaration, TypeFlags::NULL)
                || part_named(ast, declaration).is_some_and(|(name, _)| {
                    let whole = declaration.parent(ast).parent(ast);
                    // (What another pattern is around may be cast where it is made.)
                    if declaration.initializer(ast).is_some()
                        || whole.kind(ast) == SyntaxKind::BindingElement
                    {
                        self.may_part_be_null(whole, name, within)
                    } else {
                        // (A pair of a `Map` is told apart by no name.)
                        self.may_null_be_stored(whole, name, within)
                            .unwrap_or_else(|| self.is_null_stored(within))
                    }
                }))
    }

    /// Whether the member `name` of what `whole` takes apart may have been given `null`, for
    /// which a default is not taken: where a mark or a cast of the program may hide one, or
    /// one may be stored there.
    fn may_part_be_null(&mut self, whole: Node, name: Name, within: &Within) -> bool {
        self.hides_null() || self.may_null_be_stored(whole, name, within).unwrap_or(true)
    }

    /// Whether anything that the guard, or what it runs, stores may be `null`.
    fn is_null_stored(&mut self, within: &Within) -> bool {
        let stores = self.stores_of(within);
        let mut all = stores.missing.iter().chain(stores.lacking.iter());
        all.any(|store| self.may_store_null(store.stored))
    }

    /// Whether `null` may be stored where the member `name` of what `whole` takes apart is read:
    /// past a call of what may store one in an object of the caller's, or where something is
    /// stored there that may be missing, and a store's type, or what a mark of it hides, allows
    /// `null`. None where what it takes apart is not told.
    fn may_null_be_stored(&mut self, whole: Node, name: Name, within: &Within) -> Option<bool> {
        let stores = match self.taken_from(whole) {
            Some(from) => self.stores_for(from, within),
            None => self.stores_of(within),
        };
        let of = self.taken_apart(whole, (&stores, within), WITHIN)?;
        if of.held.is_none() && self.is_past_call(whole, within) {
            return Some(true);
        }
        let reading = Reading {
            place: Place::named(self.ast, name),
            ..of
        };
        let reading = self.as_callers(&stores, reading);
        let all = || stores.missing.iter().chain(stores.lacking.iter());
        let is_stored = all().any(|store| {
            !matches!(store.stored, Stored::Nothing | Stored::HoleOf(_))
                && self.may_reach(store, &reading)
        });
        // (Whichever store a copy is of.)
        Some(is_stored && all().any(|store| self.may_store_null(store.stored)))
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
    fn may_a_whole_be_another(
        &mut self,
        whole: Node,
        from: Option<Node>,
        (stores, within): (&Stores, &Within),
    ) -> bool {
        let ast = self.ast;
        let mut whole = whole;
        while whole.kind(ast) == SyntaxKind::BindingElement {
            whole = whole.parent(ast).parent(ast);
            let Some(of) = self.taken_apart(whole, (stores, within), WITHIN) else {
                return true;
            };
            if self.may_be_lacking(stores, of, from) {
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

    /// The type of what the pattern of `whole` takes apart.
    pub(super) fn type_taken(&mut self, whole: Node) -> Option<TypeId> {
        let ast = self.ast;
        // The parts that lead to it, from the last.
        let mut parts = Vec::new();
        let mut whole = whole;
        while whole.kind(ast) == SyntaxKind::BindingElement {
            parts.push(part_named(ast, whole)?);
            (parts.len() <= WITHIN).then_some(())?;
            whole = whole.parent(ast).parent(ast);
        }
        let mut ty = if whole.kind(ast) == SyntaxKind::Parameter {
            self.checker.get_type_of_symbol(whole.symbol(ast))
        } else if whole.initializer(ast).is_some() {
            self.type_of(whole.initializer(ast))?
        } else {
            let statement =
                loop_of(ast, whole).filter(|one| one.kind(ast) == SyntaxKind::ForOfStatement)?;
            let over = self.type_of(statement.expression(ast))?;
            self.elements_of(over)?.1
        };
        while let Some((name, place)) = parts.pop() {
            ty = match self.elements_of(ty).filter(|_| place.is_some()) {
                Some((_, of_all)) => of_all,
                None => self.member_type(ty, name)?,
            };
        }
        Some(ty)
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
                1 => self.may_an_element_be_missing(of, within),
                _ => true,
            };
            return Some(may);
        }
        let ty = self.type_of(skip_parentheses(ast, over))?;
        let is_map = self.is_prelude_type(ty, &["Map", "ReadonlyMap"]);
        // (A `Map` is told apart from no other by what is stored in it.)
        is_map.then(|| place > 1 || self.may_an_element_be_missing(over, within))
    }

    /// What the pattern of `whole`, a declaration, takes apart, as the object that is
    /// read: its type is `ty`.
    fn taken_apart(
        &mut self,
        whole: Node,
        (stores, within): (&Stores, &Within),
        left: usize,
    ) -> Option<Reading> {
        let ast = self.ast;
        let left = left.checked_sub(1)?;
        match whole.kind(ast) {
            SyntaxKind::VariableDeclaration if whole.initializer(ast).is_some() => {
                let of = past_casts(ast, whole.initializer(ast));
                let ty = self.type_of(of);
                Some(self.reading((Place::Any, ty), of, whole, (stores, within)))
            }
            SyntaxKind::VariableDeclaration => {
                let statement = loop_of(ast, whole)
                    .filter(|one| one.kind(ast) == SyntaxKind::ForOfStatement)?;
                let over = past_casts(ast, statement.expression(ast));
                let (_, ty) = self.type_of(over).and_then(|ty| self.elements_of(ty))?;
                let reading = self.reading((Place::Any, Some(ty)), over, whole, (stores, within));
                Some(Reading {
                    origin: Origin::Unknown,
                    held: None,
                    bound: self.bound_of_read(whole, Origin::Unknown, stores.around),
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
                let is_callers = within.first().is_some_and(|&(guard, _)| guard == function)
                    && !stores.is_again();
                Some(Reading {
                    place: Place::Any,
                    ty: Some(self.checker.get_type_of_symbol(whole.symbol(ast))),
                    origin: if is_callers {
                        Origin::Callers
                    } else {
                        Origin::Unknown
                    },
                    is_callers_unless_stored: is_callers,
                    of: None,
                    held: None,
                    index: None,
                    bound: is_callers.then(|| whole.end(ast)),
                })
            }
            SyntaxKind::BindingElement => {
                let (name, _) = part_taken(ast, whole)?;
                let of = self.taken_apart(whole.parent(ast).parent(ast), (stores, within), left)?;
                let ty = of.ty.and_then(|ty| self.member_type(ty, name))?;
                Some(Reading {
                    ty: Some(ty),
                    origin: Origin::Unknown,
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
        let stores = self.stores_for(of, within);
        let place = Place::named(self.ast, name);
        let reading = self.reading((place, Some(ty)), of, of, (&stores, within));
        self.may_be_stored(&stores, reading)
            || self.may_be_lacking(&stores, reading, Some(of))
            || self.may_getter_named_give_missing(name, Some(ty), within)
    }
}
