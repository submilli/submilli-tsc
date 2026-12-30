//! The engine as upstream's runners see it: `submilli_engine` with its
//! compile calls swapped for the same calls through the front end under
//! test ([`with_front_end`]). Everything else a runner names is the
//! engine's own, by the glob: an item declared here hides the engine's of
//! its name.
//!
//! A swapped call builds the request upstream's own function of that name
//! builds (`crates/interpreter/src/compile.rs` at the pin) and gives it to
//! the engine's entry point that takes a front end, so the engine's
//! Submilli rules, its back end and its run stay in the case. Where
//! upstream's runner infers on its own syntax tree (`infer`,
//! `infer_package`), the calls that build the tree do nothing and the
//! inference checks from the source.
//!
//! Every call records what it reported ([`Compile`]). A case that expects
//! diagnostics holds ours to upstream's by place, not by wording (D-1004):
//! upstream's front end runs the case first, and where a call of ours
//! reports at the same places ([`agree`]), the runner reads upstream's
//! words for them ([`Expected`]). So the runner's own checks (the wording,
//! the count, the run) decide the case unchanged.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::convert::Infallible;

pub use submilli_engine::*;

use submilli_engine::compile::{compile_package_request, compile_parsed_script, package_modules};
use submilli_engine::typechecker::rules::{check_package_submilli, check_script_submilli};
use submilli_tsc::TscFrontEnd;
use submilli_tsc::diagnostic::Diagnostic as Structured;
use submilli_tsc::oracle;

/// The front end a case compiles through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Through {
    Ours,
    Upstream,
}

impl Through {
    fn front_end(self) -> &'static dyn FrontEnd {
        match self {
            Self::Ours => &TscFrontEnd,
            Self::Upstream => &EngineFrontEnd,
        }
    }
}

/// Where a diagnostic is reported: the file, by its path, and the line its
/// span starts on (0 for one of no file, such as a limit's).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    pub file: String,
    pub line: u32,
}

/// A diagnostic a compile call reported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reported {
    pub error: bool,
    pub place: Place,
    pub message: String,
    /// The code of one of ours (`TS2322`, `STC0025`), and the
    /// `docs/divergences.md` row of a Submilli rule's; `None` for one of
    /// upstream's front end and of the engine's own rules and limits.
    pub code: Option<String>,
    pub rule: Option<&'static str>,
}

/// A compile call: what it reported of its files, each a path and a text,
/// and the program it compiled of them, which TypeScript at the pin checks too ([`Compile::pin_reports`]).
#[derive(Clone, Debug)]
pub struct Compile {
    pub reported: Vec<Reported>,
    files: Vec<(String, String)>,
    program: Program,
}

/// What a compile call compiles its sources as, with what a caller gives it
/// beside the runtime's declarations and the standard library's.
#[derive(Clone, Debug)]
enum Program {
    /// The one file, a script, with the packages it may import.
    Script {
        dependencies: Vec<PackageDeclaration>,
        mcps: Vec<PackageDeclaration>,
    },
    Package {
        name: String,
        root: ModulePath,
        modules: Vec<(ModulePath, FileId)>,
        dependencies: Vec<PackageDeclaration>,
        transitive: Vec<PackageDeclaration>,
    },
}

impl Program {
    fn script(request: &ScriptRequest<'_>) -> Self {
        Self::Script {
            dependencies: owned(request.dependencies),
            mcps: owned(request.mcp),
        }
    }

    fn package(request: &PackageRequest<'_>) -> Self {
        Self::Package {
            name: request.name.to_string(),
            root: request.root_module.clone(),
            modules: request
                .modules
                .iter()
                .map(|module| (module.path.clone(), module.file))
                .collect(),
            dependencies: owned(request.dependencies),
            transitive: owned(request.transitive),
        }
    }
}

fn owned(declarations: &[&PackageDeclaration]) -> Vec<PackageDeclaration> {
    declarations.iter().copied().cloned().collect()
}

/// What a case that states diagnostics holds ours to: upstream's
/// diagnostics of each call, in the case's order.
#[derive(Clone, Debug)]
pub struct Expected {
    pub calls: Vec<Vec<Diagnostic>>,
    /// Whether the case states its warnings too (`expect-warning`,
    /// `expect-error-count`, a snapshot), not only its errors.
    pub warnings: bool,
}

