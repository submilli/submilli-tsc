//! The runtime's API through the facade (INT-001): a script and a
//! two-module package check in `submilli` mode against the runtime's
//! declarations and stub ones (the global scope's own tests are
//! `tests/global_scope.rs`),
//! the pin's diagnostics project onto the contract's `Diagnostic`, failures
//! are one `CompileError`, and what the lowering cannot express yet is a
//! lowering error naming it (D-087). Expected messages are the pin's.
//!
//! No result may hold a caught panic (`compile_thread`): every check goes
//! through `no_panic`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::collections::BTreeMap;

use common::runtime;
use submilli_tsc::SyntaxTree;
use submilli_tsc::compile::{
    ScriptImports, parse_script, typecheck_checked, typecheck_to_typed_ast,
};
use submilli_tsc::typechecker::infer::{
    infer, infer_package, infer_package_checked, infer_with_transitive_checked,
};
use submilli_tsc_contract::compiler_error::{CompileError, CompilerFailure, CompilerStage};
use submilli_tsc_contract::typed_ast::InternalModuleExports;
use submilli_tsc_contract::{
    Diagnostic, FileId, GenericParameters, ModulePath, PackageDeclaration, Severity, Sources, Span,
    Type, TypeKind, TypeSymbol, TypedAst,
};

const FILE: FileId = FileId(7);

fn no_panic(diagnostics: &[Diagnostic]) {
    for diagnostic in diagnostics {
        assert!(
            !diagnostic.message.contains("panicked"),
            "a caught panic: {diagnostic:?}"
        );
    }
}

fn no_panic_in(error: &CompileError) {
    no_panic(&error.diagnostics);
    if let Some(fatal) = &error.fatal {
        assert!(
            !fatal.to_string().contains("panicked"),
            "a caught panic: {fatal}"
        );
    }
}

fn error(span: Span, message: &str, help: &[&str], notes: Vec<(Span, &str)>) -> Diagnostic {
    Diagnostic {
        severity: Severity::Error,
        span,
        message: message.to_string(),
        help: help.iter().map(|line| (*line).to_string()).collect(),
        notes: notes
            .into_iter()
            .map(|(span, text)| (span, text.to_string()))
            .collect(),
    }
}

/// The span of the first `needle` in `source`, in `file`.
fn span_of(file: FileId, source: &str, needle: &str) -> Span {
    span_at(file, source, needle, needle.len())
}

/// The span of the first `len` bytes of the first `needle` in `source`.
fn span_at(file: FileId, source: &str, needle: &str, len: usize) -> Span {
    let start = u32::try_from(source.find(needle).expect("the needle is in the source")).unwrap();
    Span::new(file, start, start + u32::try_from(len).unwrap()).unwrap()
}

fn not_lowered(span: Span, kind: &str) -> Diagnostic {
    error(
        span,
        &format!("this compiler cannot lower a `{kind}` to the runtime's typed AST yet"),
        &[
            "the program type checks, but it cannot be compiled to run until the lowering supports this construct",
        ],
        Vec::new(),
    )
}

/// [`runtime`] keyed by package name, as `infer_package` takes it.
fn runtime_by_name() -> BTreeMap<String, PackageDeclaration> {
    runtime()
        .into_iter()
        .map(|declaration| (declaration.package_name.clone(), declaration))
        .collect()
}

/// A stub declaration: a package with one interface.
fn stub(name: &str) -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package(name);
    declaration.types.insert(
        "Point".to_string(),
        TypeSymbol {
            name: "Point".to_string(),
            mangled_name: submilli_tsc_contract::mangle::package_symbol(name, "Point"),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::Alias {
                generics: GenericParameters::default(),
                ty: Type::Number,
                doc: None,
            },
        },
    );
    declaration
}

/// A declaration whose one type nests beyond the compiler's type depth.
fn oversized(name: &str) -> PackageDeclaration {
    nested(name, 600)
}

