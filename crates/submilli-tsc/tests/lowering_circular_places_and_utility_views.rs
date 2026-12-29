//! Circular pattern reads at the places INT-095 decides by TypeScript's
//! criterion (I-461; row `circular-pattern-read`, O-171's rule STC0039
//! where the place does not take the read's resolved type) and the views of
//! utility types over a type parameter it adds (I-462, I-480), through the
//! API. Each lowered form runs through upstream's back end in the parity
//! crate (`tests/lowering/796_circular_read_places.ts`,
//! `797_utility_views.ts`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::typed_ast::TypedExprKind;
use submilli_front_end::{ExprId, FileId, Type};

const FILE: FileId = FileId(4);

const ID: &str = "function id<T>(x: T): T {\n  return x;\n}\n";

const CIRCULAR: &str = "is read in a default of its own pattern, where TypeScript types it `any` while its type is circular, and ";

/// What a circular read's place gives.
#[derive(Clone, Copy, Debug)]
enum Expected {
    /// The place takes the resolved type: the program lowers.
    Lowered,
    /// It does not: O-171's rule rejects the read (STC0039), at least once.
    Rejected,
    /// It takes it, and the construct there is refused for itself: no
    /// STC0039.
    Decided,
    /// No STC0039, and a refusal whose note names the given text: a place
    /// no criterion decides yet (I-496).
    Refused(&'static str),
    /// No STC0039 and no refusal: the read whose place TypeScript types
    /// `any` from it is row `any-ban`'s STC0065, which covers it (PRF-015).
    Banned,
}

/// The program of the declaration `default` (`const [s, t = …]`) of the
/// pattern whose initializer is `id(items)`, after `prelude`.
fn program(prelude: &str, default: &str, items: &str) -> String {
    let prelude = if prelude.is_empty() {
        String::new()
    } else {
        format!("{prelude}\n")
    };
    format!("{ID}{prelude}{default} = id({items});\nfunction main(): void {{}}\n")
}

/// Holds the program of `prelude`, `default` and `items` to `expected`.
fn check(prelude: &str, default: &str, items: &str, expected: Expected) {
    let source = program(prelude, default, items);
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    let rule = diagnostics
        .iter()
        .filter(|diagnostic| diagnostic.message.contains(CIRCULAR))
        .count();
    match expected {
        Expected::Lowered => assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}"),
        // (One per read the rule rejects: two circular keys of one name are
        // each the other's duplicate.)
        Expected::Rejected => assert!(rule >= 1, "{source}\n{diagnostics:#?}"),
        Expected::Decided => assert!(
            rule == 0 && !diagnostics.is_empty(),
            "{source}\n{diagnostics:#?}"
        ),
        Expected::Banned => assert!(
            rule == 0
                && diagnostics.iter().any(|diagnostic| diagnostic
                    .message
                    .contains("'any' is excluded from this language profile"))
                && diagnostics.iter().all(|diagnostic| !diagnostic
                    .message
                    .starts_with("this compiler cannot lower")),
            "{source}\n{diagnostics:#?}"
        ),
        Expected::Refused(note) => assert!(
            rule == 0
                && diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.notes.iter().any(|(_, text)| text.contains(note))),
            "{source}\n{diagnostics:#?}"
        ),
    }
}

