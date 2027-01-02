//! The bounds of the type lowering on declarations a caller supplies
//! (INT-005): a declaration may be large or deep where the script that
//! names it is a few bytes. What the lowering builds of one stays within
//! the contract's type limits and the recursion bounds, and what it
//! means does not depend on the order of the script's statements. (What
//! the copies of a declaration's types cost is the program's memory,
//! `tests/budgets.rs`, D-2112.)

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::runtime;
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::typed_ast::{FieldNarrowingTest, InterfaceCarrier};
use submilli_front_end::{
    AccessorSig, ClassExtends, Diagnostic, Dispatch, FieldSig, FileId, GenericParameters,
    MangledName, MethodSig, ObjectField, Package, PackageDeclaration, Param, PropertySig, Span,
    Type, TypeKind, TypeSymbol, TypedAst, ValueKind, ValueSymbol, Visibility, mangle,
};
use submilli_tsc::Features;
use submilli_tsc::SyntaxTree;
use submilli_tsc::typechecker::infer::infer_with_features;

const FILE: FileId = FileId(4);
const KIT: &str = "@acme/kit";
const IMPORT: &str = "import * as kit from \"@acme/kit\";\n";

/// How long a compile of these inputs may take here: each ran for longer
/// before its walk was bounded.
const SOON: Duration = Duration::from_secs(10);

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

fn interface(
    name: &str,
    generics: Vec<&str>,
    methods: Vec<(String, MethodSig)>,
    properties: Vec<(String, PropertySig)>,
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
            methods: methods.into_iter().collect(),
            properties: properties.into_iter().collect(),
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
    fields: Vec<(String, Type)>,
    accessors: Vec<AccessorSig>,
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
                .map(|(name, ty)| (name, class_field(ty)))
                .collect(),
            narrowing_checks: BTreeMap::new(),
            methods: BTreeMap::new(),
            method_visibility: BTreeMap::new(),
            accessors,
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

fn object_of(fields: usize) -> Type {
    Type::Object {
        more_indexes: Vec::new(),
        fields: (0..fields)
            .map(|index| {
                (
                    format!("f{index}"),
                    ObjectField {
                        ty: Type::Number,
                        optional: false,
                        readonly: false,
                        method: false,
                    },
                )
            })
            .collect(),
        index: None,
    }
}

fn accessor_class(fields: usize) -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package(KIT);
    let names: Vec<String> = (0..fields).map(|index| format!("a{index}")).collect();
    declaration.types.extend([class(
        "Acc",
        Vec::new(),
        names
            .iter()
            .map(|name| (name.clone(), Type::Number))
            .collect(),
        names
            .iter()
            .map(|name| AccessorSig::Getter {
                abstract_member: false,
                private_name: false,
                name: name.clone(),
                ret_ty: Type::Number,
            })
            .collect(),
        None,
    )]);
    declaration
        .values
        .extend([constant("acc", class_ref("Acc", Vec::new()))]);
    declaration
}

fn absent() -> Type {
    Type::InterfaceRef {
        mangled: mangle::package_symbol("@t/absent", "Gone"),
        package: Package("@t/absent".to_string()),
        name: "Gone".to_string(),
        args: Vec::new(),
    }
}

fn alias(name: &str, ty: Type) -> (String, TypeSymbol) {
    type_symbol(
        name,
        TypeKind::Alias {
            generics: GenericParameters::default(),
            ty,
            doc: None,
        },
    )
}

fn alias_ref(name: &str) -> Type {
    Type::AliasRef {
        mangled: kit_name(name),
        package: Package(KIT.to_string()),
        name: name.to_string(),
        args: Vec::new(),
    }
}

/// The outcome of the compile of `source` with `extra`, and how long it
/// took.
fn timed(
    source: &str,
    extra: &[PackageDeclaration],
) -> (
    Result<(TypedAst, Vec<Diagnostic>), CompilerFailure>,
    Duration,
) {
    let started = Instant::now();
    let outcome = try_inferred_with(source, extra);
    (outcome, started.elapsed())
}

