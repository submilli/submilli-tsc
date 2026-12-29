//! Where a guard stores a value that may be missing (I-2488, PRF-245, D-1566): in a
//! member or an element of an object that it writes (`{ r: xs[5] }`, `[xs[5]]`,
//! `o.r = xs[5]`, `ys.push(xs[5])`), by its own code or that of a function that it
//! calls. What is read there may be missing then, though it is a member that a type
//! names or an element within its array.
//!
//! A store counts for each read of a member of that name, or of an element, of a type
//! that the value may have, whichever object it is of and whenever it is run. But one into
//! an object that is made there counts for none that the guard's caller made, and one
//! into an object that a name alone holds, for the reads by that name.
//!
//! What it does not own: whether a member or an element is there (`bounds`), and what a
//! name was given (`missing`). A list that another call copies (`Object.values(o)`) is
//! read as any other list.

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

use super::bounds::{Part, is_place, outermost_of, root_of};
use super::unseen::{Found, Unseen};
use super::{Passed, What, function_around};
use crate::ast::{
    Ast, for_each_return_statement, get_class_extends_heritage_element, get_containing_function,
    get_source_file_of_node, is_access_expression, is_assignment_expression, is_block,
    is_class_like, is_parameter_property_declaration, skip_parentheses,
};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{as_it_is_used, past_casts, uses_of};
use crate::predicate_rules::throws::Within;
use crate::predicate_rules::writers::members_assigned;
use crate::prelude::{Name, Node, SymbolId, SyntaxKind, TypeFlags, TypeId};

/// The times that the stores of a guard are asked again, each once more is known to
/// store what may be missing: past them, each may.
const ROUNDS: usize = 8;
/// The classes, each the base of the one before it, that a constructor is looked for in.
const NESTED: usize = 16;

/// The stores of a guard, and of what it runs.
#[derive(Clone, Default)]
pub(in crate::predicate_rules) struct Stores {
    /// Those that may store what is missing.
    missing: Rc<[Store]>,
    /// What is stored into an object that is not made there.
    assigned: Rc<[Stored]>,
    /// What is not followed of them.
    pub(super) unseen: Rc<Unseen>,
}

/// The places that store of the functions that are read, and those left to read.
#[derive(Default)]
struct Search {
    /// What is found that is not followed.
    unseen: Found,
    stores: Vec<Store>,
    functions: Vec<Node>,
    /// Whether a call copies the members of one object into another
    /// (`Object.assign`), so that what a new one holds may be any other's.
    copies: bool,
    /// Whether a call makes one of pairs, whose elements are its members then.
    of_entries: bool,
}

/// Where a value is stored.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    /// The member of this name.
    Member(Name),
    /// An element, whichever.
    Element,
    /// A member or an element.
    Any,
    /// A parameter of this function.
    Parameter(Node),
}

/// The value that is stored.
#[derive(Clone, Copy)]
pub(super) enum Stored {
    Value(Node),
    /// Each element of an array.
    ElementOf(Node),
    /// This member of an object.
    Member(Node, Name),
    /// It is not told, but by the type of this target.
    Typed(Node),
}

/// A place where a value is stored.
#[derive(Clone, Copy)]
pub(super) struct Store {
    pub(super) place: Place,
    pub(super) stored: Stored,
    /// Whether it is into an object that is made there.
    is_new: bool,
    /// The name that alone holds the object it is into.
    pub(super) held: Option<SymbolId>,
    /// That object.
    pub(super) into: Option<Node>,
    /// The access that writes it, if one does.
    pub(super) target: Option<Node>,
}

/// What is read: where, its type, and of what.
#[derive(Clone, Copy)]
pub(super) struct Reading {
    pub(super) place: Place,
    pub(super) ty: Option<TypeId>,
    /// Whether what it is read of is an object that the guard's caller made: surely, or
    /// where the guard stores into none but new ones.
    pub(super) is_callers: bool,
    pub(super) is_callers_unless_stored: bool,
    /// The type of that object.
    pub(super) of: Option<TypeId>,
    /// The name that alone holds it.
    pub(super) held: Option<SymbolId>,
}