struct Case {
    through: Through,
    expected: Option<Expected>,
    compiles: Vec<Compile>,
    /// The diagnostics each call gave its runner.
    given: Vec<Vec<Diagnostic>>,
    called: bool,
}

thread_local! {
    /// The case the thread runs: upstream's runners take no front end, so
    /// the swapped calls read it here.
    static CASE: RefCell<Option<Case>> = const { RefCell::new(None) };
}

/// What the compile calls of a case did.
#[derive(Debug, Default)]
pub struct Calls {
    pub compiles: Vec<Compile>,
    pub given: Vec<Vec<Diagnostic>>,
    /// Whether any was made, one that panicked too.
    pub called: bool,
}

/// Runs `case` on this thread with its compile calls through `through`,
/// held to `expected`: what it returns, or the message of its panic, and
/// what its calls did.
pub fn with_front_end<T>(
    through: Through,
    expected: Option<Expected>,
    case: impl FnOnce() -> T,
) -> (Result<T, String>, Calls) {
    CASE.set(Some(Case {
        through,
        expected,
        compiles: Vec::new(),
        given: Vec::new(),
        called: false,
    }));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(case));
    let case = CASE.take().expect("the case this thread runs");
    let result = result.map_err(|panic| {
        panic
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_string()))
            .unwrap_or_else(|| "a panic with no message".to_string())
    });
    (
        result,
        Calls {
            compiles: case.compiles,
            given: case.given,
            called: case.called,
        },
    )
}

/// The front end a swapped call compiles through.
fn through() -> Through {
    CASE.with_borrow_mut(|case| {
        let case = case.as_mut().expect("a case runs");
        case.called = true;
        case.through
    })
}

/// Whether ours and upstream's are the same errors, and the same warnings
/// where the case states them: as many at each place, in any order and in
/// any words. A construct we refuse as not lowered yet (STC0025) and an
/// internal failure are no answer to the program, so they agree with
/// nothing.
pub fn agree(ours: &[Reported], upstream: &[Reported], warnings: bool) -> bool {
    let places = |reported: &[Reported], error: bool| {
        let mut places: Vec<Place> = reported
            .iter()
            .filter(|one| one.error == error)
            .map(|one| one.place.clone())
            .collect();
        places.sort();
        places
    };
    !ours.iter().any(Reported::answers_nothing)
        && places(ours, true) == places(upstream, true)
        && (!warnings || places(ours, false) == places(upstream, false))
}

impl Reported {
    /// Whether it is our refusal of a construct the lowering does not reach
    /// yet.
    pub fn is_refusal(&self) -> bool {
        self.code.as_deref() == Some("STC0025")
    }

    /// Whether it says nothing of the program: a refusal, or a failure of
    /// the compiler or the engine themselves, whose place is no file's, as a
    /// limit's is.
    pub fn answers_nothing(&self) -> bool {
        self.is_refusal() || self.message.starts_with("internal compiler failure")
    }

    fn of(diagnostic: &Diagnostic, sources: &Sources, structured: &[Structured]) -> Self {
        let place = match sources.get(diagnostic.span.file) {
            Some(file) => Place {
                file: file.path.as_str().to_string(),
                line: file
                    .line_index()
                    .line_col(diagnostic.span.start)
                    .map_or(0, |(line, _)| line),
            },
            None => Place {
                file: String::new(),
                line: 0,
            },
        };
        let ours = structured
            .iter()
            .find(|one| one.span == diagnostic.span && one.message == diagnostic.message);
        Self {
            error: diagnostic.severity == Severity::Error,
            place,
            message: diagnostic.message.clone(),
            code: ours.map(|one| one.code.to_string()),
            rule: ours.and_then(|one| one.rule),
        }
    }
}

/// Records a call that reported `diagnostics` over `sources`, and returns
/// what its runner reads: upstream's words for them where they agree with
/// what the case expects of the call, and the diagnostics themselves
/// otherwise.
fn report(
    diagnostics: Vec<Diagnostic>,
    sources: &Sources,
    structured: impl FnOnce() -> Vec<Structured>,
    program: impl FnOnce() -> Program,
) -> Vec<Diagnostic> {
    let structured = if through() == Through::Ours && !diagnostics.is_empty() {
        structured()
    } else {
        Vec::new()
    };
    let record = |diagnostics: &[Diagnostic]| -> Vec<Reported> {
        diagnostics
            .iter()
            .map(|one| Reported::of(one, sources, &structured))
            .collect()
    };
    let reported = record(&diagnostics);
    CASE.with_borrow_mut(|case| {
        let case = case.as_mut().expect("a case runs");
        let upstream = case.expected.as_ref().and_then(|expected| {
            let call = expected.calls.get(case.compiles.len())?;
            agree(&reported, &record(call), expected.warnings).then(|| call.clone())
        });
        case.compiles.push(Compile {
            reported,
            files: sources
                .iter()
                .map(|(_, file)| (file.path.as_str().to_string(), file.text().to_string()))
                .collect(),
            program: program(),
        });
        let given = upstream.unwrap_or(diagnostics);
        case.given.push(given.clone());
        given
    })
}

