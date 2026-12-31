//! The writes of a name (INT-020, D-274): an assignment of a local or a
//! global (`=`), a compound one (`+=` and the other arithmetic, bitwise
//! and shift operators, `&&=`, `||=`, `??=`), and its prefix and postfix
//! updates (`++x`, `x--`); and what the writes of a property or an element
//! (`member_writes`, INT-034) share with them: the syntax of a write
//! ([`Write`]), the value a compound one or an update computes, and the
//! one an update adds. `=` of a property or an element as a statement is
//! `elements`' (INT-019).
//!
//! As a statement, a write is the contract's `AssignLocal` or
//! `AssignGlobal` of its value: the right operand for `=`; for a compound
//! one, its operator on the target's read and the right operand (a
//! concatenation for a `+=` TypeScript types `string`, `strings`); for
//! `++x` and `--x`, the read plus or minus one of its kind (row
//! `prefix-update`, the operator's O-52). Upstream's `infer_compound_assign`
//! builds the same. A logical one writes its operator's value back, which
//! for a name is what JavaScript's skipped write leaves.
//!
//! As a value, a write is a `Sequence` that holds its value in a
//! temporary (`#assigned_<n>`), writes the temporary and reads it back:
//! JavaScript's value of the write, of TypeScript's type of it, evaluated
//! once (upstream's `infer_assign_expr`). A postfix update is the
//! contract's `PostfixUnary` of the binding, in either position, with the
//! type the read of the target has where it is updated in
//! `postfix_operand_types`, keyed by the name's span.
//!
//! An update of a value that may be a number or a bigint (`x++` of a
//! `number | bigint`, I-189) adds the one of the value's kind, which only
//! the run time knows: the value read is held (`#updated_<n>`) and
//! `typeof #updated_n === "bigint" ? #updated_n + 1n : #updated_n + 1`
//! computes the new value, each operand the held value viewed as the
//! values its branch holds (a `Cast` with no check: the test proved it),
//! as a dispatch views its held receiver (`dispatch`). Such an update is
//! a `Sequence` in every position: the held read, the new value held and
//! written, then the new value (`++x`) or the read (`x++`, JavaScript's
//! ToNumeric of it, which is the value itself).

use submilli_front_end::typed_ast::{PostfixTarget, TypedExprKind, TypedStmtKind, TypeofTagKind};
use submilli_front_end::types::LiteralF64;
use submilli_front_end::{BinOp, ExprId, Ident, PostfixOp, Span, StmtId, Type};

use super::dispatch::Temporary;
use super::expressions::{Assigned, is_operand_of, may_be_bigint, skip_parentheses};
use super::script::{Lowerer, Step};
use crate::prelude::{Node, SyntaxKind, TypeData, TypeFlags, TypeId};
use crate::scanner_util::token_to_string;

/// The role of the temporary that holds the value of a write used as a
/// value, `#assigned_<n>` (the validator tells it by it).
pub(super) const ASSIGNED_TEMPORARY: &str = "assigned";

/// The role of the temporary that holds the instance of a generic value
/// that a write used as a value writes (`#instance_<n>`, INT-048): the
/// value held in `#assigned_<n>` converted at the target's type.
pub(super) const INSTANCE_TEMPORARY: &str = "instance";

/// The role of the temporary that holds the value an update reads, where
/// the update needs it twice: to add the one of the value's kind (I-189),
/// or as a property's or an element's postfix update's value
/// (`member_writes`), `#updated_<n>`.
pub(super) const UPDATED_TEMPORARY: &str = "updated";

/// A write: the expression `node`, whose target is `target` (out of its
/// parentheses and its non-null assertions, [`written_reference`]), of the
/// kind `kind`. A compound write, a logical one and an update read the
/// target as written, `read` (out of its parentheses): `o.p! += 1` reads
/// `o.p!`, which the run time checks (O-42), and writes `o.p` (I-195).
#[derive(Clone, Copy)]
pub(super) struct Write {
    pub(super) node: Node,
    pub(super) target: Node,
    pub(super) read: Node,
    pub(super) kind: WriteKind,
}

/// What a write computes.
#[derive(Clone, Copy)]
pub(super) enum WriteKind {
    /// `x = value`.
    Assign { value: Node },
    /// `x op= value` of an arithmetic, bitwise, shift or logical (`&&`,
    /// `||`) operator.
    Compound { op: BinOp, value: Node },
    /// `x ??= value`.
    Coalesce { value: Node },
    /// `++x` and `x++` (`Add`), `--x` and `x--` (`Sub`).
    Step { op: BinOp, postfix: bool },
}

/// The binary operator of the compound assignment operator `token`.
fn compound_op(token: SyntaxKind) -> Option<BinOp> {
    Some(match token {
        SyntaxKind::PlusEqualsToken => BinOp::Add,
        SyntaxKind::MinusEqualsToken => BinOp::Sub,
        SyntaxKind::AsteriskEqualsToken => BinOp::Mul,
        SyntaxKind::SlashEqualsToken => BinOp::Div,
        SyntaxKind::PercentEqualsToken => BinOp::Rem,
        SyntaxKind::AsteriskAsteriskEqualsToken => BinOp::Pow,
        SyntaxKind::LessThanLessThanEqualsToken => BinOp::Shl,
        SyntaxKind::GreaterThanGreaterThanEqualsToken => BinOp::Shr,
        SyntaxKind::GreaterThanGreaterThanGreaterThanEqualsToken => BinOp::UnsignedShr,
        SyntaxKind::AmpersandEqualsToken => BinOp::BitAnd,
        SyntaxKind::BarEqualsToken => BinOp::BitOr,
        SyntaxKind::CaretEqualsToken => BinOp::BitXor,
        SyntaxKind::AmpersandAmpersandEqualsToken => BinOp::And,
        SyntaxKind::BarBarEqualsToken => BinOp::Or,
        _ => return None,
    })
}

