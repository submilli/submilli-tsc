//! The owner-aware script inference, crate-private as upstream's
//! (`infer_with_transitive_for_owner_checked`; row `test-visibility`,
//! D-017): a package's test file imports its owner's non-entry modules by
//! relative path, and the owner sees its own `finalizer` export.

use std::collections::{BTreeMap, BTreeSet};

use submilli_front_end::{
    FieldSig, FileId, GenericParameters, ModulePath, PackageDeclaration, Span, Type, TypeKind,
    TypeSymbol, ValueKind, ValueSymbol, Visibility,
};

use super::{TestModule, TestModules, infer_with_transitive_for_owner_checked};
use crate::global_scope::RuntimeDeclarations;
use crate::syntax_tree::SyntaxTree;

const OWNER: &str = "@acme/paths";

/// `(message, covered text)` of each diagnostic of the test `source` at
/// `importer` of `owner` (none for no test) with the owner's `modules`,
/// inferred with the runtime's declarations and `packages`, but the
/// lowering's.
fn infer_test(
    source: &str,
    owner: Option<&str>,
    importer: &str,
    modules: &BTreeMap<ModulePath, TestModule>,
    packages: &[PackageDeclaration],
) -> Vec<(String, String)> {
    let file = FileId(4);
    let (tree, parse) = SyntaxTree::parse(source, file).unwrap();
    assert_eq!(parse, []);
    let runtime = RuntimeDeclarations::read().unwrap();
    let mut refs = runtime.packages();
    refs.extend(packages.iter());
    let importer = ModulePath::from(importer);
    let test = owner.map(|owner| TestModules {
        importer: &importer,
        owner,
        modules,
    });
    let (_, diagnostics) =
        infer_with_transitive_for_owner_checked(owner, source, "main", &tree, &refs, &[], test)
            .unwrap();
    diagnostics
        .iter()
        .filter(|diagnostic| !diagnostic.message.starts_with("this compiler cannot lower"))
        .map(|diagnostic| {
            let covered = if diagnostic.span.file == file {
                source
                    .get(diagnostic.span.start as usize..diagnostic.span.end as usize)
                    .unwrap_or("")
            } else {
                ""
            };
            (diagnostic.message.clone(), covered.to_string())
        })
        .collect()
}

fn module_mangled(module: &str, name: &str) -> submilli_front_end::MangledName {
    submilli_front_end::mangle::package_module_symbol(OWNER, module, name)
}

fn function(mangled: submilli_front_end::MangledName, name: &str, ret: Type) -> ValueSymbol {
    ValueSymbol {
        name: name.to_string(),
        mangled_name: mangled,
        declaration_span: Span::at(FileId(0)),
        kind: ValueKind::Function {
            overloads: Vec::new(),
            generics: GenericParameters::default(),
            params: Vec::new(),
            ret,
            type_predicate: None,
            doc: None,
        },
    }
}

/// The class `Point` of the owner's module `geo`, with a private field, so
/// that only its one declaration is assignable to it.
fn point() -> TypeSymbol {
    TypeSymbol {
        name: "Point".to_string(),
        mangled_name: module_mangled("geo", "Point"),
        declaration_span: Span::at(FileId(0)),
        kind: TypeKind::Class {
            generics: GenericParameters::default(),
            fields: [(
                "secret".to_string(),
                FieldSig {
                    private_name: false,
                    ty: Type::Number,
                    visibility: Visibility::Private,
                    readonly: false,
                    optional: false,
                    method: false,
                    over_prototype: false,
                    abstract_property: false,
                    doc: None,
                },
            )]
            .into_iter()
            .collect(),
            narrowing_checks: BTreeMap::new(),
            methods: BTreeMap::new(),
            method_visibility: BTreeMap::new(),
            accessors: Vec::new(),
            constructor: Vec::new(),
            constructor_visibility: Visibility::Public,
            statics: BTreeMap::new(),
            static_visibility: BTreeMap::new(),
            static_fields: BTreeMap::new(),
            extends: None,
            implements: Vec::new(),
            doc: None,
            static_accessors: Vec::new(),
        },
        type_only: false,
    }
}

