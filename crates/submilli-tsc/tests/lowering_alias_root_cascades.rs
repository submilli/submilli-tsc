//! The cascades and the hidden refusals the alias-root walk left after
//! INT-111 (INT-114, I-549, I-551): a search past a rooted use that
//! reports a sibling the fixed program's walk stops before, spreads and
//! computed keys that override, calls of no written return type, the flow
//! of a name's values, the operators the alias or a form decides, a
//! declaration refused through another, class members' unwritten results,
//! generic roots, and the forms beside the alias.
//!
//! Each case is held to the fixed program: beside a refused `type S =
//! symbol`, `body` reports the alias's refusal and what the same `body`
//! reports beside `type S = number`, at the same places. In a body, `$C`
//! is a value of the alias (which the fixed program lowers), `$Y` one of
//! `symbol` (refused for itself in both programs) and `$R` a `number`
//! whose expression holds an array of `symbol` (the same).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::FileId;

const FILE: FileId = FileId(4);

/// The body of the alias, whose refusal is taken out of each comparison:
/// both programs hold it at the same place.
const ALIAS: std::ops::Range<usize> = 9..15;

/// The program of `body` beside `type S = <of>` (of six letters, so that
/// every place is the same in both programs).
fn program(of: &str, body: &str) -> String {
    let body = body
        .replace("$C", "(1 as unknown as S)")
        .replace("$Y", "(1 as unknown as symbol)")
        .replace("$R", "[1 as unknown as symbol].length");
    format!("type S = {of};\n{body}\nfunction main(): void {{}}\n")
}

/// The places of the diagnostics of `source`, each with its text; asserts
/// that none is an internal failure.
fn places(source: &str) -> Vec<(usize, usize, String)> {
    let mut found: Vec<(usize, usize, String)> = typecheck_to_typed_ast(source, FILE)
        .1
        .iter()
        .map(|diagnostic| {
            assert!(
                !diagnostic.message.contains("internal"),
                "{source}\n{}",
                diagnostic.message
            );
            let start = usize::try_from(diagnostic.span.start).unwrap();
            let end = usize::try_from(diagnostic.span.end).unwrap();
            (start, end, source[start..end].to_string())
        })
        .collect();
    found.sort();
    found
}

/// The places of `body` beside the refused alias, its own refusal taken
/// out, and those of the fixed program.
fn both(body: &str) -> [Vec<(usize, usize, String)>; 2] {
    let mut found = places(&program("symbol", body));
    let alias = found
        .iter()
        .position(|(start, end, _)| (*start..*end) == ALIAS);
    found.remove(alias.unwrap_or_else(|| panic!("the alias is not refused: {body}")));
    [found, places(&program("number", body))]
}

/// Asserts that `body` beside `type S = any`, whose `any` the profile
/// refuses, is refused where the fixed program is.
fn beside_any_as_once_fixed(body: &str) {
    // (Blanks after `any` keep every place the same.)
    let mut found = places(&program("any   ", body));
    let any = found
        .iter()
        .position(|(start, end, _)| (*start..*end) == (ALIAS.start..ALIAS.start + 3));
    found.remove(any.unwrap_or_else(|| panic!("the `any` is not refused: {body}")));
    assert_eq!(found, places(&program("number", body)), "{body}");
}

/// Asserts that `body` beside the refused alias is refused where the fixed
/// program is, somewhere at least.
fn refused_as_once_fixed(body: &str) {
    let [found, fixed] = both(body);
    assert!(
        !fixed.is_empty(),
        "the fixed program refuses nothing: {body}"
    );
    assert_eq!(found, fixed, "{body}");
}

/// Asserts that `body` is refused for the alias alone: at nothing beside
/// it, as the fixed program is.
fn rooted_at_alias(body: &str) {
    assert_eq!(both(body), [vec![], vec![]], "{body}");
}

/// Asserts that `body` beside the refused alias is refused at `beyond`
/// too, past what the fixed program refuses: a fail-safe cascade the walk
/// does not take apart, which hides nothing.
fn refused_beyond_the_fixed(body: &str, beyond: &str) {
    let [found, fixed] = both(body);
    let more: Vec<&str> = found
        .iter()
        .filter(|place| !fixed.contains(place))
        .map(|(_, _, text)| text.as_str())
        .collect();
    assert_eq!(more, [beyond], "{body}");
    assert_eq!(found.len(), fixed.len() + 1, "{body}");
}

/// [`refused_as_once_fixed`] or [`rooted_at_alias`] of a large `body`,
/// whose program beside the alias takes under 20 seconds.
fn bounded_as_once_fixed(body: &str) {
    let started = Instant::now();
    let found = places(&program("symbol", body));
    let elapsed = started.elapsed();
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
    let fixed = places(&program("number", body));
    let found: Vec<_> = found
        .into_iter()
        .filter(|(start, end, _)| (*start..*end) != ALIAS)
        .collect();
    assert_eq!(found, fixed);
}

/// Asserts that `body` beside the alias takes under 20 seconds and reports
/// the alias (whatever else past the walks' budget, fail-safe).
fn bounded(body: &str) {
    let started = Instant::now();
    let found = places(&program("symbol", body));
    let elapsed = started.elapsed();
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
    assert!(found.iter().any(|(start, end, _)| (*start..*end) == ALIAS));
}

// ---------------------------------------------------------------------
// Searches past a rooted use
// ---------------------------------------------------------------------