/// Whether `token` is an assignment operator (`=`, a compound or a
/// logical one).
pub(super) fn is_assignment(token: SyntaxKind) -> bool {
    matches!(
        token,
        SyntaxKind::EqualsToken | SyntaxKind::QuestionQuestionEqualsToken
    ) || compound_op(token).is_some()
}

/// What an assignment's or an update's target is, by its syntax.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TargetForm {
    /// A name: lowered here.
    Name,
    /// A property or an element: `=` as a statement is `elements`'; any
    /// other write of one is `member_writes`'.
    Member,
    /// An object or an array literal, not in parentheses: an assignment
    /// pattern (`assignment_patterns`, INT-059).
    Pattern,
    /// Anything else (what TypeScript rejects: a pattern in parentheses).
    Other,
}

/// The form of the target `target` (in parentheses or not; a pattern in
/// parentheses is the pin's error, TS2364), by the reference it writes
/// ([`written_reference`]).
pub(super) fn target_form(ast: &crate::ast::Ast, target: Node) -> TargetForm {
    if super::patterns::is_assignment_pattern(ast, target) {
        return TargetForm::Pattern;
    }
    let written = written_reference(ast, target);
    match written.kind(ast) {
        SyntaxKind::Identifier => TargetForm::Name,
        // (A member in an optional chain is no target: the pin's TS2779,
        // and JavaScript's early error; `refuse_target`.)
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression
            if !crate::ast::is_optional_chain(ast, written) =>
        {
            TargetForm::Member
        }
        _ => TargetForm::Other,
    }
}

/// The reference the target `target` of a write writes: out of its
/// parentheses, the non-null assertions and the `satisfies` around it,
/// which TypeScript takes it through (`checkReferenceExpression`'s
/// `skipOuterExpressions`) and which JavaScript writes through (`o.p! =
/// 3` writes `o.p`; I-195). A `satisfies` target is typed as its
/// operand's flow type (`checkSatisfiesExpression`), which the value is
/// checked against, so the write is the reference's own. The writes of a
/// target through a cast are refused ([`Lowerer::refuse_target`], row
/// `cast-write-target`).
pub(super) fn written_reference(ast: &crate::ast::Ast, target: Node) -> Node {
    let mut node = skip_parentheses(ast, target);
    while matches!(
        node.kind(ast),
        SyntaxKind::NonNullExpression | SyntaxKind::SatisfiesExpression
    ) {
        node = skip_parentheses(ast, node.expression(ast));
    }
    node
}

/// Whether the target `target` of a write is a reference through a
/// `satisfies` (under parentheses and `!` or not): an update of one is
/// refused (row `cast-write-target`), as TypeScript neither checks its
/// value against the operand's flow type nor narrows by it.
pub(super) fn is_through_satisfies(ast: &crate::ast::Ast, target: Node) -> bool {
    let mut node = skip_parentheses(ast, target);
    loop {
        match node.kind(ast) {
            SyntaxKind::SatisfiesExpression => return true,
            SyntaxKind::NonNullExpression => node = skip_parentheses(ast, node.expression(ast)),
            _ => return false,
        }
    }
}

/// The step `op` of the update operator `token` (`++`, `--`).
fn step_op(token: SyntaxKind) -> Option<BinOp> {
    match token {
        SyntaxKind::PlusPlusToken => Some(BinOp::Add),
        SyntaxKind::MinusMinusToken => Some(BinOp::Sub),
        _ => None,
    }
}

impl Lowerer<'_, '_> {
    /// The write `node` is, by its syntax, with the form of its target: an
    /// assignment, or a prefix or postfix `++` or `--`; `None` for any
    /// other expression, or a target that is no name, property or element.
    fn write_of(&mut self, node: Node) -> Option<(Write, TargetForm)> {
        let ast = self.ast;
        let (target, kind) = match node.kind(ast) {
            SyntaxKind::BinaryExpression => {
                let token = node.operator_token(ast).kind(ast);
                let value = node.right(ast);
                let kind = match token {
                    SyntaxKind::EqualsToken => WriteKind::Assign { value },
                    SyntaxKind::QuestionQuestionEqualsToken => WriteKind::Coalesce { value },
                    _ => WriteKind::Compound {
                        op: compound_op(token)?,
                        value,
                    },
                };
                (node.left(ast), kind)
            }
            SyntaxKind::PrefixUnaryExpression => (
                node.operand(ast),
                WriteKind::Step {
                    op: step_op(node.operator(ast))?,
                    postfix: false,
                },
            ),
            SyntaxKind::PostfixUnaryExpression => (
                node.operand(ast),
                WriteKind::Step {
                    op: step_op(node.operator(ast))?,
                    postfix: true,
                },
            ),
            _ => return None,
        };
        let form = self.write_form(target);
        // (An update through a `satisfies` is refused where it is lowered,
        // `refuse_update_through_satisfies`.)
        if matches!(kind, WriteKind::Step { .. }) && is_through_satisfies(ast, target) {
            return None;
        }
        matches!(form, TargetForm::Name | TargetForm::Member).then(|| {
            (
                Write {
                    node,
                    target: written_reference(ast, target),
                    read: skip_parentheses(ast, target),
                    kind,
                },
                form,
            )
        })
    }

    /// The form of the target `target` of a write: [`target_form`]'s, but a
    /// static field of a class named through the class (`C.x`), which is
    /// written as the global it is (`classes`), a name's; and so is a
    /// static of a dependency's class whose write the name's route refuses
    /// (`assignment_target`, `dependency_statics`).
    pub(super) fn write_form(&mut self, target: Node) -> TargetForm {
        let form = target_form(self.ast, target);
        let reference = written_reference(self.ast, target);
        if form == TargetForm::Member
            && (self.static_field_target(reference).is_some()
                || self.is_refused_dependency_static(reference))
        {
            return TargetForm::Name;
        }
        form
    }

