//! The statements of the subset (D-154): blocks, function-local `let` and
//! `const`, expression statements and assignments, `if`, `while`,
//! `break`, `continue` and `return`. A statement's span is its node's, from
//! its first token to its end.

use submilli_tsc_contract::typed_ast::{GlobalKind, TypedStmtKind};
use submilli_tsc_contract::{BinOp, ExprId, StmtId};

use super::expressions::{Assigned, is_first_subset};
use super::script::{Lowerer, Step, Stop, binding_kind};
use crate::prelude::{Node, SyntaxKind};

impl Lowerer<'_, '_> {
    /// The statement `statement`: one, or one per declarator of a `let` or
    /// `const` (the contract's `Let` and `Const` declare one name each).
    pub(super) fn lower_statement(&mut self, statement: Node) -> Step<Vec<StmtId>> {
        self.enter(statement)?;
        let lowered = self.lower_statement_kind(statement);
        self.leave();
        lowered
    }

    fn lower_statement_kind(&mut self, statement: Node) -> Step<Vec<StmtId>> {
        let ast = self.ast;
        let one = |id| Ok(vec![id]);
        match statement.kind(ast) {
            SyntaxKind::Block => one(self.lower_block(statement)?),
            SyntaxKind::VariableStatement if self.in_function => {
                self.lower_locals(statement)
            }
            SyntaxKind::ExpressionStatement => one(self.lower_expression_statement(statement)?),
            // A type declared in a block runs nothing: it is lifted to the
            // script's types (`declarations`).
            SyntaxKind::InterfaceDeclaration
            | SyntaxKind::TypeAliasDeclaration
            | SyntaxKind::EnumDeclaration => {
                self.lower_type_declaration(statement)?;
                Ok(Vec::new())
            }
            SyntaxKind::IfStatement => one(self.lower_if(statement)?),
            SyntaxKind::WhileStatement => {
                // Both lowered: a refusal in one hides none in the other.
                let condition = sibling(self.lower_condition(statement.expression(ast)))?;
                let body = sibling(self.lower_body(statement.statement(ast)))?;
                let (Some(condition), Some(body)) = (condition, body) else {
                    return Err(Stop::Refused);
                };
                let span = self.span(statement)?;
                one(self.push_stmt(TypedStmtKind::While { condition, body }, span)?)
            }
            // A defence: a top-level `return` is the pin's error (TS1108).
            SyntaxKind::ReturnStatement if self.in_function => {
                let expression = statement.expression(ast);
                let value = if expression.is_nil() {
                    None
                } else {
                    Some(self.lower_expression(expression)?.0)
                };
                let span = self.span(statement)?;
                one(self.push_stmt(TypedStmtKind::Return(value), span)?)
            }
            SyntaxKind::BreakStatement | SyntaxKind::ContinueStatement
                // A defence: a label's statement is refused first.
                if statement.label(ast).is_nil() =>
            {
                let kind = if statement.kind(ast) == SyntaxKind::BreakStatement {
                    TypedStmtKind::Break
                } else {
                    TypedStmtKind::Continue
                };
                let span = self.span(statement)?;
                one(self.push_stmt(kind, span)?)
            }
            _ => Err(self.refuse_kind(statement)),
        }
    }

    /// A block: its statements in order. A statement the subset cannot
    /// express is reported, and the block's other statements are still
    /// lowered, so each is reported.
    pub(super) fn lower_block(&mut self, block: Node) -> Step<StmtId> {
        let ast = self.ast;
        let mut statements = Vec::new();
        let mut refused = false;
        for statement in block.statements(ast).iter() {
            match self.lower_statement(statement) {
                Ok(lowered) => statements.extend(lowered),
                Err(Stop::Refused) => {
                    self.refuse_declarations(statement);
                    refused = true;
                }
                Err(failure) => return Err(failure),
            }
        }
        if refused {
            return Err(Stop::Refused);
        }
        let span = self.span(block)?;
        self.push_stmt(TypedStmtKind::Block(statements), span)
    }

    /// The body of an `if` branch or a `while`, which the contract has as
    /// a block: a statement that is none is wrapped in a block of its span.
    fn lower_body(&mut self, body: Node) -> Step<StmtId> {
        self.enter(body)?;
        let lowered = if body.kind(self.ast) == SyntaxKind::Block {
            self.lower_block(body)
        } else {
            self.lower_statement(body).and_then(|statements| {
                let span = self.span(body)?;
                self.push_stmt(TypedStmtKind::Block(statements), span)
            })
        };
        self.leave();
        lowered
    }

