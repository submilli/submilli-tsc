//! The element type of an array that a length makes and `.fill` fills at
//! once, written with no type argument (`new Array(n).fill(v)`; row
//! `filled-array-element`, O-592; PRF-065, D-1448), or `Array(n).fill(v)`,
//! which is the same operation (row `filled-array-call`, O-885; PRF-321,
//! D-1800). The **maker** below is that `new` or call.
//!
//! TypeScript's `lib.d.ts` types either `any[]`. The runtime's prelude
//! declares `new <T>(arrayLength: number): T[]` and the call signature of the
//! same form, whose `T` nothing tells, so the pin infers `unknown`. Every
//! element is `v`, so [`Checker::hook_filled_array`] resolves the maker at the
//! widened type of `v`: what a `let` of no written type that `v` initializes
//! has.
//!
//! That type is asked for while the maker is resolved, which is before the
//! call of `fill` checks `v`. So `v` is checked for it with no contextual
//! type, as that `let`'s initializer is, and its type is kept
//! (`checkExpressionCached`), so an array filled with arrays, however deep,
//! checks each value once for it. Where that check comes back to the same
//! maker (in a loop, a value read from the array of the turn before; two
//! functions that each fill an array with the other's), the element type
//! would be told by itself: the maker, and each whose value led back to it,
//! keep the pin's `unknown`, whichever was asked for first
//! ([`Filling::Circular`]). Where two such cycles share a maker, the one met
//! second may read what the first gave (its `unknown[]`, kept by the pin's own
//! caches), so there the element type is of the order asked: `unknown`, or an
//! array of it.
//!
//! What it does not own: whether the length form is accepted at all, which
//! the rule after the check decides (row `array-length-constructor`,
//! `submilli-tsc`'s `filled_length`) by the same reading of the `fill`
//! ([`value_that_fills`]). A form the rule refuses has its error, whatever
//! its type. A cast or a `satisfies` between the two states the element type
//! itself, and a type argument does: the pin's type stays.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, a part of the
//! profile hooks' module, with no counterpart in the pin; Go: none.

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

use crate::prelude::*;

/// What is known of the maker of a filled array whose value's type was asked
/// for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Filling {
    /// The value is being checked: the maker's place among those whose values
    /// are, outermost first.
    Running(usize),
    /// The check of the value asked for the maker itself.
    Circular,
}

/// Each maker of a filled array whose value is being checked for its element
/// type, or depends on that type ([`Checker::hook_filled_array`]).
#[derive(Debug, Default)]
pub(super) struct Fillings {
    of: FxHashMap<Node, Filling>,
    /// Of each maker whose value is being checked, outermost first, the place
    /// of the outermost that the check came back to (its own, or one around
    /// it), if any.
    back_to: Vec<Option<usize>>,
}

impl Fillings {
    /// The check of the value of `node` begins; not where it is running, or
    /// `node` is known to depend on itself.
    fn enter(&mut self, node: Node) -> bool {
        match self.of.get(&node) {
            Some(&Filling::Running(place)) => {
                self.come_back_to(place);
                false
            }
            Some(Filling::Circular) => false,
            None => {
                self.of.insert(node, Filling::Running(self.back_to.len()));
                self.back_to.push(None);
                true
            }
        }
    }

    /// The check of the innermost running value came back to the maker at
    /// `place`.
    fn come_back_to(&mut self, place: usize) {
        if let Some(innermost) = self.back_to.last_mut() {
            *innermost = Some(innermost.map_or(place, |outer| outer.min(place)));
        }
    }

    /// The check of the value of `node`, the innermost, ends: whether its
    /// element type does not depend on itself.
    fn leave(&mut self, node: Node) -> bool {
        let Some(place) = self.back_to.pop().flatten() else {
            self.of.remove(&node);
            return true;
        };
        self.of.insert(node, Filling::Circular);
        // (The one around is on the way back too, unless it is `node`'s own.)
        if place < self.back_to.len() {
            self.come_back_to(place);
        }
        false
    }
}

