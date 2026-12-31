//! A member of a value that holds instances of several classes, or a
//! class's instance beside other values, decided by the value's class
//! (INT-065, D-443, D-444), and a member of a `this` narrowed to no
//! subclass (D-428), through the API: each class's instances told apart by
//! `instanceof` of the class (a subclass's before its bases'), the member
//! read, called and written on the held receiver viewed as the class's
//! instance, in every route a member takes (by name, by a literal key, a
//! pattern, an assignment pattern's target, a compound write, an update, a
//! logical assignment, an optional chain). The parity crate runs such trees
//! through upstream's back end (`submilli-tsc-contract-parity/tests/
//! lowering/640_*` to `645_*`); these tests hold the tree's form, the
//! refusals with their owners and the bounds.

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

/// The typed AST of `source`, which writes through a union at each of
/// `writes` (row `union-member-write`'s error, STC0075, PRF-021, D-935)
/// and must lower with no other diagnostic (D-235).
fn lowered_writing(source: &str, writes: &[&str]) -> TypedAst {
    let (typed_ast, others) = common::typecheck_writing_through_unions(source, FILE, writes);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    typed_ast
}

/// The messages of `source`'s diagnostics other than the errors of row
/// `union-member-write` (STC0075, PRF-021, D-935), which must be at each of
/// `writes`.
fn messages_writing(source: &str, writes: &[&str]) -> Vec<String> {
    let (_, others) = common::typecheck_writing_through_unions(source, FILE, writes);
    others.into_iter().map(|d| d.message).collect()
}

fn messages(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics.into_iter().map(|d| d.message).collect()
}

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// Each diagnostic's text in `source` and its message.
fn located(source: &str) -> Vec<(String, String)> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics
        .into_iter()
        .map(|diagnostic| {
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (source[start..end].to_string(), diagnostic.message)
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

/// The classes the tree's `instanceof` tests name, in the arena's order.
fn tested(typed_ast: &TypedAst) -> Vec<String> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::InstanceOf {
                class: Type::ClassRef { name, .. },
                ..
            } => Some(name.clone()),
            _ => None,
        })
        .collect()
}

/// The classes the tree views a value as with no check (`Cast` to a
/// class's instance).
fn class_views(typed_ast: &TypedAst) -> Vec<String> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Cast {
                target_ty: Type::ClassRef { name, .. },
                check: None,
                ..
            } => Some(name.clone()),
            _ => None,
        })
        .collect()
}

/// The `instanceof` test of each `Ternary` and `If` of the tree whose
/// condition is one, in the arena's order: what the chains test first.
fn chain_heads(typed_ast: &TypedAst) -> Vec<String> {
    let name_of = |id: &ExprId| match &typed_ast.try_expr(*id).unwrap().kind {
        TypedExprKind::InstanceOf {
            class: Type::ClassRef { name, .. },
            ..
        } => Some(name.clone()),
        _ => None,
    };
    let mut heads: Vec<String> = exprs(typed_ast)
        .into_iter()
        .filter_map(|e| match &e.kind {
            TypedExprKind::Ternary { cond, .. } => name_of(cond),
            _ => None,
        })
        .collect();
    heads.extend(stmts(typed_ast).into_iter().filter_map(|s| match s {
        TypedStmtKind::If { condition, .. } => name_of(condition),
        _ => None,
    }));
    heads
}

const TWO_CLASSES: &str = "class A {\n  x: number = 1;\n  a = 0;\n  m(n: number): number {\n    return n + this.x;\n  }\n}\nclass B {\n  x: number = 2;\n  b = 0;\n  m(n: number): number {\n    return n * this.x;\n  }\n}\n";

