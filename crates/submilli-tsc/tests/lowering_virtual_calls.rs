//! The calls of a virtual package's functions (INT-008, D-764): an MCP
//! server's (`@mcp/<server>`) and `@tools`' functions, whose calls the back
//! end dispatches by name. A call is upstream's `VirtualCall`, of `unknown`,
//! in a checked `Cast` to the declared result where that is not `unknown`; a
//! function read as a value is an adapter function of the package, one
//! however often it is read. A generic function, and a result the back end
//! cannot test, are planned refusals. The engine's capability derivation
//! and authority analysis on these trees are compared with its own front
//! end's in the parity crate (`tests/rules/virtual_calls.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::runtime_groups;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind};
use submilli_front_end::{
    ExprId, FileId, FrontEnd, GenericParameters, ModulePath, PackageDeclaration, PackageModule,
    PackageRequest, PackageSurface, Param, ScriptRequest, Sources, Span, Type, TypedAst, ValueKind,
    ValueSymbol, VirtualDispatch, mangle,
};
use submilli_tsc::{FeaturedFrontEnd, Features};

/// The front end with every feature on: the lowering's tests read the
/// forms the gate rejects while a feature is off (D-857).
const FRONT_END: FeaturedFrontEnd = FeaturedFrontEnd(Features::ALL);

fn function(package: &str, name: &str, generics: GenericParameters, ret: Type) -> ValueSymbol {
    ValueSymbol {
        name: name.to_string(),
        mangled_name: mangle::package_symbol(package, name),
        declaration_span: Span::at(FileId::MCP),
        kind: ValueKind::Function {
            overloads: Vec::new(),
            generics,
            params: vec![Param::new("title", Type::String)],
            ret,
            type_predicate: None,
            doc: None,
        },
        type_only: false,
    }
}

/// `@mcp/issues`: `create` of an `unknown` result, `count` of a number,
/// `make` of a function (which the back end tests by its arity alone) and
/// the generic `pick<T>`.
fn issues() -> PackageDeclaration {
    let package = "@mcp/issues";
    let mut mcp = PackageDeclaration::with_package(package);
    mcp.virtual_dispatch = Some(VirtualDispatch::Mcp {
        server: "issues".to_string(),
    });
    let callable = Type::Function {
        generics: GenericParameters::default(),
        params: Vec::new(),
        optional: 0,
        ret: Box::new(Type::Number),
        predicate: None,
        has_rest: false,
    };
    let generic = GenericParameters {
        names: vec!["T".to_string()],
        ..GenericParameters::default()
    };
    for value in [
        function(
            package,
            "create",
            GenericParameters::default(),
            Type::Unknown,
        ),
        function(package, "count", GenericParameters::default(), Type::Number),
        function(package, "make", GenericParameters::default(), callable),
        function(package, "pick", generic, Type::TypeVar("T".to_string())),
    ] {
        mcp.values.insert(value.name.clone(), value);
    }
    mcp
}

/// The check of `source` with `@mcp/issues` to import: its tree and its
/// diagnostics' messages.
fn checked(source: &str) -> (TypedAst, Vec<String>) {
    checked_with(source, &issues())
}

/// The check of `source` with the virtual package `mcp` to import.
fn checked_with(source: &str, mcp: &PackageDeclaration) -> (TypedAst, Vec<String>) {
    let [prelude, host, stdlib] = runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let mcp = [mcp];
    let request = ScriptRequest {
        stdlib: &stdlib,
        mcp: &mcp,
        ..ScriptRequest::new(&prelude, &host)
    };
    match FRONT_END
        .parse_script(source.to_string(), FileId(0))
        .check(&request)
    {
        Ok(checked) => (
            checked.typed_ast,
            checked
                .diagnostics
                .into_iter()
                .map(|diagnostic| diagnostic.message)
                .collect(),
        ),
        Err(error) => {
            assert!(error.fatal.is_none(), "{source}\n{:?}", error.fatal);
            (
                TypedAst::new(),
                error
                    .diagnostics
                    .into_iter()
                    .map(|diagnostic| diagnostic.message)
                    .collect(),
            )
        }
    }
}

/// The tree of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, messages) = checked(source);
    assert!(messages.is_empty(), "{source}\n{messages:#?}");
    typed_ast
}

fn expressions(typed_ast: &TypedAst) -> impl Iterator<Item = &TypedExpr> {
    (0..typed_ast.exprs_len()).map(|index| {
        typed_ast
            .try_expr(ExprId(u32::try_from(index).unwrap()))
            .unwrap()
    })
}

