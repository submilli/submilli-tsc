//! Keyed and dispatched calls of class values through the API (INT-085,
//! D-507): elements of a union of classes' instances by a key of several
//! names or of a type parameter (I-376, I-400), calls by a key that names
//! methods and fields' functions (I-413), a dispatched call's generic
//! function value at a rest union's member (I-418) and dispatched calls in
//! a static member's copies (I-424). The parity crate runs such trees
//! through upstream's back end (`submilli-tsc-contract-parity/tests/
//! lowering/755_*.ts` to `761_*.ts`); these tests hold each guard's edges.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind, TypedStmtKind};
use submilli_front_end::{ExprId, FileId, StmtId, TypedAst};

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

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

/// The one diagnostic of `source`: the text it spans and its message.
fn refused(source: &str) -> (String, String) {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
    let start = usize::try_from(diagnostics[0].span.start).unwrap();
    let end = usize::try_from(diagnostics[0].span.end).unwrap();
    (
        source[start..end].to_string(),
        diagnostics[0].message.clone(),
    )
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

/// The names the tree's `Const` statements declare.
fn declared(typed_ast: &TypedAst) -> Vec<String> {
    (0..typed_ast.stmts_len())
        .filter_map(|index| {
            match &typed_ast
                .try_stmt(StmtId(u32::try_from(index).unwrap()))
                .unwrap()
                .kind
            {
                TypedStmtKind::Const { name, .. } => Some(name.name.clone()),
                _ => None,
            }
        })
        .collect()
}

/// Whether the tree declares a temporary of the role `role`.
fn holds(typed_ast: &TypedAst, role: &str) -> bool {
    declared(typed_ast)
        .iter()
        .any(|name| name.starts_with(&format!("#{role}_")))
}

/// Whether the tree tests a value's class (`instanceof`).
fn tests_class(typed_ast: &TypedAst) -> bool {
    expressions(typed_ast)
        .iter()
        .any(|typed| matches!(typed.kind, TypedExprKind::InstanceOf { .. }))
}

const CLASSES: &str =
    "class A {\n  x = 1;\n  y = 2;\n  a = 0;\n}\nclass B {\n  x = 3;\n  y = 4;\n  b = 0;\n}\n";

#[test]
fn an_element_of_classes_by_a_key_of_names_is_read_by_class() {
    // (I-376.) The receiver and the key held, each name read by the
    // dispatch by class.
    for signature in [
        "function f(u: A | B, k: \"x\" | \"y\"): number",
        // A key of a type parameter of several names, or of one (I-400).
        "function f<K extends \"x\" | \"y\">(u: A | B, k: K): number",
        "function f<K extends \"x\">(u: A | B, k: K): number",
    ] {
        let source = format!("{CLASSES}{signature} {{\n  return u[k];\n}}\n");
        let typed_ast = lowered(&source);
        assert!(
            holds(&typed_ast, "member") && holds(&typed_ast, "key"),
            "{source}"
        );
        assert!(tests_class(&typed_ast), "{source}");
    }
    // A class's instance beside an object type: the class tested, the
    // object read by name.
    let source = format!(
        "{CLASSES}function f(u: A | {{ x: number; y: number }}, k: \"x\" | \"y\"): number {{\n  return u[k];\n}}\n"
    );
    assert!(tests_class(&lowered(&source)), "{source}");
}

#[test]
fn what_the_read_by_class_does_not_take_keeps_its_route() {
    // A name a primitive reads off its prototype (a string's `at`), which
    // `typeof` and `instanceof` do not make a read by class: the base's
    // refusal of the union.
    let source = "class A {\n  length = 1;\n  at = 2;\n}\nfunction f(u: A | string, k: \"length\" | \"at\"): unknown {\n  return u[k];\n}\n";
    assert_eq!(
        refused(source),
        (
            "u[k]".to_string(),
            not_lowered("the element `u[k]` of a union of types")
        )
    );
    // Names of one declaration every class inherits: the classes' view of
    // the declaring class (no test of a class).
    let source = "class Base {\n  x = 1;\n  y = 2;\n}\nclass A extends Base {\n  a = 0;\n}\nclass B extends Base {\n  b = 0;\n}\nfunction f(u: A | B, k: \"x\" | \"y\"): number {\n  return u[k];\n}\n";
    assert!(!tests_class(&lowered(source)), "{source}");
    // A key of one literal type (no type parameter): the member's route,
    // which tests no name.
    let source =
        format!("{CLASSES}function f(u: A | B, k: \"x\"): number {{\n  return u[k];\n}}\n");
    assert!(!holds(&lowered(&source), "key"), "{source}");
    // One class's instance by a key of a type parameter of one name: the
    // class's route by the key's name (`generic_classes`).
    let source = "class A {\n  x = 1;\n}\nfunction f<K extends \"x\">(c: A, k: K): number {\n  return c[k];\n}\n";
    let typed_ast = lowered(source);
    assert!(!holds(&typed_ast, "key"), "{source}");
    assert!(
        expressions(&typed_ast)
            .iter()
            .any(|typed| matches!(typed.kind, TypedExprKind::IndexAccess { .. })),
        "{source}"
    );
}

#[test]
fn a_write_by_a_key_of_names_writes_each_name_by_class() {
    // (Each write is row `union-member-write`'s error, PRF-021, D-935.)
    for body in ["u[k] = 9;", "u[k] += 10;"] {
        let source =
            format!("{CLASSES}function f(u: A | B, k: \"x\" | \"y\"): void {{\n  {body}\n}}\n");
        let typed_ast = lowered_writing(&source, &["u[k]"]);
        assert!(tests_class(&typed_ast), "{source}");
        assert!(holds(&typed_ast, "key"), "{source}");
    }
    let source = format!(
        "{CLASSES}function f<K extends \"x\" | \"y\">(u: A | B | {{ x: number; y: number }}, k: K): void {{\n  u[k] = 9;\n}}\n"
    );
    assert!(
        tests_class(&lowered_writing(&source, &["u[k]"])),
        "{source}"
    );
}

#[test]
fn a_call_by_a_key_of_a_type_parameter_of_one_name_is_a_call_by_its_name() {
    // (I-400.) A union of classes' method: the call by the key's names.
    let classes = "class A {\n  v = 1;\n  m(): number {\n    return this.v;\n  }\n}\nclass B {\n  w = 2;\n  m(): number {\n    return this.w * 10;\n  }\n}\n";
    for call in ["c[k]()", "c[k]!()", "(c[k]?.() ?? 0)"] {
        let source = format!(
            "{classes}function f<K extends \"m\">(c: A | B, k: K): number {{\n  return {call};\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert!(
            holds(&typed_ast, "key") && tests_class(&typed_ast),
            "{source}"
        );
    }
    // A string's method.
    let source =
        "function f<K extends \"toUpperCase\">(s: string, k: K): string {\n  return s[k]();\n}\n";
    assert!(holds(&lowered(source), "key"), "{source}");
    // One class's instance: the class's route by the key's name.
    let source = "class A {\n  v = 1;\n  m(): number {\n    return this.v;\n  }\n}\nfunction f<K extends \"m\">(c: A, k: K): number {\n  return c[k]();\n}\n";
    assert!(!holds(&lowered(source), "key"), "{source}");
    // A key of one literal type: the member's call, the key run after the
    // receiver (I-270), no test of its name.
    let source =
        format!("{classes}function f(c: A | B, k: \"m\"): number {{\n  return c[k]();\n}}\n");
    assert!(!holds(&lowered(&source), "key"), "{source}");
}

#[test]
fn a_question_dot_call_by_a_key_reads_an_optional_method_as_its_property() {
    // (INT-084's rule, D-502.) A class's optional method, and a method
    // beside a field, read off the object view (`#own_n`) and tested.
    for source in [
        "class C {\n  v = 4;\n  m?(): number {\n    return this.v;\n  }\n  n(): number {\n    return 9;\n  }\n}\nfunction f(c: C, k: \"m\" | \"n\"): number {\n  return c[k]?.() ?? -1;\n}\n",
        "class C {\n  v = 4;\n  m?(): number {\n    return this.v;\n  }\n  n(): number {\n    return 9;\n  }\n}\nfunction f(c: C, k: \"m\" | \"n\"): number {\n  return c[k]!();\n}\n",
        "class A {\n  m?(): number {\n    return 1;\n  }\n  n?(): number {\n    return 2;\n  }\n}\nclass B {\n  m?: () => number;\n  n?: () => number;\n}\nfunction f(u: A | B, k: \"m\" | \"n\"): number {\n  return u[k]?.() ?? -1;\n}\n",
    ] {
        let typed_ast = lowered(source);
        assert!(
            holds(&typed_ast, "own") && holds(&typed_ast, "callee"),
            "{source}"
        );
    }
    // Required methods every class has: called by name, no property read.
    let source = "class A {\n  m(): number {\n    return 1;\n  }\n  n(): number {\n    return 2;\n  }\n}\nclass B {\n  m(): number {\n    return 3;\n  }\n  n(): number {\n    return 4;\n  }\n}\nfunction f(u: A | B, k: \"m\" | \"n\"): number {\n  return u[k]?.() ?? -1;\n}\n";
    let typed_ast = lowered(source);
    assert!(
        !holds(&typed_ast, "own") && !holds(&typed_ast, "callee"),
        "{source}"
    );
    // Fields of each class, told apart by `instanceof` where the call tests
    // the held function.
    let source = "class A {\n  m(): number {\n    return 1;\n  }\n  f?: () => number;\n}\nclass B {\n  m(): number {\n    return 2;\n  }\n  f?: () => number;\n}\nfunction g(u: A | B, k: \"m\" | \"f\"): number {\n  return u[k]?.() ?? -1;\n}\n";
    let typed_ast = lowered(source);
    assert!(
        holds(&typed_ast, "callee") && tests_class(&typed_ast),
        "{source}"
    );
    // A built-in class's method beside a class's optional one (`Map#get`,
    // a class since SUB-489, INT-123; it was refused as a member of a
    // built-in's prototype that no read by name finds): read off the
    // object view and tested, as two classes of the script are (the
    // parity crate runs it, `868_*.ts`).
    let source = "class A {\n  get?(k: string): number {\n    return 1;\n  }\n  has?(k: string): boolean {\n    return true;\n  }\n}\nfunction f(u: A | Map<string, number>, k: \"get\" | \"has\"): unknown {\n  return u[k]?.(\"x\");\n}\n";
    let typed_ast = lowered(source);
    assert!(
        holds(&typed_ast, "own") && holds(&typed_ast, "callee"),
        "{source}"
    );
}

#[test]
fn a_dispatched_generic_value_is_converted_at_its_rest_members_element() {
    // (I-418.) The members the arguments fit agree at the value's position.
    let source = "const id = <T,>(x: T): T => x;\nclass A {\n  m(...xs: [\"a\", (x: number) => number] | [\"b\", (x: string) => string]): number {\n    return 1;\n  }\n}\nclass B {\n  m(...xs: [\"a\", (x: number) => number] | [\"b\", (x: string) => string]): number {\n    return 2;\n  }\n}\nfunction f(o: A | B): number {\n  return o.m(\"a\", id);\n}\n";
    let typed_ast = lowered(source);
    assert!(
        expressions(&typed_ast)
            .iter()
            .any(|typed| matches!(typed.kind, TypedExprKind::InstantiateFunction { .. })),
        "{source}"
    );
    // Members the arguments fit that differ at the value's position: the
    // union's order is no fact of the program, so the refusal stands.
    let source = "const id = <T,>(x: T): T => x;\nclass A {\n  m(...xs: [\"a\", (x: number) => number] | [\"a\", (x: string) => string]): number {\n    return 1;\n  }\n}\nclass B {\n  m(...xs: [\"a\", (x: number) => number] | [\"a\", (x: string) => string]): number {\n    return 2;\n  }\n}\nfunction f(o: A | B): number {\n  return o.m(\"a\", id);\n}\n";
    let (at, message) = refused(source);
    assert_eq!(at, "id", "{message}");
    assert!(
        message.contains("more than one member of which it fits"),
        "{message}"
    );
}

#[test]
fn a_static_members_copies_name_their_held_arguments_alike() {
    // (I-424.) The member's own function and its copy declare the held
    // arguments under the same names.
    let source = "const pair: [string, number] = [\"b\", 0];\nclass P {\n  static tag: string = \"p\";\n  static m(x: string | string[]): number {\n    return this.tag.length + x.indexOf(...pair);\n  }\n}\nclass Q extends P {}\n";
    let typed_ast = lowered(source);
    let held: Vec<String> = declared(&typed_ast)
        .into_iter()
        .filter(|name| name.starts_with("#argument_"))
        .collect();
    assert!(held.len() >= 2 && held.len().is_multiple_of(2), "{held:?}");
    let (own, copy) = held.split_at(held.len() / 2);
    assert_eq!(own, copy);
    // A member no subclass copies keeps its own names, distinct from every
    // other function's.
    let source = "const pair: [string, number] = [\"b\", 0];\nclass P {\n  static m(x: string | string[]): number {\n    return x.indexOf(...pair);\n  }\n  static n(x: string | string[]): number {\n    return x.indexOf(...pair);\n  }\n}\n";
    let held: Vec<String> = declared(&lowered(source))
        .into_iter()
        .filter(|name| name.starts_with("#argument_"))
        .collect();
    let mut unique = held.clone();
    unique.sort();
    unique.dedup();
    assert_eq!(unique.len(), held.len(), "{held:?}");
}

#[test]
fn a_key_of_many_names_lowers_or_stops_at_the_limit_in_bounded_time() {
    // A union of two classes of many fields read and called by a key of
    // every name: each name's groups looked up once, each test a level of
    // the tree (the height limit ends a longer chain).
    for count in [50usize, 600] {
        let mut fields = String::new();
        let (mut read, mut called) = (Vec::with_capacity(count), Vec::with_capacity(count));
        for index in 0..count {
            writeln!(fields, "  f{index} = (): number => {index};").unwrap();
            writeln!(fields, "  g{index} = {index};").unwrap();
            called.push(format!("\"f{index}\""));
            read.push(format!("\"g{index}\""));
        }
        let (read, called) = (read.join(" | "), called.join(" | "));
        let source = format!(
            "class A {{\n{fields}  m(): number {{\n    return 1;\n  }}\n}}\nclass B {{\n{fields}  m(): number {{\n    return 2;\n  }}\n}}\nfunction f(u: A | B, k: {read}): number {{\n  return u[k];\n}}\nfunction g(u: A | B, k: {called} | \"m\"): number {{\n  return u[k]();\n}}\n"
        );
        let started = Instant::now();
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert!(
            started.elapsed() < Duration::from_secs(60),
            "{count} names: {:?}",
            started.elapsed()
        );
        for diagnostic in &diagnostics {
            assert!(
                diagnostic.message.contains("nesting exceeds"),
                "{count} names: {diagnostic:#?}"
            );
        }
        if count == 50 {
            assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        }
    }
}

/// The messages of `source`'s diagnostics, in order.
fn messages(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    diagnostics.into_iter().map(|d| d.message).collect()
}

/// The messages of `source`'s diagnostics other than the errors of row
/// `union-member-write` (STC0075, PRF-021, D-935), which must be at each of
/// `writes`, in order.
fn messages_writing(source: &str, writes: &[&str]) -> Vec<String> {
    let (_, others) = common::typecheck_writing_through_unions(source, FILE, writes);
    others.into_iter().map(|d| d.message).collect()
}

#[test]
fn the_keyed_forms_lower_in_programs_with_errors() {
    // (INT-026.) The checker's error elsewhere alone: each form adds none.
    // (The first form's write is row `union-member-write`'s error, PRF-021,
    // D-935.)
    let forms = [
        (format!("{CLASSES}function f(u: A | B, k: \"x\" | \"y\"): number {{\n  u[k] = 1;\n  return u[k];\n}}\n"), &["u[k]"][..]),
        (format!("{CLASSES}function f<K extends \"x\">(u: A | B, k: K): number {{\n  return u[k];\n}}\n"), &[][..]),
        ("class P {\n  v = 1;\n  a(x: number): number {\n    return this.v + x;\n  }\n  b = (x: number) => 7 + x;\n  c?: (x: number) => number;\n}\nfunction f(o: P, k: \"a\" | \"b\"): number {\n  return o[k](1) + (o[k as \"a\" | \"c\"]?.(2) ?? 0) + o[k]!(3);\n}\n".to_string(), &[][..]),
        ("class A {\n  k = 1;\n  m(x: 1): number {\n    return this.k + x;\n  }\n}\ntype B = { m: (x: 1) => number };\nfunction f(u: A | B): number {\n  return (u.m as (x: 1, y: string) => number)(1, \"q\");\n}\n".to_string(), &[][..]),
        ("const id = <T,>(x: T): T => x;\nclass A {\n  m(...xs: [\"a\", (x: number) => number] | [\"b\", (x: string) => string]): number {\n    return 1;\n  }\n}\nclass B {\n  m(...xs: [\"a\", (x: number) => number] | [\"b\", (x: string) => string]): number {\n    return 2;\n  }\n}\nfunction f(o: A | B): number {\n  return o.m(\"a\", id);\n}\n".to_string(), &[][..]),
        ("const pair: [string, number] = [\"b\", 0];\nclass P {\n  static tag: string = \"p\";\n  static m(x: string | string[]): number {\n    return this.tag.length + x.indexOf(...pair);\n  }\n}\nclass Q extends P {}\n".to_string(), &[][..]),
    ];
    for (form, writes) in &forms {
        lowered_writing(form, writes);
        let source = format!("const bad: number = \"x\";\n{form}");
        assert_eq!(
            messages_writing(&source, writes),
            ["Type 'string' is not assignable to type 'number'."],
            "{source}"
        );
    }
    // An error inside the form: the checker's alone.
    for (source, expected) in [
        (
            format!("{CLASSES}function f(u: A | B, k: \"x\" | \"y\"): string {{\n  return u[k];\n}}\n"),
            "Type 'number' is not assignable to type 'string'.",
        ),
        (
            "class P {\n  v = 1;\n  a(x: number): number {\n    return this.v + x;\n  }\n  b = (x: number) => 7 + x;\n}\nfunction f(o: P, k: \"a\" | \"b\"): number {\n  return o[k](\"s\");\n}\n".to_string(),
            "Argument of type 'string' is not assignable to parameter of type 'number'.",
        ),
        (
            "class A {\n  k = 1;\n  m(x: 1): number {\n    return this.k + x;\n  }\n}\ntype B = { m: (x: 1) => number };\nfunction f(u: A | B): number {\n  return (u.m as (x: 1, y: string) => number)(1, 2);\n}\n".to_string(),
            "Argument of type 'number' is not assignable to parameter of type 'string'.",
        ),
    ] {
        assert_eq!(messages(&source), [expected], "{source}");
    }
}

#[test]
fn a_type_parameters_value_of_a_bound_of_classes_is_read_by_the_keys_name() {
    // (INT-085's rust review, round 1.) No dispatch over the bound's
    // classes: a key of one name reads and calls the element by its name;
    // a write and an update too.
    let classes = "class A {\n  v = 1;\n  x = 3;\n  m(): number {\n    return this.v;\n  }\n  n(): number {\n    return 7;\n  }\n}\nclass B {\n  w = 2;\n  x = 4;\n  m(): number {\n    return this.w * 10;\n  }\n  n(): number {\n    return 70;\n  }\n}\n";
    for body in ["return c[k]();", "return c[k]!();"] {
        let source = format!(
            "{classes}function h<T extends A | B, K extends \"m\">(c: T, k: K): number {{\n  {body}\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert!(
            !tests_class(&typed_ast) && !holds(&typed_ast, "key"),
            "{source}"
        );
    }
    // (Each write, through `T`'s bound of a union, is row
    // `union-member-write`'s error, PRF-021, D-935.)
    for body in ["c[k] = 9;", "c[k] += 9;"] {
        let source = format!(
            "{classes}function h<T extends A | B, K extends \"x\">(c: T, k: K): number {{\n  {body}\n  return c.x;\n}}\n"
        );
        assert!(
            !holds(&lowered_writing(&source, &["c[k]"]), "key"),
            "{source}"
        );
    }
    // By a key of several names: the dispatch over the bound's classes,
    // the held receiver viewed as each (I-443), through a bound that is a
    // type parameter too.
    for parameters in [
        "<T extends A | B, K extends \"m\" | \"n\">",
        "<U extends A | B, T extends U, K extends \"m\" | \"n\">",
    ] {
        let source = format!(
            "{classes}function h{parameters}(c: T, k: K): number {{\n  return c[k]();\n}}\n"
        );
        let typed_ast = lowered(&source);
        assert!(
            tests_class(&typed_ast) && holds(&typed_ast, "key"),
            "{source}"
        );
    }
    // (Round 1.) A bound of a class, of a method, of a closure, read in an
    // accessor, a constructor's field or a method's own bound on the
    // class's: the validator reads each scope's bounds.
    for declarations in [
        "class W<T extends A | B> {\n  f<K extends \"m\" | \"n\">(c: T, k: K): number {\n    return c[k]();\n  }\n  g<U extends T, K extends \"m\" | \"n\">(c: U, k: K): number {\n    return c[k]();\n  }\n}\n",
        "class W {\n  f<T extends A | B, K extends \"m\" | \"n\">(c: T, k: K): number {\n    return c[k]();\n  }\n}\n",
        // (Round 3.) A bound that is a union holding type parameters.
        "class C {\n  m(): number {\n    return 5;\n  }\n  n(): number {\n    return 6;\n  }\n}\nfunction f<U extends A | B, T extends U | C, K extends \"m\" | \"n\">(c: T, k: K): number {\n  return c[k]();\n}\nfunction g<U extends A, V extends B, T extends U | V, K extends \"m\" | \"n\">(c: T, k: K): number {\n  return c[k]();\n}\nclass G<U extends A | B> {\n  r<T extends U | C, K extends \"m\" | \"n\">(c: T, k: K): number {\n    return c[k]();\n  }\n}\nfunction h<U extends A>(u: U): number {\n  const q = <T extends U | B, K extends \"m\" | \"n\">(c: T, k: K): number => c[k]();\n  return q(u, \"n\");\n}\n",
        "function h<K extends \"m\" | \"n\">(k: K): number {\n  const g = <T extends A | B>(c: T): number => c[k]();\n  return g(new A());\n}\n",
        "class W<T extends A | B, K extends \"m\" | \"n\"> {\n  constructor(\n    public c: T,\n    public k: K,\n  ) {}\n  get v(): number {\n    return this.c[this.k]();\n  }\n  w = (): number => this.c[this.k]();\n}\n",
    ] {
        let source = format!("{classes}{declarations}");
        assert!(tests_class(&lowered(&source)), "{source}");
    }
}
