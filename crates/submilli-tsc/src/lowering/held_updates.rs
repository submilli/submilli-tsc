//! `r[i]++` and its like of a value that holds more than TypeScript has it hold
//! (I-2404, D-1588): the value of an `Object.assign` with an array holds the
//! other arguments' members among its elements (row
//! `object-assign-instance-source`, O-217), so that `r[i]`, a `number` where it
//! is written, may be a `string` when it is read. The operator does what
//! JavaScript has it do with the value read: ToNumeric, `+x`, before each
//! arithmetic operator, and for `+=` the sum of a number or the text that a
//! string begins, by the value's kind at run time.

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

use submilli_front_end::typed_ast::{TypedExprKind, TypeofTagKind};
use submilli_front_end::{BinOp, ExprId, Span, StmtId, Type, UnOp};

use super::assignments::{UPDATED_TEMPORARY, Write};
use super::dispatch::Temporary;
use super::expressions::{is_operand_of, skip_parentheses};
use super::script::{Lowerer, Step};
use crate::prelude::{Node, TypeData, TypeFlags, TypeId};

/// The role of the temporary that holds what a `+=` adds to a value that may be
/// a text, `#added_<n>`.
pub(super) const ADDED_TEMPORARY: &str = "added";

impl Lowerer<'_, '_> {
    /// Whether the value that the target `target` writes holds more there than
    /// TypeScript has it hold, each of a primitive type that an arithmetic
    /// operator converts to a number.
    pub(super) fn holds_what_an_operator_converts(&mut self, target: Node) -> bool {
        self.held_of_primitives(target).is_some()
    }

    /// The members of what [`Self::holds_what_an_operator_converts`] holds.
    fn held_of_primitives(&mut self, target: Node) -> Option<Vec<TypeId>> {
        let target = skip_parentheses(self.ast, target);
        let held = self.checker.type_held_at(target)?;
        let members = self.members_of_held(held);
        let converted = TypeFlags::NUMBER_LIKE
            | TypeFlags::STRING_LIKE
            | TypeFlags::BOOLEAN_LIKE
            | TypeFlags::NULLABLE;
        let are_converted = members
            .iter()
            .all(|&member| self.checker.ty(member).flags.intersects(converted));
        are_converted.then_some(members)
    }

    /// The members of the union `ty`, or `ty` itself.
    fn members_of_held(&self, ty: TypeId) -> Vec<TypeId> {
        match &self.checker.ty(ty).data {
            TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
            _ => vec![ty],
        }
    }

    /// Whether the operator `op` converts what the target `target` holds to a
    /// number whatever it is: `+` joins a text.
    pub(super) fn is_converted_by(&mut self, op: BinOp, target: Node) -> bool {
        self.held_of_primitives(target).is_some_and(|members| {
            op != BinOp::Add || !members.into_iter().any(|member| self.is_text_type(member))
        })
    }

    fn is_text_type(&self, member: TypeId) -> bool {
        let flags = self.checker.ty(member).flags;
        flags.intersects(TypeFlags::STRING_LIKE)
    }

    /// Whether the `+=` `write` of the number `value` gives a sum or a text by
    /// what it reads, and its own value goes nowhere: TypeScript has that as a
    /// `number`, which a text is not.
    pub(super) fn is_sum_or_text(&mut self, write: Write, value: Node) -> bool {
        super::stored_reads::is_dropped(self.ast, write.node)
            && self.held_of_primitives(write.read).is_some_and(|members| {
                // (The value takes any text, and any number.)
                let has = |kind| {
                    members
                        .iter()
                        .any(|&member| self.checker.ty(member).flags.intersects(kind))
                };
                has(TypeFlags::STRING) && has(TypeFlags::NUMBER)
            })
            && self.expression_facts(value).is_some_and(|facts| {
                // (Not of a type parameter, whose value is viewed as a number.)
                self.members_of_held(facts.ty).into_iter().all(|member| {
                    let flags = self.checker.ty(member).flags;
                    flags.intersects(TypeFlags::NUMBER_LIKE)
                })
            })
    }

