//! The mirrored code behaves as upstream's: constants, the mangling
//! functions, spans, line indexes, module paths and source registries, the
//! type limit checks, the failure types' messages and conversions, and the
//! facade's import classification and declaration checks.

mod common;

use std::collections::BTreeMap;

use common::{PIN, on_big_stack};
use submilli_tsc_contract_parity::{Mirror, ours, up};

#[test]
fn the_parity_crate_builds_upstream_at_the_contract_pin() {
    let manifest =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap();
    assert!(
        manifest.contains(&format!("rev = \"{PIN}\"")),
        "Cargo.toml's rev is not {PIN}"
    );
    let lock = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.lock")).unwrap();
    assert!(
        lock.contains(&format!("#{PIN}\"")),
        "Cargo.lock does not pin {PIN}"
    );
}

#[test]
fn constants_are_upstreams() {
    use ours::compiler_limits as o;
    use up::compiler_limits as u;
    assert_eq!(o::COMPILER_STACK_BYTES, u::COMPILER_STACK_BYTES);
    assert_eq!(o::MAX_LIFTED_TYPE_ARGUMENTS, u::MAX_LIFTED_TYPE_ARGUMENTS);
    assert_eq!(o::MAX_CLOSURE_ARITY, u::MAX_CLOSURE_ARITY);
    assert_eq!(o::MAX_TYPE_RESOLUTION_DEPTH, u::MAX_TYPE_RESOLUTION_DEPTH);
    assert_eq!(o::MAX_TYPE_NODES, u::MAX_TYPE_NODES);
    assert_eq!(o::MAX_TYPE_DEPTH, u::MAX_TYPE_DEPTH);
    assert_eq!(o::MAX_TYPE_WORK, u::MAX_TYPE_WORK);
    assert_eq!(o::MAX_INLINE_VALIDATOR_STEPS, u::MAX_INLINE_VALIDATOR_STEPS);
    assert_eq!(o::MAX_FUNCTION_LOCALS, u::MAX_FUNCTION_LOCALS);
    assert_eq!(o::MAX_FUNCTION_BODY_BYTES, u::MAX_FUNCTION_BODY_BYTES);
    assert_eq!(o::MAX_SPREAD_FALLBACK_CHAIN, u::MAX_SPREAD_FALLBACK_CHAIN);
    assert_eq!(o::MAX_CLASS_CHAIN_LEN, u::MAX_CLASS_CHAIN_LEN);
    assert_eq!(o::MAX_NAMESPACE_DEPTH, u::MAX_NAMESPACE_DEPTH);
    assert_eq!(o::MAX_NAMESPACE_NODES, u::MAX_NAMESPACE_NODES);
    assert_eq!(o::MAX_NAMESPACE_PATH_BYTES, u::MAX_NAMESPACE_PATH_BYTES);
    for arity in [0, 255, 256, usize::MAX] {
        assert_eq!(
            o::checked_closure_arity(arity).map_err(|error| error.to_string()),
            u::checked_closure_arity(arity).map_err(|error| error.to_string())
        );
    }
    assert_eq!(ours::mangle::PRELUDE_PACKAGE, up::mangle::PRELUDE_PACKAGE);
    assert_eq!(ours::mangle::USER_PACKAGE, up::mangle::USER_PACKAGE);
    assert_eq!(ours::mangle::SEP, up::mangle::SEP);
    assert_eq!(
        ours::source::SourceError::MAX_SOURCE_BYTES,
        up::source::SourceError::MAX_SOURCE_BYTES
    );
}

#[test]
fn reserved_file_ids_are_upstreams() {
    assert_eq!(ours::FileId::FIRST_RESERVED, up::FileId::FIRST_RESERVED);
    for id in (ours::FileId::FIRST_RESERVED..=u32::MAX).chain([0, 1]) {
        assert_eq!(
            ours::FileId(id).reserved_path(),
            up::FileId(id).reserved_path(),
            "file id {id}"
        );
    }
    assert_eq!(ours::FileId::COMPILER.to_upstream(), up::FileId::COMPILER);
    assert_eq!(ours::FileId::PRELUDE.to_upstream(), up::FileId::PRELUDE);
}

