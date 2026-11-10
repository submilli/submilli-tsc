//! The validator of a produced typed AST (`docs/runtime-contract.md` §2.7:
//! the back end checks the tree's height but assumes the rest). Before the
//! lowering returns a tree, this checks what the back end's phases rely on
//! and the first lowering (D-154) could get wrong:
//!
//! - every id names a node of its arena, a node's children come before it
//!   in their arena, and no node has two parents, so a walk of the tree
//!   ends and visits each node once;
//! - each node is of a kind the lowering produces;
//! - a local is read or assigned only in its scope: a parameter of its
//!   function, or a `let` or `const` of an enclosing block declared before;
//! - a global or function reference names a global or function of the
//!   tree, and a call passes one argument per parameter;
//! - `break` and `continue` are inside a `while`, `return` inside a
//!   function, and a local declaration inside one.
//!
//! A tree that fails is an internal failure: a defect of the lowering,
//! reported once, with nothing published.

use std::collections::{BTreeMap, BTreeSet};

use submilli_tsc_contract::compiler_error::{CompilerFailure, CompilerStage};
use submilli_tsc_contract::typed_ast::{TypedExprKind, TypedStmtKind};
use submilli_tsc_contract::{ExprId, MangledName, StmtId, Type, TypedAst};

use super::script::MAX_TYPED_HEIGHT;

/// Checks the tree `typed_ast` (see the module documentation).
///
/// # Errors
///
/// An internal failure naming the first defect found.
pub(super) fn validate(typed_ast: &TypedAst) -> Result<(), CompilerFailure> {
    let globals: BTreeSet<&MangledName> = typed_ast
        .globals
        .iter()
        .map(|global| &global.mangled_name)
        .collect();
    let functions: BTreeMap<&MangledName, usize> = typed_ast
        .functions
        .iter()
        .map(|function| (&function.mangled_name, function.params.len()))
        .collect();
    if globals.len() != typed_ast.globals.len() || functions.len() != typed_ast.functions.len() {
        return Err(invalid("two globals or two functions share a mangled name"));
    }
    let mut validator = Validator {
        typed_ast,
        globals,
        functions,
        scopes: Vec::new(),
        in_scope: BTreeMap::new(),
        seen_exprs: vec![false; typed_ast.exprs_len()],
        seen_stmts: vec![false; typed_ast.stmts_len()],
        loops: 0,
        in_function: false,
        depth: 0,
    };
    for statement in &typed_ast.top_level_statements {
        validator.statement(*statement, None)?;
    }
    for function in &typed_ast.functions {
        validator.scopes.clear();
        validator.in_scope.clear();
        validator.scopes.push(Vec::new());
        for param in &function.params {
            validator.declare(&param.name.name)?;
        }
        validator.in_function = true;
        let body = typed_ast.try_stmt(function.body).map_err(arena)?;
        if !matches!(body.kind, TypedStmtKind::Block(_)) {
            return Err(invalid("a function's body is no block"));
        }
        validator.statement(function.body, None)?;
        validator.in_function = false;
    }
    Ok(())
}

struct Validator<'t> {
    typed_ast: &'t TypedAst,
    globals: BTreeSet<&'t MangledName>,
    functions: BTreeMap<&'t MangledName, usize>,
    /// The locals each enclosing block declared, innermost last.
    scopes: Vec<Vec<String>>,
    /// How many of the enclosing blocks declare each name.
    in_scope: BTreeMap<String, u32>,
    /// The nodes the walk reached.
    seen_exprs: Vec<bool>,
    seen_stmts: Vec<bool>,
    /// The `while` loops around the statement.
    loops: u32,
    in_function: bool,
    /// The recursion of the walk; the lowering bounds the tree's height.
    depth: u32,
}