/// The views the tree reads a utility's value through: the type of each
/// `Cast` with no check to a refinement of a labelled utility's reference.
fn utility_views(source: &str) -> Vec<Type> {
    let (typed_ast, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
    (0..typed_ast.exprs_len())
        .filter_map(|index| {
            typed_ast
                .try_expr(ExprId(u32::try_from(index).unwrap()))
                .ok()
        })
        .filter_map(|expression| match &expression.kind {
            TypedExprKind::Cast {
                target_ty: Type::Refined { original, ty },
                check: None,
                ..
            } if matches!(original.peel(), Type::AliasRef { .. }) => Some(ty.peel().clone()),
            _ => None,
        })
        .collect()
}

/// The names of the fields of the object type `ty`.
fn field_names(ty: &Type) -> Vec<String> {
    match ty {
        Type::Object { fields, .. } => fields.keys().cloned().collect(),
        other => panic!("no object type: {other:?}"),
    }
}

/// The typed AST of `source`, which must lower with no diagnostic.
fn lowered(source: &str) {
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{source}\n{diagnostics:#?}");
}

#[test]
fn the_circular_read_at_an_element_key_is_decided_by_typescripts_criterion() {
    // An element's key (`checkElementAccessExpression` at the key's type):
    // a read, an optional chain's, a callee's, a generic receiver's;
    // rejected where TypeScript's access at the resolved key reports an
    // error (a tuple's index past its elements or negative, a string on a
    // numeric index signature, a symbol on a string's, a generic key no key
    // of its receiver).
    for (prelude, default, items, expected) in [
        (
            "const o: { [k: string]: number } = { a: 1 };",
            "const [s, t = id(o[s])]",
            "[\"a\"]",
            Expected::Lowered,
        ),
        (
            "const tup: [number, string] = [7, \"x\"];",
            "const [s, t = id(tup[s])]",
            "[0 as const]",
            Expected::Lowered,
        ),
        (
            "const ns: number[] = [1, 2];",
            "const [s, t = id(ns[s])]",
            "[1]",
            Expected::Lowered,
        ),
        (
            "const m: { [k: string]: number } | undefined = { a: 1 };",
            "const [s, t = id(m?.[s])]",
            "[\"a\"]",
            Expected::Lowered,
        ),
        (
            "const calls: Record<string, () => number> = { a: () => 4 };",
            "const [s, t = id(calls[s]())]",
            "[\"a\"]",
            Expected::Lowered,
        ),
        (
            "function g<T extends Record<string, number>, K extends keyof T>(o: T, k: K): unknown {\n  const [s, t = id(o[s])] = id([k]);\n  return t;\n}",
            "const [s, t = id(s)]",
            "[\"a\"]",
            Expected::Lowered,
        ),
        (
            "const tup: [number, string] = [7, \"x\"];",
            "const [s, t = id(tup[s])]",
            "[2 as const]",
            Expected::Rejected,
        ),
        (
            "const tup: [number, string] = [7, \"x\"];",
            "const [s, t = id(tup[s])]",
            "[-1 as const]",
            Expected::Rejected,
        ),
        (
            "const r: Record<number, number> = { 1: 1 };",
            "const [s, t = id(r[s])]",
            "[\"a\"]",
            Expected::Rejected,
        ),
        (
            "const o: { [k: string]: number } = { a: 1 };",
            "const [s, t = id(o[s])]",
            "[undefined as unknown as symbol]",
            Expected::Rejected,
        ),
        (
            "function g<T extends { [k: number]: number }, K extends string>(o: T, k: K): unknown {\n  const [s, t = id(o[s])] = id([k]);\n  return t;\n}",
            "const [s, t = id(s)]",
            "[\"a\"]",
            Expected::Rejected,
        ),
    ] {
        check(prelude, default, items, expected);
    }
}

#[test]
fn the_circular_read_at_an_element_key_of_a_write_is_decided_by_typescripts_criterion() {
    // An assignment's, an update's and a compound assignment's target:
    // rejected where the element is a read-only property, or of a type
    // the value or the operator's result does not fit at the resolved key.
    for (prelude, default, items, expected) in [
        (
            "const w: { [k: string]: number } = {};",
            "const [s, t = id((w[s] = 8))]",
            "[\"q\"]",
            Expected::Lowered,
        ),
        (
            "const w: { [k: string]: number } = { q: 1 };",
            "const [s, t = id(w[s]++)]",
            "[\"q\"]",
            Expected::Lowered,
        ),
        (
            "const w: { [k: string]: number } = { q: 1 };",
            "const [s, t = id(--w[s])]",
            "[\"q\"]",
            Expected::Lowered,
        ),
        (
            "const w: { [k: string]: number } = { q: 1 };",
            "const [s, t = id((w[s] += 2))]",
            "[\"q\"]",
            Expected::Lowered,
        ),
        (
            "const w: { a: number; [k: string]: number } = { a: 1 };",
            "const [s, t = id((w[s] += 2))]",
            "[\"a\" as const]",
            Expected::Lowered,
        ),
        (
            "const w: { a: 1 | 2; [k: string]: number } = { a: 1 };",
            "const [s, t = id((w[s] = 2))]",
            "[\"a\" as const]",
            Expected::Lowered,
        ),
        (
            "const w: { readonly a: number; [k: string]: number } = { a: 1 };",
            "const [s, t = id((w[s] = 2))]",
            "[\"a\" as const]",
            Expected::Rejected,
        ),
        (
            "const w: { a: 1 | 2; [k: string]: number } = { a: 1 };",
            "const [s, t = id((w[s] = 3))]",
            "[\"a\" as const]",
            Expected::Rejected,
        ),
        (
            "const w: { a: \"x\"; [k: string]: string } = { a: \"x\" };",
            "const [s, t = id((w[s] += \"y\"))]",
            "[\"a\" as const]",
            Expected::Lowered,
        ),
        // (Round 2) A compound target flow analysis tracks is of its
        // literal's base type (`getTypeAtFlowAssignment`): TypeScript takes
        // `*= 2` of a `1 | 2`.
        (
            "const w: { a: 1 | 2; [k: string]: number } = { a: 1 };",
            "const [s, t = id((w[s] *= 2))]",
            "[\"a\" as const]",
            Expected::Lowered,
        ),
        (
            "const w: { a: 1 | 2; [k: string]: number } = { a: 1 };",
            "let [s, t = id((w[s] *= 2))]",
            "[\"a\" as const]",
            Expected::Lowered,
        ),
        // (Round 3's fix check) Of a receiver that is no reference too:
        // every write's target reads its property at its literal's base
        // type (`getFlowTypeOfAccessExpression`).
        (
            "const w: { a: 1 | 2; [k: string]: number } = { a: 1 };\nfunction getW(): { a: 1 | 2; [k: string]: number } {\n  return w;\n}",
            "const [s, t = id((getW()[s] *= 2))]",
            "[\"a\" as const]",
            Expected::Lowered,
        ),
        // `delete` by the key: TS2704 of a read-only property, TS2790 of a
        // required one, as `delete` of a property read by name.
        (
            "const w: { readonly a?: number; [k: string]: number | undefined } = { a: 1 };",
            "const [s, t = id(delete w[s])]",
            "[\"a\" as const]",
            Expected::Rejected,
        ),
        (
            "const w: { a: number; [k: string]: number | undefined } = { a: 1 };",
            "const [s, t = id(delete w[s])]",
            "[\"a\" as const]",
            Expected::Rejected,
        ),
    ] {
        check(prelude, default, items, expected);
    }
}

#[test]
fn the_circular_read_at_an_operand_of_instanceof_is_decided_by_typescripts_criterion() {
    // `instanceof`: the left operand not of primitives alone (TS2358), the
    // right one a function or a class (TS2359); a right operand that takes the
    // place is the lowering's own `instanceof` of a value, refused for itself.
    for (prelude, default, items, expected) in [
        (
            "",
            "const [s, t = id(s instanceof Error)]",
            "[new Error(\"m\") as Error | string]",
            Expected::Lowered,
        ),
        (
            "",
            "const [s, t = id(s instanceof Error)]",
            "[\"x\"]",
            Expected::Rejected,
        ),
        (
            "const e: unknown = new Error(\"x\");",
            "const [c, t = id(e instanceof c)]",
            "[Error]",
            Expected::Decided,
        ),
        (
            "const e: unknown = new Error(\"x\");",
            "const [c, t = id(e instanceof c)]",
            "[1]",
            Expected::Rejected,
        ),
    ] {
        check(prelude, default, items, expected);
    }
}

#[test]
fn the_circular_read_at_a_spread_argument_is_decided_by_typescripts_criterion() {
    // A spread argument: the call's arguments as the spread makes them at its
    // type (a tuple's elements), of the signature's arity and parameters, a
    // rest parameter of a union of tuples taking them as one tuple.
    for (prelude, default, items, expected) in [
        (
            "function count(...xs: string[]): number {\n  return xs.length;\n}",
            "const [s, t = id(count(...s))]",
            "[[\"a\", \"b\"]]",
            Expected::Lowered,
        ),
        (
            "function pair(a?: number, b?: number): number {\n  return (a ?? 0) + (b ?? 0);\n}",
            "const [s, t = id(pair(...s))]",
            "[[4, 9] as [number, number]]",
            Expected::Lowered,
        ),
        (
            "function pair(a?: number, b?: number): number {\n  return (a ?? 0) + (b ?? 0);\n}",
            "const [s, t = id(pair(...s, 3))]",
            "[[4] as [number]]",
            Expected::Lowered,
        ),
        (
            "function u(...r: [number] | [number, number]): number {\n  return r.length;\n}",
            "const [s, t = id(u(...s))]",
            "[[1, 2] as [number, number]]",
            Expected::Lowered,
        ),
        (
            "function u(...r: [number] | number[]): number {\n  return r.length;\n}",
            "const [s, t = id(u(...s))]",
            "[[1, 2]]",
            Expected::Lowered,
        ),
        (
            "function f(a?: number, b?: string, c?: string): string {\n  return b ?? \"\";\n}",
            "const [s, t = id(f(...s, \"x\"))]",
            "[[1, 2] as [number, number]]",
            Expected::Rejected,
        ),
        (
            "function pair(a?: number, b?: number): number {\n  return (a ?? 0) + (b ?? 0);\n}",
            "const [s, t = id(pair(...s))]",
            "[[1, 2, 3] as [number, number, number]]",
            Expected::Rejected,
        ),
        (
            "function count(...xs: string[]): number {\n  return xs.length;\n}",
            "const [s, t = id(count(...s))]",
            "[[1, 2]]",
            Expected::Rejected,
        ),
        (
            "",
            "const [s, t = id(Math.max(...s))]",
            "[3]",
            Expected::Rejected,
        ),
        (
            "function u(...r: [number] | [number, number]): number {\n  return r.length;\n}",
            "const [s, t = id(u(...s))]",
            "[[\"x\"]]",
            Expected::Rejected,
        ),
        (
            "function u(...r: [number] | [number, number]): number {\n  return r.length;\n}",
            "const [s, t = id(u(...s))]",
            "[[1, 2, 3] as [number, number, number]]",
            Expected::Rejected,
        ),
        (
            "function f(a: number, b?: number, ...r: string[]): number {\n  return a + (b ?? 0) + r.length;\n}",
            "const [s, t = id(f(1, ...s, \"x\"))]",
            "[[2] as [number]]",
            Expected::Lowered,
        ),
        (
            "function f(a: number, b?: number, ...r: string[]): number {\n  return a + (b ?? 0) + r.length;\n}",
            "const [s, t = id(f(1, ...s, \"x\"))]",
            "[[] as []]",
            Expected::Rejected,
        ),
    ] {
        check(prelude, default, items, expected);
    }
}

/// The computed keys of `the_circular_read_at_a_computed_key_…`.
const COMPUTED_KEYS: [(&str, &str, &str, Expected); 26] = [
    // (Round 6) Two circular keys of one name at the resolved type: a
    // duplicate (TS1117); of two names, none.
    (
        "",
        "const [s, t = id({ [s]: 1, [s]: \"x\" })]",
        "[\"a\" as const]",
        Expected::Rejected,
    ),
    (
        "",
        "const [s, q, t = id({ [s]: 1, [q]: \"x\" })]",
        "[\"a\" as const, \"a\" as const]",
        Expected::Rejected,
    ),
    (
        "",
        "const [s, q, t = id({ [s]: 1, [q]: \"x\" })]",
        "[\"a\" as const, \"b\" as const]",
        Expected::Lowered,
    ),
    (
        "",
        "const [s, t = id({ [s]: 1 })]",
        "[\"z\"]",
        Expected::Lowered,
    ),
    (
        "",
        "const [s, t = id({ [s]: 5 })]",
        "[3]",
        Expected::Lowered,
    ),
    (
        "",
        "const [s, t = id({ [s]: 1, b: \"x\" })]",
        "[\"c\" as const]",
        Expected::Lowered,
    ),
    (
        "",
        "const [s, t = id({ [s]: 1, b: \"x\" })]",
        "[\"b\" as const]",
        Expected::Rejected,
    ),
    // (Round 2) A name another member writes, before or after it: the
    // pin's TS1117; a later spread's required property: TS2783.
    (
        "",
        "const [s, t = id({ b: 2, [s]: 1 })]",
        "[\"b\" as const]",
        Expected::Rejected,
    ),
    (
        "const src = { b: \"x\" };",
        "const [s, t = id({ [s]: 1, ...src })]",
        "[\"b\" as const]",
        Expected::Rejected,
    ),
    (
        "const src = { b: \"x\" };",
        "const [s, t = id({ [s]: 1, ...src })]",
        "[\"c\" as const]",
        Expected::Lowered,
    ),
    // An optional property of a later spread may leave the member's
    // value, which the literal's type, the spread's, does not take.
    (
        "const src: { b?: string } = {};",
        "const [s, t = id({ [s]: 1, ...src })]",
        "[\"b\" as const]",
        Expected::Rejected,
    ),
    // A getter and a setter of a name are one accessor (the getter is
    // refused for itself); two getters are a duplicate (TS1118).
    (
        "",
        "const [s, t = id({\n  get [s]() {\n    return 1;\n  },\n  set b(v: number) {},\n})]",
        "[\"b\" as const]",
        Expected::Decided,
    ),
    (
        "",
        "const [s, t = id({\n  get [s]() {\n    return 1;\n  },\n  get b() {\n    return 2;\n  },\n})]",
        "[\"b\" as const]",
        Expected::Rejected,
    ),
    (
        "const src: { b?: number } = {};",
        "const [s, t = id({ [s]: 1, ...src })]",
        "[\"b\" as const]",
        Expected::Lowered,
    ),
    (
        "",
        "const [s, t = id({ [s]() {\n  return 1;\n} })]",
        "[\"m\"]",
        Expected::Lowered,
    ),
    (
        "",
        "const [s, t = id({ b: \"x\", [s]: 1 })]",
        "[\"b\" as const]",
        Expected::Rejected,
    ),
    (
        "const src = { b: \"x\" };",
        "const [s, t = id({ ...src, [s]: 1 })]",
        "[\"b\" as const]",
        Expected::Rejected,
    ),
    (
        "",
        "const [s, t = id({ [s]: 1 })]",
        "[true]",
        Expected::Rejected,
    ),
    (
        "",
        "const [s, t = id({ [s]: 1 })]",
        "[\"a\" as string | undefined]",
        Expected::Rejected,
    ),
    (
        "",
        "const [s, t = id(class {\n  [s]() {\n    return 1;\n  }\n})]",
        "[\"m\" as const]",
        Expected::Decided,
    ),
    (
        "",
        "const [s, t = id(class {\n  m() {\n    return 0;\n  }\n  [s]() {\n    return 1;\n  }\n})]",
        "[\"m\" as const]",
        Expected::Decided,
    ),
    (
        "",
        "const [s, t = id(class {\n  static m() {\n    return 0;\n  }\n  static [s]() {\n    return 1;\n  }\n})]",
        "[\"m\" as const]",
        Expected::Decided,
    ),
    (
        "",
        "const [s, t = id(class {\n  static m() {\n    return 0;\n  }\n  [s]() {\n    return 1;\n  }\n})]",
        "[\"m\" as const]",
        Expected::Decided,
    ),
    (
        "",
        "const [s, t = id(class {\n  [s]() {\n    return 1;\n  }\n})]",
        "[true]",
        Expected::Rejected,
    ),
    // (Rounds 9, 12) A class's getter beside a setter or a getter of its
    // name: not decided (I-496, D-584; TypeScript's TS2300 of the second),
    // no STC0039, the class refused for itself.
    (
        "",
        "const [s, t = id(class {\n  get [s]() {\n    return 1;\n  }\n  set a(v: number) {}\n})]",
        "[\"a\" as const]",
        Expected::Decided,
    ),
    (
        "",
        "const [s, t = id(class {\n  get [s]() {\n    return 1;\n  }\n  get a() {\n    return 2;\n  }\n})]",
        "[\"a\" as const]",
        Expected::Decided,
    ),
];

#[test]
fn the_circular_read_at_a_computed_key_is_decided_by_typescripts_criterion() {
    // A computed key (TS2464): any key that names no property another member
    // wrote before it; a class's member of a key of a string, a number or a
    // symbol is not decided (I-496, D-584: no STC0039, the class expression
    // refused for itself), of a boolean rejected (TS2464).
    for (prelude, default, items, expected) in COMPUTED_KEYS {
        check(prelude, default, items, expected);
    }
}

#[test]
fn the_circular_read_at_a_callable_condition_is_decided_by_typescripts_criterion() {
    // A callable condition (TS2774): a function the branch it guards uses; a
    // property read off the read, by its name where the check left it
    // unresolved; an index signature's read by the signature's symbol, which a
    // mapped type's has not.
    for (prelude, default, items, expected) in [
        (
            "",
            "const [f, t = id(f ? typeof f : \"none\")]",
            "[() => 1]",
            Expected::Lowered,
        ),
        (
            "",
            "const [o, t = id(o.f ? typeof o.f : \"none\")]",
            "[{ f: () => 1 }]",
            Expected::Lowered,
        ),
        ("", "const [n, t = id(n ? 1 : 2)]", "[3]", Expected::Lowered),
        (
            "",
            "const [f, t = id(f ? 1 : 2)]",
            "[() => 1]",
            Expected::Rejected,
        ),
        (
            "",
            "const [o, t = id(o.f ? 1 : 2)]",
            "[{ f: () => 1 }]",
            Expected::Rejected,
        ),
        (
            "",
            "const [o, t = id(o.f ? typeof o.g : \"none\")]",
            "[{ f: () => 1, g: 2 }]",
            Expected::Rejected,
        ),
        (
            "const r: { [k: string]: () => number } = { k: () => 1 };",
            "const [o, t = id(o.k ? 1 : 2)]",
            "[r]",
            Expected::Rejected,
        ),
        (
            "const r: { [k: string]: () => number } = { k: () => 1 };",
            "const [o, t = id(o.k ? typeof o.k : \"none\")]",
            "[r]",
            Expected::Lowered,
        ),
        (
            "const r: Record<string, () => number> = { k: () => 1 };",
            "const [o, t = id(o.k ? 1 : 2)]",
            "[r]",
            Expected::Lowered,
        ),
    ] {
        check(prelude, default, items, expected);
    }
}

/// (Round 10's audit) A program for each guard the tables did not tell
/// apart: what the place gives with it, where the program reaches it.
const AUDITED_GUARDS: [(&str, &str, &str, Expected); 40] = [
    // `is_deleted` through parentheses: a read-only property's `delete`
    // (TS2704), the chain's end not taken at the access.
    (
        "const w: { readonly a?: number; [k: string]: number | undefined } = { a: 1 };",
        "const [s, t = id(delete (w[s]))]",
        "[\"a\" as const]",
        Expected::Rejected,
    ),
    // A property's update target: TypeScript types the property's read
    // `any` from the circular read, row `any-ban`'s STC0065 there (PRF-015),
    // never lowered, a read-only one (TS2540) neither.
    (
        "",
        "const [o, t = id(o.a++)]",
        "[{ a: 0 }]",
        Expected::Banned,
    ),
    (
        "",
        "const [o, t = id(o.a++)]",
        "[{ a: 0 } as { readonly a: number }]",
        Expected::Banned,
    ),
    // A compound assignment's right operand: not decided (I-496).
    (
        "let n = 1;",
        "const [s, t = id((n -= s))]",
        "[2]",
        Expected::Refused("I-496, owner INT-104"),
    ),
    // A compound result that does not fit the target (TS2322).
    (
        "const w: { a: number; [k: string]: number | string } = { a: 1 };",
        "const [s, t = id((w[s] += \"y\"))]",
        "[\"a\" as const]",
        Expected::Rejected,
    ),
    // A union key, one of its members past the tuple (TS2493).
    (
        "const tup: [number, string] = [7, \"x\"];",
        "const [s, t = id<unknown>(tup[s])]",
        "[0 as 0 | 2]",
        Expected::Rejected,
    ),
    // A tuple of a rest element has an element past its fixed ones (the
    // tuple type refused for itself).
    (
        "const r: [number, ...string[]] = [1, \"a\"];",
        "const [s, t = id(r[s])]",
        "[5 as const]",
        Expected::Decided,
    ),
    // Callable conditions: `f!` is no name or property read; `f ? f : 0`
    // tests the body's children, not the body; another receiver's member
    // of the name is no use; chains of two properties, an index
    // signature's among them; parentheses around the condition; a value
    // that may be falsy.
    (
        "",
        "const [f, t = id(f! ? 1 : 2)]",
        "[() => 1]",
        Expected::Lowered,
    ),
    (
        "",
        "const [f, t = id(f ? f : 0)]",
        "[() => 1]",
        Expected::Rejected,
    ),
    (
        "const other = { f: () => 2 };",
        "const [o, t = id(o.f ? typeof other.f : \"none\")]",
        "[other]",
        Expected::Rejected,
    ),
    (
        "",
        "const [s, t = id(s.a.f ? typeof s.a.f : \"none\")]",
        "[{ a: { f: () => 1 } }]",
        Expected::Lowered,
    ),
    (
        "",
        "const [s, t = id(s.a.f ? typeof s.a.g : \"none\")]",
        "[{ a: { f: () => 1, g: 2 } }]",
        Expected::Rejected,
    ),
    (
        "const r: { [k: string]: () => number } = { k: () => 1 };",
        "const [s, t = id(s.a.k ? typeof s.a.k : \"none\")]",
        "[{ a: r }]",
        Expected::Lowered,
    ),
    (
        "const r: { [k: string]: () => number } = { k: () => 1 };",
        "const [s, t = id(s.a.k ? 1 : 2)]",
        "[{ a: r }]",
        Expected::Rejected,
    ),
    (
        "",
        "const [f, t = id((f) ? 1 : 2)]",
        "[() => 1]",
        Expected::Rejected,
    ),
    (
        "",
        "const [f, t = id(f ? 1 : 2)]",
        "[\"\" as \"\" & (() => number)]",
        Expected::Decided,
    ),
    // Spreads: an argument before the spread is not moved; a lone spread
    // of a string into a rest of an array; a literal kept at a literal
    // element; an argument moved from a fixed parameter into a rest of
    // another type (TS2345); a tuple of a rest element past the
    // parameters (TS2556); an array into optional parameters.
    (
        "function f(a: number, b?: string, c?: string): number {\n  return a;\n}",
        "const [s, t = id(f(1, ...s))]",
        "[[\"x\", \"y\"] as [string, string]]",
        Expected::Lowered,
    ),
    (
        "function u(...r: [string] | string[]): number {\n  return r.length;\n}",
        "const [s, t = id(u(...s))]",
        "[\"ab\"]",
        Expected::Lowered,
    ),
    (
        "function u(...r: [\"a\", 1] | [number]): number {\n  return r.length;\n}",
        "const [s, t = id(u(...s))]",
        "[[\"a\", 1] as const]",
        Expected::Lowered,
    ),
    (
        "function f(a?: number, b?: number, ...r: string[]): number {\n  return 0;\n}",
        "const [s, t = id(f(...s, 2))]",
        "[[1, 1] as [number, number]]",
        Expected::Rejected,
    ),
    (
        "function pair(a?: number, b?: number): number {\n  return 0;\n}",
        "const [s, t = id(pair(...s))]",
        "[[1, 2] as [number, number, ...number[]]]",
        Expected::Rejected,
    ),
    (
        "function pair(a?: number, b?: number): number {\n  return 0;\n}",
        "const [s, t = id(pair(...s))]",
        "[[1, 2]]",
        Expected::Lowered,
    ),
    // (Rounds 10, 12) A class's parameter property of the name, a property
    // declaration of an inherited name, a method of it: not decided
    // (I-496, D-584; TypeScript's TS2300, TS2416), no STC0039.
    (
        "",
        "const [s, t = id(class {\n  constructor(public a: () => number) {}\n  [s]() {\n    return 1;\n  }\n})]",
        "[\"a\" as const]",
        Expected::Decided,
    ),
    (
        "class B {\n  a: number = 1;\n}",
        "const [s, t = id(class extends B {\n  [s] = \"x\";\n})]",
        "[\"a\" as const]",
        Expected::Decided,
    ),
    (
        "class B {\n  a: number = 1;\n}",
        "const [s, t = id(class extends B {\n  [s](): string {\n    return \"x\";\n  }\n})]",
        "[\"a\" as const]",
        Expected::Decided,
    ),
    // (Round 11) A spread the check recorded as a tuple of more elements
    // than its tuple at the resolved key moves the later arguments back
    // (TS2345), of one own argument and of two; and leaves fewer than the
    // required ones (TS2554).
    (
        "function f(a?: number, b?: number, ...r: (string | undefined)[]): number {\n  return 0;\n}\nconst o: { a: [number]; [k: string]: [number, number?, string?] } = { a: [1] };",
        "const [s, t = id(f(...o[s], \"x\"))]",
        "[\"a\" as const]",
        Expected::Rejected,
    ),
    (
        "function f(a?: number, b?: number, c?: number, ...r: (string | undefined)[]): number {\n  return 0;\n}\nconst o: { a: [number, number]; [k: string]: [number, number, number?, string?] } = { a: [1, 2] };",
        "const [s, t = id(f(...o[s], \"x\"))]",
        "[\"a\" as const]",
        Expected::Rejected,
    ),
    (
        "function f(a: number, b: unknown): number {\n  return a;\n}\nconst o: { a: [number]; [k: string]: [number, unknown?] } = { a: [1] };",
        "const [s, t = id(f(...o[s]))]",
        "[\"a\" as const]",
        Expected::Rejected,
    ),
    // (Round 12) A required parameter past the arguments that takes
    // `void` (as a type argument, TypeScript's: a union written with `void`
    // is STC0064's, PRF-022); arguments moved into a rest of a union of
    // tuples after fixed parameters (TS2345 at the resolved key). (The
    // index signature is read-only: a mutable one relates `a`'s `[number]`
    // invariantly, row `array-invariance`, O-20, PRF-020.)
    (
        "type Or<T> = number | T;\nfunction f(a: number, b: Or<void>): number {\n  return a;\n}\nconst o: { a: [number]; [k: string]: readonly [number, Or<void>?] } = { a: [1] };",
        "const [s, t = id(f(...o[s]))]",
        "[\"a\" as const]",
        Expected::Lowered,
    ),
    (
        "function f(a?: number, b?: number, ...r: [string] | [string, string]): number {\n  return 0;\n}\ntype O = { a: [number, number] } & { [k: string]: [number] };\nfunction mk(): O {\n  return { a: [1, 2] } as never;\n}\nconst o = mk();",
        "const [s, t = id(f(...o[s], 5, \"y\"))]",
        "[\"a\"] as [\"a\"]",
        Expected::Rejected,
    ),
    // A call of a callee of `any` (another circular read), resolved
    // untyped: a place of `any`, no STC0039.
    (
        "function sum(...a: number[]): number {\n  return 0;\n}",
        "const [q, s, t = id(q(...s))]",
        "[sum, [1, 2]] as [typeof sum, number[]]",
        Expected::Decided,
    ),
    // (Round 13) A computed key of a binding pattern: not decided (I-496);
    // a `delete` of the read itself: the pin's TS1102 and TS2703.
    (
        "const o: Record<string, number> = { a: 1 };",
        "const [s, { [s]: q } = o]",
        "[\"a\"]",
        Expected::Refused("I-496, owner INT-104"),
    ),
    ("", "let [s, t = id(delete s)]", "[1]", Expected::Decided),
    // A callee declared to return `any` is decided by its parameters
    // (TS2345); an unresolved one is the pin's error, no STC0039.
    (
        "function j(...a: number[]): any {\n  return 1;\n}",
        "const [s, t = id(j(...s))]",
        "[[\"x\"]]",
        Expected::Rejected,
    ),
    (
        "",
        "const [s, t = id(nope(...s))]",
        "[[1]]",
        Expected::Decided,
    ),
    // (Rounds 11, 12) An override of another kind: not decided (I-496,
    // D-584; TypeScript's TS2425, TS2424, TS2423, TS2611), no STC0039.
    (
        "class B {\n  a: () => number = () => 1;\n}",
        "const [s, t = id(class extends B {\n  [s]() {\n    return 1;\n  }\n})]",
        "[\"a\" as const]",
        Expected::Decided,
    ),
    (
        "class B {\n  get a(): number {\n    return 1;\n  }\n}",
        "const [s, t = id(class extends B {\n  [s](): number {\n    return 1;\n  }\n})]",
        "[\"a\" as const]",
        Expected::Decided,
    ),
    (
        "class B {\n  a(): number {\n    return 1;\n  }\n}",
        "const [s, t = id(class extends B {\n  get [s](): number {\n    return 1;\n  }\n})]",
        "[\"a\" as const]",
        Expected::Decided,
    ),
    (
        "class B {\n  a: number = 1;\n}",
        "const [s, t = id(class extends B {\n  get [s](): number {\n    return 1;\n  }\n})]",
        "[\"a\" as const]",
        Expected::Decided,
    ),
    // A `delete` of a property of `never`: decided (the lowering's own
    // refusal of a required property's `delete`).
    (
        "",
        "const [o, t = id(delete o.k)]",
        "[{} as { k: never }]",
        Expected::Decided,
    ),
];

#[test]
fn the_guards_the_audit_found_untold_are_told_apart() {
    for (prelude, default, items, expected) in AUDITED_GUARDS {
        check(prelude, default, items, expected);
    }
    // The views: a key-only parameter of `Pick` beside a literal key, a
    // `keyof` of a type parameter in the arguments, a utility over an
    // intersection with another utility (TypeScript's read of it).
    for source in [
        "interface P { a: number; b: string }\nfunction f<K extends keyof P>(o: Pick<P, K | \"a\">): number { return o.a; }",
        "function f<T extends { a: string }>(o: Partial<Record<keyof T, number>>): number { return o.a ?? 0; }",
        "function f<T extends { w?: number }>(o: Readonly<Required<T> & { t: number }>): number | undefined { return o.w; }",
    ] {
        lowered(&format!("{source}\nfunction main(): void {{}}\n"));
    }
    // (Rounds 13, 14) A write by a key through a union view: by name, the
    // key held with the receiver; by the view's field or a tuple's index,
    // unheld; each lowers, no internal failure (I-507). A write through a
    // union is row `union-member-write`'s error since PRF-021 (D-935): the
    // program lowers beside it (D-235); `Partial<T>` of a `T` bounded by a
    // union of tuples is a union at its apparent type, so its write is the
    // row's too, and its key `k` no numeric literal of a tuple, row
    // `generic-limits`' error at each access (PRF-021, D-935).
    for (source, writes, keys) in [
        (
            "function f<T extends { a: number; b: string }, U extends { a: number }>(o: Omit<T, \"b\"> | Partial<U>, k: \"a\"): number {\n  o[k] = 4;\n  return o[k] ?? 0;\n}",
            &["o[k]"][..],
            &[][..],
        ),
        (
            "function f<T extends { a: number }, U extends { a: number }>(o: Partial<T> | Partial<U>, k: \"a\"): number {\n  o[k] = 7;\n  o[k] += 3;\n  return o[k] ?? 0;\n}",
            &["o[k]", "o[k]"][..],
            &[][..],
        ),
        (
            "function f<T extends { a: number; b: string }, U extends { a: number }>(o: Omit<T, \"b\"> | Required<U>, k: \"a\"): number {\n  o[k] += 3;\n  return o[k];\n}",
            &["o[k]"][..],
            &[][..],
        ),
        (
            "function f<T extends [number, string] | [number]>(o: Partial<T>, k: 0): number {\n  o[k] = 5;\n  return o[k] ?? 0;\n}",
            &["o[k]"][..],
            &["k", "k"][..],
        ),
    ] {
        let source = format!("{source}\nfunction main(): void {{}}\n");
        let (_, others) = common::typecheck_writing_through_unions(&source, FILE, writes);
        let (tuple_keys, others): (Vec<_>, Vec<_>) = others.into_iter().partition(|diagnostic| {
            diagnostic.message.ends_with(
                "this language profile reads a tuple's element only by a numeric literal.",
            )
        });
        let at: Vec<&str> = tuple_keys
            .iter()
            .map(|diagnostic| {
                let start = usize::try_from(diagnostic.span.start).unwrap();
                let end = usize::try_from(diagnostic.span.end).unwrap();
                &source[start..end]
            })
            .collect();
        assert_eq!(at, keys, "{source}");
        assert!(others.is_empty(), "{source}\n{others:#?}");
    }
    // (Round 11) An element of a utility whose view is a union of a tuple
    // and an object: the tuple told from the object by `Array.isArray`,
    // as the same read of the union's value is (refused until INT-120;
    // parity script 834 runs it).
    lowered(
        "function f<T extends [number, string] | { 0: number }>(o: Readonly<T>): number { return o[0]; }\nfunction main(): void {}\n",
    );
}

#[test]
fn the_circular_read_at_an_update_or_a_delete_is_decided_by_typescripts_criterion() {
    // An update (a number's operand, `checkArithmeticOperandType`) and a
    // `delete` (an optional property that is not read-only, TS2790, TS2704; an
    // index signature's element takes it, the lowering's own `delete` refusal
    // for itself).
    for (prelude, default, items, expected) in [
        ("", "let [s, t = id(s++)]", "[1]", Expected::Lowered),
        ("", "let [s, t = id(++s)]", "[1]", Expected::Lowered),
        ("", "let [s, t = id(s++)]", "[1n]", Expected::Rejected),
        ("", "let [s, t = id(--s)]", "[1n]", Expected::Rejected),
        (
            "",
            "const [o, t = id(delete o.k)]",
            "[{ k: 1 } as { k?: number }]",
            Expected::Lowered,
        ),
        (
            "",
            "const [o, t = id(delete (o.k))]",
            "[{ k: 1 } as { k?: number }]",
            Expected::Lowered,
        ),
        (
            "",
            "const [o, t = id(delete o.k)]",
            "[{ k: 1 }]",
            Expected::Rejected,
        ),
        (
            "",
            "const [o, t = id(delete o.k)]",
            "[{ k: 1 } as { readonly k?: number }]",
            Expected::Rejected,
        ),
        (
            "const r: Record<string, number> = {};",
            "const [s, t = id(delete r[s])]",
            "[\"a\"]",
            Expected::Decided,
        ),
        // (Round 10) A property of `unknown` takes it, optional or not
        // (`checkDeleteExpressionMustBeOptional`; `never` among the audit's
        // rows).
        (
            "",
            "const [o, t = id(delete o.k)]",
            "[{ k: 1 } as { k: unknown }]",
            Expected::Decided,
        ),
    ] {
        check(prelude, default, items, expected);
    }
}

#[test]
fn a_member_of_a_utility_type_over_a_type_parameter_is_read_through_a_view_the_checker_relates() {
    // (I-462) `Required<T>` of an optional property's bound read as `T`'s
    // at the bound (by name, by a literal key, in a pattern, a method, over
    // a union bound, over `Partial`), `Pick<T, K | "a">` by the keys
    // TypeScript knows it has, a union of utilities and of a type parameter,
    // a union with `undefined`, bounds that mix an object with an array or a
    // string, nesting past eight aliases, utilities over an alias that is
    // no utility; (I-480) an object rest of a utility in an intersection.
    let nested = {
        let mut ty = String::from("T");
        for _ in 0..12 {
            ty = format!("Readonly<{ty}>");
        }
        format!(
            "function f<T extends {{ w: number }}>(o: Partial<{ty}>): number {{ return o.w ?? 0; }}"
        )
    };
    for source in [
        "interface R { w?: number; s: string }\nfunction f<T extends R>(o: Required<T>): number | undefined { return o.w; }".to_string(),
        "interface R { w?: number; s: string }\nfunction f<T extends R>(o: Required<T>): number | undefined { return o[\"w\"]; }".to_string(),
        "interface R { w?: number; s: string }\nfunction f<T extends R>(o: Required<T>, k: \"w\"): number | undefined { return o[k]; }".to_string(),
        "interface R { w?: number; s: string }\nfunction f<T extends R>(o: Required<T>): number { const { w } = o; return w ?? 9; }".to_string(),
        "interface R { w?: number; s: string; f?: () => number }\nfunction f<T extends R>(o: Required<T>): number { const g = o.f; return g === undefined ? 0 : g(); }".to_string(),
        "interface A { k: \"a\"; w?: number }\ninterface B { k: \"b\"; w?: string }\nfunction f<T extends A | B>(o: Required<T>): string { return String(o.w) + o.k; }".to_string(),
        "interface R { w?: number; s: string }\nfunction f<T extends R>(o: Required<Partial<T>>): string | undefined { return o.s; }".to_string(),
        "interface R { w?: number; s: string }\nfunction f<T extends R>(o: Required<T> | undefined): number | undefined { return o?.w; }".to_string(),
        "interface P { a: number; b: string }\nfunction f<T extends P, K extends \"b\">(o: Pick<T, K | \"a\">): number { return o.a; }".to_string(),
        "interface P { a: number; b: string }\nfunction f<T extends P>(o: Pick<T, keyof P>): number { return o.a; }".to_string(),
        "interface P { a: number; b: string }\nfunction f<T extends P, K extends \"a\">(o: Pick<T, K>, k: K): number { return o[k]; }".to_string(),
        "interface V { v: string; w: number }\nfunction f<T extends V, U extends { w: number }>(o: Omit<T, \"v\"> | Partial<U>): number { return o.w ?? 0; }".to_string(),
        "class P { v = 1; w = 2; }\nfunction f<T extends P, U extends { w: number }>(o: Omit<T, \"v\"> | Partial<U>): number { return o.w ?? 0; }".to_string(),
        "interface V { v: string; w: number }\nfunction f<T extends V, U extends V>(o: T | Partial<U>): number { return o.w ?? -1; }".to_string(),
        "function f<T extends { w: number } | string>(o: Partial<Exclude<T, string>> | Readonly<{ w: number }>): number { return o.w ?? 0; }".to_string(),
        "function f<T extends { length: number } | number[]>(o: Readonly<T>): number { return o.length; }".to_string(),
        "function f<T extends { length: number } | string>(o: Readonly<T>): number { return o.length; }".to_string(),
        "function f<T extends { length: number } | number[]>(o: Partial<T>): number { return o.length ?? 0; }".to_string(),
        "function f<T extends { w: number } | string>(o: Partial<Exclude<T, string>>): number { return o.w ?? 0; }".to_string(),
        "type M<T> = { [K in keyof T]: T[K] };\nfunction f<T extends { w: number }>(o: Partial<M<T>>): number { return o.w ?? 0; }".to_string(),
        "function f<T extends object>(o: Readonly<T> & { t: number; u: number }): number { const { t, ...r } = o; return t + r.u; }".to_string(),
        "interface V { v: string; w: number }\nfunction f<T extends V>(o: Readonly<T> & { t: number }): number { const { t, v, ...r } = o; return t + r.w; }".to_string(),
        "function f<T extends { a: string; b: string }, U extends { b: string; c: string }>(o: Pick<T | U, keyof (T | U)>): string { return o.b; }".to_string(),
        "function f<T extends { a: string; b: string }, U extends { b: string; c: string }>(o: Pick<T & U, keyof (T & U)>): string { return o.a + o.c; }".to_string(),
        "function f<T extends { a: string }, U extends { a: string }>(o: Partial<T | U>): string { return o.a ?? \"-\"; }".to_string(),
        nested,
    ] {
        lowered(&format!("{source}\nfunction main(): void {{}}\n"));
    }
}

#[test]
fn a_utility_view_reads_required_as_its_argument_and_picks_by_the_known_keys_only() {
    // `Pick<T, K | "a">` has `a` alone: `b`, a key only the type parameter
    // may give, is no member (TypeScript's TS2339); `Omit<T, K>` of a key
    // of a type parameter has none (TS2339). No view makes them members.
    for source in [
        "interface P { a: number; b: string }\nfunction f<T extends P, K extends \"b\">(o: Pick<T, K | \"a\">): string { return o.b; }",
        "interface P { a: number; b: string }\nfunction f<T extends P, K extends \"b\">(o: Omit<T, K>): number { return o.a; }",
    ] {
        let source = format!("{source}\nfunction main(): void {{}}\n");
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert!(
            diagnostics[0].message.starts_with("Property "),
            "{source}\n{diagnostics:#?}"
        );
    }
}

#[test]
fn a_union_of_a_utility_and_a_mapped_type_of_the_script_is_read_through_their_views() {
    // A member of no base constraint, a mapped type of the script: viewed
    // as its instance at the bound, as the utility is (I-497, INT-100).
    let source = "type M<T> = { [K in keyof T]: T[K] };\nfunction f<T extends { w: number }>(o: Partial<T> | M<T>): number { return o.w ?? 0; }\nfunction main(): void {}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn a_utility_view_past_the_contracts_depth_is_the_types_refusal() {
    // Utilities nested as deep as the checker instantiates are viewed; a
    // type the contract cannot hold that deep is the type's own refusal,
    // never an internal failure.
    let nested = |depth: usize| {
        let mut ty = String::from("T");
        for _ in 0..depth {
            ty = format!("Readonly<{ty}>");
        }
        format!(
            "function f<T extends {{ w?: number }}>(o: Required<{ty}>): number | undefined {{ return o.w; }}\nfunction main(): void {{}}\n"
        )
    };
    lowered(&nested(90));
    let (_, diagnostics) = typecheck_to_typed_ast(&nested(110), FILE);
    assert!(!diagnostics.is_empty());
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| !diagnostic.message.contains("internal compiler failure")),
        "{diagnostics:#?}"
    );
}