/// A declaration whose one type is `depth` arrays deep.
fn nested(name: &str, depth: usize) -> PackageDeclaration {
    let mut declaration = stub(name);
    let mut ty = Type::Number;
    for _ in 0..depth {
        ty = Type::Array(Box::new(ty));
    }
    if let Some(symbol) = declaration.types.get_mut("Point") {
        symbol.kind = TypeKind::Alias {
            generics: GenericParameters::default(),
            ty,
            doc: None,
        };
    }
    declaration
}

fn too_deep(name: &str) -> CompilerFailure {
    CompilerFailure::Limit {
        stage: CompilerStage::Infer,
        span: None,
        message: format!(
            "package `{name}` declares a type beyond a compiler limit: type nesting exceeds the compiler limit of 512 levels"
        ),
        help: vec!["rebuild the package with a compiler that enforces the same limits".to_string()],
    }
}

#[test]
fn a_script_with_a_type_error_reports_the_pins_diagnostic_in_the_callers_file() {
    let source = "const n: number = \"a\";";
    let expected = vec![error(
        span_at(FILE, source, "n:", 1),
        "Type 'string' is not assignable to type 'number'.",
        &[],
        Vec::new(),
    )];
    let failed = typecheck_checked(source, FILE).unwrap_err();
    no_panic_in(&failed);
    assert_eq!(failed, CompileError::from(expected.clone()));
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics, expected);
    assert_eq!(typed_ast.package_name, "main");
    assert_eq!(typed_ast.exprs_len(), 0);
}

#[test]
fn a_script_checks_through_infer_against_stub_declarations() {
    let source = "const n: number = \"a\";";
    let (tree, parse_diagnostics) = SyntaxTree::parse(source, FILE).unwrap();
    assert_eq!(parse_diagnostics, []);
    let declarations: Vec<PackageDeclaration> = runtime()
        .into_iter()
        .chain([stub("@acme/geometry")])
        .collect();
    let packages: Vec<&PackageDeclaration> = declarations.iter().collect();
    let (typed_ast, diagnostics) = infer(source, "main", &tree, &packages);
    no_panic(&diagnostics);
    assert_eq!(
        diagnostics,
        [error(
            span_at(FILE, source, "n:", 1),
            "Type 'string' is not assignable to type 'number'.",
            &[],
            Vec::new()
        )]
    );
    assert_eq!(typed_ast.package_name, "main");
}

#[test]
fn a_construct_the_lowering_cannot_express_is_an_error_naming_it() {
    let source = "const n = 1;\nfunction f(): void {}\n";
    let failed = typecheck_checked(source, FILE).unwrap_err();
    no_panic_in(&failed);
    assert_eq!(
        failed,
        CompileError::from(vec![
            not_lowered(span_of(FILE, source, "const n = 1;"), "VariableStatement"),
            not_lowered(
                span_of(FILE, source, "function f(): void {}"),
                "FunctionDeclaration"
            ),
        ])
    );
    let (typed_ast, _) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(typed_ast.exprs_len(), 0);
    assert_eq!(typed_ast.stmts_len(), 0);
    assert!(typed_ast.functions.is_empty());
}

#[test]
fn a_script_without_statements_lowers_to_the_empty_typed_ast_of_its_package() {
    let source = "// nothing to run\n";
    assert_eq!(typecheck_checked(source, FILE), Ok(Vec::new()));
    let (tree, _) = SyntaxTree::parse(source, FILE).unwrap();
    let runtime = runtime();
    let packages: Vec<&PackageDeclaration> = runtime.iter().collect();
    let (typed_ast, diagnostics) = infer(source, "@acme/empty", &tree, &packages);
    assert_eq!(diagnostics, []);
    assert_eq!(typed_ast.package_name, "@acme/empty");
    assert!(typed_ast.top_level_statements.is_empty());
}

