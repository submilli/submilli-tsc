//! The search for where a guard, and what it runs, stores a value (PRF-245, D-1566;
//! PRF-249, D-1637): each literal, assignment, call, copy and spread that puts one in a
//! member or an element, or gives one to a parameter, with the first place in the guard's text
//! where it may be run. What is run that no call shows is searched too: a getter, a setter,
//! what makes an object a primitive, and what an iterable of the program's gives.
//!
//! What it does not own: which of them may be what is read (`stored`), and which object each
//! is into (`origins`).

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

use super::bounds::{Held, outermost_of, root_of};
use super::generics::Invocation;
use super::lacks::Lacks;
use super::least::{is_plain_parameter, stepped};
use super::origins::Origin;
use super::parts::part_taken;
use super::place_of;
use super::stored::{Called, Place, Store, Stored};
use super::wider::is_written_on;
use crate::ast::{
    Ast, for_each_return_statement, get_class_extends_heritage_element, get_containing_function,
    get_source_file_of_node, is_access_expression, is_assignment_expression, is_assignment_target,
    is_block, is_class_like, is_function_like, is_node_descendant_of,
    is_parameter_property_declaration, skip_parentheses,
};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{past_casts, uses_of, write_of};
use crate::predicate_rules::writers::members_assigned;
use crate::prelude::{Name, Node, SignatureKind, SymbolId, SyntaxKind, TypeFlags, TypeId};

/// The classes, each the base of the one before it, that a constructor is looked for in.
pub(super) const NESTED: usize = 16;

/// The members that an operator, a loop or a function of the library runs of an object.
const RUN_UNSEEN: &[&str] = &["iterator", "next", "toJSON", "toString", "valueOf"];

/// The methods of an array that give its elements other places in it.
const MOVES: &[&str] = &[
    "copyWithin",
    "reverse",
    "shift",
    "sort",
    "splice",
    "unshift",
];

/// The functions of the program that are run with no call.
#[derive(Default)]
pub(in crate::predicate_rules) struct Implicit {
    pub(super) getters: FxHashMap<Name, Vec<Node>>,
    setters: FxHashMap<Name, Vec<Node>>,
    /// Those of [`RUN_UNSEEN`], and of a computed name.
    others: Vec<Node>,
}

impl Implicit {
    /// The setters of the name `name`, or of any.
    pub(super) fn setters_of(&self, name: Option<Name>) -> Vec<Node> {
        all_of(&self.setters, name)
    }

    pub(super) fn has_setters(&self) -> bool {
        !self.setters.is_empty()
    }

    /// Whether there is a getter or a setter of the name `name`, or of any.
    pub(super) fn has_accessor(&self, name: Option<Name>) -> bool {
        name.map_or_else(
            || !self.getters.is_empty() || !self.setters.is_empty(),
            |name| self.getters.contains_key(&name) || self.setters.contains_key(&name),
        )
    }

    /// What is run by an operator, a loop or a function of the library: the functions, or the
    /// members that hold one.
    pub(super) fn others(&self) -> &[Node] {
        &self.others
    }

    /// The getters that a copy of an object runs: those of an object literal, which the object
    /// has itself.
    fn getters_copied(&self, ast: &Ast) -> Vec<Node> {
        let mut all = self.getters_of(None);
        all.retain(|getter| getter.parent(ast).kind(ast) == SyntaxKind::ObjectLiteralExpression);
        all
    }

    /// The getters of the name `name`, or of any.
    pub(super) fn getters_of(&self, name: Option<Name>) -> Vec<Node> {
        all_of(&self.getters, name)
    }
}

/// Those of `members` of the name `name`, or of any.
fn all_of(members: &FxHashMap<Name, Vec<Node>>, name: Option<Name>) -> Vec<Node> {
    match name {
        Some(name) => members.get(&name).cloned().unwrap_or_default(),
        None => {
            let mut all: Vec<Node> = members.values().flatten().copied().collect();
            all.sort_unstable();
            all
        }
    }
}

/// What the search of a guard, or of the whole program, found.
#[derive(Default)]
pub(super) struct Search {
    pub(super) stores: Vec<Store>,
    /// Each function that is called, and what it is given.
    pub(super) calls: Vec<Invocation>,
    /// Whether a function is run that no name or class tells, and that no caller of the guard
    /// gave it.
    pub(super) is_untold: bool,
    /// Whether something is read that a module declares, or of a `this`.
    pub(super) reads_outside: bool,
    /// Where a function is run that the guard's caller gave, or that nothing tells.
    pub(super) called: Vec<Called>,
    /// The calls that may give an element of a list another place in it.
    pub(super) moves: Vec<Store>,
    /// The guard, or none of the whole program.
    guard: Option<Node>,
    functions: Vec<Node>,
    /// Each function that is run by another, and where that is in its text.
    runs: Vec<(Node, Node, i32)>,
    /// The function that is read, and where in it.
    owner: Node,
    at: i32,
    node: Node,
    /// Whether that is in its own flow, and no function's within it.
    is_own: bool,
    /// The calls of a parameter of a function of the program (`g(x)`), which each call of that says.
    handed: Vec<Handed>,
    /// Whether a call makes one of pairs, whose elements are its members then.
    of_entries: bool,
    /// As `of_entries`, a `Map`.
    of_pairs: bool,
}

/// A call of what a function of the program is given.
#[derive(Clone)]
struct Handed {
    /// The function, and the place of the parameter in it.
    function: Node,
    place: usize,
    call: Node,
    arguments: Rc<[Node]>,
    /// As those of [`Search`], where the call is.
    node: Node,
    owner: Node,
    at: i32,
    is_own: bool,
}

impl Search {
    /// A store of `stored` at `place`, where the search is.
    fn found(&self, place: Place, stored: Stored) -> Store {
        Store {
            place,
            stored,
            origin: Origin::Unknown,
            held: None,
            into: None,
            target: None,
            index: None,
            owner: self.owner,
            first: self.at,
            at: None,
            lacks: Lacks::NONE,
        }
    }

    /// Notes that a function is run that nothing tells, or (`is_callers`) one of the caller's.
    fn run_other(&mut self, ast: &Ast, is_callers: bool) {
        // (What a call is written on is evaluated before it: `[...xs].map(p)`.)
        let first = if self.at > 0 && self.node.kind(ast) == SyntaxKind::CallExpression {
            self.node.expression(ast).end(ast)
        } else {
            self.at
        };
        self.called.push(Called {
            node: self.node,
            owner: self.owner,
            first,
            at: Some(self.node).filter(|_| self.is_own),
        });
        self.is_untold |= !is_callers;
    }

