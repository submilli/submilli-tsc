//! A `??` or a `||` of two object types, and a cast of a union's value, whose
//! lists have other elements (INT-594, I-3387): an array's own generic methods
//! are the host's, so neither type holds a generic function (D-2144). A value
//! that does hold one, or a type parameter's, is refused beside another type
//! as before (D-339), or rejected by row `generic-value-conversions`
//! (STC0036). The parity crate runs the accepted forms
//! (`submilli-tsc-contract-parity/tests/lowering/1502_*.ts`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write;

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::{TypedExpr, TypedExprKind};
use submilli_front_end::{BinOp, ExprId, FileId, Type, TypedAst};

const FILE: FileId = FileId(4);

/// Two interfaces, two aliases and a generic interface of lists of other
/// elements; two classes of a generic method, and two interfaces that hold a
/// plain function and a generic one.
const TYPES: &str = "interface RX { items: string[]; c: boolean }
interface RY { items: number[]; c: boolean }
type AX = { items: string[][]; c: boolean };
type AY = { items: readonly { n: number }[]; c: boolean };
class CX { items: string[] = []; c = true; id<T>(x: T): T { return x; } }
class CY { items: number[] = []; c = true; id<T>(x: T): T { return x; } }
interface Page<T> { items: T[]; c: boolean }
interface Plain { f: (x: number) => number; items: string[] }
interface Generic { f: <T>(x: T) => T; items: number[] }
";

