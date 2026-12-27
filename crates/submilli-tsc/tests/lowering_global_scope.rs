//! Calls into the global scope through the API (INT-014, D-177): what a
//! script reaches in the runtime's declarations lowers to the dispatch
//! kinds the back end reads, with the declarations' mangled names and
//! interfaces, the arguments spliced and packed, the interfaces' runtime
//! tests and the shapes; a script's generic functions and their calls; a
//! member through a type parameter's bound. Every construct beside them is
//! one STC0025 error at the construct. The parity crate runs such trees
//! through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering.rs`, `tests/limits.rs`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::collections::BTreeMap;

use common::{runtime, with_runtime_note};
use common::{typecheck_checked, typecheck_to_typed_ast};
use submilli_front_end::compiler_error::CompilerFailure;
use submilli_front_end::narrowing::{BindingId, ReferencePath};
use submilli_front_end::typed_ast::{
    FieldNarrowingTest, GenericArgument, Intrinsic, TypedArrayElement, TypedExpr, TypedExprKind,
    TypedStmtKind,
};
use submilli_front_end::types::LiteralF64;
use submilli_front_end::{
    DefaultValue, Diagnostic, Dispatch, ExprId, FileId, GenericParameters, MangledName, Member,
    MethodSig, PackageDeclaration, Param, PropertySig, Severity, Shape, Span, Type, TypeKind,
    TypePredicate, TypeSymbol, TypedAst, ValueKind, ValueSymbol,
};
use submilli_tsc::Features;
use submilli_tsc::SyntaxTree;
use submilli_tsc::typechecker::infer::infer_with_features;

const FILE: FileId = FileId(4);

const HELP: &str = "the program type checks, but it cannot be compiled to run until the lowering supports this construct";

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The typed AST of `source`, which writes a method at each of `writes`
/// (row `method-slot-write`'s error, STC0078, O-192, PRF-024, D-949) and
/// must lower with no other diagnostic, as without it (D-235).
fn lowered_writing_methods(source: &str, writes: &[&str]) -> TypedAst {
    let (typed_ast, others) = common::typecheck_writing_methods(source, FILE, writes);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    typed_ast
}

/// The typed AST of `source`, which writes through a union at each of
/// `writes` (row `union-member-write`'s error, STC0075, PRF-021, D-935)
/// and must lower with no other diagnostic (D-235).
fn lowered_writing(source: &str, writes: &[&str]) -> TypedAst {
    let (typed_ast, others) = common::typecheck_writing_through_unions(source, FILE, writes);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    typed_ast
}

/// The diagnostics of `source`, which writes through a union at each of
/// `writes` (row `union-member-write`'s error, STC0075, PRF-021, D-935),
/// but those errors.
fn refused_writing(source: &str, writes: &[&str]) -> Vec<Diagnostic> {
    common::typecheck_writing_through_unions(source, FILE, writes).1
}

/// The diagnostics of `source`, which must not compile: an error among
/// them, with the whole tree (INT-026).
fn refused(source: &str) -> Vec<Diagnostic> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.severity == submilli_front_end::Severity::Error),
        "{source}"
    );
    diagnostics
}

/// The messages of `source`'s diagnostics, each with its notes' texts.
fn with_notes(source: &str) -> Vec<(String, Vec<String>)> {
    refused(source)
        .into_iter()
        .map(|diagnostic| {
            (
                diagnostic.message,
                diagnostic.notes.into_iter().map(|(_, note)| note).collect(),
            )
        })
        .collect()
}

/// The pin's `error` under a `// @ts-ignore`, which hides nothing (row
/// `suppression-directives`): its note at the directive, and the
/// directive's warning.
fn under_a_directive(error: &str) -> Vec<(String, Vec<String>)> {
    vec![
        (
            error.to_string(),
            vec!["this suppression directive does not hide the error in Submilli".to_string()],
        ),
        (
            "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
                .to_string(),
            Vec::new(),
        ),
    ]
}

/// The STC0025 error of `construct` at the first `needle` of `source`.
fn not_lowered(source: &str, needle: &str, construct: &str) -> Diagnostic {
    let start = u32::try_from(source.find(needle).expect(needle)).unwrap();
    let end = start + u32::try_from(needle.len()).unwrap();
    Diagnostic {
        severity: Severity::Error,
        span: Span::new(FILE, start, end).unwrap(),
        message: format!("this compiler cannot lower {construct} to the runtime's typed AST yet"),
        help: vec![HELP.to_string()],
        notes: Vec::new(),
    }
}

/// The span of the first `needle` of `source`.
fn span_of(source: &str, needle: &str) -> Span {
    let start = u32::try_from(source.find(needle).expect(needle)).unwrap();
    Span::new(FILE, start, start + u32::try_from(needle.len()).unwrap()).unwrap()
}

/// How [`member_label`] names a call signature.
const CALL: &str = "(call signature)";

/// The name of a call's member, or [`CALL`].
fn member_label(member: &Member) -> &str {
    match member {
        Member::Named(name) => &name.name,
        Member::CallSignature(_) => CALL,
        Member::ConstructSignature(_) => "(construct signature)",
    }
}

fn prelude(name: &str) -> MangledName {
    submilli_front_end::mangle::prelude(name)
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

/// The expression `id` of `typed_ast`.
fn at(typed_ast: &TypedAst, id: ExprId) -> &TypedExpr {
    typed_ast.try_expr(id).unwrap()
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

fn console_type() -> Type {
    Type::InterfaceRef {
        mangled: prelude("Console"),
        package: submilli_front_end::Package::prelude(),
        name: "Console".to_string(),
        args: Vec::new(),
    }
}

fn array_of(element: Type) -> Type {
    Type::Array(Box::new(element))
}

// ---------------------------------------------------------------------
// Methods, rest arguments and defaults
// ---------------------------------------------------------------------

#[test]
fn date_utc_is_a_method_call_of_the_preludes_date() {
    // INT-155 (D-1003): the tree upstream's own test writes for it, the
    // omitted fields their defaults for no argument; an `undefined` is an
    // argument.
    for (call, expected) in [
        (
            "Date.UTC(2026, 3)",
            [2026.0, 3.0, 1.0, 0.0, 0.0, 0.0, 0.0].map(TypedExprKind::Number),
        ),
        (
            "Date[\"UTC\"](2026, undefined, 1, 2, 3, 4, 5)",
            [
                TypedExprKind::Number(2026.0),
                TypedExprKind::Undefined,
                TypedExprKind::Number(1.0),
                TypedExprKind::Number(2.0),
                TypedExprKind::Number(3.0),
                TypedExprKind::Number(4.0),
                TypedExprKind::Number(5.0),
            ],
        ),
    ] {
        let source = format!("function main(): number {{\n  return {call};\n}}\n");
        let typed_ast = lowered(&source);
        let (receiver, iface, args, ty) = only(&typed_ast, |expr| match &expr.kind {
            TypedExprKind::MethodCall {
                receiver,
                iface,
                member: Member::Named(name),
                args,
                type_predicate: None,
                ..
            } if name.name == "UTC" => Some((*receiver, iface, args, &expr.ty)),
            _ => None,
        });
        assert_eq!((iface, ty), (&prelude("DateConstructor"), &Type::Number));
        let receiver = at(&typed_ast, receiver);
        assert!(
            matches!(&receiver.kind, TypedExprKind::GlobalRef { mangled, .. } if *mangled == prelude("Date")),
            "{receiver:?}"
        );
        let passed: Vec<TypedExprKind> = args
            .iter()
            .map(|arg| at(&typed_ast, *arg).kind.clone())
            .collect();
        assert_eq!(passed, expected, "{call}");
    }
}

#[test]
fn console_log_is_a_method_call_of_the_declaring_interface_with_its_arguments_packed() {
    let source = "function main(): number {\n  console.log(\"a\", 1);\n  return 0;\n}\n";
    let typed_ast = lowered(source);
    let (receiver, iface, name, args) = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::MethodCall {
            receiver,
            iface,
            member: Member::Named(name),
            args,
            type_predicate: None,
            ..
        } => Some((*receiver, iface, name, args)),
        _ => None,
    });
    assert_eq!(*iface, prelude("Console"));
    assert_eq!(
        (name.name.as_str(), name.span),
        ("log", span_of(source, "log"))
    );
    // The receiver is the prelude's value, of its interface.
    let receiver = at(&typed_ast, receiver);
    assert_eq!(
        receiver.kind,
        TypedExprKind::GlobalRef {
            mangled: prelude("console"),
            name: submilli_front_end::Ident {
                name: "console".to_string(),
                span: span_of(source, "console"),
            },
        }
    );
    assert_eq!(receiver.ty, console_type());
    // One argument per parameter: the rest parameter's array, of the
    // call's span, holding the written arguments in order.
    let call_span = span_of(source, "console.log(\"a\", 1)");
    let [packed] = args.as_slice() else {
        panic!("{args:?}");
    };
    let packed = at(&typed_ast, *packed);
    assert_eq!(
        (&packed.ty, packed.span),
        (&array_of(Type::Unknown), call_span)
    );
    let TypedExprKind::ArrayLiteral {
        elements,
        element_ty: Type::Unknown,
    } = &packed.kind
    else {
        panic!("{packed:?}");
    };
    let written: Vec<ExprId> = elements
        .iter()
        .map(|element| match element {
            TypedArrayElement::Value(id) => *id,
            TypedArrayElement::Spread(id) => panic!("a spread of {id:?}"),
        })
        .collect();
    let kinds: Vec<&TypedExprKind> = written.iter().map(|id| &at(&typed_ast, *id).kind).collect();
    assert_eq!(
        kinds,
        [
            &TypedExprKind::String("a".to_string()),
            &TypedExprKind::Number(1.0)
        ]
    );
    // The written arguments are the call's authored ones.
    let written: Vec<TypedArrayElement> = written
        .iter()
        .copied()
        .map(TypedArrayElement::Value)
        .collect();
    assert_eq!(
        typed_ast.authored_call_arguments(call_span),
        Some(written.as_slice())
    );
    // The array's shape, and nothing else.
    assert_eq!(typed_ast.shapes, [Shape::Array(Box::new(Type::Unknown))]);
}

#[test]
fn the_interface_of_a_value_has_its_runtime_test() {
    let typed_ast = lowered("function main(): number {\n  console.log();\n  return 0;\n}\n");
    let log = Type::Function {
        generics: GenericParameters::default(),
        params: vec![array_of(Type::Unknown)],
        optional: 0,
        ret: Box::new(Type::Void),
        predicate: None,
        has_rest: true,
    };
    let Some(FieldNarrowingTest::Interface(test)) =
        typed_ast.runtime_type_tests.get(&console_type())
    else {
        panic!("{:#?}", typed_ast.runtime_type_tests);
    };
    assert_eq!(test.index, None);
    assert_eq!(
        test.members.keys().collect::<Vec<_>>(),
        ["log"],
        "{test:#?}"
    );
    let member = &test.members["log"];
    assert_eq!(
        (&member.ty, member.optional, member.readonly, member.method),
        (&log, false, true, true)
    );
    assert_eq!(test.methods.iter().collect::<Vec<_>>(), ["log"]);
    assert!(test.non_shape_carriers.is_empty());
    // `Console` is dispatched through a vtable since SUB-2582 (INT-123):
    // an object of the script's may be one, as `console` is.
    assert!(test.shape_allowed && !test.nullable && !test.undefined);
    // The tests of what the interface's members hold: a function is
    // tested as one, an array of `unknown` structurally.
    for held in [log, array_of(Type::Unknown), Type::Unknown, Type::Void] {
        assert_eq!(
            typed_ast.runtime_type_tests.get(&held),
            Some(&FieldNarrowingTest::Shape(held.clone())),
            "{held:?}"
        );
    }
}

#[test]
fn a_built_in_class_beside_its_value_is_a_classs_instance_in_unions_and_at_bounds() {
    // `RegExp`, `TextEncoder` and the `Temporal` types render as an
    // interface beside a `declare var` (D-703); their values are still the
    // contract's classes' instances: a method of a union of one and a
    // script interface is dispatched by the class (parity 871).
    for (parameter, read) in [
        ("RegExp | { test(s: string): boolean }", "u.test(\"a\")"),
        (
            "TextEncoder | { encode(s: string): Uint8Array }",
            "u.encode(\"a\")",
        ),
        (
            "Temporal.PlainDate | { toString(): string }",
            "u.toString()",
        ),
        ("Temporal.Duration | Temporal.Instant", "u.toJSON()"),
    ] {
        lowered(&format!(
            "function f(u: {parameter}): unknown {{\n  return {read};\n}}\n"
        ));
    }
    // An accessor off a value of a type parameter whose bound is a
    // built-in class: the `FieldAccess` of the bound's class, which the
    // validator reads (no internal failure), read and written; in a program
    // with errors too, with the checker's diagnostic alone (INT-026).
    for body in [
        "function f<T extends Map<string, number>>(t: T): number {\n  return t.size;\n}\n",
        "function f<T extends RegExp>(t: T): string {\n  t.lastIndex = 1;\n  t.lastIndex++;\n  t.lastIndex += 2;\n  return t.source;\n}\n",
        "function f<T extends Temporal.PlainDate>(t: T): number {\n  return t.year;\n}\n",
        "class W<M extends Set<number>> {\n  constructor(public m: M) {}\n  n(): number {\n    return this.m.size;\n  }\n}\n",
    ] {
        lowered(body);
        let with_error = format!("{body}const wrong: number = \"s\";\n");
        let (_, diagnostics) = typecheck_to_typed_ast(&with_error, FILE);
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.message.as_str())
                .collect::<Vec<_>>(),
            ["Type 'string' is not assignable to type 'number'."],
            "{with_error}"
        );
    }
}

#[test]
fn an_identity_test_of_two_temporal_values_is_the_contracts_equality_of_the_objects() {
    // `a === b` of two `Temporal` objects is JavaScript's identity: two
    // objects `from` one text are two objects (`false`). The lowering
    // writes TypeScript's meaning, the contract's `Eq` of the two values,
    // as it does of two instances of a script's class; the pinned back end
    // compares a `Temporal` object by its value (row `temporal-identity`,
    // I-592, an upstream defect).
    let typed_ast = lowered(
        "function f(a: Temporal.PlainDate, b: Temporal.PlainDate): boolean {\n  return a === b;\n}\n",
    );
    let compared = (0..typed_ast.exprs_len())
        .filter_map(|index| {
            typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .ok()
        })
        .filter_map(|expression| match &expression.kind {
            TypedExprKind::Binary {
                op: submilli_front_end::BinOp::Eq,
                lhs,
                rhs,
            } => Some(
                [*lhs, *rhs].map(|id| match &typed_ast.try_expr(id).unwrap().ty {
                    Type::ClassRef { name, .. } => name.clone(),
                    other => format!("{other:?}"),
                }),
            ),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(compared, [["Temporal.PlainDate", "Temporal.PlainDate"]]);
}

#[test]
fn a_script_interface_extending_a_read_only_collection_extends_the_preludes_alias() {
    // `interface RM extends ReadonlyMap<string, number>` extends the
    // prelude's alias of the class's read-only view, as TypeScript reads it
    // (`ReadonlyMap<K, V> = Readonly<Map<K, V>>` since SUB-489); the pinned
    // back end's codegen fails on that base (row `readonly-class-base`,
    // I-595, an upstream defect), where it runs a base of the class itself.
    let typed_ast = lowered(
        "interface RM extends ReadonlyMap<string, number> {\n  extra?: number;\n}\nfunction f(m: RM): number {\n  return m.size + (m.extra ?? 0);\n}\n",
    );
    let extends = typed_ast
        .types
        .iter()
        .find_map(|declaration| match declaration {
            submilli_front_end::typed_ast::TypedTypeDecl::Interface(interface)
                if interface.name.name == "RM" =>
            {
                Some(interface.extends.clone())
            }
            _ => None,
        })
        .expect("the interface `RM`");
    let [Type::Alias { name, ty, .. }] = extends.as_slice() else {
        panic!("{extends:#?}");
    };
    assert_eq!(name, "ReadonlyMap");
    assert!(
        matches!(&**ty, Type::Readonly(inner) if matches!(&**inner, Type::ClassRef { name, .. } if name == "Map")),
        "{ty:#?}"
    );
}

#[test]
fn an_alias_or_a_read_only_view_of_a_built_in_class_in_a_union_is_the_classs_instance() {
    // A union's value of an alias of a built-in class (`type Q = Map<…>`)
    // or of its read-only view (`ReadonlySet<T>`, which the internal file
    // declares as an interface) is the class's instance: tested by the
    // class (`tested_class` under the alias's label), and grouped with the
    // class's other values (`class_of_symbol`, `instance_of_view`), at the
    // same type arguments or at others (parity 873).
    for (parameter, read) in [
        ("Q | { size: number }", "u.size"),
        ("Q | Set<string>", "u.size"),
        ("Q | { size: number }", "u[\"size\"]"),
        ("Q | Set<string>", "Number(u.has(\"a\"))"),
        ("ReadonlySet<number> | Set<number>", "u.size"),
        (
            "ReadonlyMap<string, number> | Map<string, number>",
            "u.get(\"a\") ?? 0",
        ),
        (
            "ReadonlyMap<string, number> | Map<string, string>",
            "u.size",
        ),
        ("ReadonlySet<number> | ReadonlySet<string>", "u.size"),
    ] {
        lowered(&format!(
            "type Q = Map<string, string>;\nfunction f(u: {parameter}): number {{\n  return {read};\n}}\n"
        ));
    }
    // A bound of such a union, read by a key of one name.
    lowered(
        "function f<T extends ReadonlySet<number> | Set<number>>(m: T): number {\n  const s = \"size\" as const;\n  return m.size + m[s];\n}\n",
    );
    // A view of another collection is no view of the class (the guard's
    // other edge): `ReadonlyArray` beside a `Set` is told apart by its kind.
    lowered(
        "function f(u: ReadonlyArray<number> | Set<number>): number {\n  let n = 0;\n  u.forEach((x: number) => {\n    n += x;\n  });\n  return n;\n}\n",
    );
}

/// The number of `InstanceOf` tests in `typed_ast`.
fn instance_tests(typed_ast: &TypedAst) -> usize {
    (0..typed_ast.exprs_len())
        .filter_map(|index| {
            typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .ok()
        })
        .filter(|expression| matches!(expression.kind, TypedExprKind::InstanceOf { .. }))
        .count()
}

#[test]
fn a_type_parameters_value_beside_its_bounds_class_is_the_classs_instance() {
    // A union of a type parameter's value whose bound is a class's
    // instance and the class (`T | Set<string>` of a `T extends
    // Set<number>`): one group of the class, its values viewed as the
    // class's instance at the bound (`bound_instance`), read, written,
    // destructured, keyed and through `?.` (parity 876); a script class's
    // too. In a program with errors, the checker's diagnostic alone.
    // (PRF-021, D-935: each write through the union is row
    // `union-member-write`'s error, listed beside its body.)
    for (body, writes) in [
        (
            "function g<T extends Set<number>>(m: T | Set<string>): number {\n  return m.size;\n}\n",
            &[][..],
        ),
        (
            "function g<T extends Set<number>>(m: T | Set<number>): number {\n  const { size } = m;\n  return size + (m?.size ?? -1) + m[\"size\"];\n}\n",
            &[][..],
        ),
        (
            "function g<T extends ReadonlySet<number>>(m: T | Set<number>): boolean {\n  return m.has(1);\n}\n",
            &[][..],
        ),
        (
            "function g<T extends RegExp>(m: T | RegExp): number {\n  m.lastIndex = 3;\n  m.lastIndex += 1;\n  return m.lastIndex;\n}\n",
            &["m.lastIndex", "m.lastIndex"][..],
        ),
        (
            "function g<T extends Temporal.Duration>(d: T | Temporal.Duration): number {\n  return d.hours;\n}\n",
            &[][..],
        ),
        (
            "class D {\n  size = 5;\n}\nfunction g<T extends D>(m: T | D): number {\n  return m.size;\n}\n",
            &[][..],
        ),
        (
            "class B<X> {\n  n = 0;\n}\nfunction g<T extends B<number>>(m: T | B<string>): number {\n  m.n = 2;\n  return m.n;\n}\n",
            &["m.n"][..],
        ),
        // Beside an object type: the class's group, told apart from the
        // objects by `instanceof` (at the base one read by name).
        (
            "function g<T extends Set<number>>(m: T | { size: number }): number {\n  return m.size;\n}\n",
            &[][..],
        ),
    ] {
        lowered_writing(body, writes);
        let with_error = format!("{body}const wrong: number = \"s\";\n");
        let (_, diagnostics) = common::typecheck_writing_through_unions(&with_error, FILE, writes);
        assert_eq!(
            diagnostics
                .iter()
                .map(|diagnostic| diagnostic.message.as_str())
                .collect::<Vec<_>>(),
            ["Type 'string' is not assignable to type 'number'."],
            "{with_error}"
        );
    }
    // A bound that is no class's instance (an object type) is no class's
    // group (the guard's other edge): the values are read by name, with no
    // test of a class; a bound of a union of classes is its members'
    // values (`values_of`), each class's group (the `Set`s one, tested;
    // the `Map`s the rest).
    let typed_ast = lowered(
        "function g<T extends { size: number }>(m: T | { size: number }): number {\n  return m.size;\n}\n",
    );
    assert_eq!(instance_tests(&typed_ast), 0);
    let typed_ast = lowered(
        "function g<T extends Set<number> | Map<string, number>>(m: T | Set<string>): number {\n  return m.size;\n}\n",
    );
    assert_eq!(instance_tests(&typed_ast), 1);
    // A bound of one class: its values are told apart from the objects by
    // the class's test.
    let typed_ast = lowered(
        "function g<T extends Set<number>>(m: T | { size: number }): number {\n  return m.size;\n}\n",
    );
    assert_eq!(instance_tests(&typed_ast), 1);
}

#[test]
fn a_key_of_several_names_off_a_type_parameters_value_beside_its_bounds_class_reads_each_name() {
    // A union whose generic members are type parameters bounded by a
    // class's instance is no generic element receiver
    // (`generic_only_through_class_bounds`): an element by a key of several
    // names reads each name's member, dispatched by the class (parity 877).
    for body in [
        "function g<T extends Set<number>>(m: T | Set<string>, k: \"size\" | \"has\"): string {\n  return typeof m[k];\n}\n",
        "function g<T extends Map<string, number>>(m: T | Map<string, string>, k: \"size\" | \"get\"): number {\n  return m[k] ? 1 : 0;\n}\n",
        "class D {\n  size = 1;\n  g = 2;\n}\nfunction g<T extends D>(m: T | D, k: \"size\" | \"g\"): number {\n  return m[k];\n}\n",
    ] {
        lowered(body);
    }
    // Its write is a planned refusal (I-597, owner INT-098), not an
    // internal failure; it writes through the union `T | D` (PRF-021,
    // D-935: row `union-member-write`'s error beside it).
    let source = "class D {\n  size = 1;\n  g = 2;\n}\nfunction g<T extends D>(m: T | D, k: \"size\" | \"g\"): number {\n  m[k] = 7;\n  return m.g;\n}\n";
    let expected = not_lowered(source, "m[k]", "the element `m[k]` of a union of types");
    assert_eq!(refused_writing(source, &["m[k]"]), [expected], "{source}");
    // A type parameter of another bound beside a class keeps the union a
    // generic receiver (the guard's other edge), whose class's values the
    // tree reads by name in no way: refused (`lower_generic_receiver`), not
    // an internal failure; beside an interface it is read by name.
    let source = "function g<T extends { size: number; has: number }>(m: T | Set<string>, k: \"size\" | \"has\"): string {\n  return typeof m[k];\n}\n";
    let expected = not_lowered(source, "m[k]", "the element `m[k]` of a union of types");
    assert_eq!(refused(source), [expected], "{source}");
    // So is its write (`lower_written_generic_element`'s guard, a script
    // class's instance beside the type parameter, whose element the
    // validator reads in no way): by `=`, a compound assignment and a
    // destructuring assignment's targets (I-600; an internal failure at
    // the base). (PRF-021, D-935: each writes through the union `T | D`,
    // row `union-member-write`'s error beside it.)
    for write in [
        "m[k] = 5;",
        "m[k] += 5;",
        "({ a: m[k] } = o);",
        "[m[k]] = [1];",
    ] {
        let source = format!(
            "class D {{\n  a = 1;\n  b = 2;\n}}\nfunction f<T extends {{ a: number; b: number }}>(m: T | D, k: \"a\" | \"b\", o: {{ a: number }}): void {{\n  {write}\n}}\n"
        );
        let expected = not_lowered(&source, "m[k]", "the element `m[k]` of a union of types");
        assert_eq!(refused_writing(&source, &["m[k]"]), [expected], "{source}");
    }
    // A lone type parameter of that bound writes by the key's name.
    lowered(
        "function f<T extends { a: number; b: number }>(m: T, k: \"a\" | \"b\"): void {\n  m[k] = 5;\n  m[k] += 5;\n}\n",
    );
    lowered(
        "interface S {\n  size: number;\n  has(x: string): boolean;\n}\nfunction g<T extends { size: number; has: number }>(m: T | S, k: \"size\" | \"has\"): string {\n  return typeof m[k];\n}\n",
    );
    // A pattern's computed key takes the same criterion
    // (`reads_generic_element_by_name`): refused in a declaration and in a
    // destructuring assignment, as the element is, not an internal failure;
    // and the union of two type parameters of object bounds, read by name,
    // lowers (with a lone one; the union's run is I-601's).
    let refusal = "a computed key of the type `\"has\" | \"size\"` in a pattern of a value of the type `T | Set<string>`";
    for (source, at) in [
        (
            "function g<T extends { size: number; has: number }>(m: T | Set<string>, k: \"size\" | \"has\"): string {\n  const { [k]: v } = m;\n  return typeof v;\n}\n",
            "[k]",
        ),
        (
            "function g<T extends { size: number; has: number }>(m: T | Set<string>, k: \"size\" | \"has\"): string {\n  let v: unknown;\n  ({ [k]: v } = m);\n  return typeof v;\n}\n",
            "[k]",
        ),
    ] {
        let expected = not_lowered(source, at, refusal);
        assert_eq!(refused(source), [expected], "{source}");
    }
    for parameters in [
        "<T extends { size: number; has: number }>(m: T",
        "<T extends { size: number; has: number }, U extends { size: number; has: number }>(m: T | U",
    ] {
        lowered(&format!(
            "function g{parameters}, k: \"size\" | \"has\"): string {{\n  const {{ [k]: v }} = m;\n  return typeof v;\n}}\n"
        ));
    }
}

#[test]
fn a_computed_key_off_a_generic_intersection_with_a_built_in_class_reads_the_classs_members() {
    // The tree holds `T & RegExp` as the class's instance, which the
    // validator reads by name only at a generic element
    // (`validate::element_indexing`): a pattern's computed key of several
    // names reads each name's member off the class (`member_key_read`), as
    // the element `m[k]` does, for a built-in class and a script's (parity
    // 878).
    for (parameter, keys) in [
        ("T & RegExp", "\"lastIndex\" | \"source\""),
        ("T & D", "\"size\" | \"tag\""),
    ] {
        lowered(&format!(
            "class D {{\n  size = 1;\n  tag = \"d\";\n}}\nfunction f<T>(m: {parameter}, k: {keys}): string {{\n  const {{ [k]: v }} = m;\n  return typeof v;\n}}\n"
        ));
    }
    // A key naming a method keeps the class's method as a value: refused
    // as a script class's method in a pattern is (D-433, owner EXT-001),
    // in every pattern's form, not an internal failure (round 5).
    let refusal = "the read of `has` in a pattern, of a value of the type `T & Set<number>`";
    for (pattern, at) in [
        ("const { [k]: v } = m;", "[k]: v"),
        ("let v: unknown;\n  ({ [k]: v } = m);", "[k]: v"),
        ("const { size: s, [k]: v } = m;", "[k]: v"),
        ("const { [k]: v = 3 } = m;", "[k]: v = 3"),
        ("const g = () => m;\n  const { [k]: v } = g();", "[k]: v"),
        ("for (const { [k]: v } of [m]) {\n    v;\n  }", "[k]: v"),
    ] {
        let source = format!(
            "function f<T>(m: T & Set<number>, k: \"size\" | \"has\"): void {{\n  {pattern}\n}}\n"
        );
        let expected = not_lowered(&source, at, refusal);
        assert_eq!(refused(&source), [expected], "{source}");
    }
    let source = "function f<T>(k: \"size\" | \"has\", { [k]: v }: T & Set<number>): string {\n  return typeof v;\n}\n";
    let expected = not_lowered(source, "[k]: v", refusal);
    assert_eq!(refused(source), [expected], "{source}");
}

#[test]
fn a_key_of_a_type_parameter_off_a_built_in_class_rendered_as_an_interface_reads_its_member() {
    // `is_class_value` reads a built-in class whatever its symbol's flags
    // (`class_of_symbol`): `RegExp` and `Temporal.Duration`, interfaces
    // beside their values (D-703), and the read-only views take the
    // class-generic-key route as `Set` does (row `class-generic-key`,
    // parity 880; refused at round 6's candidate, lowered at the base).
    for (parameter, key) in [
        ("RegExp", "\"lastIndex\""),
        ("Temporal.Duration", "\"years\""),
        ("ReadonlySet<number>", "\"size\""),
        ("ReadonlyMap<string, number>", "\"size\""),
        ("Set<number>", "\"size\""),
    ] {
        lowered(&format!(
            "function f<K extends {key}>(r: {parameter}, k: K): unknown {{\n  return r[k];\n}}\n"
        ));
    }
    // A key naming a method keeps JavaScript's unbound method: refused as
    // a class's method read as a value is (D-433, owner EXT-001, with its
    // note), named by the class (a view by the class it views; round 7:
    // `method_a_generic_key_names` reads the class by `class_of_symbol`).
    for (parameter, key, class, method) in [
        ("RegExp", "\"test\"", "RegExp", "test"),
        ("RegExp", "\"exec\" | \"lastIndex\"", "RegExp", "exec"),
        ("ReadonlySet<number>", "\"has\"", "Set", "has"),
        ("ReadonlyMap<string, number>", "\"get\"", "Map", "get"),
        ("TextEncoder", "\"encode\"", "TextEncoder", "encode"),
        ("Temporal.Duration", "\"add\"", "Temporal.Duration", "add"),
    ] {
        let source = format!(
            "function f<K extends {key}>(r: {parameter}, k: K): unknown {{\n  const g = r[k];\n  return g;\n}}\n"
        );
        let diagnostics = refused(&source);
        let [diagnostic] = diagnostics.as_slice() else {
            panic!("{source}\n{diagnostics:#?}");
        };
        assert_eq!(
            diagnostic.message,
            format!(
                "this compiler cannot lower the method `{method}` of the class `{class}` read as a value to the runtime's typed AST yet"
            ),
            "{source}"
        );
        assert_eq!(diagnostic.span, span_of(&source, "r[k]"), "{source}");
        assert!(!diagnostic.notes.is_empty(), "{source}");
    }
    // Called at once (with `!` too) or only tested, it is no value kept:
    // lowered (D-353, D-706).
    for body in [
        "return r[k](\"a\");",
        "return r[k]!(\"a\");",
        "return typeof r[k] === \"function\";",
    ] {
        lowered(&format!(
            "function f<K extends \"test\">(r: RegExp, k: K): boolean {{\n  {body}\n}}\n"
        ));
    }
    lowered(
        "function f<K extends \"has\">(r: ReadonlySet<number>, k: K): boolean {\n  return r[k](1);\n}\n",
    );
}

#[test]
fn a_write_of_a_built_in_classs_method_is_the_fields_write() {
    // TypeScript lets a method be written (`r.test = f`), JavaScript's own
    // property over the prototype's; the tree writes it as a script
    // class's (CD-022 (2)), and the pinned back end throws ("Cannot assign
    // to the method"): an upstream defect, I-603, row
    // `builtin-class-method-write`. Each writes a method: row
    // `method-slot-write`'s error (O-192, PRF-024), beside which it lowers
    // as without it.
    for (source, writes) in [
        (
            "function f(r: RegExp): void {\n  r.test = () => true;\n}\n",
            ["r.test"],
        ),
        (
            "function f(s: Set<number>): void {\n  s.has = () => true;\n}\n",
            ["s.has"],
        ),
        (
            "function f<K extends \"has\">(s: Set<number>, k: K, h: Set<number>[\"has\"]): void {\n  s[k] = h;\n}\n",
            ["s[k]"],
        ),
    ] {
        lowered_writing_methods(source, &writes);
    }
}

#[test]
fn a_this_narrowed_to_a_built_in_class_of_no_type_parameters_is_its_instance() {
    let _trusted = common::trusting_guards();
    // A `this` a type guard narrows to `RegExp`, `TextEncoder` or a
    // `Temporal` type (no reference: no type arguments, `constraint_view`
    // views it as it is) is the class's instance in the branch no value
    // reaches (`unreached_parts`); a panic of the checker's
    // `type_arguments_of` at round 8's candidate. A generic class's part
    // (`Set<number>`) keeps its view (the other edge).
    for (guarded, read) in [
        ("RegExp", "this.test(\"a\") ? 1 : 0"),
        ("RegExp", "this.lastIndex"),
        ("Temporal.Duration", "this.years"),
        ("TextEncoder", "this.encode(\"a\").length"),
        ("Set<number>", "this.size"),
    ] {
        lowered(&format!(
            "function is(x: unknown): x is {guarded} {{\n  return typeof x === \"object\";\n}}\nclass C {{\n  n = 1;\n  m(): number {{\n    if (is(this)) {{\n      return {read};\n    }}\n    return this.n;\n  }}\n}}\n"
        ));
    }
    lowered(
        "class C {\n  n = 1;\n  isR(): this is RegExp {\n    return false;\n  }\n  m(): number {\n    if (this.isR()) {\n      const t = this;\n      return t.lastIndex;\n    }\n    return this.n;\n  }\n}\n",
    );
    // A read-only view is viewed as the class's instance it views
    // (`instance_of_view` in `unreached_parts`), and an alias's labels are
    // peeled to the class's instance (`lower_checked_view`): a checked use
    // of each (`this[k]`, a key of the class's field and the script
    // class's) is the view the validator reads, not an internal failure
    // (round 9; refused at the base); a script's generic class under an
    // alias too (an internal failure at the base).
    for (prelude, guarded) in [
        ("", "ReadonlySet<number>"),
        ("", "ReadonlyMap<string, number>"),
        ("type Q = Set<number>;\n", "Q"),
        ("type Q<T> = Set<T>;\n", "Q<number>"),
        ("type Q = ReadonlySet<number>;\n", "Q"),
        (
            "class G<T> {\n  size = 1;\n  v?: T;\n}\ntype Q = G<number>;\n",
            "Q",
        ),
    ] {
        lowered(&format!(
            "{prelude}function is(x: unknown): x is {guarded} {{\n  return false;\n}}\nclass C {{\n  n = 1;\n  m(k: \"size\" | \"n\"): unknown {{\n    if (is(this)) {{\n      return [this[k], this.size, this[k] ?? 1];\n    }}\n    return 0;\n  }}\n}}\n"
        ));
    }
}

#[test]
fn a_write_by_a_key_of_several_names_off_a_type_parameter_bounded_by_a_built_in_class_is_each_members()
 {
    // `note_class_field` notes the class the validator's `field_of` reads
    // (`field_classes`: of a type parameter's value refined by its bound's
    // class), so the write by each name of the key is the class's field's
    // (an internal failure, "a field read names no property of its
    // receiver's class", at round 8's candidate; the base refused it).
    for (bound, keys, value) in [
        (
            "Set<number>",
            "\"has\" | \"delete\"",
            "Set<number>[\"has\"] & Set<number>[\"delete\"]",
        ),
        (
            "RegExp",
            "\"lastIndex\" | \"test\"",
            "RegExp[\"lastIndex\"] & RegExp[\"test\"]",
        ),
        (
            "ReadonlyMap<string, number>",
            "\"get\" | \"has\"",
            "ReadonlyMap<string, number>[\"get\"] & ReadonlyMap<string, number>[\"has\"]",
        ),
        (
            "Temporal.Duration",
            "\"add\" | \"subtract\"",
            "Temporal.Duration[\"add\"] & Temporal.Duration[\"subtract\"]",
        ),
    ] {
        // Each key names a method: row `method-slot-write`'s error at both
        // writes (O-192, PRF-024).
        lowered_writing_methods(
            &format!(
                "function f<T extends {bound}>(r: T, k: {keys}, h: {value}): void {{\n  r[k] = h;\n  [r[k]] = [h];\n}}\n"
            ),
            &["r[k]", "r[k]"],
        );
    }
    // A type parameter beside a script class of another bound reads no
    // field so (the other edge): refused, I-600; it writes through the
    // union `T | D` (PRF-021, D-935: row `union-member-write`'s error
    // beside it).
    let source = "class D {\n  a = 1;\n  b = 2;\n}\nfunction f<T extends { a: number; b: number }>(m: T | D, k: \"a\" | \"b\"): void {\n  m[k] = 5;\n}\n";
    let expected = not_lowered(source, "m[k]", "the element `m[k]` of a union of types");
    assert_eq!(refused_writing(source, &["m[k]"]), [expected], "{source}");
}

#[test]
fn consoles_log_beside_another_objects_method_is_called_by_name() {
    // `own_calls` reads a method by name off a union where each part holds
    // it as a value (`holds_methods_by_name`): `Console`'s `log` is a
    // closure of the built-in object since SUB-2582 (D-705), so beside a
    // script interface's method or a class's, the call is the field's.
    for (other, made) in [
        ("interface Logger { log(...a: unknown[]): void }", "Logger"),
        ("class Logger { log(...a: unknown[]): void {} }", "Logger"),
    ] {
        let source = format!(
            "{other}\nfunction f(u: Console | {made}): void {{\n  u.log(\"u\", 1, 2);\n  u.log?.(\"v\");\n}}\n"
        );
        lowered(&source);
    }
    // A built-in interface whose object's methods are the host's
    // (`Iterator`'s `next`) is no field to read so (the guard's other
    // edge): refused beside a script interface's method.
    let source = "interface Steps { next(): IteratorResult<number> }\nfunction f(u: Iterator<number> | Steps): unknown {\n  return u.next?.();\n}\n";
    refused(source);
}

#[test]
fn a_members_union_is_in_the_contracts_canonical_form() {
    // The prelude declares `BigInt(value: string | number)` with its union
    // in that order; a type is a key of the runtime tests, so a member's
    // type is rebuilt in the canonical form, as upstream's substitution of
    // an interface's type arguments rebuilds it. The call signature is no
    // member since SUB-1524: its types get no test of their own, as
    // upstream records tests of an interface's members and index values
    // only (`record_runtime_type_test_inner`).
    let declared = Type::Union(vec![Type::String, Type::Number]);
    let canonical = Type::union(vec![Type::String, Type::Number]);
    assert_ne!(declared, canonical);
    let runtime = runtime();
    let prelude_declaration = runtime
        .iter()
        .find(|declaration| declaration.package_name == "submilli:prelude")
        .unwrap();
    let TypeKind::Interface {
        call: Some(call), ..
    } = &prelude_declaration.types["BigIntConstructor"].kind
    else {
        panic!();
    };
    assert_eq!(call.params[0].ty, declared);
    let typed_ast = lowered("const big = BigInt;\n");
    let big = Type::InterfaceRef {
        mangled: prelude("BigIntConstructor"),
        package: submilli_front_end::Package::prelude(),
        name: "BigIntConstructor".to_string(),
        args: Vec::new(),
    };
    let Some(FieldNarrowingTest::Interface(test)) = typed_ast.runtime_type_tests.get(&big) else {
        panic!("{:#?}", typed_ast.runtime_type_tests);
    };
    // The call signature is the test's `call` (SUB-1524), no member.
    assert_eq!(
        test.methods.iter().map(String::as_str).collect::<Vec<_>>(),
        ["fromString"]
    );
    let Some(Type::Function { params, .. }) = &test.call else {
        panic!("{test:#?}");
    };
    assert_eq!(params.as_slice(), std::slice::from_ref(&canonical));
    assert!(!typed_ast.runtime_type_tests.contains_key(&canonical));
    assert!(!typed_ast.runtime_type_tests.contains_key(&declared));
}

#[test]
fn a_host_interface_is_carried_as_its_dispatch_says() {
    // A file's writer is the host's own value (`Dispatch::Direct`): its
    // carrier, and no object of its shape. A file's `Stat` is an object of
    // its shape (`Dispatch::VTable`).
    let source = "import { stat, writer } from \"submilli:fs\";\nconst out = writer(\"a.txt\");\nconst info = stat(\"a.txt\");\n";
    let typed_ast = lowered(source);
    let test_of = |name: &str| {
        let ty = Type::InterfaceRef {
            mangled: submilli_front_end::mangle::package_symbol("submilli:fs", name),
            package: submilli_front_end::Package("submilli:fs".to_string()),
            name: name.to_string(),
            args: Vec::new(),
        };
        match typed_ast.runtime_type_tests.get(&ty) {
            Some(FieldNarrowingTest::Interface(test)) => test.clone(),
            other => panic!("{name}: {other:?}"),
        }
    };
    let writer = test_of("FileWriter");
    assert_eq!(
        writer.non_shape_carriers.iter().collect::<Vec<_>>(),
        [&submilli_front_end::typed_ast::InterfaceCarrier::FsFileWriter]
    );
    assert!(!writer.shape_allowed);
    assert_eq!(
        writer
            .methods
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["close", "writeBytes", "writeLine"]
    );
    let stat = test_of("Stat");
    assert!(stat.non_shape_carriers.is_empty() && stat.shape_allowed);
    assert_eq!(
        stat.members.keys().map(String::as_str).collect::<Vec<_>>(),
        ["kind", "modifiedAt", "size"]
    );
    assert!(stat.methods.is_empty());
}

#[test]
fn console_log_off_a_type_parameters_value_beside_console_is_the_interfaces_method_call() {
    // `c.log` of a `C | Console` (`C extends Console`) is the interface's
    // `MethodCall`, the tree the base wrote; the pinned back end's codegen
    // registers no dispatch of `Console.log` for it since `Console` became
    // a vtable object (SUB-2582): an upstream defect, I-602, row
    // `console-union-dispatch`.
    let source = "function f<C extends Console>(c: C | Console): void {\n  c.log(\"a\");\n}\n";
    let typed_ast = lowered(source);
    let (iface, name) = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::MethodCall {
            iface,
            member: Member::Named(name),
            ..
        } => Some((iface, name)),
        _ => None,
    });
    assert_eq!(*iface, prelude("Console"));
    assert_eq!(name.name, "log");
}