#[test]
fn syntax_errors_are_the_parses_and_are_reported_once() {
    let source = "const = ;";
    let parsed = parse_script(source, FILE);
    let expected = vec![error(
        span_of(FILE, source, "="),
        "Variable declaration expected.",
        &[],
        Vec::new(),
    )];
    assert!(parsed.has_errors());
    assert_eq!(parsed.diagnostics(), expected.as_slice());
    let failed = typecheck_checked(source, FILE).unwrap_err();
    assert_eq!(failed, CompileError::from(expected.clone()));
    let (tree, diagnostics) = SyntaxTree::parse(source, FILE).unwrap();
    assert_eq!(diagnostics, expected);
    // Inference adds nothing to a tree with syntax errors (the pin checks
    // nothing then), and its typed AST is empty, not partial.
    let runtime = runtime();
    let packages: Vec<&PackageDeclaration> = runtime.iter().collect();
    let (typed_ast, diagnostics) = infer(source, "main", &tree, &packages);
    assert_eq!(diagnostics, []);
    assert_eq!(typed_ast.exprs_len(), 0);
}

#[test]
fn the_message_chain_becomes_help_and_related_information_becomes_notes() {
    let source = "const f: (x: number) => void = (x: string) => {};";
    let failed = typecheck_checked(source, FILE).unwrap_err();
    assert_eq!(
        failed.diagnostics,
        [error(
            span_at(FILE, source, "f:", 1),
            "Type '(x: string) => void' is not assignable to type '(x: number) => void'.",
            &[
                "Types of parameters 'x' and 'x' are incompatible.",
                "Type 'number' is not assignable to type 'string'."
            ],
            Vec::new()
        )]
    );
    let source = "x = 1;\nlet x = 2;";
    let failed = typecheck_checked(source, FILE).unwrap_err();
    assert_eq!(
        failed.diagnostics,
        [error(
            span_at(FILE, source, "x", 1),
            "Block-scoped variable 'x' used before its declaration.",
            &[],
            vec![(Span::new(FILE, 11, 12).unwrap(), "'x' is declared here.")]
        )]
    );
}

#[test]
fn spans_are_byte_offsets_of_the_callers_text() {
    // U+FDD0 is the port form's escape (`byte_text`): two in the program's
    // text, one in the caller's.
    let source = "const s = \"\u{FDD0}é\";\nconst n: number = s;";
    let failed = typecheck_checked(source, FILE).unwrap_err();
    assert_eq!(failed.diagnostics.len(), 1);
    assert_eq!(
        failed.diagnostics[0].span,
        span_at(FILE, source, "n: number", 1)
    );
    assert_eq!(failed.diagnostics[0].span.start, 25);
}

#[test]
fn a_limit_is_one_failure_located_in_the_callers_file() {
    let source = format!("const a = {}1{};", "[".repeat(5000), "]".repeat(5000));
    let failed = typecheck_checked(&source, FILE).unwrap_err();
    no_panic_in(&failed);
    assert_eq!(failed.diagnostics, []);
    let Some(CompilerFailure::Limit {
        stage: CompilerStage::Parse,
        span: Some(span),
        message,
        ..
    }) = &failed.fatal
    else {
        panic!("expected a parse limit, got {failed:?}");
    };
    assert_eq!(span.file, FILE);
    assert!(usize::try_from(span.end).unwrap() <= source.len());
    assert_eq!(
        message,
        "syntax nests deeper than the parser's limit of 4096 levels"
    );
    let parsed = parse_script(&source, FILE);
    assert!(parsed.has_errors());
    assert_eq!(parsed.diagnostics().len(), 1);
}

#[test]
fn the_entry_points_need_no_big_stack_from_their_caller() {
    let source = format!("const a = {}1{};", "[".repeat(500), "]".repeat(500));
    let result = std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || typecheck_checked(&source, FILE))
        .unwrap()
        .join()
        .unwrap();
    let failed = result.unwrap_err();
    no_panic_in(&failed);
    assert_eq!(failed.diagnostics.len(), 1);
}

#[test]
fn declarations_the_caller_gives_away_drop_on_the_compile_thread() {
    // Dropping a type 100,000 arrays deep takes more stack than the
    // caller's small thread has; the compile thread's is enough.
    let result = std::thread::Builder::new()
        .stack_size(512 * 1024)
        .spawn(|| {
            let mut sources = Sources::new();
            let parsed = modules_of(&mut sources, &[("lib", "export {};\n")]);
            let deep = BTreeMap::from([("@acme/deep".to_string(), nested("@acme/deep", 100_000))]);
            infer_package_checked(
                "@acme/app",
                ModulePath::from("lib"),
                borrowed(&parsed),
                &sources,
                deep,
                BTreeMap::new(),
            )
            .err()
        })
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(result, Some(CompileError::from(too_deep("@acme/deep"))));
}

