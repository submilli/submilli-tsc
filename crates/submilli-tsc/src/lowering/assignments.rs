//! The writes of a name (INT-020, D-274): an assignment of a local or a
//! global (`=`), a compound one (`+=` and the other arithmetic, bitwise
//! and shift operators, `&&=`, `||=`, `??=`), and its prefix and postfix
//! updates (`++x`, `x--`). A write of a property or an element in an
//! expression, a compound one or an update of one is INT-034's (D-273);
//! `=` of one as a statement is `elements`' (INT-019).
//!
//! As a statement, a write is the contract's `AssignLocal` or
//! `AssignGlobal` of its value: the right operand for `=`; for a compound
//! one, its operator on the target's read and the right operand (a
//! concatenation for a `+=` TypeScript types `string`, `strings`); for
//! `++x` and `--x`, the read plus or minus one of its kind (row
//! `prefix-update`, the operator's O-52). Upstream's `infer_compound_assign`
//! builds the same. A logical one writes its operator's value back, which
//! for a name is what JavaScript's skipped write leaves; one whose right
//! operand TypeScript leaves out of its type (`conditions`'
//! `sole_left_operand`) is the target's read alone.
//!
//! As a value, a write is a `Sequence` that holds its value in a
//! temporary (`#assigned_<n>`), writes the temporary and reads it back:
//! JavaScript's value of the write, of TypeScript's type of it, evaluated
//! once (upstream's `infer_assign_expr`). A postfix update is the
//! contract's `PostfixUnary` of the binding, in either position, with the
//! type the read of the target has where it is updated in
//! `postfix_operand_types`, keyed by the name's span.

use submilli_front_end::typed_ast::{PostfixTarget, TypedExprKind, TypedStmtKind};
use submilli_front_end::types::LiteralF64;
use submilli_front_end::{BinOp, ExprId, Ident, PostfixOp, Span, StmtId, Type};

use super::dispatch::Temporary;
use super::expressions::{Assigned, is_operand_of, skip_parentheses};
use super::script::{Lowerer, Step};
use crate::prelude::{Node, SyntaxKind};
use crate::scanner_util::token_to_string;

/// The role of the temporary that holds the value of a write used as a
/// value, `#assigned_<n>` (the validator tells it by it).
pub(super) const ASSIGNED_TEMPORARY: &str = "assigned";

/// A write of a name: the expression `node`, whose target is the name
/// `target`, of the kind `kind`.
#[derive(Clone, Copy)]
pub(super) struct NameWrite {
    pub(super) node: Node,
    pub(super) target: Node,
    kind: WriteKind,
}

/// What a write of a name computes.
#[derive(Clone, Copy)]
enum WriteKind {
    /// `x = value`.
    Assign { value: Node },
    /// `x op= value` of an arithmetic, bitwise, shift or logical (`&&`,
    /// `||`) operator.
    Compound { op: BinOp, value: Node },
    /// `x ??= value`.
    Coalesce { value: Node },
    /// `++x` (`Add`) or `--x` (`Sub`).
    Step { op: BinOp },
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
    /// other write of one is INT-034's.
    Member,
    /// Anything else (a pattern, INT-022's; what TypeScript rejects).
    Other,
}

/// The form of the target `target` (in parentheses or not).
pub(super) fn target_form(ast: &crate::ast::Ast, target: Node) -> TargetForm {
    match skip_parentheses(ast, target).kind(ast) {
        SyntaxKind::Identifier => TargetForm::Name,
        SyntaxKind::PropertyAccessExpression | SyntaxKind::ElementAccessExpression => {
            TargetForm::Member
        }
        _ => TargetForm::Other,
    }
}

/// A write of a property or an element that INT-034 lowers (D-273), by
/// the phrase of its refusal.
#[derive(Clone, Copy)]
pub(super) enum MemberWrite {
    /// `=` used as a value.
    AssignedValue,
    /// A compound or logical assignment operator, in any position.
    Operator(SyntaxKind),
    /// `++` or `--`, prefix or postfix.
    Update,
}

impl MemberWrite {
    /// The write of the assignment operator `token` used as a value.
    pub(super) fn in_value(token: SyntaxKind) -> Self {
        if token == SyntaxKind::EqualsToken {
            MemberWrite::AssignedValue
        } else {
            MemberWrite::Operator(token)
        }
    }

    /// The phrase of its refusal.
    pub(super) fn phrase(self) -> String {
        match self {
            MemberWrite::AssignedValue => {
                "an assignment to a property or an element used as a value".to_string()
            }
            MemberWrite::Operator(token) => format!(
                "the operator `{}` on a property or an element",
                token_to_string(token)
            ),
            MemberWrite::Update => "an update of a property or an element".to_string(),
        }
    }
}

