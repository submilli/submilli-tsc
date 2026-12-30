//! The import and script rules in both modes (INT-013, INT-015): the same
//! program, checked with the same options and global scope but for the
//! profile, gives the pin's diagnostics in `pin` mode and the rule's in
//! `submilli` mode (`docs/refactor-rules.md` §6). The `relax` rows
//! (`default-import-namespace`, O-74; `prelude-import-noop`, O-110) change
//! the checker's diagnostics; the strict rules (STC0028, STC0032, STC0033)
//! are the facade's, after the check, which `submilli` mode runs and `pin`
//! mode, the oracle, does not. What no operator decision changes is
//! TypeScript's in both modes (D-173): an import named as a built-in, a
//! type-only import, a namespace import's members, a script's export list.

use submilli_front_end::compiler_error::{CompilerFailure, CompilerStage};
use submilli_front_end::{
    FileId, GenericParameters, ModulePath, PackageDeclaration, Span, Type, ValueKind, ValueSymbol,
};
use submilli_tsc_core::options::Profile;

use super::Compile;
use crate::boundary;
use crate::front_end::{Library, program_options_with, submilli_options};
use crate::global_scope::{GlobalScope, RuntimeDeclarations};
use crate::modules::{ModuleTable, Modules, Resolution};
use crate::prelude::CompilerOptions;
use crate::sources::{Files, SourceModule, text_of};

/// The diagnostics of the package of `modules` (path, text; or the script
/// `/script.ts` alone for one module named `script`) named `@acme/app`,
/// with the runtime's declarations, `packages` and the type-only
/// `transitive` ones: in `pin` mode the pin's, as `"TS<code>: <message>"`;
/// in `submilli` mode the checker's, then the facade's rules' (STC0028 and
/// `bindings::check`), as `"STC: <message>"`.
fn both_modes(
    modules: &[(&str, &str)],
    packages: &[PackageDeclaration],
    transitive: &[PackageDeclaration],
) -> (Vec<String>, Vec<String>) {
    let runtime = RuntimeDeclarations::read().unwrap();
    let mut refs = runtime.packages();
    refs.extend(packages.iter());
    let transitive: Vec<&PackageDeclaration> = transitive.iter().collect();
    let scope = GlobalScope::new(&refs, &transitive).unwrap();
    let names: Vec<ModulePath> = modules
        .iter()
        .map(|(path, _)| ModulePath::from(*path))
        .collect();
    let script = modules.len() == 1 && modules[0].0 == "script";
    let (table, paths) = ModuleTable::package_with_paths(names.iter());
    let paths: Vec<String> = if script {
        vec![crate::front_end::SCRIPT_PATH.to_string()]
    } else {
        paths
    };
    let sources: Vec<SourceModule<'_>> = paths
        .iter()
        .zip(modules)
        .enumerate()
        .map(|(index, (path, (_, text)))| SourceModule {
            path,
            file: FileId(u32::try_from(index).unwrap()),
            text,
            edits: &[],
        })
        .collect();
    let check = |profile: Profile| {
        let submilli = profile != Profile::Pin;
        let importable = if script {
            Modules::Script
        } else {
            Modules::Package(ModuleTable::package_with_paths(names.iter()).0)
        };
        let resolution = Resolution::new(importable, &scope);
        let options = program_options_with(
            &sources,
            Library::Declarations(&scope),
            CompilerOptions {
                profile,
                ..submilli_options()
            },
            &resolution,
        )
        .unwrap();
        boundary::check_program_with_checker(
            options,
            |program, _, diagnostics| -> Result<Vec<String>, CompilerFailure> {
                let mut found: Vec<String> = diagnostics
                    .iter()
                    .map(|diagnostic| {
                        format!(
                            "TS{}: {}",
                            diagnostic.code,
                            text_of(&diagnostic.formatted_text_or_fail(program.ast()))
                        )
                    })
                    .collect();
                if submilli {
                    let files = Files::of(program, &sources, CompilerStage::Infer)?;
                    let compile = if script {
                        Compile::Script
                    } else {
                        Compile::Package(&table)
                    };
                    let rules = crate::modules::type_only_imports(
                        &files,
                        "@acme/app",
                        &scope.type_only_packages(),
                    )?
                    .into_iter()
                    .chain(super::check(
                        &files,
                        scope.submilli_scope(),
                        compile,
                    )?);
                    found.extend(rules.map(|diagnostic| format!("STC: {}", diagnostic.message)));
                }
                Ok(found)
            },
        )
        .unwrap()
        .unwrap()
    };
    (
        check(Profile::Pin),
        check(Profile::Submilli(Default::default())),
    )
}