#[test]
fn the_places_of_circular_spreads_and_conditions_are_found_in_linear_time() {
    // Many calls of a spread each, many conditions each with its own body:
    // four times the source costs about four times the time, not sixteen.
    let source = |count: usize| {
        let mut source = String::from(ID);
        source.push_str("function count(...xs: string[]): number {\n  return xs.length;\n}\n");
        for index in 0..count {
            writeln!(
                source,
                "const [s{index}, t{index} = id(count(...s{index}))] = id([[\"a\"]]);\nconst [f{index}, u{index} = id(f{index} ? typeof f{index} : \"n\")] = id([() => 1]);"
            )
            .unwrap();
        }
        source.push_str("function main(): void {}\n");
        source
    };
    let time = |count: usize| {
        let source = source(count);
        let started = Instant::now();
        lowered(&source);
        started.elapsed()
    };
    let small = time(250);
    let large = time(1000);
    assert!(
        large < small.saturating_mul(10).max(Duration::from_millis(500)),
        "{small:?} then {large:?}"
    );
}

#[test]
fn a_call_of_many_spreads_of_circular_reads_is_decided_in_linear_time() {
    // The call's arguments are made once for all its spreads, and a tuple's
    // shift re-checks no later argument past the parameters before the
    // rest: four times the spreads cost about four times the time.
    let source = |count: usize, items: &str| {
        let mut spreads = String::new();
        for _ in 0..count {
            spreads.push_str("...s, ");
        }
        format!(
            "{ID}function count(...xs: number[]): number {{\n  return xs.length;\n}}\nconst [s, t = id(count({spreads}))] = id([{items}]);\nfunction main(): void {{}}\n"
        )
    };
    for items in ["[1, 2]", "[1, 2] as [number, number]"] {
        let time = |count: usize| {
            let source = source(count, items);
            let started = Instant::now();
            lowered(&source);
            started.elapsed()
        };
        let small = time(1_000);
        let large = time(4_000);
        assert!(
            large < small.saturating_mul(10).max(Duration::from_millis(500)),
            "{items}: {small:?} then {large:?}"
        );
    }
}

