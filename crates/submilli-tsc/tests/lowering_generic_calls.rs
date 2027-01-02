//! The generic and type-guard members of packages and the script's own
//! type guards, through the API (INT-036, D-291): a call of a generic
//! function, method, construct signature or class of a package with its
//! type arguments and what it boxes, the predicate a call of a type guard
//! or of an assertion carries, a function's and a closure's own
//! predicate, written or inferred by TypeScript, an optional method
//! called where TypeScript is told it is present, `Array#flat` with
//! `FlatArray`, and an interface over an array. The parity crate runs
//! such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/353_*.ts` and on,
//! `tests/callers.rs`); these tests hold the tree's form.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::{described_calls, runtime, typecheck_to_typed_ast};
use submilli_front_end::typed_ast::{FieldNarrowingTest, TypedExpr, TypedExprKind, TypedTypeDecl};
use submilli_front_end::{
    Diagnostic, Dispatch, ExprId, FileId, GenericParameters, MethodSig, Package,
    PackageDeclaration, Param, PredicateKind, Span, Type, TypeKind, TypePredicate, TypeSymbol,
    TypedAst, ValueKind, ValueSymbol,
};
use submilli_tsc::Features;
use submilli_tsc::SyntaxTree;
use submilli_tsc::typechecker::infer::infer_with_features;

const FILE: FileId = FileId(4);

/// A package of Submilli's own names that a test supplies, and a caller's
/// that depends on it.
const EXTRA: &str = "submilli:extra";
const DEP: &str = "@acme/dep";

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The messages of the diagnostics of `source`.
fn messages(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

/// The diagnostics of `source`, each with the source text it is at.
fn located(source: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    at_texts(source, &diagnostics)
}

fn at_texts(source: &str, diagnostics: &[Diagnostic]) -> Vec<(String, String)> {
    diagnostics
        .iter()
        .map(|diagnostic| {
            let (start, end) = (
                usize::try_from(diagnostic.span.start).unwrap(),
                usize::try_from(diagnostic.span.end).unwrap(),
            );
            (source[start..end].to_string(), diagnostic.message.clone())
        })
        .collect()
}

/// The warning at a suppression directive (row `suppression-directives`).
const WARNING: &str =
    "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors";

/// The pin's TS2558 of one type argument to a callee of none.
const TYPE_ARGUMENTS: &str = "Expected 0 type arguments, but got 1.";

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

fn expressions(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| {
            typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap()
        })
        .collect()
}

fn predicate(kind: PredicateKind, parameter_index: u32, asserted_type: Type) -> TypePredicate {
    TypePredicate {
        parameter_index,
        asserted_type,
        kind,
        subject: submilli_front_end::PredicateSubject::Parameter,
    }
}

fn array_of(element: Type) -> Type {
    Type::Array(Box::new(element))
}

/// The typed AST and the diagnostics of the script `source` inferred with
/// the runtime's declarations, `packages` after them (one of a name the
/// runtime has replaces it) and the type-only `transitive` ones.
fn inferred_with(
    source: &str,
    packages: &[PackageDeclaration],
    transitive: &[PackageDeclaration],
) -> (TypedAst, Vec<Diagnostic>) {
    let (tree, diagnostics) = SyntaxTree::parse(source, FILE).unwrap();
    assert_eq!(diagnostics, []);
    let all: Vec<PackageDeclaration> = runtime()
        .into_iter()
        .chain(packages.iter().cloned())
        .collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    let transitive: Vec<&PackageDeclaration> = transitive.iter().collect();
    infer_with_features(Features::ALL, source, "main", &tree, &refs, &transitive).unwrap()
}

// ---------------------------------------------------------------------
// Generic methods and construct signatures of the global scope
// ---------------------------------------------------------------------

#[test]
fn a_generic_method_of_the_global_scope_boxes_what_its_declaration_types_by_a_type_parameter() {
    // Upstream's `infer_generic_method_call`: a method with type
    // parameters of its own is a `MethodCall` where no parameter and no
    // result is typed by a type parameter itself (`map`'s callback and
    // array; `from`'s source, a union, which a method of no type
    // parameter of an interface of none would box), and a
    // `GenericMethodCall` where one is (`reduce`'s initial value and
    // result, `isArray`'s value). The prelude lists none as generic at
    // run time: no call passes its type arguments.
    let typed_ast = lowered(
        "function f(xs: number[], v: unknown): number {\n  const a = xs.map((x) => x * 2);\n  const b = xs.reduce((acc, x) => acc + x, 0);\n  const c = xs.map<string>((x) => \"s\");\n  const d = Array.isArray(v);\n  const e = Array.of(1, 2);\n  const g = xs.flatMap((x) => [x]);\n  const h = Array.from(xs);\n  return b;\n}\n",
    );
    assert_eq!(
        described_calls(&typed_ast),
        [
            "submilli:prelude#Array.map(1): number[]",
            "submilli:prelude#Array.reduce<>(plain, boxed) as number: number",
            "submilli:prelude#Array.map(1): string[]",
            "submilli:prelude#ArrayConstructor.isArray<>(boxed) [Guard of 0: unknown[]]: boolean",
            "submilli:prelude#ArrayConstructor.of(1): number[]",
            "submilli:prelude#Array.flatMap(1): number[]",
            // (By its signature of no mapper, whose mapper is `undefined`.)
            "submilli:prelude#ArrayConstructor.from(2): number[]",
        ]
    );
}

/// Upstream's form of the `new Array(n)` of a `new Array(n).fill(v)`
/// (SUB-2806, INT-154): a `Call` of the hidden `withLength`, of the type of
/// `fill`'s receiver, with no test of its slots for a cast between the two.
#[test]
fn a_length_form_that_fill_fills_is_the_preludes_with_length() {
    let typed_ast = lowered(
        "function f<T, N extends number>(n: number, m: N, v: T): number {\n  const a = new Array(n).fill(0);\n  const b = new Array<T>(m).fill(v);\n  const c = (new Array(n) as string[]).fill(\"x\");\n  const d = new Array(1, 2).fill(0);\n  const e = new (Array<string>)(2).fill(\"a\");\n  return a.length + b.length + c.length + d.length + e.length;\n}\n",
    );
    assert_eq!(
        described_calls(&typed_ast),
        [
            "submilli:prelude#ArrayConstructor#withLength(1): number[]",
            "submilli:prelude#Array.fill<>(boxed, plain, plain): number[]",
            "submilli:prelude#ArrayConstructor#withLength(1): T[]",
            "submilli:prelude#Array.fill<>(boxed, plain, plain): T[]",
            "submilli:prelude#ArrayConstructor#withLength(1): string[]",
            "submilli:prelude#Array.fill<>(boxed, plain, plain): string[]",
            "submilli:prelude#ArrayConstructor.(new)(1): number[]",
            "submilli:prelude#Array.fill<>(boxed, plain, plain): number[]",
            "submilli:prelude#ArrayConstructor#withLength(1): string[]",
            "submilli:prelude#Array.fill<>(boxed, plain, plain): string[]",
        ]
    );
    assert!(
        expressions(&typed_ast)
            .iter()
            .all(|e| !matches!(e.kind, TypedExprKind::Cast { .. }))
    );
}

/// No assertion or cast between the two is a node of the tree: each keeps a
/// type of its own, whose test would read the slots before `fill`.
#[test]
fn what_is_between_a_length_form_and_its_fill_is_no_node() {
    for receiver in [
        "(new Array<string | number>(n)! as string[])",
        "((new Array(n)! satisfies unknown[]) as string[])",
        "((new Array(n) satisfies unknown[])! as string[])!",
        "(<string[]>new Array<unknown>(n)!)",
        "(new Array(n) as unknown as string[])",
        "((new Array<unknown>(n) as [number]) as unknown as string[])",
    ] {
        let typed_ast = lowered(&format!(
            "function f(n: number): string[] {{\n  return {receiver}.fill(\"x\");\n}}\n"
        ));
        assert_eq!(
            described_calls(&typed_ast),
            [
                "submilli:prelude#ArrayConstructor#withLength(1): string[]",
                "submilli:prelude#Array.fill<>(boxed, plain, plain): string[]",
            ],
            "{receiver}"
        );
        assert!(
            expressions(&typed_ast).iter().all(|e| !matches!(
                e.kind,
                TypedExprKind::Cast { .. } | TypedExprKind::NonNullAssert { .. }
            )),
            "{receiver}"
        );
    }
    // Of a type parameter's elements too.
    let typed_ast = lowered(
        "function f<T>(v: T): T[] {\n  return (new Array<unknown>(2) as T[]).fill(v);\n}\n",
    );
    assert_eq!(
        described_calls(&typed_ast)[0],
        "submilli:prelude#ArrayConstructor#withLength(1): T[]"
    );
    // The empty array is no flow of the generic functions it is filled with.
    let typed_ast = lowered(
        "function id<T>(x: T): T { return x; }\nfunction f(): (<T>(x: T) => T)[] {\n  return (new Array<unknown>(2) as (<T>(x: T) => T)[]).fill(id);\n}\n",
    );
    assert!(
        described_calls(&typed_ast)[0]
            .starts_with("submilli:prelude#ArrayConstructor#withLength(1): "),
    );
}

/// The one argument that is no number is the array's element, whatever
/// `fill` does with it.
#[test]
fn an_element_form_that_fill_fills_keeps_its_construct_signature() {
    let typed_ast = lowered(
        "function f(x: never): number {\n  return new Array(\"s\").fill(\"t\").length + new Array<number>(x).fill(0).length;\n}\n",
    );
    let made: Vec<String> = described_calls(&typed_ast)
        .into_iter()
        .filter(|call| call.contains("ArrayConstructor"))
        .collect();
    assert_eq!(
        made,
        [
            "submilli:prelude#ArrayConstructor.(new)(1): string[]",
            "submilli:prelude#ArrayConstructor.(new)(1): number[]",
        ]
    );
}

/// `Array(n).fill(v)` and `Array(…)` of elements lower as their `new` does,
/// by the call signatures the prelude declares (I-908, SUB-2823), the first
/// of the type of `v` (row `filled-array-call`, O-885).
#[test]
fn a_call_of_array_is_the_preludes_as_its_new_is() {
    let typed_ast = lowered(
        "const n: number = 3;\nconst a = Array(n).fill(\"x\");\nconst b = Array<string>(n).fill(\"x\");\nconst c = Array(1, 2);\nconst d = Array<string>();\n",
    );
    let made: Vec<String> = described_calls(&typed_ast)
        .into_iter()
        .filter(|call| call.contains("ArrayConstructor"))
        .collect();
    assert_eq!(
        made,
        [
            "submilli:prelude#ArrayConstructor#withLength(1): string[]",
            "submilli:prelude#ArrayConstructor#withLength(1): string[]",
            "submilli:prelude#ArrayConstructor.(call)(1): number[]",
            "submilli:prelude#ArrayConstructor.(call)(1): string[]",
        ]
    );
}

#[test]
fn a_new_of_a_generic_built_in_class_is_its_constructors_call() {
    // `new Map<K, V>()`: `Map` and `Set` are classes since SUB-489
    // (INT-123), so a `new` of one is the class's constructor's call, at
    // the type arguments the check resolved, as upstream's front end
    // writes it (it was the construct signature's call on the constructor
    // value, `MapConstructor`, before).
    let typed_ast = lowered(
        "function f(): number {\n  const m = new Map<string, number>();\n  const s = new Set([1, 2]);\n  const e = new Map([[\"a\", 1n]]);\n  return m.size + s.size + e.size;\n}\n",
    );
    assert_eq!(
        described_calls(&typed_ast),
        [
            "submilli:prelude#Map#constructor<string, number>(plain): Map<string, number>",
            "submilli:prelude#Set#constructor<number>(plain): Set<number>",
            "submilli:prelude#Map#constructor<string, bigint>(plain): Map<string, bigint>",
        ]
    );
}

