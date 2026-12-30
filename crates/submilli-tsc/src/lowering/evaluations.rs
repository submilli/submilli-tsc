//! The evaluation of the modules a package's load does not evaluate
//! (INT-151, I-874): those its root module's evaluated imports do not reach
//! (`module_set`, `Module::evaluated`).
//!
//! JavaScript runs none of them when the package is loaded, and a program
//! can import only the root, so a public build keeps their top-level
//! statements in a block that never runs (D-716 (2)). A test of the package
//! imports any module, and evaluates it by that. The build for its tests
//! (`PackageSurface::WithTestModules`) therefore gives each of them that has
//! something to run a function of no parameters, `<evaluate>` of the module
//! (a segment no identifier spells), which does what the evaluation of a
//! module does: nothing the second time (the global `<evaluated>` of the
//! module), else the evaluation of each module it imports, in the order of
//! its imports, then its own statements. (Those the load evaluates have
//! been.) The function is the value of a module-level `let`, assigned by the
//! last of the load's statements, so the engine's rules still find the
//! module's statements at the package's top level, where a function of the
//! tree would be one the author wrote. The `let` is a value of the module's
//! surface (`internal_modules`), under a key no export of the module has,
//! which the back end exports and imports as any other the surface holds
//! (`test_exports`, `test_codegen_owner`; D-1128).
//!
//! The test takes the function out of the surface before its global scope is
//! rendered (`compile`'s `test_module`: a program names no such export), and
//! calls it where the program is evaluated: before every statement of its
//! own, in the order of its imports and re-exports, those TypeScript's emit
//! drops left out (`module_set`'s `evaluates_its_module`).

use std::collections::BTreeSet;

use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::typed_ast::{
    ClosureBody, GlobalKind, InternalModuleExports, TypedExprKind, TypedGlobal, TypedStmtKind,
};
use submilli_front_end::{
    ExprId, GenericParameters, Ident, MangledName, ModulePath, Span, StmtId, Type, ValueKind,
    ValueSymbol, mangle,
};

use super::script::{Lowerer, Step};
use crate::prelude::Node;

/// The segment of a module's evaluation function.
const EVALUATE: &str = "<evaluate>";

/// The segment of the global of whether a module's evaluation has begun.
const EVALUATED: &str = "<evaluated>";

/// The mangled name of the function that evaluates the module `module` of
/// `package`.
fn evaluation_symbol(package: &str, module: &ModulePath) -> MangledName {
    mangle::package_module_symbol(package, module.as_str(), EVALUATE)
}

/// The type of an evaluation function, `() => void`.
fn evaluation_type() -> Type {
    Type::Function {
        generics: GenericParameters::default(),
        params: Vec::new(),
        optional: 0,
        ret: Box::new(Type::Void),
        predicate: None,
        has_rest: false,
    }
}

/// A global of a module's evaluation.
struct Global {
    name: Ident,
    mangled: MangledName,
    ty: Type,
}

/// Takes the function that evaluates the module `module` of `package` out
/// of `exports`, the module's surface: its mangled name, or `None` where the
/// package's load evaluates the module, or nothing of it runs.
pub(crate) fn take_evaluation(
    package: &str,
    module: &ModulePath,
    exports: &mut InternalModuleExports,
) -> Option<MangledName> {
    let symbol = evaluation_symbol(package, module);
    let key = exports
        .values
        .iter()
        .find(|(_, value)| value.mangled_name == symbol)
        .map(|(key, _)| key.clone())?;
    exports.values.remove(&key);
    Some(symbol)
}

/// Adds `evaluation` to `exports`, its module's surface, under a key no
/// export of the module has.
pub(super) fn add_evaluation(evaluation: ValueSymbol, exports: &mut InternalModuleExports) {
    let mut key = EVALUATE.to_string();
    // (An export's name is any text: `export { f as "<evaluate>" }`. Each
    // turn passes one of them that is a character longer.)
    while exports.values.contains_key(&key) {
        key.push('>');
    }
    exports.values.insert(key, evaluation);
}

