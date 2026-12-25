//! What a body's narrowing may be wrong of (D-1012), so that a predicate
//! held to it would be too:
//!
//! - **the value of a `||=`, `&&=` or `??=`** whose right side tests
//!   something, whatever it is, as a comparison carries what is wrong of
//!   one name to another (`v === p`): it may be the left side's, which
//!   tests nothing, but the flow
//!   walk narrows by the right alone, where the binder gives the left no way
//!   of its own: a returned expression, a `const` read as a condition, a
//!   `case` of a `switch (true)`, a comma's right (row
//!   `coalesce-assignment-narrowing`);
//! - **a guard TypeScript infers** of a function the body names or makes
//!   (`v.every((e) => …)`), which nothing holds to its body: of a
//!   parameter that has a default (row `inferred-guard-default`), or by
//!   either of these in its own body;
//! - **a condition that a `const` holds** which is declared outside the body
//!   (`const r = (ok ||= p === "a")`), by either of these: the flow walk
//!   reads it where the `const` is read;
//! - **the value of a `??=` that is a branch's condition**, whatever its
//!   right side is: the binder gives a left side that is not `null` the true
//!   branch alone, though it may be falsy.
//!
//! What it does not own: a guard that a function writes, whose own error is
//! its body's; an inferred guard held at a written guard's type before the
//! body has it, which is that relation's (row `inferred-guard-default`).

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

use std::collections::VecDeque;
use std::rc::Rc;

use rustc_hash::{FxHashMap, FxHashSet};

use super::Rules;
use crate::ast::{
    Ast, get_immediately_invoked_function_expression, get_this_parameter, is_class_like,
    is_expression_node, is_function_like, is_logical_or_coalescing_assignment_expression,
    is_node_descendant_of, is_optional_chain, is_var_const, skip_parentheses,
};
use crate::prelude::{
    Node, SignatureId, SignatureKind, SyntaxKind, TypeFlags, TypeId, TypePredicateId,
};

/// What each function's narrowing rests on, read once.
#[derive(Default)]
pub(super) struct Trust {
    rests: FxHashMap<Node, Rc<[Rest]>>,
    /// The functions whose inferred guard nothing makes wrong.
    sound: FxHashSet<Node>,
}

/// What the narrowing of a function's body rests on.
#[derive(Clone, Copy)]
enum Rest {
    /// The value of a logical assignment that may narrow.
    Assigned(Node),
    /// The guard, inferred of a parameter with a default, of the function
    /// that this names or makes.
    Default(Node),
    /// The guard inferred of `function`, which `at` names or makes.
    Inferred { function: Node, at: Node },
    /// The condition `value` that the `const` read at `at`, declared outside
    /// the function, holds.
    Held { value: Node, at: Node },
}

/// What one place rests on, as it is read: each type is asked, and each
/// function and value is kept, where it is met first.
#[derive(Default)]
struct Resting {
    rests: Vec<Rest>,
    types: FxHashSet<TypeId>,
    met: FxHashSet<Node>,
}

/// Why a body's narrowing may be wrong.
#[derive(Clone, Copy)]
pub(super) enum Doubt {
    /// The value of this logical assignment, whose right side alone narrows.
    Assigned(Node),
    /// The guard inferred of a parameter with a default.
    Default(Used),
    /// The value of a logical assignment that is not the body's own.
    Within(Used),
    /// Nothing known: the program's allowance is spent.
    Unknown,
}

/// What in a body uses what is wrong.
#[derive(Clone, Copy)]
pub(super) enum Used {
    /// What names or makes the function.
    Function(Node),
    /// A read of the `const` that holds the condition.
    Held(Node),
}

