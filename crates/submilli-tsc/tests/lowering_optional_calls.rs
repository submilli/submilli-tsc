//! Optional calls of class and union members (INT-084, D-502), through the
//! API: a `?.` or `!` call of a member some classes of a union have as a
//! method and others not (I-375), of a class's optional method a write may
//! replace (I-387, with I-347's `Object.assign`), a `?.` call its dispatch
//! tests that a chain goes on after (I-394), a call of a member ending a
//! chain in parentheses under `!` or a `satisfies` (I-396), and a `?.` call
//! through a cast of an interface's optional method (I-415): the tree's
//! form, the guards' edges, the refusals with their owners, programs with
//! errors and the bounds. The parity crate runs such trees through
//! upstream's back end (`submilli-tsc-contract-parity/tests/lowering/746_*`
//! on).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, FileId, StmtId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// Each diagnostic's text in `source`, its message and its first note.
fn located(source: &str) -> Vec<(String, String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .into_iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            let note = diagnostic
                .notes
                .first()
                .map(|note| note.1.clone())
                .unwrap_or_default();
            (source[start..end].to_string(), diagnostic.message, note)
        })
        .collect()
}

fn exprs(typed_ast: &TypedAst) -> Vec<&TypedExpr> {
    (0..typed_ast.exprs_len())
        .map(|index| {
            typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .unwrap()
        })
        .collect()
}

fn stmts(typed_ast: &TypedAst) -> Vec<&TypedStmtKind> {
    (0..typed_ast.stmts_len())
        .map(|index| {
            &typed_ast
                .try_stmt(StmtId(u32::try_from(index).unwrap()))
                .unwrap()
                .kind
        })
        .collect()
}

/// How many reads of the property `name` by name the tree has.
fn reads(typed_ast: &TypedAst, name: &str) -> usize {
    exprs(typed_ast)
        .into_iter()
        .filter(|e| matches!(&e.kind, TypedExprKind::FieldAccess { name: read, .. } if read.name == name))
        .count()
}

/// How many calls of a function value passing a receiver the tree has.
fn passing(typed_ast: &TypedAst) -> usize {
    exprs(typed_ast)
        .into_iter()
        .filter(|e| {
            matches!(
                e.kind,
                TypedExprKind::CallClosure {
                    receiver: Some(_),
                    ..
                }
            )
        })
        .count()
}

/// How many method calls of the member `m` by name the tree has.
fn method_calls(typed_ast: &TypedAst) -> usize {
    exprs(typed_ast)
        .into_iter()
        .filter(|e| {
            matches!(&e.kind, TypedExprKind::MethodCall { member: submilli_front_end::Member::Named(name), .. } if name.name == "m")
        })
        .count()
}

/// How many temporaries of the role `role` (`#<role>_<n>`) the tree
/// declares.
fn declared(typed_ast: &TypedAst, role: &str) -> usize {
    let prefix = format!("#{role}_");
    stmts(typed_ast)
        .into_iter()
        .filter(
            |s| matches!(s, TypedStmtKind::Const { name, .. } if name.name.starts_with(&prefix)),
        )
        .count()
}

/// How many `instanceof` tests the tree has.
fn instance_tests(typed_ast: &TypedAst) -> usize {
    exprs(typed_ast)
        .into_iter()
        .filter(|e| matches!(e.kind, TypedExprKind::InstanceOf { .. }))
        .count()
}

const ONE_OPTIONAL: &str = "class C {\n  v = 3;\n  m?(): number {\n    return this.v;\n  }\n}\n";

const METHOD_AND_FIELD: &str = "class A {\n  v = 1;\n  m?(): number {\n    return this.v;\n  }\n}\nclass B {\n  m?: () => number;\n}\n";

// I-387: a class's optional method, read as its property's value
// ---------------------------------------------------------------------