#[test]
fn an_omitted_argument_is_its_parameters_default_and_the_written_ones_are_kept() {
    let source = "function main(): number {\n  const a = \"abc\".slice(1);\n  const b = \"abc\".slice(1, 2);\n  const c = (5).toString();\n  return 0;\n}\n";
    let typed_ast = lowered(source);
    let calls: Vec<(&str, Span, Vec<&TypedExpr>)> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::MethodCall { member, args, .. } => Some((
                member_label(member),
                expr.span,
                args.iter().map(|id| at(&typed_ast, *id)).collect(),
            )),
            _ => None,
        })
        .collect();
    let [
        (_, first, slice_from),
        (_, second, slice),
        (_, third, to_string),
    ] = calls.as_slice()
    else {
        panic!("{calls:#?}");
    };
    // `slice(1)`: the end is the parameter's default, a number of the
    // literal's own type, with the call's span.
    let [start, end] = slice_from.as_slice() else {
        panic!("{slice_from:#?}");
    };
    assert_eq!(start.kind, TypedExprKind::Number(1.0));
    assert_eq!(
        (&end.kind, &end.ty, end.span),
        (
            &TypedExprKind::Number(f64::INFINITY),
            &Type::Number,
            span_of(source, "\"abc\".slice(1)")
        )
    );
    // The written argument alone is authored; a call that writes every
    // argument records none.
    let authored = typed_ast.authored_call_arguments(*first).unwrap();
    assert_eq!(authored.len(), 1);
    assert_eq!(
        at(&typed_ast, authored[0].expr_id()).kind,
        TypedExprKind::Number(1.0)
    );
    assert_eq!(slice.len(), 2);
    assert_eq!(typed_ast.authored_call_arguments(*second), None);
    // `toString()`: the radix, and no authored argument.
    let [radix] = to_string.as_slice() else {
        panic!("{to_string:#?}");
    };
    assert_eq!(
        (&radix.kind, &radix.ty),
        (&TypedExprKind::Number(10.0), &Type::Number)
    );
    assert_eq!(typed_ast.authored_call_arguments(*third), Some(&[][..]));
}

#[test]
fn a_function_of_a_package_or_a_namespace_is_a_call_of_its_mangled_name() {
    let source = "import { v4 } from \"submilli:uuid\";\nfunction main(): number {\n  const id = v4();\n  const n = parseInt(\"7\");\n  return Math.floor(n) + Math.max(1, 2) + Math.max();\n}\n";
    let typed_ast = lowered(source);
    let calls: Vec<(&str, usize, &Type)> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::Call {
                mangled,
                args,
                type_predicate: None,
            } => Some((mangled.as_str(), args.len(), &expr.ty)),
            _ => None,
        })
        .collect();
    assert_eq!(
        calls,
        [
            ("submilli:uuid#v4", 0, &Type::String),
            // The host package's function, with its radix spliced.
            ("submilli:number#parseInt", 2, &Type::Number),
            ("submilli:prelude#Math#floor", 1, &Type::Number),
            // A rest parameter's array, also of no argument.
            ("submilli:prelude#Math#max", 1, &Type::Number),
            ("submilli:prelude#Math#max", 1, &Type::Number),
        ]
    );
    let arrays: Vec<usize> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::ArrayLiteral {
                elements,
                element_ty: Type::Number,
            } => Some(elements.len()),
            _ => None,
        })
        .collect();
    assert_eq!(arrays, [2, 0]);
    assert_eq!(typed_ast.shapes, [Shape::Array(Box::new(Type::Number))]);
    // No function of the global scope is a function of the tree.
    assert_eq!(typed_ast.functions.len(), 1);
}

#[test]
fn a_value_of_a_package_or_a_namespace_is_a_global_reference() {
    let source = "function main(): number {\n  const a = NaN;\n  const b = Infinity;\n  return Math.PI;\n}\n";
    let typed_ast = lowered(source);
    let reads: Vec<(&str, &str, Span, Span)> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::GlobalRef { mangled, name } => {
                assert_eq!(expr.ty, Type::Number);
                Some((mangled.as_str(), name.name.as_str(), name.span, expr.span))
            }
            _ => None,
        })
        .collect();
    let (nan, infinity, pi) = (
        span_of(source, "NaN"),
        span_of(source, "Infinity"),
        span_of(source, "PI"),
    );
    assert_eq!(
        reads,
        [
            ("submilli:prelude#NumberConstructor#NaN", "NaN", nan, nan),
            ("submilli:prelude#Infinity", "Infinity", infinity, infinity),
            // A namespace's value by its own name; the read is the member's.
            (
                "submilli:prelude#Math#PI",
                "PI",
                pi,
                span_of(source, "Math.PI")
            ),
        ]
    );
    // A value of the global scope is no global of the tree.
    assert!(typed_ast.globals.is_empty());
}

#[test]
fn a_property_of_an_interface_is_read_through_the_declaring_interface() {
    let source = "function main(): number {\n  const s = \"abc\";\n  return s.length + Number.MAX_SAFE_INTEGER;\n}\n";
    let typed_ast = lowered(source);
    let reads: Vec<(&str, &str, &TypedExprKind)> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::InterfacePropertyAccess {
                receiver,
                iface,
                name,
            } => {
                assert_eq!(expr.ty, Type::Number);
                Some((
                    iface.as_str(),
                    name.name.as_str(),
                    &at(&typed_ast, *receiver).kind,
                ))
            }
            _ => None,
        })
        .collect();
    let [
        ("submilli:prelude#String", "length", TypedExprKind::LocalRef { .. }),
        (
            "submilli:prelude#NumberConstructor",
            "MAX_SAFE_INTEGER",
            TypedExprKind::GlobalRef { mangled, .. },
        ),
    ] = reads.as_slice()
    else {
        panic!("{reads:#?}");
    };
    assert_eq!(*mangled, prelude("Number"));
}

#[test]
fn a_method_whose_parameter_sits_in_the_erased_slot_boxes_its_argument() {
    // `Number.isInteger(value: unknown)`, and `String(value?: unknown)`, a
    // value with a call signature, called through it.
    let source = "function main(): number {\n  const a = Number.isInteger(5);\n  const b = String(5);\n  const c = String();\n  return 0;\n}\n";
    let typed_ast = lowered(source);
    let calls: Vec<_> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::GenericMethodCall {
                receiver,
                iface,
                member,
                type_args,
                args,
                return_cast,
                type_predicate: None,
                ..
            } => {
                assert!(type_args.is_empty() && return_cast.is_none());
                let TypedExprKind::GlobalRef { mangled, .. } = &at(&typed_ast, *receiver).kind
                else {
                    panic!("{expr:?}");
                };
                Some((
                    mangled.as_str(),
                    iface.as_str(),
                    member_label(member),
                    member.span(),
                    args.clone(),
                    &expr.ty,
                ))
            }
            _ => None,
        })
        .collect();
    let [is_integer, call, bare] = calls.as_slice() else {
        panic!("{calls:#?}");
    };
    assert_eq!(
        (is_integer.0, is_integer.1, is_integer.2, is_integer.5),
        (
            "submilli:prelude#Number",
            "submilli:prelude#NumberConstructor",
            "isInteger",
            &Type::Boolean
        )
    );
    assert_eq!(is_integer.3, span_of(source, "isInteger"));
    assert!(matches!(
        is_integer.4.as_slice(),
        [GenericArgument {
            is_generic: true,
            ..
        }]
    ));
    // The call goes through the call signature (SUB-1524), at the callee.
    assert_eq!(
        (call.0, call.1, call.2, call.3, call.5),
        (
            "submilli:prelude#String",
            "submilli:prelude#StringConstructor",
            CALL,
            span_of(source, "String"),
            &Type::String
        )
    );
    // The argument a call leaves out is the parameter's default, boxed
    // too (`String()` is the empty string).
    let [
        GenericArgument {
            expr,
            is_generic: true,
        },
    ] = bare.4.as_slice()
    else {
        panic!("{bare:#?}");
    };
    let spliced = at(&typed_ast, *expr);
    assert_eq!(
        (&spliced.kind, &spliced.ty, spliced.span),
        (
            &TypedExprKind::String(String::new()),
            &Type::String,
            span_of(source, "String()")
        )
    );
    assert_eq!(
        typed_ast.authored_call_arguments(span_of(source, "String()")),
        Some(&[][..])
    );
}

#[test]
fn a_method_every_value_has_is_a_method_of_the_preludes_object() {
    // TypeScript gives every value the members of the global `Object`
    // interface, which the prelude declares: the method's interface is
    // `Object`, whatever the receiver's own.
    let source = "function f(): number {\n  return 1;\n}\nconst a = console.toString();\nconst b = f.toString();\n";
    let typed_ast = lowered(source);
    let calls: Vec<(&str, &Type)> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::MethodCall {
                receiver,
                iface,
                member,
                ..
            } => {
                assert!(member.is_named("toString"), "{member:?}");
                assert_eq!(expr.ty, Type::String);
                Some((iface.as_str(), &at(&typed_ast, *receiver).ty))
            }
            _ => None,
        })
        .collect();
    let function = Type::Function {
        generics: GenericParameters::default(),
        params: Vec::new(),
        optional: 0,
        ret: Box::new(Type::Number),
        predicate: None,
        has_rest: false,
    };
    assert_eq!(
        calls,
        [
            ("submilli:prelude#Object", &console_type()),
            ("submilli:prelude#Object", &function),
        ]
    );
}

#[test]
fn a_binding_that_holds_a_callable_value_is_called_through_its_interface() {
    // `const S = String` and a parameter of the constructor's interface:
    // a call of the binding is through the interface's call signature on
    // its read.
    let source = "const S = String;\nfunction f(N: NumberConstructor): number {\n  return N(\"4\");\n}\nconst t = S(1);\n";
    let typed_ast = lowered(source);
    let calls: Vec<(&str, &str, &TypedExprKind)> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::GenericMethodCall {
                receiver,
                iface,
                member,
                ..
            } => Some((
                iface.as_str(),
                member_label(member),
                &at(&typed_ast, *receiver).kind,
            )),
            _ => None,
        })
        .collect();
    let [
        ("submilli:prelude#StringConstructor", CALL, TypedExprKind::GlobalRef { mangled, .. }),
        ("submilli:prelude#NumberConstructor", CALL, TypedExprKind::LocalRef { ident, .. }),
    ] = calls.as_slice()
    else {
        panic!("{calls:#?}");
    };
    assert_eq!((mangled.as_str(), ident.name.as_str()), ("main#S", "N"));
}

// ---------------------------------------------------------------------
// Intrinsics
// ---------------------------------------------------------------------

#[test]
fn the_intrinsics_are_intrinsic_calls() {
    let source = "function main(): number {\n  assert(1 < 2);\n  assert(1 < 2, \"ordered\");\n  const text = JSON.stringify(1.5);\n  const value = JSON.parse(text);\n  return 0;\n}\n";
    let typed_ast = lowered(source);
    let calls: Vec<(Intrinsic, Vec<&TypedExpr>, &Type, Span)> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::IntrinsicCall { kind, args } => Some((
                *kind,
                args.iter().map(|id| at(&typed_ast, *id)).collect(),
                &expr.ty,
                expr.span,
            )),
            _ => None,
        })
        .collect();
    let [bare, with_message, stringify, parse] = calls.as_slice() else {
        panic!("{calls:#?}");
    };
    // The message a call leaves out is the default, at the call.
    assert_eq!((bare.0, bare.2), (Intrinsic::Assert, &Type::Void));
    let [_, message] = bare.1.as_slice() else {
        panic!("{bare:#?}");
    };
    assert_eq!(
        (&message.kind, &message.ty, message.span),
        (
            &TypedExprKind::String("assertion failed".to_string()),
            &Type::String,
            span_of(source, "assert(1 < 2)")
        )
    );
    assert_eq!(typed_ast.authored_call_arguments(bare.3).unwrap().len(), 1);
    assert_eq!(with_message.0, Intrinsic::Assert);
    assert_eq!(
        with_message.1[1].kind,
        TypedExprKind::String("ordered".to_string())
    );
    assert_eq!(typed_ast.authored_call_arguments(with_message.3), None);
    assert_eq!(
        (stringify.0, stringify.1.len(), stringify.2),
        (Intrinsic::JsonStringify, 1, &Type::String)
    );
    assert_eq!(
        (parse.0, parse.1.len(), parse.2),
        (Intrinsic::JsonParse, 1, &Type::Unknown)
    );
}

#[test]
fn json_stringify_takes_a_value_that_may_have_a_json_text() {
    let source = "function show<T>(x: T): string {\n  return JSON.stringify(x);\n}\nfunction main(): number {\n  const u = JSON.parse(\"1\");\n  const a = JSON.stringify(u);\n  const b = JSON.stringify(console);\n  const c = JSON.stringify(\"text\");\n  return 0;\n}\n";
    let typed_ast = lowered(source);
    let calls: Vec<(&Type, &Type)> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::IntrinsicCall {
                kind: Intrinsic::JsonStringify,
                args,
            } => {
                assert_eq!(args.len(), 1);
                Some((&at(&typed_ast, args[0]).ty, &expr.ty))
            }
            _ => None,
        })
        .collect();
    let (values, types): (Vec<&Type>, Vec<&Type>) = calls.into_iter().unzip();
    // Of the type `string` TypeScript gives it, but for the one a local that
    // may be missing holds, which the lowering stores with `undefined` (row
    // `missing-value`).
    let held = Type::union(vec![Type::String, Type::Undefined]);
    assert_eq!(types, [&Type::String, &held, &Type::String, &Type::String]);
    assert_eq!(
        values,
        [
            &Type::TypeVar("T".to_string()),
            &Type::Unknown,
            &console_type(),
            &Type::StringLiteral("text".to_string()),
        ]
    );
}

