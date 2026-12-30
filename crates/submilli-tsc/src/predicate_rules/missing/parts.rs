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

use std::rc::Rc;

use rustc_hash::FxHashMap;

use super::bounds::Held;
use super::function_around;
use super::lacks::{Given, Lacks};
use super::least::loop_of;
use super::origins::Origin;
use super::stored::{Place, Reading, Stored, Stores};
use super::through::Step;
use crate::ast::{Ast, for_each_return_statement, skip_parentheses};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{past_casts, past_marks};
use crate::predicate_rules::throws::Within;
use crate::predicate_rules::writers::given_at;
use crate::prelude::{
    ModifierFlags, Name, Node, SymbolFlags, SymbolId, SyntaxKind, TypeFlags, TypeId,
};

/// The patterns that one is followed through, each within the one before it.
const WITHIN: usize = 8;

/// The fields that one is followed through, each given what the next one holds: past them, it may
/// be missing.
const FIELDS: usize = 32;

/// What it costs to compare the class of a field with a type: each question of a member compares
/// each field of its name.
const COMPARING: usize = 4;

/// The part of an object that `declaration`, of a pattern, takes with no default: its name,
/// and its place in an array.
pub(super) fn part_taken(ast: &Ast, declaration: Node) -> Option<(Name, Option<usize>)> {
    part_named(ast, declaration).filter(|_| declaration.initializer(ast).is_nil())
}