    /// The write of a name `node` is, by its syntax: an assignment whose
    /// target is a name, or a prefix `++` or `--` of one (a postfix one is
    /// [`Self::lower_postfix_update`]'s).
    pub(super) fn name_write(&mut self, node: Node) -> Option<Write> {
        match self.write_of(node)? {
            (
                Write {
                    kind: WriteKind::Step { postfix: true, .. },
                    ..
                },
                _,
            ) => None,
            (write, TargetForm::Name) => Some(write),
            _ => None,
        }
    }

    /// The write of a property or an element `node` is, by its syntax:
    /// an assignment whose target is one, or an update of one.
    pub(super) fn member_write(&mut self, node: Node) -> Option<Write> {
        match self.write_of(node)? {
            (write, TargetForm::Member) => Some(write),
            _ => None,
        }
    }

    /// The write of a name `write` as a statement at `span`: the
    /// assignment of its value.
    pub(super) fn lower_write_statement(&mut self, write: Write, span: Span) -> Step<StmtId> {
        let (assigned, ident) = self.assignment_target(write.target)?;
        let ((value, _), reached) =
            self.reach(|lowerer| lowerer.lower_write_value_of(write, Used::Discarded))?;
        self.write_statement(write.node, assigned, ident, (value, reached), span)
    }

    /// The statements that write `value`, the read of a temporary that
    /// holds the written value (an assignment used as a value, an update's
    /// held step), to the binding named `ident`, at the current level: the
    /// write, after the test of a guarded local's flag where the write may
    /// run before its declaration (`guarded`; the value is computed, as
    /// JavaScript's `PutValue` has it).
    fn held_write_statements(
        &mut self,
        node: Node,
        assigned: Assigned,
        ident: Ident,
        value: ExprId,
        span: Span,
    ) -> Step<Vec<StmtId>> {
        let mut statements = Vec::with_capacity(2);
        if let Assigned::Guarded(_, test) = &assigned {
            statements.push(self.guard_statement(node, test)?);
        }
        statements.push(self.push_stmt(assigned.statement(ident, value), span)?);
        Ok(statements)
    }

    /// The statement that writes `value` (built a level below the current
    /// one, which it entered `reached` levels below) to the binding named
    /// `ident`, at the current level: the plain write, or, of a guarded
    /// local where it may run before its declaration, the write tested
    /// after its value is computed (`guarded`).
    pub(super) fn write_statement(
        &mut self,
        node: Node,
        assigned: Assigned,
        ident: Ident,
        (value, reached): (ExprId, u32),
        span: Span,
    ) -> Step<StmtId> {
        match assigned {
            Assigned::Guarded(target_ty, test) => {
                self.guarded_write(node, &test, (ident, target_ty, value), reached)
            }
            assigned => self.push_stmt(assigned.statement(ident, value), span),
        }
    }

    /// The write of a name `write` used as a value, at the current level:
    /// `Sequence { const #assigned_n = value; target = #assigned_n; }
    /// #assigned_n`, its statements a level below it and the value two.
    pub(super) fn lower_write_value_sequence(
        &mut self,
        write: Write,
    ) -> Step<(TypedExprKind, Type)> {
        self.lower_write_sequence(write, Used::Value)
    }

    /// [`Self::lower_write_value_sequence`] of a write whose value is
    /// dropped (a comma's left operand, `void`'s operand,
    /// `expressions::lower_dropped`): of a logical assignment of an
    /// evolving variable, the temporary holds the slot's value.
    pub(super) fn lower_dropped_write_sequence(
        &mut self,
        write: Write,
    ) -> Step<(TypedExprKind, Type)> {
        self.lower_write_sequence(write, Used::Discarded)
    }

    /// [`Self::lower_write_value_sequence`] of a write whose value is
    /// `used`.
    fn lower_write_sequence(&mut self, write: Write, used: Used) -> Step<(TypedExprKind, Type)> {
        let node = write.node;
        let span = self.span(node)?;
        let (assigned, ident) = self.assignment_target(write.target)?;
        self.enter(node)?;
        let built = self.held_write(write, used, assigned, ident, span);
        self.leave();
        let (stmts, temporary) = built?;
        self.enter(node)?;
        let result = self.read_temporary(span, &temporary);
        self.leave();
        Ok((
            TypedExprKind::Sequence {
                stmts,
                result: result?,
            },
            temporary.ty,
        ))
    }

    /// The statements of [`Self::lower_write_value_sequence`], at their
    /// level: the temporary's declaration and the write of it.
    fn held_write(
        &mut self,
        write: Write,
        used: Used,
        assigned: Assigned,
        ident: Ident,
        span: Span,
    ) -> Step<(Vec<StmtId>, Temporary)> {
        let deferred = self.defer_conversion(write);
        let lowered = self.lower_write_value_of(write, used);
        if let Some(value) = deferred {
            self.deferred_conversions.remove(&value);
        }
        let (value, ty) = lowered?;
        let mut stmts = Vec::with_capacity(3);
        let temporary = self.declare_assigned(value, ty, span, &mut stmts)?;
        let written = self.converted_for_write(deferred, &temporary, span, &mut stmts)?;
        self.enter(write.node)?;
        let read = self.read_temporary(span, &written);
        self.leave();
        stmts.extend(self.held_write_statements(write.node, assigned, ident, read?, span)?);
        Ok((stmts, temporary))
    }