/// The tree's virtual calls: each one's server, tool, count of arguments
/// and type.
fn virtual_calls(typed_ast: &TypedAst) -> Vec<(String, String, usize, Type)> {
    expressions(typed_ast)
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::VirtualCall { target, tool, args } => {
                let server = match target {
                    VirtualDispatch::Mcp { server } => server.clone(),
                    VirtualDispatch::Tools => "@tools".to_string(),
                };
                Some((server, tool.clone(), args.len(), expr.ty.clone()))
            }
            _ => None,
        })
        .collect()
}

/// The checked casts of the tree's virtual calls: each one's target.
fn checked_results(typed_ast: &TypedAst) -> Vec<Type> {
    expressions(typed_ast)
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::Cast {
                value,
                target_ty,
                check,
            } if matches!(
                typed_ast.try_expr(*value).unwrap().kind,
                TypedExprKind::VirtualCall { .. }
            ) =>
            {
                assert_eq!(check.as_deref(), Some(target_ty));
                assert_eq!(&expr.ty, target_ty);
                Some(target_ty.clone())
            }
            _ => None,
        })
        .collect()
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

fn issues_call() -> (String, String, usize, Type) {
    ("issues".to_string(), "create".to_string(), 1, Type::Unknown)
}

#[test]
fn each_import_form_calls_the_server_by_the_tools_name() {
    for import in [
        "import { create } from \"@mcp/issues\";\nconst call = create;",
        "import * as issues from \"@mcp/issues\";\nconst call = issues.create;",
        "import issues from \"@mcp/issues\";\nconst call = issues.create;",
    ] {
        let callee = import.rsplit("= ").next().unwrap().trim_end_matches(';');
        let source = format!(
            "{}\nfunction main(): void {{ {callee}(\"bug\"); }}\n",
            import.lines().next().unwrap()
        );
        let typed_ast = lowered(&source);
        assert_eq!(virtual_calls(&typed_ast), [issues_call()], "{source}");
        // An `unknown` result is the call's own.
        assert_eq!(checked_results(&typed_ast), Vec::<Type>::new(), "{source}");
    }
}

#[test]
fn a_known_result_is_checked_at_its_type() {
    let typed_ast = lowered(
        "import { count } from \"@mcp/issues\";\nfunction main(): number { return count(\"x\") + 1; }\n",
    );
    assert_eq!(
        virtual_calls(&typed_ast),
        [("issues".to_string(), "count".to_string(), 1, Type::Unknown)]
    );
    assert_eq!(checked_results(&typed_ast), [Type::Number]);
}

#[test]
fn a_function_read_as_a_value_is_one_adapter_of_the_package() {
    let typed_ast = lowered(
        "import { create } from \"@mcp/issues\";\nfunction main(): void {\n  [\"a\"].forEach(create);\n  const f = create;\n  f(\"b\");\n}\n",
    );
    let adapters: Vec<_> = typed_ast
        .functions
        .iter()
        .filter(|function| function.name.name == "@mcp/issues.create")
        .collect();
    assert_eq!(adapters.len(), 1);
    // Past a segment of its own, which no exported name is.
    assert_eq!(
        adapters[0].mangled_name.as_str(),
        "main#tool:value:#@mcp/issues%23create"
    );
    assert_eq!(adapters[0].params.len(), 1);
    // Its body is the one virtual call; the reads are references to it.
    assert_eq!(virtual_calls(&typed_ast), [issues_call()]);
    let references = expressions(&typed_ast)
        .filter(|expr| {
            matches!(&expr.kind, TypedExprKind::FunctionRef { mangled, .. }
                if *mangled == adapters[0].mangled_name)
        })
        .count();
    assert_eq!(references, 2);
    // A known result is checked in the adapter too.
    let typed_ast = lowered(
        "import { count } from \"@mcp/issues\";\nfunction main(): void { const f = count; console.log(f(\"x\")); }\n",
    );
    assert_eq!(checked_results(&typed_ast), [Type::Number]);
}

