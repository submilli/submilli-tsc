//! The engine at the pin, as the parity tests use it: a script compiled by
//! the engine's own pipeline through this compiler's front end
//! (`compile_parsed_script` with `TscFrontEnd`'s parse: our check, then the
//! engine's Submilli rules, `capture`, `desugar` and codegen), and the
//! module run as upstream's fixture runner runs a script
//! (`crates/interpreter/tests/fixtures.rs` at the pin), with upstream's own
//! versions of wasmtime and tokio.

use std::io::Write;
use std::sync::{Arc, Mutex};

use submilli_front_end::{
    CheckedPackage, CheckedScript, CompileError, Diagnostic, FileId, FrontEnd, ModulePath,
    PackageDeclaration, PackageRequest, PackageSurface, ParsedScript, ScriptRequest,
};
use submilli_tsc::{FeaturedFrontEnd, Features};
use submilli_tsc_contract_parity::up;
use up::runtime::{
    InMemorySessionKv, StoreData, Vfs, install_runtime_host_functions, install_runtime_store_bound,
    install_tenant_limits,
};
use wasmtime::{Engine, Linker, Module};

/// `TscFrontEnd` with every feature on: these tests read what the lowering
/// does with the forms the gate rejects while a feature is off (D-857).
pub const FRONT_END: FeaturedFrontEnd = FeaturedFrontEnd(Features::ALL);

/// A run: `main`'s result, or the failure that ended the run, and what the
/// run printed on the console until then.
#[derive(Debug, PartialEq, Eq)]
pub struct Output {
    pub outcome: Result<Option<String>, String>,
    pub console: String,
}

impl Output {
    /// `main`'s result, of a run that did not fail.
    pub fn value(&self) -> Option<&str> {
        self.outcome.as_ref().ok().and_then(Option::as_deref)
    }
}

/// How far a script got: through our front end, then through the engine
/// at the pin. The stages are held apart so that a test can tell our
/// refusal of a program, which nothing excuses, from a failure of the
/// pinned engine on our tree (D-190).
#[derive(Debug, PartialEq, Eq)]
pub enum Run {
    /// Our front end reported diagnostics: the errors of a program it built
    /// no tree for, or a tree's warnings.
    Refused(String),
    /// The engine rejected our tree: its Submilli rules (an error or a
    /// warning), `capture`, `desugar` or codegen.
    Rejected(String),
    /// Upstream's engine did not load the module its codegen emitted.
    Unloaded(String),
    /// Upstream's engine loaded the module, and nothing ran it: no
    /// implementation of a caller's package exists here to run it against
    /// (`load_ours_with`).
    Loaded,
    /// The module was run.
    Ran(Output),
}

impl Run {
    /// `main`'s result, of a run that did not fail.
    pub fn value(&self) -> Option<&str> {
        match self {
            Self::Ran(output) => output.value(),
            Self::Refused(_) | Self::Rejected(_) | Self::Unloaded(_) | Self::Loaded => None,
        }
    }
}

/// The runtime of upstream's fixture runner: its default configuration,
/// its engine and the host functions linked once.
pub struct Runtime {
    config: up::RuntimeConfig,
    engine: Engine,
    linker: Linker<StoreData>,
}

impl Runtime {
    pub fn new() -> Self {
        let config = up::RuntimeConfig::default();
        let engine = config.engine_async().expect("an engine");
        let mut linker = Linker::<StoreData>::new(&engine);
        install_runtime_host_functions(&mut linker).expect("the host functions");
        Self {
            config,
            engine,
            linker,
        }
    }

    /// Whether the runtime's engine takes the compiled module `wasm`.
    pub fn loads(&self, wasm: &[u8]) -> Result<(), String> {
        Module::new(&self.engine, wasm)
            .map(|_| ())
            .map_err(|error| format!("{error:#}"))
    }

    /// Runs the compiled script as upstream's `PreparedRuntime::run` does.
    /// An `Err` is the harness's own failure, not the script's.
    pub async fn run(&self, wasm: &[u8], type_info: up::TypeInfoTable) -> Result<Run, String> {
        self.run_linked(&[], wasm, type_info).await
    }

