//! The engine compiling through this compiler (INT-018, D-224, D-225):
//! `TscFrontEnd` passed where a caller passes the engine's own front end,
//! to the engine's script and package entry points at the pin. Our check
//! gives the tree, and the engine runs Submilli's rules on it: a script
//! without `main` is the engine's error; one TypeScript rejects is ours
//! alone, as the engine's rules do not run without a tree.

mod common;

use common::on_big_stack;
use submilli_front_end::{
    CompileError, Diagnostic, FileId, FrontEnd, ModulePath, PackageDeclaration, PackageRequest,
    PackageSurface, Severity, Span,
};
use submilli_tsc::TscFrontEnd;
use submilli_tsc_contract_parity::up;

/// The engine's script request against the runtime's declarations and the
/// core standard library, as its callers make one.
fn with_request<T>(work: impl FnOnce(&submilli_front_end::ScriptRequest<'_>) -> T) -> T {
    let stdlib = up::runtime::stdlib_package_declarations();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    work(&up::script_request(&stdlib))
}

/// `compile_parsed_script` of `source` through `TscFrontEnd`.
fn compile(source: &str) -> Result<up::CompiledScript, CompileError> {
    let source = source.to_string();
    on_big_stack(move || {
        with_request(|request| {
            up::compile::compile_parsed_script(
                TscFrontEnd.parse_script(source, FileId(0)),
                "script.ts",
                request,
            )
        })
    })
}

fn messages(diagnostics: &[Diagnostic]) -> Vec<&str> {
    diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect()
}

#[test]
fn the_engine_runs_its_submilli_rules_on_our_tree() {
    // `main-required` is the engine's rule (D-225): our check accepts the
    // TypeScript, and the engine reports the missing entry point on our
    // tree, as on its own front end's.
    let source = "const n: number = 1;\nconsole.log(n);\n";
    with_request(|request| {
        let checked = TscFrontEnd
            .parse_script(source.to_string(), FileId(0))
            .check(request)
            .unwrap();
        assert_eq!(checked.diagnostics, []);
    });
    let ours = compile(source).unwrap_err();
    let engines = on_big_stack(|| {
        with_request(|request| {
            up::compile::compile_parsed_script(
                up::EngineFrontEnd.parse_script(source.to_string(), FileId(0)),
                "script.ts",
                request,
            )
            .unwrap_err()
        })
    });
    assert_eq!(ours, engines);
    assert_eq!(
        ours.diagnostics,
        [Diagnostic {
            severity: Severity::Error,
            span: Span::at(FileId(0)),
            message: "missing `main` function".to_string(),
            help: vec!["add an entry point: `function main(): void { … }`".to_string()],
            notes: Vec::new(),
        }]
    );
    // `check_parsed_script`, what `submilli check` runs, reports it too.
    let checked = on_big_stack(|| {
        with_request(|request| {
            up::compile::check_parsed_script(
                TscFrontEnd.parse_script(source.to_string(), FileId(0)),
                request,
            )
        })
    });
    assert_eq!(
        checked.map_err(|error| error.diagnostics),
        Err(ours.diagnostics)
    );
}

#[test]
fn a_program_typescript_rejects_is_our_errors_and_no_rule_runs() {
    // No `main` either: without a tree the engine's rules do not run, so
    // the errors are TypeScript's alone.
    let source = "const n: number = \"a\";\n";
    let failed = compile(source).unwrap_err();
    assert_eq!(failed.fatal, None);
    assert_eq!(
        messages(&failed.diagnostics),
        ["Type 'string' is not assignable to type 'number'."]
    );
}

#[test]
fn a_script_compiles_and_runs_through_our_front_end() {
    let compiled = compile("function main(): number {\n  return 40 + 2;\n}\n").unwrap();
    assert_eq!(compiled.warnings, []);
    let runtime = common::back_end::Runtime::new();
    let tokio = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let run = tokio
        .block_on(runtime.run(&compiled.wasm, compiled.type_info))
        .unwrap();
    assert_eq!(run.value(), Some("42"));
}

#[test]
fn the_engine_compiles_a_package_through_our_front_end_as_not_lowered() {
    // A package has no tree before INT-007: the engine's package entry
    // point gives our lowering error and runs nothing after it.
    let modules = [up::compile::PackageSourceModule {
        path: ModulePath::from("lib"),
        source: "// nothing yet\n",
    }];
    let sources = up::compile::package_sources(&modules).unwrap();
    let package_modules = up::compile::package_modules(&sources);
    let runtime = up::runtime_declarations();
    let stdlib = up::runtime::stdlib_package_declarations();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let root = ModulePath::from("lib");
    let request = PackageRequest {
        name: "@acme/app",
        root_module: &root,
        modules: &package_modules,
        sources: &sources,
        prelude: runtime.prelude,
        host: runtime.host,
        stdlib: &stdlib,
        dependencies: &[],
        transitive: &[],
        config: None,
        surface: PackageSurface::Public,
    };
    let failed =
        on_big_stack(|| up::compile::compile_package_request(&TscFrontEnd, &request)).unwrap_err();
    assert_eq!(failed.fatal, None);
    assert_eq!(
        messages(&failed.diagnostics),
        ["this compiler cannot lower the package `@acme/app` to the runtime's typed AST yet"]
    );
}
