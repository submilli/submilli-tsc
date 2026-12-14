//! This compiler as the engine's front end (D-224): [`TscFrontEnd`], an
//! implementation of the `FrontEnd` trait of upstream's crate
//! `submilli-front-end` at the contract pin, and its `ParsedScript`.
//!
//! A front end parses and type-checks; the engine runs Submilli's rules on
//! the tree it returns and decides what each import is (D-225). So a parse
//! reports its syntax diagnostics and the module specifiers the script
//! references, and a check returns the `TypedAst` with every diagnostic,
//! errors included (INT-026): the tree of a program with errors is whole,
//! its placeholders where an error is, and only fit to compile when no
//! diagnostic is an error, as the trait says. `Err` is left for what has
//! no tree: a parse with a syntax error, of which TypeScript checks
//! nothing (D-235), a limit, an internal failure. A package's check gives
//! its tree and its declaration (INT-007), and `Err` for a package of no
//! root module, as upstream's front end does.
//!
//! Each step runs whole on a compile thread behind the one panic backstop
//! (`compile_thread`), as the trait promises: callers need not size stacks,
//! and nothing of a request is copied or walked on theirs.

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
use submilli_front_end::source::{SourceError, is_relative_specifier};
use submilli_front_end::{
    CheckedPackage, CheckedScript, Diagnostic, FileId, FrontEnd, InternalModuleExports, ModulePath,
    PackageDeclaration, PackageModule, PackageRequest, PackageTest, ParsedScript, ScriptRequest,
    Severity, Sources, Span,
};

use crate::features::Features;
use crate::front_end::has_errors;
use crate::package_config;
use crate::sources::Edit;
use crate::syntax_tree::SyntaxTree;
use crate::typechecker::infer::{
    TestModule, TestModules, check_declaration_types, infer_modules, infer_script,
};

/// This compiler's front end: the pin's checker in `submilli` mode over the
/// declarations a request supplies, and the lowering to the `TypedAst`,
/// with the Cargo features it was built with (`Features::BUILT`, O-48).
#[derive(Clone, Copy, Debug, Default)]
pub struct TscFrontEnd;

impl FrontEnd for TscFrontEnd {
    fn parse_script(&self, source: String, file: FileId) -> Box<dyn ParsedScript> {
        Box::new(TscParsedScript::parse(source, file, Features::BUILT))
    }

    fn check_package(&self, request: &PackageRequest<'_>) -> Result<CheckedPackage, CompileError> {
        check_package(request, Features::BUILT)
    }
}

/// [`TscFrontEnd`] with the features `0` in the place of the built ones,
/// for the tests (D-857): a test of the lowering checks with every
/// feature on, a test of the gate with the features it names. No product
/// path has it: the API keeps upstream's signatures (O-48).
#[cfg(any(test, feature = "test-support"))]
#[derive(Clone, Copy, Debug)]
pub struct FeaturedFrontEnd(pub Features);

#[cfg(any(test, feature = "test-support"))]
impl FrontEnd for FeaturedFrontEnd {
    fn parse_script(&self, source: String, file: FileId) -> Box<dyn ParsedScript> {
        Box::new(TscParsedScript::parse(source, file, self.0))
    }

    fn check_package(&self, request: &PackageRequest<'_>) -> Result<CheckedPackage, CompileError> {
        check_package(request, self.0)
    }
}

/// A script [`TscFrontEnd`] parsed: the tree, or the failure that stopped
/// the parse, which the check returns again.
#[derive(Debug)]
struct TscParsedScript {
    source: String,
    file: FileId,
    tree: Result<SyntaxTree, CompileError>,
    /// The syntax diagnostics, or a failed parse's diagnostics with its
    /// failure among them (`CompileError::into_diagnostics`).
    diagnostics: Vec<Diagnostic>,
    /// The features its check lifts the gate of.
    features: Features,
}

impl TscParsedScript {
    fn parse(source: String, file: FileId, features: Features) -> Self {
        let (tree, diagnostics) = match SyntaxTree::parse(&source, file) {
            Ok((tree, diagnostics)) => (Ok(tree), diagnostics),
            Err(error) => {
                let diagnostics = error.clone().into_diagnostics(file);
                (Err(error), diagnostics)
            }
        };
        Self {
            source,
            file,
            tree,
            diagnostics,
            features,
        }
    }
}