#[test]
fn a_new_through_a_generic_construct_signature_of_a_callers_value_is_its_call() {
    // The prelude has no generic construct signature since SUB-489 (`Map`
    // and `Set` are classes); a caller's value of an interface with one
    // (`new <T>(x: T): Box<T>`) is constructed by the signature's call on
    // the value, with the type arguments the check resolved in the call's
    // type, written or inferred (`MemberKey::Construct`); as a caller's
    // generic method (`a_method_takes_its_own_type_arguments_where_upstream_passes_them`),
    // it takes them by position, its argument of the type parameter boxed.
    let mut dep = PackageDeclaration::with_package(DEP);
    let (name, mut boxes) = interface(DEP, "Boxes", Vec::new());
    if let TypeKind::Interface { construct, .. } = &mut boxes.kind {
        *construct = Some(method(
            one_type_parameter(),
            vec![Param::new("x", var())],
            Type::InterfaceRef {
                mangled: submilli_front_end::mangle::package_symbol(DEP, "Box"),
                package: Package(DEP.to_string()),
                name: "Box".to_string(),
                args: vec![var()],
            },
        ));
    }
    let (box_name, mut box_type) = interface(DEP, "Box", Vec::new());
    if let TypeKind::Interface {
        generics,
        properties,
        ..
    } = &mut box_type.kind
    {
        *generics = one_type_parameter();
        properties.insert(
            "v".to_string(),
            submilli_front_end::PropertySig {
                ty: var(),
                readonly: false,
                optional: false,
                intrinsic: false,
                doc: None,
            },
        );
    }
    dep.types.extend([(name, boxes), (box_name, box_type)]);
    dep.values
        .extend([constant(DEP, "boxes", interface_ref(DEP, "Boxes"))]);
    let source = "import { boxes } from \"@acme/dep\";\nconst a = new boxes<number>(1);\nconst b = new boxes(\"s\");\nconst n: number = a.v + b.v.length;\n";
    let (typed_ast, diagnostics) = inferred_with(source, &[dep], &[]);
    assert_eq!(diagnostics, []);
    let news: Vec<String> = described_calls(&typed_ast)
        .into_iter()
        .filter(|call| call.contains("(new)"))
        .collect();
    assert_eq!(
        news,
        [
            "@acme/dep#Boxes.(new)<number>(boxed): Box<number>",
            "@acme/dep#Boxes.(new)<string>(boxed): Box<string>",
        ]
    );
}

fn method(generics: GenericParameters, params: Vec<Param>, ret: Type) -> MethodSig {
    MethodSig {
        overloads: Vec::new(),
        optional: false,
        generics,
        params,
        ret,
        predicate: None,
        inherited_from: None,
        reads_this: false,
        doc: None,
        private_name: false,
        abstract_member: false,
    }
}

fn interface(package: &str, name: &str, methods: Vec<(&str, MethodSig)>) -> (String, TypeSymbol) {
    (
        name.to_string(),
        TypeSymbol {
            name: name.to_string(),
            mangled_name: submilli_front_end::mangle::package_symbol(package, name),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::Interface {
                call: None,
                construct: None,
                extends: Vec::new(),
                more_indexes: Vec::new(),
                generics: GenericParameters::default(),
                methods: methods
                    .into_iter()
                    .map(|(name, sig)| (name.to_string(), sig))
                    .collect(),
                properties: std::collections::BTreeMap::new(),
                index: None,
                dispatch: Dispatch::VTable,
                doc: None,
            },
            type_only: false,
        },
    )
}

fn interface_ref(package: &str, name: &str) -> Type {
    Type::InterfaceRef {
        mangled: submilli_front_end::mangle::package_symbol(package, name),
        package: Package(package.to_string()),
        name: name.to_string(),
        args: Vec::new(),
    }
}

fn constant(package: &str, name: &str, ty: Type) -> (String, ValueSymbol) {
    (
        name.to_string(),
        ValueSymbol {
            name: name.to_string(),
            mangled_name: submilli_front_end::mangle::package_symbol(package, name),
            declaration_span: Span::at(FileId(0)),
            kind: ValueKind::Const { ty, doc: None },
            type_only: false,
        },
    )
}

fn one_type_parameter() -> GenericParameters {
    GenericParameters::unconstrained(vec!["T".to_string()])
}

fn var() -> Type {
    Type::TypeVar("T".to_string())
}

#[test]
fn a_method_takes_its_own_type_arguments_where_upstream_passes_them() {
    // Upstream's `infer_generic_method_call`: a generic method of an
    // interface of Submilli itself takes its type arguments only where
    // its package lists it as generic at run time (`Response#json<T>`),
    // read from them; one of a caller's interface always, by position.
    let typed_ast = lowered(
        "import * as http from \"submilli:http\";\nfunction f(r: http.Response, xs: number[]): number {\n  return r.json<number>() + xs.reduce((a, x) => a + x, 0);\n}\n",
    );
    assert_eq!(
        described_calls(&typed_ast),
        [
            "submilli:http#Response.json<number>() as number: number",
            "submilli:prelude#Array.reduce<>(plain, boxed) as number: number",
        ]
    );
    assert!(typed_ast.runtime_type_tests.contains_key(&Type::Number));
    // A package of Submilli itself that reaches the compile as a
    // transitive one (its interface's value comes from a dependency):
    // what it lists is read too, and nothing it does not list.
    let generic = || method(one_type_parameter(), Vec::new(), var());
    let mut extra = PackageDeclaration::with_package(EXTRA);
    extra.types.extend([interface(
        EXTRA,
        "Extra",
        vec![("listed", generic()), ("unlisted", generic())],
    )]);
    extra
        .runtime_generics
        .insert(submilli_front_end::mangle::extend(
            &submilli_front_end::mangle::package_symbol(EXTRA, "Extra"),
            "listed",
        ));
    let mut dep = PackageDeclaration::with_package(DEP);
    dep.values
        .extend([constant(DEP, "extra", interface_ref(EXTRA, "Extra"))]);
    dep.types
        .extend([interface(DEP, "Own", vec![("any", generic())])]);
    dep.values
        .extend([constant(DEP, "own", interface_ref(DEP, "Own"))]);
    let source = "import { extra, own } from \"@acme/dep\";\nconst a = extra.listed<number>();\nconst b = extra.unlisted<number>();\nconst c = own.any<string>();\n";
    let (typed_ast, diagnostics) = inferred_with(source, &[dep], &[extra]);
    assert_eq!(diagnostics, []);
    assert_eq!(
        described_calls(&typed_ast),
        [
            "submilli:extra#Extra.listed<number>() as number: number",
            "submilli:extra#Extra.unlisted<>() as number: number",
            "@acme/dep#Own.any<string>() as string: string",
        ]
    );
}

#[test]
fn a_type_of_a_callers_package_holds_the_generic_functions_of_its_members() {
    // (INT-594, D-2144: of a type of Submilli's own, its type arguments do.)
    let source = |package: &str| {
        format!(
            "import {{ own }} from \"{package}\";\ninterface A {{ r: typeof own; i: string[] }}\ninterface B {{ r: typeof own; i: number[] }}\nfunction g(l: A | null, r: B): unknown {{ const p = l ?? r; return p; }}\n"
        )
    };
    for (package, refused) in [
        (EXTRA, vec![]),
        (
            DEP,
            vec![not_lowered("a value of the type `B` used as `A | null`")],
        ),
    ] {
        let mut declared = PackageDeclaration::with_package(package);
        let any = method(one_type_parameter(), Vec::new(), var());
        declared
            .types
            .extend([interface(package, "Own", vec![("any", any)])]);
        declared
            .values
            .extend([constant(package, "own", interface_ref(package, "Own"))]);
        let (_, diagnostics) = inferred_with(&source(package), &[declared], &[]);
        let found: Vec<String> = diagnostics.into_iter().map(|one| one.message).collect();
        assert_eq!(found, refused, "{package}");
    }
}

fn function(
    package: &str,
    name: &str,
    generics: GenericParameters,
    params: Vec<Param>,
    ret: Type,
    type_predicate: Option<TypePredicate>,
) -> (String, ValueSymbol) {
    (
        name.to_string(),
        ValueSymbol {
            name: name.to_string(),
            mangled_name: submilli_front_end::mangle::package_symbol(package, name),
            declaration_span: Span::at(FileId(0)),
            kind: ValueKind::Function {
                overloads: Vec::new(),
                generics,
                params,
                ret,
                type_predicate,
                doc: None,
            },
            type_only: false,
        },
    )
}

fn number_literal(value: f64) -> Type {
    Type::NumberLiteral(submilli_front_end::types::LiteralF64(value))
}

/// `@acme/dep` with generic functions of each form: `pair<T>(n: number,
/// x: T): T`, `count<T>(n: number): number`, `anything<T>(x: T):
/// unknown`, `maybe<T>(x: T): T | undefined`, `small<T>(x: T): 1 | 2`,
/// `second<T, U>(a: T, b: U): U`, `present<T>(x: T): T & {}`, the guard
/// `only<T>(n: number, x: unknown): x is T[]` and the assertions `must<T>(x:
/// unknown): asserts x is T` and `sure(x: unknown): asserts x`.
fn generic_functions() -> PackageDeclaration {
    let two = || GenericParameters::unconstrained(vec!["T".to_string(), "U".to_string()]);
    let number = || Param::new("n", Type::Number);
    let value = || Param::new("x", var());
    let unknown = || Param::new("x", Type::Unknown);
    let mut dep = PackageDeclaration::with_package(DEP);
    dep.values.extend([
        function(
            DEP,
            "pair",
            one_type_parameter(),
            vec![number(), value()],
            var(),
            None,
        ),
        function(
            DEP,
            "count",
            one_type_parameter(),
            vec![number()],
            Type::Number,
            None,
        ),
        function(
            DEP,
            "anything",
            one_type_parameter(),
            vec![value()],
            Type::Unknown,
            None,
        ),
        function(
            DEP,
            "maybe",
            one_type_parameter(),
            vec![value()],
            Type::union(vec![var(), Type::Undefined]),
            None,
        ),
        function(
            DEP,
            "small",
            one_type_parameter(),
            vec![value()],
            Type::union(vec![number_literal(1.0), number_literal(2.0)]),
            None,
        ),
        function(
            DEP,
            "second",
            two(),
            vec![
                Param::new("a", var()),
                Param::new("b", Type::TypeVar("U".to_string())),
            ],
            Type::TypeVar("U".to_string()),
            None,
        ),
        function(
            DEP,
            "only",
            one_type_parameter(),
            vec![number(), unknown()],
            Type::Boolean,
            Some(predicate(PredicateKind::Guard, 1, array_of(var()))),
        ),
        function(
            DEP,
            "must",
            one_type_parameter(),
            vec![unknown()],
            Type::Void,
            Some(predicate(PredicateKind::Asserts, 0, var())),
        ),
        // A result that refines the type parameter: kept as what it
        // refines to, which no slot erases (upstream's
        // `return_erases_to_object_slot` reads a refinement so).
        function(
            DEP,
            "present",
            one_type_parameter(),
            vec![value()],
            Type::Refined {
                original: Box::new(var()),
                ty: Box::new(Type::Object {
                    fields: std::collections::BTreeMap::new(),
                    index: None,
                    more_indexes: Vec::new(),
                }),
            },
            None,
        ),
        function(
            DEP,
            "sure",
            GenericParameters::default(),
            vec![unknown()],
            Type::Void,
            Some(predicate(PredicateKind::AssertsTruthy, 0, Type::Unknown)),
        ),
    ]);
    dep
}

#[test]
fn a_generic_function_of_a_package_is_a_generic_call_of_what_its_declaration_says() {
    // Upstream's `infer_generic_call`: every type argument, in the type
    // parameters' order, each with its runtime test (`bigint` is no
    // expression's type here); `is_generic` where the declaration types
    // the parameter by a type parameter itself; `return_cast` where the
    // declared result is one, `unknown` or a union that is no
    // primitive's own slot; a guard's and an assertion's predicate at the
    // call's type arguments.
    let dep = generic_functions();
    let source = "import * as dep from \"@acme/dep\";\nconst s: string = \"s\";\nconst a = dep.pair(1, s);\nconst b = dep.count<bigint>(1);\nconst c = dep.anything(s);\nconst d = dep.maybe(s);\nconst e = dep.small(s);\nconst f = dep.second<number, string>(1, s);\nconst h = dep.present(s);\nfunction g(u: unknown, v: unknown, w: string | undefined): number {\n  if (dep.only<string>(1, u)) {\n    return u.length;\n  }\n  dep.must<string>(v);\n  dep.sure(w);\n  return v.length + w.length;\n}\n";
    let (typed_ast, diagnostics) = inferred_with(source, &[dep], &[]);
    assert_eq!(diagnostics, []);
    assert_eq!(
        described_calls(&typed_ast),
        [
            "@acme/dep#pair<string>(plain, boxed) as string: string",
            "@acme/dep#count<bigint>(plain): number",
            "@acme/dep#anything<string>(boxed) as unknown: unknown",
            "@acme/dep#maybe<string>(boxed) as string | undefined: string | undefined",
            "@acme/dep#small<string>(boxed): 1 | 2",
            "@acme/dep#second<number, string>(boxed, boxed) as string: string",
            "@acme/dep#present<string>(boxed): string",
            "@acme/dep#only<string>(plain, plain) [Guard of 1: string[]]: boolean",
            "@acme/dep#must<string>(plain) [Asserts of 0: string]: void",
            "@acme/dep#sure(1) [AssertsTruthy of 0: unknown]: void",
        ]
    );
    assert!(typed_ast.runtime_type_tests.contains_key(&Type::BigInt));
    // The reads after the guard and the assertions are narrowed.
    let narrowed: Vec<&Type> = expressions(&typed_ast)
        .into_iter()
        .filter(|expr| matches!(expr.kind, TypedExprKind::Narrowed { .. }))
        .map(|expr| &expr.ty)
        .collect();
    assert_eq!(
        narrowed,
        [&array_of(Type::String), &Type::String, &Type::String]
    );
}

