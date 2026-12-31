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
use std::fmt::Write as _;

use common::runtime_groups;
use submilli_front_end::{
    AccessorSig, CheckedPackage, CompileError, FileId, FrontEnd, ModulePath, PackageDeclaration,
    PackageModule, PackageRequest, PackageSurface, PredicateKind, RuntimeFunction, ScriptRequest,
    Sources, Type, TypeKind, TypeSymbol, ValueKind, Visibility,
    typed_ast::{TypedExprKind, TypedStmtKind, TypedTypeDecl},
};
use submilli_tsc::{FeaturedFrontEnd, Features};

/// The front end with every feature on: the lowering's tests read the
/// forms the gate rejects while a feature is off (D-857).
const FRONT_END: FeaturedFrontEnd = FeaturedFrontEnd(Features::ALL);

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
    check_surface(name, modules, config, dependencies, PackageSurface::Public)
}

/// [`check_against`] of the surface `surface`.
fn check_surface(
    name: &str,
    modules: &[(&str, &str)],
    config: Option<&BTreeMap<String, String>>,
    dependencies: &[&PackageDeclaration],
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

/// The check of the package `@acme/p` of `modules`, which must lower.
fn lowered(modules: &[(&str, &str)]) -> CheckedPackage {
    let checked = check_with("@acme/p", modules, None).unwrap();
    assert_eq!(checked.diagnostics, [], "{modules:?}");
    checked
}

/// [`lowered`] of a package of a guard that need not keep its predicate
/// (row `user-predicates`' error, PRF-006, which leaves its declaration and
/// its tree as they are, D-235).
fn lowered_beside_predicates(modules: &[(&str, &str)]) -> CheckedPackage {
    let mut checked = check_with("@acme/p", modules, None).unwrap();
    checked
        .diagnostics
        .retain(|diagnostic| !common::is_unkept_predicate(&diagnostic.message));
    assert_eq!(checked.diagnostics, [], "{modules:?}");
    checked
}

/// [`lowered`] of a package of an optional static field (row
/// `static-field-init`'s error, O-08, which leaves its declaration and its
/// tree as they are).
fn lowered_beside_optional_statics(modules: &[(&str, &str)]) -> CheckedPackage {
    let mut checked = check_with("@acme/p", modules, None).unwrap();
    checked
        .diagnostics
        .retain(|diagnostic| !diagnostic.message.ends_with("` cannot be optional"));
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

/// The statics the declaration of `checked` gives its class `name`, as a
/// consumer sees them: each method, each static field, and each accessor
/// half (`get x` or `set x`) with the export's target of its function.
fn listed_statics(checked: &CheckedPackage, name: &str) -> Vec<String> {
    let TypeKind::Class {
        statics,
        static_fields,
        static_accessors,
        ..
    } = &checked.declaration.types[name].kind
    else {
        panic!("a class");
    };
    let target = |function: &str| {
        checked
            .typed_ast
            .exports
            .iter()
            .find(|entry| entry.public_name.as_str() == function)
            .map_or("(none)".to_string(), |entry| {
                entry
                    .target
                    .as_str()
                    .trim_start_matches("@acme/p#")
                    .to_string()
            })
    };
    let methods = statics.keys().map(|method| format!("{method}()"));
    let fields = static_fields.keys().map(|field| format!("field {field}"));
    let halves = static_accessors.iter().map(|half| {
        let (kind, member) = match &half.accessor {
            submilli_front_end::AccessorSig::Getter { name, .. } => ("get", name),
            submilli_front_end::AccessorSig::Setter { name, .. } => ("set", name),
        };
        format!("{kind} {member} -> {}", target(half.function.as_str()))
    });
    methods.chain(fields).chain(halves).collect()
}

/// The class each static of the class `name` is marked as inherited from
/// (`inherited_from`, CD-046; an accessor's halves alike), by its name.
fn inherited_marks(checked: &CheckedPackage, name: &str) -> Vec<(String, Option<String>)> {
    let TypeKind::Class {
        statics,
        static_fields,
        static_accessors,
        ..
    } = &checked.declaration.types[name].kind
    else {
        panic!("a class");
    };
    let mut marks: Vec<_> = statics
        .iter()
        .map(|(name, sig)| (name.clone(), sig.inherited_from.clone()))
        .chain(
            static_fields
                .iter()
                .map(|(name, sig)| (name.clone(), sig.inherited_from.clone())),
        )
        .chain(static_accessors.iter().map(|half| {
            let name = half.accessor.name().to_string();
            (name, half.inherited_from.clone())
        }))
        .map(|(name, mark)| (name, mark.map(|mark| mark.as_str().to_string())))
        .collect();
    marks.sort();
    marks.dedup();
    marks
}

/// The statics of the class `name` that use a `this` of their own as its
/// declaration says (`reads_this`, CD-042): each method by its name, each
/// accessor's half as `get x` or `set x`, sorted.
fn reading_this(checked: &CheckedPackage, name: &str) -> Vec<String> {
    let TypeKind::Class {
        statics,
        static_accessors,
        ..
    } = &checked.declaration.types[name].kind
    else {
        panic!("a class");
    };
    let mut reading: Vec<String> = statics
        .iter()
        .filter(|(_, sig)| sig.reads_this)
        .map(|(name, _)| name.clone())
        .chain(
            static_accessors
                .iter()
                .filter(|half| half.reads_this)
                .map(|half| match &half.accessor {
                    submilli_front_end::AccessorSig::Getter { name, .. } => format!("get {name}"),
                    submilli_front_end::AccessorSig::Setter { name, .. } => format!("set {name}"),
                }),
        )
        .collect();
    reading.sort();
    reading
}

/// The warning at a suppression directive (row `suppression-directives`).
const WARNING: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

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
fn a_packages_main_is_no_entry_whose_type_arguments_are_tested() {
    // Only a script's `main` is run by the entry call (INT-009); a
    // package's is a function as any other, so its bound has no test.
    let checked = lowered(&[(
        "lib",
        "/** One. */\nexport const one = 1;\nfunction main<T extends { packageOnly: string }>(): number { return one; }\n",
    )]);
    let main = checked
        .typed_ast
        .functions
        .iter()
        .find(|function| function.name.name.ends_with("main"))
        .expect("a main");
    let bound = main.generics.constraints.get("T").expect("a bound");
    assert!(
        !checked
            .typed_ast
            .runtime_type_tests
            .contains_key(bound.peel())
    );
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
    // The checker's error and the syntax gate's of the row `import-equals`
    // (PRF-001); the lowering adds none.
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(
        messages[0].starts_with("Import assignment cannot be used"),
        "{messages:?}"
    );
    assert_eq!(
        messages[1],
        "'import =' declarations are excluded from this language profile."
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
fn a_re_export_of_a_modules_namespace_from_a_package_is_a_planned_refusal() {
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
}

#[test]
fn a_module_whose_path_holds_the_names_separator_has_names_of_its_own() {
    // `a`'s `C.s`, and the `s` of `a#C#static` and of `a%23C%23static`.
    let checked = lowered(&[
        (
            "lib",
            "import { C } from \"./a\";\nimport { s } from \"./a#C#static\";\nimport { s as t } from \"./a%23C%23static\";\nexport function g(): number { return C.s + s + t; }\n",
        ),
        ("a", "export class C {\n  static s: number = 1;\n}\n"),
        ("a#C#static", "export let s: number = 2;\n"),
        ("a%23C%23static", "export let s: number = 3;\n"),
    ]);
    let globals: Vec<&str> = checked
        .typed_ast
        .globals
        .iter()
        .map(|global| global.mangled_name.as_str())
        .collect();
    assert_eq!(
        globals,
        [
            "mod:@acme/p#a#C#static#s",
            "mod:@acme/p#a%23C%23static#s",
            "mod:@acme/p#a%2523C%2523static#s",
        ]
    );
    // Each module's surface is under its path as written.
    let modules: Vec<&str> = checked
        .typed_ast
        .internal_modules
        .keys()
        .map(ModulePath::as_str)
        .collect();
    assert_eq!(modules, ["a", "a#C#static", "a%23C%23static"]);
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
    script_diagnostics_against(package, source)
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

/// Each message of the check of the script `source` against the
/// declaration of the package `@acme/p` of `modules`, with its help and
/// notes ([`help_and_notes`]).
fn script_helps(modules: &[(&str, &str)], source: &str) -> Vec<(String, Vec<String>)> {
    script_diagnostics_against(&lowered(modules).declaration, source)
        .into_iter()
        .map(help_and_notes)
        .collect()
}

/// The message of `diagnostic`, with the texts of its help and notes.
fn help_and_notes(diagnostic: submilli_front_end::Diagnostic) -> (String, Vec<String>) {
    let texts = diagnostic
        .help
        .into_iter()
        .chain(diagnostic.notes.into_iter().map(|(_, note)| note))
        .collect();
    (diagnostic.message, texts)
}

/// The diagnostics of the check of the script `source` against the
/// declaration `package`.
fn script_diagnostics_against(
    package: &PackageDeclaration,
    source: &str,
) -> Vec<submilli_front_end::Diagnostic> {
    script_diagnostics_with(FRONT_END, package, source)
}

/// [`script_diagnostics_against`] through the front end `front_end`.
fn script_diagnostics_with(
    front_end: FeaturedFrontEnd,
    package: &PackageDeclaration,
    source: &str,
) -> Vec<submilli_front_end::Diagnostic> {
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
    match front_end
        .parse_script(source.to_string(), FileId(0))
        .check(&request)
    {
        Ok(checked) => checked.diagnostics,
        Err(error) => {
            assert!(error.fatal.is_none(), "{:?}", error.fatal);
            error.diagnostics
        }
    }
}

#[test]
fn a_packages_class_read_as_a_value_is_row_class_values_error_with_the_feature_off() {
    // A class of a package is no prelude's (PRF-013, `feature_rules`): its
    // read as a value is the rule's error, its use by name none.
    let package = lowered(&PRIVATE_STATICS).declaration;
    let off = FeaturedFrontEnd(Features::ALL.without(submilli_tsc::Feature::ClassValues));
    let messages = |source: &str| -> Vec<String> {
        script_diagnostics_with(off, &package, source)
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect()
    };
    assert_eq!(
        messages("import { Box } from \"@acme/p\";\nconst K = Box;\nconsole.log(K);\n"),
        ["Classes read as values are deferred in this language profile."]
    );
    assert_eq!(
        messages("import { Box } from \"@acme/p\";\nconsole.log(Box.tag);\n"),
        Vec::<String>::new()
    );
    // Through a namespace import: one error, at the access (its name is no
    // read of its own).
    let found = script_diagnostics_with(
        off,
        &package,
        "import * as m from \"@acme/p\";\nconst K = m.Box;\nconsole.log(K);\n",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        (found[0].span.start, found[0].span.end),
        (40, 45),
        "{found:?}"
    );
}

#[test]
fn an_imported_enums_reverse_mapping_is_row_enum_forms_error_with_the_feature_off() {
    // The receiver's import resolved to the enum (PRF-013, `feature_rules`).
    let package = lowered(&[("lib", "export enum E { A, B }\n")]).declaration;
    let off = FeaturedFrontEnd(Features::ALL.without(submilli_tsc::Feature::EnumForms));
    let found = script_diagnostics_with(
        off,
        &package,
        "import { E } from \"@acme/p\";\nconsole.log(E[0]);\n",
    );
    assert_eq!(
        found
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>(),
        ["Reverse mappings of enums are deferred in this language profile."]
    );
    // Read whole, no reverse mapping: the lowering's refusal stays.
    let found = script_diagnostics_with(
        off,
        &package,
        "import { E } from \"@acme/p\";\nconst o = E;\nconsole.log(o);\n",
    );
    assert_eq!(
        found
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect::<Vec<_>>(),
        [not_lowered("the reference to `E`")]
    );
    // With the feature on: the refusal, noting the feature lifts the
    // rejection only.
    let found = script_diagnostics_against(
        &package,
        "import { E } from \"@acme/p\";\nconsole.log(E[0]);\n",
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].message, not_lowered("the reference to `E`"));
    assert!(
        found[0].help.contains(&common::runtime_note(
            "enums of number and string members and reverse mappings",
            "enum-forms"
        )),
        "{found:?}"
    );
}

#[test]
fn the_constraints_a_package_implies_never_take_its_caller_past_a_limit() {
    // `Id` leaves no trace of itself, so each name of `F` is given a copy of
    // the 300 parts of `Keys` (INT-079). In the caller the declaration
    // writes them: two instances of `F` in one type pass its 65,536 parts,
    // as do 45 such aliases the package's whole declaration.
    let keys: Vec<String> = (0..300).map(|key| format!("\"k{key}\"")).collect();
    let package = |names: usize, aliases: usize| {
        let names: Vec<String> = (0..names)
            .map(|name| format!("Id<infer A{name}>"))
            .collect();
        let aliases: Vec<String> = (0..aliases)
            .map(|alias| {
                format!(
                    "export type F{alias}<T> = T extends [{}] ? A0 : never;\n",
                    names.join(", ")
                )
            })
            .collect();
        format!(
            "export type Id<X extends {}> = X;\n{}",
            keys.join(" | "),
            aliases.concat()
        )
    };
    let script = "import type { F0 } from \"@acme/p\";\n\
                  function g<T>(x: { a: F0<T | 0>; b: F0<T | 1> } | null): boolean {\n\
                    return x === null;\n}\n";
    for (names, aliases) in [(150, 1), (200, 45)] {
        let package = package(names, aliases);
        assert_eq!(
            script_messages(&[("lib", &package)], script),
            [] as [&str; 0]
        );
    }
    // A smaller one's caller has the constraint.
    let one = package(1, 1);
    assert_eq!(
        script_messages(
            &[("lib", &one)],
            "import type { F0 } from \"@acme/p\";\n\
             const a: F0<[\"k1\"]> = \"k1\";\nconst b: F0<[\"z\"]> = \"z\";\n"
        ),
        ["Type '\"z\"' is not assignable to type 'never'."]
    );
}

#[test]
fn a_package_keeps_the_constraints_its_dependency_states_past_a_limit() {
    // `G` takes the package past what its types may hold of constraints
    // that `Big`'s declaration states. None is left out, as `S`'s, which its
    // author wrote, would be too: a caller of `H` would accept a wrong
    // program (I-1767).
    let keys: Vec<String> = (0..300).map(|key| format!("\"k{key}\"")).collect();
    let names: Vec<String> = (0..150).map(|name| format!("Id<infer A{name}>")).collect();
    let dependency = lowered(&[(
        "lib",
        &format!(
            "export type Keys = {};\nexport type Id<X extends Keys> = X;\n\
             export type Big<T> = T extends [{}] ? A0 : never;\n\
             export type S<T> = T extends [infer A extends string] ? A : never;\n",
            keys.join(" | "),
            names.join(", ")
        ),
    )])
    .declaration;
    let check = |big: &str| {
        let source = format!(
            "import type {{ Big, S }} from \"@acme/p\";\n\
             export type G<T> = {big};\nexport type H<T> = S<T>;\n"
        );
        check_against("@acme/q", &[("lib", &source)], None, &[&dependency])
    };
    let past = check("{ a: Big<T>; b: Big<T | 1>; c: Big<T | 2> }");
    let failure = format!("{:?}", past.err());
    assert!(failure.contains("65536 parts"), "{failure}");
    let checked = check("Big<T>").unwrap();
    assert!(checked.diagnostics.is_empty(), "{:#?}", checked.diagnostics);
    let Some(TypeKind::Alias {
        ty: Type::Conditional {
            infer_constraints, ..
        },
        ..
    }) = checked
        .declaration
        .types
        .get("H")
        .map(|symbol| &symbol.kind)
    else {
        panic!("{:?}", checked.declaration.types.get("H"));
    };
    assert_eq!(infer_constraints, &[Some(Type::String)]);
}

/// The tree of the script `source` checked against the declaration of the
/// package `@acme/p` of `modules`, which must lower.
fn script_tree(modules: &[(&str, &str)], source: &str) -> submilli_front_end::TypedAst {
    let package = lowered(modules).declaration;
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
    let checked = FRONT_END
        .parse_script(source.to_string(), FileId(0))
        .check(&request)
        .unwrap();
    assert!(checked.diagnostics.is_empty(), "{:#?}", checked.diagnostics);
    checked.typed_ast
}

#[test]
fn a_packages_let_and_writable_statics_are_rebindable_globals_of_a_consumer() {
    // What another package's code may rebind, by the name the program
    // shows it (upstream's `bind_named_import`, `note_rebindable_static`),
    // which the engine's rules read (INT-008, D-765): a `let`, read by name
    // or through the namespace, and a static field not `readonly`, read or
    // written. A `const` and a `readonly` static are not.
    let package = [(
        "lib",
        "export let counter = 0;
export const fixed = 1;
export function bump(): void { counter++; }
export class Box {
  static count: number = 0;
  static readonly limit: number = 9;
}
",
    )];
    let shown = |source: &str| -> Vec<String> {
        script_tree(&package, source)
            .rebindable_globals
            .into_values()
            .collect()
    };
    assert_eq!(
        shown(
            "import { counter, fixed } from \"@acme/p\";\nfunction main(): number { return counter + fixed; }\n"
        ),
        ["counter"]
    );
    assert_eq!(
        shown(
            "import * as p from \"@acme/p\";\nfunction main(): number { return p.counter + p.fixed; }\n"
        ),
        ["counter"]
    );
    assert_eq!(
        shown(
            "import { Box } from \"@acme/p\";\nfunction main(): number { return Box.count + Box.limit; }\n"
        ),
        ["Box.count"]
    );
    assert_eq!(
        shown("import { Box } from \"@acme/p\";\nfunction main(): void { Box.count = 2; }\n"),
        ["Box.count"]
    );
    assert_eq!(
        shown(
            "import { Box, fixed } from \"@acme/p\";\nfunction main(): number { return Box.limit + fixed; }\n"
        ),
        Vec::<String>::new()
    );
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
fn a_static_through_a_packages_subclass_that_inherits_it_lowers() {
    // `Sub` lists `Base`'s statics as its own (D-756): the method an alias
    // of `Base`'s function, the field `Sub`'s own property over it.
    for source in ["console.log(Sub.label());", "console.log(Sub.count);"] {
        let messages = script_messages(
            &STATICS,
            &format!(
                "import {{ Sub }} from \"@acme/p\";\nfunction main(): number {{\n  {source}\n  return 0;\n}}\n"
            ),
        );
        assert_eq!(messages, Vec::<String>::new(), "{source}");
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
fn a_write_of_a_packages_static_through_a_scripts_subclass_of_its_subclass_lowers() {
    // `Sub` lists `count` as its own property over `Base`'s field, marked
    // (CD-046): a write through `Mine` gives `Mine` one over `Sub`'s.
    for form in STATIC_WRITES {
        let messages = script_messages(&STATICS, &static_write_script("Sub", form));
        assert_eq!(messages, Vec::<String>::new(), "{form}");
    }
}

#[test]
fn a_write_of_a_dependencys_static_through_a_packages_subclass_lowers() {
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
            assert_eq!(messages, Vec::<String>::new(), "{base}: {form}");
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
    // method and `super.x` of an abstract accessor are the pin's TS2513,
    // which a suppression directive does not hide (row
    // `suppression-directives`) and which covers them, with each
    // directive's warning; a field over each is the instance's own
    // property, and a concrete member of the same class is called through
    // `super`.
    const SHAPES: [(&str, &str); 1] = [(
        "lib",
        "export abstract class Shape {\n  abstract area(): number;\n  abstract get label(): string;\n  twice(): number { return this.area() * 2; }\n}\n",
    )];
    let refused = "import { Shape } from \"@acme/p\";\nclass Sq extends Shape {\n  area(): number {\n    // @ts-ignore\n    return super.area();\n  }\n  get label(): string {\n    // @ts-ignore\n    return super.label;\n  }\n}\nfunction main(): number {\n  return new Sq().area();\n}\n";
    assert_eq!(
        script_messages(&SHAPES, refused),
        [
            "Abstract method 'area' in class 'Shape' cannot be accessed via super expression.",
            "Abstract method 'label' in class 'Shape' cannot be accessed via super expression.",
            WARNING,
            WARNING,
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
    for private in ["#count", "#step accessor storage"] {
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
    let alias = &checked.declaration.runtime_types["mod:@acme/p#lib#Partial%25u1"];
    assert!(matches!(alias.kind, TypeKind::Alias { .. }), "{alias:?}");
}

#[test]
fn a_static_field_that_holds_undefined_is_declared_with_it() {
    // The global's type, which a dependent imports (D-725 (24)).
    let checked = lowered(&[(
        "lib",
        "export class Base {\n  static label: string | undefined = \"a\";\n  static count: number = 1;\n}\n",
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
    assert!(!static_fields["label"].optional);
    assert_eq!(static_fields["count"].ty, submilli_front_end::Type::Number);
}

#[test]
fn a_static_through_a_scripts_subclass_of_a_packages_subclass_lowers() {
    // `Mine extends Sub extends Base`: JavaScript reads `count` through
    // `Sub`, which may have an own property over it, listed on `Sub`
    // (D-756); `label` reads no `this` (CD-042).
    for source in [
        "console.log(Mine.count);",
        "Mine.count += 1;",
        "console.log(Mine.label());",
    ] {
        let messages = script_messages(
            &STATICS,
            &format!(
                "import {{ Sub }} from \"@acme/p\";\nclass Mine extends Sub {{}}\nfunction main(): number {{\n  {source}\n  return 0;\n}}\n"
            ),
        );
        assert_eq!(messages, Vec::<String>::new(), "{source}");
    }
    // In Mine's statics: `this.count` and `super.count`.
    for body in [
        "static read(): number { return this.count; }",
        "static read(): number { return super.count; }",
        "static made: number = this.count;",
    ] {
        let messages = script_messages(
            &STATICS,
            &format!(
                "import {{ Sub }} from \"@acme/p\";\nclass Mine extends Sub {{\n  {body}\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
            ),
        );
        assert_eq!(messages, Vec::<String>::new(), "{body}");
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
fn a_package_does_not_export_the_value_of_array_from_or_object_assign() {
    // (INT-125, owner PRF-185.) A consumer would read its type as function
    // types alone, with none of the errors of the methods' calls.
    let refused = |name: &str, method: &str| {
        not_lowered(&format!(
            "the export `{name}`, whose type holds that of `{method}`"
        ))
    };
    for (source, name, method) in [
        (
            "export const assign = Object.assign;\n",
            "assign",
            "Object.assign",
        ),
        (
            "export const tools = { copy: Array.from };\n",
            "tools",
            "Array.from",
        ),
        (
            "export function copier(): typeof Array.from { return Array.from; }\n",
            "copier",
            "Array.from",
        ),
        (
            "interface Tools { copies: (typeof Array.from)[] }\nexport function tools(): Tools { return { copies: [Array.from] }; }\n",
            "tools",
            "Array.from",
        ),
        (
            "export interface Tools { copy: typeof Array.from }\n",
            "Tools",
            "Array.from",
        ),
        (
            "class Base { copy = Array.from; }\nexport class Tools extends Base {}\n",
            "Tools",
            "Array.from",
        ),
        (
            "const from = Array.from;\nexport { from as copy };\n",
            "copy",
            "Array.from",
        ),
        (
            "export type Both = typeof Array.from & typeof Object.assign;\n",
            "Both",
            "Array.from",
        ),
    ] {
        assert_eq!(
            messages_of("@acme/p", &[("lib", source)]),
            [refused(name, method)],
            "{source}"
        );
    }
    // (At a generic function type the flow itself is refused.)
    let generic = messages_of(
        "@acme/p",
        &[(
            "lib",
            "export const copy: <T>(s: { readonly length: number }) => T[] = Array.from;\n",
        )],
    );
    assert_eq!(generic.len(), 1, "{generic:#?}");
    assert!(
        generic[0].starts_with("this compiler cannot lower a value of the type"),
        "{generic:#?}"
    );
    // What stays in the package, and a function type of the program's.
    for source in [
        "const from = Array.from;\nexport function copy(xs: number[]): number[] { return from(xs); }\n",
        "interface Tools { copy: typeof Array.from }\nconst tools: Tools = { copy: Array.from };\nexport function copy(xs: number[]): number[] { return tools.copy(xs); }\n",
        "export const copy: (xs: Iterable<number>) => number[] = Array.from;\n",
    ] {
        assert_eq!(
            messages_of("@acme/p", &[("lib", source)]),
            Vec::<String>::new(),
            "{source}"
        );
    }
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
    // (The operator rejected the class base that would hold it, CD-044.) A
    // protected and a `#` member alike, under an interface between them; and
    // the repair the note gives, the class itself.
    for member in [
        "protected secret: number = 1;",
        "#secret: number = 1; get(): number { return this.#secret; }",
    ] {
        let source = format!(
            "class Hidden {{ {member} }}\ninterface Between extends Hidden {{ kind: string; }}\nexport interface Open extends Between {{ name: string; }}\n"
        );
        let name = if member.starts_with('#') {
            "#secret"
        } else {
            "secret"
        };
        assert_eq!(
            messages_of("@acme/p", &[("lib", &source)]),
            [not_lowered(&format!(
                "the interface `Open`, which a package exports, over a class's non-public member `{name}`"
            ))],
            "{member}"
        );
    }
    // A symbol's key is named as written, beside the errors of the symbol
    // itself.
    let keyed = messages_of(
        "@acme/p",
        &[(
            "lib",
            "class Hidden { private [Symbol.iterator](): number { return 1; } }\nexport interface Open extends Hidden { name: string; }\n",
        )],
    );
    let refusal = |member: &str| {
        not_lowered(&format!(
            "the interface `Open`, which a package exports, over a class's non-public member `{member}`"
        ))
    };
    assert!(keyed.contains(&refusal("[Symbol.iterator]")), "{keyed:?}");
    // Another package's class: its declaration gives a consumer the names of
    // its `private` members, and that it has a `#` one, not which.
    for (member, name) in [("private secret", "secret"), ("#secret", "#…")] {
        let source = format!("export class Hidden {{ {member}: number = 1; }}\n");
        let base = lowered(&[("lib", &source)]).declaration;
        let checked = check_against(
            "@acme/q",
            &[(
                "lib",
                "import { Hidden } from \"@acme/p\";\nexport interface Open extends Hidden { name: string; }\n",
            )],
            None,
            &[&base],
        )
        .unwrap();
        let messages: Vec<&str> = checked
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.as_str())
            .collect();
        assert_eq!(messages, [refusal(name)], "{member}");
    }
    lowered(&[(
        "lib",
        "export class Hidden { private secret: number = 1; get(): number { return this.secret; } }\n",
    )]);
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
        "export class Shape {\n  kind: string = \"\";\n  isRound(): this is Round { return this instanceof Round; }\n}\nexport class Round extends Shape { radius: number = 1; }\nexport interface Checked {\n  ok(): this is Valid;\n}\nexport interface Valid extends Checked { value: number; }\n",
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
            function("%23hidden#<get>"),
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
fn a_static_accessor_a_class_inherits_from_one_its_package_does_not_export_is_its_own() {
    // `Shown` lists the hidden class's halves as its own (D-756): the
    // getter an alias of `Hidden`'s, which reads no `this`, and the one
    // that reads `this` the copy run on `Shown`.
    let inherited = "class Hidden {\n  static n: number = 1;\n  static get size(): number { return 1; }\n  static get twice(): number { return this.n * 2; }\n}\nexport class Shown extends Hidden {}\n";
    let checked = lowered(&[("lib", inherited)]);
    let listed = listed_statics(&checked, "Shown");
    assert!(
        listed.contains(&"get size -> mod:@acme/p#lib#Hidden#static#size#<get>".to_string()),
        "{listed:?}"
    );
    assert!(
        listed
            .iter()
            .any(|half| half.starts_with("get twice -> Shown#static#") && half.contains("#<copy>")),
        "{listed:?}"
    );
    assert_eq!(
        script_messages(
            &[("lib", inherited)],
            "import { Shown } from \"@acme/p\";\nfunction main(): number {\n  Shown.n = 5;\n  return Shown.size + Shown.twice + Shown.n;\n}\n"
        ),
        Vec::<String>::new()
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
fn a_type_only_values_use_under_a_directive_is_the_pins_error() {
    // TS1362 (JavaScript has no value of the name, I-646), which a
    // suppression directive does not hide (row `suppression-directives`):
    // the error covers the use, with the directive's warning, no refusal
    // ("the reference to `T`" of its static's read is not reported).
    let messages = script_messages(
        &TYPE_ONLY,
        "import { Hidden, T } from \"@acme/p\";\nfunction main(): number {\n  // @ts-ignore\n  const h = new Hidden();\n  // @ts-ignore\n  return h.y + T.s;\n}\n",
    );
    assert_eq!(
        messages,
        [
            "'Hidden' cannot be used as a value because it was exported using 'export type'.",
            "'T' cannot be used as a value because it was exported using 'export type'.",
            WARNING,
            WARNING,
        ]
    );
    // A type-only import's name (TS1361).
    assert_eq!(
        script_messages(
            &TYPE_ONLY,
            "import type { C } from \"@acme/p\";\nfunction main(): number {\n  // @ts-ignore\n  const c = new C();\n  return 1;\n}\n",
        ),
        [
            "'C' cannot be used as a value because it was imported using 'import type'.",
            WARNING,
        ]
    );
    // A class of the script extending one.
    let messages = script_messages(
        &TYPE_ONLY,
        "import { T } from \"@acme/p\";\n// @ts-ignore\nclass M extends T {}\nfunction main(): number {\n  return 1;\n}\n",
    );
    assert_eq!(
        messages,
        [
            "'T' cannot be used as a value because it was exported using 'export type'.",
            WARNING,
        ]
    );
}

/// A package whose class `Box` has `private` statics (a method, a field,
/// a getter, and a key naming the field) and a public one, and a subclass
/// `Sub`; its own code reads them through element accesses.
const PRIVATE_STATICS: [(&str, &str); 1] = [(
    "lib",
    "export class Box {\n  private static pm(): number { return 1; }\n  private static pf: number = 2;\n  private static get pg(): number { return 3; }\n  private static pk: \"pf\" = \"pf\";\n  static tag: number = 4;\n  static read(): number { return Box[\"pm\"]() + Box.pf; }\n}\nexport class Sub extends Box {}\nexport function boxPf(): number { return Box[\"pf\"]; }\n",
)];

#[test]
fn a_delete_of_another_packages_private_static_is_its_one_refusal() {
    let refused = |read: &str| {
        not_lowered(&format!(
            "the private static `{read}` of another package's class"
        ))
    };
    // A `delete` of another package's private static (TS2790, as it is no
    // optional property, or TS2703 through `!` and `as`; a directive hides
    // neither, row `suppression-directives`) is the use of it: the
    // access's refusal is the one refusal of the `delete`, through
    // parentheses, `!` and `as` (D-761 (9)), its own part that the fixed
    // program refuses too (I-658), so the error around it does not cover
    // it. Row `delete`'s error (PRF-013) leaves where the pin reports one.
    let warning =
        "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
            .to_string();
    let optional = "The operand of a 'delete' operator must be optional.".to_string();
    let reference = "The operand of a 'delete' operator must be a property reference.".to_string();
    let mut expected = vec![
        optional.clone(),
        optional.clone(),
        reference.clone(),
        reference,
    ];
    expected.extend(vec![warning.clone(); 4]);
    expected.extend(vec![refused("Box[\"pf\"]"); 4]);
    assert_eq!(
        script_messages(
            &PRIVATE_STATICS,
            "import { Box } from \"@acme/p\";\nfunction main(): void {\n  // @ts-ignore\n  delete Box[\"pf\"];\n  // @ts-ignore\n  delete (Box[\"pf\"]);\n  // @ts-ignore\n  delete Box[\"pf\"]!;\n  // @ts-ignore\n  delete (Box[\"pf\"] as number);\n}\n",
        ),
        expected
    );
    // So in a static's body a package's subclass copies (`static_copies`):
    // the copy's refusal of the `delete` is within the use too (beside
    // the pin's error, once, at the written `delete`).
    let dependency = lowered(&PRIVATE_STATICS).declaration;
    let copied = check_against(
        "@acme/q",
        &[(
            "lib",
            "import { Box } from \"@acme/p\";\nexport class Base {\n  static x: number = 1;\n  static m(): number {\n    // @ts-ignore\n    delete Box[\"pf\"];\n    return this.x;\n  }\n}\nexport class Sub extends Base {}\n",
        )],
        None,
        &[&dependency],
    )
    .unwrap();
    assert_eq!(
        copied
            .diagnostics
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect::<Vec<_>>(),
        [optional, warning, refused("Box[\"pf\"]")]
    );
}

#[test]
fn a_private_static_of_another_packages_class_is_a_planned_refusal() {
    // TypeScript accepts an element access of a `private` static and
    // JavaScript runs it, but a package exports no private static, so the
    // program would not link (I-658, CD-045). Each access is its one
    // error: read, written, called, through a subclass, `this`, `super`,
    // a value of `typeof Box`, and a key that reads one. A property
    // access's TS2341 (I-647), which a suppression directive does not hide
    // (row `suppression-directives`), is the pin's error, which covers the
    // use, with the directive's warning.
    let messages = script_messages(
        &PRIVATE_STATICS,
        "import { Box, Sub } from \"@acme/p\";\nclass Mine extends Box {\n  static run(): number { return this[\"pm\"]() + super[\"pm\"](); }\n}\nfunction viaValue(c: typeof Box): number { return c[\"pm\"](); }\nfunction main(): number {\n  // @ts-ignore\n  const a = Box.pm();\n  Box[\"pf\"] = 5;\n  Sub[\"pf\"] += 1;\n  return a + Box[\"pm\"]() + Sub[\"pg\"] + Box[Box[\"pk\"]] + Mine.run() + viaValue(Box);\n}\n",
    );
    let refused = |read: &str| {
        not_lowered(&format!(
            "the private static `{read}` of another package's class"
        ))
    };
    assert_eq!(
        messages,
        [
            "Property 'pm' is private and only accessible within class 'Box'.".to_string(),
            WARNING.to_string(),
            refused("this[\"pm\"]"),
            refused("super[\"pm\"]"),
            not_lowered("the type `typeof Box`"),
            refused("c[\"pm\"]"),
            refused("Box[\"pf\"]"),
            refused("Sub[\"pf\"]"),
            refused("Box[\"pm\"]"),
            refused("Sub[\"pg\"]"),
            refused("Box[Box[\"pk\"]]"),
            refused("Box[\"pk\"]"),
        ]
    );
    // Without the directive the pin's TS2341 is the use's error alone too.
    let messages = script_messages(
        &PRIVATE_STATICS,
        "import { Box } from \"@acme/p\";\nfunction main(): number {\n  return Box.pm();\n}\n",
    );
    assert_eq!(
        messages,
        ["Property 'pm' is private and only accessible within class 'Box'."]
    );
    // Within a call the program reports another error at (TS2304 at the
    // callee): the access is no part of that error, and stays refused.
    assert_eq!(
        script_messages(
            &PRIVATE_STATICS,
            "import { Box } from \"@acme/p\";\nfunction main(): number {\n  return missing(Box[\"pm\"]());\n}\n",
        ),
        [
            "Cannot find name 'missing'.".to_string(),
            refused("Box[\"pm\"]"),
        ]
    );
    // A `private` instance member and a `protected` static of another
    // package's class, by their keys: on its objects and exported, so
    // they lower.
    assert_eq!(
        script_messages(
            &[(
                "lib",
                "export class K { private s: number = 1; }\nexport class Base { protected static made: number = 2; }\n",
            )],
            "import { K, Base } from \"@acme/p\";\nfunction main(): number {\n  return new K()[\"s\"] + Base[\"made\"];\n}\n",
        ),
        Vec::<String>::new()
    );
    // Places are of their file: the pin's TS2341 (which the directive does
    // not hide) and the directive's warning in `lib`, the refusal and the
    // directive's warning in `b`, each at its own module's offsets.
    let dependency = lowered(&PRIVATE_STATICS).declaration;
    let modules = [
        (
            "lib",
            "import { Box } from \"@acme/p\";\n// @ts-ignore\nconst v = Box.pm();\nexport { v };\nexport * from \"./b\";\n",
        ),
        (
            "b",
            "import { Box } from \"@acme/p\";\n// @ts-ignore\nconst w = Box;\nexport {};\n",
        ),
    ];
    let checked = check_against("@acme/q", &modules, None, &[&dependency]).unwrap();
    let found: Vec<(u32, u32, String)> = checked
        .diagnostics
        .iter()
        .map(|diagnostic| {
            (
                diagnostic.span.start,
                diagnostic.span.end,
                diagnostic.message.clone(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (
                59,
                61,
                "Property 'pm' is private and only accessible within class 'Box'.".to_string()
            ),
            (31, 44, WARNING.to_string()),
            (31, 44, WARNING.to_string()),
            (55, 58, not_lowered("the reference to `Box`")),
        ]
    );
    // A public static by its key, and a `private` static of the script's
    // own class, lower (the package's own reads did, `lowered`).
    assert_eq!(
        script_messages(
            &PRIVATE_STATICS,
            "import { Box, boxPf } from \"@acme/p\";\nclass Own {\n  private static q(): number { return 6; }\n}\nfunction main(): number {\n  return Box[\"tag\"] + Box.read() + boxPf() + Own[\"q\"]();\n}\n",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn many_accesses_of_another_packages_private_statics_are_refused_in_bounded_time() {
    // 6,000 functions of two accesses each, one of them within another's
    // key: one walk of the program, and each refusal kept or dropped by a
    // search of the merged places (D-759). (Functions, as one body of
    // 6,000 statements is the pin's TS2563, which covers them.)
    const N: usize = 6_000;
    let functions = (0..N)
        .map(|i| {
            format!("function f{i}(): number {{\n  return Box[\"pm\"]() + Sub[Box[\"pk\"]];\n}}")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let source = format!("import {{ Box, Sub }} from \"@acme/p\";\n{functions}\n");
    let package = lowered(&PRIVATE_STATICS).declaration;
    let started = std::time::Instant::now();
    let messages = script_messages_against(&package, &source);
    assert_eq!(messages.len(), 3 * N);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(60),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn a_write_of_another_packages_readonly_static_under_a_directive_is_the_pins_error() {
    // TS2540, which a suppression directive does not hide (row
    // `suppression-directives`): the pin's error covers the write (by name,
    // compound, or by a key), with the directive's warning, no refusal. With
    // no directive TS2540 is the program's error alone; a read lowers.
    let package = [(
        "lib",
        "export class Base {\n  static readonly fixed: number = 5;\n}\nexport class Mid extends Base {}\n",
    )];
    for target in [
        "Mid.fixed = 3",
        "Base.fixed = 3",
        "Mid.fixed += 3",
        "Mid[\"fixed\"] = 3",
        "Mid[\"fixed\"] += 3",
    ] {
        assert_eq!(
            script_messages(
                &package,
                &format!(
                    "import {{ Base, Mid }} from \"@acme/p\";\nfunction main(): number {{\n  // @ts-ignore\n  {target};\n  return Base.fixed;\n}}\n"
                ),
            ),
            [
                "Cannot assign to 'fixed' because it is a read-only property.",
                WARNING
            ],
            "{target}"
        );
    }
    assert_eq!(
        script_messages(
            &package,
            "import { Mid } from \"@acme/p\";\nfunction main(): number {\n  Mid.fixed = 3;\n  return Mid.fixed;\n}\n"
        ),
        ["Cannot assign to 'fixed' because it is a read-only property."]
    );
    assert_eq!(
        script_messages(
            &package,
            "import { Mid } from \"@acme/p\";\nfunction main(): number {\n  return Mid.fixed;\n}\n"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn many_uses_of_a_type_only_name_are_found_in_bounded_time() {
    // 200,000 value uses of a type-only name in one array literal, each
    // the pin's TS1361: their names are found in the one walk of the
    // program (D-761), not by a descent per diagnostic that scans each
    // level's children (quadratic in the array's width).
    const N: usize = 200_000;
    let package = lowered(&[("lib", "export class C {\n  x: number = 1;\n}\n")]).declaration;
    let source = format!(
        "import type {{ C }} from \"@acme/p\";\nexport const all: number[] = [{}];\n",
        vec!["new C().x"; N].join(", ")
    );
    let started = std::time::Instant::now();
    let messages = script_messages_against(&package, &source);
    let elapsed = started.elapsed();
    assert_eq!(messages.len(), N);
    assert!(elapsed < std::time::Duration::from_secs(20), "{elapsed:?}");
}

#[test]
fn a_class_inheriting_many_static_accessors_is_listed_in_bounded_time() {
    // 64,000 static accessors of a base, inherited by an exported class
    // and a hidden one: each owner's halves are indexed by name once
    // (D-761), not scanned per listed name (quadratic in the accessors).
    const N: usize = 64_000;
    let mut source = String::from("export class B {\n");
    for i in 0..N {
        writeln!(
            source,
            "  static get a{i}(): number {{ return {i}; }}\n  static set a{i}(v: number) {{}}"
        )
        .unwrap();
    }
    source.push_str("}\nexport class D extends B {}\nclass H extends B {}\n");
    let started = std::time::Instant::now();
    let checked = lowered(&[("lib", source.as_str())]);
    let elapsed = started.elapsed();
    let TypeKind::Class {
        static_accessors, ..
    } = &checked.declaration.types["D"].kind
    else {
        panic!("a class");
    };
    assert_eq!(static_accessors.len(), 2 * N);
    assert!(elapsed < std::time::Duration::from_secs(20), "{elapsed:?}");
}

#[test]
fn a_deep_chain_of_exported_classes_is_listed_and_read_in_bounded_time() {
    // 300 classes, each below the one before (a deeper chain costs more in
    // the lowering of the classes themselves, I-361), list the statics of the
    // first (CD-046's marks decided the bases first, each class once), and a
    // script reads, calls and writes them through the last and through a
    // class of its own below it, 3,000 times each.
    const DEPTH: usize = 300;
    const USES: usize = 3_000;
    let mut source = String::from(
        "export class C0 {\n  static s: number = 1;\n  static m(): number { return 2; }\n  static who(): number { return this.s; }\n}\n",
    );
    for i in 1..DEPTH {
        writeln!(source, "export class C{i} extends C{} {{}}", i - 1).unwrap();
    }
    let started = std::time::Instant::now();
    let checked = lowered(&[("lib", source.as_str())]);
    let last = format!("C{}", DEPTH - 1);
    assert_eq!(
        inherited_marks(&checked, &last),
        ["m", "s", "who"].map(|name| (name.to_string(), Some("@acme/p#C0".to_string())))
    );
    let uses = (0..USES)
        .map(|i| {
            format!("function f{i}(): number {{\n  {last}.s = Mine.s + {last}.m() + Mine.m();\n  Mine.s = 1;\n  return Mine.s;\n}}")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let script =
        format!("import {{ {last} }} from \"@acme/p\";\nclass Mine extends {last} {{}}\n{uses}");
    assert_eq!(
        script_messages_against(&checked.declaration, &script),
        Vec::<String>::new()
    );
    let elapsed = started.elapsed();
    assert!(elapsed < std::time::Duration::from_secs(20), "{elapsed:?}");
}

#[test]
fn the_statics_of_many_hidden_classes_are_completed_in_bounded_time() {
    // 100 hidden classes of 10 statics, each below the one before, and an
    // exported class below each, which lists every static above it (50,000
    // marks), read and written by a script.
    const HIDDEN: usize = 100;
    let mut source = String::from("class H0 {}\n");
    let mut uses = String::new();
    for i in 1..=HIDDEN {
        writeln!(source, "class H{i} extends H{} {{", i - 1).unwrap();
        for k in 0..5 {
            writeln!(
                source,
                "  static s{i}_{k}: number = 1;\n  static m{i}_{k}(): number {{ return 2; }}"
            )
            .unwrap();
        }
        writeln!(source, "}}\nexport class E{i} extends H{i} {{}}").unwrap();
        writeln!(uses, "  E{i}.s1_0 = E{i}.m1_0() + E{i}.s{i}_4;").unwrap();
    }
    let package = lowered(&[("lib", source.as_str())]).declaration;
    let names: Vec<String> = (1..=HIDDEN).map(|i| format!("E{i}")).collect();
    let script = format!(
        "import {{ {} }} from \"@acme/p\";\nfunction main(): void {{\n{uses}}}\n",
        names.join(", ")
    );
    let started = std::time::Instant::now();
    assert_eq!(
        script_messages_against(&package, &script),
        Vec::<String>::new()
    );
    let elapsed = started.elapsed();
    assert!(elapsed < std::time::Duration::from_secs(20), "{elapsed:?}");
}

#[test]
fn many_slots_of_a_deep_chain_are_completed_in_bounded_time() {
    // A declaration of upstream's form (D-1319): a chain of 300 classes,
    // each with a slot for each of the 100 static fields of the first.
    const DEPTH: usize = 300;
    const FIELDS: usize = 100;
    let mut source = String::from("export class C0 {\n");
    for k in 0..FIELDS {
        writeln!(source, "  static f{k}: number = {k};").unwrap();
    }
    source.push_str("}\n");
    for i in 1..DEPTH {
        writeln!(source, "export class C{i} extends C{} {{}}", i - 1).unwrap();
    }
    let mut package = lowered(&[("lib", source.as_str())]).declaration;
    for (name, symbol) in &mut package.types {
        let TypeKind::Class {
            static_accessors, ..
        } = &mut symbol.kind
        else {
            panic!("a class");
        };
        static_accessors.clear();
        if name != "C0" {
            for k in 0..FIELDS {
                let field = format!("f{k}");
                let slot = submilli_front_end::mangle::static_member(&symbol.mangled_name, &field);
                let flag = submilli_front_end::mangle::extend(&slot, "own");
                package.runtime_globals.insert(slot, Type::Number);
                package.runtime_globals.insert(flag, Type::Boolean);
            }
        }
    }
    let last = DEPTH - 1;
    let script = format!(
        "import {{ C0, C{last} }} from \"@acme/p\";\nfunction main(): number {{\n  C{last}.f7 = 3;\n  return C0.f7 + C{last}.f7;\n}}\n"
    );
    let started = std::time::Instant::now();
    assert_eq!(
        script_messages_against(&package, &script),
        Vec::<String>::new()
    );
    let elapsed = started.elapsed();
    assert!(elapsed < std::time::Duration::from_secs(20), "{elapsed:?}");
}

#[test]
fn many_fields_of_many_hidden_classes_are_completed_in_bounded_time() {
    // D-1368: a chain of 200 classes that a package of upstream's does not
    // export, each with a static field of its own, and an exported class
    // below each, with a slot for each field above it (20,000).
    const DEPTH: usize = 200;
    let mut source = String::new();
    for i in 0..DEPTH {
        let above = match i.checked_sub(1) {
            Some(above) => format!(" extends H{above}"),
            None => String::new(),
        };
        writeln!(
            source,
            "class H{i}{above} {{\n  static f{i}: number = {i};\n}}\nexport class E{i} extends H{i} {{}}"
        )
        .unwrap();
    }
    let names: Vec<[String; 3]> = (0..DEPTH)
        .map(|i| [format!("H{i}"), format!("E{i}"), format!("f{i}")])
        .collect();
    let (mut declared, mut slots) = (Vec::new(), Vec::new());
    for (i, [hidden, exported, own]) in names.iter().enumerate() {
        declared.push((hidden.as_str(), own.as_str(), Type::Number));
        for [_, _, field] in &names[..=i] {
            slots.push((exported.as_str(), field.as_str(), Type::Number));
            if field != own {
                slots.push((hidden.as_str(), field.as_str(), Type::Number));
            }
        }
    }
    let package = declared_by_upstream(&source, &declared, &slots);
    let last = DEPTH - 1;
    let script = format!(
        "import {{ E{last} }} from \"@acme/p\";\nfunction main(): number {{\n  E{last}.f0 = 3;\n  return E{last}.f0 + E{last}.f{last};\n}}\n"
    );
    let started = std::time::Instant::now();
    assert_eq!(
        script_messages_against(&package, &script),
        Vec::<String>::new()
    );
    let elapsed = started.elapsed();
    assert!(elapsed < std::time::Duration::from_secs(20), "{elapsed:?}");
}

#[test]
fn many_accesses_by_a_key_of_many_names_are_searched_in_bounded_time() {
    // I-660's search: 300 reads of a class by a key of 300 names, the last
    // one a `private` static's.
    const NAMES: usize = 300;
    const READS: usize = 300;
    let mut source = String::from("export class Box {\n  private static hidden: number = 0;\n");
    let mut key = String::from("\"hidden\"");
    for i in 0..NAMES {
        writeln!(source, "  static s{i}: number = {i};").unwrap();
        write!(key, " | \"s{i}\"").unwrap();
    }
    source.push_str("}\n");
    let package = lowered(&[("lib", source.as_str())]).declaration;
    let reads = (0..READS)
        .map(|i| format!("function f{i}(k: Key): number {{\n  return Box[k];\n}}"))
        .collect::<Vec<_>>()
        .join("\n");
    let script = format!("import {{ Box }} from \"@acme/p\";\ntype Key = {key};\n{reads}");
    let started = std::time::Instant::now();
    let messages = script_messages_against(&package, &script);
    let elapsed = started.elapsed();
    assert_eq!(messages.len(), READS);
    assert!(elapsed < std::time::Duration::from_secs(20), "{elapsed:?}");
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
    assert_eq!(checked.diagnostics[0].message, common::DEFAULT_EXPORT);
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
fn a_packages_static_method_read_as_a_value_lowers_where_it_reads_no_this() {
    // JavaScript calls a static method read as a value with `this`
    // `undefined`: one that reads no `this` is the package's function
    // (CD-042); one that does stays a planned refusal (I-357, INT-278). A
    // `super` call runs the package's method on the script's object.
    let modules = [(
        "lib",
        "export class Base {\n  static n: number = 4;\n  static label(): string { return \"base\"; }\n  static get_n(): number { return this.n; }\n  m(): string { return \"m\"; }\n}\nexport class Sub extends Base {}\n",
    )];
    for (class, method, refused) in [
        ("Base", "label", None),
        ("Sub", "label", None),
        ("Base", "get_n", Some("Base")),
        ("Sub", "get_n", Some("Sub")),
    ] {
        let value = format!(
            "import {{ {class} }} from \"@acme/p\";\nfunction main(): string {{\n  const f = {class}.{method};\n  return `${{f()}}`;\n}}\n"
        );
        let expected: Vec<String> = refused
            .map(|class| {
                not_lowered(&format!(
                    "the static method `{class}.{method}` of a package's class, which reads `this`, read as a value"
                ))
            })
            .into_iter()
            .collect();
        assert_eq!(
            script_messages(&modules, &value),
            expected,
            "{class}.{method}"
        );
    }
    // Called through its class, it lowers.
    let called = "import { Base } from \"@acme/p\";\nfunction main(): string {\n  return Base.label() + `${Base.get_n()}`;\n}\n";
    assert_eq!(script_messages(&modules, called), Vec::<String>::new());
    let call = "import { Base } from \"@acme/p\";\nclass Mine extends Base {\n  m(): string { return super.m() + \"!\"; }\n}\nfunction main(): string {\n  return new Mine().m();\n}\n";
    assert_eq!(script_messages(&modules, call), Vec::<String>::new());
}

#[test]
fn a_write_of_a_static_through_a_packages_subclass_is_its_own_propertys() {
    // JavaScript's `Sub.count = 9` defines `Sub`'s own property: `Sub`
    // lists it, its halves `Sub`'s shadow over `Base.count` (D-756).
    let checked = lowered(&STATICS);
    let listed = listed_statics(&checked, "Sub");
    assert!(listed.contains(&"label()".to_string()), "{listed:?}");
    assert!(
        listed
            .iter()
            .any(|half| half.starts_with("get count -> ") && half.contains("#<own>")),
        "{listed:?}"
    );
    assert!(
        listed
            .iter()
            .any(|half| half.starts_with("set count -> ") && half.contains("#<own>")),
        "{listed:?}"
    );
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
            Vec::<String>::new(),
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
        assert_eq!(messages, [common::DEFAULT_EXPORT], "{default}");
    }
    // An expression's: its import, called and read.
    let a = "const o = { b(): number { return 1; } };\nexport default o.b;\n";
    for lib in [
        "import d from \"./a\";\nexport function f(): number { return d(); }\n",
        "import d from \"./a\";\nexport function f(): number { const g = d; return g(); }\n",
        "import { default as d } from \"./a\";\nexport function f(): number { return d(); }\n",
        // Read off the module's namespace.
        "import * as ns from \"./a\";\nexport function f(): number { return ns.default(); }\n",
        "import * as ns from \"./a\";\nexport const n: number = ns[\"default\"]();\n",
        // Through parentheses, and by a pattern (I-1046).
        "import * as ns from \"./a\";\nexport function f(): number { return (ns).default(); }\n",
        "import * as ns from \"./a\";\nexport const n: number = ((ns))[\"default\"]();\n",
        "import * as ns from \"./a\";\nexport function f(): number { const { default: h } = ns; return h(); }\n",
        "import * as ns from \"./a\";\nexport function f(): number { const { \"default\": h } = (ns); return h(); }\n",
    ] {
        let messages = messages_of("@acme/p", &[("lib", lib), ("a", a)]);
        assert_eq!(messages, [common::DEFAULT_EXPORT], "{lib}");
    }
    // A pattern of another name too reads the namespace as a value.
    let messages = messages_of(
        "@acme/p",
        &[
            (
                "lib",
                "import * as ns from \"./a\";\nexport function f(): number { const { default: h, k } = ns; return h() + k; }\n",
            ),
            (
                "a",
                "const o = { b(): number { return 1; } };\nexport const k = 1;\nexport default o.b;\n",
            ),
        ],
    );
    assert!(
        messages.len() == 2
            && messages
                .iter()
                .any(|message| message.contains("namespace `ns`")),
        "{messages:#?}"
    );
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
fn a_cycle_of_bases_across_modules_at_one_offset_is_the_pins_errors() {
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
    // The pin's errors of each class (TS2506, TS7022), which a suppression
    // directive does not hide (row `suppression-directives`) and which
    // cover the cycle (no refusal of it), STC0029's error, and each
    // directive's warning.
    assert_eq!(
        messages,
        [
            "'B' is referenced directly or indirectly in its own base expression.",
            "'B' implicitly has type 'any' because it does not have a type annotation and is referenced directly or indirectly in its own initializer.",
            "'A' is referenced directly or indirectly in its own base expression.",
            "'A' implicitly has type 'any' because it does not have a type annotation and is referenced directly or indirectly in its own initializer.",
            "circular import: bbb -> lib -> bbb",
            WARNING,
            WARNING,
        ]
    );
}

#[test]
fn a_circular_imports_error_covers_each_read_of_what_it_imports() {
    let at_lib = [
        "export const y: number = a;",
        "export const y: number = a + 1;",
        "export const y = (): number => a;",
        "export const y: number = f();",
        "export const y: () => number = f;",
        "export const y = new C();",
        "export class D extends C {}",
        "export const y: E = E.A;",
        "export function g(x: T): I { return { x: x.x }; }",
        "export { a as y };",
        "export const y = { a };",
        "export const y = o.k;",
        "export const y = o[\"k\"];",
        "export const y = o.m();",
        "export const y = o.m;",
        "export const y = o?.k;",
        "export const y = [...o.l].length;",
        "export const y = o.l[0] ?? o.l.length;",
        "export const { k: y } = o;",
        "export const y = () => { o.k = 2; o.k += 1; o.k++; };",
        "export const y = `${o.k}${o}` + (o.k > 1 ? o.m() : -o.k);",
        "export const y = () => { for (const v of o.l) { o.m(); } switch (o.k) { case 1: return a; } return f(); };",
    ];
    for reads in at_lib {
        let b = format!(
            "import {{ a, f, o, C, E, T, I }} from \"./lib\";\n{reads}\nexport const z = 1;\n"
        );
        let lib = "import { z } from \"./b\";\nexport const a: number = z;\n\
                   export const o = { k: 1, l: [1], m: () => 2 };\n\
                   export function f(): number { return z; }\nexport class C { v = z; }\n\
                   export enum E { A, B }\nexport type T = { x: number };\n\
                   export interface I { x: number }\n";
        assert_eq!(
            messages_of("@acme/p", &[("lib", lib), ("b", &b)]),
            ["circular import: b -> lib -> b"],
            "{reads}"
        );
    }
    // Through a namespace import: the member, a member of it, a call.
    for reads in [
        "L.a",
        "L.f()",
        "L.o.k",
        "L.o[\"k\"]",
        "L.o.k + L.o.m()",
        "[L.o].length",
    ] {
        let b = format!(
            "import * as L from \"./lib\";\nexport const y: number = {reads};\nexport const z = 1;\n"
        );
        let lib = "import * as B from \"./b\";\nexport const a: number = B.z;\n\
                   export const o = { k: 1, m: () => 2 };\n\
                   export function f(): number { return B.z; }\n";
        assert_eq!(
            messages_of("@acme/p", &[("lib", lib), ("b", &b)]),
            ["circular import: b -> lib -> b"],
            "{reads}"
        );
    }
}

/// A constant enum's import is elided, so its module may be evaluated after
/// the reader's with no circle: the members are their values, and no error is
/// taken for granted.
#[test]
fn a_constant_enum_of_a_module_evaluated_later_is_read_with_no_circle() {
    for read in ["K.A", "K[\"A\"]", "K.A + 1", "((): K => K.A)()"] {
        let b = format!("import {{ K }} from \"./kinds\";\nexport const x: number = {read};\n");
        let root =
            "import { x } from \"./b\";\nimport { y } from \"./kinds\";\nexport const z = x + y;\n";
        let kinds = "export const enum K { A = 1, B }\nexport const y = 2;\n";
        lowered(&[("lib", root), ("b", &b), ("kinds", kinds)]);
        lowered(&[("lib", root), ("kinds", kinds), ("b", &b)]);
    }
}

/// A cast to a package's enum, whose members the tree does not declare, is
/// tested for its values under its name too (D-1059).
#[test]
fn a_cast_to_an_imported_enum_is_checked_by_its_name() {
    let tree = script_tree(
        &[("lib", "export enum C { A = \"a\", B = \"b\" }\n")],
        "import { C } from \"@acme/p\";\nfunction f(u: unknown): C[] { return u as C[]; }\nfunction main(): void {}\n",
    );
    let checks: Vec<Type> = (0..tree.exprs_len())
        .filter_map(|index| {
            let id = submilli_front_end::ExprId(u32::try_from(index).unwrap());
            match &tree.try_expr(id).unwrap().kind {
                TypedExprKind::Cast {
                    check: Some(check), ..
                } => Some((**check).clone()),
                _ => None,
            }
        })
        .collect();
    let [Type::Array(element)] = checks.as_slice() else {
        panic!("{checks:?}");
    };
    let Type::Alias { name, ty, .. } = &**element else {
        panic!("{element:?}");
    };
    assert_eq!(name, "C");
    assert_eq!(ty.to_string(), "\"a\" | \"b\"");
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
fn a_static_inherited_from_a_base_the_root_does_not_export_is_listed_as_its_own() {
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
        Vec::<String>::new()
    );
    let checked = lowered(&[
        (
            "lib",
            "import { C } from \"./a\";\nexport class D extends C {}\n",
        ),
        base,
    ]);
    let listed = listed_statics(&checked, "D");
    assert!(listed.contains(&"m()".to_string()), "{listed:?}");
    assert!(
        listed
            .iter()
            .any(|half| half.starts_with("set s -> ") && half.contains("#<own>")),
        "{listed:?}"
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
    // the first class's static through the last subclass: each class
    // lists the inherited field as its own property (D-756), so the
    // script lowers, the listing having walked each chain once.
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
    assert!(messages.is_empty(), "{messages:?}");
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
fn a_packages_static_accessor_run_on_a_subclass_lowers_where_it_reads_no_this() {
    // As a package's other statics: run on a script's subclass (its `this`
    // and `super` too), the package's functions (CD-042).
    let source = |property: &str| {
        format!(
            "import {{ Box }} from \"@acme/p\";\nclass Mine extends Box {{\n  static f(): number {{ return this.{property} + super.{property}; }}\n}}\nfunction main(): number {{\n  Mine.{property} = 5;\n  return Mine.{property} + Mine.f();\n}}\n"
        )
    };
    assert_eq!(
        script_messages(&STATIC_ACCESSORS, &source("count")),
        Vec::<String>::new()
    );
    // Each half has its own flag: a getter that reads none lowers beside a
    // setter that does, whose uses are refused.
    let halves = [(
        "lib",
        "export class Box {\n  static n: number = 1;\n  static get count(): number { return Box.n; }\n  static set count(v: number) { this.n = v; }\n  static get other(): number { return this.n; }\n  static set other(v: number) { Box.n = v; }\n}\n",
    )];
    let refusal = |property: &str| {
        not_lowered(&format!(
            "the static `Box.{property}` of a package's class, run on `Mine`"
        ))
    };
    assert_eq!(
        script_messages(&halves, &source("count")),
        [refusal("count")]
    );
    assert_eq!(
        script_messages(&halves, &source("other")),
        vec![refusal("other"); 2]
    );
    let compound = "import { Box } from \"@acme/p\";\nclass Mine extends Box {}\nfunction main(): number {\n  Mine.count += 5;\n  Mine.other += 5;\n  return 0;\n}\n";
    assert_eq!(
        script_messages(&halves, compound),
        [refusal("count"), refusal("other")]
    );
    let sub = [(
        "lib",
        "export class Box {\n  static #n: number = 1;\n  static get count(): number { return Box.#n; }\n  static set count(v: number) { Box.#n = v; }\n}\nexport class Sub extends Box {}\n",
    )];
    // Through a package's subclass, its listed halves (D-756): lowered.
    assert_eq!(
        script_messages(
            &sub,
            "import { Sub } from \"@acme/p\";\nfunction main(): number {\n  Sub.count = 1;\n  return Sub.count;\n}\n"
        ),
        Vec::<String>::new()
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
        [common::write_only("w")]
    );
}

#[test]
fn a_packages_static_getter_beside_a_method_of_its_functions_name_lowers() {
    // The getter's function is `T#static#f#<get>`; the method named
    // `f#<get>` has a name of its own, its `#` escaped (SUB-2639), and a
    // consumer reads each (`static_accessors`' parity case runs both).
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
    assert_eq!(halves, ["@acme/p#T#static#f#<get>"]);
    assert_eq!(
        script_messages(
            &package,
            "import { T } from \"@acme/p\";\nfunction main(): number {\n  return T.f + T[\"f#<get>\"]();\n}\n"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_consumer_calls_a_static_accessors_half_by_the_function_its_declaration_names() {
    // The contract names a half's function by convention alone
    // (`StaticAccessorSig::function`): one of another name among its
    // class's statics is the one a read and a write call.
    let mut package = lowered(&STATIC_ACCESSORS).declaration;
    let Some(symbol) = package.types.get_mut("Box") else {
        panic!("{:#?}", package.types);
    };
    let class = symbol.mangled_name.clone();
    let getter = submilli_front_end::mangle::static_member(&class, "read#count");
    let setter = common::marked_static(&class, "count#<write>");
    let TypeKind::Class {
        static_accessors, ..
    } = &mut symbol.kind
    else {
        panic!("{symbol:#?}");
    };
    for half in static_accessors.iter_mut() {
        if half.accessor.name() == "count" {
            half.function = match half.accessor {
                AccessorSig::Getter { .. } => getter.clone(),
                AccessorSig::Setter { .. } => setter.clone(),
            };
        }
    }
    let source = "import { Box } from \"@acme/p\";\nfunction main(): number {\n  Box.count = 2;\n  return Box.count;\n}\n";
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
    let checked = FRONT_END
        .parse_script(source.to_string(), FileId(0))
        .check(&request)
        .unwrap();
    assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
    let tree = format!("{:?}", checked.typed_ast);
    for function in [&getter, &setter] {
        assert!(
            tree.contains(&format!("mangled: {function:?}")),
            "{function:?}"
        );
    }
}

#[test]
fn a_package_whose_name_is_escaped_exports_under_other_names() {
    // The package's name is escaped in its mangled names (SUB-2639): a
    // renamed function or constant, a value of another module and a class's
    // static are exported under names of the package.
    for package in ["@acme/a#b", "@acme/a%b"] {
        for modules in [
            &[(
                "lib",
                "function f(): number { return 1; }\nconst c: number = 1;\nexport { f as g, c as d };\n",
            )][..],
            &[
                ("lib", "export { f, C } from \"./m\";\n"),
                (
                    "m",
                    "export function f(): number { return 1; }\nexport class C {\n  static s: number = 1;\n  static m(): number { return C.s; }\n}\n",
                ),
            ],
        ] {
            assert_eq!(
                messages_of(package, modules),
                Vec::<String>::new(),
                "{package}: {modules:?}"
            );
        }
    }
}

#[test]
fn a_static_a_declaration_does_not_list_on_a_subclass_is_its_declaring_classs_or_refused() {
    // A declaration another compiler wrote lists on `Sub` no static it
    // inherits: a consumer reaches each at `Base`, as far as that gives
    // JavaScript's result on `Sub`; the others are refused, each note
    // naming its cause.
    let mut package = lowered(&[(
        "lib",
        "export class Base {\n  static n: number = 1;\n  static readonly k: number = 2;\n  static m(): number { return 7; }\n  static t(): number { return this.n; }\n}\nexport class Sub extends Base {}\n",
    )])
    .declaration;
    let TypeKind::Class {
        statics,
        static_fields,
        static_accessors,
        ..
    } = &mut package.types.get_mut("Sub").unwrap().kind
    else {
        panic!("a class");
    };
    assert!(statics.remove("m").is_some() && statics.remove("t").is_some());
    assert!(static_fields.remove("k").is_some() && static_accessors.len() == 2);
    static_accessors.clear();
    let notes = |read: &str| {
        script_diagnostics_against(
            &package,
            &format!(
                "import {{ Sub }} from \"@acme/p\";\nfunction main(): void {{\n  {read};\n}}\n"
            ),
        )
        .into_iter()
        .map(help_and_notes)
        .collect::<Vec<_>>()
    };
    for read in ["Sub.m()", "console.log(Sub.k)"] {
        assert!(notes(read).is_empty(), "{read}: {:?}", notes(read));
    }
    for (read, name, cause) in [
        ("Sub.t()", "t", "`Base.t` reads `this`"),
        (
            "console.log(Sub.n)",
            "n",
            "compiled by another compiler, does not say in its declaration",
        ),
        (
            "Sub.n = 3",
            "n",
            "compiled by another compiler, does not say in its declaration",
        ),
    ] {
        let helps = notes(read);
        let [(message, notes)] = helps.as_slice() else {
            panic!("{read}: {helps:?}");
        };
        assert_eq!(
            *message,
            not_lowered(&format!(
                "the static `Base.{name}` through `Sub`, a package's class that inherits it"
            ))
        );
        assert!(
            notes
                .iter()
                .any(|note| note.contains(cause) && note.contains("INT-278")),
            "{read}: {notes:?}"
        );
    }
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
    let elsewhere = common::marked_static(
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
    let failure = FRONT_END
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
    let package = lowered_beside_predicates(&package).declaration;
    assert_eq!(
        script_messages_against(
            &package,
            "import { isStr, W, c } from \"@acme/p\";\nimport type { Tree } from \"@acme/p\";\nfunction main(t: Tree): number {\n  t.ok();\n  t.check();\n  W.w = 1;\n  console.log(isStr(1));\n  return t.value + c().c;\n}\n"
        ),
        Vec::<String>::new()
    );
    // With no assertion, the receiver is not narrowed.
    assert_eq!(
        script_messages_against(
            &package,
            "import type { Tree } from \"@acme/p\";\nfunction main(t: Tree): number {\n  return t.value;\n}\n"
        ),
        ["Property 'value' does not exist on type 'Tree'."]
    );
}

#[test]
fn a_packages_class_lists_its_inherited_statics_but_the_private_and_its_own() {
    // D-756: a method and an accessor's halves (aliases of the base's,
    // none reading `this`), a `readonly` field (the base's global), a
    // writable field (the class's own property), a `protected` one too
    // (CD-046); a private static (by modifier or private name) and one the
    // class declares itself are not listed.
    let package = [(
        "lib",
        "export class Base {\n  private static p: number = 1;\n  static #q: number = 2;\n  private static pm(): number { return 1; }\n  protected static prot: number = 3;\n  static readonly fixed: number = 4;\n  static get g(): number { return 5; }\n  static set g(v: number) {}\n  static read(): number { return Base.#q + Base.p + Base.pm(); }\n  static mine(): number { return 0; }\n}\nexport class Sub extends Base {\n  static own: number = 6;\n  static override mine(): number { return 1; }\n}\n",
    )];
    let checked = lowered(&package);
    let mut listed = listed_statics(&checked, "Sub");
    listed.sort();
    assert_eq!(
        listed,
        [
            "field fixed",
            "field own",
            "get g -> Base#static#g#<get>",
            "get prot -> Sub#static#prot#<own>#<get>",
            "mine()",
            "read()",
            "set g -> Base#static#g#<set>",
            "set prot -> Sub#static#prot#<own>#<set>",
        ]
    );
    let TypeKind::Class {
        static_visibility, ..
    } = &checked.declaration.types["Sub"].kind
    else {
        panic!("a class");
    };
    assert_eq!(
        static_visibility.get("read"),
        Some(&submilli_front_end::Visibility::Public)
    );
    // Each names the class that declares it but `Sub`'s own.
    assert_eq!(
        inherited_marks(&checked, "Sub"),
        [
            ("fixed".to_string(), Some("@acme/p#Base".to_string())),
            ("g".to_string(), Some("@acme/p#Base".to_string())),
            ("mine".to_string(), None),
            ("own".to_string(), None),
            ("prot".to_string(), Some("@acme/p#Base".to_string())),
            ("read".to_string(), Some("@acme/p#Base".to_string())),
        ]
    );
    // A consumer's other subclass of `Base` reads the `protected` one
    // through its own class, `Base` and `Sub`, as TypeScript accepts
    // (TS2445 had `Sub` declared it).
    assert_eq!(
        script_messages(
            &package,
            "import { Base, Sub } from \"@acme/p\";\nclass Other extends Base {\n  static f(): number {\n    return Other.prot + Base.prot;\n  }\n  static h(): number {\n    Sub.prot = 9;\n    return Sub.prot;\n  }\n}\nfunction main(): number {\n  return Other.f() + Other.h();\n}\n",
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        script_messages(
            &package,
            "import { Sub } from \"@acme/p\";\nfunction main(): number {\n  return Sub.prot;\n}\n"
        ),
        [
            "Property 'prot' is protected and only accessible within class 'Base' and its subclasses."
        ]
    );
    // A consumer reads each through `Sub`; the private ones stay the
    // checker's errors.
    assert_eq!(
        script_messages(
            &package,
            "import { Sub } from \"@acme/p\";\nfunction main(): number {\n  Sub.g = 2;\n  return Sub.fixed + Sub.g + Sub.read() + Sub.own + Sub.mine();\n}\n"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        script_messages(
            &package,
            "import { Sub } from \"@acme/p\";\nfunction main(): number {\n  return Sub.p;\n}\n"
        ),
        ["Property 'p' is private and only accessible within class 'Base'."]
    );
}

#[test]
fn a_listed_static_named_as_an_own_propertys_function_is_listed_apart() {
    // `Sub`'s own property over `s` has the function
    // `Sub#static#s#<own>#<get>`; `Base`'s method of that name is listed
    // under a name of its own, its `#` escaped (SUB-2639), and a consumer
    // calls it through `Sub`.
    let package = [(
        "lib",
        "export class Base {\n  static s: number = 1;\n  static \"s#<own>#<get>\"(): number { return 7; }\n}\nexport class Sub extends Base {}\n",
    )];
    let checked = lowered(&package);
    let mut listed = listed_statics(&checked, "Sub");
    listed.sort();
    assert_eq!(
        listed,
        [
            "get s -> Sub#static#s#<own>#<get>",
            "s#<own>#<get>()",
            "set s -> Sub#static#s#<own>#<set>",
        ]
    );
    assert_eq!(
        script_messages(
            &package,
            "import { Sub } from \"@acme/p\";\nfunction main(): number {\n  return Sub[\"s#<own>#<get>\"]() + Sub.s;\n}\n"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_static_a_packages_class_inherits_from_another_packages_class() {
    // `@acme/q`'s `Mid extends Base` of `@acme/p`: `Mid` lists its own
    // property over `Base`'s writable field (its package writes it), but
    // not `Base`'s method, which a consumer reaches at `Base`: one that
    // reads no `this` lowers (CD-042), one that does is refused.
    let p = lowered(&STATICS).declaration;
    let q = check_against(
        "@acme/q",
        &[(
            "lib",
            "import { Base } from \"@acme/p\";\nexport class Mid extends Base {}\n",
        )],
        None,
        &[&p],
    )
    .unwrap();
    assert_eq!(q.diagnostics, []);
    let TypeKind::Class {
        statics,
        static_accessors,
        ..
    } = &q.declaration.types["Mid"].kind
    else {
        panic!("a class");
    };
    assert!(statics.is_empty(), "{statics:?}");
    let halves: Vec<&str> = static_accessors
        .iter()
        .map(|half| half.function.as_str())
        .collect();
    assert_eq!(
        halves,
        [
            "@acme/q#Mid#static#count#<own>#<get>",
            "@acme/q#Mid#static#count#<own>#<set>"
        ]
    );
    let messages = |source: &str| -> Vec<String> {
        match check_against("@acme/r", &[("lib", source)], None, &[&p, &q.declaration]) {
            Ok(checked) => checked.diagnostics,
            Err(error) => {
                assert!(error.fatal.is_none(), "{:?}", error.fatal);
                error.diagnostics
            }
        }
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
    };
    assert_eq!(
        messages(
            "import { Mid } from \"@acme/q\";\nexport function f(): number {\n  Mid.count = 2;\n  return Mid.count;\n}\n"
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        messages(
            "import { Mid } from \"@acme/q\";\nexport function f(): string {\n  return Mid.label();\n}\n"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_readonly_static_through_another_packages_subclass_is_the_declaring_classs() {
    // `@acme/q`'s `Mid extends Base` of `@acme/p` lists none of `Base`'s
    // statics (D-756): a read of its `readonly` field through `Mid` (by
    // its name or a key, or through a consumer's class below it by its
    // name, `super` or `this`) is the read of `Base`'s global, which no
    // TypeScript code gives a subclass an own property over (D-760). A
    // write stays the checker's error, and a method that reads `this` is
    // refused with the note of its cause.
    let p = lowered(&[(
        "lib",
        "export class Base {\n  static readonly fixed: number = 5;\n  static label(): string { return `${this.fixed}`; }\n}\n",
    )])
    .declaration;
    let q = check_against(
        "@acme/q",
        &[(
            "lib",
            "import { Base } from \"@acme/p\";\nexport class Mid extends Base {}\n",
        )],
        None,
        &[&p],
    )
    .unwrap();
    assert_eq!(q.diagnostics, []);
    let helps = |source: &str| -> Vec<(String, Vec<String>)> {
        match check_against("@acme/r", &[("lib", source)], None, &[&p, &q.declaration]) {
            Ok(checked) => checked.diagnostics,
            Err(error) => {
                assert!(error.fatal.is_none(), "{:?}", error.fatal);
                error.diagnostics
            }
        }
        .into_iter()
        .map(help_and_notes)
        .collect()
    };
    assert_eq!(
        helps(
            "import { Mid } from \"@acme/q\";\nclass Mine extends Mid {\n  static f(): number {\n    return Mine.fixed + super.fixed + this.fixed;\n  }\n}\nexport function f(): number {\n  return Mid.fixed + Mid[\"fixed\"] + Mine.f();\n}\n"
        ),
        []
    );
    let written = helps(
        "import { Mid } from \"@acme/q\";\nexport function f(): void {\n  Mid.fixed = 1;\n}\n",
    );
    assert_eq!(
        written
            .iter()
            .map(|(message, _)| message.as_str())
            .collect::<Vec<_>>(),
        ["Cannot assign to 'fixed' because it is a read-only property."]
    );
    let called = helps(
        "import { Mid } from \"@acme/q\";\nexport function f(): string {\n  return Mid.label();\n}\n",
    );
    assert_eq!(called.len(), 1, "{called:?}");
    assert_eq!(
        called[0].0,
        not_lowered("the static `Base.label` through `Mid`, a package's class that inherits it")
    );
    assert!(
        called[0]
            .1
            .iter()
            .any(|help| help.contains("`Base.label` reads `this`") && help.contains("INT-278")),
        "{called:?}"
    );
}

#[test]
fn an_inherited_static_field_a_package_has_a_slot_for_is_the_subclasss_own() {
    // D-1319: a declaration of upstream's front end lists on `Sub` no static
    // it inherits, but its module has a global of `Sub`'s for `Base`'s
    // writable field, with a flag beside it: the class's own property.
    let mut package = lowered(&[(
        "lib",
        "export class Base {\n  static n: number = 1;\n  protected static q: number = 1;\n}\nexport class Sub extends Base {}\n",
    )])
    .declaration;
    let TypeKind::Class {
        static_accessors, ..
    } = &mut package.types.get_mut("Sub").unwrap().kind
    else {
        panic!("a class");
    };
    static_accessors.clear();
    let sub = package.types["Sub"].mangled_name.clone();
    let slot = |name: &str| submilli_front_end::mangle::static_member(&sub, name);
    let flag = |name: &str| submilli_front_end::mangle::extend(&slot(name), "own");
    let script = "import { Sub } from \"@acme/p\";\nclass Mine extends Sub {\n  static f(): number {\n    this.q = 5;\n    return this.q + super.q + Sub.q;\n  }\n}\nfunction main(): number {\n  Sub.n = 3;\n  Mine.n = 4;\n  return Sub.n + Mine.n + Mine.f();\n}\n";
    let refused = |package: &PackageDeclaration| {
        script_messages_against(package, script)
            .iter()
            .filter(|message| message.contains("the static `Base."))
            .count()
    };
    assert!(refused(&package) > 0);
    for name in ["n", "q"] {
        package.runtime_globals.insert(slot(name), Type::Number);
    }
    // (With no flag it is another global of the name.)
    assert!(refused(&package) > 0);
    for name in ["n", "q"] {
        package.runtime_globals.insert(flag(name), Type::Boolean);
    }
    assert_eq!(
        script_messages_against(&package, script),
        Vec::<String>::new()
    );
    // It is the declaring class's to the checker.
    assert_eq!(
        script_messages_against(
            &package,
            "import { Sub } from \"@acme/p\";\nfunction main(): number {\n  return Sub.q;\n}\n"
        ),
        ["Property 'q' is protected and only accessible within class 'Base' and its subclasses."]
    );
    // One of another type is no slot of this field's (a class between that
    // the package does not export declares the name again).
    for name in ["n", "q"] {
        package.runtime_globals.insert(slot(name), Type::String);
    }
    assert!(refused(&package) > 0);
}

#[test]
fn a_slot_is_read_of_the_nearest_static_of_its_name_alone() {
    // D-1319: a slot is no field's where a method or an accessor of the name
    // is nearer, or a field that is `readonly`; and the search of a chain
    // that a mistaken declaration makes a circle ends.
    let package = |source: &str| {
        let mut package = lowered(&[("lib", source)]).declaration;
        let class = package.types["Sub"].mangled_name.clone();
        let TypeKind::Class {
            statics,
            static_fields,
            static_accessors,
            ..
        } = &mut package.types.get_mut("Sub").unwrap().kind
        else {
            panic!("a class");
        };
        statics.clear();
        static_fields.clear();
        static_accessors.clear();
        let slot = submilli_front_end::mangle::static_member(&class, "s");
        let flag = submilli_front_end::mangle::extend(&slot, "own");
        package.runtime_globals.insert(slot, Type::Number);
        package.runtime_globals.insert(flag, Type::Boolean);
        package
    };
    let messages = |package: &PackageDeclaration, body: &str| {
        script_messages_against(
            package,
            &format!(
                "import {{ Sub }} from \"@acme/p\";\nfunction main(): void {{\n  {body}\n}}\n"
            ),
        )
    };
    let field = package(
        "export class Base {\n  static s: number = 1;\n}\nexport class Sub extends Base {}\n",
    );
    assert_eq!(messages(&field, "Sub.s = Sub.s + 1;"), Vec::<String>::new());
    for (nearer, read, expected) in [
        (
            "static readonly s: number = 2;",
            "Sub.s = 1;",
            "Cannot assign to 's' because it is a read-only property.",
        ),
        (
            "static get s(): number { return 2; }",
            "Sub.s = 1;",
            "Cannot assign to 's' because it is a read-only property.",
        ),
        (
            "static s(): number { return 2; }",
            "const n: number = Sub.s;",
            "Type '() => number' is not assignable to type 'number'.",
        ),
    ] {
        let package = package(&format!(
            "export class Base {{\n  {nearer}\n}}\nexport class Sub extends Base {{}}\n"
        ));
        assert_eq!(messages(&package, read), [expected], "{nearer}");
    }
    let mut circle = package(
        "export class Base {}\nexport class Mid extends Base {}\nexport class Sub extends Mid {}\n",
    );
    let sub = circle.types["Sub"].mangled_name.clone();
    let mid = circle.types["Mid"].kind.clone();
    let TypeKind::Class {
        extends: Some(mut extends),
        ..
    } = mid
    else {
        panic!("a class");
    };
    extends.parent = sub;
    let types = circle.types.values_mut();
    for symbol in types.chain(circle.runtime_types.values_mut()) {
        if symbol.name == "Base"
            && let TypeKind::Class { extends: base, .. } = &mut symbol.kind
        {
            *base = Some(extends.clone());
        }
    }
    assert_eq!(
        messages(&circle, "Sub.s = 1;"),
        ["Property 's' does not exist on type 'typeof Sub'."]
    );
}

/// The declaration of the package `source` as upstream's front end writes
/// it (D-1319): no class lists a static that it inherits, and
/// `runtime_globals` holds the global of each static field of `declared`
/// (a class, a field and its type) and a slot, with its flag, for each of
/// `inherited`.
fn declared_by_upstream(
    source: &str,
    declared: &[(&str, &str, Type)],
    inherited: &[(&str, &str, Type)],
) -> PackageDeclaration {
    let mut package = lowered(&[("lib", source)]).declaration;
    for symbol in package.types.values_mut() {
        if let TypeKind::Class {
            statics,
            static_fields,
            static_accessors,
            ..
        } = &mut symbol.kind
        {
            statics.retain(|_, method| method.inherited_from.is_none());
            static_fields.retain(|_, field| field.inherited_from.is_none());
            static_accessors.retain(|half| half.inherited_from.is_none());
        }
    }
    let classes: BTreeMap<String, _> = package
        .types
        .values()
        .chain(package.runtime_types.values())
        .map(|symbol| (symbol.name.clone(), symbol.mangled_name.clone()))
        .collect();
    for (globals, is_slot) in [(declared, false), (inherited, true)] {
        for (class, field, ty) in globals {
            let global = submilli_front_end::mangle::static_member(&classes[*class], field);
            if is_slot {
                let flag = submilli_front_end::mangle::extend(&global, "own");
                package.runtime_globals.insert(flag, Type::Boolean);
            }
            package.runtime_globals.insert(global, ty.clone());
        }
    }
    package
}

#[test]
fn a_writable_static_of_a_hidden_class_is_found_through_the_slots_below_it() {
    // D-1368: no entry of the package has the static fields of `Base`, which
    // it does not export; the global of each and the slots of the classes
    // below say the writable ones, once for every class below.
    let package = declared_by_upstream(
        "class Base {\n  static s: string = \"a\";\n  static \"a#b\": number = 1;\n  static readonly k: number = 1;\n  private static p: number = 1;\n}\nclass Between extends Base {}\nexport class Sub extends Between {}\nexport class Other extends Base {}\n",
        &[
            ("Base", "s", Type::String),
            ("Base", "a#b", Type::Number),
            ("Base", "k", Type::Number),
            // (A `private` field's slots have no flag.)
            ("Base", "p", Type::Number),
            ("Between", "p", Type::Number),
            ("Sub", "p", Type::Number),
            ("Other", "p", Type::Number),
        ],
        &[
            ("Between", "s", Type::String),
            ("Between", "a#b", Type::Number),
            ("Sub", "s", Type::String),
            ("Sub", "a#b", Type::Number),
            ("Other", "s", Type::String),
            ("Other", "a#b", Type::Number),
        ],
    );
    let messages = |class: &str, body: &str| {
        script_messages_against(
            &package,
            &format!(
                "import {{ Other, Sub }} from \"@acme/p\";\nclass Mine extends Sub {{\n  {class}\n}}\nfunction main(): void {{\n  const uses = [Other.s, Mine.s];\n  {body}\n}}\n"
            ),
        )
    };
    for (class, body) in [
        ("", "Sub.s = Other.s + Mine.s;"),
        ("", "Mine[\"s\"] += \"b\";"),
        ("", "Sub[\"a#b\"] = 2;"),
        ("", "const k: keyof typeof Sub = \"s\";"),
        ("", "const s: (typeof Mine)[\"s\"] = Other.s;"),
        ("static override s: string = \"m\";", "Mine.s = Sub.s;"),
        (
            "static f(): string { this.s = \"m\"; return super.s; }",
            "Mine.f();",
        ),
    ] {
        assert_eq!(
            messages(class, body),
            Vec::<String>::new(),
            "{class} {body}"
        );
    }
    for (class, body, expected) in [
        (
            "",
            "Sub.s = 1;",
            "Type 'number' is not assignable to type 'string'.",
        ),
        (
            "static s: number = 1;",
            "",
            "Class static side 'typeof Mine' incorrectly extends base class static side 'typeof Sub'.",
        ),
        (
            "",
            "const p = Sub.p;",
            "Property 'p' does not exist on type 'typeof Sub'.",
        ),
        // (The declaration says of a `readonly` one that it is there, and
        // not that it is `readonly`: I-1794, INT-278.)
        (
            "",
            "const k = Sub.k;",
            "Property 'k' does not exist on type 'typeof Sub'.",
        ),
    ] {
        let found = messages(class, body);
        assert!(
            found.iter().any(|message| message == expected),
            "{class} {body}: {found:?}"
        );
    }
}

#[test]
fn a_static_a_hidden_class_declares_again_is_that_classs() {
    // D-1368: `Hidden` declares `Base`'s field again, at a narrower type.
    let package = declared_by_upstream(
        "export class Base {\n  static s: string | undefined = \"a\";\n}\nclass Hidden extends Base {\n  static s: string = \"b\";\n}\nexport class Sub extends Hidden {}\n",
        &[
            (
                "Base",
                "s",
                Type::Union(vec![Type::String, Type::Undefined]),
            ),
            ("Hidden", "s", Type::String),
        ],
        &[("Sub", "s", Type::String)],
    );
    let messages = |body: &str| {
        script_messages_against(
            &package,
            &format!(
                "import {{ Base, Sub }} from \"@acme/p\";\nfunction main(): void {{\n  {body}\n}}\n"
            ),
        )
    };
    assert_eq!(
        messages("Base.s = undefined;\n  Sub.s = \"c\";\n  const n: number = Sub.s.length;"),
        Vec::<String>::new()
    );
    assert_eq!(
        messages("Sub.s = undefined;"),
        ["Type 'undefined' is not assignable to type 'string'."]
    );
}

#[test]
fn a_global_upstream_states_as_unknown_is_read_at_the_written_type_alone() {
    // D-1369: upstream's codegen states a global that a parameter's value is
    // written to as `unknown`, and every slot below it.
    let source = |export: &str, ty: &str, between: &str| {
        format!(
            "{export}class Base {{\n  static s: {ty} = \"a\";\n}}\nclass Between extends Base {{{between}}}\nexport class Sub extends Between {{}}\n"
        )
    };
    let slots = [("Sub", "s", Type::Unknown)];
    let own = [("Base", "s", Type::Unknown)];
    let both = [
        ("Base", "s", Type::Unknown),
        ("Between", "s", Type::Unknown),
    ];
    let messages = |package: &PackageDeclaration| {
        script_messages_against(
            package,
            "import { Sub } from \"@acme/p\";\nfunction main(): void {\n  Sub.s = \"b\";\n  const s = Sub.s;\n}\n",
        )
    };
    // The entry of an exported class says the written type.
    let exported = declared_by_upstream(&source("export ", "string", ""), &own, &slots);
    assert_eq!(messages(&exported), Vec::<String>::new());
    assert_eq!(
        script_messages_against(
            &exported,
            "import { Sub } from \"@acme/p\";\nfunction main(): void {\n  Sub.s = 1;\n}\n"
        ),
        ["Type 'number' is not assignable to type 'string'."]
    );
    // Nothing says a hidden class's (I-1794).
    let hidden = declared_by_upstream(&source("", "string", ""), &own, &slots);
    assert_eq!(
        messages(&hidden),
        ["Property 's' does not exist on type 'typeof Sub'."; 2]
    );
    // Nor one that a hidden class between declares again, but where an
    // exported class above has it at `unknown` (I-1946).
    let again = "\n  static s: string = \"b\";\n";
    let narrower = declared_by_upstream(&source("export ", "string", again), &both, &slots);
    assert_eq!(
        messages(&narrower),
        [
            not_lowered("the static `Base.s` through `Sub`, a package's class that inherits it"),
            not_lowered("the static `Base.s` through `Sub`, a package's class that inherits it")
        ]
    );
    let wide = declared_by_upstream(&source("export ", "unknown", again), &both, &slots);
    assert_eq!(messages(&wide), Vec::<String>::new());
    // A hidden class above whose field takes every value is no such class:
    // `Sub.s = 1` would write a number to the `string` of `Between`.
    let empty = Type::Object {
        fields: BTreeMap::new(),
        index: None,
        more_indexes: Vec::new(),
    };
    let above = [("Base", "s", empty), ("Between", "s", Type::Unknown)];
    let hidden_above = declared_by_upstream(&source("", "{}", again), &above, &slots);
    assert_eq!(
        messages(&hidden_above),
        ["Property 's' does not exist on type 'typeof Sub'."; 2]
    );
}

#[test]
fn a_static_a_hidden_class_of_an_upstream_package_declares_again_is_refused() {
    // Upstream's declaration of a class it does not export holds no static
    // method and no static field, and no class below lists them: the checker
    // finds the static of the class above, whose value is another. The
    // package's module has the function, or the global, of the class between.
    let mut package = lowered(&[(
        "lib",
        "export class Base {\n  static readonly k: string = \"a\";\n  static m(): string { return \"b\"; }\n  static t(): string { return \"c\"; }\n}\nclass Hidden extends Base {}\nexport class Sub extends Hidden {}\n",
    )])
    .declaration;
    let hidden = package
        .runtime_types
        .values()
        .find(|symbol| symbol.name == "Hidden")
        .unwrap()
        .mangled_name
        .clone();
    let TypeKind::Class {
        statics,
        static_fields,
        ..
    } = &mut package.types.get_mut("Sub").unwrap().kind
    else {
        panic!("a class");
    };
    statics.clear();
    static_fields.clear();
    let own = |name: &str| submilli_front_end::mangle::static_member(&hidden, name);
    // (A use, and the static it is refused for.)
    let uses = [
        ("Sub.k", Some("k")),
        ("Sub[\"k\"]", Some("k")),
        ("Sub.m()", Some("m")),
        ("Sub.m", Some("m")),
        ("Mine.k", Some("k")),
        ("Mine.m()", Some("m")),
        ("super.m()", Some("m")),
        ("super.k", Some("k")),
        ("this.k", Some("k")),
        ("this.m()", Some("m")),
        ("Sub.t()", None),
        ("Mine.t()", None),
        ("Base.k + Base.m()", None),
    ];
    let messages = |package: &PackageDeclaration, used: &str| {
        script_messages_against(
            package,
            &format!(
                "import {{ Base, Sub }} from \"@acme/p\";\nclass Mine extends Sub {{\n  static f(): void {{\n    const x = {used};\n  }}\n}}\nfunction main(): void {{\n  Mine.f();\n  Base.t();\n}}\n"
            ),
        )
    };
    for (used, _) in uses {
        assert_eq!(messages(&package, used), Vec::<String>::new(), "{used}");
    }
    let function = RuntimeFunction {
        params: Vec::new(),
        ret: Type::String,
        has_rest: false,
        generic_count: 0,
    };
    package.runtime_functions.insert(own("m"), function);
    package.runtime_globals.insert(own("k"), Type::String);
    for (used, refused) in uses {
        let expected: Vec<String> = refused
            .iter()
            .map(|name| {
                not_lowered(&format!(
                    "the static `Base.{name}` through `Sub`, a package's class that inherits it"
                ))
            })
            .collect();
        assert_eq!(messages(&package, used), expected, "{used}");
    }
    let found = script_diagnostics_against(
        &package,
        "import { Sub } from \"@acme/p\";\nfunction main(): string {\n  return Sub.m();\n}\n",
    );
    let notes: Vec<_> = found.into_iter().map(help_and_notes).collect();
    assert!(
        notes[0].1.iter().any(|note| note.contains(
            "a class between `Sub` and `Base` that the package does not export declares `m` again"
        )),
        "{notes:?}"
    );
}

#[test]
fn a_field_whose_type_nothing_says_is_asked_for_by_classes_on_both_sides_of_it() {
    // D-1369 (3): `Hid` is between `Root` and all but the one that `above`
    // names, whichever is asked first (the slots are in the order of the
    // classes' names).
    for [above, below, further, last] in [
        ["C", "A", "B", "D"],
        ["A", "B", "C", "D"],
        ["D", "C", "B", "A"],
    ] {
        let source = format!(
            "export class Root {{\n  static s: string = \"r\";\n}}\nclass Plain extends Root {{}}\nclass Hid extends Plain {{\n  static s: string = \"h\";\n}}\nclass Under extends Hid {{}}\nexport class {below} extends Under {{}}\nexport class {further} extends {below} {{}}\nexport class {above} extends Plain {{}}\nexport class {last} extends Hid {{}}\n"
        );
        let package = declared_by_upstream(
            &source,
            &[("Root", "s", Type::Unknown), ("Hid", "s", Type::Unknown)],
            &["A", "B", "C", "D", "Plain", "Under"].map(|class| (class, "s", Type::Unknown)),
        );
        for class in ["A", "B", "C", "D"] {
            let expected = if class == above {
                Vec::new()
            } else {
                vec![not_lowered(&format!(
                    "the static `Root.s` through `{class}`, a package's class that inherits it"
                ))]
            };
            assert_eq!(
                script_messages_against(
                    &package,
                    &format!(
                        "import {{ {class} }} from \"@acme/p\";\nfunction main(): void {{\n  {class}.s = \"x\";\n}}\n"
                    )
                ),
                expected,
                "{class}, {above} above"
            );
        }
    }
}

#[test]
fn a_circle_of_hidden_classes_with_fields_ends() {
    // A mistaken declaration: `Base` extends the class below it, and its
    // field's type is told, or not (the walk goes on past it).
    let source = "class Base {\n  static s: string = \"a\";\n}\nclass Mid extends Base {}\nexport class Sub extends Mid {}\n";
    for ty in [Type::Unknown, Type::Error] {
        let mut package =
            declared_by_upstream(source, &[("Base", "s", ty)], &[("Sub", "s", Type::Unknown)]);
        let TypeKind::Class { extends, .. } = &package.types["Sub"].kind else {
            panic!("a class");
        };
        let circle = extends.clone();
        for symbol in package.runtime_types.values_mut() {
            if symbol.name == "Base"
                && let TypeKind::Class { extends, .. } = &mut symbol.kind
            {
                extends.clone_from(&circle);
            }
        }
        assert_eq!(
            script_messages_against(
                &package,
                "import { Sub } from \"@acme/p\";\nfunction main(): void {\n  Sub.s = \"b\";\n}\n"
            ),
            ["Property 's' does not exist on type 'typeof Sub'."]
        );
    }
}

#[test]
fn a_package_lists_no_static_that_a_hidden_class_above_it_declares_again() {
    // D-1370: a further package's class below `Sub` listed `Base.s` as its
    // own property, whose value a consumer then read for `Hidden`'s.
    let source = |between: &str| {
        format!(
            "export class Base {{\n  static s: string = \"a\";\n  static t: string = \"t\";\n}}\nclass Hidden extends Base {{{between}}}\nexport class Sub extends Hidden {{}}\n"
        )
    };
    let listed = |between: &str, declared: &[(&str, &str, Type)]| {
        let slots = [("Sub", "t", Type::String)];
        let package = declared_by_upstream(&source(between), declared, &slots);
        let mid = check_against(
            "@acme/mid",
            &[(
                "lib",
                "import { Sub } from \"@acme/p\";\nexport class Mid extends Sub {}\n",
            )],
            None,
            &[&package],
        )
        .unwrap();
        assert!(mid.diagnostics.is_empty(), "{:?}", mid.diagnostics);
        let TypeKind::Class {
            static_accessors, ..
        } = &mid.declaration.types["Mid"].kind
        else {
            panic!("a class");
        };
        let names: std::collections::BTreeSet<String> = static_accessors
            .iter()
            .map(|half| half.accessor.name().to_string())
            .collect();
        names.into_iter().collect::<Vec<_>>()
    };
    let base = [("Base", "s", Type::String), ("Base", "t", Type::String)];
    assert_eq!(listed("", &base), ["s", "t"]);
    let again = "\n  static s: string = \"b\";\n";
    let [s, t] = base;
    // (A type that nothing says: the class above is not the one a use reads.)
    let declared = [s, t, ("Hidden", "s", Type::Unknown)];
    assert_eq!(listed(again, &declared), ["t"]);
}

#[test]
fn a_class_no_module_exports_gets_no_own_property_a_consumer_would_write() {
    // A package gives each class a module exports an own property over
    // every writable static field it inherits, which a consumer may write
    // through it (D-756); a class no module exports gets one only where its
    // package's code writes through it (D-760): 40 fields and 40 such
    // classes add none.
    let (mut fields, mut hidden) = (String::new(), String::new());
    for i in 0..40 {
        writeln!(fields, "  static f{i}: number = {i};").unwrap();
        writeln!(hidden, "class H{i} extends Base {{}}").unwrap();
    }
    let source = format!(
        "export class Base {{\n{fields}}}\n{hidden}class Written extends Base {{}}\nexport class Sub extends Base {{}}\nexport function f(): number {{\n  Written.f0 = 9;\n  return H0.f1 + Written.f0;\n}}\n"
    );
    let checked = lowered(&[("lib", source.as_str())]);
    let own: Vec<&str> = checked
        .typed_ast
        .functions
        .iter()
        .map(|function| function.mangled_name.as_str())
        .filter(|name| name.contains("#<own>#"))
        .collect();
    assert_eq!(
        own.iter()
            .filter(|name| name.contains("#H"))
            .collect::<Vec<_>>(),
        Vec::<&&str>::new()
    );
    assert_eq!(
        own.iter()
            .filter(|name| name.contains("#Written#"))
            .collect::<Vec<_>>(),
        [
            &"mod:@acme/p#lib#Written#static#f0#<own>#<get>",
            &"mod:@acme/p#lib#Written#static#f0#<own>#<set>"
        ]
    );
    assert_eq!(own.iter().filter(|name| name.contains("#Sub#")).count(), 80);
}

/// A package of abstract classes: one of abstract members (`Base`), two of
/// none that leave none open (`Mid`, `Plain`), one that leaves an inherited
/// one open (`Half`), and one below it that adds none (`Below`); and a
/// concrete class (`Done`).
const ABSTRACT_CLASSES: &str = "export abstract class Base {\n  abstract m(): number;\n  abstract get g(): number;\n}\nexport abstract class Mid extends Base {\n  m(): number { return 1; }\n  get g(): number { return 2; }\n}\nexport abstract class Plain {\n  x = 1;\n  static make(): number { return 5; }\n}\nexport abstract class Half extends Base {\n  m(): number { return 1; }\n}\nexport abstract class Below extends Half {\n  n(): number { return 3; }\n}\nexport class Done extends Below {\n  get g(): number { return 4; }\n}\n";

/// The classes of `types` declared `abstract` (`abstract_class`, CD-043).
fn abstract_classes(types: &BTreeMap<String, TypeSymbol>) -> Vec<&str> {
    types
        .values()
        .filter(|symbol| {
            matches!(
                symbol.kind,
                TypeKind::Class {
                    abstract_class: true,
                    ..
                }
            )
        })
        .map(|symbol| symbol.name.as_str())
        .collect()
}

#[test]
fn a_packages_abstract_class_is_declared_abstract() {
    // CD-043: each class declared `abstract`, whatever its members, in the
    // types a package exports, in its runtime types (one it does not
    // export too) and in a module's surface for its tests; a concrete class
    // below one is not.
    let source = format!(
        "{ABSTRACT_CLASSES}abstract class Hidden {{ y = 1; }}\nexport class Shown extends Hidden {{}}\nexport {{ Plain as Renamed }} from \"./a\";\n"
    );
    let modules = [
        ("lib", source.as_str()),
        (
            "a",
            "export abstract class Plain { a = 1; }\nexport abstract class Inner { b = 1; }\nexport class Concrete extends Inner {}\n",
        ),
    ];
    let checked = check_surface(
        "@acme/p",
        &modules,
        None,
        &[],
        PackageSurface::WithTestModules,
    )
    .unwrap();
    assert_eq!(checked.diagnostics, []);
    let mut exported = abstract_classes(&checked.declaration.types);
    exported.sort_unstable();
    assert_eq!(
        exported,
        ["Base", "Below", "Half", "Mid", "Plain", "Renamed"]
    );
    let mut runtime = abstract_classes(&checked.declaration.runtime_types);
    runtime.sort_unstable();
    assert_eq!(
        runtime,
        [
            "Base", "Below", "Half", "Hidden", "Inner", "Mid", "Plain", "Renamed"
        ]
    );
    let a = &checked.typed_ast.internal_modules[&ModulePath::from("a")];
    assert_eq!(abstract_classes(&a.types), ["Inner", "Plain"]);
}

#[test]
fn a_consumers_new_of_a_packages_abstract_class_is_typescripts_error() {
    // I-639, CD-043: TS2511 at a `new` of each class declared `abstract`;
    // none at one of a concrete class below them, a script's own too.
    const ABSTRACT_NEW: &str = "Cannot create an instance of an abstract class.";
    let package = [("lib", ABSTRACT_CLASSES)];
    assert_eq!(
        script_messages(
            &package,
            "import { Base, Mid, Plain, Half, Below } from \"@acme/p\";\nfunction main(): number {\n  return new Base().m() + new Mid().m() + new Plain().x + new Half().m() + new Below().n();\n}\n"
        ),
        [ABSTRACT_NEW; 5]
    );
    assert_eq!(
        script_messages(
            &package,
            "import { Mid, Plain, Done } from \"@acme/p\";\nclass Own extends Mid {}\nclass Flat extends Plain {}\nfunction main(): number {\n  const plain: Plain = new Flat();\n  const known = plain instanceof Plain;\n  return new Own().m() + plain.x + new Done().g + Plain.make() + (known ? 1 : 0);\n}\n"
        ),
        Vec::<String>::new()
    );
    // The type of the class is an abstract constructor's (TS2322).
    assert_eq!(
        script_messages(
            &package,
            "import { Plain, Done } from \"@acme/p\";\nfunction main(): number {\n  const plain: new () => Plain = Plain;\n  const done: new () => Done = Done;\n  return 0;\n}\n"
        ),
        [
            "Type 'typeof Plain' is not assignable to type 'new () => Plain'.".to_string(),
            not_lowered("the type `new () => Plain`"),
            not_lowered("the type `new () => Done`"),
        ]
    );
}

#[test]
fn a_dependent_packages_new_of_an_abstract_class_is_typescripts_error() {
    // The same to a package, through the class's own package and through
    // another's re-export of it (CD-041), which declares it as its own
    // package does.
    let kit = lowered(&[("lib", ABSTRACT_CLASSES)]).declaration;
    let mid = check_against(
        "@acme/mid",
        &[("lib", "export { Plain, Done } from \"@acme/p\";\n")],
        None,
        &[&kit],
    )
    .unwrap();
    assert_eq!(mid.diagnostics, []);
    assert_eq!(abstract_classes(&mid.declaration.types), ["Plain"]);
    for from in ["@acme/p", "@acme/mid"] {
        let of = |class: &str| {
            let source = format!(
                "import {{ {class} }} from \"{from}\";\nexport function made(): object {{ return new {class}(); }}\n"
            );
            match check_against(
                "@acme/q",
                &[("lib", &source)],
                None,
                &[&kit, &mid.declaration],
            ) {
                Ok(checked) => checked.diagnostics,
                Err(error) => error.diagnostics,
            }
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect::<Vec<_>>()
        };
        assert_eq!(
            of("Plain"),
            ["Cannot create an instance of an abstract class."],
            "{from}"
        );
        assert_eq!(of("Done"), Vec::<String>::new(), "{from}");
    }
}

#[test]
fn an_abstract_class_is_lowered_beside_the_checkers_errors() {
    // INT-026: a package of abstract classes with an error of the checker
    // gives that error alone, as does a consumer's script that uses them.
    let errored = format!("{ABSTRACT_CLASSES}const wrong: number = \"x\";\n");
    assert_eq!(
        messages_of("@acme/p", &[("lib", &errored)]),
        ["Type 'string' is not assignable to type 'number'."]
    );
    assert_eq!(
        script_messages(
            &[("lib", ABSTRACT_CLASSES)],
            "import { Plain, Mid } from \"@acme/p\";\nclass Own extends Mid {}\nfunction main(): number {\n  const wrong: string = 1;\n  return new Own().m() + new Plain().x;\n}\n"
        ),
        [
            "Type 'number' is not assignable to type 'string'.",
            "Cannot create an instance of an abstract class."
        ]
    );
}

#[test]
fn a_class_of_another_module_lists_its_inherited_statics() {
    // `D`, a class of the module `a` the root re-exports, is named by its
    // module: its listed method is an export entry under that name, which
    // the validator holds as a static of a class of the tree, and `D` is
    // the same declaration in `a`'s surface. `E`, of `a`'s surface alone,
    // lists what its own names hold (its own property's halves over
    // `C.s`); a build for the package's tests, which exports a module's
    // statics by their names (upstream's `test_exports`), lists and
    // exports the method too.
    let modules = [
        ("lib", "export { D } from \"./a\";\n"),
        (
            "a",
            "export class C {\n  static s: number = 1;\n  static m(): number { return 1; }\n}\nexport class D extends C {}\nexport class E extends C {}\nclass F extends C {}\nexport type { F };\n",
        ),
    ];
    // (`F`, exported as a type alone, exports no value: none of its
    // statics is an entry, of either build.)
    let of = |surface| {
        let checked = check_surface("@acme/p", &modules, None, &[], surface).unwrap();
        assert_eq!(checked.diagnostics, []);
        let aliases: Vec<String> = checked
            .typed_ast
            .exports
            .iter()
            .filter(|entry| entry.public_name != entry.target)
            .map(|entry| format!("{} -> {}", entry.public_name, entry.target))
            .collect();
        let a = &checked.typed_ast.internal_modules[&ModulePath::from("a")];
        let listed = |class: &str| -> Vec<String> {
            let TypeKind::Class {
                statics,
                static_accessors,
                ..
            } = &a.types[class].kind
            else {
                panic!("a class");
            };
            statics
                .keys()
                .map(|name| format!("{name}()"))
                .chain(
                    static_accessors
                        .iter()
                        .map(|half| half.function.as_str().to_string()),
                )
                .collect()
        };
        assert_eq!(&checked.declaration.types["D"], &a.types["D"]);
        (aliases, listed("D"), listed("E"))
    };
    let own = [
        "mod:@acme/p#a#E#static#s#<own>#<get>".to_string(),
        "mod:@acme/p#a#E#static#s#<own>#<set>".to_string(),
    ];
    let (aliases, d, e) = of(PackageSurface::Public);
    assert_eq!(
        aliases,
        ["mod:@acme/p#a#D#static#m -> mod:@acme/p#a#C#static#m"]
    );
    assert_eq!(
        d,
        [
            "m()",
            "mod:@acme/p#a#D#static#s#<own>#<get>",
            "mod:@acme/p#a#D#static#s#<own>#<set>"
        ]
    );
    assert_eq!(e, own);
    let (aliases, _, e) = of(PackageSurface::WithTestModules);
    assert_eq!(
        aliases,
        [
            "mod:@acme/p#a#D#static#m -> mod:@acme/p#a#C#static#m",
            "mod:@acme/p#a#E#static#m -> mod:@acme/p#a#C#static#m"
        ]
    );
    assert_eq!(e, [vec!["m()".to_string()], own.to_vec()].concat());
}

/// Packages, each with a class and the statics its declaration lists.
const LISTED_FORMS: [(&str, &str, &[&str]); 13] = [
    (
        "export class Base {\n  private static p: number = 1;\n  static f(): void { Sub.p = 2; }\n}\nexport class Sub extends Base {}\n",
        "Sub",
        &["f()"],
    ),
    (
        "export class Base {\n  static #h(): number { return 1; }\n  static f(): number { return Base.#h(); }\n}\nexport class Sub extends Base {}\n",
        "Sub",
        &["f()"],
    ),
    (
        "export class Base {\n  private static readonly k: number = 1;\n  static f(): number { return Base.k; }\n}\nexport class Sub extends Base {}\n",
        "Sub",
        &["f()"],
    ),
    (
        "export class Box {\n  private static get pg(): number { return 3; }\n  static get pub(): number { return 4; }\n  static f(): number { return Box.pg; }\n}\nexport class Sub extends Box {}\n",
        "Sub",
        &["f()", "get pub -> Box#static#pub#<get>"],
    ),
    (
        "class A { static x: number = 1; }\nclass B extends A {\n  static get x(): number { return 2; }\n  static set x(v: number) {}\n}\nexport class C extends B {}\nexport function w(): number { C.x = 5; return C.x; }\n",
        "C",
        &[
            "get x -> mod:@acme/p#lib#B#static#x#<get>",
            "set x -> mod:@acme/p#lib#B#static#x#<set>",
        ],
    ),
    (
        "class A { static x: number = 1; }\nexport class B extends A {\n  static get x(): number { return 2; }\n  static set x(v: number) {}\n  static w(): void { super.x = 3; }\n}\nexport class C extends B {}\n",
        "C",
        &[
            "get x -> C#static#x#<own>#<get>",
            "set x -> C#static#x#<own>#<set>",
            "w()",
        ],
    ),
    (
        "export class Base {\n  static label: string | undefined = \"a\";\n}\nexport class Sub extends Base {}\n",
        "Sub",
        &[
            "get label -> Sub#static#label#<own>#<get>",
            "set label -> Sub#static#label#<own>#<set>",
        ],
    ),
    (
        HALF_PROTECTED,
        "Sub",
        &[
            "get g -> Base#static#g#<get>",
            "set g -> Base#static#g#<set>",
        ],
    ),
    (
        "let stored = 1;\nexport class Base {\n  static get g(): number { return stored; }\n  private static set g(v: number) { stored = v; }\n  static f(): void { Base.g = 2; }\n}\nexport class Sub extends Base {}\n",
        "Sub",
        &["f()", "get g -> Base#static#g#<get>"],
    ),
    // Below a class the root does not export, a `protected` one too
    // where a class a consumer sees above it has it.
    (
        "export class Base {\n  protected static q: number = 1;\n  static p: number = 1;\n}\nclass Mid extends Base {}\nexport class Sub extends Mid {}\n",
        "Sub",
        &[
            "get p -> Sub#static#p#<own>#<get>",
            "get q -> Sub#static#q#<own>#<get>",
            "set p -> Sub#static#p#<own>#<set>",
            "set q -> Sub#static#q#<own>#<set>",
        ],
    ),
    // Below one with none above that a consumer sees: each too, whatever
    // number of classes list it.
    (
        "class Base {\n  static o?: string = \"o\";\n  protected static p(): number { return 1; }\n  protected static get g(): number { return 1; }\n}\nexport class Sub extends Base {}\nexport class Low extends Sub {}\n",
        "Low",
        &[
            "get g -> mod:@acme/p#lib#Base#static#g#<get>",
            "get o -> Low#static#o#<own>#<get>",
            "p()",
            "set o -> Low#static#o#<own>#<set>",
        ],
    ),
    (
        "class Base {\n  static m(): number { return 1; }\n  protected static p(): number { return 1; }\n  protected static get g(): number { return 1; }\n}\nexport class Sub extends Base {}\nexport class Other extends Base {}\n",
        "Sub",
        &["get g -> mod:@acme/p#lib#Base#static#g#<get>", "m()", "p()"],
    ),
    (
        "class A { static x: number = 1; }\nexport class B extends A {\n  static get x(): number { return 2; }\n  protected static set x(v: number) {}\n  static w(): void { super.x = 3; }\n}\nexport class C extends B {}\n",
        "C",
        &[
            "get x -> C#static#x#<own>#<get>",
            "set x -> C#static#x#<own>#<set>",
            "w()",
        ],
    ),
];

#[test]
fn each_form_of_an_inherited_static_is_listed_or_left_out() {
    // D-756, each arm of the listing: a static of a private name or
    // `private`, a method, a `readonly` field or an accessor's half, is
    // not listed; an accessor a class inherits is listed as its base's
    // halves, with no own property over the field below it; an own
    // property over an accessor that a `super` write gives the class
    // (`ShadowOver::Accessor`) is listed as its own halves, those the
    // accessor declares; an optional field's own property, and an accessor
    // with a `protected` half, are listed (CD-046), a `private` half is
    // not.
    for (source, class, expected) in LISTED_FORMS {
        let checked = lowered_beside_optional_statics(&[("lib", source)]);
        let mut listed = listed_statics(&checked, class);
        listed.sort();
        assert_eq!(listed, expected, "{source}");
        // No entry of a static it does not list.
        let prefix = format!("@acme/p#{class}#static#");
        for entry in &checked.typed_ast.exports {
            if let Some(rest) = entry.public_name.as_str().strip_prefix(&prefix) {
                let name = rest.split('#').next().unwrap_or_default();
                assert!(
                    listed
                        .iter()
                        .any(|static_| static_.contains(&format!(" {name} "))
                            || static_.starts_with(&format!("{name}("))
                            || static_.ends_with(&format!(" {name}"))),
                    "{source}: {}",
                    entry.public_name
                );
            }
        }
    }
}

#[test]
fn a_listed_static_is_checked_at_its_declaring_class() {
    // A consumer's checker reads each marked one at its declaring class,
    // as TypeScript (an optional property, a `protected` setter, TS2445
    // outside a subclass), and a use through the subclass lowers; listed
    // as the subclass's own, it was TS18048 or TS2540.
    let optional = "export class Base {\n  static label?: string = \"a\";\n}\nexport class Sub extends Base {}\n";
    for (package, source) in [
        (
            optional,
            "import { Sub } from \"@acme/p\";\ntype L = Required<typeof Sub>[\"label\"];\nfunction len(v: L): number {\n  return v.length;\n}\nfunction main(): number {\n  return len(\"x\");\n}\n",
        ),
        (
            optional,
            "import { Sub } from \"@acme/p\";\nfunction main(): string {\n  Sub.label = undefined;\n  return Sub.label ?? \"none\";\n}\n",
        ),
        (
            HALF_PROTECTED,
            "import { Base, Sub } from \"@acme/p\";\nclass Mine extends Base {\n  static f(): void {\n    Sub.g = 5;\n  }\n}\nfunction main(): number {\n  Mine.f();\n  return Sub.g;\n}\n",
        ),
    ] {
        assert_eq!(
            script_messages_against(
                &lowered_beside_optional_statics(&[("lib", package)]).declaration,
                source
            ),
            Vec::<String>::new(),
            "{source}"
        );
    }
    assert_eq!(
        script_messages(
            &[("lib", HALF_PROTECTED)],
            "import { Sub } from \"@acme/p\";\nfunction main(): number {\n  Sub.g = 5;\n  return 0;\n}\n",
        ),
        ["Property 'g' is protected and only accessible within class 'Base' and its subclasses."]
    );
    assert_eq!(
        script_messages(
            &[(
                "lib",
                "class A { static x: number = 1; }\nexport class B extends A {\n  static get x(): number { return 2; }\n  protected static set x(v: number) {}\n  static w(): void { super.x = 3; }\n}\nexport class C extends B {}\n",
            )],
            "import { C } from \"@acme/p\";\nfunction main(): number {\n  C.x = 5;\n  return 0;\n}\n",
        ),
        ["Property 'x' is protected and only accessible within class 'B' and its subclasses."]
    );
}

#[test]
fn a_static_that_uses_this_says_so() {
    // CD-042: a `this` or a `super` of the member's own, in its parameters'
    // defaults and arrow functions; not an instance's member's.
    let methods = [
        ("plain", "(): number { return Base.n; }", false),
        ("direct", "(): number { return this.n; }", true),
        (
            "by_default",
            "(x: number = this.n): number { return x; }",
            true,
        ),
        ("arrow", "(): () => number { return () => this.n; }", true),
        ("super_call", "(): number { return super.r(); }", true),
        ("super_field", "(): number { return super.k; }", true),
    ];
    let members: String = methods
        .iter()
        .map(|(name, rest, _)| format!("  static {name}{rest}"))
        .collect::<Vec<_>>()
        .join("\n");
    let source = format!(
        "class Root {{\n  v: number = 1;\n  static k: number = 1;\n  static r(): number {{ return 1; }}\n}}\nexport class Base extends Root {{\n  static n: number = 1;\n{members}\n  static get a(): number {{ return this.n; }}\n  static set a(v: number) {{ Base.n = v; }}\n  static get b(): number {{ return Base.n; }}\n  static set b(v: number) {{ this.n = v; }}\n  static accessor c: number = 1;\n  m(): number {{ return this.v; }}\n}}\nexport class Sub extends Base {{}}\n"
    );
    let checked = lowered(&[("lib", &source)]);
    let mut expected: Vec<String> = methods
        .iter()
        .filter(|(_, _, reads)| *reads)
        .map(|(name, ..)| (*name).to_string())
        .chain(["get a", "set b", "get c", "set c"].map(str::to_string))
        .collect();
    expected.sort();
    // (`Base`'s own property over `Root.k`, which a write through it
    // defines: its setter is `Base`'s alone.)
    expected.push("set k".to_string());
    expected.sort();
    assert_eq!(reading_this(&checked, "Base"), expected);
    // A static listed though inherited has the flag of the one it
    // inherits, and `Sub`'s own properties theirs.
    expected.push("set n".to_string());
    expected.sort();
    assert_eq!(reading_this(&checked, "Sub"), expected);
    let TypeKind::Class { methods, .. } = &checked.declaration.types["Base"].kind else {
        panic!("a class");
    };
    assert!(!methods["m"].reads_this);
}

#[test]
fn a_packages_statics_on_other_classes_beside_the_checkers_errors() {
    // INT-026: the forms of INT-138 (a `protected` static and one
    // that holds `undefined` through a subclass, a static run on a class of the program, a listing
    // over another package's class) with an error of the checker give that
    // error alone, in a package and in a script.
    const BASE: &str = "export class Base {\n  static s: number = 1;\n  static o: string | undefined = \"o\";\n  protected static p(): number { return 1; }\n  static get g(): number { return 2; }\n}\nexport class Sub extends Base {}\n";
    let errored = format!("{BASE}const wrong: number = \"x\";\n");
    assert_eq!(
        messages_of("@acme/p", &[("lib", &errored)]),
        ["Type 'string' is not assignable to type 'number'."]
    );
    let package = lowered(&[("lib", BASE)]).declaration;
    let uses = "import { Sub } from \"@acme/p\";\nexport class Mine extends Sub {\n  static all(): string { return `${this.p()} ${super.p()} ${Sub.p()} ${Mine.g} ${Sub.o} ${Mine.s}`; }\n}\nexport function f(): string {\n  Mine.s = 2;\n  Sub.o = undefined;\n  return Mine.all();\n}\n";
    assert_eq!(
        script_messages_against(&package, uses),
        Vec::<String>::new()
    );
    let errored = format!("{uses}const wrong: number = \"x\";\n");
    assert_eq!(
        script_messages_against(&package, &errored),
        ["Type 'string' is not assignable to type 'number'."]
    );
    let dependent = check_against("@acme/q", &[("lib", &errored)], None, &[&package]);
    let messages: Vec<String> = match dependent {
        Ok(checked) => checked.diagnostics,
        Err(error) => {
            assert!(error.fatal.is_none(), "{:?}", error.fatal);
            error.diagnostics
        }
    }
    .into_iter()
    .map(|diagnostic| diagnostic.message)
    .collect();
    assert_eq!(
        messages,
        ["Type 'string' is not assignable to type 'number'."]
    );
}

#[test]
fn a_listed_static_names_the_class_that_declares_it() {
    // CD-046, D-1318: a class the root does not export too, whose entry a
    // consumer completes from the marks.
    let base = "export class Base {\n  static s: number = 1;\n  protected static p(): number { return 1; }\n}\n";
    let marked = |class: &str| Some(format!("{class}#Base"));
    let both =
        |mark: Option<String>| vec![("p".to_string(), mark.clone()), ("s".to_string(), mark)];
    let hidden_base = || Some("mod:@acme/p#lib#Base".to_string());
    // Through a chain of classes the root exports.
    let chain =
        format!("{base}export class Mid extends Base {{}}\nexport class Sub extends Mid {{}}\n");
    let checked = lowered(&[("lib", &chain)]);
    assert_eq!(inherited_marks(&checked, "Mid"), both(marked("@acme/p")));
    assert_eq!(inherited_marks(&checked, "Sub"), both(marked("@acme/p")));
    // Below one it does not.
    let hidden = format!(
        "{}export class Sub extends Base {{}}\n",
        base.replace("export ", "")
    );
    let checked = lowered(&[("lib", &hidden)]);
    assert_eq!(inherited_marks(&checked, "Sub"), both(hidden_base()));
    let between = format!("{base}class Mid extends Base {{}}\nexport class Sub extends Mid {{}}\n");
    let checked = lowered(&[("lib", &between)]);
    assert_eq!(inherited_marks(&checked, "Sub"), both(marked("@acme/p")));
    // One that such a class declares again names it, not the one above.
    let again = format!(
        "{base}class Mid extends Base {{\n  static s: number = 2;\n}}\nexport class Sub extends Mid {{}}\n"
    );
    let checked = lowered(&[("lib", &again)]);
    assert_eq!(
        inherited_marks(&checked, "Sub"),
        [
            ("p".to_string(), marked("@acme/p")),
            ("s".to_string(), Some("mod:@acme/p#lib#Mid".to_string()))
        ]
    );
    // Each class of a chain below it, and an accessor.
    let accessor = "class Base {\n  static m(): number { return 1; }\n  static get g(): number { return 1; }\n}\nexport class Sub extends Base {}\nexport class Low extends Sub {}\n";
    let checked = lowered(&[("lib", accessor)]);
    for class in ["Sub", "Low"] {
        assert_eq!(
            inherited_marks(&checked, class),
            [
                ("g".to_string(), hidden_base()),
                ("m".to_string(), hidden_base())
            ]
        );
    }
    // A class another module exports and the root does not, in a build for
    // the package's tests too.
    let modules = [
        (
            "lib",
            "import { Base } from \"./base\";\nexport class Sub extends Base {}\n",
        ),
        ("base", base),
    ];
    let of_module = || both(Some("mod:@acme/p#base#Base".to_string()));
    let checked = lowered(&modules);
    assert_eq!(inherited_marks(&checked, "Sub"), of_module());
    let tests = check_surface(
        "@acme/p",
        &modules,
        None,
        &[],
        PackageSurface::WithTestModules,
    )
    .unwrap();
    assert_eq!(tests.diagnostics, []);
    assert_eq!(inherited_marks(&tests, "Sub"), of_module());
    // Another package's class over a listed own property names the class
    // that declares the field.
    let p = lowered(&[("lib", &chain)]).declaration;
    let q = check_against(
        "@acme/q",
        &[(
            "lib",
            "import { Sub } from \"@acme/p\";\nexport class Far extends Sub {}\n",
        )],
        None,
        &[&p],
    )
    .unwrap();
    assert_eq!(q.diagnostics, []);
    assert_eq!(
        inherited_marks(&q, "Far"),
        [("s".to_string(), marked("@acme/p"))]
    );
}

#[test]
fn a_marked_static_that_no_class_above_declares_is_the_classs_own() {
    // A declaration by hand whose mark is wrong: of a class with no parent,
    // of a circle of one class or two, or below a parent that has no such static. The class
    // declares the static then: none is lost in silence.
    let package = "export class Base {\n  static readonly s: number = 1;\n  static m(): number { return 2; }\n}\nexport class None {}\nexport class Sub extends Base {}\n";
    let script = "import { Sub } from \"@acme/p\";\nfunction main(): number {\n  return Sub.s + Sub.m();\n}\n";
    let declaration = lowered(&[("lib", package)]).declaration;
    let none = declaration.types["None"].mangled_name.clone();
    let sub = declaration.types["Sub"].mangled_name.clone();
    for (parent, of_base) in [
        (None, false),
        (Some(none), false),
        (Some(sub.clone()), false),
        (Some(declaration.types["Base"].mangled_name.clone()), true),
    ] {
        let mut declaration = declaration.clone();
        let entries = declaration.types.values_mut();
        for entry in entries.chain(declaration.runtime_types.values_mut()) {
            let TypeKind::Class { extends, .. } = &mut entry.kind else {
                continue;
            };
            // (`Base` extends `Sub`: a circle of two.)
            if entry.name == "Base" && of_base {
                *extends = Some(submilli_front_end::ClassExtends::plain(sub.clone()));
            }
            if entry.name != "Sub" {
                continue;
            }
            match (&parent, extends.as_mut()) {
                (Some(parent), Some(extends)) => extends.parent = parent.clone(),
                _ => *extends = None,
            }
        }
        assert_eq!(
            script_messages_against(&declaration, script),
            Vec::<String>::new(),
            "{parent:?}"
        );
    }
}

#[test]
fn a_static_below_a_hidden_class_is_read_through_the_class_that_lists_it() {
    // `Base` is not exported: a consumer finds its statics there by what
    // `Sub` lists (a `protected` one was TS2339), and reads and writes
    // `Sub`'s; a write through its own class below gives that class a
    // property of its own (it was refused, I-1074).
    let package = [(
        "lib",
        "class Base {\n  static s: number = 1;\n  protected static p(): number { return 1; }\n}\nexport class Sub extends Base {}\n",
    )];
    let script = |member: &str, main: &str| {
        script_messages(
            &package,
            &format!(
                "import {{ Sub }} from \"@acme/p\";\nclass Mine extends Sub {{\n  {member}\n}}\nfunction main(): void {{\n  {main}\n}}\n"
            ),
        )
    };
    assert_eq!(
        script(
            "static f(): string { return `${this.p()} ${Sub.p()} ${super.s}`; }",
            "Sub.s = 3; console.log(Mine.f());",
        ),
        Vec::<String>::new()
    );
    // (The scope's name of the class, with a note of the package's.)
    let helps = script_helps(
        &package,
        "import { Sub } from \"@acme/p\";\nfunction main(): void {\n  Sub.p();\n}\n",
    );
    let [(message, notes)] = helps.as_slice() else {
        panic!("{helps:?}");
    };
    assert!(
        message.starts_with("Property 'p' is protected") && message.contains("_Base'"),
        "{message}"
    );
    assert!(
        notes
            .iter()
            .any(|note| note.ends_with("name for `Base`, declared by the package `@acme/p`")),
        "{notes:?}"
    );
    for write in [
        "Mine.s = 3;",
        "Mine.s += 3;",
        "Mine.s++;",
        "[Mine.s] = [3];",
        "Mine[\"s\"] = 3;",
    ] {
        assert_eq!(
            script("static f(): void { this.s = 4; super.s = 5; }", write),
            Vec::<String>::new(),
            "{write}"
        );
    }
}

#[test]
fn an_accessor_of_a_hidden_class_is_no_field_of_it() {
    // The entry of a class the package does not export holds its accessors,
    // so an own property listed over one names no field of it, and a setter
    // that reads `this` stays refused on another class; a setter alone too.
    let package = [(
        "lib",
        "class Base {\n  static n: number = 1;\n  static get g(): number { return this.n; }\n  static set g(v: number) { this.n = v; }\n  static set only(v: number) { this.n = v; }\n}\nexport class Sub extends Base {\n  static w(): void { super.g = 3; }\n}\n",
    )];
    for (write, name) in [("Mine.g = 3;", "g"), ("Mine.only = 3;", "only")] {
        let helps = script_helps(
            &package,
            &format!(
                "import {{ Sub }} from \"@acme/p\";\nclass Mine extends Sub {{}}\nfunction main(): void {{\n  {write}\n}}\n"
            ),
        );
        let [(message, notes)] = helps.as_slice() else {
            panic!("{write}: {helps:?}");
        };
        assert_eq!(
            *message,
            not_lowered(&format!(
                "the static `Sub.{name}` of a package's class, run on `Mine`"
            ))
        );
        assert!(
            notes
                .iter()
                .any(|note| note.contains(&format!("the setter of `Sub.{name}` uses `this`"))),
            "{notes:?}"
        );
    }
}

#[test]
fn a_consumers_types_of_statics_below_a_hidden_class_are_typescripts() {
    // Two classes that list a static of a class the package does not
    // export declare one, that class's.
    let optional = "class Hidden {\n  static o?: string = \"a\";\n  protected static size?: number = 1;\n  static n: number = 1;\n}\nexport class A extends Hidden {}\n";
    let two = "class Hidden {\n  protected static p(): string { return \"p\"; }\n  protected static f: number = 1;\n  static q: number = 1;\n}\nexport class A extends Hidden {}\nexport class B extends Hidden {}\n";
    // (The other class declares it itself, or below a further hidden one.)
    let sibling = "class Hidden {\n  protected static p(): string { return \"p\"; }\n}\nexport class A extends Hidden {}\nexport class B extends Hidden {\n  protected static p(): string { return \"b\"; }\n}\n";
    let public = "class Hidden {\n  protected static p(): string { return \"p\"; }\n}\nexport class A extends Hidden {}\nexport class B extends Hidden {\n  static p(): string { return \"b\"; }\n}\n";
    let twice = "class Hidden {\n  protected static p(): string { return \"p\"; }\n}\nclass Again extends Hidden {\n  protected static p(): string { return \"a\"; }\n}\nexport class A extends Hidden {}\nexport class B extends Again {}\n";
    // (Below a class a consumer sees, a hidden one declares them again.)
    let again = "export class Top {\n  protected static p: number = 0;\n  static o?: string = \"t\";\n}\nclass Hidden extends Top {\n  protected static p: number = 1;\n  static o?: string = \"h\";\n}\nexport class A extends Hidden {}\nexport class B extends Hidden {}\n";
    let alike = "import { A, B } from \"@acme/p\";\ntype T = typeof B extends typeof A ? \"yes\" : \"no\";\nconst t: T = \"yes\";\nfunction main(): string {\n  return t;\n}\n";
    let declared = "import { A } from \"@acme/p\";\nclass M extends A {\n  static o: string | undefined = \"m\";\n}\nfunction main(): string {\n  return String(M.o);\n}\n";
    for (package, script) in [
        (optional, declared),
        (two, alike),
        (sibling, alike),
        (public, alike),
        (twice, alike),
        (again, alike),
        (again, declared),
    ] {
        assert_eq!(
            script_messages_against(
                &lowered_beside_optional_statics(&[("lib", package)]).declaration,
                script
            ),
            Vec::<String>::new(),
            "{package}{script}"
        );
    }
}

#[test]
fn a_static_through_super_is_the_entry_of_the_packages_subclass() {
    // `Base` is exported as a type alone, so its functions are none of the
    // package's: a call, a read and a write through `super` name what `Sub`
    // lists, with a hidden class between too (they failed to link).
    let script = "import { Sub } from \"@acme/p\";\nclass M extends Sub {\n  static f(): number {\n    super.g = 2;\n    super.g++;\n    return super.m() + super.p() + super.g + super.s;\n  }\n}\nfunction main(): number {\n  return M.f();\n}\n";
    let base = "let stored: number = 1;\nclass Base {\n  static readonly s: number = 1;\n  static m(): number { return 3; }\n  protected static p(): number { return 4; }\n  static get g(): number { return stored; }\n  protected static set g(v: number) { stored = v; }\n}\nexport type { Base };\n";
    for package in [
        format!("{base}export class Sub extends Base {{}}\n"),
        format!("{base}class Mid extends Base {{}}\nexport class Sub extends Mid {{}}\n"),
    ] {
        let tree = script_tree(&[("lib", &package)], script);
        let mut names: Vec<&str> = (0..tree.exprs_len())
            .filter_map(|id| {
                let id = submilli_front_end::ExprId(u32::try_from(id).unwrap());
                match &tree.try_expr(id).unwrap().kind {
                    TypedExprKind::Call { mangled, .. } => Some(mangled.as_str()),
                    _ => None,
                }
            })
            .collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(
            names,
            [
                "@acme/p#Sub#static#g#<get>",
                "@acme/p#Sub#static#g#<set>",
                "@acme/p#Sub#static#m",
                "@acme/p#Sub#static#p",
                "main#M#static#f"
            ]
        );
    }
    // A setter that reads `this` is refused where the class overrides the
    // accessor too; a static a hidden class redeclares at another type is
    // read at that type.
    let refused = |package: &str, script: &str| script_messages(&[("lib", package)], script);
    assert_eq!(
        refused(
            "export class C {\n  static n: number = 1;\n  static get at(): number { return this.n; }\n  static set at(v: number) { this.n = v; }\n}\n",
            "import { C } from \"@acme/p\";\nclass M extends C {\n  static get at(): number { return 0; }\n  static set at(v: number) { super.at = v; }\n}\nfunction main(): void {\n  M.at = 4;\n}\n",
        ),
        [not_lowered(
            "the static `C.at` of a package's class, run on `M`"
        )]
    );
    assert_eq!(
        refused(
            "export class Top {\n  protected static p: string | number = 0;\n}\nclass Hidden extends Top {\n  protected static p: string = \"h\";\n}\nexport class A extends Hidden {}\n",
            "import { A } from \"@acme/p\";\nclass M extends A {\n  static f(): string { return super.p.toUpperCase(); }\n}\nfunction main(): string {\n  return M.f();\n}\n",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_public_static_a_hidden_class_declares_again_is_its_own() {
    // Below a class that declares or lists the name, seen by a consumer,
    // `Hidden` widens its visibility, narrows its type or adds a parameter:
    // `C` lists `Hidden`'s, no `Top`'s.
    let messages = |top: &str, hidden: &str, body: &str| {
        script_messages(
            &[(
                "lib",
                &format!(
                    "{top}\nexport class A extends Top {{}}\nclass Hidden extends A {{ {hidden} }}\nexport class C extends Hidden {{}}\n"
                ),
            )],
            &format!("import {{ C }} from \"@acme/p\";\nfunction main(): void {{ {body} }}\n"),
        )
    };
    let method = "static p(): string { return \"h\"; }";
    let call = "const s: string = C.p(); console.log(s);";
    for (top, hidden, body) in [
        (
            "export class Top { protected static p(): string { return \"p\"; } }",
            method,
            call,
        ),
        (
            "class Top { protected static p(): string { return \"p\"; } }",
            method,
            call,
        ),
        // (`A`'s is not listed, as `B` has one: `C`'s is.)
        (
            "class Top { protected static p(): string { return \"p\"; } }\nexport class B extends Top { protected static p(): string { return \"b\"; } }",
            method,
            call,
        ),
        (
            "export class Top { protected static p: number = 1; }",
            "static p: number = 2;",
            "C.p = 5; const n: number = C.p; console.log(n);",
        ),
        (
            "export class Top { static p: number | undefined = 1; }",
            "static p: number = 2;",
            "const n: number = C.p; console.log(n);",
        ),
        (
            "export class Top { static readonly p: string | number = 1; }",
            "static readonly p: string = \"h\";",
            "console.log(C.p.length);",
        ),
        (
            "export class Top { static p(x: number): number { return x; } }",
            "static p(x: number, y: number = 2): number { return x + y; }",
            "console.log(C.p(1, 2));",
        ),
    ] {
        assert_eq!(
            messages(top, hidden, body),
            Vec::<String>::new(),
            "{top} {hidden} {body}"
        );
    }
}

#[test]
fn a_write_through_super_past_a_hidden_class_runs_its_setter_or_defines_a_property() {
    // `Hidden`, which the package does not export, declares the field again:
    // the write is of the running class's own property, in each form; an
    // accessor's setter is called.
    let messages = |field: &str, hidden: &str, write: &str| {
        script_messages(
            &[(
                "lib",
                &format!(
                    "export class Top {{ {field} }}\nclass Hidden extends Top {{ {hidden} }}\nexport class A extends Hidden {{}}\n"
                ),
            )],
            &format!(
                "import {{ A }} from \"@acme/p\";\nclass M extends A {{\n  static n: number = 1;\n  {write}\n}}\nfunction main(): void {{\n  console.log(M.n);\n}}\n"
            ),
        )
    };
    let method = |write: &str| format!("static w(): void {{ {write} }}");
    for (field, hidden) in [
        (
            "protected static p: number = 1;",
            "protected static p: number = 2;",
        ),
        (
            "static p: number | undefined = 1;",
            "static p: number | undefined = 2;",
        ),
    ] {
        for write in [
            method("super.p = 8;"),
            method("super[\"p\"] = 8;"),
            method("const q = (super.p = 8); console.log(q);"),
            method("[super.p] = [8];"),
            method("for (super.p of [8]) {}"),
            method("const f = () => { super.p = 8; }; f();"),
            "static { super.p = 8; }".to_string(),
        ] {
            assert_eq!(
                messages(field, hidden, &write),
                Vec::<String>::new(),
                "{field} {write}"
            );
        }
    }
    let accessor = "private static h: number = 2; static get p(): number { return Hidden.h; } static set p(v: number) { Hidden.h = v; }";
    for write in ["super.p = 8;", "super.p += 8;", "[super.p] = [8];"] {
        assert_eq!(
            messages("static p: number = 1;", accessor, &method(write)),
            Vec::<String>::new(),
            "{write}"
        );
    }
}

#[test]
fn a_field_of_a_packages_class_through_super_is_a_missing_read() {
    // D-1933, of a base another package declares: the field; and, where a
    // class the package does not export has a method behind it, a refusal
    // (I-3567), as of the script's own classes.
    let messages = |classes: &str, body: &str| {
        script_messages(
            &[("lib", classes)],
            &format!(
                "import {{ A }} from \"@acme/p\";\nclass M extends A {{ r(): unknown {{ return {body}; }} }}\nfunction main(): void {{\n  console.log(String(new M().r()));\n}}\n"
            ),
        )
    };
    let fields = "class Hidden { x: number = 1; }\nexport class A extends Hidden { y: string = \"y\"; constructor(protected z: number = 2) { super(); } }\n";
    for body in [
        "super[\"x\"] ?? 1",
        "super[\"y\"] ?? 1",
        "super[\"z\"] ?? 1",
        "super[\"y\"]?.length",
    ] {
        assert_eq!(messages(fields, body), Vec::<String>::new(), "{body}");
    }
    let method = "class Hidden { m(): number { return 1; } }\nexport class A extends Hidden { override m = (): number => 2; }\n";
    assert_eq!(
        messages(method, "super[\"m\"]()"),
        [not_lowered(
            "the member `super[\"m\"]` of a base read through `super`"
        )]
    );
    let error = "export class A extends Error { extra: number = 1; }\n";
    assert_eq!(
        messages(error, "super[\"extra\"] ?? 1"),
        Vec::<String>::new()
    );
    assert_eq!(
        messages(error, "super[\"message\"]"),
        [not_lowered(
            "the member `super[\"message\"]` of a base read through `super`"
        )]
    );
}

#[test]
fn another_packages_private_static_by_a_key_of_several_names_is_refused() {
    // I-660: `Box[k]` of a key one of whose names is a `private` static's
    // (TypeScript accepts it), which no package exports (CD-045, rejected):
    // through the class, a package's subclass or the script's, read,
    // written and called; not a key of public names, nor a class of the
    // script's own. A key of a type parameter is the pin's TS2536.
    let package = [(
        "lib",
        "export class Box {\n  private static pm: number = 1;\n  static pub: number = 2;\n  static other: number = 3;\n  private static pf(): number { return Box.pm; }\n  static pg(): number { return Box.pf(); }\n}\nexport class Sub extends Box {}\n",
    )];
    let messages = |body: &str| {
        script_messages(
            &package,
            &format!(
                "import {{ Box, Sub }} from \"@acme/p\";\nclass Mine extends Box {{}}\nclass Own {{\n  private static pm: number = 1;\n  static pub: number = 2;\n}}\nfunction f<K extends \"pm\" | \"pub\">(k: \"pm\" | \"pub\", p: \"pub\" | \"other\", c: \"pf\" | \"pg\", g: K): void {{\n  {body}\n}}\nfunction main(): void {{\n  f(\"pub\", \"other\", \"pg\", \"pub\");\n}}\n"
            ),
        )
    };
    for access in ["Box[k]", "Sub[k]", "Mine[k]", "(Box)[(k)]"] {
        assert_eq!(
            messages(&format!("console.log({access});")),
            [not_lowered(&format!(
                "the private static `{access}` of another package's class"
            ))],
            "{access}"
        );
    }
    assert_eq!(
        messages("console.log(Box[g]);"),
        ["Type 'K' cannot be used to index type 'typeof Box'."]
    );
    let refused = not_lowered("the private static `Box[k]` of another package's class");
    assert_eq!(messages("Box[k] = 3;"), std::slice::from_ref(&refused));
    assert_eq!(messages("Box[k] += 3;"), [refused]);
    assert_eq!(
        messages("Box[c]();"),
        [not_lowered(
            "the private static `Box[c]` of another package's class"
        )]
    );
    assert_eq!(
        messages("console.log(Box[p] + Sub[p] + Mine[p] + Own[k]);"),
        Vec::<String>::new()
    );
}

#[test]
fn an_inherited_static_name_or_length_is_not_listed() {
    // JavaScript gives each class its own `name` and `length` (`Sub.name`
    // is "Sub"), which a base's static of the name does not reach: not
    // listed. A consumer reads `Sub`'s own name (I-661, D-1781), and a call
    // of a static method of the name through `Sub`, which JavaScript throws
    // for, is refused; through `Base` it lowers.
    let package = [(
        "lib",
        "export class Base {\n  static name: string = \"b\";\n  static length(): number { return 7; }\n  static tag: string = \"t\";\n}\nexport class Sub extends Base {}\n",
    )];
    let checked = lowered(&package);
    let mut listed = listed_statics(&checked, "Sub");
    listed.sort();
    assert_eq!(
        listed,
        [
            "get tag -> Sub#static#tag#<own>#<get>",
            "set tag -> Sub#static#tag#<own>#<set>"
        ]
    );
    for (read, construct) in [
        (
            "`${Sub.length()}`",
            "the static `Base.length` through `Sub`, a package's class that inherits it",
        ),
        (
            "`${Mine.length()}`",
            "the static `Base.length` through `Sub`, a package's class that inherits it",
        ),
        // (Its own name is the package's to say, `export { Foo as Bar }`.)
        (
            "Sub.name",
            "the static `Base.name` through `Sub`, a package's class that inherits it",
        ),
    ] {
        let helps = script_helps(
            &package,
            &format!(
                "import {{ Sub }} from \"@acme/p\";\nclass Mine extends Sub {{}}\nfunction main(): string {{\n  return {read};\n}}\n"
            ),
        );
        assert!(
            helps.len() == 1
                && helps[0].0 == not_lowered(construct)
                && helps[0]
                    .1
                    .iter()
                    .any(|help| help.contains("(I-661, INT-462)")),
            "{helps:?}"
        );
    }
    assert_eq!(
        script_messages(
            &package,
            "import { Base, Sub } from \"@acme/p\";\nfunction main(): string {\n  return `${Base.name} ${Base.length()} ${Sub.tag}`;\n}\n"
        ),
        Vec::<String>::new()
    );
}

/// A package's class of a static accessor whose setter is `protected`,
/// and a subclass that inherits it.
const HALF_PROTECTED: &str = "let stored = 1;\nexport class Base {\n  static get g(): number { return stored; }\n  protected static set g(v: number) { stored = v; }\n}\nexport class Sub extends Base {}\n";

#[test]
fn a_dependencys_interface_member_is_read_and_written_by_its_key() {
    // I-618: a declared member of a package's interface, one beside an
    // index signature, and a field the interface inherits from a class,
    // are read by their keys as a script's interface's are (parity
    // `dependency_index_signatures` runs them).
    let package = [(
        "lib",
        "export class C { x: number = 1; }\nexport interface I extends C { [k: string]: number; }\nexport function make(): I { return { x: 4, y: 5 }; }\nexport interface J { a: number; [k: string]: number; }\nexport interface K { a: number; }\nexport function mj(): J { return { a: 1, b: 2 }; }\nexport function mk(): K { return { a: 3 }; }\nexport interface Values<T> { [key: string]: T; }\nexport function vals(): Values<number> { return { count: 1 }; }\n",
    )];
    // Of a union with an object type, by the key (`keyed`).
    assert_eq!(
        script_messages(
            &package,
            "import { vals, Values } from \"@acme/p\";\nfunction g(u: Values<number> | Record<string, number>): number {\n  return u[\"count\"] ?? -1;\n}\nfunction main(): number {\n  return g(vals()) + g({ count: 5 });\n}\n",
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        script_messages(
            &package,
            "import { make, mj, mk, I } from \"@acme/p\";\nfunction g(i: I): number {\n  i[\"x\"] = 2;\n  return i[\"x\"] + i[\"y\"] + i.x;\n}\nfunction main(): number {\n  const k = mk();\n  k[\"a\"] = 6;\n  return g(make()) + mj()[\"a\"] + mj()[\"b\"] + k[\"a\"];\n}\n",
        ),
        Vec::<String>::new()
    );
}

#[test]
fn a_writable_static_of_a_runtime_class_gets_no_own_property_below_a_package_class() {
    // The runtime's classes declare no static field (none of today's
    // does); one that did is the runtime's to give its subclasses, which
    // the package's classes do not list (`inherited_statics`): a package's
    // subclass of it gets no own-property shadow, where one of its own
    // package's base gets them (D-756, D-761).
    let [mut prelude, host, stdlib] = runtime_groups();
    let error = prelude
        .iter_mut()
        .find_map(|declaration| declaration.types.get_mut("Error"))
        .unwrap();
    let TypeKind::Class { static_fields, .. } = &mut error.kind else {
        panic!("a class");
    };
    static_fields.insert(
        "count".to_string(),
        submilli_front_end::FieldSig {
            ty: Type::Number,
            visibility: Visibility::Public,
            readonly: false,
            optional: false,
            method: false,
            over_prototype: false,
            abstract_property: false,
            private_name: false,
            inherited_from: None,
            doc: None,
        },
    );
    let source = "export class AppError extends Error {}\nexport class Own {\n  static count: number = 1;\n}\nexport class Sub extends Own {}\n";
    let mut sources = Sources::new();
    let file = sources.add("lib", source).unwrap();
    let root = ModulePath::from("lib");
    let modules = [PackageModule { path: &root, file }];
    let (prelude, host): (Vec<_>, Vec<_>) = (prelude.iter().collect(), host.iter().collect());
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let checked = FRONT_END
        .check_package(&PackageRequest {
            name: "@acme/p",
            root_module: &root,
            modules: &modules,
            sources: &sources,
            prelude: &prelude,
            host: &host,
            stdlib: &stdlib,
            dependencies: &[],
            transitive: &[],
            config: None,
            surface: PackageSurface::Public,
        })
        .unwrap();
    assert_eq!(checked.diagnostics, []);
    let own: Vec<&str> = checked
        .typed_ast
        .functions
        .iter()
        .map(|function| function.mangled_name.as_str())
        .filter(|name| name.contains("#<own>#"))
        .collect();
    assert_eq!(
        own,
        [
            "@acme/p#Sub#static#count#<own>#<get>",
            "@acme/p#Sub#static#count#<own>#<set>"
        ]
    );
}

#[test]
fn the_narrowing_analysis_resolves_no_imports_target() {
    // Row `narrowing-across-own-calls` (O-132, PRF-005 review round 4): the
    // target of `f`'s alias, an `export default` of a property read, is the
    // checker's check of `a.b`, whose read of `a` asks for the analysis: the
    // analysis's lookup passes over the alias, never resolving it (D-954),
    // so no TS2303 comes of it, and `f()` may run `h` again.
    let b = "const a = { b(): void {} };\nexport default a.b;\n";
    let lib = "import f from \"./b\";\nlet g: string | undefined = \"x\";\nexport function h(): number {\n  if (g !== undefined) {\n    f();\n    return g.length;\n  }\n  g = undefined;\n  return 0;\n}\n";
    // (Row `default-exports`' error, STC0115, aside.)
    let checked = |messages: Vec<String>| -> Vec<String> {
        messages
            .into_iter()
            .filter(|message| message != common::DEFAULT_EXPORT)
            .collect()
    };
    assert_eq!(
        checked(messages_of("@acme/p", &[("lib", lib), ("b", b)])),
        ["'g' is possibly 'undefined'."]
    );
    // 1,600 such modules, each called: one analysis (66 s and 3.1 GB when
    // each alias's check started another).
    let count = 1_600;
    let mut modules: Vec<(String, String)> = (0..count)
        .map(|i| {
            (
                format!("m{i}"),
                format!("const a{i} = {{ b(): void {{}} }};\nexport default a{i}.b;\n"),
            )
        })
        .collect();
    let mut imports = String::new();
    let mut calls = String::new();
    for i in 0..count {
        writeln!(imports, "import f{i} from \"./m{i}\";").unwrap();
        writeln!(calls, "  f{i}();").unwrap();
    }
    let main = format!("{imports}export function h(): void {{\n{calls}}}\n");
    modules.push(("lib".to_string(), main));
    let modules: Vec<(&str, &str)> = modules
        .iter()
        .map(|(path, text)| (path.as_str(), text.as_str()))
        .collect();
    let start = std::time::Instant::now();
    let messages = checked(messages_of("@acme/p", &modules));
    let elapsed = start.elapsed();
    assert_eq!(messages, Vec::<String>::new());
    assert!(elapsed < std::time::Duration::from_secs(20), "{elapsed:?}");
}

#[test]
fn an_imported_let_another_function_assigns_keeps_the_narrowing() {
    // Row `narrowing-across-calls` (O-127, D-1021): the import reads the
    // module's `let`, which its `set` assigns, and a `let` only its module's
    // top level assigns.
    let main = "import { g, set } from \"./a\";\nexport function main(): number {\n  if (typeof g === \"string\") {\n    set();\n    return g.length;\n  }\n  return 0;\n}\n";
    lowered(&[
        ("lib", main),
        (
            "a",
            "export let g: string | number = \"a\";\nexport function set(): void {\n  g = 5;\n}\n",
        ),
    ]);
    lowered(&[
        ("lib", main),
        (
            "a",
            "export let g: string | number = \"a\";\ng = 5;\nexport function set(): void {}\n",
        ),
    ]);
}

/// A result TypeScript infers from a read of a stored missing value (row
/// `missing-read-storage`, INT-147, D-1238) is declared with its
/// `undefined`: a program that takes the package checks it. A use at `T` in
/// another module is the rule's error there, naming the read.
#[test]
fn an_inferred_result_of_a_stored_read_is_declared_with_undefined() {
    let store = "let G: number | undefined = 0;\nexport function at(xs: number[], i: number) { G = xs[i]; return G; }\n";
    let checked = lowered(&[
        ("store", store),
        (
            "lib",
            "import { at } from \"./store\";\nexport { at };\nexport function or(xs: number[]): number { return at(xs, 5) ?? 1; }\n",
        ),
    ]);
    let declared = format!("{:?}", checked.declaration.values["at"].kind);
    assert!(declared.contains("Undefined"), "{declared}");
    let messages = messages_of(
        "@acme/p",
        &[
            ("store", store),
            (
                "lib",
                "import { at } from \"./store\";\nexport function plus(xs: number[]): number { return at(xs, 5) + 1; }\n",
            ),
        ],
    );
    assert_eq!(
        messages,
        [
            "`G` may hold the missing value of a read stored into it, and TypeScript infers the type here with its `undefined`: Object is possibly 'undefined'."
        ]
    );
}

/// A package declares what TypeScript infers of a local or an array that holds a
/// stored read (D-1278): the check tried of it with the read's `undefined` is not
/// taken where it changes that. Where it does not, it is.
#[test]
fn a_tried_check_changes_no_declaration() {
    let store = "let G: number | undefined = 0;\nfunction id<T>(x: T): T { return x; }\n";
    let results = [
        "{ G = xs[5]; const a = []; a.push(G); return a; }",
        "{ G = xs[5]; const v = G; return id(v); }",
        "{ G = xs[5]; const v = G; const a = []; a.push(G); return [id(v), a[0]]; }",
    ];
    for body in results {
        let source = format!("{store}export function f(xs: number[]) {body}\n");
        let checked = lowered(&[("lib", &source)]);
        let declared = format!("{:?}", checked.declaration.values["f"].kind);
        assert!(!declared.contains("Undefined"), "{body}: {declared}");
    }
    let taken = format!(
        "{store}export function f(xs: number[]) {{ G = xs[5]; const v = G; const a = []; a.push(G); return (id(v) ?? 1) + (a[0] ?? 2); }}\n"
    );
    let checked = lowered(&[("lib", &taken)]);
    let tree = &checked.typed_ast;
    let is_typed = (0..tree.exprs_len())
        .map(|index| {
            tree.try_expr(submilli_front_end::ExprId(u32::try_from(index).unwrap()))
                .unwrap()
        })
        .any(|expr| {
            matches!(expr.kind, TypedExprKind::NullishCoalesce { lhs, .. }
                if tree.try_expr(lhs).unwrap().ty.names_undefined())
        });
    assert!(is_typed, "{taken}");
}

/// Where a tried check changes what a package declares, only the reads that change
/// it stay as they were (I-1675): those of a function whose result is declared, and
/// not those beside it, of a local or of an array.
#[test]
fn a_declaration_leaves_only_the_reads_that_change_it() {
    let store = "let G: number | undefined = 0;\nfunction id<T>(x: T): T { return x; }\n";
    let maybe = Type::union(vec![Type::Number, Type::Undefined]);
    let types_of = |checked: &CheckedPackage, source: &str, text: &str| -> Vec<Type> {
        let tree = &checked.typed_ast;
        (0..tree.exprs_len())
            .map(|index| {
                tree.try_expr(submilli_front_end::ExprId(u32::try_from(index).unwrap()))
                    .unwrap()
            })
            .filter(|expr| {
                source.get(
                    usize::try_from(expr.span.start).unwrap()
                        ..usize::try_from(expr.span.end).unwrap(),
                ) == Some(text)
            })
            .map(|expr| expr.ty.clone())
            .collect()
    };
    let local = "export function f(xs: number[]) { G = xs[5]; const w = G; return id(w); }";
    let array = "export function e(xs: number[]) { G = xs[5]; const c = []; c.push(G); return c; }";
    let through = "function i(xs: number[]) { G = xs[5]; const w = G; return id(w); }\nexport const j = (xs: number[]) => i(xs);";
    for declared in [vec![local], vec![array], vec![through], vec![local, array]] {
        let source = format!(
            "{store}{}\nexport function h(xs: number[]): number {{ G = xs[5]; const v = G; return id(v) ?? 2; }}\nexport function a(xs: number[]): number {{ G = xs[5]; const b = []; b.push(G); return b[0] ?? 3; }}\n",
            declared.join("\n")
        );
        let checked = lowered(&[("lib", &source)]);
        assert!(
            ["e", "f", "j"]
                .iter()
                .filter_map(|name| checked.declaration.values.get(*name))
                .all(|value| !format!("{:?}", value.kind).contains("Undefined")),
            "{source}"
        );
        for read in ["id(v)", "b[0]"] {
            assert_eq!(
                types_of(&checked, &source, read),
                std::slice::from_ref(&maybe),
                "{read} of {source}"
            );
        }
        for kept in types_of(&checked, &source, "id(w)") {
            assert_eq!(kept, Type::Number, "{source}");
        }
    }
    // More arrays' reads that change it together than the trials tell apart, where
    // the change is of a function that holds none of them.
    for count in [4, 12] {
        let each = |text: &str| -> String {
            (0..count)
                .map(|n: usize| text.replace('$', &n.to_string()))
                .collect()
        };
        let arrays =
            each("function e$(xs: number[]) { G = xs[5]; const c = []; c.push(G); return c; }\n");
        let calls = each("e$(xs), ");
        // (A read of no function, too.)
        let block =
            "let out = 0; class Q { static { G = [1][5]; const u = G; out = id(u) ?? 2; } }\n";
        let user =
            format!("export function h(xs: number[]) {{ return [{calls}[k(xs) ?? 1, out]]; }}\n");
        let local = "function k(xs: number[]) { G = xs[5]; const v = G; return id(v); }\n";
        for parts in [
            [arrays.as_str(), local, &user],
            [local, arrays.as_str(), &user],
        ] {
            let source = format!("{store}{block}{}", parts.concat());
            let checked = lowered(&[("lib", &source)]);
            for read in ["id(v)", "id(u)"] {
                assert_eq!(
                    types_of(&checked, &source, read),
                    std::slice::from_ref(&maybe),
                    "{read} of {source}"
                );
            }
            let value = checked.declaration.values.get("h").unwrap();
            assert!(
                !format!("{:?}", value.kind).contains("Undefined"),
                "{source}"
            );
        }
    }
}
