//! Tests of the export, module and package hints and of the notes of the
//! renderer's names in messages (DIA-006).

use submilli_front_end::{FileId, ModulePath, PackageDeclaration, PackageSurface};

use super::tests::{is_advice, structured};
use crate::diagnostic::{Diagnostic, Help};
use crate::features::Features;

/// The diagnostics of the script `source` with the caller's packages
/// `extra` loaded too, structured.
fn script_with(source: &str, extra: &[PackageDeclaration]) -> Vec<Diagnostic> {
    script_over(source, extra, &[])
}

/// [`script_with`], with the packages `transitive` for their types alone.
fn script_over(
    source: &str,
    extra: &[PackageDeclaration],
    transitive: &[&PackageDeclaration],
) -> Vec<Diagnostic> {
    let runtime = crate::global_scope::RuntimeDeclarations::read().unwrap();
    let mut packages = runtime.packages();
    packages.extend(extra);
    let (tree, _) = crate::SyntaxTree::parse(source, FileId(0)).unwrap();
    crate::compile_thread::run("dia006-test", || {
        crate::typechecker::infer::infer_script_structured(
            source,
            "main",
            &tree,
            &packages,
            transitive,
            None,
            crate::features::Features::ALL,
        )
    })
    .unwrap()
    .unwrap()
    .1
}

/// The diagnostics of the package `@acme/p` of `modules` (each a module
/// path and its text; the root module `lib`) with the caller's packages
/// `extra`, structured.
pub(super) fn package_with(
    modules: &[(&str, &str)],
    extra: &[PackageDeclaration],
) -> Vec<Diagnostic> {
    package_named("@acme/p", modules, extra).0
}

/// [`package_with`] of the package `name`, with its declaration.
pub(super) fn package_named(
    name: &str,
    modules: &[(&str, &str)],
    extra: &[PackageDeclaration],
) -> (Vec<Diagnostic>, Option<PackageDeclaration>) {
    let checked = package_checked(name, modules, extra, PackageSurface::Public, Features::ALL);
    (checked.2, checked.1)
}

/// [`package_with`] of the features on by default, without a caller's
/// package.
pub(super) fn package_default(modules: &[(&str, &str)]) -> Vec<Diagnostic> {
    package_checked(
        "@acme/p",
        modules,
        &[],
        PackageSurface::Public,
        super::repairs::tests::DEFAULT,
    )
    .2
}

/// The package `name` of `modules` checked for `surface`.
fn package_checked(
    name: &str,
    modules: &[(&str, &str)],
    extra: &[PackageDeclaration],
    surface: PackageSurface,
    features: Features,
) -> crate::front_end::Checked {
    let runtime = crate::global_scope::RuntimeDeclarations::read().unwrap();
    let mut packages = runtime.packages();
    packages.extend(extra);
    let paths: Vec<ModulePath> = modules
        .iter()
        .map(|(path, _)| ModulePath::from(*path))
        .collect();
    let (table, program_paths) = crate::modules::ModuleTable::package_with_paths(paths.iter());
    let sources: Vec<crate::sources::SourceModule<'_>> = program_paths
        .iter()
        .zip(modules)
        .enumerate()
        .map(|(index, (path, (_, text)))| crate::sources::SourceModule {
            path,
            file: FileId(u32::try_from(index).unwrap()),
            text,
            edits: &[],
        })
        .collect();
    let root = ModulePath::from("lib");
    crate::compile_thread::run("dia006-package", || {
        let scope = crate::global_scope::GlobalScope::new(&packages, &[]).unwrap();
        crate::front_end::check(
            name,
            &sources,
            Some(&root),
            &scope,
            crate::modules::Modules::Package(table),
            surface,
            features,
        )
    })
    .unwrap()
    .unwrap_or_else(|error| panic!("{error:?}"))
}

/// The check alone of the package `@acme/p` of `modules` (the root
/// module `lib`), the program [`package_with`] checks with nothing after
/// the check (no hint, no rule, no lowering): the number of the pin's
/// diagnostics. A timing control: a suppression directive hides no error
/// in `submilli` mode (O-10), so the control is the same program's check,
/// not one with its errors hidden.
fn package_alone(modules: &[(&str, &str)]) -> usize {
    let runtime = crate::global_scope::RuntimeDeclarations::read().unwrap();
    let packages = runtime.packages();
    let paths: Vec<ModulePath> = modules
        .iter()
        .map(|(path, _)| ModulePath::from(*path))
        .collect();
    let (table, program_paths) = crate::modules::ModuleTable::package_with_paths(paths.iter());
    let sources: Vec<crate::sources::SourceModule<'_>> = program_paths
        .iter()
        .zip(modules)
        .enumerate()
        .map(|(index, (path, (_, text)))| crate::sources::SourceModule {
            path,
            file: FileId(u32::try_from(index).unwrap()),
            text,
            edits: &[],
        })
        .collect();
    crate::compile_thread::run("prf002-package-alone", || {
        let scope = crate::global_scope::GlobalScope::new(&packages, &[]).unwrap();
        let resolution =
            crate::modules::Resolution::new(crate::modules::Modules::Package(table), &scope);
        let options = crate::front_end::program_options(
            &sources,
            crate::front_end::Library::Declarations(&scope),
            &resolution,
        )
        .unwrap();
        crate::boundary::check_program(options, |_, diagnostics| diagnostics.len()).unwrap()
    })
    .unwrap()
}

/// The diagnostics of the package test `source` at `importer`
/// (`tests/geo.test`) of the package `@acme/p` of `modules` (built for its
/// tests), structured: its relative imports name the owner's modules
/// below `src/`, as the API's test of a package reads them.
pub(super) fn package_test(
    modules: &[(&str, &str)],
    importer: &str,
    source: &str,
) -> Vec<Diagnostic> {
    let owner = "@acme/p";
    let (typed_ast, declaration, diagnostics) = package_checked(
        owner,
        modules,
        &[],
        PackageSurface::WithTestModules,
        Features::ALL,
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let declaration = declaration.unwrap();
    let test_modules: std::collections::BTreeMap<
        ModulePath,
        crate::typechecker::infer::TestModule,
    > = typed_ast
        .internal_modules
        .iter()
        .map(|(path, exports)| {
            let mut exports = exports.clone();
            let evaluation = crate::lowering::take_evaluation(owner, path, &mut exports);
            let mut module = PackageDeclaration::with_package(owner);
            module.values = exports.values;
            module.types = exports.types;
            module.refresh_shapes();
            (
                path.clone(),
                crate::typechecker::infer::TestModule {
                    declaration: module,
                    unexported: exports.unexported,
                    evaluation,
                },
            )
        })
        .collect();
    let runtime = crate::global_scope::RuntimeDeclarations::read().unwrap();
    let mut packages = runtime.packages();
    packages.push(&declaration);
    let importer = ModulePath::from(importer);
    let (tree, _) = crate::SyntaxTree::parse(source, FileId(0)).unwrap();
    crate::compile_thread::run("dia006-test", || {
        crate::typechecker::infer::infer_script_structured(
            source,
            "main",
            &tree,
            &packages,
            &[],
            Some(crate::typechecker::infer::TestModules {
                importer: &importer,
                owner,
                modules: &test_modules,
            }),
            crate::features::Features::ALL,
        )
    })
    .unwrap()
    .unwrap()
    .1
}

/// The helps of each diagnostic of `code` in `diagnostics`, as `[kind]
/// text`.
fn helps_of(diagnostics: &[Diagnostic], code: &str) -> Vec<Vec<String>> {
    diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.code.to_string() == code)
        .map(|diagnostic| {
            diagnostic
                .help
                .iter()
                .map(|help| format!("[{}] {}", help.kind(), help.text()))
                .collect()
        })
        .collect()
}

/// The helps of the one diagnostic of `code` in `diagnostics`.
fn one_of(diagnostics: &[Diagnostic], code: &str) -> Vec<String> {
    let mut all = helps_of(diagnostics, code);
    assert_eq!(all.len(), 1, "one {code}: {diagnostics:?}");
    all.pop().unwrap()
}

/// The helps of the one diagnostic of `code` in the script `source`.
fn one(source: &str, code: &str) -> Vec<String> {
    one_of(&structured(source), code)
}

/// The structured helps of the one diagnostic of `code` in `diagnostics`.
fn one_help(diagnostics: Vec<Diagnostic>, code: &str) -> Vec<Help> {
    let mut found: Vec<Diagnostic> = diagnostics
        .into_iter()
        .filter(|diagnostic| diagnostic.code.to_string() == code)
        .collect();
    assert_eq!(found.len(), 1, "one {code}: {found:?}");
    found.pop().unwrap().help
}

fn has(helps: &[String], kind: &str, text: &str) -> bool {
    let prefix = format!("[{kind}] ");
    helps
        .iter()
        .any(|help| help.starts_with(&prefix) && help.contains(text))
}

/// The runtime's `submilli:uuid` declaration renamed `name`, with a value
/// keyed `default` (its module exports it, I-039) when `default` is set.
pub(super) fn uuid_package(name: &str, default: bool) -> PackageDeclaration {
    let json = include_str!("../../declarations/stdlib/14-submilli-uuid.json")
        .replace("submilli:uuid", name);
    let mut declaration: PackageDeclaration = serde_json::from_str(&json).unwrap();
    if default {
        let v4 = declaration.values.get("v4").unwrap().clone();
        declaration.values.insert("default".to_string(), v4);
    }
    declaration
}

// ---------------------------------------------------------------------
// Unknown exports
// ---------------------------------------------------------------------

#[test]
fn an_unknown_export_lists_the_exports_with_the_near_miss_and_its_declaration() {
    let helps = one("import { v4x } from \"submilli:uuid\";\n", "TS2305");
    assert_eq!(
        helps,
        [
            "[did_you_mean] did you mean `v4`?",
            "[candidates] exports: v4, v7, validate",
            "[declaration] function v4(): string;",
        ]
    );
    // No near miss: the list alone, no declaration.
    let helps = one("import { zzzzzz } from \"submilli:uuid\";\n", "TS2305");
    assert_eq!(helps, ["[candidates] exports: v4, v7, validate"]);
    // A re-export of a package's name too.
    let helps = one("export { v4x } from \"submilli:uuid\";\n", "TS2305");
    // The pin's suggestion (TS2724) is the near miss.
    let helps_pins = one("import { valdate } from \"submilli:uuid\";\n", "TS2724");
    assert_eq!(
        helps_pins.first().map(String::as_str),
        Some("[did_you_mean] did you mean `validate`?")
    );
    assert!(
        has(&helps, "candidates", "exports: v4, v7, validate"),
        "{helps:?}"
    );
}