    /// The right operand of the `=` `write`, used as a value, where it is
    /// of a generic function type (INT-048): JavaScript's value of the
    /// assignment is the value itself, which TypeScript types as the
    /// generic function (`(a = id)` is of `id`'s type), while the target
    /// holds it converted at its own type (`generic_values`). So the value
    /// is lowered as the generic value it is ([`Lowerer::deferred_conversions`]),
    /// held, and its write converts the held value
    /// ([`Self::converted_for_write`]). The node, recorded; the caller
    /// removes it once the value is lowered.
    pub(super) fn defer_conversion(&mut self, write: Write) -> Option<Node> {
        let WriteKind::Assign { value } = write.kind else {
            return None;
        };
        let value = skip_parentheses(self.ast, value);
        let ty = self.expression_facts(value)?.ty;
        if !crate::generic_conversions::is_generic_function_type(self.checker, ty) {
            return None;
        }
        self.deferred_conversions.insert(value);
        Some(value)
    }

    /// What the target of a write used as a value holds of the value held
    /// in `held` ([`Self::defer_conversion`]): the held value converted
    /// where the write's value flows, in a new `#instance_<n>` after
    /// `stmts` (its value a level below the current one), or `held`
    /// itself where nothing converts it.
    pub(super) fn converted_for_write(
        &mut self,
        deferred: Option<Node>,
        held: &Temporary,
        span: Span,
        stmts: &mut Vec<StmtId>,
    ) -> Step<Temporary> {
        let Some(value) = deferred else {
            return Ok(held.clone());
        };
        if !held.ty.is_generic_function() {
            return Ok(held.clone());
        }
        self.enter(value)?;
        let converted = self
            .reach(|lowerer| lowerer.read_temporary(span, held))
            .and_then(|(read, reached)| {
                self.convert_generic_value(value, (read, held.ty.clone()), reached, None)
                    .map(|converted| (read, converted))
            });
        self.leave();
        let (read, (converted, ty)) = converted?;
        if converted == read {
            return Ok(held.clone());
        }
        self.declare_temporary(INSTANCE_TEMPORARY, converted, ty, span, stmts)
    }

    /// Declares the value `value`, of `ty`, which a write writes, in a new
    /// `#assigned_<n>` after `stmts`, at the current level (the value a
    /// level below it): the temporary.
    pub(super) fn declare_assigned(
        &mut self,
        value: ExprId,
        ty: Type,
        span: Span,
        stmts: &mut Vec<StmtId>,
    ) -> Step<Temporary> {
        self.declare_temporary(ASSIGNED_TEMPORARY, value, ty, span, stmts)
    }

    /// Declares `value`, of `ty`, in a new temporary of the role `role`
    /// after `stmts`, at the current level (the value a level below it):
    /// the temporary.
    pub(super) fn declare_temporary(
        &mut self,
        role: &str,
        value: ExprId,
        ty: Type,
        span: Span,
        stmts: &mut Vec<StmtId>,
    ) -> Step<Temporary> {
        let name = self.temporary(role, span);
        stmts.push(self.push_stmt(
            TypedStmtKind::Const {
                name: name.clone(),
                ty: ty.clone(),
                value,
                doc: None,
            },
            span,
        )?);
        Ok(Temporary { name, ty })
    }

    /// The value `write` writes, a level below the current one, with its
    /// type: the right operand of `=` (a placeholder where the checker
    /// rejected it as the target's value), or the operator's node on the
    /// target's read, of TypeScript's type of the write. A logical one of
    /// a property or an element writes conditionally (`member_writes`),
    /// and a postfix update holds its read: neither reaches here.
    pub(super) fn lower_write_value(&mut self, write: Write) -> Step<(ExprId, Type)> {
        self.lower_write_value_of(write, Used::Value)
    }

    /// [`Self::lower_write_value`] of a write whose value is `used` as a
    /// value or discarded (a statement's, `lower_write_statement`).
    fn lower_write_value_of(&mut self, write: Write, used: Used) -> Step<(ExprId, Type)> {
        let node = write.node;
        let op = match write.kind {
            WriteKind::Assign { value } => {
                return if self.is_rejected_value(node, value)? {
                    self.rejected_placeholder(value)
                } else {
                    self.lower_expression(value)
                };
            }
            WriteKind::Compound { op, .. } | WriteKind::Step { op, .. } => op,
            WriteKind::Coalesce { .. } => BinOp::NullishCoalesce,
        };
        // A logical assignment of an evolving variable (`let v; v ??= 1;`)
        // is a definite assignment, whose target TypeScript types by its
        // declared type, the auto type (`checkIdentifier`'s
        // `AssignmentKind.Definite`), and so the operator `any`: as a
        // statement, whose value is dropped, the value written is the
        // slot's, which holds any value (`unknown`, as
        // `script::lower_uninitialized` has it, I-481); a value used is
        // TypeScript's `any`, refused (row `any-ban`, PRF-015).
        let evolving = used == Used::Discarded && self.is_evolving_logical_write(write);
        let ty = if evolving {
            Type::Unknown
        } else {
            self.recorded_type(node)?
        };
        let span = self.span(node)?;
        self.enter(node)?;
        let kind = self.lower_operation(write, op, &ty);
        self.leave();
        let kind = kind?;
        // A `??=` of a generic and a plain function, at a union of their
        // types, holds its operands as they are where the checker's type
        // reduced the generic one away (I-247's kind, INT-050).
        let ty = match (&write.kind, &kind) {
            (WriteKind::Coalesce { value }, TypedExprKind::NullishCoalesce { lhs, rhs }) => {
                self.held_parts_type((node, *value), ty, &[*lhs, *rhs], "the operator `??=`")?
            }
            // (And `||=` and `&&=`, review round 8.)
            (
                WriteKind::Compound {
                    op: BinOp::Or | BinOp::And,
                    value,
                },
                TypedExprKind::Binary { lhs, rhs, .. },
            ) => self.held_parts_type((node, *value), ty, &[*lhs, *rhs], "a logical assignment")?,
            _ => ty,
        };
        let id = self.push_expr(kind, span, ty.clone())?;
        Ok((id, ty))
    }