#[test]
fn a_classs_optional_method_is_read_as_its_propertys_value_and_called_with_its_receiver() {
    // `?.` holds the receiver, then the function its object view reads
    // (`#own_n: { m?: () => number }`), tests it and calls it with the
    // receiver; `!` asserts it present.
    let source = format!(
        "{ONE_OPTIONAL}function main(): number {{\n  const c = new C();\n  Object.assign(c, {{ m: undefined }});\n  return (c.m?.() ?? 9) + c.m!();\n}}\n"
    );
    // (The `Object.assign` is row `method-write-by-call`'s error, O-595.)
    let (typed_ast, others) =
        common::typecheck_writing_methods(&source, FILE, &["{ m: undefined }"]);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    assert_eq!(method_calls(&typed_ast), 0);
    assert_eq!((reads(&typed_ast, "m"), passing(&typed_ast)), (2, 2));
    assert_eq!(declared(&typed_ast, "own"), 2);
    // The `?.`'s test of the held function, the `!`'s assertion.
    assert!(
        exprs(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::NonNullAssert { .. }))
    );
    // Whatever writes the script makes, and of a write that may replace
    // it (a function's, an alias's, a key of no literal), by a subclass's
    // field or parameter property over it, a numeric name: the read.
    // (A write of a class's method, `undefined` too, is row
    // `method-slot-write`'s error, O-192, PRF-024, beside which the program
    // lowers as without it.)
    let moved = [
        (
            "class A {\n  m?(): number {\n    return 1;\n  }\n  a = 0;\n}\nclass B {\n  m?(): number {\n    return 2;\n  }\n  b = 0;\n}\nfunction clear(a: A): void {\n  a.m = undefined;\n}\nfunction f(u: A | B): number {\n  return (u.m?.() ?? 9) + u.m!();\n}\nfunction main(): number { return 0; }",
            &["a.m"][..],
        ),
        (
            "class C {\n  0?(): number {\n    return 1;\n  }\n}\nfunction put(xs: number[], i: number): void {\n  xs[i] = 1;\n}\nfunction main(): number {\n  return new C()[0]?.() ?? 9;\n}",
            &[][..],
        ),
        (
            "class B {\n  m?(): number {\n    return 1;\n  }\n}\nclass D extends B {\n  override m?: () => number;\n}\nfunction main(): number {\n  const b: B = new D();\n  return b.m?.() ?? 9;\n}",
            &[][..],
        ),
        (
            "class B {\n  m?(): number {\n    return 1;\n  }\n}\nclass D extends B {\n  constructor(public override m: (() => number) | undefined) {\n    super();\n  }\n}\nfunction main(): number {\n  const b: B = new D(undefined);\n  return b.m?.() ?? 9;\n}",
            &[][..],
        ),
        (
            "class C {\n  m?(): number {\n    return 1;\n  }\n}\nfunction put(r: Record<string, number>, k: string): void {\n  r[k] = 1;\n}\nfunction main(): number {\n  return new C().m?.() ?? 9;\n}",
            &[][..],
        ),
        (
            "class C {\n  m?(): number {\n    return 1;\n  }\n}\nfunction clear(c: C): void {\n  c.m = undefined;\n}\nfunction main(): number {\n  const c = new C();\n  clear(c);\n  return c.m?.() ?? 9;\n}",
            &["c.m"][..],
        ),
        (
            "class C {\n  m?(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  const c = new C();\n  const i: { m?: () => number } = c;\n  i[\"m\"] = undefined;\n  return c.m!();\n}",
            &[][..],
        ),
    ];
    for (source, writes) in moved {
        let (typed_ast, others) = common::typecheck_writing_methods(source, FILE, writes);
        assert!(others.is_empty(), "{source}\n{others:#?}");
        assert!(
            reads(&typed_ast, "m") + reads(&typed_ast, "0") >= 1,
            "{source}"
        );
        assert!(passing(&typed_ast) >= 1, "{source}");
    }
}

#[test]
fn a_classs_required_method_keeps_its_call_by_name() {
    // The guard's other edge: a method no class of the receiver has as
    // optional and every value has as a method is the class's call (a call
    // by name finds an own property first too, CD-022 (1)), through `?.`
    // (which tests nothing) or `!`.
    let typed_ast = lowered(
        "class C {\n  m(): number {\n    return 1;\n  }\n}\nfunction main(): number {\n  const c = new C();\n  return (c.m?.() ?? 9) + c.m!();\n}\n",
    );
    assert_eq!(method_calls(&typed_ast), 2);
    assert_eq!(reads(&typed_ast, "m"), 0);
    // Through `super`, the base's prototype's method, whatever own property
    // the instance holds: the direct call of the base's method.
    let typed_ast = lowered(
        "class Base {\n  method?(): number {\n    return 1;\n  }\n}\nclass Derived extends Base {\n  m1(): number | undefined {\n    return super.method?.();\n  }\n  m2(): number | undefined {\n    return super[\"method\"]?.();\n  }\n}\nfunction main(): number {\n  return new Derived().m1() ?? 0;\n}\n",
    );
    assert_eq!(reads(&typed_ast, "method"), 0);
    assert_eq!(
        exprs(&typed_ast)
            .into_iter()
            .filter(|e| matches!(e.kind, TypedExprKind::SuperMethodCall { .. }))
            .count(),
        2
    );
    // Of a union of classes that each have it: their dispatch by class.
    let typed_ast = lowered(
        "class A {\n  m(): number {\n    return 1;\n  }\n}\nclass B {\n  m(): number {\n    return 2;\n  }\n}\nfunction f(u: A | B): number {\n  return u.m!();\n}\nfunction main(): number {\n  return f(new A());\n}\n",
    );
    assert_eq!(reads(&typed_ast, "m"), 0);
    assert_eq!(instance_tests(&typed_ast), 1);
}