#[test]
fn a_class_of_many_accessors_is_read_once() {
    // 160,000 fields, each an accessor: the accessors' names are looked
    // up, not scanned at each field (22 s before).
    let package = accessor_class(160_000);
    let (outcome, elapsed) = timed(&format!("{IMPORT}const c = kit.acc;\n"), &[package]);
    let (typed_ast, diagnostics) = outcome.unwrap();
    assert_eq!(diagnostics, []);
    // An accessor is no field of the class's object type.
    assert_eq!(
        typed_ast.runtime_class_fields.values().collect::<Vec<_>>(),
        [&Type::Object {
            more_indexes: Vec::new(),
            fields: BTreeMap::new(),
            index: None,
        }]
    );
    assert!(elapsed < SOON, "{elapsed:?}");
}

#[test]
fn a_substituted_member_is_never_built_past_the_type_limits() {
    // A member whose type in the instance has no lowering (it names a
    // type no supplied package declares) is the declaration's with the
    // type argument written at each of the type parameter's places:
    // 20,000 places and an argument of 20,000 fields are 400 million
    // parts, and the count ends the build at the fourth.
    let gone = Type::InterfaceRef {
        mangled: mangle::package_symbol("@t/absent", "Gone"),
        package: Package("@t/absent".to_string()),
        name: "Gone".to_string(),
        args: Vec::new(),
    };
    let mut places = vec![gone];
    places.resize(20_001, var("T"));
    let mut declaration = PackageDeclaration::with_package(KIT);
    declaration.types.extend([interface(
        "Many",
        vec!["T"],
        Vec::new(),
        vec![(
            "all".to_string(),
            property(Type::Tuple(places.into()), false),
        )],
    )]);
    declaration
        .values
        .extend([constant("many", kit_ref("Many", vec![object_of(20_000)]))]);
    let (outcome, elapsed) = timed(&format!("{IMPORT}const m = kit.many;\n"), &[declaration]);
    match outcome {
        Err(CompilerFailure::Limit { message, .. }) => assert_eq!(
            message,
            "type is larger than the compiler limit of 65536 parts"
        ),
        other => panic!("{:?}", other.map(|(_, diagnostics)| diagnostics)),
    }
    assert!(elapsed < SOON, "{elapsed:?}");
}