#[test]
fn a_member_of_a_union_of_classes_is_read_and_called_by_its_class() {
    let source = format!(
        "{TWO_CLASSES}function f(u: A | B): number {{\n  return u.x + u.m(3);\n}}\nfunction main(): number {{\n  return f(new A()) + f(new B());\n}}\n"
    );
    let typed_ast = lowered(&source);
    // The first class tested, the last viewed untested: a read's and a
    // call's chain.
    assert_eq!(tested(&typed_ast), ["A", "A"]);
    let views = class_views(&typed_ast);
    assert_eq!(views.iter().filter(|v| *v == "A").count(), 2, "{views:?}");
    assert_eq!(views.iter().filter(|v| *v == "B").count(), 2, "{views:?}");
    // Each branch's own: a field read and a method call of its class.
    assert_eq!(
        exprs(&typed_ast)
            .into_iter()
            .filter(
                |e| matches!(&e.kind, TypedExprKind::FieldAccess { name, .. } if name.name == "x")
            )
            .count(),
        4,
        "two in the dispatch, one in each method"
    );
    assert_eq!(
        exprs(&typed_ast)
            .into_iter()
            .filter(|e| matches!(&e.kind, TypedExprKind::MethodCall { .. }))
            .count(),
        2
    );
}

#[test]
fn a_class_s_instance_beside_other_values_is_told_apart_from_them() {
    // Beside an object type: the class tested, the objects read by name.
    // (The write is row `union-member-write`'s error, PRF-021, D-935.)
    let typed_ast = lowered_writing(
        "class E {\n  kind: string = \"e\";\n}\nfunction f(r: E | { kind: string }): string {\n  r.kind = r.kind + \"!\";\n  return r.kind;\n}\nfunction main(): number {\n  return f(new E()).length + f({ kind: \"ok\" }).length;\n}\n",
        &["r.kind"],
    );
    assert_eq!(tested(&typed_ast), ["E", "E", "E"]);
    // Beside a primitive: the primitive's tag first, the class untested.
    let typed_ast = lowered(
        "class C {\n  length: number = 7;\n}\nfunction f(u: C | string): number {\n  return u.length;\n}\nfunction main(): number {\n  return f(new C()) + f(\"abc\");\n}\n",
    );
    assert!(tested(&typed_ast).is_empty());
    assert!(
        exprs(&typed_ast)
            .into_iter()
            .any(|e| matches!(e.kind, TypedExprKind::TypeofTag { .. }))
    );
    assert_eq!(class_views(&typed_ast), ["C"]);
    // Beside a built-in's value: its method through its interface.
    let typed_ast = lowered(
        "class C {\n  has(k: string): boolean {\n    return k === \"c\";\n  }\n}\nfunction f(u: C | Map<string, number>, k: string): boolean {\n  return u.has(k);\n}\nfunction main(): number {\n  return f(new C(), \"c\") ? 1 : 0;\n}\n",
    );
    assert_eq!(tested(&typed_ast), ["C"]);
    // A class of the global scope: tested as a script's is.
    let typed_ast = lowered(
        "class Mine {\n  message = \"mine\";\n}\nfunction f(e: RangeError | Mine): string {\n  return e.message;\n}\nfunction main(): number {\n  return f(new Mine()).length;\n}\n",
    );
    assert_eq!(tested(&typed_ast).len(), 1);
}

#[test]
fn a_subclass_is_tested_before_its_bases() {
    // `C` redeclares `A`'s field and `B` declares its own: three groups,
    // `C`'s first (an `A` test would hold for it too).
    let typed_ast = lowered(
        "class A {\n  x: number = 1;\n}\nclass B {\n  x: number = 2;\n}\nclass C extends A {\n  override x: number = 3;\n}\nfunction f(u: A | B | C): number {\n  return u.x;\n}\nfunction main(): number {\n  return f(new C());\n}\n",
    );
    assert_eq!(tested(&typed_ast), ["C", "A"]);
    // Classes that all read the member from one declaration keep that
    // class's view, as the read by name always did (D-439).
    let typed_ast = lowered(
        "class A {\n  x: number = 1;\n}\nclass B extends A {\n  b = 0;\n}\nclass C extends A {\n  c = 0;\n}\nfunction f(u: B | C): number {\n  const { x } = u;\n  return x + u.x;\n}\nfunction main(): number {\n  return f(new B());\n}\n",
    );
    assert!(tested(&typed_ast).is_empty());
    assert_eq!(class_views(&typed_ast), ["A", "A"]);
}