impl Place {
    pub(super) fn may_be(self, other: Self) -> bool {
        match (self, other) {
            (Self::Parameter(_), _) | (_, Self::Parameter(_)) => false,
            (Self::Any, _) | (_, Self::Any) => true,
            _ => self == other,
        }
    }

    pub(super) fn named(ast: &Ast, name: Name) -> Self {
        if is_place(ast, name) {
            Self::Element
        } else {
            Self::Member(name)
        }
    }
}

/// Where the member `member` of an object literal stores its value.
fn place_of_member(ast: &Ast, member: Node) -> Place {
    let name = member.name(ast);
    match name.kind(ast) {
        SyntaxKind::Identifier | SyntaxKind::StringLiteral | SyntaxKind::NumericLiteral => {
            Place::named(ast, name.text_name(ast))
        }
        _ => Place::Any,
    }
}

/// The methods of an array that give none of its elements to another, but to the
/// parameter of a callback.
const KEEPS: &[&str] = &[
    "every", "fill", "forEach", "includes", "indexOf", "join", "pop", "push", "reverse", "shift",
    "some", "sort", "unshift",
];

/// Whether the use `used` of an object's name copies none of its members into another.
fn leaves_there(ast: &Ast, used: Node) -> bool {
    let read = used.parent(ast);
    if !is_access_expression(ast, read) {
        return read.kind(ast) == SyntaxKind::ForOfStatement;
    }
    let call = read.parent(ast);
    call.kind(ast) != SyntaxKind::CallExpression
        || call.expression(ast) != read
        || read.kind(ast) == SyntaxKind::PropertyAccessExpression
            && KEEPS.contains(&read.name(ast).text(ast))
}

/// What the argument `argument` stores: itself, or each element of what is spread.
fn stored_as(ast: &Ast, argument: Node) -> Stored {
    if argument.kind(ast) == SyntaxKind::SpreadElement {
        Stored::ElementOf(argument.expression(ast))
    } else {
        Stored::Value(argument)
    }
}

/// The values that `function` gives back.
fn given_back(ast: &Ast, function: Node) -> Vec<Node> {
    let body = function.body(ast);
    if body.is_nil() {
        return Vec::new();
    }
    if !is_block(ast, body) {
        return vec![body];
    }
    let mut values = Vec::new();
    for_each_return_statement(ast, body, |statement| {
        values.push(statement.expression(ast));
        false
    });
    values.retain(|value| value.is_some());
    values
}