#[test]
fn the_forms_lower_in_programs_with_errors_with_the_checkers_diagnostic_alone() {
    // (INT-026) The parity scripts of the row, each beside an error of the
    // checker's: that error alone, none of the lowering's own.
    for script in [
        include_str!(
            "../../submilli-tsc-contract-parity/tests/lowering/796_circular_read_places.ts"
        ),
        include_str!("../../submilli-tsc-contract-parity/tests/lowering/797_utility_views.ts"),
    ] {
        lowered(script);
        let source = format!("const unrelated: number = \"x\";\n{script}");
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
        assert_eq!(
            diagnostics[0].message,
            "Type 'string' is not assignable to type 'number'."
        );
    }
}

#[test]
fn a_pick_by_a_key_of_a_type_parameter_is_viewed_by_the_keys_typescript_knows() {
    // (Round 1) `K` of `Pick<T, K | "a">`, bounded by `keyof T` or by
    // `keyof T & string`, is no view's to instantiate at its bound (every
    // key, or a string index signature): the view is `Pick<P, "a">`, of
    // `a` alone, as TypeScript reads the members by the lower bound.
    for source in [
        "interface P { a: number; b: string }\nfunction f<T extends P, K extends keyof T>(p: Pick<T, K | \"a\">): number { return p.a; }",
        "interface P { a: number; b: string }\nfunction f<T extends P, K extends keyof T & string>(p: Pick<T, K | \"a\">): number { return p.a; }",
        "interface P { a: number; b: string }\nfunction f<T extends P, K extends \"b\">(p: Pick<T, K | \"a\">): number { return p.a; }",
        "interface P { a: number; b: string }\nfunction f<T extends P, K extends keyof T>(o: Pick<T, K | \"a\">): number { const { a } = o; return a; }",
    ] {
        let source = format!("{source}\nfunction main(): void {{}}\n");
        let views = utility_views(&source);
        assert!(!views.is_empty(), "{source}");
        for view in views {
            assert_eq!(field_names(&view), vec!["a".to_string()], "{source}");
        }
    }
    // `Partial<Pick<T, K | "a">>`: the same view, made partial.
    lowered(
        "interface P { a: number; b: string }\nfunction f<T extends P, K extends keyof T>(p: Partial<Pick<T, K | \"a\">>): number { return p.a ?? 0; }\nfunction main(): void {}\n",
    );
    // `Required<T>` is viewed as `T`'s bound, the interface `R` itself,
    // whose `w` is optional, as TypeScript's `T["w"]` may be `undefined`.
    let views = utility_views(
        "interface R { w?: number; s: string }\nfunction f<T extends R>(o: Required<T>): number | undefined { return o.w; }\nfunction main(): void {}\n",
    );
    assert!(
        !views.is_empty()
            && views
                .iter()
                .all(|view| matches!(view, Type::InterfaceRef { mangled, .. }
                if mangled.as_str().ends_with("#R"))),
        "{views:#?}"
    );
}