impl ParsedScript for TscParsedScript {
    fn source(&self) -> &str {
        &self.source
    }

    fn file(&self) -> FileId {
        self.file
    }

    fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Each non-relative specifier the script references, once, in source
    /// order; none for a parse that failed, which has no tree.
    fn imports(&self) -> Result<Vec<String>, CompileError> {
        let Ok(tree) = &self.tree else {
            return Ok(Vec::new());
        };
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        Ok(tree
            .imports()
            .iter()
            .filter(|specifier| !is_relative_specifier(specifier) && seen.insert(specifier))
            .cloned()
            .collect())
    }

    /// The whole check runs on a compile thread: the test modules a
    /// request's surface becomes are built and dropped there, as the
    /// engine's front end builds them on its compiler thread. A program
    /// with errors is its tree with every diagnostic (INT-026); one with a
    /// syntax error has none (D-235).
    fn check(self: Box<Self>, request: &ScriptRequest<'_>) -> Result<CheckedScript, CompileError> {
        let Self {
            source,
            tree,
            diagnostics: syntax,
            features,
            ..
        } = *self;
        let tree = tree?;
        crate::compile_thread::run("submilli-tsc-check", || {
            check_script(&source, &tree, syntax, request, features)
        })
        .unwrap_or_else(|failure| Err(failure.into()))
    }
}

/// [`ParsedScript::check`] on the calling thread, after the parse's `syntax`
/// diagnostics, with the gate of `features` lifted.
fn check_script(
    source: &str,
    tree: &SyntaxTree,
    syntax: Vec<Diagnostic>,
    request: &ScriptRequest<'_>,
    features: Features,
) -> Result<CheckedScript, CompileError> {
    let test = request.owner.test();
    let modules: BTreeMap<_, TestModule> = test
        .map(|test| {
            test.surface
                .modules
                .iter()
                .map(|(path, exports)| Ok((path.clone(), test_module(test.owner, exports)?)))
                .collect::<Result<_, CompilerFailure>>()
        })
        .transpose()
        .map_err(|failure| CompileError::from(failure).with_prior_diagnostics(&syntax))?
        .unwrap_or_default();
    let test_modules = test.map(
        |PackageTest {
             owner, importer, ..
         }| TestModules {
            importer,
            owner: &owner.package_name,
            modules: &modules,
        },
    );
    let importable = script_importable(request);
    let (typed_ast, inferred) = infer_script(
        request.owner.package(),
        source,
        submilli_front_end::mangle::USER_PACKAGE,
        tree,
        &importable,
        request.transitive,
        test_modules,
        features,
    )
    .map_err(|error| error.with_prior_diagnostics(&syntax))?;
    // TypeScript checks nothing of a program with a syntax error: it has
    // no tree (D-235).
    let syntax_error = has_errors(&syntax);
    let mut diagnostics = syntax;
    diagnostics.extend(inferred);
    if syntax_error {
        return Err(diagnostics.into());
    }
    Ok(CheckedScript {
        typed_ast,
        diagnostics,
    })
}

/// What a script may import, in upstream's order (`script_importable` and
/// `script_declarations` of the engine's front end): the prelude's, the
/// host's and the stdlib's declarations, its dependencies, the MCP
/// packages, and for a test the package under test when no dependency is
/// it. The prelude and the host packages among them are global
/// (`global_scope`).
pub(crate) fn script_importable<'a>(request: &ScriptRequest<'a>) -> Vec<&'a PackageDeclaration> {
    let mut importable: Vec<&PackageDeclaration> = request
        .prelude
        .iter()
        .chain(request.host)
        .chain(request.stdlib)
        .chain(request.dependencies)
        .chain(request.mcp)
        .copied()
        .collect();
    if let Some(test) = request.owner.test()
        && !request
            .dependencies
            .iter()
            .chain(request.mcp)
            .any(|declaration| declaration.package_name == test.owner.package_name)
    {
        importable.push(test.owner);
    }
    importable
}

