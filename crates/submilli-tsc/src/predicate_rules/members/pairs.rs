//! What a test of an object's own members goes over is made for it (row
//! `index-signature-by-values`, O-506; D-1336): the array of
//! `Object.entries(v)`, and each `[key, value]` pair in it. What a body tests
//! of one tells of the object while it holds what the object gave it, so a
//! body that may write one tells nothing: `p[1] = "s"` before `typeof p[1]`
//! leaves the object's member as it was.
//!
//! A function that a pair is given to by its call is read as the body is
//! (`isPair(p)`, I-1832), where it is known.
//!
//! What it does not own: a write of the object's own members, or of what they
//! hold (`predicate_rules::writes`).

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

use rustc_hash::FxHashSet;

use super::lists::By;
use crate::ast::{Ast, is_assignment_target, is_function_like};
use crate::predicate_rules::Rules;
use crate::prelude::{Node, SyntaxKind};

/// Most functions that one pair is followed into, each given it by a call.
const FUNCTIONS: usize = 32;

impl Rules<'_, '_, '_> {
    /// Whether the function `callback`, given to a call that goes over an object's
    /// own members `by` what the object makes, leaves that as it is made: it does
    /// nothing with the array of them (a third parameter; it has no rest, and no
    /// `arguments`), and reads each pair alone ([`Self::is_pair_read_alone`]). An
    /// array's own elements are no such copy.
    pub(super) fn leaves_what_it_is_given(&mut self, callback: Node, by: By) -> bool {
        if by == By::Element {
            return true;
        }
        let ast = self.ast;
        let parameters: Vec<Node> = callback.parameters(ast).iter().collect();
        if !self.takes_by_name(callback) {
            return false;
        }
        let is_list_unused = parameters.iter().skip(2).all(|parameter| {
            let name = parameter.name(ast);
            name.kind(ast) == SyntaxKind::Identifier
                && uses_of(ast, callback, name.text(ast)) == [name]
        });
        if !is_list_unused {
            return false;
        }
        if by != By::Entry {
            return true;
        }
        parameters
            .first()
            .is_some_and(|pair| self.is_pair_read_alone(pair.name(ast), callback))
    }

    /// Whether each function that `callback` may be, one written there or a guard
    /// given by its name to a call that goes over what the object makes, leaves
    /// that as it is made ([`Self::leaves_what_it_is_given`]).
    pub(super) fn leaves_each(&mut self, callback: Node, by: By) -> bool {
        if matches!(
            callback.kind(self.ast),
            SyntaxKind::ArrowFunction | SyntaxKind::FunctionExpression
        ) {
            return self.leaves_what_it_is_given(callback, by);
        }
        self.functions_called(callback).is_some_and(|functions| {
            functions
                .into_iter()
                .all(|function| self.leaves_what_it_is_given(function, by))
        })
    }

    /// Whether what is within `within` does no more with the pair that `name`
    /// declares than read one of the two (`p[1]`), its length, or name them
    /// (`const [k, e] = p`): it writes neither, and gives the pair to nothing but a
    /// function of which the same holds (`isPair(p)`).
    pub(super) fn is_pair_read_alone(&mut self, name: Node, within: Node) -> bool {
        let ast = self.ast;
        let mut met: FxHashSet<Node> = FxHashSet::default();
        let mut pending = vec![(name, within)];
        while let Some((name, within)) = pending.pop() {
            // (A pattern names what is in the pair.)
            if name.kind(ast) != SyntaxKind::Identifier || !met.insert(name) {
                continue;
            }
            if met.len() > FUNCTIONS || !self.pay_walk(within) {
                return false;
            }
            for found in uses_of(ast, within, name.text(ast)) {
                if found == name || is_read_of_one(ast, found) {
                    continue;
                }
                let Some(given) = self.parameters_given(found) else {
                    return false;
                };
                pending.extend(given);
            }
        }
        true
    }

    /// The names by which the functions that a call may run have its argument
    /// `pair`, each with its function; none where `pair` is no argument, or one
    /// of the functions is not known.
    fn parameters_given(&mut self, pair: Node) -> Option<Vec<(Node, Node)>> {
        let ast = self.ast;
        let pair = as_it_is_used(ast, pair)?;
        let call = pair.parent(ast);
        if call.kind(ast) != SyntaxKind::CallExpression {
            return None;
        }
        let arguments: Vec<Node> = call.arguments(ast).iter().collect();
        let position = arguments.iter().position(|&argument| argument == pair)?;
        if arguments
            .iter()
            .take(position)
            .any(|argument| argument.kind(ast) == SyntaxKind::SpreadElement)
        {
            return None;
        }
        let functions = self.functions_called(call.expression(ast))?;
        let mut given = Vec::with_capacity(functions.len());
        for function in functions {
            if !self.takes_by_name(function) {
                return None;
            }
            if let Some(parameter) = function.parameters(ast).iter().nth(position) {
                given.push((parameter.name(ast), function));
            }
        }
        Some(given)
    }

    /// Whether the function `function` has each argument by the name of a parameter
    /// alone: no rest, and no `arguments`.
    fn takes_by_name(&mut self, function: Node) -> bool {
        let ast = self.ast;
        *self.taken_by_name.entry(function).or_insert_with(|| {
            function
                .parameters(ast)
                .iter()
                .all(|parameter| parameter.dot_dot_dot_token(ast).is_nil())
                && uses_of(ast, function, "arguments").is_empty()
        })
    }
}