    /// Notes that `call`, where the search is, runs with `arguments` what `function` is given at
    /// `place` (`NIL`: that something does).
    fn hand(&mut self, (function, place): (Node, usize), call: Node, arguments: Rc<[Node]>) {
        self.handed.push(Handed {
            function,
            place,
            call,
            arguments,
            node: self.node,
            owner: self.owner,
            at: self.at,
            is_own: self.is_own,
        });
    }

    /// Puts the search where `handed` is.
    const fn go_to(&mut self, handed: &Handed) {
        self.node = handed.node;
        self.owner = handed.owner;
        self.at = handed.at;
        self.is_own = handed.is_own;
    }

    fn run(&mut self, ast: &Ast, function: Node, at: i32) {
        // (One that is written in the function that is searched is searched with it.)
        if !is_node_descendant_of(ast, function, self.owner) {
            self.functions.push(function);
        }
        self.runs.push((self.owner, function, at));
    }
}

/// Whether `node` reads a `this` anywhere in it.
fn holds_this(ast: &Ast, node: Node) -> bool {
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        if node.kind(ast) == SyntaxKind::ThisKeyword {
            return true;
        }
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
    }
    false
}

/// Whether an operator, a loop or a function of the library may run the member `member`, by its name.
pub(super) fn is_run_unseen(ast: &Ast, member: Node) -> bool {
    let name = member.name(ast);
    match name.kind(ast) {
        SyntaxKind::Identifier | SyntaxKind::StringLiteral => RUN_UNSEEN.contains(&name.text(ast)),
        // (`[Symbol.toPrimitive]`.)
        SyntaxKind::ComputedPropertyName => {
            is_access_expression(ast, skip_parentheses(ast, name.expression(ast)))
        }
        _ => false,
    }
}

