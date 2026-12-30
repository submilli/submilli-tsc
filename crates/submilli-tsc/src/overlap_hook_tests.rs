//! The checker's narrowing hooks of PRF-052 in both modes: the same script
//! gives the pin's types in `pin` mode, and in `submilli` mode those of rows
//! `narrowing-equality-overlap` (O-253: the equal branch of `===` keeps an
//! object member whose object the other side may be) and
//! `void-member-narrowing` (O-254: a test for `undefined` or by truth leaves
//! `void`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::fmt::Write as _;
use std::time::Duration;

use crate::loop_condition_hook_tests::{changed, kept, timed};
use crate::profile_hook_tests::{pin, submilli};

const TYPES: &str = "type P = { a: number }; type Q = { b: number }; ";

/// `source`'s `probe` with `TYPES` before it.
fn with_types(source: &str) -> String {
    format!("{TYPES}{source}")
}

// ---------------------------------------------------------------------
// Equality (O-253)

#[test]
fn an_equal_value_keeps_the_types_one_object_may_share() {
    for (source, pinned, ours) in [
        (
            "function f(x: P | null, y: Q | null): void { if (x === y) { const probe = x; } }",
            "null",
            "P | null",
        ),
        // The other side, the other operators, an `else`.
        (
            "function f(x: P | null, y: Q | null): void { if (x === y) { const probe = y; } }",
            "null",
            "Q | null",
        ),
        (
            "function f(x: P | null, y: Q | null): void { if (x !== y) { return; } const probe = x; }",
            "null",
            "P | null",
        ),
        (
            "function f(x: P | null, y: Q | null): void { if (x == y) { const probe = x; } }",
            "null",
            "P | null",
        ),
        // A type parameter by its bound, on either side; one of no bound.
        (
            "function f<T extends P>(x: T | null, y: Q | null): void { if (x === y) { const probe = x; } }",
            "null",
            "T | null",
        ),
        (
            "function f<T extends P | string>(x: Q | null, y: T | null): void { if (x === y) { const probe = x; } }",
            "null",
            "Q | null",
        ),
        // Two instances of one generic class, and a class beside a type.
        (
            "class Box<T> { constructor(readonly v: T) {} } function f(x: Box<P> | null, y: Box<Q> | null): void { if (x === y) { const probe = x; } }",
            "null",
            "Box<P> | null",
        ),
        (
            "class A { a = 1; } function f(x: A | string, y: number[] | string): void { if (x === y) { const probe = x; } }",
            "string",
            "string | A",
        ),
        // A property of values in common.
        (
            "function f(x: { k: \"a\" | \"b\"; p: number } | null, y: { k: \"b\" | \"c\"; q: number } | null): void { if (x === y) { const probe = x === null; } }",
            "boolean",
            "boolean",
        ),
        // A discriminant's own type.
        (
            "function f(x: { p: P } | { p: null }, y: Q | null): void { if (x.p === y) { const probe = x; } }",
            "{ p: null; }",
            "{ p: P; } | { p: null; }",
        ),
    ] {
        changed(&with_types(source), pinned, ours);
    }
}

