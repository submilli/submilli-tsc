//! What a function runs that no call shows, and that may take an element from an array (PRF-249,
//! D-1638): a getter that a read, a copy or a pattern runs, and an iterable that a loop or a
//! spread goes over, which is no array, text or collection of the prelude's. No node of the
//! flow is of it: what is told before it is told apart by its place in the text.
//!
//! And a setter that an assignment runs, and what makes an object a primitive; and whether what is
//! run so may be a function of the guard's caller (PRF-293, D-1735).
//!
//! What it does not own: the calls that shorten an array (`bounds`).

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

use super::bounds::{Held, may_shorten};
use super::stored::Place;
use crate::ast::{
    get_immediately_invoked_function_expression, is_access_expression, is_assignment_target,
    is_class_like, is_function_like, skip_parentheses,
};
use crate::predicate_rules::Rules;
use crate::predicate_rules::members::{past_casts, write_of};
use crate::predicate_rules::writers::{Doing, PRIMITIVE};
use crate::prelude::{Node, SignatureKind, SymbolFlags, SymbolId, SyntaxKind, TypeFlags, TypeId};

/// The places in the text of a function where what may shorten an array is run with no call:
/// each a node, or (`true`) its end.
pub(in crate::predicate_rules) type Hidden = Rc<[(Node, bool)]>;

/// What is run with no call.
#[derive(Clone, Copy)]
pub(in crate::predicate_rules) struct Unshown {
    at: (Node, bool),
    /// The function of the program that is; none of one that another program may give.
    runs: Option<Node>,
}

/// The types of the prelude that anything may be gone over by.
const ITERABLES: &[&str] = &[
    "Generator",
    "Iterable",
    "IterableIterator",
    "Iterator",
    "IteratorObject",
];

