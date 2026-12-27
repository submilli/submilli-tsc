//! The engine compiling through this compiler (INT-018, D-224, D-225):
//! `TscFrontEnd` passed where a caller passes the engine's own front end,
//! to the engine's script and package entry points at the pin. Our check
//! gives the tree, and the engine runs Submilli's rules on it: a script
//! without `main` is the engine's error. One TypeScript rejects has its
//! whole tree too (INT-026), so the engine's rules report beside our
//! errors, and the engine compiles and runs nothing of it.

mod common;

use common::on_big_stack;
use submilli_front_end::{
    CompileError, Diagnostic, FileId, FrontEnd, ModulePath, PackageDeclaration, PackageRequest,
    PackageSurface, Severity, Span,
};
use submilli_tsc::{FeaturedFrontEnd, Features};
use submilli_tsc_contract_parity::up;

/// `TscFrontEnd` with every feature on: these tests read what the lowering
/// does with the forms the gate rejects while a feature is off (D-857).
const FRONT_END: FeaturedFrontEnd = FeaturedFrontEnd(Features::ALL);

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
                FRONT_END.parse_script(source, FileId(0)),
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
        let checked = FRONT_END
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
                FRONT_END.parse_script(source.to_string(), FileId(0)),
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
fn the_engines_rules_report_beside_typescripts_errors_and_nothing_runs() {
    // No `main` and a TypeScript error: our check gives the tree with the
    // error (INT-026), and the engine's rule of a missing `main` reports
    // beside it; the program is never compiled to Wasm.
    let source = "const n: number = \"a\";\n";
    with_request(|request| {
        let checked = FRONT_END
            .parse_script(source.to_string(), FileId(0))
            .check(request)
            .unwrap();
        assert_eq!(
            messages(&checked.diagnostics),
            ["Type 'string' is not assignable to type 'number'."]
        );
        assert_eq!(checked.typed_ast.globals.len(), 1);
    });
    let failed = compile(source).unwrap_err();
    assert_eq!(failed.fatal, None);
    assert_eq!(
        messages(&failed.diagnostics),
        [
            "Type 'string' is not assignable to type 'number'.",
            "missing `main` function"
        ]
    );
    let checked = on_big_stack(|| {
        with_request(|request| {
            up::compile::check_parsed_script(
                FRONT_END.parse_script(source.to_string(), FileId(0)),
                request,
            )
        })
    });
    assert_eq!(
        checked.map_err(|error| error.diagnostics),
        Err(failed.diagnostics)
    );
    // Errors in several functions, each reported, and the engine's rule of
    // `main`'s parameters on the tree beside them.
    let source = "function f(): number {\n  return missing;\n}\nfunction g(x: number): string {\n  return x;\n}\nfunction main(y: number): number {\n  return f() + g(y).nope;\n}\n";
    let failed = compile(source).unwrap_err();
    assert_eq!(failed.fatal, None);
    assert_eq!(
        messages(&failed.diagnostics),
        [
            "Cannot find name 'missing'.",
            "Type 'number' is not assignable to type 'string'.",
            "Property 'nope' does not exist on type 'string'.",
            "`main` must have no parameters"
        ]
    );
}