#[test]
fn json_stringify_takes_a_value_that_has_no_json_text() {
    // JavaScript gives `undefined` for a function, which a constructor
    // is, at the type `string` TypeScript gives the call (row
    // `json-stringify-result`): the call lowers as any other, with the
    // value's own type. (The back end at the pin stops such a program:
    // row `json-stringify-undefined`, parity script 96.)
    let function = Type::Function {
        generics: GenericParameters::default(),
        params: Vec::new(),
        optional: 0,
        ret: Box::new(Type::Void),
        predicate: None,
        has_rest: false,
    };
    let string_constructor = Type::prelude_interface("StringConstructor", Vec::new());
    let parameter = Type::TypeVar("T".to_string());
    for (statement, value) in [
        (
            "function f(): void {}\nconst s = JSON.stringify(f);",
            &function,
        ),
        ("const s = JSON.stringify(Number);", &number_constructor()),
        (
            "const c = String;\nconst s = JSON.stringify(c);",
            &string_constructor,
        ),
        (
            "function f<T extends NumberConstructor>(x: T): string {\n  return JSON.stringify(x);\n}",
            &parameter,
        ),
        (
            "function f<T extends () => void>(x: T): string {\n  return JSON.stringify((x));\n}",
            &parameter,
        ),
        (
            "function f<T extends U, U extends () => void>(x: T): string {\n  return JSON.stringify(x);\n}",
            &parameter,
        ),
        // A value of the type `void` may be any value (a function typed
        // `() => void` may return one).
        (
            "function f(): void {}\nconst s = JSON.stringify(f());",
            &Type::Void,
        ),
    ] {
        let typed_ast = lowered(&format!("{statement}\n"));
        let (argument, ty) = only(&typed_ast, |expr| match &expr.kind {
            TypedExprKind::IntrinsicCall {
                kind: Intrinsic::JsonStringify,
                args,
            } => Some((args[0], &expr.ty)),
            _ => None,
        });
        assert_eq!(
            (&at(&typed_ast, argument).ty, ty),
            (value, &Type::String),
            "{statement}"
        );
    }
}

// ---------------------------------------------------------------------
// Imports
// ---------------------------------------------------------------------

#[test]
fn an_import_of_a_package_is_among_the_trees_imported_packages() {
    let imported = |source: &str| -> Vec<String> {
        let typed_ast = lowered(source);
        // An import is no statement.
        assert!(typed_ast.top_level_statements.is_empty(), "{source}");
        typed_ast.imported_packages.into_iter().collect()
    };
    let main = "function main(): number {\n  return 0;\n}\n";
    let imports = "import { v4 } from \"submilli:uuid\";\nimport * as url from \"submilli:url\";\nimport fs from \"submilli:fs\";\nimport type { URL } from \"submilli:url\";\n";
    assert_eq!(
        imported(&format!(
            "{imports}function main(): number {{\n  const id: string = v4();\n  const query = url.decodeQuery(\"a=1\");\n  const text: string = fs.readText(\"a\");\n  return id.length + text.length + Object.keys(query).length;\n}}\n"
        )),
        ["submilli:fs", "submilli:url", "submilli:uuid"]
    );
    // TypeScript's import elision drops an import whose names no value
    // reads, and one of none: JavaScript loads nothing (I-385). An import
    // of no clause loads its package.
    assert_eq!(
        imported(&format!(
            "{imports}import {{}} from \"submilli:crypto\";\nfunction main(): number {{\n  const u: URL | undefined = undefined;\n  return u === undefined ? 0 : 1;\n}}\n"
        )),
        [] as [String; 0]
    );
    assert_eq!(
        imported(&format!("import \"submilli:uuid\";\n{main}")),
        ["submilli:uuid"]
    );
    // A name read in types alone, written with no `type` keyword, and a
    // re-export of a type: dropped too. A re-export of a value loads.
    assert_eq!(
        imported(
            "import { URL } from \"submilli:url\";\nexport { URL as U } from \"submilli:url\";\nfunction main(): number {\n  const u: URL | undefined = undefined;\n  return u === undefined ? 0 : 1;\n}\n"
        ),
        [] as [String; 0]
    );
    assert_eq!(
        imported(&format!("export {{ v4 }} from \"submilli:uuid\";\n{main}")),
        ["submilli:uuid"]
    );
    // A forgiven import of a prelude namespace names no package (row
    // `prelude-import-noop`), and its name is the global.
    let source = "import { Math } from \"std:math\";\nfunction main(): number {\n  return Math.floor(1.5);\n}\n";
    assert_eq!(imported(source), [] as [String; 0]);
    assert_eq!(imported(main), [] as [String; 0]);
}

#[test]
fn an_imported_name_is_read_through_its_import() {
    // A named import, an aliased one, a namespace import and a default
    // import (the package's namespace, O-74) name the same function.
    for (import, call) in [
        ("import { validate } from \"submilli:uuid\";", "validate"),
        ("import { validate as ok } from \"submilli:uuid\";", "ok"),
        ("import * as uuid from \"submilli:uuid\";", "uuid.validate"),
        ("import uuid from \"submilli:uuid\";", "uuid.validate"),
    ] {
        let source =
            format!("{import}\nfunction main(): boolean {{\n  return {call}(\"x\");\n}}\n");
        let typed_ast = lowered(&source);
        let mangled = only(&typed_ast, |expr| match &expr.kind {
            TypedExprKind::Call { mangled, .. } => Some(mangled.as_str()),
            _ => None,
        });
        assert_eq!(mangled, "submilli:uuid#validate", "{import}");
    }
}

// ---------------------------------------------------------------------
// Generic functions
// ---------------------------------------------------------------------

#[test]
fn a_generic_function_keeps_its_type_parameters_and_its_calls_their_arguments() {
    let source = "function pair<A, B extends string>(a: A, b: B, n: number): A {\n  const kept = a;\n  return kept;\n}\nfunction main(): number {\n  const x = pair(1, \"s\", 2);\n  const y = pair<boolean, string>(true, \"t\", 3);\n  return x;\n}\n";
    let typed_ast = lowered(source);
    let pair = &typed_ast.functions[0];
    assert_eq!(pair.generics.names, ["A", "B"]);
    assert_eq!(
        *pair.generics.constraints,
        BTreeMap::from([("B".to_string(), Type::String)])
    );
    let var = |name: &str| Type::TypeVar(name.to_string());
    let params: Vec<&Type> = pair.params.iter().map(|param| &param.ty).collect();
    assert_eq!(params, [&var("A"), &var("B"), &Type::Number]);
    assert_eq!(pair.return_type, var("A"));
    // The body's values of a type parameter have its type.
    let TypedStmtKind::Block(statements) = &typed_ast.try_stmt(pair.body).unwrap().kind else {
        panic!();
    };
    let TypedStmtKind::Const { ty, .. } = &typed_ast.try_stmt(statements[0]).unwrap().kind else {
        panic!();
    };
    assert_eq!(*ty, var("A"));
    // A type parameter's test is its representation.
    assert_eq!(
        typed_ast.runtime_type_tests.get(&var("A")),
        Some(&FieldNarrowingTest::Representation)
    );
    let calls: Vec<_> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::GenericCall {
                mangled,
                type_args,
                args,
                return_cast,
                type_predicate: None,
            } => Some((
                mangled.as_str(),
                type_args.clone(),
                args.iter().map(|arg| arg.is_generic).collect::<Vec<_>>(),
                return_cast.clone(),
                expr.ty.clone(),
            )),
            _ => None,
        })
        .collect();
    let one = Type::NumberLiteral(submilli_front_end::types::LiteralF64(1.0));
    assert_eq!(
        calls,
        [
            (
                "main#pair",
                // The type arguments the checker inferred, in the
                // parameters' order.
                vec![one.clone(), Type::StringLiteral("s".to_string())],
                // An argument of a type parameter is boxed; a `number` is
                // not.
                vec![true, true, false],
                // The result, a type parameter's, is cast to the call's.
                Some(one.clone()),
                one,
            ),
            (
                "main#pair",
                // The type arguments the call writes.
                vec![Type::Boolean, Type::String],
                vec![true, true, false],
                Some(Type::Boolean),
                Type::Boolean,
            ),
        ]
    );
    // Each type argument has its runtime test.
    for argument in [Type::Boolean, Type::StringLiteral("s".to_string())] {
        assert!(typed_ast.runtime_type_tests.contains_key(&argument));
    }
}

#[test]
fn a_generic_call_of_a_concrete_result_has_no_return_cast() {
    let source = "function size<T extends string>(x: T): number {\n  return 1;\n}\nfunction inner<T>(x: T): T {\n  return x;\n}\nfunction outer<U>(x: U): U {\n  return inner(x);\n}\nfunction main(): number {\n  return size(\"abc\");\n}\n";
    let typed_ast = lowered(source);
    let calls: Vec<_> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::GenericCall {
                mangled,
                type_args,
                return_cast,
                ..
            } => Some((mangled.as_str(), type_args.clone(), return_cast.clone())),
            _ => None,
        })
        .collect();
    let var = Type::TypeVar("U".to_string());
    assert_eq!(
        calls,
        [
            // A call inside a generic function passes its own type
            // parameter on.
            ("main#inner", vec![var.clone()], Some(var)),
            (
                "main#size",
                vec![Type::StringLiteral("abc".to_string())],
                None
            ),
        ]
    );
}

// ---------------------------------------------------------------------
// A member through a type parameter's bound
// ---------------------------------------------------------------------

fn refined(bound: Type) -> Type {
    Type::Refined {
        original: Box::new(Type::TypeVar("T".to_string())),
        ty: Box::new(bound),
    }
}

#[test]
fn a_member_through_a_bound_reads_the_value_as_its_bound() {
    let source = "function size<T extends string>(x: T): number {\n  return x.length;\n}\nfunction fixed<T extends number>(x: T): string {\n  return (x).toFixed(1);\n}\n";
    let typed_ast = lowered(source);
    let views: Vec<(&TypedExprKind, &Type, Span)> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::Cast {
                value,
                target_ty,
                check: None,
            } => {
                assert_eq!(*target_ty, expr.ty);
                Some((&at(&typed_ast, *value).kind, &expr.ty, expr.span))
            }
            _ => None,
        })
        .collect();
    let (of_string, of_number) = (refined(Type::String), refined(Type::Number));
    let [
        (TypedExprKind::LocalRef { .. }, first, first_span),
        (TypedExprKind::LocalRef { .. }, second, second_span),
    ] = views.as_slice()
    else {
        panic!("{views:#?}");
    };
    assert_eq!((*first, *second), (&of_string, &of_number));
    assert_eq!(
        (*first_span, *second_span),
        (span_of(source, "x."), span_of(source, "x)")).map_spans(|span| Span::new(
            FILE,
            span.start,
            span.end - 1
        )
        .unwrap())
    );
    // The member is the bound's interface's, read from the view.
    let property = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::InterfacePropertyAccess {
            receiver, iface, ..
        } => Some((&at(&typed_ast, *receiver).ty, iface.as_str())),
        _ => None,
    });
    assert_eq!(property, (&of_string, "submilli:prelude#String"));
    let method = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::MethodCall {
            receiver, iface, ..
        } => Some((&at(&typed_ast, *receiver).ty, iface.as_str())),
        _ => None,
    });
    assert_eq!(method, (&of_number, "submilli:prelude#Number"));
    // A view's runtime test is its bound's.
    assert!(typed_ast.runtime_type_tests.contains_key(&Type::String));
    assert!(!typed_ast.runtime_type_tests.contains_key(&of_string));
}

/// A pair of spans, each mapped.
trait MapSpans {
    fn map_spans(self, map: impl Fn(Span) -> Span) -> Self;
}

impl MapSpans for (Span, Span) {
    fn map_spans(self, map: impl Fn(Span) -> Span) -> Self {
        (map(self.0), map(self.1))
    }
}

#[test]
fn an_optional_property_read_through_a_bound_is_the_plain_read() {
    // A bound holds no null or undefined: the `?.` tests nothing, and the
    // read is the view through the bound and the property (INT-062).
    let source = "function size<T extends string>(x: T): number {\n  return x?.length;\n}\n";
    let typed_ast = lowered(source);
    assert!(!expressions(&typed_ast).into_iter().any(|expr| matches!(
        expr.kind,
        TypedExprKind::OptionalChain { .. } | TypedExprKind::Ternary { .. }
    )));
    let (receiver, iface, ty) = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::InterfacePropertyAccess {
            receiver,
            iface,
            name,
        } if name.name == "length" => Some((*receiver, iface, &expr.ty)),
        _ => None,
    });
    assert_eq!(*ty, Type::Number);
    assert_eq!(*iface, prelude("String"));
    let view = at(&typed_ast, receiver);
    assert_eq!(view.ty, refined(Type::String));
    let TypedExprKind::Cast {
        value, check: None, ..
    } = &view.kind
    else {
        panic!("{view:?}");
    };
    let base = at(&typed_ast, *value);
    assert!(matches!(base.kind, TypedExprKind::LocalRef { .. }));
    assert_eq!(base.ty, Type::TypeVar("T".to_string()));
}

fn number_constructor() -> Type {
    Type::InterfaceRef {
        mangled: prelude("NumberConstructor"),
        package: submilli_front_end::Package::prelude(),
        name: "NumberConstructor".to_string(),
        args: Vec::new(),
    }
}

#[test]
fn a_property_of_a_static_interface_is_a_constant_read_from_a_name() {
    // The property is a constant named by the interface, read from a
    // local, a global, or the view of one through its bound. With `?.`
    // the read is the same: a bound holds no `null` or `undefined`, and
    // the contract has no chain part of a constant.
    let source = "function nums(): NumberConstructor {\n  return Number;\n}\nfunction f<T extends NumberConstructor>(n: T): number {\n  const c = nums();\n  return c.EPSILON + (n).MAX_SAFE_INTEGER + n?.NaN + Number.MAX_VALUE;\n}\n";
    let typed_ast = lowered(source);
    let reads: Vec<(&str, &str, &TypedExpr)> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::InterfacePropertyAccess {
                receiver,
                iface,
                name,
            } => Some((
                iface.as_str(),
                name.name.as_str(),
                at(&typed_ast, *receiver),
            )),
            _ => None,
        })
        .collect();
    assert!(
        reads
            .iter()
            .all(|(iface, ..)| *iface == "submilli:prelude#NumberConstructor"),
        "{reads:#?}"
    );
    let [
        (_, "EPSILON", local),
        (_, "MAX_SAFE_INTEGER", view),
        (_, "NaN", chained),
        (_, "MAX_VALUE", global),
    ] = reads.as_slice()
    else {
        panic!("{reads:#?}");
    };
    assert!(matches!(local.kind, TypedExprKind::LocalRef { .. }));
    assert!(matches!(global.kind, TypedExprKind::GlobalRef { .. }));
    for through_bound in [view, chained] {
        let TypedExprKind::Cast {
            value, check: None, ..
        } = &through_bound.kind
        else {
            panic!("{through_bound:#?}");
        };
        assert!(matches!(
            at(&typed_ast, *value).kind,
            TypedExprKind::LocalRef { .. }
        ));
        assert_eq!(through_bound.ty, refined(number_constructor()));
    }
    assert!(
        expressions(&typed_ast)
            .iter()
            .all(|expr| !matches!(expr.kind, TypedExprKind::OptionalChain { .. }))
    );
}

#[test]
fn a_property_read_from_a_computed_value_keeps_the_value() {
    // The receiver of a property is the value's expression, whatever
    // computes it and whatever the interface's dispatch: a constant of an
    // interface of static dispatch too. (The back end at the pin does not
    // evaluate such a receiver: row `static-property-receiver`, parity
    // script 94.)
    let functions = "function nums(): NumberConstructor {\n  return Number;\n}\nfunction show<T>(x: T): T {\n  return x;\n}\n";
    let receiver_of = |statement: &str| {
        let typed_ast = lowered(&format!("{functions}{statement}\n"));
        let receiver = only(&typed_ast, |expr| match &expr.kind {
            TypedExprKind::InterfacePropertyAccess {
                receiver, iface, ..
            } => {
                assert_eq!(iface.as_str(), "submilli:prelude#NumberConstructor");
                Some(*receiver)
            }
            _ => None,
        });
        // Through a bound, the value under its view.
        let viewed = match &at(&typed_ast, receiver).kind {
            TypedExprKind::Cast {
                value, check: None, ..
            } => *value,
            _ => receiver,
        };
        (at(&typed_ast, viewed).kind.clone(), viewed != receiver)
    };
    for (statement, through_bound) in [
        ("const m = nums().MAX_SAFE_INTEGER;", false),
        ("const m = (nums()).EPSILON;", false),
        (
            "function f<T extends NumberConstructor>(n: T): number {\n  return show(n).NaN;\n}",
            true,
        ),
        (
            "function f<T extends NumberConstructor>(n: T): number {\n  return show(n)?.NaN;\n}",
            true,
        ),
    ] {
        let (kind, viewed) = receiver_of(statement);
        assert!(
            matches!(
                kind,
                TypedExprKind::Call { .. } | TypedExprKind::GenericCall { .. }
            ),
            "{statement}: {kind:#?}"
        );
        assert_eq!(viewed, through_bound, "{statement}");
    }
    // A getter is read from the value too.
    let typed_ast =
        lowered("function text(): string {\n  return \"a\";\n}\nconst n = text().length;\n");
    let receiver = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::InterfacePropertyAccess { receiver, .. } => Some(*receiver),
        _ => None,
    });
    assert!(matches!(
        at(&typed_ast, receiver).kind,
        TypedExprKind::Call { .. }
    ));
}

// ---------------------------------------------------------------------
// Refusals
// ---------------------------------------------------------------------

/// One program per refusal guard of the global scope's lowering, each of
/// which type checks: the source, the refused construct's text and its
/// phrase (an empty needle: the program lowers).
const GUARDS: [(&str, &str, &str); 41] = [
    // A function and an intrinsic are read as values (INT-052); the
    // intrinsics' object is no value (with a note:
    // `a_namespace_read_as_a_value_is_refused_with_its_owner`); a method
    // read off a value is lowered where it is only tested.
    ("const f = parseInt;\n", "", ""),
    ("const a = assert;\n", "", ""),
    ("const f = Math.floor;\n", "", ""),
    // (Elsewhere it is refused with a note: `lowering_function_values`.)
    ("const f = typeof \"a\".toUpperCase;\n", "", ""),
    ("const p = JSON.parse;\n", "", ""),
    // A namespace's member is named by a name, also inside parentheses and
    // after the operands of commas, which run first (INT-054); any other
    // left side is a value of the namespace, which the contract has none
    // of (CD-018).
    (
        "function g(): number {\n  return 1;\n}\nconst x = (g(), Math).floor(1.5);\n",
        "",
        "",
    ),
    (
        "function g(): number {\n  return 1;\n}\nconst x = (g(), Math).PI;\n",
        "",
        "",
    ),
    (
        "function g(): number {\n  return 1;\n}\nconst x = (g(), JSON).parse(\"1\");\n",
        "",
        "",
    ),
    // A callee in parentheses is the callee, called with its receiver
    // (INT-021).
    ("const x = (Math.floor)(1.5);\n", "", ""),
    ("const t = (\"a\".trim)();\n", "", ""),
    // The types INT-005 lowers: an array and a union result, every
    // interface and class of the global scope, with its type arguments.
    ("const parts = \"a,b\".split(\",\");\n", "", ""),
    ("const c = \"abc\".at(0);\n", "", ""),
    // (A class beside its constructor's value: `Map` and `Set` have no
    // value since SUB-489, `a_class_of_the_global_scope_read_as_a_value_is_refused_with_its_owner`.)
    ("const r = RegExp;\n", "", ""),
    ("function f(s: String): number {\n  return 1;\n}\n", "", ""),
    ("function f(e: Error): number {\n  return 1;\n}\n", "", ""),
    (
        "function f(m: Map<string, number>): number {\n  return 1;\n}\n",
        "",
        "",
    ),
    // The intrinsics: `JSON.stringify` with its replacer and indent.
    ("const s = JSON.stringify(1, null, 2);\n", "", ""),
    // A value of a type parameter is called through its bound (INT-042):
    // the callee is a name.
    (
        "function first<T extends (n: number) => number>(f: T): number {\n  return f(1);\n}\n",
        "",
        "",
    ),
    (
        "function g(): number {\n  return 1;\n}\nconst x = (g)();\n",
        "",
        "",
    ),
    // `?.` of a value never nullish is the plain read or call (INT-062).
    (
        "function f(s: string): number {\n  return s?.length;\n}\n",
        "",
        "",
    ),
    (
        "function f(s: string): string {\n  return s?.trim();\n}\n",
        "",
        "",
    ),
    (
        "function f<T extends string>(x: T): string {\n  return x?.trim();\n}\n",
        "",
        "",
    ),
    // The values of the global scope's types are compared and tested for
    // truth as any value (INT-006).
    (
        "const u = JSON.parse(\"1\");\nfunction f(): boolean {\n  return u === 1;\n}\n",
        "",
        "",
    ),
    (
        "const u = JSON.parse(\"1\");\nfunction f(): boolean {\n  return 1 === u;\n}\n",
        "",
        "",
    ),
    (
        "function f<T>(a: T, b: T): boolean {\n  return a !== b;\n}\n",
        "",
        "",
    ),
    (
        "const u = JSON.parse(\"1\");\nfunction f(): number {\n  if (u) {\n    return 1;\n  }\n  return 0;\n}\n",
        "",
        "",
    ),
    (
        "function f<T>(x: T): number {\n  while (x) {\n    return 1;\n  }\n  return 0;\n}\n",
        "",
        "",
    ),
    (
        "function f(): number {\n  if (console) {\n    return 1;\n  }\n  return 0;\n}\n",
        "",
        "",
    ),
    // Beside them: a condition and a comparison of the first lowering's
    // types.
    (
        "function f(s: string): number {\n  if (s.length === 3) {\n    return 1;\n  }\n  while (s.includes(\"a\")) {\n    return 2;\n  }\n  return 0;\n}\n",
        "",
        "",
    ),
    // A union type argument, a bound that is an object type, and a
    // member through a bound that is itself a type parameter (INT-005).
    (
        "function pick<T>(a: T, b: T): T {\n  return a;\n}\nconst p = pick(1, 2);\n",
        "",
        "",
    ),
    (
        "function f<T extends { length: number }>(x: T): number {\n  return 1;\n}\n",
        "",
        "",
    ),
    (
        "function f<T extends string, U extends T>(x: U): number {\n  return x.length;\n}\n",
        "",
        "",
    ),
    (
        "function f<T extends string, U extends T>(x: U): number {\n  return x?.length;\n}\n",
        "",
        "",
    ),
    // A generic function is called with one argument per parameter, as
    // any function of the script.
    (
        "function id<T>(x: T): T {\n  return x;\n}\nfunction main(): number {\n  return id(id(1));\n}\n",
        "",
        "",
    ),
    // A type parameter of a generic nested function, which lowers since
    // INT-038.
    (
        "function outer(): number {\n  function inner<T>(x: T): T {\n    return x;\n  }\n  return 1;\n}\n",
        "",
        "",
    ),
    // A member of an interface read by an element access, as its property
    // access (INT-030; an element of a string lowers since INT-019).
    (
        "function f(s: string): number {\n  return s[\"length\"];\n}\n",
        "",
        "",
    ),
    // An argument refused is the call's one error.
    (
        "console.log(({ get v() { return \"a\"; } }).v);\n",
        "get v() { return \"a\"; }",
        "a `GetAccessor`",
    ),
    (
        "const n = Math.max(1, ({ get v() { return [1].length; } }).v);\n",
        "get v() { return [1].length; }",
        "a `GetAccessor`",
    ),
    (
        "const n = parseInt(({ get v() { return \"1\"; } }).v);\n",
        "get v() { return \"1\"; }",
        "a `GetAccessor`",
    ),
    (
        "function id<T>(x: T): T {\n  return x;\n}\nconst n = id(({ get v() { return \"1\"; } }).v);\n",
        "get v() { return \"1\"; }",
        "a `GetAccessor`",
    ),
    // A receiver refused is the member's one error.
    (
        "const n = (({ get v() { return \"a\"; } }).v).length;\n",
        "get v() { return \"a\"; }",
        "a `GetAccessor`",
    ),
];

#[test]
fn a_namespace_read_as_a_value_is_refused_with_its_owner() {
    // A namespace's object (`Math`, `Temporal.Now`, the intrinsics' `JSON`)
    // read as a value has no form (CD-018, rejected for now, D-411): one
    // error at the namespace, named by its dotted names (never the text of
    // another expression), with the repair and the owner EXT-001.
    let note = |name: &str| {
        format!(
            "a namespace's object has no form in the runtime's typed AST yet (the operator's decision on CD-018, owner EXT-001): name its members where they are used (`{name}.<member>`), or pass a function or an object of the program's own"
        )
    };
    for (source, needle, name) in [
        ("const m = Math;\n", "Math", "Math"),
        ("const j = JSON;\n", "JSON", "JSON"),
        ("const n = Temporal.Now;\n", "Temporal.Now", "Temporal.Now"),
        (
            "function g(): number {\n  return 1;\n}\nconst n = (g(), Temporal).Now;\n",
            "(g(), Temporal).Now",
            "Temporal.Now",
        ),
        (
            "const n = (Math satisfies typeof Math);\n",
            "Math satisfies",
            "Math",
        ),
        ("const xs = [Math];\n", "Math", "Math"),
        // Through `!`, `satisfies`, a cast to its own type and a key of a
        // literal type the checker reads it by.
        (
            "const n = (Temporal!)[\"Now\"];\n",
            "(Temporal!)[\"Now\"]",
            "Temporal.Now",
        ),
        (
            "const n = (Temporal satisfies typeof Temporal).Now;\n",
            "(Temporal satisfies typeof Temporal).Now",
            "Temporal.Now",
        ),
        (
            "const n = (Temporal as typeof Temporal).Now;\n",
            "(Temporal as typeof Temporal).Now",
            "Temporal.Now",
        ),
        (
            "const k: \"Now\" = \"Now\";\nconst n = Temporal[k];\n",
            "Temporal[k]",
            "Temporal.Now",
        ),
        // Through another expression: named by the namespaces the checker
        // resolved it to (the rust review, round 3).
        (
            "const b = Math.random() > 2;\nconst n = (b ? Temporal : Temporal)[\"Now\"];\n",
            "(b ? Temporal : Temporal)[\"Now\"]",
            "Temporal.Now",
        ),
        (
            "const n = Temporal[\"Now\"];\n",
            "Temporal[\"Now\"]",
            "Temporal.Now",
        ),
    ] {
        let at = needle.strip_suffix(" satisfies").unwrap_or(needle);
        let mut expected = not_lowered(
            source,
            at,
            &format!("the namespace `{name}` read as a value"),
        );
        expected.notes = vec![(expected.span, note(name))];
        assert_eq!(refused(source), [expected], "{source}");
    }
    // A namespace's member is named, not read off a value: it lowers.
    lowered("const f = Temporal.Now.instant;\nconst p = Math.PI;\n");
}

#[test]
fn import_meta_and_its_members_are_refused_with_their_owner() {
    // A member of `import.meta` is `import.meta`'s refusal, with its note:
    // read, by a key, called (the rust review, round 5).
    for (source, at) in [
        ("// @ts-ignore\nconst u = import.meta.foo;\n", "import.meta"),
        (
            "// @ts-ignore\nconst u = import.meta[\"foo\"];\n",
            "import.meta",
        ),
        (
            "// @ts-ignore\nconst u = import.meta.foo();\n",
            "import.meta",
        ),
    ] {
        let found = refused(source);
        assert!(
            found
                .iter()
                .any(|diagnostic| diagnostic.span == span_of(source, at)
                    && diagnostic.message.contains("`import.meta`")
                    && diagnostic
                        .notes
                        .iter()
                        .any(|(_, note)| note.contains("CD-019, owner EXT-001"))),
            "{source}\n{found:#?}"
        );
    }
    // Under the pin's error (TS2339 at the member), from the error walk.
    let source = "const u = import.meta.url;\n";
    let found = refused(source);
    assert!(
        found
            .iter()
            .any(|diagnostic| diagnostic.message.contains("`import.meta`")
                && diagnostic
                    .notes
                    .iter()
                    .any(|(_, note)| note.contains("CD-019, owner EXT-001"))),
        "{source}\n{found:#?}"
    );
    // `import.meta` has no form either (CD-019, rejected for now, D-358).
    let source = "const u = import.meta;\n";
    let mut expected = not_lowered(source, "import.meta", "`import.meta`");
    expected.notes = vec![(
        expected.span,
        "a Submilli module has no URL and the host gives `import.meta` no property, so the runtime's typed AST has no form for it (the operator's decision on CD-019, owner EXT-001): remove it, or pass what the module needs as a value".to_string(),
    )];
    assert_eq!(refused(source), [expected], "{source}");
}

