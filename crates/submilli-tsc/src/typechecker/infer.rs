//! The inference entry points below `TscFrontEnd` (`compile`): `infer`,
//! `infer_with_transitive`, `infer_with_transitive_checked`, `infer_package`
//! and `infer_package_checked`, the crate-private owner-aware
//! `infer_with_transitive_for_owner_checked` that the front end's check
//! calls, and `check_declaration_types`. They keep the names and
//! signatures of the engine's own inference (`typechecker/infer/mod.rs`,
//! taking this compiler's `SyntaxTree` where the engine takes its `Ast`),
//! which were the contract until the `FrontEnd` trait replaced them
//! (D-224, D-226): they are this compiler's phase API, which its tests and
//! the parity harness call.
//!
//! Inference here is the pin's checker over a program of the sources
//! (`front_end`), then the lowering to the contract's `TypedAst`
//! (`lowering`). Each public entry point runs it on a compile thread behind
//! the one panic backstop (`compile_thread`). The declarations a caller
//! passes are checked against the type limits, as upstream checks them, and
//! are the global scope (`global_scope`): the prelude and the host packages
//! among them are global, every other is importable by its name, and the
//! transitive ones resolve as types; as upstream's, inference fails without
//! `submilli:prelude`. A package's modules import each other by
//! `ModulePath` (`modules`, INT-003); a package's declaration is the
//! lowering's (`lowering::package_declaration`, INT-007), the empty one of
//! its name where nothing was checked.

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

use std::collections::{BTreeMap, BTreeSet};

use submilli_front_end::compiler_error::{CompileError, CompilerFailure, CompilerStage};
use submilli_front_end::type_size::TypeTooLarge;
use submilli_front_end::{
    Diagnostic, FileId, MangledName, ModulePath, PackageDeclaration, PackageSurface, Severity,
    Sources, Span, TypedAst,
};

use crate::features::Features;
use crate::front_end::{self, SCRIPT_PATH, SourceModule};
use crate::global_scope::{CompletedPackages, GlobalScope, check_well_formed};
use crate::modules::{ModuleTable, Modules, TestFacts, TestModuleTable};
use crate::sources::Edit;
use crate::syntax_tree::SyntaxTree;

pub use submilli_front_end::narrowing;

pub fn infer<'a>(
    source: &'a str,
    package_name: &'a str,
    ast: &'a SyntaxTree,
    packages: &'a [&'a PackageDeclaration],
) -> (TypedAst, Vec<Diagnostic>) {
    infer_with_transitive(source, package_name, ast, packages, &[])
}

pub fn infer_with_transitive<'a>(
    source: &'a str,
    package_name: &'a str,
    ast: &'a SyntaxTree,
    packages: &'a [&'a PackageDeclaration],
    transitive: &'a [&'a PackageDeclaration],
) -> (TypedAst, Vec<Diagnostic>) {
    match infer_with_transitive_checked(source, package_name, ast, packages, transitive) {
        Ok(result) => result,
        Err(error) => (
            TypedAst::with_package(package_name),
            error.into_diagnostics(FileId(0)),
        ),
    }
}

pub fn infer_with_transitive_checked<'a>(
    source: &'a str,
    package_name: &'a str,
    ast: &'a SyntaxTree,
    packages: &'a [&'a PackageDeclaration],
    transitive: &'a [&'a PackageDeclaration],
) -> Result<(TypedAst, Vec<Diagnostic>), CompileError> {
    infer_with_transitive_for_owner_checked(
        None,
        source,
        package_name,
        ast,
        packages,
        transitive,
        None,
        Features::BUILT,
    )
}

/// [`infer_with_transitive_checked`] with the gate of `features` lifted in
/// the place of the built ones, for the tests (D-857).
#[cfg(any(test, feature = "test-support"))]
pub fn infer_with_features<'a>(
    features: Features,
    source: &'a str,
    package_name: &'a str,
    ast: &'a SyntaxTree,
    packages: &'a [&'a PackageDeclaration],
    transitive: &'a [&'a PackageDeclaration],
) -> Result<(TypedAst, Vec<Diagnostic>), CompileError> {
    infer_with_transitive_for_owner_checked(
        None,
        source,
        package_name,
        ast,
        packages,
        transitive,
        None,
        features,
    )
}