fn point_ref() -> Type {
    Type::ClassRef {
        mangled: module_mangled("geo", "Point"),
        package: submilli_front_end::Package(OWNER.to_string()),
        name: "Point".to_string(),
        args: Vec::new(),
    }
}

/// The owner's public declaration: `join(): Point`, `Point` itself (the
/// entry module re-exports it) and `finalizer`.
fn owner_declaration() -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package(OWNER);
    declaration.values.insert(
        "join".to_string(),
        function(
            submilli_front_end::mangle::package_symbol(OWNER, "join"),
            "join",
            point_ref(),
        ),
    );
    declaration.values.insert(
        "finalizer".to_string(),
        function(
            submilli_front_end::mangle::package_symbol(OWNER, "finalizer"),
            "finalizer",
            Type::Void,
        ),
    );
    declaration.types.insert("Point".to_string(), point());
    declaration
}

/// The owner's modules `geo` (`origin(): Point`, `Point`; `hidden`
/// unexported) and `util/strings` (`pad(): string`), and its entry module
/// `lib`, which a test imports by the package's name.
fn test_modules() -> BTreeMap<ModulePath, TestModule> {
    let mut geo = PackageDeclaration::with_package(OWNER);
    geo.values.insert(
        "origin".to_string(),
        function(module_mangled("geo", "origin"), "origin", point_ref()),
    );
    geo.types.insert("Point".to_string(), point());
    let mut strings = PackageDeclaration::with_package(OWNER);
    strings.values.insert(
        "pad".to_string(),
        function(module_mangled("util/strings", "pad"), "pad", Type::String),
    );
    let lib = owner_declaration();
    [
        ("geo", geo, BTreeSet::from(["hidden".to_string()])),
        ("util/strings", strings, BTreeSet::new()),
        ("lib", lib, BTreeSet::new()),
    ]
    .into_iter()
    .map(|(path, declaration, unexported)| {
        (
            ModulePath::from(path),
            TestModule {
                declaration,
                unexported,
            },
        )
    })
    .collect()
}

#[test]
fn a_test_imports_its_owners_modules_by_relative_path() {
    // Upstream's `populate_test_module_import`: `../src/geo` of
    // `tests/paths.test` is the module `geo`; its `Point` is the owner's one
    // class, which the public `join` returns too.
    let source = "import { origin, Point } from \"../src/geo\";\nimport * as S from \"../src/util/strings\";\nimport * as strings from \"../src/util/strings.ts\";\nimport { join } from \"@acme/paths\";\nconst p: Point = join();\nconst q: Point = origin();\nconst s: string = S.pad() + strings.pad();\nconst n: number = S.pad();\nconsole.log(p, q, s, n);\n";
    let found = infer_test(
        source,
        Some(OWNER),
        "tests/paths.test",
        &test_modules(),
        &[owner_declaration()],
    );
    assert_eq!(
        found,
        [(
            "Type 'string' is not assignable to type 'number'.".to_string(),
            "n".to_string()
        )]
    );
}

#[test]
fn a_tests_default_import_of_its_owners_module_is_typescripts_error() {
    // D-176 (O-74 clarified): a default import binds the namespace of a
    // package only. The owner's module is a TypeScript module of no default
    // export, though the test reads its rendered declaration, which the pin
    // would give a declaration file's synthetic default.
    let source = "import strings from \"../src/util/strings\";\nimport { default as d } from \"../src/geo\";\nconsole.log(strings, d);\n";
    let found = infer_test(
        source,
        Some(OWNER),
        "tests/paths.test",
        &test_modules(),
        &[owner_declaration()],
    );
    let messages: Vec<&str> = found.iter().map(|(message, _)| message.as_str()).collect();
    assert_eq!(messages.len(), 2, "{found:?}");
    assert!(messages[0].ends_with("has no default export."), "{found:?}");
    assert!(
        messages[1].contains("has no exported member 'default'"),
        "{found:?}"
    );
}