#[test]
fn a_member_of_a_union_of_classes_is_written_by_its_class() {
    // (Each write is row `union-member-write`'s error since PRF-021,
    // D-935; the program lowers beside it, D-235.)
    for (body, writes, at) in [
        ("u.x = 7;\n  return u.x;", 1, &["u.x"][..]),
        (
            "u.x += 10;\n  u.x++;\n  --u.x;\n  return u.x;",
            3,
            &["u.x", "u.x", "u.x"][..],
        ),
        (
            "u[\"x\"] = u[\"x\"] + 5;\n  return u[\"x\"];",
            1,
            &["u[\"x\"]"][..],
        ),
        (
            "({ x: u.x } = { x: 7 });\n  [u.x] = [u.x + 1];\n  return u.x;",
            2,
            &["u.x", "u.x"][..],
        ),
    ] {
        let source = format!(
            "{TWO_CLASSES}function f(u: A | B): number {{\n  {body}\n}}\nfunction main(): number {{\n  return f(new A()) + f(new B());\n}}\n"
        );
        let typed_ast = lowered_writing(&source, at);
        // Each write an `if` on `A`'s test, a field's write in each block
        // on the held receiver viewed as the block's class.
        let ifs = stmts(&typed_ast)
            .into_iter()
            .filter(|s| matches!(s, TypedStmtKind::If { .. }))
            .count();
        assert_eq!(ifs, writes, "{source}");
        let assigned = stmts(&typed_ast)
            .into_iter()
            .filter(|s| {
                matches!(s, TypedStmtKind::AssignField { receiver, name, .. }
                    if name.name == "x"
                        && matches!(&typed_ast.try_expr(*receiver).unwrap().kind,
                            TypedExprKind::Cast { target_ty: Type::ClassRef { .. }, check: None, .. }))
            })
            .count();
        assert_eq!(assigned, 2 * writes, "{source}");
    }
    // Classes that all read the field from one declaration: written
    // through that class's view, untested (`view_member_receiver`).
    let typed_ast = lowered_writing(
        "class A {\n  x: number = 1;\n}\nclass B extends A {\n  b = 0;\n}\nclass C extends A {\n  c = 0;\n}\nfunction f(u: B | C): number {\n  u.x = 4;\n  u.x += 1;\n  return u.x;\n}\nfunction main(): number {\n  return f(new B());\n}\n",
        &["u.x", "u.x"],
    );
    assert!(tested(&typed_ast).is_empty());
    // A method written through such a union: the own property over the
    // prototype's method of whichever instance it is (CD-022 (2)), the
    // write of its name.
    let source = format!(
        "{TWO_CLASSES}function f(u: A | B): void {{\n  u.m = (n: number): number => n;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
    );
    // (And row `method-slot-write`'s error, O-192, PRF-024.)
    let (typed_ast, others) =
        common::typecheck_writing_methods_through_unions(&source, FILE, &["u.m"], &["u.m"]);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    let written = stmts(&typed_ast)
        .into_iter()
        .filter(|s| matches!(s, TypedStmtKind::AssignField { name, .. } if name.name == "m"))
        .count();
    assert!(written >= 1, "{source}");
    // A field of one class beside another's method, written: each class's
    // own write, told apart by `instanceof` (CD-022 (2) for the method's).
    let source = "class A {\n  x: () => number = () => 1;\n}\nclass B {\n  x(): number {\n    return 2;\n  }\n}\nfunction f(u: A | B): void {\n  u.x = () => 5;\n}\nfunction main(): number { return 0; }";
    let (typed_ast, others) =
        common::typecheck_writing_methods_through_unions(source, FILE, &["u.x"], &["u.x"]);
    assert!(others.is_empty(), "{source}\n{others:#?}");
    assert_eq!(tested(&typed_ast).len(), 1);
    let viewed = stmts(&typed_ast)
        .into_iter()
        .filter(|s| {
            matches!(s, TypedStmtKind::AssignField { receiver, name, .. }
                if name.name == "x"
                    && matches!(&typed_ast.try_expr(*receiver).unwrap().kind,
                        TypedExprKind::Cast { target_ty: Type::ClassRef { .. }, check: None, .. }))
        })
        .count();
    assert_eq!(viewed, 2);
    // A logical assignment writes where it evaluates its right operand.
    let typed_ast = lowered_writing(
        "class A {\n  x: number | undefined = undefined;\n  a = 0;\n}\nclass B {\n  x: number | undefined = 5;\n  b = 0;\n}\nfunction f(u: A | B): number {\n  u.x ??= 9;\n  return u.x;\n}\nfunction main(): number {\n  return f(new A()) + f(new B());\n}\n",
        &["u.x"],
    );
    assert!(chain_heads(&typed_ast).contains(&"A".to_string()));
}