/// The programs of `a_rejection_names_why_…` and their reasons.
const REASONS: [(&str, &str, &str, &str); 10] = [
    (
        "",
        "const [s, t = id({ b: 2, [s]: 1 })]",
        "[\"b\" as const]",
        "the value names a member its object or class already declares",
    ),
    (
        "const w: { readonly a: number; [k: string]: number } = { a: 1 };",
        "const [s, t = id((w[s] = 2))]",
        "[\"a\" as const]",
        "the value names a read-only property it writes or deletes",
    ),
    (
        "",
        "const [o, t = id(delete o.k)]",
        "[{ k: 1 } as { readonly k?: number }]",
        "the value names a read-only property it writes or deletes",
    ),
    (
        "",
        "const [o, t = id(delete o.k)]",
        "[{ k: 1 }]",
        "the value names a property `delete` removes that is not optional",
    ),
    (
        "const tup: [number, string] = [7, \"x\"];",
        "const [s, t = id(tup[s])]",
        "[2 as const]",
        "the value is an index its tuple has no element at",
    ),
    (
        "",
        "const [s, t = id(s ? 1 : 2)]",
        "[undefined as void]",
        "the value is `void`, which a condition does not test",
    ),
    (
        "",
        "const [s, t = id(!s)]",
        "[undefined as void]",
        "the value is `void`, which a condition does not test",
    ),
    (
        "",
        "const [s, t = id(s * 2)]",
        "[\"x\"]",
        "the value reaches a place of another type",
    ),
    (
        "",
        "const [f, t = id(f ? 1 : 2)]",
        "[() => 1]",
        "the value is a function its condition tests and its branch does not use",
    ),
    (
        "",
        "const [f, t = id(f ? (() => {\n  const g = { f };\n  return 2;\n})() : 0)]",
        "[() => 1]",
        "the value is a function its condition tests and its branch does not use",
    ),
];