    /// The value that [`Self::is_sum_or_text`]'s `write` writes, held after
    /// `stmts`, at the current level, with its type: `const #updated_n = r[i];
    /// const #added_m = value; typeof #updated_n === "string" ? #updated_n +
    /// String(#added_m) : +#updated_n + #added_m`.
    pub(super) fn lower_sum_or_text(
        &mut self,
        write: Write,
        value: Node,
        span: Span,
        stmts: &mut Vec<StmtId>,
    ) -> Step<(Temporary, Type)> {
        let node = write.node;
        let (read, read_ty) = self.lower_expression(write.read)?;
        let read = self.declare_temporary(UPDATED_TEMPORARY, read, read_ty, span, stmts)?;
        let (added, added_ty) = self.lower_viewed_operand(value)?;
        if !is_operand_of(&added_ty, &Type::Number) {
            return Err(self.refuse(node, "the operator `+=` on a value of this type"));
        }
        let added = self.declare_temporary(ADDED_TEMPORARY, added, added_ty, span, stmts)?;
        let ty = Type::union(vec![Type::String, Type::Number]);
        self.enter(node)?;
        let built = self.sum_or_text(node, (&read, &added), span);
        self.leave();
        let (cond, then_, else_) = built?;
        let result = self.push_expr(
            TypedExprKind::Ternary { cond, then_, else_ },
            span,
            ty.clone(),
        )?;
        let assigned = self.declare_assigned(result, ty.clone(), span, stmts)?;
        Ok((assigned, ty))
    }

    /// The test and the branches of [`Self::lower_sum_or_text`], at the current
    /// level.
    fn sum_or_text(
        &mut self,
        node: Node,
        (read, added): (&Temporary, &Temporary),
        span: Span,
    ) -> Step<(ExprId, ExprId, ExprId)> {
        self.enter(node)?;
        let operands = self.operands_of_a_sum(node, (read, added), span);
        self.leave();
        let [tested, text, added_text, number, added_number] = operands?;
        let test = self.push_expr(
            TypedExprKind::TypeofTag {
                value: tested,
                tag: TypeofTagKind::String,
            },
            span,
            Type::Boolean,
        )?;
        let mut add = |lhs, rhs, ty| {
            let kind = TypedExprKind::Binary {
                op: BinOp::Add,
                lhs,
                rhs,
            };
            self.push_expr(kind, span, ty)
        };
        let joined = add(text, added_text, Type::String)?;
        let sum = add(number, added_number, Type::Number)?;
        Ok((test, joined, sum))
    }

    /// The value read as it is tested, as a text and as a number, and the value
    /// added as a text and as it is, at the current level: the test's, the
    /// text, the added text, the number and the added number.
    fn operands_of_a_sum(
        &mut self,
        node: Node,
        (read, added): (&Temporary, &Temporary),
        span: Span,
    ) -> Step<[ExprId; 5]> {
        self.enter(node)?;
        let inner = self
            .read_temporary(span, read)
            .and_then(|text| Ok((text, self.read_temporary(span, added)?)))
            .and_then(|(text, joined)| Ok((text, joined, self.read_temporary(span, read)?)));
        self.leave();
        let (text, joined, number) = inner?;
        let tested = self.read_temporary(span, read)?;
        let text = self.push_expr(
            TypedExprKind::Cast {
                value: text,
                target_ty: Type::String,
                check: None,
            },
            span,
            Type::String,
        )?;
        let joined = self.convert_to_string(node, joined)?;
        let number = self.push_expr(
            TypedExprKind::Unary {
                op: UnOp::Pos,
                operand: number,
            },
            span,
            Type::Number,
        )?;
        let added = self.read_temporary(span, added)?;
        Ok([tested, text, joined, number, added])
    }
}
