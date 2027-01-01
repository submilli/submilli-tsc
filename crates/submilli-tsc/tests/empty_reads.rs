//! What is read of an empty array, at the type of who holds it (PRF-399, D-1987 to D-1993;
//! I-3596): row `array-invariance` (O-20). TypeScript's type of an empty array literal is a
//! `never[]`, whose elements are of any type. An accepted program has no diagnostic in either
//! mode, and gives what Node gives (script 1484 of the parity crate runs them); a refused one
//! has the row's error in `submilli` mode alone, and throws in Node, by a value that another
//! place wrote.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
// (A test's table of programs is its length.)
#![allow(clippy::too_many_lines)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::rows::{accepted, checked, refused};
use submilli_tsc::diagnostic::Help;

const ARRAY_INVARIANCE: &str = "array-invariance";

/// `body` in a function, among a wide array `o` and a narrow one `b`.
fn among(body: &str) -> String {
    format!(
        r#"type K = "a" | "b"; type SN = string | number;
function upper(xs: readonly string[]): string {{ return xs.map((x) => x.toUpperCase()).join(); }}
function id<X>(x: X): X {{ return x; }}
function wrap<X>(x: X): {{ v: X }} {{ return {{ v: x }}; }}
function each<X>(xs: X[], f: (x: X) => void): void {{ for (const x of xs) f(x); }}
function main(w: boolean): string {{
let o: SN[] = []; let b: string[] = [];
{body}
}}
"#
    )
}

/// A program, and its errors, each a code and a text.
type Refused<'a> = (&'a str, &'a [(&'a str, &'a str)]);