impl Rules<'_, '_, '_> {
    /// Whether the member or the element that `node` reads, which is there, may have been
    /// given what is missing.
    pub(super) fn may_hold_missing(&mut self, node: Node, within: &Within) -> bool {
        let stores = self.stores_of(within);
        if stores.missing.is_empty() {
            return false;
        }
        let place = self.place_read(node);
        let of = past_casts(self.ast, node.expression(self.ast));
        let reading = self.reading(place, self.type_of(node), of, within);
        self.may_be_stored(&stores, reading)
    }

    /// Whether an element of the array `of` may be missing.
    pub(in crate::predicate_rules) fn may_an_element_be_missing(
        &mut self,
        of: Node,
        within: &Within,
    ) -> bool {
        let stores = self.stores_of(within);
        if stores.missing.is_empty() {
            return false;
        }
        let of = past_casts(self.ast, of);
        let ty = self
            .type_of(of)
            .and_then(|array| self.elements_of(array))
            .map(|(_, of_all)| of_all);
        let reading = self.reading(Place::Element, ty, of, within);
        self.may_be_stored(&stores, reading)
    }

    /// Whether a test, or what is given there, on each way to the read `node` tells that
    /// what it reads is there: of a member or an element of what a name holds, where
    /// nothing but a new object is given what may be missing.
    ///
    /// Asked once, through at most `names` values given: while it is, what asks it again
    /// (`m.a = m.a`) is not told by it.
    pub(super) fn is_read_told(&mut self, node: Node, names: usize, within: &Within) -> bool {
        let asked = (node, names, within.clone());
        if let Some(&known) = self.writers.told.get(&asked) {
            return known;
        }
        self.writers.told.insert(asked.clone(), false);
        let is_told = self.is_read_told_now(node, names, within);
        self.writers.told.insert(asked, is_told);
        is_told
    }

    fn is_read_told_now(&mut self, node: Node, names: usize, within: &Within) -> bool {
        let ast = self.ast;
        let of = past_casts(ast, node.expression(ast));
        let function = function_around(ast, node);
        if is_access_expression(ast, of) || function.is_nil() {
            return false;
        }
        let (place, held) = (self.place_read(node), self.held_alone_by(of));
        if self
            .stores_of(within)
            .missing
            .iter()
            .any(|store| !store.is_new && store.held == held && store.place.may_be(place))
        {
            return false;
        }
        let Some(part) = self.part_read(node) else {
            return false;
        };
        if let Part::By(key) = part
            && self.checker.is_symbol_assigned(key)
        {
            return false;
        }
        // (What takes an element from an array puts another in its place.)
        let is_named = matches!(part, Part::Member(_));
        let row = if is_named {
            self.row_unasked(node, of, function)
        } else {
            self.row_of(node, of, function)
                .filter(|row| row.shorteners.is_empty())
        };
        let Some(row) = row else {
            return false;
        };
        let is_kept = is_named || self.is_kept_around(&row);
        self.is_told_before(node, is_kept, &mut |rules, passed| match passed {
            Passed::Test(test, outcome) => rules
                .tells_there(test, outcome, What::Read(&row, part))
                .then_some(true),
            Passed::Given(target) if rules.is_what(target, What::Read(&row, part)) => {
                let write = target.parent(ast);
                let is_plain = write.kind(ast) == SyntaxKind::BinaryExpression
                    && write.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                    && write.left(ast) == target;
                let is_there = is_plain
                    && names.checked_sub(1).is_some_and(|names| {
                        !rules.may_be_missing_by(write.right(ast), names, within)
                    });
                Some(is_there)
            }
            Passed::Given(target) => row
                .root
                .is_some_and(|root| rules.is_given_to(target, root))
                .then_some(false),
            Passed::Called(_) | Passed::Grown(_) => None,
        })
    }

    /// Where the access `node` reads.
    pub(super) fn place_read(&mut self, node: Node) -> Place {
        let ast = self.ast;
        let (name, is_known) = self.checker.get_accessed_property_name(node);
        if is_known {
            return Place::named(ast, name);
        }
        let is_index = node.kind(ast) == SyntaxKind::ElementAccessExpression
            && self
                .type_of(node.argument_expression(ast))
                .is_some_and(|key| {
                    let flags = self.checker.ty(key).flags;
                    flags.intersects(TypeFlags::NUMBER_LIKE)
                });
        if is_index { Place::Element } else { Place::Any }
    }

    /// The read at `place` of `of`, of a value of the type `ty`.
    pub(super) fn reading(
        &mut self,
        place: Place,
        ty: Option<TypeId>,
        of: Node,
        within: &Within,
    ) -> Reading {
        let root = root_of(self.ast, of);
        let is_of_caller = self.is_given_by_caller(root, within) && {
            let symbol = self.checker.get_resolved_symbol(root);
            !self.checker.is_symbol_assigned(symbol)
        };
        Reading {
            place,
            ty,
            is_callers: is_of_caller && root == of,
            is_callers_unless_stored: is_of_caller,
            of: self.type_of(of),
            held: self.held_alone_by(of),
        }
    }

    /// Whether one of `stores` may be what `reading` reads.
    pub(super) fn may_be_stored(&mut self, stores: &Stores, reading: Reading) -> bool {
        let is_callers = reading.is_callers
            || reading.is_callers_unless_stored
                && !stores
                    .assigned
                    .iter()
                    .any(|&stored| self.may_put(stored, reading.of));
        stores.missing.iter().any(|store| {
            store.place.may_be(reading.place)
                && store.held == reading.held
                && !(store.is_new && is_callers)
                && self.may_have_type(store.stored, reading.ty)
        })
    }

    /// Whether `stored`, given to an object of the guard's caller, may put one of the
    /// type `ty` there, itself or within it.
    fn may_put(&mut self, stored: Stored, ty: Option<TypeId>) -> bool {
        let holds_none = self.type_stored(stored).is_some_and(|value| {
            let parts = self.parts_of(value, TypeFlags::UNION);
            parts.into_iter().all(|part| {
                let part = self.elements_of(part).map_or(part, |(_, of_all)| of_all);
                let parts = self.parts_of(part, TypeFlags::UNION);
                parts
                    .into_iter()
                    .all(|part| self.checker.ty(part).flags.intersects(TypeFlags::PRIMITIVE))
            })
        });
        !holds_none || self.may_have_type(stored, ty)
    }

    /// The `const` that `node` names, where nothing else holds the object that it is
    /// given: a literal that copies no other's members, and of which only a member or an
    /// element is read or written, or what [`KEEPS`] is called.
    fn held_alone_by(&mut self, node: Node) -> Option<SymbolId> {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.checker.get_resolved_symbol(node);
        self.kept_by(symbol)
    }

    /// [`Self::held_alone_by`], of the object literal `literal`.
    fn held_alone_as(&mut self, literal: Node) -> Option<SymbolId> {
        let ast = self.ast;
        let whole = as_it_is_used(ast, literal)?;
        let declaration = whole.parent(ast);
        let is_named = declaration.kind(ast) == SyntaxKind::VariableDeclaration
            && declaration.name(ast).kind(ast) == SyntaxKind::Identifier;
        is_named
            .then(|| declaration.symbol(ast))
            .and_then(|symbol| self.kept_by(symbol))
    }

    /// Whether one name alone holds what the `const` of `symbol` is given.
    pub(super) fn is_kept_alone(&mut self, symbol: SymbolId) -> bool {
        self.kept_by(symbol).is_some()
    }

    fn kept_by(&mut self, symbol: SymbolId) -> Option<SymbolId> {
        if let Some(&known) = self.writers.kept.get(&symbol) {
            return known.then_some(symbol);
        }
        let is_kept = self.is_kept_by(symbol);
        self.writers.kept.insert(symbol, is_kept);
        is_kept.then_some(symbol)
    }

    fn is_kept_by(&mut self, symbol: SymbolId) -> bool {
        let ast = self.ast;
        let Some(value) = self.value_of_const(symbol) else {
            return false;
        };
        let value = past_casts(ast, value);
        let is_plain = match value.kind(ast) {
            SyntaxKind::ArrayLiteralExpression => value
                .elements(ast)
                .iter()
                .all(|one| one.kind(ast) != SyntaxKind::SpreadElement),
            SyntaxKind::ObjectLiteralExpression => {
                value.properties(ast).iter().all(|one| match one.kind(ast) {
                    SyntaxKind::ShorthandPropertyAssignment => true,
                    // (A function's `this` may be the object.)
                    SyntaxKind::PropertyAssignment => {
                        past_casts(ast, one.initializer(ast)).kind(ast)
                            != SyntaxKind::FunctionExpression
                    }
                    _ => false,
                })
            }
            _ => false,
        };
        let declaration = self.checker.sym(symbol).value_declaration;
        if !is_plain || !self.is_held_alone(symbol, declaration, value) {
            return false;
        }
        let scope = outermost_of(ast, declaration)
            .unwrap_or_else(|| get_source_file_of_node(ast, declaration));
        self.pay_walk(scope)
            && uses_of(ast, scope, declaration.name(ast).text(ast))
                .into_iter()
                .filter(|&used| used.parent(ast) != declaration)
                .all(|used| !self.is_name_of(used, symbol) || leaves_there(ast, used))
    }

    /// The type of the value that is stored.
    pub(super) fn type_stored(&mut self, stored: Stored) -> Option<TypeId> {
        match stored {
            Stored::Value(value) | Stored::Typed(value) => self.type_of(value),
            Stored::ElementOf(of) => {
                let of = self.type_of(past_casts(self.ast, of))?;
                self.elements_of(of).map(|(_, of_all)| of_all)
            }
            Stored::Member(of, name) => self.type_of(of).and_then(|ty| self.member_type(ty, name)),
        }
    }

    /// Whether what is stored into an object of the guard's caller may put another in the
    /// place of the value of `of`, or within it.
    pub(super) fn may_put_into(&mut self, of: Node, within: &Within) -> bool {
        let stores = self.stores_of(within);
        let ty = self.type_of(past_casts(self.ast, of));
        stores
            .assigned
            .iter()
            .any(|&stored| self.may_put(stored, ty))
    }

    /// Whether `stored` may be a value that is read at the type `ty`.
    fn may_have_type(&mut self, stored: Stored, ty: Option<TypeId>) -> bool {
        self.type_stored(stored)
            .zip(ty)
            .is_none_or(|(value, ty)| self.is_of(value, ty) || self.is_of(ty, value))
    }

    /// The stores of the guard that `within` starts from, and of what it runs, of what may
    /// be missing: asked again while one more is found, as one may store what another
    /// did.
    pub(super) fn stores_of(&mut self, within: &Within) -> Stores {
        let ast = self.ast;
        let Some(&(guard, _)) = within.first() else {
            return Stores::default();
        };
        let around = outermost_of(ast, guard).unwrap_or(guard);
        if let Some(known) = self.writers.stores.get(&around) {
            return known.clone();
        }
        // (Nothing is taken as so for a function that is being asked of around this.)
        let asked = std::mem::take(&mut self.writers.asked_returns);
        let is_assumed = std::mem::take(&mut self.writers.is_assumed);
        if !asked.is_empty() {
            self.forget_what_is_there();
        }
        let stores = self.stores_now(guard, around);
        self.writers.asked_returns = asked;
        self.writers.is_assumed = is_assumed;
        stores
    }

    fn stores_now(&mut self, guard: Node, around: Node) -> Stores {
        let (mut left, found) = self.all_stores_of(around);
        let unseen = Rc::new(self.unseen_of(found, &left));
        // (While it is asked, none that is not found yet stores any.)
        let mut found = Stores {
            missing: Rc::from([]),
            assigned: left
                .iter()
                .filter(|store| !store.is_new && store.held.is_none())
                .map(|store| store.stored)
                .collect(),
            unseen,
        };
        self.writers.stores.insert(around, found.clone());
        for round in 0..=ROUNDS {
            let mut more = Vec::new();
            left.retain(|store| {
                let is_one =
                    round == ROUNDS || self.may_store_missing(store, guard, &found.missing);
                if is_one {
                    more.push(*store);
                }
                !is_one
            });
            if more.is_empty() {
                break;
            }
            found.missing = found.missing.iter().copied().chain(more).collect();
            self.writers.stores.insert(around, found.clone());
            // (What was told of a value was told by what was known of the others.)
            self.forget_what_is_there();
        }
        found
    }

    /// Whether `store` may store what is missing, where `found` do.
    fn may_store_missing(&mut self, store: &Store, guard: Node, found: &[Store]) -> bool {
        let ast = self.ast;
        let value = match store.stored {
            Stored::Typed(_) => return true,
            Stored::Value(value) | Stored::ElementOf(value) | Stored::Member(value, _) => value,
        };
        let mut within = vec![(guard, true)];
        let mut function = get_containing_function(ast, value);
        while function.is_some() {
            if function != guard {
                let is_given = !found
                    .iter()
                    .any(|one| one.place == Place::Parameter(function));
                within.push((function, is_given));
            }
            function = get_containing_function(ast, function);
        }
        match store.stored {
            Stored::ElementOf(of) => self.may_an_element_be_missing(of, &within),
            Stored::Member(of, name) => self.may_a_member_be_missing(of, name, &within),
            _ => self.may_be_missing(value, &within),
        }
    }

    /// Each place where `function`, or what it runs, stores a value.
    fn all_stores_of(&mut self, function: Node) -> (Vec<Store>, Found) {
        let ast = self.ast;
        let mut search = Search {
            functions: vec![function],
            ..Search::default()
        };
        let mut met: FxHashSet<Node> = FxHashSet::default();
        while let Some(function) = search.functions.pop() {
            if !met.insert(function) || !self.pay_walk(function) {
                continue;
            }
            let mut stack = vec![function];
            while let Some(node) = stack.pop() {
                self.stores_at(node, &mut search);
                node.for_each_child(ast, |child| {
                    stack.push(child);
                    false
                });
            }
        }
        search.unseen.copies = search.copies;
        if search.copies {
            for store in &mut search.stores {
                store.is_new = false;
            }
        }
        // (`Object.fromEntries([["a", e]])`.)
        if search.of_entries {
            for store in &mut search.stores {
                if store.place == Place::Element {
                    store.place = Place::Any;
                }
            }
        }
        (search.stores, search.unseen)
    }

    /// Adds to `search` what `node` itself stores, and what it runs.
    fn stores_at(&mut self, node: Node, search: &mut Search) {
        let ast = self.ast;
        let made = |place, value, held| Store {
            place,
            stored: Stored::Value(value),
            is_new: true,
            held,
            into: Some(node.parent(ast))
                .filter(|_| node.kind(ast) != SyntaxKind::PropertyDeclaration),
            target: None,
        };
        search.unseen.is_hidden |= !search.unseen.is_hidden && self.is_run_unseen(node);
        self.find_read(node, &mut search.unseen);
        match node.kind(ast) {
            SyntaxKind::DeleteExpression => {
                let target = skip_parentheses(ast, node.expression(ast));
                if is_access_expression(ast, target) {
                    search.unseen.deleted.push(target);
                }
            }
            SyntaxKind::SpreadAssignment => search.unseen.spread.push(node.expression(ast)),
            SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment => {
                let value = if node.kind(ast) == SyntaxKind::PropertyAssignment {
                    node.initializer(ast)
                } else {
                    node.name(ast)
                };
                let held = self.held_alone_as(node.parent(ast));
                search
                    .stores
                    .push(made(place_of_member(ast, node), value, held));
            }
            SyntaxKind::PropertyDeclaration if node.initializer(ast).is_some() => {
                let place = place_of_member(ast, node);
                search.stores.push(made(place, node.initializer(ast), None));
            }
            SyntaxKind::ArrayLiteralExpression => {
                let held = self.held_alone_as(node);
                let elements = node.elements(ast).iter();
                search.stores.extend(
                    elements
                        .filter(|one| {
                            !matches!(
                                one.kind(ast),
                                SyntaxKind::SpreadElement | SyntaxKind::OmittedExpression
                            )
                        })
                        .map(|one| Store {
                            into: Some(node),
                            ..made(Place::Element, one, held)
                        }),
                );
            }
            SyntaxKind::BinaryExpression if is_assignment_expression(ast, node, false) => {
                self.stores_assigned(node, search);
            }
            SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                self.stores_called(node, search);
            }
            SyntaxKind::ForOfStatement => {
                for (target, in_pattern) in members_assigned(ast, node.initializer(ast)) {
                    let stored = if in_pattern {
                        Stored::Typed(target)
                    } else {
                        Stored::ElementOf(node.expression(ast))
                    };
                    self.store_in(target, stored, search);
                }
            }
            _ => {}
        }
    }

    /// Adds to `search` the members that the assignment `write` writes.
    fn stores_assigned(&mut self, write: Node, search: &mut Search) {
        let ast = self.ast;
        for (target, in_pattern) in members_assigned(ast, write.left(ast)) {
            let stored = if in_pattern {
                self.stored_by_pattern(write, target)
            } else {
                Stored::Value(write.right(ast))
            };
            self.store_in(target, stored, search);
        }
    }

    /// Adds to `search` that `stored` is given to `target`, where that is a member or an
    /// element, and to each setter of a class of the program that is named so.
    fn store_in(&mut self, target: Node, stored: Stored, search: &mut Search) {
        let ast = self.ast;
        if !is_access_expression(ast, target) {
            return;
        }
        let into = past_casts(ast, target.expression(ast));
        let place = self.place_read(target);
        search.stores.push(Store {
            place,
            stored,
            is_new: false,
            held: self.held_alone_by(into),
            into: Some(into),
            target: Some(target),
        });
        let Place::Member(name) = place else {
            return;
        };
        for setter in self.members_named(name, SyntaxKind::SetAccessor) {
            search.functions.push(setter);
            search.stores.push(Store {
                place: Place::Parameter(setter),
                stored,
                is_new: true,
                held: None,
                into: None,
                target: None,
            });
        }
    }

    /// Adds to `search` what the call `call` gives an array or a function, and those of
    /// the program that it runs.
    fn stores_called(&mut self, call: Node, search: &mut Search) {
        let ast = self.ast;
        let callee = skip_parentheses(ast, call.expression(ast));
        let arguments: Vec<Node> =
            if call.kind(ast) == SyntaxKind::NewExpression && call.argument_list(ast).is_nil() {
                Vec::new()
            } else {
                call.arguments(ast).iter().collect()
            };
        if call.kind(ast) == SyntaxKind::CallExpression && self.is_builtin_member(callee) {
            self.stores_of_method(callee, &arguments, search);
            return;
        }
        let run = if call.kind(ast) == SyntaxKind::NewExpression {
            self.class_named(callee).flatten().map(|class| vec![class])
        } else if callee.kind(ast) == SyntaxKind::SuperKeyword {
            self.base_of(call).map(|class| vec![class])
        } else if matches!(
            callee.kind(ast),
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
        ) {
            Some(vec![callee])
        } else {
            self.functions_called(callee)
        };
        // (What it runs is not told: a function of an object, of an array, or of the caller.)
        if run.is_none() && !self.is_global(callee) {
            let of = self.declares_parameter(callee);
            search.unseen.untold.insert(of);
        }
        // (A method of an interface is one of any class.)
        let run = run.unwrap_or_else(|| {
            if callee.kind(ast) == SyntaxKind::PropertyAccessExpression {
                self.members_named(
                    callee.name(ast).text_name(ast),
                    SyntaxKind::MethodDeclaration,
                )
            } else {
                Vec::new()
            }
        });
        for function in run {
            search.functions.push(function);
            search.unseen.calls.push((function, arguments.clone()));
            // (A class gives them to its constructor, or to that of its base.)
            let given = if is_class_like(ast, function) {
                self.constructor_of(function, search)
            } else {
                Some(function)
            };
            if let Some(given) = given {
                self.stores_given(given, &arguments, search);
            }
        }
    }

    /// Adds to `search` what the call of `function` with `arguments` gives its
    /// parameters.
    fn stores_given(&self, function: Node, arguments: &[Node], search: &mut Search) {
        let ast = self.ast;
        let parameters: Vec<Node> = function.parameters(ast).iter().collect();
        for &parameter in &parameters {
            let value = parameter.initializer(ast);
            if value.is_some()
                && is_parameter_property_declaration(ast, parameter, function)
                && parameter.name(ast).kind(ast) == SyntaxKind::Identifier
            {
                search.stores.push(Store {
                    place: Place::Member(parameter.name(ast).text_name(ast)),
                    stored: Stored::Value(value),
                    is_new: true,
                    held: None,
                    into: None,
                    target: None,
                });
            }
        }
        let mut is_spread = false;
        for (index, &argument) in arguments.iter().enumerate() {
            is_spread |= argument.kind(ast) == SyntaxKind::SpreadElement;
            let stored = stored_as(ast, argument);
            let given = |place| Store {
                place,
                stored,
                is_new: true,
                held: None,
                into: None,
                target: None,
            };
            search.stores.push(given(Place::Parameter(function)));
            for (at, &parameter) in parameters.iter().enumerate() {
                let is_rest = parameter.dot_dot_dot_token(ast).is_some();
                if is_rest && index >= at {
                    search.stores.push(given(Place::Element));
                }
                // (`constructor(public r: string[])`. Past a spread, which is not told.)
                if (at == index || is_spread && !is_rest)
                    && is_parameter_property_declaration(ast, parameter, function)
                    && parameter.name(ast).kind(ast) == SyntaxKind::Identifier
                {
                    let name = parameter.name(ast).text_name(ast);
                    search.stores.push(given(Place::Member(name)));
                }
            }
        }
    }

    /// The constructor that a `new` of `class` runs, its own or that of a base; each
    /// class before it is run too.
    fn constructor_of(&mut self, class: Node, search: &mut Search) -> Option<Node> {
        let ast = self.ast;
        let mut class = class;
        for _ in 0..NESTED {
            let own = class.members(ast).iter().find(|member| {
                member.kind(ast) == SyntaxKind::Constructor && member.body(ast).is_some()
            });
            if own.is_some() {
                return own;
            }
            class = self.base_of(class)?;
            search.functions.push(class);
        }
        None
    }

    /// The class that the one around `node`, or that it is, extends.
    fn base_of(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        let mut class = node;
        while class.is_some() && !is_class_like(ast, class) {
            class = class.parent(ast);
        }
        if class.is_nil() {
            return None;
        }
        let base = get_class_extends_heritage_element(ast, class);
        if base.is_nil() {
            return None;
        }
        self.class_named(base.expression(ast)).flatten()
    }

    /// [`Self::stores_called`] of a method of the prelude's.
    fn stores_of_method(&mut self, callee: Node, arguments: &[Node], search: &mut Search) {
        let ast = self.ast;
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return;
        }
        let of = callee.expression(ast);
        let method = callee.name(ast).text(ast);
        let held = self.held_alone_by(past_casts(ast, of));
        // The arguments that are elements then, and whether of a new array.
        let (first, last, is_new) = match method {
            "push" | "unshift" => (0, usize::MAX, false),
            "splice" => (2, usize::MAX, false),
            "fill" => (0, 1, false),
            "with" => (1, 2, true),
            "concat" | "of" => (0, usize::MAX, true),
            "toSpliced" => (2, usize::MAX, true),
            // (Of a `Set` or a `Map`.)
            "add" => (0, 1, false),
            "set" => (0, 2, false),
            _ => (0, 0, true),
        };
        for &argument in arguments.iter().take(last).skip(first) {
            search.stores.push(Store {
                place: Place::Element,
                stored: stored_as(ast, argument),
                is_new,
                held: held.filter(|_| !is_new),
                into: Some(of).filter(|_| !is_new),
                target: None,
            });
        }
        search.copies |= matches!(method, "assign" | "defineProperty");
        search.of_entries |= method == "fromEntries";
        for &argument in arguments {
            let argument = skip_parentheses(ast, argument);
            let run = match argument.kind(ast) {
                SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => Some(vec![argument]),
                SyntaxKind::Identifier => self.functions_called(argument),
                _ => None,
            };
            if run.is_none() && self.may_be_called(argument) {
                let of = self.declares_parameter(argument);
                search.unseen.untold.insert(of);
            }
            for function in run.unwrap_or_default() {
                search.functions.push(function);
                search.unseen.calls.push((function, Vec::new()));
                search.stores.push(Store {
                    place: Place::Parameter(function),
                    stored: Stored::ElementOf(of),
                    is_new: true,
                    held: None,
                    into: None,
                    target: None,
                });
                if matches!(method, "map" | "flatMap" | "from") {
                    search
                        .stores
                        .extend(given_back(ast, function).into_iter().map(|value| Store {
                            place: Place::Element,
                            stored: Stored::Value(value),
                            is_new: true,
                            held: None,
                            into: None,
                            target: None,
                        }));
                }
            }
        }
    }
}
