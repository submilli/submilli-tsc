//! A package's typed AST and declaration through the API (INT-007,
//! D-715..D-722): the modules lowered into one tree under upstream's mangled
//! names, the root's exports, each other module's surface, the declaration's
//! values, types, `runtime_types` and `runtime_generics`, and the planned
//! refusals of what a package cannot export yet. The parity crate compiles,
//! links and runs packages through upstream's back end, and compares their
//! declarations with upstream's front end's
//! (`submilli-tsc-contract-parity/tests/packages.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::collections::BTreeMap;

use common::runtime_groups;
use submilli_front_end::{
    AccessorSig, CheckedPackage, CompileError, FileId, FrontEnd, ModulePath, PackageDeclaration,
    PackageModule, PackageRequest, PackageSurface, PredicateKind, ScriptRequest, Sources, Type,
    TypeKind, ValueKind, Visibility,
    typed_ast::{TypedExprKind, TypedStmtKind, TypedTypeDecl},
};
use submilli_tsc::TscFrontEnd;

/// The check of the package `name` of `modules` (each a module path and its
/// text; the root module `lib`), against the runtime's declarations and
/// `config`'s overrides.
fn check_with(
    name: &str,
    modules: &[(&str, &str)],
    config: Option<&BTreeMap<String, String>>,
) -> Result<CheckedPackage, CompileError> {
    check_against(name, modules, config, &[])
}

/// [`check_with`] against the declarations `dependencies` too.
fn check_against(
    name: &str,
    modules: &[(&str, &str)],
    config: Option<&BTreeMap<String, String>>,
    dependencies: &[&PackageDeclaration],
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
    TscFrontEnd.check_package(&PackageRequest {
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
        surface: PackageSurface::Public,
    })
}

/// The check of the package `@acme/p` of `modules`, which must lower.
fn lowered(modules: &[(&str, &str)]) -> CheckedPackage {
    let checked = check_with("@acme/p", modules, None).unwrap();
    assert_eq!(checked.diagnostics, [], "{modules:?}");
    checked
}

/// The messages of the check of the package `name` of `modules`.
fn messages_of(name: &str, modules: &[(&str, &str)]) -> Vec<String> {
    match check_with(name, modules, None) {
        Ok(checked) => checked
            .diagnostics
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect(),
        Err(error) => {
            assert!(error.fatal.is_none(), "{:?}", error.fatal);
            error
                .diagnostics
                .into_iter()
                .map(|diagnostic| diagnostic.message)
                .collect()
        }
    }
}

/// The STC0025 message of `construct`.
fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

#[test]
fn every_module_is_lowered_under_its_mangled_names() {
    let checked = lowered(&[
        (
            "lib",
            "import { inner } from \"./a/b\";\nexport function outer(): number { return inner() + kept; }\nconst kept: number = 1;\n",
        ),
        (
            "a/b",
            "export function inner(): number { return hidden; }\nconst hidden: number = 2;\n",
        ),
    ]);
    let typed_ast = &checked.typed_ast;
    let functions: Vec<&str> = typed_ast
        .functions
        .iter()
        .map(|function| function.mangled_name.as_str())
        .collect();
    assert_eq!(functions, ["mod:@acme/p#a/b#inner", "@acme/p#outer"]);
    // A name the root does not export is its module's, of the root too.
    let globals: Vec<&str> = typed_ast
        .globals
        .iter()
        .map(|global| global.mangled_name.as_str())
        .collect();
    assert_eq!(globals, ["mod:@acme/p#a/b#hidden", "mod:@acme/p#lib#kept"]);
    let surface = &typed_ast.internal_modules[&ModulePath::from("a/b")];
    assert_eq!(surface.values.keys().collect::<Vec<_>>(), ["inner"]);
    assert_eq!(surface.unexported.iter().collect::<Vec<_>>(), ["hidden"]);
    assert_eq!(typed_ast.package_root_module, Some(ModulePath::from("lib")));
    assert_eq!(
        checked.declaration.values.keys().collect::<Vec<_>>(),
        ["outer"]
    );
}

#[test]
fn a_value_the_root_re_exports_is_the_packages_under_its_public_name() {
    let checked = lowered(&[
        (
            "lib",
            "export { twice as double } from \"./math\";\nexport type { Unit } from \"./math\";\n",
        ),
        (
            "math",
            "export type Unit = { n: number };\nexport function twice(u: Unit): number { return u.n * 2; }\n",
        ),
    ]);
    let entries: Vec<(&str, &str)> = checked
        .typed_ast
        .exports
        .iter()
        .map(|entry| (entry.public_name.as_str(), entry.target.as_str()))
        .collect();
    // A type is never rebranded.
    assert_eq!(
        entries,
        [
            ("@acme/p#double", "mod:@acme/p#math#twice"),
            ("mod:@acme/p#math#Unit", "mod:@acme/p#math#Unit")
        ]
    );
    let double = &checked.declaration.values["double"];
    assert_eq!(double.mangled_name.as_str(), "@acme/p#double");
    assert_eq!(double.name, "double");
    assert_eq!(
        checked.declaration.types["Unit"].mangled_name.as_str(),
        "mod:@acme/p#math#Unit"
    );
    assert!(
        checked
            .declaration
            .runtime_types
            .contains_key("mod:@acme/p#math#Unit")
    );
}

#[test]
fn a_class_s_statics_are_its_modules_unexported_names_and_cleared_in_runtime_types() {
    let checked = lowered(&[
        ("lib", "export { C } from \"./c\";\n"),
        (
            "c",
            "export class C {\n  static made: number = 0;\n  static make(): C { return new C(); }\n}\n",
        ),
    ]);
    let surface = &checked.typed_ast.internal_modules[&ModulePath::from("c")];
    assert_eq!(
        surface.unexported.iter().collect::<Vec<_>>(),
        ["C.made", "C.make"]
    );
    let TypeKind::Class {
        statics,
        static_fields,
        ..
    } = &checked.declaration.types["C"].kind
    else {
        panic!("a class");
    };
    assert_eq!(statics.keys().collect::<Vec<_>>(), ["make"]);
    assert_eq!(static_fields.keys().collect::<Vec<_>>(), ["made"]);
    let TypeKind::Class {
        statics,
        static_fields,
        ..
    } = &checked.declaration.runtime_types["mod:@acme/p#c#C"].kind
    else {
        panic!("a class");
    };
    assert!(statics.is_empty() && static_fields.is_empty());
    // The statics' globals and functions are exported under their own
    // names, with the class.
    let entries: Vec<&str> = checked
        .typed_ast
        .exports
        .iter()
        .map(|entry| entry.public_name.as_str())
        .collect();
    assert!(
        entries.contains(&"mod:@acme/p#c#C#static#made")
            && entries.contains(&"mod:@acme/p#c#C#static#make"),
        "{entries:?}"
    );
}

#[test]
fn a_static_whose_name_holds_the_static_segment_is_its_classs() {
    // `C#static#a#static#b` is `C`'s static `a#static#b`: the module
    // declares it beside `C.m`.
    let checked = lowered(&[
        ("lib", "export { C } from \"./c\";\n"),
        (
            "c",
            "export class C {\n  static \"a#static#b\": number = 1;\n  static m(): number { return 2; }\n}\n",
        ),
    ]);
    let surface = &checked.typed_ast.internal_modules[&ModulePath::from("c")];
    assert_eq!(
        surface.unexported.iter().collect::<Vec<_>>(),
        ["C.a#static#b", "C.m"]
    );
}

#[test]
fn generic_functions_and_their_public_names_are_runtime_generics() {
    let checked = lowered(&[
        ("lib", "export { first } from \"./g\";\n"),
        (
            "g",
            "export function first<T>(xs: T[]): T | undefined { return xs[0]; }\n",
        ),
    ]);
    let generics: Vec<&str> = checked
        .declaration
        .runtime_generics
        .iter()
        .map(submilli_front_end::MangledName::as_str)
        .collect();
    assert_eq!(generics, ["@acme/p#first", "mod:@acme/p#g#first"]);
}

#[test]
fn a_local_type_an_export_names_is_a_runtime_type() {
    // TypeScript lets an exported signature name a type declared in a
    // block; a consumer finds its type by its lifted name (D-716).
    let checked = lowered(&[(
        "lib",
        "export function make() {\n  interface Local { x: number }\n  const local: Local = { x: 1 };\n  return local;\n}\n",
    )]);
    assert!(
        checked
            .declaration
            .runtime_types
            .keys()
            .any(|name| name.contains("Local%")),
        "{:?}",
        checked.declaration.runtime_types.keys().collect::<Vec<_>>()
    );
}

