//! The exports of a package that the runtime calls itself (INT-134),
//! through upstream's back end at the pin: a package's `finalizer`, which
//! the runtime calls with a stored value its tree's `finalizer_argument`
//! checks (upstream's `invoke_finalizer_async`), and the `run` of a
//! `@functions/` package, whose tree's `function_invoke` plan codegen
//! emits as the host's entry points. (Upstream's host invocation of `run`,
//! `invoke_function_async`, takes a function set only its own front end
//! compiles, builds the arguments with an allocator of its own, and links
//! no `@functions/` package as a package, so the harness checks the entry
//! points our tree gives.)

mod common;

use std::io::Write;
use std::sync::{Arc, Mutex};

use common::back_end::{FRONT_END, PackageOptions, compile_package_ours_with, stdlib};
use common::on_big_stack;
use submilli_front_end::ModulePath;
use submilli_tsc_contract_parity::up;
use up::runtime::{
    FinalizerCall, FinalizerError, LinkedPackageModule, StoreData, Vfs, install_tenant_limits,
    invoke_finalizer_async,
};
use wasmtime::Module;

const CLEANUP: &str = "@t/cleanup";

/// Our compile of the package `name` of the root module `source`.
fn package(name: &str, source: &str) -> up::CompiledPackage {
    package_with(name, source, &[])
}

/// [`package`] of a package that depends on `dependencies`.
fn package_with(
    name: &str,
    source: &str,
    dependencies: &[&up::CompiledPackage],
) -> up::CompiledPackage {
    let modules = [(ModulePath::from("lib"), source)];
    let dependencies: Vec<&up::PackageDeclaration> = dependencies
        .iter()
        .map(|package| &package.declaration)
        .collect();
    compile_package_ours_with(
        &FRONT_END,
        name,
        &modules,
        &stdlib(),
        (&dependencies, &[]),
        &PackageOptions::default(),
    )
    .unwrap_or_else(|run| panic!("{name}: {run:?}"))
}

#[derive(Clone, Default)]
struct Console(Arc<Mutex<Vec<u8>>>);