/// Asserts that each program has these errors of the row.
fn all_refused(programs: &[Refused<'_>]) {
    for &(body, at) in programs {
        let errors: Vec<_> = at
            .iter()
            .map(|&(code, at)| (code, at, ARRAY_INVARIANCE))
            .collect();
        refused(&among(body), &errors);
    }
}

fn all_accepted(programs: &[&str]) {
    for body in programs {
        accepted(&among(body));
    }
}

/// [`all_refused`], of `submilli` mode alone.
fn all_refused_here(programs: &[Refused<'_>]) {
    for &(body, at) in programs {
        let program = among(body);
        let found: Vec<_> = checked(&program, false)
            .iter()
            .map(|error| {
                let start = usize::try_from(error.span.start).unwrap();
                let end = usize::try_from(error.span.end).unwrap();
                (error.code.to_string(), program[start..end].to_string())
            })
            .collect();
        let stated: Vec<_> = at
            .iter()
            .map(|&(code, at)| (code.to_string(), at.to_string()))
            .collect();
        assert_eq!(found, stated, "{program}");
    }
}

fn all_accepted_here(programs: &[&str]) {
    for body in programs {
        all_refused_here(&[(body, &[])]);
    }
}

/// An element that is read of an empty array is of the type of the place that the array was
/// given to, whatever `never` says (D-1987): by an index, a loop, a pattern, an iterator.
#[test]
fn an_element_of_an_empty_array_is_of_the_place_that_holds_it() {
    all_refused(&[
        (
            r"const c = (o = []); o.push(1); const t: string = c[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r"const c = (o = []); o.push(1); const i = w ? 0 : 0; const t: string = c[i]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r"const c = (o = []); o.push(1); const t = c[0]!; const u: string = t; return u.toUpperCase();",
            &[("TS2322", "u")],
        ),
        (
            r#"const c = (o = []); o.push(1); for (const x of c) { const t: string = x; t.toUpperCase(); } return "";"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = (o = []); o.push(1); let t: string = ""; for (t of c) { t.toUpperCase(); } return t;"#,
            &[("TS2322", "t")],
        ),
        (
            r"const c = (o = []); o.push(1); const [t] = c; const u: string = t!; return u.toUpperCase();",
            &[("TS2322", "u")],
        ),
        (
            r"const c = (o = []); o.push(1); const f = (x: string) => x.toUpperCase(); return f(c[0]!);",
            &[("TS2345", "c[0]!")],
        ),
        (
            r"const c = (o = []); o.push(1); const f = (): string => c[0]!; return f().toUpperCase();",
            &[("TS2322", "c[0]!")],
        ),
        (
            r"const c = (o = []); o.push(1); const f = (): string => { return c[0]!; }; return f().toUpperCase();",
            &[("TS2322", "return")],
        ),
        (
            r#"const c = (o = []); o.push("a"); const n: number = c[0]!; return n.toFixed();"#,
            &[("TS2322", "n")],
        ),
        (
            r"const c = { x: { y: (o = []) } }; o.push(1); const t: string = c.x.y[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r#"let on: (string | null)[] = []; const c = (on = []); on.push(null); for (const x of c) { const t: string = x; t.toUpperCase(); } return "";"#,
            &[("TS2322", "t")],
        ),
        (
            r"let ms: { v: SN }[] = []; const c = (ms = []); ms.push({ v: 1 }); const t: { v: string } = c[0]!; return t.v.toUpperCase();",
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r"const c = (o = []); o.push(1); const t: SN = c[0]!; return String(t);",
        r#"const c = (o = []); o.push(1); for (const x of c) { const t: SN = x; String(t); } return "";"#,
        r"const c = (o = []); o.push(1); const t: number = c.length; return t.toFixed();",
        r"const c = (o = []); o.push(1); const [t] = c; const u: SN | undefined = t; return String(u);",
        r"const c = (o = []); o.push(1); const t: unknown = c[0]; return String(t);",
        r#"const c = (b = []); b.push("a"); const t: SN = c[0]!; return String(t);"#,
    ]);
}

/// What a test leaves of an element is what it leaves of the place's type (D-1987): `typeof`,
/// a comparison, the truth, `??`, an early `return`.
#[test]
fn a_test_of_an_element_leaves_what_it_leaves_of_the_place_s_type() {
    all_refused(&[
        (
            r#"let on: (string | number | null)[] = []; const c = (on = []); on.push(1); for (const x of c) { if (x) { const t: string = x; t.toUpperCase(); } } return "";"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = (o = []); o.push(1); for (const x of c) { if (x !== "a") { const t: string = x; t.toUpperCase(); } } return "";"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = (o = []); o.push(1); for (const x of c) { if (typeof x === "string") return ""; const t: string = x; t.toUpperCase(); } return "";"#,
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"const c = (o = []); o.push(1); for (const x of c) { if (typeof x === "string") { const t: string = x; t.toUpperCase(); } } return "";"#,
        r#"const c = (o = []); o.push(1); const t: string = typeof c[0] === "string" ? c[0]! : ""; return t.toUpperCase();"#,
        r#"const c = (o = []); o.push(1); for (const x of c) { switch (typeof x) { case "string": { const t: string = x; t.toUpperCase(); } } } return "";"#,
        r#"const c = (o = []); o.push(1); const t = c[0]!; if (typeof t !== "string") return ""; const u: string = t; return u.toUpperCase();"#,
        r#"let on: (string | null)[] = []; const c = (on = []); on.push(null); const t: string = c[0] ?? "a"; return t.toUpperCase();"#,
        r#"let on: (string | null)[] = []; const c = (on = []); on.push(null); for (const x of c) { if (x) { const t: string = x; t.toUpperCase(); } } return "";"#,
        r#"let ks: K[] = []; const c = (ks = []); ks.push("a"); for (const x of c) { if (x !== "a") { const t: "b" = x; String(t); } } return "";"#,
        r#"const c = (b = []); const d: string[] = c; b.push("a"); const t: string = c.pop()!; const u: string = c.at(0) ?? "z"; return t.toUpperCase() + u + d.join();"#,
    ]);
}

/// What a method of the array gives back is what it gives of an array of the place's type
/// (D-1988): a copy has the elements, and is written at a wider type of its own.
#[test]
fn what_a_method_gives_of_an_empty_array_is_of_the_place_that_holds_it() {
    all_refused(&[
        (
            r"const c = (o = []); o.push(1); const p: string[] = c.slice(); return upper(p);",
            &[("TS2322", "p")],
        ),
        (
            r"const c = (o = []); o.push(1); const p: string[] = c.concat(); return upper(p);",
            &[("TS2322", "p")],
        ),
        (
            r"const c = (o = []); o.push(1); const p: string[] = Array.from(c); return upper(p);",
            &[("TS2322", "p")],
        ),
        (
            r"const c = (o = []); o.push(1); const p: string[] = c.map((x) => x); return upper(p);",
            &[("TS2322", "p")],
        ),
        (
            r"const c = (o = []); o.push(1); const p: string[] = c.flatMap((x) => [x]); return upper(p);",
            &[("TS2322", "p")],
        ),
        (
            r"const c = (o = []); o.push(1); const t: string = c.pop()!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r"const c = (o = []); o.push(1); const t: string | undefined = c.find(() => true); return t!.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r"const c = (o = []); const p: string[] = c.sort(); o.push(1); return upper(p);",
            &[("TS2322", "p")],
        ),
        (
            r"const c = [(o = [])]; o.push(1); const p: string[] = c.flat(); return upper(p);",
            &[("TS2322", "p")],
        ),
        (
            r"const c = [(o = [])]; const p: string[] = c.pop()!; o.push(1); return upper(p);",
            &[("TS2322", "p")],
        ),
        (
            r"const c = [(b = [])]; const p: SN[][] = c.slice(); p[0]!.push(1); return upper(b);",
            &[("TS2322", "p")],
        ),
        (
            r"const c = (o = []); o.push(1); b.push(...c); return upper(b);",
            &[("TS2345", "...c")],
        ),
        (
            r"const c = (o = []); o.push(1); const p: string[] = c.slice().concat().toReversed(); return upper(p);",
            &[("TS2322", "p")],
        ),
        (
            r"let r: readonly (string | null)[] = []; const c = (r = []); const n: null[] = c; n.push(null); const p: string[] = c.slice(); return upper(p);",
            &[("TS2322", "n"), ("TS2322", "p")],
        ),
    ]);
    all_accepted(&[
        r#"const c = (b = []); b.push("a"); const p: SN[] = c.slice(); p.push(1); return upper(b);"#,
        r"const c = (o = []); o.push(1); const p: string[] = c.map((x) => String(x)); return upper(p);",
        r#"const c = (o = []); o.push(1); return c.join("-").toUpperCase();"#,
        r#"let r: readonly string[] = []; const c = (r = []); const p: string[] = c.slice(); p.push("a"); return upper(p);"#,
    ]);
}

/// `filter`, `find` and `findLast` give the elements that their test passes (D-1988).
#[test]
fn a_filter_leaves_what_its_test_leaves() {
    all_refused(&[
        (
            r"const c = (o = []); o.push(1); const p: string[] = c.filter((x) => true); return upper(p);",
            &[("TS2322", "p")],
        ),
        (
            r#"const c = (o = []); o.push(1); const p: string[] = c.filter((x) => x !== "a"); return upper(p);"#,
            &[("TS2322", "p")],
        ),
        (
            r#"const c = (o = []); o.push(1); const p: string | undefined = c.find((x) => x !== "a"); return p!.toUpperCase();"#,
            &[("TS2322", "p")],
        ),
    ]);
    all_accepted(&[
        r#"const c = (o = []); o.push(1); o.push("a"); const p: string[] = c.filter((x) => typeof x === "string"); return upper(p);"#,
        r#"const c = (o = []); o.push(1); o.push("a"); const p: string[] = c.filter((x) => { return typeof x === "string"; }); return upper(p);"#,
        r#"const c = (o = []); o.push(1); o.push("a"); const p: string[] = c.filter((x: SN): x is string => typeof x === "string"); return upper(p);"#,
        r#"const c = (o = []); o.push(1); o.push("a"); const p: string = c.find((x) => typeof x === "string") ?? ""; return p.toUpperCase();"#,
        r#"let ks: K[] = []; const c = (ks = []); ks.push("a"); const is = (x: unknown): x is string => typeof x === "string"; const p: K[] = c.filter(is); return upper(p);"#,
        r#"let ns: number[] = []; const c = (ns = []); ns.push(1); const is = (x: unknown): x is string => typeof x === "string"; const p: string[] = c.filter(is); return upper(p);"#,
    ]);
}

/// What a generic function gives back of an empty array is what it gives of the place's (D-1988):
/// the call infers `never` of the argument.
#[test]
fn what_a_generic_call_gives_is_of_the_place_that_holds_the_array() {
    all_refused(&[
        (
            r"const p: string[] = id(o = []); o.push(1); return upper(p);",
            &[("TS2322", "p")],
        ),
        (
            r"const c = (o = []); const p: string[] = id(c); o.push(1); return upper(p);",
            &[("TS2322", "p")],
        ),
        (
            r"const c = (o = []); const p: string[] = wrap(c).v; o.push(1); return upper(p);",
            &[("TS2322", "p")],
        ),
        (
            r"const c = (o = []); const p: { v: string[] } = wrap(c); o.push(1); return upper(p.v);",
            &[("TS2322", "p")],
        ),
        (
            r#"const c = (b = []); b.push("a"); const p: SN[] = id(c); p.push(1); return upper(b);"#,
            &[("TS2322", "p")],
        ),
        (
            r"const c = (o = []); const p: string[] = id(id(c)); o.push(1); return upper(p);",
            &[("TS2322", "p")],
        ),
        (
            r"const first = <X,>(x: X[]): X => x[0]!; const c = (o = []); o.push(1); const t: string = first(c); return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r"const c = (o = []); const p: SN[] = id(c); o.push(1); return String(p[0]!);",
        r#"const c = (b = []); const p: string[] = id(c); b.push("a"); return upper(p);"#,
    ]);
}

/// The parameters of a callback take what the call gives them of the place's array (D-1989):
/// written, or typed by the call.
#[test]
fn a_callback_is_called_with_what_the_place_says() {
    all_refused(&[
        (
            r#"const c = (o = []); o.push(1); c.map((x: string) => x.toUpperCase()); return "";"#,
            &[("TS2345", "(x: string) => x.toUpperCase()")],
        ),
        (
            r#"const c = (o = []); o.push(1); c.forEach((x: string) => { x.toUpperCase(); }); return "";"#,
            &[("TS2345", "(x: string) => { x.toUpperCase(); }")],
        ),
        (
            r#"const c = (o = []); o.push(1); c.map((x) => { const t: string = x; return t.toUpperCase(); }); return "";"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = (o = []); o.push(1); return c.reduce((a: string, x: string) => a + x.toUpperCase(), "");"#,
            &[("TS2345", "(a: string, x: string) => a + x.toUpperCase()")],
        ),
        (
            r#"const c = (o = []); o.push(1); const g = (x: string) => x.toUpperCase(); c.map(g); return "";"#,
            &[("TS2345", "g")],
        ),
        (
            r#"const c = (o = []); o.push(1); each(c, (x) => { const t: string = x; t.toUpperCase(); }); return "";"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = (o = []); o.push(1); o.push(2); c.sort((x: string, y: string) => x.toUpperCase() < y ? 1 : 0); return "";"#,
            &[(
                "TS2345",
                "(x: string, y: string) => x.toUpperCase() < y ? 1 : 0",
            )],
        ),
        (
            r#"const c = (b = []); b.push("a"); c.forEach((x: SN, i: number, xs: SN[]) => { if (xs.length < 3) xs.push(1); }); return upper(b);"#,
            &[(
                "TS2345",
                "(x: SN, i: number, xs: SN[]) => { if (xs.length < 3) xs.push(1); }",
            )],
        ),
    ]);
    all_accepted(&[
        r"const c = (o = []); o.push(1); return c.map((x: SN) => String(x)).join();",
        r"const c = (o = []); o.push(1); const g = (x: SN) => String(x); return c.map(g).join();",
        r#"const c = (o = []); o.push(1); return c.map((x) => String(x)).join() + String(c.some((x: SN) => typeof x === "string"));"#,
        r#"const c = (b = []); b.push("a"); return c.map((x: SN) => String(x)).join();"#,
        r#"const c = (b = []); b.push("a"); each(c, (x) => { const t: string = x; t.toUpperCase(); }); return "";"#,
    ]);
}

/// A cast of an empty array is one that TypeScript takes of the place's type (D-1991), and the
/// place's site relates the array under it.
#[test]
fn a_cast_is_of_the_place_s_type() {
    all_refused(&[
        (
            r"const p: string[] = (o = []) as string[]; o.push(1); return upper(p);",
            &[("TS2322", "p")],
        ),
        (
            r"const c = (b = []); (c as number[]).push(1); return upper(b);",
            &[("TS2352", "c as number[]")],
        ),
        (
            r"((b = []) as number[]).push(1); return upper(b);",
            &[("TS2352", "(b = []) as number[]")],
        ),
        (
            r#"const c = (b = []); b.push("a"); const n = c[0]! as number; return n.toFixed();"#,
            &[("TS2352", "c[0]! as number")],
        ),
        (
            r"const c = { x: [] }; (c.x as number[]).push(1); const p: string[] = c.x; return upper(p);",
            &[("TS2322", "p")],
        ),
        (
            r"const c = { x: [] }; const p: string[] = c.x; const n = c.x as number[]; n.push(1); return upper(p);",
            &[("TS2322", "p")],
        ),
        (
            r"const c = { x: [] }; const p: string[] = c.x; (c as { x: number[] }).x.push(1); return upper(p);",
            &[("TS2322", "p")],
        ),
    ]);
    all_accepted(&[
        r#"const c = (o = []); o.push("a"); const p: string[] = c as string[]; return upper(p);"#,
        r#"const c = (o = []); o.push("a"); const p = c as string[]; return upper(p) + upper(c as string[]);"#,
        r"const c = (o = []); const p: unknown[] = c as unknown[]; o.push(1); return String(p.length);",
        r#"const c = (b = []); (c as string[]).push("a"); return upper(b);"#,
        r#"const c = { x: [] }; (c.x as string[]).push("a"); const p: readonly string[] = c.x; return upper(p);"#,
        r"const c = (o = []); const n = c.length as number; return n.toFixed();",
    ]);
}

/// An empty array that no assignment gives to a place is held by its variable, whose readers are
/// its places (D-1990): each agrees with those before it that write it.
#[test]
fn the_readers_of_an_array_that_a_variable_holds_agree() {
    all_refused(&[
        (
            r"const c = { x: [] }; const p: string[] = c.x; const q: SN[] = c.x; q.push(1); return upper(p);",
            &[("TS2322", "p"), ("TS2322", "q")],
        ),
        (
            r"const c = { x: [] }; const q: SN[] = c.x; const p: string[] = c.x; q.push(1); return upper(p);",
            &[("TS2322", "q"), ("TS2322", "p")],
        ),
        (
            r"const c = [[]]; const p: string[] = c[0]!; const q: SN[] = c[0]!; q.push(1); return upper(p);",
            &[("TS2322", "p"), ("TS2322", "q")],
        ),
        (
            r"const c = { x: [] }; const p: readonly string[] = c.x; const q: SN[] = c.x; q.push(1); return upper(p);",
            &[("TS2322", "q")],
        ),
        (
            r"const c = { x: [] }; const q: SN[] = c.x; q.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2322", "q")],
        ),
        (
            r"const c = { x: [] }; const q: SN[] = c.x; q.push(1); return c.x.map((x: string) => x.toUpperCase()).join();",
            &[("TS2322", "q")],
        ),
        (
            r"const c = { x: [] }; const q: SN[] = c.x; q.push(1); const p: string[] = c.x.slice(); return upper(p);",
            &[("TS2322", "q")],
        ),
        (
            r"const c = { x: [] }; const p: string[] = id(c.x); const q: SN[] = id(c.x); q.push(1); return upper(p);",
            &[("TS2322", "p"), ("TS2322", "q")],
        ),
        (
            r"const c = { x: [] }; const t: [string[], SN[]] = [c.x, c.x]; t[1].push(1); return upper(t[0]);",
            &[("TS2322", "c.x"), ("TS2322", "c.x")],
        ),
        (
            r"const c = { x: [] }; const d = c.x; const p: string[] = d; const q: SN[] = c.x; q.push(1); return upper(p);",
            &[("TS2322", "p"), ("TS2322", "q")],
        ),
        (
            r"const { x } = { x: [] }; const p: string[] = x; const q: SN[] = x; q.push(1); return upper(p);",
            &[("TS2322", "p"), ("TS2322", "q")],
        ),
        (
            r"const c = { x: [] }; const g: () => string[] = () => c.x; const h: () => SN[] = () => c.x; h().push(1); return upper(g());",
            &[("TS2322", "c.x"), ("TS2322", "c.x")],
        ),
        (
            r"const f = (xs = []) => { const p: string[] = xs; const q: SN[] = xs; q.push(1); return p; }; return upper(f());",
            &[("TS2322", "p"), ("TS2322", "q")],
        ),
        (
            r"const c = { x: [] }; const n: number[] = c.x; const p: string[] = c.x; n.push(1); return upper(p);",
            &[("TS2322", "n"), ("TS2322", "p")],
        ),
        (
            r"const c = { x: [] }; const n = c.x as number[]; n.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2352", "c.x as number[]")],
        ),
        (
            r#"const c = { x: [] }; const n = c.x as number[]; n.push(1); for (const x of c.x) { const t: string = x; t.toUpperCase(); } return "";"#,
            &[("TS2352", "c.x as number[]")],
        ),
        (
            r"const c = { x: [] }; (c as { x: number[] }).x.push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2352", "c as { x: number[] }")],
        ),
        (
            r#"const c = { x: [] }; const n: number[] = c.x; n.push(1); for (const x of Array.from(c.x)) { const t: string = x; t.toUpperCase(); } return "";"#,
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"const c = { x: [] }; const p: string[] = c.x; const q: string[] = c.x; q.push("a"); return upper(p);"#,
        r"const c = { x: [], y: [] }; const p: string[] = c.x; const q: SN[] = c.y; q.push(1); return upper(p);",
        r"const c = { x: [] }; const p: readonly string[] = c.x; const q: readonly number[] = c.x; return upper(p) + String(q);",
        r#"const c = { x: [] }; const p: readonly SN[] = c.x; const q: string[] = c.x; q.push("a"); return String(p);"#,
        r"const c = { x: [] }; const f = (v: string[]) => v.length; const g = (v: SN[]) => v.length; return String(f(c.x) + g(c.x));",
        r#"const c = { x: [] }; const q = c.x as SN[]; q.push("a"); for (const x of c.x) { if (typeof x === "string") { const t: string = x; t.toUpperCase(); } } return "";"#,
        r"const make = () => ({ x: [] }); const p: string[] = make().x; const q: SN[] = make().x; q.push(1); return upper(p);",
        r"const make = () => { const c = { x: [] }; return c; }; const p: string[] = make().x; const q: SN[] = make().x; q.push(1); return upper(p);",
        r"const c = { x: [] }; const p: string[] = [...c.x]; const q: SN[] = [...c.x]; q.push(1); return upper(p);",
        r#"const c = { x: [] }; const n: number[] = c.x; n.push(1); for (const x of Array.from(c.x)) { const t: SN = x; String(t); } return "";"#,
    ]);
}