/// Where the top-level statements of a module the package's load does not
/// evaluate begin in the tree's.
#[derive(Clone, Copy)]
pub(super) struct Unevaluated {
    /// The module's source file.
    pub(super) root: Node,
    /// Its first top-level statement that is no function.
    pub(super) first: Node,
    /// The index of the first statement it lowers to.
    pub(super) from: usize,
}

/// The evaluations a test's imports run.
#[derive(Default)]
pub(super) struct ImportEvaluations {
    /// Each function to call, with the place of the import it is of, in the
    /// order of the imports.
    calls: Vec<(MangledName, Span)>,
    noted: BTreeSet<MangledName>,
}

impl Lowerer<'_, '_> {
    /// The top-level statements of the modules the package's load does not
    /// evaluate, `modules`, which are the last of the tree's, taken out of
    /// them (see the module documentation): in the block that never runs,
    /// or in the functions of the build for the package's tests. A class
    /// declared among them is declared after the load.
    pub(super) fn leave_out_unevaluated(&mut self, modules: &[Unevaluated]) -> Step<()> {
        let Some(first) = modules.first() else {
            return Ok(());
        };
        let statements = std::mem::take(&mut self.typed_ast.top_level_statements);
        let part = |from: usize, to: usize| -> Result<Vec<StmtId>, CompilerFailure> {
            statements
                .get(from..to)
                .map(<[StmtId]>::to_vec)
                .ok_or_else(|| internal("a module's statements are not in the tree's order"))
        };
        self.typed_ast.top_level_statements = part(0, first.from)?;
        if self.modules.is_test_build() {
            let ends = modules
                .iter()
                .skip(1)
                .map(|next| next.from)
                .chain([statements.len()]);
            let bodies = modules
                .iter()
                .zip(ends)
                .map(|(module, end)| Ok((*module, part(module.from, end)?)))
                .collect::<Result<Vec<_>, CompilerFailure>>()?;
            self.define_evaluations(bodies)?;
        } else {
            let rest = part(first.from, statements.len())?;
            if rest.is_empty() {
                return Ok(());
            }
            let span = self.span(first.first)?;
            let condition = self.push_expr(TypedExprKind::Boolean(false), span, Type::Boolean)?;
            let never = self.push_if(condition, rest, span)?;
            self.typed_ast.top_level_statements.push(never);
        }
        let after = self.typed_ast.top_level_statements.len();
        for point in self.typed_ast.class_declaration_points.values_mut() {
            *point = (*point).min(after);
        }
        Ok(())
    }

    /// The evaluation function of each of `modules` that has statements to
    /// run (its own, or a module's it imports), with the global of whether
    /// it has begun, `false` once the package is loaded. The modules are in
    /// their evaluation order, so one is after those it imports (a circle of
    /// imports is an error, row `import-cycles`).
    fn define_evaluations(&mut self, modules: Vec<(Unevaluated, Vec<StmtId>)>) -> Step<()> {
        for (module, statements) in modules {
            let (path, imports) = self
                .modules
                .of_root(module.root)
                .and_then(|own| {
                    let (path, _) = own.path.as_ref()?;
                    Some((path.clone(), self.modules.unevaluated_imports(own)))
                })
                .ok_or_else(|| internal("an unevaluated module is none of the package's"))?;
            // (One of nothing that runs has no function.)
            let imported: Vec<MangledName> = imports
                .into_iter()
                .filter_map(|root| self.evaluations.get(&root))
                .map(|evaluation| evaluation.mangled_name.clone())
                .collect();
            if statements.is_empty() && imported.is_empty() {
                continue;
            }
            let span = self.span(module.first)?;
            let begun = self.declare_evaluation_global(&path, EVALUATED, Type::Boolean, span);
            self.typed_ast
                .rebindable_globals
                .insert(begun.mangled.clone(), begun.name.name.clone());
            let unset = self.assign_begun(&begun, false)?;
            self.typed_ast.top_level_statements.push(unset);

            let read = self.push_global(&begun)?;
            let done = self.push_stmt(TypedStmtKind::Return(None), span)?;
            let mut body = vec![
                self.push_if(read, vec![done], span)?,
                self.assign_begun(&begun, true)?,
            ];
            for evaluation in imported {
                body.push(self.call_held_evaluation(evaluation, span)?);
            }
            body.extend(statements);
            let body = self.push_stmt(TypedStmtKind::Block(body), span)?;
            let evaluation =
                self.declare_evaluation_global(&path, EVALUATE, evaluation_type(), span);
            let closure = self.push_expr(
                TypedExprKind::Closure {
                    generics: GenericParameters::default(),
                    runtime_generics: Vec::new(),
                    params: Vec::new(),
                    return_type: Type::Void,
                    body: ClosureBody::Block(body),
                    captured: Vec::new(),
                },
                span,
                evaluation_type(),
            )?;
            let assign = self.assign(&evaluation, closure)?;
            self.typed_ast.top_level_statements.push(assign);
            self.evaluations.insert(
                module.root,
                ValueSymbol {
                    name: evaluation.name.name,
                    mangled_name: evaluation.mangled,
                    declaration_span: span,
                    kind: ValueKind::Let {
                        ty: evaluation.ty,
                        doc: None,
                    },
                    type_only: false,
                },
            );
        }
        Ok(())
    }