    /// [`Self::run`] with the compiled `packages` linked first, in their
    /// order (each after those it depends on), under their package names,
    /// as upstream's fixture runner runs a script of packages
    /// (`PreparedRuntime::run_packages`). An `Err` is the harness's own
    /// failure; a package the engine does not load is the run's.
    pub async fn run_linked(
        &self,
        packages: &[&up::CompiledPackage],
        wasm: &[u8],
        type_info: up::TypeInfoTable,
    ) -> Result<Run, String> {
        struct Sink(Arc<Mutex<Vec<u8>>>);
        impl Write for Sink {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().expect("the console").write(buf)
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let failed = |error: wasmtime::Error| format!("{error:#}");
        let console = Arc::new(Mutex::new(Vec::new()));
        let mut data = StoreData::with_vfs_and_cap(
            "test-run".into(),
            Vfs::tempdir().map_err(|error| error.to_string())?,
            self.config.max_store_bytes,
        );
        data.console = Box::new(Sink(Arc::clone(&console)));
        data.session_kv = Some(Arc::new(InMemorySessionKv::default()));
        data.git = Some(up::stdlib::git::GitConfig {
            name: "Parity".into(),
            email: "parity@example.invalid".into(),
            username: None,
        });
        data.install_type_info(type_info);
        let mut store = self
            .config
            .store_async(&self.engine, data)
            .map_err(failed)?;
        install_tenant_limits(&mut store);
        let module = match Module::new(&self.engine, wasm) {
            Ok(module) => module,
            Err(error) => return Ok(Run::Unloaded(failed(error))),
        };
        let mut linker = self.linker.clone();
        install_runtime_store_bound(&mut linker, &mut store).map_err(failed)?;
        let mut modules = Vec::with_capacity(packages.len());
        for package in packages {
            match Module::new(&self.engine, &package.wasm) {
                Ok(module) => modules.push(module),
                Err(error) => return Ok(Run::Unloaded(failed(error))),
            }
        }
        let linked: Vec<up::runtime::LinkedPackageModule<'_>> = packages
            .iter()
            .zip(&modules)
            .map(|(package, module)| up::runtime::LinkedPackageModule {
                module,
                declaration: &package.declaration,
                type_info: &package.type_info,
            })
            .collect();
        if let Err(error) =
            up::runtime::install_package_modules_async(&mut linker, &mut store, &linked).await
        {
            return Ok(Run::Unloaded(failed(error)));
        }
        let _watchdog = self.config.arm_timeout(&self.engine).map_err(failed)?;
        // A failure of the script's top level or of `main` is the run's.
        let outcome = match up::instantiate_program_async(&linker, &mut store, &module).await {
            Ok(instance) => up::dispatch_main_async(&mut store, &instance)
                .await
                .map_err(failed),
            Err(error) => Err(failed(error)),
        };
        let console = String::from_utf8(console.lock().expect("the console").clone())
            .map_err(|error| error.to_string())?;
        Ok(Run::Ran(Output { outcome, console }))
    }
}

/// The core standard library the engine's callers give a script
/// (`stdlib_package_declarations()`), which a request's `stdlib` takes.
pub fn stdlib() -> Vec<PackageDeclaration> {
    up::runtime::stdlib_package_declarations()
}

/// Our parse of a script, which notes what our check gave the engine when
/// it calls the check: the diagnostics of a refusal, or none.
struct Watched {
    parsed: Box<dyn ParsedScript>,
    refused: Arc<Mutex<Option<String>>>,
}

impl ParsedScript for Watched {
    fn source(&self) -> &str {
        self.parsed.source()
    }

    fn file(&self) -> FileId {
        self.parsed.file()
    }

    fn diagnostics(&self) -> &[Diagnostic] {
        self.parsed.diagnostics()
    }

    fn imports(&self) -> Result<Vec<String>, CompileError> {
        self.parsed.imports()
    }