#[test]
fn a_generic_package_functions_rest_packs_at_the_instance() {
    // (I-411, INT-074.) A generic function's rest parameter of a package
    // packs its arguments at the instance, as any argument of an external
    // call is (a static method of the script's class, a function of the
    // tree, packs its declared slots): none, some, after a spread, and
    // arguments of no one member of a union viewed as it (the engine
    // loads each, `callers`' `a_callers_defaults_are_spliced_and_load`).
    let rest = |ty: Type| Param {
        rest: true,
        ..Param::new("xs", ty)
    };
    let tuple = |elements: Vec<Type>| {
        Type::Tuple(submilli_front_end::types::TupleType {
            variadic: None,
            elements,
            optional: 0,
        })
    };
    let mut dep = PackageDeclaration::with_package(DEP);
    dep.values.extend([
        function(
            DEP,
            "gather",
            one_type_parameter(),
            vec![rest(array_of(var()))],
            Type::Number,
            None,
        ),
        function(
            DEP,
            "tagged",
            one_type_parameter(),
            vec![rest(Type::union(vec![
                tuple(vec![Type::StringLiteral("a".to_string()), var()]),
                tuple(vec![Type::StringLiteral("b".to_string()), var()]),
            ]))],
            Type::Number,
            None,
        ),
    ]);
    let source = "import * as dep from \"@acme/dep\";\nfunction main(ys: number[], k: \"a\" | \"b\"): number {\n  return dep.gather(1, 2) + dep.gather() + dep.gather(...ys, 3) + dep.tagged(k, 4);\n}\n";
    let (typed_ast, diagnostics) = inferred_with(source, &[dep], &[]);
    assert_eq!(diagnostics, []);
    // No array names the package's own type parameter.
    let arrays: Vec<&Type> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::ArrayLiteral { element_ty, .. } => Some(element_ty),
            _ => None,
        })
        .collect();
    assert!(arrays.len() >= 3, "{arrays:?}");
    assert!(
        arrays.iter().all(|element| **element != var()),
        "{arrays:?}"
    );
}

#[test]
fn a_package_functions_variadic_tuple_rest_is_rendered_and_checked_as_declared() {
    // (INT-091, CD-032.) A caller's declaration of a rest parameter of a
    // variadic tuple's type (`...xs: [string, ...T, boolean]`, the
    // variadic element at its position, and `[...T]` of it alone) is
    // written as TypeScript's, so a call checks against it: one that
    // fits each part, one whose suffix is wrong, and one of too few
    // (the pin counts the elements before the variadic one).
    let rest = |ty: Type| Param {
        rest: true,
        ..Param::new("xs", ty)
    };
    let variadic = |elements: Vec<Type>, at: usize| {
        Type::Tuple(submilli_front_end::types::TupleType {
            variadic: Some(submilli_front_end::types::Variadic {
                at,
                ty: Box::new(var()),
            }),
            elements,
            optional: 0,
        })
    };
    let bounded = || GenericParameters {
        names: vec!["T".to_string()],
        constraints: Box::new([("T".to_string(), array_of(Type::Unknown))].into()),
        defaults: Box::default(),
    };
    let mut dep = PackageDeclaration::with_package(DEP);
    dep.values.extend([
        function(
            DEP,
            "framed",
            bounded(),
            vec![rest(variadic(vec![Type::String, Type::Boolean], 1))],
            Type::Number,
            None,
        ),
        function(
            DEP,
            "spread",
            bounded(),
            vec![rest(variadic(Vec::new(), 0))],
            // (PRF-020, D-933 (10): of no result of `T`, which an inferred
            // tuple failing `unknown[]` strictly would alias the packed
            // arguments to.)
            Type::Number,
            None,
        ),
        // `[...T, number]`: a suffix after the variadic element at 0.
        function(
            DEP,
            "last",
            bounded(),
            vec![rest(variadic(vec![Type::Number], 0))],
            Type::Number,
            None,
        ),
        // `[string, ...T]`: the variadic element after the elements.
        function(
            DEP,
            "head",
            bounded(),
            vec![rest(variadic(vec![Type::String], 1))],
            Type::Number,
            None,
        ),
        // `[string?, ...T]`: an optional element before the variadic one.
        function(
            DEP,
            "opt",
            bounded(),
            vec![rest(Type::Tuple(submilli_front_end::types::TupleType {
                variadic: Some(submilli_front_end::types::Variadic {
                    at: 1,
                    ty: Box::new(var()),
                }),
                elements: vec![Type::union(vec![Type::String, Type::Undefined])],
                optional: 1,
            }))],
            Type::Number,
            None,
        ),
    ]);
    let source = "import * as dep from \"@acme/dep\";\nfunction main(): number {\n  const t: number = dep.spread(1, \"a\");\n  return dep.framed(\"a\", true) + dep.framed(\"b\", 1, 2, false) + t + dep.last(1) + dep.last(\"a\", true, 1) + dep.head(\"a\") + dep.head(\"a\", 1, 2) + dep.opt() + dep.opt(\"a\") + dep.opt(undefined, 1);\n}\n";
    let (_, diagnostics) = inferred_with(source, &[dep.clone()], &[]);
    assert_eq!(diagnostics, []);
    let wrong = "import * as dep from \"@acme/dep\";\nexport const a = dep.framed(\"a\", 1);\nexport const b = dep.framed();\nexport const c = dep.last(\"a\");\nexport const d = dep.head();\nexport const e = dep.opt(1);\n";
    let (_, diagnostics) = inferred_with(wrong, &[dep], &[]);
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(messages.len(), 5, "{messages:?}");
    assert!(
        messages[0].contains("is not assignable to parameter of type 'boolean'"),
        "{messages:?}"
    );
    assert!(
        messages[1].contains("Expected at least 1 arguments"),
        "{messages:?}"
    );
    // The suffix is required, the prefix's first element too; the optional
    // one is of its declared type.
    assert!(
        messages[2].contains("is not assignable to parameter of type 'number'"),
        "{messages:?}"
    );
    assert!(
        messages[3].contains("Expected at least 1 arguments"),
        "{messages:?}"
    );
    assert!(
        messages[4].contains("is not assignable to parameter of type 'string'"),
        "{messages:?}"
    );
}

#[test]
fn a_package_functions_overloads_are_declared_and_called_at_the_resolved_one() {
    // (INT-091; upstream's `ValueKind::Function::overloads`, the re-pin's
    // `human.ask(questions[])`.) Each overload of a package function is
    // declared, as TypeScript's are, and a call is bound and typed by the
    // one the checker resolved (upstream's `infer_overloaded_function_
    // call`'s winner): its own, a later one, a generic one at its
    // instance; a call no overload takes is the pin's error.
    let overload = |generics: GenericParameters, params: Vec<Param>, ret: Type| {
        submilli_front_end::MethodOverload {
            generics,
            params,
            ret,
            predicate: None,
        }
    };
    let (name, mut pick) = function(
        DEP,
        "pick",
        GenericParameters::default(),
        vec![Param::new("x", Type::String)],
        Type::Number,
        None,
    );
    if let ValueKind::Function { overloads, .. } = &mut pick.kind {
        overloads.push(overload(
            GenericParameters::default(),
            vec![
                Param::new("xs", array_of(Type::String)),
                Param::new("n", Type::Number),
            ],
            Type::Boolean,
        ));
        overloads.push(overload(
            one_type_parameter(),
            vec![
                Param::new("x", var()),
                Param::new("y", var()),
                Param::new("z", var()),
            ],
            array_of(var()),
        ));
    }
    let mut dep = PackageDeclaration::with_package(DEP);
    dep.values.insert(name, pick);
    let source = "import * as dep from \"@acme/dep\";\nexport function main(): number {\n  const b: boolean = dep.pick([\"a\"], 2);\n  const xs: boolean[] = dep.pick(true, false, true);\n  return dep.pick(\"a\") + (b ? 1 : 0) + xs.length;\n}\n";
    let (typed_ast, diagnostics) = inferred_with(source, &[dep.clone()], &[]);
    assert_eq!(diagnostics, []);
    let calls: Vec<String> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::Call { mangled, args, .. } if mangled.as_str().ends_with("#pick") => {
                Some(format!("Call/{}: {}", args.len(), expr.ty))
            }
            TypedExprKind::GenericCall { mangled, args, .. }
                if mangled.as_str().ends_with("#pick") =>
            {
                Some(format!("GenericCall/{}: {}", args.len(), expr.ty))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        calls,
        [
            "Call/2: boolean",
            "GenericCall/3: boolean[]",
            "Call/1: number"
        ],
        "{calls:?}"
    );
    let wrong = "import * as dep from \"@acme/dep\";\nexport const n = dep.pick(1);\n";
    let (_, diagnostics) = inferred_with(wrong, &[dep], &[]);
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    // (The one overload of one parameter is the pin's candidate for the
    // error.)
    assert_eq!(
        messages,
        ["Argument of type 'number' is not assignable to parameter of type 'string'."]
    );
    // (Its value: `lowering_overload_sets.rs`.)
}

#[test]
fn a_generic_package_functions_refined_result_is_what_it_refines_to_and_not_cast() {
    // A package function's result declared as a refinement is kept as
    // what it refines to (`value_type`), in that type's own slot: the
    // call's type is the declaration's, and a cast from the erased slot
    // would read a slot the value is not in (the module did not load:
    // review round 2). The script's own generic function returns the
    // value it holds, the original's: its cast stays.
    let refined = |original: Type| Type::Refined {
        original: Box::new(original),
        ty: Box::new(Type::Number),
    };
    let mut dep = PackageDeclaration::with_package(DEP);
    dep.values.extend([
        function(
            DEP,
            "countRefined",
            one_type_parameter(),
            vec![Param::new("n", Type::Number)],
            refined(Type::Unknown),
            None,
        ),
        function(
            DEP,
            "eitherRefined",
            one_type_parameter(),
            vec![Param::new("n", Type::Number)],
            refined(Type::union(vec![Type::Number, Type::String])),
            None,
        ),
        function(
            DEP,
            "plainRefined",
            GenericParameters::default(),
            vec![Param::new("n", Type::Number)],
            refined(Type::Unknown),
            None,
        ),
    ]);
    let source = "import * as dep from \"@acme/dep\";\nconst a = dep.countRefined<string>(1);\nconst b = dep.eitherRefined<string>(1);\nconst c = dep.plainRefined(1);\n";
    let (typed_ast, diagnostics) = inferred_with(source, &[dep], &[]);
    assert_eq!(diagnostics, []);
    assert_eq!(
        described_calls(&typed_ast),
        [
            "@acme/dep#countRefined<string>(plain): number",
            "@acme/dep#eitherRefined<string>(plain): number",
            "@acme/dep#plainRefined(1): number",
        ]
    );
}