impl Rules<'_, '_, '_> {
    /// What the narrowing of the body of `function` may be wrong by, if
    /// anything. Each function asked costs the program's allowance what its
    /// body rests on.
    pub(super) fn doubt(&mut self, function: Node) -> Option<Doubt> {
        let mut met: FxHashSet<Node> = FxHashSet::default();
        // Each function (or condition held), and what in `function` leads
        // to it.
        let mut queue = VecDeque::from([(function, None)]);
        while let Some((at, from)) = queue.pop_front() {
            let rests = self.rests_of(at);
            if !self.pay(rests.len().saturating_add(1)) {
                return Some(Doubt::Unknown);
            }
            for &rest in rests.iter() {
                match rest {
                    Rest::Assigned(assigned) => {
                        return Some(from.map_or(Doubt::Assigned(assigned), Doubt::Within));
                    }
                    Rest::Default(at) => {
                        return Some(Doubt::Default(from.unwrap_or(Used::Function(at))));
                    }
                    Rest::Inferred { function, at } => {
                        if !self.trust.sound.contains(&function) && met.insert(function) {
                            queue.push_back((function, Some(from.unwrap_or(Used::Function(at)))));
                        }
                    }
                    Rest::Held { value, at } => {
                        if !self.trust.sound.contains(&value) && met.insert(value) {
                            queue.push_back((value, Some(from.unwrap_or(Used::Held(at)))));
                        }
                    }
                }
            }
        }
        // (Each function met rests on functions met.)
        self.trust.sound.extend(met);
        None
    }

    /// What the narrowing of `place` rests on: a function's body, or a
    /// condition that a `const` holds.
    fn rests_of(&mut self, place: Node) -> Rc<[Rest]> {
        if let Some(known) = self.trust.rests.get(&place) {
            return Rc::clone(known);
        }
        let ast = self.ast;
        let within = if is_function_like(ast, place) {
            place.body(ast)
        } else {
            place
        };
        let mut resting = Resting::default();
        // Each node, and whether it is of the body's own flow.
        let mut stack = vec![(within, true)];
        while let Some((node, own)) = stack.pop() {
            self.function_named_by(node, &mut resting);
            // (A nested function narrows for the body by the functions it
            // names alone, which it may return or assign, but one that is
            // called where it is written runs in the body's flow.)
            let own = own
                && !is_class_like(ast, node)
                && (!is_function_like(ast, node)
                    || get_immediately_invoked_function_expression(ast, node).is_some());
            if own
                && is_logical_or_coalescing_assignment_expression(ast, node)
                && is_read(ast, node)
                && (self.may_narrow(node.right(ast)) || is_coalescing_branch(ast, node))
            {
                resting.rests.push(Rest::Assigned(node));
            }
            if own
                && node.kind(ast) == SyntaxKind::Identifier
                && let Some(value) = self.held_outside(node, within)
            {
                if resting.met.insert(value) {
                    resting.rests.push(Rest::Held { value, at: node });
                }
            }
            // (In source order: the first cause is the one that is told.)
            let children = stack.len();
            node.for_each_child(ast, |child| {
                stack.push((child, own));
                false
            });
            if let Some(children) = stack.get_mut(children..) {
                children.reverse();
            }
        }
        let rests: Rc<[Rest]> = Rc::from(resting.rests);
        self.trust.rests.insert(place, Rc::clone(&rests));
        rests
    }

    /// Adds to `resting` the guard inferred of the function that `node` names
    /// or makes, called there or not: a union of two functions of one type
    /// is one of them, and a variable's type is its first value's, so
    /// neither tells of the other where it is called.
    fn function_named_by(&mut self, node: Node, resting: &mut Resting) {
        match node.kind(self.ast) {
            SyntaxKind::Identifier
            | SyntaxKind::PropertyAccessExpression
            | SyntaxKind::ElementAccessExpression
            | SyntaxKind::CallExpression
            | SyntaxKind::ArrowFunction
            | SyntaxKind::FunctionExpression => {}
            SyntaxKind::MethodDeclaration => {
                self.checker.begin_query();
                let signature = self.checker.get_signature_from_declaration(node);
                self.inferred_by(signature, node, resting);
                return;
            }
            _ => return,
        }
        let facts = self.checker.typed_facts().expression(node);
        let Some(ty) = facts.map(|facts| facts.ty) else {
            return;
        };
        let callable = TypeFlags::OBJECT.union(TypeFlags::UNION_OR_INTERSECTION);
        if !self.checker.ty(ty).flags.intersects(callable) || !resting.types.insert(ty) {
            return;
        }
        self.checker.begin_query();
        for signature in self
            .checker
            .get_signatures_of_type(ty, SignatureKind::CALL)
            .to_vec()
        {
            self.inferred_by(signature, node, resting);
        }
    }

    /// The value of the `const` of no written type that `name` reads, where
    /// it is declared outside `within` and may be read as a condition, as
    /// an assertion's argument is too (`assert(r)`), or called: not one whose
    /// member is read.
    fn held_outside(&mut self, name: Node, within: Node) -> Option<Node> {
        let ast = self.ast;
        let parent = name.parent(ast);
        let is_part = match parent.kind(ast) {
            // (The name of the member is no variable's.)
            SyntaxKind::PropertyAccessExpression => true,
            SyntaxKind::ElementAccessExpression => parent.expression(ast) == name,
            _ => false,
        };
        if is_part || !is_expression_node(ast, name) {
            return None;
        }
        let symbol = self.checker.get_resolved_symbol(name);
        let declaration = self.checker.sym(symbol).value_declaration;
        if declaration.is_nil()
            || declaration.kind(ast) != SyntaxKind::VariableDeclaration
            || !is_var_const(ast, declaration)
            || declaration.type_(ast).is_some()
            || declaration.initializer(ast).is_nil()
            || is_node_descendant_of(ast, declaration, within)
        {
            return None;
        }
        let value = skip_parentheses(ast, declaration.initializer(ast));
        (!is_function_like(ast, value)).then_some(value)
    }

    /// Adds to `resting` the functions whose inferred guard `signature`, which
    /// `at` uses, has: its own, or one of those a union joins.
    fn inferred_by(&mut self, signature: SignatureId, at: Node, resting: &mut Resting) {
        let ast = self.ast;
        let mut stack = vec![signature];
        while let Some(signature) = stack.pop() {
            let predicate = self.checker.get_type_predicate_of_signature(signature);
            if predicate == TypePredicateId::NIL {
                continue;
            }
            let data = self.checker.sig(signature);
            if let Some(composite) = &data.composite {
                stack.extend(composite.signatures.iter().copied());
                continue;
            }
            let function = data.declaration;
            if function.is_nil()
                || function.type_(ast).is_some()
                || function.body(ast).is_nil()
                || !resting.met.insert(function)
            {
                continue;
            }
            let index = self.checker.pred(predicate).parameter_index;
            if let Some(parameter) = parameter_at(ast, function, index) {
                resting.rests.push(if parameter.initializer(ast).is_some() {
                    Rest::Default(at)
                } else {
                    Rest::Inferred { function, at }
                });
            }
        }
    }

    /// Whether the outcome of `value` may narrow a name, or a member: a
    /// name read or compared, a guard called.
    fn may_narrow(&mut self, value: Node) -> bool {
        let ast = self.ast;
        let mut tests = vec![value];
        while let Some(node) = tests.pop() {
            let node = skip_parentheses(ast, node);
            match node.kind(ast) {
                SyntaxKind::PrefixUnaryExpression => tests.push(node.operand(ast)),
                SyntaxKind::TypeOfExpression => tests.push(node.expression(ast)),
                SyntaxKind::ConditionalExpression => tests.extend([
                    node.condition(ast),
                    node.when_true(ast),
                    node.when_false(ast),
                ]),
                SyntaxKind::BinaryExpression => match node.operator_token(ast).kind(ast) {
                    SyntaxKind::AmpersandAmpersandToken
                    | SyntaxKind::BarBarToken
                    | SyntaxKind::QuestionQuestionToken
                    | SyntaxKind::CommaToken
                    | SyntaxKind::EqualsEqualsToken
                    | SyntaxKind::EqualsEqualsEqualsToken
                    | SyntaxKind::ExclamationEqualsToken
                    | SyntaxKind::ExclamationEqualsEqualsToken => {
                        tests.extend([node.left(ast), node.right(ast)]);
                    }
                    SyntaxKind::LessThanToken
                    | SyntaxKind::LessThanEqualsToken
                    | SyntaxKind::GreaterThanToken
                    | SyntaxKind::GreaterThanEqualsToken
                    | SyntaxKind::PlusToken
                    | SyntaxKind::MinusToken => {}
                    _ => return true,
                },
                // (A call narrows by its guard, and `v?.f()` by its chain.)
                SyntaxKind::CallExpression => {
                    let signature = self.checker.get_resolved_signature_exported(node);
                    if is_optional_chain(ast, node)
                        || self.checker.get_type_predicate_of_signature(signature)
                            != TypePredicateId::NIL
                    {
                        return true;
                    }
                }
                SyntaxKind::NewExpression
                | SyntaxKind::ObjectLiteralExpression
                | SyntaxKind::ArrayLiteralExpression
                | SyntaxKind::StringLiteral
                | SyntaxKind::NoSubstitutionTemplateLiteral
                | SyntaxKind::TemplateExpression
                | SyntaxKind::NumericLiteral
                | SyntaxKind::BigIntLiteral
                | SyntaxKind::TrueKeyword
                | SyntaxKind::FalseKeyword
                | SyntaxKind::NullKeyword => {}
                _ => return true,
            }
        }
        false
    }
}

