//! A caller's declarations through upstream's back end (INT-014, D-190):
//! what TypeScript's structural types let a script do with the interfaces
//! of a caller's package. Our front end gives each script its tree, and
//! upstream's back end at the pin compiles it. A script over a package
//! that declares interfaces only is run, as its module imports nothing of
//! the package: it states JavaScript's result, and where the pinned back
//! end fails it the case is in the ledger of upstream defects
//! (`callers/<name>`, `common::ledger`). A script over a package with
//! values or functions is loaded and not run: those have no
//! implementation here.

mod common;

use common::back_end::{Run, Runtime, load_ours_with, run_ours_with, runtime_declarations};
use common::ledger::Ledger;
use common::on_big_stack;
use common::stated::Stated;
use submilli_tsc_contract_parity::ours;

const KIT: &str = "@acme/kit";

fn mangled(name: &str) -> ours::MangledName {
    ours::mangle::package_symbol(KIT, name)
}

fn reference(name: &str) -> ours::Type {
    ours::Type::InterfaceRef {
        mangled: mangled(name),
        package: ours::Package(KIT.to_string()),
        name: name.to_string(),
        args: Vec::new(),
    }
}

/// An interface of `@acme/kit`, dispatched through a vtable, with the
/// properties `properties`.
fn interface(name: &str, properties: &[(&str, ours::Type)]) -> ours::TypeSymbol {
    ours::TypeSymbol {
        name: name.to_string(),
        mangled_name: mangled(name),
        declaration_span: ours::Span::at(ours::FileId(0)),
        kind: ours::TypeKind::Interface {
            generics: ours::GenericParameters::default(),
            methods: std::collections::BTreeMap::new(),
            properties: properties
                .iter()
                .map(|(name, ty)| {
                    (
                        (*name).to_string(),
                        ours::PropertySig {
                            ty: ty.clone(),
                            readonly: true,
                            optional: false,
                            intrinsic: false,
                            doc: None,
                        },
                    )
                })
                .collect(),
            index: None,
            dispatch: ours::Dispatch::VTable,
            doc: None,
        },
    }
}

fn value(name: &str, kind: ours::ValueKind) -> ours::ValueSymbol {
    ours::ValueSymbol {
        name: name.to_string(),
        mangled_name: mangled(name),
        declaration_span: ours::Span::at(ours::FileId(0)),
        kind,
    }
}

fn function(params: Vec<ours::Param>) -> ours::ValueKind {
    ours::ValueKind::Function {
        generics: ours::GenericParameters::default(),
        params,
        ret: ours::Type::Number,
        type_predicate: None,
        doc: None,
    }
}

/// `@acme/kit`: `Leveled` (`level`), `Tool` (`level` and `name`, so a
/// `Tool` is a `Leveled` to TypeScript) and `Sized` (`length`, which a
/// string has too); a value of each of the first two; and functions that
/// take a `Leveled`, maybe one, and a `Sized`.
fn kit() -> ours::PackageDeclaration {
    let mut declaration = ours::PackageDeclaration::with_package(KIT);
    for symbol in [
        interface("Leveled", &[("level", ours::Type::Number)]),
        interface(
            "Tool",
            &[("level", ours::Type::Number), ("name", ours::Type::String)],
        ),
        interface("Sized", &[("length", ours::Type::Number)]),
    ] {
        declaration.types.insert(symbol.name.clone(), symbol);
    }
    let constant = |name: &str| ours::ValueKind::Const {
        ty: reference(name),
        doc: None,
    };
    for symbol in [
        value("tool", constant("Tool")),
        value("leveled", constant("Leveled")),
        value(
            "levelOf",
            function(vec![ours::Param::new("l", reference("Leveled"))]),
        ),
        value(
            "maybeLevel",
            function(vec![ours::Param::optional(
                "l",
                ours::Type::union(vec![reference("Leveled"), ours::Type::Undefined]),
            )]),
        ),
        value(
            "sizeOf",
            function(vec![ours::Param::new("s", reference("Sized"))]),
        ),
    ] {
        declaration.values.insert(symbol.name.clone(), symbol);
    }
    declaration
}