#[test]
fn stub_declarations_are_checked_against_the_type_limits() {
    let source = "// empty\n";
    let (tree, _) = SyntaxTree::parse(source, FILE).unwrap();
    let ok: Vec<PackageDeclaration> = runtime()
        .into_iter()
        .chain([stub("@acme/geometry")])
        .collect();
    let ok: Vec<&PackageDeclaration> = ok.iter().collect();
    assert!(infer_with_transitive_checked(source, "main", &tree, &ok, &ok).is_ok());
    let deep = [oversized("@acme/deep")];
    let deep: Vec<&PackageDeclaration> = deep.iter().collect();
    assert_eq!(
        infer_with_transitive_checked(source, "main", &tree, &[], &deep).err(),
        Some(CompileError::from(too_deep("@acme/deep")))
    );
}

#[test]
fn a_tree_belongs_to_its_source() {
    let (tree, _) = SyntaxTree::parse("const a = 1;", FILE).unwrap();
    let Err(CompileError {
        fatal: Some(CompilerFailure::Internal { stage, message, .. }),
        ..
    }) = infer_with_transitive_checked("const b = 1;", "main", &tree, &[], &[])
    else {
        panic!("expected an internal failure");
    };
    assert_eq!(stage, CompilerStage::Infer);
    assert!(
        message.contains("the syntax tree was not parsed from this source"),
        "{message}"
    );
}

#[test]
fn external_imports_are_classified_as_upstream_classifies_them() {
    let source = "import { read } from \"submilli:fs\";\n\
                  import { ask } from \"submilli:agents\";\n\
                  import { search } from \"@mcp/github\";\n\
                  import { call } from \"@tools\";\n\
                  import { Point } from \"@acme/geometry\";\n\
                  import { local } from \"./local\";\n";
    let parsed = parse_script(source, FILE);
    assert!(!parsed.has_errors());
    let set = |names: &[&str]| names.iter().map(|name| (*name).to_string()).collect();
    assert_eq!(
        parsed.external_imports(),
        Ok(ScriptImports {
            stdlib: set(&["submilli:agents", "submilli:fs"]),
            registry_packages: set(&["@acme/geometry"]),
            mcp_servers: set(&["github"]),
            tools: true,
        })
    );
    // With the caller's standard library, a name it lacks is a registry package.
    assert_eq!(
        parsed
            .external_imports_with_stdlib(&[PackageDeclaration::with_package("submilli:http")])
            .unwrap()
            .registry_packages,
        set(&["@acme/geometry", "submilli:fs"])
    );
}

/// The modules of a two-module package, registered in `sources`.
fn package(sources: &mut Sources, lib: &str, util: &str) -> Vec<(ModulePath, FileId, SyntaxTree)> {
    [("lib", lib), ("util", util)]
        .into_iter()
        .map(|(path, text)| {
            let file = sources.add(path, text).unwrap();
            let (tree, diagnostics) = SyntaxTree::parse(text, file).unwrap();
            assert_eq!(diagnostics, []);
            (ModulePath::from(path), file, tree)
        })
        .collect()
}

fn borrowed(
    modules: &[(ModulePath, FileId, SyntaxTree)],
) -> Vec<(ModulePath, FileId, &SyntaxTree)> {
    modules
        .iter()
        .map(|(path, file, tree)| (path.clone(), *file, tree))
        .collect()
}

