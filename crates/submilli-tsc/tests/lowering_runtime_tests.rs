//! The runtime tests, the class tables and the shapes of the types the
//! type lowering produces (INT-005), the values that satisfy an interface
//! beside an object (its carriers, decided by TypeScript's assignability),
//! the limits of a type and of the tables, and what INT-014 left to the
//! type lowering: a rest parameter of named element types, a method of a
//! generic interface, `JSON.stringify`'s replacer and indent, and a member
//! through a bound that is itself a type parameter.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use common::runtime;
use common::{typecheck_checked, typecheck_to_typed_ast};
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::typed_ast::{
    FieldNarrowingTest, GenericArgument, InstanceTypeContext, InterfaceCarrier,
    InterfaceNarrowingTest, Intrinsic, TypedArrayElement, TypedExpr, TypedExprKind,
};
use submilli_front_end::types::LiteralF64;
use submilli_front_end::{
    ClassExtends, Diagnostic, Dispatch, ExprId, FieldSig, FileId, GenericParameters, MangledName,
    MethodSig, ObjectField, Package, PackageDeclaration, Param, PropertySig, Shape, Span, Type,
    TypeKind, TypeSymbol, TypedAst, ValueKind, ValueSymbol, Visibility, mangle,
};
use submilli_tsc::Features;
use submilli_tsc::SyntaxTree;
use submilli_tsc::typechecker::infer::infer_with_features;

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The typed AST and the diagnostics of the script `source` inferred with
/// the runtime's declarations and `extra`.
fn inferred_with(source: &str, extra: &[PackageDeclaration]) -> (TypedAst, Vec<Diagnostic>) {
    try_inferred_with(source, extra).unwrap_or_else(|failure| panic!("{source}\n{failure:?}"))
}

fn try_inferred_with(
    source: &str,
    extra: &[PackageDeclaration],
) -> Result<(TypedAst, Vec<Diagnostic>), CompilerFailure> {
    let (tree, diagnostics) = SyntaxTree::parse(source, FILE).unwrap();
    assert_eq!(diagnostics, []);
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain(extra.iter().cloned()).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    match infer_with_features(Features::ALL, source, "main", &tree, &refs, &[]) {
        Ok(inferred) => Ok(inferred),
        Err(error) => Err(error
            .fatal
            .unwrap_or_else(|| panic!("{:?}", error.diagnostics))),
    }
}

/// The typed AST of `source` over `extra`, which must lower.
fn lowered_with(source: &str, extra: &[PackageDeclaration]) -> TypedAst {
    let (typed_ast, diagnostics) = inferred_with(source, extra);
    assert_eq!(diagnostics, [], "{source}");
    typed_ast
}

/// The limit `source` fails with.
fn limit_of(source: &str) -> String {
    match typecheck_checked(source, FILE).unwrap_err().fatal {
        Some(CompilerFailure::Limit { message, .. }) => message,
        other => panic!("{other:?}"),
    }
}

/// Every expression of `typed_ast`, in the order it was pushed.
fn expressions(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| {
            typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap()
        })
        .collect()
}

/// The one expression of `typed_ast` that `pick` takes.
fn only<'t, T>(typed_ast: &'t TypedAst, pick: impl Fn(&'t TypedExpr) -> Option<T>) -> T {
    let mut found: Vec<T> = expressions(typed_ast)
        .into_iter()
        .filter_map(pick)
        .collect();
    assert_eq!(found.len(), 1, "{:#?}", expressions(typed_ast));
    found.remove(0)
}

fn array_of(element: Type) -> Type {
    Type::Array(Box::new(element))
}

fn field(ty: Type) -> ObjectField {
    ObjectField {
        ty,
        optional: false,
        readonly: false,
        method: false,
    }
}

fn object(fields: Vec<(&str, ObjectField)>) -> Type {
    Type::Object {
        more_indexes: Vec::new(),
        fields: fields
            .into_iter()
            .map(|(name, field)| (name.to_string(), field))
            .collect(),
        index: None,
    }
}

fn function(params: Vec<Type>, ret: Type) -> Type {
    Type::Function {
        generics: GenericParameters::default(),
        params,
        optional: 0,
        ret: Box::new(ret),
        predicate: None,
        has_rest: false,
    }
}

fn prelude_interface(name: &str, args: Vec<Type>) -> Type {
    Type::InterfaceRef {
        mangled: mangle::prelude(name),
        package: Package::prelude(),
        name: name.to_string(),
        args,
    }
}

fn prelude_class(name: &str) -> Type {
    Type::ClassRef {
        mangled: mangle::prelude(name),
        package: Package::prelude(),
        name: name.to_string(),
        args: Vec::new(),
    }
}

fn shape(ty: &Type) -> FieldNarrowingTest {
    FieldNarrowingTest::Shape(ty.clone())
}

/// The runtime test of the interface `reference` in `typed_ast`.
fn interface_test<'t>(typed_ast: &'t TypedAst, reference: &Type) -> &'t InterfaceNarrowingTest {
    match typed_ast.runtime_type_tests.get(reference) {
        Some(FieldNarrowingTest::Interface(test)) => test,
        other => panic!("{reference}: {other:#?}"),
    }
}

// ---------------------------------------------------------------------
// A caller's package of interfaces, enums, aliases and classes
// ---------------------------------------------------------------------

const KIT: &str = "@acme/kit";

fn kit_name(name: &str) -> MangledName {
    mangle::package_symbol(KIT, name)
}

fn type_symbol(name: &str, kind: TypeKind) -> (String, TypeSymbol) {
    (
        name.to_string(),
        TypeSymbol {
            name: name.to_string(),
            mangled_name: kit_name(name),
            declaration_span: Span::at(FileId(0)),
            kind,
            type_only: false,
        },
    )
}

fn method(params: Vec<Param>, ret: Type) -> MethodSig {
    MethodSig {
        abstract_member: false,
        private_name: false,
        overloads: Vec::new(),
        optional: false,
        generics: GenericParameters::default(),
        params,
        ret,
        predicate: None,
        inherited_from: None,
        reads_this: false,
        doc: None,
    }
}

fn property(ty: Type, optional: bool) -> PropertySig {
    PropertySig {
        ty,
        readonly: false,
        optional,
        intrinsic: false,
        doc: None,
    }
}

/// An interface of `@acme/kit`, dispatched through a vtable.
fn interface(
    name: &str,
    generics: Vec<&str>,
    methods: Vec<(&str, MethodSig)>,
    properties: Vec<(&str, PropertySig)>,
) -> (String, TypeSymbol) {
    type_symbol(
        name,
        TypeKind::Interface {
            call: None,
            construct: None,
            extends: Vec::new(),
            more_indexes: Vec::new(),
            generics: GenericParameters::unconstrained(
                generics.into_iter().map(str::to_string).collect(),
            ),
            methods: methods
                .into_iter()
                .map(|(name, sig)| (name.to_string(), sig))
                .collect(),
            properties: properties
                .into_iter()
                .map(|(name, property)| (name.to_string(), property))
                .collect(),
            index: None,
            dispatch: Dispatch::VTable,
            doc: None,
        },
    )
}

fn kit_ref(name: &str, args: Vec<Type>) -> Type {
    Type::InterfaceRef {
        mangled: kit_name(name),
        package: Package(KIT.to_string()),
        name: name.to_string(),
        args,
    }
}

fn class_ref(name: &str, args: Vec<Type>) -> Type {
    Type::ClassRef {
        mangled: kit_name(name),
        package: Package(KIT.to_string()),
        name: name.to_string(),
        args,
    }
}

fn class_field(ty: Type) -> FieldSig {
    FieldSig {
        private_name: false,
        ty,
        visibility: Visibility::Public,
        readonly: false,
        optional: false,
        method: false,
        over_prototype: false,
        abstract_property: false,
        inherited_from: None,
        doc: None,
    }
}

fn class(
    name: &str,
    generics: Vec<&str>,
    fields: Vec<(&str, Type)>,
    extends: Option<ClassExtends>,
) -> (String, TypeSymbol) {
    type_symbol(
        name,
        TypeKind::Class {
            abstract_class: false,
            generics: GenericParameters::unconstrained(
                generics.into_iter().map(str::to_string).collect(),
            ),
            fields: fields
                .into_iter()
                .map(|(name, ty)| (name.to_string(), class_field(ty)))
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
            extends,
            implements: Vec::new(),
            doc: None,
            static_accessors: Vec::new(),
        },
    )
}

fn constant(name: &str, ty: Type) -> (String, ValueSymbol) {
    (
        name.to_string(),
        ValueSymbol {
            name: name.to_string(),
            mangled_name: kit_name(name),
            declaration_span: Span::at(FileId(0)),
            kind: ValueKind::Const { ty, doc: None },
            type_only: false,
        },
    )
}

fn var(name: &str) -> Type {
    Type::TypeVar(name.to_string())
}

/// `@acme/kit`: interfaces that a primitive or a collection satisfies or
/// does not, a generic one, two that name each other, enums, a recursive
/// alias and classes, with a constant of each, so that a script has values
/// of them.
fn kit() -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package(KIT);
    declaration.types.extend(kit_interfaces());
    declaration.types.extend(kit_other_types());
    declaration.values.extend(kit_values());
    declaration
}

/// `Printable`: a member that every value has, from `Object`.
fn printable_interface() -> (String, TypeSymbol) {
    interface(
        "Printable",
        Vec::new(),
        vec![("toString", method(Vec::new(), Type::String))],
        Vec::new(),
    )
}

/// `Grows<T>`: a member typed by an alias that names itself at an array of
/// its argument, beside a member an array has.
fn grows_interface() -> (String, TypeSymbol) {
    interface(
        "Grows",
        vec!["T"],
        vec![(
            "at",
            method(vec![Param::new("index", Type::Number)], Type::Unknown),
        )],
        vec![(
            "grow",
            property(
                Type::AliasRef {
                    mangled: kit_name("Grow"),
                    package: Package(KIT.to_string()),
                    name: "Grow".to_string(),
                    args: vec![Type::String],
                },
                true,
            ),
        )],
    )
}

/// `Wraps`: `at` gives a string, and two members are of one alias at two
/// string literal types, each of which an array's element may be.
fn wraps_interface() -> (String, TypeSymbol) {
    let wrap = |of: &str| Type::AliasRef {
        mangled: kit_name("Wrap"),
        package: Package(KIT.to_string()),
        name: "Wrap".to_string(),
        args: vec![Type::StringLiteral(of.to_string())],
    };
    interface(
        "Wraps",
        Vec::new(),
        vec![(
            "at",
            method(
                vec![Param::new("index", Type::Number)],
                Type::union(vec![Type::String, Type::Undefined]),
            ),
        )],
        vec![
            ("first", property(wrap("a"), true)),
            ("second", property(wrap("b"), true)),
        ],
    )
}

/// `Loose`: a required member a string has, with an optional property
/// and an optional method that nothing has.
fn loose_interface() -> (String, TypeSymbol) {
    interface(
        "Loose",
        Vec::new(),
        vec![(
            "extra",
            MethodSig {
                optional: true,
                ..method(Vec::new(), Type::Number)
            },
        )],
        vec![
            ("length", property(Type::Number, false)),
            ("more", property(Type::Number, true)),
        ],
    )
}

/// The interfaces of `@acme/kit`.
fn kit_interfaces() -> Vec<(String, TypeSymbol)> {
    let maybe_string = Type::union(vec![Type::String, Type::Undefined]);
    vec![
        // A required member no carrier's interface has.
        interface(
            "Tool",
            Vec::new(),
            vec![(
                "run",
                method(vec![Param::new("n", Type::Number)], Type::Number),
            )],
            vec![("level", property(Type::Number, false))],
        ),
        // `length`, which a string, an array and a byte array have.
        interface(
            "Sized",
            Vec::new(),
            Vec::new(),
            vec![("length", property(Type::Number, false))],
        ),
        // `at`, which an array has by its element type.
        interface(
            "Named",
            Vec::new(),
            vec![(
                "at",
                method(vec![Param::new("index", Type::Number)], maybe_string),
            )],
            Vec::new(),
        ),
        // `toFixed`, which a number has.
        interface(
            "Fixed",
            Vec::new(),
            vec![(
                "toFixed",
                method(vec![Param::optional("digits", Type::Number)], Type::String),
            )],
            Vec::new(),
        ),
        // Every member optional: one a string has, and one nothing has.
        interface(
            "Opt",
            Vec::new(),
            Vec::new(),
            vec![("length", property(Type::Number, true))],
        ),
        interface(
            "Hint",
            Vec::new(),
            Vec::new(),
            vec![("hint", property(Type::String, true))],
        ),
        loose_interface(),
        printable_interface(),
        grows_interface(),
        wraps_interface(),
        // A generic interface, and one whose member names another.
        interface(
            "Box",
            vec!["T"],
            vec![("get", method(Vec::new(), var("T")))],
            vec![("held", property(var("T"), false))],
        ),
        interface(
            "Pair",
            Vec::new(),
            Vec::new(),
            vec![
                ("tool", property(kit_ref("Tool", Vec::new()), false)),
                ("sized", property(kit_ref("Sized", Vec::new()), true)),
            ],
        ),
        // Two interfaces that name each other.
        interface(
            "Even",
            Vec::new(),
            Vec::new(),
            vec![("odd", property(kit_ref("Odd", Vec::new()), true))],
        ),
        interface(
            "Odd",
            Vec::new(),
            Vec::new(),
            vec![("even", property(kit_ref("Even", Vec::new()), false))],
        ),
        // An interface that holds itself at another type argument.
        interface(
            "Nest",
            vec!["T"],
            Vec::new(),
            vec![
                ("value", property(var("T"), false)),
                (
                    "inner",
                    property(kit_ref("Nest", vec![array_of(var("T"))]), true),
                ),
            ],
        ),
    ]
}

