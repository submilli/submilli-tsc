//! The type lowering through the API (INT-005, D-199): the checker's types
//! as the runtime's `Type`, for every type that needs no declaration of
//! the script: the structural types, the named types of the global scope
//! with their type arguments, a script function's type parameters and the
//! type operators over them. Each variant of the contract's `Type` the
//! lowering produces has its test here; the runtime tests, the shapes and
//! the limits of these types are in `lowering_runtime_tests.rs`. The parity
//! crate runs such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering.rs`, `tests/callers.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::collections::BTreeMap;

use common::runtime;
use common::typecheck_to_typed_ast;
use submilli_front_end::types::MappedModifier;
use submilli_front_end::types::{EnumMember, LiteralF64, TupleType};
use submilli_front_end::{
    Diagnostic, FileId, GenericParameters, IndexSignature, MangledName, ObjectField, Package,
    PackageDeclaration, Span, Type, TypeKind, TypePredicate, TypeSymbol, TypedAst, TypedExprKind,
    ValueKind, ValueSymbol, mangle,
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

/// The messages of the diagnostics of `source`, which must not lower.
fn refused(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(!diagnostics.is_empty(), "{source}");
    diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

/// The STC0025 message of a type the lowering does not express.
fn no_type(text: &str) -> String {
    format!("this compiler cannot lower the type `{text}` to the runtime's typed AST yet")
}

/// The lowered type of the parameter `x: <annotation>` of a function
/// with the type parameters `generics` (`<T>`, or nothing).
fn annotated(generics: &str, annotation: &str) -> Type {
    let source = format!("function f{generics}(x: {annotation}): void {{}}\n");
    let typed_ast = lowered(&source);
    let [f] = typed_ast.functions.as_slice() else {
        panic!("{source}");
    };
    f.params[0].ty.clone()
}

/// The lowered type of `annotation`, a type of no type parameter.
fn lowered_type(annotation: &str) -> Type {
    annotated("", annotation)
}

fn number_literal(value: f64) -> Type {
    Type::NumberLiteral(LiteralF64(value))
}

fn string_literal(value: &str) -> Type {
    Type::StringLiteral(value.to_string())
}

fn array_of(element: Type) -> Type {
    Type::Array(Box::new(element))
}

fn readonly(inner: Type) -> Type {
    Type::Readonly(Box::new(inner))
}

fn var(name: &str) -> Type {
    Type::TypeVar(name.to_string())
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

fn prelude_alias(name: &str, args: Vec<Type>, ty: Type) -> Type {
    Type::Alias {
        mangled: mangle::prelude(name),
        package: Package::prelude(),
        name: name.to_string(),
        args,
        ty: Box::new(ty),
    }
}

fn prelude_alias_ref(name: &str, args: Vec<Type>) -> Type {
    Type::AliasRef {
        mangled: mangle::prelude(name),
        package: Package::prelude(),
        name: name.to_string(),
        args,
    }
}

// ---------------------------------------------------------------------
// The variants of the contract's `Type`
// ---------------------------------------------------------------------

#[test]
fn a_primitive_and_a_literal_type_are_the_contracts() {
    for (annotation, expected) in [
        ("number", Type::Number),
        ("1.5", number_literal(1.5)),
        ("-2", number_literal(-2.0)),
        // The pin types `-0` as `0`, and the contract compares by bits.
        ("-0", number_literal(0.0)),
        ("bigint", Type::BigInt),
        ("12n", Type::BigIntLiteral("12".to_string())),
        ("-12n", Type::BigIntLiteral("-12".to_string())),
        ("string", Type::String),
        ("\"a\\nb\"", string_literal("a\nb")),
        ("boolean", Type::Boolean),
        ("true", Type::BooleanLiteral(true)),
        ("false", Type::BooleanLiteral(false)),
        ("null", Type::Null),
        ("undefined", Type::Undefined),
        ("unknown", Type::Unknown),
        ("never", Type::Never),
        ("object", Type::NonPrimitive),
        ("Uint8Array", Type::Uint8Array),
    ] {
        assert_eq!(lowered_type(annotation), expected, "{annotation}");
    }
    // `void` is a result's type.
    let typed_ast = lowered("function f(): void {}\n");
    assert_eq!(typed_ast.functions[0].return_type, Type::Void);
    // `any` is no type of the language's: a written one is row `any-ban`'s
    // error at the keyword (PRF-015), which takes the lowering's refusal
    // of its type. A symbol's is behind a flag (row `symbols`): neither
    // has a variant.
    for annotation in ["any", "any[]"] {
        let source = format!("function f(x: {annotation}): void {{}}\n");
        assert_eq!(
            refused(&source),
            ["The type 'any' is excluded from this language profile."],
            "{annotation}"
        );
    }
    for annotation in ["symbol", "string | symbol"] {
        let source = format!("function f(x: {annotation}): void {{}}\n");
        assert_eq!(refused(&source), [no_type(annotation)], "{annotation}");
    }
}

#[test]
fn a_union_is_in_the_contracts_canonical_form() {
    for (annotation, expected) in [
        // Sorted in the contract's order of variants, whatever the
        // source's.
        (
            "string | number",
            Type::Union(vec![Type::Number, Type::String]),
        ),
        (
            "undefined | null | string",
            Type::Union(vec![Type::String, Type::Null, Type::Undefined]),
        ),
        // `true | false` is `boolean`, alone and beside other members.
        ("true | false", Type::Boolean),
        (
            "boolean | undefined",
            Type::Union(vec![Type::Boolean, Type::Undefined]),
        ),
        (
            "1 | 2 | \"a\"",
            Type::Union(vec![
                number_literal(1.0),
                number_literal(2.0),
                string_literal("a"),
            ]),
        ),
        // The checker reduces a literal beside its primitive and drops
        // `never`; `unknown` holds every member.
        ("1 | number", Type::Number),
        ("string | never", Type::String),
        ("string | unknown", Type::Unknown),
        // A nested union is flat.
        (
            "(number | string)[] | (string | null)",
            Type::Union(vec![
                Type::String,
                Type::Null,
                array_of(Type::Union(vec![Type::Number, Type::String])),
            ]),
        ),
    ] {
        assert_eq!(lowered_type(annotation), expected, "{annotation}");
    }
}

#[test]
fn an_array_and_a_tuple_are_the_contracts_with_their_read_only_views() {
    let pair = |elements: Vec<Type>, optional: usize| {
        Type::Tuple(TupleType {
            variadic: None,
            elements,
            optional,
        })
    };
    for (annotation, expected) in [
        ("number[]", array_of(Type::Number)),
        ("Array<string>", array_of(Type::String)),
        ("readonly number[]", readonly(array_of(Type::Number))),
        ("ReadonlyArray<string>", readonly(array_of(Type::String))),
        ("number[][]", array_of(array_of(Type::Number))),
        (
            "[number, string]",
            pair(vec![Type::Number, Type::String], 0),
        ),
        // An optional element holds `undefined` too, and counts.
        (
            "[number, string?, boolean?]",
            pair(
                vec![
                    Type::Number,
                    Type::Union(vec![Type::String, Type::Undefined]),
                    Type::Union(vec![Type::Boolean, Type::Undefined]),
                ],
                2,
            ),
        ),
        // A label names nothing in the type.
        (
            "[first: number, second: string]",
            pair(vec![Type::Number, Type::String], 0),
        ),
        (
            "readonly [number, string]",
            readonly(pair(vec![Type::Number, Type::String], 0)),
        ),
        ("[]", pair(Vec::new(), 0)),
    ] {
        assert_eq!(lowered_type(annotation), expected, "{annotation}");
    }
    // A rest or variadic element is behind a feature (row `tuple-rest`).
    for (annotation, text) in [
        ("[number, ...string[]]", "[number, ...string[]]"),
        ("[...number[], string]", "[...number[], string]"),
    ] {
        let source = format!("function f(x: {annotation}): void {{}}\n");
        assert_eq!(refused(&source), [no_type(text)], "{annotation}");
    }
}

#[test]
fn an_object_type_has_its_fields_and_its_index_signature() {
    let optional = |ty| ObjectField {
        optional: true,
        ..field(ty)
    };
    let fixed = |ty| ObjectField {
        readonly: true,
        ..field(ty)
    };
    let method = |ty| ObjectField {
        method: true,
        ..field(ty)
    };
    assert_eq!(
        lowered_type(
            "{ a: number; b?: string; readonly c: boolean; m(): void; f: () => void; \"a b\": 1 }"
        ),
        object(vec![
            ("a", field(Type::Number)),
            // An optional field's type is written without the `undefined`
            // a read of it adds.
            ("b", optional(Type::String)),
            ("c", fixed(Type::Boolean)),
            ("m", method(function(Vec::new(), Type::Void))),
            ("f", field(function(Vec::new(), Type::Void))),
            ("a b", field(number_literal(1.0))),
        ])
    );
    // An optional field that names `undefined` is the same type to the
    // checker; one that is `undefined` alone keeps it.
    assert_eq!(
        lowered_type("{ b?: string | undefined; u?: undefined }"),
        object(vec![
            ("b", optional(Type::String)),
            ("u", optional(Type::Undefined)),
        ])
    );
    assert_eq!(lowered_type("{}"), object(Vec::new()));
}

#[test]
fn an_index_signature_is_the_contracts_with_its_key_and_value() {
    let indexed = |annotated: bool, key: Type, value: Type, readonly: bool| Type::Object {
        more_indexes: Vec::new(),
        fields: BTreeMap::new(),
        index: Some(IndexSignature {
            string_keyof_includes_number: annotated,
            key: Box::new(key),
            value: Box::new(value),
            readonly,
        }),
    };
    for (annotation, expected) in [
        // A written signature's `keyof` is `string | number`; a mapped
        // type's (`Record`) is its key.
        (
            "{ [key: string]: number }",
            indexed(true, Type::String, Type::Number, false),
        ),
        (
            "Record<string, number>",
            indexed(false, Type::String, Type::Number, false),
        ),
        (
            "{ readonly [key: number]: string }",
            indexed(true, Type::Number, Type::String, true),
        ),
        (
            "{ [key: `id-${string}`]: boolean }",
            indexed(
                true,
                Type::TemplateLiteral {
                    parts: vec!["id-".to_string(), String::new()],
                    substitutions: vec![Type::String],
                },
                Type::Boolean,
                false,
            ),
        ),
        // Each signature is its own (CD-013): the `string` one is
        // `index`, the others are in `more_indexes`.
        (
            "{ [key: string]: number; [index: number]: number }",
            Type::Object {
                fields: BTreeMap::new(),
                index: Some(IndexSignature {
                    string_keyof_includes_number: true,
                    key: Box::new(Type::String),
                    value: Box::new(Type::Number),
                    readonly: false,
                }),
                more_indexes: vec![IndexSignature {
                    string_keyof_includes_number: true,
                    key: Box::new(Type::Number),
                    value: Box::new(Type::Number),
                    readonly: false,
                }],
            },
        ),
    ] {
        assert_eq!(lowered_type(annotation), expected, "{annotation}");
    }
    // `Record` of literal keys is an object of those fields.
    assert_eq!(
        lowered_type("Record<\"a\" | \"b\", number>"),
        object(vec![("a", field(Type::Number)), ("b", field(Type::Number))])
    );
    // Fields beside an index signature.
    assert_eq!(
        lowered_type("{ kind: string; [key: string]: string }"),
        Type::Object {
            more_indexes: Vec::new(),
            fields: [("kind".to_string(), field(Type::String))].into(),
            index: Some(IndexSignature {
                string_keyof_includes_number: true,
                key: Box::new(Type::String),
                value: Box::new(Type::String),
                readonly: false,
            }),
        }
    );
}

#[test]
fn index_signatures_of_different_values_are_each_their_own() {
    // Index signatures of different values, each its own (CD-013): the
    // `string` one is `index`; the others are in `more_indexes`, in the
    // contract's order (`Type`'s: `number`'s before a pattern's), each with its
    // `readonly`.
    let signature = |key: Type, value: Type, readonly: bool| IndexSignature {
        string_keyof_includes_number: true,
        key: Box::new(key),
        value: Box::new(value),
        readonly,
    };
    let pattern = Type::TemplateLiteral {
        parts: vec!["id-".to_string(), String::new()],
        substitutions: vec![Type::String],
    };
    assert_eq!(
        lowered_type(
            "{ readonly [index: number]: 1; [key: `id-${string}`]: number; [key: string]: number | string }"
        ),
        Type::Object {
            fields: BTreeMap::new(),
            index: Some(signature(
                Type::String,
                Type::Union(vec![Type::Number, Type::String]),
                false
            )),
            more_indexes: vec![
                signature(Type::Number, number_literal(1.0), true),
                signature(pattern, Type::Number, false),
            ],
        }
    );
    // Without a `string` signature, `index` is the first in that order.
    let Type::Object {
        index: Some(first),
        more_indexes,
        ..
    } = lowered_type("{ [key: `id-${string}`]: boolean; [index: number]: number }")
    else {
        panic!("an object type");
    };
    assert_eq!(
        (*first.key, more_indexes.len()),
        (Type::Number, 1),
        "{more_indexes:?}"
    );
}

#[test]
fn a_rest_parameter_of_a_tuples_type_is_that_rest_parameter() {
    // A rest parameter of a tuple's type is the rest parameter it is, which
    // holds what a call passes (INT-044, D-316): the tuple, after the fixed
    // parameters (required where the tuple has a required element). One of
    // a tuple that ends in a rest element is the parameters TypeScript
    // reads it as, one for each element and the array of the rest element
    // (the contract's tuple has none).
    let tuple = |elements: Vec<Type>, optional: usize| {
        Type::Tuple(submilli_front_end::types::TupleType {
            variadic: None,
            elements,
            optional,
        })
    };
    let rest = |params: Vec<Type>, optional: usize| Type::Function {
        generics: GenericParameters::default(),
        params,
        optional,
        ret: Box::new(Type::Void),
        predicate: None,
        has_rest: true,
    };
    let maybe = |ty: Type| Type::Union(vec![ty, Type::Undefined]);
    for (annotation, expected) in [
        (
            "(...rest: [number, string]) => void",
            rest(vec![tuple(vec![Type::Number, Type::String], 0)], 0),
        ),
        (
            "(a: string, ...rest: [number, boolean]) => void",
            rest(
                vec![Type::String, tuple(vec![Type::Number, Type::Boolean], 0)],
                0,
            ),
        ),
        (
            "(a?: string, ...rest: [number?]) => void",
            rest(
                vec![maybe(Type::String), tuple(vec![maybe(Type::Number)], 1)],
                1,
            ),
        ),
        (
            "(...rest: [number, string?]) => void",
            rest(vec![tuple(vec![Type::Number, maybe(Type::String)], 1)], 0),
        ),
        (
            "(...rest: [number?, string?]) => void",
            rest(
                vec![tuple(vec![maybe(Type::Number), maybe(Type::String)], 2)],
                0,
            ),
        ),
        ("(...rest: []) => void", rest(vec![tuple(Vec::new(), 0)], 0)),
        (
            "(...rest: [number, ...string[]]) => void",
            Type::Function {
                generics: GenericParameters::default(),
                params: vec![Type::Number, array_of(Type::String)],
                optional: 0,
                ret: Box::new(Type::Void),
                predicate: None,
                has_rest: true,
            },
        ),
        (
            "(...rest: readonly [number, string]) => void",
            rest(
                vec![Type::Readonly(Box::new(tuple(
                    vec![Type::Number, Type::String],
                    0,
                )))],
                0,
            ),
        ),
        (
            "(...rest: Parameters<(a: number, b?: string) => void>) => void",
            rest(vec![tuple(vec![Type::Number, maybe(Type::String)], 1)], 0),
        ),
    ] {
        assert_eq!(lowered_type(annotation), expected, "{annotation}");
    }
}

#[test]
fn a_function_type_has_its_optional_and_rest_parameters_and_its_guard() {
    assert_eq!(
        lowered_type("(a: number, b: string) => boolean"),
        function(vec![Type::Number, Type::String], Type::Boolean)
    );
    // An optional parameter holds `undefined` too and counts; the rest
    // parameter's array is last.
    assert_eq!(
        lowered_type("(a: number, b?: string, c?: boolean, ...rest: number[]) => void"),
        Type::Function {
            generics: GenericParameters::default(),
            params: vec![
                Type::Number,
                Type::Union(vec![Type::String, Type::Undefined]),
                Type::Union(vec![Type::Boolean, Type::Undefined]),
                array_of(Type::Number),
            ],
            optional: 2,
            ret: Box::new(Type::Void),
            predicate: None,
            has_rest: true,
        }
    );
    // A parameter whose type accepts `void` is no optional one of the
    // contract's (TypeScript's, D-920: no union).
    assert_eq!(
        lowered_type("(a: void) => void"),
        function(vec![Type::Void], Type::Void)
    );
    // A type guard.
    assert_eq!(
        lowered_type("(a: number, b: unknown) => b is string"),
        Type::Function {
            generics: GenericParameters::default(),
            params: vec![Type::Number, Type::Unknown],
            optional: 0,
            ret: Box::new(Type::Boolean),
            predicate: Some(Box::new(TypePredicate {
                kind: submilli_front_end::PredicateKind::Guard,
                parameter_index: 1,
                asserted_type: Type::String,
                subject: submilli_front_end::PredicateSubject::Parameter,
            })),
            has_rest: false,
        }
    );
    // An assertion signature (CD-012, INT-036): of a type, and of a
    // truthy value, which asserts no type (the contract's `unknown`).
    for (annotation, parameter_index, kind, asserted_type) in [
        (
            "(a: number, b: unknown) => asserts b is string",
            1,
            submilli_front_end::PredicateKind::Asserts,
            Type::String,
        ),
        (
            "(a: unknown, b: number) => asserts a",
            0,
            submilli_front_end::PredicateKind::AssertsTruthy,
            Type::Unknown,
        ),
    ] {
        let Type::Function {
            params,
            ret,
            predicate,
            ..
        } = lowered_type(annotation)
        else {
            panic!("{annotation}");
        };
        assert_eq!((params.len(), *ret), (2, Type::Void), "{annotation}");
        assert_eq!(
            predicate.as_deref(),
            Some(&TypePredicate {
                kind,
                parameter_index,
                asserted_type,
                subject: submilli_front_end::PredicateSubject::Parameter,
            }),
            "{annotation}"
        );
    }
    // A call signature in a type literal is the function type.
    assert_eq!(
        lowered_type("{ (a: number): string }"),
        function(vec![Type::Number], Type::String)
    );
    // A generic function type inside another type is written with its
    // type parameters (INT-049, `tests/lowering_nested_generic_functions.rs`).
    let Type::Object { fields, .. } = lowered_type("{ f: <T>(x: T) => T }") else {
        panic!();
    };
    assert!(fields["f"].ty.is_generic_function(), "{fields:#?}");
    // The forms the contract has no function type of (a `this`
    // parameter is row `this-outside-class`' error): a constructor (row `class-values`), a rest parameter's
    // tuple with a rest element before its end, and an overload set.
    for (annotation, text) in [
        ("new () => object", "new () => object"),
        (
            "(...rest: [...string[], number]) => void",
            "(...rest: [...string[], number]) => void",
        ),
        (
            "{ (a: number): void; (a: string): void }",
            "{ (a: number): void; (a: string): void; }",
        ),
    ] {
        let source = format!("function f(x: {annotation}): void {{}}\n");
        assert_eq!(refused(&source), [no_type(text)], "{annotation}");
    }
}

#[test]
fn a_template_literal_type_has_its_texts_and_the_types_between_them() {
    let template = |parts: Vec<&str>, substitutions: Vec<Type>| Type::TemplateLiteral {
        parts: parts.into_iter().map(str::to_string).collect(),
        substitutions,
    };
    for (annotation, expected) in [
        ("`a${string}`", template(vec!["a", ""], vec![Type::String])),
        (
            "`${number}-${string}!`",
            template(vec!["", "-", "!"], vec![Type::Number, Type::String]),
        ),
        // A literal in a hole is text, and a union in one a union of
        // templates, as the checker normalizes them.
        ("`a${\"b\"}c`", string_literal("abc")),
        (
            "`${\"a\" | \"b\"}${number}`",
            Type::Union(vec![
                template(vec!["a", ""], vec![Type::Number]),
                template(vec!["b", ""], vec![Type::Number]),
            ]),
        ),
    ] {
        assert_eq!(lowered_type(annotation), expected, "{annotation}");
    }
}

#[test]
fn a_type_parameter_and_the_operators_over_it_are_the_contracts() {
    for (generics, annotation, expected) in [
        ("<T>", "T", var("T")),
        ("<T>", "T[]", array_of(var("T"))),
        ("<T>", "keyof T", Type::KeyOf(Box::new(var("T")))),
        (
            "<T, K extends keyof T>",
            "T[K]",
            Type::IndexedAccess {
                object: Box::new(var("T")),
                index: Box::new(var("K")),
            },
        ),
        (
            "<T>",
            "T[keyof T]",
            Type::IndexedAccess {
                object: Box::new(var("T")),
                index: Box::new(Type::KeyOf(Box::new(var("T")))),
            },
        ),
    ] {
        assert_eq!(annotated(generics, annotation), expected, "{annotation}");
    }
}

#[test]
fn a_utility_type_over_a_type_parameter_is_the_reference_to_the_preludes_alias() {
    // As upstream defers the application.
    for (generics, annotation, expected) in [
        (
            "<T>",
            "Partial<T>",
            prelude_alias_ref("Partial", vec![var("T")]),
        ),
        (
            "<T>",
            "Required<T>",
            prelude_alias_ref("Required", vec![var("T")]),
        ),
        (
            "<T>",
            "Readonly<T>",
            prelude_alias_ref("Readonly", vec![var("T")]),
        ),
        (
            "<T, K extends keyof T>",
            "Pick<T, K>",
            prelude_alias_ref("Pick", vec![var("T"), var("K")]),
        ),
        (
            "<T, K extends keyof T>",
            "Omit<T, K>",
            prelude_alias_ref("Omit", vec![var("T"), var("K")]),
        ),
        (
            "<T, U>",
            "Exclude<T, U>",
            prelude_alias_ref("Exclude", vec![var("T"), var("U")]),
        ),
        (
            "<T, U>",
            "Extract<T, U>",
            prelude_alias_ref("Extract", vec![var("T"), var("U")]),
        ),
        (
            "<T>",
            "NonNullable<T>",
            prelude_alias_ref("NonNullable", vec![var("T")]),
        ),
        (
            "<T extends (...args: never[]) => unknown>",
            "ReturnType<T>",
            prelude_alias_ref("ReturnType", vec![var("T")]),
        ),
        (
            "<T extends (...args: never[]) => unknown>",
            "Parameters<T>",
            prelude_alias_ref("Parameters", vec![var("T")]),
        ),
        (
            "<T extends string>",
            "Uppercase<T>",
            prelude_alias_ref("Uppercase", vec![var("T")]),
        ),
    ] {
        assert_eq!(annotated(generics, annotation), expected, "{annotation}");
    }
    // A utility type applied to a concrete type is the type it gives.
    assert_eq!(
        lowered_type("Uppercase<string>"),
        prelude_alias("Uppercase", vec![Type::String], Type::String)
    );
    assert_eq!(lowered_type("Uppercase<\"ab\">"), string_literal("AB"));
}

#[test]
fn a_type_parameters_refinement_and_what_stays_generic() {
    for (generics, annotation, expected) in [
        // `T & {}`: the type parameter's refinement.
        (
            "<T>",
            "T & {}",
            Type::Refined {
                original: Box::new(var("T")),
                ty: Box::new(object(Vec::new())),
            },
        ),
        (
            "<T>",
            "T & { a: number }",
            Type::Refined {
                original: Box::new(var("T")),
                ty: Box::new(object(vec![("a", field(Type::Number))])),
            },
        ),
    ] {
        assert_eq!(annotated(generics, annotation), expected, "{annotation}");
    }
    // A rest parameter of a type parameter's type is that rest parameter,
    // which a call instantiates with an array or a tuple (INT-050).
    assert!(
        matches!(
            annotated("<A extends unknown[]>", "(...rest: A) => void"),
            Type::Function { params, has_rest: true, optional: 0, .. }
                if params == vec![var("A")]
        ),
        "(...rest: A) => void"
    );
    // A tuple that spreads one is the contract's variadic tuple (CD-032,
    // INT-091), the rest parameter's type.
    assert!(
        matches!(
            annotated("<A extends unknown[]>", "(...rest: [number, ...A]) => void"),
            Type::Function { params, has_rest: true, optional: 0, .. }
                if params == vec![Type::Tuple(submilli_front_end::types::TupleType {
                    elements: vec![Type::Number],
                    optional: 0,
                    variadic: Some(submilli_front_end::types::Variadic {
                        at: 1,
                        ty: Box::new(var("A")),
                    }),
                })]
        ),
        "(...rest: [number, ...A]) => void"
    );
    // Two variadic elements have no form in the contract (CD-034).
    let source = "function f<A extends unknown[]>(x: (...rest: [...A, ...A]) => void): void {}\n";
    assert_eq!(
        refused(source),
        [no_type("(...rest: [...A, ...A]) => void")],
        "{source}"
    );
}

#[test]
fn what_stays_generic_is_the_contracts_type_operators() {
    // CD-004 (D-205): a mapped or conditional type that names a type
    // parameter, and an intersection that normalizes to neither an object
    // type nor a refinement, as TypeScript writes them (`Display` is
    // TypeScript's spelling).
    for (generics, annotation, text) in [
        (
            "<T>",
            "{ [K in keyof T]: T[K] }",
            "{ [K in keyof T]: T[K] }",
        ),
        (
            "<T>",
            "{ -readonly [P in keyof T]+?: T[P] }",
            "{ -readonly [P in keyof T]?: T[P] }",
        ),
        (
            "<T>",
            "{ readonly [K in keyof T as `get${K & string}`]-?: () => T[K] }",
            "{ readonly [K in keyof T as `get${K & string}`]-?: () => T[K] }",
        ),
        (
            "<K extends string>",
            "Record<K, number>",
            "{ [P in K]: number }",
        ),
        (
            "<T>",
            "T extends string ? 1 : 2",
            "T extends string ? 1 : 2",
        ),
        (
            "<T>",
            "T extends [infer A, infer B] ? A | B : never",
            "T extends [infer A, infer B] ? A | B : never",
        ),
        ("<T, U>", "T & U", "T & U"),
        ("<T>", "T & string", "T & string"),
    ] {
        let lowered = annotated(generics, annotation);
        assert_eq!(lowered.to_string(), text, "{annotation}: {lowered:?}");
    }
    let Type::Mapped {
        key,
        constraint,
        name,
        template,
        optional,
        readonly,
    } = annotated("<T>", "{ readonly [K in keyof T]?: T[K] }")
    else {
        panic!("a mapped type");
    };
    // The template is the one written, without the `undefined` the
    // checker's adds for `?`.
    assert_eq!(
        (
            key.as_str(),
            *constraint,
            name,
            *template,
            optional,
            readonly
        ),
        (
            "K",
            Type::KeyOf(Box::new(var("T"))),
            None,
            Type::indexed_access(var("T"), var("K")),
            MappedModifier::Add,
            MappedModifier::Add
        )
    );
    let Type::Conditional { infers, .. } = annotated("<T>", "T extends (infer U)[] ? U : T") else {
        panic!("a conditional type");
    };
    assert_eq!(infers, ["U"]);
}

#[test]
fn a_bound_type_variable_is_named_apart_from_the_scripts_type_parameters() {
    // A mapped type's key and an `infer` name differ from every type
    // parameter of the script (the contract's rule: a substitution of a
    // scope's type parameters passes through them), so `K` is `K_1`
    // where `K` is a type parameter, here of the same function, and
    // `U` is `U_1` where another function has one.
    let source = "function f<K, T>(x: { [K in keyof T]: K }, k: K): void {}\nfunction g<T>(x: T extends (infer U)[] ? U : T): void {}\nfunction h<U>(u: U): void {}\n";
    let typed_ast = lowered(source);
    let types: Vec<String> = typed_ast
        .functions
        .iter()
        .map(|function| function.params[0].ty.to_string())
        .collect();
    assert_eq!(
        types,
        [
            "{ [K_1 in keyof T]: K_1 }",
            "T extends (infer U_1)[] ? U_1 : T",
            "U"
        ]
    );
}

#[test]
fn an_intersection_of_object_types_is_the_object_type_of_their_members() {
    assert_eq!(
        lowered_type("{ a: number } & { b?: string }"),
        object(vec![
            ("a", field(Type::Number)),
            (
                "b",
                ObjectField {
                    optional: true,
                    ..field(Type::String)
                }
            ),
        ])
    );
    // A member of both has the type the checker gives it there.
    assert_eq!(
        lowered_type("{ a: number | string } & { a: number; b: 1 }"),
        object(vec![
            ("a", field(Type::Number)),
            ("b", field(number_literal(1.0))),
        ])
    );
    // An intersection the checker reduces is what it reduces to: one of
    // object types whose members cannot hold together is `never`, also
    // inside a union (where it is no member) and an array.
    assert_eq!(lowered_type("{ a: 1 } & { a: 2 }"), Type::Never);
    assert_eq!(lowered_type("string | ({ a: 1 } & { a: 2 })"), Type::String);
    assert_eq!(
        lowered_type("({ a: 1 } & { a: 2 })[]"),
        array_of(Type::Never)
    );
    assert_eq!(lowered_type("string & number"), Type::Never);
    assert_eq!(lowered_type("(string | number) & string"), Type::String);
    // One that holds an array, a function or a primitive does not
    // normalize: the contract's intersection (CD-004), in the operand
    // order, a branded primitive used as the primitive.
    let tag = object(vec![("tag", field(Type::String))]);
    for (annotation, expected) in [
        (
            "string[] & { tag: string }",
            Type::Intersection(vec![array_of(Type::String), tag.clone()]),
        ),
        (
            "(() => void) & { tag: string }",
            Type::Intersection(vec![
                Type::Function {
                    generics: GenericParameters::default(),
                    params: Vec::new(),
                    optional: 0,
                    ret: Box::new(Type::Void),
                    predicate: None,
                    has_rest: false,
                },
                tag.clone(),
            ]),
        ),
        (
            "string & { tag: string }",
            Type::Intersection(vec![Type::String, tag]),
        ),
    ] {
        assert_eq!(lowered_type(annotation), expected, "{annotation}");
    }
    assert_eq!(
        lowered_type("string & { tag: string }").peel(),
        &Type::String
    );
}

// ---------------------------------------------------------------------
// The named types of the global scope
// ---------------------------------------------------------------------

#[test]
fn an_interface_and_a_class_of_the_global_scope_are_references_by_mangled_name() {
    let class = |name: &str| Type::ClassRef {
        mangled: mangle::prelude(name),
        package: Package::prelude(),
        name: name.to_string(),
        args: Vec::new(),
    };
    // (`Map`, `Set` and the `Temporal` types are classes since SUB-489
    // and SUB-2581, INT-123.)
    let class_at = |name: &str, args: Vec<Type>| Type::ClassRef {
        mangled: mangle::prelude(name),
        package: Package::prelude(),
        name: name.to_string(),
        args,
    };
    for (annotation, expected) in [
        ("Console", prelude_interface("Console", Vec::new())),
        ("String", prelude_interface("String", Vec::new())),
        (
            "Map<string, number[]>",
            class_at("Map", vec![Type::String, array_of(Type::Number)]),
        ),
        (
            "Set<1 | 2>",
            class_at(
                "Set",
                vec![Type::Union(vec![number_literal(1.0), number_literal(2.0)])],
            ),
        ),
        (
            "Iterator<[number, string]>",
            prelude_interface(
                "Iterator",
                vec![Type::Tuple(vec![Type::Number, Type::String].into())],
            ),
        ),
        // The checker's `Iterable` has parameters beyond the runtime's
        // one; the reference has the declaration's.
        (
            "Iterable<string>",
            prelude_interface("Iterable", vec![Type::String]),
        ),
        // A type of a namespace.
        (
            "Temporal.Instant",
            Type::ClassRef {
                mangled: mangle::extend(&mangle::prelude("Temporal"), "Instant"),
                package: Package::prelude(),
                name: "Temporal.Instant".to_string(),
                args: Vec::new(),
            },
        ),
        ("Error", class("Error")),
        ("RangeError", class("RangeError")),
        // A read-only view of a collection: the prelude's alias, a label
        // over the view of the collection.
        (
            "ReadonlyMap<string, number>",
            prelude_alias(
                "ReadonlyMap",
                vec![Type::String, Type::Number],
                readonly(class_at("Map", vec![Type::String, Type::Number])),
            ),
        ),
        (
            "ReadonlySet<string>",
            prelude_alias(
                "ReadonlySet",
                vec![Type::String],
                readonly(class_at("Set", vec![Type::String])),
            ),
        ),
    ] {
        assert_eq!(lowered_type(annotation), expected, "{annotation}");
    }
    // A type of a package the script imports.
    let source = "import { URL } from \"submilli:url\";\nfunction f(x: URL): void {}\n";
    assert_eq!(
        lowered(source).functions[0].params[0].ty,
        Type::InterfaceRef {
            mangled: mangle::package_symbol("submilli:url", "URL"),
            package: Package("submilli:url".to_string()),
            name: "URL".to_string(),
            args: Vec::new(),
        }
    );
    // The type of a class's constructor is no reference to the class
    // (row `class-values`).
    assert_eq!(
        refused("function f(x: typeof Error): void {}\n"),
        [no_type("typeof Error")]
    );
}

#[test]
fn an_alias_of_the_global_scope_labels_the_type_it_names() {
    let result_of = |value: Type| {
        let yielded = prelude_alias(
            "IteratorYieldResult",
            vec![value.clone()],
            object(vec![
                (
                    "done",
                    ObjectField {
                        optional: true,
                        ..field(Type::BooleanLiteral(false))
                    },
                ),
                ("value", field(value.clone())),
            ]),
        );
        let returned = prelude_alias(
            "IteratorReturnResult",
            Vec::new(),
            object(vec![
                ("done", field(Type::BooleanLiteral(true))),
                ("value", field(Type::Undefined)),
            ]),
        );
        prelude_alias(
            "IteratorResult",
            vec![value],
            Type::Union(vec![yielded, returned]),
        )
    };
    assert_eq!(
        lowered_type("IteratorResult<number>"),
        result_of(Type::Number)
    );
}

#[test]
fn a_utility_type_applied_to_a_type_is_the_type_it_gives() {
    let ab = || object(vec![("a", field(Type::Number)), ("b", field(Type::String))]);
    let optional = |ty| ObjectField {
        optional: true,
        ..field(ty)
    };
    let fixed = |ty| ObjectField {
        readonly: true,
        ..field(ty)
    };
    for (annotation, expected) in [
        // An object a utility type gives is labelled with the
        // application (upstream's rule).
        (
            "Partial<{ a: number; b: string }>",
            prelude_alias(
                "Partial",
                vec![ab()],
                object(vec![
                    ("a", optional(Type::Number)),
                    ("b", optional(Type::String)),
                ]),
            ),
        ),
        (
            "Required<{ a?: number }>",
            prelude_alias(
                "Required",
                vec![object(vec![("a", optional(Type::Number))])],
                object(vec![("a", field(Type::Number))]),
            ),
        ),
        (
            "Readonly<{ a: number }>",
            prelude_alias(
                "Readonly",
                vec![object(vec![("a", field(Type::Number))])],
                object(vec![("a", fixed(Type::Number))]),
            ),
        ),
        (
            "Pick<{ a: number; b: string }, \"a\">",
            prelude_alias(
                "Pick",
                vec![ab(), string_literal("a")],
                object(vec![("a", field(Type::Number))]),
            ),
        ),
        (
            "Omit<{ a: number; b: string }, \"a\">",
            prelude_alias(
                "Omit",
                vec![ab(), string_literal("a")],
                object(vec![("b", field(Type::String))]),
            ),
        ),
        // What is no object or union is bare, and so is what the other
        // utility types give.
        ("Readonly<string[]>", readonly(array_of(Type::String))),
        ("Partial<number>", Type::Number),
        (
            "Exclude<\"a\" | \"b\" | \"c\", \"a\">",
            Type::Union(vec![string_literal("b"), string_literal("c")]),
        ),
        ("Extract<\"a\" | 1, string>", string_literal("a")),
        ("NonNullable<string | null | undefined>", Type::String),
        ("ReturnType<() => number[]>", array_of(Type::Number)),
        (
            "Parameters<(a: number, b: string) => void>",
            Type::Tuple(vec![Type::Number, Type::String].into()),
        ),
        ("NoInfer<string>", Type::String),
    ] {
        assert_eq!(lowered_type(annotation), expected, "{annotation}");
    }
}

#[test]
fn a_utility_type_is_bare_or_written_out_where_its_label_would_not_hold() {
    let optional = |ty| ObjectField {
        optional: true,
        ..field(ty)
    };
    for (annotation, expected) in [
        // A union the checker makes for such a utility type keeps the
        // alias, and is bare all the same.
        (
            "NonNullable<string | number | null>",
            Type::Union(vec![Type::Number, Type::String]),
        ),
        // `NoInfer` marks a place inference skips: a value there is of
        // its operand's type.
        (
            "NoInfer<{ a: number }>",
            object(vec![("a", field(Type::Number))]),
        ),
        // A utility type in the type the same utility type maps is
        // written out: no reference, which stands for an application the
        // checker left unevaluated.
        (
            "Partial<{ inner: Partial<{ a: number }> }>",
            prelude_alias(
                "Partial",
                vec![object(vec![(
                    "inner",
                    field(prelude_alias(
                        "Partial",
                        vec![object(vec![("a", field(Type::Number))])],
                        object(vec![("a", optional(Type::Number))]),
                    )),
                )])],
                object(vec![(
                    "inner",
                    optional(prelude_alias(
                        "Partial",
                        vec![object(vec![("a", field(Type::Number))])],
                        object(vec![("a", optional(Type::Number))]),
                    )),
                )]),
            ),
        ),
        // An application whose argument has no lowering is the type it
        // gives, without the label that would name the argument.
        (
            "Omit<{ a: number; s: symbol }, \"s\">",
            object(vec![("a", field(Type::Number))]),
        ),
    ] {
        assert_eq!(lowered_type(annotation), expected, "{annotation}");
    }
    assert_eq!(annotated("<T>", "NoInfer<T>"), var("T"));
    // A read of a place declared `NoInfer<…>` is a read of its operand's
    // type: the mark is no narrowing.
    for source in [
        "function g(x: NoInfer<{ a: number }>): void {\n  x;\n}\n",
        "function g<T>(x: NoInfer<T>): void {\n  x;\n}\n",
    ] {
        let typed_ast = lowered(source);
        let function = &typed_ast.functions[0];
        let read = typed_ast
            .expr_ids()
            .unwrap()
            .map(|id| typed_ast.try_expr(id).unwrap())
            .find(|expr| matches!(expr.kind, TypedExprKind::LocalRef { .. }))
            .unwrap();
        assert_eq!(read.ty, function.params[0].ty, "{source}");
    }
}

#[test]
fn a_generic_functions_result_that_holds_its_type_parameter_is_cast_at_the_call() {
    // A result declared as a union with the type parameter, or as the
    // parameter's refinement, comes back in the erased slot, as one
    // declared as the parameter does: the call casts it to its own type
    // (upstream's `return_erases_to_object_slot` names the union; the
    // refinement is the value of its original).
    for (declaration, call) in [
        (
            "function g<T>(x: T): T | boolean {\n  return x;\n}",
            "g<boolean>(true)",
        ),
        (
            "function g<T>(x: T): T | undefined {\n  return x;\n}",
            "g<boolean>(true)",
        ),
        (
            "function g<T>(x: T & {}): T & {} {\n  return x;\n}",
            "g<boolean>(true)",
        ),
        (
            "function g<T>(x: T): T {\n  return x;\n}",
            "g<boolean>(true)",
        ),
    ] {
        let typed_ast = lowered(&format!("{declaration}\nconst v = {call};\n"));
        let casts: Vec<Option<Type>> = typed_ast
            .expr_ids()
            .unwrap()
            .filter_map(|id| match &typed_ast.try_expr(id).unwrap().kind {
                TypedExprKind::GenericCall { return_cast, .. } => Some(return_cast.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(casts.len(), 1, "{declaration}");
        assert_eq!(
            casts[0].as_ref(),
            Some(&typed_ast.globals[0].ty),
            "{declaration}"
        );
        assert!(
            matches!(
                typed_ast.globals[0].ty.peel(),
                Type::Boolean | Type::Union(_)
            ),
            "{declaration}"
        );
    }
    // A result that holds no type parameter is the declared type's.
    let typed_ast =
        lowered("function g<T>(x: T): number {\n  return 1;\n}\nconst v = g<boolean>(true);\n");
    let cast =
        typed_ast
            .expr_ids()
            .unwrap()
            .find_map(|id| match &typed_ast.try_expr(id).unwrap().kind {
                TypedExprKind::GenericCall { return_cast, .. } => Some(return_cast.clone()),
                _ => None,
            });
    assert_eq!(cast, Some(None));
}

#[test]
fn the_keys_of_a_collection_are_the_names_a_program_can_write() {
    // `keyof string[]` holds the key of the iteration protocol, a unique
    // symbol of the internal file that no program can name (STC0027): the
    // union is of the other keys.
    for (annotation, key) in [
        ("keyof string[]", "length"),
        ("keyof readonly string[]", "length"),
        ("keyof Map<string, number>", "get"),
        ("keyof Set<string>", "has"),
        ("keyof String", "length"),
        ("keyof [number, string]", "length"),
    ] {
        let Type::Union(members) = lowered_type(annotation) else {
            panic!("a union: {annotation}");
        };
        assert!(members.contains(&string_literal(key)), "{annotation}");
        assert!(
            members
                .iter()
                .all(|member| matches!(member, Type::StringLiteral(_) | Type::Number)),
            "{annotation}: {members:?}"
        );
    }
    // A symbol that is no key of the internal file's stays outside the
    // subset (row `symbols`).
    assert_eq!(
        refused("function f(x: string | symbol): void {}\n"),
        [no_type("string | symbol")]
    );
}

#[test]
fn a_mapped_type_over_a_collection_has_the_members_a_program_can_name() {
    // `Readonly<Map<K, V>>` maps every member of `Map`, the one keyed by
    // `Symbol.iterator` too, which no program can name (STC0027): it is
    // no field of the object type.
    let Type::Alias { name, ty, .. } = lowered_type("Readonly<Map<string, number>>") else {
        panic!("a labelled type");
    };
    assert_eq!(name, "Readonly");
    let Type::Object {
        fields,
        index,
        more_indexes,
    } = *ty
    else {
        panic!("an object type");
    };
    assert_eq!((index, more_indexes), (None, Vec::new()));
    assert_eq!(
        fields.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            "clear", "delete", "entries", "forEach", "get", "has", "iterator", "keys", "set",
            "size", "values"
        ]
    );
    assert!(fields.values().all(|field| field.readonly));
}

// ---------------------------------------------------------------------
// A caller's package: enums, aliases and classes
// ---------------------------------------------------------------------

const TYPES: &str = "@acme/types";

fn types_name(name: &str) -> MangledName {
    mangle::package_symbol(TYPES, name)
}

fn type_symbol(name: &str, kind: TypeKind) -> (String, TypeSymbol) {
    (
        name.to_string(),
        TypeSymbol {
            name: name.to_string(),
            mangled_name: types_name(name),
            declaration_span: Span::at(FileId(0)),
            kind,
            type_only: false,
        },
    )
}

fn alias_of(name: &str, generics: Vec<&str>, ty: Type) -> (String, TypeSymbol) {
    type_symbol(
        name,
        TypeKind::Alias {
            generics: GenericParameters::unconstrained(
                generics.into_iter().map(str::to_string).collect(),
            ),
            ty,
            doc: None,
        },
    )
}

fn types_alias_ref(name: &str, args: Vec<Type>) -> Type {
    Type::AliasRef {
        mangled: types_name(name),
        package: Package(TYPES.to_string()),
        name: name.to_string(),
        args,
    }
}

fn types_alias(name: &str, args: Vec<Type>, ty: Type) -> Type {
    Type::Alias {
        mangled: types_name(name),
        package: Package(TYPES.to_string()),
        name: name.to_string(),
        args,
        ty: Box::new(ty),
    }
}

fn level(member: Option<(&str, f64)>) -> Type {
    Type::NumberEnum {
        mangled: types_name("Level"),
        package: Package(TYPES.to_string()),
        name: "Level".to_string(),
        member: member.map(|(name, value)| EnumMember::new(name, LiteralF64(value), 3)),
    }
}

fn kind_of(member: Option<(&str, &str)>) -> Type {
    Type::StringEnum {
        mangled: types_name("Kind"),
        package: Package(TYPES.to_string()),
        name: "Kind".to_string(),
        member: member.map(|(name, value)| EnumMember::new(name, value.to_string(), 2)),
    }
}

/// The aliases of `@acme/types` that name each other (`Ping` and `Pong`,
/// neither itself) and the one that holds a utility type applied to
/// itself (`Tree`).
fn mutual_aliases() -> Vec<(String, TypeSymbol)> {
    vec![
        // An alias of an object type of its argument, and one that holds
        // it at itself.
        alias_of("Hold", vec!["T"], object(vec![("x", field(var("T")))])),
        // The same through an array of the application.
        alias_of(
            "Knots",
            Vec::new(),
            object(vec![(
                "f",
                field(array_of(types_alias_ref(
                    "Hold",
                    vec![types_alias_ref("Knots", Vec::new())],
                ))),
            )]),
        ),
        alias_of(
            "Knot",
            Vec::new(),
            object(vec![(
                "f",
                field(types_alias_ref(
                    "Hold",
                    vec![types_alias_ref("Knot", Vec::new())],
                )),
            )]),
        ),
        // Two aliases that name each other, neither itself.
        alias_of(
            "Ping",
            Vec::new(),
            object(vec![(
                "pong",
                field(Type::Union(vec![
                    types_alias_ref("Pong", Vec::new()),
                    Type::Null,
                ])),
            )]),
        ),
        alias_of(
            "Pong",
            Vec::new(),
            object(vec![(
                "ping",
                field(Type::Union(vec![
                    types_alias_ref("Ping", Vec::new()),
                    Type::Null,
                ])),
            )]),
        ),
        // An alias that holds a utility type applied to itself.
        alias_of(
            "Tree",
            Vec::new(),
            object(vec![(
                "kids",
                field(array_of(prelude_alias_ref(
                    "Partial",
                    vec![types_alias_ref("Tree", Vec::new())],
                ))),
            )]),
        ),
    ]
}

/// `@acme/types`: two enums, an enum of one member, aliases (one of a
/// union, a generic one, a recursive one, one whose recursion grows its
/// argument) and a constant of each, so that a script has values of them.
fn types() -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package(TYPES);
    let node = |next: Type| {
        object(vec![
            ("value", field(Type::Number)),
            ("next", field(Type::Union(vec![next, Type::Null]))),
        ])
    };
    let pair = object(vec![
        ("first", field(var("T"))),
        ("second", field(var("T"))),
    ]);
    declaration.types.extend([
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
            "Only",
            TypeKind::NumberEnum {
                variants: vec![("One".to_string(), 1.0)],
                doc: None,
            },
        ),
        alias_of(
            "Id",
            Vec::new(),
            Type::Union(vec![Type::Number, Type::String]),
        ),
        alias_of("Pair", vec!["T"], pair),
        alias_of(
            "List",
            Vec::new(),
            node(types_alias_ref("List", Vec::new())),
        ),
        alias_of(
            "Grow",
            vec!["T"],
            object(vec![
                ("value", field(var("T"))),
                (
                    "next",
                    field(Type::Union(vec![
                        types_alias_ref("Grow", vec![array_of(var("T"))]),
                        Type::Null,
                    ])),
                ),
            ]),
        ),
    ]);
    declaration.types.extend(mutual_aliases());
    let constant = |name: &str, ty: Type| {
        (
            name.to_string(),
            ValueSymbol {
                name: name.to_string(),
                mangled_name: types_name(name),
                declaration_span: Span::at(FileId(0)),
                kind: ValueKind::Const { ty, doc: None },
                type_only: false,
            },
        )
    };
    declaration.values.extend([
        constant("level", level(None)),
        constant("kind", kind_of(None)),
        constant("list", types_alias_ref("List", Vec::new())),
    ]);
    declaration
}

/// The typed AST and the diagnostics of the script `source` inferred with
/// the runtime's declarations and `extra`.
fn inferred_with(source: &str, extra: &[PackageDeclaration]) -> (TypedAst, Vec<Diagnostic>) {
    let (tree, diagnostics) = SyntaxTree::parse(source, FILE).unwrap();
    assert_eq!(diagnostics, []);
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain(extra.iter().cloned()).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    infer_with_features(Features::ALL, source, "main", &tree, &refs, &[]).unwrap()
}

const IMPORT: &str = "import * as types from \"@acme/types\";\n";

/// The lowered type of the parameter `x: <annotation>` of a function of a
/// script that imports `@acme/types` as `types`.
fn typed_with_types(generics: &str, annotation: &str) -> Type {
    let source = format!("{IMPORT}function f{generics}(x: {annotation}): void {{}}\n");
    let (typed_ast, diagnostics) = inferred_with(&source, &[types()]);
    assert_eq!(diagnostics, [], "{annotation}");
    typed_ast.functions[0].params[0].ty.clone()
}

#[test]
fn an_enum_of_a_package_and_its_members_are_the_contracts_enum_types() {
    for (annotation, expected) in [
        ("types.Level", level(None)),
        ("types.Level.Mid", level(Some(("Mid", 1.0)))),
        ("types.Level.High", level(Some(("High", 5.0)))),
        ("types.Kind", kind_of(None)),
        ("types.Kind.B", kind_of(Some(("B", "b")))),
        // A union that names every member is the enum, and one of some
        // of them a union of members.
        (
            "types.Level.Low | types.Level.Mid | types.Level.High",
            level(None),
        ),
        (
            "types.Level.Low | types.Level.High",
            Type::Union(vec![level(Some(("High", 5.0))), level(Some(("Low", 0.0)))]),
        ),
        (
            "types.Level | undefined",
            Type::Union(vec![Type::Undefined, level(None)]),
        ),
        // The one member of an enum has the enum's own type.
        (
            "types.Only.One",
            Type::NumberEnum {
                mangled: types_name("Only"),
                package: Package(TYPES.to_string()),
                name: "Only".to_string(),
                member: None,
            },
        ),
    ] {
        assert_eq!(typed_with_types("", annotation), expected, "{annotation}");
    }
}

#[test]
fn a_type_lowered_inside_an_application_is_that_places_only() {
    // `Knot` holds `Hold<Knot>`. Lowered first inside `Hold<Knot>`, where
    // the application is met again inside itself and written as a
    // reference, `Knot`'s type there is that place's: asked for on its
    // own afterwards, it is the type it is when asked for first.
    let knot_ref = types_alias_ref("Knot", Vec::new());
    let knot = types_alias(
        "Knot",
        Vec::new(),
        object(vec![(
            "f",
            field(types_alias(
                "Hold",
                vec![knot_ref.clone()],
                object(vec![("x", field(knot_ref))]),
            )),
        )]),
    );
    assert_eq!(typed_with_types("", "types.Knot"), knot);
    // The application's own type is the same in either order too: its
    // label's argument is lowered inside it, as its body is.
    let hold = typed_with_types("", "types.Hold<types.Knot>");
    for parameters in [
        "p: types.Hold<types.Knot>, q: types.Knot",
        "q: types.Knot, p: types.Hold<types.Knot>",
    ] {
        let source = format!("{IMPORT}function f({parameters}): void {{}}\n");
        let (typed_ast, diagnostics) = inferred_with(&source, &[types()]);
        assert_eq!(diagnostics, [], "{parameters}");
        let parameter = |name: &str| {
            &typed_ast.functions[0]
                .params
                .iter()
                .find(|param| param.name.name == name)
                .unwrap()
                .ty
        };
        assert_eq!(parameter("q"), &knot, "{parameters}");
        assert_eq!(parameter("p"), &hold, "{parameters}");
    }
    // A kept type that holds a kept application says what the
    // application writes out: the array of `Hold<Knots>`, kept after the
    // application, is lowered again inside `Knots`.
    let alone = typed_with_types("", "types.Knots");
    let source = format!(
        "{IMPORT}function f(p: types.Hold<types.Knots>, r: types.Hold<types.Knots>[], q: types.Knots): void {{}}\n"
    );
    let (typed_ast, diagnostics) = inferred_with(&source, &[types()]);
    assert_eq!(diagnostics, []);
    assert_eq!(typed_ast.functions[0].params[2].ty, alone);
    // An alias that names itself, applied to its own application: inside
    // the body the argument is met as the alias inside itself, and is
    // written as the reference to that application (which the contract
    // resolves as the type), not written out.
    let Type::Alias { ty, .. } = typed_with_types("", "types.Grow<types.Grow<string>>") else {
        panic!("a labelled type");
    };
    let Type::Object { fields, .. } = *ty else {
        panic!("an object type");
    };
    assert_eq!(
        fields["value"].ty,
        types_alias_ref("Grow", vec![Type::String])
    );
}

#[test]
fn aliases_that_name_each_other_end_where_the_walk_meets_itself() {
    // Two aliases that name each other end where the walk meets the one
    // it is lowering, whichever is asked for.
    let pong = types_alias(
        "Pong",
        Vec::new(),
        object(vec![(
            "ping",
            field(Type::Union(vec![
                Type::Null,
                types_alias(
                    "Ping",
                    Vec::new(),
                    object(vec![(
                        "pong",
                        field(Type::Union(vec![
                            Type::Null,
                            types_alias_ref("Pong", Vec::new()),
                        ])),
                    )]),
                ),
            ])),
        )]),
    );
    assert_eq!(typed_with_types("", "types.Pong"), pong);
    // A utility type applied to the alias inside its own definition: the
    // application is written once, and inside itself it is the reference
    // to the alias synthesized for it (SUB-2154, INT-016), which the
    // script's types declare.
    let partial_tree = Type::alias_ref(
        Package::user(),
        "Partial%u1",
        mangle::package_symbol(mangle::USER_PACKAGE, "Partial%u1"),
        Vec::new(),
    );
    let tree = types_alias(
        "Tree",
        Vec::new(),
        object(vec![(
            "kids",
            field(array_of(prelude_alias(
                "Partial",
                vec![types_alias_ref("Tree", Vec::new())],
                object(vec![(
                    "kids",
                    ObjectField {
                        optional: true,
                        ..field(array_of(partial_tree))
                    },
                )]),
            ))),
        )]),
    );
    assert_eq!(typed_with_types("", "types.Tree"), tree);
}

#[test]
fn aliases_that_name_each_other_at_growing_arguments_end_at_a_reference() {
    // `GX<A>` holds a `GY<A[]>`, which holds a `GX<B[]>`: no application
    // is met inside itself, and the walk ends where it meets `GX` inside
    // its own body, at the reference upstream writes for an alias its
    // declarations lead back to (before, at the limit of 512 levels).
    let nullable = |ty: Type| Type::union(vec![ty, Type::Null]);
    let mut declaration = PackageDeclaration::with_package(TYPES);
    declaration.types.extend([
        alias_of(
            "GX",
            vec!["A"],
            object(vec![(
                "y",
                field(nullable(types_alias_ref("GY", vec![array_of(var("A"))]))),
            )]),
        ),
        alias_of(
            "GY",
            vec!["B"],
            object(vec![(
                "x",
                field(nullable(types_alias_ref("GX", vec![array_of(var("B"))]))),
            )]),
        ),
        // An alias that names another, which does not lead back to it.
        alias_of(
            "Outer",
            vec!["T"],
            object(vec![(
                "inner",
                field(types_alias_ref("Inner", vec![var("T")])),
            )]),
        ),
        alias_of("Inner", vec!["T"], object(vec![("value", field(var("T")))])),
    ]);
    let typed = |annotation: &str| {
        let source = format!("{IMPORT}function f(x: {annotation}): void {{}}\n");
        let (typed_ast, diagnostics) = inferred_with(&source, std::slice::from_ref(&declaration));
        assert_eq!(diagnostics, [], "{annotation}");
        typed_ast.functions[0].params[0].ty.clone()
    };
    let strings = array_of(Type::String);
    assert_eq!(
        typed("types.GX<string>"),
        types_alias(
            "GX",
            vec![Type::String],
            object(vec![(
                "y",
                field(Type::Union(vec![
                    Type::Null,
                    types_alias(
                        "GY",
                        vec![strings.clone()],
                        object(vec![(
                            "x",
                            field(Type::Union(vec![
                                Type::Null,
                                types_alias_ref("GX", vec![array_of(strings)]),
                            ])),
                        )]),
                    ),
                ])),
            )]),
        )
    );
    // An alias in its own type argument, whose declarations do not lead
    // back to it, is written out.
    let inner = |of: Type| {
        types_alias(
            "Inner",
            vec![of.clone()],
            object(vec![("value", field(of))]),
        )
    };
    let outer = |of: Type| {
        types_alias(
            "Outer",
            vec![of.clone()],
            object(vec![("inner", field(inner(of)))]),
        )
    };
    assert_eq!(
        typed("types.Outer<types.Outer<number>>"),
        outer(outer(Type::Number))
    );
}

#[test]
fn an_alias_of_a_package_is_labelled_and_names_itself_by_a_reference() {
    // An alias of a union labels the union; among a union's members the
    // contract writes it out (`Type::union`).
    let id = Type::Union(vec![Type::Number, Type::String]);
    assert_eq!(
        typed_with_types("", "types.Id"),
        types_alias("Id", Vec::new(), id)
    );
    assert_eq!(
        typed_with_types("", "types.Id | null"),
        Type::Union(vec![Type::Number, Type::String, Type::Null])
    );
    // A generic alias with its type arguments; inside itself through a
    // type argument it is written out again: no recursion.
    let pair = |of: Type| {
        types_alias(
            "Pair",
            vec![of.clone()],
            object(vec![("first", field(of.clone())), ("second", field(of))]),
        )
    };
    assert_eq!(
        typed_with_types("", "types.Pair<number>"),
        pair(Type::Number)
    );
    assert_eq!(
        typed_with_types("", "types.Pair<types.Pair<number>>"),
        pair(pair(Type::Number))
    );
    assert_eq!(typed_with_types("<T>", "types.Pair<T>"), pair(var("T")));
    // An alias whose body names it: the body once, with the reference to
    // the alias where it names itself (upstream's back-edge).
    let list = types_alias(
        "List",
        Vec::new(),
        object(vec![
            ("value", field(Type::Number)),
            (
                "next",
                field(Type::Union(vec![
                    Type::Null,
                    types_alias_ref("List", Vec::new()),
                ])),
            ),
        ]),
    );
    assert_eq!(typed_with_types("", "types.List"), list);
    assert_eq!(typed_with_types("", "types.List[]"), array_of(list.clone()));
    // The union its body holds, met first outside the alias: the alias
    // written out, and inside it the reference.
    let list_or_null = Type::Union(vec![Type::Null, list.clone()]);
    assert_eq!(typed_with_types("", "types.List | null"), list_or_null);
    // And met after the alias was lowered: the union lowered inside the
    // body, which holds the reference, is that place's only.
    let source = format!(
        "{IMPORT}function f(x: types.List, y: types.List | null, z: types.List): void {{}}\n"
    );
    let (typed_ast, diagnostics) = inferred_with(&source, &[types()]);
    assert_eq!(diagnostics, []);
    let params: Vec<&Type> = typed_ast.functions[0]
        .params
        .iter()
        .map(|param| &param.ty)
        .collect();
    assert_eq!(params, [&list, &list_or_null, &list]);
    // One whose recursion grows its argument ends at the reference too.
    assert_eq!(
        typed_with_types("", "types.Grow<string>"),
        types_alias(
            "Grow",
            vec![Type::String],
            object(vec![
                ("value", field(Type::String)),
                (
                    "next",
                    field(Type::Union(vec![
                        Type::Null,
                        types_alias_ref("Grow", vec![array_of(Type::String)]),
                    ])),
                ),
            ]),
        )
    );
    // A value of a recursive alias has the alias's type, written out.
    let source = format!("{IMPORT}const l = types.list;\n");
    let (typed_ast, diagnostics) = inferred_with(&source, &[types()]);
    assert_eq!(diagnostics, []);
    assert_eq!(typed_ast.globals[0].ty, list);
}

#[test]
fn a_callers_alias_of_a_utility_type_is_the_type_it_gives() {
    // A caller's alias whose body is a utility type of the prelude (whose
    // declared body names the utility itself, as its marker) is no cycle:
    // it is the type TypeScript gives it, and never a type of an
    // unsupplied package. (Before, the renderer took the marker for a
    // cycle and wrote the alias as an opaque placeholder, and the
    // lowering named the supplied package as not supplied.)
    let optional_v = |of: Type| {
        object(vec![(
            "v",
            ObjectField {
                ty: of,
                optional: true,
                readonly: false,
                method: false,
            },
        )])
    };
    let mut declaration = PackageDeclaration::with_package(TYPES);
    declaration.types.extend([
        alias_of(
            "Q",
            vec!["T"],
            prelude_alias_ref("Partial", vec![object(vec![("v", field(var("T")))])]),
        ),
        alias_of(
            "U",
            Vec::new(),
            Type::union(vec![
                prelude_alias_ref("Partial", vec![object(vec![("v", field(Type::Number))])]),
                Type::Null,
            ]),
        ),
    ]);
    for (annotation, expected) in [
        ("types.Q<number>", optional_v(Type::Number)),
        ("types.U", optional_v(Type::Number)),
    ] {
        let source = format!("{IMPORT}function f(x: {annotation}): void {{\n  x;\n}}\n");
        let (typed_ast, diagnostics) = inferred_with(&source, std::slice::from_ref(&declaration));
        assert_eq!(diagnostics, [], "{annotation}");
        let lowered = typed_ast.functions[0].params[0].ty.peel().clone();
        let object = match lowered {
            Type::Union(members) => members
                .into_iter()
                .find(|member| !matches!(member.peel(), Type::Null))
                .map(|member| member.peel().clone()),
            other => Some(other),
        };
        assert_eq!(object, Some(expected), "{annotation}");
    }
    // Aliases that are a cycle (TypeScript's `any`, TS2456 at the
    // declaration) are no types of an unsupplied package either: the
    // error names the alias and its package, and never the placeholder
    // the global scope declares for it.
    let mut cycle = PackageDeclaration::with_package(TYPES);
    cycle.types.extend([
        alias_of("A", Vec::new(), types_alias_ref("B", Vec::new())),
        alias_of("B", Vec::new(), types_alias_ref("A", Vec::new())),
    ]);
    let source = format!("{IMPORT}function f(x: types.A): void {{\n  x;\n}}\n");
    let (_, diagnostics) = inferred_with(&source, &[cycle]);
    let messages: Vec<&str> = diagnostics
        .iter()
        .map(|diagnostic| diagnostic.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "the type `A` of the package `@acme/types` cannot be compiled: it is an alias that refers to itself, which TypeScript reads as `any`"
        ]
    );
    assert!(
        diagnostics[0]
            .help
            .iter()
            .all(|help| !help.contains("__submilli"))
    );
}

#[test]
fn a_callers_recursive_alias_over_a_utility_type_is_a_synthesized_alias() {
    // A caller's alias whose body is a utility type of the prelude over an
    // object that names the alias again: the checker keeps the utility's
    // alias on each instantiation, not the caller's (I-121). At the same
    // type arguments the application is met inside itself and refers to
    // the alias synthesized for it (INT-016); at growing ones no
    // application recurs, and the walk ends at the limit of the type depth
    // (I-121's rest), where TypeScript accepts the program.
    let partial_of = |q: Type| {
        prelude_alias_ref(
            "Partial",
            vec![object(vec![("v", field(var("T"))), ("q", field(q))])],
        )
    };
    let same = {
        let mut declaration = PackageDeclaration::with_package(TYPES);
        declaration.types.extend([alias_of(
            "Q",
            vec!["T"],
            partial_of(types_alias_ref("Q", vec![var("T")])),
        )]);
        declaration
    };
    let source = format!("{IMPORT}function f(x: types.Q<number>): void {{\n  x;\n}}\n");
    let (typed_ast, diagnostics) = inferred_with(&source, &[same]);
    assert_eq!(diagnostics, [], "{diagnostics:#?}");
    let synthesized = Type::alias_ref(
        Package::user(),
        "Partial%u1",
        mangle::package_symbol(mangle::USER_PACKAGE, "Partial%u1"),
        Vec::new(),
    );
    let body = object(vec![
        (
            "q",
            ObjectField {
                optional: true,
                ..field(synthesized.clone())
            },
        ),
        (
            "v",
            ObjectField {
                optional: true,
                ..field(Type::Number)
            },
        ),
    ]);
    assert_eq!(
        typed_ast.functions[0].params[0].ty,
        prelude_alias(
            "Partial",
            vec![object(vec![
                ("q", field(synthesized)),
                ("v", field(Type::Number))
            ])],
            body.clone()
        )
    );
    assert!(typed_ast.types.iter().any(|declaration| matches!(
        declaration,
        submilli_front_end::TypedTypeDecl::Alias(alias)
            if alias.name.name == "Partial%u1" && alias.ty == body
    )));
    let growing = {
        let mut declaration = PackageDeclaration::with_package(TYPES);
        declaration.types.extend([alias_of(
            "Q",
            vec!["T"],
            partial_of(types_alias_ref("Q", vec![array_of(var("T"))])),
        )]);
        declaration
    };
    let (tree, parsed) = SyntaxTree::parse(&source, FILE).unwrap();
    assert_eq!(parsed, []);
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain([growing]).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    let failure =
        infer_with_features(Features::ALL, &source, "main", &tree, &refs, &[]).unwrap_err();
    assert!(
        matches!(
            failure.fatal,
            Some(submilli_front_end::compiler_error::CompilerFailure::Limit { ref message, .. })
                if message == "type nesting exceeds the compiler limit of 512 levels"
        ),
        "{failure:?}"
    );
}

#[test]
fn a_member_of_a_packages_enum_is_read_as_its_value() {
    // A member of an enum of the global scope is read as its value
    // (INT-016), as one of the script's own.
    let source = format!(
        "{IMPORT}function f(): number {{\n  const high = types.Level.High;\n  const b = types.Kind.B;\n  return 1;\n}}\n"
    );
    let (typed_ast, diagnostics) = inferred_with(&source, &[types()]);
    assert_eq!(diagnostics, []);
    let reads: Vec<(TypedExprKind, Type)> = typed_ast
        .expr_ids()
        .unwrap()
        .map(|id| {
            let expr = typed_ast.try_expr(id).unwrap();
            (expr.kind.clone(), expr.ty.clone())
        })
        .collect();
    assert!(
        reads.iter().any(|(kind, ty)| matches!(
            kind,
            TypedExprKind::NumberEnumMember { enum_mangled, variant, value }
                if *enum_mangled == types_name("Level") && variant.name == "High" && value.total_cmp(&5.0).is_eq()
        ) && *ty == level(Some(("High", 5.0)))),
        "{reads:#?}"
    );
    assert!(
        reads.iter().any(|(kind, ty)| matches!(
            kind,
            TypedExprKind::StringEnumMember { enum_mangled, variant, value }
                if *enum_mangled == types_name("Kind") && variant.name == "B" && value == "b"
        ) && *ty == kind_of(Some(("B", "b")))),
        "{reads:#?}"
    );
}

#[test]
fn a_callers_alias_named_with_null_inside_its_own_union_refers_to_itself() {
    // `A | null` inside `A`'s body is a union the checker flattens
    // without the alias: it is the alias's back-edge and `null` (INT-016,
    // as for a script's alias).
    let a = types_alias_ref("A", Vec::new());
    let body = Type::union(vec![
        Type::String,
        object(vec![("b", field(Type::union(vec![Type::Null, a])))]),
    ]);
    let mut declaration = PackageDeclaration::with_package(TYPES);
    declaration
        .types
        .extend([alias_of("A", Vec::new(), body.clone())]);
    let source = format!("{IMPORT}function f(x: types.A): void {{}}\n");
    let (typed_ast, diagnostics) = inferred_with(&source, &[declaration]);
    assert_eq!(diagnostics, [], "{diagnostics:#?}");
    assert_eq!(
        typed_ast.functions[0].params[0].ty,
        types_alias("A", Vec::new(), body)
    );
}

#[test]
fn a_callers_application_met_again_in_its_labels_arguments_is_a_synthesized_alias() {
    // As for a script's alias: `Partial<A>` met again only in `Pick`'s
    // label arguments refers to the alias synthesized for it, which the
    // script declares.
    let a = types_alias_ref("A", Vec::new());
    let body = object(vec![
        ("k", field(Type::Number)),
        (
            "m",
            field(Type::AliasRef {
                mangled: mangle::prelude("Pick"),
                package: Package::prelude(),
                name: "Pick".to_string(),
                args: vec![
                    prelude_alias_ref("Partial", vec![a]),
                    Type::StringLiteral("k".to_string()),
                ],
            }),
        ),
    ]);
    let mut declaration = PackageDeclaration::with_package(TYPES);
    declaration.types.extend([alias_of("A", Vec::new(), body)]);
    let source = format!("{IMPORT}function f(x: types.A, y: types.A | null): void {{\n  x;\n}}\n");
    let (_, diagnostics) = inferred_with(&source, &[declaration]);
    assert_eq!(diagnostics, [], "{diagnostics:#?}");
}

// ---------------------------------------------------------------------
// INT-017, review round 1
// ---------------------------------------------------------------------

#[test]
fn an_alias_of_the_internal_file_nested_in_its_own_argument_is_written_out() {
    // `Record` names itself nowhere in its declaration: an application in
    // another's argument is written out as the base did (only an alias
    // whose body applies it again, `FlatArray`, is refused inside itself).
    assert_eq!(
        lowered_type("Record<string, { a: Record<string, number> }>").to_string(),
        "{ [key: string]: { a: { [key: string]: number } } }"
    );
    assert_eq!(
        lowered_type("Record<\"a\" | \"b\", Record<\"c\", string>>").to_string(),
        "{ a: { c: string }; b: { c: string } }"
    );
}

#[test]
fn a_conditional_types_branch_that_names_its_check_type_is_that_type() {
    // In the true branch the checker writes the check type as a
    // substitution type (`getConditionalFlowTypeOfType`), for checking
    // only: TypeScript writes the type parameter.
    let Type::Conditional { check, true_ty, .. } = annotated("<T>", "T extends string ? T : never")
    else {
        panic!("a conditional type");
    };
    assert_eq!((*check, *true_ty), (var("T"), var("T")));
    let source = "type Ex<T, U> = T extends U ? T : never;\ntype Pair<X> = X extends (infer U)[] ? [X, U] : never;\nfunction f<T, U>(x: Ex<T, U>, y: Pair<T>): void {}\n";
    let typed_ast = lowered(source);
    assert_eq!(
        typed_ast.functions[0]
            .params
            .iter()
            .map(|param| param.ty.to_string())
            .collect::<Vec<_>>(),
        ["Ex<T, U>", "Pair<T>"]
    );
}

/// The text of the lowered parameter `x` of a function of the type
/// parameters `generics`, after the declarations `before`.
fn annotated_after(before: &str, generics: &str, annotation: &str) -> String {
    let source = format!("{before}\nfunction f{generics}(x: {annotation}): void {{}}\n");
    lowered(&source).functions[0].params[0]
        .ty
        .peel()
        .to_string()
}

#[test]
fn an_infer_name_keeps_the_constraint_the_program_writes() {
    // `Conditional.infer_constraints` (CD-031, INT-079), by position: at
    // `number[]` TypeScript gives `never`, and a template's `infer N
    // extends number` reads a number.
    let of = |annotation: &str| annotated("<T>", annotation);
    let Type::Conditional {
        infers,
        infer_constraints,
        ..
    } = of("T extends [infer A, infer B extends string] ? [A, B] : never")
    else {
        panic!("a conditional type");
    };
    assert_eq!(infers, ["A", "B"]);
    assert_eq!(infer_constraints, [None, Some(Type::String)]);
    for text in [
        "T extends (infer U extends string)[] ? U : never",
        "T extends `v${infer N extends number}` ? N : never",
        // A constraint that names its own name.
        "T extends { a: (infer U extends { b: U } | null) } ? U : never",
    ] {
        assert_eq!(of(text).to_string(), text);
    }
    // No constraint of any name: the contract's empty list.
    let Type::Conditional {
        infer_constraints, ..
    } = of("T extends [infer A, infer B] ? [A, B] : never")
    else {
        panic!("a conditional type");
    };
    assert_eq!(infer_constraints, []);
}

#[test]
fn an_infer_constraint_is_the_one_of_the_instance() {
    // The constraint names the alias's type parameter, which each use of
    // the alias gives an argument.
    let has = "type Has<T, C> = T extends { v: infer U extends C } ? U : never;";
    assert_eq!(
        annotated_after(has, "<X, K extends string>", "Has<X, K[]>"),
        "X extends { v: (infer U extends K[]) } ? U : never"
    );
}

#[test]
fn an_infer_name_keeps_the_constraint_a_type_reference_implies() {
    // TypeScript implies a name's constraint by the reference that holds
    // it, and an alias may leave no trace of itself: `Id<infer U>` is
    // `infer U`, whose constraint is still `string`. It may name another
    // name of the clause, which a program cannot write.
    let aliases = "type Id<X extends string> = X;\ntype Sub<A, B extends A> = B;\ninterface Box<X extends string> { v: X }";
    let of = |annotation: &str| annotated_after(aliases, "<T>", annotation);
    assert_eq!(
        of("T extends { v: Id<infer U> } ? U : never"),
        "T extends { v: (infer U extends string) } ? U : never"
    );
    assert_eq!(
        of("T extends [infer P, Sub<infer P, infer Q>] ? Q : never"),
        "T extends [infer P, (infer Q extends P)] ? Q : never"
    );
    // One a place implies that the tree keeps is that place's.
    for text in [
        "T extends Box<infer U> ? U : never",
        "T extends { v: [Box<infer U>] } ? U : never",
        "T extends `v${infer N}` ? N : never",
        "T extends ((...arg0: infer R) => void) ? R : never",
    ] {
        assert_eq!(of(text), text);
    }
    // Declared twice, the constraint is of both places.
    assert_eq!(
        of("T extends [Box<infer U>, Id<infer U>] ? U : never"),
        "T extends [Box<(infer U extends string)>, (infer U extends string)] ? U : never"
    );
    // One of a place that an alias forgets, or a union.
    let aliases = "type K<X> = string;";
    let bounds_of = |annotation: &str| {
        let source = format!("{aliases}\nfunction f<T>(x: {annotation}): void {{}}\n");
        let Type::Conditional {
            extends,
            infer_constraints,
            ..
        } = lowered(&source).functions[0].params[0].ty.clone()
        else {
            panic!("a conditional type");
        };
        (*extends, infer_constraints)
    };
    let unknowns = Type::Array(Box::new(Type::Unknown));
    assert_eq!(
        bounds_of("T extends string | `${infer N}` ? N : never"),
        (Type::String, vec![Some(Type::String)])
    );
    assert_eq!(
        bounds_of("T extends K<`${infer N}`> ? N : never"),
        (Type::String, vec![Some(Type::String)])
    );
    assert_eq!(
        bounds_of("T extends K<[...infer N]> ? N : never"),
        (Type::String, vec![Some(unknowns.clone())])
    );
    assert_eq!(
        bounds_of("T extends K<(...a: infer N) => void> ? N : never"),
        (Type::String, vec![Some(unknowns)])
    );
    // A forgotten name with no constraint says so; one whose constraint
    // has no form (a mapped type's key, which may be a symbol) has none
    // stated (I-1764).
    assert_eq!(
        bounds_of("T extends K<infer N> ? N : never"),
        (Type::String, vec![Some(Type::Unknown)])
    );
    assert_eq!(
        bounds_of("T extends K<{ [P in infer N]: 1 }> ? N : never"),
        (Type::String, vec![])
    );
}

#[test]
fn a_constraint_a_place_implies_is_left_out_where_the_types_meet_a_limit_with_it() {
    let keys: Vec<String> = (0..300).map(|key| format!("\"k{key}\"")).collect();
    let names = |of: &str| {
        let names: Vec<String> = (0..400)
            .map(|name| format!("{of}<infer A{name}>"))
            .collect();
        format!(
            "function f<T>(x: T extends [{}] ? A0 : never): void {{}}\n",
            names.join(", ")
        )
    };
    // Each copy of `Keys` is 300 of the 65,536 parts a type may have. An
    // interface states the constraint; `Id` leaves no trace of itself, and
    // the program is lowered without what it implies.
    for (holder, of) in [
        ("interface Bx<X extends Keys> { x: X }", "Bx"),
        ("type Id<X extends Keys> = X;", "Id"),
    ] {
        let source = format!("type Keys = {};\n{holder}\n{}", keys.join(" | "), names(of));
        let typed_ast = lowered(&source);
        let Type::Conditional {
            infer_constraints, ..
        } = &typed_ast.functions[0].params[0].ty
        else {
            panic!("a conditional type");
        };
        assert_eq!(infer_constraints, &[], "{of}");
    }
    // Constraints that double at each of 13 levels.
    let levels: String = (1..=13)
        .map(|level| {
            let below = format!("B{}<Z, infer", level - 1);
            format!(
                "type B{level}<Z, X extends (Z extends [{below} P>, {below} Q>] ? [P, Q] : unknown)> \
                 = {{ x: X; z: Z }};\n"
            )
        })
        .collect::<Vec<_>>()
        .concat();
    let source = format!(
        "type B0<Z, X extends string> = {{ x: X; z: Z }};\n{levels}\
         function f<T>(x: (T extends [B13<T, infer P>, B13<T, infer Q>] ? [P, Q] : never) \
         | null): void {{}}\n"
    );
    let started = std::time::Instant::now();
    assert_eq!(lowered(&source).functions.len(), 1);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn an_infer_constraint_with_no_form_is_refused_where_the_program_writes_it() {
    // A symbol has no form in the contract: a constraint that holds one is
    // part of the type the program writes. The one that `Record` implies
    // (`string | number | symbol`) is left out, as `Record` states it
    // (I-1764).
    let written = "T extends { [P in infer K extends string | symbol]: number; } ? K : never";
    assert_eq!(
        refused(&format!("function f<T>(x: {written}): void {{}}\n")),
        [no_type(written)]
    );
    let implied = annotated_after("", "<T>", "T extends Record<infer K, infer V> ? K : null");
    assert!(!implied.contains("infer K extends"), "{implied}");
}

#[test]
fn an_infer_constraint_that_names_a_binder_inside_the_extends_type_has_no_form() {
    // The contract holds a constraint beside the clause's names (CD-163):
    // a mapped type's key inside the `extends` type is not in scope there.
    let own = "T extends { [P in keyof T as infer U extends P]: 1; } ? 1 : 0";
    assert_eq!(
        refused(&format!("function f<T>(x: {own}): void {{}}\n")),
        [no_type(own)]
    );
    // An alias of one is refused once, at its declaration.
    let refusals = refused(
        "function g<T>(t: T): void {\n\
           type M<A> = A extends { [P in keyof A as infer U extends P]: 1 } ? 1 : 0;\n\
           let x: M<{ t: T }> | null = null;\n\
         }\n",
    );
    assert_eq!(refusals, [no_type("M<A>")]);
    // One a type reference implies is left out, as one with no form is
    // (I-1765).
    let implied = annotated_after(
        "type Of<X extends Y, Y> = X;\n",
        "<T>",
        "T extends { [P in keyof T as Of<infer U, P>]: 1; } ? 1 : null",
    );
    assert!(implied.contains("as infer U]"), "{implied}");
    // A key bound around the conditional type, and one bound inside the
    // constraint, are in scope.
    for (written, constraint) in [
        (
            "{ [P in keyof T]: T[P] extends (infer U extends P)[] ? U : null; }",
            "infer U extends P)[]",
        ),
        (
            "T extends { v: infer U extends { [Q in keyof T]: Q; }; } ? U : null",
            "infer U extends { [Q in keyof T]: Q",
        ),
    ] {
        let lowered = annotated_after("", "<T>", written);
        assert!(lowered.contains(constraint), "{lowered}");
    }
}

#[test]
fn a_binder_inside_another_takes_a_name_of_its_own() {
    // No two type variables the lowering binds share a name: an alias's
    // body instantiated inside a mapped type, or `Record`'s own key, never
    // captures the outer key its template names.
    let source =
        "function f<T, U>(t: T, u: U, x: { [P in keyof T]: Record<keyof U, P> }): void {}\n";
    let typed_ast = lowered(source);
    let Type::Mapped {
        key: outer,
        template,
        ..
    } = &typed_ast.functions[0].params[2].ty
    else {
        panic!("{:?}", typed_ast.functions[0].params[2].ty);
    };
    let Type::Mapped {
        key: inner,
        template: inner_template,
        ..
    } = template.peel()
    else {
        panic!("{template:?}");
    };
    assert_ne!(outer, inner);
    assert_eq!(**inner_template, Type::TypeVar(outer.clone()));
    let source = "type Opt<X> = { [K in keyof X]?: X[K] };\nfunction f<T>(x: { [K in keyof T]: Opt<T[K]> }): void {}\n";
    let typed_ast = lowered(source);
    let Type::Mapped {
        key: outer,
        template,
        ..
    } = &typed_ast.functions[0].params[0].ty
    else {
        panic!("{:?}", typed_ast.functions[0].params[0].ty);
    };
    let Type::Mapped {
        key: inner,
        template: inner_template,
        ..
    } = template.peel()
    else {
        panic!("{template:?}");
    };
    assert_ne!(outer, inner);
    assert_eq!(
        **inner_template,
        Type::indexed_access(
            Type::indexed_access(var("T"), Type::TypeVar(outer.clone())),
            Type::TypeVar(inner.clone())
        )
    );
}

#[test]
fn a_synthesized_alias_takes_no_bound_name_as_a_parameter() {
    // `Partial<Tree<K>>` inside `Tree` is a synthesized alias, whose type
    // parameters are the type variables its body names but the ones a
    // mapped type binds there (`P`).
    let source = "type Tree<K extends string> = { kids: Partial<Tree<K>>; m: { [P in K]: P } };\nfunction f<K extends string>(t: Tree<K>): void {}\n";
    let typed_ast = lowered(source);
    assert_eq!(typed_ast.functions[0].params[0].ty.to_string(), "Tree<K>");
}

// ---------------------------------------------------------------------
// INT-017, review round 2
// ---------------------------------------------------------------------

#[test]
fn a_distributed_type_parameter_is_the_one_it_copies() {
    // Inside a conditional type whose check type is a bare type
    // parameter, the checker reads the parameter as a distributed copy
    // (`getDistributedTypeParameter`), which its printer reads as the
    // original: so does the lowering, for a mapped type's key, an `infer`
    // name and a type parameter alike.
    // (The contract's `Display`, upstream's, writes a conditional in a
    // branch without parentheses.)
    for (generics, annotation, text) in [
        (
            "<T>",
            "{ [K in keyof T as K extends \"a\" ? never : K]: T[K] }",
            "{ [K in keyof T as K extends \"a\" ? never : K]: T[K] }",
        ),
        (
            "<T>",
            "{ [K in keyof T]: K extends string ? 1 : 2 }",
            "{ [K in keyof T]: K extends string ? 1 : 2 }",
        ),
        (
            "<T>",
            "T extends { a: infer U } ? (U extends string ? U : 2) : 3",
            "T extends { a: infer U } ? U extends string ? U : 2 : 3",
        ),
        (
            "<T>",
            "T extends (infer U)[] ? [U extends string ? U : 2] : 3",
            "T extends (infer U)[] ? [U extends string ? U : 2] : 3",
        ),
    ] {
        assert_eq!(
            annotated(generics, annotation).to_string(),
            text,
            "{annotation}"
        );
    }
    let source = "type Drop<T, X> = { [K in keyof T as K extends X ? never : K]: T[K] };\ntype Keys<T> = { [K in keyof T]: K extends string ? K : never };\nfunction f<T>(x: Drop<T, \"a\">, y: Keys<T>): void {}\n";
    let typed_ast = lowered(source);
    assert_eq!(typed_ast.functions[0].params.len(), 2);
}

#[test]
fn a_member_of_a_branded_primitive_is_the_primitives() {
    // `b.length` of `string & { __brand: "id" }`: a string at run time,
    // whose member is `String`'s, decided by the value (INT-030).
    let source = "type Brand = string & { __brand: \"id\" };\nfunction len(b: Brand): number {\n  return b.length;\n}\n";
    let typed_ast = lowered(source);
    let reads: Vec<String> = typed_ast
        .expr_ids()
        .unwrap()
        .filter_map(|id| match &typed_ast.try_expr(id).unwrap().kind {
            TypedExprKind::InterfacePropertyAccess { iface, name, .. } => {
                Some(format!("{}#{}", iface.as_str(), name.name))
            }
            _ => None,
        })
        .collect();
    assert_eq!(reads, ["submilli:prelude#String#length"]);
}
