//! Whether TypeScript's `never` of a returned expression is of a test of what may
//! have another value since (PRF-134, D-1802). TypeScript takes back what an
//! asserted condition told of a name where the name is written, but not where an
//! argument of the assertion itself writes it (`assert(!p, String(p = true));
//! return p;`), nor what it told of a member where a call writes it
//! (`assert(!d.open); d.go(); assert(d.open); return d.open;`). There the
//! expression has a value, though its type is `never`.
//!
//! The type of a value goes on to what it is given to: a name, a member, or what a
//! function whose type is not written returns. So those are followed. Each other
//! `never` is trusted: a value whose tests leave none, a call of what never returns,
//! a cast.
//!
//! What it does not own: the same `never` past an `if` that throws (I-3207), and
//! what the proof asks of an expression that has a value (`predicate_rules`).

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

use super::Rules;
use super::missing::root_of;
use crate::asserted::{Tested, tested_by};
use crate::ast::{
    Ast, for_each_return_statement, get_element_or_property_access_name, get_root_declaration,
    get_source_file_of_node, is_access_expression, is_assignment_expression, is_assignment_target,
    is_block, is_class_like, is_function_expression_or_arrow_function, is_function_like,
    skip_parentheses,
};
use crate::prelude::{Name, Node, SyntaxKind, TypeFlags, TypePredicateKind};

/// What an asserted condition of the program tests that may have another value
/// since, and what everything is given. Each is known by the declaration of its
/// name (a pattern's, for a name of one), or, of `this`, by its class.
#[derive(Default)]
pub(super) struct Stale {
    tested: FxHashSet<Node>,
    given: FxHashMap<Node, Vec<Node>>,
}

/// The members that may have another value at another time.
#[derive(Default)]
struct Changed {
    /// Those written by their names, or read by a getter.
    names: FxHashSet<Name>,
    /// Whether one is written by a number that is not told.
    indexed: bool,
    /// Whether any may be: something is written by a key that is not told, or by
    /// `Object.assign` and its like.
    any: bool,
}