    /// Whether `write` is a logical assignment (`&&=`, `||=`, `??=`) of
    /// an evolving variable, whose target TypeScript types by the auto
    /// type ([`Self::lower_write_value`]): its value used is TypeScript's
    /// `any`, its value dropped the slot's.
    pub(super) fn is_evolving_logical_write(&self, write: Write) -> bool {
        matches!(
            write.kind,
            WriteKind::Coalesce { .. }
                | WriteKind::Compound {
                    op: BinOp::Or | BinOp::And,
                    ..
                }
        ) && self
            .expression_facts(write.read)
            .is_some_and(|facts| facts.ty == self.checker.auto_type)
    }

    /// The node of the operator `op` of `write` (not `=`), of the type
    /// `ty`, its operands a level below the current one.
    fn lower_operation(&mut self, write: Write, op: BinOp, ty: &Type) -> Step<TypedExprKind> {
        let node = write.node;
        // (The target as written, read: through its assertions.)
        let target = write.read;
        match write.kind {
            WriteKind::Coalesce { value } => {
                let (lhs, _) = self.lower_expression(target)?;
                let (rhs, _) = self.lower_expression(value)?;
                Ok(TypedExprKind::NullishCoalesce { lhs, rhs })
            }
            WriteKind::Compound {
                op: BinOp::And | BinOp::Or,
                value,
            } => {
                let (lhs, _) = self.lower_expression(target)?;
                let (rhs, _) = self.lower_expression(value)?;
                Ok(TypedExprKind::Binary { op, lhs, rhs })
            }
            WriteKind::Compound {
                op: BinOp::Add,
                value,
            } if *ty == Type::String || self.is_concatenation(node) => {
                let lhs = self.lower_plus_operand(target, value)?;
                let rhs = self.lower_plus_operand(value, target)?;
                Ok(TypedExprKind::Binary { op, lhs, rhs })
            }
            WriteKind::Compound { value, .. } => {
                // The value, of a type parameter, through its bound (I-193).
                // (A target of one takes no number: the pin rejects the
                // write, TS2322, whose statement is a placeholder.) A target
                // of a generic indexed access is read through its constraint
                // (`this[k] += 5` of a `K extends "x"`, I-364), which the
                // pin writes back as it relates a value to the constraint
                // for writing (`structuredTypeRelatedTo`'s indexed access).
                // So is a target of a union that holds a type parameter's
                // value (`x += 1` of a `let x: number | T`, I-216), read
                // through its base constraint, the write of the result a
                // value of the union's.
                let indexed = self
                    .expression_facts(skip_parentheses(self.ast, target))
                    .is_some_and(|facts| self.is_bounded_indexed_access(facts.ty));
                let (lhs, target_ty) = if self.is_converted_by(op, target) {
                    self.lower_numeric(node, target, ty)?
                } else if indexed || self.is_generic_union_operand(target) {
                    self.lower_viewed_operand(target)?
                } else {
                    let (lhs, target_ty) = self.lower_expression(target)?;
                    (lhs, self.read_type(target, target_ty)?)
                };
                let (rhs, value_ty) = self.lower_viewed_operand(value)?;
                // A defence: the pin rejects the operator on other
                // operands (TS2362, TS2363, TS2365).
                let numbers = is_operand_of(&target_ty, &Type::Number)
                    && is_operand_of(&value_ty, &Type::Number);
                let bigints = is_operand_of(&target_ty, &Type::BigInt)
                    && is_operand_of(&value_ty, &Type::BigInt);
                // Beside the pin's silent `never`, which types `+=` of a
                // string `never` (as `+`, `expressions`).
                let strings = op == BinOp::Add
                    && is_operand_of(&target_ty, &Type::String)
                    && is_operand_of(&value_ty, &Type::String);
                // An operation TypeScript types `number` of a value that may
                // be a bigint (`n *= t` of a `T extends number | bigint`,
                // I-214): row `generic-arithmetic-kind`.
                let bigint_as_number = !strings
                    && (may_be_bigint(&target_ty) || may_be_bigint(&value_ty))
                    && (!bigints || !is_operand_of(ty, &Type::BigInt));
                if bigint_as_number || (!numbers && !bigints && !strings) {
                    let construct = format!(
                        "the operator `{}` on `{}` and `{}`",
                        token_to_string(node.operator_token(self.ast).kind(self.ast)),
                        self.recorded_text(target),
                        self.recorded_text(value)
                    );
                    if bigint_as_number {
                        return Err(self.refuse_generic_arithmetic(node, &construct));
                    }
                    return Err(self.refuse(node, &construct));
                }
                Ok(TypedExprKind::Binary { op, lhs, rhs })
            }
            WriteKind::Step { .. } if is_mixed_update(ty) => {
                // The read held, then the one of its kind added (I-189):
                // `Sequence { const #updated_n = x; } <the step>`, its
                // statement a level below it and the read two.
                let span = self.span(node)?;
                self.enter(node)?;
                let built = self.lower_expression(target).and_then(|(read, read_ty)| {
                    let mut stmts = Vec::with_capacity(1);
                    let updated =
                        self.declare_temporary(UPDATED_TEMPORARY, read, read_ty, span, &mut stmts)?;
                    let result = self.mixed_step(node, target, &updated, op, ty)?;
                    Ok((stmts, result))
                });
                self.leave();
                let (stmts, result) = built?;
                Ok(TypedExprKind::Sequence { stmts, result })
            }
            WriteKind::Step { .. } => {
                let lhs = self.lower_stepped(node, target, op, ty)?;
                let rhs = self.step_one(node, ty)?;
                Ok(TypedExprKind::Binary { op, lhs, rhs })
            }
            // A defence: `=` writes its right operand.
            WriteKind::Assign { .. } => Err(self.refuse_kind(node)),
        }
    }