#[test]
fn a_rejection_names_why_the_place_does_not_take_the_resolved_type() {
    // (Round 1) STC0039's text by its reason: a place of another type, a
    // function a condition tests and its branch does not use (TS2774);
    // (round 2) a duplicate of an object literal's, a read-only property
    // written or deleted, a required one deleted, a tuple's missing
    // element, `void` tested.
    let cases = REASONS;
    for (prelude, default, items, reason) in cases {
        let source = program(prelude, default, items);
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.message.contains(CIRCULAR)
                    && diagnostic.message.ends_with(reason)),
            "{source}\n{diagnostics:#?}"
        );
    }
    // An inherited name the member overrides of a type it takes: decided
    // (the class expression is refused for itself).
    for (prelude, items) in [
        (
            "class B {\n  m(): number {\n    return 1;\n  }\n}\nconst [c, k = id(class extends B {\n  [c](): number {\n    return 2;\n  }\n})]",
            "[\"m\" as const]",
        ),
        (
            "const [c, k = id(class {\n  [c](): string {\n    return \"x\";\n  }\n})]",
            "[\"toString\" as const]",
        ),
    ] {
        let (defaulted, default) = prelude
            .rsplit_once("\nconst ")
            .map_or(("", prelude), |(before, after)| (before, after));
        let default = if defaulted.is_empty() {
            default.to_string()
        } else {
            format!("const {default}")
        };
        check(defaulted, &default, items, Expected::Decided);
    }
}

#[test]
fn an_element_the_check_typed_any_is_a_place_of_any() {
    // (Round 1) A generic receiver's element written by an update, which
    // the pin rejects with the read `any` too (TS7053, TS2862): the error
    // alone, never an internal failure.
    for (source, code) in [
        (
            "function g<T extends { a: number }>(o: T): unknown {\n  const [s, t = id(o[s]++)] = id([\"a\" as const]);\n  return t;\n}",
            "Element implicitly has an 'any' type",
        ),
        (
            "function g<T extends { [k: string]: number }>(o: T): unknown {\n  const [s, t = id(o[s]++)] = id([\"a\"]);\n  return t;\n}",
            "is generic and can only be indexed for reading",
        ),
        (
            "function g<T extends { [k: string]: number }>(o: T): unknown {\n  const [s, t = id(--o[s])] = id([\"a\"]);\n  return t;\n}",
            "is generic and can only be indexed for reading",
        ),
    ] {
        let source = format!("{ID}{source}\nfunction main(): void {{}}\n");
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert_eq!(diagnostics.len(), 1, "{source}\n{diagnostics:#?}");
        assert!(diagnostics[0].message.contains(code), "{diagnostics:#?}");
    }
    // An array-bounded receiver's element written so lowers.
    lowered(&format!(
        "{ID}function g<T extends number[]>(o: T): unknown {{\n  const [s, t = id(o[s]++)] = id([0]);\n  return t;\n}}\nfunction main(): void {{}}\n"
    ));
}

#[test]
fn a_utility_of_aliases_applied_twice_at_each_level_is_decided_in_bounded_time() {
    // (Round 1) An alias applied twice in each of many nested aliases: the
    // views' questions cost as the application written out as a tree, so
    // past a bound there is no view (I-498, owner HRD-002), in bounded
    // time; below it the member is read.
    let chain = |levels: usize| {
        let mut source = String::from("type L0<T> = Readonly<T> & Partial<T>;\n");
        for level in 1..=levels {
            writeln!(
                source,
                "type L{level}<T> = Readonly<L{previous}<T>> & Partial<L{previous}<T>>;",
                previous = level - 1
            )
            .unwrap();
        }
        writeln!(
            source,
            "function f<T extends {{ w?: number }}>(o: Required<L{levels}<T>>): number | undefined {{ return o.w; }}\nfunction main(): void {{}}"
        )
        .unwrap();
        source
    };
    lowered(&chain(4));
    let started = Instant::now();
    let (_, diagnostics) = typecheck_to_typed_ast(&chain(20), FILE);
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(diagnostics.len(), 1, "{diagnostics:#?}");
    assert!(
        diagnostics[0].notes[0].1.contains("I-498, owner HRD-002"),
        "{diagnostics:#?}"
    );
}