/// The call of the member `fill` of `receiver`, by the name or a literal
/// key, and its value, where it is given that alone (a start or an end may
/// leave elements as they were) and it is no spread.
#[must_use]
pub fn value_that_fills(ast: &Ast, receiver: Node) -> Option<(Node, Node)> {
    let member = receiver.parent(ast);
    let name = match member.kind(ast) {
        SyntaxKind::PropertyAccessExpression => member.name(ast),
        SyntaxKind::ElementAccessExpression if member.expression(ast) == receiver => {
            let key = skip_parentheses(ast, member.argument_expression(ast));
            if !matches!(
                key.kind(ast),
                SyntaxKind::StringLiteral | SyntaxKind::NoSubstitutionTemplateLiteral
            ) {
                return None;
            }
            key
        }
        _ => return None,
    };
    if name.text(ast) != "fill" {
        return None;
    }
    let callee = past_parentheses_and_assertions(ast, member);
    let call = callee.parent(ast);
    if call.kind(ast) != SyntaxKind::CallExpression || call.expression(ast) != callee {
        return None;
    }
    only_argument(ast, call).map(|value| (call, value))
}

/// The one argument of the call or the `new` `node`, where it has one that
/// is no spread.
#[must_use]
pub fn only_argument(ast: &Ast, node: Node) -> Option<Node> {
    let mut arguments = node.arguments(ast).iter();
    let argument = arguments.next()?;
    (arguments.next().is_none() && argument.kind(ast) != SyntaxKind::SpreadElement)
        .then_some(argument)
}

/// The outermost of the parentheses and the `!` around `node`, or `node`. Up
/// the source: bounded by its size.
fn past_parentheses_and_assertions(ast: &Ast, node: Node) -> Node {
    let mut outermost = node;
    while matches!(
        outermost.parent(ast).kind(ast),
        SyntaxKind::ParenthesizedExpression | SyntaxKind::NonNullExpression
    ) {
        outermost = outermost.parent(ast);
    }
    outermost
}

impl Checker<'_> {
    /// Rows `filled-array-element` (O-592) and `filled-array-call` (O-885):
    /// the signature of the `new` or the call `node`, which the pin resolved
    /// to `signature`: that at the widened type of `v` where `node` is the
    /// `new Array(n)` or the `Array(n)` of a `.fill(v)`.
    pub(crate) fn hook_filled_array(&mut self, node: Node, signature: SignatureId) -> SignatureId {
        if self.compiler_options.submilli_scope().is_none()
            || node.type_arguments(self.ast).iter().next().is_some()
        {
            return signature;
        }
        let array = past_parentheses_and_assertions(self.ast, node);
        let Some((call, value)) = value_that_fills(self.ast, array) else {
            return signature;
        };
        if !self.is_length_form(node, signature) {
            return signature;
        }
        if !self.strict_check.fillings.enter(node) {
            return signature;
        }
        let kept = [node, call].map(|at| (at, self.signature_links.get(at).resolved_signature));
        let element = self.type_of_filling(value);
        // (What the check of `v` resolved of the two is not the program's.)
        for (at, resolved) in kept {
            self.signature_links.get(at).resolved_signature = resolved;
        }
        if !self.strict_check.fillings.leave(node) {
            return signature;
        }
        let generic = self.sig(signature).target;
        self.get_signature_instantiation(generic, &[element], &[], 0)
    }

    /// Whether the `new` or the call `node`, resolved to `signature`, makes an
    /// array of a length: of the global `Array` by its name, resolved to the
    /// prelude's generic signature of one parameter that is no rest.
    fn is_length_form(&mut self, node: Node, signature: SignatureId) -> bool {
        let ast = self.ast;
        let callee = skip_parentheses(ast, node.expression(ast));
        if callee.kind(ast) != SyntaxKind::Identifier
            || callee.text(ast) != "Array"
            || only_argument(ast, node).is_none()
            || self.sig(signature).target.is_nil()
            || self.signature_has_rest_parameter(signature)
        {
            return false;
        }
        let global = self.get_global_symbol("Array", SymbolFlags::VALUE, None);
        global.is_some()
            && self.get_resolved_symbol(callee) == global
            && self.is_prelude_declaration(self.sig(signature).declaration)
    }

    /// The widened type of `value`, checked with no contextual type and no
    /// inference of a call around it.
    fn type_of_filling(&mut self, value: Node) -> TypeId {
        self.push_contextual_type(value, TypeId::NIL, false);
        self.push_inference_context(value, InferenceContextId::NIL);
        let given = self.check_expression_cached(value);
        self.pop_inference_context();
        self.pop_contextual_type();
        let literal = self.get_widened_literal_type(given);
        let symbol = self.get_widened_unique_es_symbol_type(literal);
        self.get_widened_type(symbol)
    }
}