#[test]
fn a_namespaces_member_called_through_no_name_has_the_owners_note() {
    // A namespace's member called through a value that is no name: the
    // call, with the note of the namespace's object (moved here from
    // GUARDS); a nested namespace read by a key, called and written.
    let member_note = |name: &str| {
        format!(
            "a namespace's object has no form in the runtime's typed AST yet (the operator's decision on CD-018, owner EXT-001): name the member through `{name}` where it is called"
        )
    };
    for (source, at, name) in [
        (
            "const b = true;\nconst x = (b ? Math : Math).floor(1.5);\n",
            "(b ? Math : Math).floor(1.5)",
            "Math",
        ),
        (
            "const t = Temporal[\"Now\"].timeZoneId();\n",
            "Temporal[\"Now\"].timeZoneId()",
            "Temporal.Now",
        ),
    ] {
        let mut expected = not_lowered(source, at, "a call of a callee that is not a name");
        expected.notes = vec![(expected.span, member_note(name))];
        assert_eq!(refused(source), [expected], "{source}");
    }
    // The intrinsics' object, no namespace of the checker's: the note names
    // none (the rust review, round 4).
    let source = "const b = true;\nconst x = (b ? JSON : JSON).parse(\"1\");\n";
    let mut expected = not_lowered(
        source,
        "(b ? JSON : JSON).parse(\"1\")",
        "a call of a callee that is not a name",
    );
    expected.notes = vec![(
        expected.span,
        "a namespace's object has no form in the runtime's typed AST yet (the operator's decision on CD-018, owner EXT-001): name the member through the namespace's own name where it is called".to_string(),
    )];
    assert_eq!(refused(source), [expected], "{source}");
    let source = "Temporal[\"Now\"].timeZoneId = () => \"UTC\";\n";
    let messages: Vec<String> = refused(source).into_iter().map(|d| d.message).collect();
    assert_eq!(messages.len(), 1, "{messages:?}");
    assert!(messages[0].contains("is read-only"), "{messages:?}");
}

#[test]
fn a_namespace_under_a_non_null_assertion_is_named() {
    // `Math!` names `Math`, never nullish (`call_like::named_step`; the rust
    // review, round 6): its members lower.
    lowered("const a = Math!.floor(1.5);\nconst b = (Math!).PI > 3;\nconst f = Math!.abs;\n");
}

#[test]
fn a_package_namespace_is_no_built_in_one() {
    // A package's namespace through a value that is no name: the note
    // names no module's file; its member written under a directive: the
    // pin's error alone, no rule of O-151's (the rust review, round 6).
    let source = "import * as uuid from \"submilli:uuid\";\nconst b = Math.random() > 2;\nconst n = (b ? uuid : uuid).v4().length;\n";
    let found = refused(source);
    let notes: Vec<&str> = found
        .iter()
        .flat_map(|diagnostic| diagnostic.notes.iter().map(|(_, note)| note.as_str()))
        .collect();
    assert!(
        notes
            .iter()
            .any(|note| note.contains("name the member through the namespace's own name")),
        "{notes:?}"
    );
    assert!(
        notes.iter().all(|note| !note.contains("submilli:uuid")),
        "{notes:?}"
    );
    let source =
        "import * as uuid from \"submilli:uuid\";\n// @ts-ignore\nuuid.v4 = () => \"x\";\n";
    assert_eq!(
        with_notes(source),
        under_a_directive("Cannot assign to 'v4' because it is a read-only property.")
    );
}

#[test]
fn a_write_of_a_namespaces_member_is_the_rules_one_error() {
    // A written member of a built-in namespace is row
    // `builtin-namespace-write`'s error (O-151, `namespace_rules`), at the
    // member, which covers the lowering's refusal of the namespace there;
    // an alias of the namespace is refused where it is declared.
    for (source, at) in [
        (
            "function f(x: number): number {\n  return x;\n}\nMath.floor = f;\n",
            "Math.floor",
        ),
        (
            "function f(x: number): number {\n  return x;\n}\n(Math).floor = f;\n",
            "(Math).floor",
        ),
        (
            "function f(x: number): number {\n  return x;\n}\nMath[\"abs\"] = f;\n",
            "Math[\"abs\"]",
        ),
        (
            "Temporal.Now.instant = Temporal.Now.instant;\n",
            "Temporal.Now.instant",
        ),
        (
            "function f(x: number): number {\n  return x;\n}\n[Math.floor] = [f];\n",
            "Math.floor",
        ),
    ] {
        let diagnostics = refused(source);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert_eq!(diagnostics[0].span, span_of(source, at), "{source}");
        assert!(
            diagnostics[0].message.contains("is read-only"),
            "{source}\n{diagnostics:#?}"
        );
    }
    // A write TypeScript rejects, under a directive (which hides
    // nothing): the pin's error alone, which covers the write.
    for (source, error) in [
        (
            "// @ts-ignore\nMath.nothing = 1;\n",
            "Property 'nothing' does not exist on type 'typeof Math'.",
        ),
        (
            "// @ts-ignore\nMath.PI = 3;\n",
            "Cannot assign to 'PI' because it is a read-only property.",
        ),
    ] {
        assert_eq!(with_notes(source), under_a_directive(error), "{source}");
    }
    // Where no rule's error covers it (a cast the checker types `any`
    // reads the namespace as a value): the namespace's refusal.
    let source = "const x: number = 1;\n(Math as any).extra = x;\n";
    let messages: Vec<_> = refused(source).into_iter().map(|d| d.message).collect();
    assert!(
        messages.contains(&"this compiler cannot lower the namespace `Math` read as a value to the runtime's typed AST yet".to_string()),
        "{messages:?}"
    );
}

#[test]
fn each_construct_beside_the_global_scopes_lowering_is_refused_at_its_guard() {
    for (source, needle, construct) in GUARDS {
        if needle.is_empty() {
            lowered(source);
            continue;
        }
        // A needle `text|context` is the `text` followed by `context`.
        let (text, context) = needle.split_once('|').unwrap_or((needle, ""));
        let start = source.find(&format!("{text}{context}")).expect(needle);
        let mut expected = not_lowered(source, text, construct);
        // An object literal's accessor is a construct the feature
        // `object-accessors` lifts the gate of (PRF-001, D-859).
        if text.starts_with("get ") || text.starts_with("set ") {
            expected =
                with_runtime_note(expected, "accessors of object literals", "object-accessors");
        }
        expected.span = Span::new(
            FILE,
            u32::try_from(start).unwrap(),
            u32::try_from(start + text.len()).unwrap(),
        )
        .unwrap();
        assert_eq!(refused(source), [expected], "{source}");
    }
}

#[test]
fn a_class_of_the_global_scope_read_as_a_value_is_its_class_value_and_its_type_refused() {
    // `Map` and `Set` are classes since SUB-489 (INT-123), with no value
    // of a constructor interface beside them (`MapConstructor`, which
    // `const m = Map` read before): the class read as a value is the
    // contract's `ClassValue`, an `unknown` (INT-071, D-730), where the
    // place takes an `unknown`; a place that holds it at the class's
    // constructor type is refused for that type (row
    // `construct-signatures`, O-64).
    let typed_ast = lowered("const s: unknown = Set;\n");
    let class_values: Vec<&MangledName> = (0..typed_ast.exprs_len())
        .filter_map(|index| {
            let expr = typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap();
            match &expr.kind {
                TypedExprKind::ClassValue { class } => {
                    assert_eq!(expr.ty, Type::Unknown);
                    Some(class)
                }
                _ => None,
            }
        })
        .collect();
    assert_eq!(class_values, [&prelude("Set")]);
    let source = "const m = Map;\n";
    assert_eq!(
        refused(source),
        [not_lowered(source, "Map", "the type `typeof Map`")]
    );
    // A script's class read as a value is refused with no such note (row
    // `class-values`).
    let source = "class C {}\nconst c = C;\n";
    let found = refused(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(
        found[0].message,
        not_lowered(source, "C", "the class `C` read as a value").message
    );
    assert!(
        found[0]
            .notes
            .iter()
            .all(|(_, note)| !note.contains("INT-071") && !note.contains("`ClassValue`")),
        "{found:#?}"
    );
    // The class's constructor type is a class's (`typeof C` of the
    // script's, row `class-values`); a `new` of it and its instances lower.
    // The rule of construct signatures (PRF-013) lets it through with the
    // feature on: the refusal says the feature lifts the rejection only.
    let source = "type M = typeof Map;\n";
    assert_eq!(
        refused(source),
        [with_runtime_note(
            not_lowered(source, "typeof Map", "the type `typeof Map`"),
            "construct signatures and classes read as values",
            "class-values"
        )]
    );
    lowered("const m = new Map<string, number>();\nconst n: number = m.size;\n");
}

#[test]
fn a_narrowed_property_and_a_narrowed_value_are_narrowed_reads() {
    // The declaration gives the plain read's type; the checker's narrowed
    // type differs: the `Narrowed` around the property's read, of the path
    // `s.length` (INT-030).
    let source = "function f(s: string): number {\n  if (s.length === 3) {\n    return s.length;\n  }\n  return 0;\n}\n";
    let typed_ast = lowered(source);
    let (path, read, ty) = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::Narrowed { path, source, .. } => {
            Some((path, typed_ast.try_expr(*source).unwrap(), &expr.ty))
        }
        _ => None,
    });
    assert_eq!(*ty, Type::NumberLiteral(LiteralF64(3.0)));
    assert_eq!(read.ty, Type::Number);
    assert!(
        matches!(&read.kind, TypedExprKind::InterfacePropertyAccess { iface, name, .. }
            if *iface == prelude("String") && name.name == "length"),
        "{read:?}"
    );
    assert_eq!(
        path.chain,
        [submilli_front_end::narrowing::PathElem::Field(
            "length".to_string()
        )]
    );
    assert!(
        matches!(&path.root, BindingId::Local { name, .. } if name == "s"),
        "{path:?}"
    );
    // A constant of the global scope, by its name or as a member of its
    // namespace, is a narrowed read (INT-006): the `GlobalRef` at the
    // declaration's type, cast to the checker's.
    for (source, value, narrowed) in [
        (
            "function f(): number {\n  if (Math.PI === 3) {\n    return Math.PI;\n  }\n  return 0;\n}\n",
            submilli_front_end::mangle::extend(&prelude("Math"), "PI"),
            3.0,
        ),
        (
            "function f(): number {\n  if (Infinity === 1) {\n    return Infinity;\n  }\n  return 0;\n}\n",
            prelude("Infinity"),
            1.0,
        ),
    ] {
        let typed_ast = lowered(source);
        let (path, read, ty) = only(&typed_ast, |expr| match &expr.kind {
            TypedExprKind::Narrowed { path, source, .. } => {
                Some((path, typed_ast.try_expr(*source).unwrap(), &expr.ty))
            }
            _ => None,
        });
        assert_eq!(*ty, Type::NumberLiteral(LiteralF64(narrowed)), "{source}");
        assert_eq!(read.ty, Type::Number, "{source}");
        let TypedExprKind::GlobalRef { mangled, .. } = &read.kind else {
            panic!("{read:?}");
        };
        assert_eq!(*mangled, value, "{source}");
        assert_eq!(
            *path,
            ReferencePath::root(BindingId::Global(mangled.clone())),
            "{source}"
        );
    }
}

// ---------------------------------------------------------------------
// Declarations a caller supplies
// ---------------------------------------------------------------------

const KIT: &str = "@acme/kit";

fn kit_name(name: &str) -> MangledName {
    submilli_front_end::mangle::package_symbol(KIT, name)
}

fn function(name: &str, params: Vec<Param>, ret: Type) -> (String, ValueSymbol) {
    function_of(name, GenericParameters::default(), params, ret, None)
}

fn function_of(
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
            mangled_name: kit_name(name),
            declaration_span: Span::at(FileId(0)),
            kind: ValueKind::Function {
                overloads: Vec::new(),
                generics,
                params,
                ret,
                type_predicate,
                doc: None,
            },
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

fn interface(
    name: &str,
    methods: Vec<(&str, MethodSig)>,
    properties: Vec<(&str, Type)>,
) -> (String, TypeSymbol) {
    (
        name.to_string(),
        TypeSymbol {
            name: name.to_string(),
            mangled_name: kit_name(name),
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
                properties: properties
                    .into_iter()
                    .map(|(name, ty)| {
                        (
                            name.to_string(),
                            PropertySig {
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
                dispatch: Dispatch::VTable,
                doc: None,
            },
            type_only: false,
        },
    )
}

/// `Indexed`: an interface with a member and an index signature.
fn indexed() -> (String, TypeSymbol) {
    let (name, mut symbol) = interface("Indexed", Vec::new(), vec![("kind", Type::String)]);
    if let TypeKind::Interface { index, .. } = &mut symbol.kind {
        *index = Some(submilli_front_end::IndexSignature {
            string_keyof_includes_number: false,
            key: Box::new(Type::String),
            value: Box::new(Type::String),
            readonly: false,
        });
    }
    (name, symbol)
}

/// The type alias `Id` of `string`, as a declaration names it.
fn id_alias() -> Type {
    Type::Alias {
        mangled: kit_name("Id"),
        package: submilli_front_end::Package(KIT.to_string()),
        name: "Id".to_string(),
        args: Vec::new(),
        ty: Box::new(Type::String),
    }
}

/// The declaration of the alias `Id`.
fn alias() -> (String, TypeSymbol) {
    (
        "Id".to_string(),
        TypeSymbol {
            name: "Id".to_string(),
            mangled_name: kit_name("Id"),
            declaration_span: Span::at(FileId(0)),
            kind: TypeKind::Alias {
                generics: GenericParameters::default(),
                ty: Type::String,
                doc: None,
            },
            type_only: false,
        },
    )
}

/// An object type of 300 `number` fields, and of `extra` when given.
fn wide_object(extra: Option<Type>) -> Type {
    let field = |ty| submilli_front_end::ObjectField {
        ty,
        optional: false,
        readonly: false,
        method: false,
    };
    Type::Object {
        more_indexes: Vec::new(),
        fields: (0..300)
            .map(|index| (format!("field{index}"), field(Type::Number)))
            .chain(extra.map(|ty| ("extra".to_string(), field(ty))))
            .collect(),
        index: None,
    }
}

/// `number` in `levels` arrays: a type of `levels + 1` levels.
fn nested_arrays(levels: usize) -> Type {
    (0..levels).fold(Type::Number, |element, _| array_of(element))
}

/// An interface `name` with a property `level` and a method whose
/// optional parameter's type has `levels` levels: the method's function
/// type in the interface's runtime test is two levels deeper (the
/// function, and the `undefined` the parameter may hold too).
fn deep(name: &str, levels: usize) -> (String, TypeSymbol) {
    interface(
        name,
        vec![(
            "run",
            method(
                vec![Param::optional("x", nested_arrays(levels - 1))],
                Type::Number,
            ),
        )],
        vec![("level", Type::Number)],
    )
}

/// `Weak`: `length`, which an array has too, and an optional `hint`, which
/// nothing must have.
fn weak() -> (String, TypeSymbol) {
    let (name, mut symbol) = interface(
        "Weak",
        Vec::new(),
        vec![("length", Type::Number), ("hint", Type::String)],
    );
    if let TypeKind::Interface { properties, .. } = &mut symbol.kind
        && let Some(hint) = properties.get_mut("hint")
    {
        hint.optional = true;
    }
    (name, symbol)
}

/// `Phantom<T>`: an interface whose members do not name its type
/// parameter.
fn phantom() -> (String, TypeSymbol) {
    let (name, mut symbol) = interface("Phantom", Vec::new(), vec![("tag", Type::String)]);
    if let TypeKind::Interface { generics, .. } = &mut symbol.kind {
        *generics = GenericParameters::unconstrained(vec!["T".to_string()]);
    }
    (name, symbol)
}

fn interface_ref(name: &str) -> Type {
    Type::InterfaceRef {
        mangled: kit_name(name),
        package: submilli_front_end::Package(KIT.to_string()),
        name: name.to_string(),
        args: Vec::new(),
    }
}

fn constant(name: &str, ty: Type) -> (String, ValueSymbol) {
    (
        name.to_string(),
        ValueSymbol {
            name: name.to_string(),
            mangled_name: kit_name(name),
            declaration_span: Span::at(FileId(0)),
            kind: ValueKind::Const { ty, doc: None },
        },
    )
}

/// `@acme/kit`: functions and an interface `Tool` (a value `tool`) of the
/// forms the runtime's own declarations have none of.
fn kit() -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package(KIT);
    let generic = GenericParameters::unconstrained(vec!["T".to_string()]);
    let var = Type::TypeVar("T".to_string());
    declaration.values.extend([
        // Every parameter has a default.
        function(
            "defaults",
            vec![
                Param::with_default("n", Type::Number, DefaultValue::Number(7.0)),
                Param::with_default("s", Type::String, DefaultValue::String("d".to_string())),
                Param::with_default("b", Type::Boolean, DefaultValue::Boolean(true)),
                Param::with_default(
                    "z",
                    Type::union(vec![Type::Number, Type::Null]),
                    DefaultValue::Null,
                ),
                Param::with_default(
                    "o",
                    Type::Number,
                    DefaultValue::OmittedNumber {
                        omitted: 3.0,
                        undefined: 0.0,
                    },
                ),
                Param::with_default(
                    "t",
                    Type::String,
                    DefaultValue::OmittedString("omitted".to_string()),
                ),
                Param::optional("u", Type::union(vec![Type::Number, Type::Undefined])),
            ],
            Type::Number,
        ),
        function(
            "list",
            vec![Param::with_default(
                "xs",
                array_of(Type::Number),
                DefaultValue::EmptyArray,
            )],
            Type::Number,
        ),
        function(
            "tools",
            vec![Param::rest("tools", array_of(interface_ref("Tool")))],
            Type::Number,
        ),
        function_of(
            "first",
            generic,
            vec![Param::new("x", var.clone())],
            var,
            None,
        ),
        function_of(
            "isText",
            GenericParameters::default(),
            vec![Param::new("x", Type::Unknown)],
            Type::Boolean,
            Some(TypePredicate {
                kind: submilli_front_end::PredicateKind::Guard,
                parameter_index: 0,
                asserted_type: Type::String,
                subject: submilli_front_end::PredicateSubject::Parameter,
            }),
        ),
        function("one", Vec::new(), Type::Number),
        // A rest parameter that is not the last one.
        function(
            "odd",
            vec![
                Param::rest("xs", array_of(Type::Number)),
                Param::new("last", Type::Number),
            ],
            Type::Number,
        ),
        constant("tool", interface_ref("Tool")),
        constant("broad", interface_ref("Broad")),
        constant("plain", interface_ref("Plain")),
        constant("sized", interface_ref("Sized")),
        constant("indexed", interface_ref("Indexed")),
        constant("weak", interface_ref("Weak")),
        constant(
            "phantom",
            Type::InterfaceRef {
                mangled: kit_name("Phantom"),
                package: submilli_front_end::Package(KIT.to_string()),
                name: "Phantom".to_string(),
                args: vec![Type::Number],
            },
        ),
    ]);
    declaration.values.extend(kit_extremes());
    declaration.values.extend(kit_named_types());
    declaration.values.extend(kit_other_forms());
    declaration.types.extend(kit_types());
    declaration
}

/// The values of `@acme/kit` with long texts and large or deep types.
fn kit_extremes() -> Vec<(String, ValueSymbol)> {
    vec![
        // Long texts and types, which a refusal quotes shortened: a
        // function of a long name whose parameter of a long name has a
        // default that does not fit it, `[]` of a number, which no call
        // splices (upstream checks it where it builds a declaration).
        function(
            &"g".repeat(300),
            vec![Param::with_default(
                "p".repeat(300),
                Type::Number,
                DefaultValue::EmptyArray,
            )],
            Type::Number,
        ),
        function(
            "wide",
            vec![Param::rest(
                "xs",
                array_of(wide_object(Some(interface_ref("Tool")))),
            )],
            Type::Number,
        ),
        constant("either", Type::union(vec![Type::String, wide_object(None)])),
        // A rest parameter of arrays nested as deep as a type may be.
        function(
            "deep",
            vec![Param::rest("xs", nested_arrays(511))],
            Type::Number,
        ),
        constant("deeper", interface_ref("Deeper")),
        // A value that may hold a function (`kit.maybeFn?.()`, whose
        // receiver is the package's namespace, which has no value to hold).
        constant(
            "maybeFn",
            Type::union(vec![
                Type::Function {
                    generics: GenericParameters::default(),
                    params: Vec::new(),
                    optional: 0,
                    ret: Box::new(Type::Number),
                    predicate: None,
                    has_rest: false,
                },
                Type::Undefined,
            ]),
        ),
        // A rest parameter of a wide structural type after a fixed one.
        function(
            "spread",
            vec![
                Param::new("n", Type::Number),
                Param::rest("xs", array_of(wide_object(None))),
            ],
            Type::Number,
        ),
        // A parameter whose type accepts `void` may be left out.
        function(
            "voided",
            vec![Param::new("x", Type::union(vec![Type::Void, Type::Number]))],
            Type::Number,
        ),
        // A value and a result named by a type alias.
        constant("id", id_alias()),
        function("mkId", Vec::new(), id_alias()),
        constant("big", interface_ref("Big")),
        // Parameters whose declared types hold an interface: maybe one, a
        // constructor's, one a string satisfies, and a union with one.
        function(
            "maybeLevel",
            vec![Param::optional(
                "of",
                Type::union(vec![interface_ref("Leveled"), Type::Undefined]),
            )],
            Type::Number,
        ),
        function(
            "runIt",
            vec![Param::optional(
                "b",
                Type::union(vec![
                    Type::prelude_interface("BooleanConstructor", Vec::new()),
                    Type::Undefined,
                ]),
            )],
            Type::Boolean,
        ),
        function(
            "sizeOf",
            vec![Param::new("of", interface_ref("Sized"))],
            Type::Number,
        ),
        function(
            "levelOr",
            vec![Param::new(
                "of",
                Type::union(vec![interface_ref("Leveled"), Type::Number]),
            )],
            Type::Number,
        ),
        // An interface whose members another has too, a value of it, and
        // a function that takes one.
        constant("leveled", interface_ref("Leveled")),
        function(
            "levelOf",
            vec![Param::new("of", interface_ref("Leveled"))],
            Type::Number,
        ),
        // A function named as an intrinsic is.
        function(
            "assert",
            vec![Param::new("condition", Type::Boolean)],
            Type::Void,
        ),
        constant("factory", interface_ref("Factory")),
    ]
}

/// The values of `@acme/kit` whose declared types are not the lowering of
/// the types the checker reads from their rendered declarations: a
/// refinement, `-0`, a read-only view of a primitive.
fn kit_other_forms() -> Vec<(String, ValueSymbol)> {
    let refinement = Type::Refined {
        original: Box::new(Type::Unknown),
        ty: Box::new(Type::String),
    };
    vec![
        constant("refined", refinement.clone()),
        function("refine", Vec::new(), refinement),
        constant(
            "zero",
            Type::NumberLiteral(submilli_front_end::types::LiteralF64(-0.0)),
        ),
        constant("fixed", Type::Readonly(Box::new(Type::Number))),
        // A rest parameter of tuples, and one of unions.
        function(
            "pairs",
            vec![Param::rest(
                "xs",
                array_of(Type::tuple(vec![Type::Number, array_of(Type::BigInt)])),
            )],
            Type::Number,
        ),
        function(
            "mixed",
            vec![Param::rest(
                "xs",
                array_of(Type::union(vec![Type::Number, array_of(Type::Uint8Array)])),
            )],
            Type::Number,
        ),
    ]
}

/// The values of `@acme/kit` whose types only their declarations name.
fn kit_named_types() -> Vec<(String, ValueSymbol)> {
    vec![
        // A value named by a reference to the alias.
        constant(
            "aka",
            Type::AliasRef {
                mangled: kit_name("Id"),
                package: submilli_front_end::Package(KIT.to_string()),
                name: "Id".to_string(),
                args: Vec::new(),
            },
        ),
        // Rest parameters whose element types hold arrays in a function's
        // parameter and result, in an object's field and in an index
        // signature's value.
        function(
            "callbacks",
            vec![Param::rest(
                "xs",
                array_of(Type::Function {
                    generics: GenericParameters::default(),
                    params: vec![array_of(Type::Null)],
                    optional: 0,
                    ret: Box::new(array_of(Type::Undefined)),
                    predicate: None,
                    has_rest: false,
                }),
            )],
            Type::Number,
        ),
        function(
            "records",
            vec![Param::rest(
                "xs",
                array_of(Type::Object {
                    more_indexes: Vec::new(),
                    fields: [(
                        "list".to_string(),
                        submilli_front_end::ObjectField {
                            ty: array_of(Type::Boolean),
                            optional: false,
                            readonly: false,
                            method: false,
                        },
                    )]
                    .into_iter()
                    .collect(),
                    index: None,
                }),
            )],
            Type::Number,
        ),
        function(
            "tables",
            vec![Param::rest(
                "xs",
                array_of(Type::Object {
                    more_indexes: Vec::new(),
                    fields: std::collections::BTreeMap::new(),
                    index: Some(submilli_front_end::IndexSignature {
                        string_keyof_includes_number: false,
                        key: Box::new(Type::String),
                        value: Box::new(array_of(Type::String)),
                        readonly: false,
                    }),
                }),
            )],
            Type::Number,
        ),
    ]
}

/// `Big`: a property of a bigint literal type, which the back end tests
/// by its representation, one that may be written, and a method with an
/// optional and a rest parameter.
fn big() -> (String, TypeSymbol) {
    let (name, mut symbol) = interface(
        "Big",
        vec![(
            "varied",
            method(
                vec![
                    Param::optional("a", Type::union(vec![Type::Number, Type::Undefined])),
                    Param::rest("rest", array_of(Type::Number)),
                ],
                Type::Number,
            ),
        )],
        vec![
            ("one", Type::BigIntLiteral("1".to_string())),
            ("count", Type::Number),
        ],
    );
    if let TypeKind::Interface { properties, .. } = &mut symbol.kind
        && let Some(count) = properties.get_mut("count")
    {
        count.readonly = false;
    }
    (name, symbol)
}

/// The interfaces of `@acme/kit`.
fn kit_types() -> Vec<(String, TypeSymbol)> {
    let generic = GenericParameters::unconstrained(vec!["T".to_string()]);
    let generic_method = MethodSig {
        generics: generic,
        ..method(Vec::new(), Type::Number)
    };
    let optional_method = MethodSig {
        optional: true,
        ..method(Vec::new(), Type::Number)
    };
    let guard = MethodSig {
        predicate: Some(TypePredicate {
            kind: submilli_front_end::PredicateKind::Guard,
            parameter_index: 0,
            asserted_type: Type::String,
            subject: submilli_front_end::PredicateSubject::Parameter,
        }),
        ..method(vec![Param::new("x", Type::Unknown)], Type::Boolean)
    };
    vec![
        interface(
            "Tool",
            vec![
                (
                    "run",
                    method(vec![Param::new("n", Type::Number)], Type::Number),
                ),
                ("pick", generic_method),
                ("maybe", optional_method),
                ("isText", guard),
                ("anything", method(Vec::new(), Type::Unknown)),
                (
                    "either",
                    method(
                        vec![Param::new(
                            "x",
                            Type::union(vec![Type::Number, Type::String]),
                        )],
                        Type::union(vec![Type::Number, Type::String]),
                    ),
                ),
            ],
            vec![("level", Type::Number)],
        ),
        // No member tells it from a string or an array: `length` alone.
        interface("Sized", Vec::new(), vec![("length", Type::Number)]),
        // A member that names another declaration.
        interface("Plain", Vec::new(), vec![("tool", interface_ref("Tool"))]),
        indexed(),
        // A method type of 512 levels, the most a type may have, and one
        // of 513.
        deep("Deep", 510),
        deep("Deeper", 511),
        alias(),
        weak(),
        phantom(),
        big(),
        interface("Leveled", Vec::new(), vec![("level", Type::Number)]),
        // A property of a long type.
        interface(
            "Broad",
            Vec::new(),
            vec![("either", Type::union(vec![Type::String, wide_object(None)]))],
        ),
        // A method whose name the renderer writes as a string.
        interface(
            "Factory",
            vec![(
                "new",
                method(vec![Param::new("n", Type::Number)], Type::Number),
            )],
            vec![("made", Type::Number)],
        ),
    ]
}

/// The typed AST and the diagnostics of the script `source` inferred with
/// the runtime's declarations and `@acme/kit`.
fn with_kit(source: &str) -> (TypedAst, Vec<Diagnostic>) {
    let (tree, diagnostics) = SyntaxTree::parse(source, FILE).unwrap();
    assert_eq!(diagnostics, []);
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain([kit()]).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    infer_with_features(Features::ALL, source, "main", &tree, &refs, &[]).unwrap()
}

const IMPORT: &str = "import * as kit from \"@acme/kit\";\n";

#[test]
fn a_property_of_an_interface_of_the_global_scope_is_written_by_name() {
    // A writable property of a package's interface is written as a field
    // of the value, which the back end writes through the interface's
    // setter where it declares one (INT-030, D-243).
    let mut declaration = kit();
    let indexed = declaration.types.get_mut("Indexed").unwrap();
    let TypeKind::Interface { properties, .. } = &mut indexed.kind else {
        panic!("an interface");
    };
    for property in properties.values_mut() {
        property.readonly = false;
    }
    let source = format!("{IMPORT}kit.indexed.kind = \"k\";\n");
    let (tree, diagnostics) = SyntaxTree::parse(&source, FILE).unwrap();
    assert_eq!(diagnostics, []);
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain([declaration]).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    let (typed_ast, diagnostics) =
        infer_with_features(Features::ALL, &source, "main", &tree, &refs, &[]).unwrap();
    assert_eq!(diagnostics, []);
    let written = typed_ast
        .stmt_ids()
        .unwrap()
        .filter_map(|id| match &typed_ast.try_stmt(id).unwrap().kind {
            TypedStmtKind::AssignField { receiver, name, .. } => Some((
                typed_ast.try_expr(*receiver).unwrap().ty.clone(),
                name.name.clone(),
            )),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(written.len(), 1, "{written:?}");
    assert_eq!(written[0].1, "kind");
    assert!(
        matches!(&written[0].0, Type::InterfaceRef { name, .. } if name == "Indexed"),
        "{written:?}"
    );
}

#[test]
fn each_kind_of_default_is_spliced() {
    let source = format!("{IMPORT}const n = kit.defaults();\n");
    let (typed_ast, diagnostics) = with_kit(&source);
    assert_eq!(diagnostics, []);
    let args = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::Call { mangled, args, .. } => {
            assert_eq!(*mangled, kit_name("defaults"));
            Some(args)
        }
        _ => None,
    });
    let spliced: Vec<(&TypedExprKind, &Type)> = args
        .iter()
        .map(|id| {
            let expr = at(&typed_ast, *id);
            (&expr.kind, &expr.ty)
        })
        .collect();
    assert_eq!(
        spliced,
        [
            (&TypedExprKind::Number(7.0), &Type::Number),
            (&TypedExprKind::String("d".to_string()), &Type::String),
            (&TypedExprKind::Boolean(true), &Type::Boolean),
            (&TypedExprKind::Null, &Type::Null),
            // The value of an omitted argument, not of `undefined`.
            (&TypedExprKind::Number(3.0), &Type::Number),
            (&TypedExprKind::String("omitted".to_string()), &Type::String),
            // An optional parameter of no default.
            (&TypedExprKind::Undefined, &Type::Undefined),
        ]
    );
    // The written arguments keep their places.
    let source = format!("{IMPORT}const n = kit.defaults(1, \"s\");\n");
    let (typed_ast, diagnostics) = with_kit(&source);
    assert_eq!(diagnostics, []);
    let args = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::Call { args, .. } => Some(args),
        _ => None,
    });
    let kinds: Vec<&TypedExprKind> = args.iter().map(|id| &at(&typed_ast, *id).kind).collect();
    assert_eq!(
        kinds[..3],
        [
            &TypedExprKind::Number(1.0),
            &TypedExprKind::String("s".to_string()),
            &TypedExprKind::Boolean(true)
        ]
    );
    assert_eq!(kinds.len(), 7);
}

#[test]
fn a_callers_interface_is_dispatched_through_its_vtable() {
    let source = format!("{IMPORT}const n = kit.tool.run(1);\nconst level = kit.tool.level;\n");
    let (typed_ast, diagnostics) = with_kit(&source);
    assert_eq!(diagnostics, []);
    let (iface, receiver) = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::MethodCall {
            iface, receiver, ..
        } => Some((iface, &at(&typed_ast, *receiver).kind)),
        _ => None,
    });
    assert_eq!(*iface, kit_name("Tool"));
    // The value of a package's namespace is named, not read through it.
    assert!(
        matches!(receiver, TypedExprKind::GlobalRef { mangled, .. } if *mangled == kit_name("tool"))
    );
    // A property of an interface dispatched through a vtable is a field of
    // the object of its shape: the back end has no getter to name.
    let (field, receiver) = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::FieldAccess { receiver, name, .. } => {
            Some((name.name.as_str(), &at(&typed_ast, *receiver).kind))
        }
        _ => None,
    });
    assert_eq!(field, "level");
    assert!(matches!(receiver, TypedExprKind::GlobalRef { .. }));
    assert_eq!(expressions(&typed_ast).len(), 5);
    // `?.` through a bound that is such an interface: the bound holds no
    // null or undefined, so the read is the field of the view (INT-062).
    let source = format!(
        "{IMPORT}function f<T extends kit.Tool>(x: T): number {{\n  return x?.level;\n}}\n"
    );
    let (chained, diagnostics) = with_kit(&source);
    assert_eq!(diagnostics, []);
    let (receiver, ty) = only(&chained, |expr| match &expr.kind {
        TypedExprKind::FieldAccess { receiver, name, .. } if name.name == "level" => {
            Some((*receiver, &expr.ty))
        }
        _ => None,
    });
    assert_eq!(*ty, Type::Number);
    assert_eq!(at(&chained, receiver).ty, refined(interface_ref("Tool")));
    // A result declared `unknown` comes back in the erased slot: the call
    // boxes nothing and casts its result to the declared type.
    let source = format!("{IMPORT}const u = kit.tool.anything();\n");
    let (boxed, diagnostics) = with_kit(&source);
    assert_eq!(diagnostics, []);
    let (args, return_cast, ty) = only(&boxed, |expr| match &expr.kind {
        TypedExprKind::GenericMethodCall {
            args, return_cast, ..
        } => Some((args, return_cast, &expr.ty)),
        _ => None,
    });
    assert!(args.is_empty());
    assert_eq!((return_cast, ty), (&Some(Type::Unknown), &Type::Unknown));
    // A user's interface is dispatched through a vtable: an object of its
    // shape satisfies it.
    let Some(FieldNarrowingTest::Interface(test)) =
        typed_ast.runtime_type_tests.get(&interface_ref("Tool"))
    else {
        panic!("{:#?}", typed_ast.runtime_type_tests);
    };
    assert!(test.shape_allowed);
    assert!(test.non_shape_carriers.is_empty());
    // A method with type parameters of its own is a member of its generic
    // function type (upstream's `method_value_type`, INT-049).
    assert_eq!(
        test.members.keys().map(String::as_str).collect::<Vec<_>>(),
        [
            "anything", "either", "isText", "level", "maybe", "pick", "run"
        ]
    );
    assert!(test.members["pick"].ty.is_generic_function(), "{test:#?}");
    assert!(test.methods.contains("pick"));
    assert!(test.members["maybe"].optional && !test.members["level"].method);
    // A union among the members is tested structurally, and has no shape
    // in the tree, which holds no value of it.
    let either = Type::union(vec![Type::Number, Type::String]);
    assert_eq!(
        typed_ast.runtime_type_tests.get(&either),
        Some(&FieldNarrowingTest::Shape(either))
    );
    assert!(typed_ast.shapes.is_empty());
}

