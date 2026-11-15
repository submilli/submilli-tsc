//! The compiler's API (INT-001, INT-018): `TscFrontEnd`, the engine's
//! `FrontEnd`, and the phase entry points below it (`SyntaxTree`,
//! `typechecker::infer`). A script and a two-module package check in
//! `submilli` mode against the runtime's declarations and stub ones (the
//! global scope's own tests are `tests/global_scope.rs`), the pin's
//! diagnostics project onto the contract's `Diagnostic`, failures are one
//! `CompileError`, a program with an error has no tree, and what the
//! lowering cannot express yet is a lowering error naming it (D-087).
//! Expected messages are the pin's.
//!
//! No result may hold a caught panic (`compile_thread`): every check goes
//! through `no_panic`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::collections::BTreeMap;

use common::{check_script, placeholders, runtime, runtime_groups, typecheck_checked};
use submilli_front_end::compiler_error::{CompileError, CompilerFailure, CompilerStage};
use submilli_front_end::typed_ast::InternalModuleExports;
use submilli_front_end::{
    Diagnostic, FileId, FrontEnd, GenericParameters, ModulePath, PackageDeclaration, PackageModule,
    PackageRequest, PackageSurface, Severity, Sources, Span, Type, TypeKind, TypeSymbol, TypedAst,
};
use submilli_tsc::typechecker::infer::{
    infer, infer_package, infer_package_checked, infer_with_transitive_checked,
};
use submilli_tsc::{SyntaxTree, TscFrontEnd};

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

/// [`not_lowered`] beside the check's errors (INT-026), whose help says
/// that fixing them is not enough.
fn not_lowered_beside_errors(span: Span, kind: &str) -> Diagnostic {
    let mut diagnostic = not_lowered(span, kind);
    diagnostic.help = vec![
        "even once the program's errors are fixed, it cannot be compiled to run until the lowering supports this construct".to_string(),
    ];
    diagnostic
}