#[test]
fn mangled_names_are_upstreams() {
    use ours::mangle as o;
    use up::mangle as u;
    let same = |ours: o::MangledName, up: u::MangledName| assert_eq!(ours.as_str(), up.as_str());
    same(
        o::package_symbol("@acme/a", "f"),
        u::package_symbol("@acme/a", "f"),
    );
    same(
        o::finalizer_argument("@acme/a"),
        u::finalizer_argument("@acme/a"),
    );
    same(
        o::package_module_symbol("@acme/a", "internal/math", "f"),
        u::package_module_symbol("@acme/a", "internal/math", "f"),
    );
    same(o::prelude("Map"), u::prelude("Map"));
    same(
        o::extend(&o::prelude("Map"), "get"),
        u::extend(&u::prelude("Map"), "get"),
    );
    same(
        o::static_member(&o::prelude("Math"), "max"),
        u::static_member(&u::prelude("Math"), "max"),
    );
    same(
        o::closure_cache(&o::prelude("f")),
        u::closure_cache(&u::prelude("f")),
    );
    same(
        o::host("submilli:fs", "read"),
        u::host("submilli:fs", "read"),
    );
    assert_eq!(o::property_setter("size"), u::property_setter("size"));
    for name in [
        o::prelude("Map"),
        o::package_module_symbol("submilli:fs", "a", "b"),
        o::package_symbol("@acme/a", "f"),
    ] {
        assert_eq!(
            o::is_builtin(&name),
            u::is_builtin(&name.clone().to_upstream())
        );
        assert_eq!(name.to_string(), name.clone().to_upstream().to_string());
    }
}

#[test]
fn spans_line_indexes_and_module_paths_behave_as_upstreams() {
    let text = "first line\r\nsecond é line\rthird\n\u{2028}last";
    let file = ours::FileId(4);
    let spans = [
        (0, 0),
        (0, 5),
        (3, 20),
        (12, 14),
        (14, 15),
        (0, 100),
        (5, 3),
        (30, 38),
    ];
    for (start, end) in spans {
        let o = ours::Span::new(file, start, end).map_err(|error| error.to_string());
        let u = up::Span::new(up::FileId(4), start, end).map_err(|error| error.to_string());
        assert_eq!(
            o.clone().map(Mirror::to_upstream),
            u.clone(),
            "{start}..{end}"
        );
        let raw = ours::Span { file, start, end };
        let upr = raw.to_upstream();
        assert_eq!(
            raw.first_line_of(text).to_upstream(),
            upr.first_line_of(text)
        );
        assert_eq!(
            raw.text(text, file).map_err(|error| error.to_string()),
            upr.text(text, up::FileId(4))
                .map_err(|error| error.to_string())
        );
        assert_eq!(raw.is_placeholder(), upr.is_placeholder());
        assert_eq!(raw.contains(4), upr.contains(4));
        for (other_start, other_end) in spans {
            let other = ours::Span {
                file,
                start: other_start,
                end: other_end,
            };
            assert_eq!(raw.encloses(other), upr.encloses(other.to_upstream()));
            assert_eq!(
                raw.merge(other)
                    .map(Mirror::to_upstream)
                    .map_err(|error| error.to_string()),
                upr.merge(other.to_upstream())
                    .map_err(|error| error.to_string())
            );
        }
    }
    let o = ours::LineIndex::new(text).unwrap();
    let u = up::LineIndex::new(text).unwrap();
    assert_eq!(o.line_count(), u.line_count());
    for offset in 0..=u32::try_from(text.len()).unwrap() + 2 {
        assert_eq!(
            o.line_col(offset).map_err(|error| error.to_string()),
            u.line_col(offset).map_err(|error| error.to_string())
        );
    }
    for line in 0..7 {
        assert_eq!(
            o.line_text(line).map_err(|error| error.to_string()),
            u.line_text(line).map_err(|error| error.to_string())
        );
        for col in 0..20 {
            assert_eq!(
                o.byte_offset(line, col).map_err(|error| error.to_string()),
                u.byte_offset(line, col).map_err(|error| error.to_string())
            );
        }
    }
    for (importer, specifier) in [
        ("lib", "./util"),
        ("a/b/c", "../d.ts"),
        ("a", "../../x"),
        ("a/b", "./c.subm"),
        ("x", ".//y/./z"),
    ] {
        assert_eq!(
            ours::ModulePath::from(importer)
                .resolve_relative(specifier)
                .map(|path| path.to_string())
                .map_err(|error| format!("{error:?}")),
            up::ModulePath::from(importer)
                .resolve_relative(specifier)
                .map(|path| path.to_string())
                .map_err(|error| format!("{error:?}"))
        );
    }
    for specifier in ["./a", "../a", ".", "..", "submilli:fs", "@acme/a", ".a"] {
        assert_eq!(
            ours::source::is_relative_specifier(specifier),
            up::source::is_relative_specifier(specifier)
        );
    }
    let mut o = ours::Sources::new();
    let mut u = up::Sources::new();
    assert_eq!(
        o.add("lib", "a").unwrap().to_upstream(),
        u.add("lib", "a").unwrap()
    );
    assert_eq!(
        o.add_package_module("@acme/a", "lib", "b")
            .unwrap()
            .to_upstream(),
        u.add_package_module("@acme/a", "lib", "b").unwrap()
    );
    assert_eq!(
        o.find_path("@acme/a/lib")
            .map(|(id, file)| (id.to_upstream(), file.text().to_string())),
        u.find_path("@acme/a/lib")
            .map(|(id, file)| (id, file.text().to_string()))
    );
    let (single, id) = ours::Sources::single("main.ts", "x").unwrap();
    let (single_up, id_up) = up::Sources::single("main.ts", "x").unwrap();
    assert_eq!(id.to_upstream(), id_up);
    assert_eq!(
        single
            .get(id)
            .unwrap()
            .span_text(ours::Span {
                file: id,
                start: 0,
                end: 1
            })
            .unwrap(),
        single_up
            .get(id_up)
            .unwrap()
            .span_text(up::Span {
                file: id_up,
                start: 0,
                end: 1
            })
            .unwrap()
    );
}