#[test]
fn the_tables_are_the_same_in_any_order_of_statements() {
    // The runtime tests and the class tables are built when the script is
    // lowered, from the set of its types: the order of statements decides
    // no test, no kind of test (`Shape` or `Representation`) and no entry.
    let reference = |name: &str, args: Vec<Type>| kit_ref(name, args);
    let field = |ty: Type| ObjectField {
        ty,
        optional: false,
        readonly: false,
        method: false,
    };
    let mut declaration = PackageDeclaration::with_package(KIT);
    let looped = Type::Object {
        more_indexes: Vec::new(),
        fields: [("p".to_string(), field(reference("Loop", Vec::new())))].into(),
        index: None,
    };
    declaration.types.extend([
        // An interface that holds an object type that holds it.
        interface(
            "Loop",
            Vec::new(),
            Vec::new(),
            vec![("q".to_string(), property(looped.clone(), false))],
        ),
        interface(
            "Inner",
            Vec::new(),
            Vec::new(),
            vec![("length".to_string(), property(Type::Number, false))],
        ),
        interface(
            "Outer",
            Vec::new(),
            Vec::new(),
            vec![(
                "p".to_string(),
                property(
                    Type::union(vec![reference("Inner", Vec::new()), Type::Undefined]),
                    true,
                ),
            )],
        ),
        // An interface whose member names its type parameter.
        interface(
            "Sink",
            vec!["T"],
            vec![(
                "includes".to_string(),
                method(vec![Param::new("x", var("T"))], Type::Boolean),
            )],
            Vec::new(),
        ),
    ]);
    declaration.values.extend([
        constant("held", looped),
        constant("looped", reference("Loop", Vec::new())),
        constant("outer", reference("Outer", Vec::new())),
        constant(
            "refined",
            Type::Refined {
                original: Box::new(Type::Unknown),
                ty: Box::new(reference("Outer", Vec::new())),
            },
        ),
    ]);
    let tables = |statements: &[&str]| {
        let source = format!("{IMPORT}{}", statements.concat());
        let (typed_ast, diagnostics) =
            try_inferred_with(&source, std::slice::from_ref(&declaration)).unwrap();
        assert_eq!(diagnostics, [], "{source}");
        (typed_ast.runtime_type_tests, typed_ast.runtime_class_fields)
    };
    for statements in [
        ["const a = kit.held;\n", "const b = kit.looped;\n"],
        ["const a = kit.refined;\n", "const b = kit.outer;\n"],
        // Two type parameters of one name and different bounds are one
        // reference to the interface.
        [
            "function f<T extends string>(h: kit.Sink<T> | undefined): string {\n  return String(h);\n}\n",
            "function g<T extends number>(h: kit.Sink<T> | undefined): string {\n  return String(h);\n}\n",
        ],
    ] {
        let [first, second] = statements;
        assert!(
            tables(&[first, second]) == tables(&[second, first]),
            "{first}"
        );
    }
    // The reference that names a type parameter has its interface's
    // generic form: the carriers its name gives, where one at a type has
    // those TypeScript's assignability finds.
    let carriers = |annotation: &str| {
        let (tests, _) = tables(&[&format!(
            "function f<T extends string>(h: {annotation}): void {{\n  h;\n}}\n"
        )]);
        tests
            .into_iter()
            .find_map(|(key, test)| match (key, test) {
                (Type::InterfaceRef { name, .. }, FieldNarrowingTest::Interface(test))
                    if name == "Sink" =>
                {
                    Some(test.non_shape_carriers)
                }
                _ => None,
            })
            .unwrap()
    };
    assert_eq!(carriers("kit.Sink<T>"), BTreeSet::new());
    assert!(carriers("kit.Sink<string>").contains(&InterfaceCarrier::String));
}

#[test]
fn a_runtime_test_is_within_the_type_limits() {
    // The test of an enum is the union of its members' values, a type of
    // the tree: an enum of 70,000 members has none within the limits.
    let mut declaration = PackageDeclaration::with_package(KIT);
    declaration.types.extend([type_symbol(
        "E",
        TypeKind::NumberEnum {
            variants: (0..70_000u32)
                .map(|index| (format!("M{index}"), f64::from(index)))
                .collect(),
            doc: None,
        },
    )]);
    let (outcome, elapsed) = timed(
        &format!("{IMPORT}function f(a: kit.E): void {{\n  a;\n}}\n"),
        &[declaration],
    );
    match outcome {
        Err(CompilerFailure::Limit { message, span, .. }) => {
            assert_eq!(
                message,
                "type is larger than the compiler limit of 65536 parts"
            );
            // Located at the first expression of the type.
            assert!(span.is_some());
        }
        other => panic!("{:?}", other.map(|(_, diagnostics)| diagnostics)),
    }
    assert!(elapsed < SOON, "{elapsed:?}");
    // The object type of a class's fields is one too: two fields of
    // 40,000 parts each are within the limits, and their object type is
    // not.
    let wide = || Type::Tuple(vec![Type::Number; 40_000].into());
    let mut declaration = PackageDeclaration::with_package(KIT);
    declaration.types.extend([class(
        "Wide",
        Vec::new(),
        vec![("a".to_string(), wide()), ("b".to_string(), wide())],
        Vec::new(),
        None,
    )]);
    declaration
        .values
        .extend([constant("wide", class_ref("Wide", Vec::new()))]);
    let (outcome, _) = timed(&format!("{IMPORT}const w = kit.wide;\n"), &[declaration]);
    match outcome {
        Err(CompilerFailure::Limit { message, .. }) => assert_eq!(
            message,
            "type is larger than the compiler limit of 65536 parts"
        ),
        other => panic!("{:?}", other.map(|(_, diagnostics)| diagnostics)),
    }
}

