//! What a guard stores by a type that asks for less than the one that reads it, or for something
//! else (PRF-249, D-1636; PRF-278, D-1697): a value that may be missing by its own type (`p.r = undefined` of a
//! `p: { r?: string[] }`), nothing where one was (`delete p.r`), an array with a hole
//! (`xs[9] = e`), or an object without a member in the place of one that has it (`p.w = {}`
//! of a `p: { w: { r?: string[] } }`). The type that reads it says that it is there: no
//! more is known of which object each is than that one may have both types (`both`). A list is
//! one of any type that has a `length`, or a number for a key.
//!
//! And what a getter of the program gives, whose own type may say too much.
//!
//! What it does not own: what is stored that is missing though its type says not
//! (`stored`).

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

use super::bounds::is_place;
use super::generics::Invocation;
use super::lacks::{Given, Lacks};
use super::least::stepped;
use super::stored::{Place, Reading, Store, Stored, Stores};
use super::whole;
use crate::ast::{Ast, is_access_expression, skip_parentheses};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{past_casts, write_of};
use crate::predicate_rules::throws::Within;
use crate::prelude::{ContextFlags, Name, Node, SymbolId, SyntaxKind, TypeFlags, TypeId};

/// That a value of one type is stored where one of another may be; `None` is any.
pub(in crate::predicate_rules) type Put = (Option<TypeId>, Option<TypeId>);

type Puts = FxHashSet<Put>;

/// Whether `node` is a mark, a cast or a parenthesis.
pub(super) fn is_written_on(ast: &Ast, node: Node) -> bool {
    matches!(
        node.kind(ast),
        SyntaxKind::AsExpression
            | SyntaxKind::NonNullExpression
            | SyntaxKind::ParenthesizedExpression
            | SyntaxKind::SatisfiesExpression
            | SyntaxKind::TypeAssertionExpression
    )
}

/// The place of `declaration` among the parameters of the guard that `within` starts from.
fn place_in_guard(ast: &Ast, declaration: Node, within: &Within) -> Option<usize> {
    let &(guard, _) = within.first()?;
    (declaration.parent(ast) == guard).then_some(())?;
    guard
        .parameters(ast)
        .iter()
        .position(|parameter| parameter == declaration)
}