#[test]
fn a_predicate_of_a_package_that_names_no_parameter_is_no_predicate() {
    // A declaration whose predicate's index names no parameter is
    // rendered as a plain function (the renderer has no name to write),
    // so TypeScript reads one and so does the call: no predicate, and no
    // refusal, for a function, a generic one, a method and a call
    // signature.
    let nowhere = |parameter_index: u32| {
        Some(predicate(
            PredicateKind::Guard,
            parameter_index,
            Type::String,
        ))
    };
    let unknown = || vec![Param::new("x", Type::Unknown)];
    let mut bad = method(GenericParameters::default(), unknown(), Type::Boolean);
    bad.predicate = nowhere(7);
    let (name, mut checks) = interface(DEP, "Checks", vec![("badIndex", bad.clone())]);
    if let TypeKind::Interface { call, .. } = &mut checks.kind {
        *call = Some(bad);
    }
    let mut dep = PackageDeclaration::with_package(DEP);
    dep.types.extend([(name, checks)]);
    dep.values.extend([
        function(
            DEP,
            "badIndex",
            GenericParameters::default(),
            unknown(),
            Type::Boolean,
            nowhere(7),
        ),
        function(
            DEP,
            "badIndexG",
            one_type_parameter(),
            unknown(),
            Type::Boolean,
            nowhere(u32::MAX),
        ),
        constant(DEP, "checks", interface_ref(DEP, "Checks")),
    ]);
    let source = "import { badIndex, badIndexG, checks } from \"@acme/dep\";\nfunction f(u: unknown): number {\n  const a = badIndex(u);\n  const b = badIndexG<string>(u);\n  const c = checks.badIndex(u);\n  const d = checks(u);\n  return 0;\n}\n";
    let (typed_ast, diagnostics) = inferred_with(source, &[dep], &[]);
    assert_eq!(diagnostics, []);
    assert_eq!(
        described_calls(&typed_ast),
        [
            "@acme/dep#badIndex(1): boolean",
            "@acme/dep#badIndexG<string>(plain): boolean",
            // (A method's `unknown` parameter is boxed.)
            "@acme/dep#Checks.badIndex<>(boxed): boolean",
            "@acme/dep#Checks.(call)<>(boxed): boolean",
        ]
    );
}

#[test]
fn a_result_in_a_primitives_own_slot_is_not_cast() {
    // Upstream's `return_erases_to_object_slot`: a generic call's result
    // is cast from the erased slot where its declared type is a type
    // parameter, `unknown` or a union that is no primitive's own slot. A
    // union of numbers is a number's (`Type::is_boxed_union`): its cast
    // read a slot the value is not in, and the module did not load
    // (SUB-2264, whose front-end half the lowering follows since INT-036).
    let typed_ast = lowered(
        "interface Box<T> {\n  level(): 1 | 2;\n  name(): \"a\" | \"b\";\n  get(): T;\n}\nfunction pick<T>(x: T): 1 | 2 {\n  return 2;\n}\nfunction word<T>(x: T): \"a\" | \"b\" {\n  return \"b\";\n}\nfunction either<T>(x: T): number | string {\n  return 3;\n}\nfunction same<T>(x: T): T {\n  return x;\n}\nfunction main(b: Box<string>): number {\n  const p = pick(0);\n  const w = word(0);\n  const e = either(0);\n  const s = same(true);\n  const l = b.level();\n  const n = b.name();\n  const g = b.get();\n  return 0;\n}\n",
    );
    // (A type argument inferred from a literal is widened where the type
    // parameter is not the result, `getWidenedLiteralType`.)
    assert_eq!(
        described_calls(&typed_ast),
        [
            "main#pick<number>(boxed): 1 | 2",
            "main#word<number>(boxed) as \"a\" | \"b\": \"a\" | \"b\"",
            "main#either<number>(boxed) as number | string: number | string",
            "main#same<true>(boxed) as true: true",
            "main#Box.level(0): 1 | 2",
            "main#Box.name<>() as \"a\" | \"b\": \"a\" | \"b\"",
            "main#Box.get<>() as string: string",
        ]
    );
}

#[test]
fn a_generic_method_or_call_signature_of_the_scripts_interface_takes_its_type_arguments() {
    // A program's own generic method takes its type arguments by
    // position (upstream's `program_generic_method`): a method and a
    // call signature of a script's interface, inferred or written, with
    // what the declaration types by the type parameter boxed and cast. A
    // call signature that is a type guard carries its predicate.
    let typed_ast = lowered(
        "interface G {\n  pick<T>(n: number, x: T): T;\n}\ninterface Id {\n  <T>(x: T): T;\n}\ninterface IsText {\n  (x: unknown): x is string;\n}\nfunction f(g: G, id: Id, is: IsText, v: unknown): number {\n  const a = g.pick(1, \"s\");\n  const b = g.pick<bigint>(1, 2n);\n  const c = id<number>(3);\n  return is(v) ? v.length : 0;\n}\n",
    );
    assert_eq!(
        described_calls(&typed_ast),
        [
            // (Inferred from a literal for the type parameter that is the
            // result: the literal's own type.)
            "main#G.pick<\"s\">(plain, boxed) as \"s\": \"s\"",
            "main#G.pick<bigint>(plain, boxed) as bigint: bigint",
            "main#Id.(call)<number>(boxed) as number: number",
            "main#IsText.(call)<>(boxed) [Guard of 0: string]: boolean",
        ]
    );
}

// ---------------------------------------------------------------------
// Type guards and assertions
// ---------------------------------------------------------------------

#[test]
fn a_function_of_the_script_has_its_predicate_and_its_calls_carry_it() {
    let _trusted = common::trusting_guards();
    // A guard returns a `boolean`, an assertion nothing (CD-012); the
    // predicate is written or inferred by TypeScript (`isOne`), and a
    // call's is the function's at the call's type arguments (`defined`).
    let typed_ast = lowered(
        "function isNum(x: number | string): x is number {\n  return typeof x === \"number\";\n}\nfunction isOne(a: string, x: number) {\n  return x === 1;\n}\nfunction defined<T>(x: T | undefined): x is T {\n  return x !== undefined;\n}\nfunction must(x: unknown): asserts x is string {\n  assert(typeof x === \"string\", \"no\");\n}\nfunction sure(x: unknown): asserts x {\n  assert(!!x, \"no\");\n}\nfunction plain(x: number): boolean {\n  return x > 1;\n}\nfunction main(v: number | string, o: string | undefined, u: unknown): number {\n  const a = isNum(v);\n  const b = isOne(\"s\", 2);\n  const c = defined(o);\n  must(u);\n  sure(o);\n  const d = plain(1);\n  return 0;\n}\n",
    );
    let predicates: Vec<(&str, Option<&TypePredicate>, &Type)> = typed_ast
        .functions
        .iter()
        .map(|function| {
            (
                function.name.name.as_str(),
                function.type_predicate.as_ref(),
                &function.return_type,
            )
        })
        .collect();
    let one = Type::NumberLiteral(submilli_front_end::types::LiteralF64(1.0));
    assert_eq!(
        predicates,
        [
            (
                "isNum",
                Some(&predicate(PredicateKind::Guard, 0, Type::Number)),
                &Type::Boolean
            ),
            (
                "isOne",
                Some(&predicate(PredicateKind::Guard, 1, one)),
                &Type::Boolean
            ),
            (
                "defined",
                Some(&predicate(PredicateKind::Guard, 0, var())),
                &Type::Boolean
            ),
            (
                "must",
                Some(&predicate(PredicateKind::Asserts, 0, Type::String)),
                &Type::Void
            ),
            (
                "sure",
                Some(&predicate(PredicateKind::AssertsTruthy, 0, Type::Unknown)),
                &Type::Void
            ),
            ("plain", None, &Type::Boolean),
            ("main", None, &Type::Number),
        ]
    );
    let calls: Vec<String> = described_calls(&typed_ast)
        .into_iter()
        .filter(|call| call.starts_with("main#"))
        .collect();
    assert_eq!(
        calls,
        [
            "main#isNum(1) [Guard of 0: number]: boolean",
            "main#isOne(2) [Guard of 1: 1]: boolean",
            "main#defined<string>(plain) [Guard of 0: string]: boolean",
            "main#must(1) [Asserts of 0: string]: void",
            "main#sure(1) [AssertsTruthy of 0: unknown]: void",
            "main#plain(1): boolean",
        ]
    );
}

fn function_type(params: Vec<Type>, ret: Type, predicate: Option<TypePredicate>) -> Type {
    Type::Function {
        generics: GenericParameters::default(),
        params,
        optional: 0,
        ret: Box::new(ret),
        predicate: predicate.map(Box::new),
        has_rest: false,
    }
}

/// The types of the closures of `typed_ast`, in the order they were made.
fn closure_types(typed_ast: &TypedAst) -> Vec<&Type> {
    expressions(typed_ast)
        .into_iter()
        .filter(|expr| matches!(expr.kind, TypedExprKind::Closure { .. }))
        .map(|expr| &expr.ty)
        .collect()
}

#[test]
fn a_closure_of_a_type_guard_or_an_assertion_has_its_predicate_in_its_type() {
    let _trusted = common::trusting_guards();
    // An arrow function, a function expression and a nested function:
    // the closure's own type is its signature's with the predicate,
    // written or inferred (`(x) => x === 2`, which TypeScript reads as
    // `x is 2`); its result is a `boolean`, an assertion's nothing.
    let typed_ast = lowered(
        "function main(): number {\n  const isText = (x: number | string): x is string => typeof x === \"string\";\n  const isTwo = (x: number) => x === 2;\n  const must = function (a: number, x: unknown): asserts x is string {\n    assert(typeof x === \"string\", \"no\");\n  };\n  function sure(x: unknown): asserts x {\n    assert(!!x, \"no\");\n  }\n  const held: (x: number | string) => x is string = isText;\n  return isText(1) || isTwo(2) || held(\"a\") ? 1 : 0;\n}\n",
    );
    let two = Type::NumberLiteral(submilli_front_end::types::LiteralF64(2.0));
    let either = Type::union(vec![Type::Number, Type::String]);
    let is_text = function_type(
        vec![either],
        Type::Boolean,
        Some(predicate(PredicateKind::Guard, 0, Type::String)),
    );
    let sure = function_type(
        vec![Type::Unknown],
        Type::Void,
        Some(predicate(PredicateKind::AssertsTruthy, 0, Type::Unknown)),
    );
    assert_eq!(
        closure_types(&typed_ast),
        [
            // The nested function's closure is made first (its
            // placeholder, then itself), before the block's statements.
            &sure,
            &sure,
            &is_text,
            &function_type(
                vec![Type::Number],
                Type::Boolean,
                Some(predicate(PredicateKind::Guard, 0, two))
            ),
            &function_type(
                vec![Type::Number, Type::Unknown],
                Type::Void,
                Some(predicate(PredicateKind::Asserts, 1, Type::String))
            ),
        ]
    );
    // A value of a guard's type is called as any function value: the
    // contract's closure call carries no predicate.
    let held: Vec<&Type> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::CallClosure {
                callee, type_args, ..
            } => {
                assert!(type_args.is_empty());
                Some(&typed_ast.try_expr(*callee).unwrap().ty)
            }
            _ => None,
        })
        .collect();
    assert_eq!(held.len(), 3);
    assert_eq!(held[0], &is_text);
    assert_eq!(held[2], &is_text);
}

