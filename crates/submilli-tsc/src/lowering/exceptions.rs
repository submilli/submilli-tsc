//! `throw` and `try` (INT-056, D-359, D-370): the contract's `Throw` and
//! `Try`, which mean JavaScript's statements.
//!
//! - **`throw v`** is `Throw { value }` of the value lowered as any
//!   expression is, of whatever type TypeScript takes there (any type:
//!   `checkThrowStatement` checks the expression and nothing of its
//!   type). Row `throw-error-only` (O-19, STC0043, PRF-012) rejects a
//!   value that is no `Error` in `submilli` mode, so such a tree is of a
//!   program with errors, and means what JavaScript's does (D-190).
//! - **`try`** is `Try { body, catches, finally }`: its block, its catch
//!   clauses in their order and its `finally`. TypeScript has one catch
//!   clause at most; `submilli` mode's grammar takes several (row
//!   `typed-multi-catch`, the operator's O-96, PRF-012), each annotated
//!   with an `Error` class but the last, which may catch every error. The
//!   back end tries them in their order on the caught error: a clause of a
//!   class other than the global `Error` binds the errors of that class
//!   (and of its subclasses) only, by the class's nominal identity, and a
//!   clause of `Error`, `unknown` or `any`, or of no variable, binds every
//!   error; an error no clause binds is thrown again, after the `finally`
//!   (upstream's `emit_catch_dispatch`), as the checker's flow of a `try`
//!   has it (the binder's `bindTryStatement`). A clause binds its
//!   variable, of the type the checker gives it (the annotation's class,
//!   `unknown` or `any`; with no annotation, `Error` in `submilli` mode,
//!   row `catch-binding-error`, O-19), in a scope around its block. A
//!   clause with no variable (`catch { … }`) binds a temporary
//!   `#catch_<n>`, of `unknown`, which no source names (upstream's parser
//!   binds `#catch` so). A destructuring pattern as the variable binds a
//!   temporary (`#catch_<n>`) of the checker's type of the variable, which
//!   the statements of the pattern take apart before the block
//!   (`patterns`, INT-057).
//!
//! The jumps out of them (`return`, `break`, `continue`, a `throw`, through
//! a `finally` or not) are the statements' own: the back end runs the
//! `finally` on every way out, as JavaScript does; one that leaves through
//! it with a flag set (`labels`, INT-058) finds the flag held while the
//! `finally` runs. Each read's narrowing
//! after a `try`, and in its clauses, is the checker's (`narrowing`).

use submilli_front_end::typed_ast::TypedStmtKind;
use submilli_front_end::{ExprId, Ident, StmtId, Type, TypedCatchClause};

use super::script::{Lowerer, Step, Stop, present};
use super::statements::sibling;
use crate::prelude::{Node, ObjectFlags, SyntaxKind};

/// The role of the temporary a catch clause with no variable binds,
/// `#catch_<n>`.
pub(super) const CATCH_TEMPORARY: &str = "catch";

/// The catch clauses of the `try` statement `statement`, in their order:
/// none, its one, or the several of `submilli` mode's grammar (row
/// `typed-multi-catch`).
pub(super) fn catch_clauses(ast: &crate::ast::Ast, statement: Node) -> Vec<Node> {
    present(statement.catch_clause(ast))
        .into_iter()
        .chain(statement.later_catch_clauses(ast).nodes(ast))
        .collect()
}

impl Lowerer<'_, '_> {
    /// `throw v` (the module's comment).
    pub(super) fn lower_throw(&mut self, statement: Node) -> Step<StmtId> {
        let ast = self.ast;
        // A defence: the parser gives every `throw` an expression (a
        // missing one where none is written, TS1109), and a syntax error
        // stops before the lowering.
        let Some(expression) = present(statement.expression(ast)) else {
            return Err(self.refuse_kind(statement));
        };
        let (value, reached) = self.reach(|lowerer| lowerer.lower_expression(expression))?;
        let value = self.thrown(expression, value, reached)?;
        let span = self.span(statement)?;
        self.push_stmt(TypedStmtKind::Throw { value }, span)
    }

    /// The value `value` of the thrown `expression`, `reached` levels deep, as the back end
    /// throws it: one that may be an element of an empty array (`held_elements`) is tested to
    /// be an `Error`, as the rule of row `throw-error-only` goes by TypeScript's type of it.
    fn thrown(
        &mut self,
        expression: Node,
        (value, ty): (ExprId, Type),
        reached: u32,
    ) -> Step<ExprId> {
        if self.checker.elements_held_at(expression).types.is_empty() {
            return Ok(value);
        }
        self.checker.begin_query();
        let error = self.checker.get_global_type("Error", 0, false);
        let is_class = self
            .checker
            .ty(error)
            .object_flags
            .intersects(ObjectFlags::CLASS);
        if !is_class {
            return Ok(value);
        }
        // (The cast of a value to the type that it has already tests nothing.)
        self.sink(expression, reached, 3)?;
        let value = if ty == Type::Never {
            value
        } else {
            self.value_of_any_type(expression, value)?
        };
        let error = self.lower_type_at(error, expression)?;
        self.tested_as_type(expression, (value, Type::Never), error)
    }