#[test]
fn a_node_fs_name_is_its_submilli_fs_equivalent() {
    // `readFile`, its `Sync` form, and a name the pin would suggest
    // otherwise.
    for (name, equivalent) in [
        ("readFile", "readText"),
        ("readFileSync", "readText"),
        ("rename", "move"),
        ("readdir", "list"),
    ] {
        let source = format!("import {{ {name} }} from \"submilli:fs\";\n");
        let helps: Vec<String> = structured(&source)
            .iter()
            .flat_map(|diagnostic| {
                diagnostic
                    .help
                    .iter()
                    .map(|help| format!("[{}] {}", help.kind(), help.text()))
            })
            .collect();
        assert_eq!(
            helps.first().map(String::as_str),
            Some(format!("[did_you_mean] did you mean `{equivalent}`?").as_str()),
            "{name}: {helps:?}"
        );
    }
    // Through the module's namespace too (`fs.readFileSync`).
    for (name, equivalent) in [("readFileSync", "readText"), ("rename", "move")] {
        let source = format!("import * as fs from \"submilli:fs\";\nconsole.log(fs.{name});\n");
        let helps: Vec<String> = structured(&source)
            .iter()
            .flat_map(|diagnostic| {
                diagnostic
                    .help
                    .iter()
                    .map(|help| format!("[{}] {}", help.kind(), help.text()))
            })
            .collect();
        assert_eq!(
            helps.first().map(String::as_str),
            Some(format!("[did_you_mean] did you mean `{equivalent}`?").as_str()),
            "{name}: {helps:?}"
        );
    }
    // Not through another module's namespace, even one of a `readText`.
    let found = package_with(
        &[
            (
                "lib",
                "import * as files from \"./files\";\nexport const k = files.readFileSync;\n",
            ),
            (
                "files",
                "export function readText(): string { return \"\"; }\n",
            ),
        ],
        &[],
    );
    for helps in helps_of(&found, "TS2339") {
        assert!(!has(&helps, "did_you_mean", "readText"), "{helps:?}");
    }
    assert_eq!(helps_of(&found, "TS2339").len(), 1, "{found:?}");
    // Not of another package: `readFile` of a package of no `readText`
    // has the runtime's near miss, if any.
    let found = script_with(
        "import { readFile } from \"@acme/ids\";\n",
        &[uuid_package("@acme/ids", false)],
    );
    let helps = one_of(&found, "TS2305");
    assert!(!has(&helps, "did_you_mean", "readText"), "{helps:?}");
}

#[test]
fn a_modules_own_name_is_imported_as_its_namespace() {
    // Alone in its braces: a rewrite of `{ fs }`.
    let source = "import { fs } from \"submilli:fs\";\n";
    let helps = one_help(structured(source), "TS2305");
    let rewrite = helps
        .iter()
        .find_map(|help| match help {
            Help::Rewrite {
                span, replacement, ..
            } => Some((span.start, span.end, replacement.clone())),
            _ => None,
        })
        .unwrap();
    assert_eq!(rewrite, (7, 13, "* as fs".to_string()), "{helps:?}");
    // With another name, a default import, an alias or `type`: a note.
    // The note writes the declaration's own form.
    for (source, form) in [
        (
            "import { fs, readText } from \"submilli:fs\";\n",
            "import * as fs",
        ),
        (
            "import { fs as files } from \"submilli:fs\";\n",
            "import * as files",
        ),
        (
            "import type { fs } from \"submilli:fs\";\n",
            "import type * as fs",
        ),
        (
            "import { type fs } from \"submilli:fs\";\n",
            "import type * as fs",
        ),
        ("export { fs } from \"submilli:fs\";\n", "export * as fs"),
        (
            "export { fs as files } from \"submilli:fs\";\n",
            "export * as files",
        ),
        (
            "export type { fs } from \"submilli:fs\";\n",
            "export type * as fs",
        ),
        (
            "export { fs as \"x-y\" } from \"submilli:fs\";\n",
            "export * as \"x-y\"",
        ),
    ] {
        let found = structured(source);
        let helps = one_of(&found, "TS2305");
        assert!(
            has(
                &helps,
                "note",
                &format!("import it as a namespace: `{form} from \"submilli:fs\";`")
            ),
            "{source}: {helps:?}"
        );
        assert!(!has(&helps, "rewrite", ""), "{source}: {helps:?}");
    }
    // A name that is not the module's: none.
    let helps = one("import { files } from \"submilli:fs\";\n", "TS2305");
    assert!(!has(&helps, "note", "namespace"), "{helps:?}");
}

#[test]
fn a_default_import_suggestion_is_answered_for_a_package() {
    let found = script_with(
        "import { nope } from \"@acme/ids\";\n",
        &[uuid_package("@acme/ids", true)],
    );
    let helps = one_of(&found, "TS2614");
    assert!(
        has(
            &helps,
            "note",
            "in Submilli, `import nope from \"@acme/ids\"` binds the package's namespace, not a default export"
        ),
        "{helps:?}"
    );
    // A relative module's default export is TypeScript's: no note.
    let found = package_with(
        &[
            (
                "lib",
                "import { nope } from \"./m\";\nexport const k = nope;\n",
            ),
            (
                "m",
                "const d = 1;\nexport default d;\nexport const e = 2;\n",
            ),
        ],
        &[],
    );
    let helps = one_of(&found, "TS2614");
    assert!(
        !has(&helps, "note", "binds the package's namespace"),
        "{helps:?}"
    );
}

#[test]
fn a_namespaces_member_named_in_a_type_lists_its_types() {
    // `Now` is a namespace (it may be the left of a type's name);
    // `Temporal`'s values that are no types are left out.
    let helps = one("type X = Temporal.Instnt;\n", "TS2724");
    assert_eq!(
        helps.first().map(String::as_str),
        Some("[did_you_mean] did you mean `Instant`?")
    );
    assert!(has(&helps, "candidates", "Now"), "{helps:?}");
    assert!(
        has(&helps, "declaration", "interface Temporal.Instant {"),
        "{helps:?}"
    );
    let helps = one("type X = Temporal.Zzzzzzzz;\n", "TS2694");
    assert!(has(&helps, "candidates", "Instant"), "{helps:?}");
    assert!(
        !helps.iter().any(|help| help.starts_with("[did_you_mean]")),
        "{helps:?}"
    );
    // An enum's member as a type: the members.
    let helps = one(
        "enum Direction { Up, Down }\ntype T = Direction.Sideways;\n",
        "TS2694",
    );
    assert_eq!(helps, ["[candidates] exports: Down, Up"]);
    let helps = one(
        "enum Direction { Up, Down }\ntype T = Direction.Dwn;\n",
        "TS2694",
    );
    assert_eq!(
        helps,
        [
            "[did_you_mean] did you mean `Down`?",
            "[candidates] exports: Down, Up"
        ]
    );
    // An `import X = N.v`'s reference names a value too: every export.
    let helps = one(
        "namespace N { export const alpha = 1; export interface Beta {} }\nimport X = N.zz;\nconsole.log(X);\n",
        "TS2694",
    );
    assert_eq!(helps, ["[candidates] exports: Beta, alpha"]);
    // The left of another name is a namespace: only namespaces.
    let helps = one(
        "namespace N { export const alpha = 1; export namespace Inner { export type T = 1; } }\ntype T = N.Zz.T;\n",
        "TS2694",
    );
    assert_eq!(helps, ["[candidates] exports: Inner"]);
    // A namespace import's type.
    let helps = one(
        "import * as fs from \"submilli:fs\";\ntype T = fs.Inf;\n",
        "TS2724",
    );
    assert!(has(&helps, "did_you_mean", "`Info`"), "{helps:?}");
    assert!(!has(&helps, "candidates", "readText"), "{helps:?}");
}

#[test]
fn a_name_a_module_declares_unexported_is_exported() {
    // One declaration: a rewrite at the declaration of the other module.
    let found = package_with(
        &[
            ("lib", "import { x } from \"./a\";\nexport const y = x;\n"),
            ("a", "/** The x. */\nconst x = 1;\nexport const z = 2;\n"),
        ],
        &[],
    );
    let helps = one_help(found, "TS2459");
    let rewrite = helps
        .iter()
        .find_map(|help| match help {
            Help::Rewrite {
                span, replacement, ..
            } => Some((span.file, span.start, replacement.clone())),
            _ => None,
        })
        .unwrap();
    // After the doc comment, which stays the declaration's.
    assert_eq!(rewrite, (FileId(1), 14, "export ".to_string()), "{helps:?}");
    assert!(
        !helps
            .iter()
            .any(|help| matches!(help, Help::DidYouMean { .. })),
        "{helps:?}"
    );
    // Each kind of declaration statement.
    for declared in [
        "function x(): number { return 1; }",
        "class x {}",
        "interface x { a: number }",
        "type x = number;",
        "enum x { A }",
        "let x = 1;",
    ] {
        let found = package_with(
            &[
                (
                    "lib",
                    "import { x } from \"./a\";\nexport type Y = typeof x;\n",
                ),
                ("a", &format!("{declared}\nexport const z = 2;\n")),
            ],
            &[],
        );
        let helps = helps_of(&found, "TS2459");
        assert!(
            helps
                .iter()
                .flatten()
                .any(|help| help.starts_with("[rewrite]")),
            "{declared}: {found:?}"
        );
    }
    // A statement of two declarations, or an import's local: a note.
    for declared in [
        "const x = 1, w = 2;",
        "import { v4 as x } from \"submilli:uuid\";",
    ] {
        let found = package_with(
            &[
                ("lib", "import { x } from \"./a\";\nexport const y = x;\n"),
                ("a", &format!("{declared}\nexport const z = 2;\n")),
            ],
            &[],
        );
        let helps = one_of(&found, "TS2459");
        assert!(
            has(
                &helps,
                "note",
                "add `export` to `x` in `./a` to make it importable"
            ),
            "{declared}: {helps:?}"
        );
    }
    // TS2460: the name it is exported as.
    let found = package_with(
        &[
            ("lib", "import { x } from \"./a\";\nexport const y = x;\n"),
            ("a", "const x = 1;\nexport { x as ex };\n"),
        ],
        &[],
    );
    let helps = one_of(&found, "TS2460");
    assert_eq!(
        helps.first().map(String::as_str),
        Some("[did_you_mean] did you mean `ex`?"),
        "{helps:?}"
    );
}

#[test]
fn a_modules_namespace_member_shows_the_near_misss_declaration() {
    // The runtime's "module declarations" of `fs.readTex`.
    let helps = one(
        "import fs from \"submilli:fs\";\nfs.readTex(\"/x\");\n",
        "TS2551",
    );
    assert!(
        has(
            &helps,
            "declaration",
            "function readText(path: string): string;"
        ),
        "{helps:?}"
    );
    // Not of an object's member.
    let helps = one(
        "const o = { readText(p: string): string { return p; } };\no.readTex(\"/x\");\n",
        "TS2551",
    );
    assert!(
        !has(&helps, "declaration", "function readText"),
        "{helps:?}"
    );
}

// ---------------------------------------------------------------------
// Unknown packages and modules
// ---------------------------------------------------------------------

#[test]
fn a_relative_import_of_a_script_says_it_has_no_other_module() {
    let helps = one("import { x } from \"./util\";\n", "TS2307");
    assert_eq!(helps.len(), 1);
    assert!(
        has(
            &helps,
            "note",
            "this package has no sibling modules: `./util`"
        ),
        "{helps:?}"
    );
    let helps = one("import { x } from \"../x\";\n", "TS2307");
    assert!(
        has(
            &helps,
            "note",
            "`../x` climbs above the package's top-level module"
        ),
        "{helps:?}"
    );
}