#[test]
fn a_package_with_errors_lowers_with_the_checkers_diagnostics_alone() {
    let checked = check_with(
        "@acme/p",
        &[
            (
                "lib",
                "import { n } from \"./m\";\nexport const s: string = n;\nexport function f(): number { return n; }\n",
            ),
            ("m", "export const n: number = 1;\n"),
        ],
        None,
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
    assert_eq!(
        checked.declaration.values.keys().collect::<Vec<_>>(),
        ["f", "s"]
    );
}

#[test]
fn an_error_in_any_module_covers_its_reads_in_every_module() {
    // The covering of the checker's errors is one walk of every module:
    // an error of a module walked before another is not forgotten.
    let implicit_any = "Parameter 'x' implicitly has an 'any' type.";
    for modules in [
        vec![
            (
                "lib",
                "import \"./a\";\nexport function zz(): number { return 1; }\n",
            ),
            (
                "a",
                "function k(x) { return x + 1; }\nconst r = k(2);\nconsole.log(r);\n",
            ),
        ],
        vec![
            (
                "lib",
                "import type { T } from \"./types\";\nfunction id(x) { return x; }\nexport function g(t: T): number { return id(t.a); }\n",
            ),
            ("types", "export interface T { a: number }\n"),
        ],
        // A declaration of one module holding an error, read in another.
        vec![
            (
                "lib",
                "import { k } from \"./a\";\nexport function g(): number { return k(1); }\n",
            ),
            ("a", "export function k(x) { return x + 1; }\n"),
        ],
    ] {
        let checked = check_with("@acme/p", &modules, None).unwrap();
        let messages: Vec<&str> = checked
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        assert_eq!(messages, [implicit_any], "{modules:?}");
    }
}

#[test]
fn an_imported_aliass_default_type_argument_is_filled() {
    // Through an import by name, the pin's alias of `Foo` holds the written
    // arguments alone; the label holds one for each parameter, a default
    // filled (the declaration's default itself is CD-036's refusal, which
    // a module that is no export of the root's does not reach here).
    for modules in [
        vec![
            (
                "lib",
                "import { Foo } from \"./input\";\nconst x: Foo = {};\nconsole.log(x);\n",
            ),
            ("input", "export type Foo<T = string> = { t?: T };\n"),
        ],
        vec![
            (
                "lib",
                "import { Q } from \"./mid\";\nconst x: Q = {};\nconsole.log(x);\n",
            ),
            ("mid", "export { Q } from \"./input\";\n"),
            ("input", "export type Q<T = string> = { t?: T };\n"),
        ],
        vec![
            (
                "lib",
                "import { P } from \"./input\";\nconst x: P<number> = { a: 1 };\nconsole.log(x);\n",
            ),
            ("input", "export type P<A, B = string> = { a: A; b?: B };\n"),
        ],
    ] {
        let checked = check_with("@acme/p", &modules, None).unwrap();
        let messages: Vec<&str> = checked
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .filter(|message| !message.contains("the default of the type parameter"))
            .collect();
        assert_eq!(messages, Vec::<&str>::new(), "{modules:?}");
    }
}

#[test]
fn an_import_equals_of_an_own_module_has_the_checkers_error_alone() {
    let checked = check_with(
        "@acme/p",
        &[
            (
                "lib",
                "import x = require(\"./a\");\nexport const v: number = x.k;\n",
            ),
            ("a", "export const k: number = 1;\n"),
        ],
        None,
    )
    .unwrap();
    let messages: Vec<&str> = checked
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(
        messages[0].starts_with("Import assignment cannot be used"),
        "{messages:?}"
    );
}

#[test]
fn a_member_of_an_own_modules_namespace_import_is_the_name_it_names() {
    let checked = lowered(&[
        (
            "lib",
            "import * as m from \"./m\";\nexport function total(): number { return m.add(m.base, 2); }\n",
        ),
        (
            "m",
            "export const base: number = 40;\nexport function add(a: number, b: number): number { return a + b; }\n",
        ),
    ]);
    assert_eq!(checked.typed_ast.functions.len(), 2);
    // The namespace's object read as a value is CD-018's (EXT-001).
    let messages = messages_of(
        "@acme/p",
        &[
            (
                "lib",
                "import * as m from \"./m\";\nexport function count(): number { const o = m; return o.base; }\n",
            ),
            ("m", "export const base: number = 40;\n"),
        ],
    );
    assert_eq!(messages, [not_lowered("the namespace `m` read as a value")]);
    // A class through it read as a value is the class's refusal.
    let messages = messages_of(
        "@acme/p",
        &[
            (
                "lib",
                "import * as m from \"./m\";\nexport function make(): number { const K = m.C; return 0; }\n",
            ),
            ("m", "export class C {}\n"),
        ],
    );
    assert_eq!(messages, [not_lowered("the class `m.C` read as a value")]);
}

#[test]
fn an_enum_through_an_own_modules_namespace_import_is_the_enum_it_names() {
    let enum_module = ("m", "export enum E { A, B }\n");
    // Its member is the enum's, as through the enum's name.
    let checked = lowered(&[
        (
            "lib",
            "import * as m from \"./m\";\nexport function b(): number { return m.E.B; }\n",
        ),
        enum_module,
    ]);
    assert_eq!(checked.typed_ast.functions.len(), 1);
    // The enum read as a value is the enum's one refusal (row
    // `enum-forms`).
    let messages = messages_of(
        "@acme/p",
        &[
            (
                "lib",
                "import * as m from \"./m\";\nexport function f(): number { const e = m.E; return 0; }\n",
            ),
            enum_module,
        ],
    );
    assert_eq!(messages, [not_lowered("the enum `m.E` as a value")]);
}

#[test]
fn a_class_re_exported_through_a_chain_of_modules_is_refused_once() {
    let mut modules: Vec<(String, String)> =
        vec![("lib".into(), "export * from \"./m0\";\n".into())];
    for at in 0..5 {
        modules.push((
            format!("m{at}"),
            format!("export * from \"./m{}\";\n", at + 1),
        ));
    }
    modules.push((
        "m5".into(),
        "export class C { static _v: number = 1; static get v(): number { return C._v; } }\n\
         export interface I { m(): number }\n\
         export class H { private h: number = 1; }\n\
         export interface J extends H {}\n"
            .into(),
    ));
    let modules: Vec<(&str, &str)> = modules
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    // (`C`'s static accessor is in the declaration, CD-038.)
    let messages = messages_of("@acme/p", &modules);
    assert_eq!(messages.len(), 1, "{messages:#?}");
    assert!(messages[0].contains("the interface `J`"), "{messages:#?}");
}

#[test]
fn an_exported_type_parameters_default_is_in_the_declaration_and_a_consumers() {
    // CD-036: a function's, an interface's and a later parameter's default
    // naming an earlier one.
    let checked = lowered(&[(
        "lib",
        "export function id<T = number>(x: T): T { return x; }\nexport interface Box<T = string> { value: T; }\nexport interface Pair<A = number, B = A> { a: A; b: B; }\n",
    )]);
    let Some(ValueKind::Function { generics, .. }) = checked
        .declaration
        .values
        .get("id")
        .map(|value| &value.kind)
    else {
        panic!("{:?}", checked.declaration.values);
    };
    assert_eq!(generics.defaults.get("T"), Some(&Type::Number));
    let Some(TypeKind::Interface { generics, .. }) = checked
        .declaration
        .types
        .get("Pair")
        .map(|symbol| &symbol.kind)
    else {
        panic!("{:?}", checked.declaration.types);
    };
    assert_eq!(generics.defaults.get("A"), Some(&Type::Number));
    assert!(
        matches!(generics.defaults.get("B"), Some(Type::TypeVar(name)) if name == "A"),
        "{generics:?}"
    );
    // A consumer leaves the type arguments out, as TypeScript's.
    let package = [(
        "lib",
        "export function id<T = number>(x: T): T { return x; }\nexport interface Box<T = string> { value: T; }\nexport interface Pair<A = number, B = A> { a: A; b: B; }\n",
    )];
    assert_eq!(
        script_messages(
            &package,
            "import { id, Box, Pair } from \"@acme/p\";\nfunction main(): number {\n  const b: Box = { value: \"s\" };\n  const p: Pair = { a: 1, b: 2 };\n  console.log(b.value);\n  return id(1) + p.a + p.b;\n}\n",
        ),
        Vec::<String>::new()
    );
    // And the defaults' types are checked: TS2322 at each.
    let messages = script_messages(
        &package,
        "import { Box, Pair } from \"@acme/p\";\nfunction main(): number {\n  const b: Box = { value: 1 };\n  const p: Pair<string> = { a: \"x\", b: 2 };\n  return 0;\n}\n",
    );
    assert_eq!(
        messages,
        [
            "Type 'number' is not assignable to type 'string'.",
            "Type 'number' is not assignable to type 'string'.",
        ]
    );
    // One the package keeps to itself is TypeScript's, lowered.
    lowered(&[(
        "lib",
        "function id<T = number>(x: T): T { return x; }\nexport function one(): number { return id(1); }\n",
    )]);
}

#[test]
fn what_the_runtime_calls_itself_is_a_planned_refusal() {
    assert_eq!(
        messages_of(
            "@acme/p",
            &[("lib", "export function finalizer(value: number): void {}\n")]
        ),
        [not_lowered("a package's `finalizer` export")]
    );
    assert_eq!(
        messages_of(
            "@functions/hello",
            &[(
                "lib",
                "export function run(name: string): string { return name; }\n"
            )]
        ),
        [not_lowered("the `run` export of a `@functions/` package")]
    );
    // A `run` of any other package is an ordinary export.
    lowered(&[(
        "lib",
        "export function run(name: string): string { return name; }\n",
    )]);
}

#[test]
fn re_exports_a_package_cannot_express_yet_are_planned_refusals() {
    assert_eq!(
        messages_of(
            "@acme/p",
            &[
                ("lib", "export * as ns from \"./m\";\n"),
                ("m", "export const a: number = 1;\n"),
            ]
        ),
        [not_lowered(
            "a re-export of a module's namespace (`export * as ns from …`) from a package"
        )]
    );
    let messages = messages_of(
        "@acme/p",
        &[("lib", "export { readText } from \"submilli:fs\";\n")],
    );
    assert!(
        messages.contains(&not_lowered(
            "a re-export of another package's names from a package"
        )),
        "{messages:?}"
    );
}

#[test]
fn config_overrides_are_a_planned_refusal_and_none_leave_the_module_as_written() {
    let modules = [
        (
            "lib",
            "import { size } from \"./config\";\nexport const twice: number = size * 2;\n",
        ),
        ("config", "export const size: number = 2;\n"),
    ];
    let empty = BTreeMap::new();
    assert_eq!(
        check_with("@acme/p", &modules, Some(&empty))
            .unwrap()
            .diagnostics,
        []
    );
    let overrides = BTreeMap::from([("size".to_string(), "3".to_string())]);
    let checked = check_with("@acme/p", &modules, Some(&overrides)).unwrap();
    // Its help says what it waits for, whatever else the check reports.
    assert_eq!(
        checked.diagnostics.first().map(|diagnostic| diagnostic.help.clone()),
        Some(vec![
            "a package cannot be compiled with overrides of its `config` module until the compiler substitutes them (owner INT-134): compile it with none"
                .to_string()
        ])
    );
    let messages: Vec<&str> = checked
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            not_lowered(
                "the install-time overrides of the `config` module of the package `@acme/p`"
            )
            .as_str()
        ]
    );
    // At the `config` module's file (the second); of a package of none, at
    // the root module's (here the second too, after another module).
    assert_eq!(checked.diagnostics[0].span.file, FileId(1));
    let checked = check_with(
        "@acme/p",
        &[
            ("other", "export const n: number = 1;\n"),
            ("lib", "export const m: number = 2;\n"),
        ],
        Some(&overrides),
    )
    .unwrap();
    assert_eq!(checked.diagnostics.len(), 1, "{:?}", checked.diagnostics);
    assert_eq!(checked.diagnostics[0].span.file, FileId(1));
}

#[test]
fn a_module_whose_path_holds_the_names_separator_is_a_planned_refusal() {
    // `a`'s `C.s` and `a#C#static`'s `s` would both be
    // `mod:@acme/p#a#C#static#s`.
    let modules = [
        (
            "lib",
            "import { C } from \"./a\";\nimport { s } from \"./a#C#static\";\nexport function g(): number { return C.s + s; }\n",
        ),
        ("a", "export class C {\n  static s: number = 1;\n}\n"),
        ("a#C#static", "export let s: number = 2;\n"),
    ];
    assert_eq!(
        messages_of("@acme/p", &modules),
        [not_lowered(
            "the module `a#C#static`, whose path holds `#`,"
        )]
    );
}

#[test]
fn a_script_s_import_of_a_relative_module_is_still_refused() {
    // A script has no other module (a package test's imports of its
    // owner's modules are INT-134's).
    let (_, diagnostics) =
        common::typecheck_to_typed_ast("import { a } from \"./a\";\nconsole.log(a);\n", FileId(0));
    assert!(!diagnostics.is_empty());
}

/// The messages of the check of the script `source` against the
/// declaration of the package `@acme/p` of `modules` (which must lower), and
/// whether the script lowers.
fn script_messages(modules: &[(&str, &str)], source: &str) -> Vec<String> {
    script_messages_against(&lowered(modules).declaration, source)
}

