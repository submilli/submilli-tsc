//! What may be missing where a guard reads it, though it is a member that a type names or an
//! element within its array (I-2488, PRF-245, D-1566; PRF-249, D-1636): what the guard, or what
//! it runs, stored there. That is a value that is missing itself (`{ r: xs[5] }`, `o.r = xs[5]`,
//! `ys.push(xs[5])`), or one that the type of the place it is stored at lets be missing, where
//! the read's does not (`p.r = undefined` of a `p: { r?: string[] }`, `wider`).
//!
//! One question for each read, by a name, by a pattern or in place: a store counts for each
//! read of a member of that name, or of an element, of a type that the value may have; but
//! not where it is surely into another object, or of the same run past the read (`origins`). What a
//! module declares, or a `this`, holds what any function of the program stored.
//!
//! What it does not own: where the stores are (`search`), whether a member or an element is
//! there (`bounds`), and what a name was given (`missing`). A list that another call copies
//! (`xs.slice()`) is read as any other list.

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

use super::bounds::{Part, is_place, outermost_of, root_of};
use super::origins::Origin;
use super::search::Search;
use super::wider::Put;
use super::{Lack, Passed, What, function_around};
use crate::ast::{
    Ast, get_containing_function, get_source_file_of_node, is_access_expression, skip_parentheses,
};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{as_it_is_used, past_casts, uses_of};
use crate::predicate_rules::throws::Within;
use crate::prelude::{Name, Node, SymbolId, SyntaxKind, TypeFlags, TypeId};

/// The times that the stores of a guard are asked again, each once more is known to
/// store what may be missing: past them, each may.
const ROUNDS: usize = 8;

/// The stores of a guard, and of what it runs, or of the whole program.
#[derive(Clone, Default)]
pub(in crate::predicate_rules) struct Stores {
    /// Those that may store what is missing.
    pub(super) missing: Rc<[Store]>,
    /// Those that may store what the type of their place lets be missing.
    pub(super) lacking: Rc<[Store]>,
    /// Those that may leave a list with a hole.
    pub(super) holes: Rc<[Store]>,
    /// The types of the values that are stored, each with what its place may hold.
    pub(super) held_as: Rc<[Put]>,
    /// What is stored into an object that is not made there.
    assigned: Rc<[Store]>,
    /// Each function that is called, and what it is given.
    pub(super) calls: Rc<[(Node, Rc<[Node]>)]>,
    /// The function that the guard is in, whose text the stores are placed in; none of the whole
    /// program.
    pub(super) around: Option<Node>,
    /// Whether what it reads or runs is told by the whole program alone.
    is_open: bool,
    /// Whether the guard is called again with other objects than its caller's.
    is_again: bool,
    /// Whether a function is run that nothing tells.
    is_untold: bool,
    /// The first place in the text of `around` where a function of the guard's caller may be
    /// run.
    called_at: Option<i32>,
    /// The guard, or `NIL` of the whole program.
    pub(super) key: Node,
}

/// Where a value is stored.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    /// The member of this name.
    Member(Name),
    /// An element, whichever.
    Element,
    /// A key or a value of a `Map` or a `Set`: no member of it.
    Kept,
    /// A member or an element.
    Any,
    /// A parameter of this function (`NIL`: of any), the one at this place, if it is told.
    Parameter(Node, Option<usize>),
}

/// The value that is stored.
#[derive(Clone, Copy)]
pub(super) enum Stored {
    Value(Node),
    /// Each element of an array.
    ElementOf(Node),
    /// This member of an object.
    Member(Node, Name),
    /// Each member of an object.
    EachOf(Node),
    /// It is not told, but by the type of this target.
    Typed(Node),
    /// None: the member is deleted.
    Nothing,
    /// None, where this list has none: a method that makes another of it leaves its holes.
    HoleOf(Node),
}

/// A place where a value is stored.
#[derive(Clone, Copy)]
pub(super) struct Store {
    pub(super) place: Place,
    pub(super) stored: Stored,
    /// The object that it is into.
    pub(super) origin: Origin,
    /// The name that alone holds that object.
    pub(super) held: Option<SymbolId>,
    /// The expression of it.
    pub(super) into: Option<Node>,
    /// The access that writes it, if one does.
    pub(super) target: Option<Node>,
    /// The place of the element in the array that is written with it.
    pub(super) index: Option<usize>,
    /// The function whose text it is in.
    pub(super) owner: Node,
    /// The first place in the text of the guard's outermost function where one run of it may
    /// run this.
    pub(super) first: i32,
    /// What runs it, where that function itself does and runs once.
    pub(super) at: Option<Node>,
}

