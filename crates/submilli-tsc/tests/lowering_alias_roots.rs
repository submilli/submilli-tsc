//! The alias roots left of INT-103 (INT-106, D-616, D-625, D-626; I-526):
//! a use refused for a type written through a refused alias is the
//! alias's where the alias is its whole cause, followed through the forms
//! TypeScript types a value by (binding elements, iterated and evolving
//! variables, closures' and calls' results, an instance's members, a
//! `const`'s narrowing by its initializer, interfaces' members), the
//! parts an operator's result keeps (a conditional's branches, a generic
//! alias's arguments its body keeps, an intersection's members), a type
//! parameter of the use's scope asked of its own type, and, where no
//! answer is kept, the checker's type of each part. Each case is held to
//! what the fixed program (`type S = number`) refuses.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::typecheck_to_typed_ast;
use submilli_front_end::FileId;

const FILE: FileId = FileId(4);

/// The diagnostics of `source`, each with the source text it is at.
fn located(source: &str) -> Vec<(String, String)> {
    typecheck_to_typed_ast(source, FILE)
        .1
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

fn not_lowered(construct: &str) -> String {
    format!("this compiler cannot lower {construct} to the runtime's typed AST yet")
}

fn program(body: &str) -> String {
    format!("{body}\nfunction main(): void {{}}\n")
}

const SYMBOL: &str = "type S = symbol;\n";
const NUMBER: &str = "type S = number;\n";

/// The refusal of the alias `S` of `symbol`, at its body.
fn alias_refusal() -> (String, String) {
    ("symbol".to_string(), not_lowered("the type `symbol`"))
}

/// The places `body`'s diagnostics are at, beside a refused `type S =
/// symbol` (its own refusal taken out) and once it is fixed (`type S =
/// number`); asserts that neither has an internal failure.
fn places(body: &str) -> (Vec<String>, Vec<String>) {
    let source = program(&format!("{SYMBOL}{body}"));
    let mut found = located(&source);
    let alias = found
        .iter()
        .position(|diagnostic| *diagnostic == alias_refusal());
    let Some(alias) = alias else {
        panic!("{source}\n{found:#?}");
    };
    found.remove(alias);
    let fixed = located(&program(&format!("{NUMBER}{body}")));
    for (_, message) in found.iter().chain(&fixed) {
        assert!(!message.contains("internal"), "{source}\n{message}");
    }
    let at = |found: &[(String, String)]| found.iter().map(|(at, _)| at.clone()).collect();
    (at(&found), at(&fixed))
}

/// Asserts that `body` beside a refused `type S = symbol` gives the
/// alias's refusal and what the fixed program refuses, at the same places:
/// where the fixed program refuses none, the alias's alone.
fn as_once_fixed(body: &str) {
    let (found, fixed) = places(body);
    assert_eq!(found, fixed, "{body}");
}

/// [`as_once_fixed`] of a `body` the fixed program refuses something of
/// (a part of its own the walk keeps refused beside the alias).
fn refused_as_once_fixed(body: &str) {
    let (found, fixed) = places(body);
    assert!(
        !fixed.is_empty(),
        "{body}: the fixed program refuses nothing"
    );
    assert_eq!(found, fixed, "{body}");
}

/// [`as_once_fixed`] of a `body` the fixed program refuses nothing of.
fn rooted_at_alias(body: &str) {
    let (found, fixed) = places(body);
    assert!(fixed.is_empty(), "{body}: {fixed:?}");
    assert!(found.is_empty(), "{body}: {found:?}");
}

/// Asserts that `body` stays refused at `at` beside the alias where the
/// fixed program refuses nothing: a fail-safe cascade the walk does not
/// take apart (no root hidden).
fn refused_beside_the_alias(body: &str, at: &str) {
    let (found, fixed) = places(body);
    assert!(fixed.is_empty(), "{body}: {fixed:?}");
    assert_eq!(found, [at.to_string()], "{body}");
}

/// Asserts that `source` gives its diagnostics in under 20 seconds.
fn bounded(source: &str) -> Vec<(String, String)> {
    let started = Instant::now();
    let found = located(source);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    found
}

// ---------------------------------------------------------------------
// Values: where the walk follows a value's type
// ---------------------------------------------------------------------

#[test]
fn a_binding_element_is_of_its_member_of_the_patterns_source() {
    for body in [
        "const o = { k: 1 as unknown as S };\nconst { k } = o;\nconst v = [k];",
        "const { k, j } = { k: 1 as unknown as S, j: 1 };\nconst v = [k, j];",
        "const { a: { b } } = { a: { b: 1 as unknown as S } };\nconst v = [b];",
        "const { k = 1 as unknown as S } = {} as { k?: S };\nconst v = [k];",
        "function g({ k }: { k: S }): void {\n  const v = [k];\n}",
        "function g(o: { k: S }): void {\n  const { k } = o;\n  const v = [k];\n}",
        "const t: [S] = [1 as unknown as S];\nconst [a] = t;\nconst v = [a];",
        "const [a] = [1 as unknown as S];\nconst o = [a];",
        "const [a, ...r] = [1 as unknown as S, 2];\nconst v = [r];",
        // A `for…of` head's pattern: of the iterated values.
        "for (const { k } of [{ k: 1 as unknown as S }]) {\n}",
    ] {
        rooted_at_alias(body);
    }
    // The member selected keeps its own part refused, the other's none;
    // a member the source does not write is of the source whole.
    for body in [
        "const o = { k: 1 as unknown as S, j: 1 as unknown as symbol };\nconst { j } = o;\nconst v = [j];",
        "function g([a, b]: [S, symbol]): void {\n  const v = [a];\n}",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn an_iterated_or_evolving_variable_is_of_its_values() {
    for body in [
        "for (const x of [1 as unknown as S]) {\n}",
        "const a = 1 as unknown as S;\nlet u;\nu = a;\nconst v = [u];",
        "let u = null;\nu = 1 as unknown as S;\nconst v = [u];",
    ] {
        rooted_at_alias(body);
    }
    for body in [
        "let u;\nu = 1 as unknown as S;\nu = 1 as unknown as symbol;\nconst v = [u];",
        "const a = [];\na.push(1 as unknown as S);\nconst v = [a];",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn a_closures_and_a_calls_values_are_of_their_returns_and_instances() {
    for body in [
        "const a = 1 as unknown as S;\nconst v = [(() => a)()];",
        "function mk() {\n  return 1 as unknown as S;\n}\nconst v = [mk()];",
        "const mk = function () {\n  return 1 as unknown as S;\n};\nconst v = [mk()];",
        "function mk(c: boolean) {\n  if (c) {\n    return 1 as unknown as S;\n  }\n  return 1 as unknown as S;\n}\nconst v = [mk(true)];",
        "const o = { a: 1 as unknown as S, m() {\n  return 1;\n} };\nconst v = [o];",
        // A generic call: of its declaration's return type and arguments;
        // an instance's method: of its receiver.
        "function mk<T>(x: T): T {\n  return x;\n}\nconst v = [mk(1 as unknown as S)];",
        "function mk<T>(x: T): T {\n  return x;\n}\nconst o = { t: mk(1 as unknown as S) };",
        "function g(arr: S[]): void {\n  const v = [arr.pop()];\n}",
        "function g(m: Map<string, S>): void {\n  const v = [m.get(\"a\")];\n}",
        "function tg<T>(s: readonly string[], x: T): T {\n  return x;\n}\nconst v = [tg`a${1 as unknown as S}`];",
        "function mk(): Partial<{ a: S }> {\n  return {};\n}\nconst v = [mk()];",
    ] {
        rooted_at_alias(body);
    }
    for body in [
        // Explicit type arguments beside the return type's own part.
        "function mk<T>(): [T, symbol] {\n  return null!;\n}\nconst v = mk<S>();",
        "function mk(c: boolean) {\n  if (c) {\n    return 1 as unknown as S;\n  }\n  return 1 as unknown as symbol;\n}\nconst v = [mk(true)];",
    ] {
        refused_as_once_fixed(body);
    }
    // Fail-safe: an argument that does not reach the instance's result is
    // a part of it all the same (the cast's own refusal stays, and the use
    // is refused beside it); a literal's accessor, which the lowering
    // refuses whatever its type is, refuses the literal for itself, where
    // the fixed program refuses the accessor.
    let (found, fixed) = places(
        "function mk<T>(x: T, y: symbol): T {\n  return x;\n}\nconst v = [mk(1 as unknown as S, 1 as unknown as symbol)];",
    );
    assert_eq!(
        found,
        [
            fixed.as_slice(),
            &["[mk(1 as unknown as S, 1 as unknown as symbol)]".to_string()]
        ]
        .concat()
    );
    let (found, fixed) =
        places("const o = { a: 1 as unknown as S, get g() {\n  return 1;\n} };\nconst v = [o];");
    assert_eq!(fixed, ["get g() {\n  return 1;\n}"]);
    assert_eq!(
        found.first().map(String::as_str),
        Some("{ a: 1 as unknown as S, get g() {\n  return 1;\n} }")
    );
}

#[test]
fn a_member_read_and_a_type_query_are_of_the_members_declaration() {
    for body in [
        "const arr = [1 as unknown as S];\nconst v = [arr[0]];",
        "const o = { k: 1 as unknown as S };\nconst v = [o.k];",
        "const o = { k: 1 as unknown as S };\nfunction f(x: typeof o.k): void {}",
        "const o = { k: 1 as unknown as S };\ntype Q = typeof o.k;\nfunction f(x: Q): void {}",
        "const o = { a: { b: 1 as unknown as S } };\nfunction f(x: typeof o.a.b): void {}",
        "function g(o: { [k: string]: S }, k: string): void {\n  const v = [o[k]];\n}",
        "function g(t: [S, number]): void {\n  const v = [t[0]];\n}",
        "class C {\n  k: S = 1 as unknown as S;\n}\nconst c = new C();\nconst v = [c.k];",
    ] {
        rooted_at_alias(body);
    }
    // An instance's member: of its declaration's written type and of the
    // receiver, whose own part (`Box`'s `j`) stays.
    as_once_fixed(
        "interface Box<T> {\n  k: T;\n  j: symbol;\n}\nfunction g(b: Box<S>): void {\n  const v = [b.k];\n}",
    );
}

#[test]
fn a_const_of_a_union_annotation_is_read_at_its_initializers_type() {
    // The assignment's narrowing: `a` is `number` once `S` is fixed, and
    // its declaration alone is refused for its `symbol`.
    refused_as_once_fixed("const a: S | symbol = 1 as unknown as S;\nconst v = [a];");
    // Of an initializer of its own part, its read stays refused.
    refused_as_once_fixed("const a: S | symbol = 1 as unknown as symbol;\nconst v = [a];");
    // A `let` is read at what is assigned last, not at its initializer:
    // of its annotation (fail-safe).
    refused_as_once_fixed(
        "let a: S | symbol = 1 as unknown as S;\na = 1 as unknown as symbol;\nconst v = [a];",
    );
}

#[test]
fn an_interfaces_reference_is_of_its_members() {
    for body in [
        "interface P {\n  k: S;\n}\nfunction f(x: [S, P[\"k\"]]): void {}",
        "interface P {\n  k: S;\n}\nfunction f(x: [S, P extends { k: infer U } ? U : never]): void {}",
        "interface Q {\n  k: S;\n}\ninterface P extends Q {}\nfunction f(x: [S, P[\"k\"]]): void {}",
        // A literal key selects its member: the other's own part is not
        // read.
        "interface P {\n  k: S;\n  j: number;\n}\nfunction f(x: [S, P[\"k\"]]): void {}",
        "function f(x: { k: S; j: symbol }[\"k\"]): void {}",
    ] {
        as_once_fixed(body);
    }
    refused_as_once_fixed("function f(x: { k: S; j: symbol }[\"j\"]): void {}");
}

// ---------------------------------------------------------------------
// Operators: the parts that reach their results
// ---------------------------------------------------------------------

#[test]
fn an_operator_is_refused_for_a_part_of_its_own_its_result_keeps() {
    for body in [
        "type F<T> = T extends number ? symbol : T;\nfunction f(x: F<S>): void {}",
        "type F<T> = T extends number ? symbol : T;\nconst v = [1 as unknown as F<S>];",
        "function f(x: S extends string ? 1 : symbol): void {}",
        "function f(x: S extends string ? 1 : any): void {}",
        "function f(x: Partial<{ a: S; b: symbol }>): void {}",
        "function f(x: Partial<{ a: S; [k: string]: S | symbol }>): void {}",
        "function f(x: Readonly<[S, symbol]>): void {}",
        "function f(x: Omit<{ a: S; b: symbol }, \"a\">): void {}",
        "function f(x: Record<\"k\", { a: S; b: symbol }>): void {}",
        "function f(x: { a: S } & { b: symbol }): void {}",
        "function f(x: Parameters<(y: symbol, z: S) => number>): void {}",
        "function f(x: ReturnType<() => [S, symbol]>): void {}",
        "function f(x: { a: S; b: symbol } extends infer X ? X : never): void {}",
        "type W<T> = { a: T; b: symbol };\nfunction f(x: W<S>): void {}",
        "type D<A, B = symbol> = [A, B];\nfunction f(x: D<S>): void {}",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn an_operator_whose_result_drops_or_bounds_the_part_is_the_aliases() {
    for body in [
        "function f(x: Parameters<(y: S) => symbol>): void {}",
        "function f(x: ReturnType<(y: symbol) => S>): void {}",
        "function f(x: Pick<{ a: S; b: symbol }, \"a\">): void {}",
        "type F2<A, B> = A;\nfunction f(x: F2<S, symbol>): void {}",
        "function f(x: Exclude<S | number, number>): void {}",
        "function f(x: NonNullable<S | undefined>): void {}",
        "function f(x: keyof { a: S; b: symbol }): void {}",
        "function f(x: { [K in \"a\" | \"b\"]: S }): void {}",
        "function f(x: `${S & string}`): void {}",
        "function f(x: { a: S } & { toString<T>(): string }): void {}",
        "const v = [{} as unknown as { a: S } & { b: number }];",
        "function mk(): { a: S } extends infer X ? X : never {\n  return null!;\n}\nconst v = [mk()];",
        "function f<T>(x: S | { [K in keyof T]: T[K] }): void {}",
    ] {
        rooted_at_alias(body);
    }
}

#[test]
fn a_type_parameter_of_the_uses_scope_is_asked_of_its_own_type() {
    // `Uppercase<T & string>` has no lowering, `T & string` one.
    refused_as_once_fixed("function f<T>(x: [S, Uppercase<T & string>]): void {}");
    refused_as_once_fixed(
        "function g<T>(x: T): void {\n  const a: [S, T, symbol] = [1 as unknown as S, x, 1 as unknown as symbol];\n}",
    );
    rooted_at_alias("function f<T>(x: [S, T & string]): void {}");
    rooted_at_alias("function f<T>(x: [S, (y: T) => T]): void {}");
    // A generic closure's own type is out of its type parameters' scope.
    rooted_at_alias(
        "const g = <T,>(x: { a: T[]; b: S }): number => {\n  const v = [x];\n  return 1;\n};",
    );
}

// ---------------------------------------------------------------------
// Where no answer is kept: the checker's type of each part
// ---------------------------------------------------------------------

#[test]
fn where_no_answer_is_kept_a_part_the_checkers_type_tells_decides() {
    for body in [
        "type U = S | symbol;",
        "type B = { c: number };\ntype A = { b: B; s: S } | symbol;",
        "type U = S | (() => symbol);",
        "interface I {\n  k: S | symbol;\n}",
        "const g = <T,>(x: T) => {\n  const a: S | symbol = 1 as unknown as S;\n  return 1;\n};",
        "const o = { m<T>(x: T) {\n  const a: S | symbol = 1 as unknown as S;\n  return 1;\n} };",
        "const g = function <T>(x: T) {\n  const a: S | symbol = 1 as unknown as S;\n  return 1;\n};",
        "function f<T>() {\n  const g = <U,>(x: U) => {\n    const a: S | symbol = 1 as unknown as S;\n    return 1;\n  };\n}",
        "const g = <T,>(x: T) => {\n  const v = [1 as unknown as S, 1 as unknown as symbol];\n  return 1;\n};",
    ] {
        refused_as_once_fixed(body);
    }
    for body in [
        "const s = 1 as unknown as S;\nconst g = <T,>(x: T) => {\n  const v = [s, 1];\n  return 1;\n};",
        "const s = 1 as unknown as S;\nconst g = <T,>(x: T) => {\n  const v = { s, n: null };\n  return 1;\n};",
        "const g = <T,>(x: T) => {\n  const v = [1 as unknown as S, \"x\"];\n  return 1;\n};",
        "const g = <T,>(x: T) => {\n  const v = [1 as unknown as S, x];\n  return 1;\n};",
        "const g = <T,>(x: T) => {\n  const a: [S, string] = null!;\n  return 1;\n};",
        // A part the checker's type does not tell, in a type that writes the
        // alias: the alias's (the base's rule, D-610).
        "interface I {\n  k: [S, string];\n}",
        "type U = { a: S; b: string[] };",
    ] {
        rooted_at_alias(body);
    }
}

// ---------------------------------------------------------------------
// What is under a rooted use
// ---------------------------------------------------------------------

#[test]
fn a_use_rooted_at_the_alias_reports_the_refusals_of_its_own_under_it() {
    for body in [
        "const o = { a: 1 as unknown as S, f: () => {\n  const z = [1 as unknown as symbol];\n  return 1;\n} };",
        "const o = { a: 1 as unknown as S, f() {\n  const z = [1 as unknown as symbol];\n  return 1;\n} };",
        "const o = [1 as unknown as S, (() => {\n  const z = [1 as unknown as symbol];\n  return 1;\n})()];",
        "const s = 1 as unknown as S;\nconst o = { a: s, f: function () {\n  const z = [1 as unknown as symbol];\n  return 1;\n} };",
        // A function's result rooted at the alias: its body is walked.
        "function mk() {\n  const z = [1 as unknown as symbol];\n  return 1 as unknown as S;\n}\nconst v = [mk()];",
        "function mk(): S {\n  const z = [1 as unknown as symbol];\n  return 1 as unknown as S;\n}",
    ] {
        refused_as_once_fixed(body);
    }
}

// ---------------------------------------------------------------------
// The walk's other arms, each by its program
// ---------------------------------------------------------------------

#[test]
fn the_walks_other_arms_by_their_programs() {
    // Patterns (a catch clause's, a spread source's, a hole, a computed
    // key), calls (async, generator, nested functions and classes, a
    // declared function, optional calls), `infer` matched by form (tuples,
    // arrays, members, methods, references, rest tuples), indexed
    // accesses (index signatures, methods, overloads, unions of keys,
    // missing keys), defaults, mapped and nested aliases, `as const`.
    for body in [
        // g01
        "function f(x: [S, <T>(y: T extends string ? 1 : any) => void]): void {}",
        // g02
        "function f<T>(x: T): Uppercase<T & string> { const w = [1 as unknown as S, f(x)]; return null!; }\nconst v = [1 as unknown as S, f(1)];",
        // g03
        "interface P { k: number }\nfunction f(x: [S, P]): void {}",
        // g04
        "const o = { a: 1 as unknown as S, [`k`]: 1 };\nconst v = [o];",
        // g07
        "const o = { k: 1 as unknown as S, ...{ j: 1 } };\nconst { k } = o;\nconst v = [k];",
        // g08
        "const { k } = { ...{ k: 1 as unknown as S } };\nconst v = [k];",
        // g09
        "const [, b] = [1, 1 as unknown as S];\nconst v = [b];",
        // g10
        "const [a] = [...[1 as unknown as S]];\nconst v = [a];",
        // g11
        "function g({ k }: { k: S; m(): number }): void { const v = [k]; }",
        // g12
        "function g([a]: [...S[]]): void { const v = [a]; }",
        // g13
        "const k = \"k\";\nconst { [k]: z } = { k: 1 as unknown as S };\nconst v = [z];",
        // g14
        "async function mk() { return 1 as unknown as S; }\nconst v = [mk];",
        // g15
        "function* mk() { yield 1 as unknown as S; }\nconst v = [mk];",
        // g16
        "function mk() { function inner() { return 1 as unknown as symbol; } return 1 as unknown as S; }\nconst v = [mk()];",
        // g17
        "function mk() { class K { m() { return 1 as unknown as symbol; } } return 1 as unknown as S; }\nconst v = [mk()];",
        // g18
        "declare function mk(): S;\nconst v = [mk()];",
        // g19
        "const f: (() => S) | undefined = undefined;\nconst v = [f?.()];",
        // g20
        "const o = { k: 1 as unknown as S };\nconst v = [o?.k];",
        // g21
        "type Ap<T> = T extends [infer A] ? A : never;\nfunction f(x: Ap<[S]>): void {}",
        // g22
        "type Ap<T> = T extends [infer A] ? A : never;\nfunction f(x: Ap<[symbol]>): void {}",
        // g23
        "type Ap<T> = T extends (infer A)[] ? A : never;\nfunction f(x: Ap<[S, symbol]>): void {}",
        // g24
        "type Ap<T> = T extends { k: infer A } ? A : never;\nfunction f(x: Ap<{ k: S; j: symbol }>): void {}",
        // g25
        "type Ap<T> = T extends { k: infer A } ? A : never;\nfunction f(x: Ap<{ k: symbol; j: S }>): void {}",
        // g26
        "type Ap<T> = T extends Set<infer A> ? A : never;\nfunction f(x: Ap<Set<S>>): void {}",
        // g27
        "type Ap<T> = T extends Set<infer A> ? A : never;\nfunction f(x: Ap<Set<symbol | S>>): void {}",
        // g28
        "type Ap<T> = T extends (...args: [infer A, ...any[]]) => any ? A : never;\nfunction f(x: Ap<(y: S, z: symbol) => void>): void {}",
        // g29
        "type Ap<T> = T extends { m(): infer A } ? A : never;\nfunction f(x: Ap<{ m(): S; j: symbol }>): void {}",
        // g30
        "type Ap<T> = T extends [infer A] ? A : never;\nfunction f(x: Ap<[S, symbol]>): void {}",
        // g31
        "function f(x: { [k: string]: S }[\"a\"]): void {}",
        // g32
        "function f(x: { k: S; k2(): void }[\"k2\"]): void {}",
        // g33
        "interface P { k(): void; k(x: number): void; j: S }\nfunction f(x: [S, P[\"k\"]]): void {}",
        // g34
        "function f(x: { k: S; j: symbol }[\"k\" | \"j\"]): void {}",
        // g35
        "function f(x: [S, Set<S>[\"size\"]]): void {}",
        // g36
        "function f(x: { k: S }[\"z\"]): void {}",
        // g37
        "type A<T = symbol> = T;\nfunction f(x: [S, A]): void {}",
        // g38
        "type W<T> = { [K in keyof T]: symbol };\nfunction f(x: W<{ a: S }>): void {}",
        // g39
        "type W<T> = { a: T };\ntype V<T> = W<T> | symbol;\nfunction f(x: V<S>): void {}",
        // g41
        "let u;\nu = 1 as unknown as S;",
        // g42
        "const o = { k: 1 as unknown as S } satisfies { k: S };\nconst { k } = o;\nconst v = [k];",
        // g43
        "function g(o: { k: S } | undefined): void { const v = [o?.k]; }",
        // g44
        "const v = [1 as unknown as S] as const;\nconst w = [v[0]];",
        // g45
        "function f(x: (S)[]): void {}",
    ] {
        as_once_fixed(body);
    }
    // Fail-safe (I-535): a check type of parameters an `infer` takes
    // parts of reaches whole, though the branch takes `A` alone (`g40`).
    refused_beside_the_alias(
        "type V<T, U> = [T, U] extends [infer A, infer B] ? A : never;\nfunction f(x: V<S, symbol>): void {}",
        "V<S, symbol>",
    );
    // Fail-safe: an indexed access into an application is of all its
    // parts (the instance's other member, `b`'s `symbol`, is read too).
    refused_beside_the_alias(
        // g46
        "function f(x: Readonly<{ a: S; b: symbol }>[\"a\"]): void {}",
        "Readonly<{ a: S; b: symbol }>[\"a\"]",
    );
}

// ---------------------------------------------------------------------
// Round 1's findings (D-627)
// ---------------------------------------------------------------------

#[test]
fn a_consts_read_is_narrowed_only_in_its_flow_container() {
    // `checkIdentifier`'s flow container, extended through closures and
    // literal methods: a function declaration's or a class method's read
    // is of the declared union, refused as once `S` is fixed.
    for body in [
        "const a: S | symbol = 1 as unknown as S;\nfunction h(): void {\n  const v = [a];\n}",
        "const a: S | symbol = 1 as unknown as S;\nclass K {\n  m(): void {\n    const v = [a];\n  }\n}",
        "const a: S | symbol = 1 as unknown as S;\nconst h = () => {\n  const v = [a];\n};",
        "const a: S | symbol = 1 as unknown as S;\nconst o = { m() {\n  const v = [a];\n} };",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn what_an_operator_takes_of_a_parameter_inside_its_check_or_whole_reaches_it() {
    for body in [
        // An `infer` of a parameter written inside the check type, and
        // through another alias.
        "type R<T> = [T] extends [infer U] ? U : never;\nfunction f(x: R<S | symbol>): void {}",
        "type R<T> = { a: T } extends { a: infer U } ? U : never;\nfunction f(x: R<S | symbol>): void {}",
        "type R<T> = T[] extends (infer U)[] ? U : never;\nfunction f(x: R<S | symbol>): void {}",
        "type Inner<T> = T extends infer U ? U : never;\ntype R<T> = Inner<[T]>;\nfunction f(x: R<S | symbol>): void {}",
        // A mapped type that holds the parameter whole keeps no member apart.
        "type M<T, K extends keyof T> = { [P in K]: T };\nfunction f(x: M<{ a: S; b: symbol }, \"a\">): void {}",
        "type M<T, K extends keyof T> = { [P in K]: [T[P], T] };\nfunction f(x: M<{ a: S; b: symbol }, \"a\">): void {}",
        // A default naming another parameter.
        "type W<T, U = T> = { b: U };\nfunction f(x: W<S | symbol>): void {}",
        // A constructor type's `infer` (its arm), its taken part the alias's.
        "type Ap<T> = T extends new (x: infer A, y: any) => any ? A : never;\nfunction f(x: [S, Ap<new (y: S, z: symbol) => object>]): void {}",
    ] {
        refused_as_once_fixed(body);
    }
    // A checked `this` parameter is none inference takes.
    rooted_at_alias(
        "type F<T> = T extends (...args: infer P) => infer R ? [P, R] : never;\nfunction g(x: F<(this: number, a: S) => S>): void {}",
    );
}

#[test]
fn a_form_of_no_lowering_whatever_its_parts_is_refused_where_no_answer_is_kept() {
    for body in [
        "type U = S | (new () => void);\nfunction f(x: U): void {}",
        "type U = S | [number, ...string[]];",
        "const g = <T,>(x: T): void => {\n  const a: S | (new () => void) = 1 as unknown as S;\n};",
        "const g = <T,>(x: T): void => {\n  const a: S | [number, ...number[]] = 1 as unknown as S;\n};",
    ] {
        refused_as_once_fixed(body);
    }
}

#[test]
fn a_functions_body_as_its_result_has_no_type_of_its_own() {
    for body in [
        "const v = [1 as unknown as S, <T,>(p: T) => {\n  return 1;\n}];",
        "const v = [1 as unknown as S, function <T>(p: T) {\n  return 1;\n}];",
        "function mk<T>(t: T) {\n  return 1;\n}\nconst v = [1 as unknown as S, mk(1 as unknown as S)];",
        "const o = { m<T>(t: T) {\n  return 1;\n} };\nconst v = [1 as unknown as S, o.m];",
    ] {
        rooted_at_alias(body);
    }
    // A declaration refused at its annotation: its value is searched.
    refused_as_once_fixed(
        "function top(p: number) {\n  const w: [S, () => number] = [1 as unknown as S, () => {\n    const z = [p, 1 as unknown as symbol];\n    return p;\n  }];\n  return 1;\n}",
    );
}

#[test]
fn the_reaching_parameters_past_the_depth_do_not_depend_on_the_order() {
    // (Round 1's rust review.) An alias chain past the depth the search
    // follows: a shallow application is answered alike whether a deep one
    // came first or not.
    let mut chain = String::new();
    for i in 0..70 {
        let _ = writeln!(chain, "type A{i}<T, U> = A{}<T, U>;", i + 1);
    }
    chain.push_str("type A70<T, U> = T | (U extends string ? 1 : 2);\n");
    let f = "function f(x: A63<S, symbol>): void {}\n";
    let g = "function g(x: A0<S, symbol>): void {}\n";
    let first = located(&program(&format!("{SYMBOL}{chain}{f}{g}")));
    let second = located(&program(&format!("{SYMBOL}{chain}{g}{f}")));
    let at_f = |found: &[(String, String)]| found.iter().any(|(at, _)| at == "A63<S, symbol>");
    assert!(!at_f(&first), "{first:#?}");
    assert!(!at_f(&second), "{second:#?}");
}

#[test]
fn many_applications_of_a_large_generic_alias_keep_a_later_root() {
    // (Round 1's rust review.) The body of a generic alias applied at many
    // uses out of its scope is weighed once: a later use's part of its own
    // is still refused.
    let mut members = String::new();
    for i in 0..20_000 {
        let _ = write!(members, " p{i}: T;");
    }
    let mut body = format!("type Big<T> = {{{members} }};\n");
    for i in 0..100 {
        let _ = writeln!(body, "function f{i}(x: [Big<S>, S]): void {{}}");
    }
    body.push_str("function g(x: [S, symbol]): void {}");
    let found = bounded(&program(&format!("{SYMBOL}{body}")));
    assert_eq!(
        found,
        [
            alias_refusal(),
            (
                "[S, symbol]".to_string(),
                not_lowered("the type `[symbol, symbol]`")
            )
        ]
    );
}

// ---------------------------------------------------------------------
// Round 2's findings (D-628)
// ---------------------------------------------------------------------

#[test]
fn a_mapped_type_keeps_a_member_apart_only_through_its_own_key() {
    for body in [
        "type F<T> = { [P in keyof T as Exclude<P, \"b\">]: T[keyof T] };\nfunction f(x: F<{ a: S; b: symbol }>): void {}",
        "type F<T> = { [P in keyof T]: T[\"b\" & keyof T] };\nfunction f(x: F<{ a: S; b: symbol }>): void {}",
        // (A nested mapped type's keys are all of them, directly and
        // through another alias.)
        "type F<T> = { [P in keyof T as Exclude<P, \"b\">]: { [Q in keyof T]: T[Q] } };\nfunction f(x: F<{ a: S; b: symbol }>): void {}",
        "type V<T> = { [Q in keyof T]: T[Q] };\ntype F<T> = { [P in keyof T as Exclude<P, \"b\">]: V<T> };\nfunction f(x: F<{ a: S; b: symbol }>): void {}",
    ] {
        refused_as_once_fixed(body);
    }
    rooted_at_alias(
        "type F<T> = { [P in keyof T as Exclude<P, \"b\">]: T[P] };\nfunction f(x: F<{ a: S; b: symbol }>): void {}",
    );
}

#[test]
fn a_generic_call_of_a_type_argument_no_argument_gives_is_of_its_own_type() {
    for body in [
        "function mk<T = symbol>(): T {\n  return null!;\n}\nconst v = [1 as unknown as S, mk()];",
        "function mk<T extends symbol>(): T {\n  return null!;\n}\nconst v = [1 as unknown as S, mk()];",
        "function mk<T, U = symbol>(x: T): [T, U] {\n  return null!;\n}\nconst v = [mk(1 as unknown as S)];",
        "function mk<T = symbol>(x?: T): T {\n  return null!;\n}\nconst v = [1 as unknown as S, mk()];",
        "type Mk = <T = symbol>() => T;\nfunction g(mk: Mk): void {\n  const v = [1 as unknown as S, mk()];\n}",
    ] {
        refused_as_once_fixed(body);
    }
    rooted_at_alias(
        "function mk<T>(x: T): T {\n  return x;\n}\nconst v = [mk(1 as unknown as S)];",
    );
}

#[test]
fn an_interface_of_a_shape_of_no_lowering_is_refused_for_itself() {
    // As a type literal is (one criterion, `is_callable_shape`).
    for body in [
        "interface I {\n  toString<T>(): string;\n  k: S;\n}\nfunction f(i: I): void {}",
        "interface I {\n  toString<T>(): string;\n  k: S;\n}\nfunction f(i: [I, number]): void {}\nconst v = [1 as unknown as I];",
    ] {
        refused_as_once_fixed(body);
    }
    // (An interface of a call signature beside members lowers, as a
    // function of properties.)
    rooted_at_alias("interface I {\n  (): number;\n  k: S;\n}\nfunction f(i: I): void {}");
}

#[test]
fn an_enums_member_is_told_lowered_where_no_answer_is_kept() {
    rooted_at_alias(
        "enum E {\n  A = 1,\n  B = 2,\n}\nconst g = <T,>(x: T): void => {\n  const v = [1 as unknown as S, E.A];\n  const w = [1 as unknown as S, E.A as E];\n};",
    );
}

#[test]
fn generic_bodies_and_branching_chains_keep_a_later_root() {
    // (Round 2's rust review.) A large generic alias applied inside many
    // generic functions (its body's cause kept by its own scope), a generic
    // function's body read as its result at many uses, and an alias chain
    // branching past the depth the search follows (capped answers kept
    // for the search): a later use's part of its own is still refused.
    let root = || {
        (
            "[S, symbol]".to_string(),
            not_lowered("the type `[symbol, symbol]`"),
        )
    };
    let mut members = String::new();
    for i in 0..20_000 {
        let _ = write!(members, " p{i}: T;");
    }
    let mut body = format!("type Big<T> = {{{members} }};\n");
    for i in 0..30 {
        let _ = writeln!(body, "function f{i}<X>(x: [Big<S>, S]): void {{}}");
    }
    body.push_str("function g(x: [S, symbol]): void {}");
    assert_eq!(
        bounded(&program(&format!("{SYMBOL}{body}"))),
        [alias_refusal(), root()]
    );
    let mut body = String::from("function mk<T>(x: T, c: number) {\n");
    for i in 0..300 {
        let _ = writeln!(
            body,
            "  if (c === {i}) {{\n    return [x, x, x, 1 as unknown as S];\n  }}"
        );
    }
    body.push_str("  return [x, x, x, 1 as unknown as S];\n}\n");
    for i in 0..400 {
        let _ = writeln!(
            body,
            "function f{i}<X>(): void {{\n  const v = [mk(1, {i})];\n}}"
        );
    }
    body.push_str("function g(x: [S, symbol]): void {}");
    assert_eq!(
        bounded(&program(&format!("{SYMBOL}{body}"))),
        [alias_refusal(), root()]
    );
    let mut body = String::from("type B70<T> = T;\n");
    for i in (0..70).rev() {
        let _ = writeln!(body, "type B{i}<T> = B{}<T> | B{}<T>;", i + 1, i + 1);
    }
    for i in 0..50 {
        let _ = writeln!(body, "function f{i}(x: [B0<S>, S]): void {{}}");
    }
    body.push_str("function g(x: [S, symbol]): void {}");
    assert_eq!(
        bounded(&program(&format!("{SYMBOL}{body}"))),
        [alias_refusal(), root()]
    );
}

// ---------------------------------------------------------------------
// Bounds
// ---------------------------------------------------------------------

#[test]
fn the_search_under_nested_rooted_uses_nests_no_search() {
    // Arrays nested as deep as the typed tree allows around a read of the
    // alias's value, each rooted: each searched once, from a work list,
    // with what the fixed program refuses at the innermost (a closure's
    // body); and past the tree's limit, the limit, as in the fixed
    // program.
    let nested = |depth: usize| {
        format!(
            "const s = 1 as unknown as S;\nconst v = {}s, () => {{\n  const z = [1 as unknown as symbol];\n  return 1;\n}}{};",
            "[".repeat(depth),
            "]".repeat(depth)
        )
    };
    let started = Instant::now();
    refused_as_once_fixed(&nested(1_000));
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "{:?}",
        started.elapsed()
    );
    let limit = |source: &str| {
        common::typecheck_checked(source, FILE)
            .unwrap_err()
            .fatal
            .map(|failure| format!("{failure:?}"))
    };
    let found = limit(&program(&format!("{SYMBOL}{}", nested(1_100))));
    let fixed = limit(&program(&format!("{NUMBER}{}", nested(1_100))));
    assert!(
        fixed
            .as_deref()
            .is_some_and(|fixed| fixed.contains("nesting exceeds")),
        "{fixed:?}"
    );
    assert_eq!(found, fixed);
}

#[test]
fn the_values_the_walk_follows_are_found_in_bounded_time() {
    let n = 20_000;
    // An evolving variable of many assignments read many times; a function
    // of many returns called many times; a wide pattern read at each name.
    let mut body = String::from("let u;\n");
    for _ in 0..n {
        body.push_str("u = 1 as unknown as S;\n");
    }
    for i in 0..n {
        let _ = writeln!(body, "const v{i} = [u];");
    }
    let found = bounded(&program(&format!("{SYMBOL}{body}")));
    assert_eq!(found, [alias_refusal()]);
    let mut body = String::from("function mk(c: number) {\n");
    for i in 0..1_000 {
        let _ = writeln!(
            body,
            "  if (c === {i}) {{\n    return 1 as unknown as S;\n  }}"
        );
    }
    body.push_str("  return 1 as unknown as S;\n}\n");
    for i in 0..n {
        let _ = writeln!(body, "const v{i} = [mk({i})];");
    }
    let found = bounded(&program(&format!("{SYMBOL}{body}")));
    assert_eq!(found, [alias_refusal()]);
    let mut names = String::new();
    let mut values = String::new();
    for i in 0..n {
        let _ = write!(names, "k{i}, ");
        let _ = write!(values, "k{i}: 1 as unknown as S, ");
    }
    let mut body = format!("const {{ {names}}} = {{ {values}}};\n");
    for i in 0..n {
        let _ = writeln!(body, "const v{i} = [k{i}];");
    }
    let found = bounded(&program(&format!("{SYMBOL}{body}")));
    assert_eq!(found, [alias_refusal()]);
    // A wide array pattern, and a deep one, each element read.
    let mut names = String::new();
    let mut values = String::new();
    for i in 0..n {
        let _ = write!(names, "a{i}, ");
        values.push_str("1 as unknown as S, ");
    }
    let mut body = format!("const [{names}] = [{values}];\n");
    for i in 0..n {
        let _ = writeln!(body, "const v{i} = [a{i}];");
    }
    let found = bounded(&program(&format!("{SYMBOL}{body}")));
    assert_eq!(found, [alias_refusal()]);
    let depth = 500;
    let mut pattern = String::from("k");
    let mut value = String::from("k: 1 as unknown as S");
    for i in 0..depth {
        pattern = format!("a{i}: {{ {pattern} }}, b{i}");
        value = format!("a{i}: {{ {value} }}, b{i}: 1 as unknown as S");
    }
    let mut body = format!("const {{ {pattern} }} = {{ {value} }};\nconst v = [k];\n");
    for i in 0..depth {
        let _ = writeln!(body, "const w{i} = [b{i}];");
    }
    let found = bounded(&program(&format!("{SYMBOL}{body}")));
    assert_eq!(found, [alias_refusal()]);
}

#[test]
fn the_parts_an_operator_keeps_are_found_in_bounded_time() {
    let n = 20_000;
    // A literal of many members through `Partial`, used many times; a
    // function type of many parameters through `Parameters`; a chain of
    // aliases each applying the next, past the depth the search follows;
    // an interface of many members read through a key many times.
    let mut members = String::new();
    for i in 0..n {
        let _ = write!(members, " p{i}: S;");
    }
    let mut body = format!("type Big = Partial<{{{members} }}>;\n");
    for i in 0..2_000 {
        let _ = writeln!(body, "function f{i}(x: [Big, S]): void {{}}");
    }
    let found = bounded(&program(&format!("{SYMBOL}{body}")));
    assert_eq!(found, [alias_refusal()]);
    let mut parameters = String::new();
    for i in 0..n {
        let _ = write!(parameters, "y{i}: S, ");
    }
    let body = format!("function f(x: Parameters<({parameters}) => symbol>): void {{}}");
    let found = bounded(&program(&format!("{SYMBOL}{body}")));
    assert_eq!(found, [alias_refusal()]);
    let mut body = String::from("type A0<T> = [T, symbol];\n");
    for i in 1..2_000 {
        let _ = writeln!(body, "type A{i}<T> = A{}<T>;", i - 1);
    }
    for i in 0..2_000 {
        let _ = writeln!(body, "function f{i}(x: A1999<S>): void {{}}");
    }
    let found = bounded(&program(&format!("{SYMBOL}{body}")));
    assert!(
        found.len() > 1,
        "{:#?}",
        found.iter().take(3).collect::<Vec<_>>()
    );
    let mut members = String::new();
    for i in 0..n {
        let _ = write!(members, " p{i}: S;");
    }
    let mut body = format!("interface P {{{members} }}\n");
    for i in 0..n {
        let _ = writeln!(body, "function f{i}(x: [S, P[\"p{i}\"]]): void {{}}");
    }
    let found = bounded(&program(&format!("{SYMBOL}{body}")));
    assert_eq!(found, [alias_refusal()]);
}
