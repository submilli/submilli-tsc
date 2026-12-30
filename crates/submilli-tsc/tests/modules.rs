//! Submilli module resolution through the API (INT-003; rows `static-esm`,
//! `entry-visibility`, `type-only-transitive`, `import-cycles` of
//! `docs/divergences.md`, the retired `module-names` and
//! `module-specifiers`; I-031, I-049): a relative specifier names a module
//! of the package by `ModulePath`, any other a package of the compile by its
//! exact name, and nothing else resolves. Expected messages are the pin's,
//! or upstream's for the Submilli rules (STC0028, STC0029). The command
//! line's resolution is `tests/submilli_tsc.rs`'.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::collections::BTreeMap;
use std::fmt::Write as _;

use common::runtime;
use submilli_front_end::{
    Diagnostic, Dispatch, FileId, GenericParameters, ModulePath, Package, PackageDeclaration,
    Param, PropertySig, Sources, Span, Type, TypeKind, TypeSymbol, ValueKind, ValueSymbol,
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

/// `(module, message, covered)` of each of `found`.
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

fn interface(package: &str, name: &str, properties: &[(&str, Type)]) -> TypeSymbol {
    TypeSymbol {
        name: name.to_string(),
        mangled_name: mangled(package, name),
        declaration_span: Span::at(FileId(0)),
        kind: TypeKind::Interface {
            call: None,
            construct: None,
            extends: Vec::new(),
            more_indexes: Vec::new(),
            generics: GenericParameters::default(),
            methods: BTreeMap::new(),
            properties: properties
                .iter()
                .map(|(field, ty)| {
                    (
                        (*field).to_string(),
                        PropertySig {
                            ty: ty.clone(),
                            readonly: true,
                            optional: false,
                            intrinsic: false,
                            doc: None,
                        },
                    )
                })
                .collect(),
            index: None,
            dispatch: Dispatch::VTable,
            doc: None,
        },
        type_only: false,
    }
}

fn reference(package: &str, name: &str) -> Type {
    Type::InterfaceRef {
        mangled: mangled(package, name),
        package: Package(package.to_string()),
        name: name.to_string(),
        args: Vec::new(),
    }
}

fn function(package: &str, name: &str, params: Vec<Param>, ret: Type) -> ValueSymbol {
    ValueSymbol {
        name: name.to_string(),
        mangled_name: mangled(package, name),
        declaration_span: Span::at(FileId(0)),
        kind: ValueKind::Function {
            overloads: Vec::new(),
            generics: GenericParameters::default(),
            params,
            ret,
            type_predicate: None,
            doc: None,
        },
        type_only: false,
    }
}

/// A package exporting the function `g(): number` and the interface `T`.
fn exporting_g(name: &str) -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package(name);
    declaration.values.insert(
        "g".to_string(),
        function(name, "g", Vec::new(), Type::Number),
    );
    declaration.types.insert(
        "T".to_string(),
        interface(name, "T", &[("a", Type::Number)]),
    );
    declaration
}

/// `@acme/geometry`: `Point`, and `origin()` of a type of `@acme/units`.
fn geometry() -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package("@acme/geometry");
    declaration.types.insert(
        "Point".to_string(),
        interface(
            "@acme/geometry",
            "Point",
            &[
                ("x", Type::Number),
                ("unit", reference("@acme/units", "Unit")),
            ],
        ),
    );
    declaration.values.insert(
        "origin".to_string(),
        function(
            "@acme/geometry",
            "origin",
            Vec::new(),
            reference("@acme/geometry", "Point"),
        ),
    );
    declaration
}

/// `@acme/units`, a transitive package of `@acme/geometry`.
fn units() -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package("@acme/units");
    declaration.types.insert(
        "Unit".to_string(),
        interface("@acme/units", "Unit", &[("symbol", Type::String)]),
    );
    declaration.values.insert(
        "meter".to_string(),
        function(
            "@acme/units",
            "meter",
            Vec::new(),
            reference("@acme/units", "Unit"),
        ),
    );
    declaration
}