/// The typed AST of `TYPES` and `source`, which must lower.
fn lowered(source: &str) -> TypedAst {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(&format!("{TYPES}{source}\n"), FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    typed_ast
}

/// The messages of the diagnostics of `TYPES` and `source`.
fn messages(source: &str) -> Vec<String> {
    let (_, diagnostics) = typecheck_to_typed_ast(&format!("{TYPES}{source}\n"), FILE);
    diagnostics
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect()
}

fn not_lowered(value: &str, slot: &str) -> String {
    format!(
        "this compiler cannot lower a value of the type `{value}` used as `{slot}` to the runtime's typed AST yet"
    )
}

fn expressions(typed_ast: &TypedAst) -> impl Iterator<Item = &TypedExpr> {
    (0..typed_ast.exprs_len()).map(|index| {
        typed_ast
            .try_expr(ExprId(u32::try_from(index).unwrap()))
            .unwrap()
    })
}

#[test]
fn either_operator_of_two_lists_holders_lowers_whatever_gives_them() {
    for (left, right) in [
        ("RX", "RY"),
        ("AX", "AY"),
        ("Page<string>", "Page<number>"),
        ("Page<RX>", "Page<RY[]>"),
        ("{ p: RX }", "{ p: RY }"),
        ("RX", "{ items: Map<string, number[]>; c: boolean }"),
        ("Page<string>", "RY"),
    ] {
        for op in ["??", "||"] {
            for (parameter, value) in [
                (format!("l: {left} | null"), "l"),
                (format!("l: {left} | undefined"), "l"),
                (format!("o: {{ m?: {left} }}"), "o.m"),
                (format!("m: Map<string, {left}>"), "m.get(\"k\")"),
                (format!("ls: ({left})[]"), "ls[5]"),
            ] {
                lowered(&format!(
                    "function g({parameter}, r: {right}): unknown {{ const p = {value} {op} r; return p; }}"
                ));
            }
        }
    }
}

#[test]
fn the_operators_type_is_the_union_typescript_gives_it() {
    let union = |ty: &Type| matches!(ty.peel(), Type::Union(members) if members.len() == 2);
    let source = |op: &str| {
        format!("function g(l: RX | null, r: RY): boolean {{ const p = l {op} r; return p.c; }}")
    };
    let typed_ast = lowered(&source("??"));
    let coalesce = expressions(&typed_ast)
        .find(|expr| matches!(expr.kind, TypedExprKind::NullishCoalesce { .. }))
        .unwrap();
    assert!(union(&coalesce.ty), "{}", coalesce.ty);
    let typed_ast = lowered(&source("||"));
    let or = expressions(&typed_ast)
        .find(|expr| matches!(expr.kind, TypedExprKind::Binary { op: BinOp::Or, .. }))
        .unwrap();
    assert!(union(&or.ty), "{}", or.ty);
}

#[test]
fn a_part_of_operators_flows_to_the_whole_they_give() {
    for value in [
        "l ?? r ?? z",
        "l ?? (r ?? z)",
        "l || (k ? r! : z)",
        "k ? l ?? z : r!",
        "l ?? r!",
    ] {
        for body in [
            "const p = EXPR; return p.c;",
            "const { c } = EXPR; return c;",
            "const { items, c } = EXPR; return items.length > 0 && c;",
            "return (EXPR).c;",
        ] {
            let body = body.replace("EXPR", value);
            lowered(&format!(
                "function g(l: RX | null, r: RY | null, z: Page<boolean>, k: boolean): boolean {{ {body} }}"
            ));
        }
    }
}

#[test]
fn an_operand_the_whole_leaves_out_keeps_its_place() {
    // TypeScript leaves `b!` out of the type of `a || b!`, as no object is
    // falsy: the whole's type (`T | { s: string }`) does not take it.
    for value in [
        "t || (a || b!)",
        "t ?? (a ?? b!)",
        "t || (a || (k ? b! : a))",
    ] {
        lowered(&format!(
            "function g<T>(a: {{ s: string }}, b: RY | undefined, t: T | null, k: boolean): unknown {{ const p = {value}; return p; }}"
        ));
    }
}

#[test]
fn a_cast_of_a_unions_value_lowers() {
    for (union, cast) in [
        ("RX | RY", "RX"),
        ("RX | RY", "{ items: number[] }"),
        (
            "{ issue: RX } | { pull: RY }",
            "{ issue: { items: string[] } }",
        ),
        ("{ issue: RX } | { pull: RY }", "{ pull: { c: boolean } }"),
        ("Page<string> | Page<number>", "Page<number>"),
        ("RX", "RX & { more: number[] }"),
    ] {
        lowered(&format!(
            "function g(h: {union}): unknown {{ return h as {cast}; }}"
        ));
    }
}

#[test]
fn a_value_that_holds_a_generic_function_is_still_refused() {
    let shapes = "interface F { f: (x: number) => number }\ninterface G { f: <T>(x: T) => T }\n";
    // Received as the plain one of the left operand's type: the row's.
    for value in ["l ?? r", "l || r"] {
        let found = messages(&format!(
            "{shapes}function g(l: F | null, r: G): unknown {{ const p = {value}; return p; }}"
        ));
        assert!(
            found
                .iter()
                .any(|message| message.starts_with("a value of the type `G` is used as `F")),
            "{value}: {found:#?}"
        );
    }
    // Beside another type, or cast to one of no function: a test (`"f" in p`)
    // could find the function again at a plain one's type (I-4171), and a type
    // parameter may be a generic function's (owner INT-047: I-4167). So is
    // the other operand, whose own place is the type of the one that does.
    for (parameters, value, refused, slot) in [
        ("l: RX | null, r: G", "l ?? r", "G", "RX | null"),
        ("l: RX | null, r: Page<T>", "l ?? r", "Page<T>", "RX | null"),
        ("l: CX | null, r: CY", "l || r", "CY", "CX | null"),
        ("l: G | null, r: RY", "l ?? r", "RY", "G | null"),
        (
            "l: Page<T> | null, r: Page<number>",
            "l ?? r",
            "Page<number>",
            "Page<T> | null",
        ),
        ("h: Generic | RX", "h as RX", "Generic | RX", "RX"),
        ("h: Page<T> | RY", "h as RY", "Page<T> | RY", "RY"),
    ] {
        let found = messages(&format!(
            "{shapes}function g<T>({parameters}): unknown {{ const p = {value}; return p; }}"
        ));
        assert_eq!(found, [not_lowered(refused, slot)], "{parameters}: {value}");
    }
}

#[test]
fn what_a_runtime_type_holds_is_told_by_its_type_arguments() {
    // A map of generic functions holds them; one of lists or of objects,
    // or an array's own `map`, is none of the program's.
    let program = |value: &str| {
        format!(
            "interface A {{ m: Map<string, {value}>; i: string[] }}\ninterface B {{ m: Map<string, number>; i: number[] }}\nfunction g(l: A | null, r: B): unknown {{ const p = l ?? r; return p; }}\nfunction c(h: A | B): unknown {{ return h as A; }}"
        )
    };
    for value in ["string[]", "{ n: number }"] {
        lowered(&program(value));
    }
    let found = messages(&program("<U>(x: U) => U"));
    assert_eq!(
        found,
        [not_lowered("B", "A | null"), not_lowered("A | B", "A")]
    );
}

#[test]
fn a_type_is_the_runtimes_by_its_declaration() {
    let program = |head: &str, member: &str| {
        format!(
            "{head}interface A {{ r: {member}; i: string[] }}\ninterface B {{ r: {member}; i: number[] }}\nfunction g(l: A | null, r: B): unknown {{ const p = l ?? r; return p; }}"
        )
    };
    for (head, member) in [
        // Of a `submilli:` module, and an interface of the script of one's
        // members or of its name.
        ("import { Response } from \"submilli:http\";\n", "Response"),
        ("", "Iterator<number>"),
        ("", "readonly [string, Set<number>]"),
        (
            "interface Map<K, V> { z: K; y: V }\n",
            "Map<string, number>",
        ),
    ] {
        let source = program(head, member);
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    }
    // The script's own of the name of one holds what its members do.
    let source = program(
        "interface Set<T> { z: T; own<U>(x: U): U }\n",
        "Set<number>",
    );
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let found: Vec<String> = diagnostics.into_iter().map(|d| d.message).collect();
    assert_eq!(found, [not_lowered("B", "A | null")], "{source}");
}

#[test]
fn a_local_type_of_a_type_parameters_value_is_read_through_it() {
    // (The interfaces name no type argument: `T` is their function's.)
    let found = messages(
        "function g<T>(a: T, k: boolean): unknown {\n  interface L { v: T; items: string[] }\n  interface M { v: T; items: number[] }\n  const l: L = { v: a, items: [] };\n  const m: M = { v: a, items: [] };\n  const h = k ? l : m;\n  return h as M;\n}",
    );
    assert_eq!(found, [not_lowered("L | M", "M")]);
}

#[test]
fn many_operands_and_casts_of_lists_lower_in_linear_time() {
    let program = |count: usize| {
        let mut source = String::new();
        for at in 0..count {
            write!(
                source,
                "interface A{at} {{ items: string[]; a{at}: number[] }}\ninterface B{at} {{ items: number[]; b{at}: number[] }}\nfunction f{at}(l: A{at} | null, r: B{at}, h: A{at} | B{at}): boolean {{ const p = l ?? r; return p === (h as B{at}); }}\n"
            )
            .unwrap();
        }
        source
    };
    let time = |count: usize| {
        let source = program(count);
        let start = std::time::Instant::now();
        lowered(&source);
        start.elapsed()
    };
    time(20);
    let (one, eight) = (time(200), time(1_600));
    assert!(eight < one * 40, "{one:?} for 200, {eight:?} for 1600");
}
