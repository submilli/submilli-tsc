//! Which assignments of a member or an element surely give it no part of an empty array
//! (PRF-416, D-2012): of `h.v = "b"` TypeScript's own type says all, of `h.v += 1` or of
//! `h.v = Object.assign({}, { a: c[0]! }).a` it may leave out what the array holds.
//!
//! It is told by the syntax and the written types alone, and nothing is followed: what is not
//! sure is no more told than before PRF-416 ([`super::empty_reads`]).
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

use super::pattern_values::{Wanted, is_a_rest};
use super::shared_parts::is_a_default;
use super::written_types::makes_a_number;
use super::written_values::{cast_value, past_non_null};
use crate::prelude::*;

/// How deep the parts of a value are asked.
const DEPTH: usize = 16;

/// Most values that are asked for one assignment: a constant is asked at each use of it.
const STEPS: usize = 256;

impl Checker<'_> {
    /// Whether the assignment whose target is `place`, a member or an element, surely gives it
    /// a value of which TypeScript's type leaves out nothing.
    pub(super) fn is_given_a_plain_value(&mut self, place: Node) -> bool {
        let ast = self.ast;
        let mut whole = self.hook_marked_target(place);
        while whole.parent(ast).kind(ast) == SyntaxKind::ParenthesizedExpression {
            whole = whole.parent(ast);
        }
        let assignment = whole.parent(ast);
        let mut steps = STEPS;
        match assignment.kind(ast) {
            SyntaxKind::BinaryExpression
                if assignment.left(ast) == whole && !is_a_default(ast, assignment) =>
            {
                let value = assignment.right(ast);
                if self.is_aliasing_assignment(assignment) {
                    self.is_all_told(value, (&mut steps, DEPTH))
                } else {
                    // (Of any other, `h.v -= 1` of a `bigint` too, the value before tells.)
                    assignment.operator_token(ast).kind(ast) == SyntaxKind::PlusEqualsToken
                        && makes_a_string(ast, value, DEPTH)
                }
            }
            // (What a pattern or a loop takes of a value, with no default.)
            SyntaxKind::BinaryExpression
            | SyntaxKind::ShorthandPropertyAssignment
            | SyntaxKind::PrefixUnaryExpression
            | SyntaxKind::PostfixUnaryExpression => false,
            _ if is_a_rest(ast, place) => false,
            _ => self.values_taken(place, Wanted::All).is_some_and(|parts| {
                !parts.is_empty()
                    && parts
                        .iter()
                        .all(|part| self.is_all_told(part.value, (&mut steps, DEPTH)))
            }),
        }
    }

    /// Whether TypeScript's type of `value` surely says all that it may be.
    fn is_all_told(&mut self, value: Node, (steps, depth): (&mut usize, usize)) -> bool {
        let ast = self.ast;
        let Some((left, depth)) = steps.checked_sub(1).zip(depth.checked_sub(1)) else {
            return false;
        };
        *steps = left;
        let value = past_non_null(ast, value);
        // (What is of no value by its type is what an empty array's element is.)
        let ty = self.type_of_value(value);
        if ty.is_some() && self.is_never(ty) {
            return false;
        }
        // (A cast is tested at the run where TypeScript's type of its operand does not prove it.)
        if let Some(operand) = cast_value(ast, value) {
            let of = self.type_of_value(operand);
            return of.is_some() && ty.is_some() && !self.is_type_assignable_to(of, ty)
                || self.is_all_told(operand, (&mut *steps, depth));
        }
        match value.kind(ast) {
            SyntaxKind::NumericLiteral
            | SyntaxKind::BigIntLiteral
            | SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::TemplateExpression
            | SyntaxKind::RegularExpressionLiteral
            | SyntaxKind::TrueKeyword
            | SyntaxKind::FalseKeyword
            | SyntaxKind::NullKeyword
            | SyntaxKind::TypeOfExpression
            | SyntaxKind::VoidExpression
            | SyntaxKind::DeleteExpression => true,
            SyntaxKind::PrefixUnaryExpression => {
                matches!(
                    value.operator(ast),
                    SyntaxKind::ExclamationToken | SyntaxKind::PlusToken
                ) || self.is_all_told(value.operand(ast), (&mut *steps, depth))
            }
            SyntaxKind::ConditionalExpression => {
                self.is_all_told(value.when_true(ast), (&mut *steps, depth))
                    && self.is_all_told(value.when_false(ast), (&mut *steps, depth))
            }
            SyntaxKind::BinaryExpression => self.is_an_operators_plain(value, (steps, depth)),
            SyntaxKind::Identifier => self.is_a_plain_variable(value, (steps, depth)),
            SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
                self.is_all_told(value.expression(ast), (&mut *steps, depth))
                    && self.is_of_the_declared_part(value, ty)
            }
            SyntaxKind::CallExpression => self.gives_what_is_written(value),
            // (An empty one is what is asked for.)
            SyntaxKind::ArrayLiteralExpression if is_empty_array_literal(ast, value) => false,
            SyntaxKind::ArrayLiteralExpression => value.elements(ast).iter().all(|element| {
                let element = if is_spread_element(ast, element) {
                    element.expression(ast)
                } else {
                    element
                };
                self.is_all_told(element, (&mut *steps, depth))
            }),
            SyntaxKind::ObjectLiteralExpression => {
                value
                    .properties(ast)
                    .iter()
                    .all(|property| match property.kind(ast) {
                        SyntaxKind::PropertyAssignment => {
                            self.is_all_told(property.initializer(ast), (&mut *steps, depth))
                        }
                        SyntaxKind::SpreadAssignment => {
                            self.is_all_told(property.expression(ast), (&mut *steps, depth))
                        }
                        _ => false,
                    })
            }
            _ => false,
        }
    }

    /// See [`Checker::is_all_told`], of the binary expression `value`.
    fn is_an_operators_plain(&mut self, value: Node, (steps, depth): (&mut usize, usize)) -> bool {
        let ast = self.ast;
        let (left, right) = (value.left(ast), value.right(ast));
        match value.operator_token(ast).kind(ast) {
            SyntaxKind::AmpersandAmpersandToken
            | SyntaxKind::BarBarToken
            | SyntaxKind::QuestionQuestionToken => {
                self.is_all_told(left, (&mut *steps, depth))
                    && self.is_all_told(right, (&mut *steps, depth))
            }
            SyntaxKind::CommaToken | SyntaxKind::EqualsToken => {
                self.is_all_told(right, (&mut *steps, depth))
            }
            SyntaxKind::PlusToken => {
                makes_a_string(ast, value, depth)
                    || self.is_all_told(left, (&mut *steps, depth))
                        && self.is_all_told(right, (&mut *steps, depth))
            }
            SyntaxKind::EqualsEqualsToken
            | SyntaxKind::EqualsEqualsEqualsToken
            | SyntaxKind::ExclamationEqualsToken
            | SyntaxKind::ExclamationEqualsEqualsToken
            | SyntaxKind::LessThanToken
            | SyntaxKind::LessThanEqualsToken
            | SyntaxKind::GreaterThanToken
            | SyntaxKind::GreaterThanEqualsToken
            | SyntaxKind::InKeyword
            | SyntaxKind::InstanceOfKeyword => true,
            operator => {
                makes_a_number(operator)
                    && self.is_all_told(left, (&mut *steps, depth))
                    && self.is_all_told(right, (&mut *steps, depth))
            }
        }
    }

    /// See [`Checker::is_all_told`], of the name `name`: of a written type, or of a constant that
    /// takes such a value, or that a loop takes of one.
    fn is_a_plain_variable(&mut self, name: Node, bounds: (&mut usize, usize)) -> bool {
        let ast = self.ast;
        let symbol = self.get_resolved_symbol(name);
        if symbol == self.undefined_symbol {
            return true;
        }
        let declaration = self.sym(symbol).value_declaration;
        // (What an assignment or a test left of its type may have lost an element.)
        if declaration.is_nil() || self.type_of_value(name) != self.get_type_of_symbol(symbol) {
            return false;
        }
        match declaration.kind(ast) {
            SyntaxKind::Parameter => declaration.type_(ast).is_some(),
            SyntaxKind::VariableDeclaration if declaration.type_(ast).is_some() => true,
            SyntaxKind::VariableDeclaration => {
                let flags = self.get_combined_node_flags_cached(declaration);
                if flags & NodeFlags::BLOCK_SCOPED != NodeFlags::CONST {
                    return false;
                }
                let turn = declaration.parent(ast).parent(ast);
                let given = if turn.kind(ast) == SyntaxKind::ForOfStatement {
                    turn.expression(ast)
                } else {
                    declaration.initializer(ast)
                };
                given.is_some() && self.is_all_told(given, bounds)
            }
            _ => false,
        }
    }

    /// Whether `access`, of TypeScript's type `ty`, has the type that what it is read of gives the
    /// part, and not what an assignment or a test left of that.
    fn is_of_the_declared_part(&mut self, access: Node, ty: TypeId) -> bool {
        let whole = self.type_of_value(access.expression(self.ast));
        let Some(part) = self.part_accessed(access) else {
            return false;
        };
        if whole.is_nil() || ty.is_nil() {
            return false;
        }
        let object = self.get_apparent_type(whole);
        let Some(declared) = self.part_type(object, &part) else {
            return false;
        };
        let undefined = self.undefined_type;
        declared == ty || self.get_union_type(&[declared, undefined]) == ty
    }

    /// Whether `call` is of a function with a written result, which no type argument is in.
    fn gives_what_is_written(&mut self, call: Node) -> bool {
        let Some(resolved) = self.resolved_call(call) else {
            return false;
        };
        let declaration = self.declared_as(resolved);
        if declaration.is_nil() || declaration.type_(self.ast).is_nil() {
            return false;
        }
        // (A method of a generic class is an instance of the class's first.)
        let mut generic = resolved;
        while self.sig(generic).target.is_some() {
            generic = self.sig(generic).target;
        }
        self.get_return_type_of_signature(generic) == self.get_return_type_of_signature(resolved)
    }
}

/// Whether `value` is a string by what is written there: a `+` with one gives one of whatever
/// the other operand is.
fn makes_a_string(ast: &Ast, value: Node, depth: usize) -> bool {
    let mut value = past_non_null(ast, value);
    for _ in 0..depth {
        if value.kind(ast) != SyntaxKind::BinaryExpression
            || value.operator_token(ast).kind(ast) != SyntaxKind::PlusToken
        {
            break;
        }
        if is_a_text(ast, past_non_null(ast, value.right(ast))) {
            return true;
        }
        value = past_non_null(ast, value.left(ast));
    }
    is_a_text(ast, value)
}

fn is_a_text(ast: &Ast, value: Node) -> bool {
    matches!(
        value.kind(ast),
        SyntaxKind::StringLiteral
            | SyntaxKind::NoSubstitutionTemplateLiteral
            | SyntaxKind::TemplateExpression
            | SyntaxKind::TypeOfExpression
    )
}
