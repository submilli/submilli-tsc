//! What a guard stores by a type that asks for less than the one that reads it (PRF-249,
//! D-1636): a value that may be missing by its own type (`p.r = undefined` of a
//! `p: { r?: string[] }`), nothing where one was (`delete p.r`), an array with a hole
//! (`xs[9] = e`), or an object without a member in the place of one that has it (`p.w = {}`
//! of a `p: { w: { r?: string[] } }`). The type that reads it says that it is there: no
//! more is known of which object each is than that one may have both types.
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

use rustc_hash::FxHashSet;

use super::bounds::is_place;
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
    pub(super) fn lacking_of(&mut self, stores: &[Store]) -> Rc<[Store]> {
        let mut lacking = Vec::new();
        for store in stores {
            if matches!(store.place, Place::Parameter(..)) {
                continue;
            }
            let may_lack = matches!(store.stored, Stored::Nothing)
                || self
                    .type_stored(store.stored)
                    .is_some_and(|ty| self.may_lack(ty));
            if may_lack {
                lacking.push(*store);
            }
        }
        lacking.into()
    }

    /// Those of `stores` that may leave an array with a hole.
    pub(super) fn holes_of(&mut self, stores: &[Store]) -> Rc<[Store]> {
        let mut holes = Vec::new();
        for store in stores {
            if self.may_leave_a_hole(store) {
                holes.push(Store {
                    place: Place::Element,
                    index: None,
                    ..*store
                });
            }
        }
        holes.into()
    }

    /// Whether a value of the type `ty` may be `undefined` or `null`.
    pub(super) fn may_lack(&mut self, ty: TypeId) -> bool {
        let lacking = TypeFlags::NULLABLE
            .union(TypeFlags::VOID)
            .union(TypeFlags::ANY_OR_UNKNOWN)
            .union(TypeFlags::INSTANTIABLE);
        self.parts_of(ty, TypeFlags::UNION)
            .into_iter()
            .any(|part| self.checker.ty(part).flags.intersects(lacking))
    }

    /// Whether `store` may leave an array with a hole: by an index that is not told to be no
    /// more than its length, or by its length.
    fn may_leave_a_hole(&mut self, store: &Store) -> bool {
        let ast = self.ast;
        let Some(target) = store.target else {
            return false;
        };
        let of = target.expression(ast);
        if matches!(store.stored, Stored::Nothing) || !self.is_array_value(of) {
            return false;
        }
        if target.kind(ast) == SyntaxKind::PropertyAccessExpression {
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
                    self.is_no_longer(target, value)
                }
                _ => false,
            };
            return target.name(ast).text(ast) == "length" && !is_kept;
        }
        !self.is_next_to_an_element(target)
    }

    /// Whether what one of `stores` leaves missing by a wider type may be what `reading` reads
    /// of `of`.
    pub(super) fn may_be_lacking(
        &mut self,
        stores: &Stores,
        reading: Reading,
        of: Option<Node>,
    ) -> bool {
        // (One that its own type says may be missing is tested as such.)
        if reading.ty.is_some_and(|ty| self.may_lack(ty)) {
            return false;
        }
        let reading = self.as_callers(stores, reading);
        stores
            .lacking
            .iter()
            .chain(stores.holes.iter())
            .any(|store| {
                self.may_reach(store, &reading) && {
                    let into = store
                        .into
                        .and_then(|into| self.type_of(past_casts(self.ast, into)));
                    into.zip(reading.of)
                        .is_none_or(|(into, of)| self.is_of(of, into) || self.is_of(into, of))
                }
            })
            || self.may_be_another(stores, &reading, of)
    }

    /// Whether an object on the way from `of` to what `reading` reads may be one that is
    /// stored there by a type that asks for less.
    fn may_be_another(&mut self, stores: &Stores, reading: &Reading, of: Option<Node>) -> bool {
        if stores.held_as.is_empty() {
            return false;
        }
        let ast = self.ast;
        let mut read = vec![reading.of];
        let mut at = of;
        while let Some(node) = at {
            read.push(self.type_of(node));
            let inner = past_casts(ast, node);
            read.push(self.type_of(inner));
            at = is_access_expression(ast, inner).then(|| inner.expression(ast));
        }
        read.dedup();
        read.into_iter()
            .flatten()
            .any(|read| self.is_put_at(stores, read))
    }

    /// Whether what `stores` store may be where a value of the type `read` is read, and is none:
    /// asked once of each type.
    fn is_put_at(&mut self, stores: &Stores, read: TypeId) -> bool {
        let asked = (stores.key, read);
        if let Some(&known) = self.writers.another.get(&asked) {
            return known;
        }
        let is_put = stores.held_as.iter().any(|&(stored, held)| {
            held.is_none_or(|held| self.is_of(read, held))
                && stored.is_none_or(|stored| !self.is_of(stored, read))
        });
        self.writers.another.insert(asked, is_put);
        is_put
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
        if matches!(store.place, Place::Parameter(..)) || matches!(store.stored, Stored::Nothing) {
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
            if stored == held {
                continue;
            }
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

    /// Whether a getter of the program that the read `node` may run may give what is missing,
    /// through at most `names` names: one whose type may be what is read.
    pub(super) fn may_getter_give_missing(
        &mut self,
        node: Node,
        names: usize,
        within: &Within,
    ) -> bool {
        let implicit = self.implicit();
        if implicit.getters.is_empty() {
            return false;
        }
        let ty = self.type_of(node);
        let getters = self.getters_run_by(node, &implicit);
        self.may_one_give_missing(getters, ty, names, within)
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
            || stores.calls.iter().any(|(called, arguments)| {
                *called == function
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

    /// Whether the guard is called again, by what it runs, with what may be missing for
    /// `declaration`, a parameter of it: one whose type says that it is there.
    pub(super) fn is_given_missing_by_itself(
        &mut self,
        declaration: Node,
        within: &Within,
    ) -> bool {
        let function = declaration.parent(self.ast);
        let Some(place) = place_in_guard(self.ast, declaration, within) else {
            return false;
        };
        let ty = self
            .checker
            .get_type_of_symbol(declaration.symbol(self.ast));
        !self.may_lack(ty)
            && self.stores_of(within).missing.iter().any(|store| {
                store.place.is_parameter(function, place)
                    || store.place.is_parameter(Node::NIL, place)
                        && self.may_have_type(store.stored, Some(ty))
            })
    }

    /// Whether a getter named `name` may give what is missing, of the type `ty`.
    pub(super) fn may_getter_named_give_missing(
        &mut self,
        name: Name,
        ty: Option<TypeId>,
        within: &Within,
    ) -> bool {
        let implicit = self.implicit();
        let getters = implicit.getters_of(Some(name));
        !is_place(self.ast, name) && self.may_one_give_missing(getters, ty, super::NAMES, within)
    }

    fn may_one_give_missing(
        &mut self,
        getters: Vec<Node>,
        ty: Option<TypeId>,
        names: usize,
        within: &Within,
    ) -> bool {
        getters.into_iter().any(|getter| {
            let given = self.checker.get_type_of_symbol(getter.symbol(self.ast));
            ty.is_none_or(|ty| self.is_of(given, ty) || self.is_of(ty, given))
                && !self.may_lack(given)
                && names
                    .checked_sub(1)
                    .is_none_or(|names| self.may_function_give_missing(getter, true, names, within))
        })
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
            && !self.is_within_bounds(of)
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