/// The identifiers `text` within `within` that may be the variable's of that name
/// there: not those of a function within that has a parameter of the name, but
/// for its computed name, which is no part of it.
pub(in crate::predicate_rules) fn uses_of(ast: &Ast, within: Node, text: &str) -> Vec<Node> {
    let mut uses = Vec::new();
    let mut stack = vec![within];
    while let Some(node) = stack.pop() {
        if node != within
            && is_function_like(ast, node)
            && node.parameters(ast).iter().any(|parameter| {
                let name = parameter.name(ast);
                name.is_some() && name.kind(ast) == SyntaxKind::Identifier && name.text(ast) == text
            })
        {
            let name = node.name(ast);
            if name.is_some() && name.kind(ast) == SyntaxKind::ComputedPropertyName {
                stack.push(name);
            }
            continue;
        }
        if node.kind(ast) == SyntaxKind::Identifier && node.text(ast) == text {
            let around = node.parent(ast);
            let is_member = matches!(
                around.kind(ast),
                SyntaxKind::PropertyAccessExpression | SyntaxKind::PropertyAssignment
            ) && around.name(ast) == node;
            // (`p is T` names it in a type.)
            if !is_member && around.kind(ast) != SyntaxKind::TypePredicate {
                uses.push(node);
            }
        }
        node.for_each_child(ast, |child| {
            stack.push(child);
            false
        });
    }
    uses
}

/// Whether the use `pair` of a pair's name reads one of the two or the length,
/// or names them.
pub(super) fn is_read_of_one(ast: &Ast, pair: Node) -> bool {
    let Some(pair) = as_it_is_used(ast, pair) else {
        return false;
    };
    let around = pair.parent(ast);
    match around.kind(ast) {
        SyntaxKind::VariableDeclaration => {
            around.initializer(ast) == pair
                && matches!(
                    around.name(ast).kind(ast),
                    SyntaxKind::ArrayBindingPattern | SyntaxKind::ObjectBindingPattern
                )
        }
        SyntaxKind::PropertyAccessExpression => {
            around.name(ast).text(ast) == "length" && as_it_is_used(ast, around).is_some()
        }
        SyntaxKind::ElementAccessExpression if around.expression(ast) == pair => {
            let Some(one) = as_it_is_used(ast, around) else {
                return false;
            };
            let user = one.parent(ast);
            // (A call of it gives the pair as `this`.)
            match user.kind(ast) {
                SyntaxKind::DeleteExpression => false,
                SyntaxKind::CallExpression => user.expression(ast) != one,
                SyntaxKind::TaggedTemplateExpression => user.tag(ast) != one,
                _ => true,
            }
        }
        _ => false,
    }
}

/// The expression `node` with the parentheses and the assertions around it,
/// which give the same value; none where one of them is written.
pub(in crate::predicate_rules) fn as_it_is_used(ast: &Ast, node: Node) -> Option<Node> {
    let mut used = node;
    loop {
        if is_assignment_target(ast, used) {
            return None;
        }
        let around = used.parent(ast);
        if !matches!(
            around.kind(ast),
            SyntaxKind::ParenthesizedExpression
                | SyntaxKind::NonNullExpression
                | SyntaxKind::AsExpression
                | SyntaxKind::TypeAssertionExpression
                | SyntaxKind::SatisfiesExpression
        ) || around.expression(ast) != used
        {
            return Some(used);
        }
        used = around;
    }
}