#[test]
fn an_equal_value_leaves_out_the_types_no_object_shares() {
    for (source, ty) in [
        // The value is of what stays.
        (
            "type User = { name: string }; type Item = { title: string }; function f(x: User | Item | null, y: User): void { if (x === y) { const probe = x; } }",
            "User",
        ),
        // Two classes of which neither extends the other.
        (
            "class A { a = 1; } class B { b = 1; } function f(x: A | null, y: B | null): void { if (x === y) { const probe = x; } }",
            "null",
        ),
        // Properties of no value in common: of literals, of primitives, of
        // enum members, of a tuple's elements and lengths.
        (
            "function f(x: { kind: \"circle\"; r: number } | null, y: { kind: \"square\"; s: number } | null): void { if (x === y) { const probe = x; } }",
            "null",
        ),
        (
            "function f(x: { id: number } | null, y: { id: string } | null): void { if (x === y) { const probe = x; } }",
            "null",
        ),
        (
            "enum E { A, B } function f(x: { e: E.A; p: number } | null, y: { e: E.B; q: number } | null): void { if (x === y) { const probe = x; } }",
            "null",
        ),
        (
            "function f(x: { n: -0 | 1n; p: number } | null, y: { n: 0n | 1; q: number } | null): void { if (x === y) { const probe = x; } }",
            "null",
        ),
        (
            "function f(x: [string, number] | null, y: [number, string] | null): void { if (x === y) { const probe = x; } }",
            "null",
        ),
        // A primitive shares none, nor a type parameter bound to one.
        (
            "function f<T extends string>(x: P | null, y: T | null): void { if (x === y) { const probe = x; } }",
            "null",
        ),
        // Not the branch where the two differ.
        (
            "function f(x: P | null, y: Q | null): void { if (x !== y) { const probe = x; } }",
            "P | null",
        ),
    ] {
        kept(&with_types(source), ty);
    }
}

#[test]
fn a_property_that_is_optional_or_of_an_object_tells_no_two_types_apart() {
    for source in [
        "function f(x: { k?: \"a\"; p: number } | null, y: { k: \"b\"; q: number } | null): void { if (x === y) { const probe = x === null ? 0 : 1; const n: null = x; } }",
        "function f(x: { k: { z: 1 }; p: number } | null, y: { k: { w: 2 }; q: number } | null): void { if (x === y) { const n: null = x; } }",
        "function f(x: { k: 0; p: number } | null, y: { k: -0; q: number } | null): void { if (x === y) { const n: null = x; } }",
    ] {
        assert_eq!(pin(source).diagnostics, Vec::<String>::new(), "{source}");
        assert_eq!(submilli(source).diagnostics.len(), 1, "{source}");
    }
}

#[test]
fn a_property_whose_type_an_initializer_tells_is_not_asked_within_its_check() {
    // `k`'s type is the call's: asked where `make` is checked, it would be
    // TypeScript's circularity error.
    let source = "class A { k = this.make(null); a = 1; make(y: { k: string; b: number } | null) { const me: A | null = this; if (me === y) { return 1; } return 2; } }";
    assert_eq!(submilli(source).diagnostics, pin(source).diagnostics);
}