// ---- static-esm: relative specifiers -----------------------------------

#[test]
fn a_relative_specifier_names_a_module_by_its_module_path() {
    // Upstream's `ModulePath::resolve_relative`: a trailing `.ts` or
    // `.subm` and empty or `.` segments go; the pin's Bundler resolution
    // rejected `.ts` (TS5097), `.subm` and a trailing `/` (TS2307, D-101).
    let util = ("util", "export const v: number = 1;\n");
    let nested = (
        "a/b",
        "import { v } from \"../util\";\nexport const w: number = v;\n",
    );
    for specifier in [
        "./util",
        "./util.ts",
        "./util.subm",
        "./util/",
        ".//util",
        "./x/../util",
        "./a/../util.ts",
    ] {
        let lib = format!(
            "import {{ v }} from \"{specifier}\";\nimport {{ w }} from \"./a/b\";\nexport const n: number = v + w;\n"
        );
        assert_eq!(
            package(&[("lib", &lib), util, nested], Vec::new(), Vec::new()),
            [],
            "{specifier}"
        );
    }
}

#[test]
fn a_relative_specifier_names_nothing_else() {
    // The pin's Bundler resolution resolved `./util.js` to `util.ts`, `./dir`
    // to `dir/index.ts` and the rooted `/util` to `util.ts`.
    let modules = [
        ("util", "export const v: number = 1;\n"),
        ("dir/index", "export const v: number = 1;\n"),
        ("data", "export const v: number = 1;\n"),
    ];
    for specifier in [
        "./util.js",
        "./UTIL",
        "./dir",
        "./data.json",
        "../util",
        "/util",
        "acme-util",
        "./missing",
    ] {
        let lib = format!("import {{ v }} from \"{specifier}\";\nexport const n = v;\n");
        let mut all = vec![("lib", lib.as_str())];
        all.extend(modules);
        let quoted = format!("\"{specifier}\"");
        assert_eq!(
            located(&package(&all, Vec::new(), Vec::new())),
            [("lib", not_found(specifier).as_str(), quoted.as_str())],
            "{specifier}"
        );
    }
}

#[test]
fn a_script_has_no_module_to_import() {
    // Upstream: "this package has no sibling modules" (a script's importer
    // is the root); the pin reports TS2307.
    for specifier in ["./main", "./util", "../x"] {
        let source = format!("import {{ v }} from \"{specifier}\";\nconsole.log(v);\n");
        let quoted = format!("\"{specifier}\"");
        assert_eq!(
            located(&script(&source, Vec::new(), &[])),
            [("main", not_found(specifier).as_str(), quoted.as_str())],
            "{specifier}"
        );
    }
}

// ---- the retired `module-names` gap: every module name is checked ------

#[test]
fn every_module_name_is_checked_and_imported_by_its_path() {
    // Names STC0026 refused (D-097): not package-relative, read as a
    // declaration file, or deeper than 32 segments. Each is checked (its
    // type error is reported in it), and imported where `resolve_relative`
    // reaches it.
    let deeper = format!("{}/m", vec!["d"; 32].join("/"));
    let deeper_import = format!("./{deeper}");
    for (name, import) in [
        ("types.d", Some("./types.d")),
        ("x/types.d", Some("./x/types.d")),
        ("x.d.css", Some("./x.d.css")),
        ("__submilli_modules/0", Some("./__submilli_modules/0")),
        (deeper.as_str(), Some(deeper_import.as_str())),
        ("node_modules/x", Some("./node_modules/x")),
        ("@types/x", Some("./@types/x")),
        ("a//b", None),
        ("a/../b", None),
        ("c:lib", Some("./c:lib")),
        ("a\\b", Some("./a\\\\b")),
        ("", None),
        ("./x", None),
    ] {
        let lib = match import {
            Some(specifier) => {
                format!("import {{ v }} from \"{specifier}\";\nexport const n: number = v;\n")
            }
            None => "export {};\n".to_string(),
        };
        let found = package(
            &[
                ("lib", lib.as_str()),
                (name, "export const v: number = \"s\";\n"),
            ],
            Vec::new(),
            Vec::new(),
        );
        assert_eq!(
            located(&found),
            [(
                name,
                "Type 'string' is not assignable to type 'number'.",
                "v"
            )],
            "{name:?}"
        );
    }
}