#[test]
fn a_callers_methods_are_called_under_optional_chains() {
    // INT-062: a caller's optional method called through `?.()` is the
    // function its object holds, held and tested (the caller's vtable has
    // no method of its own to call); one through a bound that holds no
    // `undefined` is the plain call.
    let source = format!("{IMPORT}const n = kit.tool.maybe?.();\n");
    let (typed_ast, diagnostics) = with_kit(&source);
    assert_eq!(diagnostics, []);
    let present = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::Ternary { else_, .. } => Some(*else_),
        _ => None,
    });
    let TypedExprKind::CallClosure {
        callee, receiver, ..
    } = &at(&typed_ast, present).kind
    else {
        panic!("{:?}", at(&typed_ast, present));
    };
    assert!(matches!(
        at(&typed_ast, *callee).kind,
        TypedExprKind::Narrowed { .. }
    ));
    // The package's value the method was read off is held and passed as
    // `this`, as JavaScript passes it (INT-054, CD-020 (b)).
    let Some(receiver) = receiver else {
        panic!("a receiver");
    };
    assert!(matches!(
        &at(&typed_ast, *receiver).kind,
        TypedExprKind::LocalRef { ident, .. } if ident.name.starts_with("#object_")
    ));
    // A member of the package's namespace: the namespace has no value to
    // hold (CD-018), so the call passes none.
    // (By its symbol, and through a comma by its type.)
    for source in [
        format!("{IMPORT}const n = kit.maybeFn?.();\n"),
        format!(
            "{IMPORT}function g(): number {{\n  return 1;\n}}\nconst n = (g(), kit).maybeFn?.();\n"
        ),
    ] {
        let (typed_ast, diagnostics) = with_kit(&source);
        assert_eq!(diagnostics, [], "{source}");
        let present = only(&typed_ast, |expr| match &expr.kind {
            TypedExprKind::Ternary { else_, .. } => Some(*else_),
            _ => None,
        });
        assert!(
            matches!(
                &at(&typed_ast, present).kind,
                TypedExprKind::CallClosure { receiver: None, .. }
            ),
            "{source}"
        );
    }
    let source = format!(
        "{IMPORT}function f<T extends kit.Tool>(x: T): number {{\n  return x?.run(1);\n}}\n"
    );
    let (typed_ast, diagnostics) = with_kit(&source);
    assert_eq!(diagnostics, []);
    assert!(!expressions(&typed_ast).into_iter().any(|expr| matches!(
        expr.kind,
        TypedExprKind::Ternary { .. } | TypedExprKind::OptionalChain { .. }
    )));
}

#[test]
fn each_declaration_beside_the_lowering_is_refused_at_its_call() {
    // A rest parameter a declaration misplaces, which the checker reads as
    // an array parameter.
    let source = format!("{IMPORT}const n = kit.odd([1], 2);\n");
    let (typed_ast, diagnostics) = with_kit(&source);
    assert!(typed_ast.globals.is_empty(), "{source}");
    assert_eq!(
        diagnostics,
        [not_lowered(
            &source,
            "kit.odd([1], 2)",
            "a call that packs its arguments into `number[]`"
        )],
        "{source}"
    );
    // A value of a package named after the operand of a comma: the
    // operand first, then the value's member (INT-054).
    let source = format!("{IMPORT}const n = (kit.one(), kit).tool.level;\n");
    let (_, diagnostics) = with_kit(&source);
    assert_eq!(diagnostics, [], "{source}");
}

#[test]
fn a_generic_function_and_a_type_guard_of_a_package_are_called_as_their_declarations_say() {
    // INT-036: a generic function of a package is a `GenericCall` with the
    // type arguments the check resolved, written or inferred, its
    // argument and its result in the erased slot; a type guard's call
    // carries its predicate; a generic method of a caller's interface
    // takes its own type arguments (upstream's `infer_generic_call`,
    // `infer_generic_method_call`).
    let source = format!(
        "{IMPORT}const v: number = 2;\nconst n = kit.first(v);\nconst s = kit.first<string>(\"a\");\nconst b = kit.isText(v);\nconst p = kit.tool.pick<bigint>();\nconst t = kit.tool.isText(v);\n"
    );
    let (typed_ast, diagnostics) = with_kit(&source);
    assert_eq!(diagnostics, []);
    assert_eq!(
        common::described_calls(&typed_ast),
        [
            "@acme/kit#first<number>(boxed) as number: number",
            "@acme/kit#first<string>(boxed) as string: string",
            "@acme/kit#isText(1) [Guard of 0: string]: boolean",
            "@acme/kit#Tool.pick<bigint>(): number",
            "@acme/kit#Tool.isText<>(boxed) [Guard of 0: string]: boolean",
        ]
    );
    // Each type argument has its runtime test, which the callee asks for.
    for ty in [Type::Number, Type::String, Type::BigInt] {
        assert!(typed_ast.runtime_type_tests.contains_key(&ty), "{ty}");
    }
    // An optional method that TypeScript is told is present is called as
    // any (`maybe!()`; the pin's TS2722 without the assertion).
    let source = format!("{IMPORT}const n = kit.tool.maybe!();\nconst m = (kit.tool.maybe)!();\n");
    let (typed_ast, diagnostics) = with_kit(&source);
    assert_eq!(diagnostics, []);
    let calls: Vec<&str> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::MethodCall { iface, member, .. } if *iface == kit_name("Tool") => {
                Some(member_label(member))
            }
            _ => None,
        })
        .collect();
    assert_eq!(calls, ["maybe", "maybe"]);
}

// ---------------------------------------------------------------------
// The typed tree's height
// ---------------------------------------------------------------------

const TOO_TALL: &str = "lowered expression nesting exceeds the compiler limit of 1024 levels";

/// The limit `source` fails with.
fn limit_of(source: &str) -> String {
    let failure = typecheck_checked(source, FILE).unwrap_err();
    match failure.fatal {
        Some(CompilerFailure::Limit { message, .. }) => message,
        other => panic!("{other:?} {:?}", failure.diagnostics),
    }
}

/// `0 + (0 + (… inner))` with `levels` additions in a function's `return`:
/// `inner` is at level `levels + 3` of the typed tree.
fn nested(header: &str, levels: usize, inner: &str) -> String {
    format!(
        "{header} {{\n  return {}{inner}{};\n}}\n",
        "0 + (".repeat(levels),
        ")".repeat(levels)
    )
}

#[test]
fn each_level_the_lowering_adds_counts_to_the_trees_height() {
    let main = "function main(): number";
    // A rest parameter's array is a level below its call.
    lowered(&nested(main, 1020, "Math.max()"));
    assert_eq!(limit_of(&nested(main, 1021, "Math.max()")), TOO_TALL);
    // An argument of a rest parameter is a level below the array.
    lowered(&nested(main, 1019, "Math.max(1)"));
    assert_eq!(limit_of(&nested(main, 1020, "Math.max(1)")), TOO_TALL);
    // An argument of a fixed parameter is a level below its call.
    lowered(&nested(main, 1020, "Math.floor(1)"));
    assert_eq!(limit_of(&nested(main, 1021, "Math.floor(1)")), TOO_TALL);
    // A receiver is a level below its member.
    lowered(&nested(main, 1020, "\"a\".length"));
    assert_eq!(limit_of(&nested(main, 1021, "\"a\".length")), TOO_TALL);
    // The view through a bound is a level between a member and its value.
    let generic = "function f<T extends string>(x: T): number";
    lowered(&nested(generic, 1019, "x.length"));
    assert_eq!(limit_of(&nested(generic, 1020, "x.length")), TOO_TALL);
    lowered(&nested(generic, 1019, "x.indexOf(\"a\", 0)"));
    assert_eq!(
        limit_of(&nested(generic, 1020, "x.indexOf(\"a\", 0)")),
        TOO_TALL
    );
    // A chain's two parts are two levels below it, as the back end nests
    // each part in the one before it; its base is one level below it.
    lowered(&nested(generic, 1019, "x?.length"));
    assert_eq!(limit_of(&nested(generic, 1020, "x?.length")), TOO_TALL);
    // A generic call's argument.
    let id = "function id<T>(x: T): T {\n  return x;\n}\n";
    lowered(&format!("{id}{}", nested(main, 1020, "id(1)")));
    assert_eq!(
        limit_of(&format!("{id}{}", nested(main, 1021, "id(1)"))),
        TOO_TALL
    );
}

#[test]
fn a_spliced_default_is_a_level_below_its_call() {
    let failure = |levels: usize| {
        let source = format!(
            "{IMPORT}{}",
            nested("function main(): number", levels, "kit.defaults()")
        );
        let (tree, _) = SyntaxTree::parse(&source, FILE).unwrap();
        let all: Vec<PackageDeclaration> = runtime().into_iter().chain([kit()]).collect();
        let refs: Vec<&PackageDeclaration> = all.iter().collect();
        infer_with_features(Features::ALL, &source, "main", &tree, &refs, &[])
            .map(|(_, diagnostics)| diagnostics)
            .map_err(|error| match error.fatal {
                Some(CompilerFailure::Limit { message, .. }) => message,
                other => panic!("{other:?}"),
            })
    };
    assert_eq!(failure(1020), Ok(Vec::new()));
    assert_eq!(failure(1021), Err(TOO_TALL.to_string()));
}

// ---------------------------------------------------------------------
// Bounds on what a refusal quotes and on the work of a type
// ---------------------------------------------------------------------

#[test]
fn a_narrowed_path_of_a_packages_value_is_rooted_at_the_value() {
    // `kit.broad.either` narrowed: the path's root is the package's value
    // (`kit.broad`, read by its mangled name), the step its property
    // (INT-030).
    let source = format!(
        "{IMPORT}function f(): number {{\n  if (typeof kit.broad.either === \"string\") {{\n    return kit.broad.either.length;\n  }}\n  return 0;\n}}\n"
    );
    let (typed_ast, diagnostics) = with_kit(&source);
    assert_eq!(diagnostics, []);
    let path = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::Narrowed { path, .. } => Some(path),
        _ => None,
    });
    assert_eq!(path.root, BindingId::Global(kit_name("broad")));
    assert_eq!(
        path.chain,
        [submilli_front_end::narrowing::PathElem::Field(
            "either".to_string()
        )]
    );
}

#[test]
fn a_refusal_quotes_a_long_name_or_type_shortened() {
    // A declaration's name is as long as its author made it, and an alias
    // lets a script name it shortly at every use: here a parameter's.
    let long = "g".repeat(300);
    let source =
        format!("import {{ {long} as g }} from \"@acme/kit\";\nconst a = g();\nconst b = g();\n");
    let (_, diagnostics) = with_kit(&source);
    let quoted = format!("{}…", "p".repeat(80));
    let expected = not_lowered(
        &source,
        "g()",
        &format!("a call that leaves out the argument `{quoted}`"),
    );
    assert_eq!(diagnostics.len(), 2);
    assert_eq!(diagnostics[0], expected);
    // A narrowed read in an optional chain lowers (INT-062), long as its
    // declared type is.
    let source = format!(
        "{IMPORT}function f<T extends kit.Broad>(b: T): number {{\n  if (typeof b?.either === \"string\") {{\n    return b?.either.length;\n  }}\n  return 0;\n}}\n"
    );
    let (_, diagnostics) = with_kit(&source);
    assert_eq!(diagnostics, []);
    // A member's own text, too.
    let receiver = format!("\"a\"{}", ".trim()".repeat(40));
    let source = format!("const f = {receiver}.toUpperCase;\n");
    let diagnostics = refused(&source);
    assert!(
        diagnostics[0].message.len() < 200 && diagnostics[0].message.contains('…'),
        "{}",
        diagnostics[0].message
    );
}

#[test]
fn a_type_met_again_brings_no_new_work_for_its_shapes() {
    // A rest parameter whose arrays nest 511 levels: each call packs its
    // arguments into one. The shapes of the type are collected at the
    // first call; a later one asks once whether the type was met. (Walked
    // at every call, each level cloned, the calls below took 20 s.)
    let calls = "kit.deep();\n".repeat(2000);
    let source = format!("{IMPORT}{calls}");
    let started = std::time::Instant::now();
    let (typed_ast, diagnostics) = with_kit(&source);
    let elapsed = started.elapsed();
    assert_eq!(diagnostics, []);
    assert_eq!(typed_ast.shapes.len(), 511);
    assert!(elapsed < std::time::Duration::from_secs(6), "{elapsed:?}");
}

#[test]
fn the_runtime_tests_of_the_deepest_types_are_within_their_recursion() {
    // A function type 512 levels deep whose deepest type is an interface,
    // whose method's function type is 512 levels deep too: the runtime
    // tests recurse through both.
    let parameter = |interface: &str| {
        format!(
            "{}kit.{interface}{}",
            "(a: ".repeat(511),
            ") => void".repeat(511)
        )
    };
    let source = format!(
        "{IMPORT}function f(g: {}): void {{\n  g;\n}}\n",
        parameter("Deep")
    );
    let (typed_ast, diagnostics) = with_kit(&source);
    assert_eq!(diagnostics, []);
    let deepest = Type::union(vec![nested_arrays(509), Type::Undefined]);
    assert!(typed_ast.runtime_type_tests.contains_key(&deepest));
    assert!(typed_ast.runtime_type_tests.contains_key(&Type::Number));
    let Some(FieldNarrowingTest::Interface(test)) =
        typed_ast.runtime_type_tests.get(&interface_ref("Deep"))
    else {
        panic!();
    };
    assert_eq!(depth_of(&test.members["run"].ty), 512);
    // Every type of the tree's tables is within the type limits.
    assert!(
        typed_ast
            .runtime_type_tests
            .keys()
            .all(|key| depth_of(key) <= 512)
    );
    // An interface whose method's function type is deeper than a type may
    // be has no runtime test within the type limits: a value of it is the
    // limit.
    let source = format!("{IMPORT}const d = kit.deeper;\n");
    assert_eq!(
        kit_limit_of(&source),
        "type nesting exceeds the compiler limit of 512 levels"
    );
}

/// The limit the script `source` over `@acme/kit` fails with.
fn kit_limit_of(source: &str) -> String {
    let (tree, diagnostics) = SyntaxTree::parse(source, FILE).unwrap();
    assert_eq!(diagnostics, []);
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain([kit()]).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    let failure =
        infer_with_features(Features::ALL, source, "main", &tree, &refs, &[]).unwrap_err();
    match failure.fatal {
        Some(CompilerFailure::Limit { message, .. }) => message,
        other => panic!("{other:?} {:?}", failure.diagnostics),
    }
}

/// The levels of `ty`.
fn depth_of(ty: &Type) -> u32 {
    submilli_front_end::type_size::measure(ty, u64::MAX, u32::MAX)
        .unwrap()
        .depth
}

#[test]
fn the_view_through_a_bound_is_within_the_type_limits() {
    // The refinement of a type parameter by its bound is a level above the
    // bound: a bound of 511 levels is viewed, one of 512 (a valid type) is
    // the type limit at the member's receiver.
    let script = |levels: usize, member: &str| {
        format!(
            "function f<T extends {}number>(x: T): string {{\n  return x{member};\n}}\n",
            "() => ".repeat(levels - 1)
        )
    };
    let typed_ast = lowered(&script(511, ".toString()"));
    let (target, ty) = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::Cast { target_ty, .. } => Some((target_ty, &expr.ty)),
        _ => None,
    });
    assert_eq!((depth_of(target), depth_of(ty)), (512, 512));
    assert_eq!(
        limit_of(&script(512, ".toString()")),
        "type nesting exceeds the compiler limit of 512 levels"
    );
}

#[test]
fn a_declaration_named_by_a_type_alias_has_the_type_the_checker_gives_it() {
    // The checker resolves the alias of a primitive to the primitive, and
    // keeps no name for it: the value has the type TypeScript gives it
    // (INT-005). The contract's label of an alias (`Type::Alias`) is for
    // a reader of the type, and the back end reads the type without it
    // (`Type::peel`). A declaration that names the alias by a reference
    // (`Type::AliasRef`) is another matter: the back end keeps such a
    // value as a reference of no shape, so the read has the
    // declaration's own type, the reference, which stands for the same
    // type (the parity crate loads the module:
    // `a_declaration_by_an_alias_reference_compiles_and_loads`).
    let reference = Type::AliasRef {
        mangled: kit_name("Id"),
        package: submilli_front_end::Package(KIT.to_string()),
        name: "Id".to_string(),
        args: Vec::new(),
    };
    for (statement, kind, expected) in [
        ("const s: string = kit.id;", "GlobalRef", Type::String),
        ("const t = kit.mkId();", "Call", Type::String),
        ("const r: string = kit.aka;", "GlobalRef", reference),
    ] {
        let source = format!("{IMPORT}{statement}\n");
        let (typed_ast, diagnostics) = with_kit(&source);
        assert_eq!(diagnostics, [], "{statement}");
        let ty = only(&typed_ast, |expr| match (&expr.kind, kind) {
            (TypedExprKind::GlobalRef { .. }, "GlobalRef")
            | (TypedExprKind::Call { .. }, "Call") => Some(&expr.ty),
            _ => None,
        });
        assert_eq!(*ty, expected, "{statement}");
        // A read the checker did not narrow is the plain one.
        assert!(
            !expressions(&typed_ast)
                .iter()
                .any(|expr| matches!(expr.kind, TypedExprKind::Narrowed { .. })),
            "{statement}"
        );
    }
    // A read of it the checker narrowed is a narrowed read, as any other:
    // of the value as its declaration keeps it, cast to the type the
    // checker narrowed it to.
    let source = format!(
        "{IMPORT}function f(): number {{\n  if (kit.id === \"a\") {{\n    return kit.id.length;\n  }}\n  return 0;\n}}\n"
    );
    let (typed_ast, diagnostics) = with_kit(&source);
    assert_eq!(diagnostics, []);
    let (source_ty, narrowed_ty) = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::Narrowed {
            source, cast_info, ..
        } => {
            assert_eq!(cast_info.to_ty, expr.ty);
            Some((&typed_ast.try_expr(*source).unwrap().ty, &expr.ty))
        }
        _ => None,
    });
    assert_eq!(*source_ty, Type::String);
    assert_eq!(*narrowed_ty, Type::StringLiteral("a".to_string()));
}

#[test]
fn refused_calls_of_a_rest_parameter_are_an_error_each() {
    // Each call reads the rest parameter's element type before its
    // arguments are lowered, and an argument refused is an error of its
    // own at each call.
    let script = |calls: usize| {
        format!(
            "{IMPORT}{}",
            "kit.spread(({ get v() { return 1; } }).v);\n".repeat(calls)
        )
    };
    let (_, diagnostics) = with_kit(&script(100));
    assert_eq!(diagnostics.len(), 100);
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| diagnostic.message.contains("a `GetAccessor`"))
    );
}

#[test]
fn the_small_rules_of_calls_and_interfaces() {
    // A parameter whose type accepts `void` may be left out: `undefined`.
    let source = format!("{IMPORT}const n = kit.voided();\n");
    let (typed_ast, diagnostics) = with_kit(&source);
    assert_eq!(diagnostics, []);
    let args = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::Call { args, .. } => Some(args),
        _ => None,
    });
    let [spliced] = args.as_slice() else {
        panic!("{args:?}");
    };
    assert_eq!(at(&typed_ast, *spliced).kind, TypedExprKind::Undefined);
    // A generic function declared to return `unknown`: the result comes
    // back in the erased slot.
    let typed_ast =
        lowered("function hide<T>(x: T): unknown {\n  return x;\n}\nconst u = hide(1);\n");
    let return_cast = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::GenericCall { return_cast, .. } => Some(return_cast),
        _ => None,
    });
    assert_eq!(*return_cast, Some(Type::Unknown));
    // A method's function type counts its optional parameters, and a
    // union parameter boxes its argument.
    let typed_ast = lowered("const n = Number;\nconst m = n(\"3\");\n");
    let number = Type::InterfaceRef {
        mangled: prelude("NumberConstructor"),
        package: submilli_front_end::Package::prelude(),
        name: "NumberConstructor".to_string(),
        args: Vec::new(),
    };
    let Some(FieldNarrowingTest::Interface(test)) = typed_ast.runtime_type_tests.get(&number)
    else {
        panic!();
    };
    let Type::Function {
        optional, params, ..
    } = &test.members["parseInt"].ty
    else {
        panic!();
    };
    assert_eq!((*optional, params.len()), (1, 2));
    let boxed = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::GenericMethodCall { args, .. } => Some(args),
        _ => None,
    });
    assert!(matches!(
        boxed.as_slice(),
        [GenericArgument {
            is_generic: true,
            ..
        }]
    ));
    // `TextEncoder` is a class since SUB-2582 (INT-123): no interface's
    // test (an object of its shape carried one before), the class's own.
    let typed_ast = lowered("function f(e: TextEncoder): void {\n  e;\n}\n");
    assert!(
        !typed_ast.runtime_type_tests.keys().any(|key| matches!(
            key,
            Type::InterfaceRef { name, .. } if name == "TextEncoder"
        )),
        "{:#?}",
        typed_ast.runtime_type_tests.keys()
    );
    // A generic function whose bound is outside the subset is one error,
    // at the bound; its calls are none.
    let source = "function f<T extends symbol>(x: T): number {\n  return 1;\n}\nfunction g(s: symbol): number {\n  return f(s);\n}\n";
    let diagnostics = refused(source);
    assert_eq!(
        diagnostics[0],
        with_runtime_note(
            not_lowered(source, "symbol", "the type `symbol`"),
            "symbols",
            "symbols"
        )
    );
}