#[test]
fn an_unknown_package_lists_the_loaded_packages() {
    let helps = one("import { x } from \"@nope/pkg\";\n", "TS2307");
    assert!(has(&helps, "candidates", "submilli:uuid"), "{helps:?}");
    assert!(
        !helps.iter().any(|help| help.starts_with("[did_you_mean]")),
        "{helps:?}"
    );
    assert!(
        has(
            &helps,
            "note",
            "the packages listed are those loaded for this compilation, not the full catalog"
        ),
        "{helps:?}"
    );
    // A package of the name's last segment (`node:fs`), or the nearest.
    for (specifier, near) in [
        ("node:fs", "submilli:fs"),
        ("submilli:uid", "submilli:uuid"),
        ("uuid", "submilli:uuid"),
    ] {
        let found = structured(&format!("import {{ x }} from \"{specifier}\";\n"));
        let helps: Vec<String> = found
            .iter()
            .flat_map(|diagnostic| {
                diagnostic
                    .help
                    .iter()
                    .map(|help| format!("[{}] {}", help.kind(), help.text()))
            })
            .collect();
        assert!(
            has(&helps, "did_you_mean", &format!("`{near}`")),
            "{specifier}: {helps:?}"
        );
    }
    // The pin's TS2591 for a Node.js module's name is answered.
    let helps = one("import { readFileSync } from \"fs\";\n", "TS2591");
    assert!(has(&helps, "did_you_mean", "`submilli:fs`"), "{helps:?}");
    assert!(
        has(&helps, "note", "Submilli has no Node.js modules"),
        "{helps:?}"
    );
    // An `@types` package: TS6137's note.
    let helps = one("import { x } from \"@types/node\";\n", "TS6137");
    assert!(
        has(&helps, "note", "Submilli has no `@types` packages"),
        "{helps:?}"
    );
}

#[test]
fn each_package_the_runtime_explains_says_why() {
    for (specifier, why) in [
        ("@mcp/github", "MCP server `github` is unavailable"),
        (
            "@tools",
            "`@tools` is unavailable: this session offers no application tools",
        ),
        ("temporal", "`Temporal` is built in: remove the import"),
        ("submilli:test", "only available to test files"),
        (
            "submilli:functions",
            "only available to functions compiled into `@functions`",
        ),
        (
            "@functions",
            "`@functions` is only available to a program when the harness provides functions",
        ),
        ("@functions/a", "package `@functions/a` is not available"),
        ("submilli:agents", "not available in this harness"),
        ("submilli:skills", "not available in this harness"),
    ] {
        let helps = one(&format!("import {{ x }} from \"{specifier}\";\n"), "TS2307");
        assert!(has(&helps, "note", why), "{specifier}: {helps:?}");
        assert!(
            !has(&helps, "note", "not the full catalog"),
            "{specifier}: {helps:?}"
        );
    }
    // The prelude, which no program imports: the note alone, no near miss.
    let helps = one(
        "import * as P from \"submilli:prelude\";\nconsole.log(P);\n",
        "TS2307",
    );
    assert_eq!(
        helps,
        [
            "[note] `submilli:prelude` is no module a program imports: the prelude's names are in scope in every module, so remove the import and use them directly"
        ]
    );
    // No MCP server loaded: the runtime's note; one loaded: the list.
    let helps = one("import { x } from \"@mcp/github\";\n", "TS2307");
    assert!(
        has(&helps, "note", "no MCP servers are currently available"),
        "{helps:?}"
    );
    let found = script_with(
        "import { x } from \"@mcp/githb\";\n",
        &[uuid_package("@mcp/github", false)],
    );
    let helps = one_of(&found, "TS2307");
    assert!(
        has(&helps, "candidates", "packages: @mcp/github"),
        "{helps:?}"
    );
    assert!(!has(&helps, "note", "no MCP servers"), "{helps:?}");
    // A prelude namespace by a named import of its name, under an alias
    // (no-op imports are forgiven, row `prelude-import-noop`); not by a
    // namespace import of another name.
    let helps = one("import { Math as M } from \"maths\";\n", "TS2307");
    assert!(has(&helps, "note", "`Math` is built in"), "{helps:?}");
    let helps = one("import * as M from \"maths\";\n", "TS2307");
    assert!(!has(&helps, "note", "built in"), "{helps:?}");
    let helps = one("import M, { Math } from \"maths\";\n", "TS2307");
    assert!(!has(&helps, "note", "built in"), "{helps:?}");
    // An export declaration imports nothing: no prelude import.
    let helps = one("export { Math } from \"maths\";\n", "TS2307");
    assert!(!has(&helps, "note", "built in"), "{helps:?}");
    assert!(has(&helps, "note", "not the full catalog"), "{helps:?}");
}

#[test]
fn a_relative_import_of_a_package_lists_its_modules() {
    let found = package_with(
        &[
            (
                "lib",
                "import { x } from \"./utl/strings\";\nexport const y = x;\n",
            ),
            ("util/strings", "export const x = 1;\n"),
            (
                "util/numbers",
                "import { x } from \"./stringz\";\nexport const n = x;\n",
            ),
            ("other", "export const o = 1;\n"),
        ],
        &[],
    );
    let all = helps_of(&found, "TS2307");
    assert_eq!(all.len(), 2, "{found:?}");
    // From the root: by `./`.
    assert_eq!(all[0][0], "[did_you_mean] did you mean `./util/strings`?");
    assert!(
        has(&all[0], "candidates", "modules: ./util/strings"),
        "{:?}",
        all[0]
    );
    // From a nested module: by `../` and `./`.
    assert!(has(&all[1], "did_you_mean", "`./strings`"), "{:?}", all[1]);
    assert!(has(&all[1], "candidates", "../other"), "{:?}", all[1]);
    // A `..` past the root.
    let found = package_with(
        &[
            ("lib", "import { x } from \"../up\";\nexport const y = x;\n"),
            ("a", "export const x = 1;\n"),
        ],
        &[],
    );
    let helps = one_of(&found, "TS2307");
    assert_eq!(helps.len(), 1);
    assert!(
        has(&helps, "note", "`../up` climbs above the package root"),
        "{helps:?}"
    );
}

#[test]
fn a_relative_specifier_names_a_module_from_its_importer() {
    let at = |importer: &str, target: &str| {
        super::packages::relative_specifier(&ModulePath::from(importer), &ModulePath::from(target))
    };
    assert_eq!(at("lib", "a"), "./a");
    assert_eq!(at("lib", "util/a"), "./util/a");
    assert_eq!(at("util/a", "util/b"), "./b");
    assert_eq!(at("util/a", "lib"), "../lib");
    assert_eq!(at("a/b/c", "a/x/y"), "../x/y");
    assert_eq!(at("a/x", "a"), "../a");
}

// ---------------------------------------------------------------------
// The renderer's names in messages
// ---------------------------------------------------------------------