/// Infer a script with the import access of its engine-assigned owner. Ordinary
/// scripts and external package consumers cannot import lifecycle entry points.
/// `test_modules` lets a package's test file import its package's non-entry
/// modules by relative path. The gate of `features` is lifted.
pub(crate) fn infer_with_transitive_for_owner_checked<'a>(
    owning_package: Option<&str>,
    source: &'a str,
    package_name: &'a str,
    ast: &'a SyntaxTree,
    packages: &'a [&'a PackageDeclaration],
    transitive: &'a [&'a PackageDeclaration],
    test_modules: Option<TestModules<'a>>,
    features: Features,
) -> Result<(TypedAst, Vec<Diagnostic>), CompileError> {
    crate::compile_thread::run("submilli-tsc-infer", || {
        infer_script(
            owning_package,
            source,
            package_name,
            ast,
            packages,
            transitive,
            test_modules,
            features,
        )
    })
    .unwrap_or_else(|failure| Err(failure.into()))
}

/// The non-entry modules of the package a test file belongs to, which the test
/// may import by relative path (`../src/paths`).
#[derive(Clone, Copy)]
pub(crate) struct TestModules<'a> {
    /// The test file's path in its package directory, without its extension
    /// (`tests/paths.test`). Relative imports resolve against it.
    pub(crate) importer: &'a ModulePath,
    /// The package the test belongs to, which upstream records among the
    /// typed AST's `imported_packages` for an import of its modules (the
    /// lowering's, INT-014); the owner's sight of its `finalizer` is the
    /// entry's `owning_package`, as upstream's.
    pub(crate) owner: &'a str,
    /// Keyed by path under `src/`, without the entry module.
    pub(crate) modules: &'a BTreeMap<ModulePath, TestModule>,
}

/// A non-entry module as a test sees it: a declaration named after the owning
/// package that holds the module's exports.
pub(crate) struct TestModule {
    pub(crate) declaration: PackageDeclaration,
    /// The names the module declares without exporting, which upstream's
    /// message of an import of one names (here the pin's TS2305; the hint
    /// is DIA-002's).
    pub(crate) unexported: BTreeSet<String>,
    /// The function the test's import of the module calls, where the
    /// package's load does not evaluate it (the lowering's `evaluations`).
    pub(crate) evaluation: Option<MangledName>,
}

/// `infer_with_transitive_for_owner_checked` on the calling thread: the
/// script is the program's file at [`SCRIPT_PATH`], or, for a test, at its
/// own path (`TestModules::importer`), against which its relative imports
/// name its owner's modules (`modules::TestModuleTable`); the global scope
/// shows the owner its own `finalizer` and renders the test's modules
/// (`GlobalScope::for_owner`). The test-support oracle repeats this setup
/// for a script of no test owner (`oracle::with_script_program`): a change
/// of one is a change of the other. The gate of `features` is lifted.
pub(crate) fn infer_script(
    owning_package: Option<&str>,
    source: &str,
    package_name: &str,
    ast: &SyntaxTree,
    packages: &[&PackageDeclaration],
    transitive: &[&PackageDeclaration],
    test_modules: Option<TestModules<'_>>,
    features: Features,
) -> Result<(TypedAst, Vec<Diagnostic>), CompileError> {
    let (typed_ast, diagnostics) = infer_script_structured(
        owning_package,
        source,
        package_name,
        ast,
        packages,
        transitive,
        test_modules,
        features,
    )?;
    Ok((typed_ast, crate::diagnostic::project_all(&diagnostics)))
}

