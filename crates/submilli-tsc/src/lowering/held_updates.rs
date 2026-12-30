//! `r[i]++` and its like of a value that holds more than TypeScript has it hold
//! (I-2404, D-1588): the value of an `Object.assign` with an array holds the
//! other arguments' members among its elements (row
//! `object-assign-instance-source`, O-217), so that `r[i]`, a `number` where it
//! is written, may be a `string` when it is read. The operator does what
//! JavaScript has it do with the value read: ToNumeric, `+x`, before each
//! arithmetic operator (a `TypeError` of a bigint, as a number is added), and
//! for `+=` the sum of a number or the text that a string begins, by the value's
//! kind at run time. (A `+=` of an object is not lowered, I-2696: its own
//! `valueOf` may give a number or a text, and the contract's `+` has one type.)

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

use submilli_front_end::narrowing::{BindingId, ReferencePath};
use submilli_front_end::typed_ast::{TypedExprKind, TypeofTagKind};
use submilli_front_end::{BinOp, ExprId, Span, StmtId, Type, UnOp};

use super::assignments::{UPDATED_TEMPORARY, Write};
use super::dispatch::Temporary;
use super::expressions::skip_parentheses;
use super::script::{Lowerer, Step};
use crate::prelude::{Node, TypeData, TypeFlags, TypeId};

/// The role of the temporary that holds what a `+=` adds to a value that may be
/// a text, `#added_<n>`.
pub(super) const ADDED_TEMPORARY: &str = "added";

impl Lowerer<'_, '_> {
    /// Whether the value that the target `target` writes holds more there than
    /// TypeScript has it hold, each of a type that an arithmetic operator
    /// converts to a number.
    pub(super) fn holds_what_an_operator_converts(&mut self, target: Node) -> bool {
        self.held_and_converted(target).is_some()
    }