#[test]
fn a_message_naming_a_hidden_declaration_names_the_package() {
    // A class a package exports as a type alone (CD-039).
    let (diagnostics, hid) = package_named(
        "@test/hid",
        &[(
            "lib",
            "class Hidden {}\nexport function make(): Hidden { return new Hidden(); }\nexport type { Hidden };\n",
        )],
        &[],
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let found = script_with(
        "import { make } from \"@test/hid\";\nconst n: number = make();\n",
        &[hid.unwrap()],
    );
    let helps = one_of(&found, "TS2322");
    assert!(
        has(
            &helps,
            "note",
            "is the compiler's name for `Hidden`, declared by the package `@test/hid`, which exports it as a type only"
        ),
        "{found:?}"
    );
}

#[test]
fn a_callers_own_declaration_of_a_hidden_name_gets_no_note() {
    let (_, hid) = package_named(
        "@test/hid",
        &[(
            "lib",
            "class Hidden {}\nexport function make(): Hidden { return new Hidden(); }\nexport type { Hidden };\n",
        )],
        &[],
    );
    let hid = hid.unwrap();
    let found = script_with(
        "import { make } from \"@test/hid\";\nconst n: number = make();\n",
        std::slice::from_ref(&hid),
    );
    // The renderer's name of `Hidden`, as the message gives it.
    let message = &found
        .iter()
        .find(|diagnostic| diagnostic.code.to_string() == "TS2322")
        .unwrap()
        .message;
    let start = message.find("__submilli_hidden_").unwrap();
    let length = message[start..]
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(message.len() - start);
    let hidden = &message[start..start + length];
    // The caller's own interface of that name, in its module.
    let found = script_with(
        &format!(
            "import {{ make }} from \"@test/hid\";\nconsole.log(make);\ninterface {hidden} {{ a: number }}\ndeclare const q: {hidden};\nconst n: number = q;\n"
        ),
        &[hid],
    );
    assert!(
        found
            .iter()
            .any(|diagnostic| diagnostic.code.to_string() == "TS2322"
                && diagnostic.message.contains(hidden)),
        "{found:?}"
    );
    for helps in helps_of(&found, "TS2322") {
        assert!(!has(&helps, "note", "is the compiler's name"), "{found:?}");
    }
}

#[test]
fn a_message_naming_many_renderer_names_explains_eight() {
    // Nine classes a package exports as types alone, all in one type.
    let classes: String = (0..9).map(|i| format!("class H{i} {{}}\n")).collect();
    let fields: Vec<String> = (0..9).map(|i| format!("p{i}: H{i}")).collect();
    let names: Vec<String> = (0..9).map(|i| format!("H{i}")).collect();
    let lib = format!(
        "{classes}export function make(): {{ {} }} {{ return {{ {} }}; }}\nexport type {{ {} }};\n",
        fields.join("; "),
        (0..9)
            .map(|i| format!("p{i}: new H{i}()"))
            .collect::<Vec<_>>()
            .join(", "),
        names.join(", ")
    );
    let (diagnostics, hid) = package_named("@test/hid9", &[("lib", &lib)], &[]);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let hid = hid.unwrap();
    let found = script_with(
        "import { make } from \"@test/hid9\";\nconst n: number = make();\n",
        std::slice::from_ref(&hid),
    );
    let helps = one_of(&found, "TS2322");
    let notes = helps
        .iter()
        .filter(|help| help.contains("is the compiler's name for"))
        .count();
    assert_eq!(notes, 8, "{found:?}");
    // The caller's own names of the reserved form take none of the eight.
    let interfaces: String = (0..8)
        .map(|i| format!("interface __submilli_q{i} {{ a: number }}\n"))
        .collect();
    let members: String = (0..8).map(|i| format!("q{i}: __submilli_q{i}; ")).collect();
    let found = script_with(
        &format!(
            "import {{ make }} from \"@test/hid9\";\n{interfaces}declare const v: {{ {members}h: ReturnType<typeof make>[\"p0\"] }};\nconst n: number = v;\n"
        ),
        &[hid],
    );
    let message = &found
        .iter()
        .find(|diagnostic| diagnostic.code.to_string() == "TS2322")
        .unwrap()
        .message;
    let q7 = message.find("__submilli_q7").unwrap();
    assert!(
        message.find("__submilli_hidden_").unwrap() > q7,
        "{message}"
    );
    let helps = one_of(&found, "TS2322");
    assert!(
        helps
            .iter()
            .any(|help| help.contains("is the compiler's name for `H0`")),
        "{found:?}"
    );
}

#[test]
fn a_message_naming_a_modules_program_path_names_the_module() {
    let found = package_with(
        &[
            (
                "lib",
                "import * as m from \"./A\";\nconst q: number = m;\nexport const k = q;\n",
            ),
            ("a", "export const x = 1;\n"),
            ("A", "export const y = 1;\n"),
        ],
        &[],
    );
    let helps = one_of(&found, "TS2322");
    assert_eq!(
        helps,
        ["[note] `/__submilli_modules/2` is the compiler's path of this package's module `A`"]
    );
}

#[test]
fn a_message_naming_no_renderers_name_gets_no_note() {
    let helps = one("const n: number = \"a\";\n", "TS2322");
    assert!(is_advice(&helps, 2322), "{helps:?}");
}

#[test]
fn a_message_naming_a_placeholder_names_the_type_it_stands_for() {
    // `v4` returns a type of a package this compilation does not load.
    let mut u = uuid_package("@acme/u", false);
    let json = serde_json::to_string(&u.values.get("v4").unwrap().clone())
        .unwrap()
        .replace(
            "\"ret\":\"String\"",
            "\"ret\":{\"InterfaceRef\":{\"mangled\":\"@acme/units#Unit\",\"package\":\"@acme/units\",\"name\":\"Unit\",\"args\":[]}}",
        );
    u.values
        .insert("v4".to_string(), serde_json::from_str(&json).unwrap());
    let found = script_with(
        "import { v4 } from \"@acme/u\";\nconst n: number = v4();\n",
        &[u],
    );
    let helps = one_of(&found, "TS2322");
    assert!(
        has(
            &helps,
            "note",
            "stands for `Unit` of `@acme/units`, a type no package of this compilation declares"
        ),
        "{found:?}"
    );
}

#[test]
fn a_placeholders_type_of_escaped_segments_is_named_as_the_source_writes_it() {
    let mut u = uuid_package("@acme/u", false);
    let json = serde_json::to_string(&u.values.get("v4").unwrap().clone())
        .unwrap()
        .replace(
            "\"ret\":\"String\"",
            "\"ret\":{\"InterfaceRef\":{\"mangled\":\"@acme/un%23its#Unit%25u1\",\"package\":\"@acme/un#its\",\"name\":\"Unit\",\"args\":[]}}",
        );
    u.values
        .insert("v4".to_string(), serde_json::from_str(&json).unwrap());
    let found = script_with(
        "import { v4 } from \"@acme/u\";\nconst n: number = v4();\n",
        &[u],
    );
    let helps = one_of(&found, "TS2322");
    assert!(
        has(
            &helps,
            "note",
            "stands for `Unit%u1` of `@acme/un#its`, a type no package of this compilation declares"
        ),
        "{found:?}"
    );
}

#[test]
fn an_argument_of_a_parameter_of_a_placeholder_type_names_the_type_it_stands_for() {
    // I-114 (DIA-003): `validate` takes a type of a package this
    // compilation does not load; the pin's TS2345 names its placeholder,
    // and the call's hints name what it stands for, its parameter and the
    // signature.
    let mut u = uuid_package("@acme/u", false);
    let json = serde_json::to_string(&u.values.get("validate").unwrap().clone())
        .unwrap()
        .replace(
            "\"ty\":\"String\"",
            "\"ty\":{\"Array\":{\"InterfaceRef\":{\"mangled\":\"@acme/units#Unit\",\"package\":\"@acme/units\",\"name\":\"Unit\",\"args\":[]}}}",
        );
    u.values
        .insert("validate".to_string(), serde_json::from_str(&json).unwrap());
    let found = script_with(
        "import { validate } from \"@acme/u\";\nconst ok = validate(\"a\".split(\",\"));\n",
        &[u],
    );
    let helps = one_of(&found, "TS2345");
    assert!(
        has(
            &helps,
            "note",
            "stands for `Unit` of `@acme/units`, a type no package of this compilation declares"
        ),
        "{found:?}"
    );
    assert!(
        has(&helps, "note", "parameter `string` of `validate`"),
        "{helps:?}"
    );
    assert!(has(&helps, "signature", "validate("), "{helps:?}");
}

#[test]
fn a_callers_own_name_of_the_reserved_form_gets_no_note() {
    let found = structured(
        "interface __submilli_Q { a: number }\ndeclare const q: __submilli_Q;\nconst n: number = q;\n",
    );
    for helps in helps_of(&found, "TS2322") {
        assert!(!has(&helps, "note", "__submilli_Q"), "{found:?}");
    }
    assert!(
        found
            .iter()
            .any(|diagnostic| diagnostic.message.contains("__submilli_Q")),
        "{found:?}"
    );
}

#[test]
fn a_value_a_package_exports_as_a_type_only_names_the_package() {
    let (diagnostics, imp) = package_named(
        "@test/imp",
        &[
            ("lib", "import type { C } from \"./m\";\nexport { C };\n"),
            ("m", "export class C {}\n"),
        ],
        &[],
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let found = script_with(
        "import { C } from \"@test/imp\";\nnew C();\n",
        &[imp.unwrap()],
    );
    assert_eq!(
        one_of(&found, "TS1362"),
        [
            "[note] `@test/imp` exports `C` as a type only, so its value is not available: use `C` in types, or import the value from a package that exports it"
        ]
    );
    // A package rendered as module files (D-138, a name no ambient
    // module may have): the package of the file.
    let (diagnostics, imp) = package_named(
        "@test/imp*",
        &[
            ("lib", "import type { C } from \"./m\";\nexport { C };\n"),
            ("m", "export class C {}\n"),
        ],
        &[],
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let found = script_with(
        "import { C } from \"@test/imp*\";\nnew C();\n",
        &[imp.unwrap()],
    );
    assert_eq!(
        one_of(&found, "TS1362"),
        [
            "[note] `@test/imp*` exports `C` as a type only, so its value is not available: use `C` in types, or import the value from a package that exports it"
        ]
    );
    // Of a function or a variable, whose type is `typeof` it, but where a
    // type has the name too (INT-214).
    let (diagnostics, values) = package_named(
        "@test/values",
        &[(
            "lib",
            "function f(): number { return 1; }\ninterface M { x: number }\nconst M: M = { x: 1 };\nexport type { f, M };\n",
        )],
        &[],
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let values = values.unwrap();
    for (used, written) in [("f", "typeof f"), ("M", "M")] {
        let found = script_with(
            &format!("import {{ {used} }} from \"@test/values\";\nconsole.log({used});\n"),
            std::slice::from_ref(&values),
        );
        assert_eq!(
            one_of(&found, "TS1362"),
            [format!(
                "[note] `@test/values` exports `{used}` as a type only, so its value is not available: use `{written}` in types, or import the value from a package that exports it"
            )]
        );
    }
    // A caller's own `export type` names no package.
    let found = package_with(
        &[
            (
                "lib",
                "import { C } from \"./a\";\nnew C();\nexport const k = 1;\n",
            ),
            ("a", "class C {}\nexport type { C };\n"),
        ],
        &[],
    );
    assert!(is_advice(&one_of(&found, "TS1362"), 1362), "{found:?}");
}

#[test]
fn an_import_types_qualifier_lists_the_modules_exports() {
    // The check reads `Shapes` of `./m`, not the local `Shapes`: the
    // module's exports, none of the names in scope.
    let found = package_with(
        &[
            (
                "lib",
                "namespace Shapes { export type Square = 1; }\nexport type T = import(\"./m\").Shapes.Zz;\nexport type U = Shapes.Square;\n",
            ),
            ("m", "export namespace Shapes { export type Circle = 1; }\n"),
        ],
        &[],
    );
    assert_eq!(one_of(&found, "TS2694"), ["[candidates] exports: Circle"]);
    // Where the missing name is the left of another name: namespaces.
    let found = package_with(
        &[
            (
                "lib",
                "namespace Shapes { export namespace Local { export type Square = 1; } }\nexport type T = import(\"./m\").Shapes.Zz.Circle;\nexport type U = Shapes.Local.Square;\n",
            ),
            (
                "m",
                "export namespace Shapes { export type Circle = 1; export namespace Inner { export type Circle = 1; } }\n",
            ),
        ],
        &[],
    );
    assert_eq!(one_of(&found, "TS2694"), ["[candidates] exports: Inner"]);
    // The bare qualifier: the module's types; under `typeof`, its values.
    let m = (
        "m",
        "export interface Alpha {}\nexport const alphb = 1;\nexport const value = 2;\nexport const obj = { alpha: 1, beta: 2 };\nexport namespace NS { export const vv = 1; export type TT = 1; }\n",
    );
    let helps_at = |lib: &str| -> Vec<String> {
        let found = package_with(&[("lib", lib), m], &[]);
        let helps = all_helps(&found, "TS2694");
        assert_eq!(helps_of(&found, "TS2694").len(), 1, "{found:?}");
        helps
    };
    let helps = helps_at("export type T = import(\"./m\").Alphy;\n");
    assert!(has(&helps, "did_you_mean", "`Alpha`"), "{helps:?}");
    assert!(has(&helps, "candidates", "exports: Alpha"), "{helps:?}");
    assert!(
        !helps.iter().any(|help| help.contains("value")),
        "{helps:?}"
    );
    let helps = helps_at("export type T = typeof import(\"./m\").valu;\n");
    assert!(has(&helps, "did_you_mean", "`value`"), "{helps:?}");
    assert!(
        !helps.iter().any(|help| help.contains("Alpha")),
        "{helps:?}"
    );
    // Under `typeof`, a value's properties after it (as the check reads
    // each name a property of the type before), and a namespace's.
    let helps = helps_at("export type T = typeof import(\"./m\").obj.alpah;\n");
    assert!(has(&helps, "did_you_mean", "`alpha`"), "{helps:?}");
    assert!(has(&helps, "candidates", "alpha, beta"), "{helps:?}");
    let helps = helps_at("export type T = typeof import(\"./m\").NS.v;\n");
    assert!(has(&helps, "did_you_mean", "`vv`"), "{helps:?}");
    // The first name of two: a namespace among the exports; under
    // `typeof`, a property of the module's type.
    let helps = helps_at("export type T = import(\"./m\").Nope.Zz;\n");
    assert_eq!(helps, ["[candidates] exports: NS"]);
    let helps = helps_at("export type T = typeof import(\"./m\").ob.alpha;\n");
    assert!(has(&helps, "did_you_mean", "`obj`"), "{helps:?}");
    // A module's `default` is a property `typeof` may name, not an
    // import's name: listed there only.
    let d = ("d", "export default 1;\nexport const other = 2;\n");
    let found = package_with(
        &[
            ("lib", "export type T = typeof import(\"./d\").defaulx;\n"),
            d,
        ],
        &[],
    );
    let helps = all_helps(&found, "TS2694");
    assert!(has(&helps, "did_you_mean", "`default`"), "{found:?}");
    let found = package_with(
        &[
            (
                "lib",
                "import { defaulx } from \"./d\";\nexport const k = defaulx;\n",
            ),
            d,
        ],
        &[],
    );
    let mut helps = all_helps(&found, "TS2305");
    helps.extend(all_helps(&found, "TS2614"));
    assert!(has(&helps, "candidates", "other"), "{found:?}");
    assert!(
        !helps.iter().any(|help| help.contains("default")),
        "{found:?}"
    );
}

// ---------------------------------------------------------------------
// A destructuring assignment's members (I-739)
// ---------------------------------------------------------------------

#[test]
fn a_destructuring_assignments_key_lists_the_assigned_values_members() {
    for source in [
        // Shorthand.
        "let zz = 0;\n({ zz } = { alpha: 1 });\n",
        // Nested in an outer pattern's property.
        "let y = 0;\n({ a: { zz: y } } = { a: { alpha: 1 } });\n",
        // Nested under a literal key.
        "let y = 0;\n({ \"a\": { zz: y } } = { a: { alpha: 1 } });\n",
        // Nested under a computed literal key.
        "let y = 0;\n({ [\"a\"]: { zz: y } } = { a: { alpha: 1 } });\n",
        // Nested with a default: the pattern reads `a`'s type, less
        // `undefined`, not the default's.
        "declare const v: { a?: { alpha: number } };\nlet y = 0;\n({ a: { zz: y } = { zz: 1 } } = v);\n",
        // An assignment in a property of a literal that is no pattern:
        // the assigned value's own members.
        "let y = 0;\nconst o = { a: { zz: y } = { alpha: 1 } };\nconsole.log(o);\n",
    ] {
        assert_eq!(
            one(source, "TS2339"),
            ["[candidates] members: alpha"],
            "{source}"
        );
    }
    // A parenthesized pattern is no target (the pin's TS2364): no
    // member of it is missing.
    let found = structured("let y = 0;\n({ a: ({ zz: y }) } = { a: { alpha: 1 } });\n");
    assert!(helps_of(&found, "TS2339").is_empty(), "{found:?}");
    // An object literal that is no assignment's target is no pattern:
    // its key reads nothing; the pin's TS2353 has the excess field's
    // hints (DIA-003), no member hint of a pattern.
    assert_eq!(
        helps_of(
            &structured("const o: { alpha: number } = { zz: 1 };\nconsole.log(o);\n"),
            "TS2353",
        ),
        [[
            "[rewrite] remove `zz`: remove it",
            "[candidates] members: alpha",
            "[field_diff] missing: `alpha: number`"
        ]]
    );
}

#[test]
fn a_pattern_under_a_default_lists_the_members_of_the_type_its_message_names() {
    // The pin reads `{ alphy: y }` from `a`'s type and from the
    // default's, and reports `alphy` missing from each, at one node.
    let found = structured(
        "const v = { a: { alpha: 1, beta: 2 } };\nlet y = 0;\n({ a: { alphy: y } = { delta: 4 } } = v);\n",
    );
    let mut by_type: Vec<(String, Vec<String>)> = found
        .iter()
        .filter(|diagnostic| diagnostic.code.to_string() == "TS2339")
        .map(|diagnostic| {
            (
                diagnostic.message.clone(),
                diagnostic
                    .help
                    .iter()
                    .map(|help| format!("[{}] {}", help.kind(), help.text()))
                    .collect(),
            )
        })
        .collect();
    by_type.sort();
    assert_eq!(by_type.len(), 2, "{found:?}");
    assert!(by_type[0].0.contains("alpha: number"), "{by_type:?}");
    assert_eq!(
        by_type[0].1,
        [
            "[did_you_mean] did you mean `alpha`?",
            "[candidates] members: alpha, beta"
        ]
    );
    assert!(by_type[1].0.contains("delta: number"), "{by_type:?}");
    assert_eq!(by_type[1].1, ["[candidates] members: delta"]);
    // A pattern inside the defaulted one: the inner property of each.
    let by_type = helps_by_message(
        "let y = 0;\n({ a: { b: { zz: y } } = { b: { gamma: 1 } } } = { a: { b: { alpha: 1 } } });\n",
    );
    assert_eq!(
        by_type,
        [
            (
                "Property 'zz' does not exist on type '{ alpha: number; }'.".to_string(),
                vec!["[candidates] members: alpha".to_string()]
            ),
            (
                "Property 'zz' does not exist on type '{ gamma: number; }'.".to_string(),
                vec!["[candidates] members: gamma".to_string()]
            ),
        ]
    );
    // A default of `undefined`: the outer property's type less
    // `undefined` all the same (`strictNullChecks`), and `undefined`,
    // which has no members.
    let by_type =
        helps_by_message("let y = 0;\n({ a: { zz: y } = undefined } = { a: { alpha: 1 } });\n");
    assert_eq!(
        by_type,
        [
            (
                "Property 'zz' does not exist on type 'undefined'.".to_string(),
                vec!["[note] read a member the type declares, or narrow the value to a type that has `zz` first".to_string()]
            ),
            (
                "Property 'zz' does not exist on type '{ alpha: number; }'.".to_string(),
                vec!["[candidates] members: alpha".to_string()]
            ),
        ]
    );
}

/// The TS2339s of the script `source`, each message with its helps, in
/// message order.
fn helps_by_message(source: &str) -> Vec<(String, Vec<String>)> {
    let mut found: Vec<(String, Vec<String>)> = structured(source)
        .iter()
        .filter(|diagnostic| diagnostic.code.to_string() == "TS2339")
        .map(|diagnostic| {
            (
                diagnostic.message.clone(),
                diagnostic
                    .help
                    .iter()
                    .map(|help| format!("[{}] {}", help.kind(), help.text()))
                    .collect(),
            )
        })
        .collect();
    found.sort();
    found
}

#[test]
fn a_pattern_under_many_defaults_is_read_from_at_most_eight_types() {
    // `{ zz: y }` under 9 nested defaults, each of its own member
    // `member<i>`: the check reads it from 10 types. The hint keeps the
    // outer value's and the 7 outermost defaults'; a message naming
    // another gets the outer value's members.
    let levels = 9;
    let nested = |depth: usize, inner: &str| {
        format!("{}{inner}{}", "{ a: ".repeat(depth), " }".repeat(depth))
    };
    let mut pattern = "{ zz: y }".to_string();
    for i in 0..levels {
        pattern = format!(
            "{{ a: {pattern} = {} }}",
            nested(i, &format!("{{ member{i}: 1 }}"))
        );
    }
    let value = nested(levels, "{ alpha: 1 }");
    let source = format!("let y = 0;\n({pattern} = {value});\n");
    let found = structured(&source);
    let mut own = 0;
    let mut fallback = 0;
    for diagnostic in &found {
        if diagnostic.code.to_string() != "TS2339" {
            continue;
        }
        let helps: Vec<String> = diagnostic
            .help
            .iter()
            .map(|help| format!("[{}] {}", help.kind(), help.text()))
            .collect();
        let member = (0..levels)
            .map(|i| format!("member{i}"))
            .chain(std::iter::once("alpha".to_string()))
            .find(|member| diagnostic.message.contains(&format!("{member}: number")))
            .unwrap();
        if helps == [format!("[candidates] members: {member}")] {
            own += 1;
        } else {
            assert_eq!(helps, ["[candidates] members: alpha"], "{diagnostic:?}");
            fallback += 1;
        }
    }
    assert_eq!((own, fallback), (8, levels + 1 - 8), "{found:?}");
}

#[test]
fn a_destructuring_assignment_nested_past_the_bound_gets_no_members() {
    // 33 levels of `{ a: … }` around the missing key, one past the
    // walk's bound of 32: the hint stops, the check does not.
    let depth = 33;
    let pattern = format!("{}{{ zz: y }}{}", "{ a: ".repeat(depth), " }".repeat(depth));
    let value = format!(
        "{}{{ alpha: 1 }}{}",
        "{ a: ".repeat(depth),
        " }".repeat(depth)
    );
    let source = format!("let y = 0;\n({pattern} = {value});\n");
    assert!(is_advice(&one(&source, "TS2339"), 2339), "{source}");
    // At the bound it lists them.
    let depth = 32;
    let pattern = format!("{}{{ zz: y }}{}", "{ a: ".repeat(depth), " }".repeat(depth));
    let value = format!(
        "{}{{ alpha: 1 }}{}",
        "{ a: ".repeat(depth),
        " }".repeat(depth)
    );
    let source = format!("let y = 0;\n({pattern} = {value});\n");
    assert_eq!(one(&source, "TS2339"), ["[candidates] members: alpha"]);
}

// ---------------------------------------------------------------------
// Bounded work
// ---------------------------------------------------------------------

/// Whether `elapsed` is within three times the check's own `control`
/// time and 300 ms, so that the machine's load scales both.
fn within(elapsed: std::time::Duration, control: std::time::Duration) -> bool {
    elapsed
        < control
            .saturating_mul(3)
            .saturating_add(std::time::Duration::from_millis(300))
}

#[test]
fn many_unknown_exports_of_a_wide_module_are_charged() {
    // 3,000 names a module of 5,000 exports lacks: each lists the
    // exports, so the budget runs out and the last get none. Timed
    // against the check alone (the same package, no hint).
    let big: String = (0..5000)
        .map(|i| format!("export const e{i} = 0;\n"))
        .collect();
    let lib: String = (0..3000)
        .map(|i| format!("import {{ zz{i} }} from \"./big\";\n"))
        .chain(std::iter::once("export const k = 1;\n".to_string()))
        .collect();
    let started = std::time::Instant::now();
    assert_eq!(package_alone(&[("lib", &lib), ("big", &big)]), 3000);
    let control = started.elapsed();
    let started = std::time::Instant::now();
    let found = package_with(&[("lib", &lib), ("big", &big)], &[]);
    let elapsed = started.elapsed();
    let all = helps_of(&found, "TS2305");
    assert_eq!(all.len(), 3000);
    assert!(!all[0].is_empty());
    assert!(all[2999].is_empty(), "{:?}", all[2999]);
    assert!(
        within(elapsed, control),
        "{elapsed:?} against the check's {control:?}"
    );
}

#[test]
fn many_missing_modules_of_a_wide_package_are_charged() {
    // 3,000 relative imports that name none of 2,000 modules: each ranks
    // the modules, so the budget runs out and the last get none. Timed
    // against the check alone (the same package, no hint).
    let lib: String = (0..3000)
        .map(|i| format!("import {{ x as x{i} }} from \"./zz{i}\";\n"))
        .chain(std::iter::once("export const k = 1;\n".to_string()))
        .collect();
    let others: Vec<(String, String)> = (0..2000)
        .map(|i| (format!("m{i}"), "export const x = 1;\n".to_string()))
        .collect();
    let modules: Vec<(&str, &str)> = std::iter::once(("lib", lib.as_str()))
        .chain(
            others
                .iter()
                .map(|(path, text)| (path.as_str(), text.as_str())),
        )
        .collect();
    let started = std::time::Instant::now();
    assert_eq!(package_alone(&modules), 3000);
    let control = started.elapsed();
    let started = std::time::Instant::now();
    let found = package_with(&modules, &[]);
    let elapsed = started.elapsed();
    let all = helps_of(&found, "TS2307");
    assert_eq!(all.len(), 3000);
    assert!(!all[0].is_empty());
    assert!(all[2999].is_empty(), "{:?}", all[2999]);
    assert!(
        within(elapsed, control),
        "{elapsed:?} against the check's {control:?}"
    );
}

// ---------------------------------------------------------------------
// The golden
// ---------------------------------------------------------------------

/// The programs of `hints-modules.txt`, one or more per code: the code,
/// the program as the golden shows it, and its diagnostics.
fn golden_programs() -> Vec<(&'static str, String, Vec<Diagnostic>)> {
    let script = |code: &'static str, source: &str| (code, source.to_string(), structured(source));
    let package = |code: &'static str, modules: &[(&str, &str)]| {
        let shown: String = modules
            .iter()
            .map(|(path, text)| format!("// {path}.ts\n{text}"))
            .collect();
        (code, shown, package_with(modules, &[]))
    };
    let hid = package_named(
        "@test/hid",
        &[(
            "lib",
            "class Hidden {}\nexport function make(): Hidden { return new Hidden(); }\nexport type { Hidden };\n",
        )],
        &[],
    )
    .1
    .unwrap();
    let imp = package_named(
        "@test/imp",
        &[
            ("lib", "import type { C } from \"./m\";\nexport { C };\n"),
            ("m", "export class C {}\n"),
        ],
        &[],
    )
    .1
    .unwrap();
    let with = |code: &'static str, source: &str, package: PackageDeclaration| {
        (
            code,
            format!("// with {}\n{source}", package.package_name),
            script_with(source, &[package]),
        )
    };
    vec![
        script("TS2305", "import { v4x } from \"submilli:uuid\";\n"),
        script("TS2305", "import { readFileSync } from \"submilli:fs\";\n"),
        script("TS2305", "import { fs } from \"submilli:fs\";\n"),
        script("TS2724", "import { Inf } from \"submilli:fs\";\n"),
        with(
            "TS2614",
            "import { nope } from \"@acme/d\";\n",
            uuid_package("@acme/d", true),
        ),
        script("TS2694", "type X = Temporal.Nope;\n"),
        script("TS2694", "enum E { A, B }\ntype T = E.C;\n"),
        package(
            "TS2459",
            &[
                ("lib", "import { x } from \"./a\";\nexport const y = x;\n"),
                ("a", "const x = 1;\nexport const z = 2;\n"),
            ],
        ),
        package(
            "TS2460",
            &[
                ("lib", "import { x } from \"./a\";\nexport const y = x;\n"),
                ("a", "const x = 1;\nexport { x as w };\n"),
            ],
        ),
        script(
            "TS2339",
            "import * as uuid from \"submilli:uuid\";\nuuid.v5();\n",
        ),
        script("TS2339", "let y = 0;\n({ zz: y } = { alpha: 1 });\n"),
        script("TS2307", "import { x } from \"./util\";\n"),
        script("TS2307", "import { x } from \"../x\";\n"),
        script("TS2307", "import { x } from \"@nope/pkg\";\n"),
        script("TS2307", "import { x } from \"submilli:fss\";\n"),
        script("TS2307", "import { x } from \"@mcp/github\";\n"),
        script("TS2307", "import { x } from \"@tools\";\n"),
        script("TS2307", "import { x } from \"submilli:test\";\n"),
        script("TS2307", "import { x } from \"submilli:agents\";\n"),
        script("TS2307", "import { x } from \"@functions/a\";\n"),
        script("TS2307", "import * as T from \"temporal\";\n"),
        package(
            "TS2307",
            &[
                ("lib", "import { x } from \"./utl\";\nexport const y = x;\n"),
                ("util", "export const x = 1;\n"),
            ],
        ),
        package(
            "TS2307",
            &[("lib", "import { x } from \"../up\";\nexport const y = x;\n")],
        ),
        script("TS2591", "import { readFileSync } from \"fs\";\n"),
        script("TS6137", "import { x } from \"@types/node\";\n"),
        with(
            "TS1362",
            "import { C } from \"@test/imp\";\nnew C();\n",
            imp,
        ),
        with(
            "TS2322",
            "import { make } from \"@test/hid\";\nconst n: number = make();\n",
            hid,
        ),
        package(
            "TS2322",
            &[
                (
                    "lib",
                    "import * as m from \"./A\";\nconst q: number = m;\nexport const k = q;\n",
                ),
                ("a", "export const x = 1;\n"),
                ("A", "export const y = 1;\n"),
            ],
        ),
    ]
}

fn golden_text() -> String {
    let mut text = String::new();
    for (code, shown, diagnostics) in golden_programs() {
        text.push_str(&format!("=== {code}\n{shown}"));
        let mut any = false;
        for diagnostic in diagnostics {
            if diagnostic.code.to_string() != code {
                continue;
            }
            any = true;
            text.push_str(&format!("--- {} {}\n", diagnostic.code, diagnostic.message));
            for help in &diagnostic.help {
                text.push_str(&format!("[{}] {}\n", help.kind(), help.text()));
            }
        }
        assert!(any, "no {code} of {shown}");
    }
    text
}

#[test]
fn each_export_module_and_package_code_has_its_golden() {
    let golden = include_str!("../../tests/goldens/hints-modules.txt");
    let text = golden_text();
    if std::env::var_os("HINTS_GOLDEN_WRITE").is_some() {
        std::fs::write(
            concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/goldens/hints-modules.txt"
            ),
            &text,
        )
        .unwrap();
        return;
    }
    assert_eq!(text, golden);
}

#[test]
fn a_dependencys_type_its_root_does_not_export_says_so() {
    let (diagnostics, q) = package_named(
        "@acme/q",
        &[
            (
                "lib",
                "import { Point } from \"./geo\";\nexport function origin(): Point { return { x: 0 }; }\n",
            ),
            ("geo", "export interface Point { x: number }\n"),
        ],
        &[],
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let q = q.unwrap();
    let found = script_with("import { Point } from \"@acme/q\";\n", &[q.clone()]);
    assert_eq!(
        one_of(&found, "TS2305"),
        [
            "[note] `@acme/q` declares the type `Point` but does not export it: a package's API is what its root module exports (`src/lib.ts`); reach it through the exports that use it, or export it from the package's root module",
            "[candidates] exports: origin"
        ]
    );
    // A name it declares nowhere: no such note.
    let found = script_with("import { Pointer } from \"@acme/q\";\n", &[q.clone()]);
    assert!(
        !has(&one_of(&found, "TS2305"), "note", "declares the type"),
        "{found:?}"
    );
    // Nor of another package's hidden type of that name.
    let other = uuid_package("@acme/other", false);
    let found = script_with("import { Point } from \"@acme/other\";\n", &[q, other]);
    assert!(
        !has(&one_of(&found, "TS2305"), "note", "declares the type"),
        "{found:?}"
    );
}

// ---------------------------------------------------------------------
// Each guard's cases
// ---------------------------------------------------------------------

#[test]
fn an_aliased_import_of_an_unknown_export_names_its_exported_name() {
    let helps = one("import { v4x as id } from \"submilli:uuid\";\n", "TS2305");
    assert!(has(&helps, "did_you_mean", "`v4`"), "{helps:?}");
    // By a string literal's name.
    let helps = one(
        "import { \"v4x\" as id } from \"submilli:uuid\";\nconsole.log(id);\n",
        "TS2305",
    );
    assert!(has(&helps, "did_you_mean", "`v4`"), "{helps:?}");
    // With a default import beside it, the module's own name is a note.
    let helps = one("import fs, { fs as f2 } from \"submilli:fs\";\n", "TS2305");
    assert!(has(&helps, "note", "import it as a namespace"), "{helps:?}");
    let helps = one("import d, { fs } from \"submilli:fs\";\n", "TS2305");
    assert!(has(&helps, "note", "import it as a namespace"), "{helps:?}");
    assert!(!has(&helps, "rewrite", ""), "{helps:?}");
}

#[test]
fn a_near_miss_that_is_no_identifier_is_quoted_once() {
    // The pin writes the export quoted (`Did you mean '"Level#2"'?`).
    let (diagnostics, q) = package_named(
        "@acme/q",
        &[(
            "lib",
            "function level(): number { return 1; }\nexport { level as \"Level#2\" };\n",
        )],
        &[],
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let q = q.unwrap();
    let found = script_with(
        "import { Level } from \"@acme/q\";\n",
        std::slice::from_ref(&q),
    );
    let helps = one_of(&found, "TS2724");
    assert!(has(&helps, "did_you_mean", "`\"Level#2\"`"), "{helps:?}");
    // And its declaration names it as the module exports it.
    assert!(
        has(&helps, "declaration", "function \"Level#2\"(): number"),
        "{helps:?}"
    );
    // The same of the package's namespace.
    let found = script_with(
        "import * as q from \"@acme/q\";\nconsole.log(q.Level);\n",
        &[q],
    );
    let helps = one_of(&found, "TS2551");
    assert!(has(&helps, "did_you_mean", "`\"Level#2\"`"), "{helps:?}");
    assert!(
        has(&helps, "declaration", "function \"Level#2\"(): number"),
        "{helps:?}"
    );
}

#[test]
fn a_reserved_name_a_shown_declaration_holds_is_explained() {
    // The message names the class `C`; its declaration is one of a
    // namespace, as the module exports another `C`.
    let (diagnostics, q) = package_named(
        "@acme/q",
        &[
            (
                "lib",
                "export { C as D } from \"./a\";\nexport class C { q: number = 1; }\n",
            ),
            ("a", "export class C { read(): number { return 1; } }\n"),
        ],
        &[],
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let q = q.unwrap();
    let found = script_with(
        "import { D } from \"@acme/q\";\nconsole.log(new D().reads());\n",
        std::slice::from_ref(&q),
    );
    assert!(!found[0].message.contains("__submilli_"), "{found:?}");
    let helps = one_of(&found, "TS2551");
    assert!(
        has(&helps, "declaration", "__submilli_hidden_"),
        "{helps:?}"
    );
    assert!(
        has(
            &helps,
            "note",
            "is the compiler's name for `D`, declared by the package `@acme/q`"
        ),
        "{helps:?}"
    );
    // A declaration that holds none has no note.
    let found = script_with(
        "import { C } from \"@acme/q\";\nconsole.log(new C().qq);\n",
        &[q],
    );
    let helps = one_of(&found, "TS2339");
    assert!(has(&helps, "declaration", "class C"), "{helps:?}");
    assert!(!has(&helps, "note", "the compiler's name"), "{helps:?}");
}

#[test]
fn a_modules_reserved_or_long_export_is_not_listed() {
    let long = "a".repeat(300);
    let found = package_with(
        &[
            ("lib", "import { zz } from \"./a\";\nexport const y = zz;\n"),
            (
                "a",
                &format!(
                    "export const __submilli_x = 1;\nexport const abc = 2;\nexport const {long} = 3;\n"
                ),
            ),
        ],
        &[],
    );
    let helps = one_of(&found, "TS2305");
    assert!(has(&helps, "candidates", "exports: abc"), "{found:?}");
    assert!(
        !helps
            .iter()
            .any(|help| help.contains("__submilli") || help.contains(&long)),
        "{helps:?}"
    );
}

#[test]
fn a_near_misss_declaration_is_written_by_its_kind() {
    let exports = |declared: &str, imported: &str| {
        let found = package_with(
            &[
                (
                    "lib",
                    &format!("import {{ {imported} }} from \"./a\";\nexport const y = 1;\n"),
                ),
                ("a", declared),
            ],
            &[],
        );
        one_of(&found, "TS2724")
    };
    // An enum's members, cut at 20.
    let helps = exports("export enum Color { Red, Blue }\n", "Colr");
    assert!(
        has(&helps, "declaration", "enum Color { Red, Blue }"),
        "{helps:?}"
    );
    let members: Vec<String> = (0..25).map(|i| format!("M{i}")).collect();
    let helps = exports(
        &format!("export enum Many {{ {} }}\n", members.join(", ")),
        "Mny",
    );
    assert!(has(&helps, "declaration", "M19, … }"), "{helps:?}");
    // A `let` by its keyword, with its type.
    let helps = exports("export let count = 1;\n", "cout");
    assert!(
        has(&helps, "declaration", "let count: number;"),
        "{helps:?}"
    );
    // Each overload of a function.
    let helps = exports(
        "export function pick(a: number): number;\nexport function pick(a: string): string;\nexport function pick(a: number | string): number | string { return a; }\n",
        "pik",
    );
    assert!(
        has(
            &helps,
            "declaration",
            "function pick(a: number): number;\nfunction pick(a: string): string;"
        ),
        "{helps:?}"
    );
    // A namespace has no declaration to write.
    let helps = exports("export namespace Space { export const a = 1; }\n", "Spce");
    assert!(!has(&helps, "declaration", ""), "{helps:?}");
}

#[test]
fn an_overloaded_or_declared_name_gets_its_export_by_its_form() {
    // Overloads are declarations of their own: a note.
    let found = package_with(
        &[
            (
                "lib",
                "import { x } from \"./a\";\nexport const y = x(1);\n",
            ),
            (
                "a",
                "function x(a: number): number;\nfunction x(a: number): number { return a; }\nexport const z = 2;\n",
            ),
        ],
        &[],
    );
    assert!(
        has(&one_of(&found, "TS2459"), "note", "add `export` to `x`"),
        "{found:?}"
    );
    // A `declare` statement: the rewrite before `declare`.
    let found = package_with(
        &[
            ("lib", "import { x } from \"./a\";\nexport const y = x;\n"),
            ("a", "declare const x: number;\nexport const z = 2;\n"),
        ],
        &[],
    );
    let helps = one_help(found, "TS2459");
    assert!(
        helps.iter().any(|help| matches!(
            help,
            Help::Rewrite { span, replacement, .. } if span.start == 0 && replacement == "export "
        )),
        "{helps:?}"
    );
}

#[test]
fn each_form_of_a_module_specifier_says_why() {
    // An import type, a dynamic import and an export declaration's.
    for source in [
        "type T = import(\"@nope/pkg\").X;\n",
        "export { x } from \"@nope/pkg\";\n",
        "export * from \"@nope/pkg\";\n",
        "async function f(): Promise<void> { await import(\"@nope/pkg\"); }\n",
        "import e = require(\"@nope/pkg\");\nconsole.log(e);\n",
    ] {
        let found = structured(source);
        let helps = helps_of(&found, "TS2307");
        assert!(
            helps
                .iter()
                .any(|helps| has(helps, "note", "not the full catalog")),
            "{source}: {found:?}"
        );
    }
}

#[test]
fn a_packages_only_module_says_so() {
    let found = package_with(
        &[(
            "lib",
            "import { x } from \"./missing\";\nexport const y = x;\n",
        )],
        &[],
    );
    assert_eq!(
        one_of(&found, "TS2307"),
        [
            "[note] `lib` is this package's only module: a relative import names another module of the package, so add the module `missing` or import a package specifier"
        ]
    );
}

#[test]
fn a_message_naming_a_tests_module_file_names_the_module() {
    let found = package_test(
        &[
            ("lib", "export const a = 1;\n"),
            ("geo", "export const g = 1;\n"),
        ],
        "tests/geo.test",
        "import * as m from \"../src/geo\";\nconst n: number = m;\nconsole.log(n);\n",
    );
    let helps = one_of(&found, "TS2322");
    assert!(
        has(
            &helps,
            "note",
            "is the compiler's file of the module `src/geo` of `@acme/p`, the package under test"
        ),
        "{found:?}"
    );
}

#[test]
fn a_message_naming_a_circular_alias_names_it() {
    // `C = D`, `D = number | C`: TypeScript reads the alias as `any`, the
    // renderer writes a placeholder.
    let mut circ = uuid_package("@acme/circ", false);
    let alias = |name: &str, ty: serde_json::Value| -> submilli_front_end::TypeSymbol {
        serde_json::from_value(serde_json::json!({
            "name": name,
            "mangled_name": format!("@acme/circ#{name}"),
            "declaration_span": {"file": 0, "start": 0, "end": 0},
            "kind": {"Alias": {"generics": {"names": [], "constraints": {}}, "ty": ty, "doc": null}}
        }))
        .unwrap()
    };
    let reference = |name: &str| serde_json::json!({"AliasRef": {"mangled": format!("@acme/circ#{name}"), "package": "@acme/circ", "name": name, "args": []}});
    circ.types
        .insert("C".to_string(), alias("C", reference("D")));
    circ.types.insert(
        "D".to_string(),
        alias(
            "D",
            serde_json::json!({"Union": ["Number", reference("C")]}),
        ),
    );
    let json = serde_json::to_string(&circ.values.get("v4").unwrap().clone())
        .unwrap()
        .replace("\"ret\":\"String\"", &format!("\"ret\":{}", reference("C")));
    circ.values
        .insert("v4".to_string(), serde_json::from_str(&json).unwrap());
    let found = script_with(
        "import { v4 } from \"@acme/circ\";\nconst f: number = v4;\n",
        &[circ],
    );
    let notes: Vec<String> = helps_of(&found, "TS2322").into_iter().flatten().collect();
    assert!(
        has(
            &notes,
            "note",
            "stands for the alias `C` of `@acme/circ`, whose definition is circular"
        ),
        "{found:?}"
    );
}

#[test]
fn a_message_naming_a_package_file_names_the_package() {
    // A package of a name the pin finds no ambient module of (a pattern,
    // D-138) is rendered as a module file.
    let found = script_with(
        "import * as u from \"@acme/u*\";\nconst n: number = u;\n",
        &[uuid_package("@acme/u*", false)],
    );
    let helps = one_of(&found, "TS2322");
    assert!(
        has(
            &helps,
            "note",
            "is the compiler's file of the package `@acme/u*`"
        ),
        "{found:?}"
    );
}

// ---------------------------------------------------------------------
// Each guard's other side (the issue's guard audit)
// ---------------------------------------------------------------------

/// The helps of every diagnostic of `code` in `found`, flattened.
fn all_helps(found: &[Diagnostic], code: &str) -> Vec<String> {
    helps_of(found, code).into_iter().flatten().collect()
}

#[test]
fn an_export_star_lists_its_names_without_the_checkers_own() {
    let found = package_with(
        &[
            ("lib", "import { zz } from \"./m\";\nexport const k = zz;\n"),
            ("m", "export * from \"./b\";\nexport const e = 2;\n"),
            ("b", "export const f = 3;\n"),
        ],
        &[],
    );
    let helps = one_of(&found, "TS2305");
    assert!(has(&helps, "candidates", "exports: e, f"), "{helps:?}");
    assert!(
        !helps.iter().any(|help| help.contains("__export")),
        "{helps:?}"
    );
}

#[test]
fn a_namespaces_listed_exports_follow_the_lookups_meaning() {
    // The missing name is itself an export (of another meaning): not
    // listed as its own near miss.
    let helps = one(
        "namespace N { export const alpha = 1; export namespace Inner { export type Q = 1; } }\ntype T = N.alpha.Q;\n",
        "TS2694",
    );
    assert_eq!(
        helps,
        [
            "[note] `alpha` is exported as a value, not as a namespace: write `typeof` before the name for the type of a member of the value",
            "[candidates] exports: Inner"
        ]
    );
    // An alias export is listed by its target's meaning: the types, not
    // the value.
    let found = package_with(
        &[
            (
                "lib",
                "import * as m from \"./m\";\nexport type T = m.Zz;\n",
            ),
            (
                "m",
                "import type { Alpha } from \"./b\";\nexport type { Alpha };\nexport { Beta } from \"./b\";\nexport const v = 1;\n",
            ),
            ("b", "export interface Alpha {}\nexport interface Beta {}\n"),
        ],
        &[],
    );
    let helps = one_of(&found, "TS2694");
    let listed = helps
        .iter()
        .find(|help| help.starts_with("[candidates]"))
        .unwrap();
    assert!(
        listed.contains("Alpha") && listed.contains("Beta"),
        "{helps:?}"
    );
    assert!(!listed.contains(" v"), "{helps:?}");
    // Four names deep: the left of another name lists namespaces; in an
    // import type, nothing.
    let helps = one(
        "namespace N { export const alpha = 1; export namespace Inner { export namespace Deep { export type T = 1; } } }\ntype T = N.Zz.Deep.T;\n",
        "TS2694",
    );
    assert_eq!(helps, ["[candidates] exports: Inner"]);
    let found = package_with(
        &[
            (
                "lib",
                "namespace Shapes { export namespace Local { export namespace Deep { export type Circle = 1; } } }\nexport type T = import(\"./m\").Shapes.Zz.Deep.Circle;\nexport type U = Shapes.Local.Deep.Circle;\n",
            ),
            (
                "m",
                "export namespace Shapes { export namespace Inner { export namespace Deep { export type Circle = 1; } } }\n",
            ),
        ],
        &[],
    );
    assert_eq!(one_of(&found, "TS2694"), ["[candidates] exports: Inner"]);
}

#[test]
fn a_near_miss_the_list_leaves_out_has_no_declaration() {
    // The pin suggests a reserved name, which the list leaves out.
    let found = package_with(
        &[
            (
                "lib",
                "import { __submilli_xz } from \"./a\";\nexport const k = __submilli_xz;\n",
            ),
            (
                "a",
                "export const __submilli_xy = 1;\nexport const abc = 2;\n",
            ),
        ],
        &[],
    );
    let helps = all_helps(&found, "TS2724");
    assert!(has(&helps, "did_you_mean", "`__submilli_xy`"), "{helps:?}");
    assert!(has(&helps, "candidates", "exports: abc"), "{helps:?}");
    assert!(!has(&helps, "declaration", ""), "{helps:?}");
}

#[test]
fn an_unexported_name_not_a_top_level_statements_gets_the_note() {
    for module in [
        // In a block.
        "{ var x = 1; }\nexport const z = 2;\n",
        // A `for` head's (`export for (…)` is no statement).
        "for (var x of [1]) { console.log(x); }\nexport const z = 2;\n",
        "for (var x in {}) { console.log(x); }\nexport const z = 2;\n",
    ] {
        let found = package_with(
            &[
                ("lib", "import { x } from \"./a\";\nexport const k = x;\n"),
                ("a", module),
            ],
            &[],
        );
        let helps = one_of(&found, "TS2459");
        assert!(
            has(&helps, "note", "add `export` to `x` in `./a`"),
            "{module}: {helps:?}"
        );
        assert!(!has(&helps, "rewrite", ""), "{module}: {helps:?}");
    }
}

#[test]
fn a_near_misss_overloads_show_at_most_eight_signatures() {
    let overloads: String = (0..10)
        .map(|i| format!("export function pick(a: T{i}): number;\n"))
        .collect();
    let types: String = (0..10)
        .map(|i| format!("type T{i} = {{ k{i}: 1 }};\n"))
        .collect();
    let module =
        format!("{types}{overloads}export function pick(a: unknown): number {{ return 0; }}\n");
    let found = package_with(
        &[
            (
                "lib",
                "import { pik } from \"./a\";\nexport const k = pik;\n",
            ),
            ("a", &module),
        ],
        &[],
    );
    let helps = all_helps(&found, "TS2724");
    let declaration = helps
        .iter()
        .find(|help| help.starts_with("[declaration]"))
        .unwrap();
    assert_eq!(
        declaration.matches("function pick(").count(),
        8,
        "{declaration}"
    );
}

#[test]
fn a_tests_import_of_a_name_its_module_exports_gets_no_unexported_note() {
    let modules = [
        ("lib", "export const a = 1;\n"),
        ("geo", "export const g = 1;\n"),
    ];
    // By the package's name (no module of `src/`).
    let found = package_test(
        &modules,
        "tests/geo.test",
        "import { hidden } from \"@acme/p\";\nconsole.log(hidden);\n",
    );
    let helps = one_of(&found, "TS2305");
    assert!(!has(&helps, "note", "is not exported from"), "{helps:?}");
    // A module of no unexported name.
    let found = package_test(
        &modules,
        "tests/geo.test",
        "import { zz } from \"../src/geo\";\nconsole.log(zz);\n",
    );
    let helps = one_of(&found, "TS2305");
    assert!(!has(&helps, "note", "is not exported from"), "{helps:?}");
    assert!(has(&helps, "candidates", "exports: g"), "{helps:?}");
}

#[test]
fn a_tests_module_at_the_root_names_src_modules_from_there() {
    let found = package_test(
        &[
            ("lib", "export const a = 1;\n"),
            ("util", "export const u = 1;\n"),
        ],
        "geo.test",
        "import { u } from \"./src/utl\";\nconsole.log(u);\n",
    );
    let helps = one_of(&found, "TS2307");
    assert!(has(&helps, "did_you_mean", "`./src/util`"), "{helps:?}");
}

#[test]
fn a_type_only_value_of_a_tests_module_names_no_package() {
    let found = package_test(
        &[
            ("lib", "export const a = 1;\n"),
            (
                "geo",
                "class C {}\nexport type { C };\nexport const g = 1;\n",
            ),
        ],
        "tests/geo.test",
        "import { C } from \"../src/geo\";\nnew C();\n",
    );
    assert!(is_advice(&one_of(&found, "TS1362"), 1362), "{found:?}");
}

#[test]
fn a_template_literal_specifier_says_why() {
    let found = structured("const p = import(`fs`);\nconsole.log(p);\n");
    let helps = one_of(&found, "TS2307");
    assert!(has(&helps, "did_you_mean", "`submilli:fs`"), "{helps:?}");
}

#[test]
fn a_relative_import_of_a_package_far_from_every_module_lists_them() {
    let found = package_with(
        &[
            (
                "lib",
                "import { x } from \"./qqqqqqqqqqqq\";\nexport const y = x;\n",
            ),
            ("util", "export const x = 1;\n"),
        ],
        &[],
    );
    let helps = one_of(&found, "TS2307");
    assert!(!has(&helps, "did_you_mean", ""), "{helps:?}");
    assert!(has(&helps, "candidates", "modules: ./util"), "{helps:?}");
}

#[test]
fn a_name_in_a_message_twice_or_in_its_chain_is_explained_once() {
    let (_, hid) = package_named(
        "@test/hid",
        &[(
            "lib",
            "class Hidden {}\nexport function make(): Hidden { return new Hidden(); }\nexport type { Hidden };\n",
        )],
        &[],
    );
    let hid = hid.unwrap();
    let found = script_with(
        "import { make } from \"@test/hid\";\ndeclare const q: [ReturnType<typeof make>, ReturnType<typeof make>];\nconst n: number = q;\n",
        std::slice::from_ref(&hid),
    );
    let helps = one_of(&found, "TS2322");
    let notes = helps
        .iter()
        .filter(|help| help.contains("is the compiler's name for"))
        .count();
    assert_eq!(notes, 1, "{found:?}");
    // Named in the chain alone.
    let found = script_with(
        "import { make } from \"@test/hid\";\ntype W = { a: ReturnType<typeof make> };\ndeclare const w: W;\nconst n: { a: number } = w;\n",
        &[hid],
    );
    let diagnostic = found
        .iter()
        .find(|diagnostic| diagnostic.code.to_string() == "TS2322")
        .unwrap();
    assert!(
        !diagnostic.message.contains("__submilli_hidden_"),
        "{diagnostic:?}"
    );
    assert!(
        diagnostic
            .help
            .iter()
            .any(|help| help.text().contains("is the compiler's name for `Hidden`")),
        "{diagnostic:?}"
    );
}

#[test]
fn a_hidden_type_its_package_does_not_export_is_named_without_type_only() {
    let (_, q) = package_named(
        "@acme/q",
        &[
            (
                "lib",
                "import { Point } from \"./geo\";\nexport function origin(): Point { return { x: 0 }; }\n",
            ),
            ("geo", "export interface Point { x: number }\n"),
        ],
        &[],
    );
    let found = script_with(
        "import { origin } from \"@acme/q\";\nconst n: number = origin();\n",
        &[q.unwrap()],
    );
    let helps = one_of(&found, "TS2322");
    assert!(
        has(
            &helps,
            "note",
            "is the compiler's name for `Point`, declared by the package `@acme/q`"
        ),
        "{helps:?}"
    );
    assert!(
        !helps.iter().any(|help| help.contains("type only")),
        "{helps:?}"
    );
}

#[test]
fn a_hidden_enum_another_package_re_exports_is_named_by_that_export_too() {
    let (_, lib) = package_named(
        "@acme/lib",
        &[(
            "lib",
            "export enum Level { Low = 1, High = 2 }\nexport function low(): Level { return Level.Low; }\n",
        )],
        &[],
    );
    let lib = lib.unwrap();
    let (_, a) = package_named(
        "@acme/a",
        &[("lib", "export { Level as Rank } from \"@acme/lib\";\n")],
        std::slice::from_ref(&lib),
    );
    let note = "is the compiler's name for `Level`, declared by the package `@acme/lib`";
    let exported = "; the package `@acme/a` exports it as `Rank`";
    let a = a.unwrap();
    let source =
        "import { Rank } from \"@acme/a\";\nconst s: string = Rank.High;\nconsole.log(s);\n";
    let found = script_over(source, std::slice::from_ref(&a), &[&lib]);
    let helps = one_of(&found, "TS2322");
    assert!(
        has(&helps, "note", &format!("{note}{exported}")),
        "{found:?}"
    );
    // A type-only package that re-exports it is no place to import it from.
    let (_, top) = package_named(
        "@acme/top",
        &[(
            "lib",
            "import { Rank } from \"@acme/a\";\nexport function high(): Rank { return Rank.High; }\n",
        )],
        &[lib.clone(), a.clone()],
    );
    let found = script_over(
        "import { high } from \"@acme/top\";\nconst s: string = high();\nconsole.log(s);\n",
        &[top.unwrap()],
        &[&lib, &a],
    );
    let helps = one_of(&found, "TS2322");
    assert!(has(&helps, "note", note), "{found:?}");
    assert!(!has(&helps, "note", "exports it as"), "{found:?}");
}

#[test]
fn a_node_fs_name_of_anything_but_submilli_fs_has_no_equivalent() {
    // A plain object, a namespace, another module's namespace.
    // (`rename`'s equivalent is `move`, which each of them has.)
    let member_helps = |source: &str| -> Vec<String> {
        let found = structured(source);
        let mut helps = all_helps(&found, "TS2339");
        helps.extend(all_helps(&found, "TS2551"));
        assert!(!helps.is_empty(), "{found:?}");
        helps
    };
    let helps = member_helps("const o = { move: 1, renamed: 2 };\nconsole.log(o.rename);\n");
    assert!(has(&helps, "did_you_mean", "`renamed`"), "{helps:?}");
    let helps = member_helps(
        "namespace N { export const move = 1; export const renamed = 2; }\nconsole.log(N.rename);\n",
    );
    assert!(has(&helps, "did_you_mean", "`renamed`"), "{helps:?}");
    let helps = member_helps("import * as s from \"submilli:session\";\nconsole.log(s.readdir);\n");
    assert!(!has(&helps, "did_you_mean", "`list`"), "{helps:?}");
}

#[test]
fn a_pattern_read_from_one_type_twice_lists_it_once() {
    for source in [
        // The default is of the outer property's type.
        "const v = { a: { alpha: 1 } };\nlet y = 0;\n({ a: { zz: y } = v.a } = v);\n",
        // Two outer types share the inner property's type.
        "const v = { a: { b: { alpha: 1 } } };\nlet y = 0;\n({ a: { b: { zz: y } } = { b: v.a.b } } = v);\n",
        // The outer value lacks the key; the default supplies it.
        "let y = 0;\n({ a: { zz: y } = { alpha: 1 } } = { b: 1 });\n",
    ] {
        let found = structured(source);
        let all = helps_of(&found, "TS2339");
        assert!(!all.is_empty(), "{source}: {found:?}");
        for helps in all {
            assert_eq!(
                helps,
                ["[candidates] members: alpha"],
                "{source}: {found:?}"
            );
        }
    }
}

#[test]
fn a_computed_key_of_no_literal_reads_no_pattern() {
    for source in [
        "const k = \"a\";\nlet y = 0;\n({ [k]: { zz: y } } = { a: { alpha: 1 } });\n",
        "const k = \"zz\";\nlet y = 0;\n({ [k]: y } = { alpha: 1 });\n",
    ] {
        let found = structured(source);
        let all = helps_of(&found, "TS2339");
        assert_eq!(all.len(), 1, "{source}: {found:?}");
        assert!(is_advice(&all[0], 2339), "{source}: {all:?}");
    }
}

#[test]
fn a_package_name_no_program_may_import_is_not_listed() {
    let found = script_with(
        "import { x } from \"@nope/x\";\nconsole.log(x);\n",
        &[
            uuid_package("./rel", false),
            uuid_package("@acme/ok", false),
        ],
    );
    let helps = one_of(&found, "TS2307");
    assert!(has(&helps, "candidates", "@acme/ok"), "{helps:?}");
    assert!(
        !helps.iter().any(|help| help.contains("./rel")),
        "{helps:?}"
    );
}

#[test]
fn a_renderer_form_the_scope_did_not_make_gets_no_note() {
    // Each written with an escape, so the caller's text holds no such
    // name: the message names one, the scope records none.
    let found = structured(concat!(
        "const s: \"\\x2f__submilli_modules/1\" = \"a\";\n",
        "const t: \"submilli:\\x2f//declarations/package.000.x\" = \"a\";\n",
        "const u: \"\\x5f_submilli_hidden_0_A\" = \"a\";\n",
        "const w: \"\\x5f_submilli_unresolved_0\" = \"a\";\n",
        "console.log(s, t, u, w);\n",
    ));
    let all: Vec<&Diagnostic> = found
        .iter()
        .filter(|diagnostic| diagnostic.code.to_string() == "TS2322")
        .collect();
    assert_eq!(all.len(), 4, "{found:?}");
    for (diagnostic, name) in all.iter().zip([
        "/__submilli_modules/1",
        "submilli:///declarations/package.000.x",
        "__submilli_hidden_0_A",
        "__submilli_unresolved_0",
    ]) {
        assert!(diagnostic.message.contains(name), "{diagnostic:?}");
        // (The general note leaves the name out.)
        assert!(
            matches!(diagnostic.help.as_slice(), [help] if !help.text().contains(name)),
            "{diagnostic:?}"
        );
    }
    // A package's module path of no module.
    let found = package_with(
        &[(
            "lib",
            "const s: \"\\x2f__submilli_modules/9\" = \"a\";\nexport const k = s;\n",
        )],
        &[],
    );
    let diagnostic = found
        .iter()
        .find(|diagnostic| diagnostic.code.to_string() == "TS2322")
        .unwrap();
    assert!(
        diagnostic.message.contains("/__submilli_modules/9"),
        "{diagnostic:?}"
    );
    assert!(
        matches!(diagnostic.help.as_slice(), [help] if !help.text().contains("__submilli")),
        "{diagnostic:?}"
    );
}