/// [`infer_script`] with its diagnostics structured (`diagnostic`), before
/// their projection.
pub(crate) fn infer_script_structured(
    owning_package: Option<&str>,
    source: &str,
    package_name: &str,
    ast: &SyntaxTree,
    packages: &[&PackageDeclaration],
    transitive: &[&PackageDeclaration],
    test_modules: Option<TestModules<'_>>,
    features: Features,
) -> Result<(TypedAst, Vec<crate::diagnostic::Diagnostic>), CompileError> {
    let file = ast.file();
    ast.validate_source(source, file)
        .map_err(|error| error.into_compiler_failure(CompilerStage::Infer))?;
    // The test's modules first, as the engine's front end checks them
    // before it infers (`EngineParsedScript::infer`).
    let rendered: Vec<(&ModulePath, &PackageDeclaration)> = test_modules
        .iter()
        .flat_map(|test| test.modules.iter())
        .map(|(path, module)| (path, &module.declaration))
        .collect();
    check_declaration_types(rendered.iter().map(|(_, declaration)| *declaration))?;
    check_declaration_types(packages.iter().chain(transitive).copied())?;
    check_well_formed(package_name, packages, transitive, &rendered)?;
    let evaluations = test_modules
        .iter()
        .flat_map(|test| test.modules.iter())
        .filter_map(|(path, module)| Some((path, module.evaluation.as_ref()?)))
        .collect();
    let completed = CompletedPackages::new(packages, transitive, &rendered);
    let scope = GlobalScope::of_completed(&completed, owning_package, &rendered)?
        .with_test_evaluations(evaluations);
    let (path, importable) = match test_modules {
        None => (SCRIPT_PATH.to_string(), Modules::Script),
        Some(test) => {
            let facts = TestFacts {
                importer: test.importer.clone(),
                owner: test.owner.to_string(),
                unexported: test
                    .modules
                    .iter()
                    .filter(|(_, module)| !module.unexported.is_empty())
                    .map(|(path, module)| (path.clone(), module.unexported.clone()))
                    .collect(),
            };
            let table = TestModuleTable::new(test.importer, scope.test_module_files(), facts);
            (table.importer().to_string(), Modules::Test(table))
        }
    };
    let (typed_ast, _, diagnostics) = front_end::check(
        package_name,
        &[SourceModule {
            path: &path,
            file,
            text: ast.source(),
            edits: &[],
        }],
        None,
        &scope,
        importable,
        PackageSurface::Public,
        features,
    )?;
    Ok((typed_ast, diagnostics))
}

pub fn infer_package<'a>(
    package_name: &'a str,
    root_module: ModulePath,
    modules: Vec<(ModulePath, FileId, &'a SyntaxTree)>,
    sources: &'a Sources,
    external_packages: BTreeMap<String, PackageDeclaration>,
    transitive_packages: BTreeMap<String, PackageDeclaration>,
) -> (TypedAst, PackageDeclaration, Vec<Diagnostic>) {
    match infer_package_checked(
        package_name,
        root_module,
        modules,
        sources,
        external_packages,
        transitive_packages,
    ) {
        Ok(result) => result,
        Err(error) => (
            TypedAst::with_package(package_name),
            PackageDeclaration::with_package(package_name),
            error.into_diagnostics(FileId(0)),
        ),
    }
}

pub fn infer_package_checked<'a>(
    package_name: &'a str,
    root_module: ModulePath,
    modules: Vec<(ModulePath, FileId, &'a SyntaxTree)>,
    sources: &'a Sources,
    external_packages: BTreeMap<String, PackageDeclaration>,
    transitive_packages: BTreeMap<String, PackageDeclaration>,
) -> Result<(TypedAst, PackageDeclaration, Vec<Diagnostic>), CompileError> {
    // The caller's values move to the compile thread and drop there: a
    // deeply nested declaration type needs its stack to drop. Only when the
    // thread cannot start (the system refuses its stack or a thread) do they
    // drop on the caller's thread, where upstream always drops them; no
    // other owner could take them then.
    crate::compile_thread::run("submilli-tsc-infer", move || {
        infer_modules(
            package_name,
            &root_module,
            modules,
            (sources, &BTreeMap::new()),
            &external_packages,
            &transitive_packages,
            PackageSurface::Public,
            Features::BUILT,
        )
    })
    .unwrap_or_else(|failure| Err(failure.into()))
}

