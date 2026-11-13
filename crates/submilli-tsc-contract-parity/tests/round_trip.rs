//! Every mirrored type round-trips through upstream's on upstream's own
//! output: the typed ASTs and diagnostics of upstream's fixture programs,
//! its runtime and standard-library declarations, the declarations and type
//! info tables of its fixture packages, and its compile errors. Ours prints
//! as upstream's (`Debug`), and declarations serialize identically.

mod common;

use std::collections::BTreeMap;

use common::{FIXTURES, files_under, manifest, on_big_stack, round_trip, show, show_all};
use submilli_tsc_contract_parity::{Mirror, ours, up};

/// The single-file fixture programs: every `.ts` under the fixtures that is
/// not part of a package fixture (a directory with a `packages.manifest`).
fn script_fixtures() -> Vec<String> {
    let files = files_under(FIXTURES);
    let package_dirs: Vec<String> = files
        .iter()
        .filter_map(|path| path.strip_suffix("/packages.manifest"))
        .map(|dir| format!("{dir}/"))
        .collect();
    files
        .into_iter()
        .filter(|path| path.ends_with(".ts"))
        .filter(|path| !package_dirs.iter().any(|dir| path.starts_with(dir)))
        .collect()
}

/// The fields, variants and constraints that the pin added to the typed
/// AST (D-126, D-130), by the label each is counted under: the fixtures
/// must reach each of them, so the round trips convert them.
fn added_at_the_pin(typed_ast: &up::TypedAst) -> Vec<&'static str> {
    let printed = format!("{typed_ast:?}");
    let mut found = Vec::new();
    for (label, present) in [
        (
            "call_spread_index_reads",
            !typed_ast.call_spread_index_reads.is_empty(),
        ),
        (
            "maybe_missing_locals",
            !typed_ast.maybe_missing_locals.is_empty(),
        ),
        (
            "widened_missing_reads",
            !typed_ast.widened_missing_reads.is_empty(),
        ),
        (
            "missing_reads_undefined",
            !typed_ast.missing_reads_undefined.is_empty(),
        ),
        ("widened_bindings", !typed_ast.widened_bindings.is_empty()),
        (
            "call_spread_values",
            !typed_ast.call_spread_values.is_empty(),
        ),
        (
            "tuple_call_spread_sources",
            !typed_ast.tuple_call_spread_sources.is_empty(),
        ),
        ("Type::KeyOf", printed.contains("KeyOf(")),
        ("Type::IndexedAccess", printed.contains("IndexedAccess {")),
        (
            "TypedChainPart::Constraint",
            printed.contains("Constraint {"),
        ),
        (
            "GenericParameters::constraints",
            typed_ast
                .functions
                .iter()
                .any(|function| !function.generics.constraints.is_empty()),
        ),
        // The re-pin to `b13b1727` (D-221).
        ("Type::Mapped", printed.contains("Mapped {")),
        ("Type::Conditional", printed.contains("Conditional {")),
        ("Type::Intersection", printed.contains("Intersection(")),
        ("more_indexes", printed.contains("more_indexes: [Index")),
        (
            "TypedInterfaceDecl::extends",
            typed_ast.types.iter().any(|declaration| {
                matches!(declaration, up::TypedTypeDecl::Interface(interface) if !interface.extends.is_empty())
            }),
        ),
        (
            "PredicateKind::Asserts",
            printed.contains("kind: Asserts") || printed.contains("kind: AssertsTruthy"),
        ),
        (
            "TypedArrayElement::Spread in authored_arguments",
            typed_ast
                .authored_arguments
                .values()
                .flatten()
                .any(|element| matches!(element, up::TypedArrayElement::Spread(_))),
        ),
        (
            "TypedClassDecl::generics",
            typed_ast.types.iter().any(|declaration| {
                matches!(declaration, up::TypedTypeDecl::Class(class) if !class.generics.is_empty())
            }),
        ),
    ] {
        if present {
            found.push(label);
        }
    }
    found
}

