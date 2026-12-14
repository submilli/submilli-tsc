//! A package's modules, loads and runtime entries (INT-134, D-754): the
//! imports TypeScript's emit drops load nothing (I-385), an export name
//! that holds the mangled names' separator is a planned refusal (I-650),
//! a package test's imports of its owner's modules, a re-export of another
//! package's names (I-055), the runtime's entries (`finalizer`, a
//! `@functions/` package's `run`) and the overrides of a `config` module.
//! The parity crate compiles, links and runs each form through upstream's
//! back end (`submilli-tsc-contract-parity/tests/packages.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use common::runtime_groups;
use submilli_front_end::{
    CheckedPackage, CompileError, FileId, FrontEnd, ModulePath, PackageDeclaration, PackageModule,
    PackageRequest, PackageSurface, ScriptRequest, Sources,
};
use submilli_tsc::{FeaturedFrontEnd, Features};

/// The front end with every feature on: the lowering's tests read the
/// forms the gate rejects while a feature is off (D-857).
const FRONT_END: FeaturedFrontEnd = FeaturedFrontEnd(Features::ALL);

/// The check of the package `name` of `modules` (each a module path and its
/// text; the root module `lib`), against the runtime's declarations,
/// `dependencies` and `config`'s overrides.
fn check_package(
    name: &str,
    modules: &[(&str, &str)],
    dependencies: &[&PackageDeclaration],
    config: Option<&BTreeMap<String, String>>,
) -> Result<CheckedPackage, CompileError> {
    check_package_for(name, modules, dependencies, config, PackageSurface::Public)
}

/// [`check_package`] for the build `surface`.
fn check_package_for(
    name: &str,
    modules: &[(&str, &str)],
    dependencies: &[&PackageDeclaration],
    config: Option<&BTreeMap<String, String>>,
    surface: PackageSurface,
) -> Result<CheckedPackage, CompileError> {
    let mut sources = Sources::new();
    let paths: Vec<ModulePath> = modules
        .iter()
        .map(|(path, _)| ModulePath::from(*path))
        .collect();
    let files: Vec<FileId> = modules
        .iter()
        .map(|(path, text)| sources.add(*path, *text).unwrap())
        .collect();
    let modules: Vec<PackageModule<'_>> = paths
        .iter()
        .zip(&files)
        .map(|(path, file)| PackageModule { path, file: *file })
        .collect();
    let [prelude, host, stdlib] = runtime_groups();
    let (prelude, host): (Vec<_>, Vec<_>) = (prelude.iter().collect(), host.iter().collect());
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let root = ModulePath::from("lib");
    FRONT_END.check_package(&PackageRequest {
        name,
        root_module: &root,
        modules: &modules,
        sources: &sources,
        prelude: &prelude,
        host: &host,
        stdlib: &stdlib,
        dependencies,
        transitive: &[],
        config,
        surface,
    })
}

