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

/// What a run printed: `main`'s result and the console.
#[derive(Debug, PartialEq, Eq)]
pub struct Output {
    pub value: Option<String>,
    pub console: String,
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

    /// Runs the compiled script as upstream's `PreparedRuntime::run` does.
    pub async fn run(&self, wasm: &[u8], type_info: up::TypeInfoTable) -> Result<Output, String> {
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
        let module = Module::new(&self.engine, wasm).map_err(failed)?;
        let mut linker = self.linker.clone();
        install_runtime_store_bound(&mut linker, &mut store).map_err(failed)?;
        let instance = linker
            .instantiate_async(&mut store, &module)
            .await
            .map_err(failed)?;
        let _watchdog = self.config.arm_timeout(&self.engine).map_err(failed)?;
        let value = up::dispatch_main_async(&mut store, &instance)
            .await
            .map_err(failed)?;
        let console = String::from_utf8(console.lock().expect("the console").clone())
            .map_err(|error| error.to_string())?;
        Ok(Output { value, console })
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
fn compile_ours(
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

/// Our compile of `source` through upstream's back end, and its run.
pub fn run_ours(
    source: &str,
    filename: &str,
    runtime: &Runtime,
    dependencies: &[up::PackageDeclaration],
) -> Result<Output, String> {
    let (ours, our_diagnostics) = submilli_tsc::typecheck_to_typed_ast(source, ours::FileId(0));
    if !our_diagnostics.is_empty() {
        return Err(format!("our front end reports {our_diagnostics:#?}"));
    }
    let (wasm, type_info) = compile_ours(source, filename, ours.to_upstream(), dependencies)?;
    let tokio = tokio::runtime::Builder::new_current_thread()
        .build()
        .map_err(|error| error.to_string())?;
    tokio.block_on(runtime.run(&wasm, type_info))
}
