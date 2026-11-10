//! The `relax` rows of INT-013 in both modes: the same program, checked
//! with the same options and global scope but for the profile, gives the
//! pin's diagnostics in `pin` mode and the row's in `submilli` mode (rows
//! `default-import-namespace`, `type-only-import`, `prelude-import-noop`;
//! `docs/refactor-rules.md` §6). Only the checker's diagnostics are
//! compared: the facade's rules after the check are `submilli` mode's.

use submilli_tsc_contract::{
    FileId, GenericParameters, ModulePath, PackageDeclaration, Span, Type, ValueKind, ValueSymbol,
};
use submilli_tsc_core::options::Profile;

use crate::boundary;
use crate::front_end::{Library, program_options_with, submilli_options};
use crate::global_scope::{GlobalScope, RuntimeDeclarations};
use crate::modules::{ModuleTable, Modules, Resolution};
use crate::prelude::CompilerOptions;
use crate::sources::{SourceModule, text_of};

/// The pin's diagnostics, as `"TS<code>: <message>"`, of the package of
/// `modules` (path, text; or the script `/script.ts` alone for one module
/// named `script`) with the runtime's declarations and `packages`, in `pin`
/// mode and in `submilli` mode.
fn both_modes(
    modules: &[(&str, &str)],
    packages: &[PackageDeclaration],
) -> (Vec<String>, Vec<String>) {
    let runtime = RuntimeDeclarations::read().unwrap();
    let mut refs = runtime.packages();
    refs.extend(packages.iter());
    let scope = GlobalScope::new(&refs, &[]).unwrap();
    let names: Vec<ModulePath> = modules
        .iter()
        .map(|(path, _)| ModulePath::from(*path))
        .collect();
    let script = modules.len() == 1 && modules[0].0 == "script";
    let (_, paths) = ModuleTable::package_with_paths(names.iter());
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
        })
        .collect();
    let check = |profile: Profile| {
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
        boundary::check_program(options, |program, diagnostics| {
            diagnostics
                .iter()
                .map(|diagnostic| {
                    format!(
                        "TS{}: {}",
                        diagnostic.code,
                        text_of(&diagnostic.formatted_text_or_fail(program.ast()))
                    )
                })
                .collect::<Vec<String>>()
        })
        .unwrap()
    };
    (
        check(Profile::Pin),
        check(Profile::Submilli(Default::default())),
    )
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
                mangled_name: submilli_tsc_contract::mangle::package_symbol("@acme/calc", key),
                declaration_span: Span::at(FileId(0)),
                kind,
            },
        );
    };
    add(
        "g",
        ValueKind::Function {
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
    // I-049: the pin's TS1192 for a module of no default export.
    let (pin, submilli) = both_modes(
        &[
            (
                "lib",
                "import util from \"./util\";\nexport const n: number = util.v();\n",
            ),
            ("util", "export function v(): number {\n  return 1;\n}\n"),
        ],
        &[],
    );
    assert_eq!(pin, ["TS1192: Module '\"/util\"' has no default export."]);
    assert_eq!(submilli, [] as [String; 0]);
    // I-039: the pin binds a default import to the module's export
    // `default`; upstream to the namespace.
    let (pin, submilli) = both_modes(
        &[(
            "script",
            "import L from \"@acme/calc\";\nconst n: number = L.g();\n",
        )],
        &[calc(true)],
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
    );
    assert_eq!((pin, submilli), (Vec::new(), Vec::new()));
}

#[test]
fn a_type_only_import_is_a_value_in_submilli_mode_only() {
    let (pin, submilli) = both_modes(
        &[(
            "script",
            "import type { g } from \"@acme/calc\";\nconst n: number = g();\n",
        )],
        &[calc(false)],
    );
    assert_eq!(
        pin,
        ["TS1361: 'g' cannot be used as a value because it was imported using 'import type'."]
    );
    assert_eq!(submilli, [] as [String; 0]);
    let (pin, submilli) = both_modes(
        &[
            (
                "lib",
                "import { v } from \"./m\";\nexport const n: number = v();\n",
            ),
            (
                "m",
                "function v(): number {\n  return 1;\n}\nexport type { v };\n",
            ),
        ],
        &[],
    );
    assert_eq!(
        pin,
        ["TS1362: 'v' cannot be used as a value because it was exported using 'export type'."]
    );
    assert_eq!(submilli, [] as [String; 0]);
    let (pin, submilli) = both_modes(
        &[
            (
                "lib",
                "import { v } from \"./n\";\nexport const n: number = v();\n",
            ),
            ("n", "export type * from \"./m\";\n"),
            ("m", "export function v(): number {\n  return 1;\n}\n"),
        ],
        &[],
    );
    assert_eq!(
        pin,
        ["TS1362: 'v' cannot be used as a value because it was exported using 'export type'."]
    );
    assert_eq!(submilli, [] as [String; 0]);
}

#[test]
fn a_prelude_namespace_import_does_nothing_in_submilli_mode_only() {
    let (pin, submilli) = both_modes(
        &[(
            "script",
            "import { Temporal } from \"temporal\";\nconst s: string = Temporal.Now.instant();\n",
        )],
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
}