    /// `if`: its `else` a block, or the `if` of an `else if`. The
    /// condition and the branches are each lowered, so a construct refused
    /// in one hides none in another.
    fn lower_if(&mut self, statement: Node) -> Step<StmtId> {
        let ast = self.ast;
        let condition = sibling(self.lower_condition(statement.expression(ast)))?;
        let then_block = sibling(self.lower_body(statement.then_statement(ast)))?;
        let otherwise = statement.else_statement(ast);
        let else_block = if otherwise.is_nil() {
            Some(None)
        } else if otherwise.kind(ast) == SyntaxKind::IfStatement {
            self.enter(otherwise)?;
            let lowered = self.lower_if(otherwise);
            self.leave();
            sibling(lowered)?.map(Some)
        } else {
            sibling(self.lower_body(otherwise))?.map(Some)
        };
        let (Some(condition), Some(then_block), Some(else_block)) =
            (condition, then_block, else_block)
        else {
            return Err(Stop::Refused);
        };
        let span = self.span(statement)?;
        self.push_stmt(
            TypedStmtKind::If {
                condition,
                then_block,
                else_block,
            },
            span,
        )
    }

    /// The condition of an `if` or a `while`: a value of the first
    /// lowering's types. The truth of a value of the global scope's types
    /// or of a type parameter (`unknown`, an interface) is INT-006's. The
    /// condition's type is the one TypeScript reads it as
    /// ([`Self::read_type`]).
    fn lower_condition(&mut self, condition: Node) -> Step<ExprId> {
        let (id, ty) = self.lower_expression(condition)?;
        let ty = self.read_type(condition, ty)?;
        if !is_first_subset(&ty) {
            let construct = format!("a condition of type `{}`", self.recorded_text(condition));
            return Err(self.refuse(condition, &construct));
        }
        Ok(id)
    }

    /// A function-local `let` or `const` statement: one `Let` or `Const`
    /// per declarator, each a local from here on.
    fn lower_locals(&mut self, statement: Node) -> Step<Vec<StmtId>> {
        let ast = self.ast;
        let list = statement.declaration_list(ast);
        let kind = binding_kind(ast, list).ok_or_else(|| self.refuse_kind(statement))?;
        // The contract carries a local's documentation comment as its `doc`.
        self.refuse_documented(statement)?;
        let declarations = list.declarations(ast).nodes(ast);
        let mut lowered = Vec::with_capacity(declarations.len());
        for declaration in declarations.iter() {
            let (name, symbol, ty, value) = self.lower_declarator(declaration)?;
            let span = self.span(declaration)?;
            let local = match kind {
                GlobalKind::Let => TypedStmtKind::Let {
                    name,
                    ty: ty.clone(),
                    value,
                    boxed: false,
                    doc: None,
                },
                GlobalKind::Const => TypedStmtKind::Const {
                    name,
                    ty: ty.clone(),
                    value,
                    doc: None,
                },
            };
            lowered.push(self.push_stmt(local, span)?);
            self.bind_local(symbol, ty);
        }
        Ok(lowered)
    }

    /// An expression statement: an assignment to a local or global
    /// (`AssignLocal`, `AssignGlobal`), `=` or `%=` (D-172; the other
    /// compound operators are INT-006's), or an expression evaluated for
    /// its effect (`Expr`).
    fn lower_expression_statement(&mut self, statement: Node) -> Step<StmtId> {
        let ast = self.ast;
        let expression = statement.expression(ast);
        let span = self.span(statement)?;
        let operator = (expression.kind(ast) == SyntaxKind::BinaryExpression)
            .then(|| expression.operator_token(ast).kind(ast));
        let (assigned, ident, value) = match operator {
            Some(SyntaxKind::EqualsToken) => {
                let (assigned, ident) = self.assignment_target(expression.left(ast))?;
                let (value, _) = self.lower_expression(expression.right(ast))?;
                (assigned, ident, value)
            }
            Some(SyntaxKind::PercentEqualsToken) => {
                self.lower_compound_assignment(expression, BinOp::Rem)?
            }
            _ => {
                let (value, _) = self.lower_expression(expression)?;
                return self.push_stmt(TypedStmtKind::Expr(value), span);
            }
        };
        let kind = match assigned {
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
        };
        self.push_stmt(kind, span)
    }
}

/// A step whose siblings are lowered whatever it gives: its value, `None`
/// when it was refused (its error recorded), or the failure that stops the
/// whole lowering.
fn sibling<T>(step: Step<T>) -> Result<Option<T>, Stop> {
    match step {
        Ok(value) => Ok(Some(value)),
        Err(Stop::Refused) => Ok(None),
        Err(failure) => Err(failure),
    }
}
