//! What an import binds and what a script may declare, through the API
//! (INT-013; rows `default-import-namespace`, `type-only-import`,
//! `prelude-import-noop`, `namespace-import-members`, `script-export` and
//! the script mode of `ambient-declarations` of `docs/divergences.md`;
//! I-039, I-047, I-049). Expected messages are the pin's, or upstream's
//! for the Submilli rules (STC0030 to STC0032). The `pin`-mode side of the
//! `relax` rows is `bindings::tests` (`src/bindings/tests.rs`); the test
//! surface (`test-visibility`) is crate-private and is tested in
//! `typechecker::infer::tests`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::collections::BTreeMap;

use common::runtime;
use submilli_tsc::SyntaxTree;
use submilli_tsc::typechecker::infer::{infer_package_checked, infer_with_transitive_checked};
use submilli_tsc_contract::{
    Diagnostic, FileId, GenericParameters, ModulePath, PackageDeclaration, Sources, Span, Type,
    ValueKind, ValueSymbol,
};

/// One diagnostic as the tests compare it: the module it is in (`""` for
/// none), its message, the text its span covers, and its help.
type Found = (String, String, String, Vec<String>);

/// The diagnostics of a package of `modules` (path, text; the first is the
/// root) named `@acme/app`, inferred with the runtime's declarations and
/// `external`, and the type-only `transitive` ones, but the lowering's
/// (STC0025), which every statement gets until INT-006.
fn package(
    modules: &[(&str, &str)],
    external: Vec<PackageDeclaration>,
    transitive: Vec<PackageDeclaration>,
) -> Vec<Found> {
    let mut sources = Sources::new();
    let parsed: Vec<(ModulePath, FileId, SyntaxTree)> = modules
        .iter()
        .map(|(path, text)| {
            let file = sources.add(*path, *text).unwrap();
            let (tree, diagnostics) = SyntaxTree::parse(text, file).unwrap();
            assert_eq!(diagnostics, [], "{path}");
            (ModulePath::from(*path), file, tree)
        })
        .collect();
    let mut packages: BTreeMap<String, PackageDeclaration> = runtime()
        .into_iter()
        .map(|declaration| (declaration.package_name.clone(), declaration))
        .collect();
    for declaration in external {
        packages.insert(declaration.package_name.clone(), declaration);
    }
    let transitive = transitive
        .into_iter()
        .map(|declaration| (declaration.package_name.clone(), declaration))
        .collect();
    let (_, _, diagnostics) = infer_package_checked(
        "@acme/app",
        ModulePath::from(modules[0].0),
        parsed
            .iter()
            .map(|(path, file, tree)| (path.clone(), *file, tree))
            .collect(),
        &sources,
        packages,
        transitive,
    )
    .unwrap();
    let files: BTreeMap<FileId, (&str, &str)> = parsed
        .iter()
        .zip(modules)
        .map(|((_, file, _), (path, text))| (*file, (*path, *text)))
        .collect();
    found(&diagnostics, |file| files.get(&file).copied())
}

/// The diagnostics of the script `source` inferred with the runtime's
/// declarations and `packages`, and the type-only `transitive` ones, but
/// the lowering's.
fn script(
    source: &str,
    packages: Vec<PackageDeclaration>,
    transitive: &[PackageDeclaration],
) -> Vec<Found> {
    let file = FileId(3);
    let (tree, diagnostics) = SyntaxTree::parse(source, file).unwrap();
    assert_eq!(diagnostics, []);
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain(packages).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    let transitive: Vec<&PackageDeclaration> = transitive.iter().collect();
    let (_, diagnostics) =
        infer_with_transitive_checked(source, "main", &tree, &refs, &transitive).unwrap();
    found(&diagnostics, |at| (at == file).then_some(("main", source)))
}

fn found<'a>(
    diagnostics: &[Diagnostic],
    file_of: impl Fn(FileId) -> Option<(&'a str, &'a str)>,
) -> Vec<Found> {
    diagnostics
        .iter()
        .filter(|diagnostic| !diagnostic.message.starts_with("this compiler cannot lower"))
        .map(|diagnostic| {
            assert!(!diagnostic.message.contains("panicked"), "{diagnostic:?}");
            let (module, text) = file_of(diagnostic.span.file).unwrap_or(("", ""));
            let covered = text
                .get(diagnostic.span.start as usize..diagnostic.span.end as usize)
                .unwrap_or("")
                .to_string();
            (
                module.to_string(),
                diagnostic.message.clone(),
                covered,
                diagnostic.help.clone(),
            )
        })
        .collect()
}

/// `(module, message, covered)` of `found`, for comparison with literals.
fn located(found: &[Found]) -> Vec<(&str, &str, &str)> {
    found
        .iter()
        .map(|(module, message, covered, _)| (module.as_str(), message.as_str(), covered.as_str()))
        .collect()
}

fn not_found(specifier: &str) -> String {
    format!("Cannot find module '{specifier}' or its corresponding type declarations.")
}

fn mangled(package: &str, name: &str) -> submilli_tsc_contract::MangledName {
    submilli_tsc_contract::mangle::package_symbol(package, name)
}

fn value(package: &str, key: &str, name: &str, kind: ValueKind) -> (String, ValueSymbol) {
    (
        key.to_string(),
        ValueSymbol {
            name: name.to_string(),
            mangled_name: mangled(package, name),
            declaration_span: Span::at(FileId(0)),
            kind,
        },
    )
}

fn function_of(ret: Type) -> ValueKind {
    ValueKind::Function {
        generics: GenericParameters::default(),
        params: Vec::new(),
        ret,
        type_predicate: None,
        doc: None,
    }
}