    /// Declares the global `segment` of the module `module`, of type `ty`: a
    /// `let`, which the engine's rules read as state of the package's own.
    /// (A `const` that holds a function they take for one the author named,
    /// and would write `<evaluate>` in their warnings.) The caller lists one
    /// that is written after the load in `rebindable_globals`.
    fn declare_evaluation_global(
        &mut self,
        module: &ModulePath,
        segment: &str,
        ty: Type,
        span: Span,
    ) -> Global {
        let global = Global {
            name: Ident {
                name: segment.to_string(),
                span,
            },
            mangled: mangle::package_module_symbol(self.package_name(), module.as_str(), segment),
            ty,
        };
        self.typed_ast.globals.push(TypedGlobal {
            name: global.name.clone(),
            mangled_name: global.mangled.clone(),
            ty: global.ty.clone(),
            kind: GlobalKind::Let,
            doc: None,
            span,
        });
        global
    }

    /// `if (condition) { statements }`.
    fn push_if(&mut self, condition: ExprId, statements: Vec<StmtId>, span: Span) -> Step<StmtId> {
        let then_block = self.push_stmt(TypedStmtKind::Block(statements), span)?;
        self.push_stmt(
            TypedStmtKind::If {
                condition,
                then_block,
                else_block: None,
            },
            span,
        )
    }

    /// The read of `global`.
    fn push_global(&mut self, global: &Global) -> Step<ExprId> {
        self.push_expr(
            TypedExprKind::GlobalRef {
                name: global.name.clone(),
                mangled: global.mangled.clone(),
            },
            global.name.span,
            global.ty.clone(),
        )
    }

    /// The write of `value` to `global`.
    fn assign(&mut self, global: &Global, value: ExprId) -> Step<StmtId> {
        self.push_stmt(
            TypedStmtKind::AssignGlobal {
                ident: global.name.clone(),
                mangled: global.mangled.clone(),
                target_ty: global.ty.clone(),
                value,
            },
            global.name.span,
        )
    }

    /// The write of `value` to `begun`, whether a module's evaluation has.
    fn assign_begun(&mut self, begun: &Global, value: bool) -> Step<StmtId> {
        let value = self.push_expr(
            TypedExprKind::Boolean(value),
            begun.name.span,
            Type::Boolean,
        )?;
        self.assign(begun, value)
    }

    /// The function `mangled` of another module, as a value.
    fn push_evaluation(&mut self, mangled: MangledName, span: Span) -> Step<ExprId> {
        self.push_global(&Global {
            name: Ident {
                name: EVALUATE.to_string(),
                span,
            },
            mangled,
            ty: evaluation_type(),
        })
    }

    /// The call of the evaluation function `callee`, a statement.
    fn call_evaluation(&mut self, callee: ExprId, span: Span) -> Step<StmtId> {
        let call = self.push_expr(
            TypedExprKind::CallClosure {
                callee,
                receiver: None,
                args: Vec::new(),
                type_args: Vec::new(),
            },
            span,
            Type::Void,
        )?;
        self.push_stmt(TypedStmtKind::Expr(call), span)
    }