#[test]
fn a_two_module_package_checks_through_the_facade_against_stub_declarations() {
    let lib = "import { helper, missing } from \"./util\";\nexport function run(): number {\n    return helper(1);\n}\n";
    let util = "export function helper(n: number): string {\n    return \"\" + n;\n}\n";
    let mut sources = Sources::new();
    let modules = package(&mut sources, lib, util);
    let lib_file = modules[0].1;
    let mut external = runtime_by_name();
    external.insert("@acme/geometry".to_string(), stub("@acme/geometry"));
    let (typed_ast, declaration, diagnostics) = infer_package_checked(
        "@acme/app",
        ModulePath::from("lib"),
        borrowed(&modules),
        &sources,
        external,
        BTreeMap::new(),
    )
    .unwrap();
    no_panic(&diagnostics);
    assert_eq!(
        diagnostics,
        [
            error(
                span_of(lib_file, lib, "missing"),
                "Module '\"./util\"' has no exported member 'missing'.",
                &[],
                Vec::new()
            ),
            error(
                span_of(lib_file, lib, "return"),
                "Type 'string' is not assignable to type 'number'.",
                &[],
                Vec::new()
            ),
        ]
    );
    assert_eq!(typed_ast.package_name, "@acme/app");
    assert_eq!(typed_ast.exprs_len(), 0);
    assert_eq!(declaration, PackageDeclaration::with_package("@acme/app"));
}

#[test]
fn a_valid_package_reports_what_the_lowering_cannot_express_in_each_module() {
    let lib = "import { helper } from \"./util\";\nexport function run(): string {\n    return helper(1);\n}\n";
    let util = "export function helper(n: number): string {\n    return \"\" + n;\n}\n";
    let mut sources = Sources::new();
    let modules = package(&mut sources, lib, util);
    let (lib_file, util_file) = (modules[0].1, modules[1].1);
    let (typed_ast, declaration, diagnostics) = infer_package(
        "@acme/app",
        ModulePath::from("lib"),
        borrowed(&modules),
        &sources,
        runtime_by_name(),
        BTreeMap::new(),
    );
    assert_eq!(
        diagnostics,
        [
            not_lowered(
                span_of(lib_file, lib, "import { helper } from \"./util\";"),
                "ImportDeclaration"
            ),
            not_lowered(
                span_of(
                    lib_file,
                    lib,
                    "export function run(): string {\n    return helper(1);\n}"
                ),
                "FunctionDeclaration"
            ),
            not_lowered(
                span_of(
                    util_file,
                    util,
                    "export function helper(n: number): string {\n    return \"\" + n;\n}"
                ),
                "FunctionDeclaration"
            ),
        ]
    );
    assert_eq!(typed_ast.exprs_len(), 0);
    assert_eq!(declaration, PackageDeclaration::with_package("@acme/app"));
}

#[test]
fn a_package_needs_its_root_module_and_its_sources() {
    let mut sources = Sources::new();
    let modules = package(&mut sources, "export {};\n", "export {};\n");
    let (_, _, diagnostics) = infer_package_checked(
        "@acme/app",
        ModulePath::from("main"),
        borrowed(&modules),
        &sources,
        runtime_by_name(),
        BTreeMap::new(),
    )
    .unwrap();
    assert_eq!(
        diagnostics,
        [error(
            Span::at(FileId(0)),
            "no such root module `main`",
            &["modules in this package: `lib`, `util`"],
            Vec::new()
        )]
    );
    let unregistered = Sources::new();
    assert_eq!(
        infer_package_checked(
            "@acme/app",
            ModulePath::from("lib"),
            borrowed(&modules),
            &unregistered,
            BTreeMap::new(),
            BTreeMap::new(),
        )
        .err(),
        Some(CompileError::from(CompilerFailure::Internal {
            stage: CompilerStage::Infer,
            span: None,
            message: "module source is missing".to_string(),
        }))
    );
    let deep = BTreeMap::from([("@acme/deep".to_string(), oversized("@acme/deep"))]);
    assert_eq!(
        infer_package_checked(
            "@acme/app",
            ModulePath::from("lib"),
            borrowed(&modules),
            &sources,
            BTreeMap::new(),
            deep,
        )
        .err(),
        Some(CompileError::from(too_deep("@acme/deep")))
    );
}