/// The programs of [`no_question_reaches_a_type_that_is_being_inferred`]:
/// each asks, within a function whose result is inferred, of a type that
/// names that result.
const INFERRED: [&str; 12] = [
    // A property written by the result, of either side, by a `typeof`.
    "interface L { data: string; count: ReturnType<typeof f> } interface F { error: string; count: number } function f(a: L | undefined, b: F | undefined) { if (a === b) { return a === undefined ? 0 : 1; } return 2; }",
    "interface L { data: string; count: ReturnType<typeof f> } interface F { error: string; count: number } function f(a: F | undefined, b: L | undefined) { if (a === b) { return a === undefined ? 0 : 1; } return 2; }",
    "interface L { a: number; k: typeof v } interface F { b: number; k: number } function l(): L | null { return null; } function g(): F | null { return null; } const v = (() => { const x = l(); if (x === g()) { const n = x; return n === null ? 1 : 2; } return 3; })();",
    "class S { a = 1; last: ReturnType<typeof f> = 0; } interface I { id: number; last: number } function f(s: S | null, i: I | null) { if (s === i) { return s === null ? 0 : 1; } return 2; }",
    // By its assertion, by a mapped type, by a type argument's member.
    "class S { a = 1; last = 0 as ReturnType<typeof f>; } interface I { id: number; last: number } function f(s: S | null, i: I | null) { if (s === i) { return s === null ? 0 : 1; } return 2; }",
    "type M = { [K in \"a\" | \"k\"]: K extends \"k\" ? ReturnType<typeof f> : number }; function f(x: M | null, y: { b: number; k: string } | null) { if (x === y) { return x === null ? 1 : 2; } return 3; }",
    "interface R { f: ReturnType<typeof f> } interface G<T> { a: number; k: T extends { f: infer U } ? U : never } function f(x: G<R> | null, y: { b: number; k: string } | null) { if (x === y) { return x === null ? 1 : 2; } return 3; }",
    // The property that tells a union's members apart, and an intersection.
    "interface L { a: number; k: ReturnType<typeof f> } type U = { p: L; t: 1 } | { p: null; t: 2 }; function f(u: U, y: { b: number; k: string } | null) { if (u.p === y) { return u.t === 2 ? 1 : 2; } return 3; }",
    "interface L { a: number; k: ReturnType<typeof f> } function f(x: (L & { c: number }) | null, y: { b: number; k: string } | null) { if (x === y) { return x === null ? 1 : 2; } return 3; }",
    // A member that the relation to what stays reads.
    "type S = { q: number; f: () => number }; type O = { p: number }; class C { q = 1; extra = 1; f() { const x = s(), y = c(); if (x === y) { const n = x; return n === null ? 1 : 2; } return 3; } } function s(): O | S | null { return null; } function c(): S | C | null { return null; }",
    // A member that a primitive's is read for.
    "class I { toString() { const u = g(), y = i(); if (u === y) { const n = u; return n === null ? \"n\" : \"s\"; } return \"d\"; } } function g(): unknown { return 1; } function i(): I { return new I(); }",
    "class L { get length() { const u = g(), y = l(); if (u === y) { const n = u; return n === null ? 1 : 2; } return 3; } } function g(): unknown { return 1; } function l(): L { return new L(); }",
];

/// To ask for it would be TypeScript's circularity error (TS7022, TS7023,
/// TS2502), which the program has not in TypeScript: nor where an
/// earlier declaration asks for the result before its function is checked.
#[test]
fn no_question_reaches_a_type_that_is_being_inferred() {
    for source in INFERRED {
        let early = if source.contains("function f(") {
            "let early: ReturnType<typeof f> | undefined; "
        } else {
            ""
        };
        for source in [source.to_string(), format!("{early}{source}")] {
            assert_eq!(pin(&source).diagnostics, Vec::<String>::new(), "{source}");
            assert_eq!(
                submilli(&source).diagnostics,
                Vec::<String>::new(),
                "{source}"
            );
        }
    }
}

/// What the types within an inferred function state is still asked there: a
/// literal's property, a class's written base, what a class implements.
#[test]
fn what_is_written_is_told_within_an_inferred_function() {
    for (types, x, y, pinned, ours) in [
        ("", "P | null", "Q | null", "null", "P | null"),
        (
            "class A { readonly kind = \"a\"; p = 1; } class B { readonly kind = \"b\"; q = 1; }",
            "A | null",
            "B | null",
            "null",
            "null",
        ),
        (
            "interface A { kind: \"a\"; p: number } interface B { kind: \"b\"; q: number }",
            "A | null",
            "B | null",
            "null",
            "null",
        ),
        (
            "class D { d = 1; } class A extends D { p = 1; } class B extends D { q = 1; }",
            "A | null",
            "B | null",
            "null",
            "null",
        ),
        (
            "interface S { area(): number } class C implements S { area() { return count(); } } function count() { return 1; }",
            "S | P | null",
            "C | null",
            "S | null",
            "S | null",
        ),
        (
            "type S = { q: number; f: () => number }; class C { q = 1; e = 1; f(): number { return 1; } }",
            "S | P | null",
            "C | null",
            "S | null",
            "S | null",
        ),
    ] {
        // (`first` asks for the result of `size` before `size` is checked.)
        let source = with_types(&format!(
            "{types} const first = size(); function get<T>(): T {{ return get<T>(); }} function size() {{ const x = get<{x}>(), y = get<{y}>(); if (x === y) {{ const probe = x; return probe === null ? 1 : 2; }} return 3; }}"
        ));
        if pinned == ours {
            kept(&source, pinned);
        } else {
            changed(&source, pinned, ours);
        }
    }
}