#[test]
fn the_runtime_tests_and_shapes_of_types_only_a_declaration_or_a_call_names() {
    // A generic call's type argument has its runtime test, which the
    // callee may ask for.
    let typed_ast = lowered("function f<T>(): void {}\nf<boolean>();\n");
    assert_eq!(
        typed_ast.runtime_type_tests.get(&Type::Boolean),
        Some(&FieldNarrowingTest::Shape(Type::Boolean))
    );
    // So has a function type's result.
    let typed_ast = lowered("function f(g: () => Console): void {\n  g;\n}\n");
    assert!(matches!(
        typed_ast.runtime_type_tests.get(&console_type()),
        Some(FieldNarrowingTest::Interface(_))
    ));
    // An interface's member the back end has no structural test of (a
    // bigint literal) is tested by its representation; a member keeps
    // whether it may be written; and a method's function type counts its
    // optional parameters before its rest parameter.
    let source = format!("{IMPORT}const b = kit.big;\n");
    let (typed_ast, diagnostics) = with_kit(&source);
    assert_eq!(diagnostics, []);
    assert_eq!(
        typed_ast
            .runtime_type_tests
            .get(&Type::BigIntLiteral("1".to_string())),
        Some(&FieldNarrowingTest::Representation)
    );
    let Some(FieldNarrowingTest::Interface(test)) =
        typed_ast.runtime_type_tests.get(&interface_ref("Big"))
    else {
        panic!();
    };
    assert_eq!(
        (test.members["one"].readonly, test.members["count"].readonly),
        (true, false)
    );
    let Type::Function {
        optional,
        has_rest,
        params,
        ..
    } = &test.members["varied"].ty
    else {
        panic!();
    };
    assert_eq!((*optional, *has_rest, params.len()), (1, true, 2));
    // The arrays a packed element type holds have their shapes, and the
    // types it holds their runtime tests: in a function's parameter and
    // result, an object's field, an index signature's value, a tuple's
    // element and a union's member.
    for (call, held) in [
        ("kit.callbacks();", vec![Type::Null, Type::Undefined]),
        ("kit.records();", vec![Type::Boolean]),
        ("kit.tables();", vec![Type::String]),
        ("kit.pairs();", vec![Type::BigInt]),
        ("kit.mixed();", vec![Type::Uint8Array]),
    ] {
        let source = format!("{IMPORT}{call}\n");
        let (typed_ast, diagnostics) = with_kit(&source);
        assert_eq!(diagnostics, [], "{call}");
        for element in held {
            let array = array_of(element.clone());
            let shape = submilli_front_end::Shape::from_type(&array).unwrap();
            assert!(typed_ast.shapes.contains(&shape), "{call}: {shape:?}");
            for tested in [array, element] {
                assert!(
                    typed_ast.runtime_type_tests.contains_key(&tested),
                    "{call}: {tested:?}"
                );
            }
        }
    }
}

/// `parameters` parameters of type `number`.
fn numbers(parameters: usize) -> Vec<Param> {
    (0..parameters)
        .map(|index| Param::new(format!("p{index}"), Type::Number))
        .collect()
}

const WIDE: &str = "@acme/wide";

fn wide_name(name: &str) -> MangledName {
    submilli_front_end::mangle::package_symbol(WIDE, name)
}

/// `@acme/wide`: callables of `parameters` parameters in a caller's
/// declarations: an interface's method (`Wide#run`), a member's function
/// type (`Holder#callback`), a callee's parameter type (`g`), a rest
/// parameter's element (`each`) and a function (`compiled`).
fn wide(parameters: usize) -> PackageDeclaration {
    let function_type = Type::Function {
        generics: GenericParameters::default(),
        params: vec![Type::Number; parameters],
        optional: 0,
        ret: Box::new(Type::Number),
        predicate: None,
        has_rest: false,
    };
    let reference = |name: &str| Type::InterfaceRef {
        mangled: wide_name(name),
        package: submilli_front_end::Package(WIDE.to_string()),
        name: name.to_string(),
        args: Vec::new(),
    };
    let taking = |params: Vec<Param>| ValueKind::Function {
        overloads: Vec::new(),
        generics: GenericParameters::default(),
        params,
        ret: Type::Number,
        type_predicate: None,
        doc: None,
    };
    let constant = |ty: Type| ValueKind::Const { ty, doc: None };
    let mut declaration = PackageDeclaration::with_package(WIDE);
    for (name, mut symbol) in [
        interface(
            "Wide",
            vec![("run", method(numbers(parameters), Type::Number))],
            vec![("level", Type::Number)],
        ),
        interface(
            "Holder",
            Vec::new(),
            vec![("level", Type::Number), ("callback", function_type.clone())],
        ),
    ] {
        symbol.mangled_name = wide_name(&name);
        declaration.types.insert(name, symbol);
    }
    for (name, kind) in [
        (
            "g",
            taking(vec![Param::optional(
                "x",
                Type::union(vec![function_type.clone(), Type::Undefined]),
            )]),
        ),
        (
            "each",
            taking(vec![Param::rest("fs", array_of(function_type))]),
        ),
        ("compiled", taking(numbers(parameters))),
        ("wide", constant(reference("Wide"))),
        ("holder", constant(reference("Holder"))),
    ] {
        declaration.values.insert(
            name.to_string(),
            ValueSymbol {
                name: name.to_string(),
                mangled_name: wide_name(name),
                declaration_span: Span::at(FileId(0)),
                kind,
            },
        );
    }
    declaration
}

#[test]
fn a_declared_callable_of_any_arity_is_lowered() {
    // TypeScript bounds no callable's parameters: an interface's method,
    // a member's function type, a rest parameter's element, a callee's
    // parameter type and a function of a caller's package lower with 256
    // parameters as with 255. (The back end's closure ABI has 255 slots,
    // and its codegen says so: row `closure-arity`, parity
    // `tests/limits.rs`.)
    for parameters in [255, 256] {
        let arguments = vec!["1"; parameters].join(", ");
        let source = format!(
            "import * as wide from \"@acme/wide\";\nconst w = wide.wide;\nconst n = wide.wide.level + wide.wide.run({arguments});\nconst h = wide.holder;\nconst g = wide.g() + wide.each() + wide.compiled({arguments});\n"
        );
        let (tree, diagnostics) = SyntaxTree::parse(&source, FILE).unwrap();
        assert_eq!(diagnostics, []);
        let all: Vec<PackageDeclaration> =
            runtime().into_iter().chain([wide(parameters)]).collect();
        let refs: Vec<&PackageDeclaration> = all.iter().collect();
        let (typed_ast, diagnostics) =
            infer_with_features(Features::ALL, &source, "main", &tree, &refs, &[]).unwrap();
        assert_eq!(diagnostics, [], "{parameters} parameters");
        // The method call and the function call pass every argument.
        let passed: Vec<usize> = expressions(&typed_ast)
            .into_iter()
            .filter_map(|expr| match &expr.kind {
                TypedExprKind::MethodCall { args, member, .. } if member.is_named("run") => {
                    Some(args.len())
                }
                TypedExprKind::Call { mangled, args, .. } if *mangled == wide_name("compiled") => {
                    Some(args.len())
                }
                _ => None,
            })
            .collect();
        assert_eq!(passed, [parameters, parameters]);
        // The member's function type, in its interface's runtime test.
        let holder = Type::InterfaceRef {
            mangled: wide_name("Holder"),
            package: submilli_front_end::Package(WIDE.to_string()),
            name: "Holder".to_string(),
            args: Vec::new(),
        };
        let Some(FieldNarrowingTest::Interface(test)) = typed_ast.runtime_type_tests.get(&holder)
        else {
            panic!("{:#?}", typed_ast.runtime_type_tests.keys());
        };
        let Type::Function { params, .. } = &test.members["callback"].ty else {
            panic!("{test:#?}");
        };
        assert_eq!(params.len(), parameters);
    }
}

const HEAVY: &str = "@acme/heavy";

/// `@acme/heavy`: a function `wide` of twelve parameters, each of a union
/// of 60,000 number literals and `void`, so that each may be left out.
fn heavy() -> PackageDeclaration {
    let mut declaration = PackageDeclaration::with_package(HEAVY);
    let union = Type::union(
        (0..60_000)
            .map(|index| {
                Type::NumberLiteral(submilli_front_end::types::LiteralF64(f64::from(index)))
            })
            .chain([Type::Void])
            .collect(),
    );
    declaration.values.insert(
        "wide".to_string(),
        ValueSymbol {
            name: "wide".to_string(),
            mangled_name: submilli_front_end::mangle::package_symbol(HEAVY, "wide"),
            declaration_span: Span::at(FileId(0)),
            kind: ValueKind::Function {
                overloads: Vec::new(),
                generics: GenericParameters::default(),
                params: (0..12)
                    .map(|index| Param::new(format!("p{index}"), union.clone()))
                    .collect(),
                ret: Type::Number,
                type_predicate: None,
                doc: None,
            },
        },
    );
    declaration
}

#[test]
fn a_call_costs_its_arguments_not_its_callees_parameters() {
    // What a call reads of its callee's parameters (how many it must
    // pass, which accept `void`) is read once per declaration. (Read at
    // every call, before the arguments, the 20,000 calls of
    // each script below walked 720,000 union members each: 65 s a script,
    // where they take 2.5 s, and up to 16 s on GitHub's runner; D-1016.)
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain([heavy()]).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    let import = "import * as heavy from \"@acme/heavy\";\n";
    let infer = |call: &str| {
        let source = format!("{import}{}", call.repeat(20_000));
        let (tree, diagnostics) = SyntaxTree::parse(&source, FILE).unwrap();
        assert_eq!(diagnostics, []);
        let started = std::time::Instant::now();
        let inferred =
            infer_with_features(Features::ALL, &source, "main", &tree, &refs, &[]).unwrap();
        (inferred, started.elapsed())
    };
    // Accepted: each call passes one argument and leaves eleven out.
    let ((typed_ast, diagnostics), accepted) = infer("heavy.wide(1);\n");
    assert_eq!(diagnostics, []);
    let calls: Vec<usize> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::Call { args, .. } => Some(args.len()),
            _ => None,
        })
        .collect();
    assert_eq!(calls, vec![12; 20_000]);
    // Refused at their argument: nothing of the callee is walked first.
    // (Each optional chain is a node of the flow graph, so the checker
    // also finds the body too large for its control flow analysis: one
    // error of its own.)
    let ((_, diagnostics), refused) =
        infer("heavy.wide(({ get v() { return 1 as const; } }).v);\n");
    let lowerings = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.message.starts_with("this compiler"))
        .count();
    assert_eq!(lowerings, 20_000);
    let limit = std::time::Duration::from_secs(40);
    assert!(
        accepted < limit && refused < limit,
        "{accepted:?} {refused:?}"
    );
}

#[test]
fn a_generic_call_reads_its_type_arguments_where_the_check_kept_them() {
    // A function of 4,000 type parameters: a call's type arguments are
    // read from the resolved signature, each lowered in its turn.
    // (Mapped one by one through the signature's mapper, which
    // searches its type parameters, the 20,000 calls below took 22 s, and
    // past the checker's 5,000,000 instantiations the type arguments were
    // its error type, refused as "the type `any`".)
    let type_parameters: Vec<String> = (0..4000).map(|index| format!("T{index}")).collect();
    let header = format!(
        "function f<{}>(x: T0): T0 {{\n  return x;\n}}\n",
        type_parameters.join(", ")
    );
    // Each call's first type argument a generic function's type (which
    // lowers since INT-049): 200 calls of 4,000 type arguments each, every
    // one read once.
    let source = format!(
        "function g<A>(a: A): A {{\n  return a;\n}}\n{header}{}",
        "f(g);\n".repeat(200)
    );
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    let elapsed = started.elapsed();
    let calls: Vec<&Vec<Type>> = (0..typed_ast.exprs_len())
        .map(|index| {
            typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap()
        })
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::GenericCall { type_args, .. } => Some(type_args),
            _ => None,
        })
        .collect();
    assert_eq!(calls.len(), 200);
    assert!(
        calls
            .iter()
            .all(|type_args| type_args.len() == 4000 && type_args[0].is_generic_function())
    );
    assert!(elapsed < std::time::Duration::from_secs(10), "{elapsed:?}");
    // Accepted: one type argument per type parameter, in their order.
    let typed_ast = lowered(&format!("{header}const one = f(\"a\");\n"));
    let type_args = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::GenericCall { type_args, .. } => Some(type_args),
        _ => None,
    });
    assert_eq!(type_args.len(), 4000);
    assert_eq!(
        type_args.first(),
        Some(&Type::StringLiteral("a".to_string()))
    );
    assert!(type_args.iter().skip(1).all(|ty| *ty == Type::Unknown));
}

#[test]
fn a_generic_main_is_a_function_as_any_other() {
    // TypeScript gives `main` no rule of its own: its type parameters
    // and their bounds are kept, as any function's. (The back end's entry
    // shim calls `main` with no type argument, and its module does not
    // load: row `generic-main`, parity script 95.)
    for (header, bound) in [
        ("function main<T>(): number", None),
        (
            "function main<T extends string>(): number",
            Some(Type::String),
        ),
    ] {
        let typed_ast = lowered(&format!("{header} {{\n  return 0;\n}}\n"));
        let [main] = typed_ast.functions.as_slice() else {
            panic!("{:#?}", typed_ast.functions);
        };
        assert_eq!(main.name.name, "main");
        assert_eq!(main.generics.names, ["T"], "{header}");
        assert_eq!(main.generics.constraints.get("T"), bound.as_ref());
    }
}

#[test]
fn a_declaration_is_read_as_the_global_scope_declares_it() {
    // A caller's function named as an intrinsic is the caller's function:
    // an intrinsic is the internal file's.
    let source = format!("{IMPORT}kit.assert(true);\n");
    let (typed_ast, diagnostics) = with_kit(&source);
    assert_eq!(diagnostics, []);
    let mangled = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::Call { mangled, .. } => Some(mangled),
        _ => None,
    });
    assert_eq!(*mangled, kit_name("assert"));
    assert!(
        expressions(&typed_ast)
            .iter()
            .all(|expr| !matches!(expr.kind, TypedExprKind::IntrinsicCall { .. }))
    );
    // A member whose name the rendered declaration writes as a string
    // (`new`).
    let source = format!("{IMPORT}const n = kit.factory.new(1);\n");
    let (typed_ast, diagnostics) = with_kit(&source);
    assert_eq!(diagnostics, []);
    let (iface, name) = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::MethodCall { iface, member, .. } => Some((iface, member_label(member))),
        _ => None,
    });
    assert_eq!((iface, name), (&kit_name("Factory"), "new"));
    // A key read through a caller's interface's index signature, as of a
    // script's interface (INT-135, I-618; refused before): a property
    // access is the field read by its name, an element access the key's
    // read.
    for (read, by_name) in [
        ("kit.indexed.other", true),
        ("kit.indexed.kind", true),
        ("kit.indexed[\"other\"]", false),
    ] {
        let source = format!("{IMPORT}const o: string = {read};\n");
        let (typed_ast, diagnostics) = with_kit(&source);
        assert_eq!(diagnostics, [], "{read}");
        let found = expressions(&typed_ast).iter().any(|expr| {
            if by_name {
                matches!(&expr.kind, TypedExprKind::FieldAccess { .. })
            } else {
                matches!(&expr.kind, TypedExprKind::IndexAccess { .. })
            }
        });
        assert!(found, "{read}");
    }
    // A declared type in a form the rendered declaration does not keep
    // (a refinement, `-0`, a read-only view of a primitive) is read as
    // the type the checker reads from the declaration, TypeScript's: the
    // refined type's original, `0`, the primitive (INT-005).
    let zero = Type::NumberLiteral(submilli_front_end::types::LiteralF64(0.0));
    for (statement, ty) in [
        ("const a = kit.refined;", Type::Unknown),
        ("const b = kit.refine();", Type::Unknown),
        ("const c = kit.zero;", zero),
        ("const d = kit.fixed;", Type::Number),
    ] {
        let source = format!("{IMPORT}{statement}\n");
        let (typed_ast, diagnostics) = with_kit(&source);
        assert_eq!(diagnostics, [], "{statement}");
        let [global] = typed_ast.globals.as_slice() else {
            panic!("{statement}");
        };
        assert_eq!(global.ty, ty, "{statement}");
    }
}

#[test]
fn a_value_moves_to_a_place_of_a_static_interfaces_type() {
    // TypeScript's types are structural: a function of the script is a
    // `BooleanConstructor`, whose one member is its call signature. The
    // value moves as any value does, to an initializer, an argument, a
    // result, an assignment, a type argument, a bound and through a
    // function type, and a call of the place is a call of its call
    // signature on the value there. (The back end at the pin keeps no
    // value of such a type and calls the built-in: row
    // `static-interface-value`, parity scripts 100 and 101.)
    let function = "function no(v: unknown): boolean {\n  return false;\n}\n";
    for statements in [
        "const B: BooleanConstructor = (no);",
        "function call(f: BooleanConstructor, v: unknown): boolean {\n  return f(v);\n}\nconst r = call((no), 1);",
        "function pick(): BooleanConstructor {\n  return (no);\n}",
        "let B = Boolean;\nB = (no);",
        "function id<T>(x: T): T {\n  return x;\n}\nconst r = id<BooleanConstructor>((no));",
        "function b<T extends BooleanConstructor>(x: T, v: unknown): boolean {\n  return x(v);\n}\nconst r = b(no, 1);",
        "function up<U, T extends U>(x: T, y: U): U {\n  return x;\n}\nconst B = up(no, Boolean);",
        "function mk(): (v: unknown) => boolean {\n  return no;\n}\nconst f: () => BooleanConstructor = (mk);",
        "function held(c: BooleanConstructor): number {\n  return 1;\n}\nconst g: (f: (v: unknown) => boolean) => number = (held);",
        "function take(f: (v: unknown) => boolean): number {\n  return 1;\n}\nconst g: (c: BooleanConstructor) => number = (take);",
    ] {
        lowered(&format!("{function}{statements}\n"));
    }
    // The call of such a place reads the place: the receiver of the call
    // through the call signature is the binding, which holds the function.
    let typed_ast = lowered(&format!(
        "{function}const B: BooleanConstructor = no;\nconst r = B(1);\n"
    ));
    let (receiver, iface) = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::GenericMethodCall {
            receiver,
            iface,
            member: Member::CallSignature(_),
            ..
        } => Some((*receiver, iface)),
        _ => None,
    });
    assert_eq!(iface.as_str(), "submilli:prelude#BooleanConstructor");
    let TypedExprKind::GlobalRef { name, .. } = &at(&typed_ast, receiver).kind else {
        panic!("{:#?}", at(&typed_ast, receiver));
    };
    assert_eq!(name.name, "B");
}

/// `@acme/odd`: an interface `Odd` with a member `tag` and a member `odd`
/// of the type `member`, and a value `value` of it.
fn odd(member: Type) -> PackageDeclaration {
    let package = "@acme/odd";
    let mangled = |name: &str| submilli_front_end::mangle::package_symbol(package, name);
    let mut declaration = PackageDeclaration::with_package(package);
    let (name, mut symbol) = interface(
        "Odd",
        Vec::new(),
        vec![("tag", Type::Number), ("odd", member)],
    );
    symbol.mangled_name = mangled(&name);
    declaration.types.insert(name, symbol);
    declaration.values.insert(
        "value".to_string(),
        ValueSymbol {
            name: "value".to_string(),
            mangled_name: mangled("value"),
            declaration_span: Span::at(FileId(0)),
            kind: ValueKind::Const {
                ty: Type::InterfaceRef {
                    mangled: mangled("Odd"),
                    package: submilli_front_end::Package(package.to_string()),
                    name: "Odd".to_string(),
                    args: Vec::new(),
                },
                doc: None,
            },
        },
    );
    declaration
}

/// A member's type by its kind, and whether it is structural.
fn member_types() -> Vec<(&'static str, Type, bool)> {
    let guard = Type::Function {
        generics: GenericParameters::default(),
        params: vec![Type::Unknown],
        optional: 0,
        ret: Box::new(Type::Boolean),
        predicate: Some(Box::new(TypePredicate {
            kind: submilli_front_end::PredicateKind::Guard,
            parameter_index: 0,
            asserted_type: Type::String,
            subject: submilli_front_end::PredicateSubject::Parameter,
        })),
        has_rest: false,
    };
    vec![
        ("an array", array_of(Type::String), true),
        (
            "a read-only array",
            Type::Readonly(Box::new(array_of(Type::String))),
            false,
        ),
        ("a type guard", guard, false),
        ("never", Type::Never, false),
        ("object", Type::NonPrimitive, false),
        (
            "a refinement",
            Type::Refined {
                original: Box::new(Type::Unknown),
                ty: Box::new(Type::String),
            },
            false,
        ),
        ("a type parameter", Type::TypeVar("T".to_string()), false),
        (
            "a class",
            Type::ClassRef {
                mangled: prelude("Error"),
                package: submilli_front_end::Package::prelude(),
                name: "Error".to_string(),
                args: Vec::new(),
            },
            false,
        ),
        (
            "a template",
            Type::TemplateLiteral {
                parts: vec!["a".to_string(), String::new()],
                substitutions: vec![Type::String],
            },
            false,
        ),
        ("keyof", Type::KeyOf(Box::new(wide_object(None))), false),
        (
            "an indexed access",
            Type::IndexedAccess {
                object: Box::new(wide_object(None)),
                index: Box::new(Type::StringLiteral("field0".to_string())),
            },
            false,
        ),
        (
            "a generic parameter",
            Type::GenericParam {
                id: 0,
                name: "T".to_string(),
            },
            false,
        ),
        ("the error type", Type::Error, false),
        (
            "a number enum",
            Type::NumberEnum {
                mangled: submilli_front_end::mangle::package_symbol("@acme/odd", "Level"),
                package: submilli_front_end::Package("@acme/odd".to_string()),
                name: "Level".to_string(),
                member: None,
            },
            false,
        ),
        (
            "a string enum",
            Type::StringEnum {
                mangled: submilli_front_end::mangle::package_symbol("@acme/odd", "Kind"),
                package: submilli_front_end::Package("@acme/odd".to_string()),
                name: "Kind".to_string(),
                member: None,
            },
            false,
        ),
    ]
}

#[test]
fn an_interface_has_its_runtime_test_whatever_its_members_types() {
    // The runtime test of an interface holds its members' types: of every
    // kind a declaration may hold, as the checker reads the member from
    // the rendered declaration, or, where that has no lowering (the error
    // type, an enum no supplied package declares), as the declaration
    // writes it.
    let source = "import * as odd from \"@acme/odd\";\nconst o = odd.value;\n";
    let (tree, diagnostics) = SyntaxTree::parse(source, FILE).unwrap();
    assert_eq!(diagnostics, []);
    let odd_ref = Type::InterfaceRef {
        mangled: submilli_front_end::mangle::package_symbol("@acme/odd", "Odd"),
        package: submilli_front_end::Package("@acme/odd".to_string()),
        name: "Odd".to_string(),
        args: Vec::new(),
    };
    for (name, member, _) in member_types() {
        let all: Vec<PackageDeclaration> =
            runtime().into_iter().chain([odd(member.clone())]).collect();
        let refs: Vec<&PackageDeclaration> = all.iter().collect();
        let (typed_ast, diagnostics) =
            infer_with_features(Features::ALL, source, "main", &tree, &refs, &[])
                .unwrap_or_else(|error| panic!("{name}: {error:?}"));
        assert_eq!(diagnostics, [], "{name}");
        let Some(FieldNarrowingTest::Interface(test)) = typed_ast.runtime_type_tests.get(&odd_ref)
        else {
            panic!("{name}: {:#?}", typed_ast.runtime_type_tests.keys());
        };
        let Some(field) = test.members.get("odd") else {
            panic!("{name}: {:#?}", test.members);
        };
        // What the rendered declaration does not keep reads as TypeScript
        // reads it: a refinement as its original, a type variable no
        // declaration declares as `unknown`, a type operator over
        // concrete types as its value.
        let expected = match name {
            "a refinement" | "a type parameter" | "a generic parameter" => Type::Unknown,
            "keyof" => {
                let Type::Union(keys) = &field.ty else {
                    panic!("{name}: {:?}", field.ty);
                };
                assert_eq!(keys.len(), 300, "{name}");
                continue;
            }
            "an indexed access" => Type::Number,
            _ => member,
        };
        assert_eq!(field.ty, expected, "{name}");
    }
}

#[test]
fn a_prelude_without_a_carrier_interface_asks_the_relation_nothing() {
    // What satisfies an interface beside an object is asked of the
    // prelude's carrier interfaces (`Number`, `Set`, …): with a caller's
    // prelude that lacks one, an interface's carriers are the ones its
    // own name gives, and nothing is asked of the relation.
    let source = "function f(s: { length: number }[]): void {}\nconst c = console;\n";
    let (tree, diagnostics) = SyntaxTree::parse(source, FILE).unwrap();
    assert_eq!(diagnostics, []);
    let infer = |without: Option<&str>| {
        let mut all = runtime();
        if let Some(name) = without {
            for declaration in &mut all {
                if declaration.package_name == "submilli:prelude" {
                    assert!(declaration.types.remove(name).is_some());
                }
            }
        }
        let refs: Vec<&PackageDeclaration> = all.iter().collect();
        match infer_with_features(Features::ALL, source, "main", &tree, &refs, &[]) {
            Ok((_, diagnostics)) => diagnostics.into_iter().map(|d| d.message).collect(),
            Err(error) => vec![format!("{error:?}")],
        }
    };
    assert_eq!(infer(None), [] as [String; 0]);
    assert_eq!(infer(Some("Set")), [] as [String; 0]);
}

#[test]
fn a_value_moves_to_a_place_of_an_interface_it_has_the_members_of() {
    // A `Tool` has a `Leveled`'s members, so TypeScript lets one in where
    // a `Leveled` is expected, and a string where a `Sized` is: the value
    // is lowered as it is, at an argument (also of a parameter that may
    // be left out, or that takes a union), an initializer and a type
    // argument; so is a function where a `BooleanConstructor` may be. (Parity
    // `tests/callers.rs` compiles such trees through the back end.)
    let source = format!(
        "{IMPORT}function widen<U, T extends U>(x: T): U {{\n  return x;\n}}\nconst a = kit.levelOf(kit.tool);\nconst b = kit.maybeLevel(kit.tool);\nconst c = kit.sizeOf(\"abc\");\nconst l: kit.Leveled = kit.tool;\nconst w = widen<kit.Leveled, kit.Tool>(kit.tool);\nconsole.log(kit.tool, kit.leveled);\nconst u: unknown = kit.tool;\nfunction no(v: unknown): boolean {{\n  return false;\n}}\nconst d = kit.runIt(no);\nconst d2 = kit.runIt(Boolean);\nconst d3 = kit.runIt();\nconst e = kit.levelOr(1) + kit.levelOr(kit.leveled) + kit.maybeLevel();\n"
    );
    let (typed_ast, diagnostics) = with_kit(&source);
    assert_eq!(diagnostics, []);
    // The argument of `levelOf` is the `Tool`, at its own type.
    let argument = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::Call { mangled, args, .. } if *mangled == kit_name("levelOf") => {
            Some(args[0])
        }
        _ => None,
    });
    assert_eq!(at(&typed_ast, argument).ty, interface_ref("Tool"));
    // A bound that names a type parameter inside a type is kept as it is
    // written (parity script 102 runs one).
    let typed_ast = lowered("function g<U, T extends () => U>(f: T): () => U {\n  return f;\n}\n");
    let [g] = typed_ast.functions.as_slice() else {
        panic!("{:#?}", typed_ast.functions);
    };
    assert_eq!(
        g.generics.constraints.get("T"),
        Some(&Type::Function {
            generics: GenericParameters::default(),
            params: Vec::new(),
            optional: 0,
            ret: Box::new(Type::TypeVar("U".to_string())),
            predicate: None,
            has_rest: false,
        })
    );
}

#[test]
fn the_type_of_a_function_named_as_an_interface_is_the_functions() {
    // A function and an interface of one name are one symbol to the
    // checker: `typeof kit.Foo` is the function's type, not the
    // interface, and a value of it is called as a function value.
    let mut package = PackageDeclaration::with_package(KIT);
    let (name, foo) = interface("Foo", Vec::new(), vec![("level", Type::Number)]);
    package.types.insert(name, foo);
    let number_to_number = Type::Function {
        generics: GenericParameters::default(),
        params: vec![Type::Number],
        optional: 0,
        ret: Box::new(Type::Number),
        predicate: None,
        has_rest: false,
    };
    for (name, symbol) in [
        function("Foo", vec![Param::new("n", Type::Number)], Type::Number),
        function("make", Vec::new(), number_to_number.clone()),
        constant("foo", interface_ref("Foo")),
    ] {
        package.values.insert(name, symbol);
    }
    let source = format!(
        "{IMPORT}function g(f: typeof kit.Foo): number {{\n  return f(1);\n}}\nconst n = g(kit.make());\nfunction h(i: kit.Foo): number {{\n  return i.level;\n}}\nconst m = h(kit.foo);\n"
    );
    let (tree, diagnostics) = SyntaxTree::parse(&source, FILE).unwrap();
    assert_eq!(diagnostics, []);
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain([package]).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    let (typed_ast, diagnostics) =
        infer_with_features(Features::ALL, &source, "main", &tree, &refs, &[]).unwrap();
    assert_eq!(diagnostics, []);
    let [g, h] = typed_ast.functions.as_slice() else {
        panic!("{:#?}", typed_ast.functions.len());
    };
    assert_eq!(g.params[0].ty, number_to_number);
    assert_eq!(h.params[0].ty, interface_ref("Foo"));
    // The value is called as a function value.
    assert!(
        expressions(&typed_ast)
            .iter()
            .any(|expr| matches!(expr.kind, TypedExprKind::CallClosure { .. }))
    );
}