/// The enums, the alias and the classes of `@acme/kit`.
fn kit_other_types() -> Vec<(String, TypeSymbol)> {
    vec![
        type_symbol(
            "Level",
            TypeKind::NumberEnum {
                variants: vec![
                    ("Low".to_string(), 0.0),
                    ("Mid".to_string(), 1.0),
                    ("High".to_string(), 5.0),
                ],
                doc: None,
            },
        ),
        type_symbol(
            "Kind",
            TypeKind::StringEnum {
                variants: vec![
                    ("A".to_string(), "a".to_string()),
                    ("B".to_string(), "b".to_string()),
                ],
                doc: None,
            },
        ),
        type_symbol(
            "List",
            TypeKind::Alias {
                generics: GenericParameters::default(),
                ty: object(vec![
                    ("value", field(Type::Number)),
                    (
                        "next",
                        field(Type::union(vec![
                            Type::AliasRef {
                                mangled: kit_name("List"),
                                package: Package(KIT.to_string()),
                                name: "List".to_string(),
                                args: Vec::new(),
                            },
                            Type::Null,
                        ])),
                    ),
                ]),
                doc: None,
            },
        ),
        // An alias of an object type of its argument.
        type_symbol(
            "Wrap",
            TypeKind::Alias {
                generics: GenericParameters::unconstrained(vec!["T".to_string()]),
                ty: object(vec![("value", field(var("T")))]),
                doc: None,
            },
        ),
        // An alias that names itself at an array of its argument.
        type_symbol(
            "Grow",
            TypeKind::Alias {
                generics: GenericParameters::unconstrained(vec!["T".to_string()]),
                ty: object(vec![
                    ("value", field(var("T"))),
                    (
                        "next",
                        field(Type::union(vec![
                            Type::AliasRef {
                                mangled: kit_name("Grow"),
                                package: Package(KIT.to_string()),
                                name: "Grow".to_string(),
                                args: vec![array_of(var("T"))],
                            },
                            Type::Null,
                        ])),
                    ),
                ]),
                doc: None,
            },
        ),
        // A class, a generic one, and one that extends it at an array of
        // its own type parameter.
        class("Plain", Vec::new(), vec![("id", Type::Number)], None),
        class("Holder", vec!["T"], vec![("value", var("T"))], None),
        class(
            "Tagged",
            vec!["U"],
            vec![("tag", Type::String), ("value", Type::Unknown)],
            Some(ClassExtends {
                parent: kit_name("Holder"),
                args: vec![array_of(var("U"))],
            }),
        ),
        // A class whose parent no supplied package declares.
        class(
            "Orphan",
            Vec::new(),
            vec![("id", Type::Number)],
            Some(ClassExtends::plain(mangle::package_symbol(
                "@acme/absent",
                "Parent",
            ))),
        ),
    ]
}

/// The values of `@acme/kit`: a constant of each type, and a function of
/// a rest parameter of interfaces.
fn kit_values() -> Vec<(String, ValueSymbol)> {
    vec![
        constant("tool", kit_ref("Tool", Vec::new())),
        constant("sized", kit_ref("Sized", Vec::new())),
        constant("named", kit_ref("Named", Vec::new())),
        constant("fixed", kit_ref("Fixed", Vec::new())),
        constant("opt", kit_ref("Opt", Vec::new())),
        constant("hint", kit_ref("Hint", Vec::new())),
        constant("loose", kit_ref("Loose", Vec::new())),
        constant("printable", kit_ref("Printable", Vec::new())),
        constant("grows", kit_ref("Grows", vec![Type::Number])),
        constant("wraps", kit_ref("Wraps", Vec::new())),
        // A value TypeScript reads as `unknown` that is kept as a number.
        constant(
            "refined",
            Type::Refined {
                original: Box::new(Type::Unknown),
                ty: Box::new(Type::Number),
            },
        ),
        constant("boxed", kit_ref("Box", vec![Type::String])),
        constant("pair", kit_ref("Pair", Vec::new())),
        constant("even", kit_ref("Even", Vec::new())),
        constant("nest", kit_ref("Nest", vec![Type::Number])),
        constant(
            "level",
            Type::NumberEnum {
                mangled: kit_name("Level"),
                package: Package(KIT.to_string()),
                name: "Level".to_string(),
                member: None,
            },
        ),
        constant(
            "kind",
            Type::StringEnum {
                mangled: kit_name("Kind"),
                package: Package(KIT.to_string()),
                name: "Kind".to_string(),
                member: None,
            },
        ),
        constant(
            "list",
            Type::AliasRef {
                mangled: kit_name("List"),
                package: Package(KIT.to_string()),
                name: "List".to_string(),
                args: Vec::new(),
            },
        ),
        constant("plain", class_ref("Plain", Vec::new())),
        constant("tagged", class_ref("Tagged", vec![Type::Number])),
        constant("orphan", class_ref("Orphan", Vec::new())),
        (
            "tools".to_string(),
            ValueSymbol {
                name: "tools".to_string(),
                mangled_name: kit_name("tools"),
                declaration_span: Span::at(FileId(0)),
                kind: ValueKind::Function {
                    overloads: Vec::new(),
                    generics: GenericParameters::default(),
                    params: vec![Param::rest("tools", array_of(kit_ref("Tool", Vec::new())))],
                    ret: Type::Number,
                    type_predicate: None,
                    doc: None,
                },
                type_only: false,
            },
        ),
    ]
}

const IMPORT: &str = "import * as kit from \"@acme/kit\";\n";

/// The typed AST of `statements` after an import of `@acme/kit` as `kit`.
fn with_kit(statements: &str) -> TypedAst {
    lowered_with(&format!("{IMPORT}{statements}"), &[kit()])
}

// ---------------------------------------------------------------------
// The runtime tests
// ---------------------------------------------------------------------

#[test]
fn each_kind_of_type_has_its_runtime_test() {
    let source = "function f<T>(a: number[], b: [number, string?], c: { a: number } | null, d: (x: number) => string, e: T, g: keyof T, h: `a${string}`, i: 1n, j: never, k: object, l: {}): void {\n  a;\n  b;\n  c;\n  d;\n  e;\n  g;\n  h;\n  i;\n  j;\n  k;\n  l;\n}\n";
    let typed_ast = lowered(source);
    let tests = &typed_ast.runtime_type_tests;
    let numbers = array_of(Type::Number);
    let pair = Type::Tuple(submilli_front_end::types::TupleType {
        variadic: None,
        elements: vec![
            Type::Number,
            Type::Union(vec![Type::String, Type::Undefined]),
        ],
        optional: 1,
    });
    let a_number = object(vec![("a", field(Type::Number))]);
    let nullable = Type::Union(vec![Type::Null, a_number.clone()]);
    let callback = function(vec![Type::Number], Type::String);
    // A structural type the back end can test is its own shape, and so
    // are the types it holds.
    for ty in [
        &numbers,
        &Type::Number,
        &pair,
        &Type::Union(vec![Type::String, Type::Undefined]),
        &nullable,
        &a_number,
        &Type::Null,
        &callback,
        &Type::String,
        &Type::BigIntLiteral("1".to_string()),
    ] {
        assert_eq!(tests.get(ty), Some(&shape(ty)), "{ty}");
    }
    // What it has no structural test of is known by its representation:
    // a type parameter and `keyof` one, a template, `never`, `object`.
    for ty in [
        Type::TypeVar("T".to_string()),
        Type::KeyOf(Box::new(Type::TypeVar("T".to_string()))),
        Type::TemplateLiteral {
            parts: vec!["a".to_string(), String::new()],
            substitutions: vec![Type::String],
        },
        Type::Never,
        Type::NonPrimitive,
    ] {
        assert_eq!(
            tests.get(&ty),
            Some(&FieldNarrowingTest::Representation),
            "{ty}"
        );
    }
    // `{}` is an object type of no field, which every value but `null`
    // and `undefined` satisfies in TypeScript: its test holds the
    // primitives, the arrays, the collections and a function beside a
    // structural value (I-673, D-784).
    let Some(FieldNarrowingTest::Interface(empty)) = tests.get(&object(Vec::new())) else {
        panic!("the test of `{{}}`: {:?}", tests.get(&object(Vec::new())));
    };
    assert!(empty.members.is_empty() && empty.methods.is_empty() && empty.shape_allowed);
    assert_eq!(
        empty.non_shape_carriers,
        BTreeSet::from([
            InterfaceCarrier::Number,
            InterfaceCarrier::Boolean,
            InterfaceCarrier::String,
            InterfaceCarrier::BigInt,
            InterfaceCarrier::Uint8Array,
            InterfaceCarrier::ArrayAny,
            InterfaceCarrier::FunctionAny,
            InterfaceCarrier::MapAny,
            InterfaceCarrier::SetAny,
        ])
    );
}

#[test]
fn an_enum_is_tested_by_its_members_values() {
    let typed_ast = with_kit(
        "const l = kit.level;\nconst k = kit.kind;\nfunction f(m: kit.Level.Mid, b: kit.Kind.B): void {\n  m;\n  b;\n}\n",
    );
    let level = typed_ast.globals[0].ty.clone();
    let kind = typed_ast.globals[1].ty.clone();
    let number = |value: f64| Type::NumberLiteral(LiteralF64(value));
    // The enum: one of its members' values, under its name, which a failed
    // test says (I-1015).
    let named = |of: &Type, values: Vec<Type>| {
        let (Type::NumberEnum {
            mangled,
            package,
            name,
            ..
        }
        | Type::StringEnum {
            mangled,
            package,
            name,
            ..
        }) = of
        else {
            panic!("{of:?}");
        };
        FieldNarrowingTest::Shape(Type::Alias {
            mangled: mangled.clone(),
            package: package.clone(),
            name: name.clone(),
            args: Vec::new(),
            ty: Box::new(Type::Union(values)),
        })
    };
    assert_eq!(
        typed_ast.runtime_type_tests.get(&level),
        Some(&named(&level, vec![number(0.0), number(1.0), number(5.0)]))
    );
    assert_eq!(
        typed_ast.runtime_type_tests.get(&kind),
        Some(&named(
            &kind,
            vec![
                Type::StringLiteral("a".to_string()),
                Type::StringLiteral("b".to_string()),
            ]
        ))
    );
    // A member: its own value.
    let [f] = typed_ast.functions.as_slice() else {
        panic!();
    };
    assert_eq!(
        typed_ast.runtime_type_tests.get(&f.params[0].ty),
        Some(&FieldNarrowingTest::Shape(number(1.0)))
    );
    assert_eq!(
        typed_ast.runtime_type_tests.get(&f.params[1].ty),
        Some(&FieldNarrowingTest::Shape(Type::StringLiteral(
            "b".to_string()
        )))
    );
}

#[test]
fn an_alias_is_tested_as_the_type_it_names() {
    let typed_ast = with_kit("function f(l: kit.List): void {\n  l;\n}\n");
    let Type::Alias { ty: body, .. } = &typed_ast.functions[0].params[0].ty else {
        panic!("{:?}", typed_ast.functions[0].params[0].ty);
    };
    // The key is the type without its label. Its body names the alias
    // by a reference, which the back end has no structural test of at an
    // expression's type and tests by its validator where a type holds it.
    assert_eq!(
        typed_ast.runtime_type_tests.get(body),
        Some(&FieldNarrowingTest::Representation)
    );
    let reference = Type::AliasRef {
        mangled: kit_name("List"),
        package: Package(KIT.to_string()),
        name: "List".to_string(),
        args: Vec::new(),
    };
    assert_eq!(
        typed_ast.runtime_type_tests.get(&reference),
        Some(&shape(&reference))
    );
    let next = Type::Union(vec![Type::Null, reference]);
    assert_eq!(typed_ast.runtime_type_tests.get(&next), Some(&shape(&next)));
    // A type first met as an expression's and known by its representation
    // there is tested structurally once another type holds it.
    let typed_ast = with_kit("function f(a: kit.Tool[], b: kit.Tool[][]): void {\n  a;\n  b;\n}\n");
    let tools = array_of(kit_ref("Tool", Vec::new()));
    assert_eq!(
        typed_ast.runtime_type_tests.get(&tools),
        Some(&shape(&tools))
    );
    assert_eq!(
        typed_ast.runtime_type_tests.get(&array_of(tools)),
        Some(&FieldNarrowingTest::Representation)
    );
    let typed_ast = with_kit("function f(a: kit.Tool[]): void {\n  a;\n}\n");
    assert_eq!(
        typed_ast
            .runtime_type_tests
            .get(&array_of(kit_ref("Tool", Vec::new()))),
        Some(&FieldNarrowingTest::Representation)
    );
}

#[test]
fn an_interface_with_type_arguments_has_its_members_at_them() {
    let typed_ast = with_kit("const b = kit.boxed;\n");
    let reference = kit_ref("Box", vec![Type::String]);
    assert_eq!(typed_ast.globals[0].ty, reference);
    let test = interface_test(&typed_ast, &reference);
    assert_eq!(
        test.members,
        [
            (
                "get".to_string(),
                ObjectField {
                    ty: function(Vec::new(), Type::String),
                    optional: false,
                    readonly: true,
                    method: true,
                },
            ),
            ("held".to_string(), field(Type::String)),
        ]
        .into()
    );
    assert_eq!(test.methods, BTreeSet::from(["get".to_string()]));
    assert!(test.shape_allowed);
    assert_eq!((test.nullable, test.undefined), (false, false));
    // A prelude's generic interface, with its members' types at the
    // arguments, and the tests of the types they hold (`Iterator`: `Map`
    // is a class since SUB-489, INT-123).
    let typed_ast = lowered("function f(m: Iterator<[string, number]>): void {\n  m;\n}\n");
    let entries_args = || vec![Type::Tuple(vec![Type::String, Type::Number].into())];
    let entries = prelude_interface("Iterator", entries_args());
    let test = interface_test(&typed_ast, &entries);
    assert!(test.methods.contains("next"), "{test:#?}");
    assert!(
        matches!(&test.members["next"].ty, Type::Function { ret, .. }
            if matches!(ret.as_ref(), Type::Alias { args, .. } if args == &entries_args())),
        "{test:#?}"
    );
    // A union of an interface and `null` or `undefined` is the
    // interface's test, which says so.
    let typed_ast = with_kit(
        "function f(a: kit.Tool | null, b: kit.Tool | undefined, c: kit.Tool | null | undefined, d: kit.Tool | number): void {\n  a;\n  b;\n  c;\n  d;\n}\n",
    );
    let [f] = typed_ast.functions.as_slice() else {
        panic!();
    };
    let flags = |index: usize| {
        let test = interface_test(&typed_ast, &f.params[index].ty);
        (test.nullable, test.undefined)
    };
    assert_eq!(
        [flags(0), flags(1), flags(2)],
        [(true, false), (false, true), (true, true)]
    );
    // A union with anything else is tested by its representation, as a
    // type that holds a reference to an interface.
    assert_eq!(
        typed_ast.runtime_type_tests.get(&f.params[3].ty),
        Some(&FieldNarrowingTest::Representation)
    );
}

