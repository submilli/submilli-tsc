//! A package's modules, loads and runtime entries (INT-134, D-754): the
//! imports TypeScript's emit drops load nothing (I-385), an export name
//! of any text, the mangled names' separator held in it too, and what a
//! consumer reads of it (INT-137, D-998), a package test's imports of its
//! owner's modules, a re-export of another package's names (I-055,
//! CD-041), the
//! runtime's entries (`finalizer`, a `@functions/` package's `run`) and the
//! overrides of a `config` module.
//! The parity crate compiles, links and runs each form through upstream's
//! back end (`submilli-tsc-contract-parity/tests/packages.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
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

/// The (public name, target) of each value entry of `typed_ast`.
fn value_entries(typed_ast: &submilli_front_end::TypedAst) -> Vec<(&str, &str)> {
    typed_ast
        .exports
        .iter()
        .filter(|entry| entry.kind != submilli_front_end::ExportKind::Type)
        .map(|entry| (entry.public_name.as_str(), entry.target.as_str()))
        .collect()
}

#[test]
fn an_export_name_that_holds_the_separator_is_one_segment_of_its_mangled_name() {
    // Beside a static and a closure cache whose names it reads like, of
    // the root's own and through a star export of another module.
    let checked = lowered(&[
        (
            "lib",
            "export class C {\n  static s(): number { return 1; }\n}\nfunction f(): string { return \"x\"; }\nexport function a(): number { return 1; }\nexport { f as \"C#static#s\", f as \"a#<closure>\", f as \"x%y\" };\nexport * from \"./m\";\n",
        ),
        ("m", "let n: number = 1;\nexport { n as \"C#static#n\" };\n"),
    ]);
    assert_eq!(
        value_entries(&checked.typed_ast),
        [
            ("@acme/p#C#static#s", "@acme/p#C#static#s"),
            ("@acme/p#a", "@acme/p#a"),
            ("@acme/p#C%23static%23s", "mod:@acme/p#lib#f"),
            ("@acme/p#a%23<closure>", "mod:@acme/p#lib#f"),
            ("@acme/p#x%25y", "mod:@acme/p#lib#f"),
            ("@acme/p#C%23static%23n", "mod:@acme/p#m#n"),
        ]
    );
    let values: Vec<(&str, &str)> = checked
        .declaration
        .values
        .iter()
        .map(|(key, value)| (key.as_str(), value.mangled_name.as_str()))
        .collect();
    assert_eq!(
        values,
        [
            ("C#static#n", "@acme/p#C%23static%23n"),
            ("C#static#s", "@acme/p#C%23static%23s"),
            ("a", "@acme/p#a"),
            // One function: its binding is its first name's.
            ("a#<closure>", "@acme/p#C%23static%23s"),
            ("x%y", "@acme/p#C%23static%23s"),
        ]
    );
    // A script's.
    let checked = check_script(
        "function f(): number { return 1; }\nexport { f as \"x#y\" };\nconsole.log(f());\n",
        &[],
    )
    .unwrap();
    assert_eq!(checked.diagnostics, []);
    assert_eq!(
        value_entries(&checked.typed_ast),
        [("main#x%23y", "main#f")]
    );
}

#[test]
fn an_export_name_takes_no_name_of_a_function_the_lowering_adds() {
    // The functions that call an intrinsic, read as values, are past a
    // segment of their own.
    let checked = lowered(&[(
        "lib",
        "function f(n: number): number { return n; }\nexport { f as \"#assert\", f as \"#JSON.parse\" };\nexport function g(): unknown {\n  const sure: (condition: boolean, message?: string) => void = assert;\n  sure(true, \"no\");\n  const parse: (text: string) => unknown = JSON.parse;\n  return parse(\"1\");\n}\n",
    )]);
    let functions: BTreeSet<&str> = checked
        .typed_ast
        .functions
        .iter()
        .map(|function| function.mangled_name.as_str())
        .collect();
    assert_eq!(
        functions,
        BTreeSet::from([
            "@acme/p#<intrinsic>#%23JSON.parse",
            "@acme/p#<intrinsic>#%23assert",
            "@acme/p#g",
            "mod:@acme/p#lib#f",
        ])
    );
    assert_eq!(
        value_entries(&checked.typed_ast),
        [
            ("@acme/p#g", "@acme/p#g"),
            ("@acme/p#%23assert", "mod:@acme/p#lib#f"),
            ("@acme/p#%23JSON.parse", "mod:@acme/p#lib#f"),
        ]
    );
}

#[test]
fn a_package_with_an_error_lowers_its_names_that_hold_the_separator() {
    // The error alone is reported, and the tree has the names (INT-026).
    let checked = check_package(
        "@acme/p",
        &[
            (
                "lib",
                "import { s } from \"./a#b\";\nconst wrong: number = \"x\";\nfunction f(): number { return s; }\nexport { f as \"x#y\" };\n",
            ),
            ("a#b", "export let s: number = 2;\n"),
        ],
        &[],
        None,
    )
    .unwrap();
    assert_eq!(
        value_entries(&checked.typed_ast),
        [("@acme/p#x%23y", "mod:@acme/p#lib#f")]
    );
    assert!(
        checked
            .typed_ast
            .globals
            .iter()
            .any(|global| global.mangled_name.as_str() == "mod:@acme/p#a%23b#s")
    );
    assert_eq!(
        messages(Ok(checked)),
        ["Type 'string' is not assignable to type 'number'."]
    );
}

#[test]
fn a_consumer_imports_the_types_a_package_exports_under_any_text() {
    let package = lowered(&[(
        "lib",
        "interface I { x: number }\nclass C { private p: number = 1; get(): number { return this.p; } }\nenum E { A = 1 }\ntype T = string;\nexport { I as \"I#1\", C as \"C#1\", E as \"E#1\", T as \"T#1\", I as \"I.1\", C as \"C.1\" };\n",
    )])
    .declaration;
    let source = |body: &str| {
        format!(
            "import {{ \"C#1\" as C, \"C.1\" as D, \"E#1\" as E }} from \"@acme/p\";\nimport type {{ \"I#1\" as I, \"I.1\" as J, \"T#1\" as T }} from \"@acme/p\";\n{body}\n"
        )
    };
    let reported = |body: &str| {
        check_script(&source(body), &[&package])
            .unwrap()
            .diagnostics
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect::<Vec<_>>()
    };
    // One class under its two names, though it has a private member.
    assert_eq!(
        reported(
            "const i: I = { x: 1 };\nconst j: J = i;\nconst t: T = \"t\";\nconst c: C = new D();\nconsole.log(j.x, t, c.get(), E.A);"
        ),
        [] as [String; 0]
    );
    assert_eq!(
        reported("const i: I = { x: \"1\" };\nconsole.log(i.x);"),
        ["Type 'string' is not assignable to type 'number'."]
    );
    // A package's re-export of one, the class too, is of any text (I-055).
    let reexport = |names: &str| {
        messages(check_package(
            "@acme/q",
            &[(
                "lib",
                &format!("export type {{ {names} }} from \"@acme/p\";\n"),
            )],
            &[&package],
            None,
        ))
    };
    assert_eq!(
        reexport("\"I#1\", \"I#1\" as \"K#2\", \"E#1\", \"T#1\", \"C#1\""),
        [] as [String; 0]
    );
}

#[test]
fn a_packages_declare_of_a_type_is_the_type() {
    // I-1495 (INT-461, D-1862): `declare` says nothing of a type.
    let package = lowered(&[(
        "lib",
        "export declare interface I { field: string }\nexport declare type T = { i: I };\ndeclare interface Own { n: number }\nexport function own(o: Own): number { return o.n; }\n",
    )])
    .declaration;
    let found = check_script(
        "import type { I, T } from \"@acme/p\";\nconst i: I = { field: \"a\" };\nconst t: T = { i };\nconsole.log(t.i.field);\n",
        &[&package],
    )
    .unwrap()
    .diagnostics;
    assert!(found.is_empty(), "{found:#?}");
    // One of a value names nothing that exists at run time (D-1934): the
    // refusal says so, and what a package writes instead (O-86).
    for value in [
        "export declare function f(): number;",
        "export declare const n: number;",
        "declare let n: number;",
        "export declare class C { x: number; }",
        "export declare enum E { a }",
    ] {
        let found = check_package("@acme/p", &[("lib", value)], &[], None)
            .unwrap()
            .diagnostics;
        let [only] = found.as_slice() else {
            panic!("{value}: {found:#?}");
        };
        assert_eq!(
            only.message,
            not_lowered("an ambient declaration of a value")
        );
        assert!(
            only.notes
                .iter()
                .any(|(_, note)| note.contains("src/config.ts")),
            "{only:#?}"
        );
    }
}

/// The `this` type of a member of a package's interface is refused (D-1863,
/// INT-487): the declaration would say the interface, where a consumer's
/// interface that extends it holds the member at its own type. The
/// interface's name lowers.
#[test]
fn a_packages_interface_of_a_this_type_is_refused() {
    let module = |member: &str| {
        format!(
            "const text: string = \"a\";\nconst count: number = 1;\nexport interface Item {{ {member} }}\n"
        )
    };
    for member in [
        "prev?: this",
        "me(): this",
        "each(f: (x: this) => void): void",
        // Each an index signature to TypeScript.
        "[text]: this | number | string",
        "[count]: this | number",
    ] {
        let result = check_package("@acme/p", &[("lib", &module(member))], &[], None);
        let found = match result {
            Ok(checked) => checked.diagnostics,
            Err(error) => {
                assert!(error.fatal.is_none(), "{:?}", error.fatal);
                error.diagnostics
            }
        };
        assert!(
            found
                .iter()
                .any(|diagnostic| diagnostic.message.contains("cannot lower")
                    && diagnostic
                        .notes
                        .iter()
                        .any(|(_, note)| note.contains("CD-375"))),
            "{member}\n{found:#?}"
        );
        lowered(&[("lib", &module(&member.replace("this", "Item")))]);
    }
}

#[test]
fn a_class_and_an_enum_exported_under_several_names_are_one_type_to_a_consumer() {
    let package = lowered(&[(
        "lib",
        "export class C { private p: number = 1; get(): number { return this.p; } }\nexport enum Level { Low = 1 }\nexport { C as D, Level as Rank };\n",
    )])
    .declaration;
    let script = check_script(
        "import { C, D, Level, Rank } from \"@acme/p\";\nconst c: C = new D();\nconst d: D = new C();\nconst level: Level = Rank.Low;\nconsole.log(c.get(), d.get(), level);\n",
        &[&package],
    )
    .unwrap();
    assert_eq!(script.diagnostics, []);
    // Each name is still one a hint finds the package by.
    let script = check_script("console.log(Rank.Low);\n", &[&package]).unwrap();
    assert_eq!(script.diagnostics.len(), 1, "{:?}", script.diagnostics);
    let help = script.diagnostics[0].help.join("\n");
    assert!(help.contains("import { Rank } from"), "{help}");
}

/// The declaration of the package `name` whose root module is `text`, over
/// `dependencies`.
fn declared(name: &str, text: &str, dependencies: &[&PackageDeclaration]) -> PackageDeclaration {
    let checked = check_package(name, &[("lib", text)], dependencies, None).unwrap();
    assert_eq!(checked.diagnostics, [], "{text}");
    checked.declaration
}

#[test]
fn an_enum_re_exported_beside_other_names_is_the_enum_it_was() {
    // TypeScript relates the declarations two packages give of one enum by
    // its name: each package declares it by its own, whatever names it is
    // exported under.
    const LEVEL: &str = "export enum Level { Low = 1, High = 2 }\n";
    let use_both = |lib: &str, mid: &str, script: &str| {
        let lib = declared("@acme/lib", lib, &[]);
        let mid = declared("@acme/mid", mid, &[&lib]);
        check_script(script, &[&lib, &mid]).unwrap().diagnostics
    };
    let two = "import { Level } from \"@acme/lib\";\nimport { Level as M } from \"@acme/mid\";\nconst a: Level = M.Low;\nconst b: M = Level.High;\nconsole.log(a, b);\n";
    // Another name in the package that declares it, before its own in the
    // order of names, and in the one that re-exports it.
    for (lib, mid) in [
        (
            "export enum Level { Low = 1, High = 2 }\nexport { Level as ALevel };\n",
            "export { Level } from \"@acme/lib\";\n",
        ),
        (
            LEVEL,
            "export { Level, Level as ALevel } from \"@acme/lib\";\n",
        ),
    ] {
        assert_eq!(use_both(lib, mid, two), [], "{lib}{mid}");
    }
    // Another name alone.
    let renamed = "import { Level } from \"@acme/lib\";\nimport { Rank } from \"@acme/mid\";\nconst a: Level = Rank.Low;\nconst b: Rank = Level.High;\nconsole.log(a, b);\n";
    assert_eq!(
        use_both(
            LEVEL,
            "export { Level as Rank } from \"@acme/lib\";\n",
            renamed
        ),
        []
    );
    // Two enums stay two.
    let other = use_both(
        LEVEL,
        "enum Other { Low = 1, High = 2 }\nexport { Other as Rank };\n",
        renamed,
    );
    let messages: Vec<&str> = other.iter().map(|error| error.message.as_str()).collect();
    assert_eq!(
        messages,
        [
            "Type 'Other.Low' is not assignable to type 'Level'.",
            "Type 'Level.High' is not assignable to type 'Other'.",
        ]
    );
}