    /// `try` (the module's comment): its block, its catch clauses and its
    /// `finally`, each lowered whatever another gives, so a refusal in one
    /// hides none in another. (A `try` with neither is the parser's error,
    /// TS1472, whose program publishes no tree.)
    pub(super) fn lower_try(&mut self, statement: Node) -> Step<StmtId> {
        let ast = self.ast;
        let body = sibling(self.lower_body(statement.try_block(ast)))?;
        let mut catches = Some(Vec::new());
        for clause in catch_clauses(ast, statement) {
            let lowered = sibling(self.lower_catch(clause))?;
            catches = catches.zip(lowered).map(|(mut catches, lowered)| {
                catches.push(lowered);
                catches
            });
        }
        let finally = match present(statement.finally_block(ast)) {
            // (Holding the flags of the jumps that leave through it,
            // `labels`.)
            Some(block) => sibling(self.lower_finally(statement, block))?.map(Some),
            None => Some(None),
        };
        let (Some(body), Some(catches), Some(finally)) = (body, catches, finally) else {
            return Err(Stop::Refused);
        };
        let span = self.span(statement)?;
        self.push_stmt(
            TypedStmtKind::Try {
                body,
                catches,
                finally,
            },
            span,
        )
    }

    /// The catch clause `clause`: its variable, bound in a scope around
    /// its block, and the block, a level below the `try` as its own block
    /// is.
    fn lower_catch(&mut self, clause: Node) -> Step<TypedCatchClause> {
        let span = self.span(clause)?;
        self.enter_scope();
        let lowered = self.lower_catch_in_scope(clause);
        self.leave_scope();
        let (binding, ty, body) = lowered?;
        Ok(TypedCatchClause {
            binding,
            ty,
            body,
            boxed: false,
            span,
        })
    }

    /// [`Self::lower_catch`] in the clause's scope: its variable's name and
    /// type, and its block.
    fn lower_catch_in_scope(&mut self, clause: Node) -> Step<(Ident, Type, StmtId)> {
        let ast = self.ast;
        let variable = present(clause.variable_declaration(ast));
        if let Some(declaration) = variable
            && super::patterns::is_pattern(ast, declaration.name(ast))
        {
            return self.lower_catch_pattern(clause, declaration);
        }
        let bound = match variable {
            // A variable refused (a pattern, a type the lowering lacks) is
            // refused with its names: a read of one is its error's.
            Some(declaration) => {
                let bound = sibling(self.bind_catch_variable(declaration))?;
                if bound.is_none() {
                    self.refuse_declarations(declaration);
                }
                bound
            }
            // At the clause's span (upstream's parser's is the `catch`
            // keyword's).
            None => {
                let span = self.span(clause)?;
                Some((self.temporary(CATCH_TEMPORARY, span), Type::Unknown))
            }
        };
        let body = sibling(self.lower_body(clause.block(ast)))?;
        let (Some((binding, ty)), Some(body)) = (bound, body) else {
            return Err(Stop::Refused);
        };
        Ok((binding, ty, body))
    }

    /// The catch clause `clause` whose variable `declaration` is a
    /// pattern: a temporary (`#catch_<n>`) of the checker's type of the
    /// variable, and a block of the pattern's statements, which take the
    /// caught value apart and bind its names in the clause's scope, then
    /// the clause's block, a level below it.
    fn lower_catch_pattern(
        &mut self,
        clause: Node,
        declaration: Node,
    ) -> Step<(Ident, Type, StmtId)> {
        let ast = self.ast;
        let pattern = declaration.name(ast);
        let block = clause.block(ast);
        self.checker.begin_query();
        let checked = self
            .checker
            .get_type_for_binding_element_parent(declaration, crate::prelude::CheckMode::NORMAL);
        let annotation = present(declaration.type_(ast));
        let ty = if checked.is_nil() {
            Err(self.refuse_kind(declaration))
        } else {
            self.lower_annotated_type_at(checked, declaration, annotation)
        };
        let ty = sibling(ty)?;
        let span = self.span(pattern)?;
        let name = self.temporary(CATCH_TEMPORARY, span);
        let span = self.span(block)?;
        let lowered = self.below(block, 1, |lowerer| {
            let mut statements = Vec::new();
            let destructured = match &ty {
                Some(ty) => {
                    let held = super::patterns::Held {
                        name: name.clone(),
                        slot: ty.clone(),
                        ty: ty.clone(),
                        checked,
                        global: None,
                        scope: lowerer.current_scope(),
                    };
                    let mut into = super::patterns::Declared::Locals {
                        kind: submilli_front_end::typed_ast::GlobalKind::Let,
                        statements: &mut statements,
                    };
                    // The pattern's statements are the block's, a level
                    // below it.
                    sibling(lowerer.below(declaration, 1, |lowerer| {
                        lowerer.destructure(pattern, &held, &mut into)
                    }))?
                }
                None => None,
            };
            // A read of a name the pattern declares is its error.
            if destructured.is_none() {
                lowerer.refuse_declarations(declaration);
            }
            let body = sibling(lowerer.lower_body(block))?;
            let (Some(()), Some(body)) = (destructured, body) else {
                return Err(Stop::Refused);
            };
            statements.push(body);
            lowerer.push_stmt(TypedStmtKind::Block(statements), span)
        });
        let (Some(ty), body) = (ty, lowered?) else {
            return Err(Stop::Refused);
        };
        Ok((name, ty, body))
    }

    /// The catch clause's variable `declaration`: a name, of the type the
    /// checker gives it, bound as a local of the clause from here on.
    fn bind_catch_variable(&mut self, declaration: Node) -> Step<(Ident, Type)> {
        let ast = self.ast;
        let name = declaration.name(ast);
        // A defence: a pattern is `lower_catch_pattern`'s.
        if name.kind(ast) != SyntaxKind::Identifier {
            return Err(self.refuse_syntax_kind(declaration));
        }
        let symbol = self.checker.get_symbol_of_declaration(declaration);
        let declared = self.checker.get_type_of_symbol(symbol);
        let annotation = present(declaration.type_(ast));
        let ty = self.lower_annotated_type_at(declared, declaration, annotation)?;
        self.bind_local(symbol, ty.clone());
        Ok((self.ident(name)?, ty))
    }
}