#[test]
fn a_pattern_and_an_optional_chain_take_the_member_by_its_class() {
    let source = format!(
        "{TWO_CLASSES}function f(u: A | B): number {{\n  const {{ x }} = u;\n  let s = 0;\n  for (const {{ x: y }} of [u]) {{\n    s += y;\n  }}\n  return x + s;\n}}\nfunction g(u: A | B | undefined): number {{\n  return (u?.m(1) ?? 0) + (u?.x ?? 0);\n}}\nfunction main(): number {{\n  return f(new A()) + g(new B()) + g(undefined);\n}}\n"
    );
    let typed_ast = lowered(&source);
    assert_eq!(tested(&typed_ast), ["A", "A", "A", "A"]);
    // An optional method every class has on its prototype, through `?.`
    // or `!`: read as its property's value, which a write may have
    // replaced (`own_calls`, I-387, INT-084), whatever the class: no test
    // of the class, each call of the property's function with its
    // receiver.
    let typed_ast = lowered(
        "class A {\n  m?(): number {\n    return 1;\n  }\n}\nclass B {\n  m?(): number {\n    return 2;\n  }\n}\nfunction f(u: A | B, w: A | B | undefined): number {\n  return (u.m?.() ?? 9) + u.m!() + (w?.m?.() ?? 5);\n}\nfunction main(): number {\n  return f(new A(), undefined) + f(new B(), new A());\n}\n",
    );
    assert!(tested(&typed_ast).is_empty());
    let passed = exprs(&typed_ast)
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
        .count();
    assert_eq!(passed, 3);
    // A field that holds a function: held first (the callee), then called
    // with its receiver.
    let typed_ast = lowered(
        "class A {\n  f: (n: number) => number = (n) => n + 1;\n}\nclass B {\n  f: (n: number) => number = (n) => n * 2;\n}\nfunction g(u: A | B): number {\n  return u.f(5);\n}\nfunction main(): number {\n  return g(new A()) + g(new B());\n}\n",
    );
    // (The callee's chain, then the call's.)
    assert_eq!(tested(&typed_ast), ["A", "A"]);
    assert!(
        exprs(&typed_ast)
            .into_iter()
            .any(|e| matches!(e.kind, TypedExprKind::CallClosure { .. }))
    );
}

#[test]
fn instances_of_one_generic_class_are_its_group() {
    // Two instances of one class (I-362), which `instanceof` does not
    // tell apart: viewed as the instance at the union of their arguments;
    // subclasses of different instances: each its class's.
    let typed_ast = lowered(
        "class C<T> {\n  constructor(public v: T, public f: (t: T) => number) {}\n}\nfunction u(c: C<number> | C<string>): number {\n  const { v } = c;\n  return (c.v === 1 ? 1 : 2) + (v === 1 ? 10 : 20);\n}\nfunction main(): number {\n  const a: C<number> = new C<number>(1, (t: number) => t);\n  return u(a);\n}\n",
    );
    assert!(tested(&typed_ast).is_empty());
    assert_eq!(class_views(&typed_ast), ["C", "C"]);
    let typed_ast = lowered(
        "class C<T> {\n  constructor(public v: T, public f: (t: T) => number) {}\n}\nclass X extends C<number> {}\nclass Y extends C<string> {}\nfunction u(c: X | Y): number {\n  const { v } = c;\n  return (c.v === 1 ? 1 : 2) + (v === 1 ? 10 : 20);\n}\nfunction main(): number {\n  return u(new X(1, (t: number) => t));\n}\n",
    );
    assert_eq!(tested(&typed_ast), ["X", "X"]);
}