impl Rules<'_, '_, '_> {
    /// Whether `value`, whose type is `never`, may have a value: a test of what has
    /// another since left it none.
    pub(super) fn is_stale_never(&mut self, value: Node) -> bool {
        let ast = self.ast;
        let stale = self.stale();
        if stale.tested.is_empty() {
            return false;
        }
        let mut asked = FxHashSet::default();
        let mut stack = vec![value];
        while let Some(value) = stack.pop() {
            let value = skip_parentheses(ast, value);
            if !asked.insert(value) {
                continue;
            }
            match value.kind(ast) {
                kind if is_function_like(ast, value) || is_cast_to_never(ast, value, kind) => {}
                SyntaxKind::ConditionalExpression => {
                    stack.push(value.when_true(ast));
                    stack.push(value.when_false(ast));
                }
                SyntaxKind::BinaryExpression
                    if value.operator_token(ast).kind(ast) == SyntaxKind::CommaToken =>
                {
                    stack.push(value.right(ast));
                }
                SyntaxKind::CallExpression if self.is_told_by_the_callee(value) => {
                    if let Some(function) = self.function_called(value) {
                        self.push_returned(function, &mut stack);
                    }
                }
                SyntaxKind::Identifier | SyntaxKind::ThisKeyword => {
                    let Some(root) = self.root_declared(value) else {
                        continue;
                    };
                    if stale.tested.contains(&root) {
                        return true;
                    }
                    let is_none = self.is_typed_never(value) && {
                        let symbol = self.checker.get_resolved_symbol_or_nil(value);
                        let declared = self.checker.get_type_of_symbol(symbol);
                        self.is_never(declared)
                    };
                    for &given in stale.given.get(&root).into_iter().flatten() {
                        if is_none {
                            stack.push(given);
                        } else {
                            self.push_nevers(given, &mut stack);
                        }
                    }
                }
                _ => {
                    if is_access_expression(ast, value)
                        && let Some(getter) = self.getter_read(value)
                    {
                        self.push_returned(getter, &mut stack);
                    }
                    value.for_each_child(ast, |child| {
                        stack.push(child);
                        false
                    });
                }
            }
        }
        false
    }

    /// Whether the check gave `node` the type `never`.
    fn is_typed_never(&self, node: Node) -> bool {
        let facts = self.checker.typed_facts().expression(node);
        facts.is_some_and(|facts| self.is_never(facts.ty))
    }

    /// Adds the outermost expressions within `value`, no function's, of the type
    /// `never`.
    fn push_nevers(&self, value: Node, found: &mut Vec<Node>) {
        let ast = self.ast;
        let mut stack = vec![value];
        while let Some(node) = stack.pop() {
            if is_function_like(ast, node) {
                continue;
            }
            if self.is_typed_never(node) {
                found.push(node);
                continue;
            }
            node.for_each_child(ast, |child| {
                stack.push(child);
                false
            });
        }
    }

    /// Adds the expressions of the type `never` that `function` returns.
    fn push_returned(&self, function: Node, found: &mut Vec<Node>) {
        let ast = self.ast;
        let body = function.body(ast);
        if body.is_nil() {
            return;
        }
        let mut returned = Vec::new();
        if is_block(ast, body) {
            for_each_return_statement(ast, body, |statement| {
                returned.push(statement.expression(ast));
                false
            });
        } else {
            returned.push(body);
        }
        found.extend(
            returned
                .into_iter()
                .filter(|&value| value.is_some() && self.is_typed_never(value)),
        );
    }

    /// Whether the `never` of `call` is the callee's own, or a written type argument's:
    /// not one of a type argument that TypeScript inferred of what it is given.
    fn is_told_by_the_callee(&mut self, call: Node) -> bool {
        if call.type_arguments(self.ast).iter().next().is_some() {
            return true;
        }
        let facts = self.checker.typed_facts().expression(call);
        let Some(signature) = facts.and_then(|facts| facts.signature) else {
            return false;
        };
        let target = self.checker.sig(signature).target;
        let declared = if target.is_nil() { signature } else { target };
        let returned = self.checker.get_return_type_of_signature(declared);
        self.is_never(returned)
    }

    /// The function of the program that `call` calls, where its signature is one's, or
    /// a variable's that is given one.
    fn function_called(&mut self, call: Node) -> Option<Node> {
        let ast = self.ast;
        let callee = skip_parentheses(ast, call.expression(ast));
        if callee.kind(ast) == SyntaxKind::Identifier {
            let symbol = self.checker.get_resolved_symbol_or_nil(callee);
            if symbol.is_some() {
                let declaration = self.checker.sym(symbol).value_declaration;
                if declaration.is_some()
                    && declaration.kind(ast) == SyntaxKind::VariableDeclaration
                    && declaration.initializer(ast).is_some()
                {
                    let given = skip_parentheses(ast, declaration.initializer(ast));
                    if is_function_expression_or_arrow_function(ast, given) {
                        return Some(given);
                    }
                }
            }
        }
        let facts = self.checker.typed_facts().expression(call);
        let signature = facts.and_then(|facts| facts.signature)?;
        let declaration = self.checker.sig(signature).declaration;
        if declaration.is_nil() {
            return None;
        }
        self.implementation(declaration)
    }

    /// The getter with a body that the access `read` runs.
    fn getter_read(&self, read: Node) -> Option<Node> {
        let ast = self.ast;
        let symbol = self.checker.typed_facts().expression(read)?.symbol?;
        self.checker
            .sym(symbol)
            .declarations
            .iter()
            .copied()
            .find(|declaration| {
                declaration.kind(ast) == SyntaxKind::GetAccessor && declaration.body(ast).is_some()
            })
    }

    /// The declaration that `node`, a name or `this`, is known by.
    fn root_declared(&mut self, node: Node) -> Option<Node> {
        let ast = self.ast;
        if node.kind(ast) == SyntaxKind::ThisKeyword {
            let mut at = node;
            while at.is_some() && !is_class_like(ast, at) {
                at = at.parent(ast);
            }
            return Some(at);
        }
        let symbol = self.checker.get_resolved_symbol_or_nil(node);
        if symbol.is_nil() {
            return None;
        }
        let declaration = self.checker.sym(symbol).value_declaration;
        declaration
            .is_some()
            .then(|| get_root_declaration(ast, declaration))
    }

    /// What the asserted conditions of the program test, read once.
    fn stale(&mut self) -> Rc<Stale> {
        if let Some(known) = &self.writers.stale {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let mut stale = Stale::default();
        let mut changed = Changed::default();
        let mut conditions = Vec::new();
        // (Each node with what is given to the target it is, or is within.)
        let mut stack: Vec<(Node, Option<Node>)> =
            self.files.roots().map(|root| (root, None)).collect();
        while let Some((node, given)) = stack.pop() {
            let mut target = None;
            let kind = node.kind(ast);
            match kind {
                SyntaxKind::VariableDeclaration => {
                    let around = node.parent(ast).parent(ast);
                    let value = if around.kind(ast) == SyntaxKind::ForOfStatement {
                        around.expression(ast)
                    } else {
                        node.initializer(ast)
                    };
                    if value.is_some() {
                        stale.given.entry(node).or_default().push(value);
                    }
                }
                SyntaxKind::BinaryExpression if is_assignment_expression(ast, node, false) => {
                    target = Some((node.left(ast), node.right(ast)));
                }
                SyntaxKind::ForOfStatement => {
                    target = Some((node.initializer(ast), node.expression(ast)));
                }
                SyntaxKind::CallExpression => {
                    if self.asserts_a_condition(node) {
                        match tested_by(self.checker, ast, node) {
                            Some(Tested::Part(condition)) => conditions.push(condition),
                            _ => conditions.extend(node.arguments(ast).iter()),
                        }
                    }
                }
                SyntaxKind::GetAccessor | SyntaxKind::SetAccessor => {
                    changed.add(ast, node.name(ast));
                }
                SyntaxKind::Identifier if given.is_some() && is_assignment_target(ast, node) => {
                    if let (Some(root), Some(value)) = (self.root_declared(node), given) {
                        stale.given.entry(root).or_default().push(value);
                    }
                }
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    let is_deleted = node.parent(ast).kind(ast) == SyntaxKind::DeleteExpression;
                    let name = get_element_or_property_access_name(ast, node);
                    if is_deleted || is_assignment_target(ast, node) {
                        if told(ast, name).is_none() && self.is_by_number(node) {
                            changed.indexed = true;
                        } else {
                            changed.add(ast, name);
                        }
                        if let Some(value) = given
                            && let Some(root) = self.root_declared(root_of(ast, node))
                        {
                            stale.given.entry(root).or_default().push(value);
                        }
                    }
                    changed.any |= name.is_some()
                        && matches!(
                            &*name.text(ast),
                            "assign" | "defineProperty" | "defineProperties"
                        );
                }
                _ => {}
            }
            node.for_each_child(ast, |child| {
                let given = match target {
                    Some((left, value)) if left == child => Some(value),
                    Some(_) => None,
                    None => given,
                };
                stack.push((child, given));
                false
            });
        }
        let mut seen = FxHashSet::default();
        while let Some(node) = conditions.pop() {
            if is_function_like(ast, node) || !seen.insert(node) {
                continue;
            }
            match node.kind(ast) {
                SyntaxKind::CallExpression => {
                    conditions.push(node.expression(ast));
                    match tested_by(self.checker, ast, node) {
                        Some(Tested::Part(tested)) => conditions.push(tested),
                        Some(Tested::Nothing) => {}
                        Some(Tested::Any) | None => {
                            conditions.extend(node.arguments(ast).iter());
                        }
                    }
                }
                SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                    if self.may_change(node, &changed)
                        && let Some(root) = self.root_declared(root_of(ast, node))
                    {
                        stale.tested.insert(root);
                    }
                    node.for_each_child(ast, |child| {
                        conditions.push(child);
                        false
                    });
                }
                SyntaxKind::Identifier => {
                    let symbol = self.checker.get_resolved_symbol_or_nil(node);
                    let Some(root) = self.root_declared(node) else {
                        continue;
                    };
                    if self.checker.is_symbol_assigned(symbol) {
                        stale.tested.insert(root);
                        continue;
                    }
                    // (A name for a condition, or of a member, tells of what it is given.)
                    let declaration = self.checker.sym(symbol).value_declaration;
                    let values = stale.given.get(&root).cloned().unwrap_or_default();
                    if declaration != root && changed.has(ast, name_bound(ast, declaration)) {
                        stale.tested.insert(root);
                        for value in &values {
                            if let Some(of) = self.root_declared(root_of(ast, *value)) {
                                stale.tested.insert(of);
                            }
                        }
                    }
                    if root.kind(ast) == SyntaxKind::VariableDeclaration {
                        conditions.extend(values);
                    }
                }
                _ => {
                    node.for_each_child(ast, |child| {
                        conditions.push(child);
                        false
                    });
                }
            }
        }
        let stale = Rc::new(stale);
        self.writers.stale = Some(Rc::clone(&stale));
        stale
    }

    /// Whether `call` is of a function that asserts a condition.
    fn asserts_a_condition(&mut self, call: Node) -> bool {
        let facts = self.checker.typed_facts().expression(call);
        let Some(signature) = facts.and_then(|facts| facts.signature) else {
            return false;
        };
        let predicate = self
            .checker
            .get_type_predicate_of_signature_exported(signature);
        predicate.is_some() && {
            let predicate = self.checker.pred(predicate);
            predicate.kind == TypePredicateKind::ASSERTS_IDENTIFIER && predicate.t.is_nil()
        }
    }

    /// Whether the key of the element access `node` is a number.
    fn is_by_number(&self, node: Node) -> bool {
        let ast = self.ast;
        node.kind(ast) == SyntaxKind::ElementAccessExpression && {
            let facts = self
                .checker
                .typed_facts()
                .expression(node.argument_expression(ast));
            facts.is_some_and(|facts| {
                let ty = self.checker.ty(facts.ty);
                ty.flags.intersects(TypeFlags::NUMBER_LIKE)
            })
        }
    }

    /// Whether the member that the access `read` reads may have another value at
    /// another time: it is of `changed`, or no declaration of the program's alone.
    fn may_change(&self, read: Node, changed: &Changed) -> bool {
        let ast = self.ast;
        if changed.has(ast, get_element_or_property_access_name(ast, read)) {
            return true;
        }
        let facts = self.checker.typed_facts().expression(read);
        let Some(symbol) = facts.and_then(|facts| facts.symbol) else {
            return true;
        };
        let declarations = &self.checker.sym(symbol).declarations;
        declarations.is_empty()
            || declarations.iter().any(|&declaration| {
                let file = get_source_file_of_node(ast, declaration);
                self.files.roots().all(|root| root != file)
            })
    }
}