/// Types at the edges of the limits, and malformed ones.
fn sample_types() -> Vec<ours::Type> {
    let nested = |depth: usize, wrap: fn(ours::Type) -> ours::Type| {
        (0..depth).fold(ours::Type::Number, |ty, _| wrap(ty))
    };
    let array = |ty| ours::Type::Array(Box::new(ty));
    let union_of = |width: usize| ours::Type::Union(vec![ours::Type::Number; width]);
    let mut wide = ours::Type::Number;
    for _ in 0..17 {
        wide = ours::Type::Tuple(ours::TupleType {
            elements: vec![wide.clone(), wide],
            optional: 0,
        });
    }
    vec![
        ours::Type::Number,
        nested(511, array),
        nested(512, array),
        nested(513, array),
        nested(2000, array),
        union_of(65_535),
        union_of(65_536),
        wide,
        ours::Type::TemplateLiteral {
            parts: vec!["a".into()],
            substitutions: vec![ours::Type::String],
        },
        ours::Type::TemplateLiteral {
            parts: vec!["a".into(), "b".into()],
            substitutions: vec![ours::Type::String],
        },
    ]
}

#[test]
fn the_type_limit_checks_are_upstreams() {
    on_big_stack(|| {
        for ty in sample_types() {
            let up_ty = ty.clone().to_upstream();
            assert_eq!(
                ours::type_size::check(&ty).map_err(|error| error.to_string()),
                up::type_size::check(&up_ty).map_err(|error| error.to_string())
            );
            for (nodes, depth) in [(10, 10), (65_536, 512), (u64::MAX, u32::MAX)] {
                let o = ours::type_size::measure(&ty, nodes, depth)
                    .map(|extent| (extent.nodes, extent.depth));
                let u = up::type_size::measure(&up_ty, nodes, depth)
                    .map(|extent| (extent.nodes, extent.depth));
                assert_eq!(
                    o.map_err(|error| error.to_string()),
                    u.map_err(|error| error.to_string())
                );
            }
        }
        let (prelude, host, internal) = up::runtime::prelude::cached_runtime_package_declarations();
        let stdlib = up::runtime::stdlib_package_declarations();
        let mut declarations: Vec<up::PackageDeclaration> = prelude
            .iter()
            .chain(host)
            .chain(internal)
            .chain(&stdlib)
            .cloned()
            .collect();
        for (index, ty) in sample_types().into_iter().enumerate() {
            let mut declaration =
                up::PackageDeclaration::with_package(format!("@acme/limits{index}"));
            declaration
                .runtime_globals
                .insert(up::mangle::prelude("x"), ty.to_upstream());
            declarations.push(declaration);
        }
        declarations.push(deep_namespaces(200));
        declarations.push(deep_namespaces(100));
        for declaration in declarations {
            let ours = ours::PackageDeclaration::from_upstream(declaration.clone());
            assert_eq!(
                ours.check_type_limits().map_err(|error| error.to_string()),
                declaration
                    .check_type_limits()
                    .map_err(|error| error.to_string()),
                "{}",
                declaration.package_name
            );
        }
    });
}