/// The structured form of what our check of the script `source` reported.
fn structured_script(source: &str, file: FileId, request: &ScriptRequest<'_>) -> Vec<Structured> {
    let mut structured = oracle::syntax_errors(source, file).unwrap_or_default();
    if structured.is_empty() {
        structured = oracle::check_submilli(source, request)
            .ok()
            .flatten()
            .unwrap_or_default();
    }
    structured
}

/// The structured form of what our check of the package `request` reported.
fn structured_package(request: &PackageRequest<'_>) -> Vec<Structured> {
    let mut structured: Vec<Structured> = request
        .sources
        .iter()
        .flat_map(|(file, source)| oracle::syntax_errors(source.text(), file).unwrap_or_default())
        .collect();
    if structured.is_empty() {
        structured = oracle::check_submilli_package(request)
            .ok()
            .flatten()
            .unwrap_or_default();
    }
    structured
}

impl Compile {
    /// A call that reported `reported`, of an empty script.
    #[cfg(test)]
    pub fn reporting(reported: Vec<Reported>) -> Self {
        Self {
            reported,
            ..Self::of_script("")
        }
    }

    /// A call of the script `source`, as the file `case`, which reported
    /// nothing.
    #[cfg(test)]
    pub fn of_script(source: &str) -> Self {
        Self {
            reported: Vec::new(),
            files: vec![("case".to_string(), source.to_string())],
            program: Program::script(&script_request(&[])),
        }
    }

    /// The codes and places of what TypeScript at the pin (`pin` mode, with
    /// the product's options and global scope) reports of the call's
    /// program: its files' syntax errors, or where they have none the errors
    /// of its check.
    pub fn pin_reports(&self) -> Vec<(String, Place)> {
        // (In the call's order, which gives each file its id.)
        let mut sources = Sources::new();
        for (path, text) in &self.files {
            sources
                .add(path.as_str(), text)
                .expect("a source the call read");
        }
        let mut structured: Vec<Structured> = sources
            .iter()
            .flat_map(|(file, source)| {
                oracle::syntax_errors(source.text(), file).expect("a parse at the pin")
            })
            .collect();
        if structured.is_empty() {
            structured = self.pin_check(&sources);
        }
        structured
            .iter()
            .map(|one| {
                let place = Reported::of(&one.project(), &sources, &[]).place;
                (one.code.to_string(), place)
            })
            .collect()
    }

