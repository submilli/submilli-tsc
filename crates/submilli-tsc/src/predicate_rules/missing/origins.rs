//! Which object an expression of a guard is, as far as its form tells (PRF-249, D-1637): one
//! that the guard makes where it is written, or one that its caller had before. Two that are
//! made at different places are two objects, and so are one that is made there and one of the
//! caller's: what is stored into one is not read of the other. Nothing else is told apart by it
//! (PRF-214).
//!
//! And in what order a guard stores and reads: what it stores into an object that it makes, past
//! a read of it and in no loop with that, is not what the read gives. Of any other object, the
//! next call of the guard reads what this one stored.
//!
//! What it does not own: what is stored (`search`), and what a type tells of an object
//! (`stored`, `wider`).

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

use super::bounds::root_of;
use super::least::loop_of;
use super::search::{NESTED, first_within, given_back};
use super::{NAMES, function_around};
use crate::ast::{
    get_containing_function, is_access_expression, is_function_like, is_iteration_statement,
    is_node_descendant_of, skip_parentheses,
};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::past_casts;
use crate::prelude::{Node, SymbolId, SyntaxKind};

/// Which object an expression is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Origin {
    /// One that the guard, or what it runs, makes where this node is run.
    Made(Node),
    /// One that was made where this node is, by a module, or by a function that the guard is
    /// written in: the caller may have it too.
    Older(Node),
    /// One that the guard's caller had before it called the guard.
    Callers,
    Unknown,
}

impl Origin {
    /// Whether it is surely another object than `other`.
    pub(super) fn is_another(self, other: Self) -> bool {
        match (self, other) {
            (Self::Made(one) | Self::Older(one), Self::Made(other) | Self::Older(other)) => {
                one != other
            }
            (Self::Made(_), Self::Callers) | (Self::Callers, Self::Made(_)) => true,
            _ => false,
        }
    }

    /// Where it is made, if that is told.
    pub(super) const fn made(self) -> Option<Node> {
        match self {
            Self::Made(made) | Self::Older(made) => Some(made),
            Self::Callers | Self::Unknown => None,
        }
    }

    /// Whether it is made by `into`, a literal or a `new`, itself.
    pub(super) fn is_made_by(self, into: Option<Node>) -> bool {
        into.is_some() && self.made() == into
    }
}