#[test]
fn spreads_of_tuples_moving_the_later_arguments_are_decided_in_linear_time() {
    // (Round 1) Tuple spreads that move every later argument, of a
    // signature of many optional parameters and of a rest of a union of
    // tuples: the moved arguments are checked once per call and shift; a
    // rest of no array type past its bound of arguments is not decided
    // (I-496). Four times the spreads cost about four times the time.
    let many = |count: usize| {
        let mut parameters = String::new();
        for index in 0..count.saturating_mul(2) {
            write!(parameters, "p{index}?: number, ").unwrap();
        }
        let mut spreads = String::new();
        for _ in 0..count {
            spreads.push_str("...s, ");
        }
        format!(
            "{ID}function f({parameters}): number {{\n  return 0;\n}}\nconst [s, t = id(f({spreads}))] = id([[1, 2] as [number, number]]);\nfunction main(): void {{}}\n"
        )
    };
    let union = |count: usize| {
        let mut spreads = String::new();
        for _ in 0..count {
            spreads.push_str("...s, ");
        }
        format!(
            "{ID}function u(...r: [number] | number[]): number {{\n  return r.length;\n}}\nconst [s, t = id(u({spreads}))] = id([[1, 2] as [number, number]]);\nfunction main(): void {{}}\n"
        )
    };
    for source in [&many as &dyn Fn(usize) -> String, &union] {
        let time = |count: usize| {
            let source = source(count);
            let started = Instant::now();
            let _ = typecheck_to_typed_ast(&source, FILE);
            started.elapsed()
        };
        let small = time(500);
        let large = time(2_000);
        assert!(
            large < small.saturating_mul(10).max(Duration::from_millis(500)),
            "{small:?} then {large:?}"
        );
    }
    lowered(&union(4));
}

#[test]
fn a_rest_of_no_array_type_takes_its_bounded_arguments_and_refuses_more() {
    // (Round 2) The spread among at most 256 arguments of a rest of a
    // union of tuples is decided; past them it is not (I-496): refused,
    // never rejected by the rule.
    let source = |count: usize| {
        let mut spreads = String::new();
        for _ in 0..count {
            spreads.push_str("...s, ");
        }
        format!(
            "{ID}function u(...r: [number] | number[]): number {{\n  return r.length;\n}}\nconst [s, t = id(u({spreads}))] = id([[1, 2] as [number, number]]);\nfunction main(): void {{}}\n"
        )
    };
    // (The read's own spread makes two arguments, every other one, of the
    // read `any` as the check recorded it, one: 255 spreads make 256.)
    lowered(&source(255));
    let (_, diagnostics) = typecheck_to_typed_ast(&source(256), FILE);
    assert!(!diagnostics.is_empty());
    // (Past the bound, a read's place is decided by what was asked before
    // it: the read's own refusal of its `any`, which the spread's route
    // asks before the read, I-496, or a read whose place it finds `any`,
    // row `any-ban`'s error, PRF-015; never STC0039.)
    assert!(
        diagnostics.iter().all(|diagnostic| diagnostic
            .message
            .starts_with("this compiler cannot lower")
            || diagnostic
                .message
                .contains("'any' is excluded from this language profile")),
        "{diagnostics:#?}"
    );
}

#[test]
fn the_arguments_of_many_circular_reads_are_found_by_position() {
    // (Round 2) Each read finds its argument (a spread's, a plain one's) by
    // position, in logarithmic time: four times the arguments cost about
    // four times the time.
    let source = |count: usize, spread: bool| {
        let mut arguments = String::new();
        for _ in 0..count {
            arguments.push_str(if spread { "...s, " } else { "s, " });
        }
        let items = if spread { "[1, 2]" } else { "1" };
        format!(
            "{ID}function count(...xs: number[]): number {{\n  return xs.length;\n}}\nconst [s, t = id(count({arguments}))] = id([{items}]);\nfunction main(): void {{}}\n"
        )
    };
    for spread in [true, false] {
        let time = |count: usize| {
            let source = source(count, spread);
            let started = Instant::now();
            lowered(&source);
            started.elapsed()
        };
        let small = time(4_000);
        let large = time(16_000);
        assert!(large < small.saturating_mul(8), "{small:?} then {large:?}");
    }
}

#[test]
fn spreads_of_tuples_of_many_lengths_beside_long_spreads_are_decided_in_bounded_work() {
    // (Round 3) Spreads of circular reads of tuples of as many lengths as
    // there are spreads (each a shift of its own) beside spreads of a long
    // tuple: each shift asks of the parameters before the rest alone, so
    // the work stays near the call's, not its length times the shifts.
    let source = |shifts: usize| {
        let mut source = String::from(ID);
        source.push_str("type P0 = [number];\n");
        for level in 1..=10 {
            writeln!(
                source,
                "type P{level} = [...P{previous}, ...P{previous}];",
                previous = level - 1
            )
            .unwrap();
        }
        source.push_str("function f(...xs: number[]): number {\n  return xs.length;\n}\n");
        let mut tuples = String::new();
        let mut names = String::new();
        let mut spreads = String::new();
        for shift in 1..=shifts {
            let elements = vec!["number"; shift].join(", ");
            write!(tuples, "[{elements}], ").unwrap();
            write!(names, "s{shift}, ").unwrap();
            write!(spreads, "...s{shift}, ").unwrap();
        }
        for _ in 0..20 {
            spreads.push_str("...b, ");
        }
        writeln!(
            source,
            "function g(b: P10, init: [{tuples}number?]): unknown {{\n  const [{names}t = id(f({spreads}))] = id(init);\n  return t;\n}}\nfunction main(): void {{}}"
        )
        .unwrap();
        source
    };
    let time = |shifts: usize| {
        let source = source(shifts);
        let started = Instant::now();
        let _ = typecheck_to_typed_ast(&source, FILE);
        started.elapsed()
    };
    let small = time(25);
    let large = time(100);
    assert!(
        large < small.saturating_mul(16).max(Duration::from_secs(2)),
        "{small:?} then {large:?}"
    );
}

#[test]
fn a_class_of_many_circular_keys_over_many_overloads_is_decided_in_bounded_time() {
    // (Round 12) Each circular key of a class is undecided past TS2464
    // (D-584): no scan of an inherited name's declarations per key, no
    // relation per key, whatever the overloads.
    let overloads = "  m(): number;\n".repeat(4000);
    let keys = "  [s]() {\n    return 1;\n  }\n".repeat(4000);
    let source = format!(
        "{ID}class B {{\n{overloads}  m(): number {{\n    return 1;\n  }}\n}}\nconst [s, t = id(class extends B {{\n{keys}}})] = id([\"m\"] as [\"m\"]);\nfunction main(): void {{}}\n"
    );
    let started = Instant::now();
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
    assert!(
        diagnostics
            .iter()
            .all(|diagnostic| !diagnostic.message.contains(CIRCULAR)),
        "{diagnostics:#?}"
    );
}

#[test]
fn a_wide_union_of_utilities_is_viewed_member_by_member() {
    // (Round 8) Each member related to its own view, not the union to the
    // union of the views, which tries each member against every view: a
    // union of a thousand utilities read once in each of eight
    // instantiations lowers in bounded time.
    let parameters: Vec<String> = (0..1000)
        .map(|index| format!("T{index} extends {{ x: number; k{index}: number }}"))
        .collect();
    let members: Vec<String> = (0..1000)
        .map(|index| format!("Readonly<T{index}>"))
        .collect();
    let reads: Vec<String> = (0..8)
        .map(|index| format!("function g{index}(a: U<{index}>): number {{ return a.x; }}"))
        .collect();
    let source = format!(
        "function f<{}>(): number {{ type U<X> = {} | {{ x: number; y: X }}; {} return 0; }}\nfunction main(): void {{}}\n",
        parameters.join(", "),
        members.join(" | "),
        reads.join(" ")
    );
    let started = Instant::now();
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}

#[test]
fn a_union_of_utilities_is_bounded_as_one() {
    // (Round 3) A union of many utilities each below the views' bound:
    // the union written out passes it, so no view is asked (I-498), in
    // bounded time.
    let mut source = String::from("type L0<T> = Readonly<T> & Partial<T>;\n");
    for level in 1..=11 {
        writeln!(
            source,
            "type L{level}<T> = Readonly<L{previous}<T>> & Partial<L{previous}<T>>;",
            previous = level - 1
        )
        .unwrap();
    }
    let mut parameters = Vec::new();
    let mut members = Vec::new();
    for index in 0..64 {
        parameters.push(format!("T{index} extends {{ w?: number }}"));
        members.push(format!("Required<L11<T{index}>>"));
    }
    writeln!(
        source,
        "function f<{}>(o: {}): number | undefined {{ return o.w; }}\nfunction main(): void {{}}",
        parameters.join(", "),
        members.join(" | ")
    )
    .unwrap();
    let started = Instant::now();
    let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
    assert!(
        diagnostics
            .iter()
            .any(|diagnostic| diagnostic.notes.iter().any(|note| note.1.contains("I-498"))),
        "{diagnostics:#?}"
    );
}