#[test]
fn a_value_moves_to_a_place_of_an_interface_it_has_the_members_of() {
    // TypeScript's types are structural: a `Tool` is a `Leveled`, and a
    // string is a `Sized`. Each place a value moves to in the subset: an
    // argument (also of a parameter that may be left out), an
    // initializer, an assignment, a result, a type argument and a bound.
    let failures = on_big_stack(|| {
        let engine = Runtime::new();
        let declarations = runtime_declarations();
        let package = kit();
        let mut failures = Vec::new();
        for statements in [
            "const n = kit.levelOf(kit.tool);",
            "const n = kit.maybeLevel(kit.tool);",
            "const n = kit.sizeOf(\"abc\");",
            "const l: kit.Leveled = kit.tool;",
            "let l = kit.leveled;\nl = kit.tool;",
            "function pick(): kit.Leveled {\n  return kit.tool;\n}\nconst n = kit.levelOf(pick());",
            "function id<T>(x: T): T {\n  return x;\n}\nconst l = id<kit.Leveled>(kit.tool);",
            "function widen<U, T extends U>(x: T): U {\n  return x;\n}\nconst l = widen<kit.Leveled, kit.Tool>(kit.tool);",
            "function level<T extends kit.Leveled>(x: T): number {\n  return x.level;\n}\nconst n = level(kit.tool);",
        ] {
            let source = format!(
                "import * as kit from \"@acme/kit\";\n{statements}\nfunction main(): number {{\n  return 0;\n}}\n"
            );
            let run = load_ours_with(&source, &engine, &declarations, &package);
            if run != Run::Loaded {
                failures.push(format!(
                    "`{statements}`: {}",
                    format!("{run:?}").chars().take(600).collect::<String>()
                ));
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

const SHAPES: &str = "@acme/shapes";

fn method(params: Vec<ours::Param>, ret: ours::Type) -> ours::MethodSig {
    ours::MethodSig {
        optional: false,
        generics: ours::GenericParameters::default(),
        params,
        ret,
        predicate: None,
        doc: None,
    }
}

/// `@acme/shapes`: interfaces only, each dispatched through a vtable, so
/// a module that uses them imports nothing of the package and can run:
/// `Logger` (`log(...rest: unknown[]): void`), `HasMax` (`MAX_VALUE`),
/// `Parser` (`parseFloat(s: string): number`), `Closer` (`close(): void`),
/// `Callable` (a call signature) and `Dated` (`modifiedAt`).
fn shapes() -> ours::PackageDeclaration {
    let symbol = |name: &str,
                  methods: Vec<(&str, ours::MethodSig)>,
                  properties: Vec<(&str, ours::Type)>| ours::TypeSymbol {
        name: name.to_string(),
        mangled_name: ours::mangle::package_symbol(SHAPES, name),
        declaration_span: ours::Span::at(ours::FileId(0)),
        kind: ours::TypeKind::Interface {
            generics: ours::GenericParameters::default(),
            methods: methods
                .into_iter()
                .map(|(name, sig)| (name.to_string(), sig))
                .collect(),
            properties: properties
                .into_iter()
                .map(|(name, ty)| {
                    (
                        name.to_string(),
                        ours::PropertySig {
                            ty,
                            readonly: true,
                            optional: false,
                            intrinsic: false,
                            doc: None,
                        },
                    )
                })
                .collect(),
            index: None,
            dispatch: ours::Dispatch::VTable,
            doc: None,
        },
    };
    let rest = ours::Param::rest("rest", ours::Type::Array(Box::new(ours::Type::Unknown)));
    let mut declaration = ours::PackageDeclaration::with_package(SHAPES);
    for symbol in [
        symbol(
            "Logger",
            vec![("log", method(vec![rest], ours::Type::Void))],
            Vec::new(),
        ),
        symbol(
            "HasMax",
            Vec::new(),
            vec![("MAX_VALUE", ours::Type::Number)],
        ),
        symbol(
            "Parser",
            vec![(
                "parseFloat",
                method(
                    vec![ours::Param::new("s", ours::Type::String)],
                    ours::Type::Number,
                ),
            )],
            Vec::new(),
        ),
        symbol(
            "Closer",
            vec![("close", method(Vec::new(), ours::Type::Void))],
            Vec::new(),
        ),
        symbol(
            "Callable",
            vec![(
                "@call",
                method(
                    vec![ours::Param::new("n", ours::Type::Number)],
                    ours::Type::Number,
                ),
            )],
            Vec::new(),
        ),
        symbol(
            "Dated",
            Vec::new(),
            vec![("modifiedAt", ours::Type::Number)],
        ),
    ] {
        declaration.types.insert(symbol.name.clone(), symbol);
    }
    declaration
}

/// The run tests over `@acme/shapes`: a name (the ledger's, as
/// `callers/<name>`) and a script, which states JavaScript's result.
const RUNS: [(&str, &str); 8] = [
    (
        "a function at a callable interface",
        "// result: 8\nimport * as shapes from \"@acme/shapes\";\nfunction twice(n: number): number {\n  return n * 2;\n}\nconst c: shapes.Callable = twice;\nfunction main(): number {\n  return c(4);\n}\n",
    ),
    (
        "a constructor at a callable interface",
        "// result: 642\nimport * as shapes from \"@acme/shapes\";\nfunction twice(n: number): number {\n  return n * 2;\n}\nconst c: shapes.Callable = Number;\nfunction useIt(f: shapes.Callable): number {\n  return f(2);\n}\nfunction bound<T extends shapes.Callable>(f: T): number {\n  return f(3);\n}\nfunction main(): number {\n  return useIt(Number) + useIt(twice) * 10 + bound(twice) * 100 + c(4) - 4;\n}\n",
    ),
    (
        "a host object at a property interface",
        "// result: 1\nimport * as shapes from \"@acme/shapes\";\nimport { stat, writeText } from \"submilli:fs\";\nfunction main(): number {\n  writeText(\"o.txt\", \"abc\");\n  const d: shapes.Dated = stat(\"o.txt\");\n  if (d.modifiedAt > 0) {\n    return 1;\n  }\n  return 0;\n}\n",
    ),
    (
        "console at a method interface",
        "// result: 0\n// console: x 1\nimport * as shapes from \"@acme/shapes\";\nconst l: shapes.Logger = console;\nfunction main(): number {\n  l.log(\"x\", 1);\n  return 0;\n}\n",
    ),
    (
        "a constructor at a property interface",
        "// result: 1.7976931348623157e+308\nimport * as shapes from \"@acme/shapes\";\nconst h: shapes.HasMax = Number;\nfunction main(): number {\n  return h.MAX_VALUE;\n}\n",
    ),
    (
        "a constructor at a method interface",
        "// result: 2.5\nimport * as shapes from \"@acme/shapes\";\nfunction parse(p: shapes.Parser): number {\n  return p.parseFloat(\"2.5\");\n}\nfunction main(): number {\n  return parse(Number);\n}\n",
    ),
    (
        "console through a bound and a parameter",
        "// result: 3\n// console: g\n// console: p\nimport * as shapes from \"@acme/shapes\";\nfunction bound<T extends shapes.Logger>(l: T): number {\n  l.log(\"g\");\n  return 1;\n}\nfunction parameter(l: shapes.Logger): number {\n  l.log(\"p\");\n  return 2;\n}\nfunction main(): number {\n  return bound(console) + parameter(console);\n}\n",
    ),
    (
        "a host writer at a method interface",
        "// result: 2\nimport * as shapes from \"@acme/shapes\";\nimport { readText, writer } from \"submilli:fs\";\nfunction main(): number {\n  const w = writer(\"o.txt\");\n  w.writeLine(\"a\");\n  const c: shapes.Closer = w;\n  c.close();\n  return readText(\"o.txt\").length;\n}\n",
    ),
];

#[test]
fn a_value_in_a_place_of_a_callers_interface_runs_as_javascript() {
    // TypeScript's structural types let a function, a host object,
    // `console` and a constructor into a caller's interface that they
    // have the members of. Each script states JavaScript's result. The
    // pinned back end runs a function and a constructor at a callable
    // interface and a host object of a vtable interface at a property
    // interface; a value of a
    // static or direct dispatch (`console`, `Number`, a file writer) it
    // reads as an object of the interface's shape, which it is not:
    // upstream's defect (D-190, row `interface-carriers`), each case held
    // to the failure the ledger records.
    let failures = on_big_stack(|| {
        let engine = Runtime::new();
        let declarations = runtime_declarations();
        let package = shapes();
        let ledger = Ledger::read();
        let mut failures = Vec::new();
        let mut held = Vec::new();
        for (name, source) in RUNS {
            let stated = Stated::of(source);
            let case = format!("callers/{name}");
            let outcome = if stated.is_complete() {
                run_ours_with(source, &engine, &declarations, &package)
                    .and_then(|run| ledger.hold(&case, &run, stated.is(&run)))
            } else {
                Err("a script states its result or the failure of its run".to_string())
            };
            held.push(case);
            if let Err(failure) = outcome {
                failures.push(format!(
                    "{name}: {}; the script states {stated:?}",
                    failure.chars().take(600).collect::<String>()
                ));
            }
        }
        // Every case the ledger lists for this file is one it holds.
        for listed in ledger
            .tests()
            .filter(|test| test.starts_with("callers/"))
            .filter(|test| !held.iter().any(|case| case == test))
        {
            failures.push(format!("the ledger lists no case `{listed}`"));
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn a_script_that_does_not_parse_is_our_refusal() {
    // The harness never takes a script our front end rejects for one the
    // back end loaded.
    on_big_stack(|| {
        let engine = Runtime::new();
        let declarations = runtime_declarations();
        let run = load_ours_with(
            "import * as kit from \"@acme/kit\";\nconst n = kit.levelOf(kit.tool) +;\nfunction main(): number {\n  return 0;\n}\n",
            &engine,
            &declarations,
            &kit(),
        );
        assert!(matches!(run, Run::Refused(_)), "{run:?}");
    });
}