#[test]
fn a_method_of_the_scripts_interface_that_is_a_guard_or_an_assertion_is_called_with_its_predicate()
{
    let typed_ast = lowered(
        "interface Checker {\n  isText(x: unknown): x is string;\n  must(x: unknown): asserts x is string;\n  sure(a: number, x: unknown): asserts x;\n}\nfunction f(c: Checker, v: unknown, w: unknown, n: number | undefined): number {\n  if (!c.isText(v)) {\n    return 0;\n  }\n  c.must(w);\n  c.sure(1, n);\n  return v.length + w.length + n;\n}\n",
    );
    assert_eq!(
        described_calls(&typed_ast),
        [
            "main#Checker.isText<>(boxed) [Guard of 0: string]: boolean",
            "main#Checker.must<>(boxed) [Asserts of 0: string]: void",
            "main#Checker.sure<>(plain, boxed) [AssertsTruthy of 1: unknown]: void",
        ]
    );
    // The three reads after the calls are narrowed, by the checker.
    let narrowed: Vec<&Type> = expressions(&typed_ast)
        .into_iter()
        .filter(|expr| matches!(expr.kind, TypedExprKind::Narrowed { .. }))
        .map(|expr| &expr.ty)
        .collect();
    assert_eq!(narrowed, [&Type::String, &Type::String, &Type::Number]);
    // The interface's entry has each method's predicate: its runtime
    // test holds the method's function type.
    let Some(FieldNarrowingTest::Interface(test)) = typed_ast
        .runtime_type_tests
        .iter()
        .find(|(ty, _)| matches!(ty, Type::InterfaceRef { name, .. } if name == "Checker"))
        .map(|(_, test)| test)
    else {
        panic!("{:#?}", typed_ast.runtime_type_tests);
    };
    let member_types: Vec<(&str, &Type)> = test
        .members
        .iter()
        .map(|(name, member)| (name.as_str(), &member.ty))
        .collect();
    assert_eq!(
        member_types,
        [
            (
                "isText",
                &function_type(
                    vec![Type::Unknown],
                    Type::Boolean,
                    Some(predicate(PredicateKind::Guard, 0, Type::String))
                )
            ),
            (
                "must",
                &function_type(
                    vec![Type::Unknown],
                    Type::Void,
                    Some(predicate(PredicateKind::Asserts, 0, Type::String))
                )
            ),
            (
                "sure",
                &function_type(
                    vec![Type::Number, Type::Unknown],
                    Type::Void,
                    Some(predicate(PredicateKind::AssertsTruthy, 1, Type::Unknown))
                )
            ),
        ]
    );
    // A guard that boxes nothing is a plain `MethodCall` with its
    // predicate: of an interface of no type parameter (a parameter that is
    // no union), and of a generic one (whose method boxes only what a
    // type parameter types).
    let typed_ast = lowered(
        "interface Dice {\n  isOne(a: string, x: number): x is 1;\n}\ninterface Box<T> {\n  holds(x: unknown): x is T;\n}\nfunction f(d: Dice, b: Box<string>, n: number, u: unknown): number {\n  return d.isOne(\"s\", n) && b.holds(u) ? u.length : 0;\n}\n",
    );
    assert_eq!(
        described_calls(&typed_ast),
        [
            "main#Dice.isOne(2) [Guard of 1: 1]: boolean",
            "main#Box.holds(1) [Guard of 0: string]: boolean",
        ]
    );
}

// ---------------------------------------------------------------------
// An optional method
// ---------------------------------------------------------------------

#[test]
fn an_optional_method_under_a_non_null_assertion_is_called_as_the_method() {
    // `o.m!()`: the method's call with its receiver, in parentheses too;
    // a property that holds a function is called as its value is read,
    // through the assertion's check (O-42), and a name's function too.
    let typed_ast = lowered(
        "interface Shape {\n  area?(): number;\n  scale?: (by: number) => number;\n}\nfunction f(s: Shape, g: ((n: number) => number) | undefined): number {\n  return s.area!() + (s.area)!() + (s.area!)() + s.area!!() + s.scale!(2) + g!(1);\n}\n",
    );
    assert_eq!(
        described_calls(&typed_ast),
        [
            "main#Shape.area(0): number",
            "main#Shape.area(0): number",
            "main#Shape.area(0): number",
            "main#Shape.area(0): number",
        ]
    );
    let asserted: Vec<&Type> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::CallClosure { callee, .. } => {
                let callee = typed_ast.try_expr(*callee).unwrap();
                assert!(
                    matches!(callee.kind, TypedExprKind::NonNullAssert { .. }),
                    "{callee:?}"
                );
                Some(&callee.ty)
            }
            _ => None,
        })
        .collect();
    let scale = function_type(vec![Type::Number], Type::Number, None);
    assert_eq!(asserted, [&scale, &scale]);
    // No assertion's check is made for the method: none is read.
    let checks = expressions(&typed_ast)
        .into_iter()
        .filter(|expr| matches!(expr.kind, TypedExprKind::NonNullAssert { .. }))
        .count();
    assert_eq!(checks, 2);
    // What is no method of one interface under the assertion is called as
    // its value is read: a function of a namespace or of a package and an
    // intrinsic are read as values (INT-052), asserted and called; a
    // member an index signature reads is called as its value is read.
    for source in [
        "function f(): number {\n  return Math.floor!(1.5);\n}\n",
        "import * as session from \"submilli:session\";\nfunction f(): number {\n  return JSON.parse!(\"1\") === 1 ? session.get!<number>(\"k\") ?? 0 : 0;\n}\n",
    ] {
        let typed_ast = lowered(source);
        assert_eq!(described_calls(&typed_ast), [] as [&str; 0], "{source}");
        assert!(
            expressions(&typed_ast).into_iter().any(|expr| matches!(
                &expr.kind,
                TypedExprKind::CallClosure { callee, .. }
                    if matches!(
                        &typed_ast.try_expr(*callee).unwrap().kind,
                        TypedExprKind::NonNullAssert { value }
                            if matches!(
                                typed_ast.try_expr(*value).unwrap().kind,
                                TypedExprKind::FunctionRef { .. }
                            )
                    )
            )),
            "{source}"
        );
    }
    // A method named by a literal key under the assertion is its call too
    // (INT-042).
    assert_eq!(
        described_calls(&lowered(
            "function f(s: string): string {\n  return s[\"trim\"]!();\n}\n"
        )),
        ["submilli:prelude#String.trim(0): string"]
    );
    let typed_ast = lowered(
        "function f(r: Record<string, (() => number) | undefined>): number {\n  return r.k!();\n}\n",
    );
    assert_eq!(described_calls(&typed_ast), [] as [&str; 0]);
    assert!(expressions(&typed_ast).into_iter().any(|expr| matches!(
        &expr.kind,
        TypedExprKind::CallClosure { callee, .. }
            if matches!(
                typed_ast.try_expr(*callee).unwrap().kind,
                TypedExprKind::NonNullAssert { .. }
            )
    )));
    // A plain call of an optional method is the pin's error alone
    // (TS2722); one through `?.` calls the method the value holds where
    // it holds one (INT-062).
    assert_eq!(
        messages(
            "interface Shape {\n  area?(): number;\n}\nfunction f(s: Shape): number {\n  return s.area();\n}\n"
        ),
        ["Cannot invoke an object which is possibly 'undefined'."]
    );
    assert_eq!(
        messages(
            "interface Shape {\n  area?(): number;\n}\nfunction f(s: Shape): number {\n  return s.area?.() ?? 0;\n}\n"
        ),
        [] as [String; 0]
    );
    // A method under `!` whose receiver's values decide it is the
    // dispatch the same call without `!` is: each value has its method
    // (INT-042).
    let source = "function f(v: string | number): string {\n  return v.toString!();\n}\n";
    assert_eq!(located(source), []);
    assert_eq!(
        described_calls(&lowered(source)),
        [
            "submilli:prelude#String.toString(0): string",
            "submilli:prelude#Number.toString(1): string",
        ]
    );
}

// ---------------------------------------------------------------------
// Refusals, each once and where it is
// ---------------------------------------------------------------------

#[test]
fn a_type_the_subset_lacks_is_refused_once_where_the_call_or_the_predicate_has_it() {
    for (source, at, construct) in [
        // A function's asserted type, at its predicate; its call is no
        // second error.
        (
            "function isSym(x: unknown): x is symbol {\n  return typeof x === \"symbol\";\n}\nfunction main(u: unknown): number {\n  return isSym(u) ? 1 : 0;\n}\n",
            "x is symbol",
            "the type `symbol`",
        ),
        // A closure's, at its predicate.
        (
            "function main(u: unknown): number {\n  const g = (x: unknown): x is symbol => typeof x === \"symbol\";\n  return 0;\n}\n",
            "x is symbol",
            "the type `symbol`",
        ),
        // A call's type argument, at the call: before the call's type,
        // which holds it too.
        (
            "import * as session from \"submilli:session\";\nfunction main(): number {\n  const s = session.get<symbol>(\"k\");\n  return 0;\n}\n",
            "session.get<symbol>(\"k\")",
            "the type `symbol`",
        ),
        // An argument's refusal is the call's only one: no type argument
        // is read after it.
        (
            "import * as session from \"submilli:session\";\nfunction main(): number {\n  const s = session.get<symbol>(({ get v() { return \"k\"; } }).v);\n  return 0;\n}\n",
            "get v() { return \"k\"; }",
            "a `GetAccessor`",
        ),
        // A class's `new` (`Map`, a class since SUB-489): its type
        // argument, refused as itself.
        (
            "function main(): number {\n  const m = new Map<symbol, number>();\n  return 0;\n}\n",
            "new Map<symbol, number>()",
            "the type `symbol`",
        ),
        // A method that passes its own: the type argument, before the
        // call's type (`symbol[]`), as a function's.
        (
            "interface C {\n  m<T>(): T[];\n}\nfunction main(c: C): number {\n  const a = c.m<symbol>();\n  return 0;\n}\n",
            "c.m<symbol>()",
            "the type `symbol`",
        ),
        // And before the predicate, which asserts `symbol[]`.
        (
            "interface C {\n  isT<T>(x: unknown): x is T[];\n}\nfunction main(c: C, u: unknown): number {\n  return c.isT<symbol>(u) ? 1 : 0;\n}\n",
            "c.isT<symbol>(u)",
            "the type `symbol`",
        ),
    ] {
        assert_eq!(
            located(source),
            [(at.to_string(), not_lowered(construct))],
            "{source}"
        );
    }
    // A package's generic guard: its type argument before its predicate
    // (`only<T>(n, x): x is T[]`).
    let source = "import * as dep from \"@acme/dep\";\nfunction main(u: unknown): number {\n  return dep.only<symbol>(1, u) ? 1 : 0;\n}\n";
    let (_, diagnostics) = inferred_with(source, &[generic_functions()], &[]);
    assert_eq!(
        at_texts(source, &diagnostics),
        [(
            "dep.only<symbol>(1, u)".to_string(),
            not_lowered("the type `symbol`")
        )]
    );
}

#[test]
fn a_predicate_that_names_no_parameter_under_a_directive_is_the_pins_error() {
    // The pin rejects a predicate of a name no parameter has (TS1225),
    // which a suppression directive does not hide (row
    // `suppression-directives`): the error covers the function's type and
    // its call (no error of the lowering's, as without the directive,
    // `tests/lowering_errors.rs`), with the directive's warning; a
    // closure's, a nested function's and an interface's method's too.
    for source in [
        "// @ts-ignore\nfunction f(x: unknown): y is string {\n  return true;\n}\nfunction main(u: unknown): number {\n  return f(u) ? 1 : 0;\n}\n",
        "function main(u: unknown): number {\n  // @ts-ignore\n  const g = (x: unknown): y is string => true;\n  return 0;\n}\n",
        "function main(u: unknown): number {\n  // @ts-ignore\n  function inner(x: unknown): asserts y {}\n  inner(u);\n  return 0;\n}\n",
        "interface Base {\n  // @ts-ignore\n  m(x: unknown): y is string;\n  other: Derived | undefined;\n}\ninterface Derived extends Base {\n  n: number;\n}\n",
    ] {
        assert_eq!(
            located(source),
            [
                ("y".to_string(), "Cannot find parameter 'y'.".to_string()),
                ("// @ts-ignore".to_string(), WARNING.to_string()),
            ],
            "{source}"
        );
    }
}