    fn check(self: Box<Self>, request: &ScriptRequest<'_>) -> Result<CheckedScript, CompileError> {
        let file = self.parsed.file();
        let trusted = trusts_its_guards(self.parsed.source());
        let stated: Vec<String> = stated_warnings(self.parsed.source())
            .map(String::from)
            .collect();
        let mut checked = self.parsed.check(request);
        if trusted && let Ok(checked) = &mut checked {
            checked
                .diagnostics
                .retain(|diagnostic| !is_unkept_predicate(&diagnostic.message));
        }
        // (A script's warnings are the ones it states, each once: they are
        // taken off, and any other, or a stated one not given, is a refusal.)
        let mut missing = stated;
        if let Ok(checked) = &mut checked {
            checked.diagnostics.retain(|diagnostic| {
                let given = missing.iter().position(|stated| {
                    diagnostic.severity == up::Severity::Warning && *stated == diagnostic.message
                });
                given.map(|index| missing.remove(index)).is_none()
            });
        }
        let refusal = match &checked {
            Ok(_) if !missing.is_empty() => Some(format!("no warning: {missing:?}")),
            Ok(checked) if checked.diagnostics.is_empty() => None,
            Ok(checked) => Some(messages(&checked.diagnostics)),
            Err(error) => Some(messages(&error.clone().into_diagnostics(file))),
        };
        *self.refused.lock().expect("the note") = refusal;
        checked
    }
}

/// Whether the script `source` states in its leading comment lines (`//
/// trusts its guards: <why>`) that the type guards and assertions it writes
/// stand for ones a package declares: such a declaration is trusted (D-296),
/// and the reads it narrows are typed and lowered as a script's own guard's
/// are, which the rules of rows `user-predicates`, `guard-false-branch` and
/// `assertion-predicates` hold to its body (PRF-006). Such a script runs what
/// the lowering makes of a value that is not of the type a guard says, or
/// that no test of the body proves; the rules' own errors, which publish no
/// module, are left out of its compile ([`is_unkept_predicate`]).
pub fn trusts_its_guards(source: &str) -> bool {
    source
        .lines()
        .take_while(|line| line.starts_with("//"))
        .any(|line| line.starts_with("// trusts its guards: "))
}

/// Whether the script `source` states in its leading comment lines (`//
/// checked again: <why>`) that its first check has an error of the profile's
/// that the check after it, which it is lowered from, has not (row
/// `missing-read-storage`, D-1278; row `object-assign-record-source`, D-1686).
pub fn is_checked_again(source: &str) -> bool {
    source
        .lines()
        .take_while(|line| line.starts_with("//"))
        .any(|line| line.starts_with("// checked again: "))
}

/// The warnings the script `source` states in its leading comment lines
/// (`// warns: <message>`): the check gives each and no other, and the script
/// runs (row `to-string-shape`, a warning's alone).
pub fn stated_warnings(source: &str) -> impl Iterator<Item = &str> {
    source
        .lines()
        .take_while(|line| line.starts_with("//"))
        .filter_map(|line| line.strip_prefix("// warns: "))
}

/// Whether `message` is of an error of the rows that hold a function to the
/// predicate it writes (`predicate_rules`).
fn is_unkept_predicate(message: &str) -> bool {
    ["the guard says `", "the function says `", "the predicate `"]
        .iter()
        .any(|start| message.starts_with(start))
}

fn messages(diagnostics: &[Diagnostic]) -> String {
    let messages: Vec<&str> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    format!("{messages:?}")
}

/// The engine's compile of the script `source` through our front end
/// `front_end` (every feature on, [`FRONT_END`], or the product's own,
/// `TscFrontEnd`), as a caller compiles one (`compile_parsed_script`),
/// against the runtime's declarations, `stdlib` and the caller's
/// `dependencies`: the module and its type information, or how far the
/// compile got.
pub fn compile_ours(
    front_end: &dyn FrontEnd,
    source: &str,
    filename: &str,
    stdlib: &[PackageDeclaration],
    dependencies: &[&PackageDeclaration],
) -> Result<(Vec<u8>, up::TypeInfoTable), Run> {
    let refused = Arc::new(Mutex::new(None));
    let parsed = Box::new(Watched {
        parsed: front_end.parse_script(source.to_string(), FileId(0)),
        refused: Arc::clone(&refused),
    });
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        dependencies,
        ..up::script_request(&stdlib)
    };
    let compiled = up::compile::compile_parsed_script(parsed, filename, &request);
    if let Some(ours) = refused.lock().expect("the note").take() {
        return Err(Run::Refused(ours));
    }
    match compiled {
        Ok(compiled) if compiled.warnings.is_empty() => Ok((compiled.wasm, compiled.type_info)),
        Ok(compiled) => Err(Run::Rejected(format!(
            "the engine's warnings: {}",
            messages(&compiled.warnings)
        ))),
        Err(error) => Err(Run::Rejected(format!("{error:?}"))),
    }
}