#[test]
fn an_optional_method_of_a_type_parameters_value_and_of_this_is_read_as_its_property() {
    // A value of a type parameter: its bound's values (`T extends A | B`,
    // `T extends A`); `this` in the class's own method.
    let source = format!(
        "{METHOD_AND_FIELD}function f<T extends A | B>(u: T): number {{\n  return u.m?.() ?? 9;\n}}\nfunction g<T extends A>(u: T): number {{\n  return (u.m?.() ?? 8) + u.m!();\n}}\nclass K {{\n  m?(): number {{\n    return 2;\n  }}\n  run(): number {{\n    return this.m?.() ?? 7;\n  }}\n}}\nfunction main(): number {{\n  return f(new A()) + g(new A()) + new K().run();\n}}\n"
    );
    let typed_ast = lowered(&source);
    assert_eq!(method_calls(&typed_ast), 0);
    assert_eq!((reads(&typed_ast, "m"), passing(&typed_ast)), (4, 4));
}

#[test]
fn a_bang_inside_a_cast_of_an_optional_method_asserts_its_property() {
    // `(d.m! as F)?.()`, `(<F>d.m!)?.()`, `(d["m"]! as F)()` (behavior review,
    // round 2): the `!` asserts the property's value (O-42), so the cast's
    // `?.` tests nothing; of an interface's optional method, the `!` of its
    // call (the base's route).
    let source = format!(
        "{ONE_OPTIONAL}interface I {{\n  m?(): number;\n}}\nfunction f(d: C, i: I): number {{\n  return (d.m! as () => number)?.() + (<() => number>d.m!)?.() + (d[\"m\"]! as () => number)() + (i.m! as () => number)?.();\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
    );
    let typed_ast = lowered(&source);
    assert_eq!(declared(&typed_ast, "own"), 3);
    // Each call's held callee asserted, none tested for `undefined`.
    let asserted = exprs(&typed_ast)
        .into_iter()
        .filter(|e| matches!(e.kind, TypedExprKind::NonNullAssert { .. }))
        .count();
    assert!(asserted >= 4, "{asserted}");
    assert_eq!(declared(&typed_ast, "chain"), 0);
}

#[test]
fn an_optional_method_through_a_cast_whose_call_is_the_members_is_read_as_its_property() {
    // (`casts`' view, I-340: the cast's call is the member's.)
    let source = format!(
        "{ONE_OPTIONAL}function main(): number {{\n  const c = new C();\n  const a = (c.m as (() => number) | undefined)?.() ?? 8;\n  const b = (c.m as (() => unknown) | undefined)?.() ?? 9;\n  return a + String(b).length;\n}}\n"
    );
    let typed_ast = lowered(&source);
    assert_eq!(method_calls(&typed_ast), 0);
    assert_eq!((reads(&typed_ast, "m"), passing(&typed_ast)), (2, 2));
    // Under `!` around a cast whose call is the member's (behavior review,
    // round 1), of a class and of a union.
    let source = format!(
        "{ONE_OPTIONAL}class F {{\n  m?: () => number = () => 2;\n}}\nfunction f(c: C, u: C | F): unknown {{\n  return [(c.m as (() => unknown) | undefined)!(), (u.m as (() => unknown) | undefined)!()];\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
    );
    let typed_ast = lowered(&source);
    assert_eq!(method_calls(&typed_ast), 0);
    assert_eq!((declared(&typed_ast, "own"), passing(&typed_ast)), (2, 2));
    // Under a `satisfies`, which names what its operand names, inside a `!`
    // too.
    let source = format!(
        "{ONE_OPTIONAL}function main(): number {{\n  const c = new C();\n  return ((c.m satisfies unknown)?.() ?? 8) + (c.m satisfies unknown)!();\n}}\n"
    );
    let typed_ast = lowered(&source);
    assert_eq!(method_calls(&typed_ast), 0);
    assert_eq!((reads(&typed_ast, "m"), passing(&typed_ast)), (2, 2));
}

// I-375: a member some classes have as a method and other values not
// ---------------------------------------------------------------------