/// A declaration with namespaces nested `depth` deep.
fn deep_namespaces(depth: usize) -> up::PackageDeclaration {
    let mut namespace: Option<up::NamespaceSymbol> = None;
    for level in 0..depth {
        let mut namespaces = BTreeMap::new();
        if let Some(inner) = namespace.take() {
            namespaces.insert(inner.name.clone(), inner);
        }
        namespace = Some(up::NamespaceSymbol {
            name: format!("N{level}"),
            mangled_prefix: up::mangle::package_symbol("@acme/ns", &format!("N{level}")),
            declaration_span: up::Span::at(up::FileId(0)),
            values: BTreeMap::new(),
            types: BTreeMap::new(),
            namespaces,
            doc: None,
        });
    }
    let mut declaration = up::PackageDeclaration::with_package(format!("@acme/ns{depth}"));
    if let Some(namespace) = namespace {
        declaration
            .namespaces
            .insert(namespace.name.clone(), namespace);
    }
    declaration
}

#[test]
fn failures_print_and_convert_as_upstreams() {
    use ours::compiler_error as o;
    use up::compiler_error as u;
    let stages = [
        o::CompilerStage::Parse,
        o::CompilerStage::Infer,
        o::CompilerStage::Codegen,
    ];
    let mut errors = Vec::new();
    for stage in stages {
        for span in [
            None,
            Some(ours::Span {
                file: ours::FileId(1),
                start: 2,
                end: 9,
            }),
        ] {
            errors.push(o::CompileError {
                diagnostics: vec![ours::Diagnostic {
                    severity: ours::Severity::Warning,
                    span: ours::Span::at(ours::FileId(1)),
                    message: "earlier".into(),
                    help: vec!["h".into()],
                    notes: vec![(ours::Span::at(ours::FileId(1)), "n".into())],
                }],
                fatal: Some(o::CompilerFailure::Limit {
                    stage,
                    span,
                    message: "too big".into(),
                    help: vec!["smaller".into()],
                }),
            });
            errors.push(o::CompileError::from(o::CompilerFailure::Internal {
                stage,
                span,
                message: "broken".into(),
            }));
        }
    }
    errors.push(o::CompileError::from(Vec::new()));
    for error in errors {
        let upstream: u::CompileError = error.clone().to_upstream();
        assert_eq!(error.to_string(), upstream.to_string());
        if let (Some(fatal), Some(fatal_up)) = (&error.fatal, &upstream.fatal) {
            assert_eq!(fatal.to_string(), fatal_up.to_string());
        }
        let prior = vec![ours::Diagnostic {
            severity: ours::Severity::Error,
            span: ours::Span::at(ours::FileId(0)),
            message: "prior".into(),
            help: Vec::new(),
            notes: Vec::new(),
        }];
        let prior_up: Vec<up::Diagnostic> = prior.clone().to_upstream();
        assert_eq!(
            error.clone().with_prior_diagnostics(&prior).to_upstream(),
            upstream.clone().with_prior_diagnostics(&prior_up)
        );
        assert_eq!(
            error.into_diagnostics(ours::FileId(3)).to_upstream(),
            upstream.into_diagnostics(up::FileId(3))
        );
    }
    for too_large in [
        up::type_size::TypeTooLarge::InvalidTemplate,
        up::type_size::TypeTooLarge::Allocation,
        up::type_size::TypeTooLarge::Nodes,
        up::type_size::TypeTooLarge::Depth,
        up::type_size::TypeTooLarge::NamespaceMetadata,
        up::type_size::TypeTooLarge::Work,
    ] {
        let ours = ours::type_size::TypeTooLarge::from_upstream(too_large);
        assert_eq!(ours.to_string(), too_large.to_string());
        let span = Some(up::Span::at(up::FileId(2)));
        assert_eq!(
            ours.into_failure(o::CompilerStage::Infer, span.map(Mirror::from_upstream))
                .to_upstream(),
            too_large.into_failure(u::CompilerStage::Infer, span)
        );
    }
    let source_errors = || {
        vec![
            up::source::SourceError::InvalidSpan {
                span: up::Span::at(up::FileId(1)),
                reason: "r",
            },
            up::source::SourceError::InvalidOffset { offset: 3 },
            up::source::SourceError::InvalidPosition { line: 1, col: 2 },
            up::source::SourceError::UnknownFile {
                file: up::FileId(9),
            },
            up::source::SourceError::SourceLimit { len: 5 },
            up::source::SourceError::FileLimit { len: 6 },
            up::source::SourceError::Allocation(
                Vec::<u8>::new().try_reserve(usize::MAX).unwrap_err(),
            ),
        ]
    };
    for (error, again) in source_errors().into_iter().zip(source_errors()) {
        let ours = ours::source::SourceError::from_upstream(error);
        assert_eq!(ours.to_string(), again.to_string());
        assert_eq!(
            ours.into_compiler_failure(o::CompilerStage::Parse)
                .to_upstream(),
            again.into_compiler_failure(u::CompilerStage::Parse)
        );
    }
}