#[test]
fn an_interfaces_members_types_have_their_tests_and_a_cycle_ends() {
    // `Pair` holds a `Tool` and maybe a `Sized`: each has its test.
    let typed_ast = with_kit("const p = kit.pair;\n");
    let test = interface_test(&typed_ast, &kit_ref("Pair", Vec::new()));
    assert_eq!(test.members["tool"].ty, kit_ref("Tool", Vec::new()));
    assert!(test.members["sized"].optional);
    for name in ["Tool", "Sized"] {
        interface_test(&typed_ast, &kit_ref(name, Vec::new()));
    }
    // Two interfaces that name each other.
    let typed_ast = with_kit("const e = kit.even;\n");
    for name in ["Even", "Odd"] {
        interface_test(&typed_ast, &kit_ref(name, Vec::new()));
    }
    // An interface that holds itself at another type argument is not
    // followed into that one's members: the interface at its own type
    // parameters stands for its instantiations.
    let typed_ast = with_kit("const n = kit.nest;\n");
    interface_test(&typed_ast, &kit_ref("Nest", vec![Type::Number]));
    interface_test(&typed_ast, &kit_ref("Nest", vec![array_of(Type::Number)]));
    interface_test(
        &typed_ast,
        &kit_ref("Nest", vec![Type::TypeVar("T".to_string())]),
    );
    assert!(
        !typed_ast
            .runtime_type_tests
            .contains_key(&kit_ref("Nest", vec![array_of(array_of(Type::Number))]))
    );
}

// ---------------------------------------------------------------------
// The values that satisfy an interface beside an object
// ---------------------------------------------------------------------

/// The carriers of the interface of the constant `name` of `@acme/kit`.
fn carriers_of(name: &str) -> BTreeSet<InterfaceCarrier> {
    let typed_ast = with_kit(&format!("const v = kit.{name};\n"));
    interface_test(&typed_ast, &typed_ast.globals[0].ty)
        .non_shape_carriers
        .clone()
}

#[test]
fn a_primitive_or_a_collection_that_is_assignable_to_an_interface_carries_it() {
    use InterfaceCarrier as Carrier;
    // A required member that no carrier's interface has: nothing but an
    // object satisfies it.
    assert_eq!(carriers_of("tool"), BTreeSet::new());
    // `length`: a string, a byte array, every array and a function have it
    // (I-679).
    assert_eq!(
        carriers_of("sized"),
        BTreeSet::from([
            Carrier::String,
            Carrier::Uint8Array,
            Carrier::ArrayAny,
            Carrier::FunctionAny
        ])
    );
    // `toFixed`: a number has it.
    assert_eq!(carriers_of("fixed"), BTreeSet::from([Carrier::Number]));
    // `at(index): string | undefined`: a string has it, and an array of
    // strings, of `undefined` or of both; not one of numbers.
    assert_eq!(
        carriers_of("named"),
        BTreeSet::from([
            Carrier::String,
            Carrier::Array(array_of(Type::String)),
            Carrier::Array(array_of(Type::Undefined)),
            Carrier::Array(array_of(Type::Union(vec![Type::String, Type::Undefined]))),
        ])
    );
    // Every member optional: what shares a member satisfies it, as
    // TypeScript's weak type check has it, and nothing where none does.
    assert_eq!(
        carriers_of("opt"),
        BTreeSet::from([Carrier::String, Carrier::Uint8Array, Carrier::ArrayAny])
    );
    assert_eq!(carriers_of("hint"), BTreeSet::new());
    // `toString` is a member of every value, from `Object`: a map, a set
    // and a function have it too, as TypeScript finds it (I-679; the weak
    // `opt` above shares no property with a function, TS2559, D-785).
    assert_eq!(
        carriers_of("printable"),
        BTreeSet::from([
            Carrier::Number,
            Carrier::Boolean,
            Carrier::String,
            Carrier::BigInt,
            Carrier::Uint8Array,
            Carrier::ArrayAny,
            Carrier::FunctionAny,
            Carrier::SetAny,
            Carrier::MapAny,
        ])
    );
    // A member's alias that grows its own argument is followed once: the
    // candidates are collected and the test is built (`at` is a member
    // of a string, a byte array and every array).
    assert_eq!(
        carriers_of("grows"),
        BTreeSet::from([Carrier::String, Carrier::Uint8Array, Carrier::ArrayAny])
    );
    // An alias met twice, at two type arguments, is followed each time:
    // both literals are candidates, and an array of either carries the
    // interface, whose `at` gives a string.
    let wraps = carriers_of("wraps");
    for literal in ["a", "b"] {
        assert!(
            wraps.contains(&Carrier::Array(array_of(Type::StringLiteral(
                literal.to_string()
            )))),
            "{literal}: {wraps:?}"
        );
    }
    // A member that may be absent is none a value must have: what has
    // the required one satisfies the interface (a function's `length`
    // too, I-679).
    assert_eq!(
        carriers_of("loose"),
        BTreeSet::from([
            Carrier::String,
            Carrier::Uint8Array,
            Carrier::ArrayAny,
            Carrier::FunctionAny
        ])
    );
    // And its type in the test is the declared one, without the
    // `undefined` a read of it adds.
    let typed_ast = with_kit("const v = kit.loose;\n");
    let members = &interface_test(&typed_ast, &typed_ast.globals[0].ty).members;
    assert_eq!(
        members.get("more"),
        Some(&ObjectField {
            optional: true,
            ..field(Type::Number)
        })
    );
    assert_eq!(
        members.get("extra"),
        Some(&ObjectField {
            optional: true,
            readonly: true,
            method: true,
            // (The back end tests a method as it reads it, by its name,
            // whatever the flag: the `undefined` of an absent one is of
            // the type, I-310.)
            ..field(Type::union(vec![
                function(Vec::new(), Type::Number),
                Type::Undefined,
            ]))
        })
    );
}

#[test]
fn a_prelude_collection_carries_its_own_interface_at_its_arguments() {
    use InterfaceCarrier as Carrier;
    let carriers = |annotation: &str| {
        let typed_ast = lowered(&format!("function f(x: {annotation}): void {{\n  x;\n}}\n"));
        interface_test(&typed_ast, &typed_ast.functions[0].params[0].ty)
            .non_shape_carriers
            .clone()
    };
    // `Map`, `Set` and `RegExp` are classes since SUB-489 and SUB-2580
    // (INT-123): a class's test, the class's shape (upstream's front end
    // writes the same; the back end tests a `Map` and a `Set` by their
    // entries), named through a read-only view too.
    let class_test = |annotation: &str| {
        let typed_ast = lowered(&format!("function f(x: {annotation}): void {{\n  x;\n}}\n"));
        let ty = typed_ast.functions[0].params[0].ty.clone();
        let mut collection = &ty;
        while let Type::Alias { ty: inner, .. } | Type::Readonly(inner) = collection {
            collection = inner;
        }
        let collection = collection.clone();
        (
            collection.clone(),
            typed_ast.runtime_type_tests.get(&collection).cloned(),
        )
    };
    for (annotation, name, args) in [
        (
            "Map<string, number>",
            "Map",
            vec![Type::String, Type::Number],
        ),
        ("Set<string>", "Set", vec![Type::String]),
        ("RegExp", "RegExp", Vec::new()),
        ("ReadonlySet<string>", "Set", vec![Type::String]),
        (
            "ReadonlyMap<string, number>",
            "Map",
            vec![Type::String, Type::Number],
        ),
    ] {
        let class = Type::ClassRef {
            mangled: mangle::prelude(name),
            package: Package::prelude(),
            name: name.to_string(),
            args,
        };
        assert_eq!(
            class_test(annotation),
            (class.clone(), Some(shape(&class))),
            "{annotation}"
        );
    }
    // The runtime's `Iterable` is what has `iterator()`: a string and a
    // set of the element type, and a map of the pair; and an array of the
    // element type, whose values it iterates (INT-186, D-1290).
    let array = |element: Type| Carrier::Array(array_of(element));
    assert_eq!(
        carriers("Iterable<string>"),
        BTreeSet::from([
            Carrier::String,
            array(Type::String),
            Carrier::Set(Type::String),
        ])
    );
    let pair = Type::Tuple(vec![Type::String, Type::Number].into());
    assert_eq!(
        carriers("Iterable<[string, number]>"),
        BTreeSet::from([
            array(pair.clone()),
            Carrier::Map(Type::String, Type::Number),
            Carrier::Set(pair),
        ])
    );
    // The element is the instance's own: a set of the union, and no set
    // of one of its members (upstream's exact element). A string and a
    // byte array are assignable: what they iterate is in the union.
    let either = Type::Union(vec![Type::Number, Type::String]);
    assert_eq!(
        carriers("Iterable<string | number>"),
        BTreeSet::from([
            Carrier::String,
            Carrier::Uint8Array,
            array(either.clone()),
            Carrier::Set(either),
        ])
    );
    // An interface of the vtable is carried by no host value.
    assert_eq!(carriers("Console"), BTreeSet::new());
    // A class's members by name are its fields and methods but its
    // internal slot, which TypeScript does not see (SUB-2592): a `Map` and
    // a `Set` carry an interface of `size`, and no interface that names
    // `[[MapData]]` too (TypeScript lets no `Map` in).
    let source = |members: &str| {
        format!("interface Sized {{\n  {members}\n}}\nfunction f(x: Sized): void {{\n  x;\n}}\n")
    };
    let typed_ast = lowered(&source("size: number;"));
    let sized = interface_test(&typed_ast, &typed_ast.functions[0].params[0].ty)
        .non_shape_carriers
        .clone();
    assert!(
        sized.contains(&Carrier::MapAny) && sized.contains(&Carrier::SetAny),
        "{sized:?}"
    );
    let typed_ast = lowered(&source("size: number;\n  \"[[MapData]]\": unknown;"));
    let slotted = interface_test(&typed_ast, &typed_ast.functions[0].params[0].ty)
        .non_shape_carriers
        .clone();
    assert!(
        slotted.iter().all(|carrier| !matches!(
            carrier,
            Carrier::Map(..) | Carrier::Set(..) | Carrier::MapAny | Carrier::SetAny
        )),
        "{slotted:?}"
    );
}

// ---------------------------------------------------------------------
// Classes
// ---------------------------------------------------------------------