#[test]
fn the_error_of_an_unsupplied_type_quotes_its_names_shortened() {
    // A declaration's names are as long as the declaration wrote: the
    // error names the type and its package within the length every
    // refusal quotes a text at.
    let long = format!("L{}", "x".repeat(1 << 20));
    let mut declaration = PackageDeclaration::with_package(KIT);
    declaration.values.extend([(
        "level".to_string(),
        ValueSymbol {
            name: "level".to_string(),
            mangled_name: kit_name("level"),
            declaration_span: Span::at(FILE),
            kind: ValueKind::Function {
                overloads: Vec::new(),
                generics: GenericParameters::default(),
                params: Vec::new(),
                ret: Type::NumberEnum {
                    mangled: mangle::package_symbol("@t/a", &long),
                    package: Package("@t/a".to_string()),
                    name: long.clone(),
                    member: None,
                },
                type_predicate: None,
                doc: None,
            },
            type_only: false,
        },
    )]);
    // And a type of a package of such a name.
    let far = format!("@t/{}", "p".repeat(1 << 20));
    declaration.values.extend([(
        "other".to_string(),
        ValueSymbol {
            name: "other".to_string(),
            mangled_name: kit_name("other"),
            declaration_span: Span::at(FILE),
            kind: ValueKind::Function {
                overloads: Vec::new(),
                generics: GenericParameters::default(),
                params: Vec::new(),
                ret: Type::NumberEnum {
                    mangled: mangle::package_symbol(&far, "Level"),
                    package: Package(far.clone()),
                    name: "Level".to_string(),
                    member: None,
                },
                type_predicate: None,
                doc: None,
            },
            type_only: false,
        },
    )]);
    let source = format!(
        "{IMPORT}{}{}",
        "kit.level();\n".repeat(50),
        "kit.other();\n".repeat(50)
    );
    let (_, diagnostics) = try_inferred_with(&source, &[declaration]).unwrap();
    assert_eq!(diagnostics.len(), 100);
    assert!(diagnostics[0].message.starts_with("the type `Lxxx"));
    assert!(
        diagnostics[99]
            .message
            .starts_with("the type `Level` of the package `@t/ppp")
    );
    for diagnostic in &diagnostics {
        assert!(
            diagnostic.message.len() < 1_000,
            "{}",
            diagnostic.message.len()
        );
        assert!(diagnostic.help.iter().all(|help| help.len() < 1_000));
    }
}