/// A non-entry module's exports as a declaration named after its package,
/// so a test binds them as it binds a package's (upstream's `test_module`),
/// checked against the type limits before its shapes are derived: a type
/// past them would make `refresh_shapes` walk it whole.
fn test_module(
    owner: &PackageDeclaration,
    exports: &InternalModuleExports,
) -> Result<TestModule, CompilerFailure> {
    let mut declaration = PackageDeclaration::with_package(owner.package_name.clone());
    declaration.values = exports.values.clone();
    declaration.types = exports.types.clone();
    check_declaration_types([&declaration])?;
    declaration.refresh_shapes();
    Ok(TestModule {
        declaration,
        unexported: exports.unexported.clone(),
    })
}

/// [`FrontEnd::check_package`]: each module parsed, then the package checked
/// against what it may import by name (the stdlib's, the prelude's, the
/// host's and its dependencies' declarations, a dependency winning over a
/// runtime package of its name) and the transitive declarations it may not
/// import, as the engine's front end reads a request: the package's tree
/// and declaration (INT-007) with its TypeScript diagnostics and, beside
/// them, never instead of them (INT-026), the lowering's errors. A syntax
/// error, or a package of no root module, gives `Err` with the errors, as
/// upstream's front end does. The gate of `features` is lifted.
fn check_package(
    request: &PackageRequest<'_>,
    features: Features,
) -> Result<CheckedPackage, CompileError> {
    crate::compile_thread::run("submilli-tsc-check", || {
        check_package_here(request, features)
    })
    .unwrap_or_else(|failure| Err(failure.into()))
}

/// [`check_package`] on the calling thread. The request's declarations are
/// checked against the type limits before anything copies them (the
/// engine's front end checks a package's dependencies and transitive
/// declarations so, "before cloning them into the inference registries").
fn check_package_here(
    request: &PackageRequest<'_>,
    features: Features,
) -> Result<CheckedPackage, CompileError> {
    // The install-time overrides of a package of no `config` module name no
    // parameter (`package_config`, as upstream's front end checks them
    // first).
    if let Some(config) = request.config
        && !request
            .modules
            .iter()
            .any(|module| module.path.as_str() == package_config::CONFIG_MODULE)
    {
        package_config::check_without_module(config, FileId(0))?;
    }
    let mut diagnostics = Vec::new();
    let mut trees = Vec::with_capacity(request.modules.len());
    // The texts of the `config` module with the overrides substituted, and
    // the edits that made them.
    let mut substituted: BTreeMap<FileId, String> = BTreeMap::new();
    let mut edits: BTreeMap<FileId, Vec<Edit>> = BTreeMap::new();
    for module in request.modules {
        let source = request.sources.get(module.file).ok_or_else(|| {
            CompileError::from(
                SourceError::UnknownFile { file: module.file }
                    .into_compiler_failure(CompilerStage::Parse),
            )
            .with_prior_diagnostics(&diagnostics)
        })?;
        let mut text = source.text();
        if let Some(config) = request.config
            && module.path.as_str() == package_config::CONFIG_MODULE
        {
            let (written, made_by) = package_config::substituted(text, module.file, config)
                .map_err(|error| error.with_prior_diagnostics(&diagnostics))?;
            edits.insert(module.file, made_by);
            text = substituted.entry(module.file).or_insert(written).as_str();
        }
        // (Each diagnostic of a substituted text at the author's place.)
        let made_by = edits.get(&module.file).map_or(&[][..], Vec::as_slice);
        let (tree, mut parsed) = crate::front_end::parse_edited(text, module.file, made_by)
            .map_err(|error| error.with_prior_diagnostics(&diagnostics))?;
        diagnostics.append(&mut parsed);
        trees.push((module, tree));
    }
    if has_errors(&diagnostics) {
        return Err(diagnostics.into());
    }
    // A module whose path holds the mangled names' separator would give a
    // declaration of it a name another module's can take (upstream's
    // `mod:<package>#<module>#<name>`): refused, and nothing is lowered.
    let separated: Vec<Diagnostic> = request
        .modules
        .iter()
        .filter(|module| {
            module
                .path
                .as_str()
                .contains(submilli_front_end::mangle::SEP)
        })
        .map(|module| module_path_not_lowered(module.path.as_str(), module.file))
        .collect();
    if !separated.is_empty() {
        diagnostics.extend(separated);
        return Err(diagnostics.into());
    }
    check_declaration_types(
        request
            .dependencies
            .iter()
            .chain(request.transitive)
            .chain(request.stdlib)
            .chain(request.prelude)
            .chain(request.host)
            .copied(),
    )
    .map_err(|failure| CompileError::from(failure).with_prior_diagnostics(&diagnostics))?;
    let mut importable: BTreeMap<String, PackageDeclaration> = BTreeMap::new();
    for declaration in request
        .stdlib
        .iter()
        .chain(request.prelude)
        .chain(request.host)
        .chain(request.dependencies)
    {
        importable.insert(declaration.package_name.clone(), (*declaration).clone());
    }
    let transitive: BTreeMap<String, PackageDeclaration> = request
        .transitive
        .iter()
        .filter(|declaration| !importable.contains_key(&declaration.package_name))
        .map(|declaration| (declaration.package_name.clone(), (*declaration).clone()))
        .collect();
    let modules = trees
        .iter()
        .map(|(PackageModule { path, file }, tree)| ((*path).clone(), *file, tree))
        .collect();
    // The sources the package is checked from: the request's, with the
    // `config` module's text substituted.
    let rebuilt = with_texts(request.sources, &substituted)
        .map_err(|error| error.with_prior_diagnostics(&diagnostics))?;
    let sources = rebuilt.as_ref().unwrap_or(request.sources);
    let (typed_ast, declaration, mut checked) = infer_modules(
        request.name,
        request.root_module,
        modules,
        (sources, &edits),
        &importable,
        &transitive,
        request.surface,
        features,
    )
    .map_err(|error| error.with_prior_diagnostics(&diagnostics))?;
    diagnostics.append(&mut checked);
    // A package of no root module is checked no further (upstream's
    // `Inferred::Stopped`): its errors are the result.
    if !request
        .modules
        .iter()
        .any(|module| module.path == request.root_module)
    {
        return Err(diagnostics.into());
    }
    Ok(CheckedPackage {
        typed_ast,
        declaration,
        diagnostics,
    })
}

