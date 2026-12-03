//! The strings operators build (INT-020, D-274): a template, and `+`
//! whose result TypeScript types `string` (row `plus-no-coercion`, the
//! operator's O-12).
//!
//! Both are a concatenation (`Binary { Add }`). A template's substitution
//! that TypeScript does not read as a string (`isTypeAssignableToKind(…,
//! StringLike, true)`, the criterion by which `checkBinaryLikeExpression`
//! types `+`) is converted by JavaScript's ToString, the runtime's
//! `IntrinsicCall(ToString)` a level above it, right after it is
//! evaluated, as a template converts it; so is a substitution of
//! `never`, which TypeScript reads as a string but which may hold any
//! value at run time (D-665). `+` converts an operand by
//! ToPrimitive first, then ToString: the two agree for a primitive, so an
//! operand that cannot hold an object is converted the same way; one that
//! may (`maybeTypeOfKindConsideringBaseConstraint` with an object's kinds,
//! `unknown`, `any` and `void`) stays as it is, `+` of the string and the value,
//! which is JavaScript's addition and runs an own `valueOf` (D-275; the
//! back end at the pin does not load it: SUB-2376, row
//! `plus-object-operand`).
//!
//! A template's parts are concatenated in a balanced tree of `+`, its
//! height logarithmic in its parts: the parts are strings once converted,
//! so the order of the concatenations does not show, and each part is
//! evaluated and converted in its place, left to right.

use submilli_front_end::typed_ast::{Intrinsic, TypedExprKind};
use submilli_front_end::{BinOp, ExprId, Type};

use super::expressions::skip_parentheses;
use super::script::{Lowerer, Step};
use crate::prelude::{Node, TypeFlags};
use crate::sources::literal_text;

/// A part of a template: its text (the head, a middle or the tail) or a
/// substitution.
#[derive(Clone, Copy)]
enum Part {
    Text(Node),
    Value(Node),
}

impl Lowerer<'_, '_> {
    /// Whether the checker typed the `+` `node` `string`: a concatenation.
    pub(super) fn is_concatenation(&self, node: Node) -> bool {
        self.expression_facts(node)
            .is_some_and(|facts| facts.ty == self.checker.string_type)
    }

    /// `a + b` of the type `string`: the concatenation of its operands,
    /// each converted where it is a primitive that is no string.
    pub(super) fn lower_concatenation(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let lhs = self.lower_plus_operand(node.left(ast))?;
        let rhs = self.lower_plus_operand(node.right(ast))?;
        let ty = self.recorded_type(node)?;
        Ok((
            TypedExprKind::Binary {
                op: BinOp::Add,
                lhs,
                rhs,
            },
            ty,
        ))
    }

    /// The operand `node` of `+` (or `+=`) that TypeScript types `string`,
    /// a level below the current one: as it is (a generic value viewed
    /// through its bound) where TypeScript reads it as a string, as it is
    /// where it may hold an object (JavaScript's ToPrimitive is the
    /// addition's own), else converted by ToString.
    pub(super) fn lower_plus_operand(&mut self, node: Node) -> Step<ExprId> {
        // A value TypeScript reads as a string is one, whatever object
        // type it is intersected with (`T & { b?: 1 }` of a `T extends
        // string`, I-217): no ToPrimitive of it runs code.
        if self.may_hold_object(node) && !self.is_string_like(node) {
            return Ok(self.lower_expression(node)?.0);
        }
        self.lower_string_operand(node)
    }

    /// The operand `node` of a concatenation, a level below the current
    /// one: as it is where TypeScript reads it as a string (a type
    /// parameter's value viewed through its bound), else converted by
    /// JavaScript's ToString (a level above it).
    pub(super) fn lower_string_operand(&mut self, node: Node) -> Step<ExprId> {
        // A type parameter's value through its bound, as the operator reads
        // it (`t + u` of a `T extends string`, I-193, INT-042).
        if self.is_string_like(node) {
            return Ok(self.lower_viewed_operand(node)?.0);
        }
        self.lower_converted_to_string(node)
    }

    /// The substitution `node` of a template, a level below the current
    /// one: as [`Self::lower_string_operand`] has it, but for a value
    /// TypeScript types `never`, which it reads as a string (`never` is
    /// assignable to every kind) and which may hold any value at run time
    /// (a `never[]` that a `number[]` parameter filled): converted by
    /// ToString, as the template converts it, since the halves of a
    /// template's concatenation may otherwise add two such values as
    /// numbers (`` `${a}${b}` ``, D-665).
    fn lower_substitution(&mut self, node: Node) -> Step<ExprId> {
        let never = self
            .expression_facts(skip_parentheses(self.ast, node))
            .is_some_and(|facts| self.checker.ty(facts.ty).flags.intersects(TypeFlags::NEVER));
        if never {
            return self.lower_converted_to_string(node);
        }
        self.lower_string_operand(node)
    }