#[test]
fn the_engines_exhaustive_switch_rule_reads_our_unmatched_cases() {
    // Row `exhaustive-switch` (O-101) is the engine's rule (D-225): it
    // reads what our tree records a `switch` without `default` leaves
    // unmatched (INT-055). A `switch` of a literal type that misses a
    // value is its error, with the values, and for a discriminant of a
    // union its key; one that covers every value, one with a `default`,
    // one of a type no cases can list and one on a `typeof` value are not.
    // The clause of `runsOn` that runs into the next is TypeScript's error
    // (TS7029, row `no-fallthrough`, INT-008), reported beside them.
    let source = "type Shape = { kind: \"a\" } | { kind: \"b\" };\nfunction plain(x: \"a\" | \"b\" | \"c\"): number {\n  switch (x) { case \"a\": return 1; }\n  return 0;\n}\nfunction tagged(s: Shape): number {\n  switch (s.kind) { case \"a\": return 1; }\n  return 0;\n}\nfunction runsOn(x: 1 | 2 | 3): number {\n  let t = 0;\n  switch (x) { case 1: t++; case 2: t++; }\n  return t;\n}\nfunction main(): number { return plain(\"a\") + tagged({ kind: \"a\" }) + runsOn(1); }\n";
    let failed = compile(source).unwrap_err();
    assert_eq!(failed.fatal, None);
    assert_eq!(
        messages(&failed.diagnostics),
        [
            "Fallthrough case in switch.",
            "non-exhaustive `switch`: missing case(s) \"b\", \"c\"",
            "non-exhaustive `switch`: missing case(s) \"b\" for discriminant `.kind`",
            "non-exhaustive `switch`: missing case(s) 3",
        ]
    );
    let source = "function every(x: \"a\" | \"b\"): number {\n  switch (x) { case \"a\": return 1; case \"b\": return 2; }\n}\nfunction other(x: \"a\" | \"b\"): number {\n  switch (x) { case \"a\": return 1; default: return 0; }\n}\nfunction wide(n: number): number {\n  switch (n) { case 1: return 1; }\n  return 0;\n}\nfunction tag(v: string | number): number {\n  switch (typeof v) { case \"string\": return 1; }\n  return 0;\n}\nfunction main(): number { return every(\"a\") + other(\"b\") + wide(1) + tag(1); }\n";
    compile(source).unwrap();
}

#[test]
fn a_main_the_lowering_leaves_out_is_no_missing_main() {
    // A `main` the lowering refuses is reported once, by us: the tree's
    // `unparsed_main` says its error is reported, so the engine's rule of
    // a missing `main` adds none (one root).
    let source = "function main(this: unknown): number {\n  return 1;\n}\n";
    let failed = compile(source).unwrap_err();
    assert_eq!(failed.fatal, None);
    assert_eq!(
        messages(&failed.diagnostics),
        [
            "a `this` parameter is not supported: the function runs with any `this` once it is read off its object"
        ]
    );
}

#[test]
fn the_engines_doc_rules_read_our_docs() {
    // INT-118: our tree carries each declaration's doc, and the engine's
    // `doc_consistency` (D-125) checks it as on its own front end's tree:
    // its warnings, where the doc and the signature disagree.
    let source = "/**\n * Adds.\n * @param y A value.\n * @parm x A typo.\n */\nfunction add(x: number): number {\n  return x;\n}\nclass C {\n  /** Runs. */\n  run(n: number): void {}\n  /**\n   * Makes one.\n   * @returns Nothing.\n   */\n  constructor() {}\n}\ninterface I {\n  /** @param z None. */\n  p: number;\n}\n/** Doubles. */\nconst twice = (n: number): number => n * 2;\nfunction main(): number {\n  const i: I = { p: 1 };\n  new C().run(1);\n  return add(1) + twice(i.p);\n}\n";
    let compiled = compile(source).unwrap();
    assert_eq!(
        messages(&compiled.warnings),
        [
            "`@param y` does not match any parameter of this function",
            "parameter `x` is undocumented (missing `@param x`)",
            "missing `@returns` on a non-`void`-returning function",
            "unknown JSDoc tag `@parm`",
            "`@param z` on a property — properties have no parameters",
            "method parameter `n` is undocumented (missing `@param n`)",
            "`@returns` on a `void`-returning function",
            "parameter `n` is undocumented (missing `@param n`)",
            "missing `@returns` on a non-`void`-returning function",
        ]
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
fn the_engine_compiles_a_package_through_our_front_end() {
    // The engine's package entry point compiles our tree and takes our
    // declaration (INT-007); the parity crate's `packages` runner links and
    // runs packages. Its rules read the tree: the export's doc comment
    // keeps the doc rule quiet.
    let modules = [up::compile::PackageSourceModule {
        path: ModulePath::from("lib"),
        source: "/**\n * The answer.\n * @returns forty-two\n */\nexport function answer(): number { return 42; }\n",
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
    let compiled =
        on_big_stack(|| up::compile::compile_package_request(&FRONT_END, &request)).unwrap();
    assert_eq!(messages(&compiled.warnings), Vec::<String>::new());
    assert!(!compiled.wasm.is_empty());
    assert_eq!(
        compiled.declaration.values["answer"].mangled_name.as_str(),
        "@acme/app#answer"
    );
}