#[test]
fn a_predicate_of_this_is_written_with_the_this_subject() {
    let _trusted = common::trusting_guards();
    // TypeScript takes `this is T`, `asserts this is T` and `asserts this`
    // on any function (TS2526 is for a `this` type elsewhere). Since
    // CD-037 the contract's predicate has a subject: the function, its
    // closure's type and a call of it carry the predicate of `this`, with
    // index 0 (D-751, revising D-357); a predicate only narrows the reads
    // after a call, which stay the checker's.
    let typed_ast = lowered(
        "function g(x: unknown): this is string {\n  return true;\n}\nfunction h(x: unknown): asserts this is string {}\nfunction k(): asserts this {}\nfunction main(u: unknown): number {\n  const a = (x: unknown): this is string => true;\n  const b = function (x: unknown): asserts this is string {};\n  function inner(x: unknown): this is number {\n    return true;\n  }\n  h(u);\n  k();\n  return g(u) && a(u) && inner(u) ? 1 : 0;\n}\n",
    );
    let of_this = |kind: PredicateKind, asserted_type: Type| TypePredicate {
        parameter_index: 0,
        asserted_type,
        kind,
        subject: submilli_front_end::PredicateSubject::This,
    };
    let functions: Vec<(&str, Option<&TypePredicate>, &Type)> = typed_ast
        .functions
        .iter()
        .map(|function| {
            (
                function.name.name.as_str(),
                function.type_predicate.as_ref(),
                &function.return_type,
            )
        })
        .collect();
    let g = of_this(PredicateKind::Guard, Type::String);
    let h = of_this(PredicateKind::Asserts, Type::String);
    let k = of_this(PredicateKind::AssertsTruthy, Type::Unknown);
    assert_eq!(
        functions,
        [
            ("g", Some(&g), &Type::Boolean),
            ("h", Some(&h), &Type::Void),
            ("k", Some(&k), &Type::Void),
            ("main", None, &Type::Number),
        ]
    );
    let guard = function_type(vec![Type::Unknown], Type::Boolean, Some(g));
    let assertion = function_type(vec![Type::Unknown], Type::Void, Some(h));
    let inner = function_type(
        vec![Type::Unknown],
        Type::Boolean,
        Some(of_this(PredicateKind::Guard, Type::Number)),
    );
    // The nested function's closure is made first (its placeholder, then
    // itself).
    assert_eq!(
        closure_types(&typed_ast),
        [&inner, &inner, &guard, &assertion]
    );
    let calls: Vec<String> = described_calls(&typed_ast)
        .into_iter()
        .filter(|call| call.starts_with("main#"))
        .collect();
    assert_eq!(
        calls,
        [
            "main#h(1) [Asserts of this: string]: void",
            "main#k(0) [AssertsTruthy of this: unknown]: void",
            "main#g(1) [Guard of this: string]: boolean",
        ]
    );
}

#[test]
fn a_predicate_of_this_lowers_beside_the_checkers_errors() {
    let _trusted = common::trusting_guards();
    // INT-026: the checker's errors alone, a function and a method with a
    // predicate of `this` lowering beside them.
    let source = "interface Tree {\n  isLeaf(): this is Leaf;\n}\ninterface Leaf extends Tree {\n  value: number;\n}\nfunction yes(): this is Leaf {\n  return true;\n}\nfunction f(t: Tree): number {\n  const n: number = missing;\n  return t.isLeaf() ? t.value : n;\n}\n";
    let messages = messages(source);
    assert_eq!(messages, ["Cannot find name 'missing'."], "{source}");
}

#[test]
fn a_method_whose_predicate_is_of_this_narrows_its_receiver_by_the_checker() {
    // `isLeaf(): this is Leaf`, TypeScript's own idiom, own and inherited:
    // each interface's entry has the method of a `boolean` with the
    // predicate of `this` (CD-037, D-751), the call has it too, and the
    // reads of the receiver the call narrows (a name, a field's path, the
    // false branch, after an assertion) are the checker's `Narrowed` reads
    // (D-357).
    let typed_ast = lowered(
        "interface Tree {\n  size: number;\n  isLeaf(): this is Leaf;\n  must(): asserts this is Leaf;\n}\ninterface Leaf extends Tree {\n  value: number;\n}\ntype Holder = { t: Tree };\nfunction f(t: Tree, h: Holder, u: Tree): number {\n  const a = t.isLeaf() ? t.value : 0;\n  const b = !h.t.isLeaf() ? h.t.size : h.t.value;\n  u.must();\n  return a + b + u.value;\n}\n",
    );
    assert_eq!(
        described_calls(&typed_ast),
        [
            "main#Tree.isLeaf(0) [Guard of this: Leaf]: boolean",
            "main#Tree.isLeaf(0) [Guard of this: Leaf]: boolean",
            "main#Tree.must(0) [Asserts of this: Leaf]: void",
        ]
    );
    let narrowed: Vec<&Type> = expressions(&typed_ast)
        .into_iter()
        .filter(|expr| matches!(expr.kind, TypedExprKind::Narrowed { .. }))
        .map(|expr| &expr.ty)
        .collect();
    assert_eq!(narrowed.len(), 3, "{narrowed:#?}");
    assert!(
        narrowed
            .iter()
            .all(|ty| matches!(ty, Type::InterfaceRef { name, .. } if name == "Leaf")),
        "{narrowed:#?}"
    );
    let leaf = |kind: PredicateKind| {
        Some(TypePredicate {
            parameter_index: 0,
            asserted_type: Type::InterfaceRef {
                mangled: submilli_front_end::mangle::package_symbol("main", "Leaf"),
                package: submilli_front_end::Package("main".to_string()),
                name: "Leaf".to_string(),
                args: Vec::new(),
            },
            kind,
            subject: submilli_front_end::PredicateSubject::This,
        })
    };
    for name in ["Tree", "Leaf"] {
        let Some(FieldNarrowingTest::Interface(test)) = typed_ast
            .runtime_type_tests
            .iter()
            .find(|(ty, _)| matches!(ty, Type::InterfaceRef { name: n, .. } if n == name))
            .map(|(_, test)| test)
        else {
            panic!("{name}: {:#?}", typed_ast.runtime_type_tests);
        };
        assert_eq!(
            test.members.get("isLeaf").map(|member| &member.ty),
            Some(&function_type(
                Vec::new(),
                Type::Boolean,
                leaf(PredicateKind::Guard)
            )),
            "{name}"
        );
        assert_eq!(
            test.members.get("must").map(|member| &member.ty),
            Some(&function_type(
                Vec::new(),
                Type::Void,
                leaf(PredicateKind::Asserts)
            )),
            "{name}"
        );
    }
}

#[test]
fn an_inherited_predicate_outside_the_subset_is_refused_at_the_heritage_by_its_cause() {
    // A base's method or call signature whose predicate is of `this`
    // lowers, inherited too, with it (D-751): no error where the base
    // names the interface that extends it (I-206's program); of a call
    // signature beside a field, O-46's error at each interface alone
    // (PRF-013).
    let callable =
        "Interfaces with a call signature and fields are excluded from this language profile."
            .to_string();
    for (source, expected) in [
        (
            "interface Tree {\n  isLeaf(): this is Leaf;\n}\ninterface Leaf extends Tree {\n  value: number;\n}\nfunction f(x: Leaf): number {\n  return x.isLeaf() ? x.value : 0;\n}\n",
            vec![],
        ),
        (
            "interface Tree {\n  (): this is Leaf;\n  leaf: Leaf | undefined;\n}\ninterface Leaf extends Tree {\n  value: number;\n}\nfunction f(x: Leaf): number {\n  return x() ? x.value : 0;\n}\n",
            vec![
                ("Tree".to_string(), callable.clone()),
                ("Leaf".to_string(), callable),
            ],
        ),
    ] {
        assert_eq!(located(source), expected, "{source}");
    }
    // One of a parameter that asserts a type the subset lacks: the type,
    // where the base's method writes it, the one root of the interface
    // that inherits it (I-206, INT-076).
    let source = "interface Base {\n  isSym(x: unknown): x is symbol;\n  other(x: unknown): x is Derived;\n}\ninterface Derived extends Base {\n  n: number;\n}\n";
    assert_eq!(
        located(source),
        [("x is symbol".to_string(), not_lowered("the type `symbol`"))]
    );
}

#[test]
fn an_overloaded_call_or_construct_signature_of_a_package_is_called_by_the_chosen_one() {
    // A caller's interface whose call signature and construct signature
    // each have two signatures (`MethodSig::overloads`): each is called by
    // the one the check chose, its result that signature's.
    let overloaded = |ret: Type| {
        let mut sig = method(
            GenericParameters::default(),
            vec![Param::new("x", Type::Number)],
            ret,
        );
        sig.overloads.push(submilli_front_end::MethodOverload {
            generics: GenericParameters::default(),
            params: vec![Param::new("x", Type::String)],
            ret: Type::String,
            predicate: None,
        });
        sig
    };
    let (name, mut over) = interface(DEP, "Over", Vec::new());
    if let TypeKind::Interface {
        call, construct, ..
    } = &mut over.kind
    {
        *call = Some(overloaded(Type::Number));
        *construct = Some(overloaded(Type::Number));
    }
    let mut dep = PackageDeclaration::with_package(DEP);
    dep.types.extend([(name, over)]);
    dep.values
        .extend([constant(DEP, "over", interface_ref(DEP, "Over"))]);
    let source = "import { over } from \"@acme/dep\";\nconst a = over(1);\nconst b = new over(1);\nconst c: string = over(\"s\");\nconst d: string = new over(\"s\");\n";
    let (typed_ast, diagnostics) = inferred_with(source, &[dep], &[]);
    assert_eq!(diagnostics, []);
    assert_eq!(
        described_calls(&typed_ast),
        [
            "@acme/dep#Over.(call)(1): number",
            "@acme/dep#Over.(new)(1): number",
            "@acme/dep#Over.(call)(1): string",
            "@acme/dep#Over.(new)(1): string",
        ]
    );
}

#[test]
fn a_type_limit_at_a_predicates_asserted_type_is_at_the_predicate() {
    let _trusted = common::trusting_guards();
    // The asserted type of a function of the top level is lowered where
    // the function is declared, for its limit: it fails at the predicate,
    // as a parameter's fails at its annotation.
    let deep = "[]".repeat(512);
    let source = format!(
        "function g(x: unknown): x is number{deep} {{\n  return true;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
    );
    let found = located(&source);
    let [(at, message)] = found.as_slice() else {
        panic!("{found:#?}");
    };
    assert_eq!(at, &format!("x is number{deep}"));
    assert_eq!(
        message,
        "type nesting exceeds the compiler limit of 512 levels"
    );
}

#[test]
fn type_arguments_to_a_callee_of_no_type_parameter_under_a_directive_are_the_pins_error() {
    // The pin rejects them (TS2558), which a suppression directive does
    // not hide (row `suppression-directives`): the error covers the call,
    // with the directive's warning, of a function, a method and a class of
    // the global scope: only a generic callee takes them.
    let source = "function main(): number {\n  // @ts-ignore\n  const n = parseInt<number>(\"1\");\n  // @ts-ignore\n  const s = \"a\".trim<number>();\n  // @ts-ignore\n  const e = new Error<number>(\"x\");\n  return 0;\n}\n";
    let error = ("number".to_string(), TYPE_ARGUMENTS.to_string());
    let warning = ("// @ts-ignore".to_string(), WARNING.to_string());
    assert_eq!(
        located(source),
        [
            error.clone(),
            error.clone(),
            error.clone(),
            warning.clone(),
            warning.clone(),
            warning.clone()
        ]
    );
    // And of a method of no type parameter of a generic interface, of a
    // call signature and of a construct signature of an interface.
    for statement in [
        "const xs: number[] = [];\n  // @ts-ignore\n  xs.push<number>(1);",
        "const m = new Map<string, number>();\n  // @ts-ignore\n  m.get<number>(\"k\");",
        "// @ts-ignore\n  const s = String<number>(1);",
        "// @ts-ignore\n  const r = new RegExp<number>(\"a\");",
    ] {
        let source = format!("function main(): number {{\n  {statement}\n  return 0;\n}}\n");
        assert_eq!(
            located(&source),
            [error.clone(), warning.clone()],
            "{source}"
        );
    }
}

// ---------------------------------------------------------------------
// Members decided by the value
// ---------------------------------------------------------------------

#[test]
fn a_generic_method_of_one_group_of_values_is_called_as_any() {
    // A union of arrays and an intersection's array part are one group
    // of values that reach `Array`'s method: its call, with the call's
    // own type (the checker's, of the union's signature), its type
    // arguments inferred or written.
    let typed_ast = lowered(
        "function main(xs: number[] | string[], t: number[] & { extra: number }): number {\n  const a = xs.map((x) => 1);\n  const b = t.map((x) => x + 1);\n  const c = t.reduce((acc, x) => acc + x, 0);\n  const d = t.map<string>((x) => \"s\");\n  const e = xs.map<bigint>((x) => 1n);\n  return a.length + b.length + c + d.length + e.length;\n}\n",
    );
    assert_eq!(
        described_calls(&typed_ast),
        [
            "submilli:prelude#Array.map(1): number[]",
            "submilli:prelude#Array.map(1): number[]",
            "submilli:prelude#Array.reduce<>(plain, boxed) as number: number",
            "submilli:prelude#Array.map(1): string[]",
            "submilli:prelude#Array.map(1): bigint[]",
        ]
    );
}