/// The parameter of `function` at `index`, `this` aside.
pub(super) fn parameter_at(ast: &Ast, function: Node, index: i32) -> Option<Node> {
    let this = get_this_parameter(ast, function);
    let index = usize::try_from(index).ok()?;
    function
        .parameters(ast)
        .iter()
        .filter(|&parameter| parameter != this)
        .nth(index)
}

/// Whether the `??=` `node` is the condition of a branch, or an operand of
/// one.
fn is_coalescing_branch(ast: &Ast, node: Node) -> bool {
    if node.operator_token(ast).kind(ast) != SyntaxKind::QuestionQuestionEqualsToken {
        return false;
    }
    let mut at = node;
    loop {
        let parent = at.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::ParenthesizedExpression | SyntaxKind::PrefixUnaryExpression => {}
            SyntaxKind::BinaryExpression => match parent.operator_token(ast).kind(ast) {
                SyntaxKind::CommaToken => {}
                SyntaxKind::AmpersandAmpersandToken
                | SyntaxKind::BarBarToken
                | SyntaxKind::QuestionQuestionToken
                | SyntaxKind::AmpersandAmpersandEqualsToken
                | SyntaxKind::BarBarEqualsToken
                | SyntaxKind::QuestionQuestionEqualsToken => return true,
                _ => return false,
            },
            SyntaxKind::IfStatement | SyntaxKind::WhileStatement | SyntaxKind::DoStatement => {
                return parent.expression(ast) == at;
            }
            SyntaxKind::ForStatement | SyntaxKind::ConditionalExpression => {
                return parent.condition(ast) == at;
            }
            _ => return false,
        }
        at = parent;
    }
}

/// Whether something reads the value of the expression `node`: it is no
/// statement, no step of a `for`, and no operand whose value is dropped.
fn is_read(ast: &Ast, node: Node) -> bool {
    let mut at = node;
    loop {
        let parent = at.parent(ast);
        match parent.kind(ast) {
            SyntaxKind::ParenthesizedExpression => {}
            SyntaxKind::BinaryExpression
                if parent.operator_token(ast).kind(ast) == SyntaxKind::CommaToken =>
            {
                if parent.left(ast) == at {
                    return false;
                }
            }
            SyntaxKind::ExpressionStatement | SyntaxKind::VoidExpression => return false,
            SyntaxKind::ForStatement => return parent.condition(ast) == at,
            _ => return true,
        }
        at = parent;
    }
}