/// [`compile_ours`] of a package's test: the script `source` at the
/// path `importer` (its path in the package without its extension), which
/// sees the non-entry modules of its `owner` (compiled for its tests) and
/// imports the owner by name, as `submilli build test` compiles one.
pub fn compile_test_ours(
    front_end: &dyn FrontEnd,
    source: &str,
    importer: &ModulePath,
    stdlib: &[PackageDeclaration],
    owner: &up::CompiledPackage,
    dependencies: &[&PackageDeclaration],
) -> Result<(Vec<u8>, up::TypeInfoTable), Run> {
    let Some(surface) = &owner.test_surface else {
        return Err(Run::Rejected(
            "the package under test was not compiled for its tests".to_string(),
        ));
    };
    let refused = Arc::new(Mutex::new(None));
    let parsed = Box::new(Watched {
        parsed: front_end.parse_script(source.to_string(), FileId(0)),
        refused: Arc::clone(&refused),
    });
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = ScriptRequest {
        owner: submilli_front_end::ScriptOwner::Test(submilli_front_end::PackageTest {
            owner: &owner.declaration,
            surface,
            importer,
        }),
        dependencies,
        ..up::script_request(&stdlib)
    };
    let filename = format!("{}.ts", importer.as_str());
    let compiled = up::compile::compile_parsed_script(parsed, &filename, &request);
    if let Some(ours) = refused.lock().expect("the note").take() {
        return Err(Run::Refused(ours));
    }
    match compiled {
        Ok(compiled) if compiled.warnings.is_empty() => Ok((compiled.wasm, compiled.type_info)),
        Ok(compiled) => Err(Run::Rejected(format!(
            "the engine's warnings: {}",
            messages(&compiled.warnings)
        ))),
        Err(error) => Err(Run::Rejected(format!("{error:?}"))),
    }
}

/// The engine's compile of `source` through our front end against the
/// runtime's declarations and `stdlib`, and its run. An `Err` is the
/// harness's own failure.
pub fn run_ours(
    source: &str,
    filename: &str,
    runtime: &Runtime,
    stdlib: &[PackageDeclaration],
) -> Result<Run, String> {
    run_compiled(
        compile_ours(&FRONT_END, source, filename, stdlib, &[]),
        runtime,
    )
}

/// Runs a compiled module, or gives back how far its compile got.
fn run_compiled(
    compiled: Result<(Vec<u8>, up::TypeInfoTable), Run>,
    runtime: &Runtime,
) -> Result<Run, String> {
    run_compiled_linked(compiled, &[], runtime)
}

/// [`run_compiled`] with the compiled `packages` linked first, in their
/// order (`Runtime::run_linked`).
pub fn run_compiled_linked(
    compiled: Result<(Vec<u8>, up::TypeInfoTable), Run>,
    packages: &[&up::CompiledPackage],
    runtime: &Runtime,
) -> Result<Run, String> {
    let (wasm, type_info) = match compiled {
        Ok(compiled) => compiled,
        Err(stopped) => return Ok(stopped),
    };
    let tokio = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    tokio.block_on(runtime.run_linked(packages, &wasm, type_info))
}

/// The engine's compile of the script `source` through our front end over
/// the runtime's declarations, `stdlib` and the caller's package
/// `package`, loaded into its engine and not run: for a package whose
/// functions and values have no implementation here.
pub fn load_ours_with(
    source: &str,
    runtime: &Runtime,
    stdlib: &[PackageDeclaration],
    package: &PackageDeclaration,
) -> Run {
    match compile_ours(&FRONT_END, source, "script.ts", stdlib, &[package]) {
        Err(stopped) => stopped,
        Ok((wasm, _)) => match runtime.loads(&wasm) {
            Ok(()) => Run::Loaded,
            Err(unloaded) => Run::Unloaded(unloaded),
        },
    }
}

/// [`load_ours_with`]'s compile, and its run: for a package that declares
/// types only, of which a module imports nothing. An `Err` is the
/// harness's own failure.
pub fn run_ours_with(
    source: &str,
    runtime: &Runtime,
    stdlib: &[PackageDeclaration],
    package: &PackageDeclaration,
) -> Result<Run, String> {
    run_compiled(
        compile_ours(&FRONT_END, source, "script.ts", stdlib, &[package]),
        runtime,
    )
}

/// What a package's request holds beyond its modules and declarations:
/// its `config` module's overrides and the surface it is compiled for.
#[derive(Default)]
pub struct PackageOptions {
    pub config: Option<std::collections::BTreeMap<String, String>>,
    /// Compiled for its tests (`PackageSurface::WithTestModules`).
    pub for_tests: bool,
}