#[test]
fn typed_asts_and_diagnostics_of_upstreams_fixtures_round_trip() {
    let fixtures = script_fixtures();
    assert!(fixtures.len() > 500, "only {} fixtures", fixtures.len());
    let mut with_statements = 0;
    let mut added: BTreeMap<&'static str, usize> = BTreeMap::new();
    for (path, source) in fixtures.iter().zip(show_all(&fixtures)) {
        on_big_stack(|| {
            let (typed_ast, diagnostics) = up::typecheck_to_typed_ast(&source, up::FileId(0));
            if typed_ast.stmts_len() > 0 {
                with_statements += 1;
            }
            for label in added_at_the_pin(&typed_ast) {
                *added.entry(label).or_default() += 1;
            }
            round_trip::<ours::TypedAst>(path, typed_ast);
            round_trip::<Vec<ours::Diagnostic>>(path, diagnostics);
        });
    }
    assert!(
        with_statements > 500,
        "only {with_statements} typed ASTs with statements"
    );
    // Upstream's own front end writes no `Type::Mapped` or
    // `Type::Conditional` at `b13b1727` (CD-004 has it lower neither), so
    // its fixtures reach every addition but those two, which
    // `tests/surface.rs` converts from types of ours
    // (`the_types_of_the_new_pin_behave_as_upstreams`).
    assert_eq!(
        added.len(),
        17,
        "fixtures reach only these additions of the pin: {added:?}"
    );
}

#[test]
fn the_runtimes_declarations_round_trip_and_serialize_identically() {
    let (prelude, host, internal) = up::runtime::prelude::cached_runtime_package_declarations();
    let stdlib = up::runtime::stdlib_package_declarations();
    let all: Vec<up::PackageDeclaration> = prelude
        .iter()
        .chain(host)
        .chain(internal)
        .chain(&stdlib)
        .cloned()
        .collect();
    assert!(all.len() > 15, "{} declarations", all.len());
    for declaration in all {
        let label = declaration.package_name.clone();
        on_big_stack(|| {
            let json = serde_json::to_string(&declaration).unwrap();
            let ours = round_trip::<ours::PackageDeclaration>(&label, declaration);
            assert_eq!(serde_json::to_string(&ours).unwrap(), json, "{label}");
            // `Debug`, not `==`: a NaN default is not equal to itself.
            let read: ours::PackageDeclaration = serde_json::from_str(&json).unwrap();
            assert!(
                format!("{read:?}") == format!("{ours:?}"),
                "{label}: ours reads upstream's JSON"
            );
        });
    }
}

