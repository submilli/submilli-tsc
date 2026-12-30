//! A caller's declarations through the engine (INT-014, D-190):
//! what TypeScript's structural types let a script do with the interfaces
//! of a caller's package. The engine at the pin compiles each script
//! through our front end, the package among the request's dependencies. A script over a package
//! that declares interfaces only is run, as its module imports nothing of
//! the package: it states JavaScript's result, and where the pinned back
//! end fails it the case is in the ledger of upstream defects
//! (`callers/<name>`, `common::ledger`). A script over a package with
//! values or functions is loaded and not run: those have no
//! implementation here.

mod common;

use common::back_end::{Run, Runtime, load_ours_with, run_ours_with, stdlib};
use common::ledger::Ledger;
use common::on_big_stack;
use common::stated::Stated;
use submilli_tsc_contract_parity::contract;

const KIT: &str = "@acme/kit";

fn mangled(name: &str) -> contract::MangledName {
    contract::mangle::package_symbol(KIT, name)
}

fn reference(name: &str) -> contract::Type {
    contract::Type::InterfaceRef {
        mangled: mangled(name),
        package: contract::Package(KIT.to_string()),
        name: name.to_string(),
        args: Vec::new(),
    }
}

/// An interface of `@acme/kit`, dispatched through a vtable, with the
/// properties `properties`.
fn interface(name: &str, properties: &[(&str, contract::Type)]) -> contract::TypeSymbol {
    contract::TypeSymbol {
        name: name.to_string(),
        mangled_name: mangled(name),
        declaration_span: contract::Span::at(contract::FileId(0)),
        kind: contract::TypeKind::Interface {
            call: None,
            construct: None,
            extends: Vec::new(),
            more_indexes: Vec::new(),
            generics: contract::GenericParameters::default(),
            methods: std::collections::BTreeMap::new(),
            properties: properties
                .iter()
                .map(|(name, ty)| {
                    (
                        (*name).to_string(),
                        contract::PropertySig {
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
            dispatch: contract::Dispatch::VTable,
            doc: None,
        },
        type_only: false,
    }
}

fn value(name: &str, kind: contract::ValueKind) -> contract::ValueSymbol {
    contract::ValueSymbol {
        name: name.to_string(),
        mangled_name: mangled(name),
        declaration_span: contract::Span::at(contract::FileId(0)),
        kind,
        type_only: false,
    }
}

fn function(params: Vec<contract::Param>) -> contract::ValueKind {
    contract::ValueKind::Function {
        overloads: Vec::new(),
        generics: contract::GenericParameters::default(),
        params,
        ret: contract::Type::Number,
        type_predicate: None,
        doc: None,
    }
}

/// `@acme/kit`: `Leveled` (`level`), `Tool` (`level` and `name`, so a
/// `Tool` is a `Leveled` to TypeScript) and `Sized` (`length`, which a
/// string has too); a value of each of the first two; and functions that
/// take a `Leveled`, maybe one, and a `Sized`.
fn kit() -> contract::PackageDeclaration {
    let mut declaration = contract::PackageDeclaration::with_package(KIT);
    for symbol in [
        interface("Leveled", &[("level", contract::Type::Number)]),
        interface(
            "Tool",
            &[
                ("level", contract::Type::Number),
                ("name", contract::Type::String),
            ],
        ),
        interface("Sized", &[("length", contract::Type::Number)]),
    ] {
        declaration.types.insert(symbol.name.clone(), symbol);
    }
    let constant = |name: &str| contract::ValueKind::Const {
        ty: reference(name),
        doc: None,
    };
    for symbol in [
        value("tool", constant("Tool")),
        value("leveled", constant("Leveled")),
        value(
            "levelOf",
            function(vec![contract::Param::new("l", reference("Leveled"))]),
        ),
        value(
            "maybeLevel",
            function(vec![contract::Param::optional(
                "l",
                contract::Type::union(vec![reference("Leveled"), contract::Type::Undefined]),
            )]),
        ),
        value(
            "sizeOf",
            function(vec![contract::Param::new("s", reference("Sized"))]),
        ),
        // A constant of a function type (I-122).
        value(
            "fnc",
            contract::ValueKind::Const {
                ty: contract::Type::Function {
                    generics: contract::GenericParameters::default(),
                    params: vec![contract::Type::Number],
                    optional: 0,
                    ret: Box::new(contract::Type::Number),
                    predicate: None,
                    has_rest: false,
                },
                doc: None,
            },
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
        let declarations = stdlib();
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
            // A constant of a function type, called through the namespace's
            // member (I-122) and through its name, and read as a value.
            "const n = kit.fnc(1);",
            "const g = kit.fnc;\nconst n = g(2);",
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

fn method(params: Vec<contract::Param>, ret: contract::Type) -> contract::MethodSig {
    contract::MethodSig {
        abstract_member: false,
        private_name: false,
        overloads: Vec::new(),
        optional: false,
        generics: contract::GenericParameters::default(),
        params,
        ret,
        predicate: None,
        inherited_from: None,
        reads_this: false,
        doc: None,
    }
}

/// `@acme/shapes`: interfaces only, each dispatched through a vtable, so
/// a module that uses them imports nothing of the package and can run:
/// `Logger` (`log(...rest: unknown[]): void`), `HasMax` (`MAX_VALUE`),
/// `Parser` (`parseFloat(s: string): number`), `Closer` (`close(): void`),
/// `Callable` (a call signature), `Dated` (`modifiedAt`), and two with a
/// construct signature (INT-043): `Encoders` (`new (): TextEncoder`) and
/// `Patterns` (`new (source: string): RegExp`), and `Settings` (an
/// optional, writable `retries?: number`, INT-035).
fn shapes() -> contract::PackageDeclaration {
    let symbol = |name: &str,
                  methods: Vec<(&str, contract::MethodSig)>,
                  properties: Vec<(&str, contract::Type)>| contract::TypeSymbol {
        name: name.to_string(),
        mangled_name: contract::mangle::package_symbol(SHAPES, name),
        declaration_span: contract::Span::at(contract::FileId(0)),
        kind: contract::TypeKind::Interface {
            call: None,
            construct: None,
            extends: Vec::new(),
            more_indexes: Vec::new(),
            generics: contract::GenericParameters::default(),
            methods: methods
                .into_iter()
                .map(|(name, sig)| (name.to_string(), sig))
                .collect(),
            properties: properties
                .into_iter()
                .map(|(name, ty)| {
                    (
                        name.to_string(),
                        contract::PropertySig {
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
            dispatch: contract::Dispatch::VTable,
            doc: None,
        },
        type_only: false,
    };
    // The interface `symbol` with the call signature `(n: number): number`.
    let callable = |mut symbol: contract::TypeSymbol| {
        if let contract::TypeKind::Interface { call, .. } = &mut symbol.kind {
            *call = Some(method(
                vec![contract::Param::new("n", contract::Type::Number)],
                contract::Type::Number,
            ));
        }
        symbol
    };
    // The interface `symbol` with a construct signature of `params`,
    // giving the prelude's interface `instance`.
    let constructs = |mut symbol: contract::TypeSymbol, params, instance: &str| {
        if let contract::TypeKind::Interface { construct, .. } = &mut symbol.kind {
            *construct = Some(method(
                params,
                // The prelude's `TextEncoder` and `RegExp` are classes
                // (SUB-489, SUB-2582): a reference names them so (INT-133).
                contract::Type::ClassRef {
                    mangled: contract::mangle::prelude(instance),
                    package: contract::Package(contract::mangle::PRELUDE_PACKAGE.to_string()),
                    name: instance.to_string(),
                    args: Vec::new(),
                },
            ));
        }
        symbol
    };
    // The interface `symbol` with its properties optional and writable.
    let optional = |mut symbol: contract::TypeSymbol| {
        if let contract::TypeKind::Interface { properties, .. } = &mut symbol.kind {
            for property in properties.values_mut() {
                property.optional = true;
                property.readonly = false;
            }
        }
        symbol
    };
    let rest = contract::Param::rest(
        "rest",
        contract::Type::Array(Box::new(contract::Type::Unknown)),
    );
    let mut declaration = contract::PackageDeclaration::with_package(SHAPES);
    for symbol in [
        symbol(
            "Logger",
            vec![("log", method(vec![rest], contract::Type::Void))],
            Vec::new(),
        ),
        symbol(
            "HasMax",
            Vec::new(),
            vec![("MAX_VALUE", contract::Type::Number)],
        ),
        symbol(
            "Parser",
            vec![(
                "parseFloat",
                method(
                    vec![contract::Param::new("s", contract::Type::String)],
                    contract::Type::Number,
                ),
            )],
            Vec::new(),
        ),
        symbol(
            "Closer",
            vec![("close", method(Vec::new(), contract::Type::Void))],
            Vec::new(),
        ),
        callable(symbol("Callable", Vec::new(), Vec::new())),
        symbol(
            "Dated",
            Vec::new(),
            vec![("modifiedAt", contract::Type::Number)],
        ),
        constructs(
            symbol("Encoders", Vec::new(), Vec::new()),
            Vec::new(),
            "TextEncoder",
        ),
        constructs(
            symbol("Patterns", Vec::new(), Vec::new()),
            vec![contract::Param::new("source", contract::Type::String)],
            "RegExp",
        ),
        optional(symbol(
            "Settings",
            Vec::new(),
            vec![("retries", contract::Type::Number)],
        )),
    ] {
        declaration.types.insert(symbol.name.clone(), symbol);
    }
    declaration
}

/// The run tests over `@acme/shapes`: a name (the ledger's, as
/// `callers/<name>`) and a script, which states JavaScript's result.
const RUNS: [(&str, &str); 11] = [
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
        // INT-043 (CD-015): whatever constructor the value holds.
        "a new of a union of constructor interfaces",
        "// result: 0\nimport * as shapes from \"@acme/shapes\";\nfunction make(c: shapes.Encoders | shapes.Patterns): string {\n  return String(new c(\"x\"));\n}\nfunction bound<C extends shapes.Encoders | shapes.Patterns>(c: C): string {\n  return String(new c(\"y\"));\n}\nfunction main(): number {\n  if (make(RegExp) !== \"/x/\") return 1;\n  if (make(TextEncoder) === \"/x/\") return 2;\n  if (bound(RegExp) !== \"/y/\") return 3;\n  if (bound(TextEncoder) === \"/y/\") return 4;\n  return 0;\n}\n",
    ),
    (
        // INT-035 (CD-009): the property removed from the value.
        "a delete of a caller's optional property",
        "// result: 0\nimport * as shapes from \"@acme/shapes\";\nfunction clear(s: shapes.Settings): boolean {\n  return delete s.retries;\n}\nfunction main(): number {\n  const s: shapes.Settings = { retries: 3 };\n  if (!clear(s)) return 1;\n  if (\"retries\" in s || s.retries !== undefined) return 2;\n  s.retries = 1;\n  if (s.retries !== 1 || !(\"retries\" in s)) return 3;\n  return 0;\n}\n",
    ),
    (
        // INT-045 (CD-016): a caller's interface's method as a tag, its
        // rest parameter packing the template object and the
        // substitution.
        "a tagged template of a callers method",
        "// result: 0\nimport * as shapes from \"@acme/shapes\";\nconst seen: string[] = [];\nconst lg: shapes.Logger = { log: (...rest: unknown[]): void => { seen.push(JSON.stringify(rest)); } };\nfunction main(): number {\n  lg.log`a${1}b`;\n  lg.log``;\n  if (seen.length !== 2) return 1;\n  if (seen[0] !== \"[[\\\"a\\\",\\\"b\\\"],1]\") return 2;\n  if (seen[1] !== \"[[\\\"\\\"]]\") return 3;\n  return 0;\n}\n",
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
    // interface, and since `00c48549` a constructor at a property or a
    // method interface too (INT-041); a value of a static or direct
    // dispatch (`console`, a file writer) it still reads as an object of
    // the interface's shape, which it is not:
    // upstream's defect (D-190, row `interface-carriers`), each case held
    // to the failure the ledger records.
    let failures = on_big_stack(|| {
        let engine = Runtime::new();
        let declarations = stdlib();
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
        // Every case the ledger lists for this file is one it holds, here
        // or over `@acme/types`.
        held.extend(TYPE_RUNS.iter().map(|(name, _)| format!("callers/{name}")));
        held.extend(ALIAS_USES.iter().map(|(name, _)| format!("callers/{name}")));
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

const TYPES: &str = "@acme/types";

fn types_name(name: &str) -> contract::MangledName {
    contract::mangle::package_symbol(TYPES, name)
}

/// `@acme/types`: types only, so a module that names them imports
/// nothing of the package and can run (INT-005). Interfaces a primitive
/// or a collection is assignable to (`Sized`: `length`; `Named`:
/// `at(index): string | undefined`; `Fixed`: `toFixed(digits?)`), a
/// generic one (`Holder<T>`: `held`), a number enum and a string enum, a
/// generic alias, a recursive one, and a class.
fn types() -> contract::PackageDeclaration {
    let symbol = |name: &str, kind: contract::TypeKind| contract::TypeSymbol {
        name: name.to_string(),
        mangled_name: types_name(name),
        declaration_span: contract::Span::at(contract::FileId(0)),
        kind,
        type_only: false,
    };
    let interface = |name: &str,
                     generics: Vec<&str>,
                     methods: Vec<(&str, contract::MethodSig)>,
                     properties: Vec<(&str, contract::Type)>| {
        symbol(
            name,
            contract::TypeKind::Interface {
                call: None,
                construct: None,
                extends: Vec::new(),
                more_indexes: Vec::new(),
                generics: contract::GenericParameters::unconstrained(
                    generics.into_iter().map(str::to_string).collect(),
                ),
                methods: methods
                    .into_iter()
                    .map(|(name, sig)| (name.to_string(), sig))
                    .collect(),
                properties: properties
                    .into_iter()
                    .map(|(name, ty)| {
                        (
                            name.to_string(),
                            contract::PropertySig {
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
                dispatch: contract::Dispatch::VTable,
                doc: None,
            },
        )
    };
    let field = |ty: contract::Type| contract::ObjectField {
        ty,
        optional: false,
        readonly: false,
        method: false,
    };
    let object = |fields: Vec<(&str, contract::Type)>| contract::Type::Object {
        more_indexes: Vec::new(),
        fields: fields
            .into_iter()
            .map(|(name, ty)| (name.to_string(), field(ty)))
            .collect(),
        index: None,
    };
    let var = || contract::Type::TypeVar("T".to_string());
    let list = contract::Type::AliasRef {
        mangled: types_name("List"),
        package: contract::Package(TYPES.to_string()),
        name: "List".to_string(),
        args: Vec::new(),
    };
    let alias = |name: &str, generics: Vec<&str>, ty: contract::Type| {
        symbol(
            name,
            contract::TypeKind::Alias {
                generics: contract::GenericParameters::unconstrained(
                    generics.into_iter().map(str::to_string).collect(),
                ),
                ty,
                doc: None,
            },
        )
    };
    let mut declaration = contract::PackageDeclaration::with_package(TYPES);
    for symbol in [
        interface(
            "Sized",
            Vec::new(),
            Vec::new(),
            vec![("length", contract::Type::Number)],
        ),
        interface(
            "Named",
            Vec::new(),
            vec![(
                "at",
                method(
                    vec![contract::Param::new("index", contract::Type::Number)],
                    contract::Type::union(vec![contract::Type::String, contract::Type::Undefined]),
                ),
            )],
            Vec::new(),
        ),
        interface(
            "Fixed",
            Vec::new(),
            vec![(
                "toFixed",
                method(
                    vec![contract::Param::optional("digits", contract::Type::Number)],
                    contract::Type::String,
                ),
            )],
            Vec::new(),
        ),
        interface("Holder", vec!["T"], Vec::new(), vec![("held", var())]),
        symbol(
            "Level",
            contract::TypeKind::NumberEnum {
                variants: vec![("Low".to_string(), 0.0), ("High".to_string(), 5.0)],
                doc: None,
            },
        ),
        symbol(
            "Kind",
            contract::TypeKind::StringEnum {
                variants: vec![
                    ("A".to_string(), "a".to_string()),
                    ("B".to_string(), "b".to_string()),
                ],
                doc: None,
            },
        ),
        alias(
            "Pair",
            vec!["T"],
            object(vec![("first", var()), ("second", var())]),
        ),
        alias(
            "List",
            Vec::new(),
            object(vec![
                ("value", contract::Type::Number),
                (
                    "next",
                    contract::Type::union(vec![list, contract::Type::Null]),
                ),
            ]),
        ),
        symbol(
            "Plain",
            contract::TypeKind::Class {
                abstract_class: false,
                generics: contract::GenericParameters::default(),
                fields: [(
                    "id".to_string(),
                    contract::FieldSig {
                        private_name: false,
                        ty: contract::Type::Number,
                        visibility: contract::Visibility::Public,
                        readonly: false,
                        optional: false,
                        method: false,
                        over_prototype: false,
                        abstract_property: false,
                        inherited_from: None,
                        doc: None,
                    },
                )]
                .into(),
                narrowing_checks: std::collections::BTreeMap::new(),
                methods: std::collections::BTreeMap::new(),
                method_visibility: std::collections::BTreeMap::new(),
                accessors: Vec::new(),
                constructor: Vec::new(),
                constructor_visibility: contract::Visibility::Public,
                statics: std::collections::BTreeMap::new(),
                static_visibility: std::collections::BTreeMap::new(),
                static_fields: std::collections::BTreeMap::new(),
                extends: None,
                implements: Vec::new(),
                doc: None,
                static_accessors: Vec::new(),
            },
        ),
    ] {
        declaration.types.insert(symbol.name.clone(), symbol);
    }
    declaration
}

/// What every run script over `@acme/types` starts with: the import, the
/// check that counts and prints a failing check, and the generic
/// identity, whose result is cast to the type argument at run time.
const TYPES_HEAD: &str = "import * as types from \"@acme/types\";\nlet failed = 0;\nfunction check(ok: boolean, id: number): void {\n  if (!ok) {\n    console.log(id);\n    if (failed === 0) {\n      failed = id;\n    }\n  }\n}\nfunction id<T>(x: T): T {\n  return x;\n}\n";

/// The run tests over `@acme/types`: a name (the ledger's, as
/// `callers/<name>`) and the script's own part after [`TYPES_HEAD`],
/// which states JavaScript's result.
const TYPE_RUNS: [(&str, &str); 11] = [
    (
        "a string, an array and a number carry an interface",
        "// result: 0\nfunction main(): number {\n  const parts = \"a,b\".split(\",\");\n  const s = id<types.Sized>(\"abc\");\n  check(JSON.stringify(s) === \"\\\"abc\\\"\", 1);\n  const a = id<types.Sized>(parts);\n  check(JSON.stringify(a) === \"[\\\"a\\\",\\\"b\\\"]\", 2);\n  const n = id<types.Named>(parts);\n  check(JSON.stringify(n) === \"[\\\"a\\\",\\\"b\\\"]\", 3);\n  const t = id<types.Named>(\"xyz\");\n  check(JSON.stringify(t) === \"\\\"xyz\\\"\", 4);\n  const f = id<types.Fixed>(1.5);\n  check(JSON.stringify(f) === \"1.5\", 5);\n  return failed;\n}\n",
    ),
    (
        "a property of an interface a string carries",
        "// result: 3\nfunction main(): number {\n  const s: types.Sized = \"abc\";\n  return s.length;\n}\n",
    ),
    (
        "a method of an interface a string carries",
        "// result: y\nfunction main(): string {\n  const n: types.Named = \"xyz\";\n  return String(n.at(1));\n}\n",
    ),
    (
        "a method of an interface a number carries",
        "// result: 1.50\nfunction main(): string {\n  const f: types.Fixed = 1.5;\n  return f.toFixed(2);\n}\n",
    ),
    (
        "a property of an interface an array carries",
        "// result: 2\nfunction main(): number {\n  const parts = \"a,b\".split(\",\");\n  const s: types.Sized = parts;\n  return s.length;\n}\n",
    ),
    (
        "a property of an interface a byte array carries",
        "// result: 3\nfunction main(): number {\n  const s: types.Sized = Uint8Array.of(1, 2, 3);\n  return s.length;\n}\n",
    ),
    (
        "a property of an interface an array carries into a parameter",
        "// result: 2\nfunction size(s: types.Sized): number {\n  return s.length;\n}\nfunction main(): number {\n  return size(\"a,b\".split(\",\"));\n}\n",
    ),
    (
        "a method of an interface an array carries",
        "// result: b\nfunction main(): string {\n  const parts = \"a,b\".split(\",\");\n  const n: types.Named = parts;\n  return String(n.at(1));\n}\n",
    ),
    (
        "enum types of a package",
        "// result: 0\nfunction level(of: types.Level | undefined, mid: types.Level.High | undefined): string {\n  return String(of);\n}\nfunction kind(of: types.Kind | null): string {\n  return String(of);\n}\nfunction main(): number {\n  check(level(undefined, undefined) === \"undefined\", 1);\n  check(kind(null) === \"null\", 2);\n  check(String(id<types.Level | undefined>(undefined)) === \"undefined\", 3);\n  return failed;\n}\n",
    ),
    (
        "aliases of a package",
        "// result: 0\nfunction pair(of: types.Pair<number> | undefined, list: types.List | null): string {\n  return String(of);\n}\nfunction main(): number {\n  check(pair(undefined, null) === \"undefined\", 1);\n  check(String(id<types.List | null>(null)) === \"null\", 2);\n  check(String(id<types.Pair<string> | undefined>(undefined)) === \"undefined\", 3);\n  return failed;\n}\n",
    ),
    (
        "a generic interface of a package",
        "// result: 0\nfunction held(of: types.Holder<string> | undefined): string {\n  return String(of);\n}\nfunction main(): number {\n  check(held(undefined) === \"undefined\", 1);\n  check(String(id<types.Holder<number[]> | undefined>(undefined)) === \"undefined\", 2);\n  return failed;\n}\n",
    ),
];

#[test]
fn the_types_of_a_callers_package_run_as_javascript() {
    // The types a caller's package declares, in a script's signatures,
    // type arguments and declarations (INT-005): each script states
    // JavaScript's result. No construct lowered so far makes the back
    // end test a value against an interface's runtime test (the generic
    // identity's result is cast by its representation): the values that
    // carry an interface are held by the tree-level tests of the facade
    // (`tests/lowering_runtime_tests.rs`, `tests/lowering_bounds.rs`)
    // until INT-023 lowers a cast from `unknown` or a narrowing by a test
    // of the interface, whose run tests fail without them (D-227; the
    // narrowed reads of INT-006 cast unchecked).
    let failures = on_big_stack(|| {
        let engine = Runtime::new();
        let declarations = stdlib();
        let package = types();
        let ledger = Ledger::read();
        let mut failures = Vec::new();
        for (name, body) in TYPE_RUNS {
            let stated = Stated::of(body);
            let source = format!("{body}{TYPES_HEAD}");
            let case = format!("callers/{name}");
            let outcome = if stated.is_complete() {
                run_ours_with(&source, &engine, &declarations, &package)
                    .and_then(|run| ledger.hold(&case, &run, stated.is(&run)))
            } else {
                Err("a script states its result or the failure of its run".to_string())
            };
            if let Err(failure) = outcome {
                failures.push(format!(
                    "{name}: {}; the script states {stated:?}",
                    failure.chars().take(900).collect::<String>()
                ));
            }
        }
        failures
    });
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn a_class_of_a_callers_package_compiles_and_loads() {
    // A class has its vtable in its package's module, so a script that
    // names one imports it and is loaded, not run: in a signature, a
    // type argument and a declaration, alone and with `undefined`.
    on_big_stack(|| {
        let engine = Runtime::new();
        let declarations = stdlib();
        let package = types();
        for statements in [
            "function plain(of: types.Plain | undefined): string {\n  return String(of);\n}\nconst s = plain(undefined);",
            "function id<T>(x: T): T {\n  return x;\n}\nconst p = id<types.Plain | undefined>(undefined);",
            "function same(of: types.Plain): types.Plain {\n  const held: types.Plain = of;\n  return held;\n}",
        ] {
            let source = format!(
                "import * as types from \"@acme/types\";\n{statements}\nfunction main(): number {{\n  return 0;\n}}\n"
            );
            let run = load_ours_with(&source, &engine, &declarations, &package);
            assert_eq!(run, Run::Loaded, "{statements}");
        }
    });
}

const GENERICS: &str = "@acme/generics";

/// `@acme/generics` (INT-036): a generic function `first<T>(x: T): T`,
/// three whose result is a refinement (`refineG`, `eitherG`, `presentG`), a
/// type guard `isText(x: unknown): x is string`, the assertions
/// `mustText(x: unknown): asserts x is string` and `sure(x: unknown):
/// asserts x`, a generic class `Box<T>` (`constructor(value: T)`), and an
/// interface `Tool` with a generic method `pick<T>(x: T): T`, a type
/// guard `isText`, an optional method `maybe?(): number` and a value
/// `tool` of it.
fn generics() -> contract::PackageDeclaration {
    let name = |name: &str| contract::mangle::package_symbol(GENERICS, name);
    let var = || contract::Type::TypeVar("T".to_string());
    let one = || contract::GenericParameters::unconstrained(vec!["T".to_string()]);
    let predicate = |kind, asserted_type| {
        Some(contract::TypePredicate {
            parameter_index: 0,
            asserted_type,
            kind,
            subject: submilli_front_end::PredicateSubject::Parameter,
        })
    };
    let function = |generics, params, ret, type_predicate| contract::ValueKind::Function {
        overloads: Vec::new(),
        generics,
        params,
        ret,
        type_predicate,
        doc: None,
    };
    let unknown = || vec![contract::Param::new("x", contract::Type::Unknown)];
    let refined = |original, ty| contract::Type::Refined {
        original: Box::new(original),
        ty: Box::new(ty),
    };
    let tool = contract::Type::InterfaceRef {
        mangled: name("Tool"),
        package: contract::Package(GENERICS.to_string()),
        name: "Tool".to_string(),
        args: Vec::new(),
    };
    let mut declaration = contract::PackageDeclaration::with_package(GENERICS);
    for (symbol, kind) in [
        (
            "first",
            function(one(), vec![contract::Param::new("x", var())], var(), None),
        ),
        // Generic functions whose result is a refinement, kept as what
        // it refines to: of `unknown`, of a union, of the type parameter.
        (
            "refineG",
            function(
                one(),
                Vec::new(),
                refined(contract::Type::Unknown, contract::Type::Number),
                None,
            ),
        ),
        (
            "eitherG",
            function(
                one(),
                vec![contract::Param::new("n", contract::Type::Number)],
                refined(
                    contract::Type::union(vec![contract::Type::Number, contract::Type::String]),
                    contract::Type::Number,
                ),
                None,
            ),
        ),
        (
            "presentG",
            function(
                one(),
                vec![contract::Param::new("x", var())],
                refined(
                    var(),
                    contract::Type::Object {
                        fields: std::collections::BTreeMap::new(),
                        index: None,
                        more_indexes: Vec::new(),
                    },
                ),
                None,
            ),
        ),
        (
            "isText",
            function(
                contract::GenericParameters::default(),
                unknown(),
                contract::Type::Boolean,
                predicate(contract::PredicateKind::Guard, contract::Type::String),
            ),
        ),
        (
            "mustText",
            function(
                contract::GenericParameters::default(),
                unknown(),
                contract::Type::Void,
                predicate(contract::PredicateKind::Asserts, contract::Type::String),
            ),
        ),
        (
            "sure",
            function(
                contract::GenericParameters::default(),
                unknown(),
                contract::Type::Void,
                predicate(
                    contract::PredicateKind::AssertsTruthy,
                    contract::Type::Unknown,
                ),
            ),
        ),
        (
            "tool",
            contract::ValueKind::Const {
                ty: tool,
                doc: None,
            },
        ),
    ] {
        declaration.values.insert(
            symbol.to_string(),
            contract::ValueSymbol {
                name: symbol.to_string(),
                mangled_name: name(symbol),
                declaration_span: contract::Span::at(contract::FileId(0)),
                kind,
                type_only: false,
            },
        );
    }
    declaration.runtime_generics.insert(name("first"));
    let pick = contract::MethodSig {
        generics: one(),
        ..method(vec![contract::Param::new("x", var())], var())
    };
    let is_text = contract::MethodSig {
        predicate: predicate(contract::PredicateKind::Guard, contract::Type::String),
        ..method(unknown(), contract::Type::Boolean)
    };
    let maybe = contract::MethodSig {
        optional: true,
        ..method(Vec::new(), contract::Type::Number)
    };
    let interface = contract::TypeKind::Interface {
        call: None,
        construct: None,
        extends: Vec::new(),
        more_indexes: Vec::new(),
        generics: contract::GenericParameters::default(),
        methods: [("pick", pick), ("isText", is_text), ("maybe", maybe)]
            .into_iter()
            .map(|(name, sig)| (name.to_string(), sig))
            .collect(),
        properties: std::collections::BTreeMap::new(),
        index: None,
        dispatch: contract::Dispatch::VTable,
        doc: None,
    };
    let class = contract::TypeKind::Class {
        abstract_class: false,
        generics: one(),
        fields: [(
            "value".to_string(),
            contract::FieldSig {
                private_name: false,
                ty: var(),
                visibility: contract::Visibility::Public,
                readonly: false,
                optional: false,
                method: false,
                over_prototype: false,
                abstract_property: false,
                inherited_from: None,
                doc: None,
            },
        )]
        .into(),
        narrowing_checks: std::collections::BTreeMap::new(),
        methods: std::collections::BTreeMap::new(),
        method_visibility: std::collections::BTreeMap::new(),
        accessors: Vec::new(),
        constructor: vec![contract::Param::new("value", var())],
        constructor_visibility: contract::Visibility::Public,
        statics: std::collections::BTreeMap::new(),
        static_visibility: std::collections::BTreeMap::new(),
        static_fields: std::collections::BTreeMap::new(),
        extends: None,
        implements: Vec::new(),
        doc: None,
        static_accessors: Vec::new(),
    };
    for (symbol, kind) in [("Tool", interface), ("Box", class)] {
        declaration.types.insert(
            symbol.to_string(),
            contract::TypeSymbol {
                name: symbol.to_string(),
                mangled_name: name(symbol),
                declaration_span: contract::Span::at(contract::FileId(0)),
                kind,
                type_only: false,
            },
        );
    }
    declaration
}

#[test]
fn the_generic_and_type_guard_members_of_a_callers_package_compile_and_load() {
    // INT-036: a call of a package's generic function and of its generic
    // class's constructor (a `GenericCall` with the call's type
    // arguments), of its type guard and its assertions (the call's
    // predicate; the reads after it narrowed), of a generic method of
    // its interface (the method's own type arguments), of a type guard
    // and of an optional method of it. The package's functions and
    // values have no implementation here: each script is loaded.
    on_big_stack(|| {
        let engine = Runtime::new();
        let declarations = stdlib();
        let package = generics();
        for statements in [
            "const n: number = 2;\nconst m = g.first(n);\nconst s = g.first<string>(\"a\");",
            "function f(x: unknown): number {\n  if (g.isText(x)) {\n    return x.length;\n  }\n  return 0;\n}",
            "function f(x: unknown): number {\n  g.mustText(x);\n  return x.length;\n}",
            "function f(x: number | undefined): number {\n  g.sure(x);\n  return x + 1;\n}",
            "const b = new g.Box<number>(1);\nconst c = new g.Box(\"a\");\nconst d: g.Box<bigint> = new g.Box(1n);",
            "const n = g.tool.pick(1);\nconst s = g.tool.pick<string>(\"a\");",
            "function f(x: unknown): number {\n  if (g.tool.isText(x)) {\n    return x.length;\n  }\n  return 0;\n}",
            "const n = g.tool.maybe!();",
            // A generic function's refined result sits in the slot of
            // what it refines to: no cast from the erased slot (which did
            // not load, "expected ref but found f64": review round 2).
            "const r = g.refineG<string>();\nconst e = g.eitherG<string>(1);\nconst p = g.presentG(\"a\");",
        ] {
            let source = format!(
                "import * as g from \"@acme/generics\";\n{statements}\nfunction main(): number {{\n  return 0;\n}}\n"
            );
            let run = load_ours_with(&source, &engine, &declarations, &package);
            assert_eq!(
                run,
                Run::Loaded,
                "{statements}\n{}",
                format!("{run:?}").chars().take(900).collect::<String>()
            );
        }
    });
}

#[test]
fn a_refined_declaration_of_a_callers_package_compiles_and_loads() {
    // A declaration typed by a refinement (a value TypeScript reads as
    // `unknown`, or as `number | string`, that the back end keeps as a
    // number): a read of the constant and a call's result have the
    // declaration's own type, so the module's slots agree and it loads.
    // Typed as the refinement's original they did not ("type mismatch:
    // expected (ref null $type), found f64").
    on_big_stack(|| {
        let engine = Runtime::new();
        let declarations = stdlib();
        let refined = |original: contract::Type| contract::Type::Refined {
            original: Box::new(original),
            ty: Box::new(contract::Type::Number),
        };
        let either = contract::Type::union(vec![contract::Type::Number, contract::Type::String]);
        let mut package = contract::PackageDeclaration::with_package(KIT);
        for symbol in [
            value(
                "refined",
                contract::ValueKind::Const {
                    ty: refined(contract::Type::Unknown),
                    doc: None,
                },
            ),
            value(
                "either",
                contract::ValueKind::Const {
                    ty: refined(either),
                    doc: None,
                },
            ),
            value(
                "refine",
                contract::ValueKind::Function {
                    overloads: Vec::new(),
                    generics: contract::GenericParameters::default(),
                    params: Vec::new(),
                    ret: refined(contract::Type::Unknown),
                    type_predicate: None,
                    doc: None,
                },
            ),
        ] {
            package.values.insert(symbol.name.clone(), symbol);
        }
        for statements in [
            "const a = kit.refined;\nconst s = String(a);",
            "const a = kit.refine();\nconst s = String(a);",
            "const a = kit.either;\nconst s = String(a);",
            "const s = String(kit.refined);",
        ] {
            let source = format!(
                "import * as kit from \"@acme/kit\";\n{statements}\nfunction main(): number {{\n  return 0;\n}}\n"
            );
            let run = load_ours_with(&source, &engine, &declarations, &package);
            assert_eq!(run, Run::Loaded, "{statements}");
        }
    });
}

#[test]
fn a_declaration_by_an_alias_reference_compiles_and_loads() {
    // A constant or a function's result that its declaration types by a
    // reference to an alias (`Type::AliasRef`, where upstream's own
    // declarations write the alias out): the back end keeps the value as
    // a reference of no shape, so the read and the call have the
    // declaration's type, the reference, and the module's slots agree.
    // Typed as the alias's own type they did not ("type mismatch:
    // expected (ref null $type), found (ref $type)").
    on_big_stack(|| {
        let engine = Runtime::new();
        let declarations = stdlib();
        let name = |text: &str| mangled(text);
        let reference = |text: &str, args: Vec<contract::Type>| contract::Type::AliasRef {
            mangled: name(text),
            package: contract::Package(KIT.to_string()),
            name: text.to_string(),
            args,
        };
        let field = |ty: contract::Type| contract::ObjectField {
            ty,
            optional: false,
            readonly: false,
            method: false,
        };
        let alias = |text: &str, generics: Vec<&str>, ty: contract::Type| contract::TypeSymbol {
            name: text.to_string(),
            mangled_name: name(text),
            declaration_span: contract::Span::at(contract::FileId(0)),
            kind: contract::TypeKind::Alias {
                generics: contract::GenericParameters::unconstrained(
                    generics.into_iter().map(str::to_string).collect(),
                ),
                ty,
                doc: None,
            },
            type_only: false,
        };
        let mut package = contract::PackageDeclaration::with_package(KIT);
        for symbol in [
            alias("Id", Vec::new(), contract::Type::String),
            alias("Num", Vec::new(), contract::Type::Number),
            alias("Flag", Vec::new(), contract::Type::Boolean),
            alias("NumAlias", Vec::new(), reference("Num", Vec::new())),
            alias(
                "Handler",
                Vec::new(),
                contract::Type::Function {
                    generics: contract::GenericParameters::default(),
                    params: vec![contract::Type::Number],
                    optional: 0,
                    ret: Box::new(contract::Type::Number),
                    predicate: None,
                    has_rest: false,
                },
            ),
            alias(
                "Dir",
                Vec::new(),
                contract::Type::union(vec![
                    contract::Type::NumberLiteral(contract::types::LiteralF64(1.0)),
                    contract::Type::NumberLiteral(contract::types::LiteralF64(2.0)),
                ]),
            ),
            contract::TypeSymbol {
                name: "Level".to_string(),
                mangled_name: name("Level"),
                declaration_span: contract::Span::at(contract::FileId(0)),
                kind: contract::TypeKind::NumberEnum {
                    variants: vec![("Low".to_string(), 0.0), ("High".to_string(), 5.0)],
                    doc: None,
                },
                type_only: false,
            },
            alias(
                "Strs",
                Vec::new(),
                contract::Type::Array(Box::new(contract::Type::String)),
            ),
            alias(
                "StrOrNum",
                Vec::new(),
                contract::Type::union(vec![contract::Type::String, contract::Type::Number]),
            ),
            alias(
                "List",
                Vec::new(),
                contract::Type::Object {
                    more_indexes: Vec::new(),
                    fields: [
                        ("value".to_string(), field(contract::Type::Number)),
                        (
                            "next".to_string(),
                            field(contract::Type::union(vec![
                                reference("List", Vec::new()),
                                contract::Type::Null,
                            ])),
                        ),
                    ]
                    .into(),
                    index: None,
                },
            ),
            alias(
                "Pair",
                vec!["T"],
                contract::Type::Object {
                    more_indexes: Vec::new(),
                    fields: [
                        (
                            "first".to_string(),
                            field(contract::Type::TypeVar("T".to_string())),
                        ),
                        (
                            "second".to_string(),
                            field(contract::Type::TypeVar("T".to_string())),
                        ),
                    ]
                    .into(),
                    index: None,
                },
            ),
        ] {
            package.types.insert(symbol.name.clone(), symbol);
        }
        let constant = |ty: contract::Type| contract::ValueKind::Const { ty, doc: None };
        let returning = |ret: contract::Type| contract::ValueKind::Function {
            overloads: Vec::new(),
            generics: contract::GenericParameters::default(),
            params: Vec::new(),
            ret,
            type_predicate: None,
            doc: None,
        };
        for symbol in [
            value("aka", constant(reference("Id", Vec::new()))),
            value("listBare", constant(reference("List", Vec::new()))),
            value("either", constant(reference("StrOrNum", Vec::new()))),
            value(
                "pairBare",
                constant(reference("Pair", vec![contract::Type::Number])),
            ),
            value("num", constant(reference("Num", Vec::new()))),
            value("flag", constant(reference("Flag", Vec::new()))),
            value("dir", constant(reference("Dir", Vec::new()))),
            value("numAlias", constant(reference("NumAlias", Vec::new()))),
            value("handler", constant(reference("Handler", Vec::new()))),
            value("strs", constant(reference("Strs", Vec::new()))),
            value("mkId", returning(reference("Id", Vec::new()))),
            value("mkNum", returning(reference("Num", Vec::new()))),
            value("mkList", returning(reference("List", Vec::new()))),
            value("mkEither", returning(reference("StrOrNum", Vec::new()))),
        ] {
            package.values.insert(symbol.name.clone(), symbol);
        }
        for statements in [
            "const r: string = kit.aka;",
            "const l = kit.listBare;",
            "const e = kit.either;\nconst s = String(e);",
            "const p = kit.pairBare;",
            "const s = kit.mkId();",
            "const l = kit.mkList();",
            "const s = String(kit.mkEither());",
            "function show(l: kit.List | null): string {\n  return String(l);\n}\nconst s = show(kit.listBare);",
        ] {
            let source = format!(
                "import * as kit from \"@acme/kit\";\n{statements}\nfunction main(): number {{\n  return 0;\n}}\n"
            );
            let run = load_ours_with(&source, &engine, &declarations, &package);
            assert_eq!(run, Run::Loaded, "{statements}");
        }
        // A member called on such a value where it is read, and an
        // operator on it: TypeScript reads the value as the alias's type.
        // Until `b13b1727` the back end emitted the receiver or the operand
        // as the reference it keeps (row `alias-reference-value`,
        // SUB-2273); each case loads since, and one the ledger listed
        // again would be held to its recorded failure.
        let ledger = Ledger::read();
        let mut failures = Vec::new();
        for (name, statements) in ALIAS_USES {
            let source = format!(
                "import * as kit from \"@acme/kit\";\n{statements}\nfunction main(): number {{\n  return 0;\n}}\n"
            );
            let run = load_ours_with(&source, &engine, &declarations, &package);
            if let Err(failure) = ledger.hold(&format!("callers/{name}"), &run, run == Run::Loaded)
            {
                failures.push(format!("{name}: {failure}"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n\n"));
    });
}

/// The uses of a value that its declaration types by a reference to an
/// alias (`a_declaration_by_an_alias_reference_compiles_and_loads`),
/// each of which TypeScript accepts.
const ALIAS_USES: [(&str, &str); 35] = [
    (
        "a property of a value kept as an alias reference",
        "const n = kit.aka.length;",
    ),
    (
        "a method of a local of an alias reference's value",
        "const a = kit.aka;\nconst u = a.toUpperCase();",
    ),
    (
        "an operator on a local of an alias reference's value",
        "const x = kit.num;\nconst y = x + 1;",
    ),
    (
        "a method of a string kept as an alias reference",
        "const u = kit.aka.toUpperCase();",
    ),
    (
        "a method of a result kept as an alias reference",
        "const u = kit.mkId().toUpperCase();",
    ),
    (
        "a method of an array kept as an alias reference",
        "const j = kit.strs.join(\",\");",
    ),
    (
        "a method of a number kept as an alias reference",
        "const s = kit.num.toFixed(1);",
    ),
    (
        "arithmetic on a number kept as an alias reference",
        "const y = kit.num + 1;",
    ),
    (
        "arithmetic on a result kept as an alias reference",
        "const y = kit.mkNum() * 2;",
    ),
    (
        "a negation of a number kept as an alias reference",
        "const y = -kit.num;",
    ),
    (
        "an equality of a number kept as an alias reference",
        "const b = kit.num === 1;",
    ),
    (
        "an equality of a string kept as an alias reference",
        "const b = kit.aka === \"x\";",
    ),
    (
        "a comparison of a number kept as an alias reference",
        "const t = kit.num < 3;",
    ),
    (
        "a comparison of two values kept as alias references",
        "const t = kit.mkNum() < kit.num;",
    ),
    (
        "a remainder assignment of a number kept as an alias reference",
        "let x: number = 7;\nx %= kit.num;",
    ),
    (
        "a condition of a boolean kept as an alias reference",
        "if (kit.flag) {\n  console.log(\"y\");\n}",
    ),
    (
        "a loop's condition of a boolean kept as an alias reference",
        "function spin(): number {\n  while (kit.flag) {\n    return 1;\n  }\n  return 0;\n}",
    ),
    (
        "a global of a boolean kept as an alias reference",
        "const f = kit.flag;",
    ),
    (
        "a global declared boolean of a boolean kept as an alias reference",
        "const f: boolean = kit.flag;",
    ),
    (
        "a local of a boolean kept as an alias reference",
        "function g(): number {\n  const f = kit.flag;\n  if (f) {\n    return 1;\n  }\n  return 0;\n}",
    ),
    (
        "an assignment of a boolean kept as an alias reference",
        "let b = true;\nb = kit.flag;",
    ),
    (
        "an argument of a boolean kept as an alias reference",
        "function h(b: boolean): boolean {\n  return b;\n}\nconst n = h(kit.flag);",
    ),
    (
        "a result of a boolean kept as an alias reference",
        "function g(): boolean {\n  return kit.flag;\n}",
    ),
    (
        "arithmetic on a union alias of number literals",
        "function f(d: kit.Dir): number {\n  return d + 1;\n}",
    ),
    (
        "a negation of a union alias of number literals",
        "function f(d: kit.Dir): number {\n  return -d;\n}",
    ),
    (
        "a remainder assignment of a union alias of number literals",
        "function f(d: kit.Dir): number {\n  let x: number = 5;\n  x %= d;\n  return x;\n}",
    ),
    (
        "arithmetic on a value kept as a union alias reference",
        "const y = kit.dir + 1;",
    ),
    (
        "arithmetic on a number enum",
        "function f(l: kit.Level): number {\n  return l + 1;\n}",
    ),
    (
        "a negation of a number enum",
        "function f(l: kit.Level): number {\n  return -l;\n}",
    ),
    (
        "a comparison of a number enum",
        "function f(l: kit.Level): number {\n  if (l < 3) {\n    return 1;\n  }\n  return 0;\n}",
    ),
    (
        "a comparison of a string kept as an alias reference",
        "const t = kit.aka < \"x\";",
    ),
    (
        "arithmetic on a value kept as a reference to an alias of an alias",
        "const y = kit.numAlias + 1;",
    ),
    (
        "a call of a value of an alias of a function type",
        "function f(h: kit.Handler): number {\n  return h(1);\n}",
    ),
    (
        "a call of a function kept as an alias reference",
        "function f(): number {\n  const h = kit.handler;\n  return h(1);\n}",
    ),
    (
        "an equality of a number enum",
        "function f(l: kit.Level): number {\n  if (l === 5) {\n    return 1;\n  }\n  return 0;\n}",
    ),
];

#[test]
fn a_script_that_does_not_parse_is_our_refusal() {
    // The harness never takes a script our front end rejects for one the
    // back end loaded.
    on_big_stack(|| {
        let engine = Runtime::new();
        let declarations = stdlib();
        let run = load_ours_with(
            "import * as kit from \"@acme/kit\";\nconst n = kit.levelOf(kit.tool) +;\nfunction main(): number {\n  return 0;\n}\n",
            &engine,
            &declarations,
            &kit(),
        );
        assert!(matches!(run, Run::Refused(_)), "{run:?}");
    });
}

const DEFAULTS: &str = "@acme/defaults";

fn defaults_name(name: &str) -> contract::MangledName {
    contract::mangle::package_symbol(DEFAULTS, name)
}

/// `@acme/defaults` (INT-037): functions whose parameter's default is an
/// empty array (`list`), an empty object (`configure`), an enum member
/// (`level`, of `Level`) and a constant (`limit`, `LIMIT`); and an empty
/// array of a generic function's slot that names its type parameter
/// (`collect<T>(xs: T[] = [])`, INT-050); and a rest parameter of a type
/// parameter's type (`gather<T extends unknown[]>(...xs: T)`, INT-050).
fn defaults() -> contract::PackageDeclaration {
    let mut declaration = contract::PackageDeclaration::with_package(DEFAULTS);
    let value_of = |name: &str, kind: contract::ValueKind| contract::ValueSymbol {
        name: name.to_string(),
        mangled_name: defaults_name(name),
        declaration_span: contract::Span::at(contract::FileId(0)),
        kind,
        type_only: false,
    };
    let level = contract::Type::NumberEnum {
        mangled: defaults_name("Level"),
        package: contract::Package(DEFAULTS.to_string()),
        name: "Level".to_string(),
        member: None,
    };
    let options = contract::Type::Object {
        fields: [(
            "verbose".to_string(),
            contract::ObjectField {
                ty: contract::Type::Boolean,
                optional: true,
                readonly: false,
                method: false,
            },
        )]
        .into_iter()
        .collect(),
        index: None,
        more_indexes: Vec::new(),
    };
    let entries = [
        (
            "list",
            function(vec![contract::Param::with_default(
                "xs",
                contract::Type::Array(Box::new(contract::Type::Number)),
                contract::DefaultValue::EmptyArray,
            )]),
        ),
        (
            "configure",
            function(vec![contract::Param::with_default(
                "o",
                options,
                contract::DefaultValue::EmptyObject,
            )]),
        ),
        (
            "level",
            function(vec![contract::Param::with_default(
                "l",
                level,
                contract::DefaultValue::EnumVariant {
                    enum_mangled: defaults_name("Level"),
                    variant: "High".to_string(),
                    value: contract::EnumVariantValue::Number(5.0),
                },
            )]),
        ),
        (
            "limit",
            function(vec![contract::Param::with_default(
                "n",
                contract::Type::Number,
                contract::DefaultValue::GlobalConst(defaults_name("LIMIT")),
            )]),
        ),
        (
            "collect",
            contract::ValueKind::Function {
                overloads: Vec::new(),
                generics: contract::GenericParameters::unconstrained(vec!["T".to_string()]),
                params: vec![contract::Param::with_default(
                    "xs",
                    contract::Type::Array(Box::new(contract::Type::TypeVar("T".to_string()))),
                    contract::DefaultValue::EmptyArray,
                )],
                ret: contract::Type::Number,
                type_predicate: None,
                doc: None,
            },
        ),
        (
            "gather",
            contract::ValueKind::Function {
                overloads: Vec::new(),
                generics: contract::GenericParameters {
                    names: vec!["T".to_string()],
                    constraints: Box::new(
                        [(
                            "T".to_string(),
                            contract::Type::Array(Box::new(contract::Type::Unknown)),
                        )]
                        .into_iter()
                        .collect(),
                    ),
                    defaults: Box::default(),
                },
                params: vec![contract::Param {
                    name: "xs".to_string(),
                    ty: contract::Type::TypeVar("T".to_string()),
                    optional: false,
                    rest: true,
                    default: None,
                }],
                ret: contract::Type::Number,
                type_predicate: None,
                doc: None,
            },
        ),
        (
            "pack",
            contract::ValueKind::Function {
                overloads: Vec::new(),
                generics: contract::GenericParameters::unconstrained(vec!["T".to_string()]),
                params: vec![contract::Param {
                    name: "xs".to_string(),
                    ty: contract::Type::Array(Box::new(contract::Type::TypeVar("T".to_string()))),
                    optional: false,
                    rest: true,
                    default: None,
                }],
                ret: contract::Type::Number,
                type_predicate: None,
                doc: None,
            },
        ),
        (
            "tagged",
            contract::ValueKind::Function {
                overloads: Vec::new(),
                generics: contract::GenericParameters::unconstrained(vec!["T".to_string()]),
                params: vec![contract::Param {
                    name: "xs".to_string(),
                    ty: contract::Type::union(
                        ["a", "b"]
                            .into_iter()
                            .map(|tag| {
                                contract::Type::Tuple(contract::TupleType {
                                    variadic: None,
                                    elements: vec![
                                        contract::Type::StringLiteral(tag.to_string()),
                                        contract::Type::TypeVar("T".to_string()),
                                    ],
                                    optional: 0,
                                })
                            })
                            .collect(),
                    ),
                    optional: false,
                    rest: true,
                    default: None,
                }],
                ret: contract::Type::Number,
                type_predicate: None,
                doc: None,
            },
        ),
        (
            "LIMIT",
            contract::ValueKind::Const {
                ty: contract::Type::Number,
                doc: None,
            },
        ),
    ];
    declaration.values.extend(
        entries
            .into_iter()
            .map(|(name, kind)| (name.to_string(), value_of(name, kind))),
    );
    declaration.types.extend([(
        "Level".to_string(),
        contract::TypeSymbol {
            name: "Level".to_string(),
            mangled_name: defaults_name("Level"),
            declaration_span: contract::Span::at(contract::FileId(0)),
            kind: contract::TypeKind::NumberEnum {
                variants: vec![("Low".to_string(), 0.0), ("High".to_string(), 5.0)],
                doc: None,
            },
            type_only: false,
        },
    )]);
    declaration
}

#[test]
fn a_callers_defaults_are_spliced_and_load() {
    // A call that leaves out an argument whose default is no literal
    // passes the default (INT-037): `[]`, `{}`, the enum member, the
    // constant's read; a generic function's `[]` of its slot `T[]`, at
    // the type argument TypeScript infers or the call writes (INT-050).
    // The engine compiles the tree and loads its module.
    on_big_stack(|| {
        let engine = Runtime::new();
        let declarations = stdlib();
        let package = defaults();
        for call in [
            "d.list()",
            "d.configure()",
            "d.level()",
            "d.limit()",
            "d.collect()",
            "d.collect<string>()",
            "d.gather(1, \"a\")",
            "d.gather()",
            "d.gather(...[1, 2])",
            // A generic function's rest of an array or of a union of
            // tuples, packed at the instance (I-411's route, INT-074):
            // arguments of one member, and of no one member viewed as the
            // union.
            "d.pack(1, 2)",
            "d.pack()",
            "d.tagged(\"a\", 1)",
            "d.tagged(k, 1)",
        ] {
            let source = format!(
                "import * as d from \"@acme/defaults\";\nconst k: \"a\" | \"b\" = Math.random() < 2 ? \"a\" : \"b\";\nfunction main(): number {{\n  return {call};\n}}\n"
            );
            let run = load_ours_with(&source, &engine, &declarations, &package);
            assert_eq!(run, Run::Loaded, "{call}");
        }
    });
}

const PROTO: &str = "@acme/proto";

/// `@acme/proto` (INT-070): a class `Base` with a method `m`, a subclass
/// `Over` whose field `m` is over it (CD-022's `over_prototype`), and an
/// abstract class `Shape` of an abstract property `area` (CD-023).
fn proto() -> contract::PackageDeclaration {
    let name = |name: &str| contract::mangle::package_symbol(PROTO, name);
    let field = |ty: contract::Type| contract::FieldSig {
        private_name: false,
        ty,
        visibility: contract::Visibility::Public,
        readonly: false,
        optional: false,
        method: false,
        over_prototype: false,
        abstract_property: false,
        inherited_from: None,
        doc: None,
    };
    let number_fn = contract::Type::Function {
        generics: contract::GenericParameters::default(),
        params: Vec::new(),
        optional: 0,
        ret: Box::new(contract::Type::Number),
        predicate: None,
        has_rest: false,
    };
    let class = |fields: Vec<(&str, contract::FieldSig)>,
                 methods: Vec<(&str, contract::MethodSig)>,
                 extends: Option<&str>| contract::TypeKind::Class {
        abstract_class: false,
        generics: contract::GenericParameters::default(),
        fields: fields
            .into_iter()
            .map(|(field, sig)| (field.to_string(), sig))
            .collect(),
        narrowing_checks: std::collections::BTreeMap::new(),
        methods: methods
            .into_iter()
            .map(|(method, sig)| (method.to_string(), sig))
            .collect(),
        method_visibility: std::collections::BTreeMap::new(),
        accessors: Vec::new(),
        constructor: Vec::new(),
        constructor_visibility: contract::Visibility::Public,
        statics: std::collections::BTreeMap::new(),
        static_visibility: std::collections::BTreeMap::new(),
        static_fields: std::collections::BTreeMap::new(),
        extends: extends.map(|base| contract::ClassExtends::plain(name(base))),
        implements: Vec::new(),
        doc: None,
        static_accessors: Vec::new(),
    };
    let mut declaration = contract::PackageDeclaration::with_package(PROTO);
    for (symbol, kind) in [
        (
            "Base",
            class(
                vec![("n", field(contract::Type::Number))],
                vec![("m", method(Vec::new(), contract::Type::Number))],
                None,
            ),
        ),
        (
            "Over",
            class(
                vec![(
                    "m",
                    contract::FieldSig {
                        over_prototype: true,
                        ..field(number_fn)
                    },
                )],
                Vec::new(),
                Some("Base"),
            ),
        ),
        (
            "Shape",
            class(
                vec![(
                    "area",
                    contract::FieldSig {
                        abstract_property: true,
                        ..field(contract::Type::Number)
                    },
                )],
                Vec::new(),
                None,
            ),
        ),
    ] {
        declaration.types.insert(
            symbol.to_string(),
            contract::TypeSymbol {
                name: symbol.to_string(),
                mangled_name: name(symbol),
                declaration_span: contract::Span::at(contract::FileId(0)),
                kind,
                type_only: false,
            },
        );
    }
    declaration
}

#[test]
fn a_callers_class_of_an_abstract_property_or_a_field_over_a_method_compiles_and_loads() {
    // A caller's abstract property (rendered `abstract`, its class
    // `abstract`: CD-023) and field over a method (CD-022), read and
    // called through the caller's classes (INT-070). (A script's class
    // that extends a caller's is refused before INT-070: "the base `B` of
    // the class `C`, which names no class".)
    on_big_stack(|| {
        let engine = Runtime::new();
        let declarations = stdlib();
        let package = proto();
        for statements in [
            "function area(s: Shape): number {\n  return s.area;\n}",
            "function call(o: Over, b: Base): number {\n  return o.m() + b.m() + o.n;\n}",
        ] {
            let source = format!(
                "import {{ Base, Over, Shape }} from \"@acme/proto\";\n{statements}\nfunction main(): number {{\n  return 0;\n}}\n"
            );
            let run = load_ours_with(&source, &engine, &declarations, &package);
            assert_eq!(run, Run::Loaded, "{statements}");
        }
    });
}

#[test]
fn a_refinement_in_a_generic_declaration_or_an_interface_member_compiles_and_loads() {
    // I-111 (INT-133, D-752): a refinement of a type no parameter is
    // (`unknown` kept as a number) where the declaration also names a type
    // parameter, and in an interface's property and methods, of a generic
    // interface too; and a refinement of a type parameter by a primitive.
    // Each read and call has its declaration's slot, so the module loads.
    on_big_stack(|| {
        let engine = Runtime::new();
        let declarations = stdlib();
        let refined = |original: contract::Type, ty: contract::Type| contract::Type::Refined {
            original: Box::new(original),
            ty: Box::new(ty),
        };
        let unknown_number = || refined(contract::Type::Unknown, contract::Type::Number);
        let var = || contract::Type::TypeVar("T".to_string());
        let one = || contract::GenericParameters::unconstrained(vec!["T".to_string()]);
        let generic_function = |ret| contract::ValueKind::Function {
            overloads: Vec::new(),
            generics: one(),
            params: vec![contract::Param::new("x", var())],
            ret,
            type_predicate: None,
            doc: None,
        };
        let mut plain = interface("I", &[("v", unknown_number())]);
        if let contract::TypeKind::Interface { methods, .. } = &mut plain.kind {
            methods.insert("m".to_string(), method(Vec::new(), unknown_number()));
            methods.insert(
                "g".to_string(),
                contract::MethodSig {
                    generics: one(),
                    ..method(vec![contract::Param::new("x", var())], unknown_number())
                },
            );
        }
        let mut generic = interface("J", &[("v", unknown_number()), ("w", var())]);
        if let contract::TypeKind::Interface {
            generics, methods, ..
        } = &mut generic.kind
        {
            *generics = one();
            methods.insert(
                "m".to_string(),
                method(vec![contract::Param::new("x", var())], unknown_number()),
            );
        }
        let mut package = contract::PackageDeclaration::with_package(KIT);
        package.types.insert("I".to_string(), plain);
        package.types.insert("J".to_string(), generic);
        let generic_instance = contract::Type::InterfaceRef {
            mangled: mangled("J"),
            package: contract::Package(KIT.to_string()),
            name: "J".to_string(),
            args: vec![contract::Type::String],
        };
        for symbol in [
            value("h", generic_function(unknown_number())),
            value(
                "k",
                generic_function(refined(var(), contract::Type::Number)),
            ),
            value(
                "i",
                contract::ValueKind::Const {
                    ty: reference("I"),
                    doc: None,
                },
            ),
            value(
                "j",
                contract::ValueKind::Const {
                    ty: generic_instance,
                    doc: None,
                },
            ),
        ] {
            package.values.insert(symbol.name.clone(), symbol);
        }
        let narrowed = |read: &str| {
            format!(
                "function f(): number {{\n  const a = {read};\n  if (typeof a === \"number\") {{\n    return a + 1;\n  }}\n  return 0;\n}}"
            )
        };
        let statements = [
            narrowed("kit.h(1)"),
            narrowed("kit.h<string>(\"x\")"),
            narrowed("kit.i.v"),
            narrowed("kit.i.m()"),
            narrowed("kit.i.g(\"s\")"),
            narrowed("kit.j.v"),
            narrowed("kit.j.m(\"s\")"),
            "function f(): number {\n  return kit.k(1) + 1;\n}".to_string(),
            "const xs: unknown[] = [kit.i.v, kit.j.v, kit.h(2), kit.j.w];".to_string(),
            "const m = kit.i.m;\nconst q = String(m());".to_string(),
        ];
        for statements in statements {
            let source = format!(
                "import * as kit from \"@acme/kit\";\n{statements}\nfunction main(): number {{\n  return 0;\n}}\n"
            );
            let run = load_ours_with(&source, &engine, &declarations, &package);
            assert_eq!(run, Run::Loaded, "{statements}");
        }
    });
}