/// The messages of `script` over the package `@acme/lib` of the modules
/// `lib` and `@acme/mid` of the root `mid`, which imports it.
fn over_two(lib: &[(&str, &str)], mid: &str, script: &str) -> Vec<String> {
    let checked = check_package("@acme/lib", lib, &[], None).unwrap();
    assert_eq!(checked.diagnostics, [], "{lib:?}");
    let lib = checked.declaration;
    let mid = declared("@acme/mid", mid, &[&lib]);
    check_script(script, &[&lib, &mid])
        .unwrap()
        .diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

#[test]
fn an_enum_whose_name_the_module_takes_is_the_enum_another_package_re_exports() {
    // The package that exports an enum under another name has something else
    // of the enum's own name: a type, an enum of another module, a value;
    // or the package that re-exports it has.
    const A: &str = "export enum Level { Low = 1, High = 2 }\n";
    let script = "import { Rank } from \"@acme/lib\";\nimport { Rank as M } from \"@acme/mid\";\nconst a: Rank = M.Low;\nconst b: M = Rank.High;\nconsole.log(a, b);\n";
    let same = "export { Rank } from \"@acme/lib\";\n";
    for (lib, mid) in [
        (
            "export { Level as Rank } from \"./a\";\nexport enum Level { Up = 5 }\n",
            same,
        ),
        (
            "export { Level as Kind } from \"./b\";\nexport { Level as Rank } from \"./a\";\n",
            same,
        ),
        (
            "export { Level as Rank } from \"./a\";\nexport const Level: string = \"x\";\n",
            same,
        ),
        (
            "export { Level as Rank } from \"./a\";\n",
            "export { Rank } from \"@acme/lib\";\nexport type Level = string;\n",
        ),
    ] {
        let lib = [
            ("lib", lib),
            ("a", A),
            ("b", "export enum Level { Other = 9 }\n"),
        ];
        assert_eq!(over_two(&lib, mid, script), [""; 0], "{lib:?}{mid}");
    }
}

#[test]
fn an_enum_the_scope_hides_is_the_enum_another_package_re_exports() {
    // I-872: an enum of a transitive package alone, one exported under no
    // identifier, one exported as a type alone.
    const LEVEL: &str = "export enum Level { Low = 1, High = 2 }\nexport function take(l: Level): number { return l; }\n";
    let lib = [("lib", LEVEL)];
    let level = declared("@acme/lib", LEVEL, &[]);
    let mid = declared(
        "@acme/mid",
        "export { Level } from \"@acme/lib\";\n",
        &[&level],
    );
    let top = declared(
        "@acme/top",
        "import { Level } from \"@acme/lib\";\nexport function rank(l: Level): number { return l; }\n",
        &[&level],
    );
    let [prelude, host, stdlib] = runtime_groups();
    let (prelude, host): (Vec<_>, Vec<_>) = (prelude.iter().collect(), host.iter().collect());
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let script = "import { Level } from \"@acme/mid\";\nimport { rank } from \"@acme/top\";\nconsole.log(rank(Level.Low));\n";
    let checked = FRONT_END
        .parse_script(script.to_string(), FileId(0))
        .check(&ScriptRequest {
            stdlib: &stdlib,
            dependencies: &[&mid, &top],
            transitive: &[&level],
            ..ScriptRequest::new(&prelude, &host)
        })
        .unwrap();
    assert_eq!(checked.diagnostics, []);
    for (mid, name) in [
        (
            "export { Level as \"a#b\" } from \"@acme/lib\";\n",
            "\"a#b\"",
        ),
        (
            "export type { Level as Rank } from \"@acme/lib\";\n",
            "Rank",
        ),
    ] {
        let script = format!(
            "import {{ Level, take }} from \"@acme/lib\";\nimport type {{ {name} as M }} from \"@acme/mid\";\nconst m: M = Level.Low;\nconst l: Level = m;\nconsole.log(take(m), l);\n"
        );
        assert_eq!(over_two(&lib, mid, &script), [""; 0], "{mid}");
        // Another enum of the same member's name is not it.
        let script = format!(
            "import type {{ {name} as M }} from \"@acme/mid\";\nenum Other {{ Low = 1, High = 2 }}\nconst m: M = Other.Low;\nconsole.log(m);\n"
        );
        let messages = over_two(&lib, mid, &script);
        assert_eq!(messages.len(), 1, "{mid}{messages:?}");
        assert!(messages[0].contains("'Other.Low'"), "{messages:?}");
    }
}

/// The messages of `script` over `dependencies`, with the packages
/// `transitive` that it may not import.
fn messages_with_transitive(
    script: &str,
    dependencies: &[&PackageDeclaration],
    transitive: &[&PackageDeclaration],
) -> Vec<String> {
    let [prelude, host, stdlib] = runtime_groups();
    let (prelude, host): (Vec<_>, Vec<_>) = (prelude.iter().collect(), host.iter().collect());
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    FRONT_END
        .parse_script(script.to_string(), FileId(0))
        .check(&ScriptRequest {
            stdlib: &stdlib,
            dependencies,
            transitive,
            ..ScriptRequest::new(&prelude, &host)
        })
        .unwrap()
        .diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

const NOT_EXHAUSTIVE: &str =
    "Function lacks ending return statement and return type does not include 'undefined'.";

#[test]
fn a_switch_over_an_enum_through_a_re_export_of_it_is_exhaustive() {
    // I-876: one enum, whichever package a name of it is imported from. A
    // package before the enum's own in the order of names, one after it,
    // and a third over the first: by the enum's name, by another, by no
    // identifier, as a type alone, by an import and an export, by a star.
    let lib = declared(
        "@acme/lib",
        "export enum Level { Low = 1, High = 2 }\nexport function low(): Level { return Level.Low; }\n",
        &[],
    );
    let first = declared(
        "@acme/a",
        "import { Level as L } from \"@acme/lib\";\nexport { Level, Level as Rank } from \"@acme/lib\";\nexport function high(): L { return L.High; }\nexport interface Box { level: L; only: L.High }\n",
        &[&lib],
    );
    let third = declared(
        "@acme/z",
        "import { Rank as R } from \"@acme/a\";\nexport { R as Tier };\nexport type { Level as T } from \"@acme/a\";\nexport { Level as \"a#b\" } from \"@acme/lib\";\n",
        &[&lib, &first],
    );
    let star = declared(
        "@acme/s",
        "export * from \"@acme/z\";\n",
        &[&lib, &first, &third],
    );
    let packages = [&lib, &first, &third, &star];
    let names = "import { Level as Lib, low } from \"@acme/lib\";\nimport { Level, Rank, high, type Box } from \"@acme/a\";\nimport { Tier, T, \"a#b\" as Q } from \"@acme/z\";\nimport { Tier as S } from \"@acme/s\";\n";
    let check = |body: &str| messages_with_transitive(&format!("{names}{body}"), &packages, &[]);
    let used =
        "console.log(low(), high(), Level.Low, Rank.Low, Tier.Low, Q.Low, S.Low, Lib.Low);\n";
    for of in ["Lib", "Level", "Rank", "Tier", "T", "Q", "S"] {
        for by in ["Lib", "Level", "Rank", "Tier", "Q", "S"] {
            let switch = format!(
                "function f(l: {of}): string {{ switch (l) {{ case {by}.Low: return \"low\"; case Tier.High: return \"high\"; }} }}\n"
            );
            // A test by one name's member leaves the other's others.
            let narrowed = format!(
                "function g(l: {of}): Lib.High | null {{ if (l === {by}.Low) {{ const low: Rank.Low = l; return low === S.Low ? null : null; }} return l; }}\n"
            );
            let calls = "const box: Box = { level: Lib.Low, only: Q.High };\nconsole.log(f(low()), g(high()), box.only);\n";
            assert_eq!(
                check(&format!("{switch}{narrowed}{calls}{used}")),
                [""; 0],
                "{of} by {by}"
            );
            // A member left out is.
            let missing = format!(
                "function f(l: {of}): string {{ switch (l) {{ case {by}.Low: return \"low\"; }} }}\nconsole.log(f(low()));\n{used}"
            );
            assert_eq!(check(&missing), [NOT_EXHAUSTIVE], "{of} by {by}");
        }
    }
    assert_eq!(
        check(&format!(
            "const l: Tier.Low = Lib.High;\nconsole.log(l);\n{used}"
        )),
        ["Type 'Level.High' is not assignable to type 'Level.Low'."]
    );
    // The type alone has no value, whose declaration the scope has one.
    assert_eq!(
        check(&format!("console.log(T.Low);\n{used}")),
        ["'T' cannot be used as a value because it was exported using 'export type'."]
    );
}

#[test]
fn an_enum_of_no_dependency_is_one_whatever_packages_re_export_it() {
    let lib = declared(
        "@acme/lib",
        "export enum Level { Low = 1, High = 2 }\n",
        &[],
    );
    let a = declared("@acme/a", "export { Level } from \"@acme/lib\";\n", &[&lib]);
    let b = declared(
        "@acme/b",
        "import { Level } from \"@acme/lib\";\nexport { Level as Rank } from \"@acme/lib\";\nexport function low(): Level { return Level.Low; }\n",
        &[&lib],
    );
    let script = "import { Level } from \"@acme/a\";\nimport { Rank, low } from \"@acme/b\";\nfunction f(l: Level): string { switch (l) { case Rank.Low: return \"low\"; case Level.High: return \"high\"; } }\nconsole.log(f(low()), f(Rank.High));\n";
    // Its package is one a program may not import, whose types the scope
    // hides, or the compile has no declaration of it.
    assert_eq!(
        messages_with_transitive(script, &[&a, &b], &[&lib]),
        [""; 0]
    );
    assert_eq!(messages_with_transitive(script, &[&a, &b], &[]), [""; 0]);
    let missing = script.replace(" case Level.High: return \"high\";", "");
    for transitive in [&[&lib] as &[&PackageDeclaration], &[]] {
        assert_eq!(
            messages_with_transitive(&missing, &[&a, &b], transitive),
            [NOT_EXHAUSTIVE]
        );
    }
}

#[test]
fn an_enum_re_exported_beside_another_of_its_name_is_its_own_package_s() {
    // The package that re-exports the enum has one of its name, which it
    // exports by the name or by another.
    let lib = declared(
        "@acme/lib",
        "export enum Level { Low = 1, High = 2 }\n",
        &[],
    );
    for (own, theirs) in [("Level", "Rank"), ("Rank", "Level")] {
        let mid = check_package(
            "@acme/a",
            &[
                (
                    "lib",
                    &format!(
                        "export {{ Level as {own} }} from \"./m\";\nexport {{ Level as {theirs} }} from \"@acme/lib\";\n"
                    ),
                ),
                ("m", "export enum Level { Up = 5, Down = 6 }\n"),
            ],
            &[&lib],
            None,
        )
        .unwrap()
        .declaration;
        let check = |by: &str| {
            messages_with_transitive(
                &format!(
                    "import {{ Level as Lib }} from \"@acme/lib\";\nimport {{ {own} as Own, {theirs} as Theirs }} from \"@acme/a\";\nfunction f(l: Lib): string {{ switch (l) {{ case Theirs.Low: return \"low\"; case {by}: return \"high\"; }} }}\nfunction g(l: Own): string {{ switch (l) {{ case Own.Up: return \"up\"; case Own.Down: return \"down\"; }} }}\nconsole.log(f(Theirs.High), g(Own.Up));\n"
                ),
                &[&lib, &mid],
                &[],
            )
        };
        assert_eq!(check("Theirs.High"), [""; 0], "{own}");
        let wrong = check("Own.Up");
        assert!(
            wrong.iter().any(|message| message == NOT_EXHAUSTIVE),
            "{own}: {wrong:?}"
        );
    }
}

#[test]
fn a_type_alone_and_another_class_of_its_name_stay_two() {
    // `export type { C }` of one module and `export { C as D }` of another's
    // `C`: two classes, neither taken for the other.
    let class = declared_modules(&[
        (
            "lib",
            "import { C as First } from \"./a\";\nexport type { C } from \"./a\";\nexport { C as D } from \"./b\";\nexport function mk(): First { return new First(); }\n",
        ),
        (
            "a",
            "export class C { private p: number = 1; a(): number { return this.p; } }\n",
        ),
        (
            "b",
            "export class C { private q: number = 1; b(): number { return this.q; } }\n",
        ),
    ]);
    let run = |package: &PackageDeclaration, script: &str| -> Vec<submilli_front_end::Diagnostic> {
        check_script(script, &[package]).unwrap().diagnostics
    };
    assert_eq!(
        run(
            &class,
            "import { C, D, mk } from \"@acme/p\";\nconst c: C = mk();\nconst d: D = new D();\nconsole.log(c.a(), d.b());\n"
        ),
        []
    );
    let wrong = run(
        &class,
        "import { C, D } from \"@acme/p\";\nconst c: C = new D();\nconsole.log(c);\n",
    );
    assert_eq!(wrong.len(), 1, "{wrong:?}");
    assert!(wrong[0].message.contains("p, a"), "{wrong:?}");
    let enums = declared_modules(&[
        (
            "lib",
            "export type { E } from \"./a\";\nexport { E as F } from \"./b\";\n",
        ),
        ("a", "export enum E { A = 1 }\n"),
        ("b", "export enum E { X = \"x\" }\n"),
    ]);
    let wrong = run(
        &enums,
        "import { E, F } from \"@acme/p\";\nconst e: E = F.X;\nconsole.log(e);\n",
    );
    assert_eq!(wrong.len(), 1, "{wrong:?}");
    // The reserved name the message holds is explained by the package.
    assert!(wrong[0].message.contains("__submilli_hidden_"), "{wrong:?}");
    let help = wrong[0].help.join("\n");
    assert!(
        help.contains("is the compiler's name for `F`, declared by the package `@acme/p`"),
        "{help}"
    );
}

/// The messages of the script `script` that imports the package `@acme/p`
/// of `modules`.
fn messages_over(modules: &[(&str, &str)], script: &str) -> Vec<String> {
    check_script(script, &[&declared_modules(modules)])
        .unwrap()
        .diagnostics
        .into_iter()
        .map(|error| error.message)
        .collect()
}

#[test]
fn a_class_names_another_of_its_own_name() {
    // The module declares two `Node`s: the one exported as `TreeNode` in a
    // namespace, where the name is its own, so its reference to the other
    // is written through the module.
    let tree = "import { Node as Other } from \"./graph\";\nexport class Node { depth: number = 0; next: Other = new Other(); at(g: Other): number { return g.id.length; } }\n";
    let class = "export class Node { id: string = \"n\"; }\n";
    for (lib, other) in [
        (
            "export { Node as TreeNode } from \"./tree\";\nexport { Node } from \"./graph\";\n",
            "Node",
        ),
        // Neither exported by its own name.
        (
            "export { Node as TreeNode } from \"./tree\";\nexport { Node as AGraphNode } from \"./graph\";\n",
            "AGraphNode",
        ),
    ] {
        let modules = [("lib", lib), ("tree", tree), ("graph", class)];
        assert_eq!(
            messages_over(
                &modules,
                &format!(
                    "import {{ {other} as G, TreeNode }} from \"@acme/p\";\nconst t: TreeNode = new TreeNode();\nconst g: G = t.next;\nconsole.log(t.at(new G()), t.at(g), t.next.id);\n"
                ),
            ),
            [""; 0],
            "{lib}"
        );
        let wrong = messages_over(
            &modules,
            "import { TreeNode } from \"@acme/p\";\nconst t: TreeNode = new TreeNode();\nconsole.log(t.at(t));\nconst d: number = t.next.depth;\nconsole.log(d);\n",
        );
        assert_eq!(wrong.len(), 2, "{lib}: {wrong:?}");
        assert!(wrong[0].contains("Property 'id' is missing"), "{wrong:?}");
        assert!(
            wrong[1].contains("Property 'depth' does not exist"),
            "{wrong:?}"
        );
    }
    // An interface of the name.
    let modules = [
        (
            "lib",
            "export { Node as TreeNode } from \"./tree\";\nexport type { Node } from \"./graph\";\n",
        ),
        (
            "tree",
            "import type { Node as Other } from \"./graph\";\nexport class Node { depth: number = 0; at(g: Other): string { return g.id; } }\n",
        ),
        ("graph", "export interface Node { id: string }\n"),
    ];
    assert_eq!(
        messages_over(
            &modules,
            "import { TreeNode } from \"@acme/p\";\nimport type { Node } from \"@acme/p\";\nconst n: Node = { id: \"i\" };\nconsole.log(new TreeNode().at(n));\n",
        ),
        [""; 0]
    );
}

#[test]
fn a_generic_class_applies_another_the_scope_shadows_to_itself() {
    // The other class is named past the class of its name, or past a type
    // parameter of its name, with the class around it as its argument.
    let other = "export class Node<T> { id: T; constructor(v: T) { this.id = v; } }\n";
    assert_eq!(
        messages_over(
            &[
                (
                    "lib",
                    "export { Node } from \"./graph\";\nexport { Node as Tree } from \"./tree\";\n",
                ),
                (
                    "tree",
                    "import { Node as Other } from \"./graph\";\nexport class Node<T> { value: T; next: Other<Node<T>> | null = null; constructor(v: T) { this.value = v; } wrap(): Other<Node<T>>[] { return []; } }\n",
                ),
                ("graph", other),
            ],
            "import { Node, Tree } from \"@acme/p\";\nconst t: Tree<number> = new Tree<number>(1);\nconst n: Node<Tree<number>> = new Node<Tree<number>>(t);\nt.next = n;\nconsole.log(n.id.value, t.wrap().length);\n",
        ),
        [""; 0]
    );
    let modules = [
        (
            "lib",
            "import { Node as Other } from \"./graph\";\nimport { Tone as Shade } from \"./tone\";\nexport { Node } from \"./graph\";\nexport { Tone } from \"./tone\";\nexport class Graph<Node, Tone> { next(): Other<Graph<Node, Tone>> | null { return null; } tone(): Shade.Low { return Shade.Low; } }\n",
        ),
        ("graph", other),
        ("tone", "export enum Tone { Low = 1, High = 2 }\n"),
    ];
    assert_eq!(
        messages_over(
            &modules,
            "import { Graph, Tone } from \"@acme/p\";\nconst g: Graph<number, string> = new Graph<number, string>();\nconst n = g.next();\nif (n !== null) {\n  const h: Graph<number, string> = n.id;\n  console.log(h.tone() === Tone.Low);\n}\n",
        ),
        [""; 0]
    );
    let wrong = messages_over(
        &modules,
        "import { Graph } from \"@acme/p\";\nconst g: Graph<number, string> = new Graph<number, string>();\nconst n = g.next();\nif (n !== null) {\n  const h: Graph<string, string> | number = n;\n  console.log(h);\n}\n",
    );
    assert_eq!(wrong.len(), 1, "{wrong:?}");
    assert!(wrong[0].contains("is not assignable to type"), "{wrong:?}");
}

#[test]
fn a_generic_class_the_scope_hides_applies_an_exported_one_to_itself() {
    // I-877: a class exported under no identifier, or as a type alone, is
    // declared in a global file, which names the module's by an `import()`
    // type: the lowering reads the declaration it names, as a type
    // reference's.
    let item = "export class Item<T> { id: T; constructor(v: T) { this.id = v; } }\n";
    let node = "import { Item } from \"./i\";\nexport class N<T> { value: T; constructor(v: T) { this.value = v; } next: Item<N<T>> | null = null; all(xs: Item<T[]>[]): Item<N<Item<T>>>[] { return []; } }\n";
    let check = |export: &str, script: &str| {
        let lib = format!(
            "{export}export {{ Item }} from \"./i\";\nimport {{ N }} from \"./n\";\nexport function mk(): N<number> {{ return new N<number>(1); }}\n"
        );
        messages_over(&[("lib", &lib), ("i", item), ("n", node)], script)
    };
    for (export, import) in [
        ("export { N as \"a#b\" } from \"./n\";\n", "\"a#b\" as N"),
        ("export { N as \"a-b\" } from \"./n\";\n", "\"a-b\" as N"),
        ("export { N as ab } from \"./n\";\n", "ab as N"),
        ("export type { N as ab } from \"./n\";\n", "type ab as N"),
    ] {
        let script = format!(
            "import {{ {import}, Item, mk }} from \"@acme/p\";\nconst t: N<number> = mk();\nt.next = new Item<N<number>>(t);\nconst u: N<number[]> | null = null;\nconsole.log(t.value, t.next.id.value, t.all([]).length, u);\n"
        );
        assert_eq!(check(export, &script), [""; 0], "{export}");
        let wrong = check(
            export,
            &format!(
                "import {{ {import}, Item, mk }} from \"@acme/p\";\nconst t: N<number> = mk();\nconst s: Item<N<string>> | null = t.next;\nconsole.log(s, new Item<number>(1).id);\n"
            ),
        );
        assert_eq!(wrong.len(), 1, "{export}: {wrong:?}");
        assert!(wrong[0].contains("is not assignable to type"), "{wrong:?}");
    }
}

#[test]
fn an_import_type_passes_its_arguments_to_the_declaration_it_names() {
    // A hidden class that passes its parameter to a declaration with a
    // variadic element beside fixed ones of it: refused at an array as the
    // class exported under a name is (row `tuple-rest`), lowered at a tuple
    // of fixed elements.
    let args = "export class Args<A extends readonly unknown[]> { f: ((...a: [string, ...A]) => number) | null = null; }\n";
    let holder = "import { Args } from \"./i\";\nexport class H<T extends readonly unknown[]> { args: Args<T> | null = null; }\n";
    let refusals = |export: &str, import: &str, argument: &str| {
        messages_over(
            &[
                ("lib", &format!("{export}export {{ Args }} from \"./i\";\n")),
                ("i", args),
                ("n", holder),
            ],
            &format!(
                "import {{ {import} }} from \"@acme/p\";\nconst h: H<{argument}> = new H<{argument}>();\nconsole.log(h.args === null);\n"
            ),
        )
    };
    for (export, import) in [
        ("export { H as \"a#b\" } from \"./n\";\n", "\"a#b\" as H"),
        ("export { H } from \"./n\";\n", "H"),
    ] {
        assert_eq!(refusals(export, import, "[number]"), [""; 0], "{export}");
        let refused = refusals(export, import, "number[]");
        assert!(
            !refused.is_empty()
                && refused
                    .iter()
                    .all(|message| message.starts_with("this compiler cannot lower ")),
            "{export}: {refused:?}"
        );
    }
}

#[test]
fn an_import_type_that_names_no_declaration_is_typescripts_error_alone() {
    // Of no qualifier, it names a module; of an unknown name or module,
    // nothing: TypeScript reports each, whatever the arguments.
    let args = "export class Args<A extends readonly unknown[]> { f: ((...a: [string, ...A]) => number) | null = null; }\n";
    let of = |import: &str| {
        format!(
            "class H<T extends readonly unknown[]> {{ a: {import} | null = null; }}\nconst h: H<number[]> = new H<number[]>();\nconsole.log(h.a === null);\n"
        )
    };
    for (import, error) in [
        (
            "import(\"@acme/p\")<T>",
            "Module '@acme/p' does not refer to a type",
        ),
        (
            "import(\"@acme/none\")<T>",
            "Cannot find module '@acme/none'",
        ),
        (
            "import(\"@acme/p\").None<T>",
            "has no exported member 'None'",
        ),
        (
            "import(\"@acme/none\").Args<T>",
            "Cannot find module '@acme/none'",
        ),
    ] {
        let found = messages_over(&[("lib", args)], &of(import));
        assert_eq!(found.len(), 1, "{import}: {found:?}");
        assert!(found[0].contains(error), "{import}: {found:?}");
    }
    // In a package's own module.
    let found = messages(check_package(
        "@acme/p",
        &[
            (
                "lib",
                "export class H<T> { a: import(\"./i\")<T> | null = null; }\nexport const h: H<string> = new H<string>();\n",
            ),
            ("i", args),
        ],
        &[],
        None,
    ));
    assert!(
        found
            .iter()
            .any(|message| message.contains("does not refer to a type")),
        "{found:?}"
    );
    // A `typeof` of type arguments passes them to no declaration read:
    // undecided, so the class's instance at an array is refused, where a
    // reference that names the declaration (of no variadic element) is not.
    let item = "export class Item<T> { id: T; constructor(v: T) { this.id = v; } }\n";
    let instance_refused = |import: &str| {
        messages_over(&[("lib", item)], &of(import))
            .iter()
            .any(|message| {
                message.starts_with("this compiler cannot lower ")
                    && message.contains("`H<number[]>`")
            })
    };
    assert!(instance_refused("typeof import(\"@acme/p\").Item<T>"));
    assert_eq!(
        messages_over(&[("lib", item)], &of("import(\"@acme/p\").Item<T>")),
        [""; 0]
    );
}

#[test]
fn a_name_the_scope_encodes_is_taken_by_another_of_it() {
    // `infer` is a name TypeScript lets a class, an enum or a value have
    // and the scope's text does not: what declares it is written by an
    // encoded one, whatever declares it.
    let class = "export class infer { x: number = 1; private y: number = 2; g(): number { return this.y; } }\n";
    let modules = [
        (
            "lib",
            "export { infer as D } from \"./m\";\nexport class infer { z: string = \"a\"; }\n",
        ),
        ("m", class),
    ];
    assert_eq!(
        messages_over(
            &modules,
            "import { D, infer } from \"@acme/p\";\nconst z: string = new infer().z;\nconsole.log(z, new D().x);\n",
        ),
        [""; 0]
    );
    let wrong = messages_over(
        &modules,
        "import { infer } from \"@acme/p\";\nconst n: number = new infer().x;\nconsole.log(n);\n",
    );
    assert_eq!(wrong.len(), 1, "{wrong:?}");
    assert!(
        wrong[0].contains("Property 'x' does not exist"),
        "{wrong:?}"
    );
    // Beside a value of it.
    assert_eq!(
        messages_over(
            &[
                (
                    "lib",
                    "export { infer as D } from \"./m\";\nexport const infer: number = 1;\n",
                ),
                ("m", class),
            ],
            "import { D, infer } from \"@acme/p\";\nconst d: D = new D();\nconst n: number = d.x + infer;\nconsole.log(n);\n",
        ),
        [""; 0]
    );
    assert_eq!(
        messages_over(
            &[
                (
                    "lib",
                    "export { readonly as D } from \"./m\";\nexport function readonly(): number { return 1; }\n",
                ),
                ("m", "export enum readonly { A = 1 }\n"),
            ],
            "import { D, readonly } from \"@acme/p\";\nconst d: D = D.A;\nconsole.log(d, readonly());\n",
        ),
        [""; 0]
    );
    // A type parameter of it, around a reference to the class.
    assert_eq!(
        messages_over(
            &[
                (
                    "lib",
                    "import { unique as Other } from \"./m\";\nexport { unique as D } from \"./m\";\nexport class G<unique> { d: Other = new Other(); }\n",
                ),
                ("m", "export class unique { x: number = 1; }\n"),
            ],
            "import { D, G } from \"@acme/p\";\nconst d: D = new G<string>().d;\nconsole.log(d.x);\n",
        ),
        [""; 0]
    );
    // One class under both: the one declaration.
    assert_eq!(
        messages_over(
            &[
                ("lib", "export { infer as D, infer } from \"./m\";\n"),
                ("m", class)
            ],
            "import { D, infer } from \"@acme/p\";\nconst d: D = new infer();\nconsole.log(d.x);\n",
        ),
        [""; 0]
    );
}

/// The declaration of the package `@acme/p` of `modules`, which must lower.
fn declared_modules(modules: &[(&str, &str)]) -> PackageDeclaration {
    lowered(modules).declaration
}

#[test]
fn a_message_names_a_class_and_an_enum_by_their_own_names() {
    // TypeScript's text: the class's own name, not a key it is exported
    // under, whether the package exports it by its own name too or not.
    let package = declared(
        "@acme/p",
        "export class Widget { private p: number = 1; }\nexport { Widget as AWidget };\nenum Tone { Low = 1 }\nexport { Tone as ATone, Tone as Shade };\n",
        &[],
    );
    let script = check_script(
        "import { Widget, Shade } from \"@acme/p\";\nconst w: Widget = 1;\nconst t: Shade = \"x\";\nnew Widget().nope();\nconsole.log(w, t);\n",
        &[&package],
    )
    .unwrap();
    let messages: Vec<&str> = script
        .diagnostics
        .iter()
        .map(|error| error.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "Type 'number' is not assignable to type 'Widget'.",
            "Type '\"x\"' is not assignable to type 'Tone'.",
            "Property 'nope' does not exist on type 'Widget'.",
        ]
    );
    // The enum's own name is no export, so no hint imports it; a key is.
    let script = check_script("console.log(Tone.Low, Shade.Low);\n", &[&package]).unwrap();
    let helps: Vec<String> = script
        .diagnostics
        .iter()
        .map(|error| error.help.join("\n"))
        .collect();
    assert_eq!(helps.len(), 2, "{helps:?}");
    assert!(!helps[0].contains("import { Tone }"), "{helps:?}");
    assert!(helps[1].contains("import { Shade }"), "{helps:?}");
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

/// The names of a declaration's `values`, each with its mangled name.
fn values_of(declaration: &PackageDeclaration) -> Vec<(&str, &str)> {
    declaration
        .values
        .iter()
        .map(|(name, symbol)| (name.as_str(), symbol.mangled_name.as_str()))
        .collect()
}

/// The names of a declaration's `types`, each with its mangled name and
/// whether it is exported as a type alone.
fn types_of(declaration: &PackageDeclaration) -> Vec<(&str, &str, bool)> {
    declaration
        .types
        .iter()
        .map(|(name, symbol)| {
            (
                name.as_str(),
                symbol.mangled_name.as_str(),
                symbol.type_only,
            )
        })
        .collect()
}

#[test]
fn a_packages_re_export_of_another_packages_values_holds_them_as_it_declares_them() {
    // CD-041: by name, renamed, through an import and by any text; under
    // the other package's names, at this package's exports.
    let source = "import { label, Box as B } from \"@acme/base\";\nexport { double as twice, counter } from \"@acme/base\";\nexport { label, B as Crate };\nexport { double as \"a#b\", Box } from \"@acme/base\";\nexport const own: number = 1;\n";
    let checked = over_base(&[("lib", source)]).unwrap();
    assert_eq!(checked.diagnostics, []);
    let declaration = &checked.declaration;
    assert_eq!(
        values_of(declaration),
        [
            ("a#b", "@acme/base#double"),
            ("counter", "@acme/base#counter"),
            ("label", "@acme/base#label"),
            ("own", "@acme/p#own"),
            ("twice", "@acme/base#double"),
        ]
    );
    assert_eq!(
        types_of(declaration),
        [
            ("Box", "@acme/base#Box", false),
            ("Crate", "@acme/base#Box", false),
        ]
    );
    let base = base();
    assert_eq!(declaration.values["twice"].kind, base.values["double"].kind);
    assert_eq!(declaration.types["Crate"].kind, base.types["Box"].kind);
    let text = |span: submilli_front_end::Span| &source[span.start as usize..span.end as usize];
    assert_eq!(text(declaration.values["twice"].declaration_span), "double");
    assert_eq!(text(declaration.types["Crate"].declaration_span), "B");
    // The tree exports its own alone, and declares no copy of the class.
    let exports: Vec<&str> = checked
        .typed_ast
        .exports
        .iter()
        .map(|entry| entry.public_name.as_str())
        .collect();
    assert_eq!(exports, ["@acme/p#own"]);
    assert!(declaration.runtime_types.is_empty());
    assert!(checked.typed_ast.imported_packages.contains("@acme/base"));
}

#[test]
fn a_star_re_exports_another_packages_names_and_a_type_star_its_types_alone() {
    let star = |source: &str| {
        let checked = over_base(&[("lib", source)]).unwrap();
        assert_eq!(checked.diagnostics, [], "{source}");
        checked.declaration
    };
    let all = star("export * from \"@acme/base\";\n");
    assert_eq!(
        values_of(&all),
        [
            ("counter", "@acme/base#counter"),
            ("double", "@acme/base#double"),
            ("label", "@acme/base#label"),
        ]
    );
    let types = |type_only| {
        [
            ("Box", "@acme/base#Box", type_only),
            ("Color", "@acme/base#Color", type_only),
            ("Pair", "@acme/base#Pair", false),
            ("Point", "@acme/base#Point", false),
        ]
    };
    assert_eq!(types_of(&all), types(false));
    // Each name of a `type` star is a type alone (I-1314).
    let only = star("export type * from \"@acme/base\";\n");
    assert_eq!(values_of(&only), values_of(&all));
    assert!(only.values.values().all(|value| value.type_only));
    assert_eq!(types_of(&only), types(true));
    // Of both stars, the names have their values, in either order.
    for source in [
        "export type * from \"@acme/base\";\nexport * from \"@acme/base\";\n",
        "export * from \"@acme/base\";\nexport type * from \"@acme/base\";\n",
    ] {
        let both = star(source);
        assert_eq!(values_of(&both), values_of(&all), "{source}");
        assert!(
            both.values.values().all(|value| !value.type_only),
            "{source}"
        );
        assert_eq!(types_of(&both), types(false), "{source}");
    }
}

#[test]
fn a_star_of_a_module_that_exports_a_class_as_a_type_alone_does_too() {
    // By name and by a `type` star, of the package's own class and of
    // another package's: the star at the base gave the class's value.
    for (more, class) in [
        ("export type { Mine as T } from \"./m\";\n", "@acme/p"),
        ("export type * from \"./m\";\n", "@acme/p"),
        (
            "export type { Box as T } from \"@acme/base\";\n",
            "@acme/base",
        ),
        ("export type * from \"@acme/base\";\n", "@acme/base"),
    ] {
        let checked = over_base(&[
            ("lib", "export * from \"./more\";\n"),
            ("more", more),
            ("m", "export class Mine { v: number = 1; }\n"),
        ])
        .unwrap();
        assert_eq!(checked.diagnostics, [], "{more}");
        let classes: Vec<&submilli_front_end::TypeSymbol> = checked
            .declaration
            .types
            .values()
            .filter(|symbol| matches!(symbol.kind, submilli_front_end::TypeKind::Class { .. }))
            .collect();
        assert_eq!(classes.len(), 1, "{more}");
        assert!(classes[0].type_only, "{more}");
        assert!(classes[0].mangled_name.as_str().contains(class), "{more}");
    }
}

#[test]
fn another_packages_namespace_import_is_a_planned_refusal() {
    // As a module's (EXT-001).
    assert_eq!(
        messages(over_base(&[(
            "lib",
            "import * as ns from \"@acme/base\";\nexport { ns };\n"
        )])),
        [not_lowered(
            "the export of `ns`, a module's namespace import, from a package"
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

#[test]
fn a_host_packages_function_re_exported_is_its_own() {
    let checked = lowered(&[(
        "lib",
        "import { readText, writeText } from \"submilli:fs\";\nexport { readText };\nexport { writeText as write };\n",
    )]);
    assert_eq!(
        values_of(&checked.declaration),
        [
            ("readText", "submilli:fs#readText"),
            ("write", "submilli:fs#writeText"),
        ]
    );
}

#[test]
fn a_re_export_lowers_in_a_package_with_errors_too() {
    let checked = over_base(&[(
        "lib",
        "export { Box, double } from \"@acme/base\";\nexport const wrong: number = \"s\";\n",
    )])
    .unwrap();
    let found: Vec<&str> = checked
        .diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(found, ["Type 'string' is not assignable to type 'number'."]);
    assert_eq!(
        checked.declaration.values["double"].mangled_name.as_str(),
        "@acme/base#double"
    );
    assert_eq!(
        types_of(&checked.declaration),
        [("Box", "@acme/base#Box", false)]
    );
}

#[test]
fn a_test_reads_what_a_module_re_exports_from_another_package() {
    let base = base();
    let modules = [
        ("lib", "export function start(): number { return 1; }\n"),
        ("more", "export { double, Box } from \"@acme/base\";\n"),
    ];
    let checked = check_package_for(
        "@acme/p",
        &modules,
        &[&base],
        None,
        PackageSurface::WithTestModules,
    )
    .unwrap();
    assert_eq!(checked.diagnostics, []);
    let surface = &checked.typed_ast.internal_modules[&ModulePath::from("more")];
    assert_eq!(
        surface.values["double"].mangled_name.as_str(),
        "@acme/base#double"
    );
    assert_eq!(surface.types["Box"].mangled_name.as_str(), "@acme/base#Box");
}

#[test]
fn a_host_packages_class_re_exported_is_the_hosts_declaration_of_it() {
    // Its optional parameters stay as the host declares them: a copy that
    // differs is another declaration of the name, which no scope takes.
    for source in [
        "export { Repository } from \"submilli:git\";\n",
        "export type { Repository } from \"submilli:git\";\n",
        "export * from \"submilli:git\";\n",
    ] {
        let mid = declared("@acme/mid", source, &[]);
        assert_eq!(
            messages_with_transitive(
                "import { Repository } from \"submilli:git\";\nimport type { Repository as R } from \"@acme/mid\";\nfunction same(r: Repository): R { return r; }\nconsole.log(same);\n",
                &[&mid],
                &[],
            ),
            [""; 0],
            "{source}"
        );
    }
}

#[test]
fn a_name_that_is_a_type_and_a_value_is_re_exported_as_both() {
    // A type and a value of one name, by an identifier, a reserved word and
    // another text: a package's module holds the last two as an alias of
    // the type beside the value.
    let base = declared(
        "@acme/m",
        "export interface M { y: number }\nexport const M: M = { y: 3 };\nexport { M as \"m-m\", M as class };\nexport interface T { y: number }\n",
        &[],
    );
    let next = declared(
        "@acme/n",
        "export { \"m-m\" as x, class as y } from \"@acme/m\";\nexport * from \"@acme/m\";\n",
        &[&base],
    );
    for name in ["M", "class", "m-m", "x", "y"] {
        assert!(next.values.contains_key(name), "{name}");
        assert_eq!(
            next.types[name].mangled_name.as_str(),
            "@acme/m#M",
            "{name}"
        );
    }
    // Beside a name of the type alone, under a text.
    let texts = declared(
        "@acme/q",
        "export { \"m-m\" as M } from \"@acme/m\";\nexport type { \"m-m\" as \"a-a\" } from \"@acme/m\";\n",
        &[&base],
    );
    let use_of = |value: &str| {
        messages_with_transitive(
            &format!(
                "import type {{ \"a-a\" as Z }} from \"@acme/q\";\nconst z: Z = {{ y: {value} }};\nconsole.log(z.y);\n"
            ),
            &[&base, &texts],
            &[],
        )
    };
    assert_eq!(use_of("1"), [""; 0]);
    assert_eq!(
        use_of("\"s\""),
        ["Type 'string' is not assignable to type 'number'."]
    );
    // An import of a type beside the package's own value of the name: the
    // type's package keeps its own name of it.
    let merged = declared(
        "@acme/o",
        "import type { T } from \"@acme/m\";\nconst T: T = { y: 5 };\nexport { T };\n",
        &[&base],
    );
    assert_eq!(merged.types["T"].mangled_name.as_str(), "@acme/m#T");
    assert_eq!(merged.values["T"].mangled_name.as_str(), "@acme/o#T");
    assert_eq!(
        messages_with_transitive(
            "import { T } from \"@acme/o\";\nimport { x } from \"@acme/n\";\nconst t: T = T;\nconst n: x = x;\nconsole.log(t.y, n.y);\n",
            &[&base, &next, &merged],
            &[],
        ),
        [""; 0]
    );
}

#[test]
fn a_value_beside_an_imported_type_is_no_other_packages() {
    let base = declared("@acme/m", "export interface T { x: number }\n", &[]);
    let merged = declared(
        "@acme/a",
        "import type { T } from \"@acme/m\";\nconst T: T = { x: 5 };\nexport { T };\n",
        &[&base],
    );
    // Two names, so two stars of them are ambiguous, in either order.
    for [first, second] in [["@acme/m", "@acme/a"], ["@acme/a", "@acme/m"]] {
        let source = format!("export * from \"{first}\";\nexport * from \"{second}\";\n");
        assert_eq!(
            messages(check_package(
                "@acme/t",
                &[("lib", &source)],
                &[&base, &merged],
                None
            )),
            [format!(
                "Module \"{first}\" has already exported a member named 'T'. Consider explicitly re-exporting to resolve the ambiguity."
            )]
        );
    }
    // The type's package exports no value of the name.
    assert_eq!(
        messages_with_transitive(
            "import { T } from \"@acme/m\";\nconsole.log(T);\n",
            &[&base, &merged],
            &[],
        ),
        ["'T' only refers to a type, but is being used as a value here."]
    );
}

#[test]
fn a_test_reads_no_value_of_a_name_its_module_exports_as_a_type() {
    // The package's root exports the value; the module the type alone.
    let modules = [
        ("lib", "export * from \"./m\";\n"),
        (
            "m",
            "export interface M { y: number }\nexport const M: M = { y: 3 };\n",
        ),
        ("more", "export type { M } from \"./m\";\n"),
        ("text", "export { M as \"m-m\" } from \"./m\";\n"),
    ];
    let test = |source: &str| {
        check_test_of(&modules, PackageSurface::WithTestModules, source)
            .unwrap()
            .diagnostics
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        test(
            "import { M } from \"../src/more\";\nconst z: M = { y: 1 };\nconsole.log(z.y, M.y);\n"
        ),
        ["'M' cannot be used as a value because it was exported using 'export type'."]
    );
    assert_eq!(
        test(
            "import { M } from \"../src/m\";\nimport { \"m-m\" as N } from \"../src/text\";\nconst z: M = { y: 1 };\nconst n: N = N;\nconsole.log(z.y, M.y, n.y);\n"
        ),
        [""; 0]
    );
}

#[test]
fn stars_that_give_one_type_under_a_text_are_no_ambiguity() {
    for declares in [
        "interface A { x: number }",
        "type A = { x: number };",
        "interface A { x: number }\nconst A: A = { x: 1 };",
    ] {
        for exports in [
            "A, A as \"a-a\"",
            "A as \"a-a\"",
            "A as \"a-a\", A as \"b-b\"",
        ] {
            let base = declared(
                "@acme/m",
                &format!("{declares}\nexport {{ {exports} }};\n"),
                &[],
            );
            // Before the types' package in the order of names, and after it.
            for name in ["@acme/a", "@acme/z"] {
                let mid = declared(name, "export * from \"@acme/m\";\n", &[&base]);
                let source = format!("export * from \"@acme/m\";\nexport * from \"{name}\";\n");
                assert_eq!(
                    messages(check_package(
                        "@acme/t",
                        &[("lib", &source)],
                        &[&base, &mid],
                        None
                    )),
                    [""; 0],
                    "{declares} {exports} {name}"
                );
            }
        }
    }
}

/// The scope of the consumers' tests: `@acme/lib`, and packages that
/// re-export its names, before it in the order of names and after it.
fn re_exporters() -> [PackageDeclaration; 4] {
    let lib = declared(
        "@acme/lib",
        "export class C { private n: number = 1; static s: number = 2; get(): number { return this.n; } }\nexport class Other { private n: number = 1; static s: number = 2; get(): number { return this.n; } }\nexport interface Both { x: number }\nexport const Both: Both = { x: 1 };\nexport interface I { x: number }\nexport type A = I | null;\nexport function f(n: number): number { return n; }\nexport let v: number = 1;\n",
        &[],
    );
    let first = declared(
        "@acme/a",
        "export * from \"@acme/lib\";\nexport { C as D, f as g, Both as Pair, v as \"a-b\" } from \"@acme/lib\";\n",
        &[&lib],
    );
    let last = declared(
        "@acme/z",
        "export { C, f, v, Both } from \"@acme/lib\";\nexport type { I, A } from \"@acme/lib\";\nexport { D, g, Pair } from \"@acme/a\";\n",
        &[&lib, &first],
    );
    let only = declared(
        "@acme/t",
        "export type { C, Both } from \"@acme/lib\";\n",
        &[&lib],
    );
    [lib, first, last, only]
}

#[test]
fn a_name_re_exported_is_one_binding_to_a_consumer() {
    let [lib, first, last, only] = re_exporters();
    // A class of a private member is one class, whichever package a name
    // of it is imported from; the classes' package is a dependency, is one
    // a program may not import, or is no part of the compile.
    let script = "import { C, D, f, g, v, Both, Pair, \"a-b\" as w } from \"@acme/a\";\nimport { C as Z, D as Y, f as h, Both as B } from \"@acme/z\";\nimport type { C as T, Both as O } from \"@acme/t\";\nconst c: C = new Y();\nconst d: T = new Z();\nconst o: O = Pair;\nconst both: Both = B;\nconsole.log(c.get(), d.get(), D.s, f === h, g(v), w, o.x, both.x);\n";
    for (packages, transitive) in [
        (vec![&lib, &first, &last, &only], vec![]),
        (vec![&first, &last, &only], vec![&lib]),
        (vec![&first, &last, &only], vec![]),
    ] {
        assert_eq!(
            messages_with_transitive(script, &packages, &transitive),
            [""; 0]
        );
        // Another class of the same members is another class.
        if transitive.is_empty() && packages.len() == 4 {
            assert_eq!(
                messages_with_transitive(
                    "import { C } from \"@acme/z\";\nimport { Other } from \"@acme/lib\";\nconst c: C = new Other();\nconsole.log(c);\n",
                    &packages,
                    &[],
                ),
                ["Type 'Other' is not assignable to type 'C'."]
            );
        }
    }
    // A `type` export gives no value.
    for name in ["C", "Both"] {
        let found = messages_with_transitive(
            &format!("import {{ {name} }} from \"@acme/t\";\nconsole.log({name});\n"),
            &[&only],
            &[&lib],
        );
        assert_eq!(found.len(), 1, "{name}: {found:?}");
    }
}

#[test]
fn stars_that_give_one_binding_by_several_packages_are_no_ambiguity() {
    let [lib, first, last, only] = re_exporters();
    let stars =
        "export * from \"@acme/lib\";\nexport * from \"@acme/a\";\nexport * from \"@acme/z\";\n";
    let diamond = |source: &str, packages: &[&PackageDeclaration]| {
        messages(check_package("@acme/d", &[("lib", source)], packages, None))
    };
    assert_eq!(diamond(stars, &[&lib, &first, &last]), [""; 0]);
    // With no declaration of the names' own package too.
    assert_eq!(
        diamond(
            "export * from \"@acme/a\";\nexport * from \"@acme/z\";\nexport * from \"@acme/t\";\n",
            &[&first, &last, &only]
        ),
        [""; 0]
    );
    // Two declarations of one name are ambiguous, as in TypeScript.
    let other = declared(
        "@acme/o",
        "export function f(n: number): number { return n; }\n",
        &[],
    );
    assert_eq!(
        diamond(
            "export * from \"@acme/lib\";\nexport * from \"@acme/o\";\n",
            &[&lib, &other]
        ),
        [
            "Module \"@acme/lib\" has already exported a member named 'f'. Consider explicitly re-exporting to resolve the ambiguity."
        ]
    );
}

/// The names of a declaration's `values`, each with its mangled name and
/// whether it is exported as a type alone.
fn values_and_types_alone(declaration: &PackageDeclaration) -> Vec<(&str, &str, bool)> {
    declaration
        .values
        .iter()
        .map(|(name, symbol)| {
            (
                name.as_str(),
                symbol.mangled_name.as_str(),
                symbol.type_only,
            )
        })
        .collect()
}

/// TypeScript's error of a value use of `name`, exported as a type alone.
fn type_alone(name: &str) -> String {
    format!("'{name}' cannot be used as a value because it was exported using 'export type'.")
}

#[test]
fn a_value_exported_as_a_type_alone_is_in_the_declaration_marked_so() {
    // I-1314, CD-103: of the package's own and of another package's, by
    // each form of a type-only export.
    let base = declared(
        "@acme/m",
        "export function f(n: number): string { return `${n}`; }\nexport let v: number = 1;\nexport const c: string = \"c\";\n",
        &[],
    );
    for (own, foreign) in [
        (
            "export type { f, v, c } from \"./m\";\n",
            "export type { f, v, c } from \"@acme/m\";\n",
        ),
        (
            "export { type f, type v, type c } from \"./m\";\n",
            "export { type f, type v, type c } from \"@acme/m\";\n",
        ),
        (
            "import { f, v, c } from \"./m\";\nexport type { f, v, c };\n",
            "import { f, v, c } from \"@acme/m\";\nexport type { f, v, c };\n",
        ),
        (
            "import type { f, v, c } from \"./m\";\nexport { f, v, c };\n",
            "import type { f, v, c } from \"@acme/m\";\nexport { f, v, c };\n",
        ),
        (
            "export type * from \"./m\";\n",
            "export type * from \"@acme/m\";\n",
        ),
        (
            "export * from \"./more\";\n",
            "export type { f, v, c } from \"@acme/m\";\n",
        ),
    ] {
        let modules = [
            ("lib", own),
            ("more", "export type * from \"./m\";\n"),
            (
                "m",
                "export function f(n: number): string { return `${n}`; }\nexport let v: number = 1;\nexport const c: string = \"c\";\n",
            ),
        ];
        let checked = check_package("@acme/o", &modules, &[], None).unwrap();
        assert_eq!(checked.diagnostics, [], "{own}");
        assert_eq!(
            values_and_types_alone(&checked.declaration),
            [
                ("c", "mod:@acme/o#m#c", true),
                ("f", "mod:@acme/o#m#f", true),
                ("v", "mod:@acme/o#m#v", true),
            ],
            "{own}"
        );
        // Its Wasm exports none of them.
        assert!(checked.typed_ast.exports.is_empty(), "{own}");
        let other = declared("@acme/x", foreign, &[&base]);
        assert_eq!(
            values_and_types_alone(&other),
            [
                ("c", "@acme/m#c", true),
                ("f", "@acme/m#f", true),
                ("v", "@acme/m#v", true),
            ],
            "{foreign}"
        );
        // A consumer reads the types, which are the values' own.
        for (package, declaration) in [("@acme/o", &checked.declaration), ("@acme/x", &other)] {
            let script = |source: &str| {
                messages_with_transitive(&source.replace("PKG", package), &[declaration], &[&base])
            };
            for import in ["import type { f, v, c as d }", "import { f, v, c as d }"] {
                assert_eq!(
                    script(&format!(
                        "{import} from \"PKG\";\nconst g: typeof f = (n) => `${{n + 1}}`;\nconst w: typeof v = 2;\nconst e: typeof d = \"d\";\nconsole.log(g(w), e);\n"
                    )),
                    [""; 0],
                    "{own} {foreign}"
                );
            }
            assert_eq!(
                script(
                    "import type { f } from \"PKG\";\nconst g: typeof f = () => 1;\nconsole.log(g);\n"
                ),
                ["Type 'number' is not assignable to type 'string'."],
            );
            assert_eq!(
                script(
                    "import { f, v } from \"PKG\";\nconsole.log(f(1));\nconst w: number = v;\nconsole.log(w);\n"
                ),
                [type_alone("f"), type_alone("v")],
            );
        }
    }
}

#[test]
fn a_value_exported_as_a_value_too_is_one_binding_whatever_a_type_export_says() {
    // Two names, of which one gives the value.
    let package = lowered(&[(
        "lib",
        "function f(): number { return 1; }\nexport type { f as t };\nexport { f as g };\nexport type { f as \"a-b\" };\n",
    )]);
    assert_eq!(
        values_and_types_alone(&package.declaration),
        [
            ("a-b", "@acme/p#g", true),
            ("g", "@acme/p#g", false),
            ("t", "@acme/p#g", true),
        ]
    );
    let declaration = &package.declaration;
    let script = |source: &str| messages_with_transitive(source, &[declaration], &[]);
    assert_eq!(
        script(
            "import { g, type t, type \"a-b\" as u } from \"@acme/p\";\nconst a: typeof t = g;\nconst b: typeof u = a;\nconsole.log(a(), b === g);\n"
        ),
        [""; 0]
    );
    assert_eq!(
        script(
            "import { t, \"a-b\" as u } from \"@acme/p\";\nconsole.log(t());\nconsole.log(u());\n"
        ),
        [type_alone("t"), type_alone("u")]
    );
}

#[test]
fn a_star_beside_one_of_a_value_exported_as_a_type_alone_gives_the_value() {
    // I-1314's stars. Of two functions they are ambiguous. Of the one,
    // TypeScript takes the first star's name, a type alone where that is an
    // `export type { f }` (TS1362 at the first call here), and the value
    // where it is an `export type *`; a declaration has one form for both
    // (CD-351, owner INT-464), read as the second.
    let base = declared(
        "@acme/b",
        "export function f(): number { return 1; }\n",
        &[],
    );
    let other = declared(
        "@acme/o",
        "export function f(): number { return 2; }\n",
        &[],
    );
    let first = declared(
        "@acme/m1",
        "export type { f } from \"@acme/b\";\n",
        &[&base],
    );
    let packages = [&base, &other, &first];
    let stars = |order: [&str; 2]| {
        let source = order
            .map(|name| format!("export * from \"{name}\";\n"))
            .concat();
        check_package("@acme/m2", &[("lib", &source)], &packages, None).unwrap()
    };
    let script = "import { f } from \"@acme/m2\";\nconsole.log(f());\n";
    for order in [["@acme/m1", "@acme/b"], ["@acme/b", "@acme/m1"]] {
        let checked = stars(order);
        assert_eq!(checked.diagnostics, [], "{order:?}");
        assert_eq!(
            messages_with_transitive(script, &[&checked.declaration], &packages),
            [""; 0],
            "{order:?}"
        );
    }
    let ambiguous = stars(["@acme/m1", "@acme/o"]);
    assert_eq!(
        messages(Ok(ambiguous)),
        [
            "Module \"@acme/m1\" has already exported a member named 'f'. Consider explicitly re-exporting to resolve the ambiguity."
        ]
    );
}

#[test]
fn a_type_and_a_value_of_one_name_are_exported_as_a_type_alone_together() {
    let base = declared(
        "@acme/m",
        "export interface M { y: number }\nexport const M: M = { y: 3 };\nexport interface T { y: number }\n",
        &[],
    );
    let own = declared(
        "@acme/o",
        "interface M { y: number }\nconst M: M = { y: 3 };\nexport type { M, M as N, M as \"m-m\" };\n",
        &[],
    );
    let other = declared(
        "@acme/x",
        "export type { M, M as N, M as \"m-m\" } from \"@acme/m\";\n",
        &[&base],
    );
    // The type of another package beside the package's own value.
    let merged = declared(
        "@acme/y",
        "import type { T } from \"@acme/m\";\nconst M: T = { y: 5 };\ntype M = T;\nexport type { M, M as N, M as \"m-m\" };\n",
        &[&base],
    );
    for (package, declaration) in [("@acme/o", &own), ("@acme/x", &other), ("@acme/y", &merged)] {
        for name in ["M", "N", "\"m-m\" as O"] {
            let local = name.rsplit(' ').next().unwrap();
            let import = format!("import {{ {name} }} from \"{package}\";\n");
            let script = |source: &str| {
                messages_with_transitive(&format!("{import}{source}"), &[declaration], &[&base])
            };
            assert_eq!(
                script(&format!(
                    "const m: {local} = {{ y: 1 }};\nconst n: typeof {local} = m;\nconsole.log(n.y);\n"
                )),
                [""; 0],
                "{package} {name}"
            );
            assert_eq!(
                script(&format!("console.log({local}.y);\n")),
                [type_alone(local)],
                "{package} {name}"
            );
        }
        // Another package's re-export of each keeps it a type alone.
        let next = declared(
            "@acme/z",
            &format!("export {{ M, N, \"m-m\" as O }} from \"{package}\";\n"),
            &[&base, declaration],
        );
        for name in ["M", "N", "O"] {
            assert!(next.values[name].type_only, "{package} {name}");
            assert!(next.types.contains_key(name), "{package} {name}");
        }
    }
}

#[test]
fn an_alias_of_a_value_beside_a_type_is_exported_as_both() {
    let base = declared("@acme/m", "export const v: number = 1;\n", &[]);
    for (modules, dependencies) in [
        (
            vec![(
                "lib",
                "import { v as V } from \"@acme/m\";\ninterface V { y: number }\nexport { V };\n",
            )],
            vec![&base],
        ),
        (
            vec![
                (
                    "lib",
                    "import { v as V } from \"./m\";\ninterface V { y: number }\nexport { V };\n",
                ),
                ("m", "export const v: number = 1;\n"),
            ],
            vec![],
        ),
    ] {
        let checked = check_package("@acme/p", &modules, &dependencies, None).unwrap();
        assert_eq!(checked.diagnostics, [], "{modules:?}");
        assert!(checked.declaration.types.contains_key("V"), "{modules:?}");
        assert!(!checked.declaration.values["V"].type_only, "{modules:?}");
        assert_eq!(
            messages_with_transitive(
                "import { V } from \"@acme/p\";\nconst n: number = V;\nconst v: V = { y: n };\nconsole.log(v.y);\n",
                &[&checked.declaration],
                &dependencies,
            ),
            [""; 0],
            "{modules:?}"
        );
    }
}

#[test]
fn a_type_only_alias_of_a_value_beside_a_type_is_exported_as_a_type_alone() {
    const FUNCTION: &str = "export function v(): number { return 1; }\n";
    // The alias and the interface are one symbol: its value half is asked for
    // the `type` import or export on the way to it, wherever that is.
    let base = declared(
        "@acme/b",
        "export function v(): number { return 1; }\nfunction w(): number { return 2; }\nexport type { w };\nexport function finalizer(key: string, value: number): void {}\n",
        &[],
    );
    let forms: [(&str, Vec<(&str, &str)>); 6] = [
        (
            "V",
            vec![(
                "lib",
                "import type { v as V } from \"@acme/b\";\ninterface V { s: string }\nexport { V };\n",
            )],
        ),
        (
            "V",
            vec![(
                "lib",
                "import { type v as V } from \"@acme/b\";\ninterface V { s: string }\nexport { V };\n",
            )],
        ),
        (
            "V",
            vec![(
                "lib",
                "import { w as V } from \"@acme/b\";\ninterface V { s: string }\nexport { V };\n",
            )],
        ),
        (
            "V",
            vec![
                (
                    "lib",
                    "import { v as V } from \"./m\";\ninterface V { s: string }\nexport { V };\n",
                ),
                ("m", "export type { v } from \"./n\";\n"),
                ("n", FUNCTION),
            ],
        ),
        (
            "V",
            vec![
                ("lib", "export * from \"./k\";\n"),
                (
                    "k",
                    "import type { v as V } from \"./n\";\ninterface V { s: string }\nexport { V };\n",
                ),
                ("n", FUNCTION),
            ],
        ),
        (
            "finalizer",
            vec![(
                "lib",
                "import type { finalizer } from \"@acme/b\";\ninterface finalizer { s: string }\nexport { finalizer };\n",
            )],
        ),
    ];
    for (name, modules) in forms {
        let checked = check_package("@acme/p", &modules, &[&base], None).unwrap();
        assert_eq!(checked.diagnostics, [], "{modules:?}");
        assert!(checked.declaration.types.contains_key(name), "{modules:?}");
        assert!(checked.declaration.values[name].type_only, "{modules:?}");
        assert!(
            entries_of(&checked)
                .iter()
                .all(|(public, _)| !public.starts_with("@acme/p#")),
            "{modules:?}"
        );
        assert!(checked.typed_ast.finalizer_argument.is_none());
        let script =
            |text: String| messages_with_transitive(&text, &[&checked.declaration], &[&base]);
        assert_eq!(
            script(format!(
                "import {{ {name} }} from \"@acme/p\";\nconst typed: {name} = {{ s: \"1\" }};\nlet read: typeof {name} | undefined;\nconsole.log(typed.s, read);\n"
            )),
            [""; 0],
            "{modules:?}"
        );
        assert_eq!(
            script(format!(
                "import {{ {name} }} from \"@acme/p\";\nconsole.log(typeof {name});\n"
            )),
            [type_alone(name)],
            "{modules:?}"
        );
    }
}

#[test]
fn merged_aliases_that_name_each_other_end() {
    // Each module's name is an interface and an alias of the other's: no
    // value is at the end of them, and the walk to it ends. The pin's errors,
    // and the import cycle's.
    let modules = [
        (
            "lib",
            "import { v as V } from \"./b\";\ninterface V { s: string }\nexport { V as w };\n",
        ),
        (
            "b",
            "import { w as W } from \"./lib\";\ninterface W { t: string }\nexport { W as v };\n",
        ),
        ("c", "export * from \"./lib\";\nexport * from \"./b\";\n"),
    ];
    assert_eq!(
        messages(check_package("@acme/p", &modules, &[], None)),
        [
            "Import declaration conflicts with local declaration of 'W'.",
            "Import declaration conflicts with local declaration of 'V'.",
            "circular import: b -> lib -> b",
        ]
    );
}

#[test]
fn a_star_of_type_only_names_gives_way_to_a_star_of_their_values() {
    // TypeScript's `nonTypeOnlyNames`: `export type *` of a package and
    // `export *` of it give the value, in either order and a package away.
    let base = declared(
        "@acme/b",
        "export function a(): number { return 1; }\nexport { a as \"a-a\" };\nexport const c: string = \"c\";\n",
        &[],
    );
    let types = declared("@acme/types", "export type * from \"@acme/b\";\n", &[&base]);
    let more = declared(
        "@acme/more",
        "export * from \"@acme/types\";\n",
        &[&types, &base],
    );
    assert!(more.values["a"].type_only);
    // The module of the types is a file (its package's name is no ambient
    // module's).
    let pattern = declared("@acme/t*", "export type * from \"@acme/b\";\n", &[&base]);
    let all = [&base, &types, &more, &pattern];
    for (first, second) in [
        ("@acme/types", "@acme/b"),
        ("@acme/b", "@acme/types"),
        ("@acme/more", "@acme/b"),
        ("@acme/t*", "@acme/b"),
    ] {
        let top = declared(
            "@acme/top",
            &format!("export * from \"{first}\";\nexport * from \"{second}\";\n"),
            &all,
        );
        assert_eq!(
            values_and_types_alone(&top),
            [
                ("a", "@acme/b#a", false),
                ("a-a", "@acme/b#a", false),
                ("c", "@acme/b#c", false)
            ],
            "{first} {second}"
        );
        assert_eq!(
            messages_with_transitive(
                "import { a, c } from \"@acme/top\";\nconsole.log(a(), c);\n",
                &[&top],
                &all,
            ),
            [""; 0],
            "{first} {second}"
        );
    }
    // Alone it gives the type.
    for (package, module) in [
        ("@acme/types", "@acme/types"),
        ("@acme/more", "@acme/more"),
        ("@acme/t*", "submilli:///declarations/package.002.-acme-t-"),
    ] {
        assert_eq!(
            messages_with_transitive(
                &format!(
                    "import {{ a }} from \"{package}\";\nimport * as all from \"{package}\";\nconst f: typeof a = () => 2;\nconsole.log(f());\na();\nall.a();\n"
                ),
                &all,
                &[],
            ),
            [
                type_alone("a"),
                format!("Property 'a' does not exist on type 'typeof import(\"{module}\")'."),
            ],
            "{package}"
        );
    }
    // A package that exports the value under another name too.
    let own = declared(
        "@acme/own",
        "export function g(): number { return 1; }\nexport type { g as f };\n",
        &[],
    );
    let again = declared(
        "@acme/again",
        "export { g as f } from \"@acme/own\";\n",
        &[&own],
    );
    let top = declared(
        "@acme/top",
        "export * from \"@acme/own\";\nexport * from \"@acme/again\";\n",
        &[&own, &again],
    );
    assert!(!top.values["f"].type_only);
}

#[test]
fn no_program_names_the_module_of_a_packages_type_only_values() {
    let base = declared(
        "@acme/b",
        "export function a(): number { return 1; }\n",
        &[],
    );
    let types = declared("@acme/types", "export type * from \"@acme/b\";\n", &[&base]);
    assert_eq!(
        messages_with_transitive(
            "import { a } from \"__submilli_values:@acme/types\";\na();\n",
            &[&base, &types],
            &[],
        ),
        messages_with_transitive(
            "import { a } from \"__submilli_values:@acme/none\";\na();\n",
            &[&base, &types],
            &[],
        )
        .into_iter()
        .map(|message| message.replace("@acme/none", "@acme/types"))
        .collect::<Vec<_>>()
    );
}

#[test]
fn a_test_reads_a_modules_value_that_its_package_exports_as_a_type_alone() {
    // The root's export is the only one of the package's surface: the
    // module's is a value all the same.
    let modules = [
        (
            "lib",
            "export type { f, v } from \"./geo\";\nexport type * from \"./more\";\nexport function start(): number { return 1; }\n",
        ),
        (
            "geo",
            "export function f(): number { return 1; }\nexport const v: number = 1;\n",
        ),
        (
            "more",
            "export interface M { x: number }\nexport const M: M = { x: 1 };\n",
        ),
        ("again", "export type { f } from \"./geo\";\n"),
    ];
    assert_eq!(
        test_helps(
            &modules,
            "import { f, v } from \"../src/geo\";\nimport { M } from \"../src/more\";\nconst m: M = M;\nconsole.log(f(), v, m.x);\n"
        ),
        []
    );
    for source in [
        "import { f } from \"@acme/p\";\nf();\n",
        "import { f } from \"../src/again\";\nf();\n",
    ] {
        let messages: Vec<String> = test_helps(&modules, source)
            .into_iter()
            .map(|(message, _)| message)
            .collect();
        assert_eq!(
            messages,
            ["'f' cannot be used as a value because it was exported using 'export type'."],
            "{source}"
        );
    }
}

#[test]
fn a_value_of_two_names_is_one_binding_to_a_consumers_stars() {
    // I-1318: the first name's, by a star, across packages.
    let source = "export function f(): number { return 1; }\nexport { f as g };\nfunction h<X>(x: X): X { return x; }\nexport { h as i, h as j };\nexport let v: number = 1;\nexport { v as w };\nexport interface M { y: number }\nexport const M: M = { y: 3 };\nexport { M as N };\n";
    let checked = check_package("@acme/b", &[("lib", source)], &[], None).unwrap();
    assert_eq!(checked.diagnostics, []);
    assert_eq!(
        values_of(&checked.declaration),
        [
            ("M", "@acme/b#M"),
            ("N", "@acme/b#M"),
            ("f", "@acme/b#f"),
            ("g", "@acme/b#f"),
            ("i", "@acme/b#i"),
            ("j", "@acme/b#i"),
            ("v", "@acme/b#v"),
            ("w", "@acme/b#v"),
        ]
    );
    // Each name is still an export of the package's Wasm.
    for name in ["f", "g", "i", "j", "v", "w", "M", "N"] {
        assert!(
            checked
                .typed_ast
                .exports
                .iter()
                .any(|entry| entry.public_name.as_str() == format!("@acme/b#{name}")),
            "{name}"
        );
    }
    let base = checked.declaration;
    let mid = declared(
        "@acme/m",
        "export { g as f, f as g, j as i, w as v, N as M } from \"@acme/b\";\n",
        &[&base],
    );
    let top = declared(
        "@acme/t",
        "export * from \"@acme/b\";\nexport * from \"@acme/m\";\n",
        &[&base, &mid],
    );
    assert_eq!(
        messages_with_transitive(
            "import { f, g, i, v, M, N } from \"@acme/t\";\nconst m: M = N;\nconst n: N = M;\nconsole.log(f(), f === g, i(1), v, m.y, n.y);\n",
            &[&top],
            &[&base, &mid],
        ),
        [""; 0]
    );
}

#[test]
fn a_values_second_name_beside_a_type_gives_its_first_name_no_type() {
    // `b` is a function and an interface, `a` the function alone, though
    // both have one binding.
    let base = declared(
        "@acme/b",
        "export function a(): number { return 1; }\nexport { a as b };\nexport interface b { id: string }\n",
        &[],
    );
    let mid = declared(
        "@acme/m",
        "export { a as x, b as y } from \"@acme/b\";\n",
        &[&base],
    );
    assert_eq!(
        messages_with_transitive(
            "import { a, b } from \"@acme/b\";\nimport { x, y } from \"@acme/m\";\nconst typed: b = { id: \"1\" };\nconst again: y = typed;\nconsole.log(a() + b() + x() + y(), again.id);\n",
            &[&base, &mid],
            &[],
        ),
        [""; 0]
    );
    for name in ["a", "x"] {
        assert_eq!(
            messages_with_transitive(
                &format!(
                    "import {{ {name} }} from \"@acme/{}\";\nconst typed: {name} = {{ id: \"1\" }};\n",
                    if name == "a" { "b" } else { "m" }
                ),
                &[&base, &mid],
                &[],
            ),
            [format!(
                "'{name}' refers to a value, but is being used as a type here. Did you mean 'typeof {name}'?"
            )]
        );
    }
}

#[test]
fn a_type_beside_a_type_only_alias_of_a_value_is_kept_through_stars() {
    let base = check_package(
        "@acme/b",
        &[
            ("lib", "export * from \"./m\";\n"),
            (
                "m",
                "function f(): number { return 1; }\nexport type { f as T };\nexport interface T { id: string }\n",
            ),
        ],
        &[],
        None,
    )
    .unwrap();
    assert_eq!(base.diagnostics, []);
    let base = base.declaration;
    assert!(base.values["T"].type_only);
    let mid = declared("@acme/m", "export type * from \"@acme/b\";\n", &[&base]);
    for package in ["@acme/b", "@acme/m"] {
        assert_eq!(
            messages_with_transitive(
                &format!(
                    "import {{ T }} from \"{package}\";\nconst t: T = {{ id: \"1\" }};\nconst f: typeof T = () => 2;\nconsole.log(t.id, f());\n"
                ),
                &[&base, &mid],
                &[],
            ),
            [""; 0],
            "{package}"
        );
    }
}

#[test]
fn a_ruled_value_exported_as_a_type_alone_is_left_out_of_the_declaration() {
    // The export of the value is refused; its type alone has been accepted
    // since INT-007, and a consumer finds no such name (I-3176).
    let checked = check_package(
        "@acme/p",
        &[(
            "lib",
            "const assign = Object.assign;\nfunction f(): number { return 1; }\nexport type { assign, f };\n",
        )],
        &[],
        None,
    )
    .unwrap();
    assert_eq!(checked.diagnostics, []);
    assert_eq!(
        values_and_types_alone(&checked.declaration),
        [("f", "mod:@acme/p#lib#f", true)]
    );
}

#[test]
fn two_stars_of_packages_that_each_have_a_finalizer_are_ambiguous() {
    // D-1791: as of any name two stars give.
    let own = |name: &str| {
        declared(
            name,
            "export function finalizer(key: string, value: number): void {}\n",
            &[],
        )
    };
    let (a, b) = (own("@acme/a"), own("@acme/b"));
    let stars = "export * from \"@acme/a\";\nexport * from \"@acme/b\";\n";
    assert_eq!(
        messages(check_package("@acme/p", &[("lib", stars)], &[&a, &b], None)),
        [
            "Module \"@acme/a\" has already exported a member named 'finalizer'. Consider explicitly re-exporting to resolve the ambiguity."
        ]
    );
    let chosen = format!("{stars}export {{ finalizer }} from \"@acme/b\";\n");
    let checked = check_package("@acme/p", &[("lib", &chosen)], &[&a, &b], None).unwrap();
    assert_eq!(checked.diagnostics, []);
    assert_eq!(
        values_of(&checked.declaration),
        [("finalizer", "@acme/b#finalizer")]
    );
}

#[test]
fn a_virtual_packages_function_exported_as_a_runtime_entry_is_dispatched() {
    let mut tools = declared(
        "@tools",
        "export function t(a: string): number { return 1; }\nexport function u(a: string): () => void { return () => {}; }\n",
        &[],
    );
    tools.virtual_dispatch = Some(submilli_front_end::VirtualDispatch::Tools);
    let checked = check_package(
        "@functions/hello",
        &[("lib", "export { t as run } from \"@tools\";\n")],
        &[&tools],
        None,
    )
    .unwrap();
    assert_eq!(checked.diagnostics, []);
    assert_eq!(
        entries_of(&checked),
        [("@functions/hello#run", "@functions/hello#<entry>#run")]
    );
    assert!(checked.typed_ast.function_invoke.is_some());
    let tree = format!("{:?}", checked.typed_ast);
    assert!(
        tree.contains("VirtualCall { target: Tools, tool: \"t\""),
        "{tree}"
    );
    assert_eq!(
        messages(check_package(
            "@functions/hello",
            &[("lib", "export { u as run } from \"@tools\";\n")],
            &[&tools],
            None,
        )),
        [not_lowered(
            "the export of a function of a virtual package whose result the back end cannot test as the package's `run`"
        )]
    );
}

#[test]
fn a_runtime_entry_takes_the_parameters_of_any_form() {
    // Destructured, optional, defaulted by the function itself, rest, and
    // none; a guard and a function that gives nothing.
    for function in [
        "function f({ a }: { a: number }, [b]: [string], c?: number): string { return `${a}${b}${c}`; }",
        "function f({ a }: { a: number }, arg0: string): string { return `${a}${arg0}`; }",
        "function f(a: string, b: number = 2, c = \"x\"): string { return a + b + c; }",
        "function f(...rest: number[]): number { return rest.length; }",
        "function f(a: number, ...rest: [string, boolean]): number { return a; }",
        "function f(): void {}",
        "function f(u: unknown): u is string { return typeof u === \"string\"; }",
        "function f(u: unknown): asserts u is string { if (typeof u !== \"string\") { throw new Error(\"no\"); } }",
        "function f(n: number): never { throw new Error(`${n}`); }",
        "function f(n: number): number | null { return n > 0 ? n : null; }",
    ] {
        let base = declared("@acme/b", &format!("export {function}\n"), &[]);
        let checked = check_package(
            "@functions/hello",
            &[("lib", "export { f as run } from \"@acme/b\";\n")],
            &[&base],
            None,
        )
        .unwrap_or_else(|error| panic!("{function}: {error:?}"));
        assert_eq!(checked.diagnostics, [], "{function}");
        assert_eq!(
            entries_of(&checked),
            [("@functions/hello#run", "@functions/hello#<entry>#run")],
            "{function}"
        );
        assert!(checked.typed_ast.function_invoke.is_some(), "{function}");
    }
}

#[test]
fn many_values_of_many_names_and_types_alone_are_checked_in_linear_time() {
    let mut source = String::from("function f(): number { return 1; }\n");
    for index in 0..2_000 {
        let _ = writeln!(
            source,
            "export {{ f as f{index} }};\nfunction g{index}(): number {{ return {index}; }}\nexport type {{ g{index} }};"
        );
    }
    let started = std::time::Instant::now();
    let base = declared("@acme/b", &source, &[]);
    let mid = declared("@acme/m", "export * from \"@acme/b\";\n", &[&base]);
    let top = declared(
        "@acme/t",
        "export * from \"@acme/b\";\nexport * from \"@acme/m\";\n",
        &[&base, &mid],
    );
    assert_eq!(top.values.len(), 4_000);
    let elapsed = started.elapsed();
    assert!(elapsed < std::time::Duration::from_secs(60), "{elapsed:?}");
}

#[test]
fn many_types_alone_beside_a_ruled_set_are_checked_in_linear_time() {
    // Each function names the end of one chain of interfaces, whose start
    // holds the set.
    let count = 1_500;
    let mut source =
        String::from("const assign = Object.assign;\ninterface I0 { m: typeof assign }\n");
    for index in 1..count {
        let _ = writeln!(source, "interface I{index} {{ next: I{} }}", index - 1);
    }
    let mut names = Vec::new();
    for index in 0..count {
        let _ = writeln!(
            source,
            "function f{index}(x: I{}): void {{}}\nfunction g{index}(): number {{ return 1; }}",
            count - 1
        );
        names.push(format!("f{index}, g{index}"));
    }
    let _ = writeln!(source, "export type {{ {} }};", names.join(", "));
    let started = std::time::Instant::now();
    let checked = check_package("@acme/p", &[("lib", &source)], &[], None).unwrap();
    let elapsed = started.elapsed();
    assert_eq!(checked.diagnostics, []);
    // Those that reach the set are left out (I-3176).
    assert_eq!(checked.declaration.values.len(), count);
    assert!(checked.declaration.values.contains_key("g0"));
    assert!(elapsed < std::time::Duration::from_secs(30), "{elapsed:?}");
}

#[test]
fn a_virtual_packages_function_is_dispatched_through_a_re_export_of_it() {
    // `@tools`' functions are no Wasm functions: a call of one through
    // another package is the host's dispatch too, though the program may
    // not import `@tools` itself.
    let mut tools = declared(
        "@tools",
        "export function t(a: string): number { return 1; }\n",
        &[],
    );
    tools.virtual_dispatch = Some(submilli_front_end::VirtualDispatch::Tools);
    let mid = declared(
        "@acme/m",
        "export { t as tool } from \"@tools\";\n",
        &[&tools],
    );
    for (dependencies, transitive) in [(vec![&mid, &tools], vec![]), (vec![&mid], vec![&tools])] {
        let [prelude, host, stdlib] = runtime_groups();
        let (prelude, host): (Vec<_>, Vec<_>) = (prelude.iter().collect(), host.iter().collect());
        let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
        let checked = FRONT_END
            .parse_script(
                "import { tool } from \"@acme/m\";\nconsole.log(tool(\"a\"));\n".to_string(),
                FileId(0),
            )
            .check(&ScriptRequest {
                stdlib: &stdlib,
                dependencies: &dependencies,
                transitive: &transitive,
                ..ScriptRequest::new(&prelude, &host)
            })
            .unwrap();
        assert_eq!(checked.diagnostics, []);
        let tree = format!("{:?}", checked.typed_ast);
        assert!(
            tree.contains("VirtualCall { target: Tools, tool: \"t\""),
            "{tree}"
        );
    }
}

#[test]
fn many_names_re_exported_by_many_packages_are_checked_in_linear_time() {
    let mut source = String::new();
    for index in 0..1_000 {
        let _ = writeln!(
            source,
            "export class C{index} {{ private n: number = {index}; }}\nexport function f{index}(): C{index} {{ return new C{index}(); }}\nexport interface I{index} {{ x: number }}\nexport const I{index}: I{index} = {{ x: 1 }};"
        );
    }
    let mut packages = vec![declared("@acme/p0", &source, &[])];
    let started = std::time::Instant::now();
    for index in 1..6 {
        let mut star = String::new();
        for before in 0..index {
            let _ = writeln!(star, "export * from \"@acme/p{before}\";");
        }
        let before: Vec<&PackageDeclaration> = packages.iter().collect();
        let next = declared(&format!("@acme/p{index}"), &star, &before);
        assert_eq!(next.values.len(), 2_000);
        assert_eq!(next.types.len(), 2_000);
        packages.push(next);
    }
    let elapsed = started.elapsed();
    assert!(elapsed < std::time::Duration::from_secs(60), "{elapsed:?}");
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
        "a `finalizer`'s value of type `(n: number) => number` cannot be checked at run time"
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

/// The public names of the tree's entries, each with its target.
fn entries_of(checked: &CheckedPackage) -> Vec<(&str, &str)> {
    checked
        .typed_ast
        .exports
        .iter()
        .map(|entry| (entry.public_name.as_str(), entry.target.as_str()))
        .collect()
}

#[test]
fn another_packages_function_exported_as_a_runtime_entry_is_called_by_one_of_the_package() {
    // I-1315: the runtime calls the package's own export, so the tree has a
    // function of the package that calls the other's; by name, through an
    // import, by a star, and through a package between.
    let hooks = hooks();
    let runs = declared(
        "@acme/runs",
        "export function run(name: string): string { return name; }\n",
        &[],
    );
    let own = declared(
        "@acme/own",
        "export function finalizer(key: string, value: number): void {}\n",
        &[],
    );
    let between = declared(
        "@acme/between",
        "export { cleanup as c } from \"@acme/hooks\";\n",
        &[&hooks],
    );
    let packages = [&hooks, &runs, &own, &between];
    for (package, source, public, mangled) in [
        (
            "@acme/p",
            "export { cleanup as finalizer } from \"@acme/hooks\";\n",
            "finalizer",
            "@acme/hooks#cleanup",
        ),
        (
            "@acme/p",
            "import { c } from \"@acme/between\";\nexport { c as finalizer };\n",
            "finalizer",
            "@acme/hooks#cleanup",
        ),
        (
            "@acme/p",
            "export { finalizer } from \"@acme/own\";\n",
            "finalizer",
            "@acme/own#finalizer",
        ),
        (
            "@acme/p",
            "export * from \"@acme/own\";\n",
            "finalizer",
            "@acme/own#finalizer",
        ),
        (
            "@functions/hello",
            "import { greet } from \"@acme/hooks\";\nexport { greet as run };\n",
            "run",
            "@acme/hooks#greet",
        ),
        (
            "@functions/hello",
            "export * from \"@acme/runs\";\n",
            "run",
            "@acme/runs#run",
        ),
    ] {
        let checked = check_package(package, &[("lib", source)], &packages, None).unwrap();
        assert_eq!(checked.diagnostics, [], "{source}");
        // The declaration holds the other package's function (CD-041).
        assert_eq!(
            values_and_types_alone(&checked.declaration),
            [(public, mangled, false)],
            "{source}"
        );
        assert_eq!(
            entries_of(&checked),
            [(
                format!("{package}#{public}").as_str(),
                format!("{package}#<entry>#{public}").as_str()
            )],
            "{source}"
        );
        let [entry] = checked.typed_ast.functions.as_slice() else {
            panic!("{source}: {:?}", checked.typed_ast.functions);
        };
        assert_eq!(entry.name.name, public, "{source}");
        let tree = format!("{:?}", checked.typed_ast);
        assert!(
            tree.contains(&format!("Call {{ mangled: MangledName(\"{mangled}\")")),
            "{source}: {tree}"
        );
        let recorded = (
            checked.typed_ast.finalizer_argument.is_some(),
            checked.typed_ast.function_invoke.is_some(),
        );
        assert_eq!(
            recorded,
            (public == "finalizer", public == "run"),
            "{source}"
        );
    }
}

#[test]
fn a_name_that_is_no_runtime_entry_gets_no_function() {
    let hooks = hooks();
    let forms = declared(
        "@acme/forms",
        "export const constant = (key: string, value: number): void => {};\nexport function generic<T>(key: string, value: T): void {}\nexport function short(key: string): void {}\n",
        &[],
    );
    let runs = declared(
        "@acme/runs",
        "export function run(name: string): string { return name; }\n",
        &[],
    );
    // A `run` of a package of no `@functions/`, a type alone, and a value
    // the runtime calls as none (which it reports itself, as of the
    // package's own: row `finalizers`).
    for (package, source) in [
        ("@acme/p", "export * from \"@acme/runs\";\n"),
        (
            "@functions/hello",
            "export type { run } from \"@acme/runs\";\n",
        ),
        (
            "@acme/p",
            "export type { cleanup as finalizer } from \"@acme/hooks\";\n",
        ),
        (
            "@acme/p",
            "export { constant as finalizer } from \"@acme/forms\";\n",
        ),
        (
            "@acme/p",
            "export { generic as finalizer } from \"@acme/forms\";\n",
        ),
        (
            "@acme/p",
            "export { short as finalizer } from \"@acme/forms\";\n",
        ),
        (
            "@functions/hello",
            "export { constant as run } from \"@acme/forms\";\n",
        ),
        (
            "@functions/hello",
            "export { generic as run } from \"@acme/forms\";\n",
        ),
    ] {
        let checked =
            check_package(package, &[("lib", source)], &[&hooks, &forms, &runs], None).unwrap();
        assert_eq!(checked.diagnostics, [], "{source}");
        assert_eq!(checked.declaration.values.len(), 1, "{source}");
        assert_eq!(entries_of(&checked), [], "{source}");
        assert!(checked.typed_ast.functions.is_empty(), "{source}");
        assert!(checked.typed_ast.finalizer_argument.is_none(), "{source}");
        assert!(checked.typed_ast.function_invoke.is_none(), "{source}");
    }
    // The package's own function exported as a type alone.
    let own = lowered(&[(
        "lib",
        "function finalizer(key: string, value: number): void {}\nexport type { finalizer };\n",
    )]);
    assert!(own.typed_ast.finalizer_argument.is_none());
    // A module's that is no root's.
    let module = check_package(
        "@acme/p",
        &[
            (
                "lib",
                "import { finalizer } from \"./m\";\nexport const f = finalizer;\n",
            ),
            (
                "m",
                "export { cleanup as finalizer } from \"@acme/hooks\";\n",
            ),
        ],
        &[&hooks],
        None,
    )
    .unwrap();
    assert_eq!(module.diagnostics, []);
    assert!(module.typed_ast.finalizer_argument.is_none());
}

#[test]
fn another_packages_finalizer_of_a_value_no_test_tells_is_the_casts_error() {
    let hooks = hooks();
    let found = messages(check_package(
        "@acme/p",
        &[(
            "lib",
            "export { release as finalizer } from \"@acme/hooks\";\n",
        )],
        &[&hooks],
        None,
    ));
    assert_eq!(
        found,
        ["a `finalizer`'s value of type `() => void` cannot be checked at run time"]
    );
}

#[test]
fn a_function_whose_default_the_runtimes_call_cannot_fill_in_is_a_planned_refusal() {
    // (A declaration of another compiler: this one's defaults are the
    // function's own.)
    let mut tool = declared(
        "@acme/d",
        "export function search(query: string, limit: number): string { return query; }\n",
        &[],
    );
    let submilli_front_end::ValueKind::Function { params, .. } =
        &mut tool.values.get_mut("search").unwrap().kind
    else {
        panic!("a function");
    };
    params[1].default = Some(submilli_front_end::DefaultValue::Number(5.0));
    assert_eq!(
        messages(check_package(
            "@functions/hello",
            &[("lib", "export { search as run } from \"@acme/d\";\n")],
            &[&tool],
            None,
        )),
        [not_lowered(
            "the export of another package's function as the package's `run`, whose parameter's default the runtime's call cannot fill in"
        )]
    );
}

#[test]
fn a_function_no_adapter_takes_is_a_planned_refusal_as_a_runtime_entry() {
    // Declarations of another compiler, but for the overloads.
    let of = |edit: &dyn Fn(&mut submilli_front_end::ValueKind)| {
        let mut package = declared(
            "@acme/d",
            "export function search(query: string, limit: number): string { return query; }\n",
            &[],
        );
        edit(&mut package.values.get_mut("search").unwrap().kind);
        messages(check_package(
            "@functions/hello",
            &[("lib", "export { search as run } from \"@acme/d\";\n")],
            &[&package],
            None,
        ))
    };
    let refused = |why: &str| {
        [not_lowered(&format!(
            "the export of another package's function as the package's `run`, {why}"
        ))]
    };
    assert_eq!(
        of(&|kind| {
            if let submilli_front_end::ValueKind::Function { params, .. } = kind {
                params[0].rest = true;
                params[0].ty =
                    submilli_front_end::Type::Array(Box::new(submilli_front_end::Type::String));
            }
        }),
        refused("whose parameters no function of the package takes")
    );
    assert_eq!(
        of(&|kind| {
            if let submilli_front_end::ValueKind::Function { ret, .. } = kind {
                *ret = submilli_front_end::Type::TypeVar("T".to_string());
            }
        }),
        refused("whose signature names a type parameter it does not declare")
    );
    assert_eq!(
        messages(check_package(
            "@functions/hello",
            &[("lib", "export { ask as run } from \"submilli:human\";\n")],
            &[],
            None,
        )),
        refused("an overloaded function, of which the runtime's call takes one signature")
    );
}

#[test]
fn a_runtime_entrys_parameters_are_named_by_their_places() {
    // Two of one name, in a declaration no source gives: each argument is
    // its own.
    let mut package = declared(
        "@acme/d",
        "export function f(a: number, b: number): number { return a - b; }\n",
        &[],
    );
    if let submilli_front_end::ValueKind::Function { params, .. } =
        &mut package.values.get_mut("f").unwrap().kind
    {
        params[0].name = "b".to_string();
    }
    let checked = check_package(
        "@functions/hello",
        &[("lib", "export { f as run } from \"@acme/d\";\n")],
        &[&package],
        None,
    )
    .unwrap();
    assert_eq!(checked.diagnostics, []);
    let run = checked
        .typed_ast
        .functions
        .iter()
        .find(|function| function.mangled_name.as_str() == "@functions/hello#<entry>#run")
        .unwrap();
    let names: Vec<&str> = run
        .params
        .iter()
        .map(|param| param.name.name.as_str())
        .collect();
    assert_eq!(names, ["#arg_0", "#arg_1"]);
}

#[test]
fn a_function_set_that_names_another_packages_run_is_read_beside_that_package() {
    // Upstream's `@functions` holds each function's `run` with a text of its
    // own (`synthesize_function_doc`) and its types by the set's names
    // (`with_public_type_names`): the function is the other package's still.
    let base = declared(
        "@acme/b",
        "export interface Who { name: string }\nexport function greet(who: Who): string { return who.name; }\n",
        &[],
    );
    let hello = declared(
        "@functions/hello",
        "export type { Who } from \"@acme/b\";\nexport { greet as run } from \"@acme/b\";\n",
        &[&base],
    );
    let mut set = PackageDeclaration::with_package("@functions");
    let mut run = hello.values["run"].clone();
    run.name = "hello".to_string();
    let submilli_front_end::ValueKind::Function { doc, params, .. } = &mut run.kind else {
        panic!("a function");
    };
    *doc = submilli_front_end::doc(FileId(0), "/** Says hello. */");
    let submilli_front_end::Type::InterfaceRef { name, .. } = &mut params[0].ty else {
        panic!("an interface");
    };
    *name = "HelloWho".to_string();
    set.values.insert("hello".to_string(), run.clone());
    let mut who = hello.types["Who"].clone();
    who.name = "HelloWho".to_string();
    set.types.insert("HelloWho".to_string(), who);
    let script = "import { hello } from \"@functions\";\nimport { greet } from \"@acme/b\";\nconsole.log(hello({ name: \"n\" }), hello === greet);\n";
    assert_eq!(
        messages_with_transitive(script, &[&set, &base], &[]),
        [""; 0]
    );
    // Another signature is another function.
    if let submilli_front_end::ValueKind::Function { params, .. } = &mut run.kind {
        params[0].ty = submilli_front_end::Type::Number;
    }
    set.values.insert("hello".to_string(), run);
    let [prelude, host, stdlib] = runtime_groups();
    let (prelude, host): (Vec<_>, Vec<_>) = (prelude.iter().collect(), host.iter().collect());
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let error = FRONT_END
        .parse_script(script.to_string(), FileId(0))
        .check(&ScriptRequest {
            stdlib: &stdlib,
            dependencies: &[&set, &base],
            ..ScriptRequest::new(&prelude, &host)
        })
        .unwrap_err();
    assert!(
        format!("{error:?}").contains("two declarations of one mangled name"),
        "{error:?}"
    );
}

#[test]
fn a_property_named_mangled_makes_no_other_of_its_object_a_display_name() {
    // (Only the `name` of a type's reference is one.)
    let base = declared(
        "@acme/b",
        "export function f(o: { mangled: string; name: string; k: number }): void {}\n",
        &[],
    );
    for property in ["name", "k", "mangled"] {
        let mut other = declared("@acme/c", "export { f } from \"@acme/b\";\n", &[&base]);
        let submilli_front_end::ValueKind::Function { params, .. } =
            &mut other.values.get_mut("f").unwrap().kind
        else {
            panic!("a function");
        };
        let submilli_front_end::Type::Object { fields, .. } = &mut params[0].ty else {
            panic!("an object");
        };
        fields.get_mut(property).unwrap().ty = submilli_front_end::Type::Boolean;
        let error = check_script(
            "import { f } from \"@acme/c\";\nconsole.log(typeof f);\n",
            &[&base, &other],
        )
        .unwrap_err();
        assert!(
            format!("{error:?}").contains("two declarations of one mangled name"),
            "{property}: {error:?}"
        );
    }
}

#[test]
fn a_consumer_imports_a_packages_finalizer_as_any_export() {
    // D-1791: TypeScript exports it; upstream hides it from consumers.
    let own = declared(
        "@acme/own",
        "export function finalizer(key: string, value: number): void {}\n",
        &[],
    );
    assert_eq!(
        messages_with_transitive(
            "import { finalizer } from \"@acme/own\";\nfinalizer(\"k\", 1);\n",
            &[&own],
            &[],
        ),
        [""; 0]
    );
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
        [not_lowered("an ambient declaration of a value")]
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
    // build, the inherited method another function holds is not listed: its
    // call through `Other`, as it reads no `this`, is `Base`'s function
    // (CD-042).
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
    let checked = check_test_of(&owner, PackageSurface::Public, source).unwrap();
    assert_eq!(checked.diagnostics, []);
    assert_eq!(
        called(&checked.typed_ast),
        [
            "mod:@acme/p#geo#Base#static#label",
            "mod:@acme/p#geo#Other#static#count#<own>#<get>",
            "mod:@acme/p#geo#Other#static#count#<own>#<set>"
        ]
    );
}

/// The package of a root that reaches `reached` alone, and four modules it
/// does not: `m` imports `n`, `listed` re-exports `m`, `types` holds
/// nothing that runs.
const UNREACHED: [(&str, &str); 6] = [
    (
        "lib",
        "import { r } from \"./reached\";\nexport function start(): number { return r; }\n",
    ),
    ("reached", "export const r: number = 1;\n"),
    (
        "m",
        "import { n } from \"./n\";\nimport { r } from \"./reached\";\nexport class C { static s: number = n + r; }\nexport let q: number = 7;\n",
    ),
    ("n", "export const n: number = 1;\nconsole.log(\"n\");\n"),
    ("listed", "export { q as p } from \"./m\";\n"),
    (
        "types",
        "export interface Shape { w: number; }\nexport function f(): number { return 1; }\n",
    ),
];

/// The function that evaluates the module `module` of `@acme/p`.
fn evaluation(module: &str) -> String {
    format!("mod:@acme/p#{module}#<evaluate>")
}

/// The functions the top-level statements of `typed_ast` call before the
/// first that is no call, in order.
fn leading_calls(typed_ast: &submilli_front_end::TypedAst) -> Vec<String> {
    use submilli_front_end::typed_ast::{TypedExprKind, TypedStmtKind};
    typed_ast
        .top_level_statements
        .iter()
        .map_while(|statement| {
            let TypedStmtKind::Expr(call) = typed_ast.try_stmt(*statement).unwrap().kind else {
                return None;
            };
            match &typed_ast.try_expr(call).unwrap().kind {
                TypedExprKind::CallClosure { callee, args, .. } if args.is_empty() => {
                    match &typed_ast.try_expr(*callee).unwrap().kind {
                        TypedExprKind::GlobalRef { mangled, .. } => {
                            Some(mangled.as_str().to_string())
                        }
                        _ => None,
                    }
                }
                _ => None,
            }
        })
        .collect()
}

#[test]
fn a_build_for_tests_gives_a_function_to_each_module_its_load_does_not_evaluate() {
    // INT-151 (I-874): in the module's surface, for the tests alone. One
    // the load evaluates, and one of nothing that runs, have none.
    let evaluations = |surface: PackageSurface| -> Vec<String> {
        let checked = check_package_for("@acme/p", &UNREACHED, &[], None, surface).unwrap();
        assert_eq!(checked.diagnostics, []);
        let declared: Vec<&str> = checked
            .typed_ast
            .globals
            .iter()
            .map(|global| global.mangled_name.as_str())
            .filter(|name| name.contains("<evaluate>"))
            .collect();
        let mut listed: Vec<String> = checked
            .typed_ast
            .internal_modules
            .values()
            .flat_map(|module| module.values.values())
            .map(|value| value.mangled_name.as_str().to_string())
            .filter(|name| name.contains("<evaluate>"))
            .collect();
        listed.sort();
        assert_eq!(declared.len(), listed.len());
        // Of each module's two globals, the function is not written after the
        // load.
        let rebindable: Vec<&str> = checked
            .typed_ast
            .rebindable_globals
            .keys()
            .map(submilli_front_end::MangledName::as_str)
            .filter(|name| name.contains("<evaluate"))
            .collect();
        assert_eq!(rebindable.len(), listed.len());
        assert!(rebindable.iter().all(|name| name.ends_with("<evaluated>")));
        assert!(
            checked
                .declaration
                .values
                .values()
                .all(|value| !value.mangled_name.as_str().contains("<evaluate"))
        );
        listed
    };
    assert_eq!(evaluations(PackageSurface::Public), [""; 0]);
    assert_eq!(
        evaluations(PackageSurface::WithTestModules),
        [evaluation("listed"), evaluation("m"), evaluation("n")]
    );
}

#[test]
fn a_tests_imports_evaluate_the_modules_its_package_does_not_before_its_own_statements() {
    let calls = |source: &str| -> Vec<String> {
        let checked = check_test_of(&UNREACHED, PackageSurface::WithTestModules, source).unwrap();
        assert_eq!(checked.diagnostics, [], "{source}");
        leading_calls(&checked.typed_ast)
    };
    // In the order of the imports, wherever they stand, each module once;
    // the class of the test is declared after them.
    assert_eq!(
        calls(
            "class Own { static a: number = 1; }\nimport { p } from \"../src/listed\";\nimport { n } from \"../src/n\";\nimport { C } from \"../src/m\";\nimport * as again from \"../src/n\";\nconsole.log(Own.a, p, n, C.s, again.n);\n"
        ),
        [evaluation("listed"), evaluation("n"), evaluation("m")]
    );
    // An import of no name, and a re-export.
    assert_eq!(
        calls(
            "import \"../src/n\";\nexport { q } from \"../src/m\";\nexport * from \"../src/listed\";\n"
        ),
        [evaluation("n"), evaluation("m"), evaluation("listed")]
    );
    // None: of types alone, one TypeScript's emit drops, a module the load
    // evaluates, one of nothing that runs.
    assert_eq!(
        calls(
            "import type { C } from \"../src/m\";\nimport { type q } from \"../src/m\";\nimport { n } from \"../src/n\";\nimport { r } from \"../src/reached\";\nimport { f } from \"../src/types\";\nconst c: C | null = null;\nconst w: typeof n = 1;\nconsole.log(r, f(), c === null, w);\n"
        ),
        [""; 0]
    );
}

#[test]
fn the_class_points_of_a_test_follow_its_imports_evaluations() {
    let checked = check_test_of(
        &UNREACHED,
        PackageSurface::WithTestModules,
        "import { q } from \"../src/m\";\nimport { n } from \"../src/n\";\nconsole.log(q + n);\nclass Own { static a: number = 1; }\nconsole.log(Own.a);\n",
    )
    .unwrap();
    assert_eq!(checked.diagnostics, []);
    // Two evaluations and the first statement are before the class.
    assert_eq!(
        checked
            .typed_ast
            .class_declaration_points
            .values()
            .copied()
            .collect::<Vec<_>>(),
        [3]
    );
}

#[test]
fn no_program_names_a_modules_evaluation() {
    // The module's own export of the key's text is its export, and a test
    // that names the function by it has the pin's error.
    let owner = [
        ("lib", "export const a: number = 1;\n"),
        (
            "m",
            "function f(): number { return 3; }\nexport { f as \"<evaluate>\" };\nexport const q: number = f();\n",
        ),
        ("k", "export const k: number = 2;\n"),
    ];
    let checked = check_test_of(
        &owner,
        PackageSurface::WithTestModules,
        "import { \"<evaluate>\" as f, q } from \"../src/m\";\nconst n: number = f() + q;\nconsole.log(n);\n",
    )
    .unwrap();
    assert_eq!(checked.diagnostics, []);
    assert_eq!(leading_calls(&checked.typed_ast), [evaluation("m")]);
    for name in ["<evaluate>", "<evaluate>>"] {
        let source = format!("import {{ \"{name}\" as f }} from \"../src/k\";\nf();\n");
        let found = test_helps(&owner, &source);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].0.contains("has no exported member"), "{found:?}");
        assert!(
            found[0].1.iter().all(|help| !help.contains("<evaluate")),
            "{found:?}"
        );
    }
}

#[test]
fn many_modules_a_test_evaluates_are_lowered_in_linear_time() {
    // Each module imports the 20 before it, and the test imports each one
    // twice: the evaluations are one function a module and one call an
    // import, however many modules an import reaches.
    const MODULES: usize = 1_000;
    let import = |path: &str, index: usize| format!("import \"{path}/m{index}\";\n");
    let modules: Vec<(String, String)> = (0..MODULES)
        .map(|index| {
            let imports: Vec<String> = (index.saturating_sub(20)..index)
                .map(|before| import(".", before))
                .collect();
            let source = format!("{}export const v: number = {index};\n", imports.concat());
            (format!("m{index}"), source)
        })
        .chain([(
            "lib".to_string(),
            "export const a: number = 1;\n".to_string(),
        )])
        .collect();
    let modules: Vec<(&str, &str)> = modules
        .iter()
        .map(|(path, source)| (path.as_str(), source.as_str()))
        .collect();
    let test: Vec<String> = (0..MODULES * 2)
        .map(|index| import("../src", index % MODULES))
        .collect();
    let test = test.concat();
    let started = std::time::Instant::now();
    let checked = check_test_of(&modules, PackageSurface::WithTestModules, &test).unwrap();
    let elapsed = started.elapsed();
    assert_eq!(checked.diagnostics, []);
    assert_eq!(leading_calls(&checked.typed_ast).len(), MODULES);
    // (0.26 s in the `quick` profile.)
    assert!(elapsed.as_secs() < 30, "{elapsed:?}");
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

/// A validator module's helpers are imported: the member proof of row
/// `user-predicates` (D-1012) follows them, and what they write.
#[test]
fn a_guard_that_calls_another_modules_function_is_shown_by_it() {
    let util = "export interface User { id: string }\nexport function isStr(v: unknown): v is string {\n  return typeof v === \"string\";\n}\nexport function wipe(v: Record<string, unknown>): boolean {\n  v.id = 1;\n  return true;\n}\n";
    let guard = |names: &str, test: &str| {
        format!(
            "import {{ {names}, type User }} from \"./util\";\nexport function isUser(v: unknown): v is User {{\n  if (typeof v !== \"object\" || v === null) return false;\n  const o = v as Record<string, unknown>;\n  return {test};\n}}\n"
        )
    };
    let lib = guard("isStr as isText", "isText(o.id)");
    let checked = check_package("p", &[("lib", &lib), ("util", util)], &[], None).unwrap();
    assert!(checked.diagnostics.is_empty(), "{:#?}", checked.diagnostics);
    let lib = guard("isStr, wipe", "isStr(o.id) && wipe(o)");
    let messages: Vec<String> =
        match check_package("p", &[("lib", &lib), ("util", util)], &[], None) {
            Ok(checked) => checked.diagnostics,
            Err(error) => error.into_diagnostics(FileId(0)),
        }
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(messages.len(), 1, "{messages:#?}");
    assert!(
        messages[0].ends_with("as `wipe(o)` may write a member it tested"),
        "{messages:#?}"
    );
}