/// `modules` in both modes with `@acme/calc` (no `default` key) as a
/// dependency.
fn with_calc(modules: &[(&str, &str)]) -> (Vec<String>, Vec<String>) {
    both_modes(modules, &[calc(false)], &[])
}

/// A package `@acme/calc` exporting `g(): number`, and, where `default` is
/// set, a constant keyed `default` (I-039).
fn calc(default: bool) -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package("@acme/calc");
    let mut add = |key: &str, kind: ValueKind| {
        declaration.values.insert(
            key.to_string(),
            ValueSymbol {
                name: key.to_string(),
                mangled_name: submilli_front_end::mangle::package_symbol("@acme/calc", key),
                declaration_span: Span::at(FileId(0)),
                kind,
                type_only: false,
            },
        );
    };
    add(
        "g",
        ValueKind::Function {
            overloads: Vec::new(),
            generics: GenericParameters::default(),
            params: Vec::new(),
            ret: Type::Number,
            type_predicate: None,
            doc: None,
        },
    );
    if default {
        add(
            "default",
            ValueKind::Const {
                ty: Type::String,
                doc: None,
            },
        );
    }
    declaration
}

#[test]
fn a_default_import_binds_a_namespace_in_submilli_mode_only() {
    // D-176 (O-74 clarified): a relative module is a TypeScript module of
    // the package, with TypeScript's TS1192 for no default export in both
    // modes (I-049).
    let (pin, submilli) = both_modes(
        &[
            (
                "lib",
                "import util from \"./util\";\nexport const n: number = util.v();\n",
            ),
            ("util", "export function v(): number {\n  return 1;\n}\n"),
        ],
        &[],
        &[],
    );
    assert_eq!(pin, ["TS1192: Module '\"/util\"' has no default export."]);
    assert_eq!(submilli, pin);
    // A relative module with a default export is imported by default in
    // both modes.
    let (pin, submilli) = both_modes(
        &[
            (
                "lib",
                "import one from \"./util\";\nexport const n: string = one;\n",
            ),
            ("util", "const one: number = 1;\nexport default one;\n"),
        ],
        &[],
        &[],
    );
    assert_eq!(
        pin,
        ["TS2322: Type 'number' is not assignable to type 'string'."]
    );
    assert_eq!(submilli, pin);
    // I-039: the pin binds a default import of a package to its export
    // `default`; O-74 to the package's namespace.
    let (pin, submilli) = both_modes(
        &[(
            "script",
            "import L from \"@acme/calc\";\nconst n: number = L.g();\n",
        )],
        &[calc(true)],
        &[],
    );
    assert_eq!(
        pin,
        ["TS2339: Property 'g' does not exist on type 'string'."]
    );
    assert_eq!(submilli, [] as [String; 0]);
    // Without one, the pin gives an ambient module a synthetic default,
    // the namespace too (`canHaveSyntheticDefault`).
    let (pin, submilli) = both_modes(
        &[(
            "script",
            "import L from \"@acme/calc\";\nconst n: number = L.g();\n",
        )],
        &[calc(false)],
        &[],
    );
    assert_eq!((pin, submilli), (Vec::new(), Vec::new()));
}