impl Lowerer<'_, '_> {
    /// The write of a name `node` is, by its syntax: an assignment whose
    /// target is a name, or a prefix `++` or `--` of one.
    pub(super) fn name_write(&self, node: Node) -> Option<NameWrite> {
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
            SyntaxKind::PrefixUnaryExpression => {
                let op = match node.operator(ast) {
                    SyntaxKind::PlusPlusToken => BinOp::Add,
                    SyntaxKind::MinusMinusToken => BinOp::Sub,
                    _ => return None,
                };
                (node.operand(ast), WriteKind::Step { op })
            }
            _ => return None,
        };
        (target_form(ast, target) == TargetForm::Name).then(|| NameWrite {
            node,
            target: skip_parentheses(ast, target),
            kind,
        })
    }

    /// The write `write` as a statement at `span`: the assignment of its
    /// value, or, for a logical one whose right operand TypeScript leaves
    /// out, the target's read.
    pub(super) fn lower_write_statement(&mut self, write: NameWrite, span: Span) -> Step<StmtId> {
        if self.sole_left_operand(write.node).is_some() {
            let (read, _) = self.lower_expression(write.target)?;
            return self.push_stmt(TypedStmtKind::Expr(read), span);
        }
        let (assigned, ident) = self.assignment_target(write.target)?;
        let (value, _) = self.lower_write_value(write)?;
        self.push_stmt(assigned.statement(ident, value), span)
    }

    /// The write `write` used as a value, at the current level: `Sequence
    /// { const #assigned_n = value; target = #assigned_n; } #assigned_n`,
    /// its statements a level below it and the value two.
    pub(super) fn lower_write_value_sequence(
        &mut self,
        write: NameWrite,
    ) -> Step<(TypedExprKind, Type)> {
        let node = write.node;
        let span = self.span(node)?;
        let (assigned, ident) = self.assignment_target(write.target)?;
        self.enter(node)?;
        let built = self.held_write(write, assigned, ident, span);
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
        write: NameWrite,
        assigned: Assigned,
        ident: Ident,
        span: Span,
    ) -> Step<(Vec<StmtId>, Temporary)> {
        let (value, ty) = self.lower_write_value(write)?;
        let name = self.temporary(ASSIGNED_TEMPORARY, span);
        let held = self.push_stmt(
            TypedStmtKind::Const {
                name: name.clone(),
                ty: ty.clone(),
                value,
                doc: None,
            },
            span,
        )?;
        let temporary = Temporary { name, ty };
        self.enter(write.node)?;
        let read = self.read_temporary(span, &temporary);
        self.leave();
        let written = self.push_stmt(assigned.statement(ident, read?), span)?;
        Ok((vec![held, written], temporary))
    }

    /// The value `write` writes, a level below the current one, with its
    /// type: the right operand of `=` (a placeholder where the checker
    /// rejected it as the target's value), or the operator's node on the
    /// target's read, of TypeScript's type of the write.
    fn lower_write_value(&mut self, write: NameWrite) -> Step<(ExprId, Type)> {
        let node = write.node;
        let op = match write.kind {
            WriteKind::Assign { value } => {
                return if self.is_rejected_value(node, value)? {
                    self.rejected_placeholder(value)
                } else {
                    self.lower_expression(value)
                };
            }
            WriteKind::Compound { op, .. } | WriteKind::Step { op } => op,
            WriteKind::Coalesce { .. } => BinOp::NullishCoalesce,
        };
        let ty = self.recorded_type(node)?;
        let span = self.span(node)?;
        self.enter(node)?;
        let kind = self.lower_operation(write, op, &ty);
        self.leave();
        let id = self.push_expr(kind?, span, ty.clone())?;
        Ok((id, ty))
    }

    /// The node of the operator `op` of `write` (not `=`), of the type
    /// `ty`, its operands a level below the current one.
    fn lower_operation(&mut self, write: NameWrite, op: BinOp, ty: &Type) -> Step<TypedExprKind> {
        let node = write.node;
        let target = write.target;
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
            } if *ty == Type::String => {
                let lhs = self.lower_plus_operand(target)?;
                let rhs = self.lower_plus_operand(value)?;
                Ok(TypedExprKind::Binary { op, lhs, rhs })
            }
            WriteKind::Compound { value, .. } => {
                let (lhs, target_ty) = self.lower_expression(target)?;
                let (rhs, value_ty) = self.lower_expression(value)?;
                let target_ty = self.read_type(target, target_ty)?;
                let value_ty = self.read_type(value, value_ty)?;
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
                if !numbers && !bigints && !strings {
                    let construct = format!(
                        "the operator `{}` on `{}` and `{}`",
                        token_to_string(node.operator_token(self.ast).kind(self.ast)),
                        self.recorded_text(target),
                        self.recorded_text(value)
                    );
                    return Err(self.refuse(node, &construct));
                }
                Ok(TypedExprKind::Binary { op, lhs, rhs })
            }
            WriteKind::Step { .. } => {
                let (lhs, _) = self.lower_expression(target)?;
                let rhs = self.step_one(node, ty)?;
                Ok(TypedExprKind::Binary { op, lhs, rhs })
            }
            // A defence: `=` writes its right operand.
            WriteKind::Assign { .. } => Err(self.refuse_kind(node)),
        }
    }

    /// The one `++x` or `--x` adds or takes, of the kind of its result
    /// `ty` (TypeScript's `number` or `bigint`), a level below the current
    /// one. A target that may hold either is decided by its value at run
    /// time: INT-034's (I-189).
    fn step_one(&mut self, node: Node, ty: &Type) -> Step<ExprId> {
        let (kind, one_ty) = if is_operand_of(ty, &Type::Number) {
            (
                TypedExprKind::Number(1.0),
                Type::NumberLiteral(LiteralF64(1.0)),
            )
        } else if is_operand_of(ty, &Type::BigInt) {
            (
                TypedExprKind::BigInt("1".to_string()),
                submilli_front_end::types::bigint_literal_type("1"),
            )
        } else {
            let construct = format!(
                "the operator `{}` on a value of type `{}`",
                token_to_string(node.operator(self.ast)),
                self.recorded_text(node.operand(self.ast))
            );
            return Err(self.refuse(node, &construct));
        };
        let span = self.span(node)?;
        self.enter(node)?;
        let one = self.push_expr(kind, span, one_ty);
        self.leave();
        one
    }

    /// `x++` or `x--` of a name: the contract's `PostfixUnary` of its
    /// binding (of its declared type), of TypeScript's type of the update,
    /// with the type of the read of the target there kept by the name's
    /// span (`postfix_operand_types`). An update of a property or an
    /// element is INT-034's.
    pub(super) fn lower_postfix_update(&mut self, node: Node) -> Step<(TypedExprKind, Type)> {
        let ast = self.ast;
        let op = match node.operator(ast) {
            SyntaxKind::PlusPlusToken => PostfixOp::Inc,
            SyntaxKind::MinusMinusToken => PostfixOp::Dec,
            // A defence: the parser makes no other postfix operator.
            _ => return Err(self.refuse_syntax_kind(node)),
        };
        let operand = node.operand(ast);
        match target_form(ast, operand) {
            TargetForm::Name => {}
            TargetForm::Member => {
                return Err(self.refuse_syntax(node, &MemberWrite::Update.phrase()));
            }
            TargetForm::Other => {
                return Err(self.refuse_syntax_kind(skip_parentheses(ast, operand)));
            }
        }
        let target = skip_parentheses(ast, operand);
        let (assigned, ident) = self.assignment_target(target)?;
        let ty = self.recorded_type(node)?;
        // A value that may be a number or a bigint is decided at run time:
        // INT-034's (I-189).
        if !is_operand_of(&ty, &Type::Number) && !is_operand_of(&ty, &Type::BigInt) {
            let construct = format!(
                "the operator `{}` on a value of type `{}`",
                token_to_string(node.operator(ast)),
                self.recorded_text(target)
            );
            return Err(self.refuse(node, &construct));
        }
        let operand_ty = self.recorded_type(target)?;
        self.keep_postfix_operand_type(ident.span, operand_ty);
        let target = match assigned {
            Assigned::Local(target_ty) => PostfixTarget::Local {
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
        Ok((TypedExprKind::PostfixUnary { op, target }, ty))
    }
}

impl Assigned {
    /// The statement that writes `value` to the binding named `ident`.
    pub(super) fn statement(self, ident: Ident, value: ExprId) -> TypedStmtKind {
        match self {
            Assigned::Local(target_ty) => TypedStmtKind::AssignLocal {
                ident,
                target_ty,
                value,
                boxed: false,
                narrowed_shadow_ty: None,
            },
            Assigned::Global(mangled, target_ty) => TypedStmtKind::AssignGlobal {
                ident,
                mangled,
                target_ty,
                value,
            },
        }
    }
}