#[test]
fn arenas_behave_as_upstreams() {
    let mut ours = ours::TypedAst::with_package("@acme/a");
    let mut up = up::TypedAst::with_package("@acme/a");
    let expr = ours::TypedExpr {
        kind: ours::TypedExprKind::Number(1.0),
        span: ours::Span::at(ours::FileId(0)),
        ty: ours::Type::Number,
    };
    assert_eq!(
        ours.try_push_expr(expr.clone()).unwrap().to_upstream(),
        up.try_push_expr(expr.clone().to_upstream()).unwrap()
    );
    assert_eq!(ours.exprs_len(), up.exprs_len());
    assert_eq!(
        ours.try_expr(ours::ExprId(1))
            .map(|_| ())
            .map_err(|error| error.to_string()),
        up.try_expr(up::ExprId(1))
            .map(|_| ())
            .map_err(|error| error.to_string())
    );
    let arena_error = ours.try_stmt(ours::StmtId(0)).unwrap_err();
    let arena_error_up = up.try_stmt(up::StmtId(0)).unwrap_err();
    assert_eq!(arena_error.to_string(), arena_error_up.to_string());
    assert_eq!(
        arena_error
            .into_compiler_failure(ours::compiler_error::CompilerStage::Infer)
            .to_upstream(),
        arena_error_up.into_compiler_failure(up::compiler_error::CompilerStage::Infer)
    );
    assert_eq!(
        format!("{:?}", ours::TypedAst::new()),
        format!("{:?}", up::TypedAst::new())
    );
    assert_eq!(
        format!("{:?}", ours::PackageDeclaration::new()),
        format!("{:?}", up::PackageDeclaration::new())
    );
}