#[test]
fn a_generic_function_and_an_untested_result_are_planned_refusals() {
    for (source, construct) in [
        (
            "import { pick } from \"@mcp/issues\";\nfunction main(): void { const n: number = pick<number>(\"x\"); }\n",
            "the call of a generic function of a virtual package",
        ),
        (
            "import { pick } from \"@mcp/issues\";\nfunction main(): void { const f = pick; }\n",
            "a generic or overloaded function of a virtual package read as a value",
        ),
        (
            "import { make } from \"@mcp/issues\";\nfunction main(): void { const f = make; }\n",
            "a function of a virtual package whose result the back end cannot test, read as a value",
        ),
    ] {
        let (_, messages) = checked(source);
        assert_eq!(messages, [not_lowered(construct)], "{source}");
    }
    // The call of `make`, whose result the back end would check in part
    // (the program writes no cast: the check is of the declaration's).
    let (_, messages) =
        checked("import { make } from \"@mcp/issues\";\nfunction main(): void { make(\"x\"); }\n");
    assert_eq!(
        messages,
        [not_lowered(
            "the call of a function of a virtual package whose result the back end cannot test"
        )]
    );
    // Type arguments to a function of none: the pin's TS2558, under a
    // directive too, which hides nothing (row `suppression-directives`,
    // PRF-002), and which covers the call.
    let (_, messages) = checked(
        "import { count } from \"@mcp/issues\";\nfunction main(): void {\n  // @ts-ignore\n  const n = count<number>(\"x\");\n}\n",
    );
    assert_eq!(
        messages,
        [
            "Expected 0 type arguments, but got 1.",
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors",
        ]
    );
}

#[test]
fn many_functions_read_as_values_and_called_lower_in_bounded_time() {
    // 4,000 tools, each read as a value twice and called once: a read
    // finds its adapter in one lookup, not a scan of the adapters so far
    // (quadratic in the tools read).
    const N: usize = 4_000;
    let package = "@mcp/many";
    let mut many = PackageDeclaration::with_package(package);
    many.virtual_dispatch = Some(VirtualDispatch::Mcp {
        server: "many".to_string(),
    });
    let mut imports = String::new();
    let mut body = String::new();
    for i in 0..N {
        let name = format!("t{i}");
        many.values.insert(
            name.clone(),
            function(package, &name, GenericParameters::default(), Type::Unknown),
        );
        write!(imports, "{name}, ").unwrap();
        write!(
            body,
            "  [\"a\"].forEach({name});\n  const f{i} = {name};\n  {name}(\"b\");\n"
        )
        .unwrap();
    }
    let source =
        format!("import {{ {imports} }} from \"@mcp/many\";\nfunction main(): void {{\n{body}}}\n");
    let started = std::time::Instant::now();
    let (typed_ast, messages) = checked_with(&source, &many);
    let elapsed = started.elapsed();
    // (`f{i}` is declared and never read: TypeScript reports nothing of it.)
    assert!(
        messages.is_empty(),
        "{:#?}",
        &messages[..messages.len().min(3)]
    );
    let adapters = typed_ast
        .functions
        .iter()
        .filter(|function| function.name.name.starts_with("@mcp/many.t"))
        .count();
    assert_eq!(adapters, N);
    assert_eq!(virtual_calls(&typed_ast).len(), 2 * N);
    assert!(elapsed < std::time::Duration::from_secs(60), "{elapsed:?}");
}