/// Where a type may not be asked within an inferred function, its equality
/// narrows as in TypeScript: a value of what stays leaves nothing else, by
/// whatever tells it so.
#[test]
fn what_is_not_told_within_an_inferred_function_narrows_as_in_typescript() {
    let user = "type U = { name: string }; type I = { id: number };";
    for (types, body) in [
        // A base class, a class that lists an interface's members or a base
        // of which implements it, a generic base: methods of no result.
        (
            "class A { n = \"n\"; hi() { return this.n; } } class D extends A { bark() { return 1; } }",
            "(x: A | P, y: D) => x === y ? x.hi() : \"\"",
        ),
        (
            "interface S { area(): number } class C { r = 2; area() { return this.r; } }",
            "(x: S | P, y: C) => x === y ? x.area() : 0",
        ),
        (
            "interface S { area(): number } class B implements S { r = 2; area() { return this.r; } } class C extends B { side() { return this.r; } }",
            "(x: S | P, y: C) => x === y ? x.area() : 0",
        ),
        (
            "class N<T> { constructor(readonly v: T) {} get() { return this.v; } } class C extends N<string> { up() { return this.v; } }",
            "(x: N<string> | P, y: C) => x === y ? x.get() : \"\"",
        ),
        // A literal's type, one made of another's, a generic alias.
        (
            &format!("{user} const u = {{ name: \"n\", age: 1 }};"),
            "(x: U | I | null) => x === u ? x.name : \"\"",
        ),
        (
            &format!("{user} const u = {{ name: \"n\", age: 1 }};"),
            "(x: U | I | null, y: typeof u) => x === y ? x.name : \"\"",
        ),
        (
            user,
            "(x: U | I | null, y: Readonly<U>) => x === y ? x.name : \"\"",
        ),
        (
            user,
            "(x: U | I | null, y: Pick<U & P, \"name\">) => x === y ? x.name : \"\"",
        ),
        (
            &format!("{user} type G<T> = {{ name: string; v: T }};"),
            "(x: U | I | null, y: G<number>) => x === y ? x.name : \"\"",
        ),
        // Two kinds, which share no object, written by a mapped type.
        (
            "type K = { kind: \"k\"; a: number }; type L = { kind: \"l\"; b: number };",
            "(x: Readonly<K> | string, y: Readonly<L> | string) => x === y ? x.length : 0",
        ),
        // The property that tells a union's members apart.
        (
            "interface S { area(): number } class C { r = 2; area() { return this.r; } }",
            "(o: { s: S; t: 1 } | { s: P; t: \"\" }, y: C) => o.s === y ? o.s.area() : 0",
        ),
        // An `unknown`, equal to a value of a class.
        (
            "class C { r = 2; area() { return this.r; } }",
            "(x: unknown, y: C): object | null => x === y ? x : null",
        ),
        (
            "class C { r = 2; area() { return this.r; } }",
            "(x: unknown, y: C) => x === y ? Object.keys(x) : []",
        ),
    ] {
        let source = with_types(&format!("{types} const f = {body};"));
        // (`early` asks for the result before the function is checked.)
        for source in [
            source.clone(),
            format!("let early: ReturnType<typeof f> | undefined; {source}"),
        ] {
            assert_eq!(pin(&source).diagnostics, Vec::<String>::new(), "{source}");
            assert_eq!(
                submilli(&source).diagnostics,
                Vec::<String>::new(),
                "{source}"
            );
        }
    }
}

