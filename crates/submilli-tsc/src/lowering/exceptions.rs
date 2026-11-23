//! `throw` and `try` (INT-056, D-359, D-370): the contract's `Throw` and
//! `Try`, which mean JavaScript's statements.
//!
//! - **`throw v`** is `Throw { value }` of the value lowered as any
//!   expression is, of whatever type TypeScript takes there (any type:
//!   `checkThrowStatement` checks the expression and nothing of its
//!   type). Row `throw-error-only` (O-19, PRF-003) will reject a value
//!   that is no `Error` in `submilli` mode; until then such a tree means
//!   what JavaScript's does (D-190).
//! - **`try`** is `Try { body, catches, finally }`: its block, at most one
//!   catch clause (TypeScript has one; the contract's several typed
//!   clauses are row `typed-multi-catch`'s, PRF-009) and its `finally`.
//!   The catch clause binds its variable, of the type the checker gives
//!   it (`unknown`, or `any`, as `useUnknownInCatchVariables` decides; an
//!   annotation of either), in a scope around its block. A clause with no
//!   variable (`catch { … }`) binds a temporary `#catch_<n>`, of
//!   `unknown`, which no source names (upstream's parser binds `#catch`
//!   so). A destructuring pattern as the variable is INT-057's.
//!
//! The jumps out of them (`return`, `break`, `continue`, a `throw`, through
//! a `finally` or not) are the statements' own: the back end runs the
//! `finally` on every way out, as JavaScript does. Each read's narrowing
//! after a `try`, and in its clauses, is the checker's (`narrowing`).

use submilli_front_end::typed_ast::TypedStmtKind;
use submilli_front_end::{Ident, StmtId, Type, TypedCatchClause};

use super::script::{Lowerer, Step, Stop, present};
use super::statements::sibling;
use crate::prelude::{Node, SyntaxKind};

/// The role of the temporary a catch clause with no variable binds,
/// `#catch_<n>`.
pub(super) const CATCH_TEMPORARY: &str = "catch";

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
        let (value, _) = self.lower_expression(expression)?;
        let span = self.span(statement)?;
        self.push_stmt(TypedStmtKind::Throw { value }, span)
    }

    /// `try` (the module's comment): its block, its catch clause and its
    /// `finally`, each lowered whatever another gives, so a refusal in one
    /// hides none in another. (A `try` with neither is the parser's error,
    /// TS1472, whose program publishes no tree.)
    pub(super) fn lower_try(&mut self, statement: Node) -> Step<StmtId> {
        let ast = self.ast;
        let body = sibling(self.lower_body(statement.try_block(ast)))?;
        let catches = match present(statement.catch_clause(ast)) {
            Some(clause) => sibling(self.lower_catch(clause))?.map(|clause| vec![clause]),
            None => Some(Vec::new()),
        };
        let finally = match present(statement.finally_block(ast)) {
            Some(block) => sibling(self.lower_body(block))?.map(Some),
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

    /// The catch clause's variable `declaration`: a name, of the type the
    /// checker gives it, bound as a local of the clause from here on. A
    /// pattern is refused (destructuring, INT-057).
    fn bind_catch_variable(&mut self, declaration: Node) -> Step<(Ident, Type)> {
        let ast = self.ast;
        let name = declaration.name(ast);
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