/// The runtime's prelude with two methods more on `String`, on `Number`
/// and on `Array`: `conv<U>(x: U): U`, a generic method, and `isIt(x:
/// unknown): x is <asserted>`, a type guard that asserts the interface's
/// own primitive (an array's: a number), with `over`, a method of two
/// signatures. `Array`'s `conv` is listed as generic at run time.
fn prelude_with_methods_on_primitives() -> PackageDeclaration {
    let mut prelude = runtime()
        .into_iter()
        .find(|declaration| declaration.package_name == "submilli:prelude")
        .unwrap();
    prelude
        .runtime_generics
        .insert(submilli_front_end::mangle::extend(
            &submilli_front_end::mangle::prelude("Array"),
            "conv",
        ));
    for (interface, asserted) in [
        ("String", Type::String),
        ("Number", Type::Number),
        ("Array", Type::Number),
    ] {
        let TypeKind::Interface { methods, .. } =
            &mut prelude.types.get_mut(interface).unwrap().kind
        else {
            panic!("{interface}");
        };
        methods.insert(
            "conv".to_string(),
            method(
                GenericParameters::unconstrained(vec!["U".to_string()]),
                vec![Param::new("x", Type::TypeVar("U".to_string()))],
                Type::TypeVar("U".to_string()),
            ),
        );
        let mut guard = method(
            GenericParameters::default(),
            vec![Param::new("x", Type::Unknown)],
            Type::Boolean,
        );
        guard.predicate = Some(predicate(PredicateKind::Guard, 0, asserted));
        methods.insert("isIt".to_string(), guard);
        // `over(x: number): number; over(x: string): number`.
        let mut over = method(
            GenericParameters::default(),
            vec![Param::new("x", Type::Number)],
            Type::Number,
        );
        over.overloads.push(submilli_front_end::MethodOverload {
            generics: GenericParameters::default(),
            params: vec![Param::new("x", Type::String)],
            ret: Type::Number,
            predicate: None,
        });
        methods.insert("over".to_string(), over);
    }
    prelude
}

#[test]
fn a_dispatch_calls_a_type_guard_and_a_generic_method_by_its_groups_signature() {
    // A method that a string and a number each reach through their own
    // interface is called by the value's `typeof` (`dispatch`, INT-030).
    // A type guard among the groups carries the predicate of its own
    // group's method, not the union's signature's.
    let prelude = prelude_with_methods_on_primitives();
    let source = "function f(v: string | number, u: unknown): boolean {\n  return v.isIt(u);\n}\n";
    let (typed_ast, mut diagnostics) = inferred_with(source, std::slice::from_ref(&prelude), &[]);
    // (Row `guard-false-branch`'s error of a call of one of two guards.)
    diagnostics.retain(|diagnostic| !common::is_unkept_predicate(&diagnostic.message));
    assert_eq!(diagnostics, []);
    assert_eq!(
        described_calls(&typed_ast),
        [
            "submilli:prelude#String.isIt<>(boxed) [Guard of 0: string]: boolean",
            "submilli:prelude#Number.isIt<>(boxed) [Guard of 0: number]: boolean",
        ]
    );
    // A generic method among the groups: each group's own method at the
    // call's type arguments, which TypeScript resolved through the union's
    // signature, that of identical members (INT-042); the group whose
    // method its package lists as generic at run time passes them.
    let source = "function f(v: string | number): number {\n  return v.conv(1);\n}\n";
    let (typed_ast, mut diagnostics) = inferred_with(source, std::slice::from_ref(&prelude), &[]);
    // (Row `guard-false-branch`'s error of a call of one of two guards.)
    diagnostics.retain(|diagnostic| !common::is_unkept_predicate(&diagnostic.message));
    assert_eq!(diagnostics, []);
    assert_eq!(
        described_calls(&typed_ast),
        [
            "submilli:prelude#String.conv<>(boxed) as 1: 1",
            "submilli:prelude#Number.conv<>(boxed) as 1: 1",
        ]
    );
    let source =
        "function f(v: string | number[], s: string): string {\n  return v.conv<string>(s);\n}\n";
    let (typed_ast, mut diagnostics) = inferred_with(source, std::slice::from_ref(&prelude), &[]);
    // (Row `guard-false-branch`'s error of a call of one of two guards.)
    diagnostics.retain(|diagnostic| !common::is_unkept_predicate(&diagnostic.message));
    assert_eq!(diagnostics, []);
    assert_eq!(
        described_calls(&typed_ast),
        [
            "submilli:prelude#String.conv<>(boxed) as string: string",
            "submilli:prelude#Array.conv<string>(boxed) as string: string",
        ]
    );
    // One group's generic method is its call, and type arguments to a
    // dispatched method of none are the pin's error (a defence, under a
    // directive).
    let source = "function f(v: string): number {\n  return v.conv<number>(1);\n}\n";
    let (typed_ast, mut diagnostics) = inferred_with(source, std::slice::from_ref(&prelude), &[]);
    // (Row `guard-false-branch`'s error of a call of one of two guards.)
    diagnostics.retain(|diagnostic| !common::is_unkept_predicate(&diagnostic.message));
    assert_eq!(diagnostics, []);
    assert_eq!(
        described_calls(&typed_ast),
        ["submilli:prelude#String.conv<>(boxed) as number: number"]
    );
    // One group that the value decides (an intersection's array part):
    // the call's own signature gives its predicate and its type
    // arguments.
    let source = "function f(t: number[] & { extra: number }, u: unknown): number {\n  return t.isIt(u) ? t.conv<number>(u) : t.conv(2);\n}\n";
    let (typed_ast, mut diagnostics) = inferred_with(source, std::slice::from_ref(&prelude), &[]);
    // (Row `guard-false-branch`'s error of a call of one of two guards.)
    diagnostics.retain(|diagnostic| !common::is_unkept_predicate(&diagnostic.message));
    assert_eq!(diagnostics, []);
    assert_eq!(
        described_calls(&typed_ast),
        [
            // (A generic interface's method boxes only what a type
            // parameter types: the guard's `unknown` is passed as it is.)
            "submilli:prelude#Array.isIt(1) [Guard of 0: number]: boolean",
            "submilli:prelude#Array.conv<number>(boxed) as number: number",
            "submilli:prelude#Array.conv<2>(boxed) as 2: 2",
        ]
    );
    // A method of several signatures among the groups is called by the one
    // the check chose of it, as where one interface declares it for every
    // value.
    let source = "function f(v: string | number): number {\n  return v.over(1);\n}\n";
    let (typed_ast, diagnostics) = inferred_with(source, std::slice::from_ref(&prelude), &[]);
    assert_eq!(diagnostics, []);
    assert_eq!(
        described_calls(&typed_ast),
        [
            "submilli:prelude#String.over(1): number",
            "submilli:prelude#Number.over(1): number",
        ]
    );
    // Type arguments to a method of none: the pin's TS2558, which a
    // suppression directive does not hide (row `suppression-directives`).
    let source = "function f(v: string | number): string {\n  // @ts-ignore\n  return v.toString<number>();\n}\n";
    let (_, diagnostics) = inferred_with(source, std::slice::from_ref(&prelude), &[]);
    assert_eq!(
        at_texts(source, &diagnostics),
        [
            ("number".to_string(), TYPE_ARGUMENTS.to_string()),
            ("// @ts-ignore".to_string(), WARNING.to_string()),
        ]
    );
}

// ---------------------------------------------------------------------
// `FlatArray`, and an interface over an array
// ---------------------------------------------------------------------

#[test]
fn a_script_names_flat_array_as_the_preludes_utility() {
    // I-147: the prelude declares `FlatArray` since SUB-2203 (the name
    // was STC0027 before INT-036). What an application gives is bare, as
    // the other utilities' that give no object: the type TypeScript
    // evaluates it to, or, over a type parameter, the conditional type it
    // defers; one it cannot evaluate at all (the depth a type parameter
    // too) is the reference to the prelude's utility.
    let typed_ast = lowered(
        "type Flat = FlatArray<number[][], 1>;\nfunction f<A, D extends number>(a: Flat, b: FlatArray<string[][], 0>, c: FlatArray<A, 0>, d: FlatArray<string, 3>, e: FlatArray<A, D>): void {}\n",
    );
    let params: Vec<String> = typed_ast.functions[0]
        .params
        .iter()
        .map(|param| param.ty.to_string())
        .collect();
    assert_eq!(
        params,
        [
            "number",
            "string[]",
            "A extends readonly (infer InnerArr)[] ? InnerArr : A",
            "string",
            "FlatArray<A, D>"
        ]
    );
    let Type::AliasRef { mangled, .. } = &typed_ast.functions[0].params[4].ty else {
        panic!("{:?}", typed_ast.functions[0].params[4].ty);
    };
    assert_eq!(*mangled, submilli_front_end::mangle::prelude("FlatArray"));
}