impl Rules<'_, '_, '_> {
    /// Where `function` runs what may shorten an array that is `held` so, with no call or by
    /// one that runs it; none where a function that does is run at no place that is told.
    pub(super) fn hidden_of(&mut self, function: Node, held: Held) -> Option<Hidden> {
        if let Some(known) = self.writers.hidden.get(&(function, held)) {
            return known.clone();
        }
        let mut found: Vec<(Node, bool)> = Vec::new();
        for unshown in self.unshown_of(function).iter() {
            if self.shortens_unshown(unshown, held) {
                found.push(unshown.at);
            }
        }
        let mut found = Some(found);
        for act in self.acts_of(function).iter() {
            let Doing::Runs(called) = act.doing else {
                continue;
            };
            if self.runs_hidden(called, held) {
                found = found.zip(act.at).map(|(mut found, at)| {
                    found.push((at, false));
                    found
                });
            }
        }
        let found: Option<Hidden> = found.map(Rc::from);
        self.writers.hidden.insert((function, held), found.clone());
        found
    }

    /// Whether `function`, or what it runs, runs what may shorten an array with no call.
    fn runs_hidden(&mut self, function: Node, held: Held) -> bool {
        if let Some(&known) = self.writers.runs_hidden.get(&(function, held)) {
            return known;
        }
        let mut met: FxHashSet<Node> = FxHashSet::default();
        let mut left = vec![function];
        let mut is_one = false;
        while let Some(function) = left.pop() {
            if !met.insert(function) {
                continue;
            }
            is_one = !self.pay(1)
                || self
                    .unshown_of(function)
                    .iter()
                    .any(|unshown| self.shortens_unshown(unshown, held));
            if is_one {
                break;
            }
            for act in self.acts_of(function).iter() {
                if let Doing::Runs(called) = act.doing {
                    left.push(called);
                }
            }
        }
        self.writers.runs_hidden.insert((function, held), is_one);
        is_one
    }

    /// Whether `function`, or what it runs, runs anything with no call.
    pub(super) fn runs_unshown(&mut self, function: Node) -> bool {
        if let Some(&known) = self.writers.runs_unshown.get(&function) {
            return known;
        }
        let mut met: FxHashSet<Node> = FxHashSet::default();
        let mut left = vec![function];
        let mut is_one = false;
        while let Some(function) = left.pop() {
            if !met.insert(function) {
                continue;
            }
            is_one = !self.pay(1) || !self.unshown_of(function).is_empty();
            if is_one {
                break;
            }
            for act in self.acts_of(function).iter() {
                if let Doing::Runs(called) = act.doing {
                    left.push(called);
                }
            }
        }
        self.writers.runs_unshown.insert(function, is_one);
        is_one
    }

    /// Whether what `unshown` runs may shorten an array that is `held` so.
    fn shortens_unshown(&mut self, unshown: &Unshown, held: Held) -> bool {
        let ast = self.ast;
        let Some(function) = unshown.runs else {
            return true;
        };
        let mut met: FxHashSet<Node> = FxHashSet::default();
        let mut left = vec![function];
        while let Some(function) = left.pop() {
            if !met.insert(function) {
                continue;
            }
            let effects = self.effects_of(function);
            let shortens = effects.unknown
                || effects
                    .writes
                    .iter()
                    .any(|effect| may_shorten(ast, effect, held));
            if shortens || !self.pay(1) {
                return true;
            }
            for unshown in self.unshown_of(function).iter() {
                match unshown.runs {
                    Some(function) => left.push(function),
                    None => return true,
                }
            }
            for act in self.acts_of(function).iter() {
                if let Doing::Runs(called) = act.doing {
                    left.push(called);
                }
            }
        }
        false
    }

    /// What `function` itself runs with no call, each where it is, or where the call is that
    /// is given the function it is in.
    fn unshown_of(&mut self, function: Node) -> Rc<[Unshown]> {
        if let Some(known) = self.writers.unshown.get(&function) {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let mut found = Vec::new();
        // Each node, and the outermost call it is an argument of.
        let mut stack: Vec<(Node, Option<Node>)> = Vec::new();
        if self.pay_walk(function) {
            function.for_each_child(ast, |child| {
                // (A class that is constructed runs its constructor.)
                if child.kind(ast) == SyntaxKind::Constructor {
                    child.for_each_child(ast, |part| {
                        stack.push((part, None));
                        false
                    });
                } else {
                    stack.push((child, None));
                }
                false
            });
        } else {
            let at = (function, false);
            found.push(Unshown { at, runs: None });
        }
        while let Some((node, call)) = stack.pop() {
            let is_run_there = get_immediately_invoked_function_expression(ast, node).is_some();
            if (is_function_like(ast, node) && !is_run_there || is_class_like(ast, node))
                && call.is_none()
            {
                continue;
            }
            self.unshown_at(node, call, &mut found);
            let is_call = matches!(
                node.kind(ast),
                SyntaxKind::CallExpression | SyntaxKind::NewExpression
            );
            let callee = if is_call {
                node.expression(ast)
            } else {
                Node::NIL
            };
            node.for_each_child(ast, |child| {
                let is_given = is_call && child != callee;
                stack.push((child, call.or(Some(node).filter(|_| is_given))));
                false
            });
        }
        let found: Rc<[Unshown]> = found.into();
        self.writers.unshown.insert(function, Rc::clone(&found));
        found
    }

    /// Adds to `found` what `node` runs with no call: at `call`, if that is given the function
    /// that it is in.
    fn unshown_at(&mut self, node: Node, call: Option<Node>, found: &mut Vec<Unshown>) {
        let ast = self.ast;
        // (An argument itself is evaluated where it is written.)
        let call = call.filter(|&call| {
            let within = super::function_around(ast, node);
            within != super::function_around(ast, call)
        });
        let implicit = self.implicit();
        if !implicit.getters.is_empty() {
            for getter in self.getters_run_by(node, &implicit) {
                found.push(Unshown {
                    at: (call.unwrap_or(node), false),
                    runs: Some(getter),
                });
            }
        }
        if is_access_expression(ast, node) && is_assignment_target(ast, node) {
            // (Of a pattern, where it is written there.)
            let write = write_of(ast, node).unwrap_or(node);
            let setters = match self.place_read(node) {
                Place::Member(name) => implicit.setters_of(Some(name)),
                Place::Any => implicit.setters_of(None),
                // (An element has none.)
                Place::Element | Place::Kept | Place::Parameter(..) => Vec::new(),
            };
            for setter in setters {
                found.push(Unshown {
                    at: (call.unwrap_or(write), call.is_none()),
                    runs: Some(setter),
                });
            }
        }
        if !implicit.others().is_empty() && self.may_convert(node) {
            for &other in implicit.others() {
                found.push(Unshown {
                    at: (call.unwrap_or(node), false),
                    runs: Some(other),
                });
            }
        }
        self.setters_copied_to(node, call, found);
        self.iterated_by_pattern(node, call, found);
        let over = match node.kind(ast) {
            SyntaxKind::ForOfStatement | SyntaxKind::SpreadElement => vec![node.expression(ast)],
            SyntaxKind::VariableDeclaration
                if node.name(ast).kind(ast) == SyntaxKind::ArrayBindingPattern
                    && node.initializer(ast).is_some() =>
            {
                vec![node.initializer(ast)]
            }
            // (`[a] = it`.)
            SyntaxKind::BinaryExpression
                if node.operator_token(ast).kind(ast) == SyntaxKind::EqualsToken
                    && skip_parentheses(ast, node.left(ast)).kind(ast)
                        == SyntaxKind::ArrayLiteralExpression =>
            {
                vec![node.right(ast)]
            }
            // (`Array.from(it)`, `new Set(it)`, of which only an iterable by its type is one.)
            SyntaxKind::CallExpression => {
                let callee = skip_parentheses(ast, node.expression(ast));
                if self.is_builtin_member(callee) {
                    let mut given: Vec<Node> = node.arguments(ast).iter().collect();
                    given.retain(|&one| self.is_told_iterable(one));
                    given
                } else {
                    Vec::new()
                }
            }
            SyntaxKind::NewExpression if node.argument_list(ast).is_some() => {
                let mut given: Vec<Node> = node.arguments(ast).iter().collect();
                given.retain(|&one| self.is_told_iterable(one));
                given
            }
            _ => Vec::new(),
        };
        for over in over {
            if self.is_plain_iterable(over) {
                continue;
            }
            let at = (call.unwrap_or(over), false);
            let ty = self.type_of(over);
            for runs in self.runs_to_go_over(ty) {
                found.push(Unshown { at, runs });
                // (A way out of the loop ends the iterable too.)
                if node.kind(ast) == SyntaxKind::ForOfStatement {
                    let at = (call.unwrap_or(node), call.is_none());
                    found.push(Unshown { at, runs });
                }
            }
        }
    }

    /// Adds to `found` the setters that `node`, a call of `Object.assign`, may run.
    fn setters_copied_to(&mut self, node: Node, call: Option<Node>, found: &mut Vec<Unshown>) {
        let ast = self.ast;
        let implicit = self.implicit();
        if !implicit.has_setters() || super::bounds::method_of(ast, node) != Some("assign") {
            return;
        }
        let of = skip_parentheses(ast, node.expression(ast)).expression(ast);
        if !self.is_global(skip_parentheses(ast, of)) {
            return;
        }
        let sources: Vec<Node> = node.arguments(ast).iter().skip(1).collect();
        for from in sources {
            for name in self.names_copied(from) {
                for setter in implicit.setters_of(Some(name)) {
                    found.push(Unshown {
                        at: (call.unwrap_or(node), false),
                        runs: Some(setter),
                    });
                }
            }
        }
    }

    /// Adds to `found` what `node`, a declaration that takes an array apart, goes over, where that
    /// is no expression: `for (const [a] of its)`, `const { q: [a] } = o`.
    fn iterated_by_pattern(&mut self, node: Node, call: Option<Node>, found: &mut Vec<Unshown>) {
        let ast = self.ast;
        let is_one = matches!(
            node.kind(ast),
            SyntaxKind::BindingElement | SyntaxKind::VariableDeclaration
        ) && node.name(ast).is_some()
            && node.name(ast).kind(ast) == SyntaxKind::ArrayBindingPattern
            && (node.kind(ast) == SyntaxKind::BindingElement || node.initializer(ast).is_nil());
        if !is_one {
            return;
        }
        // (A part that is left out has no name. Where its type is not told, what it is of is gone over too, and is no array.)
        let Some(ty) = self.type_taken(node) else {
            return;
        };
        if self.is_plain_type(ty) {
            return;
        }
        for runs in self.runs_to_go_over(Some(ty)) {
            found.push(Unshown {
                at: (call.unwrap_or(node), false),
                runs,
            });
        }
    }

    /// What it runs to go over a value of the type `ty`, which is no array: the functions of the
    /// program that any iterable may have, or (`None`) those of the guard's caller, where an
    /// object that is made elsewhere is of the type.
    fn runs_to_go_over(&mut self, ty: Option<TypeId>) -> Vec<Option<Node>> {
        let is_open = ty.is_none_or(|ty| {
            self.parts_of(ty, TypeFlags::UNION).into_iter().any(|part| {
                let mut part = part;
                if self
                    .checker
                    .ty(part)
                    .flags
                    .intersects(TypeFlags::INSTANTIABLE)
                {
                    part = self.checker.get_base_constraint_of_type(part);
                }
                part.is_nil() || !self.is_plain_type(part) && self.is_type_of_any(part)
            })
        });
        if is_open {
            return vec![None];
        }
        self.implicit().others().iter().copied().map(Some).collect()
    }

    /// Whether `ty` is an interface, or as one, that any object with its members is of.
    fn is_type_of_any(&mut self, ty: TypeId) -> bool {
        let of = self.checker.ty(ty).symbol;
        if of == SymbolId::NIL || self.is_prelude_type(ty, ITERABLES) {
            return true;
        }
        let flags = self.checker.sym(of).flags;
        flags.intersects(SymbolFlags::INTERFACE | SymbolFlags::TYPE_LITERAL)
            && !flags.intersects(SymbolFlags::CLASS)
            && !self.is_prelude_symbol(of)
    }

    /// Whether each value of the type `ty` is an array, a text or a collection of the prelude's.
    fn is_plain_type(&mut self, ty: TypeId) -> bool {
        self.parts_of(ty, TypeFlags::UNION).into_iter().all(|part| {
            self.checker
                .ty(part)
                .flags
                .intersects(TypeFlags::STRING_LIKE)
                || self.checker.is_array_or_tuple_type(part)
                || self.is_prelude_type(part, &["Map", "ReadonlyMap", "ReadonlySet", "Set"])
        })
    }

    /// Whether `node` may run, with no call of it, a function that the guard's caller gave within a
    /// value: one that goes over an iterable, or that makes an object a text.
    pub(super) fn may_run_given_unshown(&mut self, node: Node) -> bool {
        let mut found = Vec::new();
        self.unshown_at(node, None, &mut found);
        found.iter().any(|one| one.runs.is_none()) || self.may_write_an_object(node)
    }

    /// Whether `node` makes a text of a value that may be, or hold, an object with a `toString`, a
    /// `valueOf` or a `toJSON` of its own.
    fn may_write_an_object(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let given: Vec<Node> = match node.kind(ast) {
            SyntaxKind::TemplateExpression => node
                .template_spans(ast)
                .nodes(ast)
                .iter()
                .map(|span| span.expression(ast))
                .collect(),
            SyntaxKind::PrefixUnaryExpression
                if node.operator(ast) != SyntaxKind::ExclamationToken =>
            {
                vec![node.operand(ast)]
            }
            SyntaxKind::BinaryExpression
                if matches!(
                    node.operator_token(ast).kind(ast),
                    SyntaxKind::PlusToken
                        | SyntaxKind::PlusEqualsToken
                        | SyntaxKind::EqualsEqualsToken
                        | SyntaxKind::ExclamationEqualsToken
                ) =>
            {
                vec![node.left(ast), node.right(ast)]
            }
            SyntaxKind::CallExpression => {
                let callee = skip_parentheses(ast, node.expression(ast));
                let arguments: Vec<Node> = node.arguments(ast).iter().collect();
                let first = arguments.first().copied();
                if self.is_global(callee) {
                    arguments
                } else if self.is_builtin_member(callee) {
                    match super::bounds::method_of(ast, node) {
                        // (`xs.map(String)`.)
                        _ if arguments.iter().any(|&one| self.is_writing_function(one)) => {
                            vec![callee.expression(ast)]
                        }
                        Some("join" | "toLocaleString" | "toString") => {
                            vec![callee.expression(ast)]
                        }
                        Some("sort" | "toSorted") if first.is_none() => {
                            vec![callee.expression(ast)]
                        }
                        Some("stringify") => first.into_iter().collect(),
                        _ => return false,
                    }
                } else {
                    return false;
                }
            }
            _ => return false,
        };
        given.into_iter().any(|one| !self.is_of_primitives(one))
    }

    /// Whether `node` is a function of the library's by its name, which may make a text of what it
    /// is given.
    fn is_writing_function(&mut self, node: Node) -> bool {
        let node = past_casts(self.ast, node);
        self.is_global(node)
            && node.text(self.ast) != "Boolean"
            && self.type_of(node).is_none_or(|ty| {
                let calls = self.checker.get_signatures_of_type(ty, SignatureKind::CALL);
                !calls.is_empty()
            })
    }

    /// Whether `node` is a primitive, or a list of them, or of such lists.
    fn is_of_primitives(&mut self, node: Node) -> bool {
        let plain = PRIMITIVE | TypeFlags::NEVER;
        let mut left: Vec<TypeId> = self.type_of(node).into_iter().collect();
        let is_told = !left.is_empty();
        // (A list may be of itself.)
        let mut seen = FxHashSet::default();
        while let Some(ty) = left.pop() {
            if !seen.insert(ty) {
                continue;
            }
            for part in self.parts_of(ty, TypeFlags::UNION) {
                if self.checker.ty(part).flags.intersects(plain) {
                    continue;
                }
                let Some((_, of_all)) = self.elements_of(part).filter(|_| self.pay(1)) else {
                    return false;
                };
                left.push(of_all);
            }
        }
        is_told
    }

    /// Whether `node` may make an object a primitive: an operator, a template or a function of
    /// the library that is given one.
    fn may_convert(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let given: Vec<Node> = match node.kind(ast) {
            SyntaxKind::TemplateExpression => node
                .template_spans(ast)
                .nodes(ast)
                .iter()
                .map(|span| span.expression(ast))
                .collect(),
            SyntaxKind::PrefixUnaryExpression => vec![node.operand(ast)],
            SyntaxKind::BinaryExpression => {
                let is_plain = matches!(
                    node.operator_token(ast).kind(ast),
                    SyntaxKind::AmpersandAmpersandToken
                        | SyntaxKind::BarBarToken
                        | SyntaxKind::CommaToken
                        | SyntaxKind::EqualsEqualsEqualsToken
                        | SyntaxKind::EqualsToken
                        | SyntaxKind::ExclamationEqualsEqualsToken
                        | SyntaxKind::QuestionQuestionToken
                );
                if is_plain {
                    return false;
                }
                vec![node.left(ast), node.right(ast)]
            }
            SyntaxKind::CallExpression => {
                let callee = skip_parentheses(ast, node.expression(ast));
                if !self.is_builtin_member(callee) && !self.is_global(callee) {
                    return false;
                }
                let of = is_access_expression(ast, callee).then(|| callee.expression(ast));
                node.arguments(ast).iter().chain(of).collect()
            }
            _ => return false,
        };
        given.into_iter().any(|one| !self.is_primitive_value(one))
    }

    /// Whether `node` is of a type of the prelude's that any iterable is of.
    fn is_told_iterable(&mut self, node: Node) -> bool {
        self.type_of(node).is_some_and(|ty| {
            self.parts_of(ty, TypeFlags::UNION)
                .into_iter()
                .any(|part| self.is_prelude_type(part, ITERABLES))
        }) && !self.is_plain_iterable(node)
    }

    /// Whether to go over `node` runs code of the prelude alone: it is an array, a text or a
    /// collection, or what a method of one gives.
    fn is_plain_iterable(&mut self, node: Node) -> bool {
        let ast = self.ast;
        let node = past_casts(ast, node);
        if self.is_array_value(node) || self.is_string_value(node) {
            return true;
        }
        if node.kind(ast) == SyntaxKind::CallExpression {
            let callee = skip_parentheses(ast, node.expression(ast));
            return self.is_builtin_member(callee);
        }
        self.is_collection(node)
    }

    /// Whether `ty` is one that the prelude declares by one of `names`.
    pub(super) fn is_prelude_type(&mut self, ty: TypeId, names: &[&str]) -> bool {
        let of = self.checker.ty(ty).symbol;
        of != SymbolId::NIL
            && names.contains(&self.ast.names.text(&self.checker.sym(of).name))
            && self.is_prelude_symbol(of)
    }
}