#[test]
fn a_member_some_classes_have_as_a_method_is_read_as_its_property_through_question_dot_and_bang() {
    for (others, call) in [
        // A bodyless optional method (a field no initializer sets).
        ("class B {\n  m?(): number;\n}\n", "u.m?.() ?? 9"),
        ("class B {\n  m?(): number;\n}\n", "u.m!()"),
        // A field, optional or of a type with `undefined`.
        ("class B {\n  m?: () => number;\n}\n", "u.m?.() ?? 9"),
        (
            "class B {\n  m: (() => number) | undefined = () => 2;\n}\n",
            "u.m?.() ?? 9",
        ),
        // An object type's method, beside a class's required one.
        ("type B = { m?(): number };\n", "u.m?.() ?? 9"),
        // A script interface's method signature, optional or not (its object
        // holds it by name; behavior review, round 1).
        ("interface B {\n  m?(): number;\n}\n", "u.m?.() ?? 9"),
        ("interface B {\n  m?(): number;\n}\n", "u.m!()"),
        // By a literal key, and by a key of one literal type.
        ("class B {\n  m?: () => number;\n}\n", "u[\"m\"]?.() ?? 9"),
        ("class B {\n  m?: () => number;\n}\n", "u[k]!()"),
        // After a `?.` of the receiver.
        ("class B {\n  m?: () => number;\n}\n", "w?.m?.() ?? 5"),
    ] {
        let source = format!(
            "class A {{\n  m(): number {{\n    return 1;\n  }}\n}}\n{others}const k = \"m\";\nfunction f(u: A | B, w: A | B | undefined): number {{\n  return {call};\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert_eq!(instance_tests(&typed_ast), 0, "{source}");
        assert_eq!(declared(&typed_ast, "own"), 1, "{source}");
        assert_eq!(passing(&typed_ast), 1, "{source}");
    }
}

#[test]
fn a_key_of_one_literal_type_runs_after_the_receiver_in_the_property_read() {
    // `u[key()]?.()`, `a[(log += "k", "m")]?.()` (behavior review, round
    // 1): the dispatch holds the receiver, then runs the key, then reads
    // the property.
    let typed_ast = lowered(&format!(
        "{METHOD_AND_FIELD}let log = \"\";\nfunction key(): \"m\" {{\n  log += \"k\";\n  return \"m\";\n}}\nfunction f(a: A, u: A | B): number {{\n  return (a[(log += \"k\", \"m\")]?.() ?? 7) + (u[key()]?.() ?? 7) + u[key()]!();\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
    ));
    let keys = exprs(&typed_ast)
        .into_iter()
        .filter(|e| matches!(&e.kind, TypedExprKind::Call { mangled, .. } if mangled.as_str().ends_with("#key")))
        .count();
    assert_eq!(keys, 2);
    assert_eq!(declared(&typed_ast, "own"), 3);
}

#[test]
fn a_primitives_method_beside_a_classs_optional_one_is_its_interfaces_call_by_tag() {
    // `u.at?.(1)` of an `A | string`: the string's group calls `String#at`,
    // told apart by `typeof`; the objects' group reads the property.
    let typed_ast = lowered(
        "class A {\n  at?(i: number): string {\n    return \"a\" + i;\n  }\n}\nfunction f(u: A | string): unknown {\n  return u.at?.(1);\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert!(
        exprs(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::TypeofTag { .. }))
    );
    assert_eq!(declared(&typed_ast, "own"), 1);
    assert_eq!(passing(&typed_ast), 1);
}

#[test]
fn a_narrowed_thiss_member_through_question_dot_or_bang_is_read_as_its_property() {
    let _trusted = common::trusting_guards();
    // A `this` narrowed to what its class does not declare: whatever
    // subclass the instance is, its property by name.
    let typed_ast = lowered(
        "interface G {\n  greet?(): string;\n}\nclass C {\n  isG(): this is G {\n    return true;\n  }\n  run(): string {\n    if (this.isG()) {\n      return (this.greet?.() ?? \"none\") + this.greet!();\n    }\n    return \"no\";\n  }\n}\nclass D extends C {\n  greet(): string {\n    return \"hi\";\n  }\n}\nfunction main(): string {\n  return new D().run();\n}\n",
    );
    assert_eq!(instance_tests(&typed_ast), 0);
    assert_eq!((declared(&typed_ast, "own"), passing(&typed_ast)), (2, 2));
}

#[test]
fn a_narrowed_thiss_call_inside_anothers_arguments_is_read_as_its_property() {
    let _trusted = common::trusting_guards();
    // `this.g!(this.h!())` (rust review, round 2): the inner call holds the
    // narrowed `this` while the outer one does.
    let typed_ast = lowered(
        "interface G {\n  g?(x: number): number;\n  h?(): number;\n}\nclass C {\n  isG(): this is G {\n    return true;\n  }\n  run(): number {\n    if (this.isG()) {\n      return this.g!(this.h!()) + (this.g?.(this.h?.() ?? 1) ?? 0);\n    }\n    return 0;\n  }\n}\nclass D extends C {\n  g(x: number): number {\n    return x * 10;\n  }\n  h(): number {\n    return 3;\n  }\n}\nfunction main(): number {\n  return new D().run();\n}\n",
    );
    assert_eq!(declared(&typed_ast, "own"), 4);
}