#[test]
fn a_mapped_or_an_instantiated_type_is_told_within_an_inferred_function() {
    // By the members it is made of, where these are written (I-1259): the
    // equal branch keeps the type its object may be of, though the
    // function's result is being inferred.
    let types = "type K = { a: number; k: string }; type L = { b: number; k: string }; interface G<T> { a: T; k: string } type H<T> = { b: T; k: string };";
    for (left, right, kept_as) in [
        ("Readonly<K>", "Readonly<L>", "Readonly<K> | undefined"),
        ("G<number>", "H<number>", "G<number> | undefined"),
        ("K", "Readonly<L>", "K | undefined"),
        (
            "{ [P in keyof K]: K[P] }",
            "L",
            "{ a: number; k: string; } | undefined",
        ),
    ] {
        let source = format!(
            "{types} const early = f(undefined, undefined); function f(x: {left} | undefined, y: {right} | undefined) {{ if (x === y) {{ const probe = x; return x; }} return null; }}"
        );
        changed(&source, "undefined", kept_as);
    }
    // A type of optional properties alone may be of any object, in
    // TypeScript too.
    kept(
        &format!(
            "{types} const early = f(undefined, undefined); function f(x: Readonly<Partial<K>> | undefined, y: Pick<L, \"b\"> | undefined) {{ if (x === y) {{ const probe = x; return x; }} return null; }}"
        ),
        "Readonly<Partial<K>> | undefined",
    );
    // Two mapped types a property of which tells apart share no object.
    kept(
        "type K = { kind: \"k\"; a: number }; type L = { kind: \"l\"; b: number }; const early = f(\"\", \"\"); function f(x: Readonly<K> | string, y: Readonly<L> | string) { if (x === y) { const probe = x; return x; } return null; }",
        "string",
    );
}

/// The levels of mapped types a type is told through are bounded, and so is
/// the time.
#[test]
fn an_equality_of_deeply_mapped_types_is_narrowed_within_a_time_bound() {
    let members: String = (0..300).map(|at| format!("m{at}: number; ")).collect();
    let nested = |of: &str, depth: usize| {
        format!(
            "{}{of}{}",
            "Readonly<Partial<".repeat(depth),
            ">>".repeat(depth)
        )
    };
    for depth in [1, 4, 30] {
        let mut source = format!(
            "type K = {{ {members} a: number }}; type L = {{ {members} b: number }}; const early = f(undefined, undefined); function f(x: {} | undefined, y: {} | undefined) {{",
            nested("K", depth),
            nested("L", depth)
        );
        for _ in 0..100 {
            source.push_str(" if (x === y) { x; }");
        }
        source.push_str(" return x; }");
        let (checked, elapsed) = timed(source);
        assert_eq!(checked.diagnostics, Vec::<String>::new());
        assert!(elapsed < Duration::from_secs(20), "{depth}: {elapsed:?}");
    }
}

/// An answer that is not told is worked out once for a resolution, not at
/// each walk past the equality.
#[test]
fn many_equalities_of_untold_types_are_narrowed_within_a_time_bound() {
    const KINDS: usize = 40;
    let mut source = String::from("interface Base { ");
    for i in 0..KINDS {
        write!(source, "c{i}: number; ").unwrap();
    }
    source.push_str("} ");
    for side in ["L", "R"] {
        for i in 0..KINDS {
            let own = if i == 0 {
                "ReturnType<typeof f>"
            } else {
                "number"
            };
            write!(
                source,
                "interface {side}{i} extends Base {{ kind: \"{side}{i}\"; p{side}: {own} }} "
            )
            .unwrap();
        }
        let union: Vec<String> = (0..KINDS).map(|i| format!("{side}{i}")).collect();
        write!(source, "type T{side} = null | {}; ", union.join(" | ")).unwrap();
    }
    source.push_str("function f(x: TL, y: TR) { let n = 0; ");
    source.push_str(&"if (x === y) { n += 1; } ".repeat(KINDS));
    for i in 0..KINDS {
        write!(source, "if (n === {i}) return x === null ? {i} : 99; ").unwrap();
    }
    source.push_str("return 0; }");
    let (checked, taken) = timed(source);
    assert_eq!(checked.diagnostics, Vec::<String>::new());
    assert!(taken < Duration::from_secs(10), "{taken:?}");
}