#[test]
fn a_class_has_its_fields_in_the_class_tables() {
    // A class of the prelude: its fields as an object type, no type
    // arguments, no guarded field.
    let typed_ast = lowered("function f(e: Error, r: RangeError): void {\n  e;\n  r;\n}\n");
    let fields = object(vec![
        (
            "cause",
            ObjectField {
                optional: true,
                ..field(Type::Unknown)
            },
        ),
        ("message", field(Type::String)),
        ("name", field(Type::String)),
    ]);
    for name in ["Error", "RangeError"] {
        let class = prelude_class(name);
        assert_eq!(
            typed_ast.runtime_type_tests.get(&class),
            Some(&shape(&class)),
            "{name}"
        );
        // A subclass has its parent's fields.
        assert_eq!(
            typed_ast.runtime_class_fields.get(&class),
            Some(&fields),
            "{name}"
        );
        assert!(
            typed_ast.runtime_class_contexts[&class].is_empty(),
            "{name}"
        );
        assert!(typed_ast.runtime_field_guards[&class].is_empty(), "{name}");
    }
    assert_eq!(
        typed_ast.runtime_type_tests.get(&fields),
        Some(&shape(&fields))
    );
    // A class whose objects the host makes (SUB-489, SUB-2580): neither
    // its internal slot (`[[MapData]]`, `[[RegExpMatcher]]`, SUB-2592) nor
    // an accessor (`size`, `source`) is a field of its table.
    let typed_ast =
        lowered("function f(m: Map<string, number>, r: RegExp): void {\n  m;\n  r;\n}\n");
    let class_fields = |name: &str| {
        typed_ast
            .runtime_class_fields
            .iter()
            .find_map(|(class, fields)| match (class, fields) {
                (Type::ClassRef { name: of, .. }, Type::Object { fields, .. }) if of == name => {
                    Some(fields.keys().cloned().collect::<Vec<_>>())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{name}: {:#?}", typed_ast.runtime_class_fields))
    };
    assert_eq!(class_fields("Map"), Vec::<String>::new());
    let regexp = class_fields("RegExp");
    assert!(
        regexp
            .iter()
            .all(|name| !name.starts_with("[[") && name != "source"),
        "{regexp:?}"
    );
    // A generic class that extends another at an array of its type
    // parameter: each generic class of the chain with its type
    // arguments, and the fields along the chain, a subclass's
    // declaration before its parent's.
    let typed_ast = with_kit("const t = kit.tagged;\n");
    let tagged = class_ref("Tagged", vec![Type::Number]);
    assert_eq!(typed_ast.globals[0].ty, tagged);
    let contexts: Vec<(&MangledName, &Vec<Type>)> = typed_ast.runtime_class_contexts[&tagged]
        .iter()
        .map(|InstanceTypeContext { declaration, args }| (declaration, args))
        .collect();
    assert_eq!(
        contexts,
        [
            (&kit_name("Tagged"), &vec![Type::Number]),
            (&kit_name("Holder"), &vec![array_of(Type::Number)]),
        ]
    );
    assert_eq!(
        typed_ast.runtime_class_fields.get(&tagged),
        Some(&object(vec![
            ("tag", field(Type::String)),
            ("value", field(Type::Unknown)),
        ]))
    );
    // The type argument has its test.
    assert_eq!(
        typed_ast.runtime_type_tests.get(&Type::Number),
        Some(&shape(&Type::Number))
    );
}

#[test]
fn a_class_whose_parent_no_package_declares_is_an_internal_failure() {
    // Upstream's "incomplete runtime class metadata" (I-048): the
    // compile fails, with nothing published, and the process goes on.
    let source = format!("{IMPORT}const o = kit.orphan;\n");
    match try_inferred_with(&source, &[kit()]) {
        Err(CompilerFailure::Internal { message, .. }) => {
            assert_eq!(message, "lowering: incomplete runtime class metadata");
        }
        other => panic!("{other:#?}"),
    }
}

#[test]
fn a_class_or_an_interface_of_a_package_that_is_not_supplied_fails_as_a_compile() {
    // I-048 (INT-025's acceptance): a value of a class or an interface of
    // `@t/absent`, which the compile is not given, read, passed on, a
    // member read and called: the compile fails (an error, or an internal
    // failure with nothing published), never a panic.
    let absent = |name: &str, class: bool| {
        let mangled = mangle::package_symbol("@t/absent", name);
        let package = Package("@t/absent".to_string());
        if class {
            Type::ClassRef {
                mangled,
                package,
                name: name.to_string(),
                args: Vec::new(),
            }
        } else {
            Type::InterfaceRef {
                mangled,
                package,
                name: name.to_string(),
                args: Vec::new(),
            }
        }
    };
    let mut declaration = PackageDeclaration::with_package(KIT);
    declaration.values.extend([
        constant("stranger", absent("Stranger", false)),
        constant("visitor", absent("Visitor", true)),
    ]);
    for statements in [
        "const s = kit.stranger;\n",
        "const v = kit.visitor;\n",
        "function f(): number {\n  const s = kit.stranger;\n  return s === kit.stranger ? 1 : 0;\n}\n",
        "function f(): string {\n  // @ts-ignore\n  return kit.stranger.name + kit.visitor.go();\n}\n",
    ] {
        let source = format!("{IMPORT}{statements}");
        match try_inferred_with(&source, std::slice::from_ref(&declaration)) {
            Ok((_, diagnostics)) => assert!(
                diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.severity == submilli_front_end::Severity::Error),
                "{source}\n{diagnostics:#?}"
            ),
            Err(CompilerFailure::Internal { .. } | CompilerFailure::Limit { .. }) => {}
            Err(other) => panic!("{source}\n{other:#?}"),
        }
    }
}

// ---------------------------------------------------------------------
// Shapes
// ---------------------------------------------------------------------

#[test]
fn a_declarations_type_has_its_shapes() {
    // The types of a global, of a parameter, of a result and of a local
    // declaration have their shapes, and those of the types they hold,
    // though no expression has the type.
    let source = "const g: number[] | undefined = undefined;\nfunction f(a: { x: [number, string] }, b: Map<string, boolean[]>): { y: string[] }[] | null {\n  const l: (number | string)[] | undefined = undefined;\n  return null;\n}\n";
    let typed_ast = lowered(source);
    let shapes: BTreeSet<&Shape> = typed_ast.shapes.iter().collect();
    let x = Type::Tuple(vec![Type::Number, Type::String].into());
    let ys = object(vec![("y", field(array_of(Type::String)))]);
    let mixed = array_of(Type::Union(vec![Type::Number, Type::String]));
    for ty in [
        Type::Union(vec![Type::Undefined, array_of(Type::Number)]),
        array_of(Type::Number),
        object(vec![("x", field(x.clone()))]),
        x,
        // The type arguments of a reference to an interface.
        array_of(Type::Boolean),
        Type::Union(vec![Type::Null, array_of(ys.clone())]),
        array_of(ys.clone()),
        ys,
        array_of(Type::String),
        Type::Union(vec![Type::Undefined, mixed.clone()]),
        mixed,
        Type::Union(vec![Type::Number, Type::String]),
    ] {
        let shape = Shape::from_type(&ty).unwrap();
        assert!(shapes.contains(&shape), "{ty}");
    }
    assert_eq!(shapes.len(), typed_ast.shapes.len(), "each shape once");
}

// ---------------------------------------------------------------------
// What INT-014 left to the type lowering
// ---------------------------------------------------------------------

#[test]
fn a_refined_declarations_value_has_the_type_it_is_kept_as() {
    // TypeScript reads the declaration as the refinement's original,
    // `unknown`, and the script's own constant has that type; the read of
    // the declared value has the type the back end keeps it as, which is
    // a value of the original.
    let typed_ast = with_kit("const r = kit.refined;\nconst s = String(kit.refined);\n");
    assert_eq!(typed_ast.globals[0].ty, Type::Unknown);
    let reads: Vec<&Type> = expressions(&typed_ast)
        .into_iter()
        .filter(|expr| matches!(expr.kind, TypedExprKind::GlobalRef { .. }))
        .map(|expr| &expr.ty)
        .filter(|ty| !matches!(ty, Type::InterfaceRef { .. }))
        .collect();
    assert_eq!(reads, [&Type::Number, &Type::Number]);
}

#[test]
fn a_rest_parameter_of_named_element_types_is_packed() {
    let typed_ast = with_kit("const n = kit.tools(kit.tool, kit.tool);\n");
    let (elements, element_ty, ty) = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::ArrayLiteral {
            elements,
            element_ty,
        } => Some((elements, element_ty, &expr.ty)),
        _ => None,
    });
    let tool = kit_ref("Tool", Vec::new());
    assert_eq!(*element_ty, tool);
    assert_eq!(*ty, array_of(tool.clone()));
    assert_eq!(elements.len(), 2);
    assert!(
        elements
            .iter()
            .all(|element| matches!(element, TypedArrayElement::Value(_)))
    );
    // The array's shape and the element's test.
    assert!(
        typed_ast
            .shapes
            .contains(&Shape::from_type(&array_of(tool.clone())).unwrap())
    );
    interface_test(&typed_ast, &tool);
}

#[test]
fn a_method_of_a_generic_interface_boxes_what_its_declaration_types_by_a_parameter() {
    let source = "function f(xs: string[], m: Map<string, number>): void {\n  xs.indexOf(\"a\");\n  xs.join(\"-\");\n  xs.at(0);\n  xs.push(\"b\", \"c\");\n  xs.slice(1);\n  m.get(\"k\");\n  m.set(\"k\", 1);\n  xs.length;\n}\n";
    let typed_ast = lowered(source);
    let calls: BTreeMap<&str, &TypedExpr> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::MethodCall { member, .. }
            | TypedExprKind::GenericMethodCall { member, .. } => {
                Some((member.as_named()?.name.as_str(), expr))
            }
            _ => None,
        })
        .collect();
    let flags = |name: &str| match &calls[name].kind {
        TypedExprKind::GenericMethodCall {
            args,
            return_cast,
            type_args,
            ..
        } => {
            assert_eq!(*type_args, []);
            Some((
                args.iter()
                    .map(|GenericArgument { is_generic, .. }| *is_generic)
                    .collect::<Vec<bool>>(),
                return_cast.clone(),
            ))
        }
        _ => None,
    };
    // `indexOf(searchElement: T, fromIndex?)`: the element is boxed.
    assert_eq!(flags("indexOf"), Some((vec![true, false], None)));
    // `join(separator?)` and `slice(start?, end?): T[]` name no type
    // parameter alone: plain calls, of the array's interface.
    for name in ["join", "slice", "push"] {
        let TypedExprKind::MethodCall { iface, .. } = &calls[name].kind else {
            panic!("{name}: {:?}", calls[name].kind);
        };
        assert_eq!(*iface, mangle::prelude("Array"), "{name}");
    }
    assert_eq!(calls["slice"].ty, array_of(Type::String));
    // `at(index): T | undefined`: the result comes back in the erased
    // slot and is cast to the call's type.
    let at = Type::Union(vec![Type::String, Type::Undefined]);
    assert_eq!(flags("at"), Some((vec![false], Some(at.clone()))));
    assert_eq!(calls["at"].ty, at);
    // `push(...items: T[])` packs its arguments into the array of the
    // receiver's elements.
    let (element_ty, ty) = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::ArrayLiteral { element_ty, .. } => Some((element_ty, &expr.ty)),
        _ => None,
    });
    assert_eq!((element_ty, ty), (&Type::String, &array_of(Type::String)));
    // A map's key and value.
    assert_eq!(
        flags("get"),
        Some((
            vec![true],
            Some(Type::Union(vec![Type::Number, Type::Undefined]))
        ))
    );
    assert_eq!(flags("set"), Some((vec![true, true], None)));
    // A property of the array's interface, through its getter.
    let iface = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::InterfacePropertyAccess { iface, name, .. } if name.name == "length" => {
            Some(iface)
        }
        _ => None,
    });
    assert_eq!(*iface, mangle::prelude("Array"));
    // A member of a read-only view is the collection's.
    let typed_ast = lowered(
        "function f(xs: readonly string[], m: ReadonlyMap<string, number>): void {\n  xs.join(\"-\");\n  m.has(\"k\");\n  m.size;\n}\n",
    );
    let ifaces: BTreeSet<&MangledName> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::MethodCall { iface, .. }
            | TypedExprKind::GenericMethodCall { iface, .. }
            | TypedExprKind::InterfacePropertyAccess { iface, .. } => Some(iface),
            _ => None,
        })
        .collect();
    assert_eq!(
        ifaces,
        BTreeSet::from([&mangle::prelude("Array"), &mangle::prelude("Map")])
    );
}

#[test]
fn json_stringify_takes_its_replacer_and_its_indent() {
    for (call, count) in [
        ("JSON.stringify(1)", 1),
        ("JSON.stringify(1, null)", 2),
        ("JSON.stringify(1, undefined, 2)", 3),
        ("JSON.stringify(1, null, \"\\t\")", 3),
    ] {
        let typed_ast = lowered(&format!("const s = {call};\n"));
        let args = only(&typed_ast, |expr| match &expr.kind {
            TypedExprKind::IntrinsicCall {
                kind: Intrinsic::JsonStringify,
                args,
            } => Some(args),
            _ => None,
        });
        assert_eq!(args.len(), count, "{call}");
        assert_eq!(typed_ast.globals[0].ty, Type::String, "{call}");
    }
    // `null` and `undefined` are values of their own types.
    let typed_ast =
        lowered("const n = null;\nconst u = undefined;\nconst m: string | null = null;\n");
    let kinds: Vec<(&TypedExprKind, &Type)> = expressions(&typed_ast)
        .into_iter()
        .map(|expr| (&expr.kind, &expr.ty))
        .collect();
    assert_eq!(
        kinds,
        [
            (&TypedExprKind::Null, &Type::Null),
            (&TypedExprKind::Undefined, &Type::Undefined),
            (&TypedExprKind::Null, &Type::Null),
        ]
    );
    assert_eq!(
        typed_ast.globals[2].ty,
        Type::Union(vec![Type::String, Type::Null])
    );
}

#[test]
fn a_member_through_a_bound_that_is_a_type_parameter_is_read_through_its_bound() {
    let source = "function f<T extends string, U extends T, V extends U>(x: V): number {\n  return x.length;\n}\n";
    let typed_ast = lowered(source);
    let target = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::Cast {
            target_ty,
            check: None,
            ..
        } => Some(target_ty),
        _ => None,
    });
    // The view is the value's own type parameter refined by the first
    // bound that is no type parameter.
    assert_eq!(
        *target,
        Type::Refined {
            original: Box::new(Type::TypeVar("V".to_string())),
            ty: Box::new(Type::String),
        }
    );
    let [f] = typed_ast.functions.as_slice() else {
        panic!();
    };
    assert_eq!(
        f.generics.constraints.get("U"),
        Some(&Type::TypeVar("T".to_string()))
    );
}

// ---------------------------------------------------------------------
// Limits
// ---------------------------------------------------------------------

#[test]
fn a_type_is_within_the_contracts_limits() {
    let arrays =
        |levels: usize| format!("function f(x: number{}): void {{}}\n", "[]".repeat(levels));
    // 511 arrays of `number`: 512 levels, the most a type has.
    lowered(&arrays(511));
    assert_eq!(
        limit_of(&arrays(512)),
        "type nesting exceeds the compiler limit of 512 levels"
    );
    // A read-only view and an alias's label are levels of the type.
    let views = |levels: usize| {
        format!(
            "function f(x: readonly number{}): void {{}}\n",
            "[]".repeat(levels)
        )
    };
    lowered(&views(510));
    assert_eq!(
        limit_of(&views(511)),
        "type nesting exceeds the compiler limit of 512 levels"
    );
    let partial = |levels: usize| {
        format!(
            "function f(x: Partial<{{ a: number{} }}>): void {{}}\n",
            "[]".repeat(levels)
        )
    };
    // The label, the object, and its field's type as the checker types
    // an optional member, with the `undefined` of its reads: a level of
    // the walk, though the contract's field is written without it.
    lowered(&partial(508));
    assert_eq!(
        limit_of(&partial(509)),
        "type nesting exceeds the compiler limit of 512 levels"
    );
    // A tuple of 65,535 numbers: 65,536 parts, the most a type has.
    let tuple = |elements: usize| {
        format!(
            "function f(x: [{}]): void {{}}\n",
            vec!["number"; elements].join(", ")
        )
    };
    lowered(&tuple(65_535));
    assert_eq!(
        limit_of(&tuple(65_536)),
        "type is larger than the compiler limit of 65536 parts"
    );
}

#[test]
fn what_the_lowering_writes_around_a_type_counts_to_its_limits() {
    let numbers = |elements: usize| vec!["number"; elements].join(", ");
    let parts_of = |source: &str| {
        let typed_ast = lowered(source);
        submilli_front_end::type_size::measure(
            &typed_ast.functions[0].params[0].ty,
            u64::MAX,
            u32::MAX,
        )
        .unwrap()
        .nodes
    };
    let too_large = "type is larger than the compiler limit of 65536 parts";
    // The array of a rest parameter's tuple's rest element: the function,
    // its 65,532 parameters, the array, its element and the result.
    let rest = |elements: usize| {
        format!(
            "function f(x: (...rest: [{}, ...string[]]) => void): void {{}}\n",
            numbers(elements)
        )
    };
    assert_eq!(parts_of(&rest(65_532)), 65_536);
    assert_eq!(limit_of(&rest(65_533)), too_large);
    // A read-only view of a map: the label and the collection each hold
    // the type arguments, under the label, the view and the collection.
    let view = |elements: usize| {
        format!(
            "function f(x: ReadonlyMap<string, [{}]>): void {{}}\n",
            numbers(elements)
        )
    };
    assert_eq!(parts_of(&view(32_764)), 65_535);
    assert_eq!(limit_of(&view(32_765)), too_large);
    // `NoInfer`'s mark is a level of the walk, though the type is its
    // operand's.
    let marked = |levels: usize| {
        format!(
            "function f(x: NoInfer<number{}>): void {{}}\n",
            "[]".repeat(levels)
        )
    };
    lowered(&marked(510));
    assert_eq!(
        limit_of(&marked(511)),
        "type nesting exceeds the compiler limit of 512 levels"
    );
}

