//! Upstream's back end at the pin, as the parity tests use it: our typed
//! AST through `capture`, `desugar` and `codegen_with_type_info`, and the
//! module run as upstream's fixture runner runs a script
//! (`crates/interpreter/tests/fixtures.rs` at the pin), with upstream's own
//! versions of wasmtime and tokio.

use std::io::Write;
use std::sync::{Arc, Mutex};

use submilli_tsc_contract_parity::{Mirror, ours, up};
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

/// How far a script got: through our front end, then through upstream's
/// back end at the pin. The stages are held apart so that a test can tell
/// our refusal of a program, which nothing excuses, from a failure of the
/// pinned back end on our tree (D-190).
#[derive(Debug, PartialEq, Eq)]
pub enum Run {
    /// Our front end reported diagnostics, and built no tree.
    Refused(String),
    /// Upstream's `capture`, `desugar` or `codegen` rejected our tree.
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

/// The declarations upstream's codegen links a script against
/// (`compile_parsed_script`): prelude, host, internal and stdlib.
pub fn dependencies() -> Vec<up::PackageDeclaration> {
    let (prelude, host, internal) = up::runtime::prelude::cached_runtime_package_declarations();
    prelude
        .iter()
        .chain(host)
        .chain(internal)
        .cloned()
        .chain(up::runtime::stdlib_package_declarations())
        .collect()
}

/// Our typed AST of `source`, through upstream's back end.
pub fn compile_ours(
    source: &str,
    filename: &str,
    typed_ast: up::TypedAst,
    dependencies: &[up::PackageDeclaration],
) -> Result<(Vec<u8>, up::TypeInfoTable), String> {
    let file = up::FileId(0);
    let captured = up::capture(typed_ast).map_err(|failure| format!("capture: {failure:?}"))?;
    let desugared =
        up::desugar(captured, file).map_err(|failure| format!("desugar: {failure:?}"))?;
    let dependencies: Vec<&up::PackageDeclaration> = dependencies.iter().collect();
    let generated =
        up::codegen::codegen_with_type_info(source, filename, file, &desugared, &dependencies)
            .map_err(|failure| format!("codegen: {failure:?}"))?;
    Ok((generated.wasm, generated.type_info))
}

/// Our compile of `source` through upstream's back end, and its run. An
/// `Err` is the harness's own failure.
pub fn run_ours(
    source: &str,
    filename: &str,
    runtime: &Runtime,
    dependencies: &[up::PackageDeclaration],
) -> Result<Run, String> {
    let (ours, our_diagnostics) = submilli_tsc::typecheck_to_typed_ast(source, ours::FileId(0));
    if !our_diagnostics.is_empty() {
        return Ok(Run::Refused(format!("{our_diagnostics:#?}")));
    }
    let (wasm, type_info) = match compile_ours(source, filename, ours.to_upstream(), dependencies) {
        Ok(compiled) => compiled,
        Err(rejected) => return Ok(Run::Rejected(rejected)),
    };
    let tokio = tokio::runtime::Builder::new_current_thread()
        .build()
        .map_err(|error| error.to_string())?;
    tokio.block_on(runtime.run(&wasm, type_info))
}

/// The runtime's declarations as ours: the global scope of a script
/// compiled over a caller's packages (`load_ours_with`).
pub fn runtime_declarations() -> Vec<ours::PackageDeclaration> {
    let (prelude, host, _) = up::runtime::prelude::cached_runtime_package_declarations();
    prelude
        .iter()
        .chain(host)
        .cloned()
        .chain(up::runtime::stdlib_package_declarations())
        .map(Mirror::from_upstream)
        .collect()
}

/// Our compile of the script `source` over the runtime's declarations
/// (`declarations`, [`runtime_declarations`]) and the caller's package
/// `package`, through upstream's back end: the module and its type
/// information, or how far the compile got (a script that does not parse
/// or check is our refusal).
fn compile_ours_with(
    source: &str,
    declarations: &[ours::PackageDeclaration],
    package: &ours::PackageDeclaration,
) -> Result<(Vec<u8>, up::TypeInfoTable), Run> {
    let tree = match submilli_tsc::SyntaxTree::parse(source, ours::FileId(0)) {
        Ok((tree, diagnostics)) if diagnostics.is_empty() => tree,
        Ok((_, diagnostics)) => {
            let messages: Vec<&str> = diagnostics
                .iter()
                .map(|diagnostic| diagnostic.message.as_str())
                .collect();
            return Err(Run::Refused(format!("{messages:?}")));
        }
        Err(error) => return Err(Run::Refused(format!("{error:?}"))),
    };
    let packages: Vec<&ours::PackageDeclaration> = declarations.iter().chain([package]).collect();
    let inferred = submilli_tsc::typechecker::infer::infer_with_transitive_checked(
        source,
        "main",
        &tree,
        &packages,
        &[],
    );
    let typed_ast = match inferred {
        Ok((typed_ast, diagnostics)) if diagnostics.is_empty() => typed_ast,
        Ok((_, diagnostics)) => {
            let messages: Vec<&str> = diagnostics
                .iter()
                .map(|diagnostic| diagnostic.message.as_str())
                .collect();
            return Err(Run::Refused(format!("{messages:?}")));
        }
        Err(error) => return Err(Run::Refused(format!("{error:?}"))),
    };
    let mut linked = dependencies();
    linked.push(package.clone().to_upstream());
    compile_ours(source, "script.ts", typed_ast.to_upstream(), &linked).map_err(Run::Rejected)
}

/// Our compile of the script `source` over the runtime's declarations and
/// the caller's package `package`, through upstream's back end and into
/// its engine. The module is loaded and not run: for a package whose
/// functions and values have no implementation here.
pub fn load_ours_with(
    source: &str,
    runtime: &Runtime,
    declarations: &[ours::PackageDeclaration],
    package: &ours::PackageDeclaration,
) -> Run {
    match compile_ours_with(source, declarations, package) {
        Err(stopped) => stopped,
        Ok((wasm, _)) => match runtime.loads(&wasm) {
            Ok(()) => Run::Loaded,
            Err(unloaded) => Run::Unloaded(unloaded),
        },
    }
}

/// Our compile of the script `source` over the runtime's declarations and
/// the caller's package `package`, through upstream's back end, and its
/// run: for a package that declares types only, of which a module imports
/// nothing. An `Err` is the harness's own failure.
pub fn run_ours_with(
    source: &str,
    runtime: &Runtime,
    declarations: &[ours::PackageDeclaration],
    package: &ours::PackageDeclaration,
) -> Result<Run, String> {
    let (wasm, type_info) = match compile_ours_with(source, declarations, package) {
        Ok(compiled) => compiled,
        Err(stopped) => return Ok(stopped),
    };
    let tokio = tokio::runtime::Builder::new_current_thread()
        .build()
        .map_err(|error| error.to_string())?;
    tokio.block_on(runtime.run(&wasm, type_info))
}
