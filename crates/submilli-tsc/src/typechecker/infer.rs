//! The runtime's inference entry points (`typechecker/infer/mod.rs` of
//! upstream `submilli-engine` at the contract pin): `infer`,
//! `infer_with_transitive`, `infer_with_transitive_checked`, `infer_package`
//! and `infer_package_checked`, with upstream's signatures except CD-001
//! (approved: they take this compiler's `SyntaxTree` where upstream takes
//! `&Ast`), and the crate-private `check_declaration_types`.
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
//! `ModulePath` (`modules`, INT-003), and until INT-007 a package's
//! declaration is the empty one of its name.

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

use submilli_tsc_contract::compiler_error::{CompileError, CompilerFailure, CompilerStage};
use submilli_tsc_contract::type_size::TypeTooLarge;
use submilli_tsc_contract::{
    Diagnostic, FileId, ModulePath, PackageDeclaration, Severity, Sources, Span, TypedAst,
};

use crate::front_end::{self, SCRIPT_PATH, SourceModule};
use crate::global_scope::GlobalScope;
use crate::modules::ModuleTable;
use crate::syntax_tree::SyntaxTree;

pub use submilli_tsc_contract::typechecker::infer::narrowing;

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
    crate::compile_thread::run("submilli-tsc-infer", CompilerStage::Infer, || {
        infer_script(source, package_name, ast, packages, transitive)
    })
    .unwrap_or_else(|failure| Err(failure.into()))
}

/// `infer_with_transitive_checked` on the calling thread.
pub(crate) fn infer_script(
    source: &str,
    package_name: &str,
    ast: &SyntaxTree,
    packages: &[&PackageDeclaration],
    transitive: &[&PackageDeclaration],
) -> Result<(TypedAst, Vec<Diagnostic>), CompileError> {
    let file = ast.file();
    ast.validate_source(source, file)
        .map_err(|error| error.into_compiler_failure(CompilerStage::Infer))?;
    check_declaration_types(packages.iter().chain(transitive).copied())?;
    let scope = GlobalScope::new(packages, transitive)?;
    front_end::check(
        package_name,
        &[SourceModule {
            path: SCRIPT_PATH,
            file,
            text: ast.source(),
        }],
        &[],
        &scope,
        ModuleTable::default(),
    )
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
    crate::compile_thread::run("submilli-tsc-infer", CompilerStage::Infer, move || {
        infer_modules(
            package_name,
            &root_module,
            modules,
            sources,
            &external_packages,
            &transitive_packages,
        )
    })
    .unwrap_or_else(|failure| Err(failure.into()))
}

/// `infer_package_checked` on the calling thread.
fn infer_modules(
    package_name: &str,
    root_module: &ModulePath,
    modules: Vec<(ModulePath, FileId, &SyntaxTree)>,
    sources: &Sources,
    external_packages: &BTreeMap<String, PackageDeclaration>,
    transitive_packages: &BTreeMap<String, PackageDeclaration>,
) -> Result<(TypedAst, PackageDeclaration, Vec<Diagnostic>), CompileError> {
    check_declaration_types(
        external_packages
            .values()
            .chain(transitive_packages.values()),
    )?;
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
    if !last.contains_key(root_module) {
        let names: Vec<String> = last
            .keys()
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
        });
    }
    let internal_modules: Vec<&ModulePath> = ordered
        .iter()
        .map(|(path, _, _)| *path)
        .filter(|path| *path != root_module)
        .collect();
    let packages: Vec<&PackageDeclaration> = external_packages.values().collect();
    let transitive: Vec<&PackageDeclaration> = transitive_packages.values().collect();
    let scope = GlobalScope::new(&packages, &transitive)?;
    let (typed_ast, diagnostics) = front_end::check(
        package_name,
        &source_modules,
        &internal_modules,
        &scope,
        table,
    )?;
    Ok((
        typed_ast,
        PackageDeclaration::with_package(package_name),
        diagnostics,
    ))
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
            if exceeded == TypeTooLarge::Allocation {
                return CompilerFailure::Internal {
                    stage: CompilerStage::Infer,
                    span: None,
                    message: format!(
                        "could not validate package `{}`: {exceeded}",
                        declaration.package_name
                    ),
                };
            }
            CompilerFailure::Limit {
                stage: CompilerStage::Infer,
                span: None,
                message: format!(
                    "package `{}` declares a type beyond a compiler limit: {exceeded}",
                    declaration.package_name
                ),
                help: vec![
                    "rebuild the package with a compiler that enforces the same limits".into(),
                ],
            }
        })?;
    }
    Ok(())
}
