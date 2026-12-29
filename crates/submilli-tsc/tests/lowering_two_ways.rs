//! Members and elements that the objects of a value reach in two ways
//! (INT-131, D-729), through the API: a call of a member some values of a
//! union have as a method of an array and others as a field (D-248), its
//! read as a value (D-353), a primitive's or a built-in constructor's
//! method kept (I-267), an element beside an index signature (I-185), of a
//! generic intersection beside other values (I-187), of a type parameter's
//! value beside a tuple (I-583) and of an interface over a tuple (I-207), a
//! cast to an intersection with a class (I-332), a private member of a union
//! with such an intersection (I-642), an element of an array that is a
//! primitive too (I-848), a brand read by a generic key (I-851), the tests
//! of narrowed fields (I-574, I-578): the trees' forms, the guards' other
//! sides, what stays refused, programs with errors and the bounds. The
//! parity crate runs such trees through upstream's back end
//! (`submilli-tsc-contract-parity/tests/lowering/1185_*` to `1199_*`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{FieldNarrowingTest, TypedExpr, TypedExprKind};
use submilli_front_end::{ExprId, FileId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// The typed AST of `source` and a `main`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let source = format!("{source}\nfunction main(): number {{\n  return 0;\n}}\n");
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

fn messages(source: &str) -> Vec<String> {
    let source = format!("{source}\nfunction main(): number {{\n  return 0;\n}}\n");
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    diagnostics.into_iter().map(|d| d.message).collect()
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

fn count(typed_ast: &TypedAst, is: impl Fn(&TypedExprKind) -> bool) -> usize {
    exprs(typed_ast)
        .into_iter()
        .filter(|expr| is(&expr.kind))
        .count()
}

/// How many reads of the property `name` by name the tree has.
fn reads(typed_ast: &TypedAst, name: &str) -> usize {
    count(
        typed_ast,
        |kind| matches!(kind, TypedExprKind::FieldAccess { name: read, .. } if read.name == name),
    )
}

/// How many reads of a value no program has (`undefined!`) the tree has.
fn no_values(typed_ast: &TypedAst) -> usize {
    count(typed_ast, |kind| {
        matches!(kind, TypedExprKind::NonNullAssert { .. })
    })
}

/// How many calls of a held function pass it a receiver.
fn passing(typed_ast: &TypedAst) -> usize {
    count(typed_ast, |kind| {
        matches!(
            kind,
            TypedExprKind::CallClosure {
                receiver: Some(_),
                ..
            }
        )
    })
}

/// How many calls of a method through its declaration the tree has.
fn method_calls(typed_ast: &TypedAst) -> usize {
    count(typed_ast, |kind| {
        matches!(kind, TypedExprKind::MethodCall { .. })
    })
}

/// How many `Array.isArray` tests the tree has.
fn array_tests(typed_ast: &TypedAst) -> usize {
    count(
        typed_ast,
        |kind| matches!(kind, TypedExprKind::GenericMethodCall { iface, .. } if format!("{iface:?}").contains("ArrayConstructor")),
    )
}

/// How many calls of an array's method, generic in its element, it has.
fn array_calls(typed_ast: &TypedAst) -> usize {
    count(
        typed_ast,
        |kind| matches!(kind, TypedExprKind::GenericMethodCall { iface, .. } if !format!("{iface:?}").contains("ArrayConstructor")),
    )
}

fn instance_tests(typed_ast: &TypedAst) -> usize {
    count(typed_ast, |kind| {
        matches!(kind, TypedExprKind::InstanceOf { .. })
    })
}

fn element_reads(typed_ast: &TypedAst) -> usize {
    count(typed_ast, |kind| {
        matches!(kind, TypedExprKind::IndexAccess { .. })
    })
}

// A call of a member reached in two ways (D-248)
// ---------------------------------------------------------------------

#[test]
fn a_call_of_an_arrays_method_or_an_objects_field_is_told_apart_by_kind() {
    // The array's method keeps its declaration, and so its defaults; the
    // field's function is held and called with its receiver.
    let typed_ast = lowered(
        "function f(x: string[] | { push: (s: string) => number }): number {\n  return x.push(\"a\");\n}",
    );
    assert!(array_tests(&typed_ast) >= 1);
    assert_eq!(
        (method_calls(&typed_ast), reads(&typed_ast, "push")),
        (1, 1)
    );
    assert_eq!(passing(&typed_ast), 1);
    // A byte array is an instance of its class, tested before the arrays.
    let typed_ast = lowered(
        "function f(x: number[] | Uint8Array | { join: (s: string) => string }): string {\n  return x.join(\"-\");\n}",
    );
    assert!(array_tests(&typed_ast) >= 1 && instance_tests(&typed_ast) >= 1);
    assert_eq!(
        (method_calls(&typed_ast), reads(&typed_ast, "join")),
        (2, 1)
    );
}

#[test]
fn a_call_where_no_value_is_an_array_is_by_name_with_its_receiver() {
    // No test tells an interface's object from another: the member is read
    // off whatever object the value is (I-441).
    let typed_ast = lowered(
        "interface I {\n  m(x: number): number;\n}\nfunction f(u: I | { m: (x: number) => number }): number {\n  return u.m(1);\n}",
    );
    assert_eq!(array_tests(&typed_ast), 0);
    assert_eq!((reads(&typed_ast, "m"), passing(&typed_ast)), (1, 1));
    // One reading alone needs no dispatch.
    let typed_ast =
        lowered("function f(x: string[] | number[]): string {\n  return x.join(\"-\");\n}");
    assert_eq!((array_tests(&typed_ast), method_calls(&typed_ast)), (0, 1));
}

#[test]
fn a_call_by_key_is_told_apart_as_the_call_by_name_is() {
    let typed_ast = lowered(
        "type U = string[] | { push: (s: string) => number; unshift: (s: string) => number };\nfunction f(x: U, k: \"push\" | \"unshift\"): number {\n  return x[k](\"a\") + x[\"push\"](\"b\");\n}",
    );
    assert!(array_tests(&typed_ast) >= 2);
    assert_eq!(method_calls(&typed_ast), 3);
    // A key of one literal type names the member, so the array's method
    // keeps its defaults, in an optional call too.
    for (union, call) in [
        ("{ lastIndexOf?: (n: number) => number }", "x[k]?.(1)"),
        ("{ lastIndexOf: (n: number) => number }", "x[k](1)"),
        ("K", "x[k](1)"),
    ] {
        let source = format!(
            "class K {{\n  v = 3;\n  lastIndexOf(n: number): number {{\n    return this.v + n;\n  }}\n}}\nfunction f(x: number[] | {union}, k: \"lastIndexOf\"): unknown {{\n  return {call};\n}}"
        );
        let typed_ast = lowered(&source);
        // (A class's instances by `instanceof`, which leaves the arrays.)
        assert!(
            array_tests(&typed_ast) + instance_tests(&typed_ast) >= 1,
            "{source}"
        );
        assert_eq!(array_calls(&typed_ast), 1, "{source}");
        assert_eq!(element_reads(&typed_ast), 0, "{source}");
    }
}

// Its read as a value (D-353), and a primitive's method kept (I-267)
// ---------------------------------------------------------------------

#[test]
fn a_member_read_two_ways_is_one_read_by_name() {
    let typed_ast = lowered(
        "function f(x: number[] | { push?: (n: number) => number }): boolean {\n  return x.push !== undefined;\n}",
    );
    assert_eq!((reads(&typed_ast, "push"), array_tests(&typed_ast)), (1, 0));
}

#[test]
fn a_primitives_method_beside_an_objects_field_is_kept_through_each() {
    let typed_ast = lowered(
        "function f(x: string | { charAt: (n: number) => string }): (n: number) => string {\n  return x.charAt;\n}",
    );
    assert_eq!(reads(&typed_ast, "charAt"), 2);
    assert_eq!(
        count(&typed_ast, |kind| matches!(
            kind,
            TypedExprKind::TypeofTag { .. }
        )),
        1
    );
}

#[test]
fn a_built_in_constructors_function_is_read_by_name_off_a_value_and_as_itself_by_its_name() {
    let typed_ast = lowered(
        "function f(x: NumberConstructor, k: \"isInteger\" | \"isFinite\"): boolean {\n  const g = x.isInteger;\n  const h = x[k];\n  return g(1) && h(2);\n}",
    );
    assert_eq!(reads(&typed_ast, "isInteger"), 2);
    assert_eq!(reads(&typed_ast, "isFinite"), 1);
    let typed_ast = lowered(
        "function f(): boolean {\n  const g = Number.isInteger;\n  const h = Number[\"isInteger\"];\n  return g(1) && h(2);\n}",
    );
    assert_eq!(reads(&typed_ast, "isInteger"), 0);
    assert_eq!(
        count(&typed_ast, |kind| matches!(
            kind,
            TypedExprKind::FunctionRef { .. }
        )),
        2
    );
}

#[test]
fn an_arrays_method_kept_as_a_value_stays_refused() {
    // EXT-001's (CD-020 (a)): no other object has it.
    assert_eq!(
        messages("function f(xs: number[]): unknown {\n  return xs.push;\n}"),
        [
            "this compiler cannot lower the method `xs.push` read as a value to the runtime's typed AST yet"
        ]
    );
}

// Elements (I-185, I-187, I-207, I-583, I-848, I-851)
// ---------------------------------------------------------------------

#[test]
fn an_element_beside_an_index_signature_is_by_name_for_a_text_key_and_by_index_for_a_number() {
    let typed_ast = lowered(
        "type X = number[] & { [k: string]: number };\nfunction f(x: X, k: string, d: `${number}`): number {\n  return x[k] + x[d];\n}\nfunction g(x: X, i: number): number {\n  return x[i];\n}",
    );
    let receivers: Vec<&Type> = exprs(&typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::IndexAccess { receiver, .. } => {
                Some(&typed_ast.try_expr(*receiver).unwrap().ty)
            }
            _ => None,
        })
        .collect();
    let viewed = |ty: &&&Type| matches!(ty, Type::Refined { .. });
    assert_eq!(receivers.len(), 3);
    assert_eq!(receivers.iter().filter(viewed).count(), 3, "{receivers:#?}");
    // An array with no such signature has no name for the text to read.
    assert_eq!(
        messages(
            "function f(x: number[] & { tag?: string }, k: `${number}`): number {\n  return x[k];\n}"
        )
        .len(),
        0
    );
}

/// Row `index-signature-method-read` (O-378): an element by a key of no
/// literals that may name one of the array's own methods is read at the
/// signature's type, which is what the run time holds it to (parity scripts
/// 1315 and 1316): no read is given a type that has the function.
#[test]
fn an_element_that_may_be_the_arrays_own_method_is_read_at_the_index_signatures_type() {
    for function in [
        "function f(x: X, k: string): number {\n  return x[k];\n}",
        "function f(x: X, k: string): number | undefined {\n  const { [k]: v } = x;\n  return v;\n}",
        "function f(x: X, k: string): number {\n  const { [k]: v = 9 } = x;\n  return v;\n}",
    ] {
        let typed_ast = lowered(&format!(
            "type X = number[] & {{ [k: string]: number }};\n{function}"
        ));
        let read: Vec<&Type> = exprs(&typed_ast)
            .into_iter()
            .filter(|expr| matches!(expr.kind, TypedExprKind::IndexAccess { .. }))
            .map(|expr| &expr.ty)
            .collect();
        assert!(!read.is_empty(), "{function}");
        assert!(
            read.iter().all(|ty| match ty {
                // (A pattern's element may be missing, too.)
                Type::Union(members) => members
                    .iter()
                    .all(|member| matches!(member, Type::Number | Type::Undefined)),
                ty => matches!(ty, Type::Number),
            }),
            "{function}: {read:#?}"
        );
    }
}

#[test]
fn an_element_of_a_generic_value_beside_others_is_through_one_view() {
    for (parameter, body) in [
        (
            "T extends number[]",
            "(x: (T & { e?: number }) | number[], i: number): number {\n  return x[i];\n}",
        ),
        (
            "T extends string[]",
            "(x: T | [string, string]): string {\n  return x[0]!;\n}",
        ),
        (
            "T extends number[]",
            "(x: (T & { e?: number }) | T | string, i: number): number | string {\n  return x[i]!;\n}",
        ),
    ] {
        let source = format!("function f<{parameter}>{body}");
        assert!(element_reads(&lowered(&source)) >= 1, "{source}");
    }
}

#[test]
fn an_element_by_a_literal_index_of_an_interface_over_a_tuple_is_the_tuples() {
    let typed_ast = lowered(
        "type Pair = [number, string];\ninterface T extends Pair {\n  tag?: string;\n}\nfunction f(t: T): number {\n  return t[0] + t[1].length;\n}",
    );
    // By its name, a property the interface inherits from the tuple.
    assert_eq!((reads(&typed_ast, "0"), reads(&typed_ast, "1")), (1, 1));
}

#[test]
fn an_array_that_is_a_primitive_too_is_no_value() {
    // `number & unknown[]`: its branch is not reached, the array's reads.
    let typed_ast = lowered(
        "function f(x: (number | readonly string[]) & unknown[]): unknown {\n  return x[0];\n}\nfunction g(x: (number | readonly string[]) & unknown[]): unknown {\n  const [a] = x;\n  return a;\n}",
    );
    assert!(element_reads(&typed_ast) >= 1);
}

#[test]
fn a_primitive_branded_with_an_array_reads_its_own_members() {
    // `string & ["Id"]`: the value is a string, whose members it reads.
    for brand in ["[\"Id\"]", "readonly [\"Id\"]", "string[]"] {
        let typed_ast = lowered(&format!(
            "function f(x: string & {brand}): unknown {{\n  return [x.trim(), x?.charAt(0), x.length];\n}}\nfunction g(x: string & {brand}): number {{\n  const {{ length }} = x;\n  return length;\n}}\nfunction h(x: number & {brand}): string {{\n  return x.toFixed(1);\n}}"
        ));
        assert_eq!(method_calls(&typed_ast), 3, "{brand}");
        assert_eq!(
            count(&typed_ast, |kind| matches!(
                kind,
                TypedExprKind::NonNullAssert { .. }
            )),
            0,
            "{brand}"
        );
    }
    // A member of the array's alone is read of no value.
    let typed_ast = lowered("function f(x: string & string[]): string {\n  return x.join();\n}");
    assert!(
        count(&typed_ast, |kind| matches!(
            kind,
            TypedExprKind::NonNullAssert { .. }
        )) >= 1
    );
}

#[test]
fn a_brand_read_by_a_generic_key_is_absent() {
    lowered(
        "function f<K extends \"__brand\">(x: string & { __brand: \"id\" }, k: K): unknown {\n  return x[k];\n}",
    );
    // A class's instance keeps its element read by the key.
    let typed_ast = lowered(
        "class C {\n  x = 1;\n  y = 2;\n}\nfunction f<K extends \"x\" | \"y\">(c: C, k: K): number {\n  return c[k];\n}",
    );
    assert_eq!((element_reads(&typed_ast), reads(&typed_ast, "x")), (1, 0));
}

#[test]
fn a_private_member_of_a_union_with_an_intersection_of_the_class_is_the_classs() {
    lowered(
        "class A {\n  #x = 1;\n  static g(o: (A & { k: number }) | A): number {\n    return o.#x;\n  }\n}",
    );
}

// Casts (I-332) and narrowed fields (I-574, I-578)
// ---------------------------------------------------------------------

/// The checks of the casts of the tree that carry one, as text.
fn checks(typed_ast: &TypedAst) -> Vec<String> {
    exprs(typed_ast)
        .into_iter()
        .filter_map(|expr| match &expr.kind {
            TypedExprKind::Cast { check, .. } => check.as_ref().map(|c| format!("{c:?}")),
            _ => None,
        })
        .collect()
}

#[test]
fn a_cast_to_an_intersection_with_a_class_tests_its_instances() {
    for target in [
        "N & M",
        "N & { m: number }",
        "{ s: N & { m: number } }",
        "(N & { m: number })[]",
        "[number, N & { m: number }]",
        // (A member an alias names, written without its `undefined`.)
        "{ s?: X }",
        "{ s: X | null }",
    ] {
        let source = format!(
            "class N {{\n  n = 1;\n}}\nclass M {{\n  m = 2;\n}}\ntype X = N & {{ m: number }};\nfunction f(u: unknown): unknown {{\n  return u as {target};\n}}"
        );
        let typed_ast = lowered(&source);
        let text = checks(&typed_ast).concat();
        assert!(text.contains("#N"), "{target}: {text}");
    }
    // Two members of a union that lower to one object type: the test is
    // either class's; beside an object type of the same members, that type.
    let of = |target: &str| {
        let typed_ast = lowered(&format!(
            "class N {{\n  n = 1;\n}}\nclass M {{\n  n = 1;\n}}\nfunction f(u: unknown): unknown {{\n  return u as {target};\n}}"
        ));
        checks(&typed_ast).concat()
    };
    for target in [
        "(N | M) & { m: number }",
        "((N | M) & { m: number }) | string",
        "(N & { m: number }) | (M & { m: number })",
        "{ s?: (N | M) & { m: number } }",
        "((N | M) & { m: number })[]",
    ] {
        let text = of(target);
        assert!(
            text.contains("#N") && text.contains("#M"),
            "{target}: {text}"
        );
    }
    for target in [
        "{ m: number; n: number } | (N & { m: number })",
        "(N & { m: number }) | { m: number; n: number }",
        "[{ m: number; n: number } | (N & { m: number })]",
    ] {
        let text = of(target);
        assert!(!text.contains("#N"), "{target}: {text}");
    }
    // Of a type parameter and of a `this`, every part is tested; inside an
    // array's or a `this`'s intersection too; an enum of a part by itself.
    let within = |body: &str| {
        let typed_ast = lowered(&format!(
            "enum E {{\n  A,\n  B,\n}}\nclass N {{\n  n = 1;\n  same(): number {{\n    return this.n;\n  }}\n}}\nclass M {{\n  n = 1;\n}}\n{body}"
        ));
        checks(&typed_ast).concat()
    };
    for (body, tested) in [
        (
            "function f<U extends { b: number }>(u: unknown): unknown {\n  return u as M & U;\n}",
            &["#M", "TypeVar"][..],
        ),
        (
            "function f<U extends { b: number }>(u: unknown): unknown {\n  return u as (N | M) & { c: string } & U;\n}",
            &["#N", "#M", "TypeVar", "\"c\""],
        ),
        (
            "class P {\n  f(u: unknown): unknown {\n    return u as this & { b: number };\n  }\n}",
            &["#P", "\"b\""],
        ),
        (
            "class P {\n  f(u: unknown): unknown {\n    return u as this & { z: N & { y: number } } & { q: string };\n  }\n}",
            &["#P", "#N", "\"q\""],
        ),
        (
            "function f(u: unknown): unknown {\n  return u as string[] & { z: N & { y: number } };\n}",
            &["#N", "Array(String)"],
        ),
        (
            "function f(u: unknown): unknown {\n  return u as { q: E; s: M & { e: E } };\n}",
            &["#M", "#E"],
        ),
    ] {
        let text = within(body);
        for part in tested {
            assert!(text.contains(part), "{body}: {part}: {text}");
        }
    }
    // Members of a method no test holds, and a primitive that is a class's
    // instance too, stay refused (row `cast-targets`).
    for target in ["N & I", "number & N"] {
        let source = format!(
            "class N {{\n  n = 1;\n}}\ninterface I {{\n  m(): number;\n}}\nfunction f(u: unknown): unknown {{\n  return u as {target};\n}}"
        );
        assert_eq!(
            messages(&source),
            [format!(
                "a cast to `{target}` cannot be checked at run time"
            )]
        );
    }
}

#[test]
fn a_narrowed_field_of_a_literal_object_or_intersection_type_is_tested_by_shape() {
    for (base, narrow, value, own) in [
        ("string", "`a${string}`", "\"b\"", "\"ab\""),
        ("bigint", "1n | 2n", "3n", "1n"),
        ("unknown", "object", "1", "{}"),
        ("unknown", "{ o: object }", "1", "{ o: {} }"),
        (
            "{ p: number }",
            "{ p: number } & { q: string }",
            "{ p: 1 }",
            "{ p: 1, q: \"\" }",
        ),
        (
            "{ v: string }",
            "{ v: `a${string}` }",
            "{ v: \"b\" }",
            "{ v: \"ab\" }",
        ),
    ] {
        let source = format!(
            "class B {{\n  v: {base} = {value};\n}}\nclass N extends B {{\n  v: {narrow} = {own};\n}}\nfunction f(n: N): unknown {{\n  return n.v;\n}}"
        );
        let typed_ast = lowered(&source);
        let text = format!("{typed_ast:?}");
        assert!(
            text.contains("holds a value its declaration does not admit"),
            "{source}"
        );
        assert!(
            typed_ast
                .runtime_type_tests
                .values()
                .all(|test| !matches!(test, FieldNarrowingTest::Shape(Type::NonPrimitive))),
            "the tables hold upstream's tests alone: {source}"
        );
    }
    // A class within an intersection is tested by its `instanceof`, as a
    // cast tests it, at the top and in an alias's member (I-1436).
    for narrow in ["S & { b: number }", "X", "{ x?: X }"] {
        let typed_ast = lowered(&format!(
            "class S {{\n  a = 1;\n}}\nclass T extends S {{\n  b = 2;\n}}\ntype X = S & {{ b: number }};\nclass B {{\n  v: unknown = 0;\n}}\nclass N extends B {{\n  v: {narrow};\n  constructor(v: {narrow}) {{\n    super();\n    this.v = v;\n  }}\n}}\nfunction f(n: N): unknown {{\n  return n.v;\n}}"
        ));
        let tree = format!("{typed_ast:?}");
        let shape = tree
            .split("test: Shape(")
            .nth(1)
            .expect("the field has a shape's test");
        let shape = &shape[..shape.find("message").unwrap()];
        assert!(
            shape.contains("Intersection") && shape.contains("ClassRef"),
            "{narrow}: {shape}"
        );
    }
    // A type whose test the back end fails for a value of it has none: an
    // array or a function with an object's members (SUB-2816), and a `Map`
    // or a `Set` of a `null` key beside a part only this test holds
    // (SUB-2598).
    for (narrow, tested) in [
        ("number[] & { t?: string }", false),
        ("readonly number[] & { t?: string }", false),
        ("[number] & { t?: string }", false),
        ("(() => number) & { t?: string }", false),
        ("{ m: number[] & { t?: string } }", false),
        ("(number[] & { t?: string }) | null", false),
        ("{ o: object; m: Map<string | null, number> }", false),
        ("{ o: object; m: Set<null> }", false),
        ("number[] & object", true),
        ("(() => number) & object", true),
        ("{ o: object; m: Map<string, number | null> }", true),
        ("{ m: Map<string | null, number> }", true),
    ] {
        let typed_ast = lowered(&format!(
            "class B {{\n  v: unknown = 0;\n}}\nclass N extends B {{\n  v: {narrow};\n  constructor(v: {narrow}) {{\n    super();\n    this.v = v;\n  }}\n}}\nfunction f(n: N): unknown {{\n  return n.v;\n}}"
        ));
        assert_eq!(
            format!("{typed_ast:?}").contains("test: Shape("),
            tested,
            "{narrow}"
        );
    }
    // A field of the inherited type has no test.
    let typed_ast = lowered(
        "class B {\n  v: `a${string}` = \"ab\";\n}\nclass N extends B {\n  v: `a${string}` = \"ac\";\n}\nfunction f(n: N): unknown {\n  return n.v;\n}",
    );
    assert!(!format!("{typed_ast:?}").contains("does not admit"));
}

// Programs with errors (INT-026, I-854)
// ---------------------------------------------------------------------

#[test]
fn a_program_with_errors_lowers_with_the_checkers_diagnostics_alone() {
    let error = "Type 'string' is not assignable to type 'number'.";
    for construct in [
        "function f(x: string[] | { push: (s: string) => number }): number {\n  return x.push(\"a\");\n}",
        "function f(x: number[] | { push?: (n: number) => number }): unknown {\n  return x.push;\n}",
        "function f(x: string | { charAt: (n: number) => string }): unknown {\n  return x.charAt;\n}",
        "function f(x: NumberConstructor): unknown {\n  return x.isInteger;\n}",
        "function f(x: number[] & { [k: string]: number }, k: string): number {\n  return x[k];\n}",
        "function f<T extends number[]>(x: (T & { e?: number }) | number[], i: number): number {\n  return x[i];\n}",
        "function f<T extends string[]>(x: T | [string, string]): string {\n  return x[0]!;\n}",
        "type Pair = [number, string];\ninterface T extends Pair {\n  tag?: string;\n}\nfunction f(t: T): number {\n  return t[0];\n}",
        "class N {\n  n = 1;\n}\nfunction f(u: unknown): number {\n  return (u as N & { m: number }).n;\n}",
        "function f(x: (number | readonly string[]) & unknown[]): unknown {\n  return x[0];\n}",
        "function f<K extends \"__brand\">(x: string & { __brand: \"id\" }, k: K): unknown {\n  return x[k];\n}",
        "class A {\n  #x = 1;\n  static g(o: (A & { k: number }) | A): number {\n    return o.#x;\n  }\n}",
        "class B {\n  v: unknown = 1;\n}\nclass N extends B {\n  v: object = {};\n}\nfunction f(n: N): object {\n  return n.v;\n}",
        "class B {\n  static s: (() => number) | number = 1;\n}\nclass D extends B {\n  static x: number = D.k();\n  static s: () => number = () => 2;\n  static k(): number {\n    return D.s();\n  }\n}",
    ] {
        assert_eq!(
            messages(&format!("{construct}\nconst bad: number = \"s\";")),
            [error],
            "{construct}"
        );
    }
}

#[test]
fn a_member_of_a_value_that_may_be_undefined_is_the_checkers_error_alone() {
    // I-854: an internal failure at INT-131's base.
    let source = "type B = (string & { k?: { a?: number } }) | { k?: { a?: number } } | undefined;\nfunction f(x: B): string {\n  if (x.k !== undefined && x.k.a !== undefined) {\n    return String(x.k.a);\n  }\n  return \"n\";\n}";
    assert_eq!(
        messages(source),
        ["'x' is possibly 'undefined'."; 3],
        "{source}"
    );
}

#[test]
fn a_cast_to_a_recursive_intersection_with_a_class_tests_each_instance_once() {
    // The alias's body inside itself is tested by its members, its back-edge
    // left as it is: no level is written out.
    for (types, target, tests) in [
        ("type T = S & { left?: T; right?: T };", "T", 1),
        ("type T = S & { next?: T };", "T", 1),
        ("type T = (S & { next: T }) | null;", "T", 1),
        ("type T = S & { kids: T[] };", "T", 1),
        (
            "type T = S & { a1: T | null; b: T[]; c: [T, T?] | null };",
            "T",
            1,
        ),
        (
            "type T = S & { q?: Q };\ntype Q = S & { p?: T; q?: Q };",
            "T",
            2,
        ),
    ] {
        let typed_ast = lowered(&format!(
            "class S {{\n  a = 1;\n}}\n{types}\nfunction f(u: unknown): unknown {{\n  return u as {target};\n}}"
        ));
        let text = checks(&typed_ast).concat();
        let found = text.matches("ClassRef").count();
        assert!(found >= tests && found <= 64, "{types}: {found}: {text}");
    }
    // As the target of `JSON.parse`, an instance's field a subclass
    // declares again and a static one.
    lowered(
        "class S {\n  a = 1;\n}\ntype T = S & { next?: T };\nfunction f(): unknown {\n  const x: T = JSON.parse(\"{}\");\n  return x;\n}\nclass N extends S {\n  next?: T = undefined;\n}\nconst s: T = new N();\nclass B {\n  v: unknown = 0;\n  static w: unknown = 0;\n}\nclass C extends B {\n  v: T = s;\n  static w: T = s;\n}",
    );
}

#[test]
fn a_cast_whose_check_passes_the_type_limits_is_the_limits_error() {
    // The check is larger than the target it tests: past the limits it is
    // their one error, and never a type the back end stops at.
    let program = |depth: usize| {
        let mut target = String::from("N & { m: number }");
        for _ in 0..depth {
            target = format!("N & {{ s: {target} }}");
        }
        format!(
            "class N {{\n  n = 1;\n}}\nfunction f(u: unknown): unknown {{\n  return u as {target};\n}}"
        )
    };
    let typed_ast = lowered(&program(8));
    assert_eq!(checks(&typed_ast).concat().matches("ClassRef").count(), 9);
    let past = messages(&program(400));
    assert_eq!(past.len(), 1, "{past:#?}");
    assert!(!past[0].contains("internal"), "{past:#?}");
}

#[test]
fn an_interface_over_an_array_is_called_by_kind() {
    for (declared, union) in [
        ("string", "Tagged | (string[] & { e?: number })"),
        ("number", "Tagged | Uint8Array"),
        ("string", "Tagged | { at: (n: number) => string }"),
    ] {
        for call in [
            "x.at(0)",
            "x?.at(0)",
            "x.at?.(0)",
            "x[\"at\"](0)",
            "x.at(...[0])",
        ] {
            lowered(&format!(
                "interface Tagged extends Array<{declared}> {{\n  tag: number;\n}}\nfunction f(x: {union}): unknown {{\n  return {call};\n}}"
            ));
        }
    }
    // An array that is a class's instance too, beside another value the
    // class's test finds first (INT-230).
    assert_eq!(
        messages(
            "class A {\n  includes(s: unknown): boolean {\n    return true;\n  }\n}\nfunction f(x: string[] | (() => void)): unknown {\n  return x instanceof A ? x.includes(\"a\") : 0;\n}"
        )
        .len(),
        1
    );
}

#[test]
fn an_element_of_a_generic_string_beside_a_number_index_signature_is_lowered() {
    for union in [
        "(T & { e?: 1 }) | { [k: number]: string }",
        "T | { [k: number]: string }",
    ] {
        lowered(&format!(
            "function f<T extends string>(x: {union}, i: number): unknown {{\n  return x[i];\n}}\nfunction g<T extends string>(x: {union} | undefined, i: number): unknown {{\n  return x?.[i];\n}}"
        ));
    }
}

#[test]
fn a_read_by_a_generic_key_is_a_chains_a_strings_and_a_receivers_value() {
    // Of each member type, by every form that views the read: as a plain
    // object's read is.
    for member in [
        "string",
        "number | null",
        "unknown",
        "object",
        "`a${string}`",
    ] {
        for object in [
            format!("{{ tag: {member} }}"),
            format!("string[] & {{ tag: {member} }}"),
            format!("string[] | {{ at: {member} }}"),
        ] {
            let key = if object.contains(" at:") { "at" } else { "tag" };
            for read in [
                "x?.[k]?.toString()",
                "x![k]?.toString()",
                "\"\" + x?.[k]",
                "`${x?.[k]}`",
                "typeof x?.[k]",
            ] {
                // (TypeScript's own errors of an operand aside.)
                let found = messages(&format!(
                    "function f<K extends \"{key}\">(x: ({object}) | undefined, k: K): unknown {{\n  return {read};\n}}"
                ));
                assert!(found.is_empty(), "{object}: {read}: {found:#?}");
            }
        }
    }
    // Taken by a pattern, and given by a call.
    lowered(
        "function f<K extends \"at\">(x: { [k: string]: string } | (string[] & { e?: number }), k: K): unknown {\n  return (({ [k]: m }) => m)(x)?.toString();\n}",
    );
}

#[test]
fn a_narrowed_read_of_a_value_no_program_has_names_no_place() {
    for body in [
        "function f(x: number & (string | null)[]): unknown {\n  return x[0] ? x[0] : 2;\n}",
        "function f(x: number & boolean[], i: number): unknown {\n  return x[i] ? x[i] : 2;\n}",
        "function f(x: { p: number & (string | null)[] }): unknown {\n  return x.p[0] ? x.p[0] : 2;\n}",
        "function f(x: number & { a: string | null }[]): unknown {\n  return x[0].a ? x[0].a.length : 2;\n}",
    ] {
        // Held, and the held value narrowed.
        let typed_ast = lowered(body);
        assert_eq!(
            count(
                &typed_ast,
                |kind| matches!(kind, TypedExprKind::Narrowed { path, .. }
                if path.chain.is_empty())
            ),
            1,
            "{body}"
        );
    }
}

#[test]
fn a_primitive_that_is_an_array_too_beside_a_real_one_reads_the_primitives() {
    for read in [
        "u.at(0)",
        "u?.at(0)",
        "u.at?.(0)",
        "u[\"at\"](0)",
        "typeof u.includes",
        "u.length",
        "u.trim()",
    ] {
        let typed_ast = lowered(&format!(
            "function f(u: string | (string & number[])): unknown {{\n  return {read};\n}}"
        ));
        assert_eq!(
            count(&typed_ast, |kind| matches!(
                kind,
                TypedExprKind::NonNullAssert { .. }
            )),
            0,
            "{read}"
        );
    }
}

#[test]
fn a_generic_function_returned_where_the_result_is_a_plain_one_is_refused() {
    // TypeScript reduces the inferred result to the plain function type; the
    // tree has no value of it (as where the result is declared, INT-047).
    for returned in [
        "x: string[] | { at: <T>(i: T) => string }): unknown {\n  return (() => {\n    if (x.at) return x.at;\n    return 0;\n  })();",
        "b: boolean, g: <T>(i: T) => string, h: (i: number) => string): unknown {\n  return (() => {\n    if (b) return g;\n    return h;\n  })();",
    ] {
        let found = messages(&format!("function f({returned}\n}}"));
        assert!(
            !found.is_empty()
                && found
                    .iter()
                    .all(|m| m.contains("this compiler cannot lower")),
            "{returned}: {found:#?}"
        );
    }
    // Of generic functions alone, the result is one.
    lowered(
        "function f(x: { at: <T>(i: T) => string }): unknown {\n  return (() => {\n    if (x.at) return x.at;\n    return 0;\n  })();\n}",
    );
}

// The bounds
// ---------------------------------------------------------------------

/// The time `source` takes to compile.
fn time_of(source: &str) -> Duration {
    let start = Instant::now();
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    let time = start.elapsed();
    assert!(diagnostics.is_empty(), "{:#?}", diagnostics.first());
    time
}

/// Asserts that a program eight times `few`'s takes no more than linear
/// time, with room for the machine's noise.
fn assert_linear(program: impl Fn(usize) -> String, few: usize) {
    let short = time_of(&program(few)).max(Duration::from_millis(5));
    let long = time_of(&program(few * 8));
    assert!(long < short * 32, "{few}: {short:?}, times 8: {long:?}");
}

#[test]
fn many_values_and_uses_of_a_member_are_decided_in_linear_time() {
    // Uses of one union.
    assert_linear(
        |uses| {
            let mut body = String::new();
            for _ in 0..uses {
                body.push_str(
                    "  n += x.push(\"a\");\n  n += typeof x.push === \"function\" ? 1 : 0;\n",
                );
            }
            format!(
                "function f(x: string[] | {{ push: (s: string) => number }}): number {{\n  let n = 0;\n{body}  return n;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
            )
        },
        40,
    );
    // Values of one union, each an object with the member beside an array.
    assert_linear(
        |values| {
            let mut union = String::from("string[]");
            for value in 0..values {
                write!(
                    union,
                    " | {{ push: (s: string) => number; k: \"v{value}\" }}"
                )
                .unwrap();
            }
            format!(
                "function f(x: {union}): number {{\n  return x.push(\"a\") + x[\"push\"](\"b\") + (typeof x.push === \"function\" ? 1 : 0);\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
            )
        },
        40,
    );
    // Bases of an interface over a tuple, each looked at by an element read.
    assert_linear(
        |bases| {
            let mut text =
                String::from("type Tup = [number, string];\ninterface I0 extends Tup {}\n");
            for base in 0..bases {
                let next = base + 1;
                writeln!(text, "interface I{next} extends I{base} {{}}").unwrap();
            }
            format!(
                "{text}function f(x: I{bases}): number {{\n  return x[0];\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
            )
        },
        12,
    );
    // Reads through a value an error covers, each narrowed.
    let covered = |reads: usize| {
        let mut body = String::new();
        for _ in 0..reads {
            body.push_str(
                "  if (x.k !== undefined && x.k.a !== undefined) {\n    n += x.k.a;\n  }\n",
            );
        }
        format!(
            "type B = (string & {{ k?: {{ a?: number }} }}) | {{ k?: {{ a?: number }} }} | undefined;\nfunction f(x: B): number {{\n  let n = 0;\n{body}  return n;\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
        )
    };
    let time = |reads: usize| {
        let start = Instant::now();
        typecheck_to_typed_ast(&covered(reads), FILE);
        start.elapsed().max(Duration::from_millis(5))
    };
    let (short, long) = (time(20), time(160));
    assert!(long < short * 32, "20: {short:?}, times 8: {long:?}");
    // Parts of an intersection that casts to it test.
    assert_linear(
        |parts| {
            let mut text = String::new();
            let mut target = String::from("N");
            for part in 0..parts {
                writeln!(
                    text,
                    "type P{part} = {{ p{part}: N & {{ q{part}: number }} }};"
                )
                .unwrap();
                write!(target, " & P{part}").unwrap();
            }
            format!(
                "class N {{\n  n = 1;\n}}\n{text}function f(u: unknown): unknown {{\n  return u as {target};\n}}\nfunction main(): number {{\n  return 0;\n}}\n"
            )
        },
        12,
    );
}

#[test]
fn a_string_that_is_an_array_too_reads_its_own_characters() {
    // No string is an array: `x[0]` of a `string & ["Id"]` is its character.
    for (ty, read) in [
        ("string & [\"Id\"]", "x[0]"),
        ("string & [\"Id\"]", "x[\"0\"]"),
        ("(string & [\"Id\"]) | undefined", "x?.[0]"),
        ("string & string[]", "x[i]"),
        ("string & [number]", "x[0]"),
        ("(string & readonly string[]) | string[]", "x[i]"),
        ("(\"ab\" & string[]) | string[]", "x[i] ?? 1"),
        ("(string & string[]) | { [k: number]: string }", "x[i]"),
    ] {
        let typed_ast = lowered(&format!(
            "function f(x: {ty}, i: number): unknown {{\n  return {read};\n}}"
        ));
        assert!(element_reads(&typed_ast) >= 1, "{ty}: {read}");
        assert_eq!(no_values(&typed_ast), 0, "{ty}: {read}");
    }
    // Another primitive has no element, beside a string that has one too.
    for (ty, elements) in [
        ("number & string[]", 0),
        ("(number & string[]) | (string & string[])", 1),
    ] {
        let typed_ast = lowered(&format!(
            "function f(x: {ty}): unknown {{\n  return x[0];\n}}"
        ));
        assert_eq!(
            (element_reads(&typed_ast), no_values(&typed_ast)),
            (elements, 1),
            "{ty}"
        );
    }
}

#[test]
fn a_literal_that_is_an_array_too_beside_another_primitive_is_viewed_as_itself() {
    for ty in [
        "number | \"at\"",
        "number | \"a\" | \"b\"",
        "number | `a${string}`",
        "1 | string | true",
        "E | number",
        "E.A | number",
        "N | string",
    ] {
        lowered(&format!(
            "enum E {{\n  A = \"ae\",\n  B = \"be\",\n}}\nenum N {{\n  A,\n  B,\n}}\nfunction f(x: {ty}): unknown {{\n  if (Array.isArray(x)) {{\n    const {{ length }} = x;\n    return [length, x.length, x[0], x[0] ? x[0] : 0];\n  }}\n  return 0;\n}}"
        ));
    }
}

#[test]
fn an_interface_over_an_array_that_is_a_byte_array_too_is_refused_beside_a_method() {
    for (ty, read) in [
        ("{ at: (i: number) => string }", "v.at(0)"),
        ("((i: number) => string)", "v.toString()"),
    ] {
        let found = messages(&format!(
            "interface AI extends Array<string> {{\n  tag: number;\n}}\nfunction f(v: (AI & Uint8Array) | {ty}): unknown {{\n  return {read};\n}}"
        ));
        assert!(
            !found.is_empty()
                && found
                    .iter()
                    .all(|m| m.contains("this compiler cannot lower")),
            "{read}: {found:#?}"
        );
        // An array's type beside the byte array's has its view.
        lowered(&format!(
            "function f(v: (string[] & Uint8Array) | {ty}): unknown {{\n  return {read};\n}}"
        ));
    }
}

#[test]
fn a_cast_to_a_recursive_intersection_of_an_array_or_a_parameter_ends() {
    // An optional field's alias is a member of a union with `undefined`: the
    // walk for classes is inside it there too.
    for (types, target) in [
        ("type M = string[] & { next?: M };", "{ m?: M }"),
        (
            "type L = string[] & { a?: M; c?: L };\ntype M = string[] & { a?: L; c?: M };",
            "L",
        ),
        (
            "type L = string[] & { a?: M };\ntype M = string[] & { a?: L; c?: M };",
            "L",
        ),
        (
            "type L = string[] & { a?: M; b?: N; c?: L };\ntype M = string[] & { a?: L; b?: N; c?: M };\ntype N = string[] & { a?: L; b?: M; c?: N };",
            "L",
        ),
        (
            "type L<T> = T & { a?: M<T>; c?: L<T> };\ntype M<T> = T & { a?: L<T>; c?: M<T> };",
            "L<U>",
        ),
        (
            "class S {\n  z = 1;\n}\ntype L<T> = S & T & { a?: M<T>; c?: L<T> };\ntype M<T> = S & T & { a?: L<T>; c?: M<T> };",
            "L<U>",
        ),
        (
            "class S {\n  z = 1;\n}\ntype M = string[] & { next?: M; s?: S & { q: number } };",
            "{ m?: M; n?: M | null }",
        ),
    ] {
        let typed_ast = lowered(&format!(
            "{types}\nfunction f<U>(u: unknown): unknown {{\n  return u as {target};\n}}"
        ));
        let text = checks(&typed_ast).concat();
        assert_eq!(
            text.contains("ClassRef"),
            types.contains("class"),
            "{types}"
        );
        assert!(text.len() < 100_000, "{types}: {}", text.len());
    }
    // An alias of a union, inside itself.
    for types in [
        "type M = (string[] & { next?: M }) | null;",
        "type M = (string[] & { next?: M | null; o: M }) | { m?: M };",
        "type M = (string[] & { a?: N }) | null;\ntype N = (string[] & { a?: M; b?: N }) | { m: M };",
    ] {
        lowered(&format!(
            "{types}\nfunction f(u: unknown): unknown {{\n  return u as {{ m?: M; n: M | string }};\n}}"
        ));
    }
    // As the target of `JSON.parse`, and a type of a function's block.
    lowered(
        "type M = string[] & { next?: M };\nfunction f(): unknown {\n  const x: { m?: M } = JSON.parse(\"{}\");\n  return x;\n}\nfunction g(u: unknown): unknown {\n  type B = string[] & { next?: B };\n  return u as { m?: B };\n}",
    );
}

#[test]
fn a_deep_cast_target_with_a_class_lowers_or_is_past_the_type_limit() {
    for (levels, lowers) in [(200, true), (400, false)] {
        let mut target = "S & { b: number }".to_owned();
        for _ in 0..levels {
            target = format!("{{ a?: {target} }}");
        }
        let found = messages(&format!(
            "class S {{\n  z = 1;\n}}\nfunction f(u: unknown): unknown {{\n  return u as {target};\n}}"
        ));
        assert_eq!(found.is_empty(), lowers, "{levels}: {found:#?}");
        assert!(
            found.iter().all(|m| m.contains("512 levels")),
            "{levels}: {found:#?}"
        );
    }
}

#[test]
fn a_cast_through_an_alias_of_a_union_tests_each_class() {
    // A union that holds the members of an alias of one (beside `undefined`,
    // `null` or another member) has no label of it: the members are found
    // inside the alias.
    for (types, target, tests) in [
        ("type R = X | string[];", "{ m?: R }", 1),
        ("type R = X | string[];", "{ m: R | { c: 1 } | null }", 1),
        (
            "type L = \"a\" | \"b\";\ntype R = X | L;",
            "{ m?: R; n: L | X | boolean }",
            2,
        ),
        (
            "type R = (S | V) & { b: number };",
            "{ m?: R; n: R | string }",
            4,
        ),
        ("type R = { n: R | null; v: X } | string[];", "{ m?: R }", 1),
        (
            "type R = { n: R | null; v: X } | null;",
            "{ m?: R; n: R }",
            2,
        ),
    ] {
        let typed_ast = lowered(&format!(
            "class S {{\n  a = 1;\n}}\nclass V {{\n  a = 1;\n}}\ntype X = S & {{ b: number }};\n{types}\nfunction f(u: unknown): unknown {{\n  return u as {target};\n}}"
        ));
        let text = checks(&typed_ast).concat();
        assert_eq!(
            text.matches("ClassRef").count(),
            tests,
            "{types} {target}: {text}"
        );
    }
}

#[test]
fn a_cast_to_nested_intersections_with_a_class_is_checked_in_bounded_time() {
    // Each part of a level is compared with each part of its target once.
    for around in ["string[] & { a?: ", "U & { a?: ", "S & { k?: "] {
        let start = Instant::now();
        let mut target = "S & { b: number }".to_owned();
        for _ in 0..60 {
            target = format!("{around}{target} }}");
        }
        lowered(&format!(
            "class S {{\n  z = 1;\n}}\nfunction f<U>(u: unknown): unknown {{\n  return u as {target};\n}}"
        ));
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "{around}: {:?}",
            start.elapsed()
        );
    }
}