#[test]
fn the_declarations_and_type_info_of_upstreams_fixture_packages_round_trip() {
    let files = files_under(FIXTURES);
    let manifests: Vec<&String> = files
        .iter()
        .filter(|path| path.ends_with("/packages.manifest"))
        .collect();
    assert!(
        manifests.len() > 20,
        "only {} package fixtures",
        manifests.len()
    );
    let mut compiled = 0;
    let mut with_root_module = 0;
    for manifest_path in manifests {
        let dir = manifest_path.trim_end_matches("/packages.manifest");
        let mut declarations: BTreeMap<String, up::PackageDeclaration> = BTreeMap::new();
        for package in manifest(&show(manifest_path)) {
            let prefix = format!("{dir}/{}/", package.dir);
            let sources: Vec<(String, String)> = files
                .iter()
                .filter(|path| path.starts_with(&prefix) && path.ends_with(".ts"))
                .map(|path| {
                    let module = path[prefix.len()..].trim_end_matches(".ts").to_string();
                    (module, show(path))
                })
                .collect();
            let deps: Vec<&up::PackageDeclaration> = package
                .deps
                .iter()
                .filter_map(|name| declarations.get(name))
                .collect();
            let label = format!("{dir} {}", package.name);
            let result = on_big_stack(|| {
                if package.root {
                    let source = &sources.iter().find(|(module, _)| module == "main")?.1;
                    let script = up::compile::compile_script_checked(
                        source,
                        "main.ts",
                        up::FileId(0),
                        &deps,
                        &[],
                    );
                    if let Ok(script) = script {
                        round_trip::<ours::TypeInfoTable>(&label, script.type_info);
                    }
                    return None;
                }
                let modules: Vec<up::compile::PackageSourceModule<'_>> = sources
                    .iter()
                    .map(|(module, source)| up::compile::PackageSourceModule {
                        path: up::ModulePath::from(module.as_str()),
                        source,
                    })
                    .collect();
                let (typed_ast, diagnostics) = up::typecheck_package_to_typed_ast(
                    &package.name,
                    up::ModulePath::from("lib"),
                    &modules,
                );
                if typed_ast.package_root_module.is_some() {
                    with_root_module += 1;
                }
                round_trip::<ours::TypedAst>(&label, typed_ast);
                round_trip::<Vec<ours::Diagnostic>>(&label, diagnostics);
                let package_result = up::compile::compile_package_checked(
                    &package.name,
                    up::ModulePath::from("lib"),
                    &modules,
                    &deps,
                );
                match package_result {
                    Ok(package_artifact) => {
                        round_trip::<ours::TypeInfoTable>(&label, package_artifact.type_info);
                        round_trip::<ours::PackageDeclaration>(
                            &label,
                            package_artifact.declaration.clone(),
                        );
                        Some(package_artifact.declaration)
                    }
                    Err(error) => {
                        round_trip::<ours::compiler_error::CompileError>(&label, error);
                        None
                    }
                }
            });
            if let Some(declaration) = result {
                compiled += 1;
                declarations.insert(package.name.clone(), declaration);
            }
        }
    }
    assert!(compiled > 20, "only {compiled} packages compiled");
    assert!(
        with_root_module > 20,
        "only {with_root_module} typed ASTs name their root module"
    );
}

#[test]
fn compile_errors_round_trip() {
    let sources = [
        "function main() { const n: number = \"a\"; }",
        "function main() { return undefinedName; }",
        "function main() {",
        &format!(
            "function main() {{ return {}1{}; }}",
            "[".repeat(5000),
            "]".repeat(5000)
        ),
    ];
    for source in sources {
        on_big_stack(|| {
            let error = up::compile::typecheck_checked(source, up::FileId(2))
                .expect_err("the program has an error");
            round_trip::<ours::compiler_error::CompileError>(source, error.clone());
            round_trip::<Vec<ours::Diagnostic>>(source, error.into_diagnostics(up::FileId(2)));
        });
    }
    let failures = [
        up::compiler_error::CompilerFailure::Internal {
            stage: up::compiler_error::CompilerStage::Codegen,
            span: Some(up::Span::at(up::FileId::COMPILER)),
            message: "probe".to_string(),
        },
        up::compiler_error::CompilerFailure::Limit {
            stage: up::compiler_error::CompilerStage::Parse,
            span: None,
            message: "probe".to_string(),
            help: vec!["help".to_string()],
        },
    ];
    for failure in failures {
        round_trip::<ours::compiler_error::CompilerFailure>("failure", failure);
    }
}

#[test]
fn sources_and_line_indexes_round_trip() {
    let mut sources = up::Sources::new();
    sources
        .add("lib", "export const a = 1;\r\nexport const b = 2;\n")
        .unwrap();
    sources.add("internal/math", "\u{FDD0}é\n").unwrap();
    let ours = ours::Sources::from_upstream(sources);
    for id in 0..2 {
        let file = ours.get(ours::FileId(id)).unwrap();
        let printed = format!("{:?}", file.line_index());
        let back = ours::span::LineIndex::new(file.text())
            .unwrap()
            .to_upstream();
        assert_eq!(printed, format!("{back:?}"));
    }
    let back = ours.to_upstream();
    assert_eq!(back.get(up::FileId(1)).unwrap().text(), "\u{FDD0}é\n");
    assert!(back.get(up::FileId(2)).is_none());
}