#[test]
fn an_intersection_with_a_class_s_instance_is_that_class_s_group() {
    // `this & { … }` beside an unrelated class (I-371, review round 1):
    // read, written, taken by a pattern and called, tested as the class
    // and viewed as its instance. (The write is row `union-member-write`'s
    // error, PRF-021, D-935.)
    for other in [
        "class Q {\n  v = 2;\n  m(): number {\n    return 2;\n  }\n}",
        "class Q extends P {\n  override v = 2;\n  override m(): number {\n    return 2;\n  }\n}",
    ] {
        let source = format!(
            "class P {{\n  v = 1;\n  m(): number {{\n    return 1;\n  }}\n  c(o: (this & {{ extra?: number }}) | Q): number {{\n    o.v = o.v + 10;\n    const {{ v }} = o;\n    return v + o.m();\n  }}\n}}\n{other}\nfunction main(): number {{\n  return new P().c(new Q());\n}}\n"
        );
        let typed_ast = lowered_writing(&source, &["o.v"]);
        assert!(
            class_views(&typed_ast).iter().all(|v| v == "P" || v == "Q"),
            "{source}"
        );
    }
    // An intersection with a class's instance beside an object type, and
    // of two classes beside one: lowered (no internal failure).
    lowered(
        "class P {\n  v = 1;\n}\nclass A {\n  a = 1;\n}\nclass B {\n  y = 4;\n}\nfunction f(o: (P & { extra?: number }) | { v: number }): number {\n  return o.v;\n}\nfunction g(u: (A & B) | { y: number }): number {\n  return u.y;\n}\nfunction main(): number {\n  return f(new P()) + g({ y: 3 });\n}\n",
    );
    // An intersection with a class's instance beside another class's (review
    // round 2): the contract writes one with an object type's part as one
    // object type holding the class's members, read and written by name
    // with the objects of no class; one of two classes, or of a type
    // parameter, as the class's. In every route and either order. (Each
    // write is row `union-member-write`'s error, PRF-021, D-935.)
    for (union, body, writes) in [
        (
            "(A & { y: number }) | B",
            "u.x = u.x + 3;\n  const { x } = u;\n  return x + u.m();",
            &["u.x"][..],
        ),
        ("B | (A & { y: number })", "return u.x + u.m();", &[][..]),
        (
            "(A & { readonly brand?: \"a\" }) | B",
            "return u.x;",
            &[][..],
        ),
        ("(A & C) | B", "return u.x + u.m();", &[][..]),
        ("(A & T) | B", "return u.x;", &[][..]),
    ] {
        let source = format!(
            "class A {{\n  x = 1;\n  y = 2;\n  m(): number {{\n    return 10;\n  }}\n}}\nclass B {{\n  x = 2;\n  y = 3;\n  m(): number {{\n    return 20;\n  }}\n}}\nclass C {{\n  c = 0;\n}}\nfunction f<T extends object>(u: {union}): number {{\n  {body}\n}}\nfunction main(): number {{\n  return f<C>(new B());\n}}\n"
        );
        lowered_writing(&source, writes);
    }
    // Such an intersection beside its own class's instance (review round
    // 3): no class's view takes it (it is no class's instance to the tree);
    // read, called, written and taken by name and by class, in either order.
    // (Each write is row `union-member-write`'s error, PRF-021, D-935.)
    for (union, body, writes) in [
        ("(A & C) | A", "return u.x;", &[][..]),
        (
            "A | (A & C)",
            "u.x = 5;\n  u.x += 1;\n  const { x } = u;\n  return x + u.m();",
            &["u.x", "u.x"][..],
        ),
        ("(A & C) | A | undefined", "return u?.x ?? 0;", &[][..]),
        (
            "(A & { readonly brand?: \"a\" }) | A",
            "return u.x;",
            &[][..],
        ),
        ("(B & { k?: number }) | A", "return u.m();", &[][..]),
        (
            "(B & C) | A",
            "u.x = 5;\n  return u.x + u.m();",
            &["u.x"][..],
        ),
        ("A | (B & C)", "return u.x + u.m();", &[][..]),
    ] {
        let source = format!(
            "class A {{\n  x: number = 1;\n  m(): number {{\n    return 10;\n  }}\n}}\nclass B extends A {{\n  override x: number = 2;\n  override m(): number {{\n    return 20;\n  }}\n}}\nclass C {{\n  c = 0;\n}}\nfunction f(u: {union}): number {{\n  {body}\n}}\nfunction main(): number {{\n  return f(new A());\n}}\n"
        );
        lowered_writing(&source, writes);
    }
    // And a class's `this` beside such an intersection (`Q` declares the
    // optional `e` its value is passed at, row `optional-member-width`,
    // O-33, PRF-020).
    lowered(
        "class P {\n  x = 1;\n  c(q: Q & { e?: number }): number {\n    const u: this | (Q & { e?: number }) = q.x > 0 ? q : this;\n    return u.x;\n  }\n}\nclass Q {\n  x = 2;\n  e?: number;\n}\nfunction main(): number {\n  return new P().c(new Q());\n}\n",
    );
}

