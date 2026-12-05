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
//! language to INT-019 to INT-025). INT-020 lowers templates and `+`
//! with strings (`strings`), the writes of a name (`assignments`), the
//! comma, `void`, `typeof` as a value, bigint and regular-expression
//! literals and the operators left (D-274); INT-034 the writes of a
//! property or an element in an expression (`member_writes`, D-277);
//! INT-021 closures (`closures`, D-281): arrow functions, function
//! expressions and the functions a block declares, a call of any
//! expression of a function type and a local of a block at the top
//! level (D-280 leaves the rest of functions as values to INT-036 to
//! INT-039, and D-350 the rest of INT-039 to INT-052 to INT-054);
//! INT-036 the generic and type-guard members of packages, the script's
//! own type guards and assertion signatures (D-291);
//! INT-042 the calls a value's type decides (`callees`, D-301): a value
//! of a union of function types or of a type parameter, a `new` of a
//! union, a member called by a literal key, a brand's method, a method
//! through a generic intersection's constraint and an operator on a type
//! parameter's value; INT-035 `delete` of an optional property
//! (`deletes`, CD-009's `DeleteField`, D-310); INT-045 tagged templates
//! (`templates`, CD-016's `TemplateObject`, D-341); INT-054 a predicate
//! of `this` as none, a member of the global scope named after the
//! operands of commas and a narrowed read with no binding to narrow
//! (`function_values`, `narrowing`, D-357); INT-022 the loops (`loops`:
//! `for`, `do`…`while`, `for…of`, `for…in`) and a `let` without an
//! initializer (D-359, D-360); INT-055 `switch` (`switches`, D-367);
//! INT-023 casts and assertions (`casts`, D-399); INT-024 the script's
//! classes of the top level with no `extends` and no type parameters
//! (`classes`, D-414).
//! Everything else is a lowering error
//! at the construct (STC0025, row `not-lowered`, D-157), whose place in
//! the tree is a placeholder. A program with errors is lowered too
//! (INT-026, `covering`): what an error covers is a placeholder with no
//! error of the lowering's, and the tree comes back with every
//! diagnostic, unfit to compile. A package's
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

mod alias_operators;
mod alias_roots;
mod alias_values;
mod assignment_patterns;
mod assignments;
mod callees;
mod calls;
mod casts;
mod chains;
mod class_keys;
mod class_writes;
mod classes;
mod closures;
mod conditions;
mod covering;
mod declarations;
mod declared;
mod deletes;
mod dispatch;
mod docs;
mod elements;
mod exceptions;
mod exports;
mod expressions;
mod field_checks;
mod function_values;
mod generic_classes;
mod generic_values;
mod guarded;
mod held_generics;
mod higher_order;
mod inheritance;
mod interfaces;
mod key_names;
mod keyed;
mod keyed_calls;
mod labels;
mod literals;
mod loops;
mod member_writes;
mod members;
mod named;
mod narrowed_this;
mod narrowing;
mod operators;
mod outer_bindings;
mod own_calls;
mod parameters;
mod pattern_reads;
mod pattern_rests;
mod pattern_steps;
mod patterns;
mod receivers;
mod refused;
mod runtime_tests;
mod script;
mod spreads;
mod statements;
mod static_copies;
mod static_shadows;
mod strings;
mod structures;
#[cfg(test)]
mod sweep_tests;
mod switches;
mod templates;
#[cfg(test)]
mod tests;
mod types;
mod validate;
mod variadic_uses;

use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::typed_ast::InternalModuleExports;
use submilli_front_end::{Diagnostic, ModulePath, Severity, TypedAst};

use crate::global_scope::GlobalScope;
use crate::prelude::Node;
use crate::program::{CheckerPool, Program};
use crate::scanner_util::get_token_pos_of_node;
use crate::sources::Files;
pub(crate) use script::LoweringFailure;

/// What a compile lowers: a script (or a package's test script), or the
/// modules of a package.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Unit {
    Script,
    Package,
}

