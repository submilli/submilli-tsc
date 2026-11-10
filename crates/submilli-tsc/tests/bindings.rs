//! What an import binds and what a script may declare, through the API
//! (INT-013, INT-015; rows `default-import-namespace`, `type-only-import`,
//! `prelude-import-noop`, `namespace-import-members`, `script-export` and
//! the script mode of `ambient-declarations` of `docs/divergences.md`;
//! I-039, I-049). The rules are Submilli's module rules
//! (`~/git/submilli/spec.md` §1.10, D-170, D-171); where none applies an
//! import binds what TypeScript binds, and the expected messages are the
//! pin's. The `pin`-mode side of every rule is `bindings::tests`
//! (`src/bindings/tests.rs`); the test surface (`test-visibility`) is
//! crate-private and is tested in `typechecker::infer::tests`.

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

/// The help of a namespace `name` imported from `module` used as a value.
fn namespace_help(name: &str, module: &str) -> String {
    format!(
        "access a member via `{name}.<export>(…)`, or use a named import: `import {{ <export> }} from \"{module}\";`"
    )
}

fn member_message(namespace: &str, member: &str) -> String {
    format!("namespace member `{namespace}.{member}` is only valid in call position")
}

// ---- default-import-namespace ----------------------------------------

#[test]
fn a_default_import_binds_the_packages_namespace() {
    // Spec §1.10: `import uuid from "submilli:uuid"` binds the namespace,
    // as `import * as` does.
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
    // I-049: the pin's TS1192 "Module has no default export"; a default
    // import binds the namespace whatever the module exports. Its types are
    // named through it too.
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
    // I-039: a named import of `default` reads the value the package
    // declares; a default import still binds the namespace.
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

#[test]
fn a_named_import_of_default_names_an_export_default_only() {
    // A package has no default export (spec §1.10), so `{ default as d }`
    // names an export keyed `default` only: the pin's TS2305, for a
    // package as for a relative module, where the pin gives a package, a
    // declaration file as the global scope renders it, a synthetic default
    // (D-171).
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
    let found = package(
        &[
            (
                "lib",
                "import { default as u } from \"./util\";\nexport const n: number = u.answer();\n",
            ),
            (
                "util",
                "export function answer(): number {\n  return 42;\n}\n",
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        located(&found),
        [(
            "lib",
            "Module '\"./util\"' has no exported member 'default'.",
            "default"
        )]
    );
}

// ---- type-only-import --------------------------------------------------

#[test]
fn a_type_only_import_is_a_plain_import() {
    // Spec §1.10: the type-only forms are "a no-op synonym for the plain
    // form"; the pin's TS1361 on each value use.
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
    // Spec §1.10 names `export type { X }` among the synonyms: the pin's
    // TS1362 at the importer's value use.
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
    // TS2206, TypeScript's grammar error of the declaration, as the spec is
    // silent on it (D-145).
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
    // Spec §1.10: "Importing a prelude namespace under its own name
    // (`import { Temporal } from "temporal"`, `import * as Temporal from
    // "temporal"`, any unresolved specifier) is accepted as a no-op". Each
    // name is the global: the misuse is the pin's error, so nothing is
    // `any`. A specifier that names no package of the compile is unresolved,
    // whatever it spells (D-171).
    for source in [
        "import { Temporal } from \"temporal\";\nconst s: string = Temporal.Now.instant();\n",
        "import * as Temporal from \"TEMPORAL\";\nconst s: string = Temporal.Now.instant();\n",
        "import Temporal from \"temporal\";\nconst s: string = Temporal.Now.instant();\n",
        "import { Temporal } from \"@js-temporal/polyfill\";\nconst s: string = Temporal.Now.instant();\n",
        "import { Temporal as Temporal, Math } from \"x\";\nconst s: string = Temporal.Now.instant();\n",
        "import type { Temporal } from \"temporal\";\nconst s: string = Temporal.Now.instant();\n",
        "import * as Temporal from \"@js-temporal/polyfill\";\nconst s: string = Temporal.Now.instant();\n",
        "import Temporal from \"date-fns\";\nconst s: string = Temporal.Now.instant();\n",
        "import { Temporal } from \"@mcp/temporal\";\nconst s: string = Temporal.Now.instant();\n",
        "import { Temporal } from \"@tools\";\nconst s: string = Temporal.Now.instant();\n",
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
    // Spec §1.10: "Aliasing one (…) is an error — prelude namespaces are not
    // rebindable": the pin's TS2307 of the unresolved specifier. So is a
    // specifier that resolves, a package of the compile (the prelude
    // itself) or a relative one (a module of the package, or none in a
    // script), and the forms the spec does not support (default and named
    // bindings together).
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
            "import { Math as Temporal } from \"x\";\nconsole.log(Temporal);\n",
            "x",
        ),
        (
            "import { Math } from \"submilli:prelude\";\nconsole.log(Math.abs(1));\n",
            "submilli:prelude",
        ),
        (
            "import { Temporal } from \"./temporal\";\nconsole.log(Temporal);\n",
            "./temporal",
        ),
        ("import T from \"temporal\";\nconsole.log(T);\n", "temporal"),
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
fn a_prelude_namespace_import_of_a_package_is_no_forgiven_import() {
    // A type-only package resolves (row `type-only-transitive`), so an
    // import of it is refused as one (STC0028), whatever it names (D-171);
    // a package of the compile binds as any package.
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
    assert_eq!(
        located(&found),
        [
            (
                "main",
                "Module '\"@acme/units\"' has no exported member 'Temporal'.",
                "Temporal"
            ),
            (
                "main",
                "package `@acme/units` is not a dependency of `main`",
                "\"@acme/units\""
            ),
        ]
    );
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

#[test]
fn the_runtimes_forgiven_prelude_imports_check_clean() {
    // The runtime's programs `imports/import_prelude_namespace_forgiven.subm`
    // and `import_prelude_namespace_star_forgiven.subm`.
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
fn a_forgiven_prelude_import_is_no_export() {
    // The import "binds nothing new" (spec §1.10), so the module declares
    // nothing of the name to export: STC0033.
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
    // TS2206 stays (D-145); an empty list imports no prelude namespace, so
    // it is not forgiven and names no module (TS2307).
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

// ---- namespace-import-members -------------------------------------------

#[test]
fn a_namespace_member_is_only_called() {
    // Spec §1.10: "A namespace binding may only appear as the left side of
    // a member access", "A namespace member may only appear in call
    // position"; the pin accepts each. The helps name the import's module.
    let found = script(
        "import L from \"@acme/calc\";\nimport * as C from \"@acme/calc\";\nconst n: number = L.g() + C.g();\nconst f = L.g;\nconst p = C.PI;\nconst l = L;\nconst o = { C };\nconsole.log(n, f, p, l, o, C.PI, L.g);\n",
        vec![calc()],
        &[],
    );
    // A member passed to a call is not called itself.
    assert_eq!(
        located(&found),
        [
            ("main", member_message("L", "g").as_str(), "L.g"),
            ("main", member_message("C", "PI").as_str(), "C.PI"),
            ("main", "namespace `L` cannot be used as a value", "L"),
            ("main", "namespace `C` cannot be used as a value", "C"),
            ("main", member_message("C", "PI").as_str(), "C.PI"),
            ("main", member_message("L", "g").as_str(), "L.g"),
        ]
    );
    assert_eq!(
        found[1].3,
        ["to bind it as a value, use `import { PI } from \"@acme/calc\";`"]
    );
    assert_eq!(found[2].3, [namespace_help("L", "@acme/calc")]);
}

#[test]
fn a_namespace_members_class_is_a_member_too() {
    // `new L.Calc()`, `L.Calc.add(…)`, `L.Calc.K` and `L.Color.Red` read
    // the member `L.Calc` or `L.Color` not in call position (D-171); types
    // (`L.Calc`, `typeof L`) are no values.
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
        located(&found),
        [
            ("lib", member_message("L", "Calc").as_str(), "L.Calc"),
            ("lib", member_message("L", "Calc").as_str(), "L.Calc"),
            ("lib", member_message("L", "Calc").as_str(), "L.Calc"),
            ("lib", member_message("L", "Color").as_str(), "L.Color"),
        ]
    );
    assert_eq!(
        found[0].3,
        ["to bind it as a value, use `import { Calc } from \"./util\";`"]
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

#[test]
fn a_literal_key_is_a_member_and_an_optional_call_is_a_call() {
    // TypeScript reads `C["g"]` and ``C[`g`]`` as the member `g`; an
    // optional call or member access is a call of the member (D-171).
    let found = script(
        "import * as C from \"@acme/calc\";\nconst k = \"g\";\nconst n: number = C[\"g\"]() + C[`g`]();\nconst p = C[\"PI\"];\nconst b = C[`PI`];\nconst q = C[k];\nconst r = C.g?.();\nconst o = C?.g();\nconst e = C?.[\"g\"]();\nconst v = C?.PI;\nconsole.log(n, p, b, q, r, o, e, v);\n",
        vec![calc()],
        &[],
    );
    assert_eq!(
        located(&found),
        [
            ("main", member_message("C", "PI").as_str(), "C[\"PI\"]"),
            ("main", member_message("C", "PI").as_str(), "C[`PI`]"),
            ("main", "namespace `C` cannot be used as a value", "C"),
            ("main", member_message("C", "PI").as_str(), "C?.PI"),
        ]
    );
}

#[test]
fn parentheses_and_non_null_assertions_change_nothing() {
    // Neither changes the value or its type.
    let found = script(
        "import * as C from \"@acme/calc\";\nconst n: number = (C).g() + (C.g)() + ((C))[\"g\"]() + C!.g() + C.g!() + (C!).g!();\nconst p = (C).PI;\nconst q = C!.PI;\nconst l = (C);\nconst m = C!;\nconsole.log(n, p, q, l, m);\n",
        vec![calc()],
        &[],
    );
    assert_eq!(
        located(&found),
        [
            ("main", member_message("C", "PI").as_str(), "(C).PI"),
            ("main", member_message("C", "PI").as_str(), "C!.PI"),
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
        assert_eq!(found[0].3, [namespace_help("m", "<pkg>")], "{re_export}");
    }
}

#[test]
fn an_unexported_member_and_a_re_exported_class_are_members() {
    // `C.Nope.k()` is the pin's TS2339 and the member `C.Nope` not called;
    // `L.D.s()` of a re-exported class reads the member `L.D`, and
    // `m["C"].k()` the member `m["C"]`.
    let found = script(
        "import * as C from \"@acme/calc\";\nC.Nope.k();\n",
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
            ("main", member_message("C", "Nope").as_str(), "C.Nope"),
        ]
    );
    let found = package(
        &[
            (
                "lib",
                "import * as L from \"./m\";\nL.D.s();\nL[\"D\"].s();\n",
            ),
            ("m", "import { C } from \"./n\";\nexport { C as D };\n"),
            ("n", "export class C {\n  static s(): void {}\n}\n"),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        located(&found),
        [
            ("lib", member_message("L", "D").as_str(), "L.D"),
            ("lib", member_message("L", "D").as_str(), "L[\"D\"]"),
        ]
    );
}

#[test]
fn a_class_s_extends_and_instanceof_read_a_namespace_member_as_a_value() {
    // TypeScript reads a class's `extends` expression and the right of
    // `instanceof` as values, so the member is not in call position
    // (D-171); `implements L.I` is a type.
    let found = package(
        &[
            (
                "lib",
                "import * as L from \"./util\";\nexport class K extends L.Base implements L.I {\n  x: number = 1;\n}\nexport class J extends (L.Base) {}\nconst x: unknown = 1;\nexport const b: boolean = x instanceof L.Base;\nexport const c: boolean = x instanceof (L.Base);\n",
            ),
            (
                "util",
                "export class Base {}\nexport interface I {\n  x: number;\n}\n",
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        located(&found),
        [
            ("lib", member_message("L", "Base").as_str(), "L.Base"),
            ("lib", member_message("L", "Base").as_str(), "L.Base"),
            ("lib", member_message("L", "Base").as_str(), "L.Base"),
            ("lib", member_message("L", "Base").as_str(), "L.Base"),
        ]
    );
}

// ---- imports named as built-ins: TypeScript's binding (D-171) -----------

#[test]
fn an_import_named_as_a_prelude_namespace_binds_the_import() {
    // The import shadows the global, as in TypeScript: `Math` is the
    // module, so `Math.abs` is the pin's TS2339 and `Math.g()` its call.
    let found = script(
        "import * as Math from \"@acme/calc\";\nimport JSON from \"@acme/calc\";\nconst n: number = Math.g() + JSON.g();\nconsole.log(n, Math.abs(1));\n",
        vec![calc()],
        &[],
    );
    assert_eq!(
        located(&found),
        [(
            "main",
            "Property 'abs' does not exist on type 'typeof import(\"@acme/calc\")'.",
            "abs"
        )]
    );
    // A named import of a class under such a name is the class.
    let found = package(
        &[
            (
                "lib",
                "import { Calc as Math } from \"./util\";\nexport const a: string = Math.abs(-1);\n",
            ),
            (
                "util",
                "export class Calc {\n  static abs(x: number): number {\n    return x + 100;\n  }\n}\n",
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        located(&found),
        [(
            "lib",
            "Type 'number' is not assignable to type 'string'.",
            "a"
        )]
    );
}

#[test]
fn an_import_named_as_a_prelude_value_or_type_shadows_it() {
    // `console`, `isNaN`, `assert` and the type `Map` are the imports'.
    let found = script(
        "import * as console from \"@acme/calc\";\nimport { g as isNaN } from \"@acme/calc\";\nimport { g as assert } from \"@acme/calc\";\nconst n: number = console.g() + isNaN() + assert();\nconst s: string = assert();\nconsole.log(n, s);\n",
        vec![calc()],
        &[],
    );
    assert_eq!(
        located(&found),
        [
            (
                "main",
                "Type 'number' is not assignable to type 'string'.",
                "s"
            ),
            (
                "main",
                "Property 'log' does not exist on type 'typeof import(\"@acme/calc\")'.",
                "log"
            ),
        ]
    );
    let found = package(
        &[
            (
                "lib",
                "import type { P as Map, P as ReadonlyArray } from \"./util\";\nimport { C as Error } from \"./util\";\nexport const p: Map = { x: 1 };\nexport const q: ReadonlyArray = p;\nexport const e: Error = new Error();\nexport const s: string = e.k;\n",
            ),
            (
                "util",
                "export interface P {\n  x: number;\n}\nexport class C {\n  k: number = 1;\n}\n",
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        located(&found),
        [(
            "lib",
            "Type 'number' is not assignable to type 'string'.",
            "s"
        )]
    );
}

// ---- script-export ------------------------------------------------------

#[test]
fn an_export_list_in_a_script_is_an_error() {
    // Spec §1.10: "the list form `export { … }` (and `export { } from
    // "…"`) are rejected with a focused diagnostic", an empty one too
    // (D-171); `export` on a declaration is accepted and ignored. The pin
    // accepts every one; a package's modules export as the pin does.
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
            ("main", message, "export {};"),
            ("main", message, "export {} from \"@acme/calc\";"),
        ]
    );
    let mark = "this package has a single module; mark the declaration itself (`export function`, `export const`, …) instead";
    let remove = "an empty export list exports nothing: remove the statement";
    let helps: Vec<&str> = found
        .iter()
        .map(|(_, _, _, help)| help[0].as_str())
        .collect();
    assert_eq!(helps, [mark, mark, mark, remove, remove]);
    let found = package(
        &[
            (
                "lib",
                "export { v } from \"./m\";\nconst w = 1;\nexport { w };\nexport {};\n",
            ),
            ("m", "export const v = 1;\n"),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(found, []);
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