/// What is read: where, its type, and of what.
#[derive(Clone, Copy)]
pub(super) struct Reading {
    pub(super) place: Place,
    pub(super) ty: Option<TypeId>,
    /// The object that it is read of.
    pub(super) origin: Origin,
    /// Whether that is one of the caller's where the guard put no other there.
    pub(super) is_callers_unless_stored: bool,
    /// The type of that object.
    pub(super) of: Option<TypeId>,
    /// The name that alone holds it.
    pub(super) held: Option<SymbolId>,
    /// The place of the element, where nothing moves it.
    pub(super) index: Option<usize>,
    /// The place in the text past which what is stored is not what is read.
    pub(super) bound: Option<i32>,
}

impl Place {
    pub(super) fn may_be(self, other: Self) -> bool {
        match (self, other) {
            (Self::Parameter(..), _) | (_, Self::Parameter(..)) => false,
            (Self::Kept, _) | (_, Self::Kept) => self == other,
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

    /// Whether it is the parameter at `index` of `function`.
    pub(super) fn is_parameter(self, function: Node, index: usize) -> bool {
        matches!(self, Self::Parameter(of, at) if of == function && at.is_none_or(|at| at == index))
    }
}

/// The methods of an array that give none of its elements to another, but to the
/// parameter of a callback.
const KEEPS: &[&str] = &[
    "every", "fill", "forEach", "includes", "indexOf", "join", "pop", "push", "reverse", "shift",
    "some", "sort", "unshift",
];

/// Those that move none.
const STAYS: &[&str] = &[
    "every", "forEach", "includes", "indexOf", "join", "push", "some",
];

/// The method that the use `used` of a name calls of it, if it does.
fn method_used(ast: &Ast, used: Node) -> Option<&str> {
    let read = used.parent(ast);
    let call = read.parent(ast);
    (read.kind(ast) == SyntaxKind::PropertyAccessExpression
        && call.kind(ast) == SyntaxKind::CallExpression
        && call.expression(ast) == read)
        .then(|| read.name(ast).text(ast))
}

/// Whether the use `used` of an object's name copies none of its members into another.
fn leaves_there(ast: &Ast, used: Node) -> bool {
    let read = used.parent(ast);
    if !is_access_expression(ast, read) {
        return read.kind(ast) == SyntaxKind::ForOfStatement;
    }
    let call = read.parent(ast);
    call.kind(ast) != SyntaxKind::CallExpression
        || call.expression(ast) != read
        || method_used(ast, used).is_some_and(|method| KEEPS.contains(&method))
}

/// The statement or the body that `node` is evaluated in.
fn whole_of(ast: &Ast, node: Node) -> Node {
    let mut at = node;
    loop {
        let around = at.parent(ast);
        if around.is_nil()
            || crate::ast::is_statement(ast, at)
            || crate::ast::is_function_like(ast, around)
        {
            return at;
        }
        at = around;
    }
}

impl Rules<'_, '_, '_> {
    /// Whether the member or the element that `node` reads, which is there, may have been
    /// given what is missing.
    pub(super) fn may_hold_missing(&mut self, node: Node, within: &Within) -> bool {
        let of = node.expression(self.ast);
        let stores = self.stores_for(of, within);
        let place = self.place_read(node);
        let ty = self.type_of(node);
        let mut reading = self.reading((place, ty), of, node, (&stores, within));
        reading.index = match self.part_read(node) {
            Some(Part::Place(index)) => Some(index),
            _ => None,
        };
        self.may_be_stored(&stores, reading)
            || self.may_be_lacking(&stores, reading, Some(of))
            || self.may_getter_give_missing(node, super::NAMES, within)
    }

    /// Whether an element of the array `of` may be missing.
    pub(in crate::predicate_rules) fn may_an_element_be_missing(
        &mut self,
        of: Node,
        within: &Within,
    ) -> bool {
        if self.is_filtered(of, within) {
            return false;
        }
        let past = past_casts(self.ast, of);
        let kept = self.collection_of(past);
        let of = kept.unwrap_or(of);
        let stores = self.stores_for(of, within);
        let ty = self
            .type_of(past)
            .and_then(|array| self.elements_of(array))
            .map(|(_, of_all)| of_all);
        let place = if kept.is_some() {
            Place::Kept
        } else {
            Place::Element
        };
        let at = whole_of(self.ast, of);
        let reading = self.reading((place, ty), of, at, (&stores, within));
        self.may_be_stored(&stores, reading) || self.may_be_lacking(&stores, reading, Some(of))
    }

    /// The `Map` or the `Set` whose keys or values `list` goes over, itself or by one of its
    /// methods.
    pub(super) fn collection_of(&mut self, list: Node) -> Option<Node> {
        let ast = self.ast;
        let mut of = list;
        if list.kind(ast) == SyntaxKind::CallExpression {
            let callee = skip_parentheses(ast, list.expression(ast));
            let is_one = callee.kind(ast) == SyntaxKind::PropertyAccessExpression
                && matches!(callee.name(ast).text(ast), "entries" | "keys" | "values")
                && self.is_builtin_member(callee);
            is_one.then_some(())?;
            of = past_casts(ast, callee.expression(ast));
        }
        self.is_collection(of).then_some(of)
    }

    /// Whether `node` is a `Map` or a `Set`.
    pub(in crate::predicate_rules) fn is_collection(&mut self, node: Node) -> bool {
        self.type_of(node).is_some_and(|ty| {
            self.is_prelude_type(ty, &["Map", "ReadonlyMap", "ReadonlySet", "Set"])
        })
    }

    /// Whether `of` is what `filter` leaves of a list by a test that each is there
    /// (`ys.filter((y) => y !== undefined)`), itself or by a `const` that alone holds it.
    fn is_filtered(&mut self, of: Node, within: &Within) -> bool {
        let ast = self.ast;
        let mut list = past_casts(ast, of);
        if let Some(symbol) = self.symbol_named(list) {
            let declaration = self.checker.sym(symbol).value_declaration;
            let Some(value) = self.value_of_const(symbol) else {
                return false;
            };
            // (Another may be put there since.)
            if !self.is_only_gone_over(symbol, declaration) {
                return false;
            }
            list = past_casts(ast, value);
        }
        if list.kind(ast) != SyntaxKind::CallExpression {
            return false;
        }
        let callee = skip_parentheses(ast, list.expression(ast));
        let is_filter = callee.kind(ast) == SyntaxKind::PropertyAccessExpression
            && callee.name(ast).text(ast) == "filter"
            && self.is_builtin_member(callee)
            && self.is_array_value(callee.expression(ast));
        let test = list
            .arguments(ast)
            .first()
            .map(|test| skip_parentheses(ast, test))
            .filter(|_| is_filter);
        let Some(test) = test.filter(|test| test.kind(ast) == SyntaxKind::ArrowFunction) else {
            return false;
        };
        let (body, parameter) = (test.body(ast), test.parameters(ast).iter().next());
        let Some(parameter) = parameter.filter(|parameter| {
            !crate::ast::is_block(ast, body)
                && parameter.name(ast).kind(ast) == SyntaxKind::Identifier
                && parameter.initializer(ast).is_nil()
        }) else {
            return false;
        };
        let symbol = parameter.symbol(ast);
        !self.checker.is_symbol_assigned(symbol)
            && self.is_true_of_what_is(body, symbol, Lack::Undefined)
            && (self.is_true_of_what_is(body, symbol, Lack::Null) || {
                let of = callee.expression(ast);
                let stores = self.stores_for(of, within);
                let reading = self.reading((Place::Element, None), of, of, (&stores, within));
                !self.may_reach_null(&stores, reading)
            })
    }

    /// Whether what `reading` reads may be `null`, where it is missing, by what is stored there.
    pub(super) fn may_reach_null(&mut self, stores: &Stores, reading: Reading) -> bool {
        let reading = self.as_callers(stores, reading);
        stores
            .missing
            .iter()
            .chain(stores.lacking.iter())
            .any(|store| self.may_reach(store, &reading) && self.may_store_null(store.stored))
    }

    /// Whether `test`, or a part of it that is true with it, tells that the name `symbol` is
    /// not what `lack` is.
    fn is_true_of_what_is(&mut self, test: Node, symbol: SymbolId, lack: Lack) -> bool {
        let ast = self.ast;
        let mut stack = vec![test];
        while let Some(test) = stack.pop() {
            let test = skip_parentheses(ast, test);
            if test.kind(ast) == SyntaxKind::BinaryExpression
                && test.operator_token(ast).kind(ast) == SyntaxKind::AmpersandAmpersandToken
            {
                stack.extend([test.left(ast), test.right(ast)]);
            } else if self.tells_there(test, true, (What::Name(symbol), lack)) {
                return true;
            }
        }
        false
    }

    /// Whether each use of the `const` `symbol` reads it, by an index, its length or a loop.
    fn is_only_gone_over(&mut self, symbol: SymbolId, declaration: Node) -> bool {
        let ast = self.ast;
        let scope = outermost_of(ast, declaration)
            .unwrap_or_else(|| get_source_file_of_node(ast, declaration));
        self.pay_walk(scope)
            && uses_of(ast, scope, declaration.name(ast).text(ast))
                .into_iter()
                .filter(|&used| used.parent(ast) != declaration)
                .all(|used| {
                    let read = used.parent(ast);
                    let is_read = is_access_expression(ast, read)
                        && !crate::ast::is_assignment_target(ast, read)
                        && method_used(ast, used).is_none_or(|method| {
                            KEEPS.contains(&method)
                                && !matches!(method, "fill" | "push" | "unshift")
                                && self.is_only_read_of(used)
                        });
                    !self.is_name_of(used, symbol)
                        || is_read
                        || read.kind(ast) == SyntaxKind::ForOfStatement
                })
    }

    /// Whether a test, or what is given there, on each way to the read `node` tells that
    /// what it reads is there: of a member or an element of what a name holds, where nothing
    /// that is run past the test may put what is missing there.
    ///
    /// Asked once, through at most `names` values given: while it is, what asks it again
    /// (`m.a = m.a`) is not told by it. Of `lacks`, whether it may be `undefined`, and `null`.
    pub(super) fn is_read_told(
        &mut self,
        node: Node,
        names: usize,
        lacks: (bool, bool),
        within: &Within,
    ) -> bool {
        let asked = (node, names, lacks, within.clone());
        if let Some(&known) = self.writers.told.get(&asked) {
            return known;
        }
        self.writers.told.insert(asked.clone(), false);
        let is_told = self.is_read_told_now(node, names, lacks, within);
        self.writers.told.insert(asked, is_told);
        is_told
    }

    fn is_read_told_now(
        &mut self,
        node: Node,
        names: usize,
        (may_be_undefined, is_null_hidden): (bool, bool),
        within: &Within,
    ) -> bool {
        let ast = self.ast;
        let of = past_casts(ast, node.expression(ast));
        let function = function_around(ast, node);
        if is_access_expression(ast, of) || function.is_nil() {
            return false;
        }
        let Some(part) = self.part_read(node) else {
            return false;
        };
        if let Part::By(key) = part
            && self.checker.is_symbol_assigned(key)
            && !(self.is_stepped_here_alone(key) && self.is_whole_in(key, function))
        {
            return false;
        }
        let Some((between, may_be_null)) = self.stores_that_undo(node, of, within) else {
            return false;
        };
        // (What takes an element from an array puts another in its place.)
        let is_named = matches!(part, Part::Member(_));
        let row = if is_named {
            self.row_unasked(node, of, function)
        } else {
            self.row_of(node, of, function)
                .filter(|row| row.shorteners.is_empty() && row.hidden.is_empty())
        };
        let Some(row) = row else {
            return false;
        };
        let is_kept = is_named || self.is_kept_around(&row);
        let mut is_told = |rules: &mut Self, lack: Lack, passed: Passed| match passed {
            Passed::Test(test, outcome) => rules
                .tells_there(test, outcome, (What::Read(&row, part), lack))
                .then(|| rules.is_none_run_between(&between, test, node)),
            Passed::Given(target) if rules.is_what(target, What::Read(&row, part)) => {
                let write = target.parent(ast);
                let is_plain = write.kind(ast) == SyntaxKind::BinaryExpression
                    && write.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                    && write.left(ast) == target;
                // (What is given to a pattern has no value of its own.)
                let is_there = is_plain
                    && {
                        let value = write.right(ast);
                        // (By its own type, whatever it is of.)
                        let is_lacking = match lack {
                            Lack::Undefined => rules.is_of_undefined(value),
                            Lack::Null => rules.is_of_null(value) || rules.is_null_hidden(value),
                        };
                        !is_lacking
                            && names.checked_sub(1).is_some_and(|names| {
                                !rules.may_be_missing_by(value, names, within)
                            })
                    }
                    // (The write itself is no other's.)
                    && {
                        let others: Vec<(Node, bool)> = between
                            .iter()
                            .copied()
                            .filter(|&(one, _)| one != write)
                            .collect();
                        rules.is_none_run_between(&others, write, node)
                    };
                Some(is_there)
            }
            Passed::Given(target) => {
                let key = Some(part).and_then(|part| match part {
                    Part::By(key) => Some(key),
                    Part::Member(_) | Part::Place(_) => None,
                });
                row.root
                    .into_iter()
                    .chain(key)
                    .any(|name| rules.is_given_to(target, name))
                    .then_some(false)
            }
            Passed::Called(_) | Passed::Grown(_) | Passed::Case(_) => None,
        };
        let mut is_there = |rules: &mut Self, lack: Lack| {
            rules.is_told_before(node, is_kept, &mut |rules, passed| {
                is_told(rules, lack, passed)
            })
        };
        (!may_be_undefined || is_there(self, Lack::Undefined))
            && (!(may_be_null || is_null_hidden) || is_there(self, Lack::Null))
    }

    /// What may put a missing value where `node` reads, of `of`, but into a new object: each
    /// where it is run; and whether what is there may be `null`. None where that of one is not
    /// told.
    fn stores_that_undo(
        &mut self,
        node: Node,
        of: Node,
        within: &Within,
    ) -> Option<(Vec<(Node, bool)>, bool)> {
        let stores = self.stores_for(of, within);
        let place = self.place_read(node);
        let ty = self.type_of(node);
        let reading = self.reading((place, ty), of, node, (&stores, within));
        let mut found = Vec::new();
        let all = stores
            .missing
            .iter()
            .chain(stores.lacking.iter())
            .chain(stores.holes.iter());
        for store in all {
            let is_new = matches!(store.origin, Origin::Made(made) if store.into == Some(made));
            if is_new || !self.may_reach(store, &reading) {
                continue;
            }
            found.push((store.at?, false));
        }
        let may_be_null = self.may_reach_null(&stores, reading);
        Some((found, may_be_null))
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

    /// The read by `node` of what is at `place` of `of`, of a value of the type `ty`.
    pub(super) fn reading(
        &mut self,
        (place, ty): (Place, Option<TypeId>),
        of: Node,
        node: Node,
        (stores, within): (&Stores, &Within),
    ) -> Reading {
        let guard = within.first().map(|&(guard, _)| guard);
        let past = past_casts(self.ast, of);
        let origin = self.origin_of(past, guard);
        let origin = match origin {
            Origin::Callers if stores.is_again || self.writers.is_whole => Origin::Unknown,
            origin => origin,
        };
        Reading {
            place,
            ty,
            origin,
            is_callers_unless_stored: origin == Origin::Unknown
                && !stores.is_again
                && stores.around.is_some()
                && self.is_read_of_callers(past, guard),
            of: self.type_of(past),
            held: self.held_alone_by(past),
            index: None,
            bound: self.bound_of_read(node, origin, stores.around),
        }
    }

    /// Whether what `store` stores may be what `reading` reads, by where it is, and when it is
    /// run.
    pub(super) fn may_reach(&mut self, store: &Store, reading: &Reading) -> bool {
        let into = store
            .into
            .and_then(|into| self.type_of(past_casts(self.ast, into)));
        let is_other_element = store.index.is_some()
            && reading.index.is_some()
            && store.index != reading.index
            && store.held.is_some_and(|symbol| self.moves_nothing(symbol));
        // (One that the guard makes is of the run that made it; what a run stores into another
        // is there at the next, whatever its order.)
        let is_of_run = store.origin == reading.origin
            && matches!(store.origin, Origin::Made(made)
                if get_containing_function(self.ast, made).is_some());
        // (A pair that a `Map` gives holds what the `Map` does.)
        let is_of_pair = store.place == Place::Kept
            && matches!(reading.place, Place::Element | Place::Any)
            && reading.of.is_some_and(|of| self.checker.is_tuple_type(of));
        (is_of_pair || store.place.may_be(reading.place) && store.held == reading.held)
            && !store.origin.is_another(reading.origin)
            && !is_other_element
            && reading
                .bound
                .is_none_or(|bound| !is_of_run || store.first < bound)
            && (is_of_pair
                || !into
                    .zip(reading.of)
                    .is_some_and(|(into, of)| self.is_another_kind(into, of)))
    }

    /// Whether no array is of both `one` and `other`, of which one is an array's type.
    fn is_another_kind(&mut self, one: TypeId, other: TypeId) -> bool {
        let is_list = |rules: &mut Self, ty| {
            rules
                .parts_of(ty, TypeFlags::UNION)
                .into_iter()
                .all(|part| rules.checker.is_array_or_tuple_type(part))
        };
        match (is_list(self, one), is_list(self, other)) {
            (true, false) => !self.is_of(one, other),
            (false, true) => !self.is_of(other, one),
            _ => false,
        }
    }

    /// Whether each element of the array that the `const` `symbol` alone holds stays where it
    /// is.
    fn moves_nothing(&mut self, symbol: SymbolId) -> bool {
        let ast = self.ast;
        let declaration = self.checker.sym(symbol).value_declaration;
        let scope = outermost_of(ast, declaration)
            .unwrap_or_else(|| get_source_file_of_node(ast, declaration));
        self.pay_walk(scope)
            && uses_of(ast, scope, declaration.name(ast).text(ast))
                .into_iter()
                .all(|used| {
                    !self.is_name_of(used, symbol)
                        || method_used(ast, used).is_none_or(|method| STAYS.contains(&method))
                })
    }

    /// `reading`, of an object of the guard's caller where it is one as nothing that is stored
    /// may be it.
    pub(super) fn as_callers(&mut self, stores: &Stores, reading: Reading) -> Reading {
        let is_callers = reading.is_callers_unless_stored
            && !stores
                .assigned
                .iter()
                .any(|store| self.may_put(store.stored, reading.of));
        Reading {
            origin: if is_callers {
                Origin::Callers
            } else {
                reading.origin
            },
            ..reading
        }
    }

    /// Whether what one of `stores` stores, which may be missing, may be what `reading` reads.
    pub(super) fn may_be_stored(&mut self, stores: &Stores, reading: Reading) -> bool {
        if stores.missing.is_empty() {
            return false;
        }
        let reading = self.as_callers(stores, reading);
        stores.missing.iter().any(|store| {
            self.may_reach(store, &reading) && self.may_have_type(store.stored, reading.ty)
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
        !matches!(stored, Stored::Nothing) && (!holds_none || self.may_have_type(stored, ty))
    }

    /// The `const` that `node` names, where nothing else holds the object that it is
    /// given: a literal that copies no other's members, and of which only a member or an
    /// element is read or written, or what [`KEEPS`] is called.
    pub(super) fn held_alone_by(&mut self, node: Node) -> Option<SymbolId> {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::Identifier {
            return None;
        }
        let symbol = self.checker.get_resolved_symbol(node);
        self.kept_by(symbol)
    }

    /// [`Self::held_alone_by`], of the object literal `literal`.
    pub(super) fn held_alone_as(&mut self, literal: Node) -> Option<SymbolId> {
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

    /// Whether a function that nothing tells, or one of the guard's caller, may be run before
    /// `read`.
    pub(super) fn is_past_call(&mut self, read: Node, within: &Within) -> bool {
        let stores = self.stores_of(within);
        let Some(at) = stores.called_at else {
            return false;
        };
        self.bound_of_read(read, Origin::Unknown, stores.around)
            .is_none_or(|bound| at < bound)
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
            Stored::EachOf(of) => self.type_of(of).and_then(|ty| self.type_of_each(ty)),
            Stored::Nothing | Stored::HoleOf(_) => None,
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
            .any(|store| self.may_put(store.stored, ty))
    }

    /// Whether `stored` may be a value that is read at the type `ty`.
    pub(super) fn may_have_type(&mut self, stored: Stored, ty: Option<TypeId>) -> bool {
        self.type_stored(stored)
            .zip(ty)
            .is_none_or(|(value, ty)| self.is_of(value, ty) || self.is_of(ty, value))
    }

    /// The stores that what is read of `of` may be of: those of the guard and what it runs, but
    /// where `of` may be what any other function has; then those of the whole program.
    pub(super) fn stores_for(&mut self, of: Node, within: &Within) -> Stores {
        let stores = self.stores_of(within);
        if stores.around.is_none() || !stores.is_open {
            return stores;
        }
        let guard = within.first().map(|&(guard, _)| guard);
        let past = past_casts(self.ast, of);
        // (One that the guard makes is given what it reads elsewhere by its own stores.)
        let is_known = match self.origin_of(past, guard) {
            // (Not one of a module, which each function that is called has.)
            Origin::Made(made) => get_containing_function(self.ast, made).is_some(),
            Origin::Callers => !stores.is_again,
            // (One of the caller's where the guard put no other there.)
            Origin::Unknown => {
                let reading = self.reading((Place::Any, None), past, past, (&stores, within));
                self.as_callers(&stores, reading).origin == Origin::Callers
            }
        };
        if !stores.is_untold() && is_known {
            return stores;
        }
        self.stores_of_program()
    }

    /// The stores of the guard that `within` starts from, and of what it runs, of what may
    /// be missing: asked again while one more is found, as one may store what another
    /// did.
    pub(super) fn stores_of(&mut self, within: &Within) -> Stores {
        let Some(&(guard, _)) = within.first() else {
            return Stores::default();
        };
        if self.writers.is_whole {
            return self.stores_of_program();
        }
        // (Not by the function around it: what is the caller's is so of one guard.)
        if let Some(known) = self.writers.stores.get(&guard) {
            return known.clone();
        }
        let around = outermost_of(self.ast, guard).unwrap_or(guard);
        self.stores_asked(guard, Some(guard), Some(around))
    }

    /// The stores of every function of the program, and of its modules.
    fn stores_of_program(&mut self) -> Stores {
        if let Some(known) = self.writers.stores.get(&Node::NIL) {
            return known.clone();
        }
        let was_whole = std::mem::replace(&mut self.writers.is_whole, true);
        // (What was told of a guard is not told of the program, nor the other way.)
        let missing = std::mem::take(&mut self.writers.missing);
        let told = std::mem::take(&mut self.writers.told);
        let marked = std::mem::take(&mut self.writers.marked);
        let stores = self.stores_asked(Node::NIL, None, None);
        self.writers.missing = missing;
        self.writers.told = told;
        self.writers.marked = marked;
        self.writers.is_whole = was_whole;
        stores
    }

    fn stores_asked(&mut self, key: Node, guard: Option<Node>, around: Option<Node>) -> Stores {
        // (Nothing is taken as so for a function that is being asked of around this.)
        let asked = std::mem::take(&mut self.writers.asked_returns);
        let is_assumed = std::mem::take(&mut self.writers.is_assumed);
        if !asked.is_empty() {
            self.forget_what_is_there();
        }
        let stores = self.stores_now(key, guard, around);
        self.writers.asked_returns = asked;
        self.writers.is_assumed = is_assumed;
        stores
    }

    fn stores_now(&mut self, key: Node, guard: Option<Node>, around: Option<Node>) -> Stores {
        let search = self.all_stores_of(around, guard);
        // (What a caller gives is, in the whole program, what any of its functions made.)
        let is_again =
            search.is_untold || guard.is_none_or(|guard| self.is_called_again(guard, &search));
        let Search {
            stores: mut left,
            calls,
            is_untold,
            reads_outside,
            called_at,
            ..
        } = search;
        // (While it is asked, none that is not found yet stores any.)
        let mut found = Stores {
            missing: Rc::from([]),
            lacking: Rc::from([]),
            holes: Rc::from([]),
            held_as: Rc::from([]),
            assigned: left
                .iter()
                .filter(|store| {
                    store.held.is_none()
                        && !matches!(store.place, Place::Parameter(..))
                        && !matches!(store.origin, Origin::Made(_))
                        && (store.into.is_some() || store.place == Place::Any)
                })
                .copied()
                .collect(),
            calls: calls.into(),
            around,
            is_open: is_untold || reads_outside,
            is_again,
            is_untold,
            called_at,
            key,
        };
        self.writers.stores.insert(key, found.clone());
        found.held_as = self.held_as_of(&left);
        found.lacking = self.lacking_of(&left);
        found.holes = self.holes_of(&left);
        self.writers.stores.insert(key, found.clone());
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
            self.writers.stores.insert(key, found.clone());
            // (What was told of a value was told by what was known of the others.)
            self.forget_what_is_there();
        }
        found
    }

    /// Whether `guard` is called by itself, or by what it runs, with an object that is not the
    /// one that it was given there.
    fn is_called_again(&mut self, guard: Node, search: &Search) -> bool {
        let ast = self.ast;
        search.calls.iter().any(|(called, arguments)| {
            *called == guard
                && (arguments.is_empty()
                    || arguments.iter().enumerate().any(|(at, &argument)| {
                        let own = guard.parameters(ast).iter().nth(at);
                        !self.is_primitive_value(argument)
                            && !own.is_some_and(|own| self.is_name_of(argument, own.symbol(ast)))
                    }))
        })
    }

    /// Whether `store` may store what is missing, where `found` do.
    fn may_store_missing(&mut self, store: &Store, guard: Option<Node>, found: &[Store]) -> bool {
        let ast = self.ast;
        let value = match store.stored {
            Stored::Typed(_) => return true,
            // (`wider` asks of it.)
            Stored::Nothing => return false,
            Stored::Value(value)
            | Stored::ElementOf(value)
            | Stored::EachOf(value)
            | Stored::HoleOf(value)
            | Stored::Member(value, _) => value,
        };
        let mut within = match guard {
            Some(guard) => vec![(guard, true)],
            None => Vec::new(),
        };
        let mut function = get_containing_function(ast, value);
        while function.is_some() {
            if Some(function) != guard {
                let is_given = !self.is_given_missing(function, found);
                within.push((function, is_given));
            }
            function = get_containing_function(ast, function);
        }
        if within.is_empty() {
            within.push((Node::NIL, true));
        }
        match store.stored {
            Stored::ElementOf(of) => self.may_an_element_be_missing(of, &within),
            Stored::EachOf(of) => self.may_each_be_missing(of, &within),
            Stored::HoleOf(of) => self.may_have_a_hole(of, &within),
            Stored::Member(of, name) => self.may_a_member_be_missing(of, name, &within),
            _ => self.may_be_missing(value, &within),
        }
    }

    /// Whether one of `found` gives a parameter of `function` what may be missing.
    fn is_given_missing(&mut self, function: Node, found: &[Store]) -> bool {
        let ast = self.ast;
        found.iter().any(|store| match store.place {
            Place::Parameter(of, _) if of == function => true,
            // (Any function whose parameter may be such a value.)
            Place::Parameter(of, _) if of == Node::NIL => {
                let parameters: Vec<Node> = function.parameters(ast).iter().collect();
                parameters.into_iter().any(|parameter| {
                    let symbol = parameter.symbol(ast);
                    symbol == SymbolId::NIL || {
                        let ty = self.checker.get_type_of_symbol(symbol);
                        self.may_have_type(store.stored, Some(ty))
                    }
                })
            }
            _ => false,
        })
    }

    /// Whether the list `of` may have a hole.
    fn may_have_a_hole(&mut self, of: Node, within: &Within) -> bool {
        let stores = self.stores_for(of, within);
        let at = whole_of(self.ast, of);
        let reading = self.reading((Place::Element, None), of, at, (&stores, within));
        let copied = stores
            .missing
            .iter()
            .filter(|store| matches!(store.stored, Stored::HoleOf(_)));
        stores
            .holes
            .iter()
            .chain(copied)
            .any(|store| self.may_reach(store, &reading))
    }

    /// Whether a member of the object `of`, whichever, may be missing.
    fn may_each_be_missing(&mut self, of: Node, within: &Within) -> bool {
        let stores = self.stores_for(of, within);
        let ty = self.type_of(of).and_then(|ty| self.type_of_each(ty));
        let at = whole_of(self.ast, of);
        let reading = self.reading((Place::Any, ty), of, at, (&stores, within));
        self.may_be_stored(&stores, reading) || self.may_be_lacking(&stores, reading, Some(of))
    }
}

impl Stores {
    /// Whether the guard is called again with other objects than its caller's.
    pub(super) const fn is_again(&self) -> bool {
        self.is_again
    }

    /// Whether a function is run that nothing tells.
    pub(super) const fn is_untold(&self) -> bool {
        self.is_untold
    }
}
