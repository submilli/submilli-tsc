//! The oracle of the `TypedAst`'s TypeScript conformance (INT-028, D-233),
//! for tests only (`test-support`): TypeScript's check of a script of no
//! test owner, or of a package, the program [`crate::TscFrontEnd`] checks
//! for it with the same options, the same global scope and the same
//! resolution, in `pin` mode. The
//! conformance runner (`submilli-tsc-conformance`'s `typed_ast` test)
//! writes the types the pin's checker gives each expression of that
//! program, as the pin's harness writes a `.types` baseline, and compares
//! them with the types of the tree the front end lowers, so that the oracle
//! and the lowering see one program. `submilli` mode's checker
//! interventions and hooks do not run here: where they change a type or an
//! error, the runner reports a divergence, which a `docs/divergences.md`
//! row explains.
//!
//! What it does not own: the type writer (the harness's `baseline`
//! module), the comparison, and anything of the product.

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

use std::collections::BTreeMap;
use std::rc::Rc;

use submilli_front_end::compiler_error::{CompileError, CompilerFailure, CompilerStage};
use submilli_front_end::source::SourceError;
use submilli_front_end::{
    Diagnostic, FileId, ModulePath, PackageDeclaration, PackageRequest, ScriptRequest,
};
use submilli_tsc_core::budget::{Budget, Limits};
use submilli_tsc_core::options::Profile;

use crate::front_end::{Library, SCRIPT_PATH, SourceModule, program_options_with};
use crate::frontend::compiler::ProgramOptions;
use crate::global_scope::{CompletedPackages, GlobalScope};
use crate::modules::{Modules, Resolution};
use crate::program::CheckerPool;
use crate::sources::Files;
use crate::syntax_tree::SyntaxTree;

/// The program path of the script [`check_pin`] checks, which the type
/// writer names it by.
pub const ORACLE_SCRIPT_PATH: &str = SCRIPT_PATH;

/// TypeScript's check of `source`, a script of `request` (of no test
/// owner, [`with_script_program`]): the program
/// `TscFrontEnd` checks for it (`submilli` mode's options and global
/// scope, the script's resolution), in `pin` mode. `read` reads the checked
/// program through its checker pool, given the program's diagnostics.
/// Returns what `read` returns and the program's diagnostics
/// (`GetDiagnosticsOfAnyProgram`'s), each with its code, projected onto the
/// script.
///
/// # Errors
///
/// The program's failure: an internal failure or a limit.
pub fn check_pin<R: Send>(
    source: &str,
    request: &ScriptRequest<'_>,
    read: impl for<'p, 'a> FnOnce(&'p mut CheckerPool<'a>, &[Diagnostic]) -> R + Send,
) -> Result<PinChecked<R>, CompileError> {
    crate::compile_thread::run("submilli-tsc-oracle", || {
        check_pin_here(source, request, read)
    })
    .unwrap_or_else(|failure| Err(failure.into()))
}

/// What a reader of a program checked in `pin` mode read, and the program's
/// diagnostics, each with its code.
pub type PinChecked<R> = (R, Vec<(i32, Diagnostic)>);

fn check_pin_here<R>(
    source: &str,
    request: &ScriptRequest<'_>,
    read: impl for<'p, 'a> FnOnce(&'p mut CheckerPool<'a>, &[Diagnostic]) -> R,
) -> Result<PinChecked<R>, CompileError> {
    let file = FileId(0);
    let (tree, _) = SyntaxTree::parse(source, file)?;
    tree.validate_source(source, file)
        .map_err(|error| error.into_compiler_failure(CompilerStage::Infer))?;
    with_script_program(
        &tree,
        file,
        request,
        default_length_pin_options(),
        |modules, _, options| read_pin_program(modules, options, read),
    )
}

/// `submilli` mode's options in `pin` mode, with types printed at the pin's
/// default length: in `pin` mode no budget bounds types printed in full
/// (D-827), and only whether there are errors is read.
fn default_length_pin_options() -> crate::prelude::CompilerOptions {
    crate::prelude::CompilerOptions {
        no_error_truncation: crate::prelude::Tristate::Unknown,
        ..pin_options()
    }
}