/// The declaration of the package `@mcp/built` of the module `source`, as
/// this compiler writes it, made the MCP server `built`'s: a virtual
/// package of the shapes a written declaration has (an alias, overloads).
fn built(source: &str) -> PackageDeclaration {
    let name = "@mcp/built";
    let mut sources = Sources::new();
    let file = sources.add("lib", source).unwrap();
    let root = ModulePath::from("lib");
    let modules = [PackageModule { path: &root, file }];
    let [prelude, host, stdlib] = runtime_groups();
    let prelude: Vec<&PackageDeclaration> = prelude.iter().collect();
    let host: Vec<&PackageDeclaration> = host.iter().collect();
    let stdlib: Vec<&PackageDeclaration> = stdlib.iter().collect();
    let checked = FRONT_END
        .check_package(&PackageRequest {
            name,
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
    let mut declaration = checked.declaration;
    declaration.virtual_dispatch = Some(VirtualDispatch::Mcp {
        server: "built".to_string(),
    });
    declaration
}

#[test]
fn a_result_of_an_alias_of_unknown_is_the_calls_own() {
    // As upstream decides it, by the result's peeled type: no cast. (This
    // compiler's declaration writes such a result as `unknown`; a hand-made
    // one names the alias.)
    let mut built = built(
        "/** Raw. */\nexport type Raw = unknown;\n/** Reads. @param t It. @returns It. */\nexport function raw(t: string): string { return t; }\n",
    );
    let raw = built.types["Raw"].mangled_name.clone();
    let alias = Type::Alias {
        mangled: raw,
        package: submilli_front_end::Package("@mcp/built".to_string()),
        name: "Raw".to_string(),
        args: Vec::new(),
        ty: Box::new(Type::Unknown),
    };
    let Some(ValueKind::Function { ret, .. }) =
        built.values.get_mut("raw").map(|value| &mut value.kind)
    else {
        panic!("raw is a function");
    };
    *ret = alias;
    for source in [
        "import { raw } from \"@mcp/built\";\nfunction main(): void { raw(\"x\"); }\n",
        "import { raw } from \"@mcp/built\";\nfunction main(): void { const f = raw; f(\"x\"); }\n",
    ] {
        let typed_ast = lowered_with(source, &built);
        assert_eq!(
            virtual_calls(&typed_ast),
            [("built".to_string(), "raw".to_string(), 1, Type::Unknown)],
            "{source}"
        );
        assert_eq!(checked_results(&typed_ast), Vec::<Type>::new(), "{source}");
    }
}

#[test]
fn an_overloaded_function_is_called_at_its_overload_and_refused_as_a_value() {
    // `pick(t: string): string` with the overload `pick(t: number): number`.
    let mut built = issues();
    let mut pick = function(
        "@mcp/issues",
        "pick",
        GenericParameters::default(),
        Type::String,
    );
    let ValueKind::Function { overloads, .. } = &mut pick.kind else {
        panic!("pick is a function");
    };
    overloads.push(submilli_front_end::MethodOverload {
        generics: GenericParameters::default(),
        params: vec![Param::new("title", Type::Number)],
        ret: Type::Number,
        predicate: None,
    });
    built.values.insert("pick".to_string(), pick);
    let typed_ast = lowered_with(
        "import { pick } from \"@mcp/issues\";\nfunction main(): number { return pick(2) + pick(\"a\").length; }\n",
        &built,
    );
    assert_eq!(virtual_calls(&typed_ast).len(), 2);
    let mut results = checked_results(&typed_ast);
    results.sort();
    let mut expected = vec![Type::Number, Type::String];
    expected.sort();
    assert_eq!(results, expected);
    let (_, messages) = checked_with(
        "import { pick } from \"@mcp/issues\";\nfunction main(): void { const f = pick; }\n",
        &built,
    );
    assert_eq!(
        messages,
        [not_lowered(
            "a generic or overloaded function of a virtual package read as a value"
        )]
    );
}

#[test]
fn an_adapter_keeps_a_parameters_optional_and_rest_forms() {
    // `t?` and `...more`: the adapter takes them as the declaration does,
    // and passes them on as the call's arguments, the rest as the array it
    // holds (upstream's adapter). (Upstream's back end passes one argument
    // at most, the catalog's arguments object; the tree is the front end's.)
    let built = built(
        "/** Tags. @param t It. @param more More. */\nexport function tag(t?: string, ...more: number[]): void {}\n",
    );
    let typed_ast = lowered_with(
        "import { tag } from \"@mcp/built\";\nfunction main(): void { const f = tag; f(); f(\"a\", 1, 2); tag(\"b\", 3); }\n",
        &built,
    );
    let adapter = typed_ast
        .functions
        .iter()
        .find(|function| function.name.name == "@mcp/built.tag")
        .expect("the adapter");
    let forms: Vec<(bool, bool)> = adapter
        .params
        .iter()
        .map(|param| (param.optional, param.rest))
        .collect();
    assert_eq!(forms, [(true, false), (false, true)]);
    assert_eq!(
        virtual_calls(&typed_ast),
        [
            ("built".to_string(), "tag".to_string(), 2, Type::Unknown),
            ("built".to_string(), "tag".to_string(), 2, Type::Unknown),
        ]
    );
}

/// The tree of `source` against the virtual package `mcp`, which must lower.
fn lowered_with(source: &str, mcp: &PackageDeclaration) -> TypedAst {
    let (typed_ast, messages) = checked_with(source, mcp);
    assert!(messages.is_empty(), "{source}\n{messages:#?}");
    typed_ast
}

/// `@mcp/issues` with `find(args = {})` of an object of optional fields,
/// as the catalog writes a tool whose schema requires nothing, and
/// `note(t?: string)`, an optional slot of no `undefined`.
fn with_defaults() -> PackageDeclaration {
    let mut mcp = issues();
    let fields = std::collections::BTreeMap::from([(
        "state".to_string(),
        submilli_front_end::ObjectField {
            optional: true,
            ..submilli_front_end::ObjectField::required(Type::String)
        },
    )]);
    let args = Type::Object {
        fields,
        index: None,
        more_indexes: Vec::new(),
    };
    let mut find = function(
        "@mcp/issues",
        "find",
        GenericParameters::default(),
        Type::Unknown,
    );
    let mut note = find.clone();
    if let ValueKind::Function { params, .. } = &mut find.kind {
        *params = vec![Param::with_default(
            "args",
            args,
            submilli_front_end::DefaultValue::EmptyObject,
        )];
    }
    note.name = "note".to_string();
    note.mangled_name = mangle::package_symbol("@mcp/issues", "note");
    if let ValueKind::Function { params, .. } = &mut note.kind {
        let mut t = Param::new("t", Type::String);
        t.optional = true;
        *params = vec![t];
    }
    mcp.values.insert("find".to_string(), find);
    mcp.values.insert("note".to_string(), note);
    mcp
}

#[test]
fn a_defaulted_parameter_is_filled_at_a_call_and_refused_in_an_adapter() {
    let mcp = with_defaults();
    // A call that leaves `args` out passes `{}`, as the declaration says.
    let typed_ast = lowered_with(
        "import { find } from \"@mcp/issues\";\nfunction main(): void { find(); find({ state: \"open\" }); }\n",
        &mcp,
    );
    let calls = virtual_calls(&typed_ast);
    assert_eq!(calls.len(), 2);
    assert!(
        calls
            .iter()
            .all(|(_, tool, args, _)| tool == "find" && *args == 1)
    );
    let empty_objects = expressions(&typed_ast)
        .filter(|expr| {
            matches!(&expr.kind, TypedExprKind::ObjectLiteral { members, .. } if members.is_empty())
        })
        .count();
    assert_eq!(empty_objects, 1);
    // An adapter would pass a left-out argument as `undefined`.
    for (source, name) in [
        (
            "import { find } from \"@mcp/issues\";\nfunction main(): void { const f = find; }\n",
            "find",
        ),
        (
            "import { note } from \"@mcp/issues\";\nfunction main(): void { const f = note; }\n",
            "note",
        ),
    ] {
        let (_, messages) = checked_with(source, &mcp);
        assert_eq!(
            messages,
            [not_lowered(
                "a function of a virtual package with a defaulted parameter read as a value"
            )],
            "{name}"
        );
    }
    // A call of `note` passes what it is given, or `undefined`.
    let typed_ast = lowered_with(
        "import { note } from \"@mcp/issues\";\nfunction main(): void { note(); note(\"a\"); }\n",
        &mcp,
    );
    assert_eq!(virtual_calls(&typed_ast).len(), 2);
}

#[test]
fn a_tuple_spread_into_a_virtual_call_is_read_by_position() {
    // `create(...t)` of `t: [string]`, and `rest(...xs)` of `xs: [string,
    // number]` filling a fixed parameter and the rest: the arguments are
    // reads of the tuple, each the call's own (review round 1).
    let mut mcp = issues();
    let mut rest = function(
        "@mcp/issues",
        "rest",
        GenericParameters::default(),
        Type::Unknown,
    );
    if let ValueKind::Function { params, .. } = &mut rest.kind {
        let mut more = Param::new("more", Type::Array(Box::new(Type::Number)));
        more.rest = true;
        params.push(more);
    }
    mcp.values.insert("rest".to_string(), rest);
    for (source, args) in [
        (
            "import { create } from \"@mcp/issues\";\nfunction main(): void { const t: [string] = [\"x\"]; create(...t); }\n",
            1,
        ),
        (
            "import * as c from \"@mcp/issues\";\nfunction main(): void { const t: [string] = [\"x\"]; c.create(...t); }\n",
            1,
        ),
        (
            "import { rest } from \"@mcp/issues\";\nfunction main(): void { const xs: [string, number] = [\"x\", 1]; rest(...xs); }\n",
            2,
        ),
    ] {
        let typed_ast = lowered_with(source, &mcp);
        let calls = virtual_calls(&typed_ast);
        assert_eq!(calls.len(), 1, "{source}");
        assert_eq!(calls[0].2, args, "{source}");
    }
}

#[test]
fn a_value_read_the_walk_takes_back_keeps_no_adapter() {
    // A read under an error the walk replaces by a placeholder (TS2322)
    // takes its adapter back; a later read keeps its own.
    let (typed_ast, messages) = checked(
        "import { create } from \"@mcp/issues\";\nfunction main(): void { const a: number = create; }\n",
    );
    assert_eq!(messages.len(), 1, "{messages:#?}");
    assert!(
        !typed_ast
            .functions
            .iter()
            .any(|function| function.name.name == "@mcp/issues.create")
    );
    assert!(virtual_calls(&typed_ast).is_empty());
    let (typed_ast, messages) = checked(
        "import { create } from \"@mcp/issues\";\nfunction main(): void { const a: number = create; const f = create; f(\"x\"); }\n",
    );
    assert_eq!(messages.len(), 1, "{messages:#?}");
    let adapters: Vec<_> = typed_ast
        .functions
        .iter()
        .filter(|function| function.name.name == "@mcp/issues.create")
        .collect();
    assert_eq!(adapters.len(), 1);
    assert_eq!(virtual_calls(&typed_ast), [issues_call()]);
    let referenced = expressions(&typed_ast).any(|expr| {
        matches!(&expr.kind, TypedExprKind::FunctionRef { mangled, .. }
            if *mangled == adapters[0].mangled_name)
    });
    assert!(referenced);
}

#[test]
fn an_omitted_argument_of_undefined_keeps_its_adapter() {
    // A parameter whose left-out argument is `undefined` as declared: of
    // the default `undefined`, or optional of `unknown`.
    let mut mcp = issues();
    for (name, param) in [
        ("plain", {
            let mut t = Param::with_default(
                "t",
                Type::Union(vec![Type::String, Type::Undefined]),
                submilli_front_end::DefaultValue::Undefined,
            );
            t.optional = false;
            t
        }),
        ("loose", {
            let mut t = Param::new("t", Type::Unknown);
            t.optional = true;
            t
        }),
    ] {
        let mut value = function(
            "@mcp/issues",
            name,
            GenericParameters::default(),
            Type::Unknown,
        );
        if let ValueKind::Function { params, .. } = &mut value.kind {
            *params = vec![param];
        }
        mcp.values.insert(name.to_string(), value);
    }
    let typed_ast = lowered_with(
        "import { plain, loose } from \"@mcp/issues\";\nfunction main(): void { const f = plain; const g = loose; f(); g(); }\n",
        &mcp,
    );
    let adapters = typed_ast
        .functions
        .iter()
        .filter(|function| function.name.name.starts_with("@mcp/issues."))
        .count();
    assert_eq!(adapters, 2);
}

#[test]
fn a_declaration_of_parameters_no_adapter_takes_is_refused_as_a_value() {
    // A caller's declaration (INT-133's class) may mark a rest parameter
    // optional, put it before another or give it no array type: an
    // adapter that wrote them would fail the validator, so reading such
    // a function as a value is refused, and a direct call still lowers.
    let rest = |optional: bool, ty: Type| {
        let mut more = Param::new("more", ty);
        more.rest = true;
        more.optional = optional;
        more
    };
    let numbers = || Type::Array(Box::new(Type::Number));
    let mut mcp = issues();
    for (name, params) in [
        ("optional_rest", vec![rest(true, numbers())]),
        (
            "rest_first",
            vec![rest(false, numbers()), Param::new("t", Type::String)],
        ),
        ("rest_of_number", vec![rest(false, Type::Number)]),
        ("plain_rest", vec![rest(false, numbers())]),
    ] {
        let mut value = function(
            "@mcp/issues",
            name,
            GenericParameters::default(),
            Type::Unknown,
        );
        if let ValueKind::Function { params: slot, .. } = &mut value.kind {
            *slot = params;
        }
        mcp.values.insert(name.to_string(), value);
    }
    for name in ["optional_rest", "rest_first", "rest_of_number"] {
        let source = format!(
            "import {{ {name} }} from \"@mcp/issues\";\nfunction main(): void {{ const f = {name}; }}\n"
        );
        let (_, messages) = checked_with(&source, &mcp);
        assert_eq!(
            messages,
            [not_lowered(
                "a function of a virtual package whose parameters an adapter cannot take, read as a value"
            )],
            "{name}"
        );
    }
    let typed_ast = lowered_with(
        "import { optional_rest, plain_rest } from \"@mcp/issues\";\nfunction main(): void { optional_rest(); optional_rest(1, 2); const f = plain_rest; f(1); }\n",
        &mcp,
    );
    let adapters: Vec<&str> = typed_ast
        .functions
        .iter()
        .map(|function| function.name.name.as_str())
        .filter(|name| name.starts_with("@mcp/issues."))
        .collect();
    assert_eq!(adapters, ["@mcp/issues.plain_rest"]);
}