/// Modules registered in `sources` in the given order.
fn modules_of(
    sources: &mut Sources,
    modules: &[(&str, &str)],
) -> Vec<(ModulePath, FileId, SyntaxTree)> {
    modules
        .iter()
        .map(|(path, text)| {
            let file = sources.add(*path, *text).unwrap();
            let (tree, _) = SyntaxTree::parse(text, file).unwrap();
            (ModulePath::from(*path), file, tree)
        })
        .collect()
}

fn check_package(
    modules: &[(&str, &str)],
) -> (Vec<(ModulePath, FileId, SyntaxTree)>, Vec<Diagnostic>) {
    let mut sources = Sources::new();
    let parsed = modules_of(&mut sources, modules);
    let (_, _, diagnostics) = infer_package_checked(
        "@acme/app",
        ModulePath::from("lib"),
        borrowed(&parsed),
        &sources,
        runtime_by_name(),
        BTreeMap::new(),
    )
    .unwrap();
    no_panic(&diagnostics);
    (parsed, diagnostics)
}

#[test]
fn lowering_errors_follow_the_callers_module_order() {
    let (parsed, diagnostics) = check_package(&[
        ("lib", "export const a = 1;\n"),
        ("g", "export const b = 2;\n"),
    ]);
    let files: Vec<FileId> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.span.file)
        .collect();
    assert_eq!(files, [parsed[0].1, parsed[1].1]);
}

#[test]
fn module_names_that_the_program_cannot_hold_apart_are_not_checked() {
    // One error at the start of the module named (STC0026), no check.
    let (parsed, diagnostics) = check_package(&[
        ("lib", "export {};\n"),
        ("a", "export {};\n"),
        ("A", "export {};\n"),
    ]);
    assert_ne!(parsed[2].1, FileId(0));
    assert_eq!(
        diagnostics,
        [error(
            Span::at(parsed[2].1),
            "this compiler cannot check modules whose names differ only in case yet: `a` and `A`",
            &["give each module a name that differs from the others in more than case"],
            Vec::new()
        )]
    );
    let (parsed, diagnostics) = check_package(&[
        ("lib", "export {};\n"),
        ("types.d", "export function f(): number;\n"),
    ]);
    assert_eq!(
        diagnostics,
        [error(
            Span::at(parsed[1].1),
            "this compiler cannot check a module named `types.d` yet",
            &[
                "name modules with package-relative paths of at most 32 segments whose last segment does not end in `.d` or hold `.d.`"
            ],
            Vec::new()
        )]
    );
    let (parsed, diagnostics) =
        check_package(&[("lib", "export {};\n"), ("a/../b", "export {};\n")]);
    assert_eq!(
        diagnostics[0].message,
        "this compiler cannot check a module named `a/../b` yet"
    );
    assert_eq!(diagnostics[0].span, Span::at(parsed[1].1));
    // A name deeper than 32 segments: the program's work per module grows
    // with the square of its depth.
    let deepest = vec!["d"; 32].join("/");
    let (_, diagnostics) = check_package(&[("lib", "export {};\n"), (deepest.as_str(), "")]);
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| !diagnostic.message.starts_with("this compiler cannot check")),
        "{diagnostics:?}"
    );
    let too_deep = format!("{}/m", "d/".repeat(100_000).trim_end_matches('/'));
    let started = std::time::Instant::now();
    let (parsed, diagnostics) = check_package(&[("lib", "export {};\n"), (too_deep.as_str(), "")]);
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(diagnostics[0].span, Span::at(parsed[1].1));
    assert!(
        diagnostics[0]
            .message
            .starts_with("this compiler cannot check a module named `d/d/")
    );
}

#[test]
fn a_script_is_a_module_not_the_global_scope() {
    // `name` is a global of the library; a module's own `name` is not a
    // redeclaration of it, and a module's interface does not merge with a
    // global one.
    let source = "const name: string = \"x\";\ninterface String { foo(): number }\nconst n: number = \"a\".foo();\n";
    let failed = typecheck_checked(source, FILE).unwrap_err();
    assert_eq!(
        failed
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>(),
        ["Property 'foo' does not exist on type '\"a\"'."]
    );
}