/// A `let` that is assigned again holds an array of the places that hold every one of its values
/// (D-1992).
#[test]
fn a_variable_that_is_assigned_again_is_held_by_the_places_of_every_value() {
    all_refused(&[
        (
            r"let c = (o = []); c = (o = []); const p: string[] = c; o.push(1); return upper(p);",
            &[("TS2322", "p")],
        ),
        (
            r"let c = (o = []); c = (o = []); o.push(1); const t: string = c[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"let c = (o = []); c = (b = []); const p: readonly SN[] = c; o.push(1); b.push("a"); return String(p);"#,
        r"let c = (o = []); c = (o = []); const p: SN[] = c; o.push(1); return String(p[0]!);",
    ]);
}

/// A `void` result, `unknown`, `object` and a type that asks for no element take any array:
/// nothing is read by them (D-1987).
#[test]
fn a_place_that_says_nothing_of_an_array_takes_it() {
    all_accepted(&[
        r"const run = (f: () => void): void => { f(); }; run(() => (o = [])); const c = (o = []); o.push(1); run(() => c); run(() => c[0]); run(() => c.slice()); return String(w);",
        r"const c = { x: [] }; const p = c.x as string[]; const f: () => void = () => c.x; f(); return upper(p);",
        r"const h: { a: () => void; b?: () => unknown } = { a: () => (o = []), b: () => (o = []) }; h.a(); const hs: (() => void)[] = [() => (o = [])]; hs.forEach((f) => f()); return String(w);",
        r"const c = (o = []); const a: object = c; const u: unknown[] = c.slice(); const l: { length: number } = c; return String(a) + String(u) + String(l.length);",
        r"let cache: SN[] | null = null; const get = () => cache ?? (cache = []); const p: SN[] = get(); p.push(1); const x: SN = get()[0]!; return String(x);",
        r"const c = (o = []); o.push(1); return upper(c.reduce((all: string[], x) => { all.push(String(x)); return all; }, []));",
    ]);
}

/// A type that TypeScript infers from the `never` itself is no type that a place says (D-1993):
/// a variable's, a callback's result's and a type argument's hold what the array's place says,
/// and are related where they are read.
#[test]
fn what_typescript_infers_from_an_empty_array_says_nothing_of_it() {
    all_refused(&[
        (
            r#"const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; const t: string = h; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = (o = []); o.push(1); const r = [...c, "a"]; const p: string[] = r; return upper(p);"#,
            &[("TS2322", "p")],
        ),
        (
            r#"const c = (o = []); o.push(1); const q: string[] = [0].map((i) => c[i] ?? "none"); return upper(q);"#,
            &[("TS2322", "q")],
        ),
        (
            r#"const c = (o = []); o.push(1); const q = c.map((x) => w ? x : "a"); return upper(q);"#,
            &[("TS2345", "q")],
        ),
        (
            r#"const c = (o = []); o.push(1); const s = c.reduce((a, x) => x, "a"); const t: string = s; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r"const c = (o = []); o.push(1); const f = (): string[] => (w ? c : c); return upper(f());",
            &[("TS2322", "c"), ("TS2322", "c")],
        ),
        (
            r"const c = (o = []); o.push(1); const f = (): string => { return w ? c[0]! : c[0]!; }; return f().toUpperCase();",
            &[("TS2322", "c[0]!"), ("TS2322", "c[0]!")],
        ),
        (
            r"const c = (o = []); o.push(1); const { 0: t } = c; const u: string = t!; return u.toUpperCase();",
            &[("TS2322", "u")],
        ),
        (
            r"const given = (): { z?: SN[] } => ({}); const c = (b = []); const { z = c } = given(); z.push(1); return upper(b);",
            &[("TS2322", "z")],
        ),
        (
            r"const given = (): SN[][] => []; const c = (b = []); const [z = c] = given(); z.push(1); return upper(b);",
            &[("TS2322", "z")],
        ),
        (
            r"const given = (): { z?: SN[] } => ({}); const c = (b = []); for (const { z = c } of [given()]) { z.push(1); } return upper(b);",
            &[("TS2322", "z")],
        ),
        (
            r"const given = (): { y?: { z: SN[] } } => ({}); const c = (b = []); const { y: { z } = { z: c } } = given(); z.push(1); return upper(b);",
            &[("TS2322", "{ z }")],
        ),
        (
            r#"const c = (o = []); o.push(1); const k = ["a"]; k.push(c[0]!); return upper(k);"#,
            &[("TS2345", "c[0]!")],
        ),
        (
            r#"const c = (o = []); o.push(1); let s = ""; s = c[0]!; return s.toUpperCase();"#,
            &[("TS2322", "s")],
        ),
    ]);
    all_accepted(&[
        r#"const c = (o = []); o.push(1); const h = c.length > 0 ? c[0]! : "none"; const t: SN = h; return String(t);"#,
        r#"const c = (o = []); o.push(1); const r = [...c, "a"]; const p: SN[] = r; return String(p.length);"#,
        r"const c = (o = []); o.push(1); const y = c.at(-1) ?? null; const t: SN | null = y; return String(t);",
        r#"const c = (o = []); o.push(1); const f = () => { if (w) return c[0]; return "a"; }; return String(f());"#,
        r"const c = (b = []); const all = [c, [1]]; return String(all.length);",
        r"const c = (o = []); o.push(1); const s = c.pop(); const t: SN | undefined = s; return String(t);",
        r#"const c = (o = []); o.push(1); const s = c.find((x) => typeof x === "number"); return String(s);"#,
        r#"const c = { x: [] }; const s = c.x.pop(); const t = c.x as string[]; t.push("a"); return String(s) + upper(t);"#,
        r"const c = (o = []); o.push(1); const q: SN[] = c.map((x) => w ? x : 0); return String(q.length);",
        r#"let ns: string[] = []; const c = (ns = []); ns.push("a"); const q: SN[][] = c.map((x) => [x, 1]); return String(q.length);"#,
        r"const c = (o = []); o.push(1); const q: SN[] = [0].map((i) => i < c.length ? c[i]! : i); return String(q);",
        r#"const given = (): { z?: string[] } => ({}); const c = (b = []); const { z = c } = given(); z.push("a"); return upper(b);"#,
        r"const c = (o = []); o.push(1); const { z = c.pop() } = { z: undefined }; const { v = c } = { v: [] }; const q: SN[] = v; return String(z) + String(q);",
        r"const c = (o = []); o.push(1, 2); let n = 0; let s = c.pop(); while (s !== undefined) { n++; s = c.pop(); } return String(n);",
        r"const c = (o = []); o.push(1); const k = { p: c.pop() }; k.p = c.pop(); const l = [c.pop()]; l.push(c.pop()); l[0] = c.pop(); return String(k.p) + String(l);",
        r"const c = (o = []); o.push(1); const f = (x = c.pop()) => x; const g = () => c.pop(); let s = g(); s = g(); return String(f(c.pop())) + String(s);",
        r"const c = { x: [] }; let s = c.x.pop(); s = c.x.pop(); const q = c.x as SN[]; q.push(1); return String(s) + String(q);",
        r#"const given = (): { v?: number } => ({}); const c = (o = []); o.push("a"); const { v = c[0]! } = given(); const [z = c[0] ?? "a"] = b; return String(v) + String(z);"#,
        r"const c = (o = []); o.push(1); let s = w ? c.pop() : null; s = c.pop(); return String(s);",
        r#"const c = (o = []); o.push(1); const l = [c.length > 0 ? c[0]! : "none"]; const r = id(l).concat(l); l.push(c[0]!); l[0] = c[0]!; return String(r) + String(l);"#,
        r#"const pair = <T,>(x: T, y: T): { x: T; y: T } => ({ x, y }); const c = (o = []); o.push(2); const p = pair(c[0]!, 1); const q = pair(p, p); const r = [id(p)]; r.push(p); const m = new Map([["k", p]]); m.set("j", p); return String(q.x.x) + String(r.length) + String(m.size);"#,
        r#"const c = (o = []); o.push(1); let h = c.length > 0 ? c[0]! : "none"; h = c[0]!; const k = { v: c.length > 0 ? c[0]! : "a" }; k.v = c[0]!; [h] = [c[0]!]; for (h of c) { } return String(h) + String(k.v);"#,
    ]);
}

/// A type argument that a call infers from an empty array and from more is of both (D-1993):
/// of what the place says and of the other argument.
#[test]
fn a_type_argument_is_of_the_place_that_holds_the_array() {
    all_refused(&[
        (
            r#"const c = (o = []); o.push(1); const or = <T,>(a: T | undefined, d: T): T => a ?? d; const t: string = or(c[0], "a"); return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = (o = []); o.push(1); const nn = <T,>(a: T | undefined): T => { if (a === undefined) throw new Error("none"); return a; }; const t: string = nn(c[0]); return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = (o = []); o.push(1); const mapv = <A, B>(a: readonly A[], f: (a: A) => B): B[] => a.map(f); const k = mapv(c, (x) => w ? x : "a"); return upper(k);"#,
            &[("TS2345", "k")],
        ),
        (
            r"const c = (o = []); o.push(1); const lazy = <T,>(f: () => T): T => f(); const t: string = lazy(() => c[0]!); return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r"const c = (o = []); const lazy = <T,>(f: () => T): T => f(); const t: string[] = lazy(() => c); o.push(1); return upper(t);",
            &[("TS2322", "t")],
        ),
        (
            r"const c = (b = []); const put = <T,>(xs: T[], v: T): void => { xs.push(v); }; put(c, 1); return upper(b);",
            &[("TS2345", "c")],
        ),
        (
            r"const both = <T,>(x: T[], y: T[]): void => { y.push(...x); }; const c = (o = []); o.push(1); both(c, b); return upper(b);",
            &[("TS2345", "c")],
        ),
        (
            r"const both = <T,>(x: T[], y: T[]): void => { x.push(...y); }; const c = (o = []); o.push(1); both(b, c); return upper(b);",
            &[("TS2345", "c")],
        ),
        (
            r"const move = <T,>(a: { from: T[]; to: T[] }): void => { a.to.push(...a.from); }; const c = (o = []); o.push(1); move({ from: c, to: b }); return upper(b);",
            &[("TS2345", "{ from: c, to: b }")],
        ),
        (
            r"const put = <T,>(x: { v: T }, v: T): void => { x.v = v; }; const box = { v: b }; const c = (o = []); o.push(1); put(box, c); return upper(box.v);",
            &[("TS2345", "c")],
        ),
        (
            r#"const put = <T,>(m: Map<string, T>, v: T): void => { m.set("a", v); }; const m = new Map<string, string[]>(); const c = (o = []); o.push(1); put(m, c); return upper(m.get("a")!);"#,
            &[("TS2345", "c")],
        ),
        (
            r"const both = <T,>(x: T[], f: () => T[]): void => { f().push(...x); }; const c = (o = []); o.push(1); both(c, () => b); return upper(b);",
            &[("TS2345", "c")],
        ),
        (
            r"const both = <T,>(x: T[], f: () => T[]): void => { f().push(...x); }; const given = (): string[] => b; const c = (o = []); o.push(1); both(c, given); return upper(b);",
            &[("TS2345", "c")],
        ),
        (
            r#"const use = <T, R>(a: T | undefined, d: T, f: (t: T) => R): R => f(a ?? d); const c = (o = []); o.push(1); return use(c[0], "a", (x: string) => x.toUpperCase());"#,
            &[("TS2345", "(x: string) => x.toUpperCase()")],
        ),
    ]);
    all_accepted(&[
        r#"const c = (o = []); o.push(1); const or = <T,>(a: T | undefined, d: T): T => a ?? d; const t: SN = or(c[0], "a"); return String(t);"#,
        r"const c = (o = []); o.push(1); const eq = <T,>(a: T, d: T): boolean => a === d; return String(eq(c[0]!, 1)) + String(eq(c, [2]));",
        r#"const c = (o = []); o.push(1); const con = <A,>(a: readonly A[], z: readonly A[]): A[] => [...a, ...z]; return String(con(c, ["a"]).length) + String(con(c, o).length);"#,
        r"const c = (o = []); o.push(1); const mapv = <A, B>(a: readonly A[], f: (a: A) => B): B[] => a.map(f); const k: (SN | null)[] = mapv(c, (x) => w ? x : null); return String(k.length);",
        r"const c = (o = []); const pair = <X, Y>(x: X, y: Y): { a: X; b: Y } => ({ a: x, b: y }); const p = pair(c, c); const r: SN[] = p.a; const q: SN[] = p.b; o.push(1); return String(r) + String(q);",
        r#"const c = (o = []); const d = (b = []); const pair = <X, Y>(x: X, y: Y): [X, Y] => [x, y]; const [p, q] = pair(c, d); const r: SN[] = p; const s: string[] = q; r.push(1); s.push("a"); return String(o) + upper(b);"#,
        r"const c = [(o = []), (b = [])] as const; const r: SN[] = id(c)[0]; r.push(1); return String(o);",
        r"const set = <T,>(f: (p: T) => T, v: T): T => f(v); const r: SN[] = set((p) => { const c = (o = []); return c; }, o); r.push(1); return String(r);",
        r#"const both = <T,>(x: T[], y: T[]): void => { y.push(...x); }; const c = (o = []); o.push(1); both(c, ["a"]); return String(c);"#,
        r#"const both = <T,>(x: T[], y: T[]): void => { y.push(...x); }; const c = (o = []); o.push(1); const q: SN[] = ["a"]; both(c, q); return String(q);"#,
        r"const count = <T,>(x: readonly T[], y: readonly T[]): number => x.length + y.length; const c = (o = []); o.push(1); return String(count(c, b));",
        r#"const add = <T,>(x: T[], v: T): T[] => { x.push(v); return x; }; const c = (o = []); o.push(1); return String(add(["a"], c[0]!));"#,
        r#"const or = <T,>(x: T | undefined, f: () => T): T => x ?? f(); const c = (o = []); o.push(1); const t: SN = or(c[0], () => "a"); return String(t);"#,
        r"const count = <T,>(a: T, ...r: readonly T[]): number => r.length + (r[0] === a ? 1 : 0); const c = (o = []); o.push(1); return String(count(c[0]!, ...[1, 2]));",
        r#"const use = <T,>(a: T, d: T, f: (x: T) => void): void => { f(a); f(d); }; const c = (o = []); o.push(1); use(c[0]!, "a", (x: SN) => String(x)); use(c, ["a"], () => String(1)); return String(c);"#,
        r#"const use = <T, R>(a: T | undefined, d: T, f: (t: T) => R): R => f(a ?? d); const c = (o = []); o.push(1); return use(c[0], "a", (x) => String(x)) + String(use(c[0], "a", (x) => x !== null));"#,
    ]);
}

/// A generic function that is given an array that a variable alone holds, and a value, may add
/// that (D-1990): two such calls do not disagree, and a reader takes what they add.
#[test]
fn a_function_that_adds_to_an_array_says_what_it_adds() {
    all_refused(&[
        (
            r"const c = { x: [] }; const put = <T,>(xs: T[], v: T): void => { xs.push(v); }; put(c.x, 1); const p: string[] = c.x; return upper(p);",
            &[("TS2345", "c.x"), ("TS2322", "p")],
        ),
        (
            r"const c = { x: [] }; const put = <T,>(xs: T[], v: T): void => { xs.push(v); }; const p: string[] = c.x; put(c.x, 1); return upper(p);",
            &[("TS2322", "p"), ("TS2345", "c.x")],
        ),
        (
            r"const c = { x: [] }; const p: string[] = c.x; const u: unknown[] = c.x; u.push(1); return upper(p);",
            &[("TS2322", "p"), ("TS2322", "u")],
        ),
        (
            r"const c = { x: [] }; const u: unknown[] = c.x; u.push(1); const p: string[] = c.x; return upper(p);",
            &[("TS2322", "u"), ("TS2322", "p")],
        ),
        (
            r#"const c = { x: [] }; const put = <T,>(xs: T[], v: T): void => { xs.push(v); }; put(c.x, 1); for (const z of Array.from(c.x)) { const t: string = z; t.toUpperCase(); } return "";"#,
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"const c = { x: [] }; const put = <T,>(xs: T[], v: T): void => { xs.push(v); }; put(c.x, "a"); for (const z of Array.from(c.x)) { const t: string = z; t.toUpperCase(); } return "";"#,
        r"const c = { x: [] }; const put = <T,>(xs: T[], v: T): void => { xs.push(v); }; put(c.x, { id: 1 }); return String(c.x.length);",
        r#"const c = { x: [] }; const put = <T,>(xs: T[], v: T): void => { xs.push(v); }; put(c.x, 1); for (const z of Array.from(c.x)) { const t: SN = z; String(t); } return "";"#,
    ]);
}

/// What a test leaves of an element of an array that a variable alone holds is what it leaves of
/// the type of each reader that may write it (D-1990).
#[test]
fn a_test_of_an_element_of_a_variable_s_array_leaves_what_it_leaves_of_each_reader() {
    all_refused(&[
        (
            r#"const c = { x: [] }; const q: SN[] = c.x; q.push(1); for (const x of c.x) { if (typeof x === "number") { const s: string = x; s.toUpperCase(); } } return "";"#,
            &[("TS2322", "q")],
        ),
        (
            r#"const c = { x: [] }; const q: SN[] = c.x; q.push(1); for (const x of c.x) { if (x) { const s: string = x; s.toUpperCase(); } } return "";"#,
            &[("TS2322", "q")],
        ),
        (
            r"const c = { x: [] }; const q: SN[] = c.x; q.push(1); const s: string[] = c.x.filter((x) => x !== null); return upper(s);",
            &[("TS2322", "q")],
        ),
        (
            r#"const c = { x: [] }; const q: SN[] = c.x; q.push(1); const s: string = c.x[0] ?? "a"; return s.toUpperCase();"#,
            &[("TS2322", "q")],
        ),
        (
            r#"const c = { x: [] }; const run = (): void => { for (const x of c.x) { if (typeof x === "number") { const s: string = x; s.toUpperCase(); } } }; const q: SN[] = c.x; q.push(1); run(); return "";"#,
            &[("TS2322", "q")],
        ),
        (
            r#"const act = (t: "on" | "off"): number => ({ on: () => 1, off: () => 2 })[t](); const c = { x: [] }; const run = (): void => { for (const v of c.x) { if (v !== "other") { act(v); } } }; const all: ("on" | "off" | "none")[] = c.x; all.push("none"); run(); return "";"#,
            &[("TS2322", "all")],
        ),
        (
            r#"const c = { x: [] }; const q = c.x as number[]; q.push(1); for (const x of c.x) { if (typeof x === "number") { const s: string = x; s.toUpperCase(); } } return "";"#,
            &[("TS2352", "c.x as number[]")],
        ),
        (
            r#"const c = { x: [] }; const q = c.x as number[]; q.push(1); for (const x of c.x) { if (x) { const s: string = x; s.toUpperCase(); } } return "";"#,
            &[("TS2352", "c.x as number[]")],
        ),
        (
            r"const c = { x: [] }; const q = c.x as number[]; q.push(1); const s: string[] = c.x.filter((x) => x !== null); return upper(s);",
            &[("TS2352", "c.x as number[]")],
        ),
        (
            r#"const c = { x: [] }; const q = c.x as number[]; q.push(1); const s: string = c.x[0] ?? "a"; return s.toUpperCase();"#,
            &[("TS2352", "c.x as number[]")],
        ),
        (
            r#"const c = { x: [] }; const run = (): void => { for (const x of c.x) { if (typeof x === "number") { const s: string = x; s.toUpperCase(); } } }; const q = c.x as number[]; q.push(1); run(); return "";"#,
            &[("TS2352", "c.x as number[]")],
        ),
        (
            r#"const c = { x: [] }; const q: SN[] = c.x; q.push(1); for (const x of Array.from(c.x)) { if (typeof x === "number") { const s: string = x; s.toUpperCase(); } } return "";"#,
            &[("TS2322", "s")],
        ),
    ]);
    all_accepted(&[
        r#"const c = { x: [] }; const q = c.x as SN[]; q.push(1); for (const x of c.x) { if (typeof x === "string") { const s: string = x; s.toUpperCase(); } } return "";"#,
        r#"const c = { x: [] }; const q = c.x as SN[]; q.push(1); const s: string[] = c.x.filter((x) => typeof x === "string"); return upper(s);"#,
        r#"const c = { x: [] }; const q = c.x as (string | null)[]; q.push(null); const s: string = c.x[0] ?? "a"; return s.toUpperCase();"#,
        r#"const c = { x: [] }; const run = (): void => { for (const x of c.x) { if (typeof x === "string") { const s: string = x; s.toUpperCase(); } } }; const q = c.x as SN[]; q.push(1); run(); return "";"#,
        r#"const act = (t: "on" | "off"): number => ({ on: () => 1, off: () => 2 })[t](); const c = { x: [] }; const run = (): void => { for (const v of c.x) { if (v !== "none") { act(v); } } }; const all = c.x as ("on" | "off" | "none")[]; all.push("none", "on"); run(); return String(all);"#,
        r#"const act = (t: "on" | "off"): number => ({ on: () => 1, off: () => 2 })[t](); const none = "none"; const c = { x: [] }; const run = (): void => { for (const v of c.x) { const is = v === none; if (!is) { act(v); } } }; const all = c.x as ("on" | "off" | "none")[]; all.push("none", "on"); run(); return String(all);"#,
        r#"const act = (t: "on" | "off"): number => ({ on: () => 1, off: () => 2 })[t](); const c = { x: [] }; const run = (): void => { for (const v of c.x) { switch (v) { case "none": break; default: { act(v); } } } }; const all = c.x as ("on" | "off" | "none")[]; all.push("none", "on"); run(); return String(all);"#,
        r#"const c = { x: [] }; const run = (): void => { for (const v of c.x) { const f = (): string => { if (v !== 5) { const t: string = v; return t.toUpperCase(); } return ""; }; f(); } }; const all = c.x as ("on" | 5)[]; all.push(5, "on"); run(); return String(all);"#,
        r#"const act = (t: "on" | "off"): number => ({ on: () => 1, off: () => 2 })[t](); const c = { x: [] }; const run = (): void => { const q: ("on" | "off")[] = c.x.filter((v) => v !== "none"); q.forEach(act); }; const all = c.x as ("on" | "off" | "none")[]; all.push("none", "on"); run(); return String(all);"#,
        r#"const c = { x: [] }; const q: SN[] = c.x; q.push(1); for (const x of Array.from(c.x)) { if (typeof x === "string") { const s: string = x; s.toUpperCase(); } } return "";"#,
        r#"const c = { x: [] }; const q = c.x as number[]; q.push(1); for (const x of c.x) { if (typeof x === "string") { const s: string = x; s.toUpperCase(); } } return "";"#,
    ]);
}

/// The whole object goes through a generic call: its readers are those of the variable's array.
#[test]
fn an_array_within_what_a_call_gives_is_its_variable_s() {
    all_refused(&[
        (
            r"const c = (o = []); const k = Object.assign({}, { v: c }); const q: string[] = k.v; o.push(1); return upper(q);",
            &[("TS2322", "q")],
        ),
        (
            r"const c = (o = []); const k = [{ v: c }].slice(); const q: string[] = k[0]!.v; o.push(1); return upper(q);",
            &[("TS2322", "q")],
        ),
        (
            r"const c = { x: [] }; const q: SN[] = c.x; const d: { readonly v: { readonly x: readonly string[] } } = wrap(c); q.push(1); return upper(d.v.x);",
            &[("TS2322", "q")],
        ),
        (
            r#"const c = { x: [] }; const run = (): void => { c.x.forEach((v: string, _i: number) => { v.toUpperCase(); }); }; const q: SN[] = c.x; q.push(1); run(); return "";"#,
            &[("TS2322", "q")],
        ),
        (
            r#"const c = { x: [] }; const q: SN[] = c.x; q.push(1); c.x.forEach((v: string, _i: number) => { v.toUpperCase(); }); return "";"#,
            &[("TS2322", "q")],
        ),
    ]);
    all_accepted(&[
        r"const c = { x: [] }; const p = c.x as string[]; const q: readonly SN[] = wrap(c.x.concat()).v; return String(q) + upper(p);",
        r"const c = (b = []); const k = { ...wrap(c.slice()) }; const q: SN[] = k.v; q.push(1); return upper(b);",
        r"const c = { x: [] }; const q = c.x as SN[]; const d: { readonly x: readonly SN[] } = id(c); q.push(1); return String(d.x);",
        r"const c = { x: [] }; const q = c.x as SN[]; const d: { readonly v: { readonly x: readonly SN[] } } = wrap(c); q.push(1); return String(d.v.x);",
    ]);
}

/// A cast and a read of one variable's array are related by the elements that pass the tests of both (D-1994), in the one order and
/// in the other.
#[test]
fn a_cast_is_related_to_what_the_tests_of_both_leave() {
    all_refused(&[
        (
            r#"const c = { x: [] }; (c.x as number[]).push(1); const q = c.x.filter((v) => typeof v !== "string") as string[]; return upper(q);"#,
            &[(
                "TS2352",
                r#"c.x.filter((v) => typeof v !== "string") as string[]"#,
            )],
        ),
        (
            r#"const c = { x: [] }; (c.x as number[]).push(1); const q = c.x.filter((v) => typeof v === "number") as string[]; return upper(q);"#,
            &[(
                "TS2352",
                r#"c.x.filter((v) => typeof v === "number") as string[]"#,
            )],
        ),
        (
            r#"const c = { x: [] }; const run = (): string => { const q = c.x.filter((v) => typeof v !== "string") as string[]; return upper(q); }; (c.x as number[]).push(1); return run();"#,
            &[(
                "TS2352",
                r#"c.x.filter((v) => typeof v !== "string") as string[]"#,
            )],
        ),
    ]);
    all_accepted(&[
        r#"const c = { x: [] }; (c.x as number[]).push(1); const q = c.x.filter((v) => typeof v === "string") as string[]; return upper(q);"#,
        r#"const c = { x: [] }; const q = c.x.filter((v) => typeof v === "string") as string[]; (c.x as number[]).push(1); return upper(q);"#,
        r#"const c = { x: [] }; const n: readonly number[] = c.x; const q = c.x.filter((v) => typeof v === "string") as string[]; return String(n) + upper(q);"#,
        r#"const c = { x: [] }; (c.x as number[]).push(1); const q = c.x.filter((v) => v === "a") as "a"[]; return upper(q);"#,
    ]);
}

/// What an arrow function gives as its body is related to the place that holds the array, within what
/// TypeScript looks through: parentheses, a conditional and `satisfies` (I-3662).
#[test]
fn a_wrapped_body_of_an_arrow_function_is_of_the_place_that_holds_the_array() {
    all_refused(&[
        (
            r"const c = (b = []); const k = { x: (b = []) }; const f = (): SN[] => (c); f().push(1); return upper(c) + upper(k.x);",
            &[("TS2322", "c")],
        ),
        (
            r"const c = (b = []); const k = { x: (b = []) }; const f = (): SN[] => w ? c : []; f().push(1); return upper(c) + upper(k.x);",
            &[("TS2322", "c")],
        ),
        (
            r"const c = (b = []); const k = { x: (b = []) }; const f = (): SN[] => w ? [] : c; f().push(1); return upper(c) + upper(k.x);",
            &[("TS2322", "c")],
        ),
        (
            r"const c = (b = []); const k = { x: (b = []) }; const f = (): SN[] => c satisfies SN[]; f().push(1); return upper(c) + upper(k.x);",
            &[("TS2322", "c")],
        ),
        (
            r"const c = (b = []); const k = { x: (b = []) }; const f = (): SN[] => (c satisfies unknown); f().push(1); return upper(c) + upper(k.x);",
            &[("TS2322", "c")],
        ),
        (
            r"const c = (b = []); const k = { x: (b = []) }; const f = (): SN[] => (id(c)); f().push(1); return upper(c) + upper(k.x);",
            &[("TS2322", "id(c)")],
        ),
        (
            r"const c = (b = []); const k = { x: (b = []) }; const f = (): { readonly x: SN[] } => (k); f().x.push(1); return upper(c) + upper(k.x);",
            &[("TS2322", "k")],
        ),
        (
            r"const c = (b = []); const k = { x: (b = []) }; const f = (): { readonly x: SN[] } => k satisfies { readonly x: SN[] }; f().x.push(1); return upper(c) + upper(k.x);",
            &[("TS2322", "k")],
        ),
        (
            r"const c = (b = []); const k = { x: (b = []) }; const f = (): { readonly x: SN[] } => ({ ...k }); f().x.push(1); return upper(c) + upper(k.x);",
            &[("TS2322", "{ ...k }")],
        ),
        (
            r"const c = (b = []); const k = { x: (b = []) }; const f = (): { readonly x: SN[] } => ({ x: c }); f().x.push(1); return upper(c) + upper(k.x);",
            &[("TS2322", "{ x: c }")],
        ),
        (
            r"const c = (b = []); const k = { x: (b = []) }; const f = (): SN[] => { return w ? c : []; }; f().push(1); return upper(c) + upper(k.x);",
            &[("TS2322", "c")],
        ),
    ]);
    all_accepted(&[
        r#"const c = (b = []); const k = { x: (b = []) }; const f = (): string[] => (c); f().push("a"); return upper(c);"#,
        r#"const c = (b = []); const k = { x: (b = []) }; const f = (): string[] => w ? c : []; f().push("a"); return upper(c);"#,
        r#"const c = (b = []); const k = { x: (b = []) }; const f = (): string[] => c satisfies string[]; f().push("a"); return upper(c);"#,
        r"const c = (b = []); const k = { x: (b = []) }; const f = (): readonly SN[] => (c); return String(f());",
        r"const c = (b = []); const k = { x: (b = []) }; const f = (): { readonly x: readonly SN[] } => ({ x: c }); return String(f().x);",
    ]);
}

/// A `readonly` place adds nothing: where another place holds the array too, that one says what it
/// has (D-1987).
#[test]
fn a_place_that_only_reads_an_array_leaves_what_it_holds_to_the_one_that_writes() {
    all_refused(&[(
        r"let r: readonly SN[] = []; let n: SN[] = []; const c = (r = (n = [])); n.push(1); for (const z of c) { const q: string = z; q.toUpperCase(); } return String(r);",
        &[("TS2322", "q")],
    )]);
    all_accepted(&[
        r"let r: readonly SN[] = []; let n: number[] = []; const c = (n = (r = [])); n.push(1); for (const z of c) { const q: number = z; q.toFixed(); } return String(r);",
    ]);
}

/// `filter` gives no element that its test does not pass (D-1988).
#[test]
fn a_filter_drops_the_missing_values_that_its_test_drops() {
    all_refused(&[(
        r#"let os: (string | undefined)[] = []; const c = (os = []); os.push(undefined); const q: string[] = c.filter((x) => x !== "a"); return upper(q);"#,
        &[("TS2322", "q")],
    )]);
    all_accepted(&[
        r"let os: ({ a: string } | undefined)[] = []; const c = (os = []); os.push(undefined); const q: { a: string }[] = c.filter((x) => x !== undefined); return String(q.length);",
        r"let os: (string | undefined)[] = []; const c = (os = []); os.push(undefined); const q: string[] = c.filter((x) => x !== undefined); return upper(q);",
    ]);
}

/// An iterator of the array is one of the place's array (D-1987). The pin's prelude of the tests has no
/// iterator of an array, so these are asked of `submilli` mode alone.
#[test]
fn an_iterator_of_an_empty_array_gives_what_the_place_says() {
    all_refused_here(&[
        (
            r#"const c = (o = []); o.push(1); for (const e of c.entries()) { const t: string = e[1]; t.toUpperCase(); } return "";"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = (o = []); o.push(1); for (const [, x] of c.entries()) { const t: string = x; t.toUpperCase(); } return "";"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = (o = []); o.push(1); for (const e of c.values()) { const t: string = e; t.toUpperCase(); } return "";"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = (o = []); o.push(1); const p: string[] = ["a", ...c.values()]; return upper(p);"#,
            &[("TS2322", "p")],
        ),
    ]);
    all_accepted_here(&[
        r#"const c = (o = []); o.push(1); for (const e of c.keys()) { const t: number = e; t.toFixed(); } return "";"#,
    ]);
}

/// The error names the type that the place has of what is read, and its help says what to do.
#[test]
fn the_error_of_a_read_names_the_place_s_type() {
    for (body, message) in [
        (
            "const c = (o = []); const t: string = c[0]!; return t;",
            "Type 'SN' is not assignable to type 'string'.",
        ),
        (
            "const c = (o = []); const p: string[] = c.slice(); return upper(p);",
            "Type 'SN[]' is not assignable to type 'string[]'.",
        ),
        (
            "const c = { x: [] }; const n: number[] = c.x; const p: readonly string[] = Array.from(c.x); n.push(1); return upper(p);",
            "Type 'number[]' is not assignable to type 'string[]'.",
        ),
        (
            "const c = (o = []); c.forEach((x: string) => { x.toUpperCase(); }); return \"\";",
            "Argument of type '(x: string) => void' is not assignable to parameter of type '(arg0: SN, arg1: number, arg2: SN[]) => void'.",
        ),
        (
            "const c = { x: [] }; const q: SN[] = c.x; q.push(1); Array.from(c.x).forEach((x: string) => { x.toUpperCase(); }); return \"\";",
            "Argument of type '(x: string) => void' is not assignable to parameter of type '(arg0: SN, arg1: number, arg2: SN[]) => void'.",
        ),
        (
            "const app = <A,>(f: (a: A, n: number) => void, a: A): void => f(a, 1); const c = { x: (o = []) }; o.push(1); app((a: { readonly x: readonly string[] }, n: number) => { upper(a.x); }, c); return \"\";",
            "Argument of type '(a: { readonly x: readonly string[]; }, n: number) => void' is not assignable to parameter of type '(a: { x: SN[]; }, n: number) => void'.",
        ),
        (
            "const c = (o = []); const p: string[] = w ? c : b; return upper(p);",
            "Type 'string[]' is not assignable to type 'SN[]'.",
        ),
    ] {
        let found = checked(&among(body), false);
        assert_eq!(found.len(), 1, "{body}");
        assert_eq!(found[0].message, message, "{body}");
        let says = found[0].help.iter().any(
            |help| matches!(help, Help::Note { text } if text.contains("an array written empty")),
        );
        assert!(says, "{body}: {:?}", found[0].help);
        let copies = found[0].help.iter().any(
            |help| matches!(help, Help::Rewrite { replacement, .. } if replacement.contains("...")),
        );
        assert!(!copies, "{body}: {:?}", found[0].help);
    }
}

/// A pattern of no name, and a loop's variable, which has no initializer.
#[test]
fn a_pattern_of_no_name_takes_nothing() {
    all_accepted(&[
        r"for (const [,] of [[1, 2]]) { } for (const [,] of [[]]) { } for (const { } of [{ x: [] }]) { } return String(w);",
        r"const [,] = [(o = []), 1]; const { x: [,] } = { x: [(b = [])] }; return String(w);",
    ]);
}

/// The tests on the way to a read may be more than TypeScript walks: of a `never`, it stops at
/// the first that ends it. No error is of that walk, and the errors after it are told.
#[test]
fn a_read_past_the_limit_of_a_walk_is_told_as_it_is() {
    let tests = "if (typeof none === \"string\") return \"\"; ".repeat(2_300);
    let program = format!(
        "type SN = string | number; function none(): boolean {{ return false; }} let o: SN[] = []; const c = (o = []); function read(): string {{ if (typeof c[0] === \"string\") {{ }} else {{ {tests} }} const s: SN = c[0]!; return String(s); }} function after(x: SN): string {{ return x + read(); }} const wrong: string = after.length; export {{ }};"
    );
    let found = checked(&program, false);
    let codes: Vec<_> = found.iter().map(|error| error.code.to_string()).collect();
    assert_eq!(codes, ["TS2322"], "{found:?}");
    let tests = "if (typeof none === \"string\") { none(); } ".repeat(2_300);
    for (test, given) in [
        ("filter((x) => { TESTS return x !== 1; })", "SN[]"),
        ("find((x) => { TESTS return x !== 1; })", "SN | undefined"),
    ] {
        let test = test.replace(
            "TESTS",
            &format!("if (typeof x === \"string\") {{ }} else {{ {tests} }}"),
        );
        let program = format!(
            "type SN = string | number; function none(): boolean {{ return false; }} let o: SN[] = []; const c = (o = []); const p: {given} = c.{test}; export {{ }};"
        );
        let found = checked(&program, false);
        assert!(found.is_empty(), "{given}: {found:?}");
    }
}

/// A call of two arguments that each have the arrays of the call before it: the arrays double at
/// each, and one call is asked of them all.
#[test]
fn arrays_that_double_at_each_call_are_asked_of_one_call() {
    let time = |first: &str| {
        let mut body = format!(
            "const c = {first}; const pair = <X, Y>(x: X, y: Y): {{ a: X; b: Y }} => ({{ a: x, b: y }}); const p0 = pair(c, c); "
        );
        for at in 0..11 {
            write!(body, "const p{} = pair(p{at}, p{at}); ", at + 1).unwrap();
        }
        let program = among(&format!("{body} return String(w);"));
        let start = Instant::now();
        let found = checked(&program, false);
        assert!(found.is_empty(), "{found:?}");
        start.elapsed()
    };
    let typed = time("((o = []), o)");
    let empty = time("(o = [])");
    assert!(
        empty < typed.saturating_mul(5).max(Duration::from_secs(1)),
        "{typed:?} -> {empty:?}"
    );
}

/// A program of many reads is checked in time that grows with its length.
#[test]
fn many_reads_of_empty_arrays_are_checked_in_linear_time() {
    let chain = |count: usize| {
        let mut chain = String::new();
        for at in 0..count {
            write!(chain, "const c{} = id(c{at}); ", at + 1).unwrap();
        }
        chain
    };
    // What is before the reads, and one read.
    let reads = [
        ("const c = (o = []);", "{ const t: SN = c[0]!; }"),
        (
            "const c = { x: [] };",
            "{ const p: readonly string[] = c.x; }",
        ),
        (
            "const c = (o = []);",
            "{ const p: SN[] = id(c).slice().map((x) => x); }",
        ),
        ("const c = { x: [] };", "{ const p = c.x as string[]; }"),
        (
            "const c = (o = []);",
            "{ const p: SN[] = c.filter((x) => typeof x === \"string\"); }",
        ),
        ("const c0 = (o = []);", ""),
    ];
    for (before, read) in reads {
        let time = |count: usize| {
            let read = if read.is_empty() {
                let count = count / 4;
                format!("{}const p: SN[] = c{count};", chain(count))
            } else {
                read.repeat(count)
            };
            let program = among(&format!("{before} {read} return String(w);"));
            let start = Instant::now();
            let found = checked(&program, false);
            assert!(found.is_empty(), "{before} {found:?}");
            start.elapsed()
        };
        let small = time(500);
        let large = time(2_000);
        assert!(
            large < small.saturating_mul(10).max(Duration::from_secs(2)),
            "{before}: {small:?} -> {large:?}"
        );
    }
}