#[test]
fn a_union_with_a_refined_this_is_its_class_s() {
    // `this & { … }` is an instance of its class (I-371): viewed as the
    // class's, by name and by pattern.
    let typed_ast = lowered(
        "class P {\n  v = 1;\n  c(o: (this & { extra?: number }) | P): number {\n    const { v } = o;\n    return v + o.v;\n  }\n}\nfunction main(): number {\n  const p = new P();\n  return p.c(p);\n}\n",
    );
    assert!(tested(&typed_ast).is_empty());
}

const NARROWED: &str = "interface Greeter {\n  greet(): string;\n}\nclass C {\n  v = 3;\n  isGreeter(): this is Greeter {\n    return this instanceof D;\n  }\n  value(): number {\n    if (\"z\" in this) {\n      return g(this);\n    }\n    return 0;\n  }\n  member(): unknown {\n    if (\"z\" in this) {\n      return this.z;\n    }\n    return 0;\n  }\n  call(): string {\n    if (this.isGreeter()) {\n      return this.greet();\n    }\n    return \"none\";\n  }\n  own(): number {\n    if (\"z\" in this) {\n      const { v } = this;\n      return v;\n    }\n    return 0;\n  }\n}\nclass D extends C {\n  z = 4;\n  greet(): string {\n    return \"hi\";\n  }\n}\nclass E extends D {\n  override greet(): string {\n    return \"yo\";\n  }\n}\nfunction g(c: C): number {\n  return c.v;\n}\nfunction main(): number {\n  return new D().value();\n}\n";

#[test]
fn a_this_narrowed_to_no_subclass_is_its_class_s_instance() {
    let _trusted = common::trusting_guards();
    let typed_ast = lowered(NARROWED);
    // `this.z` and `this.greet()`: by the subclass that declares each (`E`,
    // which redeclares `greet`, before `D`), the rest its own property, its
    // call the function the property holds (INT-075: held before the
    // arguments, whose chain tests too). (The guard's own `this instanceof
    // D` is the first test.)
    assert_eq!(tested(&typed_ast), ["D", "D", "E", "D", "E", "D"]);
    assert_eq!(class_views(&typed_ast), ["D", "E", "D"]);
    // By a literal key, as by name.
    let typed_ast = lowered(
        "class C {\n  t(): unknown {\n    if (\"z\" in this) {\n      return this[\"z\"];\n    }\n    return 0;\n  }\n}\nclass D extends C {\n  z = 4;\n}\nfunction main(): number {\n  return 0;\n}\n",
    );
    assert_eq!(tested(&typed_ast), ["D"]);
    // As a value: the instance, `This` at the class's type.
    assert!(exprs(&typed_ast).into_iter().any(|e| matches!(
        (&e.kind, &e.ty),
        (TypedExprKind::This, Type::ClassRef { name, .. }) if name == "C"
    )));
}