/// The values that `function` gives back.
pub(super) fn given_back(ast: &Ast, function: Node) -> Vec<Node> {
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

/// What the argument `argument` stores: itself, or each element of what is spread.
fn stored_as(ast: &Ast, argument: Node) -> Stored {
    if argument.kind(ast) == SyntaxKind::SpreadElement {
        Stored::ElementOf(argument.expression(ast))
    } else {
        Stored::Value(argument)
    }
}

/// Whether the member `member` of an object literal is written again past it, so that it
/// stores nothing: `{ ...p, a: e }`, for the `a` of `p`.
fn is_written_again(ast: &Ast, member: Node, name: Name) -> bool {
    member
        .parent(ast)
        .properties(ast)
        .iter()
        .skip_while(|&one| one != member)
        .skip(1)
        .any(|one| {
            one.kind(ast) != SyntaxKind::SpreadAssignment
                && place_of_member(ast, one) == Place::named(ast, name)
        })
}

/// Whether `node`, a function or a member of a class, may be run before its place in the text.
fn is_hoisted(ast: &Ast, node: Node) -> bool {
    is_class_like(ast, node)
        || is_function_like(ast, node)
            && !matches!(
                node.kind(ast),
                SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
            )
}

impl Rules<'_, '_, '_> {
    /// The functions of the program that are run with no call.
    pub(super) fn implicit(&mut self) -> Rc<Implicit> {
        if let Some(known) = &self.writers.implicit {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let mut found = Implicit::default();
        let mut stack: Vec<Node> = self.files.roots().collect();
        while let Some(node) = stack.pop() {
            let kind = node.kind(ast);
            if matches!(kind, SyntaxKind::GetAccessor | SyntaxKind::SetAccessor) {
                // (One that a type declares has none.)
                if node.body(ast).is_nil() {
                    continue;
                }
                let symbol = node.symbol(ast);
                let name = self.checker.sym(symbol).name;
                let accessors = if kind == SyntaxKind::GetAccessor {
                    &mut found.getters
                } else {
                    &mut found.setters
                };
                accessors.entry(name).or_default().push(node);
            } else if matches!(
                kind,
                SyntaxKind::MethodDeclaration
                    | SyntaxKind::PropertyAssignment
                    | SyntaxKind::PropertyDeclaration
            ) {
                let is_one = is_run_unseen(ast, node);
                let held = match kind {
                    SyntaxKind::MethodDeclaration => node,
                    _ if node.initializer(ast).is_nil() => Node::NIL,
                    _ => skip_parentheses(ast, node.initializer(ast)),
                };
                if is_one && held.is_some() && is_function_like(ast, held) {
                    found.others.push(held);
                }
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
        let found = Rc::new(found);
        self.writers.implicit = Some(Rc::clone(&found));
        found
    }

    /// Each place where the function `around` of the guard `guard`, or what it runs, stores a
    /// value; of the whole program, where there is none.
    pub(super) fn all_stores_of(&mut self, around: Option<Node>, guard: Option<Node>) -> Search {
        let ast = self.ast;
        let implicit = self.implicit();
        let mut search = Search {
            guard,
            ..Search::default()
        };
        search.functions = match around {
            Some(around) => {
                // (Where each is run is not told.)
                for &member in &implicit.others {
                    search.runs.push((Node::NIL, member, 0));
                }
                let mut functions = implicit.others.clone();
                functions.push(around);
                functions
            }
            None => self.files.roots().collect(),
        };
        let mut met: FxHashSet<Node> = FxHashSet::default();
        let mut handed: FxHashSet<(Node, bool, Option<Node>)> = FxHashSet::default();
        loop {
            while let Some(function) = search.functions.pop() {
                if met.insert(function) && self.pay_walk(function) {
                    self.stores_in(function, &mut search);
                }
            }
            // (What a function is given is told once each call of it is.)
            if !self.run_handed(around, &mut handed, &mut search) {
                break;
            }
        }
        // (What a pair holds is then of the object, or the `Map`, that is made of pairs.)
        for (is_one, place) in [
            (search.of_entries, Place::Any),
            (search.of_pairs, Place::Kept),
        ] {
            let elements = search
                .stores
                .iter()
                .filter(|store| is_one && store.place == Place::Element && store.held.is_none());
            let given: Vec<Store> = elements
                .map(|&store| Store {
                    owner: store.owner,
                    first: store.first,
                    ..search.found(place, store.stored)
                })
                .collect();
            search.stores.extend(given);
        }
        place_in_text(&mut search, around);
        search
    }

    /// Adds to `search` what each node of `function` stores, and what it runs.
    fn stores_in(&mut self, function: Node, search: &mut Search) {
        let ast = self.ast;
        search.owner = function;
        // Each node, with whether it may be run before its place, and whether in the function's own
        // flow.
        let mut stack = vec![(function, false, true)];
        while let Some((node, is_early, is_own)) = stack.pop() {
            search.at = if is_early { 0 } else { node.pos(ast) };
            search.is_own = is_own;
            search.node = node;
            self.stores_at(node, search);
            let is_early = is_early || node != function && is_hoisted(ast, node);
            let is_own = is_own
                && (node == function
                    || !is_function_like(ast, node) && !is_class_like(ast, node)
                    || is_function_like(ast, node) && self.is_run_where_written(node));
            node.for_each_child(ast, |child| {
                stack.push((child, is_early, is_own));
                false
            });
        }
    }

    /// Whether `node` is a function whose flow is that of the one around it.
    fn is_run_where_written(&self, node: Node) -> bool {
        super::function_around(self.ast, node.parent(self.ast))
            == super::function_around(self.ast, first_within(self.ast, node))
    }

    /// Adds to `search` what `node` itself stores, and what it runs.
    fn stores_at(&mut self, node: Node, search: &mut Search) {
        let ast = self.ast;
        self.find_read(node, search);
        self.run_getters(node, search);
        if self.runs_unseen(node) {
            search.run_other(ast, true);
        }
        match node.kind(ast) {
            SyntaxKind::DeleteExpression => {
                let target = skip_parentheses(ast, node.expression(ast));
                if is_access_expression(ast, target) {
                    self.store_in(target, node, Stored::Nothing, search);
                }
            }
            SyntaxKind::SpreadAssignment => {
                let into = node.parent(ast);
                let from = node.expression(ast);
                let origin = self.made_at(into, search.guard);
                self.stores_copied(from, search, |place, stored, search| {
                    let is_gone = matches!(place, Place::Member(name)
                        if is_written_again(ast, node, name));
                    if !is_gone {
                        let store = Store {
                            origin,
                            into: Some(into),
                            ..search.found(place, stored)
                        };
                        search.stores.push(store);
                    }
                });
            }
            SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment => {
                let value = if node.kind(ast) == SyntaxKind::PropertyAssignment {
                    node.initializer(ast)
                } else {
                    node.name(ast)
                };
                let into = node.parent(ast);
                let store = Store {
                    origin: self.made_at(into, search.guard),
                    held: self.held_alone_as(into),
                    into: Some(into),
                    ..search.found(place_of_member(ast, node), Stored::Value(value))
                };
                search.stores.push(store);
            }
            SyntaxKind::PropertyDeclaration if node.initializer(ast).is_some() => {
                let value = Stored::Value(node.initializer(ast));
                search
                    .stores
                    .push(search.found(place_of_member(ast, node), value));
            }
            SyntaxKind::ArrayLiteralExpression if !is_assignment_target(ast, node) => {
                self.stores_of_elements(node, search);
            }
            SyntaxKind::BinaryExpression if is_assignment_expression(ast, node, false) => {
                self.stores_assigned(node, search);
            }
            // (`v.length++` leaves a hole.)
            SyntaxKind::PrefixUnaryExpression | SyntaxKind::PostfixUnaryExpression => {
                if let Some((target, ..)) = stepped(ast, node) {
                    self.store_in(target, node, Stored::Typed(target), search);
                }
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
                    self.store_in(target, node, stored, search);
                }
            }
            _ => {}
        }
    }

    /// Adds to `search` the elements of the array literal `node`.
    fn stores_of_elements(&mut self, node: Node, search: &mut Search) {
        let ast = self.ast;
        let held = self.held_alone_as(node);
        let mut is_past_spread = false;
        for (index, element) in node.elements(ast).iter().enumerate() {
            is_past_spread |= element.kind(ast) == SyntaxKind::SpreadElement;
            if element.kind(ast) == SyntaxKind::OmittedExpression {
                continue;
            }
            let store = Store {
                origin: self.made_at(node, search.guard),
                held,
                into: Some(node),
                index: Some(index).filter(|_| !is_past_spread),
                ..search.found(Place::Element, stored_as(ast, element))
            };
            search.stores.push(store);
        }
    }

    /// Adds to `search` whether the name or the `this` that `node` is starts from what a
    /// module declares, or a class: any code may have stored there.
    fn find_read(&mut self, node: Node, search: &mut Search) {
        let ast = self.ast;
        if search.reads_outside {
            return;
        }
        search.reads_outside = match node.kind(ast) {
            SyntaxKind::ThisKeyword => true,
            SyntaxKind::Identifier if self.checker.typed_facts().expression(node).is_some() => {
                !self.is_known_name(node)
            }
            _ => false,
        };
    }

    /// Whether the name `node` holds what the guard, or what it runs, gives it, or what no
    /// code writes: a function, a class or an enum, and a number or a text that a module
    /// declares.
    fn is_known_name(&mut self, node: Node) -> bool {
        let ast = self.ast;
        // (The name of an exported class is, in its own module, a symbol without the declaration.)
        let symbol = self.held_symbol(node);
        let symbol = self
            .checker
            .get_export_symbol_of_value_symbol_if_exported(symbol);
        let declaration = self.checker.sym(symbol).value_declaration;
        declaration.is_nil()
            || get_containing_function(ast, declaration).is_some()
            || self.is_prelude_symbol(symbol)
            || matches!(
                declaration.kind(ast),
                SyntaxKind::EnumDeclaration | SyntaxKind::Parameter
            )
            || is_class_like(ast, declaration) && !is_of_static_member(ast, node)
            || self.function_held(symbol).is_some()
            || self.is_primitive_value(node)
    }

    /// Adds to `search` the getters that the read `node` may run.
    fn run_getters(&mut self, node: Node, search: &mut Search) {
        let implicit = self.implicit();
        if implicit.getters.is_empty() {
            return;
        }
        for getter in self.getters_run_by(node, &implicit) {
            search.run(self.ast, getter, search.at);
        }
    }

    /// The getters of the program that the read `node` may run.
    pub(super) fn getters_run_by(&mut self, node: Node, implicit: &Implicit) -> Vec<Node> {
        let ast = self.ast;
        match node.kind(ast) {
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                let of = node.expression(ast);
                let (name, is_known) = self.checker.get_accessed_property_name(node);
                // (`o.a = e` reads no `a`.)
                let is_written = write_of(ast, node).is_some_and(|write| {
                    write.kind(ast) == SyntaxKind::BinaryExpression
                        && write.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                });
                if is_written || !is_known && (self.is_array_value(of) || self.is_string_value(of))
                {
                    return Vec::new();
                }
                let mut getters = implicit.getters_of(Some(name).filter(|_| is_known));
                if let Some(ty) = self.type_of(node) {
                    // (One of another type is of another object.)
                    getters.retain(|getter| {
                        let given = self.checker.get_type_of_symbol(getter.symbol(ast));
                        self.is_of(given, ty) || self.is_of(ty, given)
                    });
                }
                if !is_known {
                    self.keep_those_of(&mut getters, of);
                }
                getters
            }
            SyntaxKind::BindingElement
                if node.parent(ast).kind(ast) == SyntaxKind::ObjectBindingPattern =>
            {
                match part_taken(ast, node) {
                    Some((name, _)) => implicit.getters_of(Some(name)),
                    None if node.dot_dot_dot_token(ast).is_some() => implicit.getters_copied(ast),
                    None => implicit.getters_of(None),
                }
            }
            SyntaxKind::SpreadAssignment => implicit.getters_copied(ast),
            // (`({ n: a } = c)`.)
            SyntaxKind::PropertyAssignment | SyntaxKind::ShorthandPropertyAssignment
                if is_assignment_target(ast, node.parent(ast)) =>
            {
                match place_of_member(ast, node) {
                    Place::Member(name) => implicit.getters_of(Some(name)),
                    Place::Any => implicit.getters_of(None),
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        }
    }

    /// Keeps of `getters` those whose object `of` may be, by the types of both.
    fn keep_those_of(&mut self, getters: &mut Vec<Node>, of: Node) {
        let ast = self.ast;
        let Some(of) = self.type_of(of) else {
            return;
        };
        let mut known: FxHashMap<Node, bool> = FxHashMap::default();
        getters.retain(|getter| {
            let holder = getter.parent(ast);
            if let Some(&may_be) = known.get(&holder) {
                return may_be;
            }
            let ty = if is_class_like(ast, holder) {
                Some(self.checker.get_declared_type_of_symbol(holder.symbol(ast)))
            } else {
                self.type_of(holder)
            };
            let may_be = ty.is_none_or(|ty| self.is_of(ty, of) || self.is_of(of, ty));
            known.insert(holder, may_be);
            may_be
        });
    }

    /// The names of the members of the object `from` that a copy of it stores.
    pub(super) fn names_copied(&mut self, from: Node) -> Vec<Name> {
        let mut names: Vec<Name> = Vec::new();
        let Some(ty) = self.type_of(from) else {
            return names;
        };
        for part in self.parts_of(ty, TypeFlags::UNION) {
            // (Of `null` and `undefined`, nothing is copied.)
            if self.checker.ty(part).flags.intersects(TypeFlags::PRIMITIVE) {
                continue;
            }
            for member in self.checker.get_properties_of_type(part).to_vec() {
                let name = self.checker.sym(member).name;
                if !self.is_prelude_symbol(member) && !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }

    /// Gives `add` each member of the object `from` that a copy of it stores: by its name, and
    /// those that an index signature tells of.
    fn stores_copied(
        &mut self,
        from: Node,
        search: &mut Search,
        mut add: impl FnMut(Place, Stored, &mut Search),
    ) {
        let ast = self.ast;
        let Some(ty) = self.type_of(from) else {
            return;
        };
        for part in self.parts_of(ty, TypeFlags::UNION) {
            if self.checker.ty(part).flags.intersects(TypeFlags::PRIMITIVE) {
                continue;
            }
            if !self
                .checker
                .get_index_infos_of_type(part)
                .to_vec()
                .is_empty()
                || self.elements_of(part).is_some()
            {
                add(Place::Any, Stored::EachOf(from), search);
            }
        }
        for name in self.names_copied(from) {
            add(Place::named(ast, name), Stored::Member(from, name), search);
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
            self.store_in(target, write, stored, search);
        }
    }

    /// Adds to `search` that `write` gives `stored` to `target`, where that is a member or an
    /// element, and to each setter of a class of the program that is named so.
    fn store_in(&mut self, target: Node, write: Node, stored: Stored, search: &mut Search) {
        let ast = self.ast;
        if !is_access_expression(ast, target) {
            return;
        }
        let into = past_casts(ast, target.expression(ast));
        let place = self.place_read(target);
        let store = Store {
            origin: self.origin_of(into, search.guard),
            held: self.held_alone_by(into),
            into: Some(target.expression(ast)),
            target: Some(target),
            at: Some(write).filter(|_| search.is_own),
            ..search.found(place, stored)
        };
        search.stores.push(store);
        self.run_setters(place, stored, search);
    }

    /// Adds to `search` each setter of the program that a store of `stored` at `place` may run.
    fn run_setters(&mut self, place: Place, stored: Stored, search: &mut Search) {
        let ast = self.ast;
        let name = match place {
            Place::Member(name) => Some(name),
            Place::Any => None,
            _ => return,
        };
        if matches!(stored, Stored::Nothing) {
            return;
        }
        for setter in self.implicit().setters_of(name) {
            search.run(ast, setter, search.at);
            search
                .stores
                .push(search.found(Place::Parameter(setter, Some(0)), stored));
        }
    }

    /// Adds to `search` what the call `call` gives an array or a function, and those of
    /// the program that it runs.
    fn stores_called(&mut self, call: Node, search: &mut Search) {
        let ast = self.ast;
        let callee = skip_parentheses(ast, call.expression(ast));
        let arguments: Rc<[Node]> =
            if call.kind(ast) == SyntaxKind::NewExpression && call.argument_list(ast).is_nil() {
                Rc::from([])
            } else {
                call.arguments(ast).iter().collect()
            };
        if call.kind(ast) == SyntaxKind::CallExpression && self.is_builtin_member(callee) {
            self.stores_of_method(call, callee, &arguments, search);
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
            self.functions_run(callee)
        };
        let is_untold = run.is_none() && !self.is_global(callee);
        let handed = is_untold
            .then(|| self.handed_by(callee, search.guard))
            .flatten();
        if let Some((function, place)) = handed {
            search.hand((function, place), call, Rc::clone(&arguments));
        } else if is_untold {
            self.untold_call(callee, &arguments, search);
        } else if run.is_none() && call.kind(ast) == SyntaxKind::NewExpression {
            self.stores_of_collection(call, arguments.first().copied(), search);
        }
        if run.is_some() || is_untold {
            self.run_arguments(&arguments, search);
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
            search.run(ast, function, search.at);
            search.calls.push(Invocation {
                function,
                arguments: Rc::clone(&arguments),
                call,
            });
            // (A class gives them to its constructor, or to that of its base.)
            let given = if is_class_like(ast, function) {
                self.constructor_of(function, search)
            } else {
                Some(function)
            };
            if let Some(given) = given {
                let made = (call.kind(ast) == SyntaxKind::NewExpression).then_some(call);
                self.stores_given(given, &arguments, made, search);
            }
        }
    }

    /// The functions that a call of `callee` runs, one that names itself (`function g() { g(); }`,
    /// a value) too.
    pub(super) fn functions_run(&mut self, callee: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        if let Some(symbol) = self.symbol_named(callee) {
            let declaration = self.checker.sym(symbol).value_declaration;
            if declaration.is_some()
                && declaration.kind(ast) == SyntaxKind::FunctionExpression
                && !self.checker.is_symbol_assigned(symbol)
            {
                return Some(vec![declaration]);
            }
        }
        self.functions_called(callee)
            .or_else(|| self.functions_of_literal(callee))
    }

    /// The functions that a call of `callee` runs where it is a member of the object, or an
    /// element of the array, that a `const` is given where it is written, whose functions are
    /// its own ([`Self::keeps_its_functions`]).
    fn functions_of_literal(&mut self, callee: Node) -> Option<Vec<Node>> {
        let ast = self.ast;
        let callee = past_casts(ast, callee);
        if !is_access_expression(ast, callee) {
            return None;
        }
        let symbol = self.symbol_named(callee.expression(ast))?;
        let value = skip_parentheses(ast, self.value_of_const(symbol)?);
        let functions: Vec<Node> = if value.kind(ast) == SyntaxKind::ArrayLiteralExpression {
            value.elements(ast).iter().collect()
        } else if value.kind(ast) == SyntaxKind::ObjectLiteralExpression
            && callee.kind(ast) == SyntaxKind::PropertyAccessExpression
        {
            let name = callee.name(ast).text_name(ast);
            let own = value.properties(ast).iter().filter(|member| {
                let named = member.name(ast);
                named.is_nil()
                    || named.kind(ast) != SyntaxKind::Identifier
                    || named.text_name(ast) == name
            });
            own.map(|member| match member.kind(ast) {
                SyntaxKind::PropertyAssignment => member.initializer(ast),
                _ => member,
            })
            .collect()
        } else {
            return None;
        };
        let are_told = !functions.is_empty()
            && functions.iter().all(|function| {
                matches!(
                    function.kind(ast),
                    SyntaxKind::ArrowFunction
                        | SyntaxKind::FunctionExpression
                        | SyntaxKind::MethodDeclaration
                )
            });
        (are_told && self.keeps_its_functions(symbol, value)).then_some(functions)
    }

    /// Whether the functions of the literal `value`, which the `const` of `symbol` is given, are
    /// those that it is written with: the name alone holds it, no `this` is it, and it is only
    /// read by a member, or by an index where it is an array. Asked once.
    fn keeps_its_functions(&mut self, symbol: SymbolId, value: Node) -> bool {
        if let Some(&known) = self.writers.keeps_functions.get(&symbol) {
            return known;
        }
        let ast = self.ast;
        let declaration = self.checker.sym(symbol).value_declaration;
        let scope = outermost_of(ast, declaration)
            .unwrap_or_else(|| get_source_file_of_node(ast, declaration));
        let is_array = value.kind(ast) == SyntaxKind::ArrayLiteralExpression;
        let keeps = self.is_held_alone(symbol, declaration, value)
            && self.pay_walk(scope)
            && !holds_this(ast, value)
            && uses_of(ast, scope, declaration.name(ast).text(ast))
                .into_iter()
                .filter(|&used| used.parent(ast) != declaration)
                .all(|used| {
                    let read = used.parent(ast);
                    let is_read = if is_array {
                        read.kind(ast) == SyntaxKind::ElementAccessExpression
                    } else {
                        is_access_expression(ast, read)
                    };
                    // (`(H.p satisfies T) = h` writes it.)
                    let mut whole = read;
                    while is_written_on(ast, whole.parent(ast)) {
                        whole = whole.parent(ast);
                    }
                    !self.is_name_of(used, symbol)
                        || is_read
                            && !is_assignment_target(ast, read)
                            && !is_assignment_target(ast, whole)
                            && whole.parent(ast).kind(ast) != SyntaxKind::DeleteExpression
                });
        self.writers.keeps_functions.insert(symbol, keeps);
        keeps
    }

    /// Adds to `search` a call of `callee`, which tells no function that it runs: one that the
    /// guard's caller gave may put what it is given in any object; any other may be any function
    /// of the program.
    fn untold_call(&mut self, callee: Node, arguments: &[Node], search: &mut Search) {
        let ast = self.ast;
        let is_callers = self.is_given_to_guard(root_of(ast, callee), search.guard);
        search.run_other(ast, is_callers);
        let place = if is_callers {
            Place::Any
        } else {
            Place::Parameter(Node::NIL, None)
        };
        for &argument in arguments {
            search
                .stores
                .push(search.found(place, stored_as(ast, argument)));
        }
    }

    /// The function whose parameter `node` names, one that is given no other value, and its place
    /// there; none of the guard `guard`, nor of one around it.
    fn handed_by(&mut self, node: Node, guard: Option<Node>) -> Option<(Node, usize)> {
        let ast = self.ast;
        let symbol = self.symbol_named(past_casts(ast, node))?;
        let parameter = self.checker.sym(symbol).value_declaration;
        let is_one = parameter.is_some()
            && parameter.kind(ast) == SyntaxKind::Parameter
            && is_plain_parameter(ast, parameter)
            && !self.checker.is_symbol_assigned(symbol);
        let function = is_one.then(|| parameter.parent(ast))?;
        let is_told = matches!(
            function.kind(ast),
            SyntaxKind::ArrowFunction
                | SyntaxKind::FunctionDeclaration
                | SyntaxKind::FunctionExpression
                | SyntaxKind::MethodDeclaration
        ) && !guard.is_some_and(|guard| is_node_descendant_of(ast, guard, function));
        is_told
            .then(|| place_of(ast, function, parameter))
            .flatten()
            .map(|place| (function, place))
    }

    /// Adds to `search` the functions that its calls give to each parameter that is called, each once
    /// (`met`); whether there is one more. Where one is not told, any may be run.
    fn run_handed(
        &mut self,
        around: Option<Node>,
        met: &mut FxHashSet<(Node, bool, Option<Node>)>,
        search: &mut Search,
    ) -> bool {
        let ast = self.ast;
        let mut given: FxHashMap<Node, Vec<usize>> = FxHashMap::default();
        for (at, run) in search.calls.iter().enumerate() {
            given.entry(run.function).or_default().push(at);
        }
        let mut has_more = false;
        let mut untold = Vec::new();
        for handed in search.handed.clone() {
            let Some(functions) = self.functions_handed(&handed, &given, search) else {
                untold.push(handed);
                continue;
            };
            search.go_to(&handed);
            for function in functions {
                if !met.insert((handed.node, handed.call.is_some(), Some(function))) {
                    continue;
                }
                has_more = true;
                // (One that is written in what is searched is searched with it.)
                if around.is_none_or(|around| is_node_descendant_of(ast, function, around)) {
                    search.runs.push((search.owner, function, search.at));
                } else {
                    search.run(ast, function, search.at);
                }
                if handed.call.is_some() {
                    search.calls.push(Invocation {
                        function,
                        arguments: Rc::clone(&handed.arguments),
                        call: handed.call,
                    });
                    self.stores_given(function, &handed.arguments, None, search);
                }
            }
        }
        // (One more function may tell what another is given.)
        for handed in untold.into_iter().filter(|_| !has_more) {
            if !met.insert((handed.node, handed.call.is_some(), None)) {
                continue;
            }
            search.go_to(&handed);
            search.run_other(ast, false);
            let place = Place::Parameter(Node::NIL, None);
            for &argument in handed.arguments.iter() {
                let store = search.found(place, stored_as(ast, argument));
                search.stores.push(store);
            }
        }
        has_more
    }

    /// The functions that the calls of `search`, by the functions that they run (`given`), say that
    /// `handed` runs; none where one is not told.
    fn functions_handed(
        &mut self,
        handed: &Handed,
        given: &FxHashMap<Node, Vec<usize>>,
        search: &Search,
    ) -> Option<Vec<Node>> {
        let ast = self.ast;
        let mut functions = Vec::new();
        let mut met: FxHashSet<(Node, usize)> = FxHashSet::default();
        let mut left = vec![(handed.function, handed.place)];
        while let Some((function, place)) = left.pop() {
            if !met.insert((function, place)) {
                continue;
            }
            // (Of the whole program, one that is given away is called with any.)
            let is_told = search.guard.is_some() || self.calls_of(function).is_some();
            let calls = given.get(&function).filter(|_| is_told)?;
            self.pay(calls.len()).then_some(())?;
            for run in calls.iter().filter_map(|&at| search.calls.get(at)) {
                let mut before = run.arguments.iter().take(place.saturating_add(1));
                let is_told = run.call.is_some()
                    && before.all(|one| one.kind(ast) != SyntaxKind::SpreadElement);
                is_told.then_some(())?;
                // (None is given: it is not called.)
                let Some(&argument) = run.arguments.get(place) else {
                    continue;
                };
                let argument = past_casts(ast, argument);
                if let Some(told) = self.functions_given(argument) {
                    functions.extend(told);
                } else {
                    left.push(self.handed_by(argument, search.guard)?);
                }
            }
        }
        Some(functions)
    }

    /// Adds to `search` the functions that `arguments` name: what they are given to runs them.
    fn run_arguments(&mut self, arguments: &[Node], search: &mut Search) {
        let ast = self.ast;
        for &argument in arguments {
            let argument = skip_parentheses(ast, argument);
            if matches!(
                argument.kind(ast),
                SyntaxKind::Identifier | SyntaxKind::PropertyAccessExpression
            ) && self.may_be_called(argument)
            {
                match self.functions_called(argument) {
                    Some(functions) => {
                        for function in functions {
                            search.run(ast, function, search.at);
                        }
                    }
                    None if self.is_global(argument) => {}
                    None => {
                        // (What it is given to calls it, or gives it on.)
                        if let Some(handed) = self.handed_by(argument, search.guard) {
                            search.hand(handed, Node::NIL, Rc::from([]));
                            continue;
                        }
                        let root = root_of(ast, argument);
                        search.run_other(ast, self.is_given_to_guard(root, search.guard));
                    }
                }
            }
        }
    }

    /// Whether the value `node` may be a function, which what it is given to may run.
    pub(super) fn may_be_called(&mut self, node: Node) -> bool {
        let Some(ty) = self.type_of(node) else {
            return true;
        };
        self.parts_of(ty, TypeFlags::UNION).into_iter().any(|part| {
            !self
                .checker
                .get_signatures_of_type(part, SignatureKind::CALL)
                .is_empty()
        })
    }

    /// Adds to `search` what the call of `function` with `arguments` gives its
    /// parameters, and the members of `made`, the object that it makes, if it is a constructor.
    fn stores_given(
        &self,
        function: Node,
        arguments: &[Node],
        made: Option<Node>,
        search: &mut Search,
    ) {
        let ast = self.ast;
        let origin = made.map_or(Origin::Unknown, |made| self.made_at(made, search.guard));
        let parameters: Vec<Node> = function.parameters(ast).iter().collect();
        for &parameter in &parameters {
            let value = parameter.initializer(ast);
            if value.is_some()
                && is_parameter_property_declaration(ast, parameter, function)
                && parameter.name(ast).kind(ast) == SyntaxKind::Identifier
            {
                let place = Place::Member(parameter.name(ast).text_name(ast));
                let store = Store {
                    origin,
                    ..search.found(place, Stored::Value(value))
                };
                search.stores.push(store);
            }
        }
        let mut is_spread = false;
        for (index, &argument) in arguments.iter().enumerate() {
            is_spread |= argument.kind(ast) == SyntaxKind::SpreadElement;
            let stored = stored_as(ast, argument);
            let at_index = Some(index).filter(|_| !is_spread);
            search
                .stores
                .push(search.found(Place::Parameter(function, at_index), stored));
            for (at, &parameter) in parameters.iter().enumerate() {
                let is_rest = parameter.dot_dot_dot_token(ast).is_some();
                if is_rest && index >= at {
                    search.stores.push(search.found(Place::Element, stored));
                }
                // (`constructor(public r: string[])`. Past a spread, which is not told.)
                if (at == index || is_spread && !is_rest)
                    && is_parameter_property_declaration(ast, parameter, function)
                    && parameter.name(ast).kind(ast) == SyntaxKind::Identifier
                {
                    let place = Place::Member(parameter.name(ast).text_name(ast));
                    let store = Store {
                        origin,
                        ..search.found(place, stored)
                    };
                    search.stores.push(store);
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
            search.run(ast, class, search.at);
        }
        None
    }

    /// The class that the one around `node`, or that it is, extends.
    pub(super) fn base_of(&mut self, node: Node) -> Option<Node> {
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

    /// [`Self::stores_called`] of `call`, of a method of the prelude's.
    fn stores_of_method(
        &mut self,
        call: Node,
        callee: Node,
        arguments: &[Node],
        search: &mut Search,
    ) {
        let ast = self.ast;
        if callee.kind(ast) != SyntaxKind::PropertyAccessExpression {
            return;
        }
        let of = callee.expression(ast);
        let method = callee.name(ast).text(ast);
        let is_static = self.is_global(skip_parentheses(ast, of));
        // The arguments that are elements then, and whether of a new array.
        let (first, last, is_new) = match method {
            "push" | "unshift" => (0, usize::MAX, false),
            "splice" => (2, usize::MAX, false),
            "fill" => (0, 1, false),
            "with" => (1, 2, true),
            "concat" | "of" => (0, usize::MAX, true),
            "toSpliced" => (2, usize::MAX, true),
            _ if MOVES.contains(&method) => (0, 0, false),
            // (Of a `Set` or a `Map`.)
            "add" => (0, 1, false),
            "set" => (0, 2, false),
            _ => (0, 0, true),
        };
        let into = past_casts(ast, of);
        let origin = if is_new {
            Origin::Unknown
        } else {
            self.origin_of(into, search.guard)
        };
        let held = self.held_alone_by(into).filter(|_| !is_new);
        let place = if !is_new && self.is_collection(into) {
            Place::Kept
        } else {
            Place::Element
        };
        if MOVES.contains(&method) {
            search.moves.push(Store {
                origin,
                held: self.held_alone_by(into),
                into: Some(of),
                at: Some(call).filter(|_| search.is_own),
                ..search.found(place, Stored::Nothing)
            });
        }
        for &argument in arguments.iter().take(last).skip(first) {
            let store = Store {
                origin,
                held,
                into: Some(of).filter(|_| !is_new),
                at: Some(call).filter(|_| search.is_own),
                ..search.found(place, stored_as(ast, argument))
            };
            search.stores.push(store);
        }
        if is_static {
            self.stores_of_static(call, method, arguments, search);
        }
        // (What is made of a `Map` or a `Set`, or of what one of its methods goes over, holds
        // what that does: `Array.from(s)`, `s.values().toArray()`.)
        let sources = arguments.iter().take(usize::from(is_static)).copied();
        for from in sources.chain(Some(of).filter(|_| !is_static)) {
            if self.collection_of(past_casts(ast, from)).is_some() {
                let store = search.found(Place::Element, Stored::ElementOf(from));
                search.stores.push(store);
            }
        }
        self.stores_of_callbacks(call, of, (method, is_static), arguments, search);
    }

    /// [`Self::stores_of_method`] of `method` of a global object: what it copies of one object
    /// into another.
    fn stores_of_static(
        &mut self,
        call: Node,
        method: &str,
        arguments: &[Node],
        search: &mut Search,
    ) {
        let ast = self.ast;
        match method {
            "assign" => {
                let Some((&into, sources)) = arguments.split_first() else {
                    return;
                };
                let origin = self.origin_of(into, search.guard);
                let at = Some(call).filter(|_| search.is_own);
                for &from in sources {
                    for getter in self.implicit().getters_copied(ast) {
                        search.run(ast, getter, search.at);
                    }
                    let from = if from.kind(ast) == SyntaxKind::SpreadElement {
                        from.expression(ast)
                    } else {
                        from
                    };
                    let mut copied = Vec::new();
                    self.stores_copied(from, search, |place, stored, search| {
                        copied.push((place, stored));
                        let store = Store {
                            origin,
                            into: Some(into),
                            at,
                            ..search.found(place, stored)
                        };
                        search.stores.push(store);
                    });
                    for (place, stored) in copied {
                        self.run_setters(place, stored, search);
                    }
                }
            }
            // (Each member is an element of the list, or of a pair in it.)
            "entries" | "values" => {
                if let Some(&of) = arguments.first() {
                    search
                        .stores
                        .push(search.found(Place::Element, Stored::EachOf(of)));
                }
            }
            "fromEntries" => {
                search.of_entries = true;
                // (Of a `Map`.)
                if let Some(&of) = arguments.first() {
                    search
                        .stores
                        .push(search.found(Place::Any, Stored::ElementOf(of)));
                }
            }
            _ => {}
        }
    }

    /// Adds to `search` what the `Map` or the `Set` that `made` makes is given with it: each
    /// element of `list`, or what its pairs hold.
    fn stores_of_collection(&mut self, made: Node, list: Option<Node>, search: &mut Search) {
        let Some(list) = list.filter(|_| self.is_collection(made)) else {
            return;
        };
        let store = Store {
            origin: self.made_at(made, search.guard),
            held: self.held_alone_as(made),
            into: Some(made),
            ..search.found(Place::Kept, Stored::ElementOf(list))
        };
        search.stores.push(store);
        search.of_pairs = true;
    }

    /// Whether `function`, which a method of the array `list` is given, may take an element
    /// from it.
    fn may_take_within(&mut self, function: Node, list: Node) -> bool {
        let is_none = |calls: Option<bool>| calls != Some(true);
        let run = self.shorteners_of(function, Held::Name);
        let hidden = self.hidden_of(function, Held::Name);
        let own = match self.symbol_named(past_casts(self.ast, list)) {
            Some(symbol) => self.own_shorteners(symbol, Held::Name),
            None => Some(Rc::from([])),
        };
        is_none(run.map(|calls| calls.is_empty()))
            || is_none(hidden.map(|calls| calls.is_empty()))
            || is_none(own.map(|calls| {
                calls
                    .iter()
                    .all(|(_, call)| !is_node_descendant_of(self.ast, call.at, function))
            }))
    }

    /// [`Self::stores_of_method`]: what the functions given to `method` of the array `of` are
    /// given, and what they give that is an element then.
    fn stores_of_callbacks(
        &mut self,
        call: Node,
        of: Node,
        (method, is_static): (&str, bool),
        arguments: &[Node],
        search: &mut Search,
    ) {
        let ast = self.ast;
        let is_reduce = matches!(method, "reduce" | "reduceRight");
        let listed = if is_static {
            arguments.first().copied()
        } else {
            Some(of)
        };
        for &argument in arguments {
            let argument = skip_parentheses(ast, argument);
            let run = match argument.kind(ast) {
                SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression => Some(vec![argument]),
                SyntaxKind::Identifier | SyntaxKind::PropertyAccessExpression => {
                    self.functions_called(argument)
                }
                _ => None,
            };
            if run.is_none() && self.may_be_called(argument) && !self.is_global(argument) {
                search.run_other(
                    ast,
                    self.is_given_to_guard(root_of(ast, argument), search.guard),
                );
            }
            for function in run.unwrap_or_default() {
                search.run(ast, function, search.at);
                search.calls.push(Invocation {
                    function,
                    arguments: Rc::from([]),
                    call: Node::NIL,
                });
                let Some(listed) = listed.filter(|&listed| listed != argument) else {
                    continue;
                };
                let element = Stored::ElementOf(listed);
                if is_reduce {
                    let first = arguments
                        .get(1)
                        .map_or(element, |&first| Stored::Value(first));
                    let values = given_back(ast, function).into_iter().map(Stored::Value);
                    for stored in values.chain([first]) {
                        search
                            .stores
                            .push(search.found(Place::Parameter(function, Some(0)), stored));
                    }
                }
                let place = Place::Parameter(function, Some(usize::from(is_reduce)));
                search.stores.push(search.found(place, element));
                if matches!(method, "map" | "flatMap" | "from") {
                    let origin = self.origin_of(call, search.guard);
                    // (What a list lacks, the one that `map` makes of it does; and an element that is
                    // taken away before its turn is left out. The others leave no hole.)
                    if method == "map" {
                        let copied = Store {
                            origin,
                            ..search.found(Place::Element, Stored::HoleOf(listed))
                        };
                        search.stores.push(copied);
                        if self.may_take_within(function, listed) {
                            search.stores.push(Store {
                                stored: Stored::Taken(call),
                                ..copied
                            });
                        }
                    }
                    for value in given_back(ast, function) {
                        let store = Store {
                            origin,
                            ..search.found(Place::Element, Stored::Value(value))
                        };
                        search.stores.push(store);
                    }
                }
            }
        }
    }

    /// The type of each member of the object of the type `ty`, by its names and its index
    /// signatures.
    pub(super) fn type_of_each(&mut self, ty: TypeId) -> Option<TypeId> {
        let mut types = Vec::new();
        for part in self.parts_of(ty, TypeFlags::UNION) {
            if let Some((_, of_all)) = self.elements_of(part) {
                types.push(of_all);
                continue;
            }
            for member in self.checker.get_properties_of_type(part).to_vec() {
                types.push(self.checker.get_type_of_symbol(member));
            }
            for info in self.checker.get_index_infos_of_type(part).to_vec() {
                types.push(self.checker.index_info(info).value_type);
            }
        }
        (!types.is_empty()).then(|| self.checker.get_union_type(&types))
    }
}

/// A node in the function `node` itself.
pub(super) fn first_within(ast: &Ast, node: Node) -> Node {
    let body = node.body(ast);
    if body.is_nil() { node } else { body }
}

/// Whether the name `node` of a class is written for a member of it that is not called.
fn is_of_static_member(ast: &Ast, node: Node) -> bool {
    let read = node.parent(ast);
    is_access_expression(ast, read) && {
        let around = read.parent(ast);
        around.kind(ast) != SyntaxKind::CallExpression || around.expression(ast) != read
    } || read.kind(ast) == SyntaxKind::VariableDeclaration
}

/// Gives each store of `search` the first place in the text of `around` where it may be run:
/// its own there, or that of the first call that leads to it; the start, where none is told.
fn place_in_text(search: &mut Search, around: Option<Node>) {
    let mut runs: FxHashMap<Node, Vec<(Node, i32)>> = FxHashMap::default();
    for &(owner, function, at) in &search.runs {
        runs.entry(owner).or_default().push((function, at));
    }
    // The first place that each function is run from: the first call that leads to it.
    let mut calls: Vec<(Node, i32)> = Vec::new();
    for owner in [Some(Node::NIL), around].into_iter().flatten() {
        calls.extend(runs.get(&owner).into_iter().flatten().copied());
    }
    calls.sort_by_key(|&(_, at)| at);
    let mut first: FxHashMap<Node, i32> = FxHashMap::default();
    for (function, at) in calls {
        let mut left = vec![function];
        while let Some(function) = left.pop() {
            if first.contains_key(&function) {
                continue;
            }
            first.insert(function, at);
            if Some(function) != around {
                let next = runs.get(&function).into_iter().flatten();
                left.extend(next.map(|&(function, _)| function));
            }
        }
    }
    let is_again = around.is_some_and(|around| first.contains_key(&around));
    let first_of = |owner: Node, at: i32| match around {
        Some(around) if owner == around => at,
        Some(_) => first.get(&owner).copied().unwrap_or(0),
        None => 0,
    };
    for called in &mut search.called {
        called.first = first_of(called.owner, called.first);
        if around != Some(called.owner) || is_again {
            called.at = None;
        }
    }
    for store in search.stores.iter_mut().chain(&mut search.moves) {
        store.first = first_of(store.owner, store.first);
        if around != Some(store.owner) || is_again {
            store.at = None;
        }
    }
}