/// `@acme/aliases`: aliases of a number, a string and a boolean, and
/// values that its declaration types by a reference to each (`num`,
/// `aka`, `flag`, `mkNum()`).
fn aliases_package() -> PackageDeclaration {
    let package = "@acme/aliases";
    let name = |text: &str| submilli_front_end::mangle::package_symbol(package, text);
    let alias = |text: &str, ty: Type| {
        (
            text.to_string(),
            TypeSymbol {
                name: text.to_string(),
                mangled_name: name(text),
                declaration_span: Span::at(FileId(0)),
                kind: TypeKind::Alias {
                    generics: GenericParameters::default(),
                    ty,
                    doc: None,
                },
                type_only: false,
            },
        )
    };
    let value = |text: &str, kind: ValueKind| {
        (
            text.to_string(),
            ValueSymbol {
                name: text.to_string(),
                mangled_name: name(text),
                declaration_span: Span::at(FileId(0)),
                kind,
            },
        )
    };
    let mut declaration = PackageDeclaration::with_package(package);
    declaration.types.extend([
        alias("Num", Type::Number),
        alias("Id", Type::String),
        alias("Flag", Type::Boolean),
        alias(
            "Handler",
            Type::Function {
                generics: GenericParameters::default(),
                params: vec![Type::Number],
                optional: 0,
                ret: Box::new(Type::Number),
                predicate: None,
                has_rest: false,
            },
        ),
        alias(
            "Dir",
            Type::union(vec![
                Type::NumberLiteral(submilli_front_end::types::LiteralF64(1.0)),
                Type::NumberLiteral(submilli_front_end::types::LiteralF64(2.0)),
            ]),
        ),
    ]);
    declaration.values.extend([
        value(
            "num",
            ValueKind::Const {
                ty: aliases_reference("Num"),
                doc: None,
            },
        ),
        value(
            "aka",
            ValueKind::Const {
                ty: aliases_reference("Id"),
                doc: None,
            },
        ),
        value(
            "mkNum",
            ValueKind::Function {
                overloads: Vec::new(),
                generics: GenericParameters::default(),
                params: Vec::new(),
                ret: aliases_reference("Num"),
                type_predicate: None,
                doc: None,
            },
        ),
        value(
            "flag",
            ValueKind::Const {
                ty: aliases_reference("Flag"),
                doc: None,
            },
        ),
        value(
            "handler",
            ValueKind::Const {
                ty: aliases_reference("Handler"),
                doc: None,
            },
        ),
    ]);
    declaration.types.extend(aliases_enums());
    declaration
}

/// The enums of `@acme/aliases`: numeric `Level` and `Other`, string
/// `Kind` and `Shade`.
fn aliases_enums() -> [(String, TypeSymbol); 4] {
    let name = |text: &str| submilli_front_end::mangle::package_symbol("@acme/aliases", text);
    [
        (
            "Level".to_string(),
            TypeSymbol {
                name: "Level".to_string(),
                mangled_name: name("Level"),
                declaration_span: Span::at(FileId(0)),
                kind: TypeKind::NumberEnum {
                    variants: vec![("Low".to_string(), 0.0), ("High".to_string(), 5.0)],
                    doc: None,
                },
                type_only: false,
            },
        ),
        (
            "Kind".to_string(),
            TypeSymbol {
                name: "Kind".to_string(),
                mangled_name: name("Kind"),
                declaration_span: Span::at(FileId(0)),
                kind: TypeKind::StringEnum {
                    variants: vec![("A".to_string(), "a".to_string())],
                    doc: None,
                },
                type_only: false,
            },
        ),
        (
            "Other".to_string(),
            TypeSymbol {
                name: "Other".to_string(),
                mangled_name: name("Other"),
                declaration_span: Span::at(FileId(0)),
                kind: TypeKind::NumberEnum {
                    variants: vec![("One".to_string(), 1.0)],
                    doc: None,
                },
                type_only: false,
            },
        ),
        (
            "Shade".to_string(),
            TypeSymbol {
                name: "Shade".to_string(),
                mangled_name: name("Shade"),
                declaration_span: Span::at(FileId(0)),
                kind: TypeKind::StringEnum {
                    variants: vec![("Dark".to_string(), "dark".to_string())],
                    doc: None,
                },
                type_only: false,
            },
        ),
    ]
}

/// The reference to the alias `text` of `@acme/aliases`.
fn aliases_reference(text: &str) -> Type {
    Type::AliasRef {
        mangled: submilli_front_end::mangle::package_symbol("@acme/aliases", text),
        package: submilli_front_end::Package("@acme/aliases".to_string()),
        name: text.to_string(),
        args: Vec::new(),
    }
}

#[test]
fn an_operator_on_a_value_kept_as_an_alias_reference_is_typescripts() {
    // A value that its declaration types by a reference to an alias is
    // kept as the reference, and TypeScript reads it as the alias's
    // type: an operator on it is the operator on that type (before, the
    // operand's kept form decided, and `kit.num + 1` was refused).
    let declaration = aliases_package();
    let reference = aliases_reference;
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain([declaration]).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    for (statement, result, operand) in [
        ("const y = a.num + 1;", Type::Number, "Num"),
        ("const y = a.mkNum() * 2;", Type::Number, "Num"),
        ("const y = -a.num;", Type::Number, "Num"),
        ("const b = a.num === 1;", Type::Boolean, "Num"),
        ("const b = a.aka === \"x\";", Type::Boolean, "Id"),
        ("const t = a.num < 3;", Type::Boolean, "Num"),
        ("const t = a.mkNum() < a.num;", Type::Boolean, "Num"),
    ] {
        let source = format!("import * as a from \"@acme/aliases\";\n{statement}\n");
        let (tree, diagnostics) = SyntaxTree::parse(&source, FILE).unwrap();
        assert_eq!(diagnostics, []);
        let (typed_ast, diagnostics) =
            infer_with_features(Features::ALL, &source, "main", &tree, &refs, &[]).unwrap();
        assert_eq!(diagnostics, [], "{statement}");
        assert_eq!(typed_ast.globals[0].ty, result, "{statement}");
        // The operand is the value as it is kept.
        assert!(
            expressions(&typed_ast)
                .iter()
                .any(|expr| expr.ty == reference(operand)),
            "{statement}"
        );
    }
}

#[test]
fn an_operand_check_reads_a_value_kept_as_an_alias_reference_as_typescript_does() {
    let declaration = aliases_package();
    let reference = aliases_reference;
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain([declaration]).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    // The same in a compound assignment and in a condition, which read
    // the operand as TypeScript reads it too.
    for (body, operand) in [
        ("let x: number = 7;\n  x %= a.num;\n  return x;", "Num"),
        ("let x: number = 7;\n  x %= a.mkNum();\n  return x;", "Num"),
        ("if (a.flag) {\n    return 1;\n  }\n  return 0;", "Flag"),
        ("while (a.flag) {\n    return 1;\n  }\n  return 0;", "Flag"),
    ] {
        let source = format!(
            "import * as a from \"@acme/aliases\";\nfunction g(): number {{\n  {body}\n}}\n"
        );
        let (tree, diagnostics) = SyntaxTree::parse(&source, FILE).unwrap();
        assert_eq!(diagnostics, []);
        let (typed_ast, diagnostics) =
            infer_with_features(Features::ALL, &source, "main", &tree, &refs, &[]).unwrap();
        assert_eq!(diagnostics, [], "{body}");
        assert!(
            expressions(&typed_ast)
                .iter()
                .any(|expr| expr.ty == reference(operand)),
            "{body}"
        );
    }
}

#[test]
fn an_operand_of_an_aliased_union_or_an_enum_is_read_as_typescript_does() {
    // An alias's label (`Dir`, a union of literals the checker keeps
    // under its alias) and an enum are, to an operator and a condition,
    // the type they name and the primitive their members are: TypeScript
    // reads `d + 1` of a `Dir` as of `1 | 2`, and `l + 1` of a `Level` as
    // of a number; and a callee typed so is the function type it names.
    // (Before, the tree's spelling decided, and each was refused.)
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain([aliases_package()]).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    for (parameter, body) in [
        ("d: a.Dir", "return d + 1;"),
        ("d: a.Dir", "return -d;"),
        ("d: a.Dir", "let x: number = 5;\n  x %= d;\n  return x;"),
        ("d: a.Dir", "if (d < 2) {\n    return 1;\n  }\n  return 0;"),
        ("l: a.Level", "return l + 1;"),
        ("l: a.Level", "return -l;"),
        ("l: a.Level", "let x: number = 5;\n  x %= l;\n  return x;"),
        (
            "l: a.Level",
            "if (l < 3) {\n    return 1;\n  }\n  return 0;",
        ),
        (
            "l: a.Level",
            "if (l === 5) {\n    return 1;\n  }\n  return 0;",
        ),
        (
            "k: a.Kind, j: a.Kind",
            "if (k === j) {\n    return 1;\n  }\n  return 0;",
        ),
        // Unions of enums.
        ("x: a.Level | a.Other", "return x + 1;"),
        ("x: a.Level | a.Other", "return -x;"),
        (
            "x: a.Kind | a.Shade",
            "if (x < \"m\") {\n    return 1;\n  }\n  return 0;",
        ),
        // A call of a value of an alias of a function type, as a parameter
        // (the label) and as a value kept as the alias's reference.
        ("h: a.Handler", "return h(1);"),
        ("", "const h = a.handler;\n  return h(1);"),
    ] {
        let source = format!(
            "import * as a from \"@acme/aliases\";\nfunction g({parameter}): number {{\n  {body}\n}}\n"
        );
        let (tree, diagnostics) = SyntaxTree::parse(&source, FILE).unwrap();
        assert_eq!(diagnostics, []);
        let outcome = infer_with_features(Features::ALL, &source, "main", &tree, &refs, &[]);
        let (_, diagnostics) = outcome.unwrap_or_else(|error| panic!("{body}: {error:?}"));
        assert_eq!(diagnostics, [], "{parameter}: {body}");
    }
    // An enum as the target of `%=` holds the `number` `l % 2` at the
    // enum's type, which row `nominal-enums` rejects (O-31, D-906).
    let source = "import * as a from \"@acme/aliases\";\nfunction g(l: a.Level): number {\n  l %= 2;\n  return 0;\n}\n";
    let (tree, diagnostics) = SyntaxTree::parse(source, FILE).unwrap();
    assert_eq!(diagnostics, []);
    let outcome = infer_with_features(Features::ALL, source, "main", &tree, &refs, &[]);
    let (_, diagnostics) = outcome.unwrap();
    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        messages,
        ["Type 'number' is not assignable to type 'Level'."],
        "{diagnostics:#?}"
    );
}

#[test]
fn a_member_of_a_union_of_interfaces_is_decided_by_the_value() {
    // `length` of a `string | string[]` is `String`'s or `Array`'s by the
    // value the receiver holds at run time: a dispatch by the value's
    // `typeof` (INT-030, `dispatch`). So too a member of an object type
    // that names an interface's members (a utility type over it, an
    // intersection with it), whose values may be primitives (D-234), and
    // a union with an object type, a tuple or a method of one.
    for source in [
        "function size(x: string | string[]): number {\n  return x.length;\n}\n",
        "function find(x: string | string[]): number {\n  return x.indexOf(\"b\");\n}\n",
        "function size(x: Uint8Array | string): number {\n  return x.length;\n}\n",
        "function size(x: string | { length: number }): number {\n  return x.length;\n}\n",
        "function find(x: string | { indexOf(s: string): number }): number {\n  return x.indexOf(\"b\");\n}\n",
        "function size(x: [string, unknown] | string): number {\n  return x.length;\n}\n",
        "function f(p: Pick<String, \"toUpperCase\">): string {\n  return p.toUpperCase();\n}\n",
        "function f(x: Iterator<string> & { extra?: number }): string {\n  return JSON.stringify(x.next());\n}\n",
        "function f(p: Required<Pick<Uint8Array, \"length\">>): number {\n  return p.length;\n}\n",
        "function f(x: Pick<String, \"length\"> | string): number {\n  return x.length;\n}\n",
        "function f<T extends Pick<String, \"toUpperCase\">>(x: T): string {\n  return x.toUpperCase();\n}\n",
        // An optional chain through a bound that is a union, or an object
        // type, reads the member as the value decides (INT-062); one
        // through a bound that holds `undefined` tests it.
        "function size<T extends string | string[]>(x: T): number {\n  return x?.length;\n}\n",
        "function f<T extends Pick<String, \"length\">>(x: T): number {\n  return x?.length;\n}\n",
        "function f<T extends string | undefined>(x: T): number | undefined {\n  return x?.length;\n}\n",
    ] {
        let (tree, diagnostics) = SyntaxTree::parse(source, FILE).unwrap();
        assert_eq!(diagnostics, []);
        let all = runtime();
        let refs: Vec<&PackageDeclaration> = all.iter().collect();
        let (_, diagnostics) =
            infer_with_features(Features::ALL, source, "main", &tree, &refs, &[])
                .unwrap_or_else(|error| panic!("{source}: {error:?}"));
        assert_eq!(diagnostics, [], "{source}");
    }
    // A union whose members have the member of one interface (literals of
    // one primitive) reads it as that interface's.
    let source = "function size(x: \"ab\" | \"c\"): number {\n  return x.length;\n}\n";
    let (tree, _) = SyntaxTree::parse(source, FILE).unwrap();
    let all = runtime();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    let (_, diagnostics) =
        infer_with_features(Features::ALL, source, "main", &tree, &refs, &[]).unwrap();
    assert_eq!(diagnostics, []);
}

#[test]
fn a_member_two_interfaces_declare_of_their_intersection_is_read_by_name() {
    // `n` of an `A & B` of a caller's two interfaces that both declare it
    // is neither's alone: a value of both is an object, read by name
    // (INT-030).
    let mut package = PackageDeclaration::with_package(KIT);
    package.types.extend([
        interface("A", Vec::new(), vec![("n", Type::Number)]),
        interface("B", Vec::new(), vec![("n", Type::Number)]),
    ]);
    let source = format!("{IMPORT}function g(x: kit.A & kit.B): number {{\n  return x.n;\n}}\n");
    let (tree, diagnostics) = SyntaxTree::parse(&source, FILE).unwrap();
    assert_eq!(diagnostics, []);
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain([package]).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    let (_, diagnostics) =
        infer_with_features(Features::ALL, &source, "main", &tree, &refs, &[]).unwrap();
    assert_eq!(diagnostics, []);
}

#[test]
fn a_member_a_type_has_from_its_base_types_is_the_bases() {
    // TypeScript's base types make a value an instance of an interface: a
    // tuple is an `Array` of its elements, and the internal file's
    // `RegExpMatchArray` extends `Array<string>`. The member is the
    // `Array`'s, for a lone receiver, a bound and a union.
    for source in [
        "function f(t: [number, string]): string {\n  return t.join(\"+\");\n}\n",
        "function f(t: readonly [string, number]): number {\n  return t.indexOf(\"a\");\n}\n",
        "function f<T extends [string, string]>(t: T): string {\n  return t.join(\"\");\n}\n",
        "function f(m: RegExpMatchArray): number {\n  return m.length;\n}\n",
        "function f(m: RegExpExecArray): string {\n  return m.join(\",\");\n}\n",
        "function f(r: [string, unknown] | string[]): string {\n  return r.join(\",\");\n}\n",
    ] {
        let (tree, diagnostics) = SyntaxTree::parse(source, FILE).unwrap();
        assert_eq!(diagnostics, []);
        let all = runtime();
        let refs: Vec<&PackageDeclaration> = all.iter().collect();
        let (typed_ast, diagnostics) =
            infer_with_features(Features::ALL, source, "main", &tree, &refs, &[])
                .unwrap_or_else(|error| panic!("{source}: {error:?}"));
        assert_eq!(diagnostics, [], "{source}");
        let array = submilli_front_end::mangle::prelude("Array");
        assert!(
            expressions(&typed_ast).iter().any(|expr| match &expr.kind {
                TypedExprKind::InterfacePropertyAccess { iface, .. }
                | TypedExprKind::MethodCall { iface, .. }
                | TypedExprKind::GenericMethodCall { iface, .. } => *iface == array,
                _ => false,
            }),
            "{source}"
        );
    }
}

// ---------------------------------------------------------------------
// INT-017: a caller's interfaces with bases and overloads
// ---------------------------------------------------------------------

/// The typed AST and the messages of the diagnostics of `source` inferred
/// with the runtime's declarations and `package`.
fn with_package(source: &str, package: PackageDeclaration) -> (TypedAst, Vec<String>) {
    let (tree, diagnostics) = SyntaxTree::parse(source, FILE).unwrap();
    assert_eq!(diagnostics, []);
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain([package]).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    let (typed_ast, diagnostics) =
        infer_with_features(Features::ALL, source, "main", &tree, &refs, &[]).unwrap();
    let messages = diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    (typed_ast, messages)
}

/// `@acme/kit` with `A { a }`, `B extends A { a, b }` (the members
/// TypeScript resolves, CD-005), and `Over`, whose `m` has two
/// signatures (`MethodSig::overloads`).
fn kit_with_bases() -> PackageDeclaration {
    let mut package = PackageDeclaration::with_package(KIT);
    let (b_name, mut b) = interface(
        "B",
        Vec::new(),
        vec![("a", Type::Number), ("b", Type::String)],
    );
    if let TypeKind::Interface { extends, .. } = &mut b.kind {
        *extends = vec![interface_ref("A")];
    }
    let mut over = method(vec![Param::new("x", Type::Number)], Type::Number);
    over.overloads.push(submilli_front_end::MethodOverload {
        generics: GenericParameters::default(),
        params: vec![Param::new("x", Type::String)],
        ret: Type::String,
        predicate: None,
    });
    // `m(x: number): number; m<T>(x: T): T`: its second signature generic.
    let mut mixed = method(vec![Param::new("x", Type::Number)], Type::Number);
    mixed.overloads.push(submilli_front_end::MethodOverload {
        generics: GenericParameters::unconstrained(vec!["T".to_string()]),
        params: vec![Param::new("x", Type::TypeVar("T".to_string()))],
        ret: Type::TypeVar("T".to_string()),
        predicate: None,
    });
    // `check(x: unknown): asserts x is string` (CD-012).
    let mut check = method(vec![Param::new("x", Type::Unknown)], Type::Void);
    check.predicate = Some(submilli_front_end::TypePredicate {
        parameter_index: 0,
        asserted_type: Type::String,
        kind: submilli_front_end::PredicateKind::Asserts,
        subject: submilli_front_end::PredicateSubject::Parameter,
    });
    package.types.extend([
        interface("A", Vec::new(), vec![("a", Type::Number)]),
        (b_name, b),
        interface("Over", vec![("m", over)], Vec::new()),
        interface("Mixed", vec![("m", mixed)], vec![("p", Type::Number)]),
        interface("Check", vec![("check", check)], Vec::new()),
    ]);
    package
}

#[test]
fn a_callers_interface_extends_its_bases_for_the_checker() {
    // The renderer writes `B`'s base, so the checker's `B` is an `A`: a
    // `B` is assignable where an `A` is, its member reads, and a script's
    // interface extends a caller's.
    let source = format!(
        "{IMPORT}interface C extends kit.B {{\n  c: boolean;\n}}\nfunction f(x: kit.B): number {{\n  return x.a;\n}}\nfunction g(x: kit.B): kit.A {{\n  return x;\n}}\nfunction h(c: C): C {{\n  return c;\n}}\n"
    );
    let (typed_ast, messages) = with_package(&source, kit_with_bases());
    assert_eq!(messages, Vec::<String>::new());
    let declaration = typed_ast
        .types
        .iter()
        .find_map(|declaration| match declaration {
            submilli_front_end::typed_ast::TypedTypeDecl::Interface(interface)
                if interface.name.name == "C" =>
            {
                Some(interface)
            }
            _ => None,
        })
        .unwrap();
    assert_eq!(declaration.extends, [interface_ref("B")]);
    let c = Type::interface_ref(
        submilli_front_end::Package::user(),
        "C",
        submilli_front_end::mangle::package_symbol(submilli_front_end::mangle::USER_PACKAGE, "C"),
        Vec::new(),
    );
    let Some(FieldNarrowingTest::Interface(test)) = typed_ast.runtime_type_tests.get(&c) else {
        panic!("{:#?}", typed_ast.runtime_type_tests);
    };
    assert_eq!(
        test.members.keys().map(String::as_str).collect::<Vec<_>>(),
        ["a", "b", "c"]
    );
}

#[test]
fn a_callers_overloaded_method_is_called_and_inherited_with_every_signature() {
    // The contract keeps a caller's overloads (`MethodSig::overloads`): a
    // call has the type of the one the check chose, and the entry of an
    // interface that extends the caller's holds them all.
    let call = format!(
        "{IMPORT}function f(o: kit.Over): string {{\n  const n: number = o.m(1);\n  return o.m(\"s\");\n}}\n"
    );
    let (typed_ast, messages) = with_package(&call, kit_with_bases());
    assert_eq!(messages, Vec::<String>::new());
    let mut calls: Vec<Type> = expressions(&typed_ast)
        .into_iter()
        .filter(|expr| matches!(expr.kind, TypedExprKind::MethodCall { .. }))
        .map(|expr| expr.ty.clone())
        .collect();
    calls.sort_by_key(|ty| format!("{ty:?}"));
    assert_eq!(calls, [Type::Number, Type::String]);
    let inherited = format!(
        "{IMPORT}interface X extends kit.Over {{}}\nfunction f(x: X): X {{\n  return x;\n}}\n"
    );
    let (typed_ast, messages) = with_package(&inherited, kit_with_bases());
    assert_eq!(messages, Vec::<String>::new());
    let x = Type::interface_ref(
        submilli_front_end::Package::user(),
        "X",
        submilli_front_end::mangle::package_symbol(submilli_front_end::mangle::USER_PACKAGE, "X"),
        Vec::new(),
    );
    let Some(FieldNarrowingTest::Interface(test)) = typed_ast.runtime_type_tests.get(&x) else {
        panic!("{:#?}", typed_ast.runtime_type_tests);
    };
    let Some(Type::Intersection(signatures)) = test.members.get("m").map(|member| &member.ty)
    else {
        panic!("{:#?}", test.members);
    };
    let results: Vec<&Type> = signatures
        .iter()
        .filter_map(|signature| match signature {
            Type::Function { ret, .. } => Some(&**ret),
            _ => None,
        })
        .collect();
    assert_eq!(results, [&Type::Number, &Type::String]);
}

/// The types of the calls of `m` in `source`, a method call's or a `super`
/// call's, in the order of the tree.
fn call_types(source: &str, package: PackageDeclaration) -> Vec<Type> {
    let (typed_ast, messages) = with_package(source, package);
    assert_eq!(messages, Vec::<String>::new(), "{source}");
    expressions(&typed_ast)
        .into_iter()
        .filter(|expr| {
            matches!(
                expr.kind,
                TypedExprKind::MethodCall { .. } | TypedExprKind::SuperMethodCall { .. }
            )
        })
        .map(|expr| expr.ty.clone())
        .collect()
}

#[test]
fn a_super_call_of_an_overloaded_method_is_at_the_signature_it_resolves_to() {
    let mut package = kit_with_bases();
    let over = package.types["Over"].clone();
    let TypeKind::Interface { methods, .. } = &over.kind else {
        panic!("{over:?}");
    };
    let class = TypeSymbol {
        name: "Base".to_string(),
        mangled_name: submilli_front_end::mangle::package_symbol(KIT, "Base"),
        kind: TypeKind::Class {
            abstract_class: false,
            generics: GenericParameters::default(),
            fields: BTreeMap::new(),
            narrowing_checks: BTreeMap::new(),
            methods: methods.clone(),
            method_visibility: BTreeMap::new(),
            accessors: Vec::new(),
            constructor: Vec::new(),
            constructor_visibility: submilli_front_end::Visibility::Public,
            statics: BTreeMap::new(),
            static_visibility: BTreeMap::new(),
            static_fields: BTreeMap::new(),
            static_accessors: Vec::new(),
            extends: None,
            implements: Vec::new(),
            doc: None,
        },
        ..over.clone()
    };
    package.types.insert("Base".to_string(), class);
    let source = "import { Base } from \"@acme/kit\";\nclass D extends Base {\n  n(): number {\n    return super.m(1);\n  }\n  t(): string {\n    return super.m(\"s\");\n  }\n  k(): string {\n    return super[\"m\"](\"s\");\n  }\n}\n";
    assert_eq!(
        call_types(source, package),
        [Type::Number, Type::String, Type::String]
    );
}

#[test]
fn a_dispatched_call_tells_overloads_of_no_parameters_apart() {
    // `trim<T>(): T; trim(): number`: two signatures of equal (empty)
    // parameters, of which the call of no type arguments is the second.
    let mut trim = method(Vec::new(), Type::TypeVar("T".to_string()));
    trim.generics = GenericParameters::unconstrained(vec!["T".to_string()]);
    trim.overloads.push(submilli_front_end::MethodOverload {
        generics: GenericParameters::default(),
        params: Vec::new(),
        ret: Type::Number,
        predicate: None,
    });
    let mut package = PackageDeclaration::with_package(KIT);
    package
        .types
        .extend([interface("Z", vec![("trim", trim)], Vec::new())]);
    let source = format!(
        "{IMPORT}function f(v: string | kit.Z): string | number {{\n  return v.trim();\n}}\n"
    );
    let mut types = call_types(&source, package);
    types.sort_by_key(|ty| format!("{ty:?}"));
    assert_eq!(types, [Type::Number, Type::String]);
}

#[test]
fn an_overloaded_methods_member_in_an_interfaces_test_is_every_signature() {
    // `Over#m` has two signatures (`MethodSig::overloads`): in `Over`'s
    // runtime test the member is the intersection of their function types,
    // in order, as upstream's `method_type` writes it.
    let source = format!("{IMPORT}function f(o: kit.Over): kit.Over {{\n  return o;\n}}\n");
    let (typed_ast, messages) = with_package(&source, kit_with_bases());
    assert_eq!(messages, Vec::<String>::new());
    let Some(FieldNarrowingTest::Interface(test)) =
        typed_ast.runtime_type_tests.get(&interface_ref("Over"))
    else {
        panic!("{:#?}", typed_ast.runtime_type_tests);
    };
    let function = |param: Type, ret: Type| Type::Function {
        generics: GenericParameters::default(),
        params: vec![param],
        optional: 0,
        ret: Box::new(ret),
        predicate: None,
        has_rest: false,
    };
    assert_eq!(
        test.members.get("m").map(|member| &member.ty),
        Some(&Type::Intersection(vec![
            function(Type::Number, Type::Number),
            function(Type::String, Type::String)
        ]))
    );
}

#[test]
fn an_inherited_assertion_signature_has_its_predicate() {
    // A script interface inherits a caller's `Check#check`, an assertion
    // signature (CD-012, INT-036): its call is the base's method's, with
    // the predicate of its kind, and the read after it is narrowed.
    let source = format!(
        "{IMPORT}interface D extends kit.Check {{}}\nfunction f(d: D, x: unknown): string {{\n  d.check(x);\n  return x;\n}}\n"
    );
    let (typed_ast, messages) = with_package(&source, kit_with_bases());
    assert_eq!(messages, Vec::<String>::new());
    let (iface, member, type_predicate) = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::GenericMethodCall {
            iface,
            member,
            type_predicate,
            ..
        } => Some((iface, member, type_predicate)),
        _ => None,
    });
    assert_eq!((iface, member_label(member)), (&kit_name("Check"), "check"));
    assert_eq!(
        type_predicate.as_deref(),
        Some(&TypePredicate {
            parameter_index: 0,
            asserted_type: Type::String,
            kind: submilli_front_end::PredicateKind::Asserts,
            subject: submilli_front_end::PredicateSubject::Parameter,
        })
    );
    let narrowed = only(&typed_ast, |expr| match &expr.kind {
        TypedExprKind::Narrowed { .. } => Some(&expr.ty),
        _ => None,
    });
    assert_eq!(*narrowed, Type::String);
    // The interface's own entry holds the inherited method with its
    // predicate: a value of `D` is tested for it by name.
    let Some(FieldNarrowingTest::Interface(test)) = typed_ast
        .runtime_type_tests
        .iter()
        .find(|(ty, _)| matches!(ty, Type::InterfaceRef { name, .. } if name == "D"))
        .map(|(_, test)| test)
    else {
        panic!("{:#?}", typed_ast.runtime_type_tests);
    };
    assert!(
        test.members.contains_key("check") || test.methods.contains("check"),
        "{test:#?}"
    );
}

