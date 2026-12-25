//! Where an operand of a union is held at its context's type alone (PRF-006,
//! D-1012): an element of an array literal, a branch of a conditional and
//! an operand of `||` and `??`, whose value the whole's place takes at a
//! written type. TypeScript gives the whole the union of its operands,
//! reduced by subtype, and relates that to the place; the values are read at
//! the place's type and never at the union's. `const rules: Rule[] = [isText,
//! isKind]` of a `type Rule = (v: unknown) => boolean` holds no guard, so the
//! strict check of the absorbed operands (`absorbed`, D-924) compares no
//! predicates of them there.
//!
//! What it does not own: another difference of an absorbed operand (a
//! class's, a member's written type): the value is made of the union's type,
//! which the lowering builds it by.
//!
//! SUBMILLI INTERVENTION (D-231): this module is Submilli's, with no
//! counterpart in the pin, and nothing in the pin's code calls it; Go: none.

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

impl Checker<'_> {
    /// Whether the value of the type `source` that the operand `operand`
    /// gives a union is held at the type its context gives it alone, and is
    /// of that type by the strict assignability.
    pub(super) fn is_held_at_its_context(&mut self, source: TypeId, operand: Node) -> bool {
        if !self.is_placed_by_context(operand) {
            return false;
        }
        let context = self.get_contextual_type(operand, ContextFlags::NONE);
        !context.is_nil()
            && !self.ty(context).flags.intersects(TypeFlags::ANY)
            && self.is_type_assignable_in_profile(source, context)
    }

    /// Whether `operand` is an operand of an array literal, a conditional or
    /// a `||` or `??`, whose value flows, by such operands and the members
    /// of object literals alone, to a place of a written type: a declaration
    /// with one, an argument, a cast, a `return` or an arrow function's
    /// expression of a written result, or the target of an assignment
    /// that is a statement. (A `satisfies` leaves the value the union's
    /// type.)
    fn is_placed_by_context(&self, operand: Node) -> bool {
        let ast = self.ast;
        let mut joined = false;
        let mut at = operand;
        loop {
            let parent = at.parent(ast);
            if parent.is_nil() {
                return false;
            }
            match parent.kind(ast) {
                SyntaxKind::ParenthesizedExpression | SyntaxKind::ObjectLiteralExpression => {}
                SyntaxKind::ArrayLiteralExpression => joined = true,
                SyntaxKind::PropertyAssignment if parent.initializer(ast) == at => {}
                SyntaxKind::ConditionalExpression if parent.condition(ast) != at => joined = true,
                SyntaxKind::BinaryExpression => match parent.operator_token(ast).kind(ast) {
                    SyntaxKind::BarBarToken | SyntaxKind::QuestionQuestionToken => joined = true,
                    SyntaxKind::EqualsToken => {
                        return joined
                            && parent.right(ast) == at
                            && parent.parent(ast).kind(ast) == SyntaxKind::ExpressionStatement;
                    }
                    _ => return false,
                },
                SyntaxKind::VariableDeclaration
                | SyntaxKind::PropertyDeclaration
                | SyntaxKind::Parameter => {
                    return joined && parent.initializer(ast) == at && parent.type_(ast).is_some();
                }
                SyntaxKind::CallExpression | SyntaxKind::NewExpression => {
                    return joined && parent.expression(ast) != at;
                }
                SyntaxKind::AsExpression | SyntaxKind::TypeAssertionExpression => return joined,
                SyntaxKind::ReturnStatement => {
                    let function = get_containing_function(ast, parent);
                    return joined && function.is_some() && function.type_(ast).is_some();
                }
                SyntaxKind::ArrowFunction => {
                    return joined && parent.body(ast) == at && parent.type_(ast).is_some();
                }
                _ => return false,
            }
            at = parent;
        }
    }
}