impl Rules<'_, '_, '_> {
    /// Those of `stores` that store what may be missing by its own type, or leave nothing where
    /// there was something.
    pub(super) fn lacking_of(&mut self, stores: &[Store], guard: Option<Node>) -> Rc<[Store]> {
        let within = Within::of(vec![(guard.unwrap_or(Node::NIL), Given::THERE)]);
        let mut lacking = Vec::new();
        for store in stores {
            if matches!(store.place, Place::Parameter(..)) {
                continue;
            }
            let lacks = match store.stored {
                Stored::Nothing => Lacks::UNDEFINED,
                Stored::Taken(map) => {
                    let list = skip_parentheses(self.ast, map.expression(self.ast));
                    let list = list.expression(self.ast);
                    Lacks::UNDEFINED.when(self.may_be_taken_from(list, map, &within))
                }
                stored => self.type_stored(stored).map_or(Lacks::NONE, |ty| {
                    self.lacks_typed(ty) | Lacks::EITHER.when(self.is_untold_type(ty))
                }),
            };
            if lacks.any() {
                lacking.push(Store { lacks, ..*store });
            }
        }
        lacking.into()
    }

    /// Those of `stores` that put an object at a place where another may be read.
    pub(super) fn puts_of(&mut self, stores: &[Store]) -> Rc<[Store]> {
        let mut puts = Vec::new();
        for store in stores {
            let is_one = store.into.is_some()
                && !matches!(store.place, Place::Parameter(..))
                && self
                    .type_stored(store.stored)
                    .is_some_and(|ty| self.may_be_object(ty));
            if is_one {
                puts.push(*store);
            }
        }
        puts.into()
    }

    /// Whether a value of the type `ty` may be an object.
    fn may_be_object(&self, ty: TypeId) -> bool {
        self.parts_of(ty, TypeFlags::UNION)
            .into_iter()
            .any(|part| !self.checker.ty(part).flags.intersects(TypeFlags::PRIMITIVE))
    }

    /// Those of `stores` that may leave an array with a hole.
    pub(super) fn holes_of(&mut self, stores: &[Store], calls: &[Invocation]) -> Rc<[Store]> {
        let mut holes = Vec::new();
        for store in stores {
            if self.may_leave_a_hole(store) {
                holes.push(Store {
                    place: Place::Element,
                    index: None,
                    lacks: Lacks::UNDEFINED,
                    ..*store
                });
            } else if self.may_be_into_a_list(store, calls) {
                // (Of which array, the call says.)
                holes.push(Store {
                    place: Place::Element,
                    into: None,
                    target: None,
                    held: None,
                    lacks: Lacks::UNDEFINED,
                    ..*store
                });
            }
        }
        holes.into()
    }

    /// Whether `store` may leave an array with a hole: by an index that is not told to be no
    /// more than its length, or by its length.
    fn may_leave_a_hole(&mut self, store: &Store) -> bool {
        let ast = self.ast;
        let Some(target) = store.target else {
            return self.may_copy_a_length(store);
        };
        let of = target.expression(ast);
        if matches!(store.stored, Stored::Nothing | Stored::Taken(_)) {
            return false;
        }
        // (By a type of its own, an array is any object with a length, or with a number for a key.)
        let is_array = self.is_array_value(of)
            || self.types_of_object(of).is_some_and(|types| {
                types
                    .into_iter()
                    .any(|ty| self.checker.is_array_or_tuple_type(ty))
            });
        if !is_array && self.type_of(of).is_none_or(|ty| self.is_untold_type(ty)) {
            return false;
        }
        let (name, is_known) = self.checker.get_accessed_property_name(target);
        let is_length = is_known && ast.names.text(&name) == "length";
        if is_length || target.kind(ast) == SyntaxKind::PropertyAccessExpression {
            // (`v.length -= 1`.)
            let write = write_of(ast, target);
            let written = write
                .filter(|write| write.kind(ast) == SyntaxKind::BinaryExpression)
                .map(|write| (write.operator_token(ast).kind(ast), write.right(ast)));
            let is_kept = match (written, &store.stored) {
                // (`v.length--`.)
                (None, _)
                    if write
                        .and_then(|write| stepped(ast, write))
                        .is_some_and(|(_, by, _)| by < 0) =>
                {
                    true
                }
                (Some((SyntaxKind::MinusEqualsToken, less)), _) => {
                    self.is_no_less_than_none(target, less)
                }
                (Some((SyntaxKind::EqualsToken, _)) | None, &Stored::Value(value)) => {
                    whole(ast, value) == Some(0) || self.is_no_longer(target, value)
                }
                _ => false,
            };
            return is_length && !is_kept;
        }
        let is_index = is_array
            || self
                .type_of(target.argument_expression(ast))
                .is_some_and(|key| {
                    let flags = self.checker.ty(key).flags;
                    flags.intersects(TypeFlags::NUMBER_LIKE)
                });
        is_index && !self.is_next_to_an_element(target)
    }

    /// Whether `store`, which no access writes, may give an array a length: `Object.assign(q, {
    /// length: 5 })`.
    fn may_copy_a_length(&mut self, store: &Store) -> bool {
        let ast = self.ast;
        let Place::Member(name) = store.place else {
            return false;
        };
        let Some(into) = store.into.filter(|_| ast.names.text(&name) == "length") else {
            return false;
        };
        !store.origin.is_made_by(store.into)
            && self
                .type_of(past_casts(ast, into))
                .is_some_and(|ty| !self.is_untold_type(ty))
    }

    /// What `stores` leave missing by a wider type where `reading` reads of `of`.
    pub(super) fn lacks_by_wider(
        &mut self,
        stores: &Stores,
        reading: Reading,
        (of, within): (Option<Node>, Option<&Within>),
    ) -> Lacks {
        let said = reading.ty.map_or(Lacks::NONE, |ty| self.lacks_typed(ty));
        if said == Lacks::EITHER || reading.ty.is_some_and(|ty| self.is_untold_type(ty)) {
            return Lacks::NONE;
        }
        let reading = self.as_callers(stores, reading);
        let mut lacks = Lacks::NONE;
        for store in stores.lacking.iter().chain(stores.holes.iter()) {
            if store.lacks.without(said).without(lacks).any()
                && self.may_reach(store, &reading)
                && self.is_into_what(store, &reading)
                && !self.is_into_another_literal(store, of, within)
            {
                lacks = lacks | store.lacks;
            }
        }
        // (What a pattern takes of what it is given is told in part, D-1696; and of what holds more than
        // its type says, any member may be the one.)
        let is_told = of
            .zip(within)
            .is_some_and(|(of, within)| self.is_hiding(of, within) != Some(true));
        let name = match reading.place {
            Place::Member(name) if is_told => Some(name),
            _ => None,
        };
        lacks | self.lacks_of_another(stores, (&reading, name), of)
    }

    /// Whether what `store` stores into may be what `reading` reads of, by the types of both.
    fn is_into_what(&mut self, store: &Store, reading: &Reading) -> bool {
        let Some((into, of)) = self.types_into(store).zip(reading.of) else {
            return true;
        };
        if into
            .iter()
            .any(|&into| self.is_of(of, into) || self.is_of(into, of))
        {
            return true;
        }
        // (What is made there is of its own type; and what a parameter's type is of, no more is
        // told.)
        let is_made = store.origin.is_made_by(store.into);
        let is_untold = self
            .type_stored(store.stored)
            .is_some_and(|ty| self.is_untold_type(ty));
        !is_made && !is_untold && into.into_iter().any(|into| self.may_be_one(into, of))
    }

    /// The types of the object that `store` is into: its own, and that of what each cast is
    /// written on that a `const` which holds it is given (`const p = o as unknown as P;`). None where
    /// one is not told.
    pub(super) fn types_into(&mut self, store: &Store) -> Option<Vec<TypeId>> {
        self.types_of_object(store.into?)
    }

    /// [`Self::types_into`], of the object that `of` is.
    fn types_of_object(&mut self, of: Node) -> Option<Vec<TypeId>> {
        let ast = self.ast;
        let mut of = past_casts(ast, of);
        let mut types = vec![self.type_of(of)?];
        for _ in 0..super::NAMES {
            let Some(symbol) = self.symbol_named(of) else {
                break;
            };
            let Some(value) = self.value_of_const(symbol) else {
                types.extend(self.casts_given().get(&symbol).into_iter().flatten());
                break;
            };
            of = past_casts(ast, value);
            let ty = self.type_of(of)?;
            if of != value && !self.is_untold_type(ty) && !types.contains(&ty) {
                types.push(ty);
            }
        }
        Some(types)
    }

    /// What the value that `reading` reads may be, where an object on the way there from `of` is one
    /// that is stored there by a type that asks for less.
    fn lacks_of_another(
        &mut self,
        stores: &Stores,
        (reading, name): (&Reading, Option<Name>),
        of: Option<Node>,
    ) -> Lacks {
        if stores.held_as.is_empty() {
            return Lacks::NONE;
        }
        let ast = self.ast;
        // Each type of an object on the way, with the member that is read of it, where it is told.
        let mut name = name;
        let mut read = vec![(reading.of, name)];
        let mut at = of;
        while let Some(node) = at {
            read.push((self.type_of(node), name));
            let inner = past_casts(ast, node);
            read.push((self.type_of(inner), name));
            at = is_access_expression(ast, inner).then(|| inner.expression(ast));
            name = match name.and(at).map(|_| self.place_read(inner)) {
                Some(Place::Member(name)) => Some(name),
                _ => None,
            };
        }
        read.dedup();
        read.into_iter()
            .filter_map(|(read, name)| Some((read?, name)))
            .map(|read| self.lacks_put_at(stores, read))
            .collect()
    }

    /// What the member `name`, or any where none is told, of what `stores` store where a value of the
    /// type `read` is read may be, which is none of that type: asked once of each type and name.
    fn lacks_put_at(&mut self, stores: &Stores, (read, name): (TypeId, Option<Name>)) -> Lacks {
        let asked = (stores.key, read, name);
        if let Some(&known) = self.writers.another.get(&asked) {
            return known;
        }
        let mut lacks = Lacks::NONE;
        for &(stored, held) in stores.held_as.iter() {
            let is_put = held.is_none_or(|held| self.is_of(read, held))
                && stored.is_none_or(|stored| !self.is_of(stored, read));
            if is_put {
                // (One that has the member is asked what that is, whatever else it has not.)
                let of_member = stored
                    .zip(name)
                    .and_then(|(stored, name)| self.member_type(stored, name));
                lacks = lacks
                    | match of_member {
                        Some(ty) if self.is_untold_type(ty) => Lacks::EITHER,
                        Some(ty) => self.lacks_typed(ty),
                        None => {
                            let each = stored.and_then(|stored| self.type_of_each(stored));
                            Lacks::UNDEFINED
                                | each.map_or(Lacks::NONE, |each| self.lacks_typed(each))
                        }
                    };
            }
            if lacks == Lacks::EITHER {
                break;
            }
        }
        self.writers.another.insert(asked, lacks);
        lacks
    }

    /// The types of what `stores` store, each with what may be at its place, where that is
    /// another.
    pub(super) fn held_as_of(&mut self, stores: &[Store]) -> Rc<[Put]> {
        let mut puts = Puts::default();
        for store in stores {
            self.add_put(store, &mut puts);
        }
        let mut puts: Vec<Put> = puts.into_iter().collect();
        puts.sort_unstable();
        puts.into()
    }

    /// Adds to `puts` the type of what `store` stores, and of what a mark or a cast of it is
    /// written on, each with what the place may hold.
    fn add_put(&mut self, store: &Store, puts: &mut Puts) {
        let ast = self.ast;
        if matches!(store.place, Place::Parameter(..))
            || matches!(store.stored, Stored::Nothing | Stored::Taken(_))
        {
            return;
        }
        let held = if let Some(target) = store.target {
            self.declared_at(target).or_else(|| self.type_of(target))
        } else if let Stored::Value(value) = store.stored
            && store.into.is_none_or(|into| {
                into == value.parent(ast) || into == value.parent(ast).parent(ast)
            })
        {
            // (What is made there is of its own type where nothing asks for another.)
            match self.checker.get_contextual_type(value, ContextFlags::NONE) {
                TypeId::NIL => return,
                // (A pattern asks for no type: `const [a, b] = [1, 2]`. Of an object there, what the
                // pattern takes is told in part.)
                asked
                    if self.checker.ty(asked).flags.intersects(TypeFlags::ANY)
                        && self.holds_nothing(value) =>
                {
                    return;
                }
                asked => Some(asked),
            }
        } else {
            store
                .into
                .and_then(|into| self.type_of(into))
                .and_then(|into| match store.place {
                    Place::Member(name) => self.member_type(into, name),
                    _ => self.held_in(into),
                })
        };
        let stored = self.type_stored(store.stored);
        self.add_put_within((stored, held), puts);
        let Stored::Value(mut value) = store.stored else {
            return;
        };
        while is_written_on(ast, value) {
            value = value.expression(ast);
            let stored = self.type_of(value);
            self.add_put_within((stored, held), puts);
        }
    }

    /// The types of what the casts of the program are written on that its calls give each parameter
    /// (`clear(o as unknown as P)`).
    fn casts_given(&mut self) -> Rc<FxHashMap<SymbolId, Vec<TypeId>>> {
        if let Some(known) = &self.writers.casts_given {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let mut found: FxHashMap<SymbolId, Vec<TypeId>> = FxHashMap::default();
        let mut stack: Vec<Node> = self.files.roots().collect();
        while let Some(node) = stack.pop() {
            if node.kind(ast) == SyntaxKind::CallExpression {
                self.find_casts_given(node, &mut found);
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        let found = Rc::new(found);
        self.writers.casts_given = Some(Rc::clone(&found));
        found
    }

    /// Adds to `found` the types of what the arguments of `call` are cast from.
    fn find_casts_given(&mut self, call: Node, found: &mut FxHashMap<SymbolId, Vec<TypeId>>) {
        let ast = self.ast;
        let arguments: Vec<Node> = call.arguments(ast).iter().collect();
        if !arguments.iter().any(|&one| past_casts(ast, one) != one) {
            return;
        }
        let callee = skip_parentheses(ast, call.expression(ast));
        for function in self.functions_called(callee).unwrap_or_default() {
            for (&argument, parameter) in arguments.iter().zip(function.parameters(ast).iter()) {
                let of = past_casts(ast, argument);
                let symbol = parameter.symbol(ast);
                if of == argument || symbol == SymbolId::NIL {
                    continue;
                }
                let ty = self.type_of(of).filter(|&ty| !self.is_untold_type(ty));
                let types = found.entry(symbol).or_default();
                types.extend(ty.filter(|ty| !types.contains(ty)));
            }
        }
    }

    /// What the array, or the `Set` or `Map`, that `ty` is holds.
    fn held_in(&mut self, ty: TypeId) -> Option<TypeId> {
        if let Some((_, of_all)) = self.elements_of(ty) {
            return Some(of_all);
        }
        if !self.is_prelude_type(ty, &["Map", "Set"]) {
            return None;
        }
        let held = self.checker.type_arguments_of(ty).to_vec();
        Some(self.checker.get_union_type(&held))
    }

    /// Adds to `puts` a value of the first type where one of the second may be, and each
    /// member of it.
    fn add_put_within(&mut self, put: Put, puts: &mut Puts) {
        let mut stack = vec![put];
        while let Some((stored, held)) = stack.pop() {
            // (What is not told is taken as what is asked for.)
            let (Some(stored), Some(held)) = (stored, held) else {
                continue;
            };
            // (One that is missing itself is asked of as such.)
            let Some(stored) = self.type_there(stored).filter(|_| stored != held) else {
                continue;
            };
            if !puts.insert((Some(stored), Some(held))) {
                continue;
            }
            if !self.pay(1) {
                // (It may be of anything.)
                puts.insert((None, None));
                return;
            }
            if let (Some((_, stored)), Some((_, held))) =
                (self.elements_of(stored), self.elements_of(held))
            {
                stack.push((Some(stored), Some(held)));
                continue;
            }
            for of in self.parts_of(held, TypeFlags::UNION) {
                if !self.checker.ty(of).flags.intersects(TypeFlags::OBJECT) {
                    continue;
                }
                for member in self.checker.get_properties_of_type(of).to_vec() {
                    let name = self.checker.sym(member).name;
                    if !self.is_prelude_symbol(member)
                        && let Some(stored) = self.member_type(stored, name)
                    {
                        let held = self.checker.get_type_of_symbol(member);
                        stack.push((Some(stored), Some(held)));
                    }
                }
            }
        }
    }

    /// What a getter of the program that the read `node` may run may give that is missing, through
    /// at most `names` names: one whose type may be what is read.
    pub(super) fn lacks_got(&mut self, node: Node, names: usize, within: &Within) -> Lacks {
        let implicit = self.implicit();
        if implicit.getters.is_empty() {
            return Lacks::NONE;
        }
        let ty = self.type_of(node);
        let getters = self.getters_run_by(node, &implicit);
        self.lacks_of_getters(getters, ty, names, within)
    }

    /// Whether the guard is called, by what it runs, with another value for the parameter
    /// `symbol`.
    pub(super) fn is_given_by_itself(&mut self, symbol: SymbolId, within: &Within) -> bool {
        let ast = self.ast;
        let declaration = self.checker.sym(symbol).value_declaration;
        let function = declaration.parent(ast);
        let Some(place) = place_in_guard(ast, declaration, within) else {
            return false;
        };
        let stores = self.stores_of(within);
        // (What nothing tells may be the guard.)
        stores.is_untold()
            || stores.calls.iter().any(|run| {
                let arguments = &run.arguments;
                run.function == function
                    && (arguments
                        .iter()
                        .any(|one| one.kind(ast) == SyntaxKind::SpreadElement)
                        || arguments.get(place).is_none_or(|&argument| {
                            let argument = skip_parentheses(ast, argument);
                            argument.kind(ast) != SyntaxKind::Identifier
                                || !self.is_name_of(argument, symbol)
                        }))
            })
    }

    /// What the guard is given, where what it runs calls it again, for `declaration`, a parameter of
    /// it, that is missing: one whose type says that it is there.
    pub(super) fn lacks_given_by_itself(&mut self, declaration: Node, within: &Within) -> Lacks {
        let function = declaration.parent(self.ast);
        let Some(place) = place_in_guard(self.ast, declaration, within) else {
            return Lacks::NONE;
        };
        let ty = self
            .checker
            .get_type_of_symbol(declaration.symbol(self.ast));
        if self.is_untold_type(ty) {
            return Lacks::NONE;
        }
        let mut lacks = Lacks::NONE;
        for store in self.stores_of(within).missing.iter() {
            if store.place.is_parameter(function, place)
                || store.place.is_parameter(Node::NIL, place)
                    && self.may_have_type(store.stored, Some(ty))
            {
                lacks = lacks | store.lacks;
            }
        }
        lacks.without(self.lacks_typed(ty))
    }

    /// What a getter named `name` may give that is missing, of the type `ty`.
    pub(super) fn lacks_got_by_name(
        &mut self,
        name: Name,
        ty: Option<TypeId>,
        within: &Within,
    ) -> Lacks {
        let implicit = self.implicit();
        if is_place(self.ast, name) {
            return Lacks::NONE;
        }
        let getters = implicit.getters_of(Some(name));
        self.lacks_of_getters(getters, ty, super::NAMES, within)
    }

    fn lacks_of_getters(
        &mut self,
        getters: Vec<Node>,
        ty: Option<TypeId>,
        names: usize,
        within: &Within,
    ) -> Lacks {
        let mut lacks = Lacks::NONE;
        for getter in getters {
            let given = self.checker.get_type_of_symbol(getter.symbol(self.ast));
            if ty.is_none_or(|ty| self.is_of(given, ty) || self.is_of(ty, given)) {
                lacks = lacks
                    | match names.checked_sub(1) {
                        Some(names) => {
                            self.lacks_of_function((getter, Given::THERE), None, names, within)
                        }
                        None => self.lacks_unknown(),
                    };
            }
        }
        lacks
    }

    /// Whether the value of `of` may be what every object has of its prototype, not what its
    /// type says: read of a record by a key that nothing tells to be one of its own
    /// (`m[k]`, of `"constructor"`), itself or by a `const`.
    pub(in crate::predicate_rules) fn is_stranger(&mut self, of: Node) -> bool {
        let ast = self.ast;
        let mut of = past_casts(ast, of);
        for _ in 0..super::NAMES {
            let Some(symbol) = self.symbol_named(of) else {
                break;
            };
            let Some(value) = self.value_of_const(symbol) else {
                return false;
            };
            of = past_casts(ast, value);
        }
        if of.kind(ast) != SyntaxKind::ElementAccessExpression {
            return false;
        }
        let key = skip_parentheses(ast, of.argument_expression(ast));
        let holder = of.expression(ast);
        !self.is_of_declared_member(of)
            && self.is_string_value(key)
            && !self.is_told_apart(key)
            && !self.is_array_value(holder)
            && !self.is_within_bounds(of, &Within::default())
    }

    /// Whether `key` is of a type that names each string that it may be.
    fn is_told_apart(&mut self, key: Node) -> bool {
        self.type_of(key).is_some_and(|ty| {
            self.parts_of(ty, TypeFlags::UNION).into_iter().all(|part| {
                let flags = self.checker.ty(part).flags;
                flags.intersects(TypeFlags::STRING_LITERAL)
            })
        })
    }
}