#[test]
fn an_optional_brand_beside_an_array_is_absent_of_the_primitive() {
    for (ty, read) in [
        ("string & [\"Id\"] & { b?: 1 }", "x.b"),
        ("string & [\"Id\"] & { b?: 1 }", "x[\"b\"]"),
        ("(string & [\"Id\"] & { b?: 1 }) | null", "x?.b"),
        ("(string & [\"Id\"] & { b?: 1 }) | { b?: 1 }", "x.b"),
        ("string & (string[] & { b?: 1 })", "x.b"),
    ] {
        let typed_ast = lowered(&format!(
            "function f(x: {ty}): unknown {{\n  return {read};\n}}\nfunction g(x: {ty}): unknown {{\n  if (x === null) {{\n    return 0;\n  }}\n  const {{ b }} = x;\n  return b;\n}}"
        ));
        assert_eq!(no_values(&typed_ast), 0, "{ty}: {read}");
    }
}

#[test]
fn a_class_within_a_part_of_an_intersection_is_tested_there() {
    // A part that is an alias, an array or a tuple with a class inside.
    for (types, target) in [
        ("type P = { e?: X };", "{ l?: U & P }"),
        ("type P = { e?: X };", "{ l?: string[] & P }"),
        ("type P = { e: X };", "U & P"),
        ("", "U & Partial<{ e: X }>"),
        ("type P<T> = { e?: S & { b: T } };", "U & P<number>"),
        ("", "{ l?: X[] & { t: 1 } }"),
        ("", "{ l?: readonly X[] & { t: 1 } }"),
        ("", "{ l?: [X] & { t: 1 } }"),
    ] {
        let typed_ast = lowered(&format!(
            "class S {{\n  a = 1;\n}}\ntype X = S & {{ b: number }};\n{types}\nfunction f<U>(u: unknown): unknown {{\n  return u as {target};\n}}"
        ));
        let text = checks(&typed_ast).concat();
        assert!(text.contains("ClassRef"), "{types} {target}: {text}");
    }
    // An alias of a generic function's block, which has no label: tested by
    // its members alone, as its reference inside it is (I-1438).
    lowered(
        "class S {\n  a = 1;\n}\nfunction f<U>(u: unknown): unknown {\n  type B = U & { next?: B; e?: S & { b: number } };\n  return u as B;\n}\nfunction g<U>(u: unknown): unknown {\n  type B = string[] & { next?: C };\n  type C = U & { next?: B; e?: S & { b: number } };\n  return u as { b?: B };\n}",
    );
}