#[test]
fn non_finite_numbers_serialize_as_upstreams() {
    for value in [1.5, f64::INFINITY, f64::NEG_INFINITY, f64::NAN, -0.0] {
        let ours = ours::Type::NumberLiteral(ours::types::LiteralF64(value));
        let json = serde_json::to_string(&ours).unwrap();
        assert_eq!(
            json,
            serde_json::to_string(&ours.clone().to_upstream()).unwrap()
        );
        let read: ours::Type = serde_json::from_str(&json).unwrap();
        assert_eq!(read, ours);
    }
    assert_eq!(
        serde_json::from_str::<ours::Type>("{\"NumberLiteral\":null}")
            .unwrap_err()
            .to_string(),
        serde_json::from_str::<up::Type>("{\"NumberLiteral\":null}")
            .unwrap_err()
            .to_string()
    );
}

#[test]
fn the_facade_classifies_imports_as_upstream() {
    let stdlib: Vec<String> = up::runtime::stdlib_package_declarations()
        .into_iter()
        .map(|declaration| declaration.package_name)
        .collect();
    let mut names: Vec<String> = stdlib
        .iter()
        .cloned()
        .chain(
            up::stdlib::OptionalPackage::ALL
                .iter()
                .map(|package| package.module_name().to_string()),
        )
        .collect();
    names.extend(
        [
            up::runtime::TOOLS_PACKAGE,
            "@mcp/github",
            "@acme/geometry",
            "./local",
            "../up",
            "submilli:prelude",
            "submilli:number",
            // Literal text: a lone surrogate, halves that join, a genuine
            // U+10FFFE, and the port form's own marker.
            "\\uD800x",
            "\\uD83D\\uDE00",
            "a\u{10FFFE}",
            "b\u{FDD0}",
        ]
        .map(str::to_string),
    );
    let source: String = names
        .iter()
        .enumerate()
        .map(|(index, name)| format!("import {{ a{index} }} from \"{name}\";\n"))
        .collect();
    let expected = on_big_stack(|| {
        up::parse_script(&source, up::FileId(0))
            .external_imports()
            .unwrap()
    });
    let parsed = submilli_tsc::parse_script(&source, ours::FileId(0));
    let ours = parsed.external_imports().unwrap();
    assert_eq!(ours.stdlib, expected.stdlib);
    assert_eq!(ours.registry_packages, expected.registry_packages);
    assert_eq!(ours.mcp_servers, expected.mcp_servers);
    assert_eq!(ours.tools, expected.tools);
    let given = vec![up::PackageDeclaration::with_package("submilli:http")];
    let expected = on_big_stack(|| {
        up::parse_script(&source, up::FileId(0))
            .external_imports_with_stdlib(&given)
            .unwrap()
    });
    let ours = parsed
        .external_imports_with_stdlib(&[ours::PackageDeclaration::with_package("submilli:http")])
        .unwrap();
    assert_eq!(ours.stdlib, expected.stdlib);
    assert_eq!(ours.registry_packages, expected.registry_packages);
}

#[test]
fn the_facade_checks_declarations_as_upstream() {
    let mut deep = up::PackageDeclaration::with_package("@acme/deep");
    let ty = (0..600).fold(up::Type::Number, |ty, _| up::Type::Array(Box::new(ty)));
    deep.runtime_globals.insert(up::mangle::prelude("x"), ty);
    let source = "export const a = 1;\n";
    let expected = on_big_stack(|| {
        up::compile::compile_package_checked(
            "@acme/app",
            up::ModulePath::from("lib"),
            &[up::compile::PackageSourceModule {
                path: up::ModulePath::from("lib"),
                source,
            }],
            &[&deep],
        )
        .unwrap_err()
    });
    let mut sources = ours::Sources::new();
    let file = sources.add("lib", source).unwrap();
    let (tree, _) = submilli_tsc::SyntaxTree::parse(source, file).unwrap();
    let external = BTreeMap::from([(
        "@acme/deep".to_string(),
        ours::PackageDeclaration::from_upstream(deep),
    )]);
    let ours = submilli_tsc::typechecker::infer::infer_package_checked(
        "@acme/app",
        ours::ModulePath::from("lib"),
        vec![(ours::ModulePath::from("lib"), file, &tree)],
        &sources,
        external,
        BTreeMap::new(),
    )
    .err()
    .unwrap();
    assert_eq!(ours.to_upstream(), expected);
}