impl Rules<'_, '_, '_> {
    /// The object that is made at `node`, of a guard `guard`; none of the whole program.
    pub(super) fn made_at(&self, node: Node, guard: Option<Node>) -> Origin {
        let ast = self.ast;
        let Some(guard) = guard.filter(|guard| guard.is_some()) else {
            return Origin::Older(node);
        };
        let around = get_containing_function(ast, node);
        let is_older =
            around.is_nil() || around != guard && is_node_descendant_of(ast, guard, around);
        if is_older {
            Origin::Older(node)
        } else {
            Origin::Made(node)
        }
    }

    /// Which object the value of `node` is, in the guard `guard` or what it runs.
    pub(super) fn origin_of(&mut self, node: Node, guard: Option<Node>) -> Origin {
        self.origin_by(node, guard, NAMES)
    }

    fn origin_by(&mut self, node: Node, guard: Option<Node>, names: usize) -> Origin {
        let ast = self.ast;
        let node = past_casts(ast, node);
        match node.kind(ast) {
            SyntaxKind::ArrayLiteralExpression | SyntaxKind::ObjectLiteralExpression => {
                self.made_at(node, guard)
            }
            SyntaxKind::NewExpression if self.is_new_object(node) => self.made_at(node, guard),
            SyntaxKind::Identifier => {
                if self.is_given_to_guard(node, guard) {
                    return Origin::Callers;
                }
                let symbol = self.checker.get_resolved_symbol(node);
                // (A class is an object of its own, which holds its statics.)
                let declaration = self.checker.sym(symbol).value_declaration;
                if declaration.is_some() && declaration.kind(ast) == SyntaxKind::ClassDeclaration {
                    return self
                        .first_base(declaration)
                        .map_or(Origin::Unknown, Origin::Older);
                }
                match (self.value_of_const(symbol), names.checked_sub(1)) {
                    (Some(value), Some(names)) => self.origin_by(value, guard, names),
                    _ => Origin::Unknown,
                }
            }
            SyntaxKind::CallExpression => {
                let callee = skip_parentheses(ast, node.expression(ast));
                if self.is_builtin_member(callee) {
                    // (A new list, of what the function gives: `xs.map(f)`.)
                    let is_map = super::bounds::method_of(ast, node) == Some("map")
                        && self.is_array_value(callee.expression(ast));
                    return if is_map {
                        self.made_at(node, guard)
                    } else {
                        Origin::Unknown
                    };
                }
                let functions = self.functions_called(callee);
                let (Some(&[function]), Some(names)) = (functions.as_deref(), names.checked_sub(1))
                else {
                    return Origin::Unknown;
                };
                // (The object that is made there, a new one at each call.)
                let values = given_back(ast, function);
                let &[value] = values.as_slice() else {
                    return Origin::Unknown;
                };
                let made = self.origin_by(value, None, names).made();
                // (One of a module is the same at each call.)
                match made.filter(|&made| is_node_descendant_of(ast, made, function)) {
                    Some(made) if guard.is_some_and(|guard| guard.is_some()) => Origin::Made(made),
                    Some(made) => Origin::Older(made),
                    None => Origin::Unknown,
                }
            }
            _ => Origin::Unknown,
        }
    }

    /// The class that `class`, or its base, starts from, whose statics each of them reads as its
    /// own; none where it is not told.
    fn first_base(&mut self, class: Node) -> Option<Node> {
        let mut class = class;
        for _ in 0..NESTED {
            if crate::ast::get_class_extends_heritage_element(self.ast, class).is_nil() {
                return Some(class);
            }
            class = self.base_of(class)?;
        }
        None
    }

    /// Whether the `new` expression `node` gives an object that it makes: a constructor may
    /// give back another.
    fn is_new_object(&mut self, node: Node) -> bool {
        let ast = self.ast;
        match self.class_named(node.expression(ast)) {
            Some(None) => true,
            Some(Some(class)) => {
                self.base_of(class).is_none()
                    && crate::ast::get_class_extends_heritage_element(ast, class).is_nil()
                    && class
                        .members(ast)
                        .iter()
                        .filter(|member| member.kind(ast) == SyntaxKind::Constructor)
                        .all(|member| given_back(ast, member).is_empty())
            }
            None => false,
        }
    }

    /// Whether `name` is a parameter, given no other value, of `guard` or of a function around
    /// it.
    pub(super) fn is_given_to_guard(&mut self, name: Node, guard: Option<Node>) -> bool {
        let ast = self.ast;
        let Some(guard) = guard.filter(|_| name.kind(ast) == SyntaxKind::Identifier) else {
            return false;
        };
        let symbol = self.checker.get_resolved_symbol(name);
        let declaration = self.checker.sym(symbol).value_declaration;
        declaration.is_some()
            && declaration.kind(ast) == SyntaxKind::Parameter
            && declaration.initializer(ast).is_nil()
            && declaration.name(ast).kind(ast) == SyntaxKind::Identifier
            && !self.checker.is_symbol_assigned(symbol)
            && is_node_descendant_of(ast, guard, declaration.parent(ast))
    }

    /// Whether `node` is, or is read of, what the caller of `guard` gave, by the names and the
    /// loops that it goes through: it is the caller's where nothing else was put there.
    pub(super) fn is_read_of_callers(&mut self, node: Node, guard: Option<Node>) -> bool {
        let ast = self.ast;
        let mut at = root_of(ast, node);
        for _ in 0..NAMES {
            if self.is_given_to_guard(at, guard) {
                return true;
            }
            if at.kind(ast) != SyntaxKind::Identifier {
                return false;
            }
            let symbol = self.checker.get_resolved_symbol(at);
            let declaration = self.checker.sym(symbol).value_declaration;
            let from = self.value_of_const(symbol).or_else(|| {
                let is_one = declaration.is_some()
                    && declaration.kind(ast) == SyntaxKind::VariableDeclaration
                    && !self.checker.is_symbol_assigned(symbol);
                let statement = is_one.then(|| loop_of(ast, declaration)).flatten()?;
                (statement.kind(ast) == SyntaxKind::ForOfStatement)
                    .then(|| statement.expression(ast))
            });
            let Some(from) = from else {
                return false;
            };
            at = root_of(ast, from);
        }
        false
    }

    /// The place in the text of `around`, a function that is run once for what `node` reads
    /// of the object `origin`, from which nothing that it stores is what `node` gives: past the
    /// loops that run both. None where no order is told.
    pub(super) fn bound_of_read(
        &mut self,
        node: Node,
        origin: Origin,
        around: Option<Node>,
    ) -> Option<i32> {
        let ast = self.ast;
        let around = around?;
        let mut bound = node.end(ast);
        let mut at = node.parent(ast);
        while at.is_some() && at != around {
            // (A function that is given to a method is run by it, once and again.)
            if is_function_like(ast, at) && function_around(ast, first_within(ast, at)) == at {
                let call = self.call_in_place(at)?;
                bound = bound.max(call.end(ast));
            }
            // (What a `for … of` goes over is evaluated once.)
            let is_gone_over = matches!(
                at.kind(ast),
                SyntaxKind::ForInStatement | SyntaxKind::ForOfStatement
            ) && is_node_descendant_of(ast, node, at.expression(ast));
            let is_run_again =
                is_iteration_statement(ast, at, false) && !is_gone_over || self.runs_itself(at);
            // (What a loop goes over is evaluated before what it declares.)
            if !is_gone_over
                && matches!(
                    at.kind(ast),
                    SyntaxKind::ForInStatement | SyntaxKind::ForOfStatement
                )
            {
                bound = bound.max(at.expression(ast).end(ast));
            }
            // (A turn that makes the object reads one that no other turn wrote.)
            if is_run_again
                && !origin
                    .made()
                    .is_some_and(|made| is_node_descendant_of(ast, made, at))
            {
                bound = bound.max(at.end(ast));
            }
            at = at.parent(ast);
        }
        at.is_some().then_some(bound)
    }

    /// Whether `node` is a function that is called where it is written, and calls itself by
    /// its name.
    pub(super) fn runs_itself(&mut self, node: Node) -> bool {
        let ast = self.ast;
        if node.kind(ast) != SyntaxKind::FunctionExpression || node.name(ast).is_nil() {
            return false;
        }
        if let Some(&known) = self.writers.runs_itself.get(&node) {
            return known;
        }
        let symbol = node.symbol(ast);
        let spelled = node.name(ast).text(ast);
        let is_one = !self.pay_walk(node)
            || crate::predicate_rules::members::uses_of(ast, node.body(ast), spelled)
                .into_iter()
                .any(|found| self.is_name_of(found, symbol));
        self.writers.runs_itself.insert(node, is_one);
        is_one
    }

    /// Whether a function around `node`, called where it is written, calls itself.
    pub(super) fn is_run_again(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let around = function_around(ast, node);
        let mut within = node.parent(ast);
        while within.is_some() && within != around {
            if self.runs_itself(within) {
                return true;
            }
            within = within.parent(ast);
        }
        false
    }

    /// Whether a function around `node`, called where it is written, calls itself, and `at` is
    /// not in it: what `at` tells is of its first run alone.
    pub(super) fn is_out_of_run(&mut self, at: Node, node: Node) -> bool {
        let ast = self.ast;
        let around = function_around(ast, node);
        let mut within = node.parent(ast);
        while within.is_some() && within != around {
            if self.runs_itself(within) && !is_node_descendant_of(ast, at, within) {
                return true;
            }
            within = within.parent(ast);
        }
        false
    }

    /// Whether nothing of `places`, each run where it is written, is run between `from`, which
    /// tells something on a way to `read`, and `read`.
    ///
    /// Each is a node, or (`true`) its end.
    pub(super) fn is_none_run_between(
        &self,
        places: &[(Node, bool)],
        from: Node,
        read: Node,
    ) -> bool {
        let ast = self.ast;
        let (start, end) = (from.pos(ast), read.end(ast));
        places.iter().all(|&(place, is_end)| {
            let begin = if is_end {
                place.end(ast)
            } else {
                place.pos(ast)
            };
            let is_between = place.end(ast) > start && begin < end;
            !is_between && {
                // (A turn of a loop around both runs it before the next, which `from` tells anew.)
                let mut around = place.parent(ast);
                while around.is_some()
                    && !(is_iteration_statement(ast, around, false)
                        && is_node_descendant_of(ast, read, around))
                {
                    around = around.parent(ast);
                }
                around.is_nil() || is_node_descendant_of(ast, from, around)
            }
        })
    }

    /// The symbol that `node` names, if it is a name.
    pub(super) fn symbol_named(&mut self, node: Node) -> Option<SymbolId> {
        (node.kind(self.ast) == SyntaxKind::Identifier)
            .then(|| self.checker.get_resolved_symbol(node))
            .filter(|&symbol| symbol != SymbolId::NIL)
    }
}