#[test]
fn an_unknown_equal_to_a_value_a_primitive_may_be_keeps_its_type() {
    let sized = "interface Sized { readonly length: number } ";
    changed(
        &format!(
            "{sized}function f(x: unknown, y: Sized): void {{ if (x === y) {{ const probe = x; }} }}"
        ),
        "object",
        "unknown",
    );
    changed(
        &format!(
            "{sized}function f(x: {{}}, y: Sized): void {{ if (x === y) {{ const probe = x; }} }}"
        ),
        "object",
        "{}",
    );
    // Of no primitive: TypeScript's.
    kept(
        &with_types("function f(x: unknown, y: P): void { if (x === y) { const probe = x; } }"),
        "object",
    );
}

#[test]
fn an_equality_of_large_unions_is_narrowed_within_a_time_bound() {
    // Two unions of many object types, all apart by their kinds: each pair
    // is told by one property.
    let time = |n: usize| {
        let mut source = String::new();
        for (name, field) in [("L", "p"), ("R", "q")] {
            write!(source, "type {name} = null").unwrap();
            for at in 0..n {
                write!(source, " | {{ kind: \"{name}{at}\"; {field}{at}: number }}").unwrap();
            }
            source.push_str(";\n");
        }
        // (Each in a function of its own: TypeScript's walk past many tests
        // in one is slow in both modes.)
        for at in 0..20 {
            writeln!(
                source,
                "function f{at}(x: L, y: R): void {{ if (x === y) {{ const n: null = x; }} }}"
            )
            .unwrap();
        }
        let (checked, elapsed) = timed(source);
        assert_eq!(checked.diagnostics, Vec::<String>::new());
        elapsed
    };
    let small = time(100);
    let large = time(400);
    // (A test of each pair, as TypeScript's own: sixteen times as many.)
    assert!(
        large < small * 40 + Duration::from_secs(5),
        "{small:?} -> {large:?}"
    );
}

// ---------------------------------------------------------------------
// `void` (O-254)

#[test]
fn a_test_for_undefined_or_by_truth_leaves_void() {
    for (body, pinned, ours) in [
        ("if (o !== undefined) { const probe = o; }", "P", "void | P"),
        ("if (o != null) { const probe = o; }", "P", "void | P"),
        (
            "if (typeof o !== \"undefined\") { const probe = o; }",
            "P",
            "void | P",
        ),
        ("if (o) { const probe = o; }", "P", "void | P"),
        ("if (!o) { return; } const probe = o;", "P", "void | P"),
        ("const probe = o!;", "P", "void | P"),
        ("const probe = o ?? 1;", "1 | P", "void | 1 | P"),
        ("const probe = o || 1;", "1 | P", "void | 1 | P"),
        ("const probe = o && 1;", "void | 1", "void | 1"),
        (
            "switch (typeof o) { case \"undefined\": break; default: const probe = o; }",
            "P",
            "void | P",
        ),
        (
            "const [d = 1] = [o]; const probe = d;",
            "1 | P",
            "void | 1 | P",
        ),
    ] {
        let source = with_types(&format!(
            "function f(g: () => P | void): void {{ const o = g(); {body} }}"
        ));
        let (in_pin, in_ours) = crate::loop_condition_hook_tests::probes(&source);
        let sorted = |types: Vec<String>| {
            let mut parts: Vec<String> = types[0].split(" | ").map(str::to_string).collect();
            parts.sort_unstable();
            parts
        };
        let expected = |text: &str| sorted(vec![text.to_string()]);
        assert_eq!(sorted(in_pin), expected(pinned), "pin: {source}");
        assert_eq!(sorted(in_ours), expected(ours), "submilli: {source}");
    }
    // `void` alone: no value of a `string` or a member.
    for body in [
        "const s: string = g() ?? \"none\";",
        "const o = g(); if (o !== undefined) { const s: string = o; }",
    ] {
        let source = format!("function f(g: () => void): void {{ {body} }}");
        assert_eq!(pin(&source).diagnostics, Vec::<String>::new(), "{source}");
        assert_eq!(submilli(&source).diagnostics.len(), 1, "{source}");
    }
}