/// The STC0025 error of a package's module of the path `path`, which
/// holds the separator of the mangled names (`#`), at the start of its
/// file `file`: upstream's names of a module's declarations
/// (`mod:<package>#<module>#<name>`) would let two declarations share a
/// name (CD-040 proposed a form that cannot; the operator rejected it for
/// now, D-727, until upstream decides SUB-2639; owner INT-137).
fn module_path_not_lowered(path: &str, file: FileId) -> Diagnostic {
    Diagnostic {
        severity: Severity::Error,
        span: Span::at(file),
        message: format!(
            "this compiler cannot lower the module `{path}`, whose path holds `#`, to the runtime's typed AST yet"
        ),
        help: vec![
            "a package's mangled names separate the module's path from its names by `#`, so a declaration of a module whose path holds one could take another's name (CD-040, which proposed a form that cannot, is rejected for now, D-727; owner INT-137): rename the module's file without `#`"
                .to_string(),
        ],
        notes: Vec::new(),
    }
}

/// `sources` with the text of each file of `texts` replaced, under the
/// same ids; `None` for none.
///
/// # Errors
///
/// A source error of the new texts (a file past the limits).
fn with_texts(
    sources: &Sources,
    texts: &BTreeMap<FileId, String>,
) -> Result<Option<Sources>, CompileError> {
    if texts.is_empty() {
        return Ok(None);
    }
    let mut rebuilt = Sources::new();
    for (file, source) in sources.iter() {
        let text = texts.get(&file).map_or(source.text(), String::as_str);
        let added = rebuilt.add(source.path.clone(), text).map_err(|error| {
            CompileError::from(error.into_compiler_failure(CompilerStage::Parse))
        })?;
        // (Ids are given in order, so each is the request's.)
        if added != file {
            return Err(CompileError::from(CompilerFailure::Internal {
                stage: CompilerStage::Parse,
                span: Some(Span::at(file)),
                message: "the sources of a package are not numbered in order".to_string(),
            }));
        }
    }
    Ok(Some(rebuilt))
}