#[test]
fn modules_whose_names_differ_only_in_case_are_two_modules() {
    // STC0026 refused the later of two (the pin's fold of file names).
    let found = package(
        &[
            (
                "lib",
                "import { a } from \"./m\";\nimport { b } from \"./M\";\nimport { c } from \"./x\u{3A3}\";\nimport { d } from \"./x\u{3C3}\";\nexport const n: number = a + b + c + d;\n",
            ),
            ("m", "export const a: number = 1;\n"),
            (
                "M",
                "export const b: number = 1;\nexport const e: number = \"s\";\n",
            ),
            ("x\u{3A3}", "export const c: number = 1;\n"),
            ("x\u{3C3}", "export const d: number = 1;\n"),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        located(&found),
        [(
            "M",
            "Type 'string' is not assignable to type 'number'.",
            "e"
        )]
    );
}

#[test]
fn a_module_name_deeper_than_the_program_reads_is_checked_in_linear_time() {
    let deep = format!("{}/m", "d/".repeat(100_000).trim_end_matches('/'));
    let lib = format!("import {{ v }} from \"./{deep}\";\nexport const n: string = v;\n");
    let started = std::time::Instant::now();
    let found = package(
        &[
            ("lib", lib.as_str()),
            (deep.as_str(), "export const v = 1;\n"),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert!(started.elapsed() < std::time::Duration::from_secs(20));
    assert_eq!(
        located(&found),
        [(
            "lib",
            "Type 'number' is not assignable to type 'string'.",
            "n"
        )]
    );
}

// ---- static-esm: bare specifiers ---------------------------------------

#[test]
fn a_bare_specifier_names_a_package_by_its_exact_name() {
    let acme = exporting_g("@acme/geometry");
    let ok = "import { g, T } from \"@acme/geometry\";\nimport { readText } from \"submilli:fs\";\nconst t: T = { a: g() };\nconsole.log(t, readText);\n";
    assert_eq!(script(ok, vec![acme.clone()], &[]), []);
    for specifier in [
        "@acme/geometry/",
        "@ACME/geometry",
        "@acme/geometry/T",
        "@acme",
        "geometry",
        "submilli:FS",
        "submilli:prelude",
    ] {
        let source = format!("import {{ g }} from \"{specifier}\";\nconsole.log(g);\n");
        let quoted = format!("\"{specifier}\"");
        assert_eq!(
            located(&script(&source, vec![acme.clone()], &[])),
            [("main", not_found(specifier).as_str(), quoted.as_str())],
            "{specifier}"
        );
    }
}

#[test]
fn a_node_module_name_is_no_package() {
    // The pin's own message for a Node built-in (TS2591).
    for specifier in ["fs", "node:fs"] {
        let source =
            format!("import {{ readFile }} from \"{specifier}\";\nconsole.log(readFile);\n");
        let found = script(&source, Vec::new(), &[]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0].1.starts_with(&format!(
                "Cannot find name '{specifier}'. Do you need to install type definitions for node?"
            )),
            "{found:?}"
        );
    }
}

#[test]
fn a_package_of_the_types_scope_is_the_pins_declaration_package() {
    // Row `types-scope` (D-141): the pin reads `@types/x` as a declaration
    // package before it looks for a module (TS6137), where upstream binds a
    // package of that name.
    for source in [
        "import { g } from \"@types/x\";\nconsole.log(g);\n",
        "import type { T } from \"@types/x\";\nlet t: T | undefined;\nconsole.log(t);\n",
    ] {
        let found = script(source, vec![exporting_g("@types/x")], &[]);
        assert_eq!(
            located(&found),
            [(
                "main",
                "Cannot import type declaration files. Consider importing 'x' instead of '@types/x'.",
                "\"@types/x\""
            )],
            "{source}"
        );
    }
}

#[test]
fn a_package_of_any_name_is_imported_by_its_exact_name() {
    // I-031: a pattern or a rooted name, which the pin finds no ambient
    // module of, is a module file the resolver names by the exact name.
    for name in ["pkg:s*", "*", "^/x", "/abs", "c:/x"] {
        let source = format!(
            "import {{ g, T }} from \"{name}\";\nconst t: T = {{ a: g() }};\nconsole.log(t);\n"
        );
        assert_eq!(script(&source, vec![exporting_g(name)], &[]), [], "{name}");
        // Its declarations are types, not `any`.
        let wrong = format!(
            "import {{ g, T }} from \"{name}\";\nconst t: T = {{ a: \"s\" }};\nconst s: string = g();\nconsole.log(t, s);\n"
        );
        assert_eq!(
            located(&script(&wrong, vec![exporting_g(name)], &[])),
            [
                (
                    "main",
                    "Type 'string' is not assignable to type 'number'.",
                    "a"
                ),
                (
                    "main",
                    "Type 'number' is not assignable to type 'string'.",
                    "s"
                ),
            ],
            "{name}"
        );
        let other = "import { g } from \"pkg:sX\";\nconsole.log(g);\n";
        assert_eq!(
            located(&script(other, vec![exporting_g(name)], &[])),
            [("main", not_found("pkg:sX").as_str(), "\"pkg:sX\"")],
            "{name}"
        );
    }
    // Another package's reference to its types names them.
    for name in ["pkg:s*", "^/x", "/abs"] {
        let mut uses = PackageDeclaration::with_package("@acme/uses");
        uses.values.insert(
            "f".to_string(),
            function(
                "@acme/uses",
                "f",
                vec![Param::new("t", reference(name, "T"))],
                Type::Void,
            ),
        );
        let source = "import { f } from \"@acme/uses\";\nf({ a: 1 });\nf({ a: \"s\" });\n";
        for (direct, transitive) in [
            (vec![uses.clone(), exporting_g(name)], Vec::new()),
            (vec![uses.clone()], vec![exporting_g(name)]),
        ] {
            let found = script(source, direct, &transitive);
            assert_eq!(
                located(&found),
                [(
                    "main",
                    "Type 'string' is not assignable to type 'number'.",
                    "a"
                )],
                "{name}"
            );
        }
    }
    // A name upstream reads as a relative specifier is no package.
    let source = "import { g } from \"./x\";\nconsole.log(g);\n";
    assert_eq!(
        located(&script(source, vec![exporting_g("./x")], &[])),
        [("main", not_found("./x").as_str(), "\"./x\"")]
    );
}

#[test]
fn a_rooted_package_is_named_from_every_file() {
    // A rooted name's types are named from the global file (a host
    // function), the internal file (another package's alias reference) and
    // other modules alike.
    let mut rooted = exporting_g("^/x");
    rooted.types.insert(
        "A".to_string(),
        TypeSymbol {
            name: "A".to_string(),
            mangled_name: mangled("^/x", "A"),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::Alias {
                generics: GenericParameters::default(),
                ty: Type::Number,
                doc: None,
            },
            type_only: false,
        },
    );
    let mut number = runtime()
        .into_iter()
        .find(|declaration| declaration.package_name == "submilli:number")
        .unwrap();
    number.values.insert(
        "h".to_string(),
        function(
            "submilli:number",
            "h",
            vec![Param::new("t", reference("^/x", "T"))],
            Type::Void,
        ),
    );
    let mut aliased = PackageDeclaration::with_package("@acme/aliased");
    aliased.values.insert(
        "k".to_string(),
        function(
            "@acme/aliased",
            "k",
            vec![Param::new(
                "a",
                Type::AliasRef {
                    mangled: mangled("^/x", "A"),
                    package: Package("^/x".to_string()),
                    name: "A".to_string(),
                    args: Vec::new(),
                },
            )],
            Type::Void,
        ),
    );
    let source =
        "import { k } from \"@acme/aliased\";\nh({ a: 1 });\nh({ a: \"s\" });\nk(1);\nk(\"t\");\n";
    let found = script(source, vec![number, aliased], &[rooted]);
    assert_eq!(
        located(&found),
        [
            (
                "main",
                "Type 'string' is not assignable to type 'number'.",
                "a"
            ),
            (
                "main",
                "Argument of type 'string' is not assignable to parameter of type 'number'.",
                "\"t\""
            ),
        ]
    );
}

// ---- entry-visibility ----------------------------------------------------

#[test]
fn a_dependencys_internal_types_are_not_importable() {
    // A dependency's surface is its root module's exports (`values`,
    // `types`); the types of its other modules (`runtime_types`) are named
    // by its signatures only.
    let mut geometry = PackageDeclaration::with_package("@acme/geometry");
    geometry.runtime_types.insert(
        "Internal".to_string(),
        interface("@acme/geometry", "Internal", &[("x", Type::Number)]),
    );
    geometry.values.insert(
        "origin".to_string(),
        function(
            "@acme/geometry",
            "origin",
            Vec::new(),
            reference("@acme/geometry", "Internal"),
        ),
    );
    let ok = "import { origin } from \"@acme/geometry\";\nconst x: number = origin().x;\nconsole.log(x);\n";
    assert_eq!(script(ok, vec![geometry.clone()], &[]), []);
    let internal = "import { Internal } from \"@acme/geometry\";\nconst i: Internal = { x: 1 };\nconsole.log(i);\n";
    assert_eq!(
        located(&script(internal, vec![geometry], &[])),
        [(
            "main",
            "Module '\"@acme/geometry\"' has no exported member 'Internal'.",
            "Internal"
        )]
    );
}

// ---- type-only-transitive -------------------------------------------------

#[test]
fn an_import_from_a_type_only_package_is_an_error() {
    // Upstream's `populate_imports`: "not a dependency", at the specifier;
    // the pin resolves the import to the package's types (a value import is
    // also its TS2305: the module declares types only).
    let help = "`@acme/units` is in this package's dependency closure — a dependency depends on it — so its types resolve, but importing from it needs `@acme/units` in this package's own `dependencies`";
    for (source, also) in [
        (
            "import { Unit } from \"@acme/units\";\nlet u: Unit | undefined;\nconsole.log(u);\n",
            None,
        ),
        (
            "import type { Unit } from \"@acme/units\";\nlet u: Unit | undefined;\nconsole.log(u);\n",
            None,
        ),
        (
            "import * as units from \"@acme/units\";\nlet u: units.Unit | undefined;\nconsole.log(u);\n",
            None,
        ),
        (
            "let u: import(\"@acme/units\").Unit | undefined;\nconsole.log(u);\n",
            None,
        ),
        (
            "import { meter } from \"@acme/units\";\nconsole.log(meter);\n",
            Some("Module '\"@acme/units\"' has no exported member 'meter'."),
        ),
    ] {
        let found = script(source, vec![geometry()], &[units()]);
        let mut expected: Vec<Found> = also
            .map(|message| {
                (
                    "main".to_string(),
                    message.to_string(),
                    "meter".to_string(),
                    // DIA-006: the module's exports.
                    vec!["exports: Unit".to_string()],
                )
            })
            .into_iter()
            .collect();
        expected.push((
            "main".to_string(),
            "package `@acme/units` is not a dependency of `main`".to_string(),
            "\"@acme/units\"".to_string(),
            vec![help.to_string()],
        ));
        assert_eq!(found, expected, "{source}");
    }
    // A package's module names its own package; a direct dependency that is
    // also transitive is imported.
    let found = package(
        &[(
            "lib",
            "export { Unit } from \"@acme/units\";\nimport { origin } from \"@acme/geometry\";\nexport const x: number = origin().x;\n",
        )],
        vec![geometry()],
        vec![units()],
    );
    assert_eq!(
        located(&found),
        [(
            "lib",
            "package `@acme/units` is not a dependency of `@acme/app`",
            "\"@acme/units\""
        )]
    );
    // A relative specifier is a module, even where a type-only package has
    // its name (upstream's `populate_relative_import` comes first).
    let mut relative = units();
    relative.package_name = "./util".to_string();
    let found = package(
        &[
            (
                "lib",
                "import { u } from \"./util\";\nexport const x: number = u;\n",
            ),
            ("util", "export const u = 1;\n"),
        ],
        Vec::new(),
        vec![relative],
    );
    assert_eq!(found, []);
    let direct = "import { meter } from \"@acme/units\";\nconsole.log(meter().symbol);\n";
    assert_eq!(script(direct, vec![geometry(), units()], &[units()]), []);
    // The types still resolve through the dependency.
    let through = "import { origin } from \"@acme/geometry\";\nconst s: string = origin().unit.symbol;\nconsole.log(s);\n";
    assert_eq!(script(through, vec![geometry()], &[units()]), []);
}

// ---- import-cycles ----------------------------------------------------------

fn cycle_help() -> Vec<String> {
    vec![
        "break the cycle by inlining one import or extracting shared declarations into a third module"
            .to_string(),
    ]
}

#[test]
fn a_circular_import_is_an_error_naming_the_cycle() {
    // Upstream's `topo_order`: modules in name order, depth first; the first
    // edge back to a module being visited closes the cycle, listed from it.
    let found = package(
        &[
            (
                "lib",
                "import { u } from \"./util\";\nexport const l: number = u;\n",
            ),
            (
                "util",
                "import { l } from \"./lib\";\nexport const u: number = 1;\nexport const k = l;\n",
            ),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        found,
        [(
            "util".to_string(),
            "circular import: lib -> util -> lib".to_string(),
            "\"./lib\"".to_string(),
            cycle_help()
        )]
    );
    // A module importing itself; an edge of `export … from` and of
    // `import type`; a side-effect import (row `side-effect-imports`; upstream
    // parses none) and a cycle reached from a module outside it.
    for (modules, expected, module, at) in [
        (
            vec![(
                "lib",
                // A namespace member is called.
                "import * as own from \"./lib\";\nexport function a(): number {\n  return 1;\n}\nexport const b = own.a();\n",
            )],
            "circular import: lib -> lib",
            "lib",
            "\"./lib\"",
        ),
        (
            vec![
                ("lib", "export { b } from \"./b\";\n"),
                (
                    "b",
                    "import type { T } from \"./c\";\nexport const b = 1;\n",
                ),
                ("c", "export { b } from \"./b\";\nexport type T = number;\n"),
            ],
            "circular import: b -> c -> b",
            "c",
            "\"./b\"",
        ),
        (
            vec![
                ("lib", "import \"./z\";\nexport {};\n"),
                ("y", "import \"./z\";\nexport {};\n"),
                ("z", "import \"./y\";\nexport {};\n"),
            ],
            "circular import: z -> y -> z",
            "y",
            "\"./z\"",
        ),
    ] {
        let found = package(&modules, Vec::new(), Vec::new());
        assert_eq!(
            found,
            [(
                module.to_string(),
                expected.to_string(),
                at.to_string(),
                cycle_help()
            )],
            "{modules:?}"
        );
    }
}

#[test]
fn only_the_first_cycle_is_reported_and_none_beside_a_missing_module() {
    let found = package(
        &[
            ("lib", "export {};\n"),
            ("a", "import \"./b\";\nexport {};\n"),
            ("b", "import \"./a\";\nexport {};\n"),
            ("c", "import \"./d\";\nexport {};\n"),
            ("d", "import \"./c\";\nexport {};\n"),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        located(&found),
        [("b", "circular import: a -> b -> a", "\"./a\"")]
    );
    // Upstream builds no order when a relative import names no module; the
    // pin reports TS2307 there.
    let found = package(
        &[
            (
                "lib",
                "import { m } from \"./missing\";\nexport const n = m;\n",
            ),
            ("a", "import \"./b\";\nexport {};\n"),
            ("b", "import \"./a\";\nexport {};\n"),
        ],
        Vec::new(),
        Vec::new(),
    );
    assert_eq!(
        located(&found),
        [("lib", not_found("./missing").as_str(), "\"./missing\"")]
    );
}

#[test]
fn a_long_cycle_is_found_without_recursion() {
    // 3,000 modules in a ring: the walk keeps its own stack.
    let count = 3_000;
    let names: Vec<String> = (0..count)
        .map(|index| {
            if index == 0 {
                "lib".to_string()
            } else {
                format!("m{index:04}")
            }
        })
        .collect();
    let texts: Vec<String> = (0..count)
        .map(|index| {
            let next = (index + 1) % count;
            let target = if next == 0 {
                "lib".to_string()
            } else {
                format!("m{next:04}")
            };
            format!("import \"./{target}\";\nexport {{}};\n")
        })
        .collect();
    let modules: Vec<(&str, &str)> = names
        .iter()
        .map(String::as_str)
        .zip(texts.iter().map(String::as_str))
        .collect();
    let found = package(&modules, Vec::new(), Vec::new());
    assert_eq!(found.len(), 1, "{:?}", found.first());
    let (module, message, _, _) = &found[0];
    // Name order: the walk starts at `lib`, and the edge `m2999 -> lib`
    // closes the ring.
    assert_eq!(module, "m2999");
    assert!(
        message.starts_with("circular import: lib -> m0001 -> m0002 -> "),
        "{message}"
    );
    assert!(message.ends_with(" -> m2998 -> m2999 -> lib"), "{message}");
}

#[test]
fn many_imports_of_a_deep_or_long_module_resolve_in_linear_time() {
    // The importer's path is not read again for each import: a module
    // 100,000 segments deep, or of a 100,000-byte name, with 20,000 imports
    // (the base refused the first, STC0026, and its relative resolution read
    // the importer's path per import).
    let mut text = String::new();
    for index in 0..20_000 {
        writeln!(text, "import {{ v{index} }} from \"./x{index}\";").unwrap();
    }
    text.push_str("export {};\n");
    for name in [
        format!("{}/m", vec!["d"; 100_000].join("/")),
        format!("{}/m", "d".repeat(100_000)),
    ] {
        let started = std::time::Instant::now();
        let found = package(
            &[("lib", "export {};\n"), (name.as_str(), text.as_str())],
            Vec::new(),
            Vec::new(),
        );
        assert!(
            started.elapsed() < std::time::Duration::from_secs(20),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(found.len(), 20_000);
    }
}

#[test]
fn a_class_rule_s_error_at_another_module_s_constructor_is_in_that_module() {
    // INT-078 (O-160): `Sub` in `b`, walked first, inherits `Mid`'s
    // constructor in `a`, which does not take `Base.make`'s argument: the
    // one error is at `Mid`'s parameter, in `a`, with `a`'s offsets, and
    // names `Mid` as constructed (its own comparison fails too).
    let a = "export class Base {\n  constructor(n: number) {}\n  static make(): Base {\n    return new this(1);\n  }\n}\nexport class Mid extends Base {\n  constructor(s: string) {\n    super(1);\n  }\n}\n";
    let b = "import { Mid } from \"./a\";\nexport class Sub extends Mid {}\nexport function main(): number {\n  return 0;\n}\n";
    let found = package(&[("b", b), ("a", a)], Vec::new(), Vec::new());
    assert_eq!(
        located(&found),
        [(
            "a",
            "`new this(…)` in the static member `Base.make` constructs `Mid` where it runs on it, and the parameter `s` of `Mid`'s constructor does not take the type of `Base`'s parameter at its position, which TypeScript checks the arguments against",
            "s: string",
        )],
        "{found:?}"
    );
}

/// The module `b` of a chain of `links` functions `f{k}` whose results a
/// function `t{k}`'s parameter names (`ReturnType<typeof f{k+1}>`), each
/// `f{k}` calling `t{k}` with a number at an enum or an object, the last
/// calling `u` with a number at the enum (row `nominal-enums`, O-31).
fn deferred_chain(links: usize) -> String {
    let mut b = String::from("import { f1 } from \"./a\";\nexport enum E {\n  A = 1,\n}\n");
    for k in 2..links {
        let next = k + 1;
        write!(
            b,
            "export function t{k}(e: E | {{ toString: (radix?: number) => ReturnType<typeof f{next}> | string }}): boolean {{\n  return true;\n}}\nexport function f{k}(n: number) {{\n  return t{k}(n) ? \"a\" : \"b\";\n}}\n"
        )
        .unwrap();
    }
    write!(
        b,
        "function u(e: E): number {{\n  return e;\n}}\nexport function f{links}(k: number) {{\n  return u(k) ? \"a\" : \"b\";\n}}\nexport const z = f1;\n"
    )
    .unwrap();
    b
}

#[test]
fn a_site_met_while_a_deferred_site_is_decided_is_deferred_once_more() {
    // I-786 (PRF-018's rust review, round 1): `a` is checked first; its
    // call `t1(n)` is deferred while `f2`'s result is resolved (`b` is not
    // checked yet), and deciding it at `a`'s end meets `b`'s call sites in
    // its strict run: each is deferred once more, to a round of its own,
    // and decided there. The rounds end; the row's one error is reported
    // once, and no resolution is circular. (`a` is checked before `b`
    // only through the cycle, which row `import-cycles` reports.)
    let a = "import { t2, E } from \"./b\";\nexport function f1(n: number) {\n  return t1(n) ? \"a\" : \"b\";\n}\nfunction t1(e: E | { toString: (radix?: number) => ReturnType<typeof f2> | string }): boolean {\n  return true;\n}\nexport function f2(n: number) {\n  return t2(n) ? \"a\" : \"b\";\n}\n";
    for links in [3, 400] {
        let b = deferred_chain(links);
        let found = package(&[("b", &b), ("a", a)], Vec::new(), Vec::new());
        assert_eq!(
            located(&found),
            [
                (
                    "b",
                    "Argument of type 'number' is not assignable to parameter of type 'E'.",
                    "k"
                ),
                ("b", "circular import: a -> b -> a", "\"./a\"")
            ],
            "{links}"
        );
    }
}

/// A constant of a module has its value before anything calls the module's functions, whatever it
/// imports: files that import one another are an error (row `guard-false-branch`, D-1680).
#[test]
fn a_constant_beside_an_import_is_declared_before_it_is_read() {
    let guard = "const KINDS = [\"a\"];\nexport function f(v: string | number): v is string {\n  try { if (KINDS.length > 9) { } } catch { return false; }\n  return typeof v === \"string\";\n}\n";
    let other = "export const n = 1;\n";
    let importing = format!("import {{ n }} from \"./b\";\nexport const m = n;\n{guard}");
    let alone = package(&[("a", guard), ("b", other)], vec![], vec![]);
    assert_eq!(alone, []);
    let beside = package(&[("a", &importing), ("b", other)], vec![], vec![]);
    assert_eq!(beside, []);

    // (One that the module itself calls first may read it before.)
    let called = format!("import {{ n }} from \"./b\";\nexport const m = f(n);\n{guard}");
    let found = package(&[("a", &called), ("b", other)], vec![], vec![]);
    let [(module, message, ..)] = found.as_slice() else {
        panic!("{found:#?}");
    };
    assert_eq!(module, "a");
    assert!(
        message.starts_with("the guard says `v is string`"),
        "{message}"
    );
}