/// `@acme/calc`: the function `g(): number` and the constant `PI`.
fn calc() -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package("@acme/calc");
    declaration.values.extend([
        value("@acme/calc", "g", "g", function_of(Type::Number)),
        value(
            "@acme/calc",
            "PI",
            "PI",
            ValueKind::Const {
                ty: Type::Number,
                doc: None,
            },
        ),
    ]);
    declaration
}

const NAMESPACE_HELP: &str = "access a member via `<name>.<export>(…)`, or use a named import: `import { <export> } from \"<pkg>\";`";

fn member_message(namespace: &str, member: &str) -> String {
    format!("namespace member `{namespace}.{member}` is only valid in call position")
}

// ---- default-import-namespace ----------------------------------------

#[test]
fn a_default_import_binds_the_packages_namespace() {
    // Upstream's parser reads `import L from "pkg"` as a namespace import.
    let found = script(
        "import L from \"@acme/calc\";\nconst n: number = L.g();\nconst s: string = L.g();\nconsole.log(n, s);\n",
        vec![calc()],
        &[],
    );
    assert_eq!(
        located(&found),
        [(
            "main",
            "Type 'number' is not assignable to type 'string'.",
            "s"
        )]
    );
}

#[test]
fn a_default_import_of_a_relative_module_binds_its_namespace() {
    // I-049 (`multi/namespace_import`): the pin's TS1192 "Module has no
    // default export"; upstream binds the namespace. Its types are named
    // through it too.
    let found = package(
        &[
            (
                "lib",
                "import util from \"./util\";\nexport const n: number = util.answer();\nconst p: util.P = { x: \"a\" };\nconsole.log(p);\n",
            ),
            (
                "util",
                "export function answer(): number {\n  return 42;\n}\nexport interface P {\n  x: number;\n}\n",
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        located(&found),
        [(
            "lib",
            "Type 'string' is not assignable to type 'number'.",
            "x"
        )]
    );
}

#[test]
fn a_dependencys_value_keyed_default_is_imported_by_name() {
    // I-039: upstream's named import of `default` reads the value; a default
    // import still binds the namespace.
    let mut acme = calc();
    acme.values.insert(
        "default".to_string(),
        ValueSymbol {
            name: "default".to_string(),
            mangled_name: mangled("@acme/calc", "default"),
            declaration_span: Span::at(FileId(0)),
            kind: ValueKind::Const {
                ty: Type::String,
                doc: None,
            },
        },
    );
    let found = script(
        "import { default as d } from \"@acme/calc\";\nimport L from \"@acme/calc\";\nconst s: string = d;\nconst n: number = d;\nconst m: number = L.g();\nconsole.log(s, n, m);\n",
        vec![acme],
        &[],
    );
    assert_eq!(
        located(&found),
        [(
            "main",
            "Type 'string' is not assignable to type 'number'.",
            "n"
        )]
    );
}

// ---- type-only-import --------------------------------------------------

#[test]
fn a_type_only_import_is_a_plain_import() {
    // The fixture differential's `type-only-import`
    // (`contextual-keywords/type_only_import_statement.ts`,
    // `type_only_import_inline.ts`): the pin's TS1361 on each value use.
    let found = script(
        "import type { g } from \"@acme/calc\";\nimport { type g as h } from \"@acme/calc\";\nimport type L from \"@acme/calc\";\nconst n: number = g() + h() + L.g();\nconst s: string = h();\nconsole.log(n, s);\n",
        vec![calc()],
        &[],
    );
    assert_eq!(
        located(&found),
        [(
            "main",
            "Type 'number' is not assignable to type 'string'.",
            "s"
        )]
    );
}

#[test]
fn a_type_only_star_export_exports_values() {
    // `export type * from` and `export type * as ns from` (row `export-star`
    // keeps `export *`) are plain re-exports too: the pin's TS1362.
    for (n, lib) in [
        (
            "export type * from \"./m\";\n",
            "import { v } from \"./n\";\nexport const x: number = v();\n",
        ),
        (
            "export type * as ns from \"./m\";\n",
            "import { ns } from \"./n\";\nexport const x: number = ns.v();\n",
        ),
    ] {
        let found = package(
            &[
                ("lib", lib),
                ("n", n),
                ("m", "export function v(): number {\n  return 1;\n}\n"),
            ],
            Vec::new(),
            Vec::new(),
        );
        assert_eq!(found, [], "{n}");
    }
}

#[test]
fn a_type_only_export_exports_a_value() {
    // Upstream's parser takes `export type { … }` for `export { … }`: the
    // pin's TS1362 at the importer's value use.
    let found = package(
        &[
            (
                "lib",
                "import { v, w } from \"./m\";\nexport const n: number = v() + w();\n",
            ),
            (
                "m",
                "function v(): number {\n  return 1;\n}\nfunction w(): number {\n  return 2;\n}\nexport type { v };\nexport { type w };\n",
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(found, []);
}

#[test]
fn a_redundant_type_modifier_stays_an_error() {
    // TS2206, a grammar error of the declaration (D-145).
    let found = script(
        "import type { type g } from \"@acme/calc\";\nconsole.log(g());\n",
        vec![calc()],
        &[],
    );
    assert_eq!(
        located(&found),
        [(
            "main",
            "The 'type' modifier cannot be used on a named import when 'import type' is used on its import statement.",
            "type"
        )]
    );
}

// ---- prelude-import-noop -----------------------------------------------

#[test]
fn an_import_of_a_prelude_namespace_does_nothing() {
    // Upstream's `prelude_namespace_import` and `prelude_import_is_noop`
    // (`imports/import_prelude_namespace_forgiven.subm`, `…_star_forgiven`):
    // the module named as a prelude namespace in any case, or a named import
    // of one; every binding a prelude namespace's name. Each name is the
    // global: the misuse is the pin's error, so nothing is `any`.
    for source in [
        "import { Temporal } from \"temporal\";\nconst s: string = Temporal.Now.instant();\n",
        "import * as Temporal from \"TEMPORAL\";\nconst s: string = Temporal.Now.instant();\n",
        "import Temporal from \"temporal\";\nconst s: string = Temporal.Now.instant();\n",
        "import { Temporal } from \"@js-temporal/polyfill\";\nconst s: string = Temporal.Now.instant();\n",
        "import { Temporal as Temporal, Math } from \"x\";\nconst s: string = Temporal.Now.instant();\n",
        "import type { Temporal } from \"temporal\";\nconst s: string = Temporal.Now.instant();\n",
    ] {
        let found = script(source, Vec::new(), &[]);
        assert_eq!(
            located(&found),
            [(
                "main",
                "Type 'Instant' is not assignable to type 'string'.",
                "s"
            )],
            "{source}"
        );
    }
    let found = script(
        "import { JSON } from \"json\";\nimport * as Math from \"math\";\nconst t: Temporal.Instant = Temporal.Now.instant();\nconst n: number = JSON.stringify(Math.abs(-1));\nconsole.log(t, n);\n",
        Vec::new(),
        &[],
    );
    assert_eq!(
        located(&found),
        [(
            "main",
            "Type 'string' is not assignable to type 'number'.",
            "n"
        )]
    );
}

#[test]
fn an_import_of_a_prelude_namespace_that_binds_another_name_is_not_forgiven() {
    // Upstream: "`Temporal` is built in — remove the import and use it
    // directly"; the pin's TS2307 here (D-146), as for a package, an MCP
    // server, `@tools`, the prelude itself and a relative specifier, which
    // upstream looks for before it forgives.
    for (source, specifier) in [
        (
            "import { Temporal as T } from \"temporal\";\nconsole.log(T);\n",
            "temporal",
        ),
        (
            "import * as T from \"temporal\";\nconsole.log(T);\n",
            "temporal",
        ),
        (
            "import { Temporal, v } from \"temporal\";\nconsole.log(Temporal, v);\n",
            "temporal",
        ),
        (
            "import * as Temporal from \"@js-temporal/polyfill\";\nconsole.log(Temporal);\n",
            "@js-temporal/polyfill",
        ),
        (
            "import { Math } from \"submilli:prelude\";\nconsole.log(Math.abs(1));\n",
            "submilli:prelude",
        ),
        (
            "import { Temporal } from \"@mcp/temporal\";\nconsole.log(Temporal);\n",
            "@mcp/temporal",
        ),
        (
            "import { Temporal } from \"@tools\";\nconsole.log(Temporal);\n",
            "@tools",
        ),
        (
            "import { Temporal } from \"./temporal\";\nconsole.log(Temporal);\n",
            "./temporal",
        ),
        ("import T from \"temporal\";\nconsole.log(T);\n", "temporal"),
        (
            "import Temporal from \"@js-temporal/polyfill\";\nconsole.log(Temporal);\n",
            "@js-temporal/polyfill",
        ),
        (
            "import Temporal, { Temporal as T2 } from \"temporal\";\nconsole.log(Temporal, T2);\n",
            "temporal",
        ),
    ] {
        let quoted = format!("\"{specifier}\"");
        let found = script(source, Vec::new(), &[]);
        assert_eq!(
            located(&found),
            [("main", not_found(specifier).as_str(), quoted.as_str())],
            "{source}"
        );
    }
}

#[test]
fn a_prelude_namespace_import_of_a_type_only_package_is_forgiven() {
    // Upstream forgives the import before it would refuse a type-only
    // package (STC0028); a package of the compile binds as any package.
    let mut units = PackageDeclaration::with_package("@acme/units");
    units.values.extend([value(
        "@acme/units",
        "meter",
        "meter",
        function_of(Type::Number),
    )]);
    let found = script(
        "import { Temporal } from \"@acme/units\";\nconst t: Temporal.Instant = Temporal.Now.instant();\nconsole.log(t);\n",
        Vec::new(),
        &[units.clone()],
    );
    assert_eq!(found, []);
    let found = script(
        "import { Temporal } from \"@acme/units\";\nconsole.log(Temporal);\n",
        vec![units],
        &[],
    );
    assert_eq!(
        located(&found),
        [(
            "main",
            "Module '\"@acme/units\"' has no exported member 'Temporal'.",
            "Temporal"
        )]
    );
}

// ---- namespace-import-members -------------------------------------------

#[test]
fn a_namespace_member_is_only_called() {
    // Upstream's `imports/errors/namespace_member_as_value.subm` and
    // `namespace_as_value.subm`: the pin accepts each.
    let found = script(
        "import L from \"@acme/calc\";\nimport * as C from \"@acme/calc\";\nconst n: number = L.g() + C.g();\nconst f = L.g;\nconst p = C.PI;\nconst l = L;\nconst o = { C };\nconsole.log(n, f, p, l, o);\n",
        vec![calc()],
        &[],
    );
    assert_eq!(
        located(&found),
        [
            ("main", member_message("L", "g").as_str(), "L.g"),
            ("main", member_message("C", "PI").as_str(), "C.PI"),
            ("main", "namespace `L` cannot be used as a value", "L"),
            ("main", "namespace `C` cannot be used as a value", "C"),
        ]
    );
    // Upstream's helps, placeholders included.
    assert_eq!(
        found[1].3,
        ["to bind it as a value, use `import { PI } from \"<pkg>\";`"]
    );
    assert_eq!(found[2].3, [NAMESPACE_HELP]);
}

#[test]
fn a_namespace_members_class_is_no_value_and_its_statics_are_not_reached() {
    // `classes/expect_error_static_via_namespace_import`; `new L.Calc()`,
    // `L.Calc.K` and `L.Color.Red` read the member `L.Calc` or `L.Color`.
    let util = "export class Calc {\n  static K: number = 1;\n  static add(a: number, b: number): number {\n    return a + b;\n  }\n}\nexport enum Color {\n  Red,\n}\nexport function make(): Calc {\n  return new Calc();\n}\n";
    let found = package(
        &[
            (
                "lib",
                "import * as L from \"./util\";\nexport const a: number = L.Calc.add(1, 2);\nexport const c = new L.Calc();\nexport const k: number = L.Calc.K;\nexport const r = L.Color.Red;\nexport const m = L.make();\nexport const t: L.Calc = L.make();\nexport type C = typeof L;\n",
            ),
            ("util", util),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        found[0].3,
        ["import the class directly: `import { Calc } from \"./util\"; Calc.add(…)`"]
    );
    assert_eq!(
        located(&found),
        [
            (
                "lib",
                "static members are not accessible through a namespace import",
                "add"
            ),
            ("lib", member_message("L", "Calc").as_str(), "L.Calc"),
            ("lib", member_message("L", "Calc").as_str(), "L.Calc"),
            ("lib", member_message("L", "Color").as_str(), "L.Color"),
        ]
    );
}

#[test]
fn a_local_of_the_namespaces_name_is_no_namespace() {
    let found = script(
        "import * as C from \"@acme/calc\";\nfunction f(C: number): number {\n  return C;\n}\nclass B {}\nclass D extends B {}\nconsole.log(f(1), new D(), C.g());\n",
        vec![calc()],
        &[],
    );
    assert_eq!(found, []);
}

// ---- script-export ------------------------------------------------------

#[test]
fn an_export_list_in_a_script_is_an_error() {
    // `imports/errors/export_list.subm`: the pin accepts it. `export` on a
    // declaration is accepted (`imports/export_modifier_ignored.subm`), and
    // so is `export {};`, which names nothing.
    let found = script(
        "export function main(): void {}\nconst v = 1;\nexport { v };\nexport { g as h } from \"@acme/calc\";\nexport type { v as w };\nexport {};\nexport {} from \"@acme/calc\";\n",
        vec![calc()],
        &[],
    );
    let message = "`export { … }` re-exports are only valid in multi-file packages";
    assert_eq!(
        located(&found),
        [
            ("main", message, "export { v };"),
            ("main", message, "export { g as h } from \"@acme/calc\";"),
            ("main", message, "export type { v as w };"),
            ("main", message, "export {} from \"@acme/calc\";"),
        ]
    );
    let found = package(
        &[
            (
                "lib",
                "export { v } from \"./m\";\nconst w = 1;\nexport { w };\n",
            ),
            ("m", "export const v = 1;\n"),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(found, []);
}

// ---- ambient-declarations (script mode) -----------------------------------

#[test]
fn a_declare_in_a_script_is_an_error() {
    // The operator's O-86: a script compile rejects every `declare`; the pin
    // accepts each; a package compile accepts them as the pin does.
    let source = "declare const x: number;\ndeclare function f(): void;\nexport declare let y: string;\nclass C {\n  declare z: number;\n}\ndeclare global {\n  interface G {}\n}\nconsole.log(x, y, C);\n";
    let found = script(source, Vec::new(), &[]);
    let message = "`declare` is not allowed in a script";
    assert_eq!(
        located(&found),
        [
            ("main", message, "declare"),
            ("main", message, "declare"),
            ("main", message, "declare"),
            ("main", message, "declare"),
            ("main", message, "declare"),
        ]
    );
    assert_eq!(
        found[0].3,
        [
            "`declare` describes what something else provides, and nothing provides a script's: give the declaration its value without `declare`, or remove an ambient block (`declare global`, `declare module`)"
        ]
    );
    let found = package(&[("lib", source)], Vec::new(), Vec::new());
    assert_eq!(found, []);
}

#[test]
fn upstreams_forgiven_prelude_imports_check_clean() {
    // Upstream's fixtures `imports/import_prelude_namespace_forgiven.subm`
    // and `import_prelude_namespace_star_forgiven.subm`, which it runs.
    for source in [
        "import { Temporal } from \"temporal\";\nimport { JSON } from \"json\";\nimport { Math } from \"@js-temporal/polyfill\";\n\nfunction main(): void {\n  const d = Temporal.PlainDate.from(\"2026-06-07\");\n  assert(d.year === 2026);\n  assert(JSON.stringify(1) === \"1\");\n  assert(Math.max(1, 2) === 2);\n}\n",
        "import * as Temporal from \"temporal\";\n\nfunction main(): void {\n  const d = Temporal.PlainDate.from(\"2026-06-07\");\n  assert(d.month === 6);\n}\n",
    ] {
        assert_eq!(script(source, Vec::new(), &[]), [], "{source}");
    }
}

#[test]
fn a_forgiven_prelude_imports_names_are_checked_as_imports() {
    // A local declaration of a forgiven name conflicts with the import, the
    // pin's TS2440 as for any import, where the import alone is accepted.
    let found = script(
        "import { Temporal } from \"temporal\";\nconst Temporal = 1;\nconsole.log(Temporal);\n",
        Vec::new(),
        &[],
    );
    assert_eq!(
        located(&found),
        [(
            "main",
            "Import declaration conflicts with local declaration of 'Temporal'.",
            "Temporal"
        )]
    );
}

#[test]
fn a_string_key_is_a_member_and_an_optional_call_reads_the_namespace() {
    // Upstream reads `L["m"]` as `L.m` (`string_key_callee_as_field`,
    // `infer_index_access`); `L.m?.()` moves the member into the chain,
    // whose base is `L` (`infer_optional_chain`).
    let found = script(
        "import * as C from \"@acme/calc\";\nconst k = \"g\";\nconst n: number = C[\"g\"]();\nconst p = C[\"PI\"];\nconst q = C[k];\nconst r = C.g?.();\nconst o = C?.g();\nconst e = C?.[\"g\"]();\nconsole.log(n, p, q, r, o, e);\n",
        vec![calc()],
        &[],
    );
    assert_eq!(
        located(&found),
        [
            ("main", member_message("C", "PI").as_str(), "C[\"PI\"]"),
            ("main", "namespace `C` cannot be used as a value", "C"),
            ("main", "namespace `C` cannot be used as a value", "C"),
            ("main", "namespace `C` cannot be used as a value", "C"),
            ("main", "namespace `C` cannot be used as a value", "C"),
        ]
    );
}

#[test]
fn a_namespace_another_module_re_exports_is_a_namespace() {
    // A namespace is no value however it is bound: the runtime has none.
    for re_export in [
        "import * as m from \"./m\";\nexport { m };\n",
        "export * as m from \"./m\";\n",
    ] {
        let found = package(
            &[
                (
                    "lib",
                    "import { m } from \"./n\";\nexport const e = m;\nexport const f: number = m.g();\n",
                ),
                ("n", re_export),
                ("m", "export function g(): number {\n  return 1;\n}\n"),
            ],
            Vec::new(),
            Vec::new(),
        );
        assert_eq!(
            located(&found),
            [("lib", "namespace `m` cannot be used as a value", "m")],
            "{re_export}"
        );
    }
}

#[test]
fn a_forgiven_prelude_import_is_no_export() {
    // Upstream's `resolve_package_export_statements` finds no such
    // declaration of the module: "module `n` does not export `Temporal`".
    let found = package(
        &[
            (
                "lib",
                "import { T } from \"./n\";\nexport const i = T.Now.instant();\n",
            ),
            (
                "n",
                "import { Temporal } from \"temporal\";\nexport { Temporal as T };\n",
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        located(&found),
        [("n", "module `n` does not export `Temporal`", "Temporal")]
    );
}

#[test]
fn a_forgiven_prelude_import_keeps_the_pins_grammar_checks() {
    // TS2206 stays (D-145); an empty list is not forgiven, as upstream's
    // parser rejects it (I-060), so it names no module (TS2307).
    let found = script(
        "import type { type Temporal } from \"temporal\";\nimport {} from \"math\";\nconsole.log(Temporal.Now.instant());\n",
        Vec::new(),
        &[],
    );
    assert_eq!(
        located(&found),
        [
            (
                "main",
                "The 'type' modifier cannot be used on a named import when 'import type' is used on its import statement.",
                "type"
            ),
            ("main", not_found("math").as_str(), "\"math\""),
        ]
    );
}

#[test]
fn an_export_star_in_a_script_is_an_error() {
    let found = script(
        "export * from \"@acme/calc\";\nexport * as C from \"@acme/calc\";\n",
        vec![calc()],
        &[],
    );
    let message = "`export { … }` re-exports are only valid in multi-file packages";
    assert_eq!(
        located(&found),
        [
            ("main", message, "export * from \"@acme/calc\";"),
            ("main", message, "export * as C from \"@acme/calc\";"),
        ]
    );
}

#[test]
fn a_template_key_is_a_member_and_an_unexported_member_is_no_class() {
    // Upstream's parser reads a template of no substitution as a string;
    // `L.Nope.k()` names no class (the pin's TS2339), so it reads the member.
    let found = script(
        "import * as C from \"@acme/calc\";\nconst a: number = C[`g`]();\nconst b = C[`PI`];\nC.Nope.k();\nconsole.log(a, b);\n",
        vec![calc()],
        &[],
    );
    assert_eq!(
        located(&found),
        [
            (
                "main",
                "Property 'Nope' does not exist on type 'typeof import(\"@acme/calc\")'.",
                "Nope"
            ),
            ("main", member_message("C", "PI").as_str(), "C[`PI`]"),
            ("main", member_message("C", "Nope").as_str(), "C.Nope"),
        ]
    );
}

#[test]
fn a_named_import_of_default_names_an_export_default_only() {
    // Upstream's `bind_named_import`: "package `@acme/calc` does not export
    // `default`"; the pin gave the ambient module a synthetic default, the
    // namespace. Here the pin's TS2305.
    let found = script(
        "import { default as d } from \"@acme/calc\";\nconsole.log(d);\n",
        vec![calc()],
        &[],
    );
    assert_eq!(
        located(&found),
        [(
            "main",
            "Module '\"@acme/calc\"' has no exported member 'default'.",
            "default"
        )]
    );
}

#[test]
fn a_namespace_import_named_as_a_prelude_namespace_is_an_error() {
    // Upstream reads `Temporal.Now` and `Math.abs` as the prelude's
    // whatever a namespace import of the name binds (`shadows_namespace`
    // looks at no namespace import), the pin as the import's: STC0034
    // (D-151). A named import of the name shadows it in both.
    for (source, local) in [
        (
            "import * as Temporal from \"submilli:temporal\";\nconsole.log(Temporal.Now.instant());\n",
            "Temporal",
        ),
        (
            "import * as Math from \"@acme/calc\";\nconsole.log(Math.g());\n",
            "Math",
        ),
        (
            "import JSON from \"@acme/calc\";\nconsole.log(JSON.g());\n",
            "JSON",
        ),
    ] {
        let found = script(source, vec![calc()], &[]);
        let message = format!("the namespace import `{local}` hides the built-in `{local}`");
        assert!(
            !found
                .iter()
                .any(|(_, m, _, _)| m.starts_with("duplicate declaration")),
            "{source}: {found:?}"
        );
        assert!(
            found
                .iter()
                .any(|(_, m, at, _)| *m == message && at == local),
            "{source}: {found:?}"
        );
    }
    let mut named = calc();
    named.values.insert(
        "Math".to_string(),
        ValueSymbol {
            name: "Math".to_string(),
            mangled_name: mangled("@acme/calc", "Math"),
            declaration_span: Span::at(FileId(0)),
            kind: ValueKind::Const {
                ty: Type::Number,
                doc: None,
            },
        },
    );
    let found = script(
        "import { Math } from \"@acme/calc\";\nconst n: number = Math;\nconsole.log(n);\n",
        vec![named],
        &[],
    );
    assert_eq!(found, []);
}

#[test]
fn an_import_named_as_a_prelude_value_or_type_is_a_duplicate_declaration() {
    // Upstream's `populate_prelude` fills `top_symbols` and the types
    // before `populate_imports`, whose binders refuse a name already there
    // ("duplicate declaration of …"); the pin's import shadows the global.
    let found = script(
        "import * as console from \"@acme/calc\";\nimport { g as isNaN } from \"@acme/calc\";\nimport { parseFloat } from \"submilli:number\";\nconsole.g();\nisNaN();\nparseFloat(\"1\");\n",
        vec![calc()],
        &[],
    );
    assert_eq!(
        located(&found),
        [
            (
                "main",
                "duplicate declaration of `console` (namespace import collides with an existing binding)",
                "console"
            ),
            (
                "main",
                "duplicate declaration of `isNaN` (import collides with an existing binding)",
                "isNaN"
            ),
            (
                "main",
                "duplicate declaration of `parseFloat` (import collides with an existing binding)",
                "parseFloat"
            ),
        ]
    );
    let found = package(
        &[
            (
                "lib",
                "import type { P as Map } from \"./util\";\nexport const p: Map = { x: 1 };\n",
            ),
            ("util", "export interface P {\n  x: number;\n}\n"),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        located(&found),
        [(
            "lib",
            "duplicate declaration of type `Map` (import collides with an existing type)",
            "Map"
        )]
    );
    assert_eq!(
        found[0].3,
        ["`Map` is built in and every module sees it; bind the import to another name"]
    );
    // The prelude's classes are types upstream puts in scope too (`Error`).
    let found = package(
        &[
            (
                "lib",
                "import type { P as Error } from \"./util\";\nexport const p: Error = { x: 1 };\n",
            ),
            ("util", "export interface P {\n  x: number;\n}\n"),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        located(&found),
        [(
            "lib",
            "duplicate declaration of type `Error` (import collides with an existing type)",
            "Error"
        )]
    );
    // Upstream's utility types are globals module scope shadows: they block
    // no import of their names (`type_namespace.rs`, `blocking_type`).
    let found = package(
        &[
            (
                "lib",
                "import type { P as Partial, P as Readonly } from \"./util\";\nexport const p: Partial = { x: 1 };\nexport const q: Readonly = p;\n",
            ),
            ("util", "export interface P {\n  x: number;\n}\n"),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(found, []);
}

#[test]
fn the_namespace_imports_named_as_prelude_namespaces_come_by_position() {
    let found = script(
        "import * as Temporal from \"@acme/calc\";\nimport * as JSON from \"@acme/calc\";\nconsole.log(Temporal.g(), JSON.g());\n",
        vec![calc()],
        &[],
    );
    let names: Vec<&str> = found.iter().map(|(_, _, at, _)| at.as_str()).collect();
    assert_eq!(names, ["Temporal", "JSON"]);
}

#[test]
fn an_import_named_as_an_intrinsic_call_is_an_error() {
    // Upstream's `infer_call` dispatches `assert(…)` to its intrinsic
    // before any import (only a local shadows it); the pin calls the
    // import: STC0034 (D-151).
    let found = script(
        "import { g as assert } from \"@acme/calc\";\nconsole.log(assert());\n",
        vec![calc()],
        &[],
    );
    assert_eq!(
        located(&found),
        [(
            "main",
            "the import `assert` hides the built-in `assert`",
            "assert"
        )]
    );
    assert_eq!(
        found[0].3,
        ["`assert` is built in and every module sees it; bind the import to another name"]
    );
}

#[test]
fn a_heritage_clause_reads_a_namespace_member_as_a_type() {
    // Upstream reads `extends L.Base` and `implements L.I` as type
    // annotations, so no member is read as a value.
    let found = package(
        &[
            (
                "lib",
                "import * as L from \"./util\";\nexport class K extends L.Base implements L.I {\n  x: number = 1;\n}\n",
            ),
            (
                "util",
                "export class Base {}\nexport interface I {\n  x: number;\n}\n",
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(found, []);
}

#[test]
fn a_named_import_named_as_a_prelude_namespace_hides_it_unless_a_plain_value() {
    // Upstream keeps a class or enum out of `top_symbols` (a declaration's
    // classes and enums are types), so `shadows_namespace` misses it and
    // `Math.abs`, `JSON.stringify` read the built-in; a function or variable
    // shadows the name in both; an interface shadows no value (D-151). A
    // re-exported namespace imported by name is a module, as a namespace
    // import is.
    let util = "export class Calc {\n  static abs(x: number): number {\n    return x + 100;\n  }\n}\nexport enum Color {\n  Red,\n}\nexport function f(): number {\n  return 1;\n}\nexport interface P {\n  x: number;\n}\n";
    let found = package(
        &[
            (
                "lib",
                "import { Calc as Math, Color as JSON } from \"./util\";\nimport { M as Temporal } from \"./a\";\nexport const a: number = Math.abs(-1);\nexport const r = JSON.Red;\nexport const t = Temporal.f();\n",
            ),
            ("util", util),
            ("a", "export * as M from \"./util\";\n"),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        located(&found),
        [
            ("lib", "the import `Math` hides the built-in `Math`", "Math"),
            ("lib", "the import `JSON` hides the built-in `JSON`", "JSON"),
            (
                "lib",
                "the import `Temporal` hides the built-in `Temporal`",
                "Temporal"
            ),
        ]
    );
    let found = package(
        &[
            (
                "lib",
                "import { f as Math } from \"./util\";\nimport type { P as JSON } from \"./util\";\nexport const a: number = Math();\nexport const p: JSON = { x: 1 };\nexport const s: string = JSON.stringify(1);\n",
            ),
            ("util", util),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(found, []);
}

#[test]
fn a_re_export_from_a_module_is_no_export_of_a_forgiven_import() {
    // `export { Temporal } from "./m"` names `m`'s export, not the forgiven
    // import of the same name.
    let found = package(
        &[
            (
                "lib",
                "import { Temporal } from \"temporal\";\nexport { Temporal } from \"./m\";\nexport const t: Temporal.Instant = Temporal.Now.instant();\n",
            ),
            ("m", "export const Temporal: number = 1;\n"),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert!(
        !found
            .iter()
            .any(|(_, m, _, _)| m.contains("does not export")),
        "{found:?}"
    );
}

#[test]
fn a_namespace_import_named_as_a_prelude_value_and_namespace_only_collides() {
    // A caller's host package may declare a function named as a prelude
    // namespace: upstream refuses the binding as a duplicate first
    // (STC0035), and reads no namespace import then (no STC0034).
    let mut packages: Vec<PackageDeclaration> = runtime();
    let host = packages
        .iter_mut()
        .find(|declaration| declaration.package_name == "submilli:number")
        .unwrap();
    let (key, symbol) = value(
        "submilli:number",
        "Temporal",
        "Temporal",
        function_of(Type::Number),
    );
    host.values.insert(key, symbol);
    let (key, symbol) = value(
        "submilli:number",
        "finalizer",
        "finalizer",
        function_of(Type::Void),
    );
    host.values.insert(key, symbol);
    let source = "import * as Temporal from \"@acme/calc\";\nimport { g as finalizer } from \"@acme/calc\";\nconsole.log(Temporal.g(), finalizer());\n";
    let file = FileId(3);
    let (tree, _) = SyntaxTree::parse(source, file).unwrap();
    packages.push(calc());
    let refs: Vec<&PackageDeclaration> = packages.iter().collect();
    let (_, diagnostics) =
        infer_with_transitive_checked(source, "main", &tree, &refs, &[]).unwrap();
    let messages: Vec<&str> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .filter(|message| message.contains("Temporal"))
        .collect();
    assert!(
        messages.contains(
            &"duplicate declaration of `Temporal` (namespace import collides with an existing binding)"
        ) && !messages.iter().any(|message| message.contains("hides the built-in")),
        "{messages:?}"
    );
    // The host's `finalizer` is hidden from a compile it does not own, so an
    // import of the name collides with nothing.
    assert!(
        !diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("`finalizer`")),
        "{diagnostics:?}"
    );
    // A forgiven import binds nothing, so it collides with nothing either.
    let source = "import * as Temporal from \"temporal\";\nconsole.log(Temporal.Now.instant());\n";
    let (tree, _) = SyntaxTree::parse(source, file).unwrap();
    let (_, diagnostics) =
        infer_with_transitive_checked(source, "main", &tree, &refs, &[]).unwrap();
    assert!(
        !diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message.contains("duplicate declaration")),
        "{diagnostics:?}"
    );
}

#[test]
fn the_right_of_instanceof_reads_a_namespace_member_as_a_type() {
    // Upstream's parser reads it as a type annotation (`InstanceOf { ty }`;
    // its fixture `generics/class_cross_package_namespace`); an optional call
    // of a class's static reads the class member `L.C` (`infer_optional_chain`).
    let found = package(
        &[
            (
                "lib",
                "import ns from \"./util\";\nexport function main(): void {\n  const p: unknown = ns.make() as unknown;\n  if (p instanceof ns.Plain) {\n    console.log(p);\n  }\n  ns.Plain.k?.();\n}\n",
            ),
            (
                "util",
                "export class Plain {\n  static k(): void {}\n}\nexport function make(): Plain {\n  return new Plain();\n}\n",
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        located(&found),
        [("lib", member_message("ns", "Plain").as_str(), "ns.Plain")]
    );
}

#[test]
fn a_value_import_named_as_a_prelude_class_hides_it() {
    // Upstream's `new` and `instanceof` read `Error` as the prelude's class
    // whatever value an import of the name binds (D-151); an `assert` that
    // is not called both ways is no error.
    let found = script(
        "import { g as Error } from \"@acme/calc\";\nimport * as assert from \"@acme/calc\";\nimport { PI as Promise } from \"@acme/calc\";\nconst e: unknown = 1;\nconsole.log(e instanceof Error, assert.g(), Promise);\n",
        vec![calc()],
        &[],
    );
    assert_eq!(
        located(&found),
        [(
            "main",
            "the import `Error` hides the built-in `Error`",
            "Error"
        )]
    );
    let mut assert_const = calc();
    assert_const.values.insert(
        "assert".to_string(),
        ValueSymbol {
            name: "assert".to_string(),
            mangled_name: mangled("@acme/calc", "assert"),
            declaration_span: Span::at(FileId(0)),
            kind: ValueKind::Const {
                ty: Type::Number,
                doc: None,
            },
        },
    );
    let found = script(
        "import { assert } from \"@acme/calc\";\nconst a: number = assert;\nconsole.log(a);\n",
        vec![assert_const],
        &[],
    );
    assert_eq!(found, []);
}

#[test]
fn an_import_named_as_a_built_in_upstream_resolves_first_hides_it() {
    // Upstream's `resolve_annotation` reads `ReadonlyArray` before its types
    // table, and `names_global_undefined` reads `undefined` past a
    // namespace import; a class named as a prelude type that is a value too
    // collides as a type, as a declaration holds classes as types upstream.
    let found = package(
        &[
            (
                "lib",
                "import { Box as ReadonlyArray } from \"./m\";\nimport * as undefined from \"./m\";\nimport { C as Map } from \"./m\";\nimport { C as Error } from \"./m\";\nexport const a: ReadonlyArray = { v: 1 };\nexport const m = new Map();\nexport const e = new Error();\n",
            ),
            (
                "m",
                "export interface Box {\n  v: number;\n}\nexport class C {}\n",
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    // STC0034 comes before STC0035 (`bindings::check`).
    assert_eq!(
        located(&found),
        [
            (
                "lib",
                "the import `ReadonlyArray` hides the built-in `ReadonlyArray`",
                "ReadonlyArray"
            ),
            (
                "lib",
                "the namespace import `undefined` hides the built-in `undefined`",
                "undefined"
            ),
            (
                "lib",
                "duplicate declaration of type `Map` (import collides with an existing type)",
                "Map"
            ),
            (
                "lib",
                "duplicate declaration of type `Error` (import collides with an existing type)",
                "Error"
            ),
        ]
    );
}

#[test]
fn parentheses_and_the_left_of_instanceof() {
    // Upstream's type annotations drop parentheses, so `extends (L.Base)`
    // and `instanceof (L.C)` are types; the left of `instanceof` is a value.
    let found = package(
        &[
            (
                "lib",
                "import * as L from \"./util\";\nexport class K extends (L.Base) {}\nconst x: unknown = 1;\nexport const b: boolean = x instanceof (L.Base);\nexport const c: boolean = L.PI instanceof Object;\n",
            ),
            (
                "util",
                "export class Base {}\nexport const PI: number = 3;\n",
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    let ours: Vec<(&str, &str, &str)> = located(&found)
        .into_iter()
        .filter(|(_, message, _)| message.starts_with("namespace"))
        .collect();
    assert_eq!(ours, [("lib", member_message("L", "PI").as_str(), "L.PI")]);
}

#[test]
fn a_static_of_a_re_exported_class_is_not_reached_through_a_namespace() {
    let found = package(
        &[
            ("lib", "import * as L from \"./m\";\nL.D.s();\n"),
            ("m", "import { C } from \"./n\";\nexport { C as D };\n"),
            ("n", "export class C {\n  static s(): void {}\n}\n"),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        located(&found),
        [(
            "lib",
            "static members are not accessible through a namespace import",
            "s"
        )]
    );
}

#[test]
fn a_variable_of_a_function_type_named_assert_hides_it() {
    let mut fns = PackageDeclaration::with_package("@acme/fns");
    fns.values.extend([value(
        "@acme/fns",
        "f",
        "f",
        ValueKind::Const {
            ty: Type::Function {
                params: Vec::new(),
                optional: 0,
                ret: Box::new(Type::Void),
                predicate: None,
                has_rest: false,
            },
            doc: None,
        },
    )]);
    let found = script(
        "import { f as assert } from \"@acme/fns\";\nassert();\n",
        vec![fns],
        &[],
    );
    assert_eq!(
        located(&found),
        [(
            "main",
            "the import `assert` hides the built-in `assert`",
            "assert"
        )]
    );
}

#[test]
fn a_value_import_named_readonly_array_and_a_string_keyed_class_member() {
    // `ReadonlyArray` is a type name upstream resolves first: a value of the
    // name means one thing in both. `m["C"].k()` reads the member `m.C`
    // (upstream rewrites only the outer callee, `string_key_callee_as_field`).
    let found = package(
        &[
            (
                "lib",
                "import { g as ReadonlyArray } from \"./m\";\nimport * as m from \"./m\";\nexport const n: number = ReadonlyArray();\nm[\"C\"].k();\n",
            ),
            (
                "m",
                "export function g(): number {\n  return 1;\n}\nexport class C {\n  static k(): void {}\n}\n",
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        located(&found),
        [("lib", member_message("m", "C").as_str(), "m[\"C\"]")]
    );
}