#[test]
fn an_import_specifier_that_is_not_a_string_names_no_package() {
    for source in [
        "import { a } from foo;\n",
        "import { a } from `x`;\n",
        "import { a } from ;\n",
    ] {
        let imports = parse_script(source, FILE).external_imports().unwrap();
        assert_eq!(imports, ScriptImports::default(), "{source}");
    }
}

#[test]
fn many_diagnostics_after_escaped_text_are_located_in_linear_time() {
    // Each U+FDD0 is an invalid character, and the program's text holds each
    // twice: locating every diagnostic must not rescan the text.
    let source = "\u{FDD0}".repeat(40_000);
    let started = std::time::Instant::now();
    let parsed = parse_script(&source, FILE);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    let diagnostics = parsed.diagnostics();
    assert_eq!(diagnostics.len(), 40_000);
    assert_eq!(
        diagnostics[39_999].span,
        Span::new(FILE, 119_997, 120_000).unwrap()
    );
}

#[test]
fn a_package_of_many_modules_is_checked_in_linear_time() {
    let texts: Vec<String> = (0..3_000)
        .map(|index| {
            format!(
                "import {{ a{} }} from \"./m{}\";\nexport const a{index} = 1;\n",
                index + 1,
                index + 1
            )
        })
        .collect();
    let names: Vec<String> = (0..3_000)
        .map(|index| {
            if index == 0 {
                "lib".to_string()
            } else {
                format!("m{index}")
            }
        })
        .collect();
    let mut modules: Vec<(&str, &str)> = names
        .iter()
        .map(String::as_str)
        .zip(texts.iter().map(String::as_str))
        .collect();
    modules.push(("m3000", "export const a3000 = 1;\n"));
    let started = std::time::Instant::now();
    let (_, diagnostics) = check_package(&modules);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(diagnostics.len(), 3_000 * 2 + 1);
}

#[test]
fn a_package_of_modules_in_many_directories_is_checked_in_linear_time() {
    // Each module in directories of its own, importing the next: the file
    // system answers about each directory without scanning the files.
    let count = 3_000;
    let names: Vec<String> = (0..=count)
        .map(|index| {
            if index == 0 {
                "lib".to_string()
            } else {
                format!("d{index}/e{index}/m")
            }
        })
        .collect();
    let texts: Vec<String> = (0..=count)
        .map(|index| {
            let next = index + 1;
            let import = if index == count {
                String::new()
            } else if index == 0 {
                format!("import {{ a{next} }} from \"./d{next}/e{next}/m\";\n")
            } else {
                format!("import {{ a{next} }} from \"../../d{next}/e{next}/m\";\n")
            };
            format!("{import}export const a{index} = 1;\n")
        })
        .collect();
    let modules: Vec<(&str, &str)> = names
        .iter()
        .map(String::as_str)
        .zip(texts.iter().map(String::as_str))
        .collect();
    let started = std::time::Instant::now();
    let (_, diagnostics) = check_package(&modules);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
    // Every import resolves: only the lowering errors, one per statement.
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| diagnostic.message.starts_with("this compiler cannot lower")),
        "{:?}",
        diagnostics.first()
    );
    assert_eq!(diagnostics.len(), count * 2 + 1);
}

#[test]
fn a_module_named_with_a_noncharacter_is_imported_by_its_name() {
    // U+FDD0 is the port form's marker: the module's program path holds it
    // in that form, as the importer's specifier does.
    for name in ["\u{FDD0}", "a\u{FDD0}b", "\u{FDD0}\u{FDD0}"] {
        let importer = format!("import {{ c }} from \"./{name}\";\nexport const d: string = c;\n");
        let (parsed, diagnostics) = check_package(&[
            ("lib", importer.as_str()),
            (name, "export const c: number = 1;\n"),
        ]);
        let messages: Vec<&str> = diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        assert_eq!(
            messages,
            ["Type 'number' is not assignable to type 'string'."],
            "{name:?}"
        );
        assert_eq!(diagnostics[0].span.file, parsed[0].1);
    }
}

