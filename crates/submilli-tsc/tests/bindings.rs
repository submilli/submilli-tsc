//! What an import binds and what a script may declare, through the API
//! (INT-013, INT-015; rows `default-import-namespace` (O-74),
//! `prelude-import-noop` (O-110) and the script mode of
//! `ambient-declarations` (O-86) of `docs/divergences.md`; I-039, I-049).
//! Where no operator decision applies an import binds what TypeScript
//! binds (D-173), and the expected messages are the pin's. The `pin`-mode side of every rule is `bindings::tests`
//! (`src/bindings/tests.rs`); the test surface (`test-visibility`) is
//! crate-private and is tested in `typechecker::infer::tests`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::collections::BTreeMap;

use common::runtime;
use submilli_front_end::{
    Diagnostic, FileId, GenericParameters, ModulePath, PackageDeclaration, Sources, Span, Type,
    ValueKind, ValueSymbol,
};
use submilli_tsc::SyntaxTree;
use submilli_tsc::typechecker::infer::{infer_package_checked, infer_with_transitive_checked};

/// One diagnostic as the tests compare it: the module it is in (`""` for
/// none), its message, the text its span covers, and its help.
type Found = (String, String, String, Vec<String>);

/// The diagnostics of a package of `modules` (path, text; the first is the
/// root) named `@acme/app`, inferred with the runtime's declarations and
/// `external`, and the type-only `transitive` ones: the checker's alone,
/// without the lowering's (`tests/lowering_packages.rs` lowers packages).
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
                common::rule_help(diagnostic),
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

fn mangled(package: &str, name: &str) -> submilli_front_end::MangledName {
    submilli_front_end::mangle::package_symbol(package, name)
}

fn value(package: &str, key: &str, name: &str, kind: ValueKind) -> (String, ValueSymbol) {
    (
        key.to_string(),
        ValueSymbol {
            name: name.to_string(),
            mangled_name: mangled(package, name),
            declaration_span: Span::at(FileId(0)),
            kind,
            type_only: false,
        },
    )
}

fn function_of(ret: Type) -> ValueKind {
    ValueKind::Function {
        overloads: Vec::new(),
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
fn a_default_import_of_a_relative_module_is_typescripts() {
    // D-176 (O-74 clarified): a default import binds the namespace of a
    // package only; a relative module is a TypeScript module of the
    // package, and one of no default export is the pin's TS1192 (I-049).
    let found = package(
        &[
            (
                "lib",
                "import util from \"./util\";\nexport const n: number = util.answer();\n",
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
        [("lib", "Module '\"/util\"' has no default export.", "util")]
    );
    // Its namespace is `import * as`.
    let found = package(
        &[
            (
                "lib",
                "import * as util from \"./util\";\nexport const n: number = util.answer();\nconst p: util.P = { x: \"a\" };\nconsole.log(p);\n",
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
            type_only: false,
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

// ---- ambient-declarations (script mode) -----------------------------------

#[test]
fn a_declare_in_a_script_is_an_error() {
    // The operator's O-86: a script compile rejects every `declare`; the pin
    // accepts each; a package compile accepts them as the pin does.
    let source = "declare const x: number;\ndeclare function f(): void;\nexport declare let y: string;\nclass C {\n  declare z: number;\n}\ndeclare global {\n  interface G {}\n}\nconsole.log(x, y, new C());\n";
    // (`new C()`, not `C`: a class read as a value is row
    // `class-values`' error with the feature off, as the product builds.)
    let found = script(source, Vec::new(), &[]);
    let message = "`declare` is not allowed in a script";
    // (The global augmentation is the syntax gate's too, with the feature
    // `namespaces` off, as the product builds: PRF-001.)
    let namespaces = "Namespaces and global augmentations are excluded from this language profile.";
    assert_eq!(
        located(&found),
        [
            ("main", namespaces, "declare global"),
            ("main", message, "declare"),
            ("main", message, "declare"),
            ("main", message, "declare"),
            ("main", message, "declare"),
            ("main", message, "declare"),
        ]
    );
    assert_eq!(
        found[1].3,
        [
            "`declare` describes what something else provides, and nothing provides a script's: give the declaration its value without `declare`, or remove an ambient block (`declare global`, `declare module`)"
        ]
    );
    let found = package(&[("lib", source)], Vec::new(), Vec::new());
    assert_eq!(located(&found), [("lib", namespaces, "declare global")]);
}