#[test]
fn a_tests_import_of_its_owners_module_waits_for_the_packages_lowering() {
    // INT-014 lowers a script's imports of packages; an import of a
    // relative module, the owner's, is refused once (a package's lowering,
    // INT-007, lowers its own modules; a test's import of them is INT-134's),
    // and the reads of its names are no new error.
    let source = "import { origin } from \"../src/geo\";\nimport * as S from \"../src/util/strings\";\nconst p = origin();\nconst s = S.pad();\nconsole.log(s);\n";
    let file = FileId(4);
    let (tree, parse) = SyntaxTree::parse(source, file).unwrap();
    assert_eq!(parse, []);
    let runtime = RuntimeDeclarations::read().unwrap();
    let mut refs = runtime.packages();
    let owner = owner_declaration();
    refs.push(&owner);
    let importer = ModulePath::from("tests/paths.test");
    let modules = test_modules();
    let test = TestModules {
        importer: &importer,
        owner: OWNER,
        modules: &modules,
    };
    let (typed_ast, diagnostics) = infer_with_transitive_for_owner_checked(
        Some(OWNER),
        source,
        "main",
        &tree,
        &refs,
        &[],
        Some(test),
    )
    .unwrap();
    // The statement that reads a name of the refused import is a
    // placeholder in the whole tree (INT-026); `S.pad()` reads the
    // owner's function through its declaration, and the statements after
    // it lower.
    assert_eq!(typed_ast.top_level_statements.len(), 3);
    let first = typed_ast.top_level_statements[0];
    let submilli_front_end::typed_ast::TypedStmtKind::Expr(value) =
        typed_ast.try_stmt(first).unwrap().kind
    else {
        panic!("a placeholder statement");
    };
    let value = typed_ast.try_expr(value).unwrap();
    assert_eq!(
        (&value.kind, &value.ty),
        (
            &submilli_front_end::typed_ast::TypedExprKind::Null,
            &submilli_front_end::Type::Error
        )
    );
    let found: Vec<(&str, &str)> = diagnostics
        .iter()
        .map(|diagnostic| {
            (
                diagnostic.message.as_str(),
                source
                    .get(diagnostic.span.start as usize..diagnostic.span.end as usize)
                    .unwrap_or(""),
            )
        })
        .collect();
    let message =
        "this compiler cannot lower an import of a relative module to the runtime's typed AST yet";
    assert_eq!(
        found,
        [
            (message, "import { origin } from \"../src/geo\";"),
            (message, "import * as S from \"../src/util/strings\";"),
        ]
    );
}

#[test]
fn a_test_imports_nothing_else_by_relative_path() {
    // Upstream refuses an escape, a path outside `src/`, the entry module
    // (imported by the package's name) and a module that is not there; the
    // pin's TS2307 here, as for any specifier that names nothing (D-140).
    for specifier in [
        "../src/lib",
        "./geo",
        "../../geo",
        "../other/geo",
        "../src/nope",
        "../src",
    ] {
        let source = format!("import {{ origin }} from \"{specifier}\";\nconsole.log(origin);\n");
        let found = infer_test(
            &source,
            Some(OWNER),
            "tests/paths.test",
            &test_modules(),
            &[owner_declaration()],
        );
        assert_eq!(
            found,
            [(
                format!("Cannot find module '{specifier}' or its corresponding type declarations."),
                format!("\"{specifier}\"")
            )],
            "{specifier}"
        );
    }
    // A test at the package's root imports `./src/geo`; a test of no owner,
    // a script, imports no module.
    let source = "import { origin } from \"./src/geo\";\nconsole.log(origin());\n";
    assert_eq!(
        infer_test(source, Some(OWNER), "paths.test", &test_modules(), &[]),
        []
    );
    let found = infer_test(source, None, "paths.test", &test_modules(), &[]);
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn a_name_a_test_module_does_not_export_is_the_pins_error() {
    // Upstream: "`hidden` is not exported from `../src/geo`" (its hint is
    // DIA-002's); the pin's TS2305.
    let found = infer_test(
        "import { hidden } from \"../src/geo\";\nconsole.log(hidden);\n",
        Some(OWNER),
        "tests/paths.test",
        &test_modules(),
        &[owner_declaration()],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].0.ends_with("has no exported member 'hidden'."),
        "{found:?}"
    );
    assert_eq!(found[0].1, "hidden");
}