/// What `read` reads of the checked program `options` over `modules`, and
/// its diagnostics, projected, each with its code.
fn read_pin_program<R>(
    modules: &[SourceModule<'_>],
    options: ProgramOptions,
    read: impl for<'p, 'a> FnOnce(&'p mut CheckerPool<'a>, &[Diagnostic]) -> R,
) -> Result<PinChecked<R>, CompileError> {
    let checked =
        crate::boundary::check_program_with_checker(options, |program, pool, diagnostics| {
            let files = Files::of(program, modules, CompilerStage::Infer)?;
            let projected = crate::diagnostic::project_all(&files.project_all(diagnostics)?);
            let read = read(pool, &projected);
            let coded = diagnostics
                .iter()
                .map(crate::prelude::Diagnostic::code)
                .zip(projected)
                .collect();
            Ok::<_, CompilerFailure>((read, coded))
        })
        .map_err(|failure| crate::front_end::located(failure, modules))?;
    Ok(checked?)
}

/// The program paths of a package's modules, each with its file, in the
/// program's order: the names the type writer finds them by.
pub type ModulePaths = [(FileId, String)];

/// [`check_pin`] of the package `request`: TypeScript's check of the program
/// [`crate::TscFrontEnd`] checks for it. `read` is given the program paths
/// of its modules too. `None` for a package with a syntax error or of no
/// root module, whose check stops there.
///
/// # Errors
///
/// The program's failure: an internal failure or a limit.
pub fn check_pin_package<R: Send>(
    request: &PackageRequest<'_>,
    read: impl for<'p, 'a> FnOnce(&'p mut CheckerPool<'a>, &ModulePaths, &[Diagnostic]) -> R + Send,
) -> Result<Option<PinChecked<R>>, CompileError> {
    crate::compile_thread::run("submilli-tsc-oracle", || {
        with_pin_package(request, default_length_pin_options(), |modules, options| {
            let paths: Vec<(FileId, String)> = modules
                .iter()
                .map(|module| (module.file, module.path.to_string()))
                .collect();
            read_pin_program(modules, options, |pool, diagnostics| {
                read(pool, &paths, diagnostics)
            })
        })
    })
    .unwrap_or_else(|failure| Err(failure.into()))
}

/// [`check_pin`]'s program and diagnostics, each structured
/// (`diagnostic`: its code, message and message chain) and with types
/// printed in full, as the product prints them (`noErrorTruncation`), so
/// that the harness's `submilli` mode compares messages too (PRF-000,
/// D-852). `pin` mode has no budget of printed type text (D-827): this is
/// for the harness over the pin's corpus, not for untrusted input.
///
/// # Errors
///
/// The program's failure: an internal failure or a limit.
pub fn check_pin_structured(
    source: &str,
    request: &ScriptRequest<'_>,
) -> Result<Vec<crate::diagnostic::Diagnostic>, CompileError> {
    crate::compile_thread::run("submilli-tsc-oracle", || {
        check_pin_structured_here(source, request)
    })
    .unwrap_or_else(|failure| Err(failure.into()))
}

fn check_pin_structured_here(
    source: &str,
    request: &ScriptRequest<'_>,
) -> Result<Vec<crate::diagnostic::Diagnostic>, CompileError> {
    let file = FileId(0);
    let (tree, _) = SyntaxTree::parse(source, file)?;
    tree.validate_source(source, file)
        .map_err(|error| error.into_compiler_failure(CompilerStage::Infer))?;
    with_script_program(
        &tree,
        file,
        request,
        pin_options(),
        |modules, _, options| check_pin_program(modules, options),
    )
}

/// The product's check of `source`, a script of `request` (of no test
/// owner), as [`crate::TscFrontEnd`] checks it (`submilli` mode: its
/// options, global scope, hooks, the rules after the check and the
/// lowering), with each diagnostic structured (`diagnostic`: its code and
/// the `docs/divergences.md` row of a Submilli rule) before its
/// projection. The harness's `submilli` mode compares them with
/// [`check_pin_structured`]'s, the same program in `pin` mode (PRF-000). `None` for a
/// script with a syntax error, of which TypeScript checks nothing (D-235).
///
/// # Errors
///
/// An internal failure for a request of a test owner, and the program's
/// failure: an internal failure or a limit.
pub fn check_submilli(
    source: &str,
    request: &ScriptRequest<'_>,
) -> Result<Option<Vec<crate::diagnostic::Diagnostic>>, CompileError> {
    check_submilli_with(crate::features::Features::BUILT, source, request)
}

/// [`check_submilli`] with the features `features` on, for the tests of the
/// rules of a construct whose feature the product has off (PRF-366).
///
/// # Errors
///
/// As [`check_submilli`].
pub fn check_submilli_with(
    features: crate::features::Features,
    source: &str,
    request: &ScriptRequest<'_>,
) -> Result<Option<Vec<crate::diagnostic::Diagnostic>>, CompileError> {
    crate::compile_thread::run("submilli-tsc-oracle", || {
        check_submilli_here(features, source, request)
    })
    .unwrap_or_else(|failure| Err(failure.into()))
}

fn check_submilli_here(
    features: crate::features::Features,
    source: &str,
    request: &ScriptRequest<'_>,
) -> Result<Option<Vec<crate::diagnostic::Diagnostic>>, CompileError> {
    no_test_owner(request)?;
    let file = FileId(0);
    let (tree, syntax) = SyntaxTree::parse(source, file)?;
    if crate::front_end::has_errors(&syntax) {
        return Ok(None);
    }
    let importable = crate::compile::script_importable(request);
    let (_, diagnostics) = crate::typechecker::infer::infer_script_structured(
        source,
        submilli_front_end::mangle::USER_PACKAGE,
        &tree,
        &importable,
        request.transitive,
        None,
        features,
    )?;
    Ok(Some(diagnostics))
}

/// The whole check and lowering of `source`, a script of `request` (of no test
/// owner), with `limits`, which are lower than the product's: what the tests
/// of a budget's edge, and of what a stopped compile leaves, ask. The
/// diagnostics, structured.
///
/// # Errors
///
/// An internal failure for a request of a test owner, and the program's
/// failure: an internal failure or a limit.
pub fn check_submilli_within(
    limits: Limits,
    features: crate::features::Features,
    source: &str,
    request: &ScriptRequest<'_>,
) -> Result<Vec<crate::diagnostic::Diagnostic>, CompileError> {
    let check = || {
        let file = FileId(0);
        let (tree, _) = SyntaxTree::parse(source, file)?;
        let options = crate::front_end::submilli_options();
        with_script_program(&tree, file, request, options, |modules, script, options| {
            let budget = Budget::with_limits(limits);
            let program = crate::boundary::load_program_with_budget(options, budget)
                .map_err(|failure| crate::front_end::located(failure, modules))?;
            let compile = crate::front_end::LoadedCompile {
                package_name: submilli_front_end::mangle::USER_PACKAGE,
                modules,
                located_in: modules,
                scope: script.scope,
                resolution: script.resolution,
                unit: crate::lowering::Unit::Script,
                is_lowered: true,
                features,
            };
            let (_, _, diagnostics) = compile.check(&program)?;
            Ok(diagnostics)
        })
    };
    crate::compile_thread::run("submilli-tsc-oracle", check)
        .unwrap_or_else(|failure| Err(failure.into()))
}

/// The checker's own diagnostics of `source`, a script of `request` (of no test
/// owner), in `submilli` mode, structured and with their hints: the product's
/// check without the rules after it and without the lowering, for the tests that
/// hold the lowering to them, or that time the checker alone.
///
/// # Errors
///
/// An internal failure for a request of a test owner, and the program's
/// failure: an internal failure or a limit.
pub fn check_alone(
    source: &str,
    request: &ScriptRequest<'_>,
) -> Result<Vec<crate::diagnostic::Diagnostic>, CompileError> {
    crate::compile_thread::run("submilli-tsc-oracle", || check_alone_here(source, request))
        .unwrap_or_else(|failure| Err(failure.into()))
}

fn check_alone_here(
    source: &str,
    request: &ScriptRequest<'_>,
) -> Result<Vec<crate::diagnostic::Diagnostic>, CompileError> {
    let file = FileId(0);
    let (tree, _) = SyntaxTree::parse(source, file)?;
    tree.validate_source(source, file)
        .map_err(|error| error.into_compiler_failure(CompilerStage::Infer))?;
    let options = crate::front_end::submilli_options();
    with_script_program(&tree, file, request, options, |modules, script, options| {
        let checked =
            crate::boundary::check_program_with_checker(options, |program, pool, reported| {
                let files = Files::of(program, modules, CompilerStage::Infer)?;
                let mut projected = files.project_all(reported)?;
                pool.checker().settle_typed_facts();
                crate::hints::attach(
                    program,
                    pool,
                    &files,
                    script.scope,
                    script.resolution,
                    reported,
                    &mut projected,
                )?;
                crate::hints::drop_repeats(program, pool, &files, &mut projected)?;
                crate::hints::repair(program, pool, &files, &mut projected)?;
                Ok::<_, CompilerFailure>(projected)
            })
            .map_err(|failure| crate::front_end::located(failure, modules))?;
        Ok(checked?)
    })
}

/// The syntax errors of `source`, structured (`diagnostic`): the pin's
/// parser's, with their codes, which [`crate::TscFrontEnd`]'s parse reports
/// projected. The harness of upstream's suites names them (INT-156).
///
/// # Errors
///
/// The parse's failure.
pub fn syntax_errors(
    source: &str,
    file: FileId,
) -> Result<Vec<crate::diagnostic::Diagnostic>, CompileError> {
    crate::compile_thread::run("submilli-tsc-oracle", || {
        crate::front_end::read_parsed(source, file, |_, _, _| Ok(()))
            .map(|((), diagnostics)| diagnostics)
    })
    .unwrap_or_else(|failure| Err(failure.into()))
}

/// [`check_submilli`] of the package `request`, each module's text as its
/// author wrote it: the overrides of a `config` module are not substituted.
/// `None` for a package with a syntax error or of no root module, whose
/// check stops there.
///
/// # Errors
///
/// The program's failure: an internal failure or a limit.
pub fn check_submilli_package(
    request: &PackageRequest<'_>,
) -> Result<Option<Vec<crate::diagnostic::Diagnostic>>, CompileError> {
    check_submilli_package_with(crate::features::Features::BUILT, request)
}

/// [`check_submilli_package`] with the features `features` on, as
/// [`check_submilli_with`].
///
/// # Errors
///
/// As [`check_submilli_package`].
pub fn check_submilli_package_with(
    features: crate::features::Features,
    request: &PackageRequest<'_>,
) -> Result<Option<Vec<crate::diagnostic::Diagnostic>>, CompileError> {
    crate::compile_thread::run("submilli-tsc-oracle", || {
        check_submilli_package_here(features, request)
    })
    .unwrap_or_else(|failure| Err(failure.into()))
}

fn check_submilli_package_here(
    features: crate::features::Features,
    request: &PackageRequest<'_>,
) -> Result<Option<Vec<crate::diagnostic::Diagnostic>>, CompileError> {
    with_package(request, |modules, importable, transitive| {
        let (_, _, diagnostics) = crate::typechecker::infer::infer_modules_structured(
            request.name,
            request.root_module,
            modules,
            (request.sources, &BTreeMap::new()),
            importable,
            transitive,
            request.surface,
            features,
        )?;
        Ok(diagnostics)
    })
}

/// [`check_pin_structured`] of the package `request`: TypeScript's check
/// of the program [`check_submilli_package`] checks. `None` where that
/// gives `None`.
///
/// # Errors
///
/// The program's failure: an internal failure or a limit.
pub fn check_pin_package_structured(
    request: &PackageRequest<'_>,
) -> Result<Option<Vec<crate::diagnostic::Diagnostic>>, CompileError> {
    crate::compile_thread::run("submilli-tsc-oracle", || {
        with_pin_package(request, pin_options(), check_pin_program)
    })
    .unwrap_or_else(|failure| Err(failure.into()))
}

/// The program of the package `request` with `compiler_options`, given to
/// `check`: the modules and the program's options. `None` for a package with
/// a syntax error or of no root module.
fn with_pin_package<T>(
    request: &PackageRequest<'_>,
    compiler_options: crate::prelude::CompilerOptions,
    check: impl FnOnce(&[SourceModule<'_>], ProgramOptions) -> Result<T, CompileError>,
) -> Result<Option<T>, CompileError> {
    with_package(request, |modules, importable, transitive| {
        crate::typechecker::infer::with_package_modules(
            request.name,
            &modules,
            (request.sources, &BTreeMap::new()),
            importable,
            transitive,
            |modules, scope, table| {
                let resolution = Resolution::new(Modules::Package(table), scope);
                let options = program_options_with(
                    modules,
                    Library::Declarations(scope),
                    compiler_options,
                    &resolution,
                )?;
                check(modules, options)
            },
        )
    })
}

/// The modules of the package `request`, parsed, with the declarations it
/// imports and those they rest on, given to `check`: `None` for a package
/// with a syntax error or of no root module.
fn with_package<T>(
    request: &PackageRequest<'_>,
    check: impl FnOnce(
        Vec<(ModulePath, FileId, &SyntaxTree)>,
        &BTreeMap<String, PackageDeclaration>,
        &BTreeMap<String, PackageDeclaration>,
    ) -> Result<T, CompileError>,
) -> Result<Option<T>, CompileError> {
    if !request
        .modules
        .iter()
        .any(|module| module.path == request.root_module)
    {
        return Ok(None);
    }
    let mut trees = Vec::with_capacity(request.modules.len());
    for module in request.modules {
        let source = request.sources.get(module.file).ok_or_else(|| {
            SourceError::UnknownFile { file: module.file }
                .into_compiler_failure(CompilerStage::Parse)
        })?;
        let (tree, syntax) = SyntaxTree::parse(source.text(), module.file)?;
        if crate::front_end::has_errors(&syntax) {
            return Ok(None);
        }
        trees.push((module, tree));
    }
    let (importable, transitive) = crate::compile::package_declarations(request);
    crate::typechecker::infer::check_declaration_types(
        importable.values().chain(transitive.values()),
    )?;
    let modules = trees
        .iter()
        .map(|(module, tree)| (module.path.clone(), module.file, tree))
        .collect();
    check(modules, &importable, &transitive).map(Some)
}

/// `submilli` mode's options in `pin` mode, with types printed in full.
fn pin_options() -> crate::prelude::CompilerOptions {
    crate::prelude::CompilerOptions {
        profile: Profile::Pin,
        ..crate::front_end::submilli_options()
    }
}

/// The diagnostics of the program `options` over `modules`, structured.
fn check_pin_program(
    modules: &[SourceModule<'_>],
    options: ProgramOptions,
) -> Result<Vec<crate::diagnostic::Diagnostic>, CompileError> {
    let checked =
        crate::boundary::check_program_with_checker(options, |program, _, diagnostics| {
            let files = Files::of(program, modules, CompilerStage::Infer)?;
            files.project_all(diagnostics)
        })
        .map_err(|failure| crate::front_end::located(failure, modules))?;
    Ok(checked?)
}

/// An internal failure for a request of a test owner: the oracle checks
/// the program of a script alone, not a test's.
fn no_test_owner(request: &ScriptRequest<'_>) -> Result<(), CompileError> {
    if request.owner.test().is_some() {
        return Err(CompilerFailure::Internal {
            stage: CompilerStage::Infer,
            span: None,
            message: "the oracle checks a script of no test owner".to_string(),
        }
        .into());
    }
    Ok(())
}

/// The global scope and resolution of a script's program.
pub(crate) struct ScriptScope<'r, 'g> {
    pub(crate) scope: &'r GlobalScope<'g>,
    pub(crate) resolution: &'r Rc<Resolution>,
}

/// The program `TscFrontEnd` checks for `tree`, a script of `request` (of
/// no test owner), with `compiler_options`: the script's module, the global
/// scope of the request's declarations and the script's resolution, as
/// `front_end::check` builds them. `check` checks it. Shared by the oracle
/// and the detectors of the run-time causes (`causes`). It repeats the
/// setup of `typechecker::infer::infer_script` for a script of no test
/// owner (the declarations' check and completion, `GlobalScope::of_completed`,
/// `Modules::Script`): a change of one is a change of the other.
///
/// # Errors
///
/// An internal failure for a request of a test owner, whose program (the
/// test's modules, the importer's path) this does not build; a failure of
/// the declarations or of the scope; and what `check` returns.
pub(crate) fn with_script_program<T>(
    tree: &SyntaxTree,
    file: FileId,
    request: &ScriptRequest<'_>,
    compiler_options: crate::prelude::CompilerOptions,
    check: impl FnOnce(
        &[SourceModule<'_>],
        ScriptScope<'_, '_>,
        ProgramOptions,
    ) -> Result<T, CompileError>,
) -> Result<T, CompileError> {
    no_test_owner(request)?;
    let importable = crate::compile::script_importable(request);
    crate::typechecker::infer::check_declaration_types(
        importable.iter().chain(request.transitive).copied(),
    )?;
    crate::global_scope::check_well_formed(
        submilli_front_end::mangle::USER_PACKAGE,
        &importable,
        request.transitive,
        &[],
    )?;
    let completed = CompletedPackages::new(&importable, request.transitive, &[]);
    let scope = GlobalScope::of_completed(&completed, &[])?;
    let modules = [SourceModule {
        path: SCRIPT_PATH,
        file,
        text: tree.source(),
        edits: &[],
    }];
    let resolution = Resolution::new(Modules::Script, &scope);
    let options = program_options_with(
        &modules,
        Library::Declarations(&scope),
        compiler_options,
        &resolution,
    )?;
    check(
        &modules,
        ScriptScope {
            scope: &scope,
            resolution: &resolution,
        },
        options,
    )
}