    /// Refuses the update `node` of `target`, read as a value of `ty` in
    /// the tree (a type parameter's through its bound, I-193), where the
    /// read is no number's or bigint's, or is not of the kind of `result`,
    /// TypeScript's type of the update, which the one it adds is of
    /// (`step_one`): TypeScript types an update of a type parameter's value
    /// by the type parameter itself, `number` for a bound of bigints too
    /// (row `generic-update-kind`, O-144, whose rule, STC0070 of
    /// `operator_rules`, rejects it first; this refusal guards the tree).
    pub(super) fn refuse_step_of(
        &mut self,
        node: Node,
        target: Node,
        ty: Type,
        result: &Type,
    ) -> Step<()> {
        let read = self.read_type(target, ty)?;
        let of_its_kind = match StepKind::of(result) {
            Some(StepKind::Number) => {
                is_operand_of(&read, &Type::Number) || self.holds_what_an_operator_converts(target)
            }
            Some(StepKind::BigInt) => is_operand_of(&read, &Type::BigInt),
            None => false,
        };
        if of_its_kind || self.members_are_of_kind(target, result) {
            return Ok(());
        }
        let construct = format!(
            "the operator `{}` on a value of type `{}`",
            token_to_string(node.operator(self.ast)),
            self.recorded_text(target)
        );
        Err(self.refuse(node, &construct))
    }

    /// Whether each member of the union the checker reads at `target` is of
    /// the kind of the update's result `result` through its bound, as an
    /// operator reads it (`o.v!++` of a `T | number`, whose member `T & {}`
    /// is a number, I-1466). One look a member.
    fn members_are_of_kind(&mut self, target: Node, result: &Type) -> bool {
        let kind = match StepKind::of(result) {
            Some(StepKind::Number) => TypeFlags::NUMBER_LIKE,
            Some(StepKind::BigInt) => TypeFlags::BIG_INT_LIKE,
            None => return false,
        };
        let Some(read) = self.expression_facts(target).map(|facts| facts.ty) else {
            return false;
        };
        let TypeData::Union(union) = &self.checker.ty(read).data else {
            return false;
        };
        let members = union.union_or_intersection.types.to_vec();
        members.into_iter().all(|member| {
            let bound = self.generic_constraint(member).unwrap_or(member);
            self.checker.is_type_assignable_to_kind(bound, kind)
        })
    }

    /// The one `++x` or `--x` adds or takes, of the kind of its result
    /// `ty` (TypeScript's `number` or `bigint`), a level below the current
    /// one. A target that may hold either is decided by its value at run
    /// time ([`Self::mixed_step`]).
    pub(super) fn step_one(&mut self, node: Node, ty: &Type) -> Step<ExprId> {
        let Some(kind) = StepKind::of(ty) else {
            let construct = format!(
                "the operator `{}` on a value of type `{}`",
                token_to_string(node.operator(self.ast)),
                self.recorded_text(node.operand(self.ast))
            );
            return Err(self.refuse(node, &construct));
        };
        let span = self.span(node)?;
        self.enter(node)?;
        let one = self.push_one(kind, span);
        self.leave();
        one
    }

    /// The one of `kind` at the current level.
    fn push_one(&mut self, kind: StepKind, span: Span) -> Step<ExprId> {
        match kind {
            StepKind::Number => self.push_expr(
                TypedExprKind::Number(1.0),
                span,
                Type::NumberLiteral(LiteralF64(1.0)),
            ),
            StepKind::BigInt => self.push_expr(
                TypedExprKind::BigInt("1".to_string()),
                span,
                submilli_front_end::types::bigint_literal_type("1"),
            ),
        }
    }

    /// The step `op` of the update `node` of a value that may be a number
    /// or a bigint, held in `updated` (the read of `target`), of
    /// TypeScript's type of the update `ty`, at the current level (I-189):
    /// `typeof #updated_n === "bigint" ? #updated_n + 1n : #updated_n + 1`,
    /// its test and branches a level below it, each operand the held value
    /// viewed as the values of its branch (the checker's members of the
    /// read's type of the branch's kind).
    pub(super) fn mixed_step(
        &mut self,
        node: Node,
        target: Node,
        updated: &Temporary,
        op: BinOp,
        ty: &Type,
    ) -> Step<ExprId> {
        let (bigints, numbers) = self.step_views(node, target)?;
        let span = self.span(node)?;
        self.enter(node)?;
        let built = self.typeof_bigint_test(node, updated).and_then(|test| {
            let then = self.viewed_step(node, updated, op, StepKind::BigInt, bigints)?;
            let otherwise = self.viewed_step(node, updated, op, StepKind::Number, numbers)?;
            Ok((test, then, otherwise))
        });
        self.leave();
        let (cond, then_, else_) = built?;
        self.push_expr(
            TypedExprKind::Ternary { cond, then_, else_ },
            span,
            ty.clone(),
        )
    }