impl Write for Console {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("the console").extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The runtime's call of the finalizer of `package` with the key `key`
/// and the stored JSON `value`: its outcome and what it printed.
fn finalize(package: &up::CompiledPackage, key: &str, value: &str) -> (Result<(), String>, String) {
    finalize_linked(&[package], key, value)
}

/// [`finalize`] of the package [`CLEANUP`] among `packages`, each after its
/// dependencies.
fn finalize_linked(
    packages: &[&up::CompiledPackage],
    key: &str,
    value: &str,
) -> (Result<(), String>, String) {
    let tokio = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    tokio.block_on(async {
        let config = up::RuntimeConfig::default();
        let engine = config.engine_async().expect("an engine");
        let console = Console::default();
        let mut data = StoreData::with_vfs("finalizer-test".into(), Vfs::tempdir().expect("a vfs"));
        data.console = Box::new(console.clone());
        let mut store = config.store_async(&engine, data).expect("a store");
        install_tenant_limits(&mut store);
        let _watchdog = config.arm_timeout(&engine).expect("a watchdog");
        let modules: Vec<Module> = packages
            .iter()
            .map(|package| Module::new(&engine, &package.wasm).expect("the module loads"))
            .collect();
        let linked: Vec<LinkedPackageModule<'_>> = packages
            .iter()
            .zip(&modules)
            .map(|(package, module)| LinkedPackageModule {
                module,
                declaration: &package.declaration,
                type_info: &package.type_info,
            })
            .collect();
        let key: Vec<u16> = key.encode_utf16().collect();
        let value: Vec<u16> = value.encode_utf16().collect();
        let call = FinalizerCall {
            package: CLEANUP,
            key: &key,
            value: &value,
        };
        let result = invoke_finalizer_async(&mut store, &linked, call)
            .await
            .map_err(|error| match error {
                FinalizerError::IncompatibleArgument(message) => format!("incompatible: {message}"),
                other => format!("{other:?}"),
            });
        let printed =
            String::from_utf8(console.0.lock().expect("the console").clone()).expect("text");
        (result, printed)
    })
}

const LEASE: &str = "export interface Lease {\n  id: string;\n  count: number;\n  tags: string[];\n}\n\nexport function finalizer(key: string, value: Lease): void {\n  console.log(`${key} ${value.id} ${value.count + 1} ${value.tags.join(\",\")}`);\n}\n";

#[test]
fn a_finalizer_receives_its_key_and_the_value_its_check_restores() {
    on_big_stack(|| {
        let package = package(CLEANUP, LEASE);
        let (result, printed) = finalize(
            &package,
            "session-1",
            r#"{"id":"r-1","count":1,"tags":["a","b"]}"#,
        );
        assert_eq!(result, Ok(()));
        assert_eq!(printed, "session-1 r-1 2 a,b\n");
    });
}

#[test]
fn a_stored_value_of_another_shape_fails_the_check_as_a_cast_does() {
    on_big_stack(|| {
        let package = package(CLEANUP, LEASE);
        let (result, printed) = finalize(&package, "k", r#"{"id":"r-1","count":"two","tags":[]}"#);
        let Err(message) = result else {
            panic!("the check passed");
        };
        assert!(message.starts_with("incompatible: "), "{message}");
        assert!(message.contains("count"), "{message}");
        assert_eq!(printed, "");
    });
}

#[test]
fn a_finalizer_of_a_primitive_gets_the_primitive() {
    on_big_stack(|| {
        let package = package(
            CLEANUP,
            "export function finalizer(key: string, value: number): void {\n  console.log(`${value + 1}`);\n}\n",
        );
        let (result, printed) = finalize(&package, "k", "41");
        assert_eq!(result, Ok(()));
        assert_eq!(printed, "42\n");
    });
}

#[test]
fn a_functions_packages_run_has_the_hosts_entry_points() {
    on_big_stack(|| {
        let package = package(
            "@functions/hello",
            "export interface Who {\n  name: string;\n}\n\nexport function run(who: Who, times: number, f: () => void): string {\n  f();\n  return who.name.repeat(times);\n}\n",
        );
        let engine = up::RuntimeConfig::default()
            .engine_async()
            .expect("an engine");
        let module = Module::new(&engine, &package.wasm).expect("the module loads");
        let exports: Vec<&str> = module.exports().map(|export| export.name()).collect();
        for name in [
            "@functions/hello#run",
            "@functions/hello#function:invoke",
            "@functions/hello#function:argument:0",
            "@functions/hello#function:argument:1",
        ] {
            assert!(exports.contains(&name), "{name} in {exports:?}");
        }
        // The function's parameter has no check: the host passes no value
        // of it.
        assert!(
            !exports.contains(&"@functions/hello#function:argument:2"),
            "{exports:?}"
        );
    });
}

/// The Wasm exports of `package`.
fn wasm_exports(package: &up::CompiledPackage) -> Vec<String> {
    let engine = up::RuntimeConfig::default()
        .engine_async()
        .expect("an engine");
    let module = Module::new(&engine, &package.wasm).expect("the module loads");
    module
        .exports()
        .map(|export| export.name().to_string())
        .collect()
}

#[test]
fn a_package_that_exports_anothers_finalizer_has_it_called() {
    // By its name, through a star, and under another name (INT-214, D-1792):
    // the value the package registered is checked as the function's
    // parameter's type.
    on_big_stack(|| {
        let other = LEASE.replace("function finalizer", "function release");
        // (A destructured value has no name of its own.)
        let destructured = "export function finalizer(key: string, { id, count, tags }: { id: string; count: number; tags: string[] }): void {\n  console.log(`${key} ${id} ${count + 1} ${tags.join(\",\")}`);\n}\n";
        for (base, source) in [
            (LEASE, "export { finalizer } from \"@t/base\";\n"),
            (LEASE, "export * from \"@t/base\";\n"),
            (destructured, "export * from \"@t/base\";\n"),
            (
                other.as_str(),
                "export { release as finalizer } from \"@t/base\";\n",
            ),
        ] {
            let base = package("@t/base", base);
            let cleanup = package_with(CLEANUP, source, &[&base]);
            let (result, printed) = finalize_linked(
                &[&base, &cleanup],
                "k",
                r#"{"id":"r-1","count":1,"tags":["a","b"]}"#,
            );
            assert_eq!(result, Ok(()), "{source}");
            assert_eq!(printed, "k r-1 2 a,b\n", "{source}");
            let (result, printed) =
                finalize_linked(&[&base, &cleanup], "k", r#"{"id":1,"count":1,"tags":[]}"#);
            let Err(message) = result else {
                panic!("the check passed: {source}");
            };
            assert!(message.starts_with("incompatible: "), "{message}");
            assert_eq!(printed, "", "{source}");
        }
    });
}

#[test]
fn a_functions_packages_run_of_another_package_has_the_hosts_entry_points() {
    // (INT-214, D-1792.)
    on_big_stack(|| {
        let base = package(
            "@t/base",
            "export interface Who {\n  name: string;\n}\n\nexport function greet(who: Who, times?: number, ...rest: string[]): string {\n  return who.name.repeat(times ?? 1) + rest.join(\"\");\n}\n",
        );
        let hello = package_with(
            "@functions/hello",
            "export { greet as run } from \"@t/base\";\n",
            &[&base],
        );
        let exports = wasm_exports(&hello);
        for name in [
            "@functions/hello#run",
            "@functions/hello#function:invoke",
            "@functions/hello#function:argument:0",
            "@functions/hello#function:argument:1",
            "@functions/hello#function:argument:2",
        ] {
            assert!(
                exports.iter().any(|export| export == name),
                "{name} in {exports:?}"
            );
        }
    });
}

#[test]
fn a_run_or_a_finalizer_exported_as_a_type_alone_is_no_entry() {
    // As upstream's `a_type_only_run_is_not_a_run_export` holds of its
    // functions' compile (INT-214): the runtime finds no value of the name.
    on_big_stack(|| {
        let hello = package(
            "@functions/hello",
            "function run(n: number): number {\n  return n;\n}\n\nfunction finalizer(key: string, value: number): void {}\n\nexport type { run, finalizer };\n",
        );
        for name in ["run", "finalizer"] {
            assert!(hello.declaration.values.contains_key(name), "{name}");
            assert!(hello.declaration.exported_value(name).is_none(), "{name}");
        }
        let exports = wasm_exports(&hello);
        for name in ["run", "finalizer", "function:invoke"] {
            let name = format!("@functions/hello#{name}");
            assert!(!exports.contains(&name), "{name} in {exports:?}");
        }
    });
}