/// `infer_package_checked` on the calling thread, of the modules' texts
/// `sources`, each made of the caller's by its file's `edits` (a `config`
/// module's substitution, `package_config`; none for any other), for the
/// build `surface`, with the gate of `features` lifted. A package of no
/// root module is checked no further.
pub(crate) fn infer_modules(
    package_name: &str,
    root_module: &ModulePath,
    modules: Vec<(ModulePath, FileId, &SyntaxTree)>,
    (sources, edits): (&Sources, &BTreeMap<FileId, Vec<Edit>>),
    external_packages: &BTreeMap<String, PackageDeclaration>,
    transitive_packages: &BTreeMap<String, PackageDeclaration>,
    surface: PackageSurface,
    features: Features,
) -> Result<(TypedAst, PackageDeclaration, Vec<Diagnostic>), CompileError> {
    check_declaration_types(
        external_packages
            .values()
            .chain(transitive_packages.values()),
    )?;
    if !modules.iter().any(|(path, _, _)| path == root_module) {
        let paths: BTreeSet<&ModulePath> = modules.iter().map(|(path, _, _)| path).collect();
        let names: Vec<String> = paths
            .iter()
            .map(|path| format!("`{}`", path.as_str()))
            .collect();
        let help = if names.is_empty() {
            Vec::new()
        } else {
            vec![format!("modules in this package: {}", names.join(", "))]
        };
        return Ok(package_diagnostic(
            package_name,
            Span::at(FileId(0)),
            format!("no such root module `{}`", root_module.as_str()),
            help,
        ));
    }
    let (typed_ast, declaration, diagnostics) = infer_modules_structured(
        package_name,
        root_module,
        modules,
        (sources, edits),
        external_packages,
        transitive_packages,
        surface,
        features,
    )?;
    Ok((
        typed_ast,
        declaration,
        crate::diagnostic::project_all(&diagnostics),
    ))
}

/// [`infer_modules`] of a package that has its root module, with its
/// diagnostics structured (`diagnostic`), before their projection. The
/// caller checked the declarations' types ([`check_declaration_types`]).
pub(crate) fn infer_modules_structured(
    package_name: &str,
    root_module: &ModulePath,
    modules: Vec<(ModulePath, FileId, &SyntaxTree)>,
    (sources, edits): (&Sources, &BTreeMap<FileId, Vec<Edit>>),
    external_packages: &BTreeMap<String, PackageDeclaration>,
    transitive_packages: &BTreeMap<String, PackageDeclaration>,
    surface: PackageSurface,
    features: Features,
) -> Result<
    (
        TypedAst,
        PackageDeclaration,
        Vec<crate::diagnostic::Diagnostic>,
    ),
    CompileError,
> {
    let (typed_ast, declaration, diagnostics) = with_package_modules(
        package_name,
        &modules,
        (sources, edits),
        external_packages,
        transitive_packages,
        |modules, scope, table| {
            front_end::check(
                package_name,
                modules,
                Some(root_module),
                scope,
                Modules::Package(table),
                surface,
                features,
            )
        },
    )?;
    Ok((
        typed_ast,
        declaration.unwrap_or_else(|| PackageDeclaration::with_package(package_name)),
        diagnostics,
    ))
}