#[test]
fn only_the_owner_sees_its_finalizer() {
    // Upstream's `infer_with_transitive_for_owner_checked`: every other
    // consumer gets `PackageDeclaration::without_finalizer`.
    let source = "import { finalizer } from \"@acme/paths\";\nconst v: void = finalizer();\nconsole.log(v);\n";
    let modules = BTreeMap::new();
    assert_eq!(
        infer_test(
            source,
            Some(OWNER),
            "tests/a.test",
            &modules,
            &[owner_declaration()]
        ),
        []
    );
    for owner in [None, Some("@acme/other")] {
        let found = infer_test(
            source,
            owner,
            "tests/a.test",
            &modules,
            &[owner_declaration()],
        );
        assert_eq!(
            found,
            [(
                "Module '\"@acme/paths\"' has no exported member 'finalizer'.".to_string(),
                "finalizer".to_string()
            )],
            "{owner:?}"
        );
    }
}

#[test]
fn a_test_modules_type_of_a_global_place_is_the_global() {
    // A test module re-exports a type whose one place is a global (the
    // prelude's `Error`) as `globalThis.Error`, not as the module's own
    // value of the same name.
    let runtime = RuntimeDeclarations::read().unwrap();
    let prelude = runtime
        .packages()
        .into_iter()
        .find(|declaration| declaration.package_name == "submilli:prelude")
        .unwrap();
    let error = prelude.types.get("Error").unwrap().clone();
    let mut e = PackageDeclaration::with_package(OWNER);
    e.types.insert("MyErr".to_string(), error);
    e.values.insert(
        "Error".to_string(),
        function(module_mangled("e", "Error"), "Error", Type::Number),
    );
    let modules: BTreeMap<ModulePath, TestModule> = [(
        ModulePath::from("e"),
        TestModule {
            declaration: e,
            unexported: BTreeSet::new(),
        },
    )]
    .into_iter()
    .collect();
    let found = infer_test(
        "import { MyErr, Error as E2 } from \"../src/e\";\nconst x: MyErr = new Error(\"a\");\nconst n: number = E2();\nconst bad: MyErr = 1;\nconsole.log(x, n, bad);\n",
        Some(OWNER),
        "tests/e.test",
        &modules,
        &[],
    );
    assert_eq!(
        found,
        [(
            "Type 'number' is not assignable to type 'Error'.".to_string(),
            "bad".to_string()
        )]
    );
}

#[test]
fn a_test_modules_type_no_package_places_is_hidden_for_every_file() {
    // With no owner among the packages, a test module's types have no place:
    // each is hidden, and the module re-exports the hidden declaration.
    let found = infer_test(
        "import { origin, Point } from \"../src/geo\";\nconst p: Point = origin();\nconst n: number = p;\nconsole.log(n);\n",
        Some(OWNER),
        "tests/paths.test",
        &test_modules(),
        &[],
    );
    assert_eq!(found.len(), 1, "{found:?}");
    // The hidden declaration's reserved name is what the type printer
    // writes (I-056).
    assert!(
        found[0].0.ends_with("is not assignable to type 'number'.") && found[0].1 == "n",
        "{found:?}"
    );
}

#[test]
fn a_test_modules_values_map_back_to_their_entries() {
    // The side table leads from each rendered test-module value back to its
    // entry, as for a package's (the lowering reads it, INT-014).
    use crate::global_scope::{GlobalScope, Meaning, Symbol};
    let modules = test_modules();
    let rendered: Vec<(&ModulePath, &PackageDeclaration)> = modules
        .iter()
        .map(|(path, module)| (path, &module.declaration))
        .collect();
    let runtime = RuntimeDeclarations::read().unwrap();
    let owner = owner_declaration();
    let mut refs = runtime.packages();
    refs.push(&owner);
    let scope = GlobalScope::for_owner(&refs, &[], Some(OWNER), &rendered).unwrap();
    let file = scope
        .test_module_files()
        .get(&ModulePath::from("geo"))
        .unwrap();
    let index = scope.file_index(file).unwrap();
    let entry = scope
        .entries()
        .at(index, &["origin".to_string()], Meaning::Value)
        .unwrap();
    assert_eq!(entry.package, OWNER);
    assert!(
        matches!(entry.symbol, Symbol::Value(value) if value.mangled_name == module_mangled("geo", "origin"))
    );
}