#[test]
fn a_test_that_void_does_not_pass_is_typescripts() {
    for (body, ty) in [
        ("if (o === undefined) { const probe = o; }", "undefined"),
        (
            "if (typeof o === \"string\") { const probe = o; }",
            "string",
        ),
        ("if (typeof o === \"number\") { const probe = o; }", "never"),
        ("if (o === \"a\") { const probe = o; }", "\"a\""),
    ] {
        kept(
            &format!("function f(g: () => string | undefined): void {{ const o = g(); {body} }}"),
            ty,
        );
    }
    kept(
        "function f(g: () => string | void): void { const o = g(); if (typeof o === \"string\") { const probe = o; } }",
        "string",
    );
    // The repair: `undefined` is taken away.
    kept(
        "function f(g: () => string | undefined): void { const probe = g() ?? \"none\"; }",
        "string",
    );
}

#[test]
fn void_leaves_a_type_that_nothing_tests_as_in_typescript() {
    // A spread, an object's rest, a `for…in` of a value that may be
    // `undefined` too, a contextual signature, a callback's type and an
    // optional property's.
    for source in [
        "function f(g: () => P | void): object { return { k: 1, ...g() }; }",
        "function f(g: () => P | void, c: boolean): object { const r = g(); return { ...r, ...(c && g()) }; }",
        "function f(o: { g?: () => P | void }): object { return { ...o.g?.() }; }",
        "function f<T extends P>(g: () => T | void): object { return { ...g() }; }",
        "function f(g: () => P | void): object { return { ...(g() ?? { a: 1 }) }; }",
        "function f(g: () => P | void): unknown { const { ...r } = g(); return r; }",
        "function f(o: { g?: () => P | void }): string { let s = \"\"; for (const k in o.g?.()) { s += k; } return s; }",
        "type Or<T> = ((x: number) => number) | T; function id<T>(x: T): T { return x; } const v: Or<void> = id;",
        "type Or<T> = ((x: P) => void) | T; interface M { m(c: Or<void>): void } interface N { m(c: ((x: P & Q) => void) | null): void } function f(m: M): (c: Or<void>) => void { return m.m; }",
        "type O<T> = { a?: string | T }; type In = { [k: string]: string }; function f(o: O<void>): In { return o as never; }",
    ] {
        let source = with_types(source);
        assert_eq!(pin(&source).diagnostics, Vec::<String>::new(), "{source}");
        assert_eq!(
            submilli(&source).diagnostics,
            Vec::<String>::new(),
            "{source}"
        );
    }
    // What the pin refuses stays its error: a call typed `void` alone.
    for source in [
        "function f(g: () => void): object { return { ...g() }; }",
        "function f(g: () => P | void): void { for (const k in g()) { } }",
    ] {
        let source = with_types(source);
        assert_eq!(
            submilli(&source).diagnostics,
            pin(&source).diagnostics,
            "{source}"
        );
        assert_eq!(pin(&source).diagnostics.len(), 1, "{source}");
    }
}

