//! Port-only tests of two `--extendedDiagnostics` counts that the port had
//! wrong (bump D int4 corrections). Each expected count is what the Go N'
//! oracle (tsgo-oracle-fed0bf24149f) prints for the same files and
//! `tsconfig.json` in a project of their own, with `--singleThreaded`. The
//! project has the real bundled libs, not the fake test lib, because both
//! counts come from lib declarations.
//!
//! - t3types1 (T3 server Types): `typeReferenceToTypeNode`
//!   (checker/nodebuilderimpl.go:3198) runs the 4 global `Iterable` lookups
//!   when `typeParams != nil`. `InterfaceType.TypeParameters()`
//!   (checker/types.go:1046) is nil only when `allTypeParameters` is empty,
//!   so a reference to a class with only its `this` type runs them too. The
//!   first lookup of each interface makes 5 types: the interface, `T`,
//!   `TReturn`, `TNext` and its `this` type. The port tested an empty list
//!   and made 20 types fewer.
//! - typeormsym1 (typeorm Symbols): `collectDiagnosticsFromFiles`
//!   (compiler/program.go:702) queues one declaration diagnostics job per
//!   file, and with `--singleThreaded` the work group runs the last queued
//!   job first (core/workgroup.go:67, pop :78). The file that first
//!   instantiates a conditional type decides whether `instantiateSymbol`
//!   makes a new symbol for its `type` property. The port ran the files in
//!   order and made 1 symbol more or fewer.

use submilli_tsc::frontend::bundled;

use crate::support::project_check::{ProjectCheck, get_test_lib_path_for};

const PROJECT: &str = "/home/src/workspaces/project";

/// Adds the bundled text of lib `name`, and of each lib that it references,
/// at the test lib paths. The test system writes its fake lib only where no
/// file is.
fn add_real_lib(name: &str, files: &mut Vec<(String, String)>) {
    let path = get_test_lib_path_for(name);
    if files.iter().any(|(added, _)| *added == path) {
        return;
    }
    let file = path.rsplit('/').next().expect("a lib file name");
    let text = bundled::bundled_text(&format!("{}/{file}", bundled::lib_path()))
        .unwrap_or_else(|| panic!("no bundled {file}"));
    files.push((path, text.to_string()));
    for reference in text
        .lines()
        .filter_map(|line| line.strip_prefix("/// <reference lib=\""))
    {
        let referenced = reference.split('"').next().expect("a lib name");
        add_real_lib(referenced, files);
    }
}

/// `Symbols`, `Types` and `Instantiations` of `tsc -p tsconfig.json
/// --singleThreaded --extendedDiagnostics --pretty false` on `files` (names
/// in the project) with the real lib `lib`, and the output.
fn counts(lib: &str, files: &[(&str, &str)]) -> ([u64; 3], String) {
    let mut all = Vec::new();
    add_real_lib(lib, &mut all);
    all.extend(
        files
            .iter()
            .map(|(name, text)| (format!("{PROJECT}/{name}"), (*text).to_string())),
    );
    let files: Vec<(&str, &str)> = all
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let result = ProjectCheck::new(
        PROJECT,
        &files,
        &[
            "-p",
            "tsconfig.json",
            "--singleThreaded",
            "--extendedDiagnostics",
            "--pretty",
            "false",
        ],
    )
    .run();
    (
        [result.symbols, result.types, result.instantiations],
        result.output,
    )
}

#[test]
fn a_constraint_error_on_a_this_only_class_resolves_the_iterable_globals() {
    // t3types1 repro r1: the error prints the constraint `C`, a reference
    // to `C` with its `this` type as the one type argument.
    let (counts, output) = counts(
        "es2018",
        &[
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"strict":true,"noEmit":true,"skipLibCheck":true,"types":[],"lib":["es2018"]},"files":["a.ts"]}"#,
            ),
            (
                "a.ts",
                "class C { x = 1; }\ndeclare function f<T extends C>(): void;\nf<unknown>();\n",
            ),
        ],
    );
    assert!(
        output.contains(
            "a.ts(3,3): error TS2344: Type 'unknown' does not satisfy the constraint 'C'.\n"
        ),
        "{output}"
    );
    // Go N': Types 114. The port made 94 before the correction. DEL-008
    // (D-046): 2 fewer, as the checker no longer makes the two empty JSX
    // object types when it starts. DEL-010: 1 symbol fewer, as the checker no
    // longer makes `require`.
    assert_eq!(counts, [4627, 112, 0], "Symbols, Types, Instantiations");
}

#[test]
fn an_unreported_constraint_error_resolves_the_iterable_globals() {
    // t3types1 repro r3, the T3 server path: the inference of `h()` gets the
    // constraint of `U`, and `typeof g<unknown>` fails the constraint of
    // `g`. The relation error in `types.d.ts` is not reported
    // (skipLibCheck), but it prints `C`.
    let (counts, output) = counts(
        "es2018",
        &[
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"strict":true,"noEmit":true,"skipLibCheck":true,"types":[],"lib":["es2018"],"module":"esnext"},"files":["types.d.ts","a.ts"]}"#,
            ),
            (
                "types.d.ts",
                "declare class C { x: number }\n\
                 declare function g<T extends C>(): void;\n\
                 export declare function h<U extends typeof g<unknown>>(u?: U): void;\n",
            ),
            ("a.ts", "import { h } from \"./types\";\nh();\n"),
        ],
    );
    assert!(!output.contains("error TS"), "{output}");
    // Go N': Types 112. The port made 92 before the correction. DEL-008
    // (D-046): 2 fewer, as the checker no longer makes the two empty JSX
    // object types when it starts.
    // DEL-010: 1 symbol fewer, as the checker no longer makes `require`.
    assert_eq!(counts, [4636, 110, 1], "Symbols, Types, Instantiations");
}

// PORT: the declaration diagnostics test went with declaration emit (DEL-003).