impl PackageOptions {
    fn surface(&self) -> PackageSurface {
        if self.for_tests {
            PackageSurface::WithTestModules
        } else {
            PackageSurface::Public
        }
    }
}

/// The engine's compile of the package `name` of `modules` (each a module
/// path and its source; the root module `lib`) through our front end
/// `front_end` (`compile_package_request` with it: our check, then the
/// engine's Submilli rules, `capture`, `desugar` and codegen), against the
/// runtime's declarations, `stdlib`, its `dependencies` and the
/// `transitive` declarations they name, with `options`: the compiled
/// package, or how far the compile got. The engine's warnings stop nothing.
pub fn compile_package_ours_with(
    front_end: &dyn FrontEnd,
    name: &str,
    modules: &[(ModulePath, &str)],
    stdlib: &[PackageDeclaration],
    (dependencies, transitive): (&[&PackageDeclaration], &[&PackageDeclaration]),
    options: &PackageOptions,
) -> Result<up::CompiledPackage, Run> {
    with_package_request(
        name,
        modules,
        stdlib,
        (dependencies, transitive),
        options,
        |request| {
            // Our check alone first: a refusal of ours is told apart from the
            // engine's failure on our tree.
            match front_end.check_package(request) {
                Ok(checked) if checked.diagnostics.is_empty() => {}
                Ok(checked) => return Err(Run::Refused(messages(&checked.diagnostics))),
                Err(error) => {
                    return Err(Run::Refused(messages(&error.into_diagnostics(FileId(0)))));
                }
            }
            // The engine's warnings of a package (its rules of doc comments on
            // exports) stop nothing, as upstream's fixture runner keeps them.
            up::compile::compile_package_request(front_end, request)
                .map_err(|error| Run::Rejected(format!("{error:?}")))
        },
    )
}

/// The check of the package `name` of `modules` ([`compile_package_ours_with`]'s
/// request) by `front_end` alone: what its `check_package` gives.
pub fn check_package_with(
    front_end: &dyn FrontEnd,
    name: &str,
    modules: &[(ModulePath, &str)],
    stdlib: &[PackageDeclaration],
    dependencies: &[&PackageDeclaration],
    transitive: &[&PackageDeclaration],
) -> Result<CheckedPackage, Run> {
    check_package_with_options(
        front_end,
        name,
        modules,
        stdlib,
        (dependencies, transitive),
        &PackageOptions::default(),
    )
}

/// [`check_package_with`] with `options`.
pub fn check_package_with_options(
    front_end: &dyn FrontEnd,
    name: &str,
    modules: &[(ModulePath, &str)],
    stdlib: &[PackageDeclaration],
    (dependencies, transitive): (&[&PackageDeclaration], &[&PackageDeclaration]),
    options: &PackageOptions,
) -> Result<CheckedPackage, Run> {
    with_package_request(
        name,
        modules,
        stdlib,
        (dependencies, transitive),
        options,
        |request| {
            front_end
                .check_package(request)
                .map_err(|error| Run::Refused(messages(&error.into_diagnostics(FileId(0)))))
        },
    )
}

/// Runs `then` with the engine's request of the package `name` of
/// `modules` (each a module path and its source; the root module `lib`)
/// against the runtime's declarations, `stdlib`, its `dependencies` and the
/// `transitive` declarations they name.
fn with_package_request<T>(
    name: &str,
    modules: &[(ModulePath, &str)],
    stdlib: &[PackageDeclaration],
    (dependencies, transitive): (&[&PackageDeclaration], &[&PackageDeclaration]),
    options: &PackageOptions,
    then: impl FnOnce(&PackageRequest<'_>) -> Result<T, Run>,
) -> Result<T, Run> {
    let modules: Vec<up::compile::PackageSourceModule<'_>> = modules
        .iter()
        .map(|(path, source)| up::compile::PackageSourceModule {
            path: path.clone(),
            source,
        })
        .collect();
    let sources = up::compile::package_sources(&modules)
        .map_err(|error| Run::Refused(format!("the sources: {error:?}")))?;
    let package_modules = up::compile::package_modules(&sources);
    let runtime = up::runtime_declarations();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let root = ModulePath::from("lib");
    let request = PackageRequest {
        name,
        root_module: &root,
        modules: &package_modules,
        sources: &sources,
        prelude: runtime.prelude,
        host: runtime.host,
        stdlib: &stdlib,
        dependencies,
        transitive,
        config: options.config.as_ref(),
        surface: options.surface(),
    };
    then(&request)
}