#[test]
fn a_guards_type_with_void_stays_itself_past_a_test() {
    // `isP(o)` leaves `void & P` of the `void`. No test wraps it in another
    // type (`NonNullable<…>`), of which a loop would find one more each turn.
    let guard = "function isP(v: unknown): v is P { return typeof v === \"object\"; } function f(g: () => Q | void, c: boolean): void { const o = g(); ";
    for (test, pinned) in [
        ("isP(o) && o", "Q & P"),
        ("isP(o) && o && o", "Q & P"),
        ("isP(o) && o !== undefined", "Q & P"),
        ("isP(o) && o != null", "Q & P"),
        ("isP(o) && typeof o !== \"undefined\"", "Q & P"),
    ] {
        changed(
            &with_types(&format!(
                "{guard}if ({test}) {{ const n: number = o.a; const p: P = o; const probe = o; }} }}"
            )),
            pinned,
            "(void | Q) & P",
        );
    }
    // The test that `void` passes as `undefined` does.
    kept(
        &with_types(&format!(
            "{guard}if (isP(o) && !o) {{ const probe = o; }} }}"
        )),
        "void & P",
    );
    // What does not pass a test is left out, and nothing takes its place.
    let nullable = guard.replace("Q | void", "Q | void | null");
    for (body, left) in [
        ("if (isP(o) && o === null) { const probe = o; }", "never"),
        (
            "if (c || isP(o)) { if (o === null) { const probe = o; } }",
            "null",
        ),
        (
            "if (c || isP(o)) { if (o !== null) { const probe = o; } }",
            "void | Q",
        ),
    ] {
        kept(&with_types(&format!("{nullable}{body} }}")), left);
    }
    for body in [
        "while (isP(o)) { while (o) { if (c) { break; } } }",
        "while (isP(o)) { while (o !== undefined) { if (c) { break; } } }",
        "while (isP(o)) { if (o) { c; } while (c) { if (o) { c; } } }",
    ] {
        let source = with_types(&format!("{guard}{body} const probe = o; }}"));
        kept(&source, "void | Q");
        let (_, elapsed) = timed(source);
        assert!(elapsed < Duration::from_secs(5), "{elapsed:?}: {body}");
    }
}

#[test]
fn an_initialized_variable_that_may_be_void_is_unassigned_past_a_test_of_its_type() {
    // Row `void-variable-unassigned` (O-741), which PRF-269 builds: until then
    // this is what both modes report. TypeScript takes the `undefined` that
    // `typeof o === "undefined"` leaves of a `void` for that of a variable with no
    // value yet (TS2454), and which reads it does so at follows here from what
    // row `void-member-narrowing` leaves.
    let unassigned = ["TS2454: Variable 'o' is used before being assigned."];
    for (body, in_pin, in_ours) in [
        // In both modes.
        (
            "if (typeof o === \"undefined\") { return o; } return;",
            true,
            true,
        ),
        // TypeScript's alone (I-2459).
        (
            "if (typeof o === \"undefined\") { if (c) { o = true; } } return o;",
            true,
            false,
        ),
        // Ours alone.
        (
            "if (o && typeof o !== \"undefined\") { c; } return o;",
            false,
            true,
        ),
        (
            "if (!o) { return; } if (typeof o !== \"undefined\") { c; } return o;",
            false,
            true,
        ),
        // The repair, and a test that leaves no `undefined`.
        ("if (o && o !== undefined) { c; } return o;", false, false),
    ] {
        // (A `const`, which nothing in the body may assign, as well.)
        for word in ["let", "const"] {
            if word == "const" && body.contains("o = ") {
                continue;
            }
            let source = format!(
                "function f(g: () => true | void, c: boolean): true | void {{ {word} o = g(); {body} }}"
            );
            let expected = |has: bool| if has { unassigned.to_vec() } else { Vec::new() };
            assert_eq!(pin(&source).diagnostics, expected(in_pin), "pin: {source}");
            assert_eq!(submilli(&source).diagnostics, expected(in_ours), "{source}");
        }
    }
    kept(
        "function f(g: () => true | undefined, c: boolean): void { let o = g(); if (o && typeof o !== \"undefined\") { c; } const probe = o; }",
        "true | undefined",
    );
}
