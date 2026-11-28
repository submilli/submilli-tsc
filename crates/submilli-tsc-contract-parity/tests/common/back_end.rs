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
    CheckedScript, CompileError, Diagnostic, FileId, FrontEnd, PackageDeclaration, ParsedScript,
    ScriptRequest,
};
use submilli_tsc::TscFrontEnd;
use submilli_tsc_contract_parity::up;
use up::runtime::{
    InMemorySessionKv, StoreData, Vfs, install_runtime_host_functions, install_runtime_store_bound,
    install_tenant_limits,
};
use wasmtime::{Engine, Linker, Module};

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
        let checked = self.parsed.check(request);
        let refusal = match &checked {
            Ok(checked) if checked.diagnostics.is_empty() => None,
            Ok(checked) => Some(messages(&checked.diagnostics)),
            Err(error) => Some(messages(&error.clone().into_diagnostics(file))),
        };
        *self.refused.lock().expect("the note") = refusal;
        checked
    }
}

fn messages(diagnostics: &[Diagnostic]) -> String {
    let messages: Vec<&str> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    format!("{messages:?}")
}

/// The engine's compile of the script `source` through our front end, as
/// a caller compiles one (`compile_parsed_script`), against the runtime's
/// declarations, `stdlib` and the caller's `dependencies`: the module and
/// its type information, or how far the compile got.
pub fn compile_ours(
    source: &str,
    filename: &str,
    stdlib: &[PackageDeclaration],
    dependencies: &[&PackageDeclaration],
) -> Result<(Vec<u8>, up::TypeInfoTable), Run> {
    let refused = Arc::new(Mutex::new(None));
    let parsed = Box::new(Watched {
        parsed: TscFrontEnd.parse_script(source.to_string(), FileId(0)),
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

/// The engine's compile of `source` through our front end against the
/// runtime's declarations and `stdlib`, and its run. An `Err` is the
/// harness's own failure.
pub fn run_ours(
    source: &str,
    filename: &str,
    runtime: &Runtime,
    stdlib: &[PackageDeclaration],
) -> Result<Run, String> {
    run_compiled(compile_ours(source, filename, stdlib, &[]), runtime)
}

/// Runs a compiled module, or gives back how far its compile got.
fn run_compiled(
    compiled: Result<(Vec<u8>, up::TypeInfoTable), Run>,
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
    tokio.block_on(runtime.run(&wasm, type_info))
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
    match compile_ours(source, "script.ts", stdlib, &[package]) {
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
        compile_ours(source, "script.ts", stdlib, &[package]),
        runtime,
    )
}