    /// `node` converted by JavaScript's ToString, a level above it, a
    /// level below the current one.
    fn lower_converted_to_string(&mut self, node: Node) -> Step<ExprId> {
        let span = self.span(node)?;
        self.enter(node)?;
        let converted = self.lower_expression(node).and_then(|(id, _)| {
            self.push_expr(
                TypedExprKind::IntrinsicCall {
                    kind: Intrinsic::ToString,
                    args: vec![id],
                },
                span,
                Type::String,
            )
        });
        self.leave();
        converted
    }

    /// Whether a value of `node` (in parentheses or not) may be an object,
    /// whose ToPrimitive may run its own `valueOf`: its type, or its base
    /// constraint, may be of an object's kinds, `unknown`, `any` or `void`
    /// (a function returning an object is one of a `() => void` type)
    /// (TypeScript's `maybeTypeOfKindConsideringBaseConstraint`), or it is
    /// a type parameter (or an operator over one) of no base constraint,
    /// whose values may be anything.
    fn may_hold_object(&mut self, node: Node) -> bool {
        let node = skip_parentheses(self.ast, node);
        let Some(facts) = self.expression_facts(node) else {
            return false;
        };
        let t = facts.ty;
        if self.checker.maybe_type_of_kind_considering_base_constraint(
            t,
            TypeFlags::OBJECT
                | TypeFlags::NON_PRIMITIVE
                | TypeFlags::UNKNOWN
                | TypeFlags::ANY
                | TypeFlags::VOID,
        ) {
            return true;
        }
        self.checker.maybe_type_of_kind(t, TypeFlags::INSTANTIABLE)
            && self.checker.get_base_constraint_of_type(t).is_nil()
    }

    /// Whether TypeScript reads the value of `node` (in parentheses or
    /// not) as a string: its type is assignable to the kind `StringLike`,
    /// strictly (a nullable, `unknown` or `any` value is none).
    fn is_string_like(&mut self, node: Node) -> bool {
        let node = skip_parentheses(self.ast, node);
        let Some(facts) = self.expression_facts(node) else {
            return false;
        };
        self.checker
            .is_type_assignable_to_kind_ex(facts.ty, TypeFlags::STRING_LIKE, true)
    }

    /// A template with substitutions, `` `a${x}b` ``: the concatenation of
    /// its head, each substitution and each text after one (an empty text
    /// left out, the head kept so the value is a string whatever its
    /// substitutions), of the type the checker gave the template (`string`,
    /// or a template literal or a string literal type in a constant
    /// context).
    pub(super) fn lower_template(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let mut parts = vec![Part::Text(node.head(ast))];
        for span in node.template_spans(ast).nodes(ast).iter() {
            parts.push(Part::Value(span.expression(ast)));
            let literal = span.literal(ast);
            if !literal.text(ast).is_empty() {
                parts.push(Part::Text(literal));
            }
        }
        let ty = self.recorded_type(node)?;
        let (lhs, rhs) = self.concatenate_halves(node, &parts)?;
        Ok((
            TypedExprKind::Binary {
                op: BinOp::Add,
                lhs,
                rhs,
            },
            ty,
        ))
    }

    /// The concatenations of the two halves of `parts` (two at least),
    /// each a level below the current one. The recursion halves the
    /// parts: its depth is logarithmic in them.
    fn concatenate_halves(&mut self, node: Node, parts: &[Part]) -> Step<(ExprId, ExprId)> {
        let halves = parts
            .len()
            .checked_div(2)
            .and_then(|middle| parts.split_at_checked(middle));
        // A defence: half of a length is within it.
        let Some((left, right)) = halves else {
            return Err(self.refuse_kind(node));
        };
        let lhs = self.concatenate(node, left)?;
        let rhs = self.concatenate(node, right)?;
        Ok((lhs, rhs))
    }

    /// The concatenation of `parts` (one at least) of the template `node`,
    /// a level below the current one: a part alone is its string.
    fn concatenate(&mut self, node: Node, parts: &[Part]) -> Step<ExprId> {
        match parts {
            // A defence: the halves of two parts or more are never empty.
            [] => Err(self.refuse_kind(node)),
            [Part::Value(value)] => self.lower_substitution(*value),
            [Part::Text(text)] => {
                let value = literal_text(text.text(self.ast));
                let span = self.span(*text)?;
                self.enter(*text)?;
                let pushed = self.push_expr(
                    TypedExprKind::String(value.clone()),
                    span,
                    Type::StringLiteral(value),
                );
                self.leave();
                pushed
            }
            _ => {
                let span = self.span(node)?;
                self.enter(node)?;
                let halves = self.concatenate_halves(node, parts);
                self.leave();
                let (lhs, rhs) = halves?;
                self.push_expr(
                    TypedExprKind::Binary {
                        op: BinOp::Add,
                        lhs,
                        rhs,
                    },
                    span,
                    Type::String,
                )
            }
        }
    }
}