impl Validator<'_> {
    fn enter(&mut self) -> Result<(), CompilerFailure> {
        // The lowering stops at `MAX_TYPED_HEIGHT` levels, one a node; twice
        // that is slack.
        if self.depth > MAX_TYPED_HEIGHT.saturating_mul(2) {
            return Err(invalid("the tree is taller than the lowering allows"));
        }
        self.depth = self.depth.saturating_add(1);
        Ok(())
    }

    /// The statement `id`, the child of a statement `parent` (`None` for a
    /// root).
    fn statement(&mut self, id: StmtId, parent: Option<StmtId>) -> Result<(), CompilerFailure> {
        if parent.is_some_and(|parent| id.0 >= parent.0) {
            return Err(invalid("a statement does not come before its parent"));
        }
        self.enter()?;
        let statement = self.typed_ast.try_stmt(id).map_err(arena)?;
        once(&mut self.seen_stmts, id.0)?;
        match &statement.kind {
            TypedStmtKind::Block(statements) => {
                self.scopes.push(Vec::new());
                for child in statements {
                    self.statement(*child, Some(id))?;
                }
                for name in self.scopes.pop().unwrap_or_default() {
                    if let Some(count) = self.in_scope.get_mut(&name) {
                        *count = count.saturating_sub(1);
                        if *count == 0 {
                            self.in_scope.remove(&name);
                        }
                    }
                }
            }
            TypedStmtKind::Let { name, value, .. } | TypedStmtKind::Const { name, value, .. } => {
                if !self.in_function {
                    return Err(invalid("a local declaration outside a function"));
                }
                self.expression(*value, None)?;
                self.declare(&name.name)?;
            }
            TypedStmtKind::Expr(value) => self.expression(*value, None)?,
            TypedStmtKind::If {
                condition,
                then_block,
                else_block,
            } => {
                self.expression(*condition, None)?;
                self.statement(*then_block, Some(id))?;
                if let Some(otherwise) = else_block {
                    self.statement(*otherwise, Some(id))?;
                }
            }
            TypedStmtKind::While { condition, body } => {
                self.expression(*condition, None)?;
                self.loops = self.loops.saturating_add(1);
                let body = self.statement(*body, Some(id));
                self.loops = self.loops.saturating_sub(1);
                body?;
            }
            TypedStmtKind::Break | TypedStmtKind::Continue => {
                if self.loops == 0 {
                    return Err(invalid("`break` or `continue` outside a loop"));
                }
            }
            TypedStmtKind::Return(value) => {
                if !self.in_function {
                    return Err(invalid("`return` outside a function"));
                }
                if let Some(value) = value {
                    self.expression(*value, None)?;
                }
            }
            TypedStmtKind::AssignLocal { ident, value, .. } => {
                self.local(&ident.name)?;
                self.expression(*value, None)?;
            }
            TypedStmtKind::AssignGlobal { mangled, value, .. } => {
                self.global(mangled)?;
                self.expression(*value, None)?;
            }
            _ => {
                return Err(invalid(
                    "a statement of a kind the lowering does not produce",
                ));
            }
        }
        self.depth = self.depth.saturating_sub(1);
        Ok(())
    }

    /// The expression `id`, the child of an expression `parent` (`None` for
    /// one a statement holds).
    fn expression(&mut self, id: ExprId, parent: Option<ExprId>) -> Result<(), CompilerFailure> {
        if parent.is_some_and(|parent| id.0 >= parent.0) {
            return Err(invalid("an expression does not come before its parent"));
        }
        self.enter()?;
        let expression = self.typed_ast.try_expr(id).map_err(arena)?;
        once(&mut self.seen_exprs, id.0)?;
        match &expression.kind {
            TypedExprKind::Number(_) | TypedExprKind::String(_) | TypedExprKind::Boolean(_) => {}
            TypedExprKind::LocalRef { ident, .. } => self.local(&ident.name)?,
            TypedExprKind::GlobalRef { mangled, .. } => self.global(mangled)?,
            TypedExprKind::FunctionRef { mangled, .. } => {
                self.function(mangled)?;
            }
            TypedExprKind::Unary { operand, .. } => self.expression(*operand, Some(id))?,
            TypedExprKind::Binary { lhs, rhs, .. } => {
                self.expression(*lhs, Some(id))?;
                self.expression(*rhs, Some(id))?;
            }
            TypedExprKind::Call { mangled, args, .. } => {
                if self.function(mangled)? != args.len() {
                    return Err(invalid("a call's arguments do not match its parameters"));
                }
                for arg in args {
                    self.expression(*arg, Some(id))?;
                }
            }
            TypedExprKind::CallClosure { callee, args } => {
                self.expression(*callee, Some(id))?;
                let callee = self.typed_ast.try_expr(*callee).map_err(arena)?;
                let Type::Function { params, .. } = &callee.ty else {
                    return Err(invalid("a closure call's callee is no function"));
                };
                if params.len() != args.len() {
                    return Err(invalid("a call's arguments do not match its parameters"));
                }
                for arg in args {
                    self.expression(*arg, Some(id))?;
                }
            }
            _ => {
                return Err(invalid(
                    "an expression of a kind the lowering does not produce",
                ));
            }
        }
        self.depth = self.depth.saturating_sub(1);
        Ok(())
    }

    /// Declares the local `name` in the innermost block.
    fn declare(&mut self, name: &str) -> Result<(), CompilerFailure> {
        let Some(scope) = self.scopes.last_mut() else {
            return Err(invalid("a local declaration outside a block"));
        };
        scope.push(name.to_string());
        let count = self.in_scope.entry(name.to_string()).or_insert(0);
        *count = count.saturating_add(1);
        Ok(())
    }

    fn local(&self, name: &str) -> Result<(), CompilerFailure> {
        if self.in_scope.contains_key(name) {
            Ok(())
        } else {
            Err(invalid("a local is used outside its scope"))
        }
    }

    fn global(&self, mangled: &MangledName) -> Result<(), CompilerFailure> {
        if self.globals.contains(mangled) {
            Ok(())
        } else {
            Err(invalid("a global reference names no global of the tree"))
        }
    }

    /// The parameter count of the function `mangled` names.
    fn function(&self, mangled: &MangledName) -> Result<usize, CompilerFailure> {
        self.functions
            .get(mangled)
            .copied()
            .ok_or_else(|| invalid("a function reference names no function of the tree"))
    }
}

/// Marks the node `index` of a walk reached, which must be the first time.
fn once(seen: &mut [bool], index: u32) -> Result<(), CompilerFailure> {
    let slot = usize::try_from(index)
        .ok()
        .and_then(|index| seen.get_mut(index))
        .ok_or_else(|| invalid("a node is outside its arena"))?;
    if *slot {
        return Err(invalid("a node has two parents"));
    }
    *slot = true;
    Ok(())
}

fn invalid(defect: &str) -> CompilerFailure {
    CompilerFailure::Internal {
        stage: CompilerStage::Infer,
        span: None,
        message: format!("lowering: the typed AST is invalid: {defect}"),
    }
}

fn arena(error: submilli_tsc_contract::arena::ArenaError) -> CompilerFailure {
    error.into_compiler_failure(CompilerStage::Infer)
}