#[test]
fn a_narrowed_thiss_refused_member_through_question_dot_is_refused_once() {
    let _fields = common::asserting_fields();
    let _trusted = common::trusting_guards();
    // A generic subclass whose member is not of the access's type (I-373,
    // INT-102): the question the chain asks takes back what its walk
    // refused, and the call's route reports it, once.
    let source = "interface G {\n  g?(): number;\n}\nclass C {\n  isG(): this is G {\n    return true;\n  }\n  t(): number {\n    if (this.isG()) {\n      return this.g?.() ?? 0;\n    }\n    return 0;\n  }\n}\nclass D<T> extends C {\n  g!: () => T;\n}\nfunction main(): number {\n  return 0;\n}\n";
    let found = located(source);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert_eq!(
        found[0].1,
        not_lowered(
            "the member `g` of `this` narrowed, which the generic class `D` declares at a type of its type parameters that is not the access's"
        )
    );
}

#[test]
fn a_call_by_a_key_of_one_literal_type_of_a_class_and_an_object_is_dispatched() {
    // `o[k]()` of an `{ m(): number } | A` (I-375): as `o.m()`, the key run
    // after the receiver.
    let typed_ast = lowered(
        "class A {\n  m(): number {\n    return 1;\n  }\n}\nlet log = \"\";\nfunction key(): \"m\" {\n  log += \"k\";\n  return \"m\";\n}\nfunction f(o: { m(): number } | A): number {\n  const k = \"m\";\n  return o[k]() + o[key()]();\n}\nfunction main(): number {\n  return f(new A()) + f({ m() { return 2; } });\n}\n",
    );
    // (Each call's held callee's chain and its calls' chain.)
    assert_eq!(instance_tests(&typed_ast), 4);
    // Every class of it a method's: the classes' dispatch (the guard's
    // other edge, `groups_call_class_methods`).
    lowered(
        "class A {\n  m(): number {\n    return 1;\n  }\n}\nclass B {\n  m(): number {\n    return 2;\n  }\n}\nfunction f(o: A | B): number {\n  const k = \"m\";\n  return o[k]();\n}\nfunction main(): number {\n  return f(new A());\n}\n",
    );
}