    /// The errors of the pin's check of the call's program; none where it
    /// has no program to check.
    fn pin_check(&self, sources: &Sources) -> Vec<Structured> {
        let stdlib = runtime::stdlib_package_declarations();
        let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
        match &self.program {
            Program::Script { dependencies, mcps } => {
                let (_, source) = sources.iter().next().expect("a script's source");
                let request = ScriptRequest {
                    dependencies: &dependencies.iter().collect::<Vec<_>>(),
                    mcp: &mcps.iter().collect::<Vec<_>>(),
                    ..script_request(&stdlib)
                };
                oracle::check_pin_structured(source.text(), &request).expect("a check at the pin")
            }
            Program::Package {
                name,
                root,
                modules,
                dependencies,
                transitive,
            } => {
                let runtime = runtime_declarations();
                let modules: Vec<PackageModule<'_>> = modules
                    .iter()
                    .map(|(path, file)| PackageModule { path, file: *file })
                    .collect();
                let request = PackageRequest {
                    name,
                    root_module: root,
                    modules: &modules,
                    sources,
                    prelude: runtime.prelude,
                    host: runtime.host,
                    stdlib: &stdlib,
                    dependencies: &dependencies.iter().collect::<Vec<_>>(),
                    transitive: &transitive.iter().collect::<Vec<_>>(),
                    config: None,
                    surface: PackageSurface::Public,
                };
                oracle::check_pin_package_structured(&request)
                    .expect("a check at the pin")
                    .expect("a package of a root module and no syntax error")
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The compile calls of upstream's runners.

/// [`submilli_engine::compile_script`] through the case's front end.
pub fn compile_script(
    source: &str,
    filename: &str,
    file: FileId,
    packages: &[&PackageDeclaration],
    mcps: &[&PackageDeclaration],
) -> Result<CompiledScript, Vec<Diagnostic>> {
    let stdlib = runtime::stdlib_package_declarations();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        dependencies: packages,
        mcp: mcps,
        ..script_request(&stdlib)
    };
    let parsed = through().front_end().parse_script(source.to_owned(), file);
    let compiled = compile_parsed_script(parsed, filename, &request);
    // (Every script of the runners is their file 0.)
    let (sources, _) = Sources::single(filename, source).expect("a script's source");
    let report = |diagnostics| {
        report(
            diagnostics,
            &sources,
            || structured_script(source, file, &request),
            || Program::script(&request),
        )
    };
    match compiled {
        Ok(mut compiled) => {
            compiled.warnings = report(std::mem::take(&mut compiled.warnings));
            Ok(compiled)
        }
        Err(error) => Err(report(error.into_diagnostics(file))),
    }
}

/// [`submilli_engine::compile_package_with_transitive`] through the case's
/// front end.
pub fn compile_package_with_transitive(
    package_name: &str,
    root_module: ModulePath,
    modules: &[PackageSourceModule<'_>],
    dependencies: &[&PackageDeclaration],
    transitive: &[&PackageDeclaration],
) -> Result<CompiledPackage, Vec<Diagnostic>> {
    let stdlib = Stdlib::core().package_declarations();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let sources = submilli_engine::compile::package_sources(modules)
        .map_err(|error| error.into_diagnostics(FileId(0)))?;
    let runtime = runtime_declarations();
    let request = PackageRequest {
        name: package_name,
        root_module: &root_module,
        modules: &package_modules(&sources),
        sources: &sources,
        prelude: runtime.prelude,
        host: runtime.host,
        stdlib: &stdlib,
        dependencies,
        transitive,
        config: Some(&BTreeMap::new()),
        surface: PackageSurface::Public,
    };
    let compiled = compile_package_request(through().front_end(), &request);
    let report = |diagnostics| {
        report(
            diagnostics,
            &sources,
            || structured_package(&request),
            || Program::package(&request),
        )
    };
    match compiled {
        Ok(mut compiled) => {
            compiled.warnings = report(std::mem::take(&mut compiled.warnings));
            Ok(compiled)
        }
        Err(error) => Err(report(error.into_diagnostics(FileId(0)))),
    }
}

/// [`submilli_engine::infer_package`] through the case's front end: its
/// check, then the engine's Submilli rules, as upstream's runs both. The
/// modules are read from `sources`. The runners' `external` declarations
/// are the runtime's and the standard library's.
pub fn infer_package(
    package_name: &str,
    root_module: ModulePath,
    modules: Vec<(ModulePath, FileId, &Ast)>,
    sources: &Sources,
    external: BTreeMap<String, PackageDeclaration>,
    transitive: BTreeMap<String, PackageDeclaration>,
) -> (TypedAst, PackageDeclaration, Vec<Diagnostic>) {
    let stdlib = runtime::stdlib_package_declarations();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let runtime = runtime_declarations();
    assert!(
        transitive.is_empty()
            && external.len() == stdlib.len() + runtime.prelude.len() + runtime.host.len(),
        "a package of no dependency"
    );
    let modules: Vec<PackageModule<'_>> = modules
        .iter()
        .map(|(path, file, _)| PackageModule { path, file: *file })
        .collect();
    let request = PackageRequest {
        name: package_name,
        root_module: &root_module,
        modules: &modules,
        sources,
        prelude: runtime.prelude,
        host: runtime.host,
        stdlib: &stdlib,
        dependencies: &[],
        transitive: &[],
        config: None,
        surface: PackageSurface::Public,
    };
    let (typed_ast, declaration, diagnostics) = check_package(&request);
    let diagnostics = report(
        diagnostics,
        sources,
        || structured_package(&request),
        || Program::package(&request),
    );
    (typed_ast, declaration, diagnostics)
}

/// The check of the package `request`: the front end's, then the engine's
/// Submilli rules over the tree it gives.
fn check_package(request: &PackageRequest<'_>) -> (TypedAst, PackageDeclaration, Vec<Diagnostic>) {
    let failed = |error: CompileError| {
        (
            TypedAst::with_package(request.name),
            PackageDeclaration::with_package(request.name),
            error.into_diagnostics(FileId(0)),
        )
    };
    match through().front_end().check_package(request) {
        Ok(CheckedPackage {
            typed_ast,
            declaration,
            mut diagnostics,
        }) => match check_package_submilli(&typed_ast, &declaration, &runtime_of(request)) {
            Ok(rules) => {
                diagnostics.extend(rules);
                (typed_ast, declaration, diagnostics)
            }
            Err(error) => failed(error.with_prior_diagnostics(&diagnostics)),
        },
        Err(error) => failed(error),
    }
}

/// [`submilli_engine::typecheck_to_typed_ast`] through the case's front
/// end.
pub fn typecheck_to_typed_ast(source: &str, file: FileId) -> (TypedAst, Vec<Diagnostic>) {
    let stdlib = runtime::stdlib_package_declarations();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = script_request(&stdlib);
    let (typed_ast, diagnostics) = if through() == Through::Upstream {
        submilli_engine::typecheck_to_typed_ast(source, file)
    } else {
        check_script(source, file, &request)
    };
    let (sources, _) = Sources::single("case", source).expect("a case's source");
    let diagnostics = report(
        diagnostics,
        &sources,
        || structured_script(source, file, &request),
        || Program::script(&request),
    );
    (typed_ast, diagnostics)
}

/// [`submilli_engine::typecheck_package_to_typed_ast`] through the case's
/// front end.
pub fn typecheck_package_to_typed_ast(
    package_name: &str,
    root_module: ModulePath,
    modules: &[PackageSourceModule<'_>],
) -> (TypedAst, Vec<Diagnostic>) {
    let stdlib = runtime::stdlib_package_declarations();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let sources = submilli_engine::compile::package_sources(modules).expect("a case's sources");
    let runtime = runtime_declarations();
    let request = PackageRequest {
        name: package_name,
        root_module: &root_module,
        modules: &package_modules(&sources),
        sources: &sources,
        prelude: runtime.prelude,
        host: runtime.host,
        stdlib: &stdlib,
        dependencies: &[],
        transitive: &[],
        config: None,
        surface: PackageSurface::Public,
    };
    let (typed_ast, diagnostics) = if through() == Through::Upstream {
        submilli_engine::typecheck_package_to_typed_ast(package_name, root_module.clone(), modules)
    } else {
        let (typed_ast, _, diagnostics) = check_package(&request);
        (typed_ast, diagnostics)
    };
    let diagnostics = report(
        diagnostics,
        &sources,
        || structured_package(&request),
        || Program::package(&request),
    );
    (typed_ast, diagnostics)
}

/// What the rules of a package or a script of no dependency resolve its
/// types against: the runtime's declarations and the standard library's.
fn runtime_of<'a>(request: &PackageRequest<'a>) -> Vec<&'a PackageDeclaration> {
    request
        .prelude
        .iter()
        .chain(request.host)
        .chain(request.stdlib)
        .copied()
        .collect()
}

/// The check of the script `source`: the front end's, then the engine's
/// Submilli rules over the tree it gives.
fn check_script(
    source: &str,
    file: FileId,
    request: &ScriptRequest<'_>,
) -> (TypedAst, Vec<Diagnostic>) {
    let parsed = through().front_end().parse_script(source.to_owned(), file);
    let dependencies: Vec<&PackageDeclaration> = request
        .prelude
        .iter()
        .chain(request.host)
        .chain(request.stdlib)
        .copied()
        .collect();
    let checked = parsed.check(request).and_then(|checked| {
        let mut diagnostics = checked.diagnostics;
        let rules = check_script_submilli(&checked.typed_ast, &dependencies)
            .map_err(|error| error.with_prior_diagnostics(&diagnostics))?;
        diagnostics.extend(rules);
        Ok((checked.typed_ast, diagnostics))
    });
    checked.unwrap_or_else(|error| (TypedAst::new(), error.into_diagnostics(file)))
}

// ---------------------------------------------------------------------------
// The phases the snapshot runners and the multi-module fixtures call one by
// one. The check of a source is all in the inference.

/// Upstream's lexer: nothing is lexed apart from the check.
pub struct Asi(FileId);

impl Asi {
    pub fn new(_source: &str, file: FileId) -> Self {
        Self(file)
    }

    pub fn next_token(&mut self) -> Token {
        Token {
            kind: TokenKind::Eof,
            span: Span::at(self.0),
            leading_doc: None,
        }
    }

    pub fn into_diagnostics(self) -> Vec<Diagnostic> {
        Vec::new()
    }
}

/// Upstream's syntax tree: the source its check reads is the caller's.
pub struct Ast;

pub fn parse(_source: &str, _tokens: Vec<Token>, _file: FileId) -> (Ast, Vec<Diagnostic>) {
    (Ast, Vec::new())
}

pub fn lower_patterns(ast: Ast) -> Result<Ast, Infallible> {
    Ok(ast)
}

/// The inference of a snapshot's script, with the engine's Submilli rules,
/// which its next call ([`check`]) has then run. A script with a syntax
/// error gets no further, as the snapshots' renderer stops there.
pub fn infer(
    source: &str,
    package_name: &str,
    _ast: &Ast,
    _packages: &[&PackageDeclaration],
) -> (TypedAst, Vec<Diagnostic>) {
    assert_eq!(package_name, "main", "a snapshot's script");
    let file = FileId(0);
    let request = script_request(&[]);
    let parsed = through().front_end().parse_script(source.to_owned(), file);
    let (typed_ast, diagnostics) = if parsed.has_errors() {
        (TypedAst::new(), parsed.diagnostics().to_vec())
    } else {
        check_script(source, file, &request)
    };
    let (sources, _) = Sources::single("script", source).expect("a snapshot's source");
    let diagnostics = report(
        diagnostics,
        &sources,
        || structured_script(source, file, &request),
        || Program::script(&request),
    );
    (typed_ast, diagnostics)
}

/// The rules over a snapshot's tree: [`infer`] ran them.
pub fn check(_typed_ast: &TypedAst) -> Result<Vec<Diagnostic>, CompileError> {
    Ok(Vec::new())
}

/// The snapshot tests' `insta`: the rendered diagnostics against the
/// snapshot file upstream keeps for the test.
pub mod insta {
    use std::cell::RefCell;

    macro_rules! assert_snapshot {
        ($rendered:expr) => {
            crate::engine::insta::hold(&$rendered)
        };
    }
    pub(crate) use assert_snapshot;

    thread_local! {
        /// The snapshot of the test the thread runs.
        static SNAPSHOT: RefCell<Option<String>> = const { RefCell::new(None) };
        /// How the rendered text of the test differs from its snapshot.
        static DIFFERENCE: RefCell<Option<String>> = const { RefCell::new(None) };
    }

    /// Runs `test`, whose `assert_snapshot!` reads `snapshot`, the text of
    /// its `.snap` file: how what it renders differs from it.
    pub fn against(snapshot: Option<String>, test: fn()) -> Result<(), String> {
        SNAPSHOT.set(snapshot);
        DIFFERENCE.set(None);
        test();
        assert!(SNAPSHOT.take().is_none(), "the test reads its snapshot");
        DIFFERENCE.take().map_or(Ok(()), Err)
    }

    pub fn hold(rendered: &str) {
        let snapshot = SNAPSHOT.take().expect("the test's snapshot");
        // The file's text after its front matter, between two `---` lines.
        let expected = snapshot
            .strip_prefix("---\n")
            .and_then(|rest| rest.split_once("\n---\n"))
            .map(|(_, text)| text)
            .expect("a snapshot's front matter");
        if blocks(expected) != blocks(rendered) {
            DIFFERENCE.set(Some(format!("expected:\n{expected}\nactual:\n{rendered}")));
        }
    }

    /// The rendered diagnostics, sorted: the rules of the engine's front
    /// end run before the engine's own here, and beside them in upstream's
    /// snapshots.
    fn blocks(rendered: &str) -> Vec<&str> {
        let mut blocks: Vec<&str> = rendered.trim().split("\n---").map(str::trim).collect();
        blocks.sort_unstable();
        blocks
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(error: bool, file: &str, line: u32, code: &str) -> Reported {
        Reported {
            error,
            place: Place {
                file: file.to_string(),
                line,
            },
            message: String::new(),
            code: Some(code.to_string()),
            rule: None,
        }
    }

    #[test]
    fn diagnostics_agree_by_place_and_number_whatever_their_order_and_words() {
        let error = |line| one(true, "a", line, "TS2322");
        assert!(agree(&[error(2), error(1)], &[error(1), error(2)], true));
        assert!(agree(&[], &[], true));
        assert!(!agree(&[error(1)], &[error(1), error(1)], false));
        assert!(!agree(&[error(1), error(1)], &[error(1)], false));
        assert!(!agree(&[error(1)], &[error(2)], false));
        assert!(!agree(&[error(1)], &[one(true, "b", 1, "TS2322")], false));
        assert!(!agree(&[], &[error(1)], false));
    }

    #[test]
    fn warnings_agree_only_where_the_case_states_them() {
        let error = one(true, "a", 1, "TS2322");
        let warning = one(false, "a", 1, "STC0006");
        let both = [error.clone(), warning.clone()];
        assert!(agree(&both, std::slice::from_ref(&error), false));
        assert!(!agree(&both, std::slice::from_ref(&error), true));
        // A warning is no error at its place.
        assert!(!agree(&[warning], &[error], false));
    }

    #[test]
    fn a_refusal_agrees_with_nothing() {
        let refusal = one(true, "a", 1, "STC0025");
        let error = one(true, "a", 1, "TS2322");
        assert!(!agree(std::slice::from_ref(&refusal), &[error], false));
    }

    #[test]
    fn an_internal_failure_agrees_with_nothing() {
        let of_no_file = |message: &str| Reported {
            message: message.to_string(),
            code: None,
            ..one(true, "", 0, "")
        };
        let limit = of_no_file("the program needs more than 65536 checks");
        // What the engine says of a tree its back end cannot take.
        let error = CompileError::from(CompilerFailure::Internal {
            stage: CompilerStage::Codegen,
            span: None,
            message: "a bug".to_string(),
        });
        let failure = of_no_file(&error.into_diagnostics(FileId(0))[0].message);
        let upstream = std::slice::from_ref(&limit);
        assert!(agree(upstream, upstream, false));
        assert!(!agree(&[failure], upstream, false));
    }

    const MISTYPED: &str = "function main(): void {\n  const n: number = \"a\";\n}\n";

    fn compile(through: Through, expected: Option<Expected>, source: &str) -> Calls {
        let (result, calls) = with_front_end(through, expected, || {
            compile_script(source, "case", FileId(0), &[], &[])
                .map(|_| ())
                .map_err(|diagnostics| diagnostics.len())
        });
        assert_eq!(result, Ok(Err(1)));
        calls
    }

    #[test]
    fn a_call_compiles_through_the_cases_front_end() {
        let ours = compile(Through::Ours, None, MISTYPED);
        let reported = &ours.compiles[0].reported;
        assert_eq!(reported.len(), 1);
        assert_eq!(reported[0].code.as_deref(), Some("TS2322"));
        assert_eq!(reported[0].place.line, 2);
        let upstream = compile(Through::Upstream, None, MISTYPED);
        assert_eq!(upstream.compiles[0].reported[0].code, None);
    }

    #[test]
    fn a_packages_diagnostics_have_their_codes_and_rows() {
        let reported = |lib: &str| {
            let modules =
                [("index", "export const n: number = 1;\n"), ("lib", lib)].map(|(path, source)| {
                    PackageSourceModule {
                        path: ModulePath::from(path),
                        source,
                    }
                });
            let (result, calls) = with_front_end(Through::Ours, None, || {
                let root = ModulePath::from("index");
                compile_package_with_transitive("/pack", root, &modules, &[], &[]).is_err()
            });
            assert_eq!(result, Ok(true));
            let errors = calls.compiles[0].reported.iter().filter(|one| one.error);
            let found: Vec<_> = errors
                .map(|one| (one.code.clone(), one.rule, one.place.line))
                .collect();
            found
        };
        let code = |code: &str| Some(code.to_string());
        assert_eq!(
            reported("const a: number = \"a\";\n"),
            [(code("TS2322"), None, 1)]
        );
        assert_eq!(
            reported("const a: number[] = [];\nconst b: (number | string)[] = a;\n"),
            [(code("TS2322"), Some("array-invariance"), 2)]
        );
        // A syntax error, which stops the check, of the pin's parser.
        assert_eq!(
            reported("const a: number = ;\n"),
            [(code("TS1109"), None, 1)]
        );
    }

    #[test]
    fn a_call_that_agrees_gives_its_runner_upstreams_words() {
        let upstream = compile(Through::Upstream, None, MISTYPED);
        let expected = |calls: &Calls| {
            Some(Expected {
                calls: calls.given.clone(),
                warnings: true,
            })
        };
        let agreeing = compile(Through::Ours, expected(&upstream), MISTYPED);
        assert_eq!(agreeing.given, upstream.given);
        // (The messages are both TypeScript's since 0.6.8, SUB-2691: the
        // help tells them apart.)
        let ours = compile(Through::Ours, None, MISTYPED);
        assert_ne!(ours.given, upstream.given);
        // Errors at other lines keep our words, as does a call the case
        // expects nothing of.
        let mut above = expected(&upstream).expect("upstream's");
        above.calls[0][0].span = Span::at(FileId(0));
        let differing = compile(Through::Ours, Some(above), MISTYPED);
        assert_eq!(differing.given, ours.given);
        let unexpected = compile(Through::Ours, expected(&Calls::default()), MISTYPED);
        assert_eq!(unexpected.given, ours.given);
    }

    #[test]
    fn a_panic_is_the_cases_failure() {
        let (result, _) = with_front_end(Through::Ours, None, || {
            assert!(MISTYPED.is_empty(), "a bug");
        });
        assert_eq!(result, Err("a bug".to_string()));
        // The next case of the thread starts anew.
        assert_eq!(compile(Through::Ours, None, MISTYPED).compiles.len(), 1);
    }

    /// The codes TypeScript reports of a call's files, with their lines.
    fn pin_codes(compile: &Compile) -> Vec<(String, u32)> {
        let reports = compile.pin_reports();
        reports
            .into_iter()
            .map(|(code, place)| (code, place.line))
            .collect()
    }

    #[test]
    fn typescript_reports_a_scripts_errors_or_its_syntax_errors() {
        let reports = |source: &str| pin_codes(&Compile::of_script(source));
        let found = |code: &str, line| (code.to_string(), line);
        assert_eq!(reports(MISTYPED), [found("TS2322", 2)]);
        let unfinished = "function main(): void {\n  const n = ;\n}\nconst s: number = \"a\";\n";
        assert_eq!(reports(unfinished), [found("TS1109", 2)]);
        // A Submilli rule's error is none of TypeScript's.
        let invariance = "const a: number[] = [1];\nconst b: (number | string)[] = a;\n";
        assert_eq!(reports(invariance), []);
    }

    #[test]
    fn typescript_reports_a_packages_errors_and_a_scripts_against_it() {
        let root = ModulePath::from("index");
        let compile_package = |lib: &str| {
            let modules = [
                (
                    "index",
                    "import { n } from \"./lib\";\nexport const m = n;\n",
                ),
                ("lib", lib),
            ]
            .map(|(path, source)| PackageSourceModule {
                path: ModulePath::from(path),
                source,
            });
            with_front_end(Through::Ours, None, || {
                compile_package_with_transitive("/pack", root.clone(), &modules, &[], &[])
                    .map(|compiled| compiled.declaration)
                    .map_err(|errors| errors.len())
            })
        };
        let (_, calls) = compile_package("export const n: number = \"a\";\n");
        let reports = calls.compiles[0].pin_reports();
        assert_eq!(
            reports,
            [(
                "TS2322".to_string(),
                calls.compiles[0].reported[0].place.clone()
            )]
        );

        // A script of it: its import names what it exports.
        let (declaration, _) = compile_package("export const n: number = 1;\n");
        let declaration = declaration.expect("no panic").expect("a package");
        let script = "import { m } from \"/pack\";\nconst s: string = m;\n";
        let (_, calls) = with_front_end(Through::Ours, None, || {
            compile_script(script, "case", FileId(0), &[&declaration], &[]).is_err()
        });
        assert_eq!(pin_codes(&calls.compiles[0]), [("TS2322".to_string(), 2)]);
    }

    #[test]
    fn a_snapshot_is_held_whatever_the_order_of_its_diagnostics() {
        let file = |text: &str| Some(format!("---\nsource: x\n---\n{text}\n"));
        let test = || insta::assert_snapshot!("one\n---\ntwo");
        assert_eq!(insta::against(file("one\n---\ntwo"), test), Ok(()));
        assert_eq!(insta::against(file("two\n---\none"), test), Ok(()));
        assert!(insta::against(file("one"), test).is_err());
        // A test that asserts no snapshot has no file.
        assert_eq!(insta::against(None, || {}), Ok(()));
    }
}
