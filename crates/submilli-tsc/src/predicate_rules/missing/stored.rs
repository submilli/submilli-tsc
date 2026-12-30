//! What may be missing where a guard reads it, though it is a member that a type names or an
//! element within its array (I-2488, PRF-245, D-1566; PRF-249, D-1636): what the guard, or what
//! it runs, stored there. That is a value that is missing itself (`{ r: xs[5] }`, `o.r = xs[5]`,
//! `ys.push(xs[5])`), or one that the type of the place it is stored at lets be missing, where
//! the read's does not (`p.r = undefined` of a `p: { r?: string[] }`, `wider`).
//!
//! One question for each read, by a name, by a pattern or in place: a store counts for each
//! read of a member of that name, or of an element, of a type that the value may have; but
//! not where it is surely into another object, or of the same run past the read (`origins`). What a
//! module declares, or a `this`, holds what any function of the program stored. And past a
//! function of the caller's, each object that the caller may have holds anything (PRF-278,
//! D-1699); past a method that moves the elements of a list, each may have the place of another
//! (D-1702).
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

use rustc_hash::FxHashSet;

use super::bounds::{Part, is_place, method_of, outermost_of, root_of};
use super::generics::Invocation;
use super::origins::Origin;
use super::reach::Reached;
use super::search::Search;
use super::through::{NEW_COPIES, Step};
use super::wider::Put;
use super::{Lack, Lacks, NAMES, Passed, What, function_around};
use crate::ast::{
    Ast, get_containing_function, get_source_file_of_node, is_access_expression,
    is_node_descendant_of, skip_parentheses,
};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{as_it_is_used, past_casts, uses_of};
use crate::predicate_rules::missing::Given;
use crate::predicate_rules::throws::Within;
use crate::prelude::{Name, Node, SignatureKind, SymbolId, SyntaxKind, TypeFlags, TypeId};

/// The times that the stores of a guard are asked again, each once more is known to
/// store what may be missing: past them, each may.
const ROUNDS: usize = 8;

/// The objects, each copied into another, that are asked whether they hold what no type says: past
/// them, one may.
const COPIED: usize = 1024;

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
    pub(super) assigned: Rc<[Store]>,
    /// Those that put an object where another may be read.
    pub(super) puts: Rc<[Store]>,
    /// The calls that may give an element of a list another place in it.
    moves: Rc<[Store]>,
    /// Each function that is called, and what it is given.
    pub(super) calls: Rc<[Invocation]>,
    /// The function that the guard is in, whose text the stores are placed in; none of the whole
    /// program.
    pub(super) around: Option<Node>,
    /// Whether what it reads or runs is told by the whole program alone.
    is_open: bool,
    /// Whether the guard is called again with other objects than its caller's.
    is_again: bool,
    /// Whether a function is run that nothing tells.
    is_untold: bool,
    /// Where a function of the guard's caller, or one that nothing tells, may be run.
    called: Rc<[Called]>,
    /// The guard, or `NIL` of the whole program.
    pub(super) key: Node,
}

/// Where a function is run that the guard's caller gave, or that nothing tells.
#[derive(Clone, Copy)]
pub(super) struct Called {
    pub(super) node: Node,
    /// The function whose text it is in.
    pub(super) owner: Node,
    /// As [`Store::first`].
    pub(super) first: i32,
    /// As [`Store::at`].
    pub(super) at: Option<Node>,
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
    /// None, where the function that this call of `map` is given takes an element from the list that
    /// it goes over before its turn.
    Taken(Node),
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
    /// What it may leave there that is missing.
    pub(super) lacks: Lacks,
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

/// `bound`, a place that `read` is run before, but the end of `read` where that is the end of what a
/// loop goes over that `read` is a part of: what is run past `read` there is no turn of the loop's.
fn past_no_header(ast: &Ast, read: Node, bound: i32) -> i32 {
    let mut at = read;
    while at.is_some() && at.end(ast) <= bound {
        let around = at.parent(ast);
        if around.is_some()
            && around.kind(ast) == SyntaxKind::ForOfStatement
            && around.expression(ast) == at
            && at.end(ast) == bound
        {
            return read.end(ast);
        }
        at = around;
    }
    bound
}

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

/// The statement or the body that `node` is evaluated in; what a loop goes over is evaluated before
/// it, but that the loop reads each element of `node` where it goes over that itself.
fn whole_of(ast: &Ast, node: Node) -> Node {
    let mut at = node;
    loop {
        let around = at.parent(ast);
        if around.kind(ast) == SyntaxKind::ForOfStatement
            && around.expression(ast) == at
            && past_casts(ast, at) != past_casts(ast, node)
        {
            return at;
        }
        // (What is spread is read where it is written: `[...xs, h()]`.)
        if matches!(
            around.kind(ast),
            SyntaxKind::SpreadAssignment | SyntaxKind::SpreadElement
        ) {
            return around;
        }
        if around.is_nil()
            || crate::ast::is_statement(ast, at)
            || crate::ast::is_function_like(ast, around)
        {
            return at;
        }
        at = around;
    }
}

/// Whether `store` stores an object that is made there.
fn is_made_there(ast: &Ast, store: &Store) -> bool {
    matches!(store.stored, Stored::Value(value) if matches!(
        past_casts(ast, value).kind(ast),
        SyntaxKind::ArrayLiteralExpression
            | SyntaxKind::NewExpression
            | SyntaxKind::ObjectLiteralExpression
    ))
}

/// The list that `made` goes over, where it is a call of `map`.
fn list_mapped(ast: &Ast, made: Node) -> Option<Node> {
    let is_one =
        made.kind(ast) == SyntaxKind::CallExpression && method_of(ast, made) == Some("map");
    is_one.then(|| skip_parentheses(ast, made.expression(ast)).expression(ast))
}

/// Whether the list that `made` makes has a hole where one that it copies has.
fn keeps_holes(ast: &Ast, made: Node) -> bool {
    made.kind(ast) == SyntaxKind::CallExpression
        && method_of(ast, made)
            .is_some_and(|method| matches!(method, "concat" | "map" | "slice" | "splice"))
}

impl Rules<'_, '_, '_> {
    /// What the member or the element that `node` reads, which is there, may have been given that
    /// is missing: by a store, by a cast on the way there, by a getter, by what its class gives it,
    /// or by a function of the caller's.
    pub(super) fn lacks_held(&mut self, node: Node, within: &Within) -> Lacks {
        let of = node.expression(self.ast);
        if self.is_string_value(of) {
            return Lacks::NONE;
        }
        let stores = self.stores_for(of, within);
        let place = self.place_read(node);
        let ty = self.type_of(node);
        let mut reading = self.reading((place, ty), of, node, (&stores, within));
        reading.index = match self.part_read(node) {
            Some(Part::Place(index)) => Some(index),
            _ => None,
        };
        let step = self.step_read(node);
        let lacks = self.lacks_stored(&stores, reading, (Some(of), Some(within)))
            | self.lacks_got(node, NAMES, within)
            | self.lacks_through(of, vec![step], within);
        let lacks = match (lacks, step) {
            (Lacks::EITHER, _) => return lacks,
            (_, Step::Member(name)) => lacks | self.lacks_of_field(of, name),
            _ => lacks,
        };
        lacks | self.lacks_past_call(node, Some(of), within)
    }