/// [`part_taken`], of one with a default too.
pub(super) fn part_named(ast: &Ast, declaration: Node) -> Option<(Name, Option<usize>)> {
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
    /// What the part that `declaration`, of a pattern, takes of an object may be that is missing: not
    /// one that the object's type names, or the first of a text that is split, where none is
    /// stored there.
    pub(super) fn lacks_of_part(
        &mut self,
        declaration: Node,
        names: usize,
        within: &Within,
    ) -> Lacks {
        let ast = self.ast;
        // (What is left is a new list, or a new object.)
        if declaration.dot_dot_dot_token(ast).is_some() {
            return Lacks::NONE;
        }
        let Some((name, place)) = part_named(ast, declaration) else {
            return Lacks::EITHER;
        };
        let lacks = self.lacks_taken(declaration, (name, place), within)
            | self.lacks_through_part(declaration, within);
        let default = declaration.initializer(ast);
        // (What another pattern is around may be cast where it is made, as may what a caller gives.)
        let is_deep = declaration.parent(ast).parent(ast).kind(ast) == SyntaxKind::BindingElement;
        let is_asked = default.is_some() || is_deep && lacks.any();
        let is_null = is_asked && self.hides_null()
            || self.may_part_hold_null(declaration.parent(ast).parent(ast), name, within);
        let lacks = lacks | Lacks::NULL.when(is_null);
        if default.is_some() {
            // (A default is taken in the place of `undefined` alone.)
            let of_default = match names.checked_sub(1) {
                Some(names) => self.lacks_by(default, names, within),
                None => self.lacks_unknown(),
            };
            lacks.without(Lacks::UNDEFINED) | of_default
        } else {
            lacks
        }
    }

    /// Whether `null` may be stored where the member `name` of what `whole` takes apart is read:
    /// where something is stored there that may be missing, and any store of the guard, or of what
    /// it runs, is of a `null`. Whichever store a copy is of, as what a literal is given is told
    /// in part (I-2906).
    fn may_part_hold_null(&mut self, whole: Node, name: Name, within: &Within) -> bool {
        let stores = match self.taken_from(whole) {
            Some(from) => self.stores_for(from, within),
            None => self.stores_of(within),
        };
        let all = || stores.missing.iter().chain(stores.lacking.iter());
        if !all().any(|store| store.lacks.null) {
            return false;
        }
        let Some(of) = self.taken_apart(whole, (&stores, within), WITHIN) else {
            return true;
        };
        let reading = Reading {
            place: Place::named(self.ast, name),
            ..of
        };
        let reading = self.as_callers(&stores, reading);
        all().any(|store| {
            !matches!(store.stored, Stored::Nothing | Stored::HoleOf(_))
                && self.may_reach(store, &reading)
        })
    }

    /// [`Self::lacks_of_part`], by what is stored where it takes the part.
    fn lacks_taken(
        &mut self,
        declaration: Node,
        (name, place): (Name, Option<usize>),
        within: &Within,
    ) -> Lacks {
        let ast = self.ast;
        let whole = declaration.parent(ast).parent(ast);
        let default = declaration.initializer(ast);
        let mut lacks = Lacks::NONE;
        if let Some(place) = place {
            if let Some(lacks) = self.lacks_of_pair(whole, place, within) {
                return lacks;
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
            lacks = Lacks::UNDEFINED.when(!is_kept);
            let made = (whole.kind(ast) == SyntaxKind::VariableDeclaration)
                .then(|| whole.initializer(ast))
                .filter(|made| made.is_some());
            if let Some(made) = made
                && self.count_made(made).is_some_and(|count| count > place)
            {
                return lacks | self.lacks_of_elements(made, within);
            }
        }
        let from = self.taken_from(whole);
        // (What a list holds, or an object, is not told of by who has that: `for (const { r } of
        // xs.slice())`.)
        let taken_of = from.filter(|_| {
            whole.kind(ast) == SyntaxKind::VariableDeclaration && whole.initializer(ast).is_some()
        });
        let stores = match from {
            Some(from) => self.stores_for(from, within),
            None => self.stores_of(within),
        };
        let taken = self.taken_apart(whole, (&stores, within), WITHIN);
        let part = taken.and_then(|of| {
            let whole = of.ty?;
            let ty = self.member_type(whole, name).or_else(|| {
                // (A list may have fewer.)
                lacks = lacks | Lacks::UNDEFINED;
                let (_, of_all) = place.and_then(|_| self.elements_of(whole))?;
                Some(of_all)
            })?;
            Some((of, ty))
        });
        let Some((of, ty)) = part else {
            // (Of what is not told, anything that is stored may be read.)
            let is_null = stores
                .missing
                .iter()
                .chain(stores.lacking.iter())
                .any(|store| store.lacks.null);
            let is_deep = whole.kind(ast) == SyntaxKind::BindingElement;
            return Lacks::UNDEFINED
                | Lacks::NULL.when(is_null || is_deep)
                | Lacks::EITHER.when(self.is_past_call(whole, taken_of, within));
        };
        // (A test may have told more than the type of the whole says: `if (o.r) { const { r } = o; }`.)
        let named = if default.is_nil() && declaration.name(ast).kind(ast) == SyntaxKind::Identifier
        {
            self.checker.get_type_of_symbol(declaration.symbol(ast))
        } else {
            ty
        };
        let reading = Reading {
            place: if self.is_of_members(whole) {
                Place::Any
            } else {
                Place::named(ast, name)
            },
            ty: Some(named),
            of: of.ty,
            ..of
        };
        let narrowed = self.lacks_typed(ty).without(self.lacks_typed(named));
        let is_moved = narrowed.any() && place.is_some() && self.is_moved(&stores, reading);
        let is_stranger = from.is_some_and(|from| self.is_stranger(from));
        let lacks_of_field = if taken_of.is_some_and(|of| self.is_made_as_literal(of)) {
            Lacks::NONE
        } else {
            self.lacks_of_field_typed(of.ty, name)
        };
        // (An object that a pattern within one names may be another too.)
        lacks
            | narrowed.when(is_moved)
            | self.lacks_stored(&stores, reading, from)
            | self.lacks_got_by_name(name, Some(ty), within)
            | lacks_of_field
            | Lacks::UNDEFINED.when(is_stranger)
            | Lacks::EITHER.when(self.is_past_call(whole, taken_of, within))
            | Lacks::UNDEFINED.when(self.may_a_whole_be_another(whole, from, (&stores, within)))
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
            let named = part_named(ast, whole);
            whole = whole.parent(ast).parent(ast);
            let taken = self.taken_apart(whole, (stores, within), WITHIN);
            let Some(((name, _), of)) = named.zip(taken) else {
                return true;
            };
            let reading = Reading {
                place: Place::named(ast, name),
                ty: of.ty.and_then(|ty| self.member_type(ty, name)).or(of.ty),
                of: of.ty,
                ..of
            };
            if self.lacks_by_wider(stores, reading, from).any() {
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

    /// What the part at `place` of the pair that a turn of a loop gives `whole` may be that is
    /// missing: of an index and an element, or of a key and a value of a `Map`; none of
    /// another.
    fn lacks_of_pair(&mut self, whole: Node, place: usize, within: &Within) -> Option<Lacks> {
        let ast = self.ast;
        let statement =
            loop_of(ast, whole).filter(|one| one.kind(ast) == SyntaxKind::ForOfStatement)?;
        let over = statement.expression(ast);
        if let Some(of) = self.asked_for_keys(over, "entries")
            && of.parent(ast).kind(ast) == SyntaxKind::PropertyAccessExpression
        {
            return Some(match place {
                0 => Lacks::NONE,
                1 => self.lacks_of_elements(of, within),
                _ => Lacks::UNDEFINED,
            });
        }
        let ty = self.type_of(skip_parentheses(ast, over))?;
        let is_map = self.is_prelude_type(ty, &["Map", "ReadonlyMap"]);
        // (A `Map` is told apart from no other by what is stored in it.)
        is_map.then(|| Lacks::UNDEFINED.when(place > 1) | self.lacks_of_elements(over, within))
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
                    || super::place_of(ast, function, whole).is_none_or(|place| {
                        within
                            .iter()
                            .any(|&(one, given)| one == function && given.at(place).any())
                    });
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

    /// What the member `name` of the value of `of` may be that its type does not say.
    pub(super) fn lacks_of_member(&mut self, of: Node, name: Name, within: &Within) -> Lacks {
        let Some(ty) = self.type_of(of).and_then(|ty| self.member_type(ty, name)) else {
            return Lacks::UNDEFINED;
        };
        let stores = self.stores_for(of, within);
        let place = Place::named(self.ast, name);
        let reading = self.reading((place, Some(ty)), of, of, (&stores, within));
        self.lacks_stored(&stores, reading, Some(of))
            | self.lacks_got_by_name(name, Some(ty), within)
            | self.lacks_through(of, vec![Step::Member(name)], within)
            | self.lacks_of_field(of, name)
            | Lacks::EITHER.when(self.is_past_call(of, Some(of), within))
    }

    /// What the class of `of` gives its member `name` where it is declared, though its type there
    /// says not (`r: string[] = null!`).
    pub(super) fn lacks_of_field(&mut self, of: Node, name: Name) -> Lacks {
        let of = past_casts(self.ast, of);
        if self.is_made_as_literal(of) {
            return Lacks::NONE;
        }
        let ty = self.type_of(of);
        self.lacks_of_field_typed(ty, name)
    }

    /// Whether `of` is an object that a literal makes, which is of no class.
    fn is_made_as_literal(&mut self, of: Node) -> bool {
        let made = self.origin_of(of, None);
        matches!(made, Origin::Made(made) if made.kind(self.ast) == SyntaxKind::ObjectLiteralExpression)
    }

    fn lacks_of_field_typed(&mut self, of: Option<TypeId>, name: Name) -> Lacks {
        let ast = self.ast;
        let Some(of) = of else {
            return Lacks::NONE;
        };
        let fields = self.fields_marked();
        let Some(fields) = fields.get(&name) else {
            return Lacks::NONE;
        };
        let mut lacks = Lacks::NONE;
        for part in self.parts_of(of, TypeFlags::UNION) {
            let member = self.checker.get_property_of_type(part, &name);
            if member == SymbolId::NIL {
                continue;
            }
            let declared = self.checker.sym(member).value_declaration;
            for &field in fields {
                if lacks == Lacks::EITHER {
                    break;
                }
                // (An object of a class may be read by an interface, or by a class that it extends.)
                if field == declared || self.is_field_of(field, part) {
                    lacks = lacks | self.lacks_first_given(field, name);
                }
            }
        }
        lacks
    }

    /// Whether an object of the class that declares `field` may be read at the type `ty`.
    fn is_field_of(&mut self, field: Node, ty: TypeId) -> bool {
        let ast = self.ast;
        if !self.pay(COMPARING) {
            return true;
        }
        // (No other type has a member that is `private`.)
        if crate::ast::has_syntactic_modifier(ast, field, ModifierFlags::PRIVATE) {
            return false;
        }
        let class = field.parent(ast).symbol(ast);
        if class == SymbolId::NIL {
            return true;
        }
        let made = self.checker.get_declared_type_of_symbol(class);
        self.may_be_both(made, ty) && self.has_each_member_of(made, ty)
    }

    /// Whether the class `made` has each member that `ty` says is there, but where a literal is what
    /// `ty` is the type of: no object of the class is one.
    fn has_each_member_of(&mut self, made: TypeId, ty: TypeId) -> bool {
        let symbol = self.checker.ty(ty).symbol;
        let is_literal = symbol != SymbolId::NIL
            && self
                .checker
                .sym(symbol)
                .flags
                .intersects(SymbolFlags::OBJECT_LITERAL);
        let members = self.checker.get_properties_of_type(ty).to_vec();
        !is_literal
            && (!self.pay(members.len())
                || members.into_iter().all(|member| {
                    let (name, is_optional) = {
                        let member = self.checker.sym(member);
                        (member.name, member.flags.intersects(SymbolFlags::OPTIONAL))
                    };
                    is_optional || self.checker.get_property_of_type(made, &name) != SymbolId::NIL
                }))
    }

    /// The fields of the classes of the program that are given what a mark or a cast is written on,
    /// or what is read elsewhere, by their names.
    fn fields_marked(&mut self) -> Rc<FxHashMap<Name, Vec<Node>>> {
        if let Some(known) = &self.writers.fields_marked {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let mut found: FxHashMap<Name, Vec<Node>> = FxHashMap::default();
        let mut stack: Vec<Node> = self.files.roots().collect();
        while let Some(node) = stack.pop() {
            if node.kind(ast) == SyntaxKind::PropertyDeclaration
                && may_give_none(ast, node.initializer(ast))
            {
                let name = node.name(ast);
                if matches!(
                    name.kind(ast),
                    SyntaxKind::Identifier
                        | SyntaxKind::PrivateIdentifier
                        | SyntaxKind::StringLiteral
                ) {
                    let member = self.checker.sym(node.symbol(ast)).name;
                    found.entry(member).or_default().push(node);
                }
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        let found = Rc::new(found);
        self.writers.fields_marked = Some(Rc::clone(&found));
        found
    }

    /// What `field`, of a class, is given where it is declared that is missing, but where the
    /// constructor gives it another value, whatever it is given. Asked once, of the whole program:
    /// any function of it may have made the object.
    fn lacks_first_given(&mut self, field: Node, name: Name) -> Lacks {
        let ast = self.ast;
        if let Some(&known) = self.writers.fields.get(&field) {
            return known;
        }
        if is_given_when_made(ast, field.parent(ast), name) {
            self.writers.fields.insert(field, Lacks::NONE);
            return Lacks::NONE;
        }
        // (A field that is given what it holds itself, or through too many others, may be.)
        let open = self.writers.fields_open;
        if open >= FIELDS {
            return Lacks::EITHER;
        }
        self.writers.fields_open = open.saturating_add(1);
        self.writers.fields.insert(field, Lacks::EITHER);
        let lacks = self.of_program(|rules| {
            rules.lacks_of(
                field.initializer(ast),
                &Within::of(vec![(Node::NIL, Given::THERE)]),
            )
        });
        self.writers.fields_open = open;
        self.writers.fields.insert(field, lacks);
        lacks
    }
}

/// Whether `value`, that a field is given, is no literal, which is there.
fn may_give_none(ast: &Ast, value: Node) -> bool {
    value.is_some()
        && !matches!(
            value.kind(ast),
            SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::ArrowFunction
                | SyntaxKind::FalseKeyword
                | SyntaxKind::FunctionExpression
                | SyntaxKind::NewExpression
                | SyntaxKind::NumericLiteral
                | SyntaxKind::ObjectLiteralExpression
                | SyntaxKind::StringLiteral
                | SyntaxKind::TrueKeyword
        )
}

/// Whether the constructor of `class` gives its object's member `name` a value, by a statement of
/// its own that nothing returns before.
fn is_given_when_made(ast: &Ast, class: Node, name: Name) -> bool {
    let constructor = class
        .members(ast)
        .iter()
        .find(|member| member.kind(ast) == SyntaxKind::Constructor && member.body(ast).is_some());
    constructor.is_some_and(|constructor| {
        let mut statements = constructor.body(ast).statements(ast).iter();
        statements
            .by_ref()
            .take_while(|&statement| !for_each_return_statement(ast, statement, |_| true))
            .any(|statement| {
                if statement.kind(ast) != SyntaxKind::ExpressionStatement {
                    return false;
                }
                let write = statement.expression(ast);
                write.kind(ast) == SyntaxKind::BinaryExpression
                    && write.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                    && {
                        let target = write.left(ast);
                        target.kind(ast) == SyntaxKind::PropertyAccessExpression
                            && target.expression(ast).kind(ast) == SyntaxKind::ThisKeyword
                            && target.name(ast).text_name(ast) == name
                    }
            })
    })
}