    /// The views of the update `node`'s read of `target` as its bigints and
    /// as its numbers: the members of the checker's type of the read of
    /// each kind (a type parameter's through its bound), lowered. A read
    /// of another type is refused.
    fn step_views(&mut self, node: Node, target: Node) -> Step<(Type, Type)> {
        let recorded = self.expression_facts(target).map(|facts| facts.ty);
        let members: Vec<TypeId> = match recorded {
            Some(ty) => match &self.checker.ty(ty).data {
                TypeData::Union(union) => union.union_or_intersection.types.to_vec(),
                _ => vec![ty],
            },
            None => Vec::new(),
        };
        // A type parameter's value is read through its bound, as an
        // operator reads it (`x++` of a `bigint | number | T`, `T extends
        // number`: its numbers' view is `number`; I-193, INT-042), each
        // member of a bound that is a union of its own kind (`T extends
        // bigint | number`).
        let mut bounds = Vec::with_capacity(members.len());
        for member in members {
            let bound = self.bound_of_type_parameter(member);
            match &self.checker.ty(bound).data {
                TypeData::Union(union) => bounds.extend(&union.union_or_intersection.types),
                _ => bounds.push(bound),
            }
        }
        let members = bounds;
        // TypeScript's own test of each member's kind (`maybeTypeOfKind`,
        // which `getUnaryResultType` asks): a branded bigint or number
        // (`bigint & { __b?: 1 }`) is of its primitive's kind.
        let (bigints, numbers): (Vec<TypeId>, Vec<TypeId>) = members.iter().partition(|member| {
            self.checker
                .maybe_type_of_kind(**member, TypeFlags::BIG_INT_LIKE)
        });
        let numeric = numbers.iter().all(|member| {
            self.checker
                .maybe_type_of_kind(*member, TypeFlags::NUMBER_LIKE)
        });
        if bigints.is_empty() || numbers.is_empty() || !numeric {
            let construct = format!(
                "the operator `{}` on a value of type `{}`",
                token_to_string(node.operator(self.ast)),
                self.recorded_text(target)
            );
            return Err(self.refuse(node, &construct));
        }
        let bigints = self.checker.get_union_type(&bigints);
        let numbers = self.checker.get_union_type(&numbers);
        Ok((
            self.lower_type_at(bigints, target)?,
            self.lower_type_at(numbers, target)?,
        ))
    }

    /// The base constraint of `ty` where it is a type parameter that has
    /// one, or a generic intersection (`T & {}`); `ty` otherwise.
    fn bound_of_type_parameter(&mut self, ty: TypeId) -> TypeId {
        if self.is_generic_intersection(ty) {
            return self.generic_constraint(ty).unwrap_or(ty);
        }
        if !self
            .checker
            .ty(ty)
            .flags
            .intersects(TypeFlags::TYPE_PARAMETER)
        {
            return ty;
        }
        // The base constraint resolves a bound that is a type parameter;
        // where there is none (a circular constraint, TS2313) the value
        // keeps its own type, and no nil type reaches the checker.
        let bound = self.checker.get_base_constraint_of_type(ty);
        if bound.is_nil() {
            return ty;
        }
        bound
    }

    /// `typeof #updated_n === "bigint"` at the current level, the read one
    /// below it.
    fn typeof_bigint_test(&mut self, node: Node, updated: &Temporary) -> Step<ExprId> {
        let span = self.span(node)?;
        self.enter(node)?;
        let value = self.read_temporary(span, updated);
        self.leave();
        self.push_expr(
            TypedExprKind::TypeofTag {
                value: value?,
                tag: TypeofTagKind::BigInt,
            },
            span,
            Type::Boolean,
        )
    }

    /// `(#updated_n as <view>) op 1` of `kind` at the current level: the
    /// view and the one a level below it, the read two.
    fn viewed_step(
        &mut self,
        node: Node,
        updated: &Temporary,
        op: BinOp,
        kind: StepKind,
        view: Type,
    ) -> Step<ExprId> {
        let span = self.span(node)?;
        self.enter(node)?;
        let operands = self
            .enter(node)
            .and_then(|()| {
                let read = self.read_temporary(span, updated);
                self.leave();
                read
            })
            .and_then(|read| {
                let viewed = self.push_expr(
                    TypedExprKind::Cast {
                        value: read,
                        target_ty: view.clone(),
                        check: None,
                    },
                    span,
                    view.clone(),
                )?;
                let one = self.push_one(kind, span)?;
                Ok((viewed, one))
            });
        self.leave();
        let (lhs, rhs) = operands?;
        let ty = match kind {
            StepKind::Number => Type::Number,
            StepKind::BigInt => Type::BigInt,
        };
        self.push_expr(TypedExprKind::Binary { op, lhs, rhs }, span, ty)
    }

    /// `x++` or `x--` of a name: the contract's `PostfixUnary` of its
    /// binding (of its declared type), of TypeScript's type of the update,
    /// with the type of the read of the target there kept by the name's
    /// span (`postfix_operand_types`); of a value that may be a number or
    /// a bigint, the held read, the step of its kind written, then the
    /// read ([`Self::lower_held_postfix`]); through its non-null assertions
    /// (`x!++`), the checked read, then the update (I-195). An update of a property or an
    /// element is `member_writes`'.
    pub(super) fn lower_postfix_update(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let operand = node.operand(ast);
        if is_through_satisfies(ast, operand) {
            return Err(self.refuse_update_through_satisfies(operand));
        }
        if let Some(write) = self.member_write(node) {
            return self.lower_member_write(write);
        }
        if self.write_form(operand) != TargetForm::Name {
            return Err(self.refuse_target(operand));
        }
        let target = written_reference(ast, operand);
        let read = skip_parentheses(ast, operand);
        let (assigned, ident) = self.assignment_target(target)?;
        let ty = self.recorded_type(node)?;
        // A value that may be a number or a bigint: its read held, the
        // step of its kind (I-189); through non-null assertions too, read
        // through them.
        if is_mixed_update(&ty) {
            return self.lower_held_postfix(node, read, assigned, ident, ty);
        }
        // A guarded local where the update may run before its declaration
        // (`guarded`): the test first, as the update reads it first.
        if let Assigned::Guarded(target_ty, test) = assigned {
            return self.guarded_value(node, &test, |lowerer| {
                lowerer.postfix_of(node, (read, target), Assigned::Local(target_ty), ident, ty)
            });
        }
        self.postfix_of(node, (read, target), assigned, ident, ty)
    }