/// The messages of the check of the script `source` against the
/// declaration `package`.
fn script_messages_against(package: &PackageDeclaration, source: &str) -> Vec<String> {
    let [prelude, host, stdlib] = runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let dependencies = [package];
    let request = ScriptRequest {
        stdlib: &stdlib,
        dependencies: &dependencies,
        ..ScriptRequest::new(&prelude, &host)
    };
    let diagnostics = match TscFrontEnd
        .parse_script(source.to_string(), FileId(0))
        .check(&request)
    {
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

const STATICS: [(&str, &str); 3] = [
    (
        "lib",
        "export { Base } from \"./base\";\nexport { Sub } from \"./sub\";\n",
    ),
    (
        "base",
        "export class Base {\n  static count: number = 0;\n  static label(): string { return \"base\"; }\n}\n",
    ),
    (
        "sub",
        "import { Base } from \"./base\";\nexport class Sub extends Base {}\n",
    ),
];

#[test]
fn a_script_reads_writes_and_calls_a_packages_statics_through_their_class() {
    let messages = script_messages(
        &STATICS,
        "import { Base } from \"@acme/p\";\nfunction main(): number {\n  Base.count = Base.count + 1;\n  Base.count += 1;\n  console.log(Base.label());\n  return Base.count;\n}\n",
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn a_static_through_a_packages_subclass_that_inherits_it_is_a_planned_refusal() {
    for (source, member) in [
        ("console.log(Sub.label());", "label"),
        ("console.log(Sub.count);", "count"),
    ] {
        let messages = script_messages(
            &STATICS,
            &format!(
                "import {{ Sub }} from \"@acme/p\";\nfunction main(): number {{\n  {source}\n  return 0;\n}}\n"
            ),
        );
        assert_eq!(
            messages,
            [not_lowered(&format!(
                "the static `Base.{member}` through `Sub`, a package's class that inherits it"
            ))],
            "{source}"
        );
    }
}

/// The writes of a static field through a class `Mine` and the reads
/// through `super` in its statics, each a statement of `main` or a static
/// method of `Mine`.
const STATIC_WRITES: [&str; 12] = [
    "Mine.count = 3;",
    "Mine.count += 1;",
    "Mine.count++;",
    "--Mine.count;",
    "Mine[\"count\"] = 3;",
    "[Mine.count] = [3];",
    "({ a: Mine.count } = { a: 3 });",
    "Mine.count ||= 3;",
    "static w(): void { this.count = 3; }",
    "static w(): void { this[\"count\"] += 1; }",
    "static w(): void { super.count = 3; }",
    "static r(): number { return super.count; }",
];

/// The script of `form` (of [`STATIC_WRITES`]) over `Mine extends base`,
/// whose `main` returns `Mine.count` (over `Base`) or `0`.
fn static_write_script(base: &str, form: &str) -> String {
    let returned = if base == "Base" { "Mine.count" } else { "0" };
    let (member, statement) = if form.starts_with("static") {
        (form, "")
    } else {
        ("", form)
    };
    format!(
        "import {{ {base} }} from \"@acme/p\";\nclass Mine extends {base} {{\n  {member}\n}}\nfunction main(): number {{\n  {statement}\n  return {returned};\n}}\n"
    )
}

#[test]
fn a_write_of_a_packages_static_through_a_scripts_subclass_lowers() {
    // `Mine extends Base`: JavaScript's write gives `Mine` an own property,
    // and a read before it reads `Base`'s.
    for form in STATIC_WRITES {
        let messages = script_messages(&STATICS, &static_write_script("Base", form));
        assert_eq!(messages, Vec::<String>::new(), "{form}");
    }
}

#[test]
fn a_write_of_a_packages_static_through_a_scripts_subclass_of_its_subclass_is_a_planned_refusal() {
    for form in STATIC_WRITES {
        let messages = script_messages(&STATICS, &static_write_script("Sub", form));
        assert_eq!(
            messages,
            [not_lowered(
                "the static `Base.count` through `Sub`, a package's class that inherits it"
            )],
            "{form}"
        );
    }
}

#[test]
fn a_write_of_a_dependencys_static_through_a_packages_subclass_lowers_or_is_refused() {
    // As a script's (`static_write_script`), in a package over `STATICS`.
    let dependency = lowered(&STATICS).declaration;
    for base in ["Base", "Sub"] {
        for form in STATIC_WRITES {
            let module = static_write_script(base, form)
                .replace("function main(): number", "export function main(): number");
            let module = module.replace("class Mine", "export class Mine");
            let messages: Vec<String> =
                match check_against("@acme/q", &[("lib", &module)], None, &[&dependency]) {
                    Ok(checked) => checked.diagnostics,
                    Err(error) => {
                        assert!(error.fatal.is_none(), "{form}: {:?}", error.fatal);
                        error.diagnostics
                    }
                }
                .into_iter()
                .map(|diagnostic| diagnostic.message)
                .collect();
            let expected = if base == "Base" {
                Vec::new()
            } else {
                vec![not_lowered(
                    "the static `Base.count` through `Sub`, a package's class that inherits it",
                )]
            };
            assert_eq!(messages, expected, "{base}: {form}");
        }
    }
}

const ACCESSORS: [(&str, &str); 1] = [(
    "lib",
    "export class Base {\n  v: number = 2;\n  get g(): number { return this.v * 10; }\n  set g(n: number) { this.v = n; }\n}\n",
)];

#[test]
fn a_packages_accessor_through_super_lowers_in_a_script_and_a_package() {
    // Each half of the base's declaration called on the instance
    // (`SuperGet`, `SuperSet`), by name, by a literal key and compound,
    // through a class of the tree between (D-725 (23)).
    let classes = "class Between extends Base {}\nexport class Mine extends Between {\n  get g(): number { return super.g + 1; }\n  set g(n: number) { super[\"g\"] = n; }\n  bump(): number { super.g += 1; return this.v; }\n}\n";
    let script = format!(
        "import {{ Base }} from \"@acme/p\";\n{}function main(): number {{\n  return new Mine().bump();\n}}\n",
        classes.replace("export class", "class")
    );
    assert_eq!(script_messages(&ACCESSORS, &script), Vec::<String>::new());
    let dependency = lowered(&ACCESSORS).declaration;
    let module = format!("import {{ Base }} from \"@acme/p\";\n{classes}");
    let checked = check_against("@acme/q", &[("lib", &module)], None, &[&dependency]).unwrap();
    assert_eq!(checked.diagnostics, []);
}

#[test]
fn a_runtime_classs_accessor_through_super_is_no_internal_failure() {
    // A class of the global scope's (`Map.size`), which a class of the
    // script extends since INT-071: the accessor's half is read through
    // `super` as a dependency's is (the validator's `super_accessors`).
    let messages = script_messages(
        &ACCESSORS,
        "class M extends Map<string, number> {\n  get size(): number { return super.size + 1; }\n}\nfunction main(): number {\n  return new M().size;\n}\n",
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn a_packages_abstract_member_is_no_member_through_super_and_a_field_implements_it() {
    // The declaration's `abstract_member` (CD-030), read off a caller's
    // package as off the script's own class: `super.m()` of an abstract
    // method and `super.x` of an abstract accessor (the pin's TS2513,
    // under a suppression directive) are refused, a field over each is
    // the instance's own property, and a concrete member of the same
    // class is called through `super`.
    const SHAPES: [(&str, &str); 1] = [(
        "lib",
        "export abstract class Shape {\n  abstract area(): number;\n  abstract get label(): string;\n  twice(): number { return this.area() * 2; }\n}\n",
    )];
    let refused = "import { Shape } from \"@acme/p\";\nclass Sq extends Shape {\n  area(): number {\n    // @ts-ignore\n    return super.area();\n  }\n  get label(): string {\n    // @ts-ignore\n    return super.label;\n  }\n}\nfunction main(): number {\n  return new Sq().area();\n}\n";
    assert_eq!(
        script_messages(&SHAPES, refused),
        [
            "this compiler cannot lower the call through `super` of the abstract method `area` of the class `Shape` to the runtime's typed AST yet",
            "this compiler cannot lower the member `super.label` of a base read through `super` to the runtime's typed AST yet",
        ]
    );
    let implemented = "import { Shape } from \"@acme/p\";\nclass F extends Shape {\n  area = (): number => 3;\n  label = \"f\";\n  twice(): number { return super.twice() + 1; }\n}\nfunction main(): number {\n  return new F().twice();\n}\n";
    assert_eq!(script_messages(&SHAPES, implemented), Vec::<String>::new());
}

#[test]
fn a_packages_private_names_are_flagged_in_its_declaration_and_no_part_of_its_surface() {
    // CD-028 (INT-130): an exported class's private members (an
    // auto-accessor's storage among them) are in its declaration, each
    // flagged, for a consumer to lay out a subclass; the class's rendered
    // surface has none of them, so a consumer's read of one is the
    // checker's error alone, and a consumer's subclass declares a private
    // name of the same text as its own.
    const COUNTER: [(&str, &str); 1] = [(
        "lib",
        "export class Counter {\n  #count = 0;\n  static #made = 0;\n  accessor step = 1;\n  #bump(): void { this.#count += this.step; }\n  get #twice(): number { return this.#count * 2; }\n  tick(): number { this.#bump(); Counter.#made++; return this.#twice; }\n}\n",
    )];
    let declaration = lowered(&COUNTER).declaration;
    let TypeKind::Class {
        fields,
        methods,
        accessors,
        static_fields,
        ..
    } = &declaration.types["Counter"].kind
    else {
        panic!("no class");
    };
    for private in ["#count", "#step_accessor_storage"] {
        assert!(fields[private].private_name, "{private}");
        assert_eq!(fields[private].visibility, Visibility::Private);
    }
    assert!(!fields["step"].private_name);
    assert!(methods["#bump"].private_name);
    assert!(accessors.iter().any(|accessor| matches!(
        accessor,
        submilli_front_end::AccessorSig::Getter { name, private_name: true, .. } if name == "#twice"
    )));
    assert!(static_fields["#made"].private_name);
    let used = "import { Counter } from \"@acme/p\";\nfunction main(): number {\n  const c = new Counter();\n  c.step = 2;\n  return c.tick() + c.step;\n}\n";
    assert_eq!(script_messages(&COUNTER, used), Vec::<String>::new());
    let subclass = "import { Counter } from \"@acme/p\";\nclass Sub extends Counter {\n  #count = 10;\n  more(): number { return this.#count + this.tick(); }\n}\nfunction main(): number {\n  return new Sub().more();\n}\n";
    assert_eq!(script_messages(&COUNTER, subclass), Vec::<String>::new());
    let read = "import { Counter } from \"@acme/p\";\nfunction main(): number {\n  const c = new Counter();\n  return c.#count;\n}\n";
    let found = script_messages(&COUNTER, read);
    assert!(
        !found.is_empty()
            && found
                .iter()
                .all(|message| !message.starts_with("this compiler cannot lower")),
        "{found:?}"
    );
}

#[test]
fn a_utility_applied_inside_its_own_argument_lowers_in_a_package() {
    // `Partial<Node>` inside `Node`: the alias the lowering synthesizes
    // (SUB-2154), in `runtime_types`, where a consumer finds what the
    // declaration's types name (D-725 (25)); the engine's
    // `exported_signature_types` takes it for a block's type (I-621,
    // upstream's).
    let checked = lowered(&[
        (
            "lib",
            "export { make, count } from \"./b\";\nexport type { Node } from \"./b\";\n",
        ),
        (
            "b",
            "export interface Node { name: string; kids: Partial<Node>[] }\nexport function make(): Node { return { name: \"r\", kids: [{ name: \"k\" }] }; }\nexport function count(n: Partial<Node>): number { return n.kids === undefined ? 1 : n.kids.length + 1; }\n",
        ),
    ]);
    assert!(checked.declaration.values.contains_key("count"));
    let alias = &checked.declaration.runtime_types["mod:@acme/p#lib#Partial%u1"];
    assert!(matches!(alias.kind, TypeKind::Alias { .. }), "{alias:?}");
}

#[test]
fn an_optional_static_field_is_declared_with_undefined() {
    // The global's type, which a dependent imports (D-725 (24)).
    let checked = lowered(&[(
        "lib",
        "export class Base {\n  static label?: string = \"a\";\n  static count: number = 1;\n}\n",
    )]);
    let TypeKind::Class { static_fields, .. } = &checked.declaration.types["Base"].kind else {
        panic!("a class");
    };
    assert_eq!(
        static_fields["label"].ty,
        submilli_front_end::Type::union(vec![
            submilli_front_end::Type::String,
            submilli_front_end::Type::Undefined
        ])
    );
    assert!(static_fields["label"].optional);
    assert_eq!(static_fields["count"].ty, submilli_front_end::Type::Number);
}

#[test]
fn a_static_through_a_scripts_subclass_of_a_packages_subclass_is_a_planned_refusal() {
    // `Mine extends Sub extends Base`: JavaScript reads `count` through
    // `Sub`, which may have an own property over it.
    for source in [
        "console.log(Mine.count);",
        "Mine.count += 1;",
        "console.log(Mine.label());",
        "console.log(Mine.read());",
        "console.log(Mine.viaSuper());",
        "console.log(Mine.made);",
    ] {
        let messages = script_messages(
            &STATICS,
            &format!(
                "import {{ Sub }} from \"@acme/p\";\nclass Mine extends Sub {{\n  static made: number = 0;\n  static read(): number {{ return 0; }}\n  static viaSuper(): number {{ return 0; }}\n}}\nfunction main(): number {{\n  {source}\n  return 0;\n}}\n"
            ),
        );
        let expected: Vec<String> =
            if source.contains("made") || source.contains("read") || source.contains("viaSuper") {
                Vec::new()
            } else {
                let member = if source.contains("label") {
                    "label"
                } else {
                    "count"
                };
                vec![not_lowered(&format!(
                    "the static `Base.{member}` through `Sub`, a package's class that inherits it"
                ))]
            };
        assert_eq!(messages, expected, "{source}");
    }
    // In Mine's statics: `this.count` and `super.count`.
    for (body, construct) in [
        (
            "static read(): number { return this.count; }",
            "the static `Base.count` through `Sub`, a package's class that inherits it",
        ),
        (
            "static read(): number { return super.count; }",
            "the static `Base.count` through `Sub`, a package's class that inherits it",
        ),
        (
            "static made: number = this.count;",
            "the static `Base.count` through `Sub`, a package's class that inherits it",
        ),
    ] {
        let messages = script_messages(
            &STATICS,
            &format!(
                "import {{ Sub }} from \"@acme/p\";\nclass Mine extends Sub {{\n  {body}\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
            ),
        );
        assert_eq!(messages, [not_lowered(construct)], "{body}");
    }
    // Through a script's class that extends the base itself, the base's
    // global: lowered.
    let messages = script_messages(
        &STATICS,
        "import { Base } from \"@acme/p\";\nclass Mine extends Base {\n  static read(): number { return super.count + this.count; }\n}\nfunction main(): number {\n  return Mine.count + Mine.read();\n}\n",
    );
    assert_eq!(messages, Vec::<String>::new());
}

#[test]
fn an_exported_interface_over_a_class_s_non_public_member_is_a_planned_refusal() {
    let messages = messages_of(
        "@acme/p",
        &[(
            "lib",
            "class Hidden { private secret: number = 1; }\nexport interface Open extends Hidden { name: string; }\n",
        )],
    );
    assert_eq!(
        messages,
        [not_lowered(
            "the interface `Open`, which a package exports, over a class's non-public member `secret`"
        )]
    );
    // Over a class's public members, it is an interface of them, lowered.
    lowered(&[(
        "lib",
        "class Shown { shown: number = 1; }\nexport interface Open extends Shown { name: string; }\n",
    )]);
}

#[test]
fn an_exported_predicate_of_this_is_in_the_declaration_and_narrows_a_consumers_receiver() {
    // CD-037: `this is T`, written with the `This` subject.
    let package = [(
        "lib",
        "export class Shape {\n  kind: string = \"\";\n  isRound(): this is Round { return this.kind === \"round\"; }\n}\nexport class Round extends Shape { radius: number = 1; }\nexport interface Checked {\n  ok(): this is Valid;\n}\nexport interface Valid extends Checked { value: number; }\n",
    )];
    let checked = lowered(&package);
    let Some(TypeKind::Class { methods, .. }) = checked
        .declaration
        .types
        .get("Shape")
        .map(|symbol| &symbol.kind)
    else {
        panic!("{:?}", checked.declaration.types);
    };
    let predicate = methods["isRound"].predicate.as_ref().unwrap();
    assert!(predicate.subject.is_this(), "{predicate:?}");
    assert_eq!(predicate.kind, PredicateKind::Guard);
    // A consumer's receiver narrows, as TypeScript's.
    assert_eq!(
        script_messages(
            &package,
            "import { Shape, Round } from \"@acme/p\";\nfunction main(): number {\n  const s: Shape = new Round();\n  if (s.isRound()) {\n    return s.radius;\n  }\n  return 0;\n}\n",
        ),
        Vec::<String>::new()
    );
    // And not past the guard: TS2339.
    assert_eq!(
        script_messages(
            &package,
            "import { Shape, Round } from \"@acme/p\";\nfunction main(): number {\n  const s: Shape = new Round();\n  return s.radius;\n}\n",
        ),
        ["Property 'radius' does not exist on type 'Shape'."]
    );
}

#[test]
fn a_conditional_alias_in_an_export_keeps_its_label_and_distributes_for_a_consumer() {
    // I-130: the declaration writes `IsS<U[K]>` as the alias's label over
    // its body, and a consumer's checker reads the alias by its own
    // declaration, whose check type `X` is naked: it distributes over the
    // union as TypeScript does (`1 | 2`), and gives `1` alone of `string`.
    let modules = [(
        "lib",
        "type IsS<X> = X extends string ? 1 : 2;\nexport type M<U> = { [K in keyof U]: IsS<U[K]> };\n",
    )];
    let checked = lowered(&modules);
    let TypeKind::Alias { ty, .. } = &checked.declaration.types["M"].kind else {
        panic!("an alias");
    };
    let written = format!("{ty:?}");
    assert!(
        written.contains("name: \"IsS\"") && written.contains("Conditional"),
        "{written}"
    );
    let distributed = "import { type M } from \"@acme/p\";\nconst one: M<{ a: string | number }>[\"a\"] = 1;\nconst two: M<{ a: string | number }>[\"a\"] = 2;\nfunction main(): number {\n  return one + two;\n}\n";
    assert_eq!(script_messages(&modules, distributed), Vec::<String>::new());
    let narrowed = "import { type M } from \"@acme/p\";\nconst two: M<{ a: string }>[\"a\"] = 2;\nfunction main(): number {\n  return two;\n}\n";
    assert_eq!(
        script_messages(&modules, narrowed),
        ["Type '2' is not assignable to type '1'."]
    );
}

#[test]
fn a_protected_member_is_protected_in_the_declaration() {
    // CD-006: a consumer's checker reads `protected` from the declaration.
    let checked = lowered(&[(
        "lib",
        "export class Base {\n  protected size: number = 1;\n  shown: number = 2;\n  protected grow(): number { return this.size + 1; }\n  protected static made: number = 0;\n  protected constructor() {}\n}\n",
    )]);
    let TypeKind::Class {
        fields,
        method_visibility,
        constructor_visibility,
        static_fields,
        ..
    } = &checked.declaration.types["Base"].kind
    else {
        panic!("a class");
    };
    let visibility = |name: &str| fields.get(name).map(|field| field.visibility);
    assert_eq!(visibility("size"), Some(Visibility::Protected));
    assert_eq!(visibility("shown"), Some(Visibility::Public));
    assert_eq!(method_visibility.get("grow"), Some(&Visibility::Protected));
    assert_eq!(*constructor_visibility, Visibility::Protected);
    assert_eq!(static_fields["made"].visibility, Visibility::Protected);
}

const BASE: [(&str, &str); 1] = [(
    "lib",
    "export class Base {\n  static label: string = \"base\";\n  static describe(): string { return \"I am \" + this.label; }\n}\n",
)];

/// A script that declares `class Mine extends Base { <members> }` and runs
/// `body` in its `main`.
fn mine(members: &str, body: &str) -> String {
    format!(
        "import {{ Base }} from \"@acme/p\";\nclass Mine extends Base {{\n  static label: string = \"mine\";\n  {members}\n}}\nfunction main(): number {{\n  {body}\n  return 0;\n}}\n"
    )
}

#[test]
fn a_packages_static_method_run_on_a_scripts_subclass_is_a_planned_refusal() {
    // JavaScript runs `describe` with `this` `Mine` ("I am mine"); the
    // package's function would run on `Base`.
    let refused = [not_lowered(
        "the static `Base.describe` of a package's class, run on `Mine`",
    )];
    for (members, body) in [
        ("", "console.log(Mine.describe());"),
        ("", "const f = Mine.describe;\n  console.log(f());"),
        (
            "static viaThis(): string { return this.describe(); }",
            "console.log(Mine.viaThis());",
        ),
        (
            "static viaSuper(): string { return super.describe(); }",
            "console.log(Mine.viaSuper());",
        ),
    ] {
        assert_eq!(
            script_messages(&BASE, &mine(members, body)),
            refused,
            "{members} {body}"
        );
    }
    // Through its own class, and a static field through the subclass (the
    // base's property, or the subclass's own once written), it lowers.
    for body in [
        "console.log(Base.describe());",
        "console.log(Mine.label);\n  Mine.label = \"x\";",
    ] {
        assert_eq!(
            script_messages(&BASE, &mine("", body)),
            Vec::<String>::new(),
            "{body}"
        );
    }
}

const STATIC_ACCESSORS: [(&str, &str); 1] = [(
    "lib",
    "export class Box {\n  static #n: number = 1;\n  /** The size. */\n  static get size(): number { return Box.#n; }\n  static get count(): number { return Box.#n; }\n  static set count(value: number) { Box.#n = value; }\n  protected static get inner(): number { return 0; }\n  static get #hidden(): number { return 0; }\n  static accessor auto: string = \"a\";\n}\n",
)];

#[test]
fn an_exported_classs_static_accessors_are_in_its_entry_and_its_exports() {
    // CD-038: each half, its function and visibility, the getter first;
    // a private name's in the entry alone.
    let checked = lowered(&STATIC_ACCESSORS);
    let Some(TypeKind::Class {
        static_accessors, ..
    }) = checked
        .declaration
        .types
        .get("Box")
        .map(|symbol| &symbol.kind)
    else {
        panic!("{:?}", checked.declaration.types);
    };
    let halves: Vec<(String, bool, &str, Visibility)> = static_accessors
        .iter()
        .map(|half| {
            (
                half.accessor.name().to_string(),
                matches!(half.accessor, AccessorSig::Getter { .. }),
                half.function.as_str(),
                half.visibility,
            )
        })
        .collect();
    let class = &checked.declaration.types["Box"].mangled_name;
    let function = |key: &str| format!("{}#static#{key}", class.as_str());
    let expected = [
        (
            "#hidden",
            true,
            function("#hidden#<get>"),
            Visibility::Private,
        ),
        ("auto", true, function("auto#<get>"), Visibility::Public),
        ("auto", false, function("auto#<set>"), Visibility::Public),
        ("count", true, function("count#<get>"), Visibility::Public),
        ("count", false, function("count#<set>"), Visibility::Public),
        (
            "inner",
            true,
            function("inner#<get>"),
            Visibility::Protected,
        ),
        ("size", true, function("size#<get>"), Visibility::Public),
    ];
    assert_eq!(
        halves,
        expected
            .iter()
            .map(|(name, getter, function, visibility)| (
                name.to_string(),
                *getter,
                function.as_str(),
                *visibility
            ))
            .collect::<Vec<_>>()
    );
    // The getter's doc is its function's.
    let size = static_accessors
        .iter()
        .find(|half| half.accessor.name() == "size")
        .unwrap();
    assert_eq!(
        size.doc.as_ref().map(|doc| doc.summary.as_str()),
        Some("The size.")
    );
    // Each public or protected half's function is exported, as upstream's
    // `static_export_entries` gives it; a private name's is not.
    let exported: Vec<&str> = checked
        .typed_ast
        .exports
        .iter()
        .map(|entry| entry.target.as_str())
        .filter(|target| target.contains("#<"))
        .collect();
    assert_eq!(
        exported,
        [
            function("auto#<get>"),
            function("auto#<set>"),
            function("count#<get>"),
            function("count#<set>"),
            function("inner#<get>"),
            function("size#<get>"),
        ]
    );
}

#[test]
fn a_consumer_reads_and_writes_a_packages_static_accessor_through_its_halves() {
    // Each read is the getter's call, each write the setter's, a compound
    // write both.
    let source = "import { Box } from \"@acme/p\";\nfunction main(): number {\n  Box.count = Box.size;\n  Box.count += 2;\n  Box.count++;\n  Box[\"count\"] = 4;\n  Box.auto = Box.auto + \"b\";\n  return Box.count;\n}\n";
    assert_eq!(
        script_messages(&STATIC_ACCESSORS, source),
        Vec::<String>::new()
    );
    // TypeScript's errors: a getter alone written, a protected one read,
    // a private name not on the surface.
    let messages = script_messages(
        &STATIC_ACCESSORS,
        "import { Box } from \"@acme/p\";\nfunction main(): number {\n  Box.size = 2;\n  return Box.inner;\n}\n",
    );
    assert_eq!(
        messages,
        [
            "Cannot assign to 'size' because it is a read-only property.",
            "Property 'inner' is protected and only accessible within class 'Box' and its subclasses.",
        ]
    );
}

#[test]
fn a_packages_class_written_in_error_is_searched_by_its_import_not_read_as_a_value() {
    // The pin's error is at the member's name; the class its import names
    // is no value the search walks (a package's class is read as no value).
    let package = [(
        "lib",
        "export class R {\n  static f: number = 1;\n  static get g(): number { return 1; }\n}\n",
    )];
    for (write, error) in [
        (
            "R.nope = 2;",
            "Property 'nope' does not exist on type 'typeof R'.",
        ),
        (
            "R[\"nope\"] = 2;",
            "Element implicitly has an 'any' type because expression of type '\"nope\"' can't be used to index type 'typeof R'.",
        ),
        (
            "R.g = 2;",
            "Cannot assign to 'g' because it is a read-only property.",
        ),
        (
            "R[\"g\"] += 2;",
            "Cannot assign to 'g' because it is a read-only property.",
        ),
        (
            "(R).nope = 2;",
            "Property 'nope' does not exist on type 'typeof R'.",
        ),
    ] {
        let source = format!(
            "import {{ R }} from \"@acme/p\";\nfunction main(): number {{\n  {write}\n  return R.f;\n}}\n"
        );
        assert_eq!(script_messages(&package, &source), [error], "{write}");
    }
    // A class of another module of the package, by its import, is searched
    // so too.
    assert_eq!(
        messages_of(
            "@acme/p",
            &[
                (
                    "lib",
                    "import { C } from \"./m\";\nexport function h(): number {\n  C.nope = 2;\n  return C.f;\n}\n",
                ),
                ("m", "export class C {\n  static f: number = 1;\n}\n"),
            ]
        ),
        ["Property 'nope' does not exist on type 'typeof C'."]
    );
    // A class read as a value is still that refusal (a local naming it is
    // no class).
    assert_eq!(
        script_messages(
            &package,
            "import { R } from \"@acme/p\";\nfunction main(): number {\n  const K = R;\n  K.nope = 2;\n  return R.f;\n}\n"
        ),
        [
            "Property 'nope' does not exist on type 'typeof R'.".to_string(),
            not_lowered("the reference to `R`")
        ]
    );
}

#[test]
fn a_static_accessor_a_class_inherits_from_one_its_package_does_not_export_is_a_planned_refusal() {
    // The hidden class's halves are not exported (INT-135, with I-357's
    // statics).
    let inherited = "class Hidden {\n  static get size(): number { return 1; }\n}\nexport class Shown extends Hidden {}\n";
    assert_eq!(
        messages_of("@acme/p", &[("lib", inherited)]),
        [not_lowered(
            "the static `Hidden.size` that `Shown`, a class a package exports, inherits from a class it does not export"
        )]
    );
    // An instance's accessor is the declaration's, and a class the package
    // keeps to itself has its static accessors.
    lowered(&[(
        "lib",
        "class Hidden {\n  static get size(): number { return 1; }\n}\nexport class Shown {\n  get area(): number { return Hidden.size; }\n}\n",
    )]);
}

#[test]
fn a_parameter_property_with_a_default_is_a_field_of_its_declared_type() {
    // TypeScript types `n` `number` (a default leaves no `undefined` in the
    // field) and `m` `number | undefined`; both parameters are optional,
    // so a consumer's call that leaves them out passes `undefined`.
    let checked = lowered(&[(
        "lib",
        "export class C {\n  constructor(public n: number = 1, public m?: number) {}\n}\n",
    )]);
    let maybe = submilli_front_end::ObjectField::widen_optional(true, Type::Number);
    let class = checked
        .typed_ast
        .types
        .iter()
        .find_map(|declaration| match declaration {
            TypedTypeDecl::Class(class) => Some(class),
            _ => None,
        })
        .expect("the class");
    let field = |name: &str| {
        class
            .fields
            .iter()
            .find(|field| field.name.name == name)
            .map(|field| field.ty.clone())
    };
    assert_eq!(field("n"), Some(Type::Number));
    assert_eq!(field("m"), Some(maybe.clone()));
    let TypeKind::Class {
        fields,
        constructor,
        ..
    } = &checked.declaration.types["C"].kind
    else {
        panic!("a class");
    };
    assert_eq!(fields["n"].ty, Type::Number);
    assert_eq!(fields["m"].ty, maybe);
    let params: Vec<(bool, &Type)> = constructor
        .iter()
        .map(|param| (param.optional, &param.ty))
        .collect();
    assert_eq!(params, [(true, &maybe), (true, &maybe)]);
}

#[test]
fn an_optional_parameter_of_a_member_is_declared_with_undefined() {
    // Upstream's front end declares `b?: T` and `b: T = d` of a method, a
    // static and an interface's member as `T | undefined`, what the tree's
    // function takes when a consumer leaves the argument out.
    let checked = lowered(&[(
        "lib",
        "export class C {\n  m(a: number, b?: string): number { return a; }\n  static s(c: number = 1): number { return c; }\n}\nexport interface I {\n  f(d?: boolean): void;\n}\n",
    )]);
    let maybe = |ty: Type| submilli_front_end::ObjectField::widen_optional(true, ty);
    let TypeKind::Class {
        methods, statics, ..
    } = &checked.declaration.types["C"].kind
    else {
        panic!("a class");
    };
    let types = |params: &[submilli_front_end::Param]| -> Vec<Type> {
        params.iter().map(|param| param.ty.clone()).collect()
    };
    assert_eq!(
        types(&methods["m"].params),
        [Type::Number, maybe(Type::String)]
    );
    assert_eq!(types(&statics["s"].params), [maybe(Type::Number)]);
    let TypeKind::Interface { methods, .. } = &checked.declaration.types["I"].kind else {
        panic!("an interface");
    };
    assert_eq!(types(&methods["f"].params), [maybe(Type::Boolean)]);
}

#[test]
fn an_interface_s_inherited_member_has_its_base_s_doc() {
    // TypeScript's quick info of `Shown.size` is the doc of `Base.size`,
    // the member `Shown` inherits; an own doc stays its own.
    let checked = lowered(&[(
        "lib",
        "interface Base {\n  /** The size. */\n  size: number;\n  /** Grows it. */\n  grow(): void;\n  /** The base's. */\n  label: string;\n}\nexport interface Shown extends Base {\n  /** Shown's own. */\n  label: string;\n}\n",
    )]);
    let TypeKind::Interface {
        properties,
        methods,
        ..
    } = &checked.declaration.types["Shown"].kind
    else {
        panic!("an interface");
    };
    let doc = |sig: Option<&submilli_front_end::DocComment>| {
        sig.map(|doc| format!("{doc:?}")).unwrap_or_default()
    };
    assert!(doc(properties["size"].doc.as_ref()).contains("The size."));
    assert!(doc(methods["grow"].doc.as_ref()).contains("Grows it."));
    assert!(doc(properties["label"].doc.as_ref()).contains("Shown's own."));
}

#[test]
fn a_classs_static_field_has_its_doc() {
    let checked = lowered(&[(
        "lib",
        "export class Counter {\n  /** How many. */\n  static count: number = 0;\n  /** Resets it. */\n  static reset(): void { Counter.count = 0; }\n  /** The own. */\n  own: number = 1;\n}\n",
    )]);
    let TypeKind::Class {
        static_fields,
        statics,
        fields,
        ..
    } = &checked.declaration.types["Counter"].kind
    else {
        panic!("a class");
    };
    let doc = |sig: Option<&submilli_front_end::DocComment>| {
        sig.map(|doc| format!("{doc:?}")).unwrap_or_default()
    };
    assert!(doc(static_fields["count"].doc.as_ref()).contains("How many."));
    assert!(doc(statics["reset"].doc.as_ref()).contains("Resets it."));
    assert!(doc(fields["own"].doc.as_ref()).contains("The own."));
}

#[test]
fn a_type_export_of_a_class_or_an_enum_is_its_type_alone() {
    // TypeScript gives a consumer its type alone (TS1362 at a use of its
    // value): the declaration marks it `type_only` (CD-039).
    for (modules, public) in [
        (vec![("lib", "class C {}\nexport type { C };\n")], "C"),
        (vec![("lib", "enum E { A }\nexport { type E };\n")], "E"),
        (
            vec![
                ("lib", "export type { C } from \"./m\";\n"),
                ("m", "export class C {}\n"),
            ],
            "C",
        ),
        (
            vec![
                ("lib", "import type { C } from \"./m\";\nexport { C };\n"),
                ("m", "export class C {}\n"),
            ],
            "C",
        ),
        (
            vec![
                ("lib", "export type * from \"./m\";\n"),
                (
                    "m",
                    "export class C {}\nexport interface I { p: number; }\n",
                ),
            ],
            "C",
        ),
    ] {
        let checked = lowered(&modules);
        let symbol = &checked.declaration.types[public];
        assert!(symbol.type_only, "{modules:?}");
        // The tree exports the type and none of its value.
        assert!(
            checked
                .typed_ast
                .exports
                .iter()
                .all(|entry| !entry.public_name.as_str().contains("#static#")),
            "{modules:?}"
        );
    }
    // Of an interface or an alias, the type it is: no mark.
    let checked = lowered(&[
        ("lib", "export type { I, T } from \"./m\";\n"),
        (
            "m",
            "export interface I { p: number; }\nexport type T = string;\n",
        ),
    ]);
    assert!(!checked.declaration.types["I"].type_only);
    assert!(!checked.declaration.types["T"].type_only);
    // A class exported with its value: no mark.
    let checked = lowered(&[("lib", "export class C { static s: number = 1; }\n")]);
    assert!(!checked.declaration.types["C"].type_only);
}

/// A package of a class `C` (with a static) and an enum `E`, each
/// exported with its value under its name and as a type alone under
/// another (`T`, `F`), and a function that makes a `C`.
const TYPE_ONLY: [(&str, &str); 1] = [(
    "lib",
    "export class C { x: number = 1; static s: number = 2; }\nexport enum E { A = 1 }\nexport type { C as T, E as F };\nclass Hidden { y: number = 3; }\nexport type { Hidden };\nexport function make(): Hidden { return new Hidden(); }\n",
)];

#[test]
fn a_consumer_uses_a_type_only_class_or_enum_as_a_type_alone() {
    // Its type, its value's statics and a value of it: TypeScript's.
    assert_eq!(
        script_messages(
            &TYPE_ONLY,
            "import { C, E, make } from \"@acme/p\";\nimport type { T, F, Hidden } from \"@acme/p\";\nfunction main(): number {\n  const t: T = new C();\n  const h: Hidden = make();\n  const f: F = E.A;\n  return t.x + h.y + C.s + f;\n}\n",
        ),
        Vec::<String>::new()
    );
    // A use of its value: the pin's TS1362, at each.
    let messages = script_messages(
        &TYPE_ONLY,
        "import { Hidden, T, F } from \"@acme/p\";\nfunction main(): number {\n  const h = new Hidden();\n  const t = new T();\n  return h.y + t.x + F.A;\n}\n",
    );
    assert_eq!(messages.len(), 3, "{messages:?}");
    for (message, name) in messages.iter().zip(["Hidden", "T", "F"]) {
        assert_eq!(
            *message,
            format!(
                "'{name}' cannot be used as a value because it was exported using 'export type'."
            )
        );
    }
}

#[test]
fn the_lowerings_errors_are_in_the_order_of_the_files() {
    // `lib`'s refusal is past `m`'s offset, and `lib` is the first file.
    let messages = messages_of(
        "@acme/p",
        &[
            (
                "lib",
                "// A comment that puts the export later in the file.\nimport \"./m\";\nimport * as z from \"./z\";\nexport { z };\n",
            ),
            ("m", "import * as y from \"./z\";\nexport { y };\n"),
            ("z", "export const v: number = 1;\n"),
        ],
    );
    assert_eq!(
        messages,
        [
            not_lowered("the export of `z`, a module's namespace import, from a package"),
            not_lowered("the export of `y`, a module's namespace import, from a package"),
        ]
    );
}

#[test]
fn an_export_of_an_own_namespace_import_is_a_refusal() {
    let modules = [
        (
            "lib",
            "import * as m from \"./a\";\nexport { m };\nexport { m as mm };\nexport function g(): number { return m.f(); }\n",
        ),
        ("a", "export function f(): number { return 1; }\n"),
    ];
    let checked = check_with("@acme/p", &modules, None).unwrap();
    assert!(
        format!("{:?}", checked.diagnostics[0])
            .contains("a module namespace object, which stays refused while `NamespaceObject`"),
        "{:?}",
        checked.diagnostics[0]
    );
    let messages = messages_of("@acme/p", &modules);
    assert_eq!(
        messages,
        [
            not_lowered("the export of `m`, a module's namespace import, from a package"),
            not_lowered("the export of `mm`, a module's namespace import, from a package"),
        ]
    );
}

#[test]
fn a_star_re_export_leaves_out_its_modules_default() {
    // `export *` re-exports no `default` (ECMAScript's `GetExportedNames`);
    // the default export is O-74's refusal, and the package is lowered
    // beside it (INT-026).
    let checked = check_with(
        "@acme/p",
        &[
            ("lib", "export * from \"./m\";\n"),
            (
                "m",
                "export function f(): number { return 1; }\nexport default function g(): number { return 2; }\n",
            ),
        ],
        None,
    )
    .unwrap();
    assert_eq!(checked.diagnostics.len(), 1, "{:?}", checked.diagnostics);
    assert!(checked.diagnostics[0].message.contains("a default export"));
    assert_eq!(checked.declaration.values.keys().collect::<Vec<_>>(), ["f"]);
}

#[test]
fn an_element_access_on_a_modules_own_interface_lowers() {
    // An interface of the root module it does not export, and one of
    // another module, are the package's own as an exported one is.
    for modules in [
        vec![(
            "lib",
            "interface I { [k: string]: number; a: number }\nexport function g(x: I): number { x[\"a\"] = 3; return x[\"a\"] + x[\"b\"]; }\n",
        )],
        vec![
            (
                "lib",
                "import type { I } from \"./m\";\nexport type { I } from \"./m\";\nexport function g(x: I): number { x[\"a\"] = 3; return x[\"a\"] + x[\"b\"]; }\n",
            ),
            (
                "m",
                "export interface I { [k: string]: number; a: number }\n",
            ),
        ],
    ] {
        lowered(&modules);
    }
}

#[test]
fn a_runtime_type_is_named_by_the_roots_export() {
    // Upstream names a runtime type of another module by the name the root
    // exports it under; its mangled name stays the module's.
    let checked = lowered(&[
        ("lib", "export { type Point as P } from \"./shapes\";\n"),
        ("shapes", "export interface Point {\n  x: number;\n}\n"),
    ]);
    let names: Vec<(&str, &str)> = checked
        .declaration
        .runtime_types
        .values()
        .map(|symbol| (symbol.mangled_name.as_str(), symbol.name.as_str()))
        .collect();
    assert_eq!(names, [("mod:@acme/p#shapes#Point", "P")]);
}

#[test]
fn a_packages_static_method_read_as_a_value_is_refused_and_super_on_its_class_lowers() {
    // JavaScript calls a static method read as a value with `this`
    // `undefined`; the declaration does not say whether the method reads
    // `this` (I-357), so the read is a planned refusal. A `super` call
    // runs the package's method on the script's object.
    let modules = [(
        "lib",
        "export class Base {\n  static n: number = 4;\n  static label(): string { return \"base\"; }\n  static get_n(): number { return this.n; }\n  m(): string { return \"m\"; }\n}\n",
    )];
    for method in ["label", "get_n"] {
        let value = format!(
            "import {{ Base }} from \"@acme/p\";\nfunction main(): string {{\n  const f = Base.{method};\n  return `${{f()}}`;\n}}\n"
        );
        assert_eq!(
            script_messages(&modules, &value),
            [not_lowered(&format!(
                "the static method `Base.{method}` of a package's class, read as a value"
            ))]
        );
    }
    // Called through its class, it lowers.
    let called = "import { Base } from \"@acme/p\";\nfunction main(): string {\n  return Base.label() + `${Base.get_n()}`;\n}\n";
    assert_eq!(script_messages(&modules, called), Vec::<String>::new());
    let call = "import { Base } from \"@acme/p\";\nclass Mine extends Base {\n  m(): string { return super.m() + \"!\"; }\n}\nfunction main(): string {\n  return new Mine().m();\n}\n";
    assert_eq!(script_messages(&modules, call), Vec::<String>::new());
}

#[test]
fn a_write_of_a_static_through_a_packages_subclass_is_a_planned_refusal() {
    // JavaScript's `Sub.count = 9` defines `Sub`'s own property; the
    // declaration does not say what `Sub` holds (I-357).
    let refused =
        not_lowered("the static `Base.count` through `Sub`, a package's class that inherits it");
    for write in [
        "Sub.count = 9;",
        "Sub.count += 1;",
        "Sub[\"count\"] = 9;",
        "Sub.count++;",
    ] {
        let source = format!(
            "import {{ Sub }} from \"@acme/p\";\nfunction main(): number {{\n  {write}\n  return 0;\n}}\n"
        );
        assert_eq!(
            script_messages(&STATICS, &source),
            std::slice::from_ref(&refused),
            "{write}"
        );
    }
    // Through the class that declares it, the write is the package's global.
    let own = "import { Base } from \"@acme/p\";\nfunction main(): number {\n  Base.count = 9;\n  Base[\"count\"] += 1;\n  return Base.count;\n}\n";
    assert_eq!(script_messages(&STATICS, own), Vec::<String>::new());
}

#[test]
fn every_default_and_this_predicate_the_exported_surface_reaches_lowers() {
    // A method's, a static's, an interface member's and a function value's
    // default, a predicate of `this` a class inherits from a base the
    // package keeps to itself, and a type an export names: each reaches a
    // consumer through the declaration (CD-036, CD-037).
    let package = [(
        "lib",
        "export class C {\n  m<T = string>(x?: T): T | undefined { return x; }\n  static s<U = number>(x?: U): U | undefined { return x; }\n}\nexport interface I {\n  f<V = boolean>(x?: V): V | undefined;\n}\nexport const g = <W = string>(x?: W): W | undefined => x;\nclass Node0 {\n  isLeaf(): this is Leaf { return this instanceof Leaf; }\n}\nexport class Leaf extends Node0 {\n  value: number = 1;\n}\ntype Maker = <X = string>() => X | undefined;\nexport function maker(): Maker { return () => undefined; }\n",
    )];
    lowered(&package);
    // The defaults a consumer's checker reads: `m()`'s `T` is `string`.
    assert_eq!(
        script_messages(
            &package,
            "import { C } from \"@acme/p\";\nfunction main(): number {\n  const r: string | undefined = new C().m();\n  const s: number | undefined = C.s();\n  console.log(r);\n  return s ?? 0;\n}\n",
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        script_messages(
            &package,
            "import { C } from \"@acme/p\";\nfunction main(): number {\n  const r = new C().m();\n  const n: number | undefined = r;\n  return n ?? 0;\n}\n",
        ),
        ["Type 'string | undefined' is not assignable to type 'number | undefined'."]
    );
    // A function value's, an interface method's (called, and read as a
    // value) and a function type's default, each the checker's.
    assert_eq!(
        script_messages(
            &package,
            "import { g, maker } from \"@acme/p\";\nimport type { I } from \"@acme/p\";\nfunction main(i: I): number {\n  const a: string | undefined = g();\n  const b: boolean | undefined = i.f();\n  const f = i.f;\n  const c: boolean | undefined = f();\n  const d: string | undefined = maker()();\n  console.log(a, b, c, d);\n  return 0;\n}\n",
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        script_messages(
            &package,
            "import { g, maker } from \"@acme/p\";\nimport type { I } from \"@acme/p\";\nfunction main(i: I): number {\n  const a = g();\n  const f = i.f;\n  const c = f();\n  const d = maker()();\n  const na: number | undefined = a;\n  const nc: number | undefined = c;\n  const nd: number | undefined = d;\n  return (na ?? 0) + (nc ?? 0) + (nd ?? 0);\n}\n",
        ),
        [
            "Type 'string | undefined' is not assignable to type 'number | undefined'.",
            "Type 'boolean | undefined' is not assignable to type 'number | undefined'.",
            "Type 'string | undefined' is not assignable to type 'number | undefined'.",
        ]
    );
    // A default the surface does not reach is the package's own: in the
    // body of a function of a written return type, of a function no export
    // names.
    lowered(&[(
        "lib",
        "function id<T = number>(x: T): T { return x; }\nexport function one(): number {\n  const local = <U = string>(u?: U): U | undefined => u;\n  local();\n  return id(1);\n}\n",
    )]);
    // Nor in the initializer of a declaration of a written type, a
    // variable's or a parameter's default value.
    lowered(&[(
        "lib",
        "type Foo<T = string> = { t?: T };\nfunction bar(element: Foo<number>): number { return 1; }\nexport const v: number = bar({} as Foo<number>);\nexport function w(x: number = bar({} as Foo<number>)): number { return x; }\n",
    )]);
}

#[test]
fn an_import_of_an_anonymous_default_has_the_default_exports_error_alone() {
    // O-74 refuses the default export; the reads of its import are covered
    // by that error, as a named default's are.
    for default in [
        "export default function (): number { return 1; }\n",
        "export default function named(): number { return 1; }\n",
        "export default class { static m(): number { return 1; } }\n",
        "export default class K { static m(): number { return 1; } }\n",
    ] {
        let uses = if default.contains("class") {
            "import d from \"./a\";\nexport function f(): number { return d.m(); }\n"
        } else {
            "import d from \"./a\";\nexport function f(): number { return d(); }\n"
        };
        let messages = messages_of("@acme/p", &[("lib", uses), ("a", default)]);
        assert_eq!(
            messages,
            [not_lowered("a default export (`export default`)")],
            "{default}"
        );
    }
}

#[test]
fn a_refused_class_refuses_no_type_of_another_module_at_its_offsets() {
    // `Bad`'s range in `a` covers the offsets of `lib`'s declarations,
    // which are lowered all the same.
    let padding = "/* padding */ ".repeat(20);
    let bad = format!(
        "export class Bad {{\n  [k: string]: unknown;\n  m(): number {{ return 1; }}\n  {padding}\n}}\n"
    );
    let checked = check_with(
        "@acme/p",
        &[
            (
                "lib",
                "export interface I { a: number; }\nexport function f(i: I): number { return i.a; }\nexport type T = { b: string };\nexport function g(t: T): string { return t.b; }\n",
            ),
            ("a", &bad),
        ],
        None,
    )
    .unwrap();
    assert_eq!(checked.diagnostics.len(), 1, "{:?}", checked.diagnostics);
    let functions: Vec<&str> = checked
        .typed_ast
        .functions
        .iter()
        .map(|function| function.mangled_name.as_str())
        .collect();
    assert_eq!(functions, ["@acme/p#f", "@acme/p#g"]);
}

#[test]
fn a_cycle_of_bases_across_modules_at_one_offset_is_one_refusal() {
    let messages = messages_of(
        "@acme/p",
        &[
            (
                "lib",
                "import { B } from \"./bbb\";\n// @ts-ignore\nexport class A extends B { }\n",
            ),
            (
                "bbb",
                "import { A } from \"./lib\";\n// @ts-ignore\nexport class B extends A { }\n",
            ),
        ],
    );
    // STC0029's error, and one of the cycle's classes refused.
    let cycles = messages
        .iter()
        .filter(|message| message.contains("of a cycle of bases"))
        .count();
    assert_eq!((messages.len(), cycles), (2, 1), "{messages:?}");
}

#[test]
fn a_guard_by_another_modules_predicate_is_keyed_in_its_file() {
    // `isK`'s written type has TS2304's error in `a`: a read it narrows in
    // `lib` is covered by that error, as in one module, whatever `lib`'s
    // own errors at the predicate's offsets.
    let predicate = "export function isK(u: unknown): u is keyof Nope { return true; }\n";
    for between in ["", "let qq = 1; qq = \"s\";\n"] {
        let lib = format!(
            "import * as a from \"./a\";\n{between}const u: unknown = 1;\nif (a.isK(u)) {{ const o = [u]; console.log(o); }}\nexport function main(): void {{}}\n"
        );
        let messages = messages_of("@acme/p", &[("lib", &lib), ("a", predicate)]);
        let refusals = messages
            .iter()
            .filter(|message| message.starts_with("this compiler cannot lower"))
            .count();
        assert_eq!(refusals, 0, "{messages:?}");
    }
}

#[test]
fn a_default_and_a_static_accessor_a_module_exports_are_in_its_surface() {
    // A module's exports are its surface in the tree's `internal_modules`,
    // which the package's tests read (D-725 (6)).
    let messages = messages_of(
        "@acme/p",
        &[
            (
                "lib",
                "import { f } from \"./a\";\nexport function g(): number { return f(); }\n",
            ),
            (
                "a",
                "export function f<T = string>(x?: T): number { return 1; }\n",
            ),
        ],
    );
    assert_eq!(messages, Vec::<String>::new());
    // So is a static accessor (CD-038); an interface over a class's
    // non-public member is refused as the root's is.
    let messages = messages_of(
        "@acme/p",
        &[
            (
                "lib",
                "import { K } from \"./a\";\nexport function g(): number { return K.size; }\n",
            ),
            (
                "a",
                "export class K {\n  static get size(): number { return 1; }\n}\nclass Hidden { private secret: number = 1; }\nexport interface Open extends Hidden { name: string; }\n",
            ),
        ],
    );
    assert_eq!(
        messages,
        [not_lowered(
            "the interface `Open`, which the package's module `a` exports, over a class's non-public member `secret`"
        )]
    );
}

#[test]
fn an_exported_array_pattern_with_a_hole_lowers() {
    let checked = lowered(&[(
        "lib",
        "export const [c, , e] = [1, 2, 3];\nexport const [x, [y, , z]] = [1, [2, 3, 4]];\n",
    )]);
    for name in ["c", "e", "x", "y", "z"] {
        assert!(checked.declaration.values.contains_key(name), "{name}");
    }
}

#[test]
fn a_deep_chain_of_interfaces_inherits_its_docs_in_bounded_time() {
    // The docs' walk is iterative: a chain of 3,000 interfaces, the first
    // member's doc inherited by the last.
    const N: usize = 3_000;
    let chain: Vec<String> = (1..N)
        .map(|i| format!("export interface I{i} extends I{} {{}}\n", i - 1))
        .collect();
    let source = format!(
        "export interface I0 {{\n  /** The first. */\n  p: number;\n}}\n{}",
        chain.concat()
    );
    let started = std::time::Instant::now();
    let checked = lowered(&[("lib", &source)]);
    let last = format!("I{}", N - 1);
    let TypeKind::Interface { properties, .. } = &checked.declaration.types[&last].kind else {
        panic!("an interface");
    };
    assert!(format!("{:?}", properties["p"].doc).contains("The first."));
    assert!(
        started.elapsed() < std::time::Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn an_export_of_another_packages_name_is_a_planned_refusal_each_its_own() {
    let note = |name: &str| {
        not_lowered(&format!(
            "the export of `{name}`, a name of another package, from a package"
        ))
    };
    let messages = messages_of(
        "@acme/p",
        &[(
            "lib",
            "import { readText, writeText } from \"submilli:fs\";\nexport { readText };\nexport { writeText as write };\n",
        )],
    );
    assert_eq!(messages, [note("readText"), note("write")]);
    // A name of its own module, imported and exported, lowers.
    lowered(&[
        ("lib", "import { a } from \"./m\";\nexport { a };\n"),
        ("m", "export const a: number = 1;\n"),
    ]);
}

#[test]
fn a_static_inherited_from_a_base_the_root_does_not_export_is_a_planned_refusal() {
    let base = (
        "a",
        "export class C {\n  static s: number = 1;\n  static m(): number { return this.s; }\n}\n",
    );
    assert_eq!(
        messages_of(
            "@acme/p",
            &[
                (
                    "lib",
                    "import { C } from \"./a\";\nexport class D extends C {}\n"
                ),
                base
            ]
        ),
        [not_lowered(
            "the static `C.s` that `D`, a class a package exports, inherits from a class it does not export"
        )]
    );
    // With the base exported too, or of no static, it lowers.
    lowered(&[
        (
            "lib",
            "import { C } from \"./a\";\nexport { C };\nexport class D extends C {}\n",
        ),
        base,
    ]);
    lowered(&[
        (
            "lib",
            "import { E } from \"./e\";\nexport class D extends E {\n  static t: number = 2;\n}\n",
        ),
        ("e", "export class E {\n  n: number = 1;\n}\n"),
    ]);
}

#[test]
fn a_module_the_packages_load_does_not_evaluate_runs_nothing() {
    // `extra` is reached by no import, `tags` by a type-only one: their
    // statements are kept in a block that never runs, after the body's.
    let modules = [
        (
            "lib",
            "import type { Tag } from \"./tags\";\nexport function tag(): Tag { return { label: \"t\" }; }\nexport const box = { n: 0 };\n",
        ),
        (
            "tags",
            "console.log(\"tags\");\nexport interface Tag {\n  label: string;\n}\n",
        ),
        ("extra", "console.log(\"extra\");\n"),
    ];
    let checked = lowered(&modules);
    let typed_ast = &checked.typed_ast;
    let statements = &typed_ast.top_level_statements;
    let last = statements.last().copied().expect("statements");
    let TypedStmtKind::If {
        condition,
        then_block,
        else_block: None,
    } = &typed_ast.try_stmt(last).unwrap().kind
    else {
        panic!("the block that never runs");
    };
    assert!(matches!(
        typed_ast.try_expr(*condition).unwrap().kind,
        TypedExprKind::Boolean(false)
    ));
    let TypedStmtKind::Block(body) = &typed_ast.try_stmt(*then_block).unwrap().kind else {
        panic!("a block");
    };
    assert_eq!(body.len(), 2, "the two `console.log`s");
    // Of modules all evaluated, there is no such block.
    let reached = lowered(&[
        (
            "lib",
            "import { a } from \"./m\";\nexport const b: number = a;\n",
        ),
        ("m", "console.log(\"m\");\nexport const a: number = 1;\n"),
    ]);
    assert!(
        reached
            .typed_ast
            .top_level_statements
            .iter()
            .all(|statement| !matches!(
                reached.typed_ast.try_stmt(*statement).unwrap().kind,
                TypedStmtKind::If { .. }
            ))
    );
}

/// The files of the top-level statements of `checked`'s tree that run at
/// the package's load, and of those in the block that never runs (D-716).
fn statement_files(checked: &CheckedPackage) -> (Vec<u32>, Vec<u32>) {
    let typed_ast = &checked.typed_ast;
    let mut evaluated = Vec::new();
    let mut unevaluated = Vec::new();
    for statement in &typed_ast.top_level_statements {
        let statement = typed_ast.try_stmt(*statement).unwrap();
        match &statement.kind {
            TypedStmtKind::If {
                condition,
                then_block,
                else_block: None,
            } if matches!(
                typed_ast.try_expr(*condition).unwrap().kind,
                TypedExprKind::Boolean(false)
            ) =>
            {
                let TypedStmtKind::Block(body) = &typed_ast.try_stmt(*then_block).unwrap().kind
                else {
                    panic!("a block");
                };
                for inner in body {
                    unevaluated.push(typed_ast.try_stmt(*inner).unwrap().span.file.0);
                }
            }
            _ => evaluated.push(statement.span.file.0),
        }
    }
    evaluated.dedup();
    unevaluated.dedup();
    (evaluated, unevaluated)
}

#[test]
fn an_import_typescripts_emit_elides_evaluates_nothing() {
    // Modules 1 to 4 are named by imports and re-exports TypeScript's
    // import elision drops (a name no value reads, one read in a type
    // alone, a namespace import read in types alone, a re-export of an
    // interface); modules 5 to 7 by ones it keeps (a re-export of a class,
    // an import of no names, an import whose name a value reads).
    let modules = [
        (
            "lib",
            "import { a } from \"./m1\";\nimport { f } from \"./m2\";\nimport * as ns from \"./m3\";\nexport { I } from \"./m4\";\nexport { C } from \"./m5\";\nimport \"./m6\";\nimport { g } from \"./m7\";\nexport function h(x: ns.T, y: typeof f): number { return g(); }\n",
        ),
        ("m1", "console.log(\"m1\");\nexport const a: number = 1;\n"),
        (
            "m2",
            "console.log(\"m2\");\nexport function f(): number { return 2; }\n",
        ),
        ("m3", "console.log(\"m3\");\nexport type T = number;\n"),
        (
            "m4",
            "console.log(\"m4\");\nexport interface I { p: number; }\n",
        ),
        ("m5", "console.log(\"m5\");\nexport class C {}\n"),
        ("m6", "console.log(\"m6\");\n"),
        (
            "m7",
            "console.log(\"m7\");\nexport function g(): number { return 7; }\n",
        ),
    ];
    let checked = lowered(&modules);
    let (evaluated, mut unevaluated) = statement_files(&checked);
    unevaluated.sort_unstable();
    unevaluated.dedup();
    // Evaluated: m5, m6, m7, in the order the root names them, then the
    // root (which has no top-level statement of its own here).
    assert_eq!(evaluated, [5, 6, 7]);
    assert_eq!(unevaluated, [1, 2, 3, 4]);
    // A value read of each keeps it: `a` read, `f` called, `ns` read as a
    // value, the re-export of a class.
    let kept = lowered(&[
        (
            "lib",
            "import { a } from \"./m1\";\nimport { f } from \"./m2\";\nimport * as ns from \"./m3\";\nexport { C } from \"./m4\";\nexport function h(): number { return a + f() + ns.b; }\n",
        ),
        ("m1", "console.log(\"m1\");\nexport const a: number = 1;\n"),
        (
            "m2",
            "console.log(\"m2\");\nexport function f(): number { return 2; }\n",
        ),
        ("m3", "console.log(\"m3\");\nexport const b: number = 3;\n"),
        ("m4", "console.log(\"m4\");\nexport class C {}\n"),
    ]);
    let (evaluated, unevaluated) = statement_files(&kept);
    assert_eq!(evaluated, [1, 2, 3, 4]);
    assert_eq!(unevaluated, Vec::<u32>::new());
}

#[test]
fn instanceof_of_a_packages_generic_class_lowers() {
    let modules = [(
        "lib",
        "export class Box<T> {\n  value: T;\n  constructor(v: T) { this.value = v; }\n}\nexport function makeBox(): Box<number> { return new Box(1); }\n",
    )];
    for source in [
        "import { Box, makeBox } from \"@acme/p\";\nfunction main(): boolean {\n  const u: unknown = makeBox();\n  return u instanceof Box;\n}\n",
        "import * as ns from \"@acme/p\";\nfunction main(): boolean {\n  const u: unknown = ns.makeBox();\n  return u instanceof ns.Box;\n}\n",
    ] {
        assert_eq!(script_messages(&modules, source), Vec::<String>::new());
    }
}

#[test]
fn an_interface_of_many_declarations_naming_itself_is_read_once_for_the_surface() {
    // 12,000 declarations of `I`, each naming `I`: the surface walk takes
    // `I`'s declarations once, not once per name (linear, D-725 (21)).
    const N: usize = 12_000;
    let root = (0..N)
        .map(|i| format!("export interface I {{ a{i}: I; }}"))
        .collect::<Vec<_>>()
        .join("\n");
    let started = std::time::Instant::now();
    let checked = lowered(&[("lib", &root)]);
    assert!(checked.declaration.types.contains_key("I"));
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_root_of_many_star_re_exports_lowers_in_bounded_time() {
    // 2,000 `export * from` of a module each: the root's exports are read
    // once for all its stars.
    const N: usize = 2000;
    let root = (0..N)
        .map(|i| format!("export * from \"./m{i}\";"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut modules: Vec<(String, String)> = Vec::new();
    for i in 0..N {
        modules.push((
            format!("m{i}"),
            format!("export const c{i}: number = {i};\n"),
        ));
    }
    modules.insert(0, ("lib".to_string(), root));
    let modules: Vec<(&str, &str)> = modules
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let started = std::time::Instant::now();
    let checked = lowered(&modules);
    assert_eq!(checked.declaration.values.len(), N);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_package_of_many_modules_lowers_in_bounded_time() {
    // A chain of 200 modules, each importing the one before it: a function
    // calling the previous one, an interface over the previous one (each
    // member's doc inherited along the chain) and a class extending the
    // previous one, all re-exported by the root. Then a script that reads
    // the first class's static through the last subclass: the refusal
    // walks the chain once.
    const N: usize = 200;
    let mut modules: Vec<(String, String)> = vec![(
        "m0".to_string(),
        "export function f0(): number { return 0; }\nexport interface I0 {\n  /** The first. */\n  p0: number;\n}\nexport class C0 {\n  static s: number = 1;\n}\n".to_string(),
    )];
    for i in 1..N {
        let j = i - 1;
        modules.push((
            format!("m{i}"),
            format!(
                "import {{ f{j}, type I{j}, C{j} }} from \"./m{j}\";\nexport function f{i}(): number {{ return f{j}() + 1; }}\nexport interface I{i} extends I{j} {{\n  /** Number {i}. */\n  p{i}: number;\n}}\nexport class C{i} extends C{j} {{}}\n"
            ),
        ));
    }
    let root: Vec<String> = (0..N)
        .map(|i| format!("export {{ f{i}, type I{i}, C{i} }} from \"./m{i}\";\n"))
        .collect();
    let root = root.concat();
    modules.push(("lib".to_string(), root));
    let modules: Vec<(&str, &str)> = modules
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let started = std::time::Instant::now();
    let checked = lowered(&modules);
    let last = format!("I{}", N - 1);
    let TypeKind::Interface { properties, .. } = &checked.declaration.types[&last].kind else {
        panic!("an interface");
    };
    assert!(format!("{:?}", properties["p0"].doc).contains("The first."));
    let script = format!(
        "import {{ C{} }} from \"@acme/p\";\nfunction main(): number {{\n  return C{}.s;\n}}\n",
        N - 1,
        N - 1
    );
    let messages = script_messages(&modules, &script);
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn the_four_forms_lower_beside_the_checkers_errors() {
    // INT-026: a package exporting a default, a predicate of `this`, a
    // static accessor and a type-only class, with an error of the checker,
    // gives that error alone; so does a consumer's script with an error
    // that uses each form (D-751).
    const FORMS: &str = "export function box<T = number>(x: T): T { return x; }\nexport interface Tree { isLeaf(): this is Leaf }\nexport interface Leaf extends Tree { value: number }\nexport class Counter {\n  static #n: number = 1;\n  static get n(): number { return Counter.#n; }\n  static set n(v: number) { Counter.#n = v; }\n}\nclass Hidden { y: number = 3; }\nexport type { Hidden };\nexport function make(): Hidden { return new Hidden(); }\n";
    let errored = format!("{FORMS}const wrong: number = \"x\";\n");
    assert_eq!(
        messages_of("@acme/p", &[("lib", &errored)]),
        ["Type 'string' is not assignable to type 'number'."]
    );
    let source = "import { box, Counter, make } from \"@acme/p\";\nimport type { Tree, Hidden } from \"@acme/p\";\nfunction main(t: Tree): number {\n  const h: Hidden = make();\n  Counter.n = box(2);\n  const wrong: string = 1;\n  return (t.isLeaf() ? t.value : 0) + Counter.n + h.y;\n}\n";
    assert_eq!(
        script_messages(&[("lib", FORMS)], source),
        ["Type 'number' is not assignable to type 'string'."]
    );
}

#[test]
fn a_packages_static_accessor_run_on_a_subclass_is_a_planned_refusal() {
    // As a package's other statics (INT-135): run on a script's subclass
    // (its `this` and `super` too), or read through a package's subclass.
    let messages = script_messages(
        &STATIC_ACCESSORS,
        "import { Box } from \"@acme/p\";\nclass Mine extends Box {\n  static f(): number { return this.count + super.count; }\n}\nfunction main(): number {\n  Mine.count = 5;\n  return Mine.count + Mine.f();\n}\n",
    );
    assert_eq!(
        messages,
        vec![not_lowered("the static `Box.count` of a package's class, run on `Mine`"); 3]
    );
    let sub = [(
        "lib",
        "export class Box {\n  static #n: number = 1;\n  static get count(): number { return Box.#n; }\n  static set count(v: number) { Box.#n = v; }\n}\nexport class Sub extends Box {}\n",
    )];
    assert_eq!(
        script_messages(
            &sub,
            "import { Sub } from \"@acme/p\";\nfunction main(): number {\n  Sub.count = 1;\n  return Sub.count;\n}\n"
        ),
        vec![
            not_lowered("the static `Box.count` through `Sub`, a package's class that inherits it");
            2
        ]
    );
}

#[test]
fn a_packages_static_accessor_halves_are_the_getters_first_whatever_the_order() {
    // A setter declared first, and a setter alone: the entry's halves are
    // each property's getter then setter; a consumer writes either, and
    // reading the setter alone is row `setter-only-read`'s refusal.
    let package = [(
        "lib",
        "export class W {\n  static set w(v: number) {}\n  static set s(v: number) {}\n  static get s(): number { return 1; }\n}\n",
    )];
    let checked = lowered(&package);
    let Some(TypeKind::Class {
        static_accessors, ..
    }) = checked
        .declaration
        .types
        .get("W")
        .map(|symbol| &symbol.kind)
    else {
        panic!("{:#?}", checked.declaration.types);
    };
    let halves: Vec<&str> = static_accessors
        .iter()
        .map(|half| half.function.as_str())
        .collect();
    assert_eq!(
        halves,
        [
            "@acme/p#W#static#s#<get>",
            "@acme/p#W#static#s#<set>",
            "@acme/p#W#static#w#<set>"
        ]
    );
    assert_eq!(
        script_messages(
            &package,
            "import { W } from \"@acme/p\";\nfunction main(): number {\n  W.w = 1;\n  W.s = W.s + 1;\n  return W.s;\n}\n"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        script_messages(
            &package,
            "import { W } from \"@acme/p\";\nfunction main(): number {\n  const n: number | undefined = W.w;\n  return 0;\n}\n"
        ),
        [not_lowered("the static accessor `W.w` of no getter, read")]
    );
}

#[test]
fn a_packages_static_getter_whose_name_a_method_takes_is_renamed_apart() {
    // D-425's key `f#<get>` is the method's: the getter's function is
    // renamed apart, and a consumer reads it by the declared name
    // (`static_accessors`' parity case runs both).
    let package = [(
        "lib",
        "export class T {\n  static get f(): number { return 1; }\n  static \"f#<get>\"(): number { return 2; }\n}\n",
    )];
    let checked = lowered(&package);
    let Some(TypeKind::Class {
        static_accessors, ..
    }) = checked
        .declaration
        .types
        .get("T")
        .map(|symbol| &symbol.kind)
    else {
        panic!("{:#?}", checked.declaration.types);
    };
    let halves: Vec<&str> = static_accessors
        .iter()
        .map(|half| half.function.as_str())
        .collect();
    assert_eq!(halves, ["@acme/p#T#static#f#<get>#<get>"]);
    assert_eq!(
        script_messages(
            &package,
            "import { T } from \"@acme/p\";\nfunction main(): number {\n  return T.f + T[\"f#<get>\"]();\n}\n"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_static_accessor_half_named_outside_its_class_is_a_malformed_declaration() {
    // A declaration whose half's function is not under `<class>#static#`
    // would give the property no accessor a consumer reads: it is rejected
    // before the scope is built (INT-133, D-752); the declaration as
    // written is read.
    let written = lowered(&STATIC_ACCESSORS).declaration;
    let mut package = written.clone();
    let Some(symbol) = package.types.get_mut("Box") else {
        panic!("{:#?}", package.types);
    };
    let class = symbol.mangled_name.as_str().to_string();
    let TypeKind::Class {
        static_accessors, ..
    } = &mut symbol.kind
    else {
        panic!("{symbol:#?}");
    };
    let elsewhere = submilli_front_end::mangle::static_member(
        &submilli_front_end::mangle::package_symbol("@acme/p", "Other"),
        "count#<get>",
    );
    for half in static_accessors.iter_mut() {
        if half.accessor.name() == "count" {
            half.function = elsewhere.clone();
        }
    }
    let source =
        "import { Box } from \"@acme/p\";\nfunction main(): number {\n  return Box.size;\n}\n";
    let [prelude, host, stdlib] = runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let dependencies = [&package];
    let request = ScriptRequest {
        stdlib: &stdlib,
        dependencies: &dependencies,
        ..ScriptRequest::new(&prelude, &host)
    };
    let failure = TscFrontEnd
        .parse_script(source.to_string(), FileId(0))
        .check(&request)
        .err()
        .and_then(|error| error.fatal);
    let Some(submilli_front_end::compiler_error::CompilerFailure::Internal { message, .. }) =
        failure
    else {
        panic!("{failure:?}");
    };
    assert_eq!(
        message,
        format!(
            "malformed package declaration: the type `Box` of `@acme/p` declares a half of its static accessor `count` as the function `{}`, which is none of its statics (`{class}#static#…`) (the caller's package declarations are to be rebuilt or repaired; the program is not at fault)",
            elsewhere.as_str()
        )
    );
    assert_eq!(
        script_messages_against(&written, source),
        Vec::<String>::new()
    );
}

#[test]
fn a_private_static_accessors_half_is_not_exported_and_a_string_enum_may_be_type_only() {
    let checked = lowered(&[(
        "lib",
        "export class P {\n  private static get a(): number { return 1; }\n  static get b(): number { return P.a; }\n}\nenum S { A = \"a\" }\nexport type { S };\nexport function s(): S { return S.A; }\n",
    )]);
    let exported: Vec<&str> = checked
        .typed_ast
        .exports
        .iter()
        .map(|entry| entry.target.as_str())
        .collect();
    assert_eq!(
        exported,
        [
            "@acme/p#P#static#b#<get>",
            "@acme/p#P",
            "@acme/p#s",
            "mod:@acme/p#lib#S"
        ]
    );
    let type_only: Vec<(&str, bool)> = checked
        .declaration
        .types
        .iter()
        .map(|(name, symbol)| (name.as_str(), symbol.type_only))
        .collect();
    assert_eq!(type_only, [("P", false), ("S", true)]);
}

#[test]
fn a_merged_interfaces_defaults_are_each_parts() {
    // TypeScript merges the parts' type parameters by position, each
    // default from the part that declares it, in either order; a consumer
    // omits both arguments.
    for source in [
        "export interface A<T = number> { x: T }\nexport interface A<T, U = string> { y: U }\n",
        "export interface A<T, U = string> { y: U }\nexport interface A<T = number> { x: T }\n",
    ] {
        let package = [("lib", source)];
        let checked = lowered(&package);
        let Some(TypeKind::Interface { generics, .. }) = checked
            .declaration
            .types
            .get("A")
            .map(|symbol| &symbol.kind)
        else {
            panic!("{:#?}", checked.declaration.types);
        };
        assert_eq!(generics.names, ["T", "U"], "{source}");
        assert_eq!(generics.defaults.get("T"), Some(&Type::Number), "{source}");
        assert_eq!(generics.defaults.get("U"), Some(&Type::String), "{source}");
        assert_eq!(
            script_messages(
                &package,
                "import type { A } from \"@acme/p\";\nfunction main(): number {\n  const a: A = { x: 1, y: \"s\" };\n  return a.x;\n}\n"
            ),
            Vec::<String>::new(),
            "{source}"
        );
    }
}

#[test]
fn a_consumer_reads_every_predicate_of_this_a_setter_alone_and_a_string_named_type_export() {
    // The renderer's forms (D-751): `asserts this is T` and `asserts this`
    // on methods, `this is T` on a function, a static setter alone, and a
    // class exported as a type alone under a string name.
    let package = [(
        "lib",
        "export interface Tree {\n  check(): asserts this is Leaf;\n  ok(): asserts this;\n}\nexport interface Leaf extends Tree {\n  value: number;\n}\nexport function isStr(x: unknown): this is string {\n  return true;\n}\nexport class W {\n  static set w(v: number) {}\n}\nclass C {\n  c: number = 1;\n}\nexport type { C as \"a-b\" };\nexport function c(): C { return new C(); }\n",
    )];
    assert_eq!(
        script_messages(
            &package,
            "import { isStr, W, c } from \"@acme/p\";\nimport type { Tree } from \"@acme/p\";\nfunction main(t: Tree): number {\n  t.ok();\n  t.check();\n  W.w = 1;\n  console.log(isStr(1));\n  return t.value + c().c;\n}\n"
        ),
        Vec::<String>::new()
    );
    // With no assertion, the receiver is not narrowed.
    assert_eq!(
        script_messages(
            &package,
            "import type { Tree } from \"@acme/p\";\nfunction main(t: Tree): number {\n  return t.value;\n}\n"
        ),
        ["Property 'value' does not exist on type 'Tree'."]
    );
}