#[test]
fn a_method_with_a_generic_signature_is_in_an_interfaces_test() {
    // `Mixed#m`'s second signature is generic: the method is the
    // intersection of its signatures' function types, the generic one's of
    // its type parameters (upstream's `interface_full_form` and
    // `method_value_type`, INT-049).
    let source = format!("{IMPORT}function f(o: kit.Mixed): kit.Mixed {{\n  return o;\n}}\n");
    let (typed_ast, messages) = with_package(&source, kit_with_bases());
    assert_eq!(messages, Vec::<String>::new());
    let Some(FieldNarrowingTest::Interface(test)) =
        typed_ast.runtime_type_tests.get(&interface_ref("Mixed"))
    else {
        panic!("{:#?}", typed_ast.runtime_type_tests);
    };
    assert!(test.members.contains_key("p"), "{test:#?}");
    let Some(Type::Intersection(signatures)) = test.members.get("m").map(|member| &member.ty)
    else {
        panic!("{test:#?}");
    };
    assert_eq!(
        signatures
            .iter()
            .filter(|signature| signature.is_generic_function())
            .count(),
        1,
        "{test:#?}"
    );
}

/// `@acme/sig`: an interface `Fn` with a call signature `(n: number):
/// string`, a construct signature `new (s: string): Fn`, methods named
/// `"@call"` and `"new"` (SUB-1524: names like any other), and a property
/// `pick` of the generic function type `<T>(x: T) => T` (SUB-2137), a
/// method `apply` that takes one, a method `make` that returns one and a
/// `number` index signature of them;
/// and a value `f` of it.
fn signatures() -> PackageDeclaration {
    let package = "@acme/sig";
    let mangled = |name: &str| submilli_front_end::mangle::package_symbol(package, name);
    let fn_ref = Type::InterfaceRef {
        mangled: mangled("Fn"),
        package: submilli_front_end::Package(package.to_string()),
        name: "Fn".to_string(),
        args: Vec::new(),
    };
    let var = Type::TypeVar("T".to_string());
    let pick = Type::Function {
        generics: GenericParameters::unconstrained(vec!["T".to_string()]),
        params: vec![var.clone()],
        optional: 0,
        ret: Box::new(var),
        predicate: None,
        has_rest: false,
    };
    let (name, mut symbol) = interface(
        "Fn",
        vec![
            ("@call", method(Vec::new(), Type::Number)),
            ("new", method(Vec::new(), Type::Boolean)),
            (
                "apply",
                method(vec![Param::new("g", pick.clone())], Type::Number),
            ),
            ("make", method(Vec::new(), pick.clone())),
        ],
        vec![("pick", pick.clone())],
    );
    symbol.mangled_name = mangled(&name);
    if let TypeKind::Interface {
        call,
        construct,
        index,
        ..
    } = &mut symbol.kind
    {
        *call = Some(method(vec![Param::new("n", Type::Number)], Type::String));
        *construct = Some(method(vec![Param::new("s", Type::String)], fn_ref.clone()));
        *index = Some(submilli_front_end::IndexSignature {
            string_keyof_includes_number: false,
            key: Box::new(Type::Number),
            value: Box::new(pick),
            readonly: true,
        });
    }
    let mut declaration = PackageDeclaration::with_package(package);
    declaration.types.insert(name, symbol);
    declaration.values.insert(
        "f".to_string(),
        ValueSymbol {
            name: "f".to_string(),
            mangled_name: mangled("f"),
            declaration_span: Span::at(FileId(0)),
            kind: ValueKind::Const {
                ty: fn_ref,
                doc: None,
            },
        },
    );
    declaration
}

fn with_signatures(source: &str) -> (TypedAst, Vec<Diagnostic>) {
    let (tree, diagnostics) = SyntaxTree::parse(source, FILE).unwrap();
    assert_eq!(diagnostics, []);
    let all: Vec<PackageDeclaration> = runtime().into_iter().chain([signatures()]).collect();
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    infer_with_features(Features::ALL, source, "main", &tree, &refs, &[]).unwrap()
}

#[test]
fn a_callers_signatures_are_apart_from_its_methods_of_their_names() {
    // TypeScript's reading of the rendered declaration (SUB-1524,
    // SUB-2137): the call and construct signatures, the methods `"@call"`
    // and `"new"`, and a property of a generic function type.
    let source = "import * as sig from \"@acme/sig\";\nconst s: string = sig.f(1);\nconst g: sig.Fn = new sig.f(\"a\");\nconst n: number = sig.f[\"@call\"]();\nconst b: boolean = sig.f.new();\nconst p: number = sig.f.pick(1);\nconst q: number = sig.f.apply((x) => x);\nconst m: string = sig.f.make()(\"m\");\nconst r: string = sig.f[0](\"r\");\n";
    let (_, diagnostics) = with_signatures(source);
    let checked: Vec<&Diagnostic> = diagnostics
        .iter()
        .filter(|diagnostic| !diagnostic.message.starts_with("this compiler cannot lower"))
        .collect();
    assert_eq!(checked, Vec::<&Diagnostic>::new());
    // A call through the call signature and one of the method `new`.
    let source = "import * as sig from \"@acme/sig\";\nconst h = sig.f;\nconst s: string = sig.f(1);\nconst b: boolean = sig.f.new();\n";
    let (typed_ast, diagnostics) = with_signatures(source);
    assert_eq!(diagnostics, []);
    let calls: Vec<(&str, &str)> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::MethodCall { iface, member, .. }
            | TypedExprKind::GenericMethodCall { iface, member, .. } => {
                Some((iface.as_str(), member_label(member)))
            }
            _ => None,
        })
        .collect();
    assert_eq!(calls, [("@acme/sig#Fn", CALL), ("@acme/sig#Fn", "new")]);
    // Its runtime test: the call signature as `call`, the methods, the
    // property of a generic function type, the methods that take or return
    // one and the index signature of them (upstream's
    // `interface_full_form`, INT-049).
    let fn_ref = Type::InterfaceRef {
        mangled: submilli_front_end::mangle::package_symbol("@acme/sig", "Fn"),
        package: submilli_front_end::Package("@acme/sig".to_string()),
        name: "Fn".to_string(),
        args: Vec::new(),
    };
    let Some(FieldNarrowingTest::Interface(test)) = typed_ast.runtime_type_tests.get(&fn_ref)
    else {
        panic!("{:#?}", typed_ast.runtime_type_tests);
    };
    assert_eq!(
        test.methods.iter().map(String::as_str).collect::<Vec<_>>(),
        ["@call", "apply", "make", "new"]
    );
    assert_eq!(
        test.members.keys().map(String::as_str).collect::<Vec<_>>(),
        ["@call", "apply", "make", "new", "pick"]
    );
    assert!(test.members["pick"].ty.is_generic_function(), "{test:#?}");
    assert!(
        test.index
            .as_ref()
            .is_some_and(|index| index.value.is_generic_function()),
        "{test:#?}"
    );
    let Some(Type::Function { params, ret, .. }) = &test.call else {
        panic!("{test:#?}");
    };
    assert_eq!(
        (params.as_slice(), &**ret),
        (&[Type::Number][..], &Type::String)
    );
}

#[test]
fn big_int_from_string_is_the_back_ends_intrinsic_not_a_method() {
    // The prelude declares `BigInt.fromString` as a method since SUB-2202,
    // but the back end has no host function of its name: its call is
    // upstream's `Intrinsic::BigIntFromString` (INT-020), after nothing
    // of the global `BigInt`.
    let source = "const b = BigInt.fromString(\"1\");\n";
    let typed_ast = lowered(source);
    let intrinsics: Vec<&TypedExprKind> = expressions(&typed_ast)
        .into_iter()
        .map(|expr| &expr.kind)
        .filter(|kind| {
            matches!(
                kind,
                TypedExprKind::IntrinsicCall {
                    kind: Intrinsic::BigIntFromString,
                    ..
                }
            )
        })
        .collect();
    assert_eq!(intrinsics.len(), 1);
    assert!(
        !expressions(&typed_ast)
            .iter()
            .any(|expr| matches!(expr.kind, TypedExprKind::EffectThen { .. }))
    );
}

#[test]
fn a_call_of_flat_is_a_call_of_a_generic_method_since_the_repin() {
    // The prelude declares `flat<A, D extends number>(depth?: D):
    // FlatArray<A, D>[]` since SUB-2203 (INT-029's re-pin, D-240), where it
    // declared `flat(depth?: number): T[]`: a call of it is a call of a
    // generic method of the global scope (INT-036), which boxes the depth
    // its declaration types by a type parameter (the declaration's
    // default, `1`, where the call leaves it out), passes no type
    // argument (the prelude does not list it as generic at run time) and
    // casts no result (an array is no erased slot). The call's type is
    // the checker's `FlatArray` of the receiver.
    for (source, depth, ty) in [
        (
            "function f(xs: readonly number[][]): number[] {\n  return xs.flat();\n}\n",
            TypedExprKind::Number(1.0),
            array_of(Type::Number),
        ),
        (
            "function f(xs: number[][]): number[] {\n  return xs.flat(1);\n}\n",
            TypedExprKind::Number(1.0),
            array_of(Type::Number),
        ),
        (
            "function f(xs: string[][][]): string[] {\n  return xs.flat(2);\n}\n",
            TypedExprKind::Number(2.0),
            array_of(Type::String),
        ),
        (
            "function f<T>(xs: T[][]): FlatArray<T[][], 1>[] {\n  return xs.flat<T[][], 1>();\n}\n",
            TypedExprKind::Number(1.0),
            array_of(Type::TypeVar("T".to_string())),
        ),
    ] {
        let typed_ast = lowered(source);
        let (call, call_ty) = only(&typed_ast, |expr| match &expr.kind {
            TypedExprKind::GenericMethodCall { .. } => Some((&expr.kind, &expr.ty)),
            _ => None,
        });
        let TypedExprKind::GenericMethodCall {
            iface,
            member,
            type_args,
            args,
            return_cast,
            type_predicate,
            ..
        } = call
        else {
            panic!("{call:?}");
        };
        assert_eq!(*iface, prelude("Array"), "{source}");
        assert_eq!(member_label(member), "flat", "{source}");
        assert_eq!((type_args, return_cast), (&Vec::new(), &None), "{source}");
        assert!(type_predicate.is_none(), "{source}");
        let [GenericArgument { expr, is_generic }] = args.as_slice() else {
            panic!("{source}\n{args:?}");
        };
        assert!(is_generic, "{source}");
        assert_eq!(at(&typed_ast, *expr).kind, depth, "{source}");
        assert_eq!(*call_ty, ty, "{source}");
    }
}

#[test]
fn an_index_signature_whose_key_holds_a_generic_function_type_is_in_the_test() {
    // A caller's key of a generic function type: in the interface's
    // runtime test as upstream's `index_signatures` gives it (INT-049),
    // rebuilt within the type limits (`substituted`), as any member's
    // type of a declaration is.
    let mut declaration = signatures();
    let pick = Type::Function {
        generics: GenericParameters::unconstrained(vec!["T".to_string()]),
        params: vec![Type::TypeVar("T".to_string())],
        optional: 0,
        ret: Box::new(Type::Void),
        predicate: None,
        has_rest: false,
    };
    for key in [pick.clone(), Type::union(vec![Type::String, pick])] {
        if let Some(TypeSymbol {
            kind: TypeKind::Interface { more_indexes, .. },
            ..
        }) = declaration.types.get_mut("Fn")
        {
            *more_indexes = vec![submilli_front_end::IndexSignature {
                string_keyof_includes_number: false,
                key: Box::new(key),
                value: Box::new(Type::Number),
                readonly: false,
            }];
        }
        let source =
            "import * as sig from \"@acme/sig\";\nconst h = sig.f;\nconst b: boolean = h.new();\n";
        let (tree, diagnostics) = SyntaxTree::parse(source, FILE).unwrap();
        assert_eq!(diagnostics, []);
        let all: Vec<PackageDeclaration> =
            runtime().into_iter().chain([declaration.clone()]).collect();
        let refs: Vec<&PackageDeclaration> = all.iter().collect();
        let (typed_ast, diagnostics) =
            infer_with_features(Features::ALL, source, "main", &tree, &refs, &[]).unwrap();
        assert_eq!(diagnostics, []);
        let fn_ref = Type::InterfaceRef {
            mangled: submilli_front_end::mangle::package_symbol("@acme/sig", "Fn"),
            package: submilli_front_end::Package("@acme/sig".to_string()),
            name: "Fn".to_string(),
            args: Vec::new(),
        };
        let Some(FieldNarrowingTest::Interface(test)) = typed_ast.runtime_type_tests.get(&fn_ref)
        else {
            panic!("{:#?}", typed_ast.runtime_type_tests);
        };
        let keys: Vec<&Type> =
            submilli_front_end::stored_index_signatures(&test.index, &test.more_indexes)
                .map(|index| &*index.key)
                .collect();
        assert!(
            keys.iter()
                .any(|key| submilli_front_end::type_size::any_node(
                    key,
                    &Type::is_generic_function
                )),
            "{test:#?}"
        );
    }
}

#[test]
fn only_the_preludes_from_string_is_the_intrinsic() {
    // A method named `fromString` of any other interface is a method; a
    // script's interface that extends `BigIntConstructor` reaches the
    // prelude's, the intrinsic as `BigInt.fromString` is (INT-020), after
    // its receiver, which JavaScript evaluates (it lowered at INT-029's
    // base as the script interface's method, round 2).
    let source = "interface Parse {\n  fromString(s: string): number;\n}\nfunction f(p: Parse): number {\n  return p.fromString(\"1\");\n}\n";
    let typed_ast = lowered(source);
    let calls: Vec<(&str, &str)> = expressions(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::MethodCall { iface, member, .. } => {
                Some((iface.as_str(), member_label(member)))
            }
            _ => None,
        })
        .collect();
    assert_eq!(calls, [("main#Parse", "fromString")]);
    let source = "interface MyB extends BigIntConstructor {}\nfunction conv(b: MyB): bigint {\n  return b.fromString(\"12\");\n}\n";
    let typed_ast = lowered(source);
    let effect = expressions(&typed_ast)
        .into_iter()
        .find_map(|expr| match &expr.kind {
            TypedExprKind::EffectThen { effect, result } => Some((*effect, *result)),
            _ => None,
        })
        .expect("the receiver's effect");
    assert!(matches!(
        typed_ast.try_expr(effect.0).unwrap().kind,
        TypedExprKind::LocalRef { .. }
    ));
    assert!(matches!(
        typed_ast.try_expr(effect.1).unwrap().kind,
        TypedExprKind::IntrinsicCall {
            kind: Intrinsic::BigIntFromString,
            ..
        }
    ));
}

#[test]
fn a_generic_member_of_a_generic_interface_keeps_its_own_type_parameters_in_its_test() {
    // INT-049: `Wrap<A>`'s method `m<T>(x: T): A` and property `p: <A>(x:
    // A) => A`, at `Wrap<T>` of a script's `T`: the method's own `T` is
    // renamed, so the binding's `T` is not captured (upstream's
    // `rename_capturing_binders`), and the property's own `A` shadows the
    // interface's, so it is not substituted.
    let mut package = PackageDeclaration::with_package(KIT);
    let var = |name: &str| Type::TypeVar(name.to_string());
    let mut m = method(vec![Param::new("x", var("T"))], var("A"));
    m.generics = GenericParameters::unconstrained(vec!["T".to_string()]);
    let p = Type::Function {
        generics: GenericParameters::unconstrained(vec!["A".to_string()]),
        params: vec![var("A")],
        optional: 0,
        ret: Box::new(var("A")),
        predicate: None,
        has_rest: false,
    };
    let (name, mut wrap) = interface("Wrap", vec![("m", m)], vec![("p", p)]);
    if let TypeKind::Interface { generics, .. } = &mut wrap.kind {
        *generics = GenericParameters::unconstrained(vec!["A".to_string()]);
    }
    package.types.extend([(name, wrap)]);
    let source = format!(
        "{IMPORT}function f<T>(w: kit.Wrap<T>): kit.Wrap<T> {{\n  return w;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
    );
    let (typed_ast, messages) = with_package(&source, package);
    assert_eq!(messages, Vec::<String>::new());
    let test = typed_ast
        .runtime_type_tests
        .values()
        .find_map(|test| match test {
            FieldNarrowingTest::Interface(test) if test.members.contains_key("m") => Some(test),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{:#?}", typed_ast.runtime_type_tests));
    let Type::Function {
        generics,
        params,
        ret,
        ..
    } = &test.members["m"].ty
    else {
        panic!("{test:#?}");
    };
    let own = generics.names[0].clone();
    assert_ne!(own, "T", "{test:#?}");
    assert_eq!(params[0], var(&own), "{test:#?}");
    let Type::TypeVar(outer) = &**ret else {
        panic!("{test:#?}");
    };
    assert_ne!(outer, &own, "{test:#?}");
    let Type::Function {
        generics,
        params,
        ret,
        ..
    } = &test.members["p"].ty
    else {
        panic!("{test:#?}");
    };
    let own = var(&generics.names[0]);
    assert_eq!((&params[0], &**ret), (&own, &own), "{test:#?}");
}

#[test]
fn a_view_of_a_class_with_no_alias_in_the_prelude_reads_the_classs_members() {
    // `is_class_instance`'s view arm: a prelude that declares no alias
    // `ReadonlyMap` still has the internal file's view of `Map` (a class
    // since SUB-489), whose reads are the class's (a `FieldAccess` of its
    // accessor, its method through the class), as through the alias.
    let source = "function f(r: ReadonlyMap<string, number>): number {\n  return r.size + (r.has(\"a\") ? 1 : 0);\n}\n";
    let (tree, diagnostics) = SyntaxTree::parse(source, FILE).unwrap();
    assert_eq!(diagnostics, []);
    let mut all = runtime();
    for declaration in &mut all {
        if declaration.package_name == "submilli:prelude" {
            assert!(declaration.types.remove("ReadonlyMap").is_some());
        }
    }
    let refs: Vec<&PackageDeclaration> = all.iter().collect();
    let (typed_ast, diagnostics) =
        infer_with_features(Features::ALL, source, "main", &tree, &refs, &[]).unwrap();
    assert_eq!(diagnostics, []);
    let kinds: Vec<&TypedExprKind> = (0..typed_ast.exprs_len())
        .map(|index| {
            &typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap()
                .kind
        })
        .collect();
    assert!(
        kinds.iter().any(
            |kind| matches!(kind, TypedExprKind::FieldAccess { name, .. } if name.name == "size")
        ),
        "{kinds:#?}"
    );
    assert!(
        kinds.iter().any(|kind| matches!(kind, TypedExprKind::GenericMethodCall { iface, .. } if *iface == prelude("Map"))),
        "{kinds:#?}"
    );
}

#[test]
fn an_object_assign_of_a_source_that_may_be_a_primitive_is_refused_where_its_value_is_used() {
    // TypeScript types the call `T & U`, a `{ a: number } & false` here,
    // though its value is the target (row `object-assign-primitive-source`).
    for call in [
        "Object.assign({ a: 1 }, flag && { b: 2 })",
        "Object.assign({}, text && { b: 2 })",
        "Object.assign({}, { a: 1 }, 5)",
        "Object?.assign({ a: 1 }, text)",
    ] {
        let source = format!(
            "function f(flag: boolean, text: string): void {{\n  console.log({call});\n}}\n"
        );
        let expected = not_lowered(
            &source,
            call,
            "the value of an `Object.assign` of a source that may be a primitive",
        );
        let note = "the value is always the target object, but TypeScript types it as the primitive that a source may be (`false` of `flag && { b: 2 }`) too (owner PRF-061): spread the source (`{ ...target, ...(flag && { b: 2 }) }`), or pass an object in each case (`flag ? { b: 2 } : {}`)";
        let expected = Diagnostic {
            notes: vec![(expected.span, note.to_string())],
            ..expected
        };
        assert_eq!(refused(&source), [expected], "{source}");
    }
    // (Onto a primitive, the value is an object that wraps it.)
    let call = "Object.assign(text, { a: 1 })";
    let source = format!("function f(text: string): void {{\n  console.log({call});\n}}\n");
    let expected = not_lowered(
        &source,
        call,
        "the value of an `Object.assign` onto a value that may be a primitive",
    );
    let note = "the value is an object that wraps the primitive, but TypeScript types it as the primitive (owner PRF-061): assign onto an object (`Object.assign({}, source)`), or use the primitive itself";
    let expected = Diagnostic {
        notes: vec![(expected.span, note.to_string())],
        ..expected
    };
    assert_eq!(refused(&source), [expected], "{source}");
    // The value of none of these is a primitive's by its type, or it goes
    // nowhere.
    for call in [
        "Object.assign({ a: 1 }, flag && { b: 2 });",
        "void (Object.assign({ a: 1 }, text));",
        "console.log(Object.assign({ a: 1 }, flag ? { b: 2 } : {}));",
        "console.log(Object.assign({ a: 1 }, maybe));",
        "console.log(Object.assign({ a: 1 }, data));",
        "console.log(Object.assign({ a: 1 }, ...rest));",
    ] {
        lowered(&format!(
            "function f(flag: boolean, text: string, maybe: {{ b: number }} | undefined, data: unknown, rest: unknown[]): void {{\n  {call}\n}}\n"
        ));
    }
    // Another `assign` is no `Object.assign`.
    lowered(
        "const own = {\n  assign: (a: number, b: number): number => a + b,\n};\nconsole.log(own.assign(1, 2));\n",
    );
}

/// What the programs of a source that is an instance declare.
const ASSIGNED: &str = "class P {\n  x = 1;\n  m(): number {\n    return this.x;\n  }\n}\nclass Q extends P {\n  y = 2;\n}\ninterface Shape {\n  x: number;\n}\nfunction keep<T>(v: T): T {\n  return v;\n}\n";

#[test]
fn an_object_assign_of_an_instance_is_refused_where_its_value_is_used() {
    // The value is the target, of the source's own properties, though
    // TypeScript types it as the class or array too (row
    // `object-assign-instance-source`).
    let object = "spread the source into an object (`{ ...target, ...source }`), which TypeScript types by its own properties";
    let array = "copy the array (`[...source]`)";
    for (call, part, repair) in [
        ("Object.assign({}, p)", "P", object),
        ("Object.assign({}, p, { x: 2 })", "P", object),
        ("Object.assign({ k: 1 }, { l: 1 }, q)", "Q", object),
        ("Object.assign({}, maybe)", "P", object),
        ("Object.assign({}, t)", "P", object),
        // (An instance of the base is none of the class.)
        ("Object.assign(p, q)", "Q", object),
        // (One of the target's types is no `P`.)
        ("Object.assign(either, p)", "P", object),
        ("Object.assign({}, new Error(\"no\"))", "Error", object),
        (
            "Object.assign({}, new Map<string, number>())",
            "Map<string, number>",
            object,
        ),
        ("Object.assign({}, call)", "() => number", object),
        ("Object.assign({ k: 1 }, xs)", "number[]", array),
        (
            "Object.assign({}, fixed)",
            "readonly [number, string]",
            array,
        ),
    ] {
        let source = format!(
            "{ASSIGNED}function f<T extends P>(p: P, q: Q, maybe: P | undefined, either: P | Shape, t: T, call: () => number, xs: number[], fixed: readonly [number, string]): void {{\n  keep({call});\n}}\n"
        );
        let expected = not_lowered(
            &source,
            call,
            "the value of an `Object.assign` of a source that is an instance, an array or a function",
        );
        let note = format!(
            "the value is always the target object, which is no `{part}`, but TypeScript types it as the source's `{part}` too (owner PRF-061): {repair}, or assign onto a `{part}`"
        );
        let expected = Diagnostic {
            notes: vec![(expected.span, note)],
            ..expected
        };
        assert_eq!(refused(&source), [expected], "{source}");
    }
    // The target is of the source's class or array already, the source is of
    // an object type, or the value goes nowhere.
    for call in [
        "keep(Object.assign(new P(), p));",
        "keep(Object.assign(new P(), { x: 2 }));",
        "keep(Object.assign(q, p));",
        "keep(Object.assign([1, 2], xs));",
        "keep(Object.assign([], xs));",
        "keep(Object.assign({}, shape));",
        "keep(Object.assign({}, shape, { call: () => 1 }));",
        "keep(Object.assign({}, u));",
        "Object.assign(shape, p);",
    ] {
        lowered(&format!(
            "{ASSIGNED}function f<U extends object>(p: P, q: Q, xs: number[], shape: Shape, u: U): void {{\n  {call}\n}}\n"
        ));
    }
}

/// What is read of the value of `Object.assign` by a type that something
/// else gives: an own field of the source's instance alone, or nothing.
#[test]
fn an_object_assign_of_an_instance_used_at_a_shape_of_its_fields_is_lowered() {
    let of = |body: &str| {
        format!(
            "{ASSIGNED}interface Wide {{\n  k: number;\n  length: number;\n}}\nclass Counted {{\n  get n(): number {{\n    return 1;\n  }}\n}}\nfunction show(v: unknown): void {{\n  console.log(v);\n}}\nfunction f(p: P, xs: number[], c: Counted, e: Error): unknown {{\n  {body}\n  return 1;\n}}\n"
        )
    };
    for body in [
        "show(Object.assign({}, p));",
        "show((Object.assign({}, p)));",
        "show(Object.assign({}, xs));",
        "const o: object = Object.assign({}, p);\n  show(o);",
        "const s: Shape | null = Object.assign({}, p);\n  show(s);",
        "if (p.x > 0) return Object.assign({}, p);",
        "const g = (): Shape => Object.assign({}, p);\n  show(g());",
        "const s = Object.assign({}, p) as Shape;\n  show(s.x);",
        // A `const`, by each of its uses; another of its name is none.
        "const r = Object.assign({}, p);\n  r;\n  show(r);\n  {\n    const r = 1;\n    show(r + 1);\n  }\n  show({ r: 1 }.r);\n  {\n    const r = 1;\n    show({ r });\n  }",
        // The target has what the instance's class gives it.
        "const w: { length: number } = Object.assign({ length: 1 }, xs);\n  show(w);",
        "const w: Wide = Object.assign({ k: 1, length: 1 }, e, xs);\n  show(w);",
    ] {
        lowered(&of(body));
    }
    for (body, call) in [
        // A method, an accessor, a member the runtime declares.
        (
            "const m: { m(): number } = Object.assign({}, p);\n  show(m);",
            "Object.assign({}, p)",
        ),
        (
            "const n: { readonly n: number } = Object.assign({}, c);\n  show(n);",
            "Object.assign({}, c)",
        ),
        (
            "const n: { length: number } = Object.assign({}, xs);\n  show(n);",
            "Object.assign({}, xs)",
        ),
        (
            "const n: { message: string } = Object.assign({}, e);\n  show(n);",
            "Object.assign({}, e)",
        ),
        // At the class, in one of the union's members too.
        (
            "const n: P | null = Object.assign({}, p);\n  show(n);",
            "Object.assign({}, p)",
        ),
        // Read by what gives no type of its own, or by a `const` read so.
        ("show([Object.assign({}, p)]);", "Object.assign({}, p)"),
        ("show(Object.assign({}, p).x);", "Object.assign({}, p)"),
        (
            "const r = Object.assign({}, p);\n  show(r);\n  show(r.x);",
            "Object.assign({}, p)",
        ),
        (
            "const r = Object.assign({}, p);\n  show({ r });",
            "Object.assign({}, p)",
        ),
        (
            "let r = Object.assign({}, p);\n  show(r);",
            "Object.assign({}, p)",
        ),
        (
            "const { x } = Object.assign({}, p);\n  show(x);",
            "Object.assign({}, p)",
        ),
    ] {
        let source = of(body);
        let found = refused(&source);
        let expected = not_lowered(
            &source,
            call,
            "the value of an `Object.assign` of a source that is an instance, an array or a function",
        );
        assert!(
            matches!(found.as_slice(), [one] if one.span == expected.span && one.message == expected.message),
            "{source}\n{found:#?}"
        );
    }
    // Another module may read the `const` as the class.
    let exported = format!("{ASSIGNED}export const r = Object.assign({{}}, new P());\n");
    assert_eq!(refused(&exported).len(), 1);
    let exported = format!("{ASSIGNED}const r = Object.assign({{}}, new P());\nexport {{ r }};\n");
    assert_eq!(refused(&exported).len(), 1);
}