    /// The update `x++` or `x--` `node` of the name `target`, read as
    /// `read`, whose write is `assigned` and whose result TypeScript types
    /// `ty`, at the current level.
    fn postfix_of(
        &mut self,
        node: Node,
        (read, target): (Node, Node),
        assigned: Assigned,
        ident: Ident,
        ty: Type,
    ) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let op = match node.operator(ast) {
            SyntaxKind::PlusPlusToken => PostfixOp::Inc,
            SyntaxKind::MinusMinusToken => PostfixOp::Dec,
            // A defence: the parser makes no other postfix operator.
            _ => return Err(self.refuse_syntax_kind(node)),
        };
        if StepKind::of(&ty).is_none() {
            let construct = format!(
                "the operator `{}` on a value of type `{}`",
                token_to_string(node.operator(ast)),
                self.recorded_text(target)
            );
            return Err(self.refuse(node, &construct));
        }
        let operand_ty = self.recorded_type(target)?;
        self.keep_postfix_operand_type(ident.span, operand_ty);
        let asserted = read != target;
        let target = match assigned {
            // (A guarded local's test is around the update.)
            Assigned::Local(target_ty) | Assigned::Guarded(target_ty, _) => PostfixTarget::Local {
                ident,
                boxed: false,
                target_ty,
            },
            Assigned::Global(mangled, target_ty) => PostfixTarget::Global {
                name: ident,
                mangled,
                target_ty,
            },
        };
        // A target through its non-null assertions (`x!++`, I-195): the read
        // through them first, which the run time checks (O-42), then the
        // update of the name (`EffectThen`, each a level below it), which
        // reads it again where nothing ran between.
        if asserted {
            let span = self.span(node)?;
            let (effect, _) = self.lower_expression(read)?;
            self.enter(node)?;
            let result =
                self.push_expr(TypedExprKind::PostfixUnary { op, target }, span, ty.clone());
            self.leave();
            return Ok((
                TypedExprKind::EffectThen {
                    effect,
                    result: result?,
                },
                ty,
            ));
        }
        Ok((TypedExprKind::PostfixUnary { op, target }, ty))
    }

    /// `x++` or `x--` of a name that may hold a number or a bigint (I-189),
    /// through its non-null assertions or not, read as `read`,
    /// at the current level: `Sequence { const #updated_n = <read>; const
    /// #assigned_n = <the step>; x = #assigned_n; } #updated_n`, its
    /// statements a level below it and their values two.
    fn lower_held_postfix(
        &mut self,
        node: Node,
        read: Node,
        assigned: Assigned,
        ident: Ident,
        ty: Type,
    ) -> Step<(TypedExprKind, Type)> {
        let span = self.span(node)?;
        self.enter(node)?;
        let built = self.held_postfix_in(node, read, assigned, ident, &ty);
        self.leave();
        let (stmts, updated) = built?;
        self.enter(node)?;
        let result = self.read_temporary(span, &updated);
        self.leave();
        Ok((
            TypedExprKind::Sequence {
                stmts,
                result: result?,
            },
            ty,
        ))
    }

    /// The statements of [`Self::lower_held_postfix`], at their level,
    /// and the held read.
    fn held_postfix_in(
        &mut self,
        node: Node,
        target: Node,
        assigned: Assigned,
        ident: Ident,
        ty: &Type,
    ) -> Step<(Vec<StmtId>, Temporary)> {
        // A defence: `lower_postfix_update` took `++` or `--`.
        let Some(op) = step_op(node.operator(self.ast)) else {
            return Err(self.refuse_syntax_kind(node));
        };
        let span = self.span(node)?;
        let mut stmts = Vec::with_capacity(3);
        let (read, read_ty) = self.lower_expression(target)?;
        let updated = self.declare_temporary(UPDATED_TEMPORARY, read, read_ty, span, &mut stmts)?;
        self.enter(node)?;
        let step = self.mixed_step(node, target, &updated, op, ty);
        self.leave();
        let held = self.declare_assigned(step?, ty.clone(), span, &mut stmts)?;
        self.enter(node)?;
        let read = self.read_temporary(span, &held);
        self.leave();
        stmts.extend(self.held_write_statements(node, assigned, ident, read?, span)?);
        Ok((stmts, updated))
    }
}

/// The kind of the one an update adds.
#[derive(Clone, Copy)]
pub(super) enum StepKind {
    Number,
    BigInt,
}

impl StepKind {
    /// The kind of an update whose result TypeScript types `ty`: a
    /// number's or a bigint's; `None` for a value that may be either
    /// ([`is_mixed_update`]) or anything else.
    fn of(ty: &Type) -> Option<Self> {
        if is_operand_of(ty, &Type::Number) {
            Some(StepKind::Number)
        } else if is_operand_of(ty, &Type::BigInt) {
            Some(StepKind::BigInt)
        } else {
            None
        }
    }
}

/// Whether an update whose result TypeScript types `ty` may be of a number
/// or of a bigint (`getUnaryResultType`'s `number | bigint`): one whose
/// one only the value's kind decides (I-189).
pub(super) fn is_mixed_update(ty: &Type) -> bool {
    match ty.widen_literal() {
        Type::Union(members) => {
            members.len() == 2 && members.contains(&Type::Number) && members.contains(&Type::BigInt)
        }
        _ => false,
    }
}

impl Assigned {
    /// The statement that writes `value` to the binding named `ident`.
    /// Its callers alone (`write_statement`, `held_write_statements`) test a
    /// guarded local's flag around it, so it stays this module's.
    fn statement(self, ident: Ident, value: ExprId) -> TypedStmtKind {
        match self {
            // (A guarded local's test is around the write,
            // `Lowerer::write_statement`.)
            Assigned::Local(target_ty) | Assigned::Guarded(target_ty, _) => {
                TypedStmtKind::AssignLocal {
                    ident,
                    target_ty,
                    value,
                    boxed: false,
                    narrowed_shadow_ty: None,
                }
            }
            Assigned::Global(mangled, target_ty) => TypedStmtKind::AssignGlobal {
                ident,
                mangled,
                target_ty,
                value,
            },
        }
    }
}

/// Whether the value of a write is used as a value, or discarded (the
/// write is a statement's).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Used {
    Value,
    Discarded,
}