#[test]
fn what_the_dispatch_by_class_leaves_is_refused_with_its_owner() {
    let _fields = common::asserting_fields();
    let _trusted = common::trusting_guards();
    for (source, at, construct) in [
        // A generic subclass's at a type of its type parameters that is
        // not the access's (only a guard that lies, an error of its own,
        // or a package's declaration reaches it; I-373, INT-102; the member of `unknown` lowers since INT-075).
        (
            "interface N {\n  z: number;\n}\nclass C {\n  isN(): this is N {\n    return this instanceof D;\n  }\n  t(): number {\n    if (this.isN()) {\n      return this.z;\n    }\n    return 0;\n  }\n}\nclass D<T> extends C {\n  z!: T;\n}\nfunction main(): number { return 0; }",
            "this.z",
            "the member `z` of `this` narrowed, which the generic class `D` declares at a type of its type parameters that is not the access's",
        ),
        // A class's method read as a value (D-433, EXT-001), of a union too.
        (
            "class A {\n  m(): number {\n    return 1;\n  }\n}\nclass B {\n  m(): number {\n    return 2;\n  }\n}\nfunction f(u: A | B): () => number {\n  return u.m;\n}\nfunction main(): number { return 0; }",
            "u.m",
            "the method `m` of the class `A` read as a value",
        ),
        // A field's function beside a method, read as a value (D-433,
        // EXT-001). (Called through `?.` or `!`, it is the property's value,
        // I-375, INT-084: `lowering_optional_calls`.)
        (
            "class A {\n  m: () => number = () => 1;\n}\nclass B {\n  m(): number {\n    return 2;\n  }\n}\nfunction f(u: A | B): () => number {\n  return u.m;\n}\nfunction main(): number { return 0; }",
            "u.m",
            "the method `m` of the class `B` read as a value",
        ),
        // A key of several names that names a class's method, read as a
        // value (I-376's route, INT-085, D-507): the method's refusal.
        (
            "class A {\n  x = 1;\n  m(): number {\n    return 5;\n  }\n}\nclass B {\n  x = 3;\n  m(): number {\n    return 6;\n  }\n}\nfunction f(u: A | B, k: \"x\" | \"m\"): unknown {\n  return u[k];\n}\nfunction main(): number { return 0; }",
            "u[k]",
            "the method `m` of the class `A` read as a value",
        ),
    ] {
        assert_eq!(
            located(source),
            [(at.to_string(), not_lowered(construct))],
            "{source}"
        );
    }
    // A write of a class of the union whose property only a getter
    // declares is the pin's TS2540, under a suppression directive too
    // (which hides nothing, row `suppression-directives`): it covers the
    // write.
    assert_eq!(
        located(
            "class A {\n  get x(): number {\n    return 1;\n  }\n}\nclass B {\n  x = 2;\n}\nfunction f(u: A | B): void {\n  // @ts-ignore\n  u.x = 5;\n}\nfunction main(): number { return 0; }"
        ),
        [
            (
                "x".to_string(),
                "Cannot assign to 'x' because it is a read-only property.".to_string()
            ),
            (
                "// @ts-ignore".to_string(),
                "Diagnostic suppression directive '@ts-ignore' has no effect; fix the reported errors"
                    .to_string()
            ),
        ]
    );
}

#[test]
fn the_dispatch_by_class_lowers_in_a_program_with_errors() {
    // The checker's error alone (INT-026): the dispatch adds none. (The
    // write is row `union-member-write`'s error, PRF-021, D-935.)
    let source = format!(
        "{TWO_CLASSES}const bad: number = \"x\";\nfunction f(u: A | B): number {{\n  u.x = u.m(1);\n  return u.x;\n}}\nfunction main(): number {{\n  return f(new A());\n}}\n"
    );
    assert_eq!(
        messages_writing(&source, &["u.x"]),
        ["Type 'string' is not assignable to type 'number'."]
    );
    // An error inside the dispatched call: the checker's.
    let source = format!(
        "{TWO_CLASSES}function f(u: A | B): number {{\n  return u.m(nope);\n}}\nfunction main(): number {{\n  return f(new A());\n}}\n"
    );
    assert_eq!(messages(&source), ["Cannot find name 'nope'."]);
}