#[test]
fn a_built_ins_member_beside_a_classs_optional_method_is_told_apart() {
    // A key of several names, `u[k]?.()`, is a call by the key's names, each
    // read as its property's value: `keyed_calls`, INT-085, D-507.
    lowered(
        "class A {\n  m?(): number {\n    return 1;\n  }\n  n?(): number {\n    return 2;\n  }\n}\nclass B {\n  m?: () => number;\n  n?: () => number;\n}\nfunction f(u: A | B, k: \"m\" | \"n\"): unknown {\n  return u[k]?.();\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    // A built-in class's method beside a class's optional one (`Map#get`,
    // a class since SUB-489, INT-123): the classes' dispatch, as two
    // script classes' (the parity crate runs it, `868_*.ts`).
    lowered(
        "class A {\n  get?(k: string): number {\n    return 1;\n  }\n}\nfunction f(u: A | Map<string, number>): unknown {\n  return u.get?.(\"x\");\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    // A member an array or a byte array reads off its prototype beside a
    // class's method (INT-131): each kind's by its run-time test, the
    // method's own call, the class's by name, by one name and by a key of
    // several.
    for (member, call) in [
        ("at?", "u.at?.(0)"),
        ("at?", "u.at!(0)"),
        ("at", "u.at!(0)"),
        ("at?", "u[k]?.(0)"),
    ] {
        let source = format!(
            "class A {{\n  {member}(i: number): number {{\n    return 1;\n  }}\n  indexOf?(i: number): number {{\n    return 1;\n  }}\n}}\nfunction f(u: A | number[] | Uint8Array, k: \"at\" | \"indexOf\"): unknown {{\n  return {call};\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        let typed_ast = lowered(&source);
        let names = if call.starts_with("u[") { 2 } else { 1 };
        assert_eq!(
            method_calls_of(&typed_ast, "submilli:prelude#Array"),
            names,
            "{source}"
        );
        assert_eq!(
            method_calls_of(&typed_ast, "submilli:prelude#Uint8Array"),
            names,
            "{source}"
        );
        assert_eq!(reads(&typed_ast, "at"), 1, "{source}");
    }
    // An `Error`'s member, which no run-time test here tells apart: by name
    // off every object, as JavaScript reads it (the back end finds no
    // inherited member so, SUB-2526).
    let typed_ast = lowered(
        "class E extends Error {\n  toString?(): string {\n    return \"e\";\n  }\n}\nfunction f(u: E | Error): unknown {\n  return u.toString?.();\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(reads(&typed_ast, "toString"), 1);
}

/// The calls of a method of the interface `iface`, `Array.isArray` left out.
fn method_calls_of(typed_ast: &TypedAst, iface: &str) -> usize {
    exprs(typed_ast)
        .into_iter()
        .filter(|e| {
            matches!(&e.kind, TypedExprKind::MethodCall { iface: of, .. }
                | TypedExprKind::GenericMethodCall { iface: of, .. } if of.as_str() == iface)
        })
        .count()
}

#[test]
fn a_question_dot_call_through_a_cast_of_an_interfaces_optional_method_holds_the_member() {
    // The member's value is held and tested, and called with its receiver
    // through the cast's view: the receiver run once.
    let typed_ast = lowered(
        "interface I {\n  m?(x: number): number;\n}\nlet n = 0;\nconst a: I = {\n  m(x) {\n    return x * 2;\n  },\n};\nfunction get(): I {\n  n++;\n  return a;\n}\nfunction main(): string {\n  return String((get().m as ((x: number) => number) | undefined)?.(3)) + String((a.m as ((x: number) => unknown) | undefined)?.(3)) + String(n);\n}\n",
    );
    assert_eq!(passing(&typed_ast), 2);
    let calls = exprs(&typed_ast)
        .into_iter()
        .filter(|e| matches!(&e.kind, TypedExprKind::Call { mangled, .. } if mangled.as_str().ends_with("#get")))
        .count();
    assert_eq!(calls, 1);
    // A cast to a type the member's call result is not (`unknown`): viewed.
    assert!(exprs(&typed_ast).iter().any(|e| matches!(
        &e.kind,
        TypedExprKind::Cast {
            target_ty: Type::Unknown,
            check: None,
            ..
        }
    )));
}

// I-396: a call of a member ending a chain in parentheses
// ---------------------------------------------------------------------

/// The asserted chain's `!` of `undefined` (`NonNullAssert { Sequence {
/// const #absent_n = undefined } #absent_n }`) in `typed_ast`.
fn asserted_absent(typed_ast: &TypedAst) -> usize {
    exprs(typed_ast)
        .into_iter()
        .filter(|e| {
            let TypedExprKind::NonNullAssert { value } = &e.kind else {
                return false;
            };
            matches!(
                &typed_ast.try_expr(*value).unwrap().kind,
                TypedExprKind::Sequence { stmts, .. }
                    if stmts.iter().any(|s| matches!(&typed_ast.try_stmt(*s).unwrap().kind,
                        TypedStmtKind::Const { name, .. } if name.name.starts_with("#absent_")))
            )
        })
        .count()
}

#[test]
fn a_call_of_a_member_ending_a_chain_in_parentheses_under_bang_continues_the_chain() {
    // `(x?.h.at!)(0)` and `(x?.h.at!)?.(1)`: the call is the member's, in
    // the chain's branch that found a value; where it found none, the `!`
    // of `undefined` throws (O-42).
    for call in ["(x?.h.at!)(0)", "(x?.h.at!)?.(1)", "((x?.h.at)!)(0)"] {
        let source = format!(
            "type H = {{ at?: (i: number) => unknown; push(x: number): number }};\nfunction t(x: {{ h: H }} | undefined): unknown {{\n  return {call};\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert_eq!(asserted_absent(&typed_ast), 1, "{source}");
        // The call is in the chain: no held value of its own (`x`, which
        // nothing assigns, is read again, I-715).
        assert_eq!(declared(&typed_ast, "chain"), 0, "{source}");
    }
}

#[test]
fn a_call_of_a_member_in_parentheses_of_no_bang_or_tested_keeps_its_route() {
    // The guard's other edges: no parentheses (`x?.h.at!(1)`, the chain's
    // own call), a `?.` call of no `!` (I-346's chain, whose `?.` gives
    // `undefined`).
    let typed_ast = lowered(
        "type H = { at?: (i: number) => unknown };\nfunction t(x: { h: H } | undefined): unknown {\n  return x?.h.at!(1);\n}\nfunction u(x: { h: H } | undefined): unknown {\n  return (x?.h.at)?.(1);\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(asserted_absent(&typed_ast), 0);
    // (A plain call of no `!`, `(x?.h.at)(1)`, is the pin's TS2722 alone,
    // which covers the member route's refusal: I-436, INT-076,
    // `lowering_error_roots`.)
}

#[test]
fn a_call_of_a_member_ending_a_chain_under_satisfies_continues_the_chain() {
    // `(x?.at satisfies unknown)?.(1)` of an `at` that is not optional: the
    // call's `?.` tests the member's own read, which holds no `undefined`,
    // so the call is in the chain's branch that found a value, with its
    // receiver (a dispatch, as `at` may be an array's method).
    let typed_ast = lowered(
        "type F = (i: number) => unknown;\nfunction t(x: { at: F } | undefined): string {\n  return String((x?.at satisfies unknown)?.(1));\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    // (`x`, which nothing assigns, is read again, I-715: no held value.)
    assert_eq!(declared(&typed_ast, "chain"), 0);
    assert_eq!(asserted_absent(&typed_ast), 0);
}

// I-394: a `?.` call its dispatch tests that a chain goes on after
// ---------------------------------------------------------------------

#[test]
fn a_dispatched_call_a_chain_goes_on_after_builds_the_rest_where_it_calls() {
    for (prelude, chain) in [
        // A primitive's method and a field (I-349's dispatch).
        (
            "type H = { at?: (i: number) => string | undefined };\n",
            "function t(h: H): unknown {\n  return h.at?.(1)?.length;\n}\n",
        ),
        (
            "type H = { at?: (i: number) => string | undefined };\n",
            "function t(h: H): unknown {\n  return h.at?.(1)!.length;\n}\n",
        ),
        // After a `?.` of the receiver.
        (
            "type H = { at?: (i: number) => string | undefined };\n",
            "function t(x: { h: H } | undefined): unknown {\n  return x?.h.at?.(1)?.length;\n}\n",
        ),
        // Under a cast to its own type (rust review, round 1).
        (
            "type F = (i: number) => string | undefined;\ninterface H {\n  at?: F;\n}\n",
            "function t(h: H): unknown {\n  return (h.at as F | undefined)?.(1)?.length;\n}\n",
        ),
        // A property read (`own_calls`).
        (
            METHOD_AND_FIELD,
            "function t(u: A | B): unknown {\n  return u.m?.().toFixed(1);\n}\n",
        ),
        (
            "class N {\n  n?(): number {\n    return 7;\n  }\n}\nclass A {\n  m?(): N {\n    return new N();\n  }\n}\nclass B {\n  m?: () => N;\n}\n",
            "function t(u: A | B): unknown {\n  return u.m?.().n?.();\n}\n",
        ),
    ] {
        let source = format!("{prelude}{chain}function main(): number {{\n  return 0;\n}}\n");
        let typed_ast = lowered(&source);
        assert!(declared(&typed_ast, "called") >= 1, "{source}");
    }
    // The guard's other edge (rust review, round 3): a dispatched call that
    // ends its chain (INT-073's `h.at?.(1)`, `h?.at?.(1)`; a property read's
    // `u.m?.()`) is the dispatch alone, no value held for a rest.
    for (prelude, chain) in [
        (
            "type H = { at?: (i: number) => string | undefined };\n",
            "function t(h: H, g: H | undefined): unknown {\n  return [h.at?.(1), g?.at?.(1)];\n}\n",
        ),
        (
            METHOD_AND_FIELD,
            "function t(u: A | B): unknown {\n  return u.m?.();\n}\n",
        ),
    ] {
        let source = format!("{prelude}{chain}function main(): number {{\n  return 0;\n}}\n");
        let typed_ast = lowered(&source);
        assert_eq!(declared(&typed_ast, "called"), 0, "{source}");
        assert!(passing(&typed_ast) >= 1, "{source}");
    }
}

#[test]
fn a_dispatched_calls_link_gives_its_chains_end_where_it_calls_nothing() {
    // (Behavior review, round 1.) A `delete`'s chain: `true`; an asserted
    // chain's call: the `!` of `undefined`, which throws (O-42).
    let classes = "class N {\n  p?: number = 3;\n  m = (i: number): number => i;\n}\nclass A {\n  n = new N();\n  k?(): N {\n    return this.n;\n  }\n}\nclass B {\n  k?: () => N;\n}\n";
    let typed_ast = lowered(&format!(
        "{classes}function d(u: A | B): boolean {{\n  return delete u.k?.().p;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
    ));
    let yes = exprs(&typed_ast)
        .into_iter()
        .filter(|e| matches!(e.kind, TypedExprKind::Boolean(true)))
        .count();
    assert!(yes >= 1);
    assert!(
        exprs(&typed_ast)
            .iter()
            .any(|e| matches!(e.kind, TypedExprKind::DeleteField { .. }))
    );
    let typed_ast = lowered(&format!(
        "{classes}function f(u: A | B): number {{\n  return (u.k?.().m!)(5);\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
    ));
    assert_eq!(asserted_absent(&typed_ast), 1);
    assert_eq!(declared(&typed_ast, "called"), 1);
}

#[test]
fn an_asserted_chain_of_a_value_only_ever_nullish_under_a_directive_is_the_pins_error() {
    // (Rust review, round 1.) The member of a value only ever nullish is the
    // pin's TS2339, which a suppression directive does not hide (row
    // `suppression-directives`): the error covers the call of its `!`, and
    // the directive gets its warning.
    let source = "function f(): number {\n  const x = null;\n  // @ts-ignore\n  return (x?.g!)(4);\n}\nfunction main(): number {\n  return 0;\n}\n";
    let found = located(source);
    assert_eq!(
        found,
        [
            (
                "g".to_string(),
                "Property 'g' does not exist on type 'never'.".to_string(),
                "this suppression directive does not hide the error in Submilli".to_string()
            ),
            (
                "// @ts-ignore".to_string(),
                "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
                    .to_string(),
                String::new()
            ),
        ],
        "{found:#?}"
    );
}

// The validator's clauses of the forms
// ---------------------------------------------------------------------

#[test]
fn programs_with_errors_lower_the_forms_beside_the_checkers_error() {
    // The checker's error alone (INT-026): the lowering adds none.
    for construct in [
        format!(
            "{ONE_OPTIONAL}function f(c: C): number {{\n  return (c.m?.() ?? 9) + c.m!();\n}}\n"
        ),
        format!("{METHOD_AND_FIELD}function f(u: A | B): unknown {{\n  return u.m?.().toFixed(1);\n}}\n"),
        "type H = { at?: (i: number) => string | undefined };\nfunction t(h: H): unknown {\n  return h.at?.(1)?.length;\n}\n".to_string(),
        "type H = { at?: (i: number) => unknown; push(x: number): number };\nfunction t(x: { h: H } | undefined): unknown {\n  return (x?.h.at!)(0);\n}\n".to_string(),
        "interface I {\n  m?(x: number): number;\n}\nfunction t(a: I): unknown {\n  return (a.m as ((x: number) => number) | undefined)?.(3);\n}\n".to_string(),
        "class A {\n  m(): number {\n    return 1;\n  }\n}\nfunction f(o: { m(): number } | A): number {\n  const k = \"m\";\n  return o[k]();\n}\n".to_string(),
    ] {
        let source = format!("const bad: number = \"x\";\n{construct}function main(): number {{\n  return 0;\n}}\n");
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let messages: Vec<String> = diagnostics.into_iter().map(|d| d.message).collect();
        assert_eq!(
            messages,
            ["Type 'string' is not assignable to type 'number'."],
            "{source}"
        );
    }
    // An error inside the rest of a dispatched call's chain: its error
    // alone.
    let source = "type H = { at?: (i: number) => string | undefined };\nfunction t(h: H): unknown {\n  return h.at?.(1)!.foo;\n}\nfunction main(): number {\n  return 0;\n}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(
        diagnostics
            .iter()
            .map(|d| d.message.as_str())
            .collect::<Vec<_>>(),
        ["Property 'foo' does not exist on type 'string'."]
    );
}

// Bounds
// ---------------------------------------------------------------------

#[test]
fn a_union_of_many_classes_reads_the_property_in_bounded_time() {
    // 300 classes, every other of an optional method and the rest of a
    // field: one group of objects, one read.
    let count = 300;
    let mut source = String::new();
    let mut union = Vec::new();
    for index in 0..count {
        if index % 2 == 0 {
            writeln!(
                source,
                "class K{index} {{\n  m?(): number {{\n    return {index};\n  }}\n}}"
            )
            .unwrap();
        } else {
            writeln!(source, "class K{index} {{\n  m?: () => number;\n}}").unwrap();
        }
        union.push(format!("K{index}"));
    }
    writeln!(
        source,
        "function f(u: {}): number {{\n  return (u.m?.() ?? -1) + u.m!();\n}}\nfunction main(): number {{\n  return f(new K0());\n}}",
        union.join(" | ")
    )
    .unwrap();
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(declared(&typed_ast, "own"), 2);
}

#[test]
fn a_long_chain_of_dispatched_calls_lowers_or_meets_the_height_limit() {
    // Each dispatched call a chain goes on after nests the rest in its
    // branch: 200 of them lower in bounded time.
    let source = |count: usize| {
        let mut chain = String::from("u");
        for _ in 0..count {
            chain.push_str(".m?.()");
        }
        format!(
            "class A {{\n  m?(): A {{\n    return this;\n  }}\n}}\nclass B {{\n  m?: () => A;\n}}\nfunction f(u: A | B): unknown {{\n  return {chain};\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        )
    };
    let started = std::time::Instant::now();
    let (_, diagnostics) = typecheck_to_typed_ast(&source(200), FILE);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    // Past the height limit (rust review, round 1): the limit, no internal
    // failure, no overflow.
    let started = std::time::Instant::now();
    let (_, diagnostics) = typecheck_to_typed_ast(&source(400), FILE);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert!(!diagnostics.is_empty());
    assert!(
        diagnostics
            .iter()
            .all(|d| !d.message.contains("internal") && d.message.contains("limit")),
        "{diagnostics:?}"
    );
}