#[test]
fn an_interfaces_test_is_the_same_whatever_names_it_first() {
    // `Sized` is named by a constant of its type, by a class's field and
    // by an interface's method (a call signature's types get no test since
    // SUB-1524, as upstream records them for no member): its test has the
    // carriers TypeScript's assignability gives, whichever statement comes
    // first and whether or not the script names the interface itself.
    let sized = || kit_ref("Sized", Vec::new());
    let mut declaration = PackageDeclaration::with_package(KIT);
    declaration.types.extend([
        interface(
            "Sized",
            Vec::new(),
            Vec::new(),
            vec![("length".to_string(), property(Type::Number, false))],
        ),
        class(
            "Holder",
            Vec::new(),
            vec![("s".to_string(), sized())],
            Vec::new(),
            None,
        ),
        interface(
            "Outer",
            Vec::new(),
            vec![(
                "measure".to_string(),
                method(vec![Param::new("s", sized())], Type::Number),
            )],
            Vec::new(),
        ),
    ]);
    // And by an interface's index signature.
    let (name, mut dict) = interface("Dict", Vec::new(), Vec::new(), Vec::new());
    if let TypeKind::Interface { index, .. } = &mut dict.kind {
        *index = Some(submilli_front_end::IndexSignature {
            string_keyof_includes_number: true,
            key: Box::new(Type::String),
            value: Box::new(sized()),
            readonly: false,
        });
    }
    declaration.types.extend([(name, dict)]);
    declaration.values.extend([
        constant("sized", sized()),
        constant("holder", class_ref("Holder", Vec::new())),
        constant("outer", kit_ref("Outer", Vec::new())),
        constant("dict", kit_ref("Dict", Vec::new())),
        // And by a declaration typed by a refinement, whose read has the
        // declaration's type: `Sized` comes from no checker type there.
        constant(
            "refined",
            Type::Refined {
                original: Box::new(Type::Unknown),
                ty: Box::new(sized()),
            },
        ),
        // The same of the class, whose tables are then built from the
        // declaration's fields.
        constant(
            "refinedHolder",
            Type::Refined {
                original: Box::new(Type::Unknown),
                ty: Box::new(class_ref("Holder", Vec::new())),
            },
        ),
    ]);
    // (A function has a `length: number` too, I-679.)
    let expected = BTreeSet::from([
        InterfaceCarrier::String,
        InterfaceCarrier::Uint8Array,
        InterfaceCarrier::ArrayAny,
        InterfaceCarrier::FunctionAny,
    ]);
    for statements in [
        "const s = kit.sized;\n",
        "const s = kit.sized;\nconst h = kit.holder;\n",
        "const h = kit.holder;\nconst s = kit.sized;\n",
        "const h = kit.holder;\n",
        "const o = kit.outer;\nconst s = kit.sized;\n",
        "const s = kit.sized;\nconst o = kit.outer;\n",
        "const o = kit.outer;\n",
        "const d = kit.dict;\n",
        "const d = kit.dict;\nconst s = kit.sized;\n",
        // The test built for the refined declaration's reference is
        // built again when a checker type brings the interface.
        "const r = kit.refined;\nconst s = kit.sized;\n",
        "const s = kit.sized;\nconst r = kit.refined;\n",
        "const r = kit.refined;\nfunction f(s: kit.Sized): void {}\n",
        // A class's tables built from the declaration are built again
        // from the instance, which brings the interface's.
        "const r = kit.refinedHolder;\nconst h = kit.holder;\n",
        "const h = kit.holder;\nconst r = kit.refinedHolder;\n",
    ] {
        let source = format!("{IMPORT}{statements}");
        let (typed_ast, diagnostics) =
            try_inferred_with(&source, std::slice::from_ref(&declaration)).unwrap();
        assert_eq!(diagnostics, [], "{statements}");
        let Some(FieldNarrowingTest::Interface(test)) = typed_ast.runtime_type_tests.get(&sized())
        else {
            panic!("the test of `Sized`: {statements}");
        };
        assert_eq!(test.non_shape_carriers, expected, "{statements}");
    }
    // Named by the refined declaration alone, the interface has no
    // instance of the checker's: its test has the carriers its name
    // gives (D-200).
    let (typed_ast, diagnostics) = try_inferred_with(
        &format!("{IMPORT}const r = kit.refined;\n"),
        std::slice::from_ref(&declaration),
    )
    .unwrap();
    assert_eq!(diagnostics, []);
    let Some(FieldNarrowingTest::Interface(test)) = typed_ast.runtime_type_tests.get(&sized())
    else {
        panic!("the test of `Sized`");
    };
    assert_eq!(test.non_shape_carriers, BTreeSet::new());
}

// ---------------------------------------------------------------------
// The type a declaration refines a value to
// ---------------------------------------------------------------------

fn refined_to(ty: Type) -> Type {
    Type::Refined {
        original: Box::new(Type::Unknown),
        ty: Box::new(ty),
    }
}

fn level(package: &str, member: Option<&str>) -> Type {
    Type::NumberEnum {
        mangled: mangle::package_symbol(package, "Level"),
        package: Package(package.to_string()),
        name: "Level".to_string(),
        member: member.map(|name| {
            submilli_front_end::types::EnumMember::new(
                name,
                submilli_front_end::types::LiteralF64(0.0),
                2,
            )
        }),
    }
}