/// What the program of a package's `modules` is made of, given to `check`:
/// the modules at their program paths, the global scope of the
/// declarations, and what the modules' relative specifiers name. Shared by
/// the check and the oracle, which checks the same program in `pin` mode.
pub(crate) fn with_package_modules<T>(
    package_name: &str,
    modules: &[(ModulePath, FileId, &SyntaxTree)],
    (sources, edits): (&Sources, &BTreeMap<FileId, Vec<Edit>>),
    external_packages: &BTreeMap<String, PackageDeclaration>,
    transitive_packages: &BTreeMap<String, PackageDeclaration>,
    check: impl FnOnce(&[SourceModule<'_>], &GlobalScope<'_>, ModuleTable) -> Result<T, CompileError>,
) -> Result<T, CompileError> {
    // Upstream keys the modules by path, a later module replacing an earlier
    // one of the same path; this compiler checks them in the caller's order.
    let mut last: BTreeMap<&ModulePath, usize> = BTreeMap::new();
    for (index, (path, _, _)) in modules.iter().enumerate() {
        last.insert(path, index);
    }
    let ordered: Vec<(&ModulePath, FileId, &SyntaxTree)> = modules
        .iter()
        .enumerate()
        .filter(|(index, (path, _, _))| last.get(path) == Some(index))
        .map(|(_, (path, file, ast))| (path, *file, *ast))
        .collect();
    for (_, file, ast) in &ordered {
        if let Some(source) = sources.get(*file) {
            ast.validate_source(source.text(), *file)
                .map_err(|error| error.into_compiler_failure(CompilerStage::Infer))?;
        }
    }
    // Every module's program path, by Submilli's rules (`modules`, D-135).
    let (table, paths) = ModuleTable::package_with_paths(ordered.iter().map(|(path, _, _)| *path));
    let mut source_modules = Vec::with_capacity(ordered.len());
    for (path, (_, file, _)) in paths.iter().zip(&ordered) {
        let source = sources
            .get(*file)
            .ok_or_else(|| CompilerFailure::Internal {
                stage: CompilerStage::Infer,
                span: None,
                message: "module source is missing".into(),
            })?;
        source_modules.push(SourceModule {
            path,
            file: *file,
            text: source.text(),
            edits: edits.get(file).map_or(&[], Vec::as_slice),
        });
    }
    let packages: Vec<&PackageDeclaration> = external_packages.values().collect();
    let transitive: Vec<&PackageDeclaration> = transitive_packages.values().collect();
    check_well_formed(package_name, &packages, &transitive, &[])?;
    let completed = CompletedPackages::new(&packages, &transitive, &[]);
    let scope = GlobalScope::of_completed(&completed, None, &[])?;
    check(&source_modules, &scope, table)
}

/// The result of a package that fails before it is checked: one error at
/// `span`, `Span::at(FileId(0))` as upstream reports a missing root module.
fn package_diagnostic(
    package_name: &str,
    span: Span,
    message: String,
    help: Vec<String>,
) -> (TypedAst, PackageDeclaration, Vec<Diagnostic>) {
    (
        TypedAst::with_package(package_name),
        PackageDeclaration::with_package(package_name),
        vec![Diagnostic {
            severity: Severity::Error,
            span,
            message,
            help,
            notes: Vec::new(),
        }],
    )
}

/// Rejects a dependency declaration holding a type beyond the type limits
/// before any recursive pass reads it.
pub(crate) fn check_declaration_types<'d>(
    declarations: impl IntoIterator<Item = &'d PackageDeclaration>,
) -> Result<(), CompilerFailure> {
    for declaration in declarations {
        declaration.check_type_limits().map_err(|exceeded| {
            declaration_limit_failure(declaration.package_name.as_str(), exceeded)
        })?;
    }
    Ok(())
}

/// The failure of the package `package`'s declaration holding a type past
/// the type limits (`exceeded`), or of its measure running out of memory.
pub(crate) fn declaration_limit_failure(package: &str, exceeded: TypeTooLarge) -> CompilerFailure {
    if exceeded == TypeTooLarge::Allocation {
        return CompilerFailure::Internal {
            stage: CompilerStage::Infer,
            span: None,
            message: format!("could not validate package `{package}`: {exceeded}"),
        };
    }
    CompilerFailure::Limit {
        stage: CompilerStage::Infer,
        span: None,
        message: format!("package `{package}` declares a type beyond a compiler limit: {exceeded}"),
        help: vec!["rebuild the package with a compiler that enforces the same limits".into()],
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
mod tests;