    /// What an element that `node` reads may be, which its type there does not say but that of its
    /// list does: a test told otherwise, and what is run past it may have given each another
    /// place (`xs.reverse()`).
    pub(super) fn lacks_moved(&mut self, node: Node, within: &Within) -> Lacks {
        let of = node.expression(self.ast);
        if node.kind(self.ast) != SyntaxKind::ElementAccessExpression {
            return self.lacks_moved_with(node, within);
        }
        let lacks = self
            .lacks_of_elements_by_type(of)
            .without(self.lacks_by_type(node));
        if !lacks.any() {
            return lacks;
        }
        let stores = self.stores_for(of, within);
        let reading = self.reading((Place::Element, None), of, node, (&stores, within));
        lacks.when(self.is_moved(&stores, reading))
    }

    /// [`Self::lacks_moved`], of a member that `node` reads of an element (`ys[0]!.r`).
    fn lacks_moved_with(&mut self, node: Node, within: &Within) -> Lacks {
        let ast = self.ast;
        let element = past_casts(ast, node.expression(ast));
        if element.kind(ast) != SyntaxKind::ElementAccessExpression {
            return Lacks::NONE;
        }
        let name = node.name(ast).text_name(ast);
        let declared = self
            .type_of(element)
            .and_then(|ty| self.type_there(ty))
            .and_then(|ty| self.member_type(ty, name));
        let Some(declared) = declared else {
            return Lacks::NONE;
        };
        let lacks = self.lacks_typed(declared).without(self.lacks_by_type(node));
        if !lacks.any() {
            return lacks;
        }
        let of = element.expression(ast);
        let stores = self.stores_for(of, within);
        let reading = self.reading((Place::Element, None), of, node, (&stores, within));
        lacks.when(self.is_moved(&stores, reading))
    }

    /// Whether the element that `reading` reads may have been given another place.
    pub(super) fn is_moved(&mut self, stores: &Stores, reading: Reading) -> bool {
        let reading = self.as_callers(stores, reading);
        let mut moves = stores.moves.iter();
        moves.any(|store| self.may_reach(store, &reading))
    }

    /// What the type of the list `of` says that an element of it may be.
    pub(super) fn lacks_of_elements_by_type(&mut self, of: Node) -> Lacks {
        self.type_of(of)
            .and_then(|list| self.elements_of(list))
            .map_or(Lacks::NONE, |(_, of_all)| self.lacks_typed(of_all))
    }

    /// What an element of the array `of` may be, though its type says not.
    pub(in crate::predicate_rules) fn lacks_of_elements(
        &mut self,
        of: Node,
        within: &Within,
    ) -> Lacks {
        let told = self.told_by_filter(of);
        if told == Lacks::EITHER {
            return Lacks::NONE;
        }
        let past = past_casts(self.ast, of);
        let kept = self.collection_of(past);
        let holder = kept.unwrap_or(of);
        let stores = self.stores_for(holder, within);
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
        let reading = self.reading((place, ty), holder, at, (&stores, within));
        let lacks = self.lacks_stored(&stores, reading, (Some(holder), Some(within)))
            | self.lacks_through(of, vec![Step::Element], within)
            | self.lacks_past_call(at, Some(holder), within);
        lacks.without(told)
    }