/// `@acme/chain`: `links` interfaces, each with a property of the next
/// one's type, and a constant of the first.
fn chain(links: usize) -> PackageDeclaration {
    let package = "@acme/chain";
    let name = |index: usize| format!("Link{index}");
    let reference = |index: usize| Type::InterfaceRef {
        mangled: mangle::package_symbol(package, &name(index)),
        package: Package(package.to_string()),
        name: name(index),
        args: Vec::new(),
    };
    let mut declaration = PackageDeclaration::with_package(package);
    for index in 0..links {
        let next = if index + 1 < links {
            reference(index + 1)
        } else {
            Type::Number
        };
        declaration.types.insert(
            name(index),
            TypeSymbol {
                name: name(index),
                mangled_name: mangle::package_symbol(package, &name(index)),
                declaration_span: Span::at(FileId(0)),
                kind: TypeKind::Interface {
                    call: None,
                    construct: None,
                    extends: Vec::new(),
                    more_indexes: Vec::new(),
                    generics: GenericParameters::default(),
                    methods: BTreeMap::new(),
                    properties: [("next".to_string(), property(next, false))].into(),
                    index: None,
                    dispatch: Dispatch::VTable,
                    doc: None,
                },
                type_only: false,
            },
        );
    }
    declaration.values.insert(
        "first".to_string(),
        ValueSymbol {
            name: "first".to_string(),
            mangled_name: mangle::package_symbol(package, "first"),
            declaration_span: Span::at(FileId(0)),
            kind: ValueKind::Const {
                ty: reference(0),
                doc: None,
            },
            type_only: false,
        },
    );
    declaration
}

#[test]
fn the_runtime_tests_of_a_chain_of_interfaces_are_within_their_recursion() {
    let source = "import { first } from \"@acme/chain\";\nconst f = first;\n";
    // Each interface's test holds the next one's reference, which is
    // recorded a level below it: 1,024 levels, and no more.
    let typed_ast = lowered_with(source, &[chain(1024)]);
    assert!(typed_ast.runtime_type_tests.len() > 1024);
    match try_inferred_with(source, &[chain(1025)]) {
        Err(CompilerFailure::Limit { message, span, .. }) => {
            assert_eq!(
                message,
                "runtime type tests nest deeper than the compiler limit of 1024 levels"
            );
            // Located at the first expression of the type the chain
            // starts at.
            assert_eq!(span.map(|span| (span.start, span.end)), Some((47, 52)));
        }
        other => panic!("{:?}", other.map(|(_, diagnostics)| diagnostics)),
    }
}

/// `@acme/big`: a generic interface `Big<T>` of `members` properties of
/// its type parameter's type, and a function `make<T>` of no use here.
fn big(members: usize) -> PackageDeclaration {
    let package = "@acme/big";
    let mut declaration = PackageDeclaration::with_package(package);
    declaration.types.insert(
        "Big".to_string(),
        TypeSymbol {
            name: "Big".to_string(),
            mangled_name: mangle::package_symbol(package, "Big"),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::Interface {
                call: None,
                construct: None,
                extends: Vec::new(),
                more_indexes: Vec::new(),
                generics: GenericParameters::unconstrained(vec!["T".to_string()]),
                methods: BTreeMap::new(),
                properties: (0..members)
                    .map(|index| (format!("p{index}"), property(var("T"), false)))
                    .collect(),
                index: None,
                dispatch: Dispatch::VTable,
                doc: None,
            },
            type_only: false,
        },
    );
    declaration
}

#[test]
fn a_reference_to_an_interface_costs_its_arguments_not_its_members() {
    // 1,000 instantiations of an interface of 10,000 members, each named
    // in a signature: a reference is lowered from its name and its type
    // arguments, and nothing is asked of its members (I-097).
    let mut source = "import { Big } from \"@acme/big\";\n".to_string();
    for index in 0..1000 {
        writeln!(source, "function f{index}(x: Big<{index}>): void {{}}").unwrap();
    }
    let package = big(10_000);
    let started = std::time::Instant::now();
    let typed_ast = lowered_with(&source, std::slice::from_ref(&package));
    let elapsed = started.elapsed();
    assert_eq!(typed_ast.functions.len(), 1000);
    assert!(typed_ast.runtime_type_tests.is_empty());
    assert!(elapsed < std::time::Duration::from_secs(10), "{elapsed:?}");
}

#[test]
fn an_enum_of_a_package_that_is_not_supplied_is_an_error_at_its_use() {
    // `@t/b` declares functions that return and take an enum of `@t/a`,
    // which the compile is not given (I-048). The checker knows the type
    // by a placeholder that nothing is assignable to: a value of it is
    // one error at its use, the compile fails with nothing published,
    // and what does not name the type compiles.
    let absent = Type::NumberEnum {
        mangled: mangle::package_symbol("@t/a", "Level"),
        package: Package("@t/a".to_string()),
        name: "Level".to_string(),
        member: None,
    };
    let function = |name: &str, params: Vec<Param>, ret: Type| {
        (
            name.to_string(),
            ValueSymbol {
                name: name.to_string(),
                mangled_name: mangle::package_symbol("@t/b", name),
                declaration_span: Span::at(FileId(0)),
                kind: ValueKind::Function {
                    overloads: Vec::new(),
                    generics: GenericParameters::default(),
                    params,
                    ret,
                    type_predicate: None,
                    doc: None,
                },
                type_only: false,
            },
        )
    };
    let mut b = PackageDeclaration::with_package("@t/b");
    b.values.extend([
        function("level", Vec::new(), absent.clone()),
        function("take", vec![Param::new("l", absent)], Type::Number),
        function("one", Vec::new(), Type::Number),
    ]);
    // The error names the type and its package, and says who can supply
    // it: the placeholder the global scope declares is no name of the
    // program's.
    let help = "the host must supply the declaration of `@t/a` with the packages that use its types; no change of the script supplies it";
    let messages = |source: &str| -> Vec<String> {
        // The whole tree, with the refusal (INT-026).
        let (_, diagnostics) = inferred_with(source, std::slice::from_ref(&b));
        diagnostics
            .into_iter()
            .map(|diagnostic| {
                assert_eq!(diagnostic.help, [help], "{source}");
                diagnostic.message
            })
            .collect()
    };
    let refusal = "the type `Level` of the package `@t/a` cannot be compiled: the declaration of `@t/a` was not supplied";
    assert_eq!(
        messages("import { level } from \"@t/b\";\nconst l = level();\n"),
        [refusal]
    );
    assert_eq!(
        messages("import { level, take } from \"@t/b\";\nconst n = take(level());\n"),
        [refusal]
    );
    // Inside another type too: the root is the same.
    assert_eq!(
        messages(
            "import { level } from \"@t/b\";\nfunction f(x: ReturnType<typeof level>[] | undefined): void {}\n"
        ),
        [refusal]
    );
    assert_eq!(
        messages("import { one } from \"@t/b\";\nconst n = one();\n"),
        [] as [&str; 0]
    );
}

/// `@acme/kit` with one interface, `Lookup`, whose `get` takes a union
/// of `keys` string literals and gives `value` or `undefined`, and a
/// constant of it: a map has `get`, by its key and value.
fn lookup(keys: usize, value: Type) -> PackageDeclaration {
    let key = Type::union(
        (0..keys)
            .map(|index| Type::StringLiteral(format!("k{index}")))
            .collect(),
    );
    let mut declaration = PackageDeclaration::with_package(KIT);
    declaration.types.extend([interface(
        "Lookup",
        Vec::new(),
        vec![(
            "get",
            method(
                vec![Param::new("key", key)],
                Type::union(vec![value, Type::Undefined]),
            ),
        )],
        Vec::new(),
    )]);
    declaration
        .values
        .extend([constant("lookup", kit_ref("Lookup", Vec::new()))]);
    declaration
}

#[test]
fn the_maps_that_satisfy_an_interface_are_the_pairs_that_fit() {
    use InterfaceCarrier as Carrier;
    let source = format!("{IMPORT}const l = kit.lookup;\n");
    // A map carries `Lookup` by its key and value: each pair of the types
    // the interface's members hold is tried, as upstream tries them. The
    // maps of a key the method takes and a value it gives satisfy it.
    let typed_ast = lowered_with(&source, &[lookup(2, Type::Number)]);
    let carriers = &interface_test(&typed_ast, &kit_ref("Lookup", Vec::new())).non_shape_carriers;
    let key = |name: &str| Type::StringLiteral(name.to_string());
    for (k, v) in [
        (key("k0"), Type::Number),
        (key("k1"), Type::Undefined),
        (
            Type::Union(vec![key("k0"), key("k1")]),
            Type::Union(vec![Type::Number, Type::Undefined]),
        ),
        // A map of any key may be asked for one of the method's.
        (Type::Unknown, Type::Number),
        (Type::String, Type::Number),
    ] {
        assert!(
            carriers.contains(&Carrier::Map(k.clone(), v.clone())),
            "{k} {v}"
        );
    }
    assert!(!carriers.contains(&Carrier::Map(key("k0"), Type::String)));
    assert!(!carriers.contains(&Carrier::MapAny));
}

#[test]
fn a_union_of_many_refinements_lowers() {
    // The contract's canonical form of a union looks each refinement of
    // a type parameter up among all the members.
    let script = |members: usize| {
        let union = (0..members)
            .map(|index| format!("(T & {{ a: {index} }})"))
            .collect::<Vec<_>>()
            .join(" | ");
        format!("function f<T>(x: {union}): void {{}}\n")
    };
    let typed_ast = lowered(&script(100));
    let Type::Union(members) = &typed_ast.functions[0].params[0].ty else {
        panic!();
    };
    assert_eq!(members.len(), 100);
}

// ---------------------------------------------------------------------
// A reference met inside a test of its own interface or class
// ---------------------------------------------------------------------

/// Every entry that the tables of `part` hold is one of `whole`'s.
fn assert_holds(whole: &TypedAst, part: &TypedAst) {
    for (key, test) in &part.runtime_type_tests {
        assert_eq!(whole.runtime_type_tests.get(key), Some(test), "{key:?}");
    }
    for (key, fields) in &part.runtime_class_fields {
        assert_eq!(whole.runtime_class_fields.get(key), Some(fields), "{key:?}");
    }
    for (key, guards) in &part.runtime_field_guards {
        assert_eq!(whole.runtime_field_guards.get(key), Some(guards), "{key:?}");
    }
    let contexts = |typed_ast: &TypedAst, key: &Type| {
        typed_ast.runtime_class_contexts.get(key).map(|contexts| {
            contexts
                .iter()
                .map(|context| (context.declaration.clone(), context.args.clone()))
                .collect::<Vec<_>>()
        })
    };
    for key in part.runtime_class_contexts.keys() {
        assert_eq!(contexts(whole, key), contexts(part, key), "{key:?}");
    }
}

#[test]
fn what_the_tables_hold_of_a_type_does_not_depend_on_a_type_that_holds_it() {
    // An iterator of iterators holds an iterator, whose test is recorded
    // inside the outer one's: its members are not followed there (an
    // interface that holds itself at growing type arguments has no end).
    // Where the program has the inner type too, its members are followed
    // as they are without the outer one (before, the types the inner
    // one's members hold had no entry when the outer one came first).
    let inner = "function b(x: Iterator<string[] | undefined>): void {\n  x;\n}\n";
    let outer = "function a(x: Iterator<Iterator<string[] | undefined>>): void {\n  x;\n}\n";
    let alone = lowered(inner);
    assert!(
        alone
            .runtime_type_tests
            .contains_key(&array_of(Type::String))
    );
    assert_holds(&lowered(&format!("{outer}{inner}")), &alone);
    assert_holds(&lowered(&format!("{inner}{outer}")), &alone);
    // The outer type alone: the inner one's members are not followed.
    assert!(
        !lowered(outer)
            .runtime_type_tests
            .contains_key(&array_of(Type::String))
    );
}

#[test]
fn a_reference_met_twice_inside_its_own_interface_is_not_followed() {
    // An interface with two members of itself at an array of its type
    // argument: the second meets the reference the first recorded, still
    // inside the interface, and does not follow it (it would follow the
    // next, and the next, without end).
    let twice = |argument: Type| kit_ref("Twice", vec![argument]);
    let again = || Type::union(vec![twice(array_of(var("T"))), Type::Null]);
    let mut declaration = PackageDeclaration::with_package(KIT);
    declaration.types.extend([interface(
        "Twice",
        vec!["T"],
        Vec::new(),
        vec![
            ("left", property(again(), false)),
            ("right", property(again(), false)),
        ],
    )]);
    declaration
        .values
        .extend([constant("twice", twice(Type::Number))]);
    let typed_ast = lowered_with(&format!("{IMPORT}const t = kit.twice;\n"), &[declaration]);
    let held = Type::union(vec![twice(array_of(Type::Number)), Type::Null]);
    assert!(typed_ast.runtime_type_tests.contains_key(&held));
    assert!(
        !typed_ast
            .runtime_type_tests
            .contains_key(&twice(array_of(array_of(Type::Number))))
    );
}

#[test]
fn what_an_index_signature_holds_is_followed_outside_its_interface() {
    // As a member's type is: a dictionary of dictionaries holds a
    // dictionary, whose value's type has its test where the program has
    // the inner dictionary too.
    let mut declaration = PackageDeclaration::with_package(KIT);
    declaration.types.extend([type_symbol(
        "Dict",
        TypeKind::Interface {
            call: None,
            construct: None,
            extends: Vec::new(),
            more_indexes: Vec::new(),
            generics: GenericParameters::unconstrained(vec!["T".to_string()]),
            methods: BTreeMap::new(),
            properties: BTreeMap::new(),
            index: Some(submilli_front_end::IndexSignature {
                string_keyof_includes_number: true,
                key: Box::new(Type::String),
                value: Box::new(var("T")),
                readonly: false,
            }),
            dispatch: Dispatch::VTable,
            doc: None,
        },
    )]);
    let inner = "function b(x: kit.Dict<string[] | undefined>): void {\n  x;\n}\n";
    let outer = "function a(x: kit.Dict<kit.Dict<string[] | undefined>>): void {\n  x;\n}\n";
    let lowered = |source: &str| {
        lowered_with(
            &format!("{IMPORT}{source}"),
            std::slice::from_ref(&declaration),
        )
    };
    let alone = lowered(inner);
    assert!(
        alone
            .runtime_type_tests
            .contains_key(&array_of(Type::String))
    );
    assert_holds(&lowered(&format!("{outer}{inner}")), &alone);
    assert!(
        !lowered(outer)
            .runtime_type_tests
            .contains_key(&array_of(Type::String))
    );
}

/// `@acme/kit` with a class that holds itself at an array of its type
/// argument, twice, and a value of it at a number and at an array of
/// numbers.
fn growing_class() -> PackageDeclaration {
    let grows = |argument: Type| class_ref("Grows", vec![argument]);
    let mut declaration = PackageDeclaration::with_package(KIT);
    declaration.types.extend([class(
        "Grows",
        vec!["T"],
        vec![
            (
                "next",
                Type::union(vec![grows(array_of(var("T"))), Type::Null]),
            ),
            (
                "other",
                Type::union(vec![grows(array_of(var("T"))), Type::Null]),
            ),
        ],
        None,
    )]);
    declaration.values.extend([
        constant("one", grows(Type::Number)),
        constant("two", grows(array_of(Type::Number))),
    ]);
    declaration
}