#[test]
fn an_interface_over_an_array_has_its_base_and_inherits_flat_without_its_this() {
    // `Array#flat` is declared with a `this` parameter (the internal
    // file's text of the prelude's `flat<A, D>(depth?: D)`), which is no
    // parameter of the contract's method: an interface that extends
    // `Array<T>` or `ReadonlyArray<T>` inherits it as the prelude
    // declares it, and its call is `Array`'s.
    let typed_ast = lowered(
        "interface Tagged extends Array<number> {\n  tag?: string;\n}\ninterface Fixed extends ReadonlyArray<string> {}\nfunction f(xs: Tagged, ys: Fixed): number {\n  return xs.flat().length + ys.length + xs.map((x) => x).length;\n}\n",
    );
    let bases: Vec<(&str, &[Type])> = typed_ast
        .types
        .iter()
        .filter_map(|declaration| match declaration {
            TypedTypeDecl::Interface(interface) => {
                Some((interface.name.name.as_str(), interface.extends.as_slice()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        bases,
        [
            ("Tagged", &[array_of(Type::Number)][..]),
            (
                "Fixed",
                &[Type::Readonly(Box::new(array_of(Type::String)))][..]
            ),
        ]
    );
    assert_eq!(
        described_calls(&typed_ast),
        [
            "submilli:prelude#Array.flat<>(boxed): number[]",
            "submilli:prelude#Array.map(1): number[]",
        ]
    );
    // The interface's entry holds the inherited methods, `flat` among
    // them: a value of it is tested for each by name.
    for name in ["Tagged", "Fixed"] {
        let Some(FieldNarrowingTest::Interface(test)) = typed_ast
            .runtime_type_tests
            .iter()
            .find(|(ty, _)| matches!(ty, Type::InterfaceRef { name: found, .. } if found == name))
            .map(|(_, test)| test)
        else {
            panic!("{name}: {:#?}", typed_ast.runtime_type_tests.keys());
        };
        assert!(test.methods.contains("flat"), "{name}: {:?}", test.methods);
        assert!(test.methods.contains("map"), "{name}: {:?}", test.methods);
    }
}

#[test]
fn the_tables_are_the_same_in_any_order_of_generic_calls() {
    let _trusted = common::trusting_guards();
    // A call's type arguments have their runtime tests, built from the
    // set of the script's types when it is lowered: the order of the
    // calls decides no test, also where one type argument holds another.
    let statements = [
        "const a = session.get<number[]>(\"a\");\n",
        "const b = session.get<{ list: number[]; next: bigint | undefined }>(\"b\");\n",
        "const c = new Map<string, bigint[]>();\n",
        "function isList(x: unknown): x is bigint[] {\n  return Array.isArray(x);\n}\nconst d = isList(1);\n",
    ];
    let tables = |order: &[usize]| {
        let body: String = order.iter().map(|index| statements[*index]).collect();
        let typed_ast = lowered(&format!(
            "import * as session from \"submilli:session\";\n{body}"
        ));
        (typed_ast.runtime_type_tests, typed_ast.shapes.len())
    };
    let first = tables(&[0, 1, 2, 3]);
    assert!(
        first.0.contains_key(&array_of(Type::BigInt)),
        "{:#?}",
        first.0.keys()
    );
    for order in [[3, 2, 1, 0], [1, 0, 3, 2], [2, 3, 0, 1]] {
        assert_eq!(tables(&order), first, "{order:?}");
    }
}

// ---------------------------------------------------------------------
// Work
// ---------------------------------------------------------------------

#[test]
fn a_generic_or_guard_call_costs_its_arguments_and_its_type_arguments() {
    // What INT-036 reads at a call is the call's own: its resolved type
    // arguments, each lowered once, the predicate of its signature, and,
    // for a callee under `!`, the member it names. Many calls of each
    // form end in time linear in their number (20,000 of each in about a
    // second; a walk of the callee's interface or of the script's
    // declarations at each call would take minutes).
    let limit = std::time::Duration::from_secs(20);
    for (head, call, count) in [
        ("const xs = [1, 2];\n", "xs.map((x) => x + 1);\n", 20_000),
        (
            "const xs = [1, 2];\n",
            "xs.reduce((a, x) => a + x, 0);\n",
            20_000,
        ),
        (
            "import * as session from \"submilli:session\";\n",
            "session.get<number>(\"k\");\n",
            20_000,
        ),
        (
            "function isNum(x: number | string): x is number {\n  return typeof x === \"number\";\n}\nconst v: number | string = 1;\n",
            "isNum(v);\n",
            // (The pin's walk of a guarded reference passes every call before
            // it: twice as many meet the program's limit of work, D-2112.)
            10_000,
        ),
        (
            "interface Shape {\n  area?(): number;\n}\nconst s: Shape = {};\n",
            "s.area!();\n",
            20_000,
        ),
        ("", "new Map<string, number>();\n", 20_000),
    ] {
        let source = format!("{head}{}", call.repeat(count));
        let started = std::time::Instant::now();
        let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let elapsed = started.elapsed();
        assert_eq!(diagnostics, [], "{call}");
        assert!(
            described_calls(&typed_ast).len() >= count,
            "{call}: {}",
            described_calls(&typed_ast).len()
        );
        assert!(elapsed < limit, "{call}: {elapsed:?}");
    }
    // Many functions, each a type guard: each predicate is read from its
    // own signature.
    let mut source = String::new();
    for index in 0..5_000 {
        writeln!(
            source,
            "function is{index}(x: number | string): x is number {{\n  return typeof x === \"number\";\n}}"
        )
        .unwrap();
    }
    let started = std::time::Instant::now();
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let elapsed = started.elapsed();
    assert_eq!(diagnostics, []);
    assert_eq!(typed_ast.functions.len(), 5_000);
    assert!(
        typed_ast
            .functions
            .iter()
            .all(|function| function.type_predicate.is_some())
    );
    assert!(elapsed < limit, "{elapsed:?}");
}

// ---------------------------------------------------------------------
// A package's values called by their type (INT-042)
// ---------------------------------------------------------------------

#[test]
fn a_packages_value_is_called_by_its_type() {
    // A constant of a function type, through its namespace's member
    // (I-122) and by its name: the call of the value it holds.
    let function_type =
        |params: Vec<Type>, ret: Type, generics: GenericParameters| Type::Function {
            generics,
            params,
            optional: 0,
            ret: Box::new(ret),
            predicate: None,
            has_rest: false,
        };
    let mut dep = PackageDeclaration::with_package(DEP);
    dep.values.extend([constant(
        DEP,
        "fnc",
        function_type(
            vec![Type::Number],
            Type::Number,
            GenericParameters::default(),
        ),
    )]);
    // By a literal key (I-218) and through parentheses and after a comma
    // (INT-054) too, the comma's operand before the read.
    let source = "import * as dep from \"@acme/dep\";\nimport { fnc } from \"@acme/dep\";\nfunction g(): number {\n  return 1;\n}\nconst a = dep.fnc(1);\nconst b = fnc(2);\nconst c = dep[\"fnc\"](3);\nconst d = (dep).fnc(4);\nconst e = (g(), dep).fnc(5);\n";
    let (typed_ast, diagnostics) = inferred_with(source, std::slice::from_ref(&dep), &[]);
    assert_eq!(diagnostics, []);
    let after_g = expressions(&typed_ast).into_iter().any(|expr| {
        matches!(
            &expr.kind,
            TypedExprKind::EffectThen { effect, result }
                if matches!(&typed_ast.try_expr(*effect).unwrap().kind, TypedExprKind::Call { mangled, .. } if mangled.as_str() == "main#g")
                    && matches!(&typed_ast.try_expr(*result).unwrap().kind, TypedExprKind::GlobalRef { name, .. } if name.name == "fnc")
        )
    });
    assert!(after_g, "{:#?}", expressions(&typed_ast));
    let callees: Vec<&TypedExprKind> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::CallClosure { callee, .. } => {
                Some(&typed_ast.try_expr(*callee).unwrap().kind)
            }
            _ => None,
        })
        .collect();
    assert_eq!(callees.len(), 5);
    assert!(
        callees.iter().all(|callee| matches!(
            callee,
            TypedExprKind::GlobalRef { name, .. } if name.name == "fnc"
        ) || matches!(callee, TypedExprKind::EffectThen { .. })),
        "{callees:?}"
    );
    // A union of generic function types: the call of a value of it is
    // rejected (STC0036, row `generic-value-conversions`, INT-048), and
    // nothing of the lowering's is reported inside it.
    let mut dep = PackageDeclaration::with_package(DEP);
    dep.values.extend([constant(
        DEP,
        "pick",
        Type::union(vec![
            function_type(vec![var()], var(), one_type_parameter()),
            function_type(vec![var(), Type::Number], var(), one_type_parameter()),
        ]),
    )]);
    let source = "import * as dep from \"@acme/dep\";\nconst a = dep.pick(1, 2);\n";
    let (_, diagnostics) = inferred_with(source, std::slice::from_ref(&dep), &[]);
    assert_eq!(
        at_texts(source, &diagnostics),
        [(
            "dep.pick(1, 2)".to_string(),
            "a call of a value of the union type `(<T>(arg0: T) => T) | (<T>(arg0: T, arg1: number) => T)`, which has the generic member `<T>(arg0: T) => T`".to_string()
        )]
    );
}

#[test]
fn an_imported_interfaces_variadic_type_parameter_is_read_from_its_declaration() {
    // (INT-091's rust review, round 3.) A reference to a package's generic
    // interface by its imported name resolves to the declaration, whose
    // rendered syntax tells whether its parameter is a variadic element
    // beside fixed ones: `Box<number[]>` of one is refused (D-693), of
    // one whose rest is the parameter alone lowered. (The bound is
    // `readonly unknown[]`: `number[]` at a mutable `unknown[]` is row
    // `array-invariance`'s TS2344, O-20, PRF-020, D-933.)
    let bounded = || GenericParameters {
        names: vec!["T".to_string()],
        constraints: Box::new(
            [(
                "T".to_string(),
                Type::Readonly(Box::new(array_of(Type::Unknown))),
            )]
            .into(),
        ),
        defaults: Box::default(),
    };
    let rest = |ty: Type| Param {
        rest: true,
        ..Param::new("xs", ty)
    };
    let declared = |name: &str, ty: Type| {
        let (key, mut symbol) = interface(
            DEP,
            name,
            vec![(
                "f",
                method(GenericParameters::default(), vec![rest(ty)], Type::Number),
            )],
        );
        if let TypeKind::Interface { generics, .. } = &mut symbol.kind {
            *generics = bounded();
        }
        (key, symbol)
    };
    let mut dep = PackageDeclaration::with_package(DEP);
    dep.types.extend([
        declared(
            "Framed",
            Type::Tuple(submilli_front_end::types::TupleType {
                variadic: Some(submilli_front_end::types::Variadic {
                    at: 1,
                    ty: Box::new(var()),
                }),
                elements: vec![Type::String],
                optional: 0,
            }),
        ),
        declared("Plain", var()),
    ]);
    let framed = "import { Framed } from \"@acme/dep\";\nexport function main(b: Framed<number[]>): number { return 1; }\n";
    let (_, diagnostics) = inferred_with(framed, &[dep.clone()], &[]);
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.message == not_lowered("the type `Framed<number[]>`")),
        "{diagnostics:#?}"
    );
    let plain = "import { Plain } from \"@acme/dep\";\nexport function main(b: Plain<number[]>): number { return b.f(1, 2); }\n";
    let (_, diagnostics) = inferred_with(plain, &[dep], &[]);
    assert_eq!(diagnostics, []);
}

#[test]
fn a_scripts_type_parameter_default_is_in_its_function() {
    // CD-036 (D-751): a default is written wherever a type parameter list
    // is, a script's own functions too (the back end reads none), one
    // naming an earlier parameter as its type variable.
    let typed_ast = lowered(
        "function pick<T = number, U = T>(x: T, y?: U): T {\n  return x;\n}\nfunction main(): number {\n  return pick(1);\n}\n",
    );
    let Some(pick) = typed_ast
        .functions
        .iter()
        .find(|function| function.name.name == "pick")
    else {
        panic!("{:#?}", typed_ast.functions);
    };
    assert_eq!(pick.generics.names, ["T", "U"]);
    assert_eq!(pick.generics.defaults.get("T"), Some(&Type::Number));
    assert!(
        matches!(pick.generics.defaults.get("U"), Some(Type::TypeVar(name)) if name == "T"),
        "{:#?}",
        pick.generics
    );
    // A default outside the subset is the refusal of its type, as the
    // same type written anywhere else is.
    let source = "function bad<T = symbol>(x: T): T {\n  return x;\n}\nfunction main(): number {\n  return bad(1);\n}\n";
    assert_eq!(
        located(source),
        [("symbol".to_string(), not_lowered("the type `symbol`"))]
    );
    // A default of a written `any` is row `any-ban`'s error at the keyword
    // (PRF-015), as an `any` written anywhere else is, and no refusal.
    let source = "function bad<T = any>(x: T): T {\n  return x;\n}\nfunction main(): number {\n  return bad(1);\n}\n";
    assert_eq!(
        located(source),
        [(
            "any".to_string(),
            "The type 'any' is excluded from this language profile.".to_string()
        )]
    );
    // A default of an alias outside the subset is its refusal; a default
    // in error is the checker's error alone (the walk stops at it), on a
    // function and an arrow function.
    let source = "type R = symbol;\nfunction f<T = R>(x: number): number {\n  return x;\n}\nfunction main(): number {\n  return f(1);\n}\n";
    assert_eq!(
        located(source),
        [("symbol".to_string(), not_lowered("the type `symbol`"))]
    );
    for source in [
        "function f<T = Missing>(x: number): number {\n  return x;\n}\n",
        "const h = <T = Missing,>(x: number): number => x;\n",
    ] {
        assert_eq!(
            located(source),
            [(
                "Missing".to_string(),
                "Cannot find name 'Missing'.".to_string()
            )],
            "{source}"
        );
    }
}

#[test]
fn a_predicate_of_this_outside_the_subset_is_its_types_refusal_once() {
    let _trusted = common::trusting_guards();
    // The asserted type is lowered as a parameter's predicate's is: a type
    // outside the subset is its refusal at the predicate, once, an
    // inheriting interface adding none; a method's is its declaration's.
    let symbol = not_lowered("the type `symbol`");
    for (source, at) in [
        (
            "interface B {\n  isS(): this is symbol;\n}\ninterface D extends B {\n  n: number;\n}\nfunction f(d: D): number {\n  return d.n;\n}\n",
            "this is symbol",
        ),
        (
            "function g(x: unknown): this is symbol {\n  return true;\n}\n",
            "this is symbol",
        ),
        (
            "function g(x: unknown): asserts this is symbol {}\n",
            "asserts this is symbol",
        ),
    ] {
        assert_eq!(
            located(source),
            [(at.to_string(), symbol.clone())],
            "{source}"
        );
    }
    // A class's method's predicate is refused at the predicate too (D-751
    // (9)), of `this` or of a parameter.
    for (source, at, construct) in [
        (
            "class A {\n  isS(): this is symbol {\n    return true;\n  }\n}\n",
            "this is symbol",
            "the type `symbol`",
        ),
        (
            "class A {\n  isS(x: unknown): x is symbol {\n    return true;\n  }\n}\n",
            "x is symbol",
            "the type `symbol`",
        ),
    ] {
        assert_eq!(
            located(source),
            [(at.to_string(), not_lowered(construct))],
            "{source}"
        );
    }
    // An intersection with the class lowers, inside its own body (I-648) and
    // outside.
    lowered(
        "class Opt {\n  v: number | undefined = 1;\n  isSome(): this is Opt & { v: number } {\n    return this.v !== undefined;\n  }\n}\n",
    );
    lowered(
        "class Opt {\n  v: number | undefined = 1;\n}\nfunction isSome(o: Opt): o is Opt & { v: number } {\n  return o.v !== undefined;\n}\nfunction main(): number {\n  const o = new Opt();\n  return isSome(o) ? o.v + 1 : 0;\n}\n",
    );
}