/// The messages of a check's diagnostics, of a tree or of an error.
fn messages(checked: Result<CheckedPackage, CompileError>) -> Vec<String> {
    let diagnostics = match checked {
        Ok(checked) => checked.diagnostics,
        Err(error) => {
            assert!(error.fatal.is_none(), "{:?}", error.fatal);
            error.diagnostics
        }
    };
    diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

/// The check of the package `@acme/p` of `modules`, which must lower.
fn lowered(modules: &[(&str, &str)]) -> CheckedPackage {
    let checked = check_package("@acme/p", modules, &[], None).unwrap();
    assert_eq!(checked.diagnostics, [], "{modules:?}");
    checked
}

/// The STC0025 message of `construct`.
fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// The check of the script `source` against the runtime's declarations and
/// `dependencies`.
fn check_script(
    source: &str,
    dependencies: &[&PackageDeclaration],
) -> Result<submilli_front_end::CheckedScript, CompileError> {
    let [prelude, host, stdlib] = runtime_groups();
    let (prelude, host): (Vec<_>, Vec<_>) = (prelude.iter().collect(), host.iter().collect());
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    FRONT_END
        .parse_script(source.to_string(), FileId(0))
        .check(&ScriptRequest {
            stdlib: &stdlib,
            dependencies,
            ..ScriptRequest::new(&prelude, &host)
        })
}

// ---------------------------------------------------------------------
// Loads (I-385)
// ---------------------------------------------------------------------

#[test]
fn a_packages_import_loads_its_package_where_typescripts_emit_keeps_it() {
    let imported = |lib: &str| -> Vec<String> {
        lowered(&[("lib", lib)])
            .typed_ast
            .imported_packages
            .into_iter()
            .collect()
    };
    // Read as a value: loaded.
    assert_eq!(
        imported(
            "import { v4 } from \"submilli:uuid\";\nexport function id(): string { return v4(); }\n"
        ),
        ["submilli:uuid"]
    );
    // Read in types alone, written with no `type` keyword, or not read:
    // TypeScript's import elision drops the import, and JavaScript loads
    // nothing.
    assert_eq!(
        imported(
            "import { URL } from \"submilli:url\";\nimport { v4 } from \"submilli:uuid\";\nexport function f(u: URL | undefined): number { return u === undefined ? 0 : 1; }\n"
        ),
        [] as [String; 0]
    );
    // An import of no clause loads its package.
    assert_eq!(
        imported("import \"submilli:uuid\";\nexport const n: number = 1;\n"),
        ["submilli:uuid"]
    );
}

// ---------------------------------------------------------------------
// Export names (I-650)
// ---------------------------------------------------------------------

#[test]
fn an_export_name_of_the_packages_that_holds_the_separator_is_a_planned_refusal() {
    // `C.s`'s function is `@acme/p#C#static#s`: the export would take it.
    let refusal = not_lowered("the export name `C#static#s`, which holds `#`,");
    assert_eq!(
        messages(check_package(
            "@acme/p",
            &[(
                "lib",
                "export class C {\n  static s(): number { return 1; }\n}\nfunction f(): string { return \"x\"; }\nexport { f as \"C#static#s\" };\n",
            )],
            &[],
            None,
        )),
        std::slice::from_ref(&refusal)
    );
    // Through a star export of another module, at the star.
    assert_eq!(
        messages(check_package(
            "@acme/p",
            &[
                (
                    "lib",
                    "export class C {\n  static s(): number { return 1; }\n}\nexport * from \"./m\";\n"
                ),
                (
                    "m",
                    "function f(): string { return \"x\"; }\nexport { f as \"C#static#s\" };\n"
                ),
            ],
            &[],
            None,
        )),
        std::slice::from_ref(&refusal)
    );
    // A closure cache's name (`<function>#<closure>`) too.
    assert_eq!(
        messages(check_package(
            "@acme/p",
            &[(
                "lib",
                "export function a(): number { return 1; }\nfunction f(): number { return 2; }\nexport { f as \"a#<closure>\" };\n",
            )],
            &[],
            None,
        )),
        [not_lowered(
            "the export name `a#<closure>`, which holds `#`,"
        )]
    );
    // A script's export name is its package's too.
    assert_eq!(
        check_script(
            "function f(): number { return 1; }\nexport { f as \"x#y\" };\nconsole.log(f());\n",
            &[],
        )
        .unwrap()
        .diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect::<Vec<_>>(),
        [not_lowered("the export name `x#y`, which holds `#`,")]
    );
}

#[test]
fn a_modules_export_name_that_holds_the_separator_is_its_own_surfaces() {
    // A module that is not the root names its exports by their own
    // declarations' names (`mod:@acme/p#m#f`), whatever they are exported
    // as: no name is taken.
    let checked = lowered(&[
        (
            "lib",
            "import { \"a#b\" as g } from \"./m\";\nexport function h(): number { return g(); }\n",
        ),
        (
            "m",
            "function f(): number { return 1; }\nexport { f as \"a#b\" };\n",
        ),
    ]);
    let m = &checked.typed_ast.internal_modules[&ModulePath::from("m")];
    assert_eq!(
        m.values["a#b"].mangled_name.as_str(),
        "mod:@acme/p#m#f",
        "{m:?}"
    );
}

// ---------------------------------------------------------------------
// A package test's imports of its owner's modules
// ---------------------------------------------------------------------

/// The modules of the package `@acme/p` its tests below import.
const OWNER: [(&str, &str); 2] = [
    (
        "lib",
        "import { origin } from \"./geo\";\nexport function start(): number { return origin(); }\n",
    ),
    (
        "geo",
        "export function origin(): number { return 0; }\nexport let moves: number = 0;\nexport interface Point { x: number; }\nexport function step(): void { moves = moves + 1; }\n",
    ),
];

/// The check of the test `source` of the package `@acme/p` of [`OWNER`],
/// at `tests/geo.test`, which sees the package's non-entry modules.
fn check_test(source: &str) -> Result<submilli_front_end::CheckedScript, CompileError> {
    check_test_of(&OWNER, PackageSurface::Public, source)
}

/// [`check_test`] of the package `@acme/p` of `modules`, built for
/// `surface`.
fn check_test_of(
    modules: &[(&str, &str)],
    surface: PackageSurface,
    source: &str,
) -> Result<submilli_front_end::CheckedScript, CompileError> {
    let owner = check_package_for("@acme/p", modules, &[], None, surface).unwrap();
    assert_eq!(owner.diagnostics, []);
    let surface = submilli_front_end::PackageTestSurface {
        modules: owner.typed_ast.internal_modules.clone(),
    };
    let importer = ModulePath::from("tests/geo.test");
    let [prelude, host, stdlib] = runtime_groups();
    let (prelude, host): (Vec<_>, Vec<_>) = (prelude.iter().collect(), host.iter().collect());
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    FRONT_END
        .parse_script(source.to_string(), FileId(0))
        .check(&ScriptRequest {
            owner: submilli_front_end::ScriptOwner::Test(submilli_front_end::PackageTest {
                owner: &owner.declaration,
                surface: &surface,
                importer: &importer,
            }),
            stdlib: &stdlib,
            ..ScriptRequest::new(&prelude, &host)
        })
}

/// The mangled names the calls of `typed_ast` call.
fn called(typed_ast: &submilli_front_end::TypedAst) -> Vec<String> {
    let mut names: Vec<String> = (0..typed_ast.exprs_len())
        .map(|index| {
            typed_ast
                .try_expr(submilli_front_end::ExprId(u32::try_from(index).unwrap()))
                .unwrap()
        })
        .filter_map(|expr| match &expr.kind {
            submilli_front_end::typed_ast::TypedExprKind::Call { mangled, .. } => {
                Some(mangled.as_str().to_string())
            }
            _ => None,
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

#[test]
fn a_test_reads_and_calls_its_owners_modules_names_through_their_declarations() {
    let checked = check_test(
        "import { origin, moves, step } from \"../src/geo\";\nimport type { Point } from \"../src/geo\";\nimport * as geo from \"../src/geo\";\nfunction main(): number {\n  step();\n  geo.step();\n  const p: Point = { x: origin() };\n  return p.x + moves + geo.moves;\n}\n",
    )
    .unwrap();
    assert_eq!(checked.diagnostics, []);
    assert_eq!(
        checked
            .typed_ast
            .imported_packages
            .iter()
            .collect::<Vec<_>>(),
        ["@acme/p"]
    );
    assert_eq!(
        called(&checked.typed_ast),
        ["mod:@acme/p#geo#origin", "mod:@acme/p#geo#step"]
    );
}

#[test]
fn a_tests_import_of_its_owners_module_loads_the_package_where_typescripts_emit_keeps_it() {
    // Types alone: the import is dropped, and nothing is loaded.
    let checked = check_test(
        "import { Point } from \"../src/geo\";\nconst p: Point = { x: 1 };\nconsole.log(p.x);\n",
    )
    .unwrap();
    assert_eq!(checked.diagnostics, []);
    assert!(checked.typed_ast.imported_packages.is_empty());
    // An import of no clause loads the package.
    let checked = check_test("import \"../src/geo\";\nconsole.log(1);\n").unwrap();
    assert_eq!(checked.diagnostics, []);
    assert_eq!(
        checked
            .typed_ast
            .imported_packages
            .iter()
            .collect::<Vec<_>>(),
        ["@acme/p"]
    );
}

#[test]
fn a_tests_import_of_no_module_of_its_owner_has_the_pins_error_alone() {
    // The entry module is imported by the package's name; a module the
    // package does not have is none. The pin's TS2307 covers the import.
    // A re-export of one too.
    let sources = ["../src/lib", "../src/nope", "./geo"]
        .into_iter()
        .flat_map(|specifier| {
            [
                format!("import {{ origin }} from \"{specifier}\";\nconsole.log(origin());\n"),
                format!("export {{ origin }} from \"{specifier}\";\nconsole.log(1);\n"),
            ]
            .map(|source| (specifier, source))
        });
    for (specifier, source) in sources {
        let messages: Vec<String> = match check_test(&source) {
            Ok(checked) => checked.diagnostics,
            Err(error) => error.diagnostics,
        }
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
        assert_eq!(messages.len(), 1, "{specifier}: {messages:?}");
        assert!(
            messages[0].starts_with(&format!("Cannot find module '{specifier}'")),
            "{specifier}: {messages:?}"
        );
    }
}

// ---------------------------------------------------------------------
// Another package's names (I-055)
// ---------------------------------------------------------------------

/// The declaration of the package `@acme/base`, which the re-exports read.
fn base() -> PackageDeclaration {
    check_package(
        "@acme/base",
        &[(
            "lib",
            "export function double(n: number): number { return n * 2; }\nexport let counter: number = 0;\nexport const label: string = \"base\";\nexport interface Point { x: number; }\nexport type Pair = [number, number];\nexport enum Color { Red = 1 }\nexport class Box { v: number = 1; }\n",
        )],
        &[],
        None,
    )
    .unwrap()
    .declaration
}

/// The check of the package `@acme/p` of `modules` against [`base`].
fn over_base(modules: &[(&str, &str)]) -> Result<CheckedPackage, CompileError> {
    check_package("@acme/p", modules, &[&base()], None)
}

#[test]
fn a_packages_re_export_of_another_packages_types_holds_them_as_it_declares_them() {
    let checked = over_base(&[
        (
            "lib",
            "import type { Point } from \"@acme/base\";\nexport { Point };\nexport * from \"./more\";\n",
        ),
        ("more", "export { Color } from \"@acme/base\";\nexport type { Pair } from \"@acme/base\";\n"),
    ])
    .unwrap();
    assert_eq!(checked.diagnostics, []);
    // Its declaration holds each type as the other package declares it,
    // under that package's name (a type is never rebranded), declared
    // where this package exports it.
    let declaration = &checked.declaration;
    assert!(declaration.values.is_empty(), "{:?}", declaration.values);
    let types: Vec<(&str, &str)> = declaration
        .types
        .iter()
        .map(|(name, symbol)| (name.as_str(), symbol.mangled_name.as_str()))
        .collect();
    assert_eq!(
        types,
        [
            ("Color", "@acme/base#Color"),
            ("Pair", "@acme/base#Pair"),
            ("Point", "@acme/base#Point"),
        ]
    );
    let spans: Vec<(&str, FileId, u32, u32)> = declaration
        .types
        .iter()
        .map(|(name, symbol)| {
            let span = symbol.declaration_span;
            (name.as_str(), span.file, span.start, span.end)
        })
        .collect();
    // `Point` at its specifier; the star's names at the star.
    assert_eq!(
        spans,
        [
            ("Color", FileId(0), 59, 82),
            ("Pair", FileId(0), 59, 82),
            ("Point", FileId(0), 50, 55),
        ]
    );
    // A script reads them through the package as TypeScript does.
    let declaration = checked.declaration;
    let script = check_script(
        "import { Point, Pair, Color } from \"@acme/p\";\nfunction main(): string {\n  const p: Point = { x: 1 };\n  const pair: Pair = [p.x, 2];\n  return `${pair[1]} ${Color.Red}`;\n}\n",
        &[&declaration, &base()],
    )
    .unwrap();
    assert_eq!(script.diagnostics, []);
}

#[test]
fn a_packages_re_export_of_another_packages_values_is_a_planned_refusal() {
    // An export entry would name a symbol outside the package's tree, and
    // a consumer's reads of one function under two names would be two
    // functions (CD-041, owner INT-136): each name its own refusal.
    assert_eq!(
        messages(over_base(&[(
            "lib",
            "import { label } from \"@acme/base\";\nexport { double as twice, counter } from \"@acme/base\";\nexport { label };\nexport type { double };\nimport { double } from \"@acme/base\";\n"
        )])),
        [
            not_lowered("the export of `twice`, a function of another package, from a package"),
            not_lowered("the export of `counter`, a variable of another package, from a package"),
            not_lowered("the export of `label`, a variable of another package, from a package"),
            not_lowered("the export of `double`, a function of another package, from a package"),
        ]
    );
    // A star re-export gives each value its own refusal too.
    let star = messages(over_base(&[("lib", "export * from \"@acme/base\";\n")]));
    for name in ["double", "counter", "label"] {
        assert!(
            star.iter()
                .any(|message| message.contains(&format!("the export of `{name}`, a "))),
            "{name}: {star:?}"
        );
    }
    // Another package's namespace import, as a module's (EXT-001).
    assert_eq!(
        messages(over_base(&[(
            "lib",
            "import * as ns from \"@acme/base\";\nexport { ns };\n"
        )])),
        [not_lowered(
            "the export of `ns`, a module's namespace import, from a package"
        )]
    );
}

#[test]
fn a_packages_re_export_of_another_packages_class_is_a_planned_refusal() {
    assert_eq!(
        messages(over_base(&[(
            "lib",
            "export { Box } from \"@acme/base\";\n"
        )])),
        [not_lowered(
            "the export of `Box`, a class of another package, from a package"
        )]
    );
    assert_eq!(
        messages(over_base(&[(
            "lib",
            "import { Box } from \"@acme/base\";\nexport { Box as Crate };\n"
        )])),
        [not_lowered(
            "the export of `Crate`, a class of another package, from a package"
        )]
    );
    // A star re-export of the package gives its class too.
    let star = messages(over_base(&[("lib", "export * from \"@acme/base\";\n")]));
    assert!(
        star.contains(&not_lowered(
            "the export of `Box`, a class of another package, from a package"
        )),
        "{star:?}"
    );
    // Its class as a type alone too: the declaration holds it all the same
    // (CD-039's `type_only`).
    assert_eq!(
        messages(over_base(&[(
            "lib",
            "export type { Box } from \"@acme/base\";\n"
        )])),
        [not_lowered(
            "the export of `Box`, a class of another package, from a package"
        )]
    );
    // A namespace of the prelude binds nothing to export (`bindings`).
    assert_eq!(
        messages(over_base(&[(
            "lib",
            "import { Temporal } from \"temporal\";\nexport { Temporal };\n"
        )])),
        ["module `lib` does not export `Temporal`"]
    );
}

// ---------------------------------------------------------------------
// The runtime's entries (`finalizer`, `run`)
// ---------------------------------------------------------------------

#[test]
fn a_finalizer_records_the_check_of_its_argument() {
    let checked = lowered(&[(
        "lib",
        "export interface Lease { id: string; }\nexport function finalizer(key: string, value: Lease): void {}\n",
    )]);
    let argument = checked.typed_ast.finalizer_argument.expect("a check");
    assert_eq!(argument.target, argument.check);
    assert!(
        matches!(&argument.target, submilli_front_end::Type::InterfaceRef { mangled, .. } if mangled.as_str() == "@acme/p#Lease"),
        "{:?}",
        argument.target
    );
    assert!(
        checked
            .typed_ast
            .runtime_type_tests
            .contains_key(&argument.target),
        "the argument's type has its test"
    );
    // Of another signature, or of no function, none (upstream's back end
    // reports the signature, row `finalizers`).
    for lib in [
        "export function finalizer(value: number): void {}\n",
        "export function finalizer(key: string, value: number): number { return value; }\n",
        "export function finalizer(key: string, value?: number): void {}\n",
        "export function finalizer<T>(key: string, value: T): void {}\n",
        "export const finalizer = (key: string, value: number): void => {};\n",
        "export function finalizer(key: number, value: number): void {}\n",
        "export function finalizer(key: string, ...value: number[]): void {}\n",
        "export function finalizer(key: string, value: number = 1): void {}\n",
        "export interface finalizer {\n  a: number;\n}\n",
    ] {
        assert_eq!(
            lowered(&[("lib", lib)]).typed_ast.finalizer_argument,
            None,
            "{lib}"
        );
    }
    // The root module's export named `finalizer`, whatever its declaration's
    // name; not another module's.
    let renamed = lowered(&[(
        "lib",
        "function f(key: string, value: number): void {}\nexport { f as finalizer };\n",
    )]);
    assert_eq!(
        renamed
            .typed_ast
            .finalizer_argument
            .map(|argument| argument.target),
        Some(submilli_front_end::Type::Number)
    );
    let elsewhere = lowered(&[
        ("lib", "export { finalizer as release } from \"./m\";\n"),
        (
            "m",
            "export function finalizer(key: string, value: number): void {}\n",
        ),
    ]);
    assert_eq!(elsewhere.typed_ast.finalizer_argument, None);
}

#[test]
fn a_finalizer_of_a_value_the_back_end_cannot_test_is_refused_as_a_cast_is() {
    let checked = check_package(
        "@acme/p",
        &[(
            "lib",
            "export function finalizer(key: string, value: (n: number) => number): void {}\n",
        )],
        &[],
        None,
    )
    .unwrap();
    let [diagnostic] = checked.diagnostics.as_slice() else {
        panic!("{:?}", checked.diagnostics);
    };
    assert_eq!(
        diagnostic.message,
        not_lowered("a `finalizer` of a value of type `(n: number) => number`")
    );
    assert!(diagnostic.help[0].contains("O-40"), "{:?}", diagnostic.help);
    assert_eq!(checked.typed_ast.finalizer_argument, None);
}

#[test]
fn a_functions_packages_run_records_its_invocation_plan() {
    let plan = |name: &str, lib: &str| {
        check_package(name, &[("lib", lib)], &[], None)
            .unwrap()
            .typed_ast
            .function_invoke
    };
    let invoke = plan(
        "@functions/hello",
        "export function run(name: string, times: number, f: () => void): string { f(); return name.repeat(times); }\n",
    )
    .expect("a plan");
    assert_eq!(invoke.return_type, submilli_front_end::Type::String);
    let kinds: Vec<String> = invoke
        .arguments
        .iter()
        .map(|argument| match argument {
            submilli_front_end::FunctionArgumentCheck::Checked(check) => {
                assert_eq!(check.target, check.check);
                format!("checked {}", check.target)
            }
            submilli_front_end::FunctionArgumentCheck::Uncastable { reason } => {
                assert!(reason.contains("() => void"), "{reason}");
                "uncastable".to_string()
            }
        })
        .collect();
    assert_eq!(kinds, ["checked string", "checked number", "uncastable"]);
    // A generic `run`, a `run` of no function, or of another package: none.
    assert_eq!(
        plan(
            "@functions/hello",
            "export function run<T>(value: T): T { return value; }\n"
        ),
        None
    );
    assert_eq!(
        plan(
            "@functions/hello",
            "export const run = (name: string): string => name;\n"
        ),
        None
    );
    assert_eq!(
        plan(
            "@acme/p",
            "export function run(name: string): string { return name; }\n"
        ),
        None
    );
}

#[test]
fn a_global_of_the_prelude_exported_from_a_package_is_the_pins_error() {
    // TypeScript's TS2661 covers the refusal, under a directive too, which
    // hides nothing (row `suppression-directives`).
    let ignored =
        "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";
    for name in ["console", "parseInt", "Math"] {
        let shown = messages(check_package(
            "@acme/p",
            &[("lib", &format!("export {{ {name} }};\n"))],
            &[],
            None,
        ));
        assert_eq!(
            shown,
            [format!(
                "Cannot export '{name}'. Only local declarations can be exported from a module."
            )],
            "{name}"
        );
        assert_eq!(
            messages(check_package(
                "@acme/p",
                &[("lib", &format!("// @ts-ignore\nexport {{ {name} }};\n"))],
                &[],
                None,
            )),
            [shown[0].as_str(), ignored],
            "{name}"
        );
    }
    // A name no module declares, as `undefined`, the same.
    let shown = messages(check_package(
        "@acme/p",
        &[(
            "lib",
            "export { undefined };
",
        )],
        &[],
        None,
    ));
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(shown[0].starts_with("Cannot export '"), "{shown:?}");
    assert_eq!(
        messages(check_package(
            "@acme/p",
            &[("lib", "// @ts-ignore\nexport { undefined };\n")],
            &[],
            None,
        )),
        [shown[0].as_str(), ignored]
    );
}

/// The declaration of the package `@acme/hooks`, whose functions have the
/// runtime entries' signatures under other names.
fn hooks() -> PackageDeclaration {
    check_package(
        "@acme/hooks",
        &[(
            "lib",
            "export function cleanup(key: string, value: number): void {}\nexport function release(key: string, value: () => void): void {}\nexport function greet(name: string): string { return name; }\n",
        )],
        &[],
        None,
    )
    .unwrap()
    .declaration
}

#[test]
fn another_packages_function_exported_as_a_runtime_entry_is_refused_as_its_re_export() {
    // A re-export of another package's function is refused whatever its
    // name (CD-041), so no record names a function outside the tree.
    let hooks = hooks();
    for (package, source, public) in [
        (
            "@acme/p",
            "export { cleanup as finalizer } from \"@acme/hooks\";\n",
            "finalizer",
        ),
        (
            "@functions/hello",
            "export { greet as run } from \"@acme/hooks\";\n",
            "run",
        ),
    ] {
        assert_eq!(
            messages(check_package(package, &[("lib", source)], &[&hooks], None)),
            [not_lowered(&format!(
                "the export of `{public}`, a function of another package, from a package"
            ))],
            "{source}"
        );
    }
}

// ---------------------------------------------------------------------
// The `config` module's overrides
// ---------------------------------------------------------------------

/// A package's root module reading its `config` module.
const READS_CONFIG: &str = "import { size, name, key, on } from \"./config\";\nexport function describe(): string {\n  return `${size} ${name} ${key} ${on}`;\n}\n";

/// The check of `@acme/p` of [`READS_CONFIG`] and the `config` module
/// `config`, with the overrides `overrides` (`None` for none).
fn configured(
    config: &str,
    overrides: Option<&[(&str, &str)]>,
) -> Result<CheckedPackage, CompileError> {
    let overrides: Option<BTreeMap<String, String>> = overrides.map(|overrides| {
        overrides
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    });
    check_package(
        "@acme/p",
        &[("lib", READS_CONFIG), ("config", config)],
        &[],
        overrides.as_ref(),
    )
}

/// The types of the `config` module's values, as the tree's surface of
/// the module gives them, by name.
fn config_types(checked: &CheckedPackage) -> Vec<(String, String)> {
    let surface = &checked.typed_ast.internal_modules[&ModulePath::from("config")];
    surface
        .values
        .iter()
        .map(|(name, value)| {
            let ty = match &value.kind {
                submilli_front_end::ValueKind::Const { ty, .. }
                | submilli_front_end::ValueKind::Let { ty, .. } => ty.to_string(),
                submilli_front_end::ValueKind::Function { .. } => "function".to_string(),
            };
            (name.clone(), ty)
        })
        .collect()
}

/// A `config` module of each form of parameter.
const CONFIG: &str = "/** How many. */\nexport const size: number = 2;\nexport const name = \"default name\";\nexport declare const key: string;\n;\nexport const on: boolean = false;\n";

#[test]
fn a_config_modules_overrides_are_its_parameters_values() {
    let checked = configured(
        CONFIG,
        Some(&[
            ("size", "-3.5"),
            ("name", "b\"\\\n\u{2028}\r\u{1}"),
            ("key", "k"),
            ("on", "true"),
        ]),
    )
    .unwrap();
    assert_eq!(checked.diagnostics, []);
    // `name`, of no annotation, has its literal's type: the override's.
    assert_eq!(
        config_types(&checked),
        [
            ("key".to_string(), "string".to_string()),
            (
                "name".to_string(),
                "\"b\\\"\\\\\\n\\u2028\\r\\u0001\"".to_string()
            ),
            ("on".to_string(), "boolean".to_string()),
            ("size".to_string(), "number".to_string()),
        ]
    );
    // Each name keeps its place: the module's spans are the author's,
    // after overrides longer than their defaults and a required
    // parameter's value too.
    let surface = &checked.typed_ast.internal_modules[&ModulePath::from("config")];
    for (name, value) in &surface.values {
        let at = CONFIG.find(&format!("const {name}")).unwrap() + "const ".len();
        assert_eq!(
            (
                value.declaration_span.file,
                value.declaration_span.start as usize
            ),
            (FileId(1), at),
            "{name}"
        );
    }
    // A required parameter's override alone: the defaults as written.
    let checked = configured(CONFIG, Some(&[("key", "k")])).unwrap();
    assert_eq!(checked.diagnostics, []);
    assert_eq!(
        config_types(&checked)[1],
        ("name".to_string(), "\"default name\"".to_string())
    );
}

#[test]
fn a_config_modules_spans_are_the_authors_whatever_the_overrides() {
    let config = "export const a: string = \"\";\nexport declare const b: number;\nexport const c: number = 100;\n";
    let lib = "import { a, b, c } from \"./config\";\nexport const all: string = `${a}${b}${c}`;\n";
    let checked = check_package(
        "@acme/p",
        &[("lib", lib), ("config", config)],
        &[],
        Some(&BTreeMap::from([
            ("a".to_string(), "a much longer value".to_string()),
            ("b".to_string(), "12345".to_string()),
            ("c".to_string(), "7".to_string()),
        ])),
    )
    .unwrap();
    assert_eq!(checked.diagnostics, []);
    // Every span of the tree in the module is in the author's text: each
    // value's literal at its default's place (a shorter one at its start;
    // a required parameter's after its type), and every name where the
    // author wrote it.
    let typed_ast = &checked.typed_ast;
    let spans: Vec<(usize, usize)> = (0..typed_ast.exprs_len())
        .map(|id| {
            typed_ast
                .try_expr(submilli_front_end::ExprId(u32::try_from(id).unwrap()))
                .unwrap()
        })
        .filter(|expression| expression.span.file == FileId(1))
        .map(|expression| (expression.span.start as usize, expression.span.end as usize))
        .collect();
    assert!(
        spans.iter().all(|(_, end)| *end <= config.len()),
        "{spans:?}"
    );
    let at = |text: &str| config.find(text).unwrap();
    let after_type = at("number;") + "number".len();
    for literal in [
        (at("\"\""), at("\"\"") + 2),
        (after_type, after_type),
        (at("100"), at("100") + "7".len()),
    ] {
        assert!(spans.contains(&literal), "{literal:?} in {spans:?}");
    }
    let surface = &typed_ast.internal_modules[&ModulePath::from("config")];
    for name in ["a", "b", "c"] {
        let start = at(&format!("const {name}")) + "const ".len();
        assert_eq!(
            surface.values[name].declaration_span.start as usize, start,
            "{name}"
        );
    }
}

#[test]
fn a_config_modules_spans_are_the_authors_around_units_its_source_shifts() {
    // U+FDD0, which the pin's source holds as a unit of another length
    // (`Source::byte_offset`), before an edit, in a default and in an
    // override: every span is still the author's.
    let lib = "import { s, t, u, w } from \"./config\";\nexport const all: string = `${s}${t}${u}${w}`;\n";
    for config in [
        "/* \u{FDD0} */ export const s = \"x\";\nexport const t = 1;\nexport declare const u: number;\nexport const w = \"\u{FDD0}\";\n",
        "export const s = \"\u{FDD0}\u{FDD0}\u{FDD0}\";\nexport const t = 1;\nexport declare const u: number;\nexport const w = \"\u{FDD0}\";\n",
    ] {
        for (s_value, t_value) in [("\u{FDD0}\u{FDD0}long\u{FDD0}", "22"), ("", "123456789")] {
            let checked = check_package(
                "@acme/p",
                &[("lib", lib), ("config", config)],
                &[],
                Some(&BTreeMap::from([
                    ("s".to_string(), s_value.to_string()),
                    ("t".to_string(), t_value.to_string()),
                    ("u".to_string(), "7".to_string()),
                ])),
            )
            .unwrap();
            assert_eq!(checked.diagnostics, [], "{config}");
            let typed_ast = &checked.typed_ast;
            let spans: Vec<(usize, usize)> = (0..typed_ast.exprs_len())
                .map(|id| {
                    typed_ast
                        .try_expr(submilli_front_end::ExprId(u32::try_from(id).unwrap()))
                        .unwrap()
                })
                .filter(|expression| expression.span.file == FileId(1))
                .map(|expression| (expression.span.start as usize, expression.span.end as usize))
                .collect();
            let at = |text: &str| config.find(text).unwrap();
            let s_at = at("const s = ") + "const s = ".len();
            let s_end = at(";\nexport const t");
            // The literal written, as long as its place at most.
            let written = 2 + s_value.len();
            let s_span = (s_at, s_at + written.min(s_end - s_at));
            let t_at = at("const t = ") + "const t = ".len();
            let after_type = at("number;") + "number".len();
            let w_at = at("const w = ") + "const w = ".len();
            let w_span = (w_at, w_at + "\"\u{FDD0}\"".len());
            for span in [s_span, (after_type, after_type), w_span] {
                assert!(
                    spans.contains(&span),
                    "{config} {s_value}: {span:?} in {spans:?}"
                );
            }
            assert!(
                spans.iter().any(|(start, _)| *start == t_at),
                "{config}: {spans:?}"
            );
            let surface = &typed_ast.internal_modules[&ModulePath::from("config")];
            for (name, value) in &surface.values {
                assert_eq!(
                    value.declaration_span.start as usize,
                    at(&format!("const {name}")) + "const ".len(),
                    "{config}: {name}"
                );
            }
        }
    }
}

#[test]
fn overrides_that_name_no_parameter_or_hold_no_value_of_its_type_are_errors() {
    let error = |overrides: &[(&str, &str)]| -> Vec<String> {
        messages(configured(CONFIG, Some(overrides)))
    };
    assert_eq!(
        error(&[("key", "k"), ("zz", "1")]),
        [
            "unknown configuration parameter `zz`; declare it in src/config.ts or remove the override with --reset-config zz"
        ]
    );
    for (name, value, type_name) in [
        ("size", "two", "number"),
        ("size", "inf", "number"),
        ("size", "NaN", "number"),
        ("on", "yes", "boolean"),
    ] {
        assert_eq!(
            error(&[("key", "k"), (name, value)]),
            [format!(
                "configuration parameter `{name}` requires {type_name}; supply --config {name}=<{type_name}>"
            )],
            "{name}={value}"
        );
    }
    // A required parameter with none: an error at it, with the help to
    // give one; the empty map is overrides too (upstream's build passes
    // one).
    let Err(error) = configured(CONFIG, Some(&[])) else {
        panic!("a missing parameter is an error");
    };
    let [missing] = error.diagnostics.as_slice() else {
        panic!("{:?}", error.diagnostics);
    };
    assert_eq!(
        missing.message,
        "missing required configuration parameter `key` (string)"
    );
    assert_eq!(
        missing.help,
        ["supply --config key=<string> for this package"]
    );
    assert_eq!(
        (missing.span.file, missing.span.start as usize),
        (FileId(1), CONFIG.find("key").unwrap())
    );
    // Without overrides the module is checked as written: a `declare
    // const`, which TypeScript takes as declared elsewhere, as any is.
    assert_eq!(
        messages(configured(CONFIG, None)),
        [not_lowered("a `VariableStatement`")]
    );
}

#[test]
fn a_package_of_no_config_module_takes_no_override() {
    let checked = |overrides: BTreeMap<String, String>| {
        messages(check_package(
            "@acme/p",
            &[("lib", "export const n: number = 1;\n")],
            &[],
            Some(&overrides),
        ))
    };
    assert_eq!(checked(BTreeMap::new()), [] as [String; 0]);
    assert_eq!(
        checked(BTreeMap::from([("n".to_string(), "2".to_string())])),
        [
            "unknown configuration parameter `n`; declare it in src/config.ts or remove the override with --reset-config n"
        ]
    );
}

/// The form errors of the `config` module `config` (with no overrides):
/// each message and the text it spans.
fn config_form_errors(config: &str) -> Vec<(String, String)> {
    let checked = check_package(
        "@acme/p",
        &[("lib", "export const n: number = 1;\n"), ("config", config)],
        &[],
        Some(&BTreeMap::new()),
    );
    let Err(error) = checked else {
        panic!("{config}: no error");
    };
    error
        .diagnostics
        .into_iter()
        .map(|diagnostic| {
            assert_eq!(
                diagnostic.help,
                [
                    "src/config.ts accepts only exported const primitive literals and exported declare const primitive types"
                ],
                "{config}"
            );
            assert_eq!(diagnostic.span.file, FileId(1), "{config}");
            let at = config
                .get(diagnostic.span.start as usize..diagnostic.span.end as usize)
                .unwrap()
                .to_string();
            (diagnostic.message, at)
        })
        .collect()
}

#[test]
fn a_config_module_of_another_form_takes_no_override() {
    // Upstream's reader reads tokens: its error is at the token it meets,
    // in its words (`expected <TokenKind>`, CD-002).
    let form = config_form_errors;
    let expected = |token: &str| format!("invalid configuration declaration: expected {token}");
    for (config, message, at) in [
        ("const a = 1;\n", expected("Export"), "const"),
        (
            "declare export const a: number;\n",
            expected("Export"),
            "declare",
        ),
        ("export let a = 1;\n", expected("Const"), "let"),
        ("export var a = 1;\n", expected("Const"), "var"),
        (
            "export function f(): void {}\n",
            expected("Const"),
            "function",
        ),
        ("export export const a = 1;\n", expected("Const"), "export"),
        (
            "export declare declare const a: number;\n",
            expected("Const"),
            "declare",
        ),
        (
            "export const { a } = { a: 1 };\n",
            expected("Identifier"),
            "{",
        ),
        (
            "export const a: \"x\" = \"x\";\n",
            expected("Identifier"),
            "\"x\"",
        ),
        ("export const a!: number = 1;\n", expected("Equals"), "!"),
        ("export const a: number;\n", expected("Equals"), ";"),
        ("export const a: string[] = [];\n", expected("Equals"), "["),
        ("export const a = 1, b = 2;\n", expected("Semicolon"), ","),
        ("export const a = 1 + 2;\n", expected("Semicolon"), "+"),
        (
            "export declare const a: number = 1;\n",
            expected("Semicolon"),
            "=",
        ),
        (
            "export const a: object = {};\n",
            "configuration types must be string, number, or boolean".to_string(),
            "object",
        ),
        (
            "export const a: number = (1);\n",
            "configuration defaults must be primitive literals".to_string(),
            "(",
        ),
        (
            "export const a = -\"x\";\n",
            "configuration defaults must be primitive literals".to_string(),
            "\"x\"",
        ),
        (
            "export const a = 1e999;\n",
            "configuration defaults must be primitive literals".to_string(),
            "1e999",
        ),
        (
            "export const a = 1n;\n",
            "configuration defaults must be primitive literals".to_string(),
            "1n",
        ),
        (
            "export const a = null;\n",
            "configuration defaults must be primitive literals".to_string(),
            "null",
        ),
        (
            "export const a: string = 1;\n",
            "configuration default does not match its declared type".to_string(),
            "1",
        ),
        (
            "export declare const a;\n",
            "required configuration needs an explicit primitive type".to_string(),
            "a",
        ),
        (
            "export const a = 1;\nexport const a = 2;\n",
            "duplicate configuration parameter `a`".to_string(),
            "a",
        ),
    ] {
        assert_eq!(form(config), [(message, at.to_string())], "{config}");
    }
}

#[test]
fn a_config_modules_statements_end_and_fail_as_upstreams_reader_reads_them() {
    let form = config_form_errors;
    let expected = |token: &str| format!("invalid configuration declaration: expected {token}");
    // A declaration that runs on to the next line with no `;` ends where
    // the next begins (upstream's semicolon insertion), and one that the
    // next line continues does not.
    // Upstream's tables: a statement may end on any token but an
    // opening bracket, a `,`, an operator or a clause keyword (`export`
    // too, so a `;` of no extent stops before `const`), and a `,` or a
    // word does not continue one; a clause keyword does unless a `:` or a
    // `?` follows it (a property's name).
    for (config, message, at) in [
        ("export const a = 1\n+ 2;\n", expected("Semicolon"), "+"),
        ("export const a = 1\n(2);\n", expected("Semicolon"), "("),
        ("export\nconst a = 1;\n", expected("Const"), ""),
        ("export const a = 1\n, b = 2;\n", expected("Export"), ","),
        ("export const a = 1\nas;\n", expected("Export"), "as"),
        ("export const a = 1\nelse\n", expected("Semicolon"), "else"),
        ("export const a = 1\nelse: 1\n", expected("Export"), "else"),
    ] {
        assert_eq!(form(config), [(message, at.to_string())], "{config}");
    }
    // A syntax error the reader meets first is its error, as upstream's
    // reader runs before its parser.
    assert_eq!(
        form("export const a = 1 export const b = 2;\n"),
        [(expected("Semicolon"), "export".to_string())]
    );
    // The scanner reads a regular expression and a template's middle and
    // tail by context, as the parser and upstream's lexer do: the
    // reader's error at the token, never an error of no diagnostic.
    for (config, at) in [
        ("export const r = /\"/;\n", "/\"/"),
        ("export const a = 1;\nexport const r = /\"/;\n", "/\"/"),
        ("export const a = `${1}\"`;\n", "`${"),
        (
            "export const a = 1;\nexport const t = `a${`b`}c`;\n",
            "`a${",
        ),
        ("export const a = `x${ {a: 1}.a }\"`;\n", "`x${"),
    ] {
        assert_eq!(
            form(config),
            [(
                "configuration defaults must be primitive literals".to_string(),
                at.to_string()
            )],
            "{config}"
        );
    }
    // A `/` after an operand divides; one at the start, or after `;`,
    // begins a regular expression; a template of two substitutions is one
    // template.
    for (config, message, at) in [
        (
            "export const a = 1;\nexport const b = 2;\nconst r = /'/;\n",
            expected("Export"),
            "const",
        ),
        ("export const a = 1 / 2;\n", expected("Semicolon"), "/"),
        ("/'/;\nexport const a = 1;\n", expected("Export"), "/'/"),
        ("export const a = 1;\n/'/;\n", expected("Export"), "/'/"),
        (
            "export const a = `a${1}b${2}\"`;\n",
            "configuration defaults must be primitive literals".to_string(),
            "`a${",
        ),
    ] {
        assert_eq!(form(config), [(message, at.to_string())], "{config}");
    }
    // An error of the scanner comes first, as upstream's lexer's.
    let lexed = messages(check_package(
        "@acme/p",
        &[
            ("lib", "export const n: number = 1;\n"),
            ("config", "export let a = \"x\n"),
        ],
        &[],
        Some(&BTreeMap::new()),
    ));
    assert_eq!(lexed, ["Unterminated string literal."]);
}

#[test]
fn a_config_modules_literal_of_each_form_is_a_parameter() {
    // A literal of each form, with a minus on a number, an empty
    // statement, a comment, and declarations ended by a line break or the
    // end of the module rather than `;`.
    let checked = check_package(
        "@acme/p",
        &[
            ("lib", "export const n: number = 1;\n"),
            (
                "config",
                ";\nexport const a = 'x'\nexport const b = `y`;\nexport const c = -0x10\n/* c */ export declare const e: boolean\nexport const d = true",
            ),
        ],
        &[],
        Some(&BTreeMap::from([("e".to_string(), "true".to_string())])),
    )
    .unwrap();
    assert_eq!(checked.diagnostics, []);
    assert_eq!(
        config_types(&checked),
        [
            ("a".to_string(), "\"x\"".to_string()),
            ("b".to_string(), "\"y\"".to_string()),
            ("c".to_string(), "-16".to_string()),
            ("d".to_string(), "true".to_string()),
            ("e".to_string(), "boolean".to_string()),
        ]
    );
}

#[test]
fn a_config_module_of_many_parameters_is_substituted_in_linear_time() {
    // 20,000 parameters, every one overridden: the check of the overrides'
    // names and the spans' projection back to the author's text grow with
    // the module, not with its square.
    const COUNT: usize = 20_000;
    let mut config = String::new();
    let mut overrides = BTreeMap::new();
    for index in 0..COUNT {
        if index % 2 == 0 {
            writeln!(config, "export const p{index}: number = 1;").unwrap();
        } else {
            writeln!(config, "export declare const p{index}: string;").unwrap();
        }
        overrides.insert(format!("p{index}"), format!("{index}"));
    }
    let started = std::time::Instant::now();
    let checked = check_package(
        "@acme/p",
        &[
            ("lib", "export const n: number = 1;\n"),
            ("config", &config),
        ],
        &[],
        Some(&overrides),
    )
    .unwrap();
    let elapsed = started.elapsed();
    assert_eq!(checked.diagnostics, []);
    assert_eq!(
        checked.typed_ast.internal_modules[&ModulePath::from("config")]
            .values
            .len(),
        COUNT
    );
    assert!(elapsed.as_secs() < 20, "{elapsed:?}");
}

// ---------------------------------------------------------------------
// With errors (INT-026)
// ---------------------------------------------------------------------

#[test]
fn the_forms_lower_in_a_package_with_errors_too() {
    // A type error in the root module: TS2322 alone, and the tree has the
    // re-exported type in the declaration, the finalizer's check and the `config` module's
    // value.
    let checked = check_package(
        "@acme/p",
        &[
            (
                "lib",
                "import { size } from \"./config\";\nexport type { Point } from \"@acme/base\";\nexport function finalizer(key: string, value: number): void {}\nexport const wrong: string = size;\n",
            ),
            ("config", "export const size: number = 2;\n"),
        ],
        &[&base()],
        Some(&BTreeMap::from([("size".to_string(), "5".to_string())])),
    )
    .unwrap();
    let messages: Vec<&str> = checked
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(
        messages,
        ["Type 'number' is not assignable to type 'string'."]
    );
    let typed_ast = &checked.typed_ast;
    assert_eq!(
        checked.declaration.types["Point"].mangled_name.as_str(),
        "@acme/base#Point"
    );
    assert_eq!(
        typed_ast
            .finalizer_argument
            .as_ref()
            .map(|argument| &argument.target),
        Some(&submilli_front_end::Type::Number)
    );
    assert!(
        (0..typed_ast.exprs_len()).any(|id| matches!(
            typed_ast
                .try_expr(submilli_front_end::ExprId(u32::try_from(id).unwrap()))
                .map(|expression| &expression.kind),
            Ok(submilli_front_end::typed_ast::TypedExprKind::Number(value)) if value.to_bits() == 5.0_f64.to_bits()
        )),
        "the override's value is in the tree"
    );
    // A test of a package with an error reads its owner's modules too.
    let test = check_test("import { origin } from \"../src/geo\";\nconst n: string = origin();\n");
    let diagnostics = match test {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.diagnostics,
    };
    let messages: Vec<&str> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(
        messages,
        ["Type 'number' is not assignable to type 'string'."]
    );
}

#[test]
fn a_test_reads_the_statics_of_its_owners_modules_classes() {
    // A class of a module's surface alone: its own statics (which the
    // owner's `runtime_types` clears, I-657) and those it inherits
    // (INT-135, D-756), which a build for the tests exports. Of a public
    // build, the inherited method another function holds is not listed:
    // its call through `Other` is the chain's refusal.
    let owner = [
        ("lib", "export function start(): number { return 0; }\n"),
        (
            "geo",
            "export class Base {\n  static count: number = 1;\n  static label(): string { return \"b\"; }\n}\nexport class Other extends Base {}\n",
        ),
    ];
    let source = "import { Base, Other } from \"../src/geo\";\nfunction main(): number {\n  Other.count = 2;\n  return Base.count + Other.count + Other.label().length;\n}\n";
    let checked = check_test_of(&owner, PackageSurface::WithTestModules, source).unwrap();
    assert_eq!(checked.diagnostics, []);
    assert_eq!(
        called(&checked.typed_ast),
        [
            "mod:@acme/p#geo#Other#static#count#<own>#<get>",
            "mod:@acme/p#geo#Other#static#count#<own>#<set>",
            "mod:@acme/p#geo#Other#static#label"
        ]
    );
    // A module's class the root's surface hides while it shows its
    // subclass (`runtime_types` holds `Base`, statics cleared): the test
    // reads `Base`'s statics through its full declaration (I-657).
    let shared = [
        ("lib", "export { Sub } from \"./geo\";\n"),
        (
            "geo",
            "export class Base {\n  static count: number = 1;\n}\nexport class Sub extends Base {}\n",
        ),
    ];
    let checked = check_test_of(
        &shared,
        PackageSurface::WithTestModules,
        "import { Base, Sub } from \"../src/geo\";\nfunction main(): number {\n  return Base.count + Sub.count;\n}\n",
    )
    .unwrap();
    assert_eq!(checked.diagnostics, []);
    let messages: Vec<String> = match check_test_of(&owner, PackageSurface::Public, source) {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.diagnostics,
    }
    .into_iter()
    .map(|diagnostic| diagnostic.message)
    .collect();
    assert_eq!(
        messages,
        [
            "this compiler cannot lower the static `Base.label` through `Other`, a package's class that inherits it to the runtime's typed AST yet"
        ]
    );
}

#[test]
fn a_tests_unknown_name_is_imported_from_its_owner_only_by_what_the_package_exports() {
    // DIA-002's import suggestions: `start` is the package's (its entry
    // module's) export, so its import names the package; `origin` is a
    // module's the test reads by its path, which the package does not
    // export, so no import names the package for it.
    let diagnostics = match check_test("const a = start();\nconst b = origin();\n") {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.diagnostics,
    };
    let help_of = |name: &str| {
        diagnostics
            .iter()
            .find(|diagnostic| diagnostic.message == format!("Cannot find name '{name}'."))
            .map(|diagnostic| diagnostic.help.clone())
            .unwrap()
    };
    assert!(
        help_of("start")
            .iter()
            .any(|help| help.ends_with("`import { start } from \"@acme/p\";`")),
        "{diagnostics:?}"
    );
    assert!(
        !help_of("origin")
            .iter()
            .any(|help| help.contains("import {")),
        "{diagnostics:?}"
    );
}

/// The message and help of each diagnostic of a package test's `source`
/// of the owner `modules` (built for its tests).
fn test_helps(modules: &[(&str, &str)], source: &str) -> Vec<(String, Vec<String>)> {
    match check_test_of(modules, PackageSurface::WithTestModules, source) {
        Ok(checked) => checked.diagnostics,
        Err(error) => error.diagnostics,
    }
    .into_iter()
    .map(|diagnostic| (diagnostic.message, diagnostic.help))
    .collect()
}

#[test]
fn a_tests_relative_import_that_names_no_module_says_why() {
    // DIA-006 (upstream's `populate_test_module_import`): the test
    // `tests/geo.test` imports its owner's `src/` modules by path.
    let owner = [
        ("lib", "export const a = 1;\n"),
        (
            "util",
            "export const u = 1;\nconst hidden = 2;\nexport const h = hidden;\n",
        ),
    ];
    let helps_of = |source: &str| {
        let found = test_helps(&owner, source);
        assert_eq!(found.len(), 1, "{source}: {found:?}");
        found.into_iter().next().unwrap().1
    };
    // The entry module: by the package's name.
    assert_eq!(
        helps_of("import { a } from \"../src/lib\";\nconsole.log(a);\n"),
        ["`../src/lib` is the package's entry module: import it by name: `\"@acme/p\"`"]
    );
    // A near miss among the modules of `src/`.
    assert_eq!(
        helps_of("import { u } from \"../src/utl\";\nconsole.log(u);\n"),
        ["did you mean `../src/util`?", "modules: ../src/util"]
    );
    // Outside `src/`.
    assert_eq!(
        helps_of("import { u } from \"../lib/x\";\nconsole.log(u);\n"),
        [
            "`../lib/x` resolves to `lib/x`, outside the package's `src/`: move shared code into `src/` (e.g. `../src/x`) or import the other package by name"
        ]
    );
    // Past the package's root.
    assert_eq!(
        helps_of("import { u } from \"../../x\";\nconsole.log(u);\n"),
        [
            "`../../x` climbs above the package root: a test may import only its own package's `src/` modules by relative path; import another package by name: `import { … } from \"@org/pkg\"`"
        ]
    );
    // A name the module declares and does not export.
    let helps = helps_of("import { hidden } from \"../src/util\";\nconsole.log(hidden);\n");
    assert!(
        helps.contains(&"`hidden` is not exported from `../src/util`: add `export` to `hidden` in `src/util`; non-entry exports reach only this package's tests, never programs or `submilli docs`".to_string()),
        "{helps:?}"
    );
    // A name it does not declare: no such note.
    let helps = helps_of("import { nope } from \"../src/util\";\nconsole.log(nope);\n");
    assert!(
        !helps
            .iter()
            .any(|help| help.contains("is not exported from")),
        "{helps:?}"
    );
    // An owner of its entry module alone.
    let alone = [("lib", "export const a = 1;\n")];
    let found = test_helps(
        &alone,
        "import { u } from \"../src/util\";\nconsole.log(u);\n",
    );
    assert_eq!(
        found.first().map(|(_, helps)| helps.clone()),
        Some(vec![
            "`src/` has no modules besides the entry module".to_string()
        ]),
        "{found:?}"
    );
}