#[test]
fn a_class_that_holds_itself_at_growing_type_arguments_ends() {
    let grows = |argument: Type| class_ref("Grows", vec![argument]);
    let package = growing_class();
    // The class at an array of numbers, met inside the class's own
    // fields: it is not followed, and its fields are not known.
    let one = lowered_with(
        &format!("{IMPORT}const a = kit.one;\n"),
        std::slice::from_ref(&package),
    );
    let fields = |held: Type| {
        let held = Type::union(vec![held, Type::Null]);
        object(vec![("next", field(held.clone())), ("other", field(held))])
    };
    assert_eq!(
        one.runtime_class_fields.get(&grows(Type::Number)),
        Some(&fields(grows(array_of(Type::Number))))
    );
    assert_eq!(
        one.runtime_class_fields.get(&grows(array_of(Type::Number))),
        Some(&Type::Never)
    );
    // Where the program has a value of it, it has its fields, as it has
    // without the class that holds it.
    let two = lowered_with(
        &format!("{IMPORT}const b = kit.two;\n"),
        std::slice::from_ref(&package),
    );
    assert_eq!(
        two.runtime_class_fields.get(&grows(array_of(Type::Number))),
        Some(&fields(grows(array_of(array_of(Type::Number)))))
    );
    for source in [
        "const a = kit.one;\nconst b = kit.two;\n",
        "const b = kit.two;\nconst a = kit.one;\n",
    ] {
        let both = lowered_with(&format!("{IMPORT}{source}"), std::slice::from_ref(&package));
        assert_holds(&both, &two);
    }
}

#[test]
fn a_subclasss_field_stands_before_its_parents_of_the_same_name() {
    // A reference that names a type parameter has no instance of the
    // checker's: its fields are the declarations', a subclass's before
    // its parent's of the same name.
    let mut declaration = PackageDeclaration::with_package(KIT);
    declaration.types.extend([
        class(
            "Parent",
            Vec::new(),
            vec![("x", Type::Unknown), ("y", Type::Number)],
            None,
        ),
        class(
            "Child",
            vec!["T"],
            vec![("x", var("T"))],
            Some(ClassExtends {
                parent: kit_name("Parent"),
                args: Vec::new(),
            }),
        ),
    ]);
    let typed_ast = lowered_with(
        &format!("{IMPORT}function f<T>(c: kit.Child<T>): void {{\n  c;\n}}\n"),
        &[declaration],
    );
    assert_eq!(
        typed_ast
            .runtime_class_fields
            .get(&class_ref("Child", vec![var("T")])),
        Some(&object(vec![
            ("x", field(var("T"))),
            ("y", field(Type::Number)),
        ]))
    );
}

#[test]
fn a_script_with_an_error_builds_its_runtime_tests_and_meets_their_limit() {
    // A script with a refused statement has its whole tree (INT-026), so
    // the tests of its types are built and meet the limit a script
    // without one meets; the refusal comes with the failure.
    let source = "import { first } from \"@acme/chain\";\nconst f = first;\n";
    assert!(matches!(
        try_inferred_with(source, &[chain(1025)]),
        Err(CompilerFailure::Limit { .. })
    ));
    let refused = format!("{source}const g = (({{ get v() {{ return \"a\"; }} }}).v).length;\n");
    let (tree, _) = SyntaxTree::parse(&refused, FILE).unwrap();
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain([chain(1025)]).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    let failed =
        infer_with_features(Features::ALL, &refused, "main", &tree, &refs, &[]).unwrap_err();
    assert!(
        matches!(failed.fatal, Some(CompilerFailure::Limit { .. })),
        "{failed:?}"
    );
    assert_eq!(failed.diagnostics.len(), 1, "{failed:#?}");
    assert!(
        failed.diagnostics[0]
            .message
            .starts_with("this compiler cannot lower"),
        "{failed:#?}"
    );
}

/// `@acme/kit` with a class of a method `m` and a value of it (INT-084).
fn methods_class() -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package(KIT);
    let (name, mut symbol) = class("Tooled", Vec::new(), Vec::new(), None);
    if let TypeKind::Class { methods, .. } = &mut symbol.kind {
        methods.insert("m".to_string(), method(Vec::new(), Type::Number));
    }
    declaration.types.extend([(name, symbol)]);
    declaration
        .values
        .extend([constant("tooled", class_ref("Tooled", Vec::new()))]);
    declaration
}

/// `@acme/kit` with `class Tooled { m(): number; n(): number }`.
fn two_methods_class() -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package(KIT);
    let (name, mut symbol) = class("Tooled", Vec::new(), Vec::new(), None);
    if let TypeKind::Class { methods, .. } = &mut symbol.kind {
        methods.insert("m".to_string(), method(Vec::new(), Type::Number));
        methods.insert("n".to_string(), method(Vec::new(), Type::Number));
    }
    declaration.types.extend([(name, symbol)]);
    declaration
}

/// The calls through `?.` or `!` whose callee the own-property read
/// takes in `typed_ast`: a `CallClosure` with the receiver, the callee read
/// by name (`own_calls`, `Reading::Own`).
fn own_property_calls(typed_ast: &TypedAst) -> usize {
    expressions(typed_ast)
        .into_iter()
        .filter(|expr| {
            matches!(
                expr.kind,
                TypedExprKind::CallClosure {
                    receiver: Some(_),
                    ..
                }
            )
        })
        .count()
}