#[test]
fn a_prelude_namespace_import_does_nothing_in_submilli_mode_only() {
    let (pin, submilli) = both_modes(
        &[(
            "script",
            "import { Temporal } from \"temporal\";\nconst s: string = Temporal.Now.instant();\n",
        )],
        &[],
        &[],
    );
    assert_eq!(
        pin,
        ["TS2307: Cannot find module 'temporal' or its corresponding type declarations."]
    );
    assert_eq!(
        submilli,
        ["TS2322: Type 'Instant' is not assignable to type 'string'."]
    );
    // Any specifier that names nothing (D-171); aliasing is no forgiven
    // import, the pin's TS2307 in both.
    let (pin, submilli) = with_calc(&[(
        "script",
        "import * as Math from \"@mcp/math\";\nconst s: string = Math.abs(1);\n",
    )]);
    assert_eq!(
        pin,
        ["TS2307: Cannot find module '@mcp/math' or its corresponding type declarations."]
    );
    assert_eq!(
        submilli,
        ["TS2322: Type 'number' is not assignable to type 'string'."]
    );
    let not_found =
        ["TS2307: Cannot find module 'temporal' or its corresponding type declarations."];
    // Not forgiven in either mode: aliasing, default and named bindings
    // together, an empty list, and a relative specifier (a module of the
    // package, which the pin resolves or reports).
    for source in [
        "import * as T from \"temporal\";\nconsole.log(T);\n",
        "import Temporal, { Math } from \"temporal\";\nconsole.log(Temporal, Math);\n",
        "import {} from \"temporal\";\n",
    ] {
        let (pin, submilli) = with_calc(&[("script", source)]);
        assert_eq!(pin, not_found, "{source}");
        assert_eq!(submilli, not_found, "{source}");
    }
    let relative =
        ["TS2307: Cannot find module './temporal' or its corresponding type declarations."];
    let (pin, submilli) = with_calc(&[
        (
            "lib",
            "import { Temporal } from \"./temporal\";\nexport const t = Temporal;\n",
        ),
        ("m", "export const v = 1;\n"),
    ]);
    assert_eq!(pin, relative);
    assert_eq!(submilli, relative);
    // A forgiven name is checked as any import's: a local of the name
    // conflicts with the global it binds (TS2440); in `pin` mode the import
    // binds nothing to conflict with.
    let (pin, submilli) = with_calc(&[(
        "script",
        "import { Temporal } from \"temporal\";\nconst Temporal = 1;\n",
    )]);
    let conflict = "TS2440: Import declaration conflicts with local declaration of 'Temporal'.";
    assert_eq!(pin, not_found);
    assert_eq!(submilli, [conflict]);
}

#[test]
fn a_named_import_of_default_names_an_export_default_only_in_submilli_mode() {
    // The pin gives a package, a declaration file, a synthetic default (its
    // namespace); a package has no default export (D-171).
    let (pin, submilli) = with_calc(&[(
        "script",
        "import { default as d } from \"@acme/calc\";\nconst n: number = d.g();\n",
    )]);
    assert_eq!(pin, [] as [String; 0]);
    assert_eq!(
        submilli,
        ["TS2305: Module '\"@acme/calc\"' has no exported member 'default'."]
    );
}

#[test]
fn a_forgiven_prelude_import_is_no_export_in_submilli_mode_only() {
    let (pin, submilli) = with_calc(&[
        (
            "lib",
            "import { T } from \"./n\";\nexport const i = T.Now.instant();\n",
        ),
        (
            "n",
            "import { Temporal } from \"temporal\";\nexport { Temporal as T };\n",
        ),
    ]);
    assert_eq!(
        pin,
        ["TS2307: Cannot find module 'temporal' or its corresponding type declarations."]
    );
    assert_eq!(submilli, ["STC: module `n` does not export `Temporal`"]);
}

#[test]
fn an_import_of_a_type_only_package_is_no_forgiven_import_in_either_mode() {
    // A type-only package resolves, so the import binds it in both modes
    // (the pin's TS2305, as its module declares no `Temporal`), and is
    // STC0028 in `submilli` mode (D-171).
    let units = PackageDeclaration::with_package("@acme/units");
    let (pin, submilli) = both_modes(
        &[(
            "script",
            "import { Temporal } from \"@acme/units\";\nconsole.log(Temporal);\n",
        )],
        &[],
        &[units],
    );
    let missing = "TS2305: Module '\"@acme/units\"' has no exported member 'Temporal'.";
    assert_eq!(pin, [missing]);
    assert_eq!(
        submilli,
        [
            missing,
            "STC: package `@acme/units` is not a dependency of `@acme/app`",
        ]
    );
}