fn not_lowered(span: Span, kind: &str) -> Diagnostic {
    error(
        span,
        &format!(
            "this compiler cannot lower {} `{kind}` to the runtime's typed AST yet",
            if kind.starts_with(['A', 'E', 'I', 'O', 'U']) {
                "an"
            } else {
                "a"
            }
        ),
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
            mangled_name: submilli_front_end::mangle::package_symbol(name, "Point"),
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
    let checked = check_script(source, FILE).unwrap();
    no_panic(&checked.diagnostics);
    assert_eq!(checked.diagnostics, expected);
    // A program with an error is its whole tree with the error (INT-026):
    // the value the checker rejected is a placeholder there.
    assert_eq!(checked.typed_ast.globals.len(), 1);
    assert_eq!(
        placeholders(&checked.typed_ast),
        [span_of(FILE, source, "\"a\"")]
    );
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
    // Outside the first lowering's subset (D-154): `tests/lowering.rs` has
    // the subset's own tests.
    let source = "class C {}\nfunction f(): void {}\ndo {} while (false);\n";
    let checked = check_script(source, FILE).unwrap();
    no_panic(&checked.diagnostics);
    assert_eq!(
        checked.diagnostics,
        [
            not_lowered(span_of(FILE, source, "class C {}"), "ClassDeclaration"),
            not_lowered(span_of(FILE, source, "do {} while (false);"), "DoStatement"),
        ]
    );
    // The tree is whole (INT-026): each refused statement is a placeholder,
    // and the function that lowers is in it.
    let typed_ast = checked.typed_ast;
    assert_eq!(
        placeholders(&typed_ast),
        [
            span_of(FILE, source, "class C {}"),
            span_of(FILE, source, "do {} while (false);")
        ]
    );
    assert_eq!(typed_ast.top_level_statements.len(), 2);
    assert_eq!(typed_ast.functions.len(), 1);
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
    let parsed = TscFrontEnd.parse_script(source.to_string(), FILE);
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
    let checked = typecheck_checked(source, FILE).unwrap();
    // The arrow function waits for INT-021: its error beside (INT-026).
    assert_eq!(
        checked[1].message,
        "this compiler cannot lower an `ArrowFunction` to the runtime's typed AST yet"
    );
    assert_eq!(
        checked[..1],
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
    let checked = typecheck_checked(source, FILE).unwrap();
    assert_eq!(
        checked,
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
    let checked = typecheck_checked(source, FILE).unwrap();
    assert_eq!(checked.len(), 1);
    assert_eq!(checked[0].span, span_at(FILE, source, "n: number", 1));
    assert_eq!(checked[0].span.start, 25);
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
    let parsed = TscFrontEnd.parse_script(source, FILE);
    assert!(parsed.has_errors());
    assert_eq!(parsed.diagnostics().len(), 1);
    assert_eq!(parsed.imports(), Ok(Vec::new()));
    // The check of a failed parse is its failure again.
    let [prelude, host, stdlib] = runtime_groups();
    let (prelude, host): (Vec<_>, Vec<_>) = (prelude.iter().collect(), host.iter().collect());
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = submilli_front_end::ScriptRequest {
        stdlib: &stdlib,
        ..submilli_front_end::ScriptRequest::new(&prelude, &host)
    };
    let again = parsed.check(&request).unwrap_err();
    let Some(CompilerFailure::Limit {
        stage: CompilerStage::Parse,
        message: again,
        ..
    }) = again.fatal
    else {
        panic!("expected the parse's limit again");
    };
    assert_eq!(&again, message);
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
    // The array is no construct of the lowering's yet: its error, with the
    // whole tree (INT-026).
    let checked = result.unwrap();
    no_panic(&checked);
    assert_eq!(checked.len(), 1);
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
fn a_parse_reports_each_module_the_script_references_once_in_source_order() {
    // Every module the pin resolves for the file (its collected module
    // references and its module augmentations): imports, `import type`,
    // re-exports, a dynamic import, an `import()` type and a `declare
    // module`; relative specifiers are the script's own and not the
    // caller's to load, and `declare global` names none. Which package each
    // one is, is the engine's.
    let source = "import { read } from \"submilli:fs\";\n\
                  import type { Point } from \"@acme/geometry\";\n\
                  type Q = import(\"@acme/types\").Q;\n\
                  import { search } from \"@mcp/github\";\n\
                  export { call } from \"@tools\";\n\
                  import { local } from \"./local\";\n\
                  import { again } from \"submilli:fs\";\n\
                  const lazy = import(\"@acme/lazy\");\n\
                  declare module \"@acme/augmented\" { interface Extra { z: number } }\n\
                  declare global { interface Wide { w: number } }\n\
                  export * from \"../up\";\n";
    let parsed = TscFrontEnd.parse_script(source.to_string(), FILE);
    assert_eq!(parsed.source(), source);
    assert_eq!(parsed.file(), FILE);
    assert!(!parsed.has_errors(), "{:?}", parsed.diagnostics());
    assert_eq!(
        parsed.imports().unwrap(),
        [
            "submilli:fs",
            "@acme/geometry",
            "@acme/types",
            "@mcp/github",
            "@tools",
            "@acme/lazy",
            "@acme/augmented"
        ]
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
            // Beside the errors, never instead of them, the lowering's
            // error of each statement until INT-007 (INT-026).
            not_lowered_beside_errors(
                span_of(lib_file, lib, "import { helper, missing } from \"./util\";"),
                "ImportDeclaration"
            ),
            not_lowered_beside_errors(
                span_of(lib_file, lib, lib.split_once('\n').unwrap().1.trim_end()),
                "FunctionDeclaration"
            ),
            not_lowered_beside_errors(
                span_of(modules[1].1, util, util.trim_end()),
                "FunctionDeclaration"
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
fn a_script_is_a_module_not_the_global_scope() {
    // `name` is a global of the library; a module's own `name` is not a
    // redeclaration of it, and a module's interface does not merge with a
    // global one.
    let source = "const name: string = \"x\";\ninterface String { foo(): number }\nconst n: number = \"a\".foo();\n";
    let checked = typecheck_checked(source, FILE).unwrap();
    assert_eq!(
        checked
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
        let imports = TscFrontEnd
            .parse_script(source.to_string(), FILE)
            .imports()
            .unwrap();
        assert_eq!(imports, Vec::<String>::new(), "{source}");
    }
}

#[test]
fn many_diagnostics_after_escaped_text_are_located_in_linear_time() {
    // Each U+FDD0 is an invalid character, and the program's text holds each
    // twice: locating every diagnostic must not rescan the text.
    let source = "\u{FDD0}".repeat(40_000);
    let started = std::time::Instant::now();
    let parsed = TscFrontEnd.parse_script(source, FILE);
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
        // The lowering's error of each statement, beside the check's.
        assert_eq!(
            messages,
            [
                "Type 'number' is not assignable to type 'string'.",
                "this compiler cannot lower an `ImportDeclaration` to the runtime's typed AST yet",
                "this compiler cannot lower a `VariableStatement` to the runtime's typed AST yet",
                "this compiler cannot lower a `VariableStatement` to the runtime's typed AST yet"
            ],
            "{name:?}"
        );
        assert_eq!(diagnostics[0].span.file, parsed[0].1);
    }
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
    let parsed = TscFrontEnd.parse_script("import { a } from \"\\uD800x\";\n".to_string(), FILE);
    assert_eq!(
        parsed.imports().unwrap(),
        ["\u{10FFFE}\u{100000}x".to_string()]
    );
}

/// A request for the package `@acme/app` of `modules` (root `lib`) against
/// the runtime's declarations and `dependencies`.
fn check_package_with_front_end(
    sources: &Sources,
    modules: &[PackageModule<'_>],
    dependencies: &[&PackageDeclaration],
) -> Result<submilli_front_end::CheckedPackage, CompileError> {
    let [prelude, host, stdlib] = runtime_groups();
    let (prelude, host): (Vec<_>, Vec<_>) = (prelude.iter().collect(), host.iter().collect());
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let root = ModulePath::from("lib");
    TscFrontEnd.check_package(&PackageRequest {
        name: "@acme/app",
        root_module: &root,
        modules,
        sources,
        prelude: &prelude,
        host: &host,
        stdlib: &stdlib,
        dependencies,
        transitive: &[],
        config: None,
        surface: PackageSurface::Public,
    })
}

#[test]
fn a_package_whose_kept_modules_have_no_statement_is_the_packages_error() {
    let lib_path = ModulePath::from("lib");
    // Of two modules at the root's path the check keeps the later. The replaced module's statements are none of the package's: the kept
    // one has none, so the error is the package's (INT-026, review round 4).
    let mut sources = Sources::new();
    let first = sources.add("lib", "export const x: number = 1;\n").unwrap();
    let second = sources.add("lib", "// b\n").unwrap();
    let modules = [
        PackageModule {
            path: &lib_path,
            file: first,
        },
        PackageModule {
            path: &lib_path,
            file: second,
        },
    ];
    let failed = check_package_with_front_end(&sources, &modules, &[]).unwrap_err();
    let found: Vec<(&str, FileId)> = failed
        .diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.message.as_str(), diagnostic.span.file))
        .collect();
    assert_eq!(
        found,
        [(
            "this compiler cannot lower the package `@acme/app` to the runtime's typed AST yet",
            second
        )]
    );
}

#[test]
fn the_front_end_checks_a_package_and_lowers_none_before_int_007() {
    // A package that type checks has no tree yet: the lowering's error of
    // the package, at its root module (STC0025, INT-007).
    let mut sources = Sources::new();
    let util = sources.add("util", "// helpers\n").unwrap();
    let lib = sources.add("lib", "// nothing\n").unwrap();
    let (lib_path, util_path) = (ModulePath::from("lib"), ModulePath::from("util"));
    let modules = [
        PackageModule {
            path: &util_path,
            file: util,
        },
        PackageModule {
            path: &lib_path,
            file: lib,
        },
    ];
    assert_eq!(
        check_package_with_front_end(&sources, &modules, &[]).unwrap_err(),
        CompileError::from(vec![error(
            Span::at(lib),
            "this compiler cannot lower the package `@acme/app` to the runtime's typed AST yet",
            &[
                "the package type checks, but it cannot be compiled until the lowering supports packages"
            ],
            Vec::new()
        )])
    );
    // Of two modules at the root's path the check keeps the later, and the
    // error is at it.
    let mut sources = Sources::new();
    let first = sources.add("lib", "// a\n").unwrap();
    let second = sources.add("lib", "// b\n").unwrap();
    let modules = [
        PackageModule {
            path: &lib_path,
            file: first,
        },
        PackageModule {
            path: &lib_path,
            file: second,
        },
    ];
    let failed = check_package_with_front_end(&sources, &modules, &[]).unwrap_err();
    let files: Vec<FileId> = failed
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.span.file)
        .collect();
    assert_eq!(files, [second]);
    // One with a TypeScript error reports it, against its dependencies.
    let mut sources = Sources::new();
    let text = "import { Point } from \"@acme/geometry\";\nexport const p: Point = \"a\";\n";
    let lib = sources.add("lib", text).unwrap();
    let modules = [PackageModule {
        path: &lib_path,
        file: lib,
    }];
    let geometry = stub("@acme/geometry");
    let failed = check_package_with_front_end(&sources, &modules, &[&geometry]).unwrap_err();
    no_panic_in(&failed);
    let messages: Vec<&str> = failed
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    // Beside it, never instead of it, the lowering's error of each
    // statement (INT-026).
    assert_eq!(
        messages,
        [
            "Type 'string' is not assignable to type 'number'.",
            "this compiler cannot lower an `ImportDeclaration` to the runtime's typed AST yet",
            "this compiler cannot lower a `VariableStatement` to the runtime's typed AST yet"
        ]
    );
    assert_eq!(failed.diagnostics[0].span, span_at(lib, text, "p:", 1));
    // A syntax error stops it before the check; a module the registry
    // lacks is the caller's mistake.
    let mut sources = Sources::new();
    let lib = sources.add("lib", "const = ;\n").unwrap();
    let modules = [PackageModule {
        path: &lib_path,
        file: lib,
    }];
    let failed = check_package_with_front_end(&sources, &modules, &[]).unwrap_err();
    assert_eq!(failed.fatal, None);
    assert_eq!(failed.diagnostics.len(), 1);
    assert_eq!(
        failed.diagnostics[0].message,
        "Variable declaration expected."
    );
    let modules = [PackageModule {
        path: &lib_path,
        file: FileId(9),
    }];
    let failed = check_package_with_front_end(&sources, &modules, &[]).unwrap_err();
    assert!(
        matches!(
            &failed.fatal,
            Some(CompilerFailure::Internal { message, .. }) if message.contains("unknown source file 9")
        ),
        "{failed:?}"
    );
}

#[test]
fn a_package_test_through_the_front_end_imports_its_owners_modules() {
    // A test file sees its owner's non-entry modules by relative path
    // (`PackageTest`'s surface, row `test-visibility`), as declarations
    // named after the owner.
    let owner_name = "@acme/paths";
    let owner = PackageDeclaration::with_package(owner_name);
    let mut geo = InternalModuleExports::default();
    geo.types.insert(
        "Meters".to_string(),
        TypeSymbol {
            name: "Meters".to_string(),
            mangled_name: submilli_front_end::mangle::package_module_symbol(
                owner_name, "geo", "Meters",
            ),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::Alias {
                generics: GenericParameters::default(),
                ty: Type::Number,
                doc: None,
            },
        },
    );
    let surface = submilli_front_end::PackageTestSurface {
        modules: BTreeMap::from([(ModulePath::from("geo"), geo)]),
    };
    let importer = ModulePath::from("tests/paths.test");
    let [prelude, host, stdlib] = runtime_groups();
    let (prelude, host): (Vec<_>, Vec<_>) = (prelude.iter().collect(), host.iter().collect());
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let request = submilli_front_end::ScriptRequest {
        owner: submilli_front_end::ScriptOwner::Test(submilli_front_end::PackageTest {
            owner: &owner,
            surface: &surface,
            importer: &importer,
        }),
        stdlib: &stdlib,
        ..submilli_front_end::ScriptRequest::new(&prelude, &host)
    };
    let source = "import type { Meters } from \"../src/geo\";\nconst m: Meters = \"far\";\nconsole.log(m);\n";
    let checked = TscFrontEnd
        .parse_script(source.to_string(), FILE)
        .check(&request)
        .unwrap();
    no_panic(&checked.diagnostics);
    let messages: Vec<&str> = checked
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    // The import of the owner's module waits for INT-007: its error is
    // beside the check's (INT-026).
    assert_eq!(
        messages,
        [
            "Type 'string' is not assignable to type 'number'.",
            "this compiler cannot lower an import of a relative module to the runtime's typed AST yet"
        ]
    );
    // Without the test's owner the module is no module of the script's.
    let plain = submilli_front_end::ScriptRequest {
        stdlib: &stdlib,
        ..submilli_front_end::ScriptRequest::new(&prelude, &host)
    };
    let checked = TscFrontEnd
        .parse_script(source.to_string(), FILE)
        .check(&plain)
        .unwrap();
    assert!(
        checked.diagnostics[0]
            .message
            .starts_with("Cannot find module '../src/geo'"),
        "{checked:?}"
    );
}

#[test]
fn a_script_that_type_checks_is_its_tree_and_its_warnings() {
    let source = "const n: number = 1;\nconsole.log(n);\n";
    let checked = common::check_script(source, FILE).unwrap();
    assert_eq!(checked.diagnostics, []);
    assert_eq!(checked.typed_ast.package_name, "main");
    assert_eq!(checked.typed_ast.top_level_statements.len(), 2);
}

#[test]
fn a_deep_declaration_is_the_type_limit_from_a_small_callers_stack() {
    // The front end walks and copies a request's declarations on its own
    // stack (the trait's promise): from a 2 MiB thread, as the engine's
    // workers have, a declaration 100,000 types deep is the type limit, of
    // a package's dependency and of a test's surface. The declarations are
    // built and dropped on a big stack of the test's own.
    let deep_type = |declaration: &PackageDeclaration| declaration.types["Point"].clone();
    let checked = std::thread::Builder::new()
        .stack_size(1 << 30)
        .spawn(move || {
            let deep = nested("@acme/deep", 100_000);
            let mut module = InternalModuleExports::default();
            module.types.insert("Point".to_string(), deep_type(&deep));
            let surface = submilli_front_end::PackageTestSurface {
                modules: BTreeMap::from([(ModulePath::from("geo"), module)]),
            };
            let outcomes = std::thread::scope(|scope| {
                std::thread::Builder::new()
                    .stack_size(2 << 20)
                    .spawn_scoped(scope, || {
                        let mut sources = Sources::new();
                        let lib = sources.add("lib", "export {};\n").unwrap();
                        let lib_path = ModulePath::from("lib");
                        let modules = [PackageModule {
                            path: &lib_path,
                            file: lib,
                        }];
                        let package = check_package_with_front_end(&sources, &modules, &[&deep])
                            .unwrap_err()
                            .fatal;
                        let owner = PackageDeclaration::with_package("@acme/paths");
                        let importer = ModulePath::from("tests/paths.test");
                        let [prelude, host, stdlib] = runtime_groups();
                        let (prelude, host): (Vec<_>, Vec<_>) =
                            (prelude.iter().collect(), host.iter().collect());
                        let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
                        let request = submilli_front_end::ScriptRequest {
                            owner: submilli_front_end::ScriptOwner::Test(
                                submilli_front_end::PackageTest {
                                    owner: &owner,
                                    surface: &surface,
                                    importer: &importer,
                                },
                            ),
                            stdlib: &stdlib,
                            ..submilli_front_end::ScriptRequest::new(&prelude, &host)
                        };
                        let test = TscFrontEnd
                            .parse_script("console.log(1);\n".to_string(), FILE)
                            .check(&request)
                            .unwrap_err()
                            .fatal;
                        [package, test]
                    })
                    .unwrap()
                    .join()
                    .unwrap()
            });
            drop((deep, surface));
            outcomes
        })
        .unwrap()
        .join()
        .unwrap();
    let [package, test] = checked;
    assert_eq!(package, Some(too_deep("@acme/deep")));
    assert_eq!(test, Some(too_deep("@acme/paths")));
}
