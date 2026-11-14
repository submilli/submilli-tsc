//! Lowering of a checked program to the contract's [`TypedAst`].
//!
//! The lowering reads the program's syntax and what the checker recorded
//! while it checked it (`checker::typed_facts`, D-156); it never checks an
//! expression again. It builds a tree of the contract's shape that means to
//! upstream's back end (`capture`, `desugar`, `codegen`) what the program
//! means in TypeScript: the types are the pin checker's, the spans our
//! syntax tree's. It is tested on its own, by the back end accepting the
//! tree and the program running as it states (D-167), not by comparison
//! with what upstream's own front end would build.
//!
//! INT-004 lowers a script's own code (`script`; the subset of D-154): its
//! functions, globals, locals, literals, operators on numbers, strings and
//! booleans, assignments, `if`, `while`, `break`, `continue`, `return` and
//! the calls of its own functions and function values, with the types they
//! use (`types`). INT-014 adds what a script reaches in the global scope
//! (`declared`, `calls`, `members`): its imports of packages, the values and
//! functions of the prelude, the host packages and the standard library,
//! the methods and properties of their interfaces, the intrinsics, and the
//! script's generic functions (D-177). INT-005 lowers the types that need
//! no declaration of the script (`types`, `structures`, `named`, D-199):
//! the structural types, the interfaces, classes, enums and aliases of the
//! global scope with their type arguments, and a type parameter's
//! operators, with the runtime test of each (`interfaces`,
//! `runtime_tests`) and the shapes of a declaration's types. INT-006
//! lowers the reads the checker narrowed (`narrowing`: each a `Narrowed`
//! around the plain read, D-228) and the conditions and operators that
//! take a value of any type (`conditions`; D-227 leaves the rest of the
//! language to INT-019 to INT-025). Everything else is a lowering error
//! at the construct (STC0025, row `not-lowered`, D-157). A package's
//! statements are each STC0025 until INT-007 lowers a package (D-154). Every produced tree passes the
//! validator (`validate`) before it is returned. The lowering keeps two
//! limits of its own, which are the contract's measures of a typed AST:
//! the tree's height and the size of its types bound the lowering's and
//! the validator's own walks. A limit that is only the back end's (the
//! closure ABI's arity, the engine's module limits) is not checked here
//! (D-190).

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

mod calls;
mod conditions;
mod declarations;
mod declared;
mod expressions;
mod interfaces;
mod members;
mod named;
mod narrowing;
mod operators;
mod runtime_tests;
mod script;
mod statements;
mod structures;
#[cfg(test)]
mod sweep_tests;
#[cfg(test)]
mod tests;
mod types;
mod validate;

use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::typed_ast::InternalModuleExports;
use submilli_front_end::{Diagnostic, ModulePath, Severity, TypedAst};

use crate::global_scope::GlobalScope;
use crate::prelude::Node;
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;

/// What a compile lowers: a script (or a package's test script), or the
/// modules of a package.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unit {
    Script,
    Package,
}

/// The typed AST of the checked program `files`, whose global scope is
/// `scope`, for `package_name`, whose
/// modules other than the root are `internal_modules` (a package's), or
/// the lowering errors of the constructs it cannot express (STC0025).
///
/// # Errors
///
/// An internal failure for a node whose range does not fit its file or a
/// produced tree the validator rejects, and a limit for a tree taller than
/// the typed tree's height or a type past the type limits.
pub(crate) fn lower(
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    scope: &GlobalScope<'_>,
    package_name: &str,
    internal_modules: &[&ModulePath],
    unit: Unit,
) -> Result<Result<TypedAst, Vec<Diagnostic>>, CompilerFailure> {
    match unit {
        Unit::Script => {
            let mut roots = files.roots();
            let (Some(root), None) = (roots.next(), roots.next()) else {
                return Err(CompilerFailure::Internal {
                    stage: CompilerStage::Infer,
                    span: None,
                    message: "lowering: a script compile has more or fewer files than one"
                        .to_string(),
                });
            };
            let ast = pool.program().ast();
            let library = declared::Library::new(pool.program(), scope);
            let checker = pool.checker();
            if !checker.typed_facts().is_settled() {
                return Err(CompilerFailure::Internal {
                    stage: CompilerStage::Infer,
                    span: None,
                    message: "lowering: a check of an expression never ended".to_string(),
                });
            }
            // The audit of the typed facts (D-230), which keeps something
            // to find with the checker's `test-support` only: every test
            // that lowers holds its program to it.
            if let Some(mixed) = checker.typed_facts().mixed_record() {
                return Err(CompilerFailure::Internal {
                    stage: CompilerStage::Infer,
                    span: None,
                    message: format!(
                        "lowering: the record of the expression at {}..{} is of another check than its operand's at {}..{}",
                        mixed.node.pos(ast),
                        mixed.node.end(ast),
                        mixed.operand.pos(ast),
                        mixed.operand.end(ast),
                    ),
                });
            }
            let lowered = script::lower_script(ast, checker, files, library, root, package_name)?;
            Ok(match lowered {
                Ok((typed_ast, externals)) => {
                    validate::validate(&typed_ast, &externals)?;
                    Ok(typed_ast)
                }
                Err(errors) => Err(errors),
            })
        }
        Unit::Package => lower_package(pool.program(), files, package_name, internal_modules),
    }
}

/// A package before INT-007 (D-154): a package of no statement lowers to
/// the empty typed AST of its package, with, as upstream's, an entry of no
/// exports in `internal_modules` for each module but the root; each
/// top-level statement is a lowering error naming its kind.
fn lower_package(
    program: &Program,
    files: &Files<'_>,
    package_name: &str,
    internal_modules: &[&ModulePath],
) -> Result<Result<TypedAst, Vec<Diagnostic>>, CompilerFailure> {
    let ast = program.ast();
    let mut errors = Vec::new();
    for root in files.roots() {
        for statement in root.statements(ast).iter() {
            errors.push(not_lowered(
                files,
                root,
                statement,
                &kind_phrase(statement.kind(ast)),
            )?);
        }
    }
    if errors.is_empty() {
        // Upstream records each non-root module's exports (its
        // `infer_package_checked`); a module of no statement has none.
        let mut typed_ast = TypedAst::with_package(package_name);
        for module in internal_modules {
            typed_ast
                .internal_modules
                .insert((*module).clone(), InternalModuleExports::default());
        }
        Ok(Ok(typed_ast))
    } else {
        Ok(Err(errors))
    }
}

/// The STC0025 phrase of a construct by its syntax kind: "a `Block`", "an
/// `EnumDeclaration`".
fn kind_phrase(kind: crate::prelude::SyntaxKind) -> String {
    let kind = format!("{kind:?}");
    let article = if kind.starts_with(['A', 'E', 'I', 'O', 'U']) {
        "an"
    } else {
        "a"
    };
    format!("{article} `{kind}`")
}

/// The STC0025 error at `node` of `root` for `construct` ("a `<kind>`",
/// "the type `<T>`" or "the narrowing of `<x>`").
fn not_lowered(
    files: &Files<'_>,
    root: Node,
    node: Node,
    construct: &str,
) -> Result<Diagnostic, CompilerFailure> {
    let ast = files.ast();
    let start = get_token_pos_of_node(ast, node, root, false);
    Ok(Diagnostic {
        severity: Severity::Error,
        span: files.span(root, start, node.end(ast))?,
        message: format!("this compiler cannot lower {construct} to the runtime's typed AST yet"),
        help: vec![
            "the program type checks, but it cannot be compiled to run until the lowering supports this construct".to_string(),
        ],
        notes: Vec::new(),
    })
}