#[test]
fn a_private_name_of_a_packages_class_is_no_field_of_its_class_table() {
    // A field of a private name (`#x`, SUB-2503) is no property a value of
    // the class has by name: `record_class_fields` leaves it out of the
    // class's table, so a test of the class reads no field `#x`; its
    // public field stays.
    let mut declaration = PackageDeclaration::with_package(KIT);
    let (name, mut symbol) = class("Sealed", Vec::new(), vec![("a", Type::Number)], None);
    if let TypeKind::Class { fields, .. } = &mut symbol.kind {
        fields.insert(
            "#x".to_string(),
            FieldSig {
                private_name: true,
                ..class_field(Type::Number)
            },
        );
    }
    declaration.types.extend([(name, symbol)]);
    let source = format!(
        "{IMPORT}export function f(u: unknown): number {{\n  return (u as kit.Sealed).a;\n}}\n"
    );
    let typed_ast = lowered_with(&source, &[declaration]);
    let fields = typed_ast
        .runtime_class_fields
        .iter()
        .find_map(|(class, fields)| match (class, fields) {
            (Type::ClassRef { name, .. }, Type::Object { fields, .. }) if name == "Sealed" => {
                Some(fields.keys().cloned().collect::<Vec<_>>())
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("{:#?}", typed_ast.runtime_class_fields));
    assert_eq!(fields, ["a"]);
}

#[test]
fn a_packages_class_method_only_tested_is_refused_as_a_scripts_is() {
    // `is_tested_builtin_method` (D-706) gives a built-in class's method
    // read where it is only tested its unbound throwing function; a
    // caller's package's class is no built-in, and its method read so is
    // the refusal of a class's method value (D-433), as a script's is.
    for read in ["typeof u.m", "typeof u[\"m\"]"] {
        let source =
            format!("{IMPORT}export function f(u: kit.Tooled): string {{\n  return {read};\n}}\n");
        let (_, diagnostics) = inferred_with(&source, &[two_methods_class()]);
        assert!(
            diagnostics.iter().any(|diagnostic| diagnostic
                .message
                .contains("the method `m` of the class `Tooled` read as a value")),
            "{source}\n{diagnostics:#?}"
        );
    }
    // A built-in class's, read so, lowers (the guard's other edge).
    lowered_with(
        "export function f(u: Map<string, number>): string {\n  return typeof u.get;\n}\n",
        &[],
    );
}

#[test]
fn a_packages_class_method_by_a_key_beside_other_values_through_question_dot_is_read_by_name() {
    // A call by a key of several names (`keyed_calls`, INT-085, D-507)
    // reads a name as its property's value through `?.` or `!` by
    // `own_calls`' rule, a package's class's method too (I-437, INT-087):
    // the back end's read by name finds the prototype's method (parity
    // 767, SUB-2518 where it does not yet).
    for call in ["u[k]?.() ?? 9", "u[k]!()"] {
        let source = format!(
            "{IMPORT}type B = {{ m?: () => number; n?: () => number }};\nfunction f(u: kit.Tooled | B, k: \"m\" | \"n\"): number {{\n  return {call};\n}}\n"
        );
        let typed_ast = lowered_with(&source, &[two_methods_class()]);
        assert!(own_property_calls(&typed_ast) > 0, "{source}");
    }
    // Its plain call by the key's names: each name's dispatch, the class's
    // method called by name and the object's field held.
    let source = format!(
        "{IMPORT}type B = {{ m: () => number; n: () => number }};\nfunction f(u: kit.Tooled | B, k: \"m\" | \"n\"): number {{\n  return u[k]();\n}}\n"
    );
    lowered_with(&source, &[two_methods_class()]);
}

#[test]
fn a_packages_class_method_beside_other_values_through_question_dot_is_read_by_name() {
    // `own_calls` reads the property of a package's class as of the
    // script's (I-375, I-437, INT-087): `?.` and `!`, beside an object
    // type's optional member and beside a primitive, whose method its own
    // group calls by its tag.
    for (other, call) in [
        ("{ m?: () => number }", "u.m?.() ?? 9"),
        ("{ m?: () => number }", "u.m!()"),
        ("{ m?: () => number }", "(u.m)?.() ?? 9"),
        ("{ m: () => number }", "u.m?.() ?? 9"),
    ] {
        let source = format!(
            "{IMPORT}type B = {other};\nfunction f(u: kit.Tooled | B): number {{\n  return {call};\n}}\n"
        );
        let typed_ast = lowered_with(&source, &[methods_class()]);
        assert!(own_property_calls(&typed_ast) > 0, "{source}");
    }
    // Its plain call is the dispatch by class (the guard's other edge).
    let source = format!(
        "{IMPORT}type B = {{ m: () => number }};\nfunction f(u: kit.Tooled | B): number {{\n  return u.m();\n}}\n"
    );
    lowered_with(&source, &[methods_class()]);
    // A package's class's method alone, required, through `?.`: the class's
    // route, no own-property read (no other value holds it otherwise).
    let source =
        format!("{IMPORT}function f(u: kit.Tooled): number {{\n  return u.m?.() ?? 9;\n}}\n");
    let typed_ast = lowered_with(&source, &[methods_class()]);
    assert_eq!(own_property_calls(&typed_ast), 0, "{source}");
}

#[test]
fn a_packages_class_optional_method_through_question_dot_is_read_by_name() {
    // A package's class's optional method (`m?(): number`), which its
    // implementation may leave out: the own-property read gives the
    // method or `undefined`, as JavaScript reads it (I-437, INT-087),
    // alone and beside a string, whose `at` its tag's group calls.
    let mut declaration = PackageDeclaration::with_package(KIT);
    let (name, mut symbol) = class("Tooled", Vec::new(), Vec::new(), None);
    if let TypeKind::Class { methods, .. } = &mut symbol.kind {
        let mut at = method(vec![Param::new("i", Type::Number)], Type::String);
        at.optional = true;
        methods.insert("at".to_string(), at);
    }
    declaration.types.extend([(name, symbol)]);
    for (receiver, call) in [
        ("kit.Tooled", "u.at?.(0) ?? \"n\""),
        ("kit.Tooled | string", "u.at?.(0) ?? \"n\""),
        ("kit.Tooled", "u.at!(0)"),
    ] {
        let source =
            format!("{IMPORT}function f(u: {receiver}): string {{\n  return {call};\n}}\n");
        let typed_ast = lowered_with(&source, std::slice::from_ref(&declaration));
        assert!(own_property_calls(&typed_ast) > 0, "{source}");
    }
}

#[test]
fn a_callers_interface_method_beside_a_property_is_read_by_name() {
    // `own_calls`' plain rule (I-441, INT-087) takes a caller's interface
    // dispatched through a vtable, whose objects hold the method by name,
    // as the script's.
    let mut declaration = PackageDeclaration::with_package(KIT);
    declaration.types.extend([interface(
        "Runner",
        Vec::new(),
        vec![(
            "run",
            method(vec![Param::new("x", Type::Number)], Type::Number),
        )],
        Vec::new(),
    )]);
    let source = format!(
        "{IMPORT}type B = {{ run: (x: number) => number }};\nfunction f(u: kit.Runner | B): number {{\n  return u.run(1);\n}}\n"
    );
    let typed_ast = lowered_with(&source, std::slice::from_ref(&declaration));
    assert!(own_property_calls(&typed_ast) > 0, "{source}");
}

#[test]
fn a_package_class_extends_its_parent_at_its_parameter_as_the_checker_reads_it() {
    // (INT-091's rust review, round 3.) A package's class extends its
    // parent through the global `var` of the parent (`extends
    // __submilli_parent_N<U>`), a value whose construct signatures make
    // the base: the parameter is passed to the parent's as the checker
    // resolves the base. A parent whose parameter is a variadic element
    // beside a fixed one makes `Sub<number[]>` refused (D-693); `Tagged`
    // over `Holder`, which uses its own plainly, is lowered (above).
    let mut kit = kit();
    let framed_rest = Type::Function {
        generics: GenericParameters::default(),
        params: vec![Type::Tuple(submilli_front_end::types::TupleType {
            variadic: Some(submilli_front_end::types::Variadic {
                at: 1,
                ty: Box::new(var("A")),
            }),
            elements: vec![Type::String],
            optional: 0,
        })],
        optional: 0,
        ret: Box::new(Type::Number),
        predicate: None,
        has_rest: true,
    };
    kit.types.extend([
        class("Framed", vec!["A"], vec![("f", framed_rest)], None),
        class(
            "Sub",
            vec!["U"],
            Vec::new(),
            Some(ClassExtends {
                parent: kit_name("Framed"),
                args: vec![var("U")],
            }),
        ),
    ]);
    kit.values.extend([constant(
        "sub",
        class_ref("Sub", vec![array_of(Type::Number)]),
    )]);
    let (_, diagnostics) = inferred_with(&format!("{IMPORT}const s = kit.sub;\n"), &[kit]);
    assert!(
        diagnostics.iter().any(|diagnostic| diagnostic
            .notes
            .iter()
            .any(|(_, note)| note.contains("binds a type parameter"))),
        "{diagnostics:#?}"
    );
}

/// The bounds of the script's `main` in `typed_ast`, by type parameter.
fn main_bounds(typed_ast: &TypedAst) -> BTreeMap<String, Type> {
    let main = typed_ast
        .functions
        .iter()
        .find(|function| function.name.name == "main")
        .expect("a main");
    main.generics
        .constraints
        .iter()
        .map(|(name, bound)| (name.clone(), bound.clone()))
        .collect()
}

#[test]
fn the_type_arguments_the_entry_passes_a_generic_main_are_tested() {
    // The entry call passes each type parameter of a script's `main` its
    // bound, or `unknown` where it has none or the bound names a type
    // parameter that no function type within it declares (upstream's
    // `entry_type_arguments`): each has its runtime test, as a generic
    // call's type argument has (INT-009). The bounds name members nothing
    // else of the program names.
    for (source, tested, untested) in [
        (
            "function main<T extends { entryOnly: string }>(): number {\n  return 0;\n}\n",
            &["T"][..],
            &[][..],
        ),
        // A function type's own type parameters, at any depth of function
        // types, are its own.
        (
            "function main<T extends { f: <U>(u: U) => U }>(): number {\n  return 0;\n}\n",
            &["T"],
            &[],
        ),
        (
            "function main<T extends { f: <U>(g: <V>(v: V) => U) => U }>(): number {\n  return 0;\n}\n",
            &["T"],
            &[],
        ),
        // Another type parameter, wherever the bound holds it.
        (
            "function main<A, T extends { f: (a: A) => A }>(): number {\n  return 0;\n}\n",
            &[],
            &["T"],
        ),
        (
            "function main<A, T extends { f: <U>(g: (v: A) => U) => U }>(): number {\n  return 0;\n}\n",
            &[],
            &["T"],
        ),
        (
            "function main<A, B extends A[], C extends [string, A], D extends { held: A } | null, E extends Set<A>, F extends { [key: string]: A }>(): number {\n  return 0;\n}\n",
            &[],
            &["B", "C", "D", "E", "F"],
        ),
        // A generic interface's or alias's arguments, an object type with
        // both kinds of index signature, a readonly array: a parameter
        // they hold is free, a closed type is not.
        (
            "interface Held<X> { heldOnly: X }\ntype Boxed<X> = { boxedOnly: X };\nfunction main<A, T extends Held<A>, U extends Boxed<A>, V extends { [key: string]: A; [index: number]: A }, W extends readonly A[]>(): number {\n  return 0;\n}\n",
            &[],
            &["T", "U", "V", "W"],
        ),
        (
            "interface Held<X> { heldOnly: X }\ntype Boxed<X> = { boxedOnly: X };\nfunction main<T extends Held<string>, U extends Boxed<number>, V extends { [key: string]: boolean; [index: number]: boolean }, W extends readonly string[]>(): number {\n  return 0;\n}\n",
            &["T", "U", "V", "W"],
            &[],
        ),
        // A function type's names are its own only within it: a sibling
        // part names the outer parameter, in either order of the parts.
        (
            "function main<U, T extends { a: <U>(u: U) => U; b: (u: U) => U }>(): number {\n  return 0;\n}\n",
            &[],
            &["T"],
        ),
        (
            "function main<U, T extends { a: (u: U) => U; b: <U>(u: U) => U }>(): number {\n  return 0;\n}\n",
            &[],
            &["T"],
        ),
        (
            "function main<U, T extends { f: (g: <U>(u: U) => U, h: U) => void }>(): number {\n  return 0;\n}\n",
            &[],
            &["T"],
        ),
    ] {
        let typed_ast = lowered(source);
        let bounds = main_bounds(&typed_ast);
        for name in tested {
            assert!(
                typed_ast
                    .runtime_type_tests
                    .contains_key(bounds[*name].peel()),
                "{source}: {name}'s bound is tested"
            );
        }
        for name in untested {
            assert!(
                !typed_ast
                    .runtime_type_tests
                    .contains_key(bounds[*name].peel()),
                "{source}: {name}'s bound is no type argument of the entry's"
            );
        }
        if !untested.is_empty() {
            assert!(
                typed_ast.runtime_type_tests.contains_key(&Type::Unknown),
                "{source}: `unknown` is passed in its place"
            );
        }
    }
    // A type parameter with no bound is passed `unknown`.
    let typed_ast = lowered("function main<T>(): number {\n  return 0;\n}\n");
    assert!(typed_ast.runtime_type_tests.contains_key(&Type::Unknown));
    let typed_ast = lowered("function main(): number {\n  return 0;\n}\n");
    assert!(!typed_ast.runtime_type_tests.contains_key(&Type::Unknown));
}

#[test]
fn only_mains_type_parameters_are_the_entrys() {
    // Another generic function's bound is passed by its callers alone.
    let typed_ast = lowered(
        "function other<T extends { otherOnly: string }>(): number {\n  return 0;\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    let other = typed_ast
        .functions
        .iter()
        .find(|function| function.name.name == "other")
        .expect("other");
    let bound = other.generics.constraints.get("T").expect("a bound");
    assert!(!typed_ast.runtime_type_tests.contains_key(bound.peel()));
}

#[test]
fn a_large_generic_main_bound_is_decided_within_the_type_limits() {
    // A large bound within the type limits (which cap the nesting at 512
    // levels): many sibling and nested generic function types, the deepest
    // naming the outer parameter, is decided as a small one is (INT-009).
    let depth = 200;
    let width = 2_000;
    let mut nested = String::from("A");
    for level in (0..depth).rev() {
        nested = format!("<N{level}>(x: N{level}, y: {nested}) => N{level}");
    }
    let mut fields: Vec<String> = (0..width)
        .map(|index| format!("f{index}: <W{index}>(w: W{index}) => W{index}"))
        .collect();
    fields.push(format!("deep: {nested}"));
    let source = format!(
        "function main<A, T extends {{ {} }}>(): number {{\n  return 0;\n}}\n",
        fields.join("; ")
    );
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    let bounds = main_bounds(&typed_ast);
    assert!(
        !typed_ast
            .runtime_type_tests
            .contains_key(bounds["T"].peel())
    );
    assert!(typed_ast.runtime_type_tests.contains_key(&Type::Unknown));
}

#[test]
fn a_prelude_wrapper_s_test_admits_a_shape() {
    // A value of a prelude wrapper of a primitive is the primitive or an
    // object with the wrapper's members, a class instance among them, so
    // the wrapper's test allows a shape (upstream's `is_wrapper_interface`;
    // INT-009, parity `965`). An interface whose only carriers are host
    // values keeps a test that allows none (`lowering_global_scope.rs`,
    // `FileWriter`).
    let typed_ast = lowered(
        "function f(b: Boolean, n: Number, s: String, g: BigInt): void {\n  b;\n  n;\n  s;\n  g;\n}\n",
    );
    for name in ["Boolean", "Number", "String", "BigInt"] {
        let test = interface_test(&typed_ast, &prelude_interface(name, Vec::new()));
        assert!(test.shape_allowed, "{name}");
    }
}

#[test]
fn an_object_type_the_script_writes_carries_the_values_assignable_to_it() {
    use InterfaceCarrier as Carrier;
    // A checked cast to an object type tests what TypeScript relates to it
    // (I-673, I-679, D-784): `{ length: number }` a string, an array and a
    // function; `{ tag: string }` nothing but an object, its test the
    // shape's; the weak `{ length?: number; label?: string }` what shares
    // a member, and no function, which shares none (TS2559, D-785).
    let typed_ast = lowered(
        "function f(t: unknown): number {\n  return (t as { length: number }).length;\n}\nfunction g(t: unknown): string {\n  return (t as { tag: string }).tag;\n}\nfunction h(t: unknown): number {\n  return (t as { length?: number; label?: string }).length ?? 0;\n}\n",
    );
    let sized = object(vec![("length", field(Type::Number))]);
    let carriers = &interface_test(&typed_ast, &sized).non_shape_carriers;
    for carrier in [Carrier::String, Carrier::ArrayAny, Carrier::FunctionAny] {
        assert!(carriers.contains(&carrier), "{carrier:?}: {carriers:?}");
    }
    assert!(!carriers.contains(&Carrier::Number), "{carriers:?}");
    let tagged = object(vec![("tag", field(Type::String))]);
    assert_eq!(
        typed_ast.runtime_type_tests.get(&tagged),
        Some(&shape(&tagged))
    );
    let optional = |ty: Type| ObjectField {
        optional: true,
        ..field(ty)
    };
    let weak = object(vec![
        ("label", optional(Type::String)),
        ("length", optional(Type::Number)),
    ]);
    let carriers = &interface_test(&typed_ast, &weak).non_shape_carriers;
    assert!(carriers.contains(&Carrier::String), "{carriers:?}");
    assert!(!carriers.contains(&Carrier::FunctionAny), "{carriers:?}");
}

#[test]
fn a_member_every_object_has_from_object_is_no_member_a_test_requires() {
    // `toString(): string` is `Object`'s, which every value has: optional
    // in the test, and no method the back end reads off the value (I-675,
    // D-784); of another type (`toString(): number`), which `Object`'s is
    // not assignable to, it is required. An object type with such a member
    // has its test, though no carrier sets it apart.
    // (`Odd`'s gets the warning of row `to-string-shape`.)
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(
        "interface Printable {\n  toString(): string;\n  size: number;\n}\ninterface Odd {\n  toString(): number;\n  size: number;\n}\nclass Base {\n  readonly p: unknown = 0;\n  readonly o: unknown = 0;\n  readonly s: unknown = 0;\n}\nclass Sub extends Base {\n  p: Printable;\n  o: Odd;\n  s: { toString(): string; size: number };\n  constructor(p: Printable, o: Odd, s: { toString(): string; size: number }) {\n    super();\n    this.p = p;\n    this.o = o;\n    this.s = s;\n  }\n}\nfunction g(p: Printable, o: Odd, s: { toString(): string; size: number }): void {}\n",
        FILE,
    );
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert_eq!(
        diagnostics[0].message,
        "`toString` of the type `() => number` is not used by string conversion, which calls `toString(): string`"
    );
    // (The subclass's fields, redeclared narrower, are checked where the
    // base's are written; the base's are read-only, as a writable one
    // relates invariantly, row `writable-member-invariance`, O-21,
    // PRF-020.)
    let params = &typed_ast.functions[0].params;
    let printable = interface_test(&typed_ast, &params[0].ty);
    assert!(printable.members["toString"].optional, "{printable:?}");
    assert!(!printable.methods.contains("toString"), "{printable:?}");
    assert!(!printable.members["size"].optional, "{printable:?}");
    let odd = interface_test(&typed_ast, &params[1].ty);
    assert!(!odd.members["toString"].optional, "{odd:?}");
    let structural = interface_test(&typed_ast, &params[2].ty);
    assert!(structural.members["toString"].optional, "{structural:?}");
    assert!(!structural.members["size"].optional, "{structural:?}");
}

#[test]
fn object_types_tests_grow_linearly_with_their_count_and_members() {
    // Each distinct object type a cast checks gets its own test (I-673,
    // D-784): its carriers, its function carrier and the waived members of
    // `Object` are decided once per type, at a cost in its members.
    let time = |count: usize| {
        let mut source = String::new();
        for i in 0..count {
            let mut members = String::new();
            for m in 0..20 {
                write!(members, "m{m}: number; ").unwrap();
            }
            writeln!(
                source,
                "function f{i}(t: unknown): number {{\n  return (t as {{ {members}k{i}: number; length: number }}).length;\n}}"
            )
            .unwrap();
        }
        let started = std::time::Instant::now();
        let typed_ast = lowered(&source);
        let elapsed = started.elapsed();
        assert!(typed_ast.runtime_type_tests.len() >= count);
        elapsed
    };
    let small = time(250);
    let large = time(1_000);
    // Four times the input in well under sixteen times the time.
    assert!(
        large < small * 10 + std::time::Duration::from_millis(500),
        "{small:?} {large:?}"
    );
}

#[test]
fn a_type_with_an_index_signature_is_no_weak_type() {
    use InterfaceCarrier as Carrier;
    // TypeScript's `isWeakType` (review round 1 of INT-142): a type of
    // optional members and an index signature is no weak type, so a string
    // and an array, which share no member with it but fit its index
    // signature, are assignable to it, as object type and as interface; a
    // type of optional members alone is weak, and a string, sharing none of
    // them, is not (TS2559): its test is the shape's.
    let typed_ast = lowered(
        "interface IX { [k: number]: string; n?: number }\nfunction f(t: unknown): string {\n  return (t as { [k: number]: string; n?: number })[0];\n}\nfunction g(t: unknown): string {\n  return (t as IX)[0];\n}\nfunction h(t: unknown): number {\n  return (t as { n?: number; m?: string }).n ?? 0;\n}\n",
    );
    let mut indexed = 0;
    for (ty, test) in &typed_ast.runtime_type_tests {
        let fields = match ty {
            Type::Object { fields, index, .. } if index.is_some() => fields,
            Type::InterfaceRef { name, .. } if name == "IX" => {
                let FieldNarrowingTest::Interface(test) = test else {
                    panic!("{ty}: {test:#?}");
                };
                assert!(
                    test.non_shape_carriers.contains(&Carrier::String),
                    "{ty}: {test:#?}"
                );
                assert!(
                    test.non_shape_carriers
                        .iter()
                        .any(|carrier| matches!(carrier, Carrier::Array(_) | Carrier::ArrayAny)),
                    "{ty}: {test:#?}"
                );
                indexed += 1;
                continue;
            }
            Type::Object { fields, .. } => {
                if fields.contains_key("m") {
                    assert_eq!(test, &shape(ty), "{ty}");
                    indexed += 1;
                }
                continue;
            }
            _ => continue,
        };
        assert!(fields.contains_key("n"));
        let FieldNarrowingTest::Interface(test) = test else {
            panic!("{ty}: {test:#?}");
        };
        assert!(
            test.non_shape_carriers.contains(&Carrier::String),
            "{ty}: {test:#?}"
        );
        assert!(
            test.non_shape_carriers
                .iter()
                .any(|carrier| matches!(carrier, Carrier::Array(_) | Carrier::ArrayAny)),
            "{ty}: {test:#?}"
        );
        indexed += 1;
    }
    assert_eq!(indexed, 3);
}

#[test]
fn an_intersection_of_object_types_carries_the_values_assignable_to_it() {
    use InterfaceCarrier as Carrier;
    // An intersection of object types, flattened to one object type, has
    // the carriers TypeScript relates to it, as an object type written
    // whole has (INT-142's review, round 1; I-673, D-784): a string and an
    // array have `length`, and `a` is optional.
    let typed_ast = lowered(
        "function f(t: unknown): number {\n  return (t as { length: number } & { a?: number }).length;\n}\n",
    );
    let optional = ObjectField {
        optional: true,
        ..field(Type::Number)
    };
    let both = object(vec![("a", optional), ("length", field(Type::Number))]);
    let carriers = &interface_test(&typed_ast, &both).non_shape_carriers;
    for carrier in [Carrier::String, Carrier::ArrayAny] {
        assert!(carriers.contains(&carrier), "{carrier:?}: {carriers:?}");
    }
}

#[test]
fn an_object_literal_of_the_shape_does_not_decide_the_object_types_test() {
    use InterfaceCarrier as Carrier;
    // `{ length: 0 }`'s type lowers to the written `{ length: number }`, but
    // TypeScript relates no string or array to an object literal's type
    // (INT-142's behavior review, round 2): lowered first, it is not the
    // instance the test asks about, and the written type's is.
    let typed_ast = lowered(
        "function zero(): number {\n  const z = { length: 0 };\n  return z.length;\n}\nfunction f(t: unknown): number {\n  return (t as { length: number }).length;\n}\n",
    );
    let sized = object(vec![("length", field(Type::Number))]);
    let carriers = &interface_test(&typed_ast, &sized).non_shape_carriers;
    for carrier in [Carrier::String, Carrier::ArrayAny] {
        assert!(carriers.contains(&carrier), "{carrier:?}: {carriers:?}");
    }
    // A variable's declared type is the literal's widened type, no object
    // literal's (`getWidenedTypeOfObjectLiteral` keeps no `ObjectLiteral`
    // flag), to which TypeScript relates a string: `typeof z` is taken.
    let typed_ast = lowered(
        "function f(t: unknown, n: number): number {\n  const z = { length: n };\n  return (t as typeof z).length + z.length;\n}\n",
    );
    let carriers = &interface_test(&typed_ast, &sized).non_shape_carriers;
    assert!(carriers.contains(&Carrier::String), "{carriers:?}");
}

#[test]
fn an_intersection_is_weak_only_where_each_part_is() {
    use InterfaceCarrier as Carrier;
    // TypeScript's `isWeakType` of an intersection (INT-142's behavior
    // review, round 2): `{ zz?: number } & Empty`, of a part with no
    // member, is not weak, so a number, sharing no member, is assignable;
    // `{ zz?: number }` alone is weak, and a number is not (TS2559). Both
    // lower to one object type, whose values are each one's (the
    // intersection's number is assignable to `{ zz?: number }`, which
    // shares its member): its one test carries a number whichever of the
    // two is lowered first (INT-142's rust review, round 3).
    let intersection = "function f(x: unknown): number {\n  const o = x as { zz?: number } & Empty;\n  return 1;\n}\n";
    let weak_alone =
        "function g(x: unknown): number {\n  return (x as { zz?: number }).zz ?? 0;\n}\n";
    let optional = ObjectField {
        optional: true,
        ..field(Type::Number)
    };
    let weak = object(vec![("zz", optional)]);
    for source in [
        format!("interface Empty {{}}\n{intersection}{weak_alone}"),
        format!("interface Empty {{}}\n{weak_alone}{intersection}"),
    ] {
        let typed_ast = lowered(&source);
        let tests: Vec<&FieldNarrowingTest> = typed_ast
            .runtime_type_tests
            .iter()
            .filter(|(ty, _)| ty.peel() == &weak)
            .map(|(_, test)| test)
            .collect();
        assert_eq!(tests.len(), 1, "{tests:#?}");
        let FieldNarrowingTest::Interface(test) = tests[0] else {
            panic!("{tests:#?}");
        };
        assert!(
            test.non_shape_carriers.contains(&Carrier::Number),
            "{source}{test:#?}"
        );
    }
    // The weak type alone carries no number.
    let typed_ast = lowered(weak_alone);
    assert!(
        typed_ast
            .runtime_type_tests
            .iter()
            .filter(|(ty, _)| ty.peel() == &weak)
            .all(
                |(_, test)| !matches!(test, FieldNarrowingTest::Interface(test)
                if test.non_shape_carriers.contains(&Carrier::Number))
            ),
        "{:#?}",
        typed_ast.runtime_type_tests
    );
}

#[test]
fn a_match_arrays_carrier_is_dropped_by_any_instances_arrays_in_either_order() {
    use InterfaceCarrier as Carrier;
    // `{ index?: number }`, weak, holds a match array (the host's, which
    // has `index`) and no array; `{ index?: number } & Empty`, not weak,
    // holds arrays. Both lower to one object type, whose test carries the
    // arrays, and a match array is an array: its own carrier adds nothing,
    // whichever is lowered first (INT-142's rust review, round 4).
    let weak =
        "function weak(v: unknown): number {\n  return (v as { index?: number }).index ?? 1;\n}\n";
    let strong = "function strong(v: unknown): number {\n  return (v as { index?: number } & Empty).index ?? 2;\n}\n";
    let main = "function main(): number {\n  const m = /a/.exec(\"ab\");\n  const n = m === null ? 0 : m.index + 1;\n  return weak({}) + strong([1]) + n;\n}\n";
    let optional = ObjectField {
        optional: true,
        ..field(Type::Number)
    };
    let tested = object(vec![("index", optional)]);
    for source in [
        format!("interface Empty {{}}\n{weak}{strong}{main}"),
        format!("interface Empty {{}}\n{strong}{weak}{main}"),
    ] {
        let typed_ast = lowered(&source);
        let tests: Vec<&FieldNarrowingTest> = typed_ast
            .runtime_type_tests
            .iter()
            .filter(|(ty, _)| ty.peel() == &tested)
            .map(|(_, test)| test)
            .collect();
        assert_eq!(tests.len(), 1, "{tests:#?}");
        let FieldNarrowingTest::Interface(test) = tests[0] else {
            panic!("{tests:#?}");
        };
        let carriers = &test.non_shape_carriers;
        assert!(carriers.contains(&Carrier::ArrayAny), "{source}{test:#?}");
        assert!(
            !carriers.contains(&Carrier::RegExpMatch)
                && !carriers.contains(&Carrier::RegExpMatchArray),
            "{source}{test:#?}"
        );
    }
}

/// The prelude's `Iterable<T>` is carried by what the checker relates to it, an
/// array and a tuple among them (INT-186, D-1290): by its instance, and by its
/// generic form, which the back end asks of an instance inside another type,
/// an array of the element. An interface of another `iterator` has no array.
#[test]
fn an_iterable_is_carried_by_an_array_of_its_element() {
    use InterfaceCarrier as Carrier;
    let source = "interface Other<T> { iterator(): Iterator<T> }\nfunction f<T>(a: Record<string, Iterable<number>>, b: Record<string, Iterable<T>>, c: Record<string, Other<number>>): void {\n  const xs: number[] = [1];\n  const s = new Set<number>();\n  xs;\n  s;\n  a;\n  b;\n  c;\n}\n";
    let typed_ast = lowered(source);
    let carriers: Vec<(String, &BTreeSet<Carrier>)> = typed_ast
        .runtime_type_tests
        .iter()
        .filter_map(|(ty, test)| match test {
            FieldNarrowingTest::Interface(test) => Some((ty.to_string(), &test.non_shape_carriers)),
            _ => None,
        })
        .collect();
    let of = |name: &str| {
        let found: Vec<_> = carriers.iter().filter(|(ty, _)| ty == name).collect();
        assert_eq!(found.len(), 1, "{name}: {carriers:#?}");
        found[0].1
    };
    assert!(
        of("Iterable<number>").contains(&Carrier::Array(array_of(Type::Number))),
        "{carriers:#?}"
    );
    assert!(
        carriers.iter().any(|(ty, carriers)| {
            ty.starts_with("Iterable<")
                && ty != "Iterable<number>"
                && carriers.iter().any(|carrier| {
                    matches!(carrier, Carrier::Array(Type::Array(element)) if matches!(**element, Type::TypeVar(_)))
                })
        }),
        "{carriers:#?}"
    );
    assert!(
        !of("Other<number>")
            .iter()
            .any(|carrier| matches!(carrier, Carrier::Array(_) | Carrier::ArrayAny)),
        "{carriers:#?}"
    );
}

/// The carriers that each interface instance of `source` has, by its type.
fn interface_carriers(source: &str) -> Vec<(String, BTreeSet<InterfaceCarrier>)> {
    lowered(source)
        .runtime_type_tests
        .iter()
        .filter_map(|(ty, test)| match test {
            FieldNarrowingTest::Interface(test) => {
                Some((ty.to_string(), test.non_shape_carriers.clone()))
            }
            _ => None,
        })
        .collect()
}

/// A `Map`'s entry is an `Iterable` of its key and its value (row
/// `named-iterator-protocol`): one map of what the inner `Iterable` iterates
/// carries an `Iterable` of one, as its values are tested, beside the maps of
/// each other form of the element.
#[test]
fn an_iterable_of_iterables_is_carried_by_one_map_of_what_they_iterate() {
    use InterfaceCarrier as Carrier;
    let either = || Type::Union(vec![Type::Number, Type::String]);
    let carriers = interface_carriers(
        "interface Sized<T> extends Iterable<T> { readonly size: number }\nfunction f(a: Record<string, Iterable<Iterable<string | number>>>, b: Record<string, Sized<Iterable<number>>>, c: Record<string, Iterable<Iterable<number> | readonly boolean[]>>): void {\n  a;\n  b;\n  c;\n}\n",
    );
    let maps = |name: &str| -> Vec<Carrier> {
        let found: Vec<_> = carriers.iter().filter(|(ty, _)| ty == name).collect();
        assert_eq!(found.len(), 1, "{name}: {carriers:#?}");
        found[0]
            .1
            .iter()
            .filter(|carrier| matches!(carrier, Carrier::Map(..) | Carrier::MapAny))
            .cloned()
            .collect()
    };
    assert_eq!(
        maps("Iterable<Iterable<number | string>>"),
        [Carrier::Map(either(), either())]
    );
    assert_eq!(
        maps("Sized<Iterable<number>>"),
        [Carrier::Map(Type::Number, Type::Number)]
    );
    // (The candidates of the array's form are tried, as of any type of an
    // element: the literals of `boolean` too.)
    let of_union = maps("Iterable<readonly boolean[] | Iterable<number>>");
    for ty in [Type::Number, Type::Boolean] {
        let map = Carrier::Map(ty.clone(), ty);
        assert!(of_union.contains(&map), "{of_union:#?}");
    }
}

/// The carriers of an `Iterable` nested deeper than the pin relates its types
/// (past 100 levels it takes them as related) are as many at each level.
#[test]
fn the_carriers_of_a_deeply_nested_iterable_are_few() {
    for (name, levels) in [("Iterable", 120), ("Iterable", 240), ("Tagged", 120)] {
        let nested = format!(
            "{}number{}",
            format!("{name}<").repeat(levels),
            ">".repeat(levels)
        );
        let carriers = interface_carriers(&format!(
            "interface Tagged<T> extends Iterable<T> {{ tag?: number }}\nfunction f(e: {nested}): number {{ let c = 0; for (const x of e) c++; return c; }}\n"
        ));
        assert!(!carriers.is_empty(), "{name}, {levels}");
        for (_, carriers) in &carriers {
            let of_entries = carriers.iter().filter(|carrier| {
                matches!(
                    carrier,
                    InterfaceCarrier::Map(..) | InterfaceCarrier::Array(_)
                )
            });
            let count = of_entries.count();
            assert!(count <= 2, "{name}, {levels}: {count}");
        }
    }
}

/// The maps that carry `name`, an interface of `source`.
fn maps_of(source: &str, name: &str) -> Vec<InterfaceCarrier> {
    let carriers = interface_carriers(source);
    let found: Vec<_> = carriers.iter().filter(|(ty, _)| ty == name).collect();
    assert_eq!(found.len(), 1, "{name}: {carriers:#?}");
    let maps = found[0].1.iter().filter(|carrier| {
        matches!(
            carrier,
            InterfaceCarrier::Map(..) | InterfaceCarrier::MapAny
        )
    });
    maps.cloned().collect()
}

/// A candidate that fits no other one is asked about alone (I-119), and no
/// pair that fits is left out: where a parameter of `any` is no stand-in for
/// one of `void`, which a call may leave out, and where both are needed.
#[test]
fn the_maps_that_satisfy_an_interface_are_found_by_each_half() {
    use InterfaceCarrier as Carrier;
    let of = |members: &str| {
        maps_of(
            &format!("interface Store {{ {members} }}\nfunction f(s: Store): void {{ s; }}\n"),
            "Store",
        )
    };
    // A call may leave out the value of a map whose values are `void`, and the
    // key of one whose keys are: the one pair that fits, where neither half
    // does beside an `any`.
    let left_out = maps_of(
        "interface Cell<T> { set(v: T): void; get(): T | undefined }\nfunction f(c: Cell<void>): void { c; }\n",
        "Cell<void>",
    );
    let absent = || Type::Union(vec![Type::Undefined, Type::Void]);
    assert_eq!(left_out, [Carrier::Map(absent(), absent())]);
    // The value and the key of a `forEach`'s callback.
    let each = of("forEach(call: (value: number, key: string) => void): void;");
    assert!(
        each.contains(&Carrier::Map(Type::String, Type::Number)),
        "{each:#?}"
    );
    assert!(
        !each.contains(&Carrier::Map(Type::Number, Type::String)),
        "{each:#?}"
    );
    // A value that no map gives, and one that none takes.
    assert_eq!(of("get(key: string): number; size: string;"), []);
    let never = of("get(key: string): undefined; has(key: never): boolean;");
    assert!(
        never.contains(&Carrier::Map(Type::String, Type::Undefined)),
        "{never:#?}"
    );
}

/// A union of a thousand literals is a thousand questions about a map, not
/// their square: 2.3 GB of the checker's types before (I-119).
#[test]
fn the_maps_that_satisfy_an_interface_of_many_literals_are_few_questions() {
    let started = std::time::Instant::now();
    let literals: Vec<String> = (0..2_000).map(|index| format!("\"s{index}\"")).collect();
    let maps = maps_of(
        &format!(
            "interface Many {{ get(k: string): {} }}\nfunction f(s: Many): void {{ s; }}\n",
            literals.join(" | ")
        ),
        "Many",
    );
    // (A map's `get` gives `undefined` too.)
    assert_eq!(maps, []);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(4),
        "{:?}",
        started.elapsed()
    );
}