#[test]
fn an_import_named_as_a_built_in_means_the_same_in_both_modes() {
    // TypeScript's import shadows the global (D-171): no rule of `submilli`
    // mode reads the name otherwise.
    let shadowing = [(
        "script",
        "import * as Math from \"@acme/calc\";\nimport { g as assert } from \"@acme/calc\";\nimport { g as parseFloat } from \"@acme/calc\";\nconst n: number = Math.g() + assert() + parseFloat();\nconst m: number = Math.abs(1);\n",
    )];
    let (pin, submilli) = with_calc(&shadowing);
    let expected =
        ["TS2339: Property 'abs' does not exist on type 'typeof import(\"@acme/calc\")'."];
    assert_eq!(pin, expected);
    assert_eq!(submilli, expected);
}

// D-173 (PRF-011): no operator decision makes a type-only import or export
// a value (row `type-only-import` reverted), so both modes report the pin's
// TS1361 and TS1362.
#[test]
fn a_type_only_import_is_no_value_in_either_mode() {
    let (pin, submilli) = both_modes(
        &[(
            "script",
            "import type { g } from \"@acme/calc\";\nconst n: number = g();\n",
        )],
        &[calc(false)],
        &[],
    );
    let imported =
        ["TS1361: 'g' cannot be used as a value because it was imported using 'import type'."];
    assert_eq!(pin, imported);
    assert_eq!(submilli, imported);
    let exported =
        ["TS1362: 'v' cannot be used as a value because it was exported using 'export type'."];
    for modules in [
        [
            (
                "lib",
                "import { v } from \"./m\";\nexport const n: number = v();\n",
            ),
            (
                "m",
                "function v(): number {\n  return 1;\n}\nexport type { v };\n",
            ),
        ]
        .as_slice(),
        [
            (
                "lib",
                "import { v } from \"./n\";\nexport const n: number = v();\n",
            ),
            ("n", "export type * from \"./m\";\n"),
            ("m", "export function v(): number {\n  return 1;\n}\n"),
        ]
        .as_slice(),
    ] {
        let (pin, submilli) = both_modes(modules, &[], &[]);
        assert_eq!(pin, exported);
        assert_eq!(submilli, exported);
    }
}

// D-173 (PRF-011): no operator decision restricts a namespace import to
// member calls (row `namespace-import-members` and STC0030 reverted), so a
// member read as a value, the namespace itself and a re-exported namespace
// check as in TypeScript, in both modes.
#[test]
fn a_namespace_import_is_typescripts_in_both_modes() {
    let (pin, submilli) = with_calc(&[(
        "script",
        "import * as C from \"@acme/calc\";\nimport D from \"@acme/calc\";\nconst n: number = C.g() + C?.g() + (C.g)() + C[\"g\"]();\nconst f = C.g;\nconst c = C;\nconst d = D.g;\nconsole.log(C.g, f, c, d);\n",
    )]);
    assert_eq!(pin, [] as [String; 0]);
    assert_eq!(submilli, [] as [String; 0]);
    let (pin, submilli) = with_calc(&[
        (
            "lib",
            "import { m } from \"./n\";\nexport const f: number = m.v();\nexport const e = m;\n",
        ),
        ("n", "export * as m from \"./m\";\n"),
        ("m", "export function v(): number {\n  return 1;\n}\n"),
    ]);
    assert_eq!(pin, [] as [String; 0]);
    assert_eq!(submilli, [] as [String; 0]);
}

// D-173 (PRF-011): a script's export lists are TypeScript's in both modes
// (row `script-export` and STC0031 reverted); `declare` in a script stays
// STC0032 in `submilli` mode (O-86).
#[test]
fn a_scripts_export_list_is_typescripts_and_declare_is_an_error_in_submilli_mode() {
    let (pin, submilli) = with_calc(&[(
        "script",
        "const v = 1;\nexport { v };\nexport {};\nexport * from \"@acme/calc\";\ndeclare const w: number;\nexport function main(): void {}\n",
    )]);
    assert_eq!(pin, [] as [String; 0]);
    assert_eq!(submilli, ["STC: `declare` is not allowed in a script"]);
}