/// The typed AST of the checked program `files`, whose global scope is
/// `scope`, for `package_name`, whose modules other than the root are
/// `internal_modules` (a package's), with the lowering's own errors: the
/// STC0025 errors of the constructs it cannot express. `reported` are the
/// diagnostics of the checks before it, the first of which have the
/// checker's codes, one each, in order: a program with an error is
/// lowered too, and what an error covers adds no error of the lowering's
/// (`covering`, INT-026). The tree is always whole and valid; it is fit to
/// compile only when no diagnostic is an error.
///
/// # Errors
///
/// An internal failure for a node whose range does not fit its file or a
/// produced tree the validator rejects, and a limit for a tree taller than
/// the typed tree's height or a type past the type limits, each with the
/// lowering's errors before it.
pub(crate) fn lower(
    pool: &mut CheckerPool<'_>,
    files: &Files<'_>,
    scope: &GlobalScope<'_>,
    package_name: &str,
    internal_modules: &[&ModulePath],
    unit: Unit,
    (reported, codes): (&[Diagnostic], &[i32]),
) -> Result<(TypedAst, Vec<Diagnostic>), LoweringFailure> {
    match unit {
        Unit::Script => {
            let mut roots = files.roots();
            let (Some(root), None) = (roots.next(), roots.next()) else {
                return Err(LoweringFailure::from(CompilerFailure::Internal {
                    stage: CompilerStage::Infer,
                    span: None,
                    message: "lowering: a script compile has more or fewer files than one"
                        .to_string(),
                }));
            };
            let ast = pool.program().ast();
            let library = declared::Library::new(pool.program(), scope);
            let checker = pool.checker();
            if !checker.typed_facts().is_settled() {
                return Err(LoweringFailure::from(CompilerFailure::Internal {
                    stage: CompilerStage::Infer,
                    span: None,
                    message: "lowering: a check of an expression never ended".to_string(),
                }));
            }
            let mut covering = covering::Covering::with_codes(reported, codes);
            covering.add_recovered(checker, files, root)?;
            // The audit of the typed facts (D-230), which keeps something
            // to find with the checker's `test-support` only: every test
            // that lowers holds its program to it. In a program with
            // errors, only the records the lowering reads: the pin types
            // what it reports an error in by its error recovery (a call
            // that matched no signature takes a candidate inferred after
            // the arguments' settled checks), and the lowering reads no
            // record under a placeholder or in a function it leaves out
            // (INT-026).
            let mut mixed = Vec::new();
            let mut starts = covering::TokenStarts::default();
            for record in checker.typed_facts().mixed_records() {
                let start = starts.of(ast, record.node, root);
                let span = files.span(root, start, record.node.end(ast))?;
                if !covering.has_errors() {
                    return Err(LoweringFailure::from(mixed_failure(ast, record)));
                }
                mixed.push((record, span));
            }
            let (typed_ast, externals, refusals, unread) =
                script::lower_script(ast, checker, files, library, root, package_name, &covering)?;
            if let Some((record, _)) = mixed.into_iter().find(|(_, span)| {
                !unread
                    .iter()
                    .any(|outer| outer.start <= span.start && span.end <= outer.end)
            }) {
                return Err(LoweringFailure {
                    failure: mixed_failure(ast, record),
                    diagnostics: refusals,
                });
            }
            let with_errors = covering.has_errors() || !refusals.is_empty();
            if let Err(failure) = validate::validate(&typed_ast, &externals, with_errors) {
                return Err(LoweringFailure {
                    failure,
                    diagnostics: refusals,
                });
            }
            Ok((typed_ast, refusals))
        }
        Unit::Package => {
            let covering = covering::Covering::with_codes(reported, codes);
            lower_package(
                pool.program(),
                files,
                package_name,
                internal_modules,
                Checked::of(&covering),
            )
            .map_err(LoweringFailure::from)
        }
    }
}

/// The internal failure of the audit's record `record` (D-230).
fn mixed_failure(ast: &crate::ast::Ast, record: crate::prelude::MixedRecord) -> CompilerFailure {
    CompilerFailure::Internal {
        stage: CompilerStage::Infer,
        span: None,
        message: format!(
            "lowering: the record of the expression at {}..{} is of another check than its operand's at {}..{}",
            record.node.pos(ast),
            record.node.end(ast),
            record.operand.pos(ast),
            record.operand.end(ast),
        ),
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
    checked: Checked,
) -> Result<(TypedAst, Vec<Diagnostic>), CompilerFailure> {
    let ast = program.ast();
    let mut errors = Vec::new();
    for root in files.roots() {
        for statement in root.statements(ast).iter() {
            errors.push(not_lowered(
                files,
                root,
                statement,
                &kind_phrase(statement.kind(ast)),
                checked,
            )?);
        }
    }
    // Upstream records each non-root module's exports (its
    // `infer_package_checked`); a module of no statement has none.
    let mut typed_ast = TypedAst::with_package(package_name);
    if errors.is_empty() {
        for module in internal_modules {
            typed_ast
                .internal_modules
                .insert((*module).clone(), InternalModuleExports::default());
        }
    }
    Ok((typed_ast, errors))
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

/// Whether the check before the lowering reported an error, which an
/// STC0025 error's help says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Checked {
    /// The program type checks.
    Clean,
    /// It has errors (INT-026): fixing them is not enough to compile it.
    WithErrors,
}

impl Checked {
    fn of(covering: &covering::Covering) -> Self {
        if covering.has_errors() {
            Checked::WithErrors
        } else {
            Checked::Clean
        }
    }

    /// The help of a construct's STC0025 error.
    fn construct_help(self) -> &'static str {
        match self {
            Checked::Clean => {
                "the program type checks, but it cannot be compiled to run until the lowering supports this construct"
            }
            Checked::WithErrors => {
                "even once the program's errors are fixed, it cannot be compiled to run until the lowering supports this construct"
            }
        }
    }

    /// The help of a package's STC0025 error (`compile`).
    pub(crate) fn package_help(self) -> &'static str {
        match self {
            Checked::Clean => {
                "the package type checks, but it cannot be compiled until the lowering supports packages"
            }
            Checked::WithErrors => {
                "even once the package's errors are fixed, it cannot be compiled until the lowering supports packages"
            }
        }
    }
}

/// The STC0025 error at `node` of `root` for `construct` ("a `<kind>`",
/// "the type `<T>`" or "the narrowing of `<x>`"), whose help says whether
/// the program type checks.
fn not_lowered(
    files: &Files<'_>,
    root: Node,
    node: Node,
    construct: &str,
    checked: Checked,
) -> Result<Diagnostic, CompilerFailure> {
    let ast = files.ast();
    let start = get_token_pos_of_node(ast, node, root, false);
    Ok(Diagnostic {
        severity: Severity::Error,
        span: files.span(root, start, node.end(ast))?,
        message: format!("this compiler cannot lower {construct} to the runtime's typed AST yet"),
        help: vec![checked.construct_help().to_string()],
        notes: Vec::new(),
    })
}