/// `@acme/kit` with a constant `c` of the type `declared`, among an
/// interface of one type parameter (`Seq`), a class of none (`Solo`), an
/// alias (`Id`) and an enum (`Level`).
fn kept_package(declared: Type) -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package(KIT);
    declaration.types.extend([
        interface(
            "Seq",
            vec!["T"],
            vec![(
                "at".to_string(),
                method(vec![Param::new("index", Type::Number)], var("T")),
            )],
            Vec::new(),
        ),
        class("Solo", Vec::new(), Vec::new(), Vec::new(), None),
        alias("Id", Type::String),
        type_symbol(
            "Level",
            TypeKind::NumberEnum {
                variants: vec![("Low".to_string(), 0.0), ("High".to_string(), 1.0)],
                doc: None,
            },
        ),
    ]);
    declaration.values.extend([constant("c", declared)]);
    declaration
}

/// The messages of the read `kit.c` of a constant of the type `declared`.
fn read_of(declared: Type) -> Vec<String> {
    let source = format!("{IMPORT}const v = kit.c;\n");
    let (_, diagnostics) = try_inferred_with(&source, &[kept_package(declared)]).unwrap();
    diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

const UNSUPPLIED: &str = "cannot be compiled: the declaration of";

#[test]
fn the_type_a_declaration_refines_a_value_to_is_one_of_the_scope() {
    // The type a refinement refines to is rendered for no checker: it is
    // the read's type only where it is a type of the scope (before, the
    // error type, a reference to a package that was not supplied and one
    // with other type arguments than its declaration's reached the tree,
    // and a class of no supplied package failed the compile internally).
    for kept in [
        Type::Number,
        kit_ref("Seq", vec![Type::Number]),
        class_ref("Solo", Vec::new()),
        alias_ref("Id"),
        level(KIT, None),
        level(KIT, Some("Low")),
        Type::Array(Box::new(class_ref("Solo", Vec::new()))),
    ] {
        assert_eq!(
            read_of(refined_to(kept.clone())),
            [] as [String; 0],
            "{kept:?}"
        );
    }
    let gone_class = Type::ClassRef {
        mangled: mangle::package_symbol("@t/absent", "Gone"),
        package: Package("@t/absent".to_string()),
        name: "Gone".to_string(),
        args: Vec::new(),
    };
    // A type no supplied package declares, or declares otherwise, is
    // refused as it is where a declaration names it outside a refinement.
    for (kept, own, package) in [
        (absent(), "Gone", "@t/absent"),
        (gone_class.clone(), "Gone", "@t/absent"),
        (Type::Array(Box::new(gone_class)), "Gone", "@t/absent"),
        (level("@t/absent", None), "Level", "@t/absent"),
        // Other type arguments than the declaration's type parameters.
        (kit_ref("Seq", Vec::new()), "Seq", KIT),
        (class_ref("Solo", vec![Type::Number]), "Solo", KIT),
        // A member the enum has not.
        (level(KIT, Some("Mid")), "Level", KIT),
    ] {
        let expected = format!(
            "the type `{own}` of the package `{package}` {UNSUPPLIED} `{package}` was not supplied"
        );
        assert_eq!(
            read_of(refined_to(kept.clone())),
            std::slice::from_ref(&expected),
            "{kept:?}"
        );
        assert_eq!(read_of(kept.clone()), [expected], "{kept:?}");
    }
    // The error type a refinement refines to is refused: the checker reads
    // a refined declaration at its original type (`unknown`), so
    // TypeScript makes no `any` there, and the lowering's refusal of the
    // refined type stays.
    let any = "this compiler cannot lower the type `any` to the runtime's typed AST yet";
    assert_eq!(read_of(refined_to(Type::Error)), [any]);
    assert_eq!(
        read_of(Type::Array(Box::new(refined_to(Type::Error)))),
        [any]
    );
    // Outside a refinement the renderer writes the error type `any`, so
    // TypeScript types the read `any`: row `any-ban`'s error at `kit.c`
    // (PRF-015), which covers the lowering's refusal of its type.
    assert_eq!(
        read_of(Type::Error),
        [
            "TypeScript types this expression 'any', whose 'any' is excluded from this language profile."
        ]
    );
    // A type operator on no type parameter.
    let none = "this compiler cannot lower a value that its declaration keeps as a type no value \
                has to the runtime's typed AST yet";
    for kept in [
        Type::KeyOf(Box::new(Type::Number)),
        Type::IndexedAccess {
            object: Box::new(Type::Number),
            index: Box::new(Type::String),
        },
    ] {
        assert_eq!(read_of(refined_to(kept.clone())), [none], "{kept:?}");
    }
}

#[test]
fn a_refinement_to_a_type_named_by_another_kind_is_a_malformed_declaration() {
    // A name of another kind than its declaration's (an alias named as an
    // interface) is a malformed declaration, rejected before the scope is
    // built (INT-133, I-120).
    for (kept, named, declared) in [
        (
            kit_ref("Id", Vec::new()),
            "`@acme/kit#Id` as an interface",
            "the type `Id` of `@acme/kit` is an alias",
        ),
        (
            class_ref("Seq", vec![Type::Number]),
            "`@acme/kit#Seq` as a class",
            "the type `Seq` of `@acme/kit` is an interface",
        ),
        (
            Type::AliasRef {
                mangled: kit_name("Seq"),
                package: Package(KIT.to_string()),
                name: "Seq".to_string(),
                args: vec![Type::Number],
            },
            "`@acme/kit#Seq` as an alias",
            "the type `Seq` of `@acme/kit` is an interface",
        ),
        (
            Type::StringEnum {
                mangled: kit_name("Level"),
                package: Package(KIT.to_string()),
                name: "Level".to_string(),
                member: None,
            },
            "`@acme/kit#Level` as a string enum",
            "the type `Level` of `@acme/kit` is a numeric enum",
        ),
    ] {
        let source = format!("{IMPORT}const v = kit.c;\n");
        let failure = try_inferred_with(&source, &[kept_package(refined_to(kept.clone()))]).err();
        assert_eq!(
            failure,
            Some(CompilerFailure::Internal {
                stage: submilli_front_end::compiler_error::CompilerStage::Infer,
                span: None,
                message: format!(
                    "malformed package declaration: the value `c` of `@acme/kit` names {named}, but {declared} (the caller's package declarations are to be rebuilt or repaired; the program is not at fault)"
                ),
            }),
            "{kept:?}"
        );
    }
}

#[test]
fn a_result_a_declaration_refines_is_one_of_the_scope() {
    // The result of a package's function is kept as a value is.
    let mut declaration = kept_package(Type::Number);
    declaration.values.extend([(
        "make".to_string(),
        ValueSymbol {
            name: "make".to_string(),
            mangled_name: kit_name("make"),
            declaration_span: Span::at(FileId(0)),
            kind: ValueKind::Function {
                overloads: Vec::new(),
                generics: GenericParameters::default(),
                params: Vec::new(),
                ret: refined_to(absent()),
                type_predicate: None,
                doc: None,
            },
            type_only: false,
        },
    )]);
    let source = format!("{IMPORT}const v = kit.make();\n");
    let (_, diagnostics) = try_inferred_with(&source, &[declaration]).unwrap();
    let messages: Vec<String> = diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(
        messages,
        [format!(
            "the type `Gone` of the package `@t/absent` {UNSUPPLIED} `@t/absent` was not supplied"
        )]
    );
}

#[test]
fn the_aliases_an_alias_leads_to_are_read_once_and_on_no_stack() {
    // Whether an alias met inside its own body is recursive is read from
    // the declarations its body leads to: a chain of 20,000 aliases,
    // each of the next, is walked once, on a stack of the walk's own.
    // (The script's type then ends at the depth of a type, as a chain of
    // that many aliases written out does.)
    let links = 20_000;
    let name = |index: usize| format!("A{index}");
    let next = |index: usize| {
        if index + 1 < links {
            Type::union(vec![alias_ref(&name(index + 1)), Type::Null])
        } else {
            Type::Number
        }
    };
    let field = |ty: Type| ObjectField {
        ty,
        optional: false,
        readonly: false,
        method: false,
    };
    let mut declaration = PackageDeclaration::with_package(KIT);
    declaration.types.extend([type_symbol(
        "A0",
        TypeKind::Alias {
            generics: GenericParameters::unconstrained(vec!["T".to_string()]),
            ty: Type::Object {
                more_indexes: Vec::new(),
                fields: [
                    ("a".to_string(), field(var("T"))),
                    ("next".to_string(), field(next(0))),
                ]
                .into(),
                index: None,
            },
            doc: None,
        },
    )]);
    for index in 1..links {
        declaration.types.extend([alias(
            &name(index),
            Type::Object {
                more_indexes: Vec::new(),
                fields: [("next".to_string(), field(next(index)))].into(),
                index: None,
            },
        )]);
    }
    let source = format!("{IMPORT}function f(x: kit.A0<kit.A0<number>>): void {{\n  x;\n}}\n");
    let (outcome, elapsed) = timed(&source, &[declaration]);
    match outcome {
        Err(CompilerFailure::Limit { message, .. }) => assert_eq!(
            message,
            "type nesting exceeds the compiler limit of 512 levels"
        ),
        other => panic!("{:?}", other.map(|(_, diagnostics)| diagnostics)),
    }
    assert!(elapsed < SOON, "{elapsed:?}");
}

#[test]
fn the_names_given_to_type_variables_are_found_in_linear_time() {
    // An interface of the type parameters `U, U_1 .. U_n` inherits `k`
    // methods `m_j<U>`, each renamed apart from them; one function of the
    // type parameters `K, K_1 .. K_n` writes `n` mapped types keyed `K`.
    // Each new name is tried once per own name (3,000 renames took 15 s
    // when every search began at `_1`).
    let n = 3_000;
    let parameters: Vec<String> = std::iter::once("U".to_string())
        .chain((1..=n).map(|i| format!("U_{i}")))
        .collect();
    let mut source = String::from("interface A {\n");
    for j in 0..n {
        let _ = writeln!(source, "  m{j}<U>(x: U): U;");
    }
    let _ = write!(
        source,
        "}}\ninterface B<{}> extends A {{}}\nfunction f(b: B<{}>): void {{}}\n",
        parameters.join(", "),
        vec!["number"; parameters.len()].join(", ")
    );
    let (outcome, elapsed) = timed(&source, &[]);
    let (_, diagnostics) = outcome.unwrap();
    assert_eq!(diagnostics, []);
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
    let keys: Vec<String> = std::iter::once("K".to_string())
        .chain((1..=n).map(|i| format!("K_{i}")))
        .collect();
    let mut source = format!("function f<T, {}>(", keys.join(", "));
    for j in 0..n {
        let _ = write!(source, "x{j}: {{ [K in keyof T]: {j} }}, ");
    }
    source.push_str("): void {}\n");
    let (outcome, elapsed) = timed(&source, &[]);
    let (_, diagnostics) = outcome.unwrap();
    assert_eq!(diagnostics, []);
    assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
}

#[test]
fn many_infer_names_of_a_script_are_validated_in_linear_time() {
    // A conditional type of 20,000 `infer` names, each named again in its
    // true branch: the validator looks each up in a set of its scope.
    let n = 20_000;
    let infers: Vec<String> = (0..n).map(|i| format!("infer A{i}")).collect();
    let names: Vec<String> = (0..n).map(|i| format!("A{i}")).collect();
    let source = format!(
        "function f<T>(x: T extends [{}] ? [{}] : never): void {{}}\n",
        infers.join(", "),
        names.join(", ")
    );
    let (outcome, elapsed) = timed(&source, &[]);
    let (_, diagnostics) = outcome.unwrap();
    assert_eq!(diagnostics, []);
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
}