#[test]
fn module_names_fold_as_the_pins_file_names() {
    // The pin lowers each character on its own and keeps U+0130: `İ` and
    // `i̇` stay apart, while `Σ` and `σ` are one name.
    let (_, diagnostics) = check_package(&[
        ("lib", "export {};\n"),
        ("\u{130}", "export {};\n"),
        ("i\u{307}", "export {};\n"),
    ]);
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| !diagnostic.message.contains("differ only in case")),
        "{diagnostics:?}"
    );
    let (parsed, diagnostics) = check_package(&[
        ("lib", "export {};\n"),
        ("a\u{3A3}", "export {};\n"),
        ("a\u{3C3}", "export {};\n"),
    ]);
    assert_eq!(
        diagnostics,
        [error(
            Span::at(parsed[2].1),
            "this compiler cannot check modules whose names differ only in case yet: `a\u{3A3}` and `a\u{3C3}`",
            &["give each module a name that differs from the others in more than case"],
            Vec::new()
        )]
    );
}

#[test]
fn a_package_records_its_modules_but_the_root_as_upstream_does() {
    // Upstream's `infer_package_checked` adds each non-root module's exports
    // to `internal_modules`; a module of no statement exports nothing.
    let mut sources = Sources::new();
    let parsed = modules_of(
        &mut sources,
        &[("a/b", "// c\n"), ("c", ""), ("d/e/f", "// c\n")],
    );
    let (typed_ast, declaration, diagnostics) = infer_package_checked(
        "@acme/p",
        ModulePath::from("a/b"),
        borrowed(&parsed),
        &sources,
        runtime_by_name(),
        BTreeMap::new(),
    )
    .unwrap();
    assert_eq!(diagnostics, []);
    let mut expected = TypedAst::with_package("@acme/p");
    for module in ["c", "d/e/f"] {
        expected
            .internal_modules
            .insert(ModulePath::from(module), InternalModuleExports::default());
    }
    assert_eq!(format!("{typed_ast:?}"), format!("{expected:?}"));
    assert_eq!(declaration, PackageDeclaration::with_package("@acme/p"));
    // A script has no other module.
    let (tree, _) = SyntaxTree::parse("", FILE).unwrap();
    let runtime = runtime();
    let packages: Vec<&PackageDeclaration> = runtime.iter().collect();
    let (typed_ast, diagnostics) = infer("", "main", &tree, &packages);
    assert_eq!(diagnostics, []);
    assert!(typed_ast.internal_modules.is_empty());
}

#[test]
fn a_lone_surrogate_in_a_specifier_is_upstreams_literal_text() {
    // Upstream's lexer escapes a lone surrogate as U+10FFFE and the code
    // point naming it; the import names that package, as upstream's does.
    let parsed = parse_script("import { a } from \"\\uD800x\";\n", FILE);
    assert_eq!(
        parsed.external_imports().unwrap().registry_packages,
        ["\u{10FFFE}\u{100000}x".to_string()].into()
    );
}

#[test]
fn relative_specifiers_resolve_as_the_pin_resolves_them_until_int_003() {
    // Row `module-specifiers` (D-101): the pin's Bundler resolution over
    // `/<module>.ts`; upstream also accepts `.ts`, `.subm` and a trailing `/`.
    let cases = [
        ("./util", None),
        (
            "./util.ts",
            Some(
                "An import path can only end with a '.ts' extension when 'allowImportingTsExtensions' is enabled.",
            ),
        ),
        (
            "./util.subm",
            Some("Cannot find module './util.subm' or its corresponding type declarations."),
        ),
        (
            "./util/",
            Some("Cannot find module './util/' or its corresponding type declarations."),
        ),
    ];
    for (specifier, expected) in cases {
        let importer =
            format!("import {{ v }} from \"{specifier}\";\nexport const w: number = v;\n");
        let (_, diagnostics) = check_package(&[
            ("lib", importer.as_str()),
            ("util", "export const v: number = 1;\n"),
        ]);
        let errors: Vec<&str> = diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .filter(|message| !message.starts_with("this compiler cannot lower"))
            .collect();
        assert_eq!(
            errors,
            expected.into_iter().collect::<Vec<_>>(),
            "{specifier}"
        );
    }
}
