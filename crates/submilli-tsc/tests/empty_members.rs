//! An empty array where no member or element names it (PRF-426, D-2082 to D-2088; I-3776 to
//! I-3779, I-3781 to I-3783, I-3786): what a member is given later, what an operator, a call, a
//! loop and a pattern do with an element, a class's members at the type of a place, variables
//! that take each other's arrays, and a written union type that an element narrows. Row
//! `array-invariance` (O-20). An accepted program has no diagnostic in either mode, and gives what
//! Node gives (but for a cast, which is tested at the run); a refused one has the row's error in `submilli` mode alone.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
// (A test's table of programs is its length.)
#![allow(clippy::too_many_lines)]

mod common;

use std::time::{Duration, Instant};

use common::empties::{all_accepted, all_refused, among};
use common::rows::{checked, refused};
use common::time_limits::time_limit;

/// A member holds the array of each assignment to it that the flow leads to the read from, and a
/// field that of every one (I-3776, D-2082).
#[test]
fn a_member_holds_the_arrays_that_it_is_given() {
    all_refused(&[
        (
            r"const c = { x: (b = []) }; c.x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r"const c = { x: [] }; c.x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            "class A { xs = []; }\nconst a = new A(); a.xs = (o = []); o.push(1); const t: string = a.xs[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r"const c = { x: (b = []) }; if (w) c.x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r"const c = { v: { x: (b = []) } }; c.v.x = (o = []); o.push(1); const t: string = c.v.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        // (Of a field with no initializer, TypeScript takes the type from the constructor.)
        (
            "class A { xs; constructor() { let o: (string | number)[] = []; this.xs = (o = []); o.push(1); } }\nconst a = new A(); const t: string = a.xs[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        // (Read before it is given another place's.)
        r#"const c = { x: (b = []) }; b.push("a"); const t: string = c.x[0]!; c.x = (o = []); o.push(1); return t.toUpperCase();"#,
        r#"const c = { x: [] }; (c.x as string[]).push("a"); const t: string = c.x[0]!; c.x = (o = []); o.push(1); return t.toUpperCase();"#,
        "class A { xs; constructor() { let b: string[] = []; this.xs = (b = []); b.push(\"x\"); } }\nconst a = new A(); const t: string = a.xs[0]!; return t.toUpperCase();",
        // (Past the assignment, the array of the literal is no longer there.)
        r#"const c = { x: (o = []) }; c.x = (b = []); b.push("a"); const t: string = c.x[0]!; return t.toUpperCase();"#,
        r"const c = { x: (b = []) }; c.x = (o = []); o.push(1); const t: SN = c.x[0]!; return String(t);",
        r#"const c = { x: (b = []), y: (o = []) }; c.y = (o = []); o.push(1); b.push("a"); const t: string = c.x[0]!; return t.toUpperCase();"#,
    ]);
}

/// By one name, a union's member is one class's field past a test and another's past its other
/// branch: each read meets what its own class's field is given, whichever is read first.
#[test]
fn a_field_of_a_union_is_that_of_the_class_that_a_test_leaves() {
    let classes =
        "class A { xs = []; k: \"a\" = \"a\"; }\nclass D { xs = []; k: \"d\" = \"d\"; }\n";
    let given = "const a = new A(); const d = new D(); a.xs = (b = []); b.push(\"s\"); d.xs = (o = []); o.push(1); const v: A | D = w ? a as A | D : d;";
    let wide = "const s: SN = v.xs[0]!; return String(s);";
    let narrow = "const t: string = v.xs[0]!; return t.toUpperCase();";
    for (k, then, last) in [("d", wide, narrow), ("a", narrow, wide)] {
        all_accepted(&[&format!(
            "{classes}{given} if (v.k === \"{k}\") {{ {then} }} {last}"
        )]);
    }
    for (k, then, last) in [("a", wide, narrow), ("d", narrow, wide)] {
        all_refused(&[(
            &format!("{classes}{given} if (v.k === \"{k}\") {{ {then} }} {last}"),
            &[("TS2322", "t")],
        )]);
    }
}

/// What an operator makes of an element is of the types that the readers put in the array until
/// then, and is asked again past another; and members that take one another's arrays in a long
/// chain are followed to its end.
#[test]
fn what_is_known_of_an_element_is_asked_again_past_what_is_put_there() {
    for before in ["", "const f = () => r.toFixed(); f();"] {
        all_refused(&[(
            &format!(
                "const c = (b = []); b.push(\"z\"); const q = {{ x: [] }}; const r = q.x[0]! + 1; {before} q.x.push(c[0]!); return r.toFixed();"
            ),
            &[("TS2339", "toFixed")],
        )]);
    }
    for length in [5, 20, 60] {
        let functions = (0..length)
            .map(|index| {
                format!(
                    "const f{index} = () => {{ c.m{index} = c.m{}; }};",
                    index + 1
                )
            })
            .collect::<Vec<_>>()
            .join(" ");
        let members = (0..=length)
            .map(|index| format!("m{index}: (b = [])"))
            .collect::<Vec<_>>()
            .join(", ");
        for (of, at) in [("o", &[("TS2322", "t")][..]), ("b", &[])] {
            all_refused(&[(
                &format!(
                    "const c = {{ {members} }}; {functions} c.m{length} = ({of} = []); const t: string = c.m0[0]!; return t;"
                ),
                at,
            )]);
        }
    }
}

/// A cast of a member is no reader that the others agree with, but the value that it puts in the
/// array is one of theirs (I-3776, D-2082); another cast is tested where it runs.
#[test]
fn what_a_cast_puts_in_an_array_is_read_by_the_others() {
    all_refused(&[
        (
            r#"const c = { x: [] }; (c.x as (string | number)[]).push("d"); const t: number = c.x[0]!; return t.toFixed();"#,
            &[("TS2345", r#""d""#)],
        ),
        (
            r"const c = { x: [] }; [(c.x as SN[])[0]] = [1]; const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "(c.x as SN[])[0]")],
        ),
    ]);
    all_accepted(&[
        r#"const c = { x: [] }; (c.x as SN[]).push("d"); const t: string = c.x[0]!; return t.toUpperCase();"#,
        r#"const c = { x: [] }; (c.x as SN[]).push("d"); (c.x as SN[]).push(1); const t: SN = c.x[1]!; return String(t);"#,
        r"const c = { x: [] }; (c.x as SN[]).push(1); const t = c.x as string[]; return String(t.length);",
    ]);
}

/// An operator, a call, a `new`, a loop and a spread take each type that the holder gives the
/// element, or TypeScript's error of that type is the program's; and what an operator gives of it
/// goes on (I-3777, D-2084).
#[test]
fn an_operator_a_call_and_a_loop_take_what_the_holder_gives() {
    let of = |given: &str, used: &str| {
        format!(
            "const c = (o = []); o.push({given}); const h = w ? c[0]! : {}; {used}",
            if given == "1" { "\"none\"" } else { "2" }
        )
    };
    for (given, used, at) in [
        (
            "1",
            "let r = \"\"; for (const x of h) r += x; return r;",
            ("TS2488", "h"),
        ),
        ("1", "return [...h].join();", ("TS2488", "h")),
        ("1", "const [a] = h; return a!;", ("TS2488", "h")),
        (
            "1",
            "let a: string | undefined; [a] = h; return a!;",
            ("TS2488", "h"),
        ),
        (
            "1",
            "const t: string = h + 1; return t.toUpperCase();",
            ("TS2365", "h + 1"),
        ),
        ("\"q\"", "return (h * 2).toFixed();", ("TS2362", "h")),
        ("\"q\"", "return String(h < 3);", ("TS2365", "h < 3")),
        (
            "\"q\"",
            "let k = h; k += 1; return k.toFixed();",
            ("TS2365", "k += 1"),
        ),
        (
            "\"q\"",
            "let k = h; k++; return k.toFixed();",
            ("TS2356", "k"),
        ),
        ("\"q\"", "return [1, 2, 3][h]!.toFixed();", ("TS7015", "h")),
    ] {
        all_refused(&[(&of(given, used), &[at])]);
    }
    all_refused(&[
        (
            r#"type F = (() => string) | string; let q: F[] = []; const c = (q = []); q.push("x"); const h = w ? c[0]! : () => "a"; return h();"#,
            &[("TS2349", "h")],
        ),
        (
            r#"type F = (x: number) => string; let q: F[] = []; const c = (q = []); const h = w ? c[0]! : (x: string) => x; return h("a");"#,
            &[("TS2345", r#""a""#)],
        ),
        (
            r#"type F = () => SN; let q: F[] = []; const c = (q = []); q.push(() => 1); const h = w ? c[0]! : () => "a"; return h().toUpperCase();"#,
            &[("TS2339", "toUpperCase")],
        ),
        (
            r#"const c = (o = []); o.push("z"); const h = w ? c[0]! : { a: 1 }; return String("a" in h);"#,
            &[("TS2322", "h")],
        ),
        // (What a `+` gives of a string is one.)
        (
            r#"const c = (b = []); b.push("z"); const h = c[0]! + 1; return h.toFixed();"#,
            &[("TS2339", "toFixed")],
        ),
        (
            r#"const c = (b = []); b.push("z"); let s = 0; for (const x of c) s += x; return s.toFixed();"#,
            &[("TS2322", "s")],
        ),
        (
            r#"type Q = "a" | "b"; let q: Q[] = []; const c = (q = []); q.push("b"); const m = { a: "x", b: 1 }; const h = w ? c[0]! : "a"; const t: string = m[h]; return t;"#,
            &[("TS2322", "t")],
        ),
        (
            r"const c = (o = []); o.push(1); return [...c[0]!].join();",
            &[("TS2488", "c[0]!")],
        ),
    ]);
    all_accepted(&[
        // (An operator that takes every type of the holder.)
        r#"const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; return h + "x" + String(h === "none") + String(!h) + typeof h + `${h}`;"#,
        r#"const c = (o = []); o.push("5"); const h = w ? c[0]! : 2; return (+h).toFixed() + (-h).toFixed();"#,
        r#"const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; let r = "q"; r += h; const t: string = r; return t.toUpperCase();"#,
        r#"const c = (o = []); o.push(1); let r = "q"; for (const x of c) r += x; return r.toUpperCase();"#,
        r"let q: number[] = []; const c = (q = []); q.push(1); const h = (w ? c[0]! : 1) + 1; return (h * 2).toFixed();",
        // (Past a test, what is left.)
        r#"const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; let r = ""; if (typeof h === "string") for (const x of h) r += x; return r;"#,
        r#"const c = (o = []); o.push("5"); const h = w ? c[0]! : 2; return typeof h === "number" ? (h * 2).toFixed() : h;"#,
        r#"type F = (x: string) => string; let q: F[] = []; const c = (q = []); q.push((x) => x.toUpperCase()); const h = w ? c[0]! : (x: string) => x; return h("a");"#,
    ]);
}

/// A place that the program writes `never` for takes no element (I-3777, D-2084), but one that it
/// casts to that; and the cast names no type of the element (I-3786).
#[test]
fn a_written_never_takes_no_element() {
    all_refused(&[
        (
            r"const c = (o = []); o.push(1); const f = (): never => c[0]!; const t: string = f(); return t.toUpperCase();",
            &[("TS2322", "c[0]!")],
        ),
        (
            r"const c = (o = []); o.push(1); function f(): never { return c[0]!; } const t: string = f(); return t;",
            &[("TS2322", "return")],
        ),
        (
            r"const c = (o = []); o.push(1); const u: never = c[0]!; const t: string = u; return t.toUpperCase();",
            &[("TS2322", "u")],
        ),
        (
            r"const c = (o = []); o.push(1); const f = (x: never): string => x; return f(c[0]!).toUpperCase();",
            &[("TS2345", "c[0]!")],
        ),
        (
            r"const c = (o = []); o.push(1); const t: string = c[0]! as never; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"const c = (b = []); b.push("x"); const h = w ? c[0]! : "none"; const f = (x: never): string => String(x); return f(h as never);"#,
        r#"type Q = "a" | "b"; let q: Q[] = []; const c = (q = []); q.push("b"); const f = (x: never): string => x; const h = w ? c[0]! : "a"; if (h === "a") return h; if (h === "b") return h; return f(h);"#,
        r#"const c = (b = []); b.push("x"); const t: string = id(c[0]!); return t;"#,
    ]);
}

/// A place with members that a class declares with no written type is related by what they hold
/// (I-3778, D-2085).
#[test]
fn a_class_s_members_are_related_where_the_object_goes() {
    let class =
        "class A { xs = []; n = 1; get ys() { return this.xs; } f() { return this.xs[0]!; } }";
    for (place, read) in [
        (
            "const p: { readonly xs: readonly string[] } = a;",
            "upper(p.xs)",
        ),
        (
            "const p: { readonly ys: readonly string[] } = a;",
            "upper(p.ys)",
        ),
        ("const p: { f(): string } = a;", "p.f().toUpperCase()"),
        (
            "const p: { readonly v: { readonly xs: readonly string[] } } = { v: a };",
            "upper(p.v.xs)",
        ),
        (
            "const p: readonly { readonly xs: readonly string[] }[] = [a];",
            "upper(p[0]!.xs)",
        ),
    ] {
        let body = format!(
            "{class}\nconst a = new A(); (a.xs as number[]).push(1); {place} return {read};"
        );
        all_refused(&[(&body, &[("TS2352", "a.xs as number[]")])]);
        let sound = body
            .replace("number[]", "string[]")
            .replace("push(1)", "push(\"s\")");
        all_accepted(&[&sound]);
    }
    all_refused(&[(
        &format!(
            "{class}\nconst a = new A(); (a.xs as number[]).push(1); const f = (p: {{ readonly xs: readonly string[] }}): string => upper(p.xs); return f(a);"
        ),
        &[("TS2352", "a.xs as number[]")],
    )]);
    all_accepted(&[
        &format!(
            "{class}\nconst a = new A(); (a.xs as number[]).push(1); const p: {{ readonly n: number }} = a; return p.n.toFixed();"
        ),
        &format!(
            "{class}\nconst a = new A(); (a.xs as number[]).push(1); const p: A = a; return String(p.xs.length);"
        ),
    ]);
}

/// Before a `?.` a `null` of the holder's type is no error, as TypeScript has none at that type
/// (I-3779, D-2087); and the `undefined` that the chain then gives is not lost.
#[test]
fn what_a_question_gives_of_an_element_is_told() {
    all_refused(&[
        (
            r#"let q: (string | undefined)[] = []; const c = (q = []); q.push(undefined); const h = c.length > 0 ? c[0] : "a"; const t: string = h?.toUpperCase(); return String(t.length);"#,
            &[("TS2322", "t")],
        ),
        (
            r#"let q: ({ s: string } | null)[] = []; const c = (q = []); q.push(null); let r = ""; for (const x of [...c, { s: "a" }]) { const t: string = x?.s; r += t.toUpperCase(); } return r;"#,
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"let q: (string | null)[] = []; const c = (q = []); q.push("z"); const h = w ? c[0] : "a"; return h?.toUpperCase() ?? "n";"#,
        r#"let q: ({ f: () => string } | null)[] = []; const c = (q = []); q.push({ f: () => "z" }); let h: { f: () => string } | null | undefined = null; h = w ? c[0] : { f: () => "d" }; return h?.f() ?? "n";"#,
        r#"let q: (string | null)[] = []; const c = (q = []); q.push(null); const h = c.length > 0 ? c[0] : "a"; return String(h);"#,
        r#"let q: (string | undefined)[] = []; const c = (q = []); q.push(undefined); const h = c.length > 0 ? c[0] : "a"; return String(h?.toUpperCase());"#,
    ]);
}

/// An assignment to a member ends what the literal gave it only where the object has no other name
/// (D-2082): by one, it may be given another array after it.
#[test]
fn an_assignment_to_a_member_of_an_object_of_two_names_is_not_the_last() {
    let again = "o.push(1); const t: string = c.x[0]!; return t.toUpperCase();";
    for (made, by) in [
        ("const d = c; c.x = (b = []);", "d.x = (o = []);"),
        ("c.x = (b = []); const d = { c };", "d.c.x = (o = []);"),
        ("c.x = (b = []); const g = () => c;", "g().x = (o = []);"),
        ("c.x = (b = []);", "(c as { x: SN[] }).x = (o = []);"),
        ("c.x = (b = []);", "[c][0]!.x = (o = []);"),
        ("c.x = (b = []);", "(w ? c : c).x = (o = []);"),
        ("c.x = (b = []);", "Object.assign(c, { x: (o = []) });"),
        (
            "c.x = (b = []); const f = (e: typeof c): void => { e.x = (o = []); };",
            "f(c);",
        ),
    ] {
        let body = format!("const c = {{ x: (o = []) }}; {made} {by} {again}");
        all_refused(&[(&body, &[("TS2322", "t")])]);
    }
    all_refused(&[
        (
            r"const inner = { x: (o = []) }; const c = { v: inner }; c.v.x = (b = []); inner.x = (o = []); o.push(1); const t: string = c.v.x[0]!; return t;",
            &[("TS2322", "t")],
        ),
        (
            r"const inner = { v: { x: (o = []) } }; const c = { ...inner }; c.v.x = (b = []); inner.v.x = (o = []); o.push(1); const t: string = c.v.x[0]!; return t;",
            &[("TS2322", "t")],
        ),
        (
            r#"const cs = [{ x: (o = []) }]; for (const c of cs) { c.x = (b = []); cs[0]!.x = (o = []); o.push(1); const t: string = c.x[0]!; return t; } return "";"#,
            &[("TS2322", "t")],
        ),
        (
            r"const c = { x: [] }; const d = c; c.x = []; (d.x as number[]).push(1); const t: string = c.x[0]!; return t;",
            &[("TS2352", "d.x as number[]")],
        ),
    ]);
    all_accepted(&[
        // (Its other uses lead to a member, or to the array itself.)
        r#"const c = { v: { x: (o = []) }, n: 1 }; const n = c.n; c.v.x = (b = []); b.push("a"); const xs = c.v.x; const t: string = c.v.x[0]!; return t.toUpperCase() + n + xs.length;"#,
        r#"let c = { x: (o = []) }; c = { x: (o = []) }; c.x = (b = []); b.push("a"); const t: string = c.x[0]!; return t.toUpperCase();"#,
    ]);
}

/// An assignment by an operator to what holds an element is asked at the holder's type once, where
/// TypeScript has an error at its own type too: the base's error stays (D-2084).
#[test]
fn an_assignment_by_an_operator_to_an_element_is_asked_once() {
    // (The error is TypeScript's own, and the same in both modes.)
    for body in [
        r"let q: number[] = []; const c = (q = []); q.push(3); c[0] += 1; return q.join();",
        r#"const c = (b = []); let k = w ? c[0]! : 1; k += "x"; return String(k);"#,
        r#"const c = (b = []); let k: string | number = w ? c[0]! : 1; k += "x"; return String(k);"#,
        r"let q: number[] = []; const c = (q = []); const h = [c[0]!]; h[0]! += 1; return h.join();",
        r#"for (let x of (b = [])) { x += "!"; } return "";"#,
        r#"const c = { x: [] }; c.x[0]! += "x"; return "";"#,
    ] {
        for pin in [true, false] {
            let codes: Vec<String> = checked(&among(body), pin)
                .iter()
                .map(|error| error.code.to_string())
                .collect();
            assert_eq!(codes, ["TS2322"], "pin {pin}: {body}");
        }
    }
    all_accepted(&[
        r#"const c = (b = []); b.push("x"); let h = w ? c[0]! : "s"; h += "x"; h += c[0]!; return h;"#,
    ]);
}

/// Variables that take each other's arrays hold all of them, whichever is read first (I-3781,
/// D-2083).
#[test]
fn variables_of_a_cycle_hold_what_any_of_them_does() {
    let reads = [
        "const s: string | number = a[0]!;",
        "const t: string = p[0]!; t.toUpperCase();",
    ];
    let given = |reads: [&str; 2], of: &str| {
        format!(
            "let a = (b = []); let p = (b = []); let c = (b = []); let d = ({of} = []); {of}.push(\"s\"); let n = 0; while (n < 5) {{ n++; if (n > 1) {{ {} {} }} a = c; c = d; d = p; p = a; }} return \"\";",
            reads[0], reads[1]
        )
    };
    for reads in [reads, [reads[1], reads[0]]] {
        all_refused(&[(&given(reads, "o"), &[("TS2322", "t")])]);
        all_accepted(&[&given(reads, "b")]);
    }
}

/// The ways to give, to write and to read an empty array of I-3782 (D-2086).
#[test]
fn the_ways_to_give_to_write_and_to_read_are_followed() {
    all_refused(&[
        (
            "class A { xs = []; get ys() { return this.xs; } }\nconst a = new A(); const t: string = a.ys[0]!; (a.xs as number[]).push(1); return t;",
            &[("TS2352", "a.xs as number[]")],
        ),
        (
            r#"let r = ""; [{ x: [] }].map((c) => { (c.x as SN[]).push(1); return c; }).map((c) => { const t: string = c.x[0]!; r += t.toUpperCase(); return t; }); return r;"#,
            &[("TS2345", "1")],
        ),
        (
            r#"const e = (b = []); const q = w ? e : o; q["push"](1); return upper(b);"#,
            &[("TS2345", "1")],
        ),
        (
            r"const e = (b = []); const q = w ? e : o; [q[0]] = [1]; return upper(b);",
            &[("TS2322", "q[0]")],
        ),
        (
            r"const e = (b = []); const q = w ? e : o; for (q[0] of [1]) {} return upper(b);",
            &[("TS2322", "q[0]")],
        ),
        (
            r#"const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; const { length: n } = h; return n.toFixed();"#,
            &[("TS2339", "length")],
        ),
        (
            r#"const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; let n: number; ({ length: n } = h); return n.toFixed();"#,
            &[("TS2339", "length")],
        ),
        (
            r#"const c = (o = []); o.push(1); const h = { v: w ? c[0]! : "none" }; const { v: { length: n } } = h; return n.toFixed();"#,
            &[("TS2339", "length")],
        ),
        (
            r#"const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; let r = ""; for (const { length: n } of [h]) r += n.toFixed(); return r;"#,
            &[("TS2339", "length")],
        ),
        (
            r#"const k = (w ? "a" : "b") as K; const c = (o = []); o.push(1); const r: Partial<Record<"a" | "b", string>> = { [k]: c[0]! }; return (r.a ?? r.b ?? "").toUpperCase();"#,
            &[("TS2322", "r")],
        ),
        (
            r#"const c = (o = []); o.push(1); const t: string = Object.assign({ a: "x" }, { b: c[0]! }).b; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = (o = []); o.push(1); const t: string = Object.fromEntries([["a", c[0]!]])["a"]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"type U = { v: string } | { v: number }; let q: U[] = []; const c = (q = []); q.push({ v: 1 }); const h = w ? c[0]! : { v: "x" }; return h.v.toUpperCase();"#,
            &[("TS2339", "toUpperCase")],
        ),
    ]);
    all_accepted(&[
        r#"let r = ""; [{ x: [] }].map((c) => { (c.x as string[]).push("a"); return c; }).map((c) => { const t: string = c.x[0]!; r += t.toUpperCase(); return t; }); return r;"#,
        r#"const e = (b = []); const q = w ? e : o; q["push"]("a"); [q[1]] = ["x"]; for (q[2] of ["a", "b"]) {} return upper(b);"#,
        r#"let q: (string | string[])[] = []; const c = (q = []); q.push("ab"); const h = w ? c[0]! : "none"; const { length: n } = h; return n.toFixed();"#,
        r#"const k = (w ? "a" : "b") as K; const c = (b = []); b.push("x"); const r: Partial<Record<"a" | "b", string>> = { [k]: c[0]! }; return (r.a ?? r.b ?? "").toUpperCase();"#,
        r#"const c = (b = []); b.push("x"); const t: string = Object.assign({ a: 1 }, { b: c[0]! }).b; const u: string = Object.fromEntries([["a", c[0]!]])["a"]!; return t.toUpperCase() + u;"#,
        r#"const c = (o = []); o.push("x"); const d = [c[0]!]; const n: number = d.length; return n.toFixed();"#,
    ]);
}

/// A cast of a function that gives an element is that of a typed function, which nothing tests at
/// the run (I-3783, D-2088).
#[test]
fn a_cast_of_a_function_that_gives_an_element_is_as_of_a_typed_one() {
    let of = |array: &str, given: &str, cast: &str| {
        format!(
            "const c = ({array} = []); {array}.push({given}); const g = () => {}; const f = g as {cast}; return String(f());",
            if cast.contains("[]") { "c" } else { "c[0]!" }
        )
    };
    for cast in ["() => string", "() => string[]"] {
        let source = among(&of("o", "1", cast));
        let text = format!("g as {cast}");
        refused(&source, &[("STC0086", &text, "cast-targets")]);
        all_accepted(&[&of("b", "\"x\"", cast)]);
    }
    // (A function that a name declares, too; with no cast, the assignment is the site.)
    let named = "const c = (o = []); o.push(1); function g() { return c[0]!; }";
    refused(
        &among(&format!("{named} const f = g as () => string; return f();")),
        &[("STC0086", "g as () => string", "cast-targets")],
    );
    all_refused(&[(
        &format!("{named} const f: () => string = g; return f();"),
        &[("TS2322", "f")],
    )]);
    all_accepted(&[
        r#"const c = (b = []); b.push("x"); function g() { return c[0]!; } const f: () => string = g; const e = g as () => string; return f() + e();"#,
        &of("o", "1", "() => SN"),
        r#"const c = { x: [] }; (c.x as string[]).push("x"); const g = () => c.x[0]!; const f = g as () => string; return f();"#,
    ]);
}

/// A written union type that an element narrows is at what its holder gives (I-3786, D-2083).
#[test]
fn a_written_union_is_not_narrowed_by_an_element() {
    all_refused(&[
        (
            r#"const c = (o = []); o.push(1); const s: string | number = w ? c[0]! : "b"; const t: string = s; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = (o = []); o.push(1); let s: string | number = "a"; s = w ? c[0]! : "b"; const t: string = s; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = (o = []); o.push(1); const g: { v: string | number } = { v: "b" }; g.v = w ? c[0]! : "z"; const t: string = g.v; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"const c = (b = []); b.push("x"); const s: string | number = w ? c[0]! : "b"; const t: string = s; return t.toUpperCase();"#,
        r#"const c = (o = []); o.push(1); let s: string | number = w ? c[0]! : "b"; s = "q"; const t: string = s; return t.toUpperCase();"#,
    ]);
}

/// The value of an assignment is a second name of the object that it gives (D-2082).
#[test]
fn what_an_assignment_gives_on_is_another_name() {
    let past = "c.v.x = (b = []); d.x = (o = []); o.push(1); const t: string = c.v.x[0]!; return t.toUpperCase();";
    all_refused(&[
        (
            &format!(
                "const c = {{ v: {{ x: (o = []) }} }}; const d = (c.v = {{ x: (o = []) }}); {past}"
            ),
            &[("TS2322", "t")],
        ),
        (
            r"let c = { x: (o = []) }; const d = (c = { x: (o = []) }); c.x = (b = []); d.x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r"let c = { x: (o = []) }; const d = [(c = { x: (o = []) })]; c.x = (b = []); d[0]!.x = (o = []); o.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"const c = { v: { x: (b = []) } }; c.v = { x: (o = []) }; c.v.x = (b = []); b.push("s"); const t: string = c.v.x[0]!; return t.toUpperCase();"#,
    ]);
}

/// An assignment to a member ends the earlier ones, of an object of two names too, and where the
/// whole object goes on: what stays is what the object was made with (D-2082).
#[test]
fn an_assignment_to_a_member_ends_those_before_it() {
    let given = r#"c.x = (o = []); c.x = (b = []); b.push("s");"#;
    for program in [
        format!(
            "const c = {{ x: (b = []) }}; {given} const u = [c]; const t: string = c.x[0]!; return t.toUpperCase() + u.length;"
        ),
        format!(
            "const c = {{ x: (b = []) }}; {given} const t: string = c.x[0]!; return t.toUpperCase() + JSON.stringify(c);"
        ),
        format!(
            "const c = {{ x: (b = []) }}; {given} const d = c; const t: string = d.x[0]!; return t.toUpperCase();"
        ),
        format!(
            "function f() {{ const c = {{ x: (b = []) }}; {given} return c; }} const t: string = f().x[0]!; return t.toUpperCase();"
        ),
        format!(
            "function g(p: {{ x: string[] }}) {{ return p.x[0]!.toUpperCase(); }} const c = {{ x: (b = []) }}; {given} return g(c);"
        ),
        format!(
            "const mk = () => ({{ x: (b = []) }}); const c = mk(); {given} const t: string = c.x[0]!; return t.toUpperCase();"
        ),
        format!(
            "function g(c = {{ x: (b = []) }}) {{ {given} const t: string = c.x[0]!; return t.toUpperCase(); }} return g();"
        ),
    ] {
        all_accepted(&[&program]);
    }
    all_refused(&[
        (
            r"const c = { x: (b = []) }; c.x = (b = []); c.x = (o = []); o.push(1); const d = c; const t: string = d.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r"const c = { x: (b = []) }; if (w) c.x = (o = []); else c.x = (b = []); o.push(1); const d = c; const t: string = d.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        // (The next turn of the loop, and a call, meet it.)
        (
            r#"const c = { x: (b = []) }; for (let i = 0; i < 2; i++) { const d = c; if (i > 0) { const t: string = d.x[0]!; return t.toUpperCase(); } c.x = (o = []); o.push(1); } return "";"#,
            &[("TS2322", "t")],
        ),
        (
            r"const c = { x: (b = []) }; const f = () => { c.x = (o = []); }; c.x = (b = []); f(); o.push(1); const d = c; const t: string = d.x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r"const c = { x: (b = []) }; function g() { return c; } c.x = (o = []); o.push(1); const t: string = g().x[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
    ]);
}

/// What an operator makes of the holder's type is the next operator's operand, in the place of what
/// TypeScript made of a `never` (D-2084).
#[test]
fn an_operator_takes_what_another_made_of_an_element() {
    all_accepted(&[
        r#"const c = (b = []); b.push("s"); return String(c[0]! + 1 + 1);"#,
        r#"const c = (b = []); b.push("s"); const k = c[0]! + 1; return String(k + 1);"#,
        r#"const c = (b = []); b.push("s"); let k = c[0]! + 1; k += 1; return String(k);"#,
        r#"const c = (b = []); b.push("s"); return (c[0]! + c[0]! + 1).toString();"#,
        r#"const c = (b = []); b.push("s"); return [1, 2].map((n) => c[0]! + n + n).join();"#,
        r"let g: bigint[] = []; const c = (g = []); g.push(3n); return String(c[0]! * c[0]! * c[0]!);",
        r"let g: number[] = []; const c = (g = []); g.push(3); return String(c[0]! * 2 - 1 * c[0]!);",
    ]);
    all_refused(&[
        (
            r#"const c = (b = []); b.push("s"); return String((c[0]! + 1) * 2);"#,
            &[("TS2362", "(c[0]! + 1)")],
        ),
        (
            r#"const c = (b = []); b.push("s"); const n: number = c[0]! + 1 + 1; return n.toFixed();"#,
            &[("TS2322", "n")],
        ),
        // (A `1` that is there beside the element stays there.)
        (
            r"let g: bigint[] = []; const c = (g = []); g.push(3n); const h = w ? c[0]! : 1; return String(h * 2);",
            &[("TS2365", "h * 2")],
        ),
    ]);
}

/// The type that TypeScript took of what an operator made of a `never`, for a variable, a member, a
/// parameter or a call's type argument, is no more the program's (D-2084).
#[test]
fn a_type_that_is_told_by_what_an_operator_made_refuses_nothing() {
    for program in [
        "const h = { v: c[0]! + 1 }; h.v += 1; return String(h.v);",
        "const h = { v: { u: c[0]! + 1 } }; h.v.u += 1; return String(h.v.u);",
        "const h = wrap(c[0]! + 1); h.v += 1; return String(h.v);",
        "let j; j = c[0]! + 1; j += 1; return String(j);",
        "const g = (n = c[0]! + 1) => n + 1; return String(g());",
        "return String(id(c[0]! + 1) + 1);",
        "return [c[0]! + 1].map((n) => n + 1).join();",
        "return [1, 2].reduce((a, n) => a + n, c[0]! + 1).toString();",
        "const k = new Map([[\"a\", c[0]! + 1]]); return String(k.get(\"a\")! + 1);",
        "const s = [c[0]! + 1].slice(); return String(s[0]! + 1);",
        "return String([[c[0]! + 1]].flat()[0]! + 1);",
    ] {
        all_accepted(&[&format!("const c = (b = []); b.push(\"x\"); {program}")]);
    }
    all_accepted(&[
        "class Q { v; constructor(b: string[]) { const c = (b = []); b.push(\"x\"); this.v = c[0]! + 1; this.v += 1; } }\nreturn String(new Q(b).v);",
        r"let g: bigint[] = []; const c = (g = []); g.push(3n); return String(Object.values({ a: c[0]! * c[0]! })[0]! * c[0]!);",
    ]);
    // (A type that the program writes, or that another value tells, is.)
    for (program, error) in [
        (
            "let k = 0; k += c[0]! + 1; return String(k);",
            ("TS2322", "k"),
        ),
        (
            "const h: { v: number } = { v: 0 }; h.v += c[0]! + 1; return String(h.v);",
            ("TS2322", "h.v"),
        ),
        (
            "const h = { v: c[0]! + 1, n: 0 }; h.n += c[0]! + 1; return String(h.n);",
            ("TS2322", "h.n"),
        ),
        (
            "const g = (n: number = c[0]! + 1) => n + 1; return String(g());",
            ("TS2322", "n: number = c[0]! + 1"),
        ),
        (
            "return String(id(c[0]! + 1) * 2);",
            ("TS2362", "id(c[0]! + 1)"),
        ),
        ("return id(c[0]! + 1).toFixed();", ("TS2339", "toFixed")),
    ] {
        all_refused(&[(
            &format!("const c = (b = []); b.push(\"x\"); {program}"),
            &[error],
        )]);
    }
}

/// An `as const` names no type, so that it needs no proof.
#[test]
fn an_as_const_of_a_function_needs_no_proof() {
    all_accepted(&[
        r"function r() { return (b = []); } function q() { return { r, n: 1 }; } const all = [q] as const; return String(all[0]().r().length);",
        r"function q() { return { m() { return (b = []); } }; } const all = { q } as const; return String(all.q().m().length);",
    ]);
}

/// Each walk is of the order of the program, or of what the flow's was before.
#[test]
fn many_uses_are_asked_in_bounded_time() {
    let repeated = |count: usize, each: &str| each.repeat(count);
    let numbered = |count: usize, each: fn(usize) -> String| {
        (0..count).map(each).collect::<Vec<_>>().join(" ")
    };
    let wide = numbered(300, |index| format!("x{index} = [];"));
    let given = numbered(300, |index| {
        format!("{{ const p: {{ readonly x{index}: readonly string[] }} = a; }}")
    });
    let cycle = numbered(100, |index| format!("let a{index} = (b = []);"));
    let turned = numbered(100, |index| {
        format!("a{index} = a{};", (index * 7 + 1) % 100)
    });
    for body in [
        format!(
            "const c = (b = []); const h = w ? c[0]! : \"a\"; return \"\"{};",
            repeated(900, " + h")
        ),
        format!(
            "const c = {{ x: [] }}; (c.x as string[]).push(\"a\"); const h = w ? c.x[0]! : \"a\"; return \"\"{};",
            repeated(900, " + h")
        ),
        format!(
            "const c = {{ x: (b = []) }}; {} return \"\";",
            repeated(
                500,
                "c.x = (b = []); { const t: string = c.x[0]!; t.length; } "
            )
        ),
        format!("class A {{ {wide} }}\nconst a = new A(); {given} return \"\";"),
        format!(
            "{cycle} let n = 0; while (n < 5) {{ n++; {turned} const t: string = a0[0]!; t.length; }} return \"\";"
        ),
        format!(
            "const c = {{ x: [] }}; {} return \"\";",
            repeated(1000, "(c.x as string[]).push(\"a\"); ")
        ),
        format!(
            "const c = {{ v: {{ x: [] }} }}; {} return \"\";",
            repeated(800, "c.v.x = []; { const d = c.v; } ")
        ),
        format!(
            "{} const c = (b = []); const g: () => {{ b: string }} = f0; return g().b;",
            numbered(100, |index| format!(
                "function f{index}() {{ return {{ a: f{}, b: c[0]! }}; }}",
                (index + 1) % 100
            ))
        ),
    ] {
        let started = Instant::now();
        assert!(checked(&among(&body), false).is_empty());
        assert!(
            started.elapsed() < time_limit(Duration::from_secs(3)),
            "{:?}: {}",
            started.elapsed(),
            body.get(..120).unwrap_or(&body)
        );
    }
}
