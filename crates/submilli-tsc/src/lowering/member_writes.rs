//! The writes of properties and elements in an expression (INT-034,
//! D-277): a compound assignment (every operator, the logical ones too),
//! a prefix or postfix update and an assignment used as a value whose
//! target is a property or an element, and an assignment `=` by a key
//! whose values may name a member as well as an element (I-181, `keyed`).
//!
//! JavaScript evaluates the target's receiver and key once, first, then
//! reads the target (a compound or logical assignment, an update), then
//! the right operand, then writes. So the receiver and a key that is no
//! literal are held in temporaries before anything else (`#object_<n>`,
//! `#property_<n>`), and while the write is lowered, every lowering of
//! those two nodes is a read of its temporary ([`Lowerer::held_operand`],
//! which `lower_expression` asks first): the read of the target and its
//! write are then those of the routes a read and an `=` of the target
//! take (`elements`, `members`, `dispatch`, `keyed`), on the held values,
//! with whatever views and dispatches those routes build, so every route
//! a read or a write takes is the write's. A literal key has no effect
//! and is not held: the routes read its text.
//!
//! The write is a `Sequence` in every position (a statement is the
//! expression's `Expr`), its statements the holds, then:
//!
//! - `o.p = v` used as a value: `const #assigned_n = v;` and the write of
//!   it, the value `#assigned_n` (upstream's `infer_assign_expr`, its
//!   receiver and index held too);
//! - `o.p op= v` and `++o.p`: `const #assigned_n = <o.p> op v;` (`+=`
//!   typed `string` a concatenation, `assignments`) and its write, the
//!   value `#assigned_n`;
//! - `o.p++`: `const #updated_n = <o.p>; const #assigned_n = #updated_n +
//!   1;` and its write, the value `#updated_n` (JavaScript's ToNumeric of
//!   the read, which is the read: TypeScript admits a number or a bigint);
//! - `o.p &&= v`, `o.p ||= v`, `o.p ??= v`: the value `<o.p> && Sequence
//!   { const #assigned_n = v; <write> } #assigned_n` (`||`, `??`), which
//!   writes only where the operator evaluates its right operand, as
//!   JavaScript's does (a name's writes its value back, which no program
//!   tells apart; a property's write may run a setter or throw).
//!
//! An update of a value that may be a number or a bigint adds the one of
//! the value's kind (`assignments`' `mixed_step`, I-189). The read of a
//! compound assignment's or an update's target is narrowed where the flow
//! walk narrowed it (the record of such a target keeps the type the walk
//! was asked with, D-277's extension of D-243's recording point), and an
//! element's write is of the element's type before narrowing.

use submilli_front_end::BinOp;
use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, Span, StmtId, Type};

use super::assignments::{UPDATED_TEMPORARY, Write, WriteKind, is_mixed_update};
use super::dispatch::Temporary;
use super::elements::{WriteRoute, Written};
use super::script::{Lowerer, Step, Stop};
use crate::prelude::{Node, SyntaxKind};

/// The role of the temporary that holds a written member's receiver,
/// `#object_<n>`.
pub(super) const OBJECT_TEMPORARY: &str = "object";

/// The role of the temporary that holds a written element's key that is
/// no literal, `#property_<n>`.
pub(super) const PROPERTY_TEMPORARY: &str = "property";