#[test]
fn the_questions_of_moved_arguments_are_bounded_per_call() {
    // (Round 4) A call's tuple spreads of as many lengths as spreads, each
    // shift asking of every parameter before the rest (many optional
    // ones), beside a spread of a long tuple: (k - 1) shifts of k + 1,024
    // arguments' window. At 61 spreads they ask 65,100 questions and the
    // program lowers; at 62, 66,246, past the bound of 65,536: the place
    // is not decided (I-496), refused and never rejected by the rule.
    let source = |spreads: usize| {
        let parameters = (0..3_200)
            .map(|index| format!("p{index}?: number"))
            .collect::<Vec<_>>()
            .join(", ");
        let tuples = (1..=spreads)
            .map(|length| format!("[{}]", vec!["number"; length].join(", ")))
            .collect::<Vec<_>>()
            .join(", ");
        let names = (1..=spreads)
            .map(|index| format!("s{index}"))
            .collect::<Vec<_>>()
            .join(", ");
        let arguments = (1..=spreads)
            .map(|index| format!("...s{index}"))
            .collect::<Vec<_>>()
            .join(", ");
        let mut source = format!("{ID}type P0 = [number];\n");
        for level in 1..=10 {
            writeln!(
                source,
                "type P{level} = [...P{previous}, ...P{previous}];",
                previous = level - 1
            )
            .unwrap();
        }
        writeln!(
            source,
            "function f({parameters}): number {{\n  return 0;\n}}\nfunction g(b: P10, init: [{tuples}, number?]): unknown {{\n  const [{names}, t = id(f({arguments}, ...b))] = id(init);\n  return t;\n}}\nfunction main(): void {{}}"
        )
        .unwrap();
        source
    };
    lowered(&source(61));
    let (_, diagnostics) = typecheck_to_typed_ast(&source(62), FILE);
    assert!(!diagnostics.is_empty());
    // (Past the bound, a read's place is decided by what was asked before
    // it: the read's own refusal of its `any`, which the spread's route
    // asks before the read, I-496, or a read whose place it finds `any`,
    // row `any-ban`'s error, PRF-015; never STC0039.)
    assert!(
        diagnostics.iter().all(|diagnostic| diagnostic
            .message
            .starts_with("this compiler cannot lower")
            || diagnostic
                .message
                .contains("'any' is excluded from this language profile")),
        "{diagnostics:#?}"
    );
}

/// `L0` to `L{levels}`: an alias applied twice in each level.
fn alias_chain(levels: usize) -> String {
    let mut source = String::from("type L0<T> = Readonly<T> & Partial<T>;\n");
    for level in 1..=levels {
        writeln!(
            source,
            "type L{level}<T> = Readonly<L{previous}<T>> & Partial<L{previous}<T>>;",
            previous = level - 1
        )
        .unwrap();
    }
    source
}

#[test]
fn the_views_bound_counts_members_and_mapped_bodies() {
    let _fields = common::asserting_fields();
    // (Rounds 5 to 8) The bound counts what the relation visits: an object
    // type's member (a property, a function's parameter, a type
    // predicate), an interface's or a class's of the script, a
    // mapped alias's body and a type parameter's constraint over the alias applied twice per level. Eight levels are read; twenty pass the
    // bound: refused (I-498), in bounded time.
    let forms = |levels: usize| {
        [
            // (Round 7) A type parameter's constraint in the arguments, at
            // which the view instantiates it; a generic signature's type
            // parameter's.
            format!(
                "{}function f<T extends {{ w?: number }}, U extends L{levels}<{{ v: number }}>>(o: Partial<T & U>): number | undefined {{ return o.w; }}\nfunction main(): void {{}}\n",
                alias_chain(levels)
            ),
            format!(
                "{}function f<T extends {{ w?: number }}>(o: Partial<T & {{ a: <U extends L{levels}<T>>() => void }}>): number | undefined {{ return o.w; }}\nfunction main(): void {{}}\n",
                alias_chain(levels)
            ),
            // (Round 8) A signature's type predicate.
            format!(
                "{}function f<T extends {{ w?: number }}>(o: Partial<T & {{ a: (x: unknown) => x is L{levels}<T> }}>): number | undefined {{ return o.w; }}\nfunction main(): void {{}}\n",
                alias_chain(levels)
            ),
            // A union's member read at its base constraint.
            format!(
                "{}function f<T extends {{ v?: number }}, U extends L{levels}<{{ v: number }}>>(o: Partial<T> | U): number | undefined {{ return o.v; }}\nfunction main(): void {{}}\n",
                alias_chain(levels)
            ),
            format!(
                "{}function f<T extends {{ v?: number }}, U extends {{ k: L{levels}<{{ v: number }}> }}>(o: Partial<T> | U[\"k\"]): number | undefined {{ return o.v; }}\nfunction main(): void {{}}\n",
                alias_chain(levels)
            ),
            // (Round 6) A member of an interface or a class of the script,
            // a method's parameter, under `Partial` and `Required`.
            format!(
                "{}interface I<T> {{ a: L{levels}<T> }}\nfunction f<T extends {{ w?: number }}>(o: Partial<T & I<T>>): number | undefined {{ return o.w; }}\nfunction main(): void {{}}\n",
                alias_chain(levels)
            ),
            format!(
                "{}class C<T> {{ a!: L{levels}<T>; }}\nfunction f<T extends {{ w?: number }}>(o: Partial<T & C<T>>): number | undefined {{ return o.w; }}\nfunction main(): void {{}}\n",
                alias_chain(levels)
            ),
            format!(
                "{}interface I<T> {{ m(x: L{levels}<T>): void }}\nfunction f<T extends {{ w?: number }}>(o: Required<T & I<T>>): number | undefined {{ return o.w; }}\nfunction main(): void {{}}\n",
                alias_chain(levels)
            ),
            format!(
                "{}function f<T extends {{ w?: number }}>(o: Partial<T & {{ a: L{levels}<T> }}>): number | undefined {{ return o.w; }}\nfunction main(): void {{}}\n",
                alias_chain(levels)
            ),
            format!(
                "{}type M<T> = {{ [K in keyof L{levels}<T>]: L{levels}<T>[K] }};\nfunction f<T extends {{ w?: number }}>(o: Required<M<T>>): number | undefined {{ return o.w; }}\nfunction main(): void {{}}\n",
                alias_chain(levels)
            ),
        ]
    };
    for source in forms(8) {
        lowered(&source);
    }
    for source in forms(20) {
        // (3.35 s alone on GitHub's runner, D-1450.)
        let started = Instant::now();
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert!(
            started.elapsed() < Duration::from_secs(6),
            "{:?}",
            started.elapsed()
        );
        assert!(
            diagnostics
                .iter()
                .any(|diagnostic| diagnostic.notes.iter().any(|note| note.1.contains("I-498"))),
            "{diagnostics:#?}"
        );
    }
    // A function member over the chain: past the bound too, in bounded
    // time (15 s, as the forms of the next test).
    let source = format!(
        "{}function f<T extends {{ w?: number }}>(o: Partial<T & {{ a: (x: L20<T>) => void }}>): number | undefined {{ return o.w; }}\nfunction main(): void {{}}\n",
        alias_chain(20)
    );
    let started = Instant::now();
    let _ = typecheck_to_typed_ast(&source, FILE);
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "{:?}",
        started.elapsed()
    );
}

#[test]
fn the_views_bound_counts_every_position_of_a_member() {
    // (Round 10's audit) The chain in a member's conditional type, a
    // template literal over one, an index signature's value, a function's
    // return, an array's element: read at eight levels, past the bound at
    // twenty (I-498), in bounded time. The bound is 15 s, as the function
    // member's (D-637, D-1016): at twenty levels the last three forms take
    // about 2.3 s in a release build, and 5.4 s alone on GitHub's runner.
    let forms = [
        "T extends L{levels}<T> ? 1 : 2",
        "`x${T extends L{levels}<T> ? \"a\" : \"b\"}`",
        "{ [k: string]: L{levels}<T> }",
        "() => L{levels}<T>",
        "L{levels}<T>[]",
    ];
    for form in forms {
        for levels in [8, 20] {
            let member = form.replace("{levels}", &levels.to_string());
            let source = format!(
                "{}function f<T extends {{ w?: number }}>(o: Partial<T & {{ a: {member} }}>): number | undefined {{ return o.w; }}\nfunction main(): void {{}}\n",
                alias_chain(levels)
            );
            let started = Instant::now();
            let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
            assert!(
                started.elapsed() < Duration::from_secs(15),
                "{member}: {:?}",
                started.elapsed()
            );
            if levels == 8 {
                assert!(diagnostics.is_empty(), "{member}: {diagnostics:#?}");
            } else {
                assert!(
                    diagnostics.iter().any(|diagnostic| diagnostic
                        .notes
                        .iter()
                        .any(|note| note.1.contains("I-498"))),
                    "{member}: {diagnostics:#?}"
                );
            }
        }
    }
}

#[test]
fn a_generic_signature_taking_its_type_parameter_is_bounded_too() {
    // (Round 7) A generic signature taking its type parameter: viewed by
    // its members at eight levels (I-504, INT-100), past the bound at
    // twenty (I-498), in bounded time.
    for levels in [8, 20] {
        let source = format!(
            "{}function f<T extends {{ w?: number }}>(o: Partial<T & {{ a: <U extends L{levels}<T>>(x: U) => void }}>): number | undefined {{ return o.w; }}\nfunction main(): void {{}}\n",
            alias_chain(levels)
        );
        let started = Instant::now();
        let (_, diagnostics) = typecheck_to_typed_ast(&source, FILE);
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "{:?}",
            started.elapsed()
        );
        if levels == 8 {
            assert!(diagnostics.is_empty(), "{levels}: {diagnostics:#?}");
        } else {
            assert!(
                diagnostics
                    .iter()
                    .any(|diagnostic| diagnostic.notes.iter().any(|note| note.1.contains("I-498"))),
                "{levels}: {diagnostics:#?}"
            );
        }
    }
}

#[test]
fn a_utility_the_checker_relates_to_no_view_is_read_by_its_members() {
    // (Round 5) `Partial<T & { a: (x: T) => void }>`: the view at the bound
    // takes a function of the bound, which the application's does not
    // (its parameter is `T`): viewed by its members, `w` at the bound and
    // `a` as its own (I-504, INT-100).
    let source = "function f<T extends { w?: number }>(o: Partial<T & { a: (x: T) => void }>): number | undefined { return o.w; }\nfunction main(): void {}\n";
    let (_, diagnostics) = typecheck_to_typed_ast(source, FILE);
    assert!(diagnostics.is_empty(), "{diagnostics:#?}");
}