    /// The members of what [`Self::holds_what_an_operator_converts`] holds.
    fn held_and_converted(&mut self, target: Node) -> Option<Vec<TypeId>> {
        let target = skip_parentheses(self.ast, target);
        let held = self.checker.type_held_at(target)?;
        let members = self.members_of_held(held);
        let converted = TypeFlags::NUMBER_LIKE
            | TypeFlags::STRING_LIKE
            | TypeFlags::BOOLEAN_LIKE
            | TypeFlags::BIG_INT_LIKE
            | TypeFlags::NULLABLE
            | TypeFlags::OBJECT;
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
    /// number whatever it is: `+` joins a text, and an object's.
    pub(super) fn is_converted_by(&mut self, op: BinOp, target: Node) -> bool {
        self.held_and_converted(target).is_some_and(|members| {
            op != BinOp::Add || !self.any_is(&members, TypeFlags::STRING_LIKE | TypeFlags::OBJECT)
        })
    }

    fn any_is(&self, members: &[TypeId], kind: TypeFlags) -> bool {
        members
            .iter()
            .any(|&member| self.checker.ty(member).flags.intersects(kind))
    }

    /// Whether the `+=` `write` of the number `value` gives a sum or a text by
    /// what it reads: the checker has its value as both (D-1628).
    pub(super) fn is_sum_or_text(&mut self, write: Write, value: Node) -> bool {
        // (The value takes any text, and any number.)
        self.held_and_converted(write.read).is_some_and(|members| {
            self.any_is(&members, TypeFlags::STRING)
                && self.any_is(&members, TypeFlags::NUMBER)
                && !self.any_is(&members, TypeFlags::OBJECT)
        }) && self.expression_facts(value).is_some_and(|facts| {
            // (A type parameter's value is of its bound.)
            let bound = self.checker.get_base_constraint_or_type(facts.ty);
            self.members_of_held(bound).into_iter().all(|member| {
                let flags = self.checker.ty(member).flags;
                flags.intersects(TypeFlags::NUMBER_LIKE)
            })
        })
    }

    /// The value that the `write` of [`Self::is_sum_or_text`] writes, held
    /// after `stmts`, at the current level: `const #updated_n =
    /// r[i]; const #added_m = value; typeof #updated_n === "string" ? #updated_n
    /// + String(#added_m) : +#updated_n + #added_m`.
    pub(super) fn lower_sum_or_text(
        &mut self,
        write: Write,
        value: Node,
        span: Span,
        stmts: &mut Vec<StmtId>,
    ) -> Step<Temporary> {
        let node = write.node;
        let (read, read_ty) = self.lower_expression(write.read)?;
        let read = self.declare_temporary(UPDATED_TEMPORARY, read, read_ty, span, stmts)?;
        let (added, added_ty) = self.lower_expression(value)?;
        let added = self.declare_temporary(ADDED_TEMPORARY, added, added_ty, span, stmts)?;
        self.enter(node)?;
        let parts = self
            .text(node, (&read, &added), span)
            .and_then(|(cond, then_)| {
                let else_ = self.sum(node, (&read, &added), span)?;
                Ok(TypedExprKind::Ternary { cond, then_, else_ })
            });
        self.leave();
        let ty = Type::union(vec![Type::String, Type::Number]);
        let result = self.push_expr(parts?, span, ty.clone())?;
        self.declare_assigned(result, ty, span, stmts)
    }

    /// The value of the `+=` `node` of [`Self::is_sum_or_text`], which `assigned`
    /// holds, at the current level: a number where a write or a test before it
    /// left one alone, as the checker has it, which is checked as a narrowed
    /// read is.
    pub(super) fn value_of_sum_or_text(
        &mut self,
        node: Node,
        assigned: &Temporary,
        span: Span,
    ) -> Step<(ExprId, Type)> {
        let ty = self.recorded_type(node)?;
        if ty != Type::Number {
            let held = assigned.ty.clone();
            return Ok((self.read_temporary(span, assigned)?, held));
        }
        let path = ReferencePath::root(BindingId::Local {
            name: assigned.name.name.clone(),
            decl_scope: self.current_scope(),
        });
        let read = TypedExprKind::LocalRef {
            ident: assigned.name.clone(),
            boxed: false,
        };
        self.enter(node)?;
        let narrowed = self.wrap_narrowed(node, read, assigned.ty.clone(), ty, path);
        self.leave();
        let (narrowed, ty) = narrowed?;
        Ok((self.push_expr(narrowed, span, ty.clone())?, ty))
    }

    /// The test of a text of the value read, and what `+` joins of one, at the
    /// current level.
    fn text(
        &mut self,
        node: Node,
        (read, added): (&Temporary, &Temporary),
        span: Span,
    ) -> Step<(ExprId, ExprId)> {
        self.enter(node)?;
        let operands = self.operands_of_a_text(node, (read, added), span);
        self.leave();
        let (value, lhs, rhs) = operands?;
        let tag = TypeofTagKind::String;
        let test = TypedExprKind::TypeofTag { value, tag };
        let test = self.push_expr(test, span, Type::Boolean)?;
        let op = BinOp::Add;
        let joined = TypedExprKind::Binary { op, lhs, rhs };
        Ok((test, self.push_expr(joined, span, Type::String)?))
    }

    /// The value read as it is tested and as it is joined, and the value added
    /// as a text, at the current level.
    fn operands_of_a_text(
        &mut self,
        node: Node,
        (read, added): (&Temporary, &Temporary),
        span: Span,
    ) -> Step<(ExprId, ExprId, ExprId)> {
        self.enter(node)?;
        let inner = self
            .read_temporary(span, read)
            .and_then(|text| Ok((text, self.read_temporary(span, added)?)));
        self.leave();
        let (text, joined) = inner?;
        let tested = self.read_temporary(span, read)?;
        let cast = TypedExprKind::Cast {
            value: text,
            target_ty: Type::String,
            check: None,
        };
        let text = self.push_expr(cast, span, Type::String)?;
        Ok((tested, text, self.convert_to_string(node, joined)?))
    }

    /// The sum of the value read, as a number, and the value added, at the
    /// current level.
    fn sum(
        &mut self,
        node: Node,
        (read, added): (&Temporary, &Temporary),
        span: Span,
    ) -> Step<ExprId> {
        self.enter(node)?;
        // (`+` takes a type parameter's value too, which is a number.)
        let operands = self
            .number_of(node, read, span)
            .and_then(|lhs| Ok((lhs, self.number_of(node, added, span)?)));
        self.leave();
        let (lhs, rhs) = operands?;
        let op = BinOp::Add;
        self.push_expr(TypedExprKind::Binary { op, lhs, rhs }, span, Type::Number)
    }

    /// `+value`, at the current level.
    fn number_of(&mut self, node: Node, value: &Temporary, span: Span) -> Step<ExprId> {
        self.enter(node)?;
        let operand = self.read_temporary(span, value);
        self.leave();
        let op = UnOp::Pos;
        let operand = operand?;
        self.push_expr(TypedExprKind::Unary { op, operand }, span, Type::Number)
    }
}