impl<'l> Lowerer<'l, '_> {
    /// The temporary that holds the node `node` (out of its parentheses)
    /// while a write of a property or an element is lowered: its receiver,
    /// or its key.
    pub(super) fn held_operand(&self, node: Node) -> Option<Temporary> {
        self.held_operands
            .iter()
            .rev()
            .find(|(held, _)| *held == node)
            .map(|(_, temporary)| temporary.clone())
    }

    /// The write of a property or an element `write` as a value, at the
    /// current level: the `Sequence` of the module documentation, its
    /// statements a level below it and their values two.
    pub(super) fn lower_member_write(&mut self, write: Write) -> Step<(TypedExprKind, Type)> {
        let node = write.node;
        let span = self.span(node)?;
        self.enter(node)?;
        let mark = self.held_operands.len();
        let built = self.member_write_in(write, span);
        self.held_operands.truncate(mark);
        self.leave();
        let (stmts, result, ty) = built?;
        Ok((TypedExprKind::Sequence { stmts, result }, ty))
    }

    /// The statements, the value and the type of
    /// [`Self::lower_member_write`], at its statements' level.
    fn member_write_in(&mut self, write: Write, span: Span) -> Step<(Vec<StmtId>, ExprId, Type)> {
        let node = write.node;
        let mut stmts = Vec::new();
        self.hold_operands(write.target, &mut stmts)?;
        match write.kind {
            WriteKind::Assign { value } => {
                // (A generic value is held as it is, and written converted
                // at the target's type, `assignments`.)
                let rejected = self.is_rejected_value(node, value)?;
                let deferred = if rejected {
                    None
                } else {
                    self.defer_conversion(write)
                };
                let lowered = if rejected {
                    self.rejected_placeholder(value)
                } else {
                    self.lower_expression(value)
                };
                if let Some(value) = deferred {
                    self.deferred_conversions.remove(&value);
                }
                let (value, ty) = lowered?;
                let assigned = self.declare_assigned(value, ty.clone(), span, &mut stmts)?;
                let written = self.converted_for_write(deferred, &assigned, span, &mut stmts)?;
                self.write_member(write.target, &written, span, &mut stmts)?;
                let result = self.read_temporary(span, &assigned)?;
                Ok((stmts, result, ty))
            }
            WriteKind::Compound {
                op: op @ (BinOp::And | BinOp::Or),
                value,
            } => {
                let ty = self.recorded_type(node)?;
                let (result, ty) = self.conditional_write(write, op, value, &ty, span)?;
                Ok((stmts, result, ty))
            }
            WriteKind::Coalesce { value } => {
                let ty = self.recorded_type(node)?;
                let (result, ty) =
                    self.conditional_write(write, BinOp::NullishCoalesce, value, &ty, span)?;
                Ok((stmts, result, ty))
            }
            WriteKind::Step { op, postfix: true } => {
                let ty = self.recorded_type(node)?;
                let (read, read_ty) = self.lower_updated(node, write.read, &ty)?;
                let updated =
                    self.declare_temporary(UPDATED_TEMPORARY, read, read_ty, span, &mut stmts)?;
                self.enter(node)?;
                let step = if is_mixed_update(&ty) {
                    self.mixed_step(node, write.read, &updated, op, &ty)
                } else {
                    self.held_step(node, &updated, op, &ty)
                };
                self.leave();
                let assigned = self.declare_assigned(step?, ty.clone(), span, &mut stmts)?;
                self.write_member(write.target, &assigned, span, &mut stmts)?;
                let result = self.read_temporary(span, &updated)?;
                Ok((stmts, result, ty))
            }
            WriteKind::Compound {
                op: BinOp::Add,
                value,
            } if self.is_sum_or_text(write, value) => {
                let assigned = self.lower_sum_or_text(write, value, span, &mut stmts)?;
                self.write_member(write.target, &assigned, span, &mut stmts)?;
                let (result, ty) = self.value_of_sum_or_text(node, &assigned, span)?;
                Ok((stmts, result, ty))
            }
            WriteKind::Compound { .. } | WriteKind::Step { postfix: false, .. } => {
                let (value, ty) = self.lower_write_value(write)?;
                let assigned = self.declare_assigned(value, ty.clone(), span, &mut stmts)?;
                self.write_member(write.target, &assigned, span, &mut stmts)?;
                let result = self.read_temporary(span, &assigned)?;
                Ok((stmts, result, ty))
            }
        }
    }

    /// The stop of a write to a class's `prototype`, `target`, where row
    /// `prototype-mutation`'s error (O-85, STC0126) is at it.
    pub(super) fn stop_at_written_prototype(&mut self, target: Node) -> Step<()> {
        if crate::prototype_rules::prototype_of(self.ast, self.checker, target).is_some()
            && self.is_reported_at_node(target)?
        {
            return Err(Stop::Covered);
        }
        Ok(())
    }

    /// Holds the receiver of the property or element `target`, and its key
    /// where it is no literal, each in a temporary declared after `stmts`
    /// at the current level (its value a level below it), which every
    /// lowering of the node reads until the write is lowered
    /// ([`Self::held_operand`]): JavaScript's order, the receiver, then the
    /// key.
    pub(super) fn hold_operands(&mut self, target: Node, stmts: &mut Vec<StmtId>) -> Step<()> {
        self.stop_at_written_prototype(target)?;
        let ast = self.ast;
        let receiver = super::expressions::skip_parentheses(ast, target.expression(ast));
        // A static's class is named, with no value (`classes`): its key
        // alone is held. A base's accessor through `super` has no receiver
        // to hold, its key a literal (`inheritance`'s `super_accessor`).
        if !self.is_static_written(target)
            && !self.names_class(receiver)
            && self.super_accessor(target).is_none()
        {
            // A narrowed `this` whose member its class does not declare is
            // held as its class's instance, which the write's groups view
            // (`class_writes`, `narrowed_this`, I-377).
            match self.narrowed_this_receiver(target)? {
                Some(this) => self.holding_narrowed_this(this, |lowerer| {
                    lowerer.hold_operand(receiver, OBJECT_TEMPORARY, stmts)
                })?,
                None => self.hold_operand(receiver, OBJECT_TEMPORARY, stmts)?,
            }
        } else {
            // (A held receiver reads its guard where it is lowered.)
            self.guard_outer_target(target, stmts)?;
        }
        if target.kind(ast) == SyntaxKind::ElementAccessExpression {
            let key = target.argument_expression(ast);
            if !crate::element_keys::is_literal_key(ast, key) {
                let key = super::expressions::skip_parentheses(ast, key);
                self.hold_operand(key, PROPERTY_TEMPORARY, stmts)?;
            }
        }
        Ok(())
    }

    /// Holds `node` in a new temporary of the role `role` after `stmts`.
    pub(super) fn hold_operand(
        &mut self,
        node: Node,
        role: &str,
        stmts: &mut Vec<StmtId>,
    ) -> Step<()> {
        let (value, ty) = self.lower_expression(node)?;
        let span = self.span(node)?;
        let temporary = self.declare_temporary(role, value, ty, span, stmts)?;
        self.held_operands.push((node, temporary));
        Ok(())
    }

    /// The write of the value held in `assigned` to the property or element
    /// `target`, as `=` writes it (`elements`' `lower_written_member`, on
    /// the held operands), after `stmts`, at the current level.
    pub(super) fn write_member(
        &mut self,
        target: Node,
        assigned: &Temporary,
        span: Span,
        stmts: &mut Vec<StmtId>,
    ) -> Step<()> {
        match self.lower_written_member(target)? {
            WriteRoute::ByKeyName(names) => {
                self.write_by_key_name(target, &names, assigned, span, stmts)
            }
            WriteRoute::ByClassKey(names) => {
                self.write_by_class_key(target, &names, assigned, span, stmts)
            }
            WriteRoute::ByClass(write) => {
                self.write_by_class(target, &write, assigned, span, stmts)
            }
            WriteRoute::ByElement(groups) => {
                self.write_by_element(target, &groups, assigned, span, stmts)
            }
            WriteRoute::Store(Written::Static(written)) => {
                let statement = self.write_static(target, written, assigned, span)?;
                stmts.push(statement);
                Ok(())
            }
            WriteRoute::Store(written) => {
                self.enter(target)?;
                let value = self.read_temporary(span, assigned);
                self.leave();
                // (A static is written above.)
                let Some(statement) = written.statement(value?) else {
                    return Err(self.refuse_kind(target));
                };
                stmts.push(self.push_stmt(statement, span)?);
                Ok(())
            }
        }
    }

    /// `#updated_n op 1` of the kind of `ty` (TypeScript's type of the
    /// update), at the current level, its operands a level below it: the
    /// held read, converted (`stale_reads`' `lower_updated`).
    fn held_step(&mut self, node: Node, updated: &Temporary, op: BinOp, ty: &Type) -> Step<ExprId> {
        let span = self.span(node)?;
        self.enter(node)?;
        let lhs = self.read_temporary(span, updated);
        self.leave();
        let lhs = lhs?;
        let rhs = self.step_one(node, ty)?;
        self.push_expr(TypedExprKind::Binary { op, lhs, rhs }, span, ty.clone())
    }

    /// A logical assignment `write` of a property or an element (`op`:
    /// `&&`, `||` or `??`) whose right operand is `value`, of
    /// TypeScript's type `ty`, at the current level: the operator on the
    /// target's read and `Sequence { const #assigned_n = value; <the
    /// write>; } #assigned_n`, its operands a level below it, which writes
    /// only where the operator evaluates its right operand. Gives the node
    /// and its type: a `??=` of a generic and a plain function at a union
    /// of their types holds its operands as they are (`held_parts_type`,
    /// I-247's kind, INT-050).
    fn conditional_write(
        &mut self,
        write: Write,
        op: BinOp,
        value: Node,
        ty: &Type,
        span: Span,
    ) -> Step<(ExprId, Type)> {
        let node = write.node;
        let (lhs, _) = self.lower_expression(write.read)?;
        self.enter(node)?;
        let built = self.enter(node).and_then(|()| {
            let built = self.written_value_in(write, value, span);
            self.leave();
            built
        });
        self.leave();
        let (stmts, result, value_ty) = built?;
        self.enter(node)?;
        let rhs = self.push_expr(TypedExprKind::Sequence { stmts, result }, span, value_ty);
        self.leave();
        let rhs = rhs?;
        let (kind, ty) = match op {
            BinOp::NullishCoalesce => {
                let ty = self.held_parts_type(
                    (node, value),
                    ty.clone(),
                    &[lhs, rhs],
                    "the operator `??=`",
                )?;
                (TypedExprKind::NullishCoalesce { lhs, rhs }, ty)
            }
            // (`||=` and `&&=`, review round 8.)
            op => {
                let ty = self.held_parts_type(
                    (node, value),
                    ty.clone(),
                    &[lhs, rhs],
                    "a logical assignment",
                )?;
                (TypedExprKind::Binary { op, lhs, rhs }, ty)
            }
        };
        let id = self.push_expr(kind, span, ty.clone())?;
        Ok((id, ty))
    }

    /// The statements and the value of the sequence that writes the right
    /// operand `value` of a logical assignment `write`, at its
    /// statements' level, with the value's type.
    fn written_value_in(
        &mut self,
        write: Write,
        value: Node,
        span: Span,
    ) -> Step<(Vec<StmtId>, ExprId, Type)> {
        let (value, ty) = if self.is_rejected_value(write.node, value)? {
            self.rejected_placeholder(value)?
        } else {
            self.lower_expression(value)?
        };
        let mut stmts = Vec::with_capacity(2);
        let assigned = self.declare_assigned(value, ty.clone(), span, &mut stmts)?;
        self.write_member(write.target, &assigned, span, &mut stmts)?;
        let result = self.read_temporary(span, &assigned)?;
        Ok((stmts, result, ty))
    }
}