    /// The call of the evaluation function `mangled` from another's body,
    /// through a local: `{ const f = <evaluate>; f(); }`. The engine's
    /// authority analysis gives a caller each effect of a function it calls
    /// by its global, so of a chain of modules each would have those of all
    /// before it, and a few hundred with an effect each would pass its limit
    /// (`MAX_ROUTE_EFFECTS`). A call of a local is one effect.
    fn call_held_evaluation(&mut self, mangled: MangledName, span: Span) -> Step<StmtId> {
        let ident = Ident {
            name: EVALUATE.to_string(),
            span,
        };
        let value = self.push_evaluation(mangled, span)?;
        let hold = self.push_stmt(
            TypedStmtKind::Const {
                name: ident.clone(),
                ty: evaluation_type(),
                value,
                doc: None,
            },
            span,
        )?;
        let held = self.push_expr(
            TypedExprKind::LocalRef {
                ident,
                boxed: false,
            },
            span,
            evaluation_type(),
        )?;
        let call = self.call_evaluation(held, span)?;
        self.push_stmt(TypedStmtKind::Block(vec![hold, call]), span)
    }

    /// Notes that an import at `span` of a package's test evaluates the
    /// module whose evaluation function is `mangled`: once, where the first
    /// of its imports is.
    pub(super) fn note_import_evaluation(&mut self, mangled: &MangledName, span: Span) {
        if self.import_evaluations.noted.insert(mangled.clone()) {
            self.import_evaluations.calls.push((mangled.clone(), span));
        }
    }

    /// The evaluations the test's imports run ([`Self::note_import_evaluation`]),
    /// before every other statement of the tree's top level.
    pub(super) fn evaluate_imports(&mut self) -> Step<()> {
        let calls = std::mem::take(&mut self.import_evaluations).calls;
        if calls.is_empty() {
            return Ok(());
        }
        let mut statements = Vec::new();
        for (mangled, span) in calls {
            self.externals.values.insert(mangled.clone());
            let callee = self.push_evaluation(mangled, span)?;
            statements.push(self.call_evaluation(callee, span)?);
        }
        for point in self.typed_ast.class_declaration_points.values_mut() {
            *point = point.saturating_add(statements.len());
        }
        statements.append(&mut self.typed_ast.top_level_statements);
        self.typed_ast.top_level_statements = statements;
        Ok(())
    }
}

fn internal(message: &str) -> CompilerFailure {
    CompilerFailure::Internal {
        stage: CompilerStage::Infer,
        span: None,
        message: format!("lowering: evaluations: {message}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(mangled_name: MangledName) -> ValueSymbol {
        ValueSymbol {
            name: "f".to_string(),
            mangled_name,
            declaration_span: Span::at(submilli_front_end::FileId(0)),
            kind: ValueKind::Let {
                ty: evaluation_type(),
                doc: None,
            },
            type_only: false,
        }
    }

    #[test]
    fn an_evaluation_is_added_under_a_free_key_and_taken_by_its_mangled_name() {
        let module = ModulePath::from("a");
        let own = |key: &str| (key.to_string(), value(mangle::package_symbol("@t/p", "f")));
        let mut exports = InternalModuleExports {
            values: [own("<evaluate>"), own("<evaluate>>")].into(),
            ..InternalModuleExports::default()
        };
        let without = exports.clone();
        assert_eq!(take_evaluation("@t/p", &module, &mut exports), None);
        let evaluation = evaluation_symbol("@t/p", &module);
        add_evaluation(value(evaluation.clone()), &mut exports);
        assert_eq!(exports.values.len(), 3);
        assert_eq!(
            take_evaluation("@t/p", &ModulePath::from("b"), &mut exports),
            None
        );
        assert_eq!(
            take_evaluation("@t/p", &module, &mut exports),
            Some(evaluation)
        );
        assert_eq!(exports, without);
    }
}