#[test]
fn a_union_of_many_classes_and_a_long_chain_lower_in_bounded_time() {
    // A union of 300 classes, read, called and written; a narrowed `this`
    // of a class with a chain of 300 subclasses.
    let count = 300;
    let mut source = String::new();
    for index in 0..count {
        writeln!(
            source,
            "class K{index} {{\n  x: number = {index};\n  m(): number {{\n    return this.x;\n  }}\n}}"
        )
        .unwrap();
    }
    let union: Vec<String> = (0..count).map(|index| format!("K{index}")).collect();
    write!(
        source,
        "function f(u: {}): number {{\n  u.x = u.m() + 1;\n  const {{ x }} = u;\n  return x;\n}}\nfunction main(): number {{\n  return f(new K0());\n}}\n",
        union.join(" | ")
    )
    .unwrap();
    let started = std::time::Instant::now();
    // (The write is row `union-member-write`'s error, PRF-021, D-935.)
    let found = messages_writing(&source, &["u.x"]);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    // Lowered, or a limit of the tree's height: never an internal failure.
    assert!(
        found
            .iter()
            .all(|message| !message.contains("internal") && message.contains("limit")),
        "{found:?}"
    );
    // A chain of 600 classes that each redeclare the field, beside an
    // unrelated class (review round 3): the validator's proof of each view
    // is bounded (each view's own test, then the failed tests as a set).
    let mut source = String::from("class D0 {\n  x: number = 0;\n}\n");
    let deep = 600;
    for index in 1..deep {
        let previous = index - 1;
        writeln!(
            source,
            "class D{index} extends D{previous} {{\n  override x: number = {index};\n}}"
        )
        .unwrap();
    }
    let chain: Vec<String> = (0..deep).map(|index| format!("D{index}")).collect();
    write!(
        source,
        "class Other {{\n  x: number = -1;\n}}\nfunction f(u: {} | Other): number {{\n  u.x += 1;\n  return u.x;\n}}\nfunction main(): number {{\n  return 0;\n}}\n",
        chain.join(" | ")
    )
    .unwrap();
    let started = std::time::Instant::now();
    // (The write is row `union-member-write`'s error, PRF-021, D-935.)
    let found = messages_writing(&source, &["u.x"]);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert!(
        found
            .iter()
            .all(|message| !message.contains("internal") && message.contains("limit")),
        "{found:?}"
    );
    let mut source = String::from(
        "class S0 {\n  t(): unknown {\n    if (\"z\" in this) {\n      return this.z;\n    }\n    return 0;\n  }\n}\n",
    );
    for index in 1..count {
        let previous = index - 1;
        writeln!(source, "class S{index} extends S{previous} {{}}").unwrap();
    }
    writeln!(source, "class Z extends S{} {{\n  z = 1;\n}}", count - 1).unwrap();
    source.push_str("function main(): number {\n  return 0;\n}\n");
    let started = std::time::Instant::now();
    let typed_ast = lowered(&source);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(tested(&typed_ast), ["Z"]);
}

#[test]
fn a_method_kept_by_a_generic_key_off_an_intersection_is_refused() {
    // (I-604, D-1836.) Each part gives the name a property of its own, which
    // the checker makes one of: a class's method is one still.
    for (parts, bound, key, method, class) in [
        ("T & Set<number>", "Set<number>", "has", "has", "Set"),
        (
            "T & Map<string, number>",
            "ReadonlyMap<string, number>",
            "get",
            "get",
            "Map",
        ),
        ("T & D<string>", "D<number>", "has", "has", "D"),
        (
            "T & D<number>",
            "{ has(n: number): boolean }",
            "has",
            "has",
            "D",
        ),
    ] {
        let source = format!(
            "class D<X> {{\n  n = 1;\n  has(x: X): boolean {{\n    return x === x;\n  }}\n}}\nfunction f<K extends \"{key}\", T extends {bound}>(s: {parts}, k: K): unknown {{\n  const g = s[k];\n  return g;\n}}\n"
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        let found: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(
            found,
            [format!(
                "this compiler cannot lower the method `{method}` of the class `{class}` read as a value to the runtime's typed AST yet"
            )],
            "{source}"
        );
    }
    // A field; a method of no class; a method called, and tested.
    for body in [
        "function f<K extends \"n\", T extends { n: number }>(s: T & D, k: K): unknown {\n  const g = s[k];\n  return g;\n}\n",
        "function f<K extends \"has\", T extends { has(n: number): boolean }>(s: T & { has(n: number): boolean }, k: K): unknown {\n  const g = s[k];\n  return g;\n}\n",
        "function f<K extends \"has\", T extends { has(n: number): boolean }>(s: T & D, k: K): boolean {\n  return s[k] ? s[k](1) : false;\n}\n",
    ] {
        let source = format!(
            "class D {{\n  n = 1;\n  has(n: number): boolean {{\n    return n > 0;\n  }}\n}}\n{body}"
        );
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics, [], "{source}");
    }
}