#[test]
fn a_search_past_a_rooted_use_reports_the_siblings_the_fixed_walk_reports() {
    // Of a call, an array, an operator, a template and an assignment: the
    // first refusal stops the operands after it, in both programs.
    for body in [
        "const o = { a: $C, get g() { return 1; }, set g(x: number) {} };\n\
         const v = [o];",
        "function k(a: unknown, b: unknown, c: unknown): number { return 1; }\n\
         const v = k([$C], $R, [$Y]);",
        "function k(a: unknown, b: unknown): number { return 1; }\n\
         const v = [$C, k([$C, $R], [$Y])];",
        "function k(a: unknown, b: unknown): number { return 1; }\n\
         const v = [k([$C], $R), $R, [$Y]];",
        "const v = [$C].length + $R + [$Y].length;",
        "const v = [$C].length || $R || [$Y].length;",
        "const v = `${[$C].length} ${$R} ${[$Y].length}`;",
        "const v = { a: [$C], b: $R, c: [$Y] };",
        "const v = { a: [$C], get b() { return 1; }, c: $R };",
        "const v = ([$C].length, $R, [$Y].length);",
        "const y = $Y;\n\
         function k(a: unknown, b: unknown, c: unknown): number { return 1; }\n\
         const v = k([$C], y, $R);",
        "class D { constructor(a: unknown, b: unknown, c: unknown) {} }\n\
         const v = new D([$C], $R, [$Y]);",
        "const xs = [1, 2];\n\
         const v = xs[[$C].length] + xs[$R];",
        "let q = 1;\n\
         q = [$C].length + $R + [$Y].length;",
        "const o = { a: 1 };\n\
         o.a = [$C].length + $R;",
        "const o: { [k: string]: number } = {};\n\
         o[`${$R}`] = [$C].length + [$Y].length;",
        "function k(a: unknown, b: unknown): number { return 1; }\n\
         const v = k([$C, $R], [$Y]);",
        "function k(a: unknown, b: unknown): number { return 1; }\n\
         const v = k(k([$C, $R], 1), [$Y]);",
        "function k(...a: unknown[]): number { return 1; }\n\
         const v = k(...[$C], $R, [$Y]);",
        "const o = { m(a: unknown, b: unknown): number { return 1; } };\n\
         const v = o.m([$C], $R) + o.m($R, 1);",
        "const v = [$C].length && $R && [$Y].length;",
        "const v = [$C].length ?? $R ?? [$Y].length;",
        "let q = 1; q += [$C].length + $R + $R;",
        "const o = { a: 1 }; o.a += [$C].length + $R;",
        "const v = [[$C], , $R];",
        "const v = { ...{ a: [$C] }, ...{ b: $R }, c: [$Y] };",
        "const o: { m(a: unknown, b: unknown): number } | undefined = null!;\n\
         const v = o?.m([$C], $R) ?? [$Y];",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn a_search_past_a_rooted_closure_reaches_its_siblings() {
    // A closure argument, a method and a call behind one.
    for body in [
        "function k(a: unknown, b: () => number, c: unknown): number { return 1; }\n\
         const v = k([$C], () => $R, [$Y]);",
        "function k(a: unknown, b: () => number, c: unknown): number { return 1; }\n\
         const v = k([$C], () => { const z = $R; const q = [$Y]; return 1; }, [$Y]);",
        "function k(a: (x: S) => number, b: unknown, c: unknown): number { return 1; }\n\
         const v = k((x) => { const z = $R; return 1; }, $R, [$Y]);",
        "function k(a: (x: S) => number, b: unknown, c: unknown): number { return 1; }\n\
         const v = k((x) => $R, $R, [$Y]);",
        "k(([$Y], id($C)), $Y);\n\
         function k(a: unknown, b: unknown, c?: unknown): number { return 1; }\n\
         function id<T>(x: T): T { return x; }",
        "interface I { a: S; b: number }\n\
         interface J { i: I; c: number }\n\
         k([id<J>($R)], [$C, $R]);\n\
         function k(a: unknown, b: unknown, c?: unknown): number { return 1; }\n\
         function id<T>(x: T): T { return x; }",
        "interface I { a: S; b: number }\n\
         interface J { i: I; c: number }\n\
         const { a: v0 } = { a: ((x: J) => $R), b: id<string>($Y) };\n\
         function id<T>(x: T): T { return x; }",
        "k(({ m() { return $C; }, c: $Y } ?? { ...{ a: $C }, a: 1 }), 2, { m() { return $Y; }, c: $C });\n\
         function k(a: unknown, b: unknown, c?: unknown): number { return 1; }",
        "const f = (x: S) => x;\n\
         const q = k($C, f, $R);\n\
         function k(a: unknown, b: unknown, c?: unknown): number { return 1; }",
        "const { a: v1 } = { a: $Y };\n\
         const q = k($C, v1, $R);\n\
         function k(a: unknown, b: unknown, c?: unknown): number { return 1; }",
        "k((id(1), $C), $Y);\n\
         function id<T>(x: T): T { return x; }\n\
         function k(a: unknown, b: unknown, c?: unknown): number { return 1; }",
        "k({ m() { return $C; }, c: 1 }, pick($Y, $Y));\n\
         function k(a: unknown, b: unknown, c?: unknown): number { return 1; }\n\
         function pick<A, B>(a: A, b: B): A { return a; }",
        "interface Q { s: symbol }\n\
         class K<T> { a: S = null!; t: T = null!; }\n\
         type M<T> = { [N in keyof T]: T[N] };\n\
         k({ m() { return 1; }, c: new K<M<{ a: Q; b: symbol }>>().t });\n\
         function k(a: unknown, b?: unknown, c?: unknown): number { return 1; }",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn a_statement_past_a_rooted_use_is_searched_once() {
    // Statements of their own.
    for body in [
        "function k(a: unknown, b: unknown): number { return 1; }\n\
         const v = k($C, true) ? $R : [$Y].length;",
        "function k(a: unknown, b: unknown): number { return 1; }\n\
         function f(): number { return k([$C], k($R, [$Y])); }",
        "if ([$C].length > $R) { const z = $R; }",
        "function f(): void { const a = [$C]; const b = $R, c = [$Y]; a.push($C, $Y); }",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn a_type_error_among_the_operands_stops_no_sibling() {
    // (TypeScript reports the unknown name.)
    refused_as_once_fixed(
        "function k(a: unknown, b: unknown): number { return 1; }\n\
         const v = k([$C, nope], $R) + $R;",
    );
}

#[test]
fn a_cast_of_a_rooted_operand_is_refused_as_once_fixed() {
    // A cast under an operator or a later argument, and a cast that is a
    // member read's receiver.
    for body in [
        "function g(x: S | symbol, y: symbol): void {}\n\
         g($C as S | symbol, $Y);",
        "function g(x: S | symbol, y: number): void {}\n\
         g($C as S | symbol, $R);",
        "const v = `${[$C] as (S | symbol)[]}${[$Y]}`;",
        "const v = ($C as S | symbol) && $Y;",
        "if (($C as S | symbol) && $Y) {}",
        "while (($C as S | symbol) && $Y) {}",
        "const v = (($C as S | symbol) && $Y) ? 1 : 2;",
        "const v = ([$C] as (S | symbol)[]).length + [$Y].length;",
        "if (([$C] as (S | symbol)[]).length && [$Y].length) {}",
        "while (([$C] as (S | symbol)[]).length + [$Y].length) {}",
        "switch (([$C] as (S | symbol)[]).length + [$Y].length) { case 1: break; }",
        "let v = 1; v += ([$C] as (S | symbol)[]).length;",
        "declare const n: number | undefined;\n\
         const v = (n ?? ($C as S | symbol)) ?? $Y;",
        "function f(n: number | undefined) { const v = (n ?? ($C as S | symbol)) ?? 1; }",
    ] {
        refused_as_once_fixed(body);
    }
}

// ---------------------------------------------------------------------
// Object literals, calls and the flow
// ---------------------------------------------------------------------

#[test]
fn a_later_spread_and_a_computed_key_override() {
    for body in [
        "const s = { j: $Y }; const t = { j: $C };\n\
         const o = { ...s, ...t };",
        r#"const s = { j: $Y }; const key = "j";
const o = { ...s, [key]: $C };"#,
        "function mk(c: boolean) { if (c) { return { j: $Y }; } return { j: 1 }; }\n\
         const o = { ...mk(true), j: $C };\n\
         const v = [o.j];",
    ] {
        refused_as_once_fixed(body);
    }
    rooted_at_alias(
        "function mk<T extends boolean>(x: T): { j: T } { return { j: x }; }\n\
         const o = { ...mk(true), j: $C };\n\
         const w = [o];",
    );
}

#[test]
fn a_call_of_no_written_return_type_is_of_the_arguments_its_result_names() {
    for body in [
        "function mk<T>(x: T, y: symbol) { return x; }\n\
         const v = [mk($C, $Y)];",
        "function mk<T>(x: T, y: symbol): typeof x { return x; }\n\
         const v = [mk($C, $Y)];",
        "function mk<T>(x: T, y = $Y): T { return x; }\n\
         const v = [mk($C)];",
        "function mk<T>(x: T, y = $Y): T { return x; }\n\
         const v = [mk($C, $Y)];",
        r#"const v0 = { a: "s", b: $C };
const v1 = [pick(v0, $Y)];
function pick<A, B>(a: A, b: B): A { return a; }"#,
    ] {
        refused_as_once_fixed(body);
    }
    for body in [
        "function mk<T extends unknown>(x: T, y: number): T { return x; }\n\
         const v = [mk($C, 1)];",
        "const q = 1;\n\
         function mk<T extends typeof q | S>(x: T): T { return x; }\n\
         const v = [mk($C)];",
        "function mk<T, U extends T>(x: T, y: U): U { return y; }\n\
         const v = [mk($C, $C)];",
        "const k = $C;\n\
         function mk<T, U extends typeof k>(x: T, y: U): T { return x; }\n\
         const v = [mk($C, $C)];",
        "class K<T> { a: S = null!; t: T = null!; }\n\
         class Z { f0 = id($C); m1(): K<S> { return null!; } get g2() { return this.f0; } }\n\
         function id<T>(x: T): T { return x; }",
    ] {
        rooted_at_alias(body);
    }
}

#[test]
fn a_read_is_of_the_values_the_flow_assigns() {
    // Mutations, logical and destructuring assignments, `for…of` heads and a
    // `finally`.
    for body in [
        "function f() { let x: S | symbol; [x] = [$C]; const w = [x]; }",
        "function f() { let x: S | symbol; for (x of [$C]) { const w = [x]; } }",
        "let x: S | symbol = $C;\n\
         x ||= $C;\n\
         const v = [x];",
        "let x: S | symbol = $C;\n\
         [x] = [$C];\n\
         const v = [x];",
        "let x: S | symbol = $C;\n\
         for (x of [$C]) {}\n\
         const v = [x];",
        "function f() { let x: S | symbol = $Y; try { x = $C; } finally {} const v = [x]; }",
        "function f() { let x: S | symbol; try { x = $C; } finally {} const v = [x]; }",
    ] {
        refused_as_once_fixed(body);
    }
    for body in [
        "function f() { const x = []; x.push($C); const w = [x]; }",
        "function f() { let x; x ||= $C; const w = [x]; }",
        "function f() { let x; [x] = [$C]; const w = [x]; }",
        "function f() { let x; for (x of [$C]) { const w = [x]; } }",
        "let x;\n\
         x = [];\n\
         x.push($C);\n\
         const v = [x];",
    ] {
        rooted_at_alias(body);
    }
}

#[test]
fn an_expression_is_of_the_operands_its_value_is() {
    // A comma, a short circuit of an operand that decides it, a
    // destructured initializer.
    for body in [
        "type P<T> = [S, T];\n\
         function f2(p2: P<S>) { return (p2 || $Y); }",
        "class C { s: S = null!; m(): number { return 1; } }\n\
         const v2 = $Y ?? new C();",
        "interface Q { s: symbol }\n\
         const { a: v0 } = { a: null! as unknown as (Q)[], b: $Y };",
        "class C { s: S = null!; b = 1; m(): number { return 1; } }\n\
         function f0(p0: C) { let v00; v00 = (p0 || $Y); const v00b = [v00]; }",
        "class C { s: S = null!; b = 1; m(): number { return 1; } }\n\
         const { a: v0 } = { a: new C().b, b: id<C>($Y) };\n\
         function id<T>(x: T): T { return x; }",
        "interface I { a: S; b: number }\n\
         interface J { i: I; c: number }\n\
         let v0; v0 = id<{ a: number; b: J }>($Y); const v0b = v0;\n\
         function id<T>(x: T): T { return x; }",
        "interface I { a: S; b: number }\n\
         interface J { i: I; c: number }\n\
         type A = { a: S; n: number };\n\
         const v1 = { a: 1, b: id<Partial<{ a: J; b: A }>>($R) };\n\
         function id<T>(x: T): T { return x; }",
        "interface J { a: S }\n\
         class K<T> { t: T = null!; }\n\
         const v0 = { a: $R as unknown as K<Partial<{ a: 1; b: J }>>, b: $R };",
        "interface Q { s: symbol }\n\
         const { a: v0 } = { a: id<ReturnType<() => Q>>(null!), b: 1 };\n\
         function id<T>(x: T): T { return x; }",
        "const v0 = [true, $C];\n\
         class Z<T> { m0(): void { const q = ($Y ?? v0); } }",
    ] {
        refused_as_once_fixed(body);
    }
    for body in [
        "const v1 = (id(1), [$C]);\n\
         function id<T>(x: T): T { return x; }",
        "class K<T> { a: S = null!; t: T = null!; }\n\
         class Z { static f1 = (id(1), $C); }\n\
         function id<T>(x: T): T { return x; }",
        "function id<T>(x: T): T { return x; }\n\
         interface I { a: S; b: number }\n\
         let v0; v0 = id<{ a: number; b: I }>(null!); const v0b = v0;",
    ] {
        rooted_at_alias(body);
    }
}

#[test]
fn a_literal_in_a_generic_function_is_told_apart() {
    // A type of type variables nearby, where no answer is kept.
    for body in [
        "function f<T>(x: T) { const v: { a: { b: { c: { d: { e: S; f: number } } } } } = null!; }",
        "function f<T>(x: T): void { const o = { m() { return 1; }, a: $C }; const w = [o]; }",
        "function f<T>(x: T): void { const o: [S, number?] = null!; const w = [o]; }",
        "const g = <T>(t: T) => { const v = [$C, [[[[[1]]]]]]; return t; };",
        "const g = <T>(t: T) => { const v = [$C, { m() { return 1; } }]; return t; };",
        "const g = <T>(t: T) => { const v = [$C, [1, 2] as [number, number?]]; return t; };",
        "function g<A>(a: A): void { const w = <T,>(t: T): T => { const v = [$C, { m() { return 1; } }]; return t; }; }",
        r#"class Z<T> { f0 = { m() { return "s"; }, c: $C }; get g2() { return this.f0; } }"#,
    ] {
        rooted_at_alias(body);
    }
}

// ---------------------------------------------------------------------
// Operators
// ---------------------------------------------------------------------

#[test]
fn a_conditional_is_of_the_branch_it_takes() {
    for body in [
        "type F<T, U> = U extends string ? T : symbol;\n\
         const v: F<S, never> = null!;",
        "type F<T, U> = U extends string ? T : 1;\n\
         const v: F<S, any> = null!;",
        "const v: (string extends number ? S : 2) extends 2 ? 1 : any = null!;",
        "type G<A, B> = string extends number ? A : B;\n\
         const v: G<S, 2> extends 2 ? 1 : any = null!;",
        "const v: (new () => S) extends (new () => number) ? any : 1 = null!;",
        "type F<T> = T extends (() => number) ? any : 1;\n\
         const v: F<() => S> = null!;",
        "const v: (() => S) extends (() => infer R) ? (R extends number ? any : 1) : 1 = null!;",
        "const v: ((y: S) => void) extends ((y: infer P) => void) ? (P extends number ? any : 1) : 1 = null!;",
        "const v: F<[S, any]> = null!;\n\
         type F<T> = T extends [infer A, any] ? A : never;",
        "type X<T, U> = T extends 1 ? string : U;\n\
         class K<T> { a: S = null!; }\n\
         class Z extends K<X<1, symbol>> { static get g0() { return this; } }",
        "type A = { a: S; n: number };\n\
         interface Q { s: symbol }\n\
         function f0(p0: (A extends Q ? Q : A)) { let v00; v00 = pick($R, 1); return 1; }\n\
         function pick<A, B>(a: A, b: B): A { return a; }",
        "interface I { a: S; b: number }\n\
         interface Q { s: symbol }\n\
         type X<T, U> = T extends [infer E, infer F] ? E : U;\n\
         k(($C as unknown as X<[Q, number], ((x: number) => I)>), (() => $R));\n\
         function k(a: unknown, b: unknown, c?: unknown): number { return 1; }",
    ] {
        refused_as_once_fixed(body);
    }
    for body in [
        "type F<T, U> = U extends string ? [U] : T;\n\
         const v: F<S, symbol | number> = null!;",
        "type F<T> = T extends [infer A, ...infer B] ? A : never;\n\
         const v: F<[S, symbol, number]> = null!;",
        "type F<T> = T extends (1 extends 1 ? { a: infer A } : never) ? A : never;\n\
         const v: F<{ a: S; b: symbol }> = null!;",
        "type F<T> = T extends [infer A, infer B] ? (1 extends B ? A : A) : never;\n\
         const v: F<[S, symbol]> = null!;",
        "type F<T> = T extends [infer A, infer B] ? (1 extends [B] ? 1 : 2) : never;\n\
         const v: F<[S, symbol]> = null!;",
        "type F<T> = T extends [infer A, infer B] ? (B extends [infer C] ? A : 1) : 1;\n\
         const v: F<[S, [symbol]]> = null!;",
        r#"type A = { a: S; n: number };
function f00<T>(p00: "a" extends number ? symbol : A) {}"#,
        "type A = { a: S; n: number };\n\
         const v0: undefined extends symbol ? symbol : A = null!;\n\
         for (const v1 of [v0]) {}",
        "interface G<T> { a: S; t: T }\n\
         type B = { a: S };\n\
         type X<T, U> = T extends infer E ? E : U;\n\
         const v0: X<B, G<symbol>> = null!;",
        "type X<T, U> = T extends infer E ? E : U;\n\
         interface N { b: X<S, symbol> }",
    ] {
        rooted_at_alias(body);
    }
}

#[test]
fn an_indexed_access_is_of_the_member_its_key_selects() {
    for body in [
        r#"type F<K extends "a" | "b"> = { a: S; b: symbol }[K];
const v: F<"a"> = null!;"#,
        r#"type F<K extends "a" | "b" = "a"> = { a: S; b: symbol }[K];
const v: F = null!;"#,
        r#"class K<T> { a: S = null!; t: T = null!; }
class Z extends K<Readonly<[symbol, string]>["1"]> { static f0: symbol[] = null!; }"#,
        r#"type D = S extends number ? symbol : 1;
interface H<T> { a: T }
class K<T> { a: T = null! }
type O = [Readonly<[symbol, ReturnType<() => S>]>["1"], H<K<D>>];"#,
    ] {
        refused_as_once_fixed(body);
    }
    for body in [
        r#"type F<T extends { a: unknown }> = T["a"];
const v: F<{ a: S; b: symbol }> = null!;"#,
        "const v: { a: S; b: symbol }[keyof { a: 1 }] = null!;",
        r#"type F<T extends unknown[], K extends keyof T> = T[K];
const v: F<[S, symbol], "0"> = null!;"#,
        r#"const v: [S, symbol]["0"] = null!;"#,
        r#"const v: Readonly<[S, symbol]>["0"] = null!;"#,
        "const v: [S, symbol][0] = null!;",
        r#"const v: Readonly<{ a: S; ["b"]: symbol }>["a"] = null!;"#,
        r#"const v: S | keyof { ["a"]: symbol } = null!;"#,
        r#"type F<T, K extends keyof T = "a" & keyof T> = T[K];
function f(x: F<{ a: S; b: symbol }>): void {}"#,
        "type F<T, K extends keyof T> = T[K];\n\
         function f(x: F<{ a: S; b: symbol }, keyof { a: 1 }>): void {}",
        r#"type U = S | keyof { ["a"]: symbol };
function f(x: U): void {}"#,
    ] {
        rooted_at_alias(body);
    }
}

#[test]
fn a_mapped_type_an_infer_and_a_string_mapping_are_of_what_they_make() {
    for body in [
        "type M<T> = { [N in keyof T]: T[N] };\n\
         interface Q { s: symbol }\n\
         null! as unknown as M<{ a: Q; b: symbol }>[];",
        "type P<T> = [S, T];\n\
         interface Q { s: symbol }\n\
         const v0: P<Partial<{ a: Q; b: symbol }>> = null!;",
        "type B = { a: S; q: symbol };\n\
         interface G<T> { a: S; t: T }\n\
         type M<T> = { [N in keyof T]: T[N] };\n\
         interface N { b: M<{ a: B; b: symbol }> }",
        "type B = { a: S; q: symbol };\n\
         class Z { static m3(): ((x: B) => symbol) { return null!; } }",
        r#"type R<T extends (...args: any) => any> = T extends (...args: any) => infer Q ? Q : any;
interface N { x: R<() => ((x: "a") => S)>; }"#,
        "class K<T> { a: S = null!; t: T = null!; }\n\
         type B = { a: S; q: symbol };\n\
         class Z extends K<Exclude<string, B>> { static f0: symbol[] = null!; }",
    ] {
        refused_as_once_fixed(body);
    }
    for body in [
        "type F<T> = Uppercase<T & string>;\n\
         const v: F<S> = null!;",
        "interface N { x: ReturnType<() => S>; }",
        "interface N { x: ReturnType<() => S[]>; }",
        r#"const n: ReturnType<() => ((x: "a") => S)> = null!;"#,
    ] {
        rooted_at_alias(body);
    }
}

// ---------------------------------------------------------------------
// Declarations refused through the alias
// ---------------------------------------------------------------------

#[test]
fn an_application_through_another_declaration_is_refused_for_its_own_argument() {
    for body in [
        "interface I<T> { a: S; b: T }\n\
         interface J<T> { i: I<T> }\n\
         let v: J<symbol>;",
        "interface I<T> { a: S; b: T }\n\
         interface J<T> { i: I<T> }\n\
         function f(x: J<symbol>): void {}",
        "type I<T> = { a: S; b: T };\n\
         type J<T> = { i: I<T> };\n\
         const v: J<symbol> = null!;",
        "interface I<T> { a: S; b: T }\n\
         interface J<T> { i: I<T> }\n\
         interface K<T> { i: J<T> }\n\
         const v: K<symbol> = null!;",
        "interface I { a: S }\n\
         interface J<T> { i: I; t?: T }\n\
         const v: J<symbol> = null!;",
        "interface I<T> { a: S; b: T }\n\
         function f<T>(x: I<T>): void {}\n\
         f<symbol>(null!);",
        "class B<T> { a: S = null!; b: T = null!; }\n\
         class D extends B<symbol> {}",
        "class G<T> { a: S = null!; b: T = null!; }\n\
         const v = new (G<symbol>)();",
        "class G<T> { a: S = null!; b: T = null!; static make<U>(): G<U> { return null!; } }\n\
         const v = G.make<symbol>();",
        "class B<T> { a: S = null!; b: T = null!; }\n\
         class D { m = new B<symbol>(); }",
        "interface I<T = symbol> { a: S; b: T }\n\
         const v: I = null!;",
        "class B<T> { a: S = null!; b: T = null!; }\n\
         const v = [new B<symbol>()];",
        "class B<T> { a: S = null!; b: T = null!; }\n\
         const v = { k: new B<symbol>() };",
        "class B<T> { a: S = null!; b: T = null!; }\n\
         const v = (new B<symbol>()).b;",
        "interface I<T> { a: S; b: T }\n\
         const v = [null! as I<symbol>];",
        "type G<T> = [S, T];\n\
         const v = [null! as G<symbol>];",
        "interface Base { (x: number): void; (x: string): void }\n\
         interface I<T> extends Base { a: S; b: T }\n\
         const v: I<any> = null!;",
        "interface Q { s: symbol }\n\
         interface I<T> { a: S; b: T }\n\
         const v: I<Q> = null!; const w = [v, $R];",
        "interface G<T> { a: S; t: T }\n\
         interface H<T> { g: G<T> }\n\
         interface J { s: symbol }\n\
         class Z { f1 = $R as unknown as { a: H<J>; }; }",
        "class K<T> { a: S = null!; t: T = null!; }\n\
         interface G<T> { a: S; t: T }\n\
         interface H<T> { g: G<T> }\n\
         if (1) { const v0d = new K<H<symbol>>().t; }",
        "class K<T> { a: S = null!; }\n\
         class Z extends K<symbol> { m0(): number { return 1; } }",
        "class K<T> { a: S = null!; }\n\
         type B = { a: number; q: number };\n\
         class Z extends K<Exclude<symbol, B>> { m0(): number { return 1; } }",
        "class K<T> { a: number = null!; t: T = null!; }\n\
         interface H<T> { g: T; s: S }\n\
         const v0d = new K<H<symbol>>().t;",
        "class K<T> { a: S = null!; t: T = null!; }\n\
         interface H<T> { g: T; }\n\
         const v0d = new K<H<symbol>>().t;",
        "class K<T> { a: S = null!; t: T = null!; }\n\
         const v0d = new K<symbol>().t;",
    ] {
        refused_as_once_fixed(body);
    }
    rooted_at_alias(
        "interface H<T> { g: G<T> }\n\
         interface G<T> { a: S; t: T }\n\
         interface N { a: H<Exclude<number, symbol>>; }",
    );
}

#[test]
fn a_later_read_of_a_refused_declaration_is_refused_as_once_fixed() {
    for body in [
        "class B<T> { a: S = null!; b: T = null!; }\n\
         const b = new B<symbol>();\n\
         const c = [b];",
        "interface I<T> { a: S; b: T }\n\
         const b: I<symbol> = null!;\n\
         const c = [b];",
        "let v; v = null! as Exclude<S | symbol, S>;\n\
         const w = [v];",
        "function f(x?: Exclude<S | symbol, S>): void {}\n\
         const g = [f];",
        "const b: Exclude<S | symbol, S> = null!;\n\
         const c = [b];",
        "function g(b: Exclude<S | symbol, S>): void { const c = [b]; }",
        "const b = null! as I2<symbol>;\n\
         interface I2<T> { a: S; b: T }\n\
         const c = [b];",
        "function f(x: Exclude<S | symbol, S>): void {}\n\
         function h(): void { const g = f; }",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn a_type_the_alias_decides_is_refused_where_it_is_written() {
    for body in [
        "const f = <T,>(x: T): (S extends number ? symbol : 1) => null!;",
        "const v = [null! as unknown as (S extends number ? symbol : 1)];",
        "const v = { m(x: S extends number ? symbol : 1): void {} };",
        "for (const q of [] as (S extends number ? symbol : 1)[]) {}",
        "for (const q of [] as (S extends number ? symbol : 1)[]) { const w = [q]; }",
        "const v = <T,>(x: T): (S extends number ? symbol : 1) => null!;",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn a_generic_declaration_the_alias_refuses_is_a_root() {
    for body in [
        "function k(a: number, b: number): number { return 1; }\n\
         interface G<T> { a: S; t: T }\n\
         function g(x: G<number>): number { return k(x.t, $R); }",
        "function k(a: symbol, b: number): number { return 1; }\n\
         interface G<T> { a: S; t: T }\n\
         function g(x: G<symbol>): number { return k(x.t, $R); }",
        "function k(a: number, b: number): number { return 1; }\n\
         class G<T> { a: S = null!; t: T = null!; }\n\
         function g(x: G<number>): number { return k(x.t, $R); }",
        "function k(a: number, b: number): number { return 1; }\n\
         class G<T> { a: S = null!; t: T; constructor(t: T) { this.t = t; } }\n\
         const v = k(new G<number>(1).t, $R);",
        "class G<T> { a: S = null!; m(): number { return $R; } }",
        "interface G<T> { a: S; t: T }\n\
         interface H { g: G<number>; }\n\
         function g(x: H): number { return $R; }",
        "function k(a: number, b: number): number { return 1; }\n\
         type G<T> = { a: S; t: T };\n\
         function g(x: G<number>): number { return k(x.t, $R); }",
        "interface G<T> { a: S; t: T }\n\
         function mk<T>(t: T): G<T> { return null!; }\n\
         const v = mk(1); const w = $R;",
        "class G<T> { a: S = null!; t: T = null!; }\n\
         class H extends G<number> { m(): number { return $R; } }",
        "class G<T> { a: S = null!; t: T; constructor(t: T) { this.t = t; } }\n\
         const v = [new G(1)]; const w = [new G($Y)];",
        "class G<T> { a: S = null!; t: T; constructor(t: T) { this.t = t; } }\n\
         const y = $Y;\n\
         const w = [new G(y)];",
    ] {
        refused_as_once_fixed(body);
    }
    for body in [
        "class K<T> { a: S = null!; t: T = null!; }\n\
         class Z extends K<1> { m0(a: 1) { return new K<string>(); } }",
        r#"interface G<T> { a: S; t: T }
interface N extends G<1> { x: ReturnType<() => ((x: "a") => S)>; }"#,
    ] {
        rooted_at_alias(body);
    }
}

#[test]
fn an_alias_of_a_rooted_part_and_of_a_refused_one_is_refused() {
    for body in [
        "class C { x: X = null!; }\n\
         type X = { c: C; s: S; t: Q };\n\
         interface Q { s: symbol }",
        "type A = { a: S; q: Q };\n\
         interface Q { s: symbol }",
        "interface Q { s: symbol }\n\
         function k(a: unknown, b: unknown): number { return 1; }\n\
         function f(x: [S, Q]): number { return k(x, $R); }",
        "interface Q { s: symbol }\n\
         declare function q(): Q;\n\
         const v = [$C, q()]; const w = $R;",
        "class K<T> { t: T = null!; }\n\
         interface J { a: S }\n\
         const v0 = $R as unknown as K<J>;",
        "class K<T> { t: T = null!; }\n\
         interface J { a: S }\n\
         const v0 = $R as unknown as K<Partial<{ b: J }>>;",
        "interface J { a: S }\n\
         const v0 = $R as unknown as Partial<{ b: J }>;",
        "interface J { a: S }\n\
         const v0 = $R as unknown as { b: J };",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn an_extends_argument_of_its_own_is_refused_at_the_clause() {
    for body in [
        "class K<T> { a: S = null!; t: T = null!; }\n\
         interface Q { s: symbol }\n\
         type D = S extends number ? symbol : 1;\n\
         type B = { a: S; q: symbol };\n\
         class Z extends K<{ a: symbol; b: Q }> {}",
        "class K<T> { a: S = null!; t: T = null!; }\n\
         interface Q { s: symbol }\n\
         type D = S extends number ? symbol : 1;\n\
         type B = { a: S; q: symbol };\n\
         class Z extends K<{ b: Q; a: symbol }> {}",
        "class K<T> { a: S = null!; t: T = null!; }\n\
         interface Q { s: symbol }\n\
         type D = S extends number ? symbol : 1;\n\
         type B = { a: S; q: symbol };\n\
         class Z extends K<symbol | Q> {}",
        "class K<T> { a: S = null!; t: T = null!; }\n\
         interface Q { s: symbol }\n\
         type D = S extends number ? symbol : 1;\n\
         type B = { a: S; q: symbol };\n\
         class Z extends K<(x: Q) => symbol> {}",
        "class K<T> { a: S = null!; t: T = null!; }\n\
         interface Q { s: symbol }\n\
         type D = S extends number ? symbol : 1;\n\
         type B = { a: S; q: symbol };\n\
         const z = new K<{ a: symbol; b: Q }>();",
        "class K<T> { a: S = null!; t: T = null!; }\n\
         interface Q { s: symbol }\n\
         type D = S extends number ? symbol : 1;\n\
         type B = { a: S; q: symbol };\n\
         function f<T>(x: K<T>): void {}\n\
         f<{ b: Q; a: symbol }>(null!);",
        "class K<T> { t: T = null!; }\n\
         type B2 = { q: symbol };\n\
         class Z extends K<{ a: symbol; b: B2 }> {}",
        "class K<T> { a: S = null!; t: T = null!; }\n\
         type A = { a: S };\n\
         class Z extends K<{ a: symbol; b: A }> {}",
        "class K<T> { a: S = null!; t: T = null!; }\n\
         class Z extends K<{ a: symbol; b: S }> {}",
        "interface K<T> { a: S; t: T }\n\
         type B2 = { q: symbol };\n\
         interface Z extends K<{ a: symbol; b: B2 }> {}",
        "class K<T> { a: S = null!; t: T = null!; }\n\
         type G<T> = { q: symbol; t: T };\n\
         class Z extends K<{ a: symbol; b: G<1> }> {}",
        "class K<T> { a: S = null!; t: T = null!; }\n\
         class Q { q: symbol = null!; }\n\
         class Z extends K<{ a: symbol; b: Q }> {}",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn a_component_of_a_class_and_aliases_is_refused_as_once_fixed() {
    for body in [
        "class C { x: X | undefined = undefined; m() { const a = [$Y]; return 1; } }\n\
         type X = { c: C; s: S; t: T };\n\
         type T = { s: symbol };",
        "class C { x: X | undefined = undefined; m() { const a = [$Y]; return 1; } }\n\
         type X = { s: S; t: T };\n\
         type T = { s: symbol };",
        "class C { x: X | undefined = undefined; m() { const a = [$Y]; return 1; } }\n\
         type X = { c: C; t: T; s: S };\n\
         type T = { s: symbol };",
        "class C { x: X | undefined = undefined; m() { const a = [$Y]; return 1; } }\n\
         type X = { c: C; t: T; };\n\
         type T = { s: symbol };",
        "class C { x: X | undefined = undefined; m() { const a = [$Y]; return 1; } }\n\
         type X = { c: C; s: S; };",
        "type T = { s: symbol };\n\
         type X = { c: C; s: S; t: T };\n\
         class C { x: X | undefined = undefined; m() { const a = [$Y]; return 1; } }",
        "class C { x: X | undefined = undefined; m() { const a = [$Y]; return 1; } }\n\
         interface X { c: C; s: S; t: T };\n\
         type T = { s: symbol };",
        "class C { x: X | undefined = undefined; m() { const a = [$Y]; return 1; } }\n\
         interface X { c: C; s: S; t: T };\n\
         interface T { s: symbol }",
        "class C { x: X = null!; m() { const a = [$Y]; return 1; } }\n\
         type X = { t: T };\n\
         type T = { s: symbol };",
    ] {
        refused_as_once_fixed(body);
    }
}

// ---------------------------------------------------------------------
// Classes, functions and signatures
// ---------------------------------------------------------------------

#[test]
fn a_class_members_unwritten_result_is_the_aliass() {
    for body in [
        "class A { m() { return $C; } n() { return $R; } }",
        "class A { static get a() { return $C; } n() { return $R; } }",
        "class A { s!: S; m() { return this.s; } n() { return $R; } }",
        "class A { set a(v) { } get a() { return $C; } n() { return $R; } }",
        "class A { set a(v) { const z = $R; } get a() { return $C; } }",
        "class A { m() { const z = $R; return $C; } }",
        "class A { m() { return $C; } }\n\
         const w = [new A().m()]; const z = $R;",
        "class A { m() { return [$C]; } n() { return $R; } }",
        "class A { m() { return [$C, $Y]; } n() { return 1; } }",
        "class A { m() { return () => $C; } n() { return $R; } }",
        "class A { m() { return $C; } } class B extends A { m() { return $C; } n() { return $R; } }",
        "class Z { m2(a: S) { const q = 1; return $Y; } m3() { const q = ($C ?? $Y); } }",
        "class Z { constructor(a: S) { const q = ($C ?? $Y); } }",
        "class Z { m0(a: S) { return 1; } get g1() { return ($Y ?? 1); } }",
        "class K<T> { a: S = null!; }\n\
         interface J { i: symbol; c: number }\n\
         class Z extends K<J> { static get g0() { return { a: $Y, b: true } } }",
        "class A1 { static f0 = (null! as unknown as ((x: S) => symbol)); m2(): void { const q = [$R]; } }",
        "class A1 { set g1(a) { const z = this.f0; } m2(): void { const q = [$R]; } }",
    ] {
        refused_as_once_fixed(body);
    }
    for body in [
        "class A { get a() { return $C; } }",
        "class A { m() { return $C; } n() { return this.m(); } }",
    ] {
        rooted_at_alias(body);
    }
}

#[test]
fn a_this_beside_the_alias_is_refused_as_once_fixed() {
    // `satisfies`, a static `this` and its patterns, a predicate.
    for body in [
        "class C { s: S = null!; static n(): number { return 1; } static m(): void { const { n } = this; } }",
        "class C { s: S = null!; b = 1; m(): number { const v: C & { z: number } = this as any; return k(v.b, $R); } }\n\
         function k(a: number, b: number): number { return 1; }",
        "class C { s: S = null!; static m(): void { const a = this; } }",
        "function k(a: unknown): number { return 1; }\n\
         class C { s: S = null!; static m(): void { k(this); const b = [this]; } }",
        "class C { s: S = null!; static m() { return this; } }",
        "class C { s: S = null!; static x = 1; static m(): number { return this.x + $R; } }",
        "class C { s: S = null!; static { const { x } = this; } static x = 1; }",
        "class C { is(x: unknown): x is S { return true; } m(): number { return $R; } }",
    ] {
        refused_as_once_fixed(body);
    }
    for body in [
        "class C { s: S = null!; m(): void { const v = [this satisfies C]; } }",
        "class C { s: S = null!; m(): void { const a = [this]; const b = [this as C]; const c = this satisfies C; } }",
    ] {
        rooted_at_alias(body);
    }
}

#[test]
fn a_root_inside_a_signature_hides_no_sibling() {
    for body in [
        "interface I { a: S; b: number }\n\
         function k(a: unknown, b: number): number { return 1; }\n\
         function g(cb: (i: I) => number): number { return $R; }",
        "interface I { a: S; b: number }\n\
         function g(cb: () => I): number { return $R; }",
        "interface I { a: S; b: number }\n\
         function g(o: { m(i: I): void }): number { return $R; }",
        "type A = { a: S };\n\
         function g(cb: (i: A) => number): number { return $R; }",
        "type A = { a: S };\n\
         function g(cb: () => A): number { return $R; }",
        "type A = { a: S };\n\
         function g(o: { m(i: A): void }): number { return $R; }",
        "class I { a: S = null!; }\n\
         function g(cb: (i: I) => number): number { return $R; }",
        "function a(x: unknown): asserts x is S {}\n\
         function k(a: unknown, b: unknown): number { return 1; }\n\
         function f(q: unknown): void { a(q); const z = $R; }",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn a_conditional_on_a_rooted_operand_hides_no_sibling() {
    for body in [
        "interface I { s: S }\n\
         function k(a: number, b: number): number { return 1; }\n\
         function g(i?: I): number { return k(i ? 1 : 2, $R); }",
        "function k(a: number, b: number): number { return 1; }\n\
         function g(i?: S): number { return k(i ? 1 : 2, $R); }",
        "interface I { s: S }\n\
         function k(a: number, b: number): number { return 1; }\n\
         function isI(x: unknown): x is I { return true; }\n\
         const v = k(isI(1) ? 1 : 2, $R);",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn a_nested_generic_function_is_walked() {
    for body in [
        "function o(): void { function g<T extends S>(t: T): number { return $R; } }",
        "function o(): void { function g<T extends S>(t: T): void { const z = $R; } }",
        "function o(): void { function g<T>(t: T, s: S): number { return $R; } }",
        "function o(): void { function g<T extends I>(t: T): number { return $R; } }\n\
         interface I { s: S }",
        "function o(): void { function g(s: S): number { return $R; } g($C); }",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn merged_bases_and_constructed_roots_are_refused_as_once_fixed() {
    for body in [
        "interface I { s: S }\n\
         const I = { v: 1 };\n\
         function k(a: number, b: number): number { return 1; }\n\
         const w = k(I.v, $R);",
        "class C { s: symbol; constructor(s: symbol) { this.s = s; } }\n\
         const v = new C($Y); const w: S = null!;",
        "class C { t: S = null!; constructor(s: symbol) { } }\n\
         const v = new C($Y);",
        "interface I extends I2 { a: S }\n\
         interface I2 extends I {}",
        "interface I { b: number; s: S }\n\
         namespace I { export const Z = 1; }\n\
         function g(i: I): number { return i.b + I.Z + $R; }",
        "class K { b = 1; s: S = null!; }\n\
         const c = K;\n\
         function g(v: K): number { return v.b + new c().b + $R; }",
        "class B { s: S = null!; b = 1; }\n\
         for (const x of [new B()]) { const w = $R; }",
        "class B { s: S = null!; b = 1; }\n\
         for (const x of [new B()]) { const w = x.b + $R; }",
    ] {
        refused_as_once_fixed(body);
    }
    rooted_at_alias(
        "interface A { b: B; s: S }\n\
         interface B { a: A }\n\
         interface C extends A, B {}",
    );
}

// ---------------------------------------------------------------------
// Each guard's other sides
// ---------------------------------------------------------------------

#[test]
fn a_spread_overrides_only_the_names_it_surely_writes() {
    // An optional, private or inherited member, a method, a union.
    for body in [
        "const s = { j: $Y }; const t: { j?: S } = {};\n\
         const o = { ...s, ...t };",
        "function f(c: boolean) { const s = { j: $Y }; const t = c ? { j: $C } : { k: 1 }; const o = { ...s, ...t }; }",
        r#"const s = { j: $Y }; const key = "k"; const o = { ...s, [key]: $C };"#,
        "const s = { j: $Y }; const o = { ...s, j() { return $C; } };",
        "const s = { j: $Y }; const o = { j: $C, ...s };",
        "class K { j: S = null!; } const s = { j: $Y }; const o = { ...s, ...new K() };",
        "function f<T extends { j: S }>(t: T) { const s = { j: $Y }; const o = { ...s, ...t }; }",
        "const s = { j: $Y }; const t: Partial<{ j: S }> = {}; const o = { ...s, ...t };",
        "const s = { j: $Y }; const t: Readonly<{ j: S }> = null!; const o = { ...s, ...t };",
        "class K { private j: S = null!; k = 1; } const s = { j: $Y }; const o = { ...s, ...new K() };",
        "class K { j(): S { return null!; } } const s = { j: $Y }; const o = { ...s, ...new K() };",
        "class K { j?: S; } const s = { j: $Y }; const o = { ...s, ...new K() };",
        "const s = { j: $Y }; const t: Partial<{ j: S }> = null!; const o = { ...s, ...t };",
        "class K { j: S = null!; } class L extends K { k = 1; } const s = { j: $Y }; const o = { ...s, ...new L() };",
        "class K { j: S = null!; } function f(t: K | { k: 1 }) { const s = { j: $Y }; const o = { ...s, ...t }; }",
        "class K { get j(): S { return null!; } } const s = { j: $Y }; const o = { ...s, ...new K() };",
    ] {
        refused_as_once_fixed(body);
    }
    // A computed name that may be the member, which the fixed program is
    // rejected for besides (row `computed-key-over-member`, O-993).
    let body = "function f(key: string) { const s = { j: $Y }; const o = { ...s, [key]: $C }; }";
    let [found, mut fixed] = both(body);
    let key = fixed.iter().position(|(.., text)| text == "[key]");
    fixed.remove(key.expect("the row's error"));
    assert!(!fixed.is_empty());
    assert_eq!(found, fixed, "{body}");
}

#[test]
fn an_infer_takes_what_its_form_tells() {
    // A bare `infer`, a tuple of them of the same or another length, of an
    // optional or a rest element.
    for body in [
        "type F<T> = T extends infer A ? S : A; \n\
         const v: F<symbol> = null!;",
        "type F<T> = T extends [infer A, infer B] ? A : S; \n\
         const v: F<[symbol, S]> = null!;",
        "type F<T> = T extends [infer A, (infer B)?] ? A : S; \n\
         const v: F<[symbol]> = null!;",
        r#"type F<T> = T extends [infer A, infer B] ? (B extends string ? A : S) : 1; const v: F<[symbol, "a"]> = null!;"#,
    ] {
        refused_as_once_fixed(body);
    }
    for body in [
        "type F<T> = T extends [infer A, infer B] ? A : S; \n\
         const v: F<[symbol]> = null!;",
        "type F<T> = T extends [infer A, ...infer B] ? B : S; \n\
         const v: F<[symbol, S]> = null!;",
    ] {
        rooted_at_alias(body);
    }
}

#[test]
fn a_check_no_value_fits_takes_the_false_branch() {
    // By the shapes of the two types alone, whatever the alias is.
    for body in [
        "type F<T> = T extends string ? S : symbol; const v: F<{ a: S }> = null!;",
        "type F<T> = T extends { a: S } ? symbol : 1; const v: F<undefined> = null!;",
        "type F<T> = T extends { a: S } ? 1 : symbol; const v: F<null> = null!;",
        "type F<T> = T extends { b: S } ? symbol : 1; const v: F<{ a: S }> = null!;",
        "type F<T> = T extends { length: S } ? symbol : 1; const v: F<string> = null!;",
        "type F<T> = T extends { len: S } ? symbol : 1; const v: F<string> = null!;",
        r#"type F<T> = T extends "a" ? symbol : S; const v: F<{ a: 1 }> = null!;"#,
        "type F<T> = T extends {} ? symbol : S; const v: F<string> = null!;",
        "type F<T> = T extends string ? symbol : S; const v: F<any> = null!;",
        "type F<T> = T extends string ? symbol : symbol; const v: [F<never>, S] = null!;",
        r#"type F<T> = T extends string ? S : symbol; const v: F<"a" | "b"> = null!;"#,
        r#"type F<T> = T extends string ? S : symbol; const v: F<"a" | 1> = null!;"#,
        "type F<T> = T extends { b: 1 } ? symbol : 1; const v: F<{ a: S }> = null!;",
        "type F<T> = T extends { b: S } ? symbol : 1; const v: F<{ a: 1 }> = null!;",
        "function g<T>(t: T): void { const v: { [K in keyof T]: S } extends { b: S } ? symbol : 1 = null!; }",
        "const v: { a: S } extends { a: S } ? symbol : 1 = null!;",
        "type D = S extends number ? symbol : 1; class C { s = 1; } interface N { b: D extends C ? symbol : number }",
        r#"type D = S extends number ? symbol : { a: 1 }; interface N { b: "x" extends D ? symbol : number }"#,
        "type D = S extends number ? symbol : 1; interface G<T> { t: T } interface N { b: G<D extends { a: 1 } ? symbol : 1> }",
    ] {
        refused_as_once_fixed(body);
    }
    for body in [
        "type F<T> = T extends { a: S } ? 2 : 1; const v: F<undefined> = null!;",
        "type F<T> = T extends { a: S } ? 2 : 1; const v: F<{ a: S }> = null!;",
        "type F<T> = T extends { b: S } ? 2 : 1; const v: F<{ a: S }> = null!;",
        "type F<T> = T extends { b: S } ? 2 : 1; const v: F<{ a: 1 }> = null!;",
        "type F<T> = T extends { b: 1 } ? 2 : 1; const v: F<{ a: S }> = null!;",
        "const v: { a: S } extends { b: S } ? symbol : 1 = null!;",
        "const v: undefined extends { b: S } ? symbol : 1 = null!;",
        "type G<T> = { a: T; s: S } extends { b: S } ? symbol : 1; const v: G<number> = null!;",
        "const v: [S] extends { 1: S } ? symbol : 1 = null!;",
        "const v: (() => S) extends { b: S } ? symbol : 1 = null!;",
        "const v: { [k: string]: S } extends { b: S } ? symbol : 1 = null!;",
        "class K { b = 1; } const v: { a: S } extends K ? symbol : 1 = null!;",
        "type E = { a: S }; interface N { b: E extends { b: 1 } ? symbol : number }",
        "type E = { a: S }; type E2 = E; interface N { b: E2 extends string ? symbol : number }",
    ] {
        rooted_at_alias(body);
    }
}

#[test]
fn a_function_type_of_any_arguments_gives_its_result() {
    // `ReturnType`'s form, and the forms beside it.
    for body in [
        "type F<T> = T extends (...args: any) => infer R ? R : symbol; const v: F<(x: number) => S> = null!;",
        "type F<T> = T extends (...args: string[]) => infer R ? R : symbol; const v: F<(x: number) => S> = null!;",
        "type F<T> = T extends (x: any) => infer R ? R : symbol; const v: F<(x: number, y: number) => S> = null!;",
        "type F<T> = T extends (...args: any) => (infer R extends string) ? R : symbol; const v: F<(x: number) => S> = null!;",
        "type F<T> = T extends (...args: any) => infer R ? 1 : symbol; const v: F<(x: number) => S> = null!;",
        "type F<T> = T extends (...args: any) => infer R ? symbol : R; const v: F<(x: number) => S> = null!;",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn an_index_signature_of_the_alias_is_rooted_at_it() {
    // Of an interface, its base or a type literal, read by a name or an
    // element access; one of its own beside it, or of no written type.
    for body in [
        r#"interface A { [a: string]: {} } interface B extends A { [a: string]: S; } var b: B = null!; b[""];"#,
        "interface B { [a: string]: S; [b: symbol]: S; } const b: B = null!;",
        "interface B { [a: string]: symbol | S; } const b: B = null!;",
        "type A = { [a: string]: S; [b: symbol]: S }; const b: A = null!; const c = [b.b];",
        "type A = { [a: string]: S }; const b: A = null!; const c = [b.b, [$Y]];",
        "type A = { [a: string]: symbol; }; const b: A = null!; const c = [b.b]; const d: S = null!;",
        "interface B { [a: string] } const b: B = null!;",
    ] {
        refused_as_once_fixed(body);
    }
    for body in [
        r#"interface B { [a: string]: S; } const b: B = null!; b["a"]; const c = [b["b"]];"#,
        r#"interface B { [a: string]: S; m: S } const b: B = null!; const c = [b["b"]];"#,
        "interface A<T> { [a: string]: T; } interface B extends A<S> { } const b: B = null!;",
        "interface A { [a: string]: S; } interface B extends A { b: S } const b: B = null!; const c = [b.b];",
        "type A = { [a: string]: S }; const b: A = null!; const c = [b.b];",
    ] {
        rooted_at_alias(body);
    }
}

#[test]
fn a_flow_reaches_a_closures_read_only_past_the_last_assignment() {
    for body in [
        "const x: S | symbol = $C; const f = () => { const v = [x]; };",
        "let x: S | symbol = $C; const f = () => { const v = [x]; }; x = $Y;",
        "let x: S | symbol = $Y; x = $C; const f = () => { const v = [x]; };",
        "let x: S | symbol = $C; function f() { const v = [x]; }",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn a_flow_is_of_every_path_to_the_read() {
    // Branches, a loop, a `switch`, a `try` and its `finally`.
    for body in [
        "function f(c: boolean) { let x: S | symbol; if (c) { x = $C; } else { x = $Y; } const v = [x]; }",
        "function f(c: boolean) { let x: S | symbol; if (c) { x = $C; } else { x = $C; } const v = [x]; }",
        "function f(c: boolean) { let x: S | symbol = $C; while (c) { const v = [x]; x = $Y; } }",
        "function f(n: number) { let x: S | symbol; switch (n) { case 1: x = $C; break; default: x = $C; } const v = [x]; }",
        "function f() { let x: S | symbol = $Y; try { x = $C; } catch { x = $C; } const v = [x]; }",
        "function f() { let x: S | symbol = $Y; try { x = $C; } finally { const v = [x]; } }",
        "function f(c: boolean) { let x: S | symbol = $Y; try { if (c) { return; } x = $C; } finally { } const v = [x]; }",
        "function f(x: S | symbol) { x = $C; const v = [x]; }",
        "const [x]: [S | symbol] = [$C]; const v = [x];",
    ] {
        refused_as_once_fixed(body);
    }
    rooted_at_alias(r#"function f() { let x: S | string = "a"; x += "b"; const v = [x, $C]; }"#);
}

#[test]
fn an_assignment_target_selects_of_what_it_is_assigned() {
    for body in [
        "function f() { let x: S | symbol; ({ a: x } = { a: $C, b: $Y }); const v = [x]; }",
        "function f() { let x: S | symbol; ({ x } = { x: $C }); const v = [x]; }",
        "function f() { let x: S | symbol; [[x]] = [[$C]]; const v = [x]; }",
        "function f() { let x: S | symbol; (x satisfies S | symbol) = $C; const v = [x]; }",
        "function f() { let x: S | symbol; (x) = $C; const v = [x]; }",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn an_evolving_array_is_of_its_own_mutations() {
    for body in [
        "function f() { const x = []; const y = []; y.push($Y); x.push($C); const v = [x]; }",
        "function f() { const x = []; x[0] = $C; x[1] = $Y; const v = [x]; }",
        "function f() { const x = []; x.unshift($Y); x.push($C); const v = [x]; }",
    ] {
        refused_as_once_fixed(body);
    }
    for body in [
        "function f() { const x = []; x[0] = $C; const v = [x]; }",
        "function f() { const x = []; x.push(...[$C]); const v = [x]; }",
    ] {
        rooted_at_alias(body);
    }
}

#[test]
fn a_short_circuit_is_of_the_operands_its_types_leave() {
    for body in [
        "const v = [{ a: $C } || $Y];",
        "const v = [{ a: $Y } && $C];",
        "const v = [{ a: $C } ?? $Y];",
        "function f(a: S | undefined) { const v = [a ?? $Y]; }",
        "function f(a: S) { const v = [a || $Y]; }",
        "function f(a: S) { const v = [a && $Y]; }",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn a_call_of_written_type_arguments_is_of_them_and_the_defaults() {
    for body in [
        "function id<T>(x: unknown): T { return null!; } const v = [id<S>($Y)];",
        "function id<T>(x: unknown): T { return null!; } const v = [id<symbol>($C)];",
        "function id<T, U = symbol>(x: T): U { return null!; } const v = [id<S>($C)];",
        "type F<T, U = symbol> = T; function f<T, U = symbol>(x: T): U { return null!; } const v = [f<S>($C)];",
        "function f<T, U = symbol>(x: T): T { return null!; } const v = [f<S>($C)];",
        "class K<T, U = symbol> { u: U = null!; constructor(x: T) {} } const v = [new K<S>($C)];",
    ] {
        refused_as_once_fixed(body);
    }
    rooted_at_alias("function f<T, U = T>(x: T): U { return null!; } const v = [f<S>($C)];");
}

#[test]
fn an_unannotated_field_is_of_its_initializer() {
    for body in [
        "class K { f = $C; g = [$Y].length; m() { return [this.f]; } }",
        "class K { f = [$C, $Y]; m() { return [this.f]; } }",
        "class K { f: S = $C; m() { return [this.f, $Y]; } }",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn a_unions_members_are_lowered_in_the_checkers_order() {
    for body in [
        "class K<T> { t: T = null!; } interface Q { s: symbol } type U = symbol | K<Q> | S; const v: U = null!;",
        "class K<T> { t: T = null!; a: S = null!; } const v: K<symbol> | S | 1 = null!;",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn a_static_this_as_a_value_is_the_class() {
    for body in [
        "class K { s: S = null!; static m(): typeof K { return this; } }",
        "class K { s: S = null!; static m() { return () => this; } }",
        "class K { s: S = null!; static m() { return function (this: number) { return [this]; }; } }",
        "class K { s = 1; static m() { const v = this; } }",
    ] {
        refused_as_once_fixed(body);
    }
    rooted_at_alias(
        "class K { s: S = null!; m(): this { return this; } n() { return [this.m()]; } }",
    );
}

#[test]
fn an_error_in_an_operand_stops_the_search_where_the_walk_stopped() {
    // (TypeScript reports the unknown names and the wrong arguments.)
    for body in [
        "function k(a: unknown, b: unknown): number { return 1; } const v = k($R, [nope]);",
        "function k(a: unknown, b: unknown): number { return 1; } const v = k(nope, $R);",
        "function k(a: unknown, b: unknown): number { return 1; } const v = k([$C, [nope]], [$C, $R]);",
        "function k(a: unknown, b: unknown): number { return 1; } const v = k([nope, $R], $R);",
        r#"function k(a: number, b: unknown): number { return 1; } const v = k("a", $R);"#,
        "function k(a: string, b: unknown): number { return 1; } const v = k(true, [$C, $R]);",
    ] {
        refused_as_once_fixed(body);
    }
}

// ---------------------------------------------------------------------
// A root of a written `any`
// ---------------------------------------------------------------------

#[test]
fn a_type_made_of_a_refused_any_is_refused_as_once_fixed() {
    // A `ReturnType`, a union an `any` takes whole.
    for body in [
        "type B = { a: S }; const v = [(1 as unknown as ReturnType<() => B>)];",
        "type B = { a: S }; const v: ReturnType<() => B> = null!;",
        "type B = { a: S; q: Q }; interface Q { s: symbol } const v: ReturnType<() => B> = null!;",
        "const v: ReturnType<() => S> = null!;",
        "interface N { a: ReturnType<() => S> }",
        "interface N { a: ReturnType<() => S>; b: undefined }",
        r#"type A = { a: S; n: number }; const v0: ((A)[] | S) = null!; const w = (v0 ?? "s");"#,
        "type A = { a: S; n: number }; const v: ReturnType<() => A> = null!;",
        "type E = 1 | { a: S }; const v = [{ a: 1 as unknown as ReturnType<() => E> }];",
        "const v = { m() { return 1; }, c: null! as unknown as (undefined | S) };",
        "const v: any | S = null!; const w = [v];",
    ] {
        beside_any_as_once_fixed(body);
    }
}

#[test]
fn an_unannotated_parameter_of_a_refused_any_context_is_rooted_at_it() {
    for body in [
        "const f: (o: S) => void = (o) => {};",
        "const f: (o: S, n: number) => void = (o, n) => { const z = [o, n]; };",
        "let f: { g(o: number): S }; f = { g(o) { return $C; } };",
        "class A { x: S = null!; } let f: { g(o: A): S; h(o: A, v: S): void }; function i() { f = { g(o) { return o.x; }, h(o, v) { o.x = v; } }; }",
        "interface P { a: S } const f: (o: P) => void = ({ a, ...r }) => {};",
        "interface P { a: S; b: number } const f: (o: P & { c?: S }) => S = ({ c, b = 1, ...r }) => f({ a: b, ...r });",
        "class A { x: S = null!; } const f: { g(o: A): S } = { g(o) { return o.x; } };",
        "class A { x: S = null!; } const f: { g(o: A): void } = { g(o) { const z = [o.x]; } };",
    ] {
        beside_any_as_once_fixed(body);
    }
}

#[test]
fn an_any_a_declaration_writes_is_reported_there() {
    // Of a forwarding body, a result, a default.
    for body in [
        "type Bar<X, Y> = () => [X, Y]; type Foo<Y> = Bar<any, Y>; const y = (x: Foo<string>) => 1;",
        "type Bar<X, Y> = [X, Y]; type Foo<Y> = Bar<any, Y>; const y = (x: Foo<string>) => 1;",
        "type Foo<Y> = () => [any, Y]; const y = (x: Foo<string>) => 1;",
        "type Foo<Y> = { a: any; y: Y }; const y = (x: Foo<string>) => 1;",
        "type Foo<Y> = Y | any; const y = (x: Foo<string>) => 1;",
        "interface F<T> { (props: T): any; }\n\
         const P: F<number> = (n) => C(n);\n\
         const C: F<number> = (n) => `name`;",
        "type Con<I, C = any> = { c: C; i: I };\n\
         function f(x: Con<{}>): void { }",
        "type Con<I, C = any> = { c: C } & { i: I };\n\
         function f(x: Con<{}>): void { }",
        "type D<T, U = any> = T; function f(x: D<S>, y: D<symbol>): void {}",
    ] {
        beside_any_as_once_fixed(body);
    }
}
// ---------------------------------------------------------------------
// Fail-safe: what the walk leaves whole (I-2124)
// ---------------------------------------------------------------------

#[test]
fn a_form_the_walk_does_not_decide_stays_refused_beside_the_alias() {
    // A conditional no shape decides: of an optional property, of an
    // `infer` of a constraint.
    refused_beyond_the_fixed(
        "type F<T> = T extends { b?: S } ? symbol : 1;\nconst v: F<{ a: S }> = null!;",
        "F<{ a: S }>",
    );
    refused_beyond_the_fixed(
        "type F<T> = T extends [infer A extends string, infer B] ? A : S;\n\
         const v: F<[symbol, 1]> = null!;",
        "F<[symbol, 1]>",
    );
    // One of the alias itself: what it is fixed to decides it.
    refused_beyond_the_fixed(
        "interface N { b: S extends { b: 1 } ? symbol : 1 }",
        "S extends { b: 1 } ? symbol : 1",
    );
    // A pattern whose iterated values are taken whole.
    refused_beyond_the_fixed(
        "function f() { let x: S | symbol; for ([x] of [[$C]]) { const v = [x]; } }",
        "[x]",
    );
}

// ---------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------

#[test]
fn a_search_past_nested_operands_is_bounded() {
    // Each literal around a rooted use lowers its elements each, and each
    // has a sibling of its own.
    let depth = 200;
    let mut body = String::from("const v = ");
    body.push_str(&"[".repeat(depth));
    body.push_str("$C");
    body.push_str(&", $R]".repeat(depth));
    body.push(';');
    bounded_as_once_fixed(&body);
    // One statement of many operands past a rooted one.
    let mut body = String::from("const v = [[$C]");
    for _ in 0..5_000 {
        body.push_str(", [$C], $R");
    }
    body.push_str("];");
    bounded_as_once_fixed(&body);
    // Many errors in the operands past it.
    let mut body = String::from(
        "function k(...a: unknown[]): number { return 1; }\nconst v = [k([$C]), k([$C, nope], $R)",
    );
    for _ in 0..1_000 {
        body.push_str(", k([$C, nope], $R)");
    }
    body.push_str("];");
    bounded_as_once_fixed(&body);
}

#[test]
fn a_flow_of_many_assignments_and_reads_is_bounded() {
    // Each read's walk ends at the one before it.
    let mut body = String::from("function f() { const x = []; let y: S | symbol = $C;\n");
    for index in 0..2_000 {
        writeln!(
            body,
            "x.push($C); const a{index} = [x]; y = $C; const b{index} = [y];"
        )
        .unwrap();
    }
    body.push('}');
    bounded_as_once_fixed(&body);
    // `finally` blocks one after another, and one in another.
    let mut body = String::from("function f() { let y: S | symbol = $Y;\n");
    for index in 0..500 {
        writeln!(
            body,
            "try {{ y = $C; }} finally {{ const a{index} = 1; }} const b{index} = [y];"
        )
        .unwrap();
    }
    body.push_str("}\nfunction g() { let y: S | symbol = $Y;\n");
    let depth = 60;
    body.push_str(&"try { y = $C; } finally { ".repeat(depth));
    body.push_str("const v = [y];");
    body.push_str(&"}".repeat(depth));
    body.push_str("const w = [y]; }");
    bounded(&body);
}

#[test]
fn a_nested_or_a_wide_conditional_is_bounded() {
    // `infer`s of nested true branches (deeper, the declaration alone
    // takes the time, with no alias at all: I-133).
    let depth = 10;
    let mut body = String::from("type F<T> = ");
    for index in 0..depth {
        write!(
            body,
            "T extends [infer A{index}, infer B{index}] ? [A{index}, "
        )
        .unwrap();
    }
    body.push('1');
    body.push_str(&"] : 1".repeat(depth));
    body.push_str(";\nconst v: F<[S, 1]> = null!;");
    bounded(&body);
    // A tuple of many `infer`s, and a check by many properties, each
    // applied many times.
    let wide = 500;
    let infers = |of: &str| {
        (0..wide)
            .map(|index| format!("{of}{index}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut body = format!(
        "type F<T> = T extends [{}] ? A0 : symbol;\ntype G<T> = T extends {{ {}: S }} ? symbol : 1;\n",
        infers("infer A"),
        infers("p").replace(", ", ": S, ")
    );
    let tuple = vec!["S"; wide].join(", ");
    for index in 0..100 {
        writeln!(
            body,
            "const v{index}: F<[{tuple}]> = null!; const w{index}: G<{{ q: S }}> = null!;"
        )
        .unwrap();
    }
    bounded(&body);
}

#[test]
fn a_literal_nested_deep_in_a_generic_function_is_bounded() {
    let depth = 200;
    let body = format!(
        "const g = <T>(t: T) => {{ const v = [$C, {}1{}]; return t; }};",
        "[".repeat(depth),
        "]".repeat(depth)
    );
    bounded(&body);
}

#[test]
fn spreads_over_wide_sources_are_bounded() {
    // Each spread's source by its written members, or by its type's.
    let mut body = String::from("class K {");
    for index in 0..500 {
        write!(body, " p{index}: S = null!;").unwrap();
    }
    body.push_str(" }\nconst s = { p1: $Y };\nconst o = { ...s");
    body.push_str(&", ...new K()".repeat(300));
    body.push_str(" };");
    bounded_as_once_fixed(&body);
}

#[test]
fn declarations_refused_through_a_chain_of_others_are_bounded() {
    // Each declaration written of the one before it twice, so of `2^n`
    // paths to the alias.
    let mut body = String::from("interface I0<T> { a: S; b: T }\n");
    let count = 400;
    for index in 1..count {
        let of = index - 1;
        writeln!(body, "interface I{index}<T> {{ a: I{of}<T>; b: I{of}<T> }}").unwrap();
    }
    writeln!(body, "const v: I{}<symbol> = null!;", count - 1).unwrap();
    bounded(&body);
    // Many uses of one.
    let mut body = String::from(
        "interface I<T> { a: S; b: T }\ninterface J<T> { i: I<T> }\nclass K<T> { a: S = null!; b: T = null!; }\n",
    );
    for index in 0..1_000 {
        writeln!(
            body,
            "const v{index}: J<symbol> = null!; const w{index} = new K<symbol>();"
        )
        .unwrap();
    }
    bounded_as_once_fixed(&body);
}

#[test]
fn a_node_the_source_leaves_out_beside_the_alias_is_the_pins_error_alone() {
    // A member with no type, a method, an accessor or a function with no
    // body, an index signature with no type: the walks read past what the
    // parser found missing.
    for body in [
        "const v: { a: S; b } extends { a: S } ? S : 1 = null!;",
        "const v: { a: S } extends { b } ? S : 1 = null!;",
        "type F<T> = T extends (1 extends 1 ? { a: infer A } : never) ? A : never;\nconst v: F<{ a: S; b; c }> = null!;",
        "type F<T> = T extends (x, y: infer A) => void ? A : never;\nconst v: F<(x: S, y) => void> = null!;",
        "const o = { m(): S };",
        "const o = { m(), get g(): S, n: [$C] };\nconst v = o.m();",
        "interface I { [x: string]; a: S }\nconst v: I = null!;",
        "class C { x: S = null!; m(): S; get g(): S; static s() }\nconst c = new C();\nconst v = [c.m(), c.g, C.s()];",
    ] {
        let source = program("symbol", body);
        let found = typecheck_to_typed_ast(&source, FileId(4)).1;
        assert!(!found.is_empty(), "{body}");
        for diagnostic in found {
            assert!(
                !diagnostic.message.contains("internal"),
                "{body}\n{}",
                diagnostic.message
            );
        }
    }
}

// ---------------------------------------------------------------------
// The review's programs (INT-114, round 1)
// ---------------------------------------------------------------------

/// The places of `body` beside `type S = <object>`, an object type that
/// writes `symbol`, those in the alias taken out; and those beside the same
/// type of `number`.
fn beside_object(object: &str, body: &str) -> [Vec<(usize, usize, String)>; 2] {
    let alias = ALIAS.start..ALIAS.start + object.len();
    let found = places(&program(object, body));
    let (of_alias, found): (Vec<_>, Vec<_>) = found
        .into_iter()
        .partition(|(start, end, _)| alias.start <= *start && *end <= alias.end);
    assert!(!of_alias.is_empty(), "the alias is not refused: {body}");
    [
        found,
        places(&program(&object.replace("symbol", "number"), body)),
    ]
}

/// Asserts that `body` beside `type S = <object>` is refused where it is
/// once the alias's `symbol` is a `number`.
fn beside_object_as_once_fixed(object: &str, body: &str) {
    let [found, fixed] = beside_object(object, body);
    assert_eq!(found, fixed, "{object}: {body}");
}

#[test]
fn a_member_read_of_an_alias_of_an_object_type_is_the_alias_s() {
    // Read off a value of the alias, or through a declaration that writes
    // it: the walk past the read finds what is beside it.
    for body in [
        "function k(...a: unknown[]): number { return 1; }\nconst v: S = null!; k(v.b, $R);",
        "const v: S = null!; [v.b];",
        "const v: S = null!; const s = `${[v.b]}${$R}`;",
        "interface J { s: S } const j: J = null!; const w = [j.s.b]; const x = [j.s.b, $Y];",
        "class J { s: S = null!; } const j = new J(); function f() { return j.s.b; } f();",
        "const v: S = null!; const { b } = v; [b]; const x = [b, $R];",
        // Not the alias's: a part of the use's own.
        "const v: S = null!; const w: symbol = v.b as unknown as symbol; [w];",
    ] {
        beside_object_as_once_fixed("{ b: symbol }", body);
    }
    // A method's result, an accessor's type, an element.
    for (object, body) in [
        (
            "{ m(): symbol }",
            "const v: S = null!; v.m(); [v.m()]; [v.m(), $Y];",
        ),
        ("{ get b(): symbol }", "const v: S = null!; v.b; [v.b, $R];"),
        (
            "{ get b(): symbol; set b(x: symbol) }",
            "const v: S = null!; [v.b];",
        ),
        ("symbol[]", "const v: S = null!; [v[0]]; [v[0], $R];"),
        (
            "{ [k: string]: symbol }",
            "const v: S = null!; [v.q]; [v.q, $Y];",
        ),
    ] {
        beside_object_as_once_fixed(object, body);
    }
}

#[test]
fn an_accessor_read_is_of_the_type_its_getter_writes() {
    rooted_at_alias("class C { get b(): S { return null!; } }\n[new C().b];");
    refused_as_once_fixed("interface C { get b(): S; set b(x: S) }\n[(null! as C).b];");
    refused_as_once_fixed("interface C { set b(x: S); get b(): S }\n[(null! as C).b];");
    refused_as_once_fixed("class C { get b(): S | symbol { return null!; } }\n[new C().b];");
}

#[test]
fn an_object_alias_in_an_index_signature_of_a_generic_alias_is_a_root() {
    // The generic alias is refused through the alias alone, so that its
    // application to a part refused for itself is refused there.
    for body in [
        "type G<T> = { p: { [k: string]: S }; t: T };\nconst v = null! as G<symbol>;",
        "type G<T> = { p: { [k: string]: S }; t: T };\nconst v: G<symbol> = null!;",
        "type G<T> = { p: { [k: string]: S }; t: T };\nconst v: G<number> = null!;",
    ] {
        beside_object_as_once_fixed("{ b: symbol }", body);
        let [found, fixed] = both(body);
        assert_eq!(found, fixed, "{body}");
    }
}

#[test]
fn an_operator_opens_a_declaration_refused_otherwise() {
    // `Q` is refused for its own member: an intersection with it, or a
    // mapped type of it, is of that member's type.
    let q = "interface Q { q: symbol }\ninterface I { s: S }\n";
    for body in [
        "interface X { p: I & Q }",
        "class C { p: { a: S } & Q = null!; }",
        "interface X { p: { a: Partial<Q>; s: S } }",
        "type M = { p: S; r: Partial<Q> };",
        "const v: [I & Q, symbol] = null!;",
        "const v: [Omit<Q, \"z\">, S, symbol] = null!;",
        "const v: [Pick<Q, \"q\">, S, symbol] = null!;",
        "const v: I & Q = null!;",
        "interface X { p: S; r: { a: I & Q } }",
        "const v: [Partial<Q>, S] = null!; const w = [null! as { a: S } & Q];",
        "type G<T> = { a: T; s: S }; const w: G<Partial<Q>> = null!; const x: G<Q & { z: 1 }> = null!;",
        // Held whole, it stays that declaration's refusal.
        "interface X { p: S; r: Q[] } interface Z { p: S; r: Q | 1 } interface W { p: S; r: { q: Q } }",
        "type G<T> = { a: T; s: S }; const v: G<Q> = null!;",
        "type D = 1 extends 1 ? { a: Q; s: S } : 1; const v: D = null!; const w: [Q[\"q\"], S] = null!;",
    ] {
        refused_as_once_fixed(&format!("{q}{body}"));
    }
}

#[test]
fn a_union_in_parentheses_is_taken_in_the_order_of_the_whole() {
    let q = "interface I { s: S }\ninterface Q { q: symbol }\n";
    for body in [
        "const v: (I | Q) | symbol = null!;",
        "const v: (S | Q) | symbol = null!;",
        "const v: I | Q | symbol = null!;",
        "type U = S | { a: symbol }; const v: Q | U | symbol = null!; const w: (Q | S) | (symbol | S) = null!;",
    ] {
        refused_as_once_fixed(&format!("{q}{body}"));
    }
}

#[test]
fn a_part_of_its_own_in_an_argument_of_an_extends_is_refused_there() {
    let base = "class P<U> { p: U = null!; m(): U { return null!; } }\n";
    for body in [
        "class C extends P<S | symbol> {} const v = [new C().p];",
        "class C extends P<[S, symbol]> {} const v = [new C().p];",
        "class C extends P<S | symbol> {} const v = [new C().m()]; const c: C = null!; const w = c.p;",
    ] {
        refused_as_once_fixed(&format!("{base}{body}"));
    }
    rooted_at_alias(&format!(
        "{base}class C extends P<S> {{}} const v = [new C().p];"
    ));
}

#[test]
fn an_argument_read_off_a_rooted_declaration_is_the_alias_s() {
    let g = "interface G<T> { s: S; t: T }\nclass H<T> { s: S = null!; t: T = null!; }\n";
    for body in [
        "class C extends H<keyof G<symbol>> { q() { return $R; } }",
        "function g<T>(x: T, s: S): T { return x; } const v = g<keyof G<symbol>>(\"s\", null!);",
        "function gs(): S { return null!; } class C extends H<ReturnType<typeof gs>> {}",
        "class C extends H<G<symbol>[\"s\"]> {}",
        "interface I extends G<1> { c: Extract<S, 1> }",
    ] {
        let [found, fixed] = both(&format!("{g}{body}"));
        assert_eq!(found, fixed, "{body}");
    }
}

#[test]
fn a_type_asked_before_its_declarations_are_settled_keeps_its_answer() {
    // The class's entry and its body must agree: an answer that changed
    // between them made a tree of no meaning (an internal failure).
    for body in [
        "class K<T> { g() { return this; } m(): Extract<C, 1> { return null!; } }\n\
         type A = 1 | S;\nclass C extends K<1> { s: Pick<{ a: A }, \"a\"> = null!; }",
        "class K<T> { g() { return this; } m(): Extract<C | null, null> { return null!; } }\n\
         type A = 1 | S;\nclass C extends K<1> { s: Pick<{ a: A }, \"a\"> = null!; }",
        "class K<T> { g() { return this; } m(): Extract<C, 1> { return null!; } }\n\
         class C extends K<1> { s: S = null!; }",
        "class K { m(): Extract<C, 1> { return null!; } }\nclass C { s: S = null!; }",
        "class K { m(): Exclude<C, C> { return null!; } }\ninterface C { s: S }",
    ] {
        let [found, fixed] = both(body);
        assert_eq!(found, fixed, "{body}");
    }
}

#[test]
fn a_value_the_alias_decides_is_refused_once_where_it_is_declared() {
    // `S extends number ? symbol : 1`: `1` beside the alias, a `symbol` in
    // the fixed program.
    let decided = "null! as (S extends number ? symbol : 1)";
    for body in [
        // A function's result, and its uses.
        format!("const v = {decided}; function f() {{ return [v]; }} f();"),
        format!("function f() {{ return {decided}; }} f(); const g = f; g(); [g()];"),
        format!("const f = () => {decided}; f();"),
        format!("const v = {decided}; function f(x: number) {{ return v; }} f(1); [f(1)];"),
        format!("const v = {decided}; function f(x = v) {{ return 1; }} f();"),
        format!("const o = {{ m() {{ return {decided}; }} }}; o.m(); [o.m()];"),
        "function f(): S extends number ? symbol : 1 { return null!; } const g = f; [f()];"
            .to_string(),
        // A generic function's, by its argument.
        format!("const v = {decided}; function id<T>(x: T): T {{ return x; }} id(v); [id(v)];"),
        // An index signature's.
        "interface I { [k: string]: S extends number ? symbol : 1 } const v = null! as I;"
            .to_string(),
    ] {
        refused_as_once_fixed(&body);
    }
}

#[test]
fn the_error_of_a_value_the_alias_decides_names_the_type_that_holds_the_alias() {
    let source = program(
        "symbol",
        "const v = null! as (S extends number ? symbol : 1); const w = [v];",
    );
    let messages: Vec<String> = typecheck_to_typed_ast(&source, FILE)
        .1
        .iter()
        .map(|diagnostic| diagnostic.message.clone())
        .collect();
    assert!(
        messages.iter().any(|message| message
            == "this compiler cannot lower the type of `[v]`, which the refused type alias in \
                `(S extends number ? symbol : 1)` decides, to the runtime's typed AST yet"),
        "{messages:?}"
    );
}

#[test]
fn a_recursive_utility_type_in_a_generic_signature_has_one_alias() {
    // With no refused alias (I-2125): the closure's own type and its result
    // name the same synthesized alias.
    for body in [
        "type D = 1 extends 2 ? 1 : Pick<{ a: D }, \"a\">;\n\
         { function f<T>(q: T): { a: D } { return null!; } const d: { a: D } = f(1); \
         function g<U>(q: U): { a: D } { return f(q); } g<string>(\"a\"); }",
        "type D = 1 extends 2 ? 1 : Pick<{ a: D }, \"a\">; type P<T> = { a: D };\n\
         const f = <T>(q: T): P<T> => null!;",
    ] {
        assert_eq!(places(&program("number", body)), vec![], "{body}");
    }
}

#[test]
fn reads_in_the_branches_of_many_ifs_are_bounded() {
    // Two branches join after each `if`: `2^n` paths to the value.
    for (declared, assigned) in [
        ("const y = [];", "y.push($C);"),
        ("let y;", "y = $C;"),
        ("let y: S | symbol = $Y;", "y = $C;"),
    ] {
        let mut body = format!("function f(c: boolean) {{ {declared} {assigned}\n");
        for _ in 0..40 {
            body.push_str("if (c) { const a = [y]; } else { const b = [y]; }\n");
        }
        body.push_str("const last = [y, $R]; }");
        bounded_as_once_fixed(&body);
    }
}

#[test]
fn many_aliases_of_nested_infers_are_bounded() {
    // Each is asked of at each level of the ones it is in.
    let depth = 12;
    let mut body = String::new();
    for alias in 0..50 {
        write!(body, "type X{alias}<T> = ").unwrap();
        for index in 0..depth {
            write!(body, "T extends [infer A{index}, 1] ? ").unwrap();
        }
        body.push('S');
        body.push_str(&" : 1".repeat(depth));
        writeln!(body, ";\nconst v{alias}: X{alias}<[S, 1]> = null!;").unwrap();
    }
    body.push_str(LATER);
    rooted_and_bounded(&body);
}

#[test]
fn a_conditional_of_a_branch_refused_through_another_declaration_hides_no_part_beside_it() {
    // The alias decides the branch, which is not told: only one of them is
    // of the refused `Q`.
    let q = "interface Q { s: symbol }\ntype A = { a: S; n: number };\n";
    for body in [
        "const o: { a: (1 extends S ? A : Q); b: symbol } = null!;",
        "const o: { a: (1 extends S ? S : Q); b: symbol } = null!;",
        "const o: { a: (S extends 1 ? Q : S); b: symbol } = null!;",
        "const o: { a: (1 extends S ? A : Q); b: Exclude<symbol, S> } = null!;",
        "type F<T> = T extends 1 ? Q : T; const o: { a: F<S>; b: symbol } = null!;",
    ] {
        refused_as_once_fixed(&format!("{q}{body}"));
    }
}

#[test]
fn past_the_walks_budget_no_application_is_refused_for_its_arguments() {
    // The walks' budget is spent on the uses before: each use of a
    // declaration refused through the alias is then that refusal's, as is
    // each use of no part of its own.
    let mut members = String::new();
    for index in 0..1_000 {
        write!(members, " p{index}: number;").unwrap();
    }
    let mut body = format!("interface W {{{members} }}\nclass B<T> {{ a: S = null!; }}\n");
    for index in 0..1_200 {
        writeln!(body, "const v{index} = new B<W>();").unwrap();
    }
    body.push_str(
        "class G<T> { a: S = null!; t: T = null!; m<U>(u: U): U { return u; } }\n\
         class H extends G<number> { h: number = 1; }\ninterface I<T> { a: S; t: T }\n\
         function gen<U>(u: U, s: S): U { return u; }\n\
         function k(): void {\n const a = gen<number>(1, null!); const g = [new G<number>()];\n\
         const h: I<number>[] = []; const e = new H(); const f = new G<number>().m<number>(1); }",
    );
    let from = ALIAS.end + body.find("class G").unwrap();
    let past: Vec<_> = places(&program("symbol", &body))
        .into_iter()
        .filter(|(start, ..)| *start > from)
        .collect();
    assert_eq!(past, vec![]);
}

#[test]
fn an_intersection_no_value_is_of_holds_no_part() {
    // It is `never`, which the fixed program lowers.
    let declared = "class A { a: S = null!; private p = 1; }\n\
         class B { q: symbol = null!; private p = 1; }\n\
         interface I { a: S; k: 1 }\ninterface J { q: symbol; k: 2 }\n";
    for body in [
        "function f(x: A & B) { return 1; }",
        "function f(x: A & B) { return [x]; }",
        "function f(x: I & J) { return 1; } const v: [I & J, S] = null!;",
        "const v: [J & { k: 1 }, S] = null!; const w: [Partial<J & { k: 1 }>, S] = null!;",
    ] {
        refused_as_once_fixed(&format!("{declared}{body}"));
    }
}

#[test]
fn an_intersection_with_an_interface_of_its_this_type_is_no_error_of_its_own() {
    // An interface's `this` is the intersection's own type in what is built,
    // which lowers since INT-461.
    rooted_at_alias("interface A { p?: this }\ntype X = A & { b?: S };\nfunction f(items: X[]) {}");
    rooted_at_alias(
        "interface A { a: string; getA: this[\"a\"] }\ntype X = (A & { b: S })[\"getA\"];",
    );
}

/// Uses of the alias alone, refused as their own past the walks' budget.
const LATER: &str = "const later: S[] = [$C];\nconst last = [{ a: $C }];";

/// Asserts that `body` beside the alias is refused for the alias alone, in
/// under 20 seconds: the walks' budget is not spent before its end. (For a
/// body whose fixed program is slow for a reason of its own, I-2127.)
fn rooted_and_bounded(body: &str) {
    let started = Instant::now();
    let found = places(&program("symbol", body));
    let elapsed = started.elapsed();
    assert!(elapsed < Duration::from_secs(20), "{elapsed:?}");
    let found: Vec<(usize, usize)> = found.iter().map(|(start, end, _)| (*start, *end)).collect();
    assert_eq!(found, [(ALIAS.start, ALIAS.end)]);
}

#[test]
fn a_wide_class_spread_many_times_is_read_once() {
    let mut body = String::from("class K {");
    for index in 0..1_000 {
        write!(body, " p{index}: S = null!;").unwrap();
    }
    body.push_str(" }\nconst o = {");
    body.push_str(&" ...new K(),".repeat(1_000));
    body.push_str(" };\n");
    body.push_str(LATER);
    rooted_and_bounded(&body);
}

#[test]
fn a_chain_of_spreads_reads_no_source_no_later_member_overrides() {
    let mut body = String::from("const a0 = { z: $C };\n");
    for index in 1..750 {
        writeln!(
            body,
            "const a{index} = {{ ...a{}, x{index}: $C }};",
            index - 1
        )
        .unwrap();
    }
    body.push_str(LATER);
    rooted_and_bounded(&body);
}

#[test]
fn the_keys_of_a_wide_interface_are_read_once() {
    let mut body = String::from("interface W {");
    for index in 0..1_000 {
        write!(body, " p{index}: number;").unwrap();
    }
    body.push_str(" }\n");
    for index in 0..1_500 {
        writeln!(body, "const v{index}: [keyof W, S] = null!;").unwrap();
    }
    body.push_str(LATER);
    rooted_and_bounded(&body);
}

/// Declarations whose members, results and arguments the tests of
/// operator types read: each of a type argument `T` beside the alias.
const HOLDERS: &str = "class H<T> { t: T = null!; }
interface GI<T> { s: S; t: T }
class W<T> { s: S = null!; t: T = null!; m(): S { return null!; } }
class K { m(): S { return null!; } p: () => S = null!; g<U>(u: U): S { return null!; } }
interface B { ms(x: S, y: symbol): [S, symbol] }
function gs(): S { return null!; }
";

/// Asserts that the type `ty`, applied in an annotation, an `extends` and
/// a `new`, is refused where it is once the alias is fixed: beside a
/// `symbol`, an object type of one, and an `any` where `any_too`.
fn operator_as_once_fixed(ty: &str, any_too: bool) {
    for body in [
        format!("{HOLDERS}const v: {ty} = null!;"),
        format!("{HOLDERS}class X extends H<{ty}> {{}}"),
        format!("{HOLDERS}const v = new H<{ty}>(); [v.t];"),
    ] {
        let [found, fixed] = both(&body);
        assert_eq!(found, fixed, "{body}");
        beside_object_as_once_fixed("{ b: symbol }", &body);
        // (A `new` of an `any` argument is the checker's own `any`.)
        if any_too && !body.contains("new H") {
            beside_any_as_once_fixed(&body);
        }
    }
}

#[test]
fn a_mapped_type_of_an_application_is_of_the_members_it_keeps() {
    for ty in [
        "Pick<GI<symbol>, \"s\">",
        "Omit<GI<symbol>, \"t\">",
        "Partial<Pick<GI<symbol>, \"s\">>",
        "Pick<GI<symbol> & B, \"s\">",
        "Pick<[S, symbol], 0>",
        // Of the argument, or a member of its own: refused.
        "Pick<GI<symbol>, \"s\" | \"t\">",
        "Pick<GI<symbol>, \"t\">",
        "Omit<GI<symbol>, \"s\">",
        "Pick<[S, symbol], 1>",
        "Pick<GI<symbol> & B, \"ms\">",
    ] {
        operator_as_once_fixed(ty, true);
    }
}

#[test]
fn an_indexed_access_is_of_the_member_the_checker_finds() {
    for ty in [
        "W<symbol>[\"s\"]",
        "(GI<symbol> & B)[\"s\"]",
        "Partial<GI<symbol>>[\"s\"]",
        "Required<GI<symbol>>[\"s\"]",
        "keyof GI<symbol>",
        "keyof (GI<symbol> & B)",
        "W<symbol>[\"t\"]",
        "Partial<GI<symbol>>[\"t\"]",
        "GI<symbol>[\"s\" | \"t\"]",
    ] {
        operator_as_once_fixed(ty, true);
    }
}

#[test]
fn a_parameter_or_a_result_is_read_where_its_signature_is_declared() {
    for ty in [
        "Parameters<(x: S, y: symbol) => void>[0]",
        "Parameters<(x: S, ...y: symbol[]) => void>[0]",
        "Parameters<(this: symbol, x: S) => void>[0]",
        "Parameters<(x: S, y: symbol) => void>[\"length\"]",
        "ReturnType<typeof gs>",
        "ReturnType<K[\"m\"]>",
        "ReturnType<K[\"p\"]>",
        "ReturnType<K[\"g\"]>",
        "ReturnType<W<symbol>[\"m\"]>",
        "ReturnType<B[\"ms\"]>[0]",
        "Parameters<(x: S, y: symbol) => void>[1]",
        "Parameters<(x: S, ...y: symbol[]) => void>[1]",
        "Parameters<(x: S, y: symbol) => void>[number]",
        "ReturnType<B[\"ms\"]>[1]",
        "ReturnType<B[\"ms\"]>",
    ] {
        operator_as_once_fixed(ty, true);
    }
}

#[test]
fn the_result_of_overloads_is_the_last_ones() {
    for body in [
        "function go(x: S): S; function go(x: symbol): symbol; function go(x: unknown): unknown { return x; }\nclass X extends H<ReturnType<typeof go>> {}",
        "function go(x: symbol): symbol; function go(x: S): S; function go(x: unknown): unknown { return x; }\nclass X extends H<ReturnType<typeof go>> {}",
    ] {
        let body = format!("class H<T> {{ t: T = null!; }}\n{body}");
        refused_as_once_fixed(&body);
        beside_object_as_once_fixed("{ b: symbol }", &body);
    }
}

#[test]
fn a_distributed_union_is_of_the_members_the_condition_keeps() {
    for ty in [
        "Exclude<symbol | S, symbol>",
        "Exclude<S | (symbol | string), symbol>",
        "Exclude<symbol | S, symbol | S>",
        "Extract<symbol | S, S>",
        "NonNullable<S | null>",
        "Extract<symbol | S, symbol>",
        "Exclude<symbol | S, number>",
        "NonNullable<symbol | S>",
    ] {
        operator_as_once_fixed(ty, false);
    }
}

#[test]
fn a_conditional_alias_in_a_constructed_type_hides_no_later_argument() {
    beside_object_as_once_fixed(
        "{ b: symbol }",
        "function k(...a: unknown[]): number { return 1; }
class G<T> { s: S = null!; t: T = null!; }
type Cn<T> = T extends S ? 1 : T;
const v = new G<Cn<number>>(); k(v.t, $R);",
    );
}

#[test]
fn a_use_of_a_member_the_alias_decides_is_refused_in_the_member_alone() {
    // (The fixed program refuses the member at its name.)
    for used in ["[this.m()]", "{ a: this.m() }", "[this.p]"] {
        let body = format!(
            "class X {{ p = null! as (S extends number ? symbol : 1); m() {{ return null! as (S extends number ? symbol : 1); }} n() {{ return {used}; }} }}"
        );
        let [found, _] = both(&body);
        let found: Vec<&str> = found.iter().map(|(_, _, text)| text.as_str()).collect();
        assert!(!found.is_empty(), "{used}");
        assert!(
            found.iter().all(|text| text.contains("null! as")),
            "{used}: {found:#?}"
        );
    }
}

#[test]
fn a_declaration_refused_through_the_alias_is_of_itself() {
    for body in [
        "class C { s: S = null!; m(): number { return 1; } }\nconst v = (x: (C extends C ? S : symbol)) => true;",
        "interface C { s: S }\nconst v: (C extends C ? S : symbol) = null!;",
        "const v: (S extends S ? 1 : symbol) = null!;",
    ] {
        rooted_at_alias(body);
        beside_object_as_once_fixed("{ b: symbol }", body);
    }
    // Of other type arguments, it may not be.
    refused_as_once_fixed(
        "interface C<T> { s: S; t: T }\nconst v: (C<number> extends C<string> ? S : symbol) = null!;",
    );
}

#[test]
fn a_member_that_writes_an_any_is_no_part_of_what_reads_it() {
    // The declaration's `any` is the one error, beside no alias too.
    for body in [
        "interface I { a: any }\nconst w: Partial<I> = null!; [w];",
        "interface I { a: any[]; m(x: any): number }\nconst w: Pick<I, \"a\"> = null!; const x: (I & { b: 1 })[\"a\"] = null!; const y: Pick<I, \"m\"> = null!;",
        "interface I { a: any }\nclass H<T> { t: T = null!; }\nclass X extends H<Partial<I>> {}",
    ] {
        let [found, fixed] = both(body);
        assert_eq!(found, fixed, "{body}");
        assert!(
            fixed.iter().all(|(start, end, _)| end - start == 3),
            "{body}: {fixed:?}"
        );
    }
}

/// `count` items of `item`, joined by `by`.
fn joined(count: usize, by: &str, item: impl Fn(usize) -> String) -> String {
    (0..count).map(item).collect::<Vec<_>>().join(by)
}

#[test]
fn the_parameters_of_a_wide_signature_are_read_once_a_use() {
    for (parameters, uses) in [(20, 1_000), (50, 500), (20_000, 1)] {
        let wide = joined(parameters, ", ", |index| format!("a{index}: S"));
        let used = joined(uses, "\n", |index| {
            format!("const v{index}: [Parameters<typeof f>[0]] = null!;")
        });
        rooted_and_bounded(&format!(
            "function f({wide}): S {{ return null!; }}\n{used}\n{LATER}"
        ));
    }
}

#[test]
fn a_wide_union_distributed_over_a_wide_one_is_told_by_few_members() {
    for (members, over, uses) in [(20, 300, 300), (20_000, 20_000, 1)] {
        let over = joined(over, " | ", |index| format!("\"k{index}\""));
        let members = joined(members, " | ", |index| format!("\"k{index}\""));
        let used = joined(uses, "\n", |index| {
            format!("const v{index}: C<S | {members}> = null!;")
        });
        rooted_and_bounded(&format!(
            "type C<T> = T extends {over} ? never : T;\n{used}\n{LATER}"
        ));
    }
}

#[test]
fn a_wide_mapped_type_used_many_times_is_read_once() {
    for (of, member) in [("", "number"), ("<T>", "number"), ("<T>", "S")] {
        let wide = joined(300, " ", |index| format!("p{index}: {member};"));
        let applied = if of.is_empty() { "" } else { "<1>" };
        let used = joined(2_000, "\n", |index| {
            format!("const v{index}: [Partial<W{applied}>, S] = null!;")
        });
        rooted_and_bounded(&format!("interface W{of} {{ {wide} }}\n{used}\n{LATER}"));
    }
}

/// Asserts that `body` is refused beside the alias at the texts `at`
/// alone, whatever the fixed program is refused at (the base's places, a
/// class's member, I-2124).
fn refused_at(body: &str, at: &[&str]) {
    let source = program("symbol", body);
    let found = places(&source);
    let found: Vec<&str> = found
        .iter()
        .map(|(start, end, _)| source.get(*start..*end).unwrap_or(""))
        .filter(|text| *text != "symbol" || at.contains(text))
        .collect();
    assert_eq!(found, at, "{body}");
}

#[test]
fn a_class_member_the_alias_decides_is_refused_where_it_is_written() {
    // The class's entry took the member and its parameters: the walk of its
    // body refuses them at no other place, and fails on none.
    const DECIDED: &str = "null! as (S extends number ? symbol : 1)";
    for member in [
        "m(x = $D) {}",
        "constructor(x = $D) {}",
        "constructor(public x = $D) {}",
        "static m(x = $D) {}",
        "m<U>(y: U, x = $D) {}",
        "m(x: number, y = $D): void {}",
        "m(x = $D): void { const w = [x]; }",
        "get m() { return $D; }",
        "static get m() { return $D; }",
        "get m() { return $D; } set m(x) {}",
        "m() { return $D; }",
        "x = $D;",
    ] {
        refused_at(
            &format!("class A {{ {} }}", member.replace("$D", DECIDED)),
            &[DECIDED],
        );
    }
    refused_at(
        "class A { m({ a } = null! as { a: S extends number ? symbol : 1 }) {} }",
        &["null! as { a: S extends number ? symbol : 1 }"],
    );
    refused_at(
        "class A { m(x = null! as Exclude<symbol | S, S>) {} }",
        &["null! as Exclude<symbol | S, S>"],
    );
    // A call of a function so refused, at the function.
    refused_at(
        &format!("function g() {{ return {DECIDED}; }}\nclass A {{ m(x = g()) {{}} }}"),
        &["g"],
    );
    // A function's own parameter is refused as the fixed program's.
    refused_as_once_fixed(&format!("function f(x = {DECIDED}) {{}}"));
    refused_as_once_fixed(&format!("const c = class {{ m(x = {DECIDED}) {{}} }};"));
    // A read outside of the class is covered by it.
    for uses in [
        "class A { get m() { return $D; } }\nnew A().m;",
        "class A { get m() { return $D; } }\nnew A();",
        "class A { x = $D; }\nnew A().x;",
        "class A { m = this.n(); n() { return $D; } }\nnew A().m;",
    ] {
        refused_at(&uses.replace("$D", DECIDED), &[DECIDED]);
    }
    // What a member of another class makes, and what one returns.
    refused_at(
        &format!(
            "class A {{ m() {{ return {DECIDED}; }} }}\nclass B extends A {{ n() {{ return [this.m()]; }} }}"
        ),
        &[DECIDED],
    );
    refused_at(
        &format!("class A {{ n() {{ const v = {DECIDED}; return [v]; }} }}"),
        &[DECIDED],
    );
}

#[test]
fn an_intersection_read_by_a_key_or_its_keys_is_of_what_it_reads() {
    for body in [
        "interface Q { q: symbol }\nconst v: keyof (Q & S) = null!;",
        "interface Q { q: symbol }\nconst x: (Q & { q: S })[\"q\"] = null!;",
        "class C { get c(): S { return null!; } b: symbol = null!; }\nconst w = [null! as Pick<C, \"c\">];",
    ] {
        refused_or_rooted_as_once_fixed(body);
        beside_any_as_once_fixed(body);
    }
}

/// Asserts that `body` beside the alias is refused where the fixed program
/// is, if anywhere.
fn refused_or_rooted_as_once_fixed(body: &str) {
    let [found, fixed] = both(body);
    assert_eq!(found, fixed, "{body}");
}

#[test]
fn a_second_use_of_a_conditional_alias_is_weighed_as_the_first() {
    refused_as_once_fixed(
        "interface Q { q: symbol }\ntype X<T> = T extends S ? Q : Partial<Q>;\nconst w: X<\"a\"> = null!; const w2: X<\"b\"> = null!;",
    );
}