impl Changed {
    /// Adds the member of the name `name`, or any where it is not told.
    fn add(&mut self, ast: &Ast, name: Node) {
        match told(ast, name) {
            Some(name) => {
                self.names.insert(name);
            }
            None => self.any = true,
        }
    }

    fn has(&self, ast: &Ast, name: Node) -> bool {
        let is_index = || name.text(ast).bytes().all(|byte| byte.is_ascii_digit());
        self.any
            || told(ast, name)
                .is_none_or(|told| self.names.contains(&told) || self.indexed && is_index())
    }
}

/// The name of a member, where `name` tells it.
fn told(ast: &Ast, name: Node) -> Option<Name> {
    let is_told = name.is_some()
        && matches!(
            name.kind(ast),
            SyntaxKind::Identifier
                | SyntaxKind::PrivateIdentifier
                | SyntaxKind::StringLiteral
                | SyntaxKind::NoSubstitutionTemplateLiteral
                | SyntaxKind::NumericLiteral
        );
    is_told.then(|| name.text_name(ast))
}

/// The name of the member that `declaration`, of a pattern, is given.
fn name_bound(ast: &Ast, declaration: Node) -> Node {
    if declaration.kind(ast) != SyntaxKind::BindingElement {
        return Node::NIL;
    }
    let property = declaration.property_name(ast);
    if property.is_some() {
        property
    } else {
        declaration.name(ast)
    }
}

/// Whether `value`, of the kind `kind`, is a cast to `never`.
fn is_cast_to_never(ast: &Ast, value: Node, kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression
    ) && value.type_(ast).kind(ast) == SyntaxKind::NeverKeyword
}