    /// [`Self::lacks_of_elements`], where a function is given each: one whose type is a type
    /// parameter's says nothing of it there, and is what the calls say.
    pub(in crate::predicate_rules) fn lacks_of_elements_given(
        &mut self,
        of: Node,
        within: &Within,
    ) -> Lacks {
        let ty = self
            .type_of(of)
            .and_then(|array| self.elements_of(array))
            .map(|(_, of_all)| of_all);
        self.lacks_of_elements(of, within)
            | ty.map_or(Lacks::NONE, |ty| self.lacks_at_calls(ty, of, within))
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

    /// What no element of `of` is, as what `filter` leaves of a list by a test of each
    /// (`ys.filter((y) => y !== undefined)`), itself or by a `const` that alone holds it.
    fn told_by_filter(&mut self, of: Node) -> Lacks {
        let ast = self.ast;
        let mut list = past_casts(ast, of);
        if let Some(symbol) = self.symbol_named(list) {
            let declaration = self.checker.sym(symbol).value_declaration;
            let Some(value) = self.value_of_const(symbol) else {
                return Lacks::NONE;
            };
            let value = past_casts(ast, value);
            // (Another may be put there since.)
            if value.kind(ast) != SyntaxKind::CallExpression
                || !self.is_only_gone_over(symbol, declaration)
            {
                return Lacks::NONE;
            }
            list = value;
        }
        self.told_by_test(list)
    }

    /// What the test of `list`, a call of `filter`, or of `find`, tells that no element which it leaves
    /// is.
    pub(super) fn told_by_test(&mut self, list: Node) -> Lacks {
        let ast = self.ast;
        if list.kind(ast) != SyntaxKind::CallExpression {
            return Lacks::NONE;
        }
        let callee = skip_parentheses(ast, list.expression(ast));
        let is_filter = callee.kind(ast) == SyntaxKind::PropertyAccessExpression
            && matches!(callee.name(ast).text(ast), "filter" | "find" | "findLast")
            && self.is_builtin_member(callee)
            && self.is_array_value(callee.expression(ast));
        let test = list
            .arguments(ast)
            .first()
            .map(|test| skip_parentheses(ast, test))
            .filter(|_| is_filter);
        let Some(test) = test.filter(|test| test.kind(ast) == SyntaxKind::ArrowFunction) else {
            return Lacks::NONE;
        };
        let (body, parameter) = (test.body(ast), test.parameters(ast).iter().next());
        let Some(parameter) = parameter.filter(|parameter| {
            !crate::ast::is_block(ast, body)
                && parameter.name(ast).kind(ast) == SyntaxKind::Identifier
                && parameter.initializer(ast).is_nil()
        }) else {
            return Lacks::NONE;
        };
        let symbol = parameter.symbol(ast);
        if self.checker.is_symbol_assigned(symbol) {
            return Lacks::NONE;
        }
        Lack::EACH
            .into_iter()
            .filter(|&lack| self.is_true_of_what_is(body, symbol, lack))
            .map(Lacks::only)
            .collect()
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
                        || self.is_mapped(used)
                        || read.kind(ast) == SyntaxKind::ForOfStatement
                })
    }

    /// Which of `lacks` what the read `node` reads may be where no test, or what is given there,
    /// on each way there tells otherwise: of a member or an element of what a name holds, where
    /// nothing that is run past the test may put what is missing there.
    ///
    /// Asked once, through at most `names` values given: while it is, what asks it again
    /// (`m.a = m.a`) is not told by it.
    pub(super) fn lacks_untold(
        &mut self,
        node: Node,
        names: usize,
        lacks: Lacks,
        within: &Within,
    ) -> Lacks {
        let asked = (node, names, lacks, within.clone());
        if let Some(&known) = self.writers.told.get(&asked) {
            return known;
        }
        self.writers.told.insert(asked.clone(), lacks);
        let mut left = Lacks::NONE;
        for lack in Lack::EACH {
            if lacks.has(lack) && !self.is_read_told(node, names, lack, within) {
                left = left | Lacks::only(lack);
            }
        }
        self.writers.told.insert(asked, left);
        left
    }

    /// Whether it is told that what `node` reads is not what `lack` is: before it, or before the
    /// `const` is given what it is read of (`const q = o as { r: string[] }`, past a test of
    /// `o.r`).
    fn is_read_told(&mut self, node: Node, names: usize, lack: Lack, within: &Within) -> bool {
        let ast = self.ast;
        let function = function_around(ast, node);
        let Some(part) = self.part_read(node) else {
            return false;
        };
        if function.is_nil() {
            return false;
        }
        if let Part::By(key) = part
            && self.checker.is_symbol_assigned(key)
            && !(self.is_stepped_here_alone(key) && self.is_whole_in(key, function))
        {
            return false;
        }
        let Some(mut between) = self.stores_that_undo(node, node, lack, within) else {
            return false;
        };
        let of = past_casts(ast, node.expression(ast));
        let mut read = (node, of);
        for _ in 0..NAMES {
            if self.is_told_there(read, (node, part, lack), &between, (names, within)) {
                return true;
            }
            // (By an index, another list may be read.)
            let value = self
                .symbol_named(read.1)
                .and_then(|symbol| self.value_of_const(symbol));
            let Some(value) = value.filter(|&value| {
                function_around(ast, value) == function
                    && matches!(
                        past_casts(ast, value).kind(ast),
                        SyntaxKind::Identifier
                            | SyntaxKind::PropertyAccessExpression
                            | SyntaxKind::ElementAccessExpression
                    )
            }) else {
                return false;
            };
            let value = past_casts(ast, value);
            let Some(more) = self.stores_that_undo(value, node, lack, within) else {
                return false;
            };
            between.extend(more);
            read = (value, value);
        }
        false
    }

    /// Whether it is told on each way to `from` that the part `part` of `of` is not what `lack`
    /// is, and is so still where `node` reads it.
    fn is_told_there(
        &mut self,
        (from, of): (Node, Node),
        (node, part, lack): (Node, Part, Lack),
        between: &[(Node, bool)],
        (names, within): (usize, &Within),
    ) -> bool {
        let ast = self.ast;
        let function = function_around(ast, from);
        // (What takes an element from an array puts another in its place.)
        let is_named = matches!(part, Part::Member(_));
        let row = if is_named {
            self.row_unasked(from, of, function)
        } else {
            self.row_of(from, of, function)
                .filter(|row| row.shorteners.is_empty() && row.hidden.is_empty())
        };
        let Some(row) = row else {
            return false;
        };
        let is_kept = is_named || self.is_kept_around(&row);
        self.is_told_before(from, is_kept, &mut |rules, passed| match passed {
            Passed::Test(test, outcome) => rules
                .tells_there(test, outcome, (What::Read(&row, part), lack))
                .then(|| rules.is_none_run_between(between, test, node)),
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
                        !rules.lacks_by_type(value).has(lack)
                            && names.checked_sub(1).is_some_and(|names| {
                                !rules.lacks_by(value, names, within).has(lack)
                            })
                    }
                    // (The write itself is no other's, and what its value runs is before it.)
                    && {
                        let others: Vec<(Node, bool)> = between
                            .iter()
                            .copied()
                            .filter(|&(one, _)| !is_node_descendant_of(ast, one, write))
                            .collect();
                        rules.is_none_run_between(&others, write, node)
                    };
                Some(is_there)
            }
            Passed::Given(target) => {
                let key = match part {
                    Part::By(key) => Some(key),
                    Part::Member(_) | Part::Place(_) => None,
                };
                row.root
                    .into_iter()
                    .chain(key)
                    .any(|name| rules.is_given_to(target, name))
                    .then_some(false)
            }
            Passed::Called(_) | Passed::Grown(_) | Passed::Case(_) => None,
        })
    }

    /// What may put what `lack` is where `from` reads, but into a new object, or another object in
    /// the place of one that it is read of: each where it is run, before `node`. None where that
    /// of one is not told.
    fn stores_that_undo(
        &mut self,
        from: Node,
        node: Node,
        lack: Lack,
        within: &Within,
    ) -> Option<Vec<(Node, bool)>> {
        let ast = self.ast;
        let mut found = Vec::new();
        let mut at = from;
        // (Of a name, what it holds is what it was given.)
        while is_access_expression(ast, at) {
            let of = at.expression(ast);
            let stores = self.stores_for(of, within);
            let place = self.place_read(at);
            let ty = self.type_of(at);
            // (By where `node` is: what is run past `from` may undo it too.)
            let bound = if at == from && from == node { at } else { node };
            let reading = self.reading((place, ty), of, bound, (&stores, within));
            let reading = self.as_callers(&stores, reading);
            if !self.pay(stores.puts.len() / 16) {
                return None;
            }
            let own = stores
                .missing
                .iter()
                .chain(stores.lacking.iter())
                .chain(stores.holes.iter())
                .filter(|store| at == from && store.lacks.has(lack));
            let moves = stores
                .moves
                .iter()
                .filter(|_| matches!(place, Place::Element | Place::Any));
            let puts = stores.puts.iter().filter(|_| at != from);
            for store in own.chain(moves).chain(puts) {
                let is_new = store.origin.is_made_by(store.into);
                if !is_new && self.may_reach(store, &reading) {
                    found.push((store.at?, false));
                }
            }
            if self.lacks_past_call(bound, Some(of), within).has(lack) {
                for called in stores.called.iter() {
                    found.push((called.at?, false));
                }
            }
            at = past_casts(ast, of);
        }
        Some(found)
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
        let is_other_element = store.index.is_some()
            && reading.index.is_some()
            && store.index != reading.index
            && store.held.is_some_and(|symbol| self.moves_nothing(symbol));
        // (One that the guard makes is of the run that made it; what a run stores into another
        // is there at the next, whatever its order.)
        let is_of_run = store.origin == reading.origin && matches!(store.origin, Origin::Made(_));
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
            && (is_of_pair || !self.is_into_another_kind(store, reading))
    }

    /// Whether what `store` is into is an array, and what `reading` reads of is not, or the other way.
    fn is_into_another_kind(&mut self, store: &Store, reading: &Reading) -> bool {
        self.types_into(store)
            .zip(reading.of)
            .is_some_and(|(into, of)| into.into_iter().all(|into| self.is_another_kind(into, of)))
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

    /// What `stores` may leave missing where `reading` reads of `of`, though its type says not.
    pub(super) fn lacks_stored(
        &mut self,
        stores: &Stores,
        reading: Reading,
        (of, within): (Option<Node>, Option<&Within>),
    ) -> Lacks {
        let said = reading.ty.map_or(Lacks::NONE, |ty| self.lacks_typed(ty));
        let is_read_as = self.as_callers(stores, reading);
        let mut lacks = Lacks::NONE;
        for store in stores.missing.iter() {
            if store.lacks.without(said).without(lacks).any()
                && self.may_reach(store, &is_read_as)
                && self.may_give(store, &is_read_as)
                && !self.is_into_another_literal(store, of, within)
            {
                lacks = lacks | store.lacks;
            }
        }
        (lacks | self.lacks_by_wider(stores, reading, (of, within))).without(said)
    }

    /// Whether `store` is of what a literal is written with, and the object that is read, `of` where a
    /// `within` is told, is one that other literals make.
    pub(super) fn is_into_another_literal(
        &mut self,
        store: &Store,
        of: Option<Node>,
        within: Option<&Within>,
    ) -> bool {
        let ast = self.ast;
        let is_literal = |node: Node| {
            matches!(
                node.kind(ast),
                SyntaxKind::ArrayLiteralExpression | SyntaxKind::ObjectLiteralExpression
            )
        };
        let Some(literal) = store.into.filter(|&into| is_literal(into)) else {
            return false;
        };
        let Some((of, within)) = of.zip(within) else {
            return false;
        };
        // (What a method makes holds what it copies: `xs.slice()`.)
        self.makers_of(of, within).is_some_and(|reached| {
            self.pay(reached.makers.len() / 16)
                && !reached.makers.is_empty()
                && reached
                    .makers
                    .iter()
                    .all(|&made| is_literal(made) && made != literal)
        }) && self.is_hiding(of, within) == Some(false)
    }

    /// Whether what `store` stores may be read where `reading` reads, by the types of both.
    fn may_give(&mut self, store: &Store, reading: &Reading) -> bool {
        if self.may_have_type(store.stored, reading.ty) {
            return true;
        }
        let is_one = self
            .types_into(store)
            .zip(reading.of)
            .is_none_or(|(into, of)| into.into_iter().any(|into| self.may_be_one(into, of)));
        is_one
            && self
                .type_stored(store.stored)
                .zip(reading.ty)
                .is_none_or(|(stored, read)| self.may_be_both(stored, read))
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
        !matches!(stored, Stored::Nothing | Stored::Taken(_))
            && (!holds_none || self.may_have_type(stored, ty))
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

    /// What a function that nothing tells, or one of the guard's caller, may have left where `read`
    /// reads of the object `of`, where one may be run before it: nothing of an object that none of
    /// them has.
    pub(super) fn lacks_past_call(
        &mut self,
        read: Node,
        of: Option<Node>,
        within: &Within,
    ) -> Lacks {
        // (What only its class writes is of any object of that.)
        if !self.is_run_before(read, within) || self.slot_read(past_casts(self.ast, read)).is_some()
        {
            return Lacks::NONE;
        }
        of.map_or(Lacks::EITHER, |of| self.lacks_in_reach(of, within))
    }

    /// Whether a function that nothing tells, or one of the guard's caller, may be run before `read`.
    fn is_run_before(&mut self, read: Node, within: &Within) -> bool {
        let stores = self.stores_of(within);
        if stores.called.is_empty() {
            return false;
        }
        if stores.around.is_none() {
            // (Of the whole program, those of the function that reads it.)
            let ast = self.ast;
            let around = outermost_of(ast, read);
            return around.is_some()
                && (!self.pay(stores.called.len() / 16)
                    || stores
                        .called
                        .iter()
                        .any(|called| outermost_of(ast, called.node) == around));
        }
        let first = stores.called.iter().map(|called| called.first).min();
        self.bound_of_read(read, Origin::Unknown, stores.around)
            .map(|bound| past_no_header(self.ast, read, bound))
            .is_none_or(|bound| first.is_some_and(|first| first < bound))
    }

    /// What such a function may have left in the object that `of` is, or in what that copies.
    fn lacks_in_reach(&mut self, of: Node, within: &Within) -> Lacks {
        let ast = self.ast;
        // Each list that one before it copies, with how many it is from the first, and whether only
        // a hole of it leaves one there.
        let mut left = vec![(of, NAMES, false)];
        let mut lacks = Lacks::NONE;
        while let Some((of, lists, is_hole)) = left.pop() {
            let most = if is_hole {
                Lacks::UNDEFINED
            } else {
                Lacks::EITHER
            };
            if !most.without(lacks).any()
                || self.is_string_value(of)
                || self.held_alone_by(past_casts(ast, of)).is_some()
            {
                continue;
            }
            let Some(reached) = self.reached_of(of, within) else {
                lacks = lacks | most;
                continue;
            };
            // (What a cast or a copy hid is there however the object is given on.)
            if self.is_hiding(of, within) == Some(true) && !self.is_named_alone(of, within) {
                lacks = lacks | most;
                continue;
            }
            for &made in &reached.makers {
                if is_hole && !keeps_holes(ast, made) {
                    continue;
                }
                let (Some(copied), Some(lists)) = (self.lists_copied(made), lists.checked_sub(1))
                else {
                    lacks = lacks | most;
                    continue;
                };
                // (A spread is read where it is written, and what a call copies once that is given
                // all else, `xs.concat(h())`.)
                let is_call = made.kind(ast) == SyntaxKind::CallExpression;
                for from in copied {
                    let read = if is_call { made } else { from };
                    if self.is_run_before(read, within) {
                        left.push((from, lists, is_hole));
                    }
                }
                // (What is taken from the list that `map` goes over leaves a hole, which no value of
                // that does.)
                let Some(list) = list_mapped(ast, made) else {
                    continue;
                };
                if self.is_by_other(made, within) && self.may_be_taken_from(list, made, within) {
                    lacks = lacks | Lacks::UNDEFINED;
                } else if self.is_run_before(made, within) {
                    left.push((list, lists, true));
                }
            }
        }
        lacks
    }

    /// Where the object that `of` is is made, where no such function has it, and each that writes
    /// it is told.
    fn reached_of(&mut self, of: Node, within: &Within) -> Option<Rc<Reached>> {
        let reached = self.makers_of(of, within)?;
        // (What another function of the program does with it is told by the whole program.)
        let is_told = !reached.is_shared || self.stores_for(of, within).around.is_none();
        is_told.then_some(reached)
    }

    /// Whether the object that `of` is, or what it copies, may hold what no type says; none where what
    /// it copies is not told. Asked once of a guard.
    pub(super) fn is_hiding(&mut self, of: Node, within: &Within) -> Option<bool> {
        let asked = (past_casts(self.ast, of), self.stores_of(within).key);
        if let Some(&known) = self.writers.hiding.get(&asked) {
            return known;
        }
        let is_one = self.find_whether_hiding(of, within);
        self.writers.hiding.insert(asked, is_one);
        is_one
    }

    fn find_whether_hiding(&mut self, of: Node, within: &Within) -> Option<bool> {
        let ast = self.ast;
        let key = self.stores_of(within).key;
        let mut met: FxHashSet<Node> = FxHashSet::default();
        let mut left = vec![of];
        let mut is_told = true;
        while let Some(of) = left.pop() {
            let past = past_casts(ast, of);
            if !met.insert(past) {
                continue;
            }
            match self.writers.hiding.get(&(past, key)) {
                Some(Some(false)) => continue,
                Some(&known) if known.is_some() => return known,
                _ => {}
            }
            let Some(reached) = self.makers_of(of, within) else {
                is_told = false;
                continue;
            };
            if reached.is_hiding || met.len() > COPIED || !self.pay(reached.makers.len()) {
                return Some(true);
            }
            left.extend(reached.copied.iter().copied());
            for &made in &reached.makers {
                left.extend(self.lists_copied(made).into_iter().flatten());
            }
        }
        is_told.then_some(false)
    }

    /// Whether what `of` is is seen without a walk: a module declares it, or it is made there, or what
    /// a `const` is given that nothing gives on.
    fn is_named_alone(&mut self, of: Node, within: &Within) -> bool {
        let ast = self.ast;
        let past = past_casts(ast, of);
        let guard = within.first().map(|&(guard, _)| guard);
        if let Some(made) = self.origin_of(past, guard).made()
            && get_containing_function(ast, made).is_nil()
        {
            return true;
        }
        let made = match self.symbol_named(past) {
            Some(symbol) => {
                let declaration = self.checker.sym(symbol).value_declaration;
                self.value_of_const(symbol)
                    .filter(|_| self.is_only_gone_over(symbol, declaration))
            }
            None => Some(past),
        };
        let Some(made) = made.map(|made| past_casts(ast, made)) else {
            return false;
        };
        // (`Object.assign(o, p)`, of no list, gives what it is given.)
        let is_new = match made.kind(ast) {
            SyntaxKind::NewExpression => self.is_collection(made),
            SyntaxKind::CallExpression => self.is_array_value(made),
            _ => true,
        };
        is_new && self.lists_copied(made).is_some()
    }

    /// Whether `made`, a call of `map`, is given a function that the guard's caller gave, or that
    /// nothing tells.
    fn is_by_other(&mut self, made: Node, within: &Within) -> bool {
        let stores = self.stores_of(within);
        self.pay(stores.called.len() / 16) && stores.called.iter().any(|called| called.node == made)
    }

    /// Whether the function that the call `map` of `list` is given may take an element from that:
    /// it is given the list, has it, or runs a function of the program that takes one.
    pub(super) fn may_be_taken_from(&mut self, list: Node, map: Node, within: &Within) -> bool {
        let ast = self.ast;
        let by = map.arguments(ast).first();
        // (The third is the list.)
        if !by.is_some_and(|by| self.takes_at_most(by, 2)) {
            return true;
        }
        let Some(reached) = self.reached_of(list, within) else {
            return true;
        };
        let around = function_around(ast, map);
        reached.is_shared
            || reached
                .takes
                .iter()
                .any(|&take| function_around(ast, take) != around)
    }

    /// Whether the use `used` of a list goes over it by `map` with a function that takes no list.
    fn is_mapped(&mut self, used: Node) -> bool {
        let ast = self.ast;
        if method_used(ast, used) != Some("map") {
            return false;
        }
        let by = used.parent(ast).parent(ast).arguments(ast).first();
        // (The third is the list.)
        by.is_some_and(|by| self.takes_at_most(by, 2))
    }

    /// The lists and the objects that `node` copies into a new list, `Map` or `Set`, or object;
    /// none where it makes no new one.
    fn lists_copied(&mut self, node: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::ArrayLiteralExpression => {
                let spreads = node.elements(ast).iter();
                let spreads = spreads.filter(|one| one.kind(ast) == SyntaxKind::SpreadElement);
                Some(spreads.map(|one| one.expression(ast)).collect())
            }
            SyntaxKind::ObjectLiteralExpression => {
                let spreads = node.properties(ast).iter();
                let spreads = spreads.filter(|one| one.kind(ast) == SyntaxKind::SpreadAssignment);
                Some(spreads.map(|one| one.expression(ast)).collect())
            }
            SyntaxKind::ClassDeclaration => Some(Vec::new()),
            SyntaxKind::NewExpression => {
                let is_given = self.is_collection(node) && node.argument_list(ast).is_some();
                Some(if is_given {
                    node.arguments(ast).iter().collect()
                } else {
                    Vec::new()
                })
            }
            SyntaxKind::CallExpression => {
                let callee = skip_parentheses(ast, node.expression(ast));
                if callee.kind(ast) != SyntaxKind::PropertyAccessExpression
                    || !self.is_builtin_member(callee)
                {
                    return None;
                }
                let of = callee.expression(ast);
                let method = callee.name(ast).text(ast);
                if self.is_global(skip_parentheses(ast, of)) {
                    // (What the function of `Array.from` gives is no copy.)
                    let is_by = method == "from" && node.arguments(ast).len() > 1;
                    let given = usize::from(!is_by && !matches!(method, "keys" | "of" | "parse"));
                    return Some(node.arguments(ast).iter().take(given).collect());
                }
                match method {
                    // (What the function gives is asked of as such.)
                    "flatMap" | "map" => Some(Vec::new()),
                    "concat" => Some(node.arguments(ast).iter().chain([of]).collect()),
                    "entries" | "keys" | "split" | "toArray" | "values" => Some(vec![of]),
                    // (Others are the list itself, or what it holds.)
                    _ => NEW_COPIES.contains(&method).then(|| vec![of]),
                }
            }
            _ => None,
        }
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
            Stored::Nothing | Stored::Taken(_) | Stored::HoleOf(_) => None,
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
            Origin::Made(made) | Origin::Older(made) => {
                get_containing_function(self.ast, made).is_some()
            }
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
    pub(super) fn stores_of_program(&mut self) -> Stores {
        // (Whether the types are kept is asked first, which asks for these too: what is told of
        // them does not depend on which guard asks.)
        self.are_types_kept();
        if let Some(known) = self.writers.stores.get(&Node::NIL) {
            return known.clone();
        }
        self.of_program(|rules| rules.stores_asked(Node::NIL, None, None))
    }

    /// What `asks` tells of the whole program: what was told of a guard is not told of that, nor the
    /// other way.
    pub(super) fn of_program<T>(&mut self, asks: impl FnOnce(&mut Self) -> T) -> T {
        if self.writers.is_whole {
            return asks(self);
        }
        self.writers.is_whole = true;
        let missing = std::mem::take(&mut self.writers.missing);
        let told = std::mem::take(&mut self.writers.told);
        let marked = std::mem::take(&mut self.writers.marked);
        let apart = self.writers.apart.take();
        let asked = std::mem::take(&mut self.writers.asked_returns);
        let is_assumed = std::mem::take(&mut self.writers.is_assumed);
        let answer = asks(self);
        self.writers.missing = missing;
        self.writers.told = told;
        self.writers.marked = marked;
        self.writers.apart = apart;
        self.writers.asked_returns = asked;
        self.writers.is_assumed = is_assumed;
        self.writers.is_whole = false;
        answer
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
        let ast = self.ast;
        let search = self.all_stores_of(around, guard);
        // (What a caller gives is, in the whole program, what any of its functions made.)
        let is_again =
            search.is_untold || guard.is_none_or(|guard| self.is_called_again(guard, &search));
        let Search {
            stores: mut left,
            calls,
            is_untold,
            reads_outside,
            called,
            moves,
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
                        && !store.origin.is_made_by(store.into)
                        && (store.into.is_some() || store.place == Place::Any)
                })
                .copied()
                .collect(),
            puts: self.puts_of(&left),
            moves: moves.into(),
            calls: calls.into(),
            around,
            is_open: is_untold || reads_outside,
            is_again,
            is_untold,
            called: called.into(),
            key,
        };
        self.writers.keep_stores(key, &found);
        found.held_as = self.held_as_of(&left);
        found.lacking = self.lacking_of(&left, guard);
        found.holes = self.holes_of(&left, &found.calls);
        self.writers.keep_stores(key, &found);
        for round in 0..=ROUNDS {
            let mut has_more = false;
            for store in &mut left {
                // (What is made where it is stored is there, however many rounds it takes.)
                if store.lacks == Lacks::EITHER || is_made_there(ast, store) {
                    continue;
                }
                let lacks = if round == ROUNDS {
                    Lacks::EITHER
                } else {
                    store.lacks | self.lacks_store(store, guard, &found.missing)
                };
                has_more |= lacks != store.lacks;
                store.lacks = lacks;
            }
            if !has_more {
                break;
            }
            let missing = left.iter().filter(|store| store.lacks.any());
            found.missing = missing.copied().collect();
            self.writers.keep_stores(key, &found);
            // (What was told of a value was told by what was known of the others.)
            self.forget_what_is_there();
        }
        found
    }

    /// Whether `guard` is called by itself, or by what it runs, with an object that is not the
    /// one that it was given there.
    fn is_called_again(&mut self, guard: Node, search: &Search) -> bool {
        let ast = self.ast;
        search.calls.iter().any(|run| {
            let arguments = &run.arguments;
            run.function == guard
                && (arguments.is_empty()
                    || arguments.iter().enumerate().any(|(at, &argument)| {
                        let own = guard.parameters(ast).iter().nth(at);
                        !self.is_primitive_value(argument)
                            && !own.is_some_and(|own| self.is_name_of(argument, own.symbol(ast)))
                    }))
        })
    }

    /// What `store` may store that is missing though its type says not, where `found` do.
    fn lacks_store(&mut self, store: &Store, guard: Option<Node>, found: &[Store]) -> Lacks {
        let ast = self.ast;
        let value = match store.stored {
            Stored::Typed(target) => {
                let is_null = self
                    .type_of(target)
                    .is_none_or(|ty| self.lacks_typed(ty).null || self.is_untold_type(ty));
                return Lacks::UNDEFINED | Lacks::NULL.when(is_null);
            }
            // (`wider` asks of it.)
            Stored::Nothing | Stored::Taken(_) => return Lacks::NONE,
            Stored::Value(value)
            | Stored::ElementOf(value)
            | Stored::EachOf(value)
            | Stored::HoleOf(value)
            | Stored::Member(value, _) => value,
        };
        let mut functions = match guard {
            Some(guard) => vec![(guard, Given::THERE)],
            None => Vec::new(),
        };
        let mut function = get_containing_function(ast, value);
        while function.is_some() {
            if Some(function) != guard {
                let given = self.given_by(function, found);
                functions.push((function, given));
            }
            function = get_containing_function(ast, function);
        }
        if functions.is_empty() {
            functions.push((Node::NIL, Given::THERE));
        }
        let within = Within::of(functions);
        match store.stored {
            Stored::ElementOf(of) if matches!(store.place, Place::Parameter(..)) => {
                self.lacks_of_elements_given(of, &within)
            }
            Stored::ElementOf(of) => self.lacks_of_elements(of, &within),
            Stored::EachOf(of) => self.lacks_of_each(of, &within),
            Stored::HoleOf(of) => Lacks::UNDEFINED.when(self.may_have_a_hole(of, &within)),
            Stored::Member(of, name) => self.lacks_of_member(of, name, &within),
            _ => {
                let parameter = match store.place {
                    Place::Parameter(of, Some(at)) if of != Node::NIL => {
                        of.parameters(ast).iter().nth(at)
                    }
                    _ => None,
                };
                self.lacks_given(value, parameter, NAMES, &within)
            }
        }
    }

    /// What `found` give the parameters of `function` that may be missing.
    fn given_by(&mut self, function: Node, found: &[Store]) -> Given {
        let ast = self.ast;
        let mut given = Given::THERE;
        for store in found {
            match store.place {
                Place::Parameter(of, at) if of == function => match at {
                    Some(at) => given.add(at, store.lacks),
                    None => given = given | Given::each(store.lacks),
                },
                // (Any function whose parameter may be such a value.)
                Place::Parameter(of, _) if of == Node::NIL => {
                    let parameters: Vec<Node> = function.parameters(ast).iter().collect();
                    for (at, parameter) in parameters.into_iter().enumerate() {
                        let symbol = parameter.symbol(ast);
                        let may_be = symbol == SymbolId::NIL || {
                            let ty = self.checker.get_type_of_symbol(symbol);
                            self.may_have_type(store.stored, Some(ty))
                        };
                        given.add(at, store.lacks.when(may_be));
                    }
                }
                _ => {}
            }
        }
        given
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

    /// What a member of the object `of`, whichever, may be that its type does not say.
    fn lacks_of_each(&mut self, of: Node, within: &Within) -> Lacks {
        let stores = self.stores_for(of, within);
        let ty = self.type_of(of).and_then(|ty| self.type_of_each(ty));
        let at = whole_of(self.ast, of);
        let reading = self.reading((Place::Any, ty), of, at, (&stores, within));
        self.lacks_stored(&stores, reading, (Some(of), Some(within)))
            | self.lacks_through(of, vec![Step::Element], within)
            | self.lacks_past_call(at, Some(of), within)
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
