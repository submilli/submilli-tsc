//! A value that a pattern and another place hold, each at a type of its own (PRF-384,
//! D-1945 to D-1948; I-3506, I-3507, I-3510, I-3511): rows `array-invariance` (O-20) and
//! `writable-member-invariance` (O-21). An accepted program has no diagnostic in either
//! mode, and gives what Node gives (script 1483 of the parity crate runs them); a refused
//! one has its row's error in `submilli` mode alone, and throws in Node, by a value that
//! another place wrote.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
// (A test's table of programs is its length.)
#![allow(clippy::too_many_lines)]

mod common;

use std::time::{Duration, Instant};

use common::rows::{accepted, checked, refused};
use submilli_tsc::diagnostic::Help;

const ARRAY_INVARIANCE: &str = "array-invariance";
const WRITABLE_MEMBER_INVARIANCE: &str = "writable-member-invariance";

/// `body` in a function, among a wide array `a` and a narrow one `b`.
fn among(body: &str) -> String {
    format!(
        "type K = \"a\" | \"b\"; type SN = string | number;\nfunction upper(xs: string[]): string {{ return xs.map((x) => x.toUpperCase()).join(); }}\nfunction main(w: boolean): string {{\nlet a: SN[] = []; let b: string[] = [];\n{body}\n}}\n"
    )
}

/// A program, its errors, each a code and a text, and the row they are of.
type Refused<'a> = (&'a str, &'a [(&'a str, &'a str)], &'static str);

/// Asserts that each program has these errors, each a code and a text, of the row.
fn all_refused(programs: &[Refused<'_>]) {
    for &(body, at, row) in programs {
        let errors: Vec<_> = at.iter().map(|&(code, at)| (code, at, row)).collect();
        refused(&among(body), &errors);
    }
}

fn all_accepted(programs: &[&str]) {
    for body in programs {
        accepted(&among(body));
    }
}

/// A rest's target takes the members and the elements that the place of an assignment holds
/// too (I-3506, D-1945), and one that is within a value that another assignment gives.
#[test]
fn a_rest_takes_what_the_place_of_an_assignment_holds() {
    all_refused(&[
        (
            r#"let r: { y: string[] } = { y: [] }; let s: { y: SN[] } = { y: [] }; ({ ...r } = (s = { y: ["a"] })); s.y.push(1); return upper(r.y);"#,
            &[("TS2322", "r")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let r: { y: { v: string } } = { y: { v: "" } }; let s: { y: { v: SN } } = { y: { v: 1 } }; ({ ...r } = (s = { y: { v: "a" } })); s.y.v = 1; return upper([r.y.v]);"#,
            &[("TS2322", "r")],
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            r#"let r: { y: { v: string } } = { y: { v: "" } }; let s: { v: SN } = { v: 1 }; ({ ...r } = { y: (s = { v: "a" }) }); s.v = 1; return upper([r.y.v]);"#,
            &[("TS2322", "r")],
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            r#"let r: string[][] = []; let s: SN[][] = []; ([...r] = (s = [["a"]])); s[0]!.push(1); return upper(r[0]!);"#,
            &[("TS2322", "r")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let r: { y: string[] } = { y: [] }; let s: { y: SN[] } = { y: [] }; ({ p: { y: b } } = { p: { ...r } } = { p: (s = { y: ["a"] }) }); s.y.push(1); return upper(b);"#,
            &[("TS2322", "b"), ("TS2322", "r")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let n = 0; let s: { y: SN[]; n: number } = { y: [], n: 0 }; ({ y: b } = { n } = (s = { y: ["a"], n: 1 })); s.y.push(1); return upper(b);"#,
            &[("TS2322", "b")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let p: SN[] = []; const k = (p = []); let r: { readonly x: readonly string[] } = { x: [] }; let n = 0; ({ n, ...r } = { x: k, n: 1 }); p.push(1); return r.x.map((x) => x.toUpperCase()).join();",
            &[("TS2322", "r")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let r: { readonly z: SN[] } = { z: [] }; ({ ...r } = { z: b } = { z: ["a"] }); r.z.push(1); return upper(b);"#,
            &[("TS2322", "r")],
            ARRAY_INVARIANCE,
        ),
    ]);
}

/// Its sound neighbours: each place holds the value at one type, reads it alone, or no
/// place sees it otherwise.
#[test]
fn a_rest_takes_what_the_place_of_an_assignment_holds_or_soundly() {
    all_accepted(&[
        r#"let r: string[] = []; let s: SN[] = []; ([...r] = (s = ["a"])); s.push(1); return upper(r);"#,
        r#"let r: { y: string[] } = { y: [] }; let s: { y: string[] } = { y: [] }; ({ ...r } = (s = { y: ["a"] })); s.y.push("z"); return upper(r.y);"#,
        r#"let r: { readonly z: SN[]; n: number } = { z: [], n: 0 }; let s: { readonly z: SN[]; n: number } = { z: [], n: 0 }; let n = 0; ({ ...r } = { n } = (s = { z: ["a"], n: 1 })); r.z.push(1); return s.z.join() + n;"#,
        r#"let r: readonly SN[][] = []; let l = 0; ([...r] = { length: l } = [["a"], ["b"]]); r[1]!.push(1); return r.join() + l;"#,
        r#"let r: { readonly z: SN[]; n: number } = { z: [], n: 0 }; let u: unknown = null; ({ ...r } = (u = { z: ["a"], n: 1 })); r.z.push(1); return r.z.join() + typeof u;"#,
        r#"const mk = () => ({ y: ["a"], n: 1 }); let n = 0; let o: { y: string[]; n: number } = { y: [], n: 0 }; ({ y: b } = o = { n } = mk()); o.y.push("z"); return upper(b) + n;"#,
    ]);
}

/// A value that another place holds, beside a literal of its type in what a loop goes over or
/// a conditional gives, is no literal of the pattern's (I-3507, D-1946).
#[test]
fn a_held_value_beside_a_literal_is_told_apart() {
    all_refused(&[
        (
            r#"let o: { v: SN } = { v: 1 }; const k = { v: "a" }; for ({ p: o } of [{ p: { v: "a" } }, { p: k }]) o.v = 1; return upper([k.v]);"#,
            &[("TS2322", "o")],
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            r#"const k = ["a"]; for ({ p: a } of [{ p: ["a"] }, { p: k }]) a.push(1); return upper(k);"#,
            &[("TS2322", "a")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let k: { v: string } = { v: "a" }; let o: { v: SN } = { v: 1 }; for ({ p: o } of [{ p: { v: "a" } }, { p: k }]) o.v = 1; return upper([k.v]);"#,
            &[("TS2322", "o")],
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            r#"const k = ["a"]; for ({ p: { q: a } } of [{ p: { q: ["a"] } }, { p: { q: k } }]) a.push(1); return upper(k);"#,
            &[("TS2322", "a")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let s: string[] = []; ({ q: a } = { q: w ? (s = []) : ["b"] }); a.push(1); return upper(s);"#,
            &[("TS2322", "a")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let s: string[] = []; for ({ q: a } of [{ q: w ? (s = []) : ["b"] }]) a.push(1); return upper(s);"#,
            &[("TS2322", "a")],
            ARRAY_INVARIANCE,
        ),
    ]);
}

/// Its sound neighbours: each place holds the value at one type, reads it alone, or no
/// place sees it otherwise.
#[test]
fn a_held_value_beside_a_literal_is_told_apart_or_soundly() {
    all_accepted(&[
        r#"const mk = () => ["a"]; for ({ p: a } of [{ p: ["a"] }, { p: mk() }]) a.push(1); return a.join();"#,
        r#"const mk = () => ({ p: ["a"] }); for ({ p: a } of [{ p: ["a"] }, mk()]) a.push(1); return a.join();"#,
        r#"const k = ["a"]; for ({ p: a } of [{ p: ["b"] }, { p: k }]) a.push(1); return a.join();"#,
        r#"const k = ["a"]; let q: readonly SN[] = []; for ({ p: q } of [{ p: ["a"] }, { p: k }]) { } return upper(k) + q.join();"#,
        r#"let a2: { v: SN } = { v: "a" }; let s3: { v: SN } = { v: "a" }; const l = [{ p1: { v: "a" } }]; for ({ p1: a2 = (s3 = { v: "a" }) } of l) { } a2.v = 7; return "";"#,
        r#"let a2: { v: SN } = { v: "a" }; let s3: { v: SN } = { v: "a" }; for ({ p1: a2 = (s3 = { v: "a" }) } of [{ p1: { v: "a" } }]) { } a2.v = 7; return "";"#,
        r#"let a2: { v: SN } = { v: "a" }; let s3: { v: SN } = { v: "a" }; const l = [w ? { p1: { v: "a" } } : { p1: { v: "a" } }]; for ({ p1: a2 = (s3 = { v: "a" }) } of l) { } a2.v = 7; return "";"#,
        r#"let a2: { v: SN } = { v: "a" }; const l = [w ? { p1: { v: "a" } } : { p1: { v: "a" } }]; for ({ p1: a2 } of l) { } a2.v = 7; return "";"#,
        r#"let a2: { v: SN } = { v: "a" }; let s3: { v: SN } = { v: "a" }; const l = [{ p1: { v: "a" }, z: (["a"] satisfies SN[]) }]; for ({ p1: a2 = (s3 = { v: "a" }) } of l) { } a2.v = 7; return "";"#,
        r#"let a2: { v: SN } = { v: "a" }; let s3: { v: SN } = { v: "a" }; const l = { p1: { v: "a" } }; ({ p1: a2 = (s3 = { v: "a" }) } = l); a2.v = 7; return "";"#,
        r#"const mk = (): SN[] => ["a"]; const c = ({ z: a } = w ? { z: mk() } : { z: ["a"] }); a.push(1); return c.z.join();"#,
        r#"const k: SN[] = ["a"]; const c = ({ z: a } = w ? { z: ["a"] } : { z: k }); a.push(1); return c.z.join();"#,
        r#"const mk = (): SN[] => ["a"]; let q: { z: SN[] } = { z: [] }; q = { z: a } = w ? { z: ["a"] } : { z: mk() }; a.push(1); return q.z.join();"#,
        r#"const mk = (): SN[] => ["a"]; const { z } = ({ z: a } = w ? { z: ["a"] } : { z: mk() }); a.push(1); return z.join();"#,
        r#"const mk = (): SN[] => ["a"]; const c = ([a] = w ? [mk(), 1] : [["a"], 1]); a.push(1); return c.join();"#,
        r#"let s: [SN[], number] = [[], 0]; const k: SN[] = ["z"]; const c: [SN[], number] = ([a] = w ? [["a"], 1] : (s = [k, 1])); a.push(1); return c.join() + s.join();"#,
        r#"let p: string[] = []; ([b] = [w ? ["a"] : (p = []), 1]); b.push("z"); return upper(b) + upper(p);"#,
        r#"let s: SN[] = []; ({ q: a } = { q: w ? (s = []) : ["b"] }); a.push(1); return a.join() + s.join();"#,
        r#"let s: SN[] = []; [a] = [w ? (s = []) : ["b"]]; a.push(1); return a.join() + s.join();"#,
        r#"let s: SN[] = []; for ({ q: a } of [{ q: w ? (s = []) : ["b"] }]) a.push(1); return a.join() + s.join();"#,
        r#"let s: SN[] = []; for ({ q: a } of [{ q: w ? (s = [1, "a"]) : ["a"] }, { q: ["b"] }]) a.push(1); return a.join() + s.join();"#,
        r#"const mk = (): { z: SN[] } => ({ z: ["a"] }); let s: { z: SN[] } = { z: [] }; for ({ q: { z: a } } of [{ q: w ? (s = mk()) : { z: ["a"] } }, { q: { z: ["b"] } }]) a.push(1); return a.join() + s.z.join();"#,
    ]);
}

/// What a pattern's assignment, or another, gives on of an assignment's value is held at that
/// one's place too (I-3511, D-1947).
#[test]
fn what_an_assignment_gives_on_is_held_at_its_place() {
    all_refused(&[
        (
            r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const d = ({ n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return upper(d.x) + n;"#,
            &[("TS2322", "x")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const d: { x: string[]; n: number } = ({ n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return upper(d.x) + n;"#,
            &[("TS2322", "x")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const f = () => ({ n } = (s = { x: ["a"], n: 1 })); const d = f(); s.x.push(1); return upper(d.x);"#,
            &[("TS2322", "x")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const d = ({ n } = (s = { x: ["a"], n: 1 })).x; s.x.push(1); return upper(d);"#,
            &[("TS2322", "x")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let q: { x: string[]; n: number } = { x: [], n: 0 }; let n = 0; q = { n } = s = { x: ["a"], n: 1 }; s.x.push(1); return upper(q.x);"#,
            &[("TS2322", "x")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const { x } = ({ n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return upper(x);"#,
            &[("TS2322", "x")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let s: { y: unknown } = { y: 0 }; let t: { v: SN } = { v: 0 }; let q = { v: "" }; [{ y: q }] = [(s = { y: (t = { v: "a" }) })]; t.v = 1; return upper([q.v]);"#,
            &[("TS2322", "q")],
            WRITABLE_MEMBER_INVARIANCE,
        ),
        (
            r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const d = { k: ({ n } = (s = { x: ["a"], n: 1 })) }; s.x.push(1); return upper(d.k.x);"#,
            &[("TS2322", "x")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const f = (q: { x: string[]; n: number }) => { s.x.push(1); return upper(q.x); }; return f({ n } = (s = { x: ["a"], n: 1 }));"#,
            &[("TS2322", "x")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const id = <T>(q: T): T => q; const d = id({ n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return upper(d.x);"#,
            &[("TS2322", "x")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const d = ({ n } = (s = { x: ["a"], n: 1 })) satisfies { x: SN[]; n: number }; s.x.push(1); return upper(d.x);"#,
            &[("TS2322", "x")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"const mk = () => ({ x: ["a"], n: 1 }); let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const d = ({ n } = (s = mk())); s.x.push(1); return upper(d.x);"#,
            &[("TS2322", "s")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let s: [SN[], number] = [[], 0]; let n = 0; const d = ([, n] = (s = [["a"], 1])); s[0].push(1); return upper(d[0]);"#,
            &[("TS2322", "[\"a\"]")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const { x }: { x: string[]; n: number } = ({ n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return upper(x);"#,
            &[("TS2322", "x")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let q: { x: string[]; n: number } = { x: [], n: 0 }; let n = 0; const d = (q = { n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return upper(d.x);"#,
            &[("TS2322", "x")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let q: { readonly x: readonly SN[]; n: number } = { x: [], n: 0 }; let n = 0; const d = (q = { n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return upper(d.x);"#,
            &[("TS2322", "x")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let p: SN[] = []; let q: SN[] = []; const d = (p = (q = ["a"])); q.push(1); return upper(d);"#,
            &[("TS2322", "p"), ("TS2322", "q")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let p: SN[] = []; let q: SN[] = []; const d = (p = q = ["a"]); q.push(1); return upper(d);"#,
            &[("TS2322", "p"), ("TS2322", "q")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let p: SN[] = []; let q: SN[] = []; const d = [(p = q = ["a"])]; q.push(1); return upper(d[0]);"#,
            &[("TS2322", "p"), ("TS2322", "q")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let p: SN[] = []; let q: SN[] = []; const f = () => (p = q = ["a"]); const d = f(); q.push(1); return upper(d);"#,
            &[("TS2322", "p"), ("TS2322", "q")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"const p: SN[] = []; for (const t of [(a = (a = ["a"]))]) { a.push(1); upper(t); } return "";"#,
            &[("TS2322", "a"), ("TS2322", "a")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const d: { readonly x: readonly string[]; n: number } = ({ n } = (s = { x: [], n: 1 })); s.x.push(1); return d.x.map((x) => x.toUpperCase()).join();",
            &[("TS2322", "x")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const { ...c } = ({ n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return upper(c.x);"#,
            &[("TS2322", "x")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let p: { v: SN[] } = { v: [] }; let q: { v: SN[] } = { v: [] }; const d = { ...(p = q = { v: ["a"] }) }; q.v.push(1); return upper(d.v);"#,
            &[("TS2322", "v")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let p: SN[][] = []; let q: SN[][] = []; const d = [...(p = q = [["a"]])]; q[0]!.push(1); return upper(d[0]!);"#,
            &[("TS2322", "[\"a\"]")],
            ARRAY_INVARIANCE,
        ),
    ]);
}

/// Its sound neighbours: each place holds the value at one type, reads it alone, or no
/// place sees it otherwise.
#[test]
fn what_an_assignment_gives_on_is_held_at_its_place_or_soundly() {
    all_accepted(&[
        r"const f = (p: number[] | null, q: number[] | null) => { (p ??= (q ??= [])).push(1); return q === null; }; return `${f(null, null)}`;",
        r"const f = (p: number[], q: number[]) => { const r = (p &&= (q &&= [])); q.push(1); return `${r.length}`; }; return f([], []);",
        r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const d: { readonly x: readonly SN[]; n: number } = ({ n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return d.x.join() + n;"#,
        r#"let s: { x: SN[]; m: string[]; n: number } = { x: [], m: [], n: 0 }; let n = 0; const d = ({ n } = (s = { x: ["a"], m: ["b"], n: 1 })).m; s.x.push(1); return upper(d);"#,
        r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const run = (f: () => void) => { f(); }; run(() => ({ n } = (s = { x: ["a"], n: 1 }))); s.x.push(1); return s.x.join();"#,
        r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; ({ n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return s.x.join() + n;"#,
        r#"let s: { x: string[]; n: number } = { x: [], n: 0 }; let n = 0; const d = ({ n } = (s = { x: ["a"], n: 1 })); s.x.push("z"); return upper(d.x) + n;"#,
        r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const { n: m } = ({ n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return `${m}`;"#,
        r#"let s: { v: number; t?: string } = { v: 0 }; let v = 0; const d = ({ v } = (s = { v: 1 })); s.t = "a"; return `${d.v}`;"#,
        r#"let s: { x: SN[]; n: number; y: number } = { x: [], n: 0, y: 0 }; let n = 0; let c = 0; ([{ y: c }] = [({ n } = (s = { x: ["a"], n: 1, y: 2 }))]); s.x.push(1); return s.x.join() + c + n;"#,
        r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let q: { readonly x: readonly SN[]; n: number } = { x: [], n: 0 }; let n = 0; q = { n } = s = { x: ["a"], n: 1 }; s.x.push(1); return q.x.join();"#,
        r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const f = (q: { readonly x: readonly SN[]; n: number }) => { s.x.push(1); return q.x.join(); }; return f({ n } = (s = { x: ["a"], n: 1 }));"#,
        r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const d: unknown = ({ n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return typeof d;"#,
        r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; w && ({ n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return s.x.join();"#,
        r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const { x }: { readonly x: readonly SN[]; n: number } = ({ n } = (s = { x: ["a"], n: 1 })); s.x.push(1); return x.join();"#,
        r#"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const f = (): { readonly x: readonly SN[]; n: number } => ({ n } = (s = { x: ["a"], n: 1 })); const d = f(); s.x.push(1); return d.x.join();"#,
        r#"let p: { readonly v: string } = { v: "" }; const d = [(p = { v: "a" })]; d[0].v = "b"; return p.v;"#,
        r#"let p: SN[] = []; let q: SN[] = []; p = q = ["a"]; q.push(1); return p.join();"#,
        r#"let p: SN[] = []; let q: SN[] = []; const d: SN[] = (p = q = ["a"]); q.push(1); return d.join();"#,
        r#"let p: SN[] = []; let q: SN[] = []; const f = (): void => { p = q = ["a"]; }; f(); q.push(1); return p.join();"#,
        r#"let p: SN[] = []; let q: SN[] = []; const run = (f: () => void): void => { f(); }; run(() => (p = q = ["a"])); q.push(1); return p.join();"#,
        r#"let p: SN[] | null = null; let q: SN[] | null = null; const d = (p ??= q ??= ["a"]); q!.push(1); return d.join();"#,
        r#"let p: readonly SN[] = []; let q: SN[] = []; const n = (p = q = ["a"]).length; q.push(1); return p.join() + n;"#,
        r#"const f = (p: SN[] | null, q: SN[] | null) => { const d = (p ??= q ??= ["a"]); q?.push(1); return d.join(); }; return f(null, null);"#,
        r#"let s: { x: readonly string[]; n: number } = { x: [], n: 0 }; let n = 0; const d = ({ n } = (s = { x: ["a"], n: 1 })).x; return upper(d) + s.x.join() + n;"#,
        r#"let s: { x: readonly string[] } = { x: [] }; let t: { x: readonly string[] } = { x: [] }; const { x } = s = t = { x: ["a"] }; return upper(x) + s.x.join() + t.x.join();"#,
        r#"let s: { z: readonly string[]; n: number } = { z: [], n: 0 }; let n = 0; const { z } = ({ n } = (s = { z: ["a"], n: 1 })); return upper(z) + s.z.join() + n;"#,
        r#"let s: { z: readonly SN[]; n: number } = { z: [], n: 0 }; let n = 0; const { ...z } = ({ n } = (s = { z: ["a"], n: 1 })); s.z = [1]; z.z.push("b"); return upper(z.z) + n;"#,
        r#"let s: { z: readonly string[]; n: number } = { z: [], n: 0 }; let n = 0; const z = { ...({ n } = (s = { z: ["a"], n: 1 })) }; return upper(z.z) + s.z.join() + n;"#,
        r#"let s: [readonly string[], number] = [[], 0]; let n = 0; const [c] = ([, n] = (s = [["a"], 1])); return upper(c) + s.join() + n;"#,
        r#"let s: { z: { readonly x: SN }; n: number } = { z: { x: 0 }, n: 0 }; let n = 0; const d = ({ n } = (s = { z: { x: "a" }, n: 1 })).z; d.x = "b"; return `${s.z.x}${n}`;"#,
        r#"const f = (p: { a: SN[]; n: number } | null) => { let n = 0; const d = ({ n } = (p ??= { a: ["a"], n: 1 })); d.a.push(1); return p.a.join() + n; }; return f(null);"#,
        r#"const m: Record<string, SN[]> = {}; const last = (a = m["x"] ??= ["q"]); last.push(1); return a.join();"#,
        r#"const m: Record<string, SN[]> = {}; const f = () => (a = m["x"] ||= ["q"]); f().push(1); return a.join();"#,
        r#"const f = (p: SN[] | null) => { const d = (a = p ??= ["a"]); d.push(1); return a.join(); }; return f(null);"#,
        r#"const mk = (): SN[] => ["q"]; let p: SN[] = []; const c = w ? (p = (a = ["a"])) : mk(); c.push(1); return p.join();"#,
        r#"let p: SN[] = []; let q: SN[] = []; const d = [...(p = q = ["a"])]; q.push(1); return upper(d) + p.join();"#,
        r#"let p: { v: SN } = { v: 0 }; let q: { v: SN } = { v: 0 }; const d = { ...(p = q = { v: "a" }) }; q.v = 1; return upper([d.v]) + String(p.v);"#,
        r#"let p: SN[] = []; let q: SN[] = []; const d = (p = q = ["a"]).map((x) => x.toUpperCase()); q.push(1); return upper(d) + p.join();"#,
        r#"let p: SN[] = []; let q: SN[] = []; let t = ""; (p = q = ["a"]).forEach((x) => { t += x.toUpperCase(); }); q.push(1); return t + p.join();"#,
        r#"let p: { v: SN } = { v: 0 }; let q: { v: SN } = { v: 0 }; const c: [{ v: SN }, number] = [...([q] = [(p ??= { v: "a" }), 1])]; c[0].v = 1; return String(p.v);"#,
    ]);
}

/// An empty array that a place of an assignment holds is of that place's type where it is
/// read, whatever `never[]` says (I-3510, D-1948).
#[test]
fn an_empty_array_is_held_at_each_place_that_takes_it() {
    all_refused(&[
        (
            r"let o: SN[] = []; const c = ({ x: o } = { x: [] }); const p: string[] = c.x; o.push(1); return upper(p);",
            &[("TS2322", "p")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let o: SN[] = []; const c = (o = []); const p: string[] = c; o.push(1); return upper(p);",
            &[("TS2322", "p")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let o: SN[] = []; let c = (o = []); const p: string[] = c; o.push(1); return upper(p);",
            &[("TS2322", "p")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let o: SN[] = []; const c = (o = []); o.push(1); return upper(c);",
            &[("TS2345", "c")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let o: SN[] = []; const c = { k: (o = []) }; const p: string[] = c.k; o.push(1); return upper(p);",
            &[("TS2322", "p")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let o: SN[] = []; const c = (o = []); const p: { x: string[] } = { x: c }; o.push(1); return upper(p.x);",
            &[("TS2322", "p")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let o: SN[] = []; const f = () => (o = []); const p: string[] = f(); o.push(1); return upper(p);",
            &[("TS2322", "p")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let o: SN[] = []; const c = (o = []); const d = c; const p: string[] = d; o.push(1); return upper(p);",
            &[("TS2322", "p")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let o: SN[] = []; const c = (o = []); o.push(1); const p: string[] = [...c]; return upper(p);",
            &[("TS2322", "p")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let o: SN[] = []; const { x } = ({ x: o } = { x: [] }); const p: string[] = x; o.push(1); return upper(p);",
            &[("TS2322", "p")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let o: SN[] = []; const { x } = { x: (o = []) }; const p: string[] = x; o.push(1); return upper(p);",
            &[("TS2322", "p")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let o: SN[] = []; const c = w ? (o = []) : []; const p: string[] = c; o.push(1); return upper(p);",
            &[("TS2322", "p")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let o: SN[] = []; const c = (o = []); b = c; o.push(1); return upper(b);",
            &[("TS2322", "b")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let o: SN[] = []; const c = (o = []); const p: string[][] = [c, ["a"]]; o.push(1); return upper(p[0]!);"#,
            &[("TS2322", "p")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let o: SN[] = []; const c = (o = []); ({ x: b } = { x: c }); o.push(1); return upper(b);",
            &[("TS2322", "b")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let o: SN[] = []; const c = (o = []); for (b of [c]) { } o.push(1); return upper(b);",
            &[("TS2322", "b")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let o: number[] = []; const c = (o = []); const p: string[] = c; o.push(1); return upper(p);",
            &[("TS2322", "p")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let o: SN[] = []; const f = (): string[] => { const c = (o = []); return c; }; const p = f(); o.push(1); return upper(p);",
            &[("TS2322", "return")],
            ARRAY_INVARIANCE,
        ),
        (
            r"const f = (...q: string[][]) => { return upper(q[0]!); }; let o: SN[] = []; const c = (o = []); o.push(1); return f(c, []);",
            &[("TS2345", "c")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const d = ({ n } = (s = { x: [], n: 1 })); const p: string[] = d.x; s.x.push(1); return upper(p);",
            &[("TS2322", "p")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const { ...r } = ({ n } = (s = { x: [], n: 1 })); const p: string[] = r.x; s.x.push(1); return upper(p);",
            &[("TS2322", "p")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let p: readonly string[] = []; const c = (p = []); const q: SN[] = c; q.push(1); return p.map((x) => x.toUpperCase()).join();",
            &[("TS2322", "q")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let o: number[] = []; const c = (o = []); const p: string[] = c; o.push(1); return upper(p);",
            &[("TS2322", "p")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let r: { readonly x: readonly string[]; n: number } = { x: [], n: 1 }; const c = ({ ...r } = { x: [], n: 1 }); const q: SN[] = c.x; q.push(1); return r.x.map((x) => x.toUpperCase()).join();",
            &[("TS2322", "q")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let s = { x: [] as string[], n: 1 }; let n = 0; const { x: c } = ({ n } = (s = { x: [], n: 1 })); const q: SN[] = c; q.push(1); return s.x.map((x) => x.toUpperCase()).join();",
            &[("TS2322", "q")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let p: SN[] = []; const c: readonly string[] = w ? (p = []) : []; p.push(1); return c.map((x) => x.toUpperCase()).join();",
            &[("TS2322", "c")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let p: SN[] = []; const c: { readonly k: readonly string[] } = { k: (p = []) }; p.push(1); return c.k.map((x) => x.toUpperCase()).join();",
            &[("TS2322", "c")],
            ARRAY_INVARIANCE,
        ),
        (
            r"const c: { readonly x: readonly string[] } = ({ x: a } = { x: [] }); a.push(1); return c.x.map((x) => x.toUpperCase()).join();",
            &[("TS2322", "c")],
            ARRAY_INVARIANCE,
        ),
        (
            r"let p: SN[] | null = null; const c: readonly string[] = p ?? (p = []); p?.push(1); return c.map((x) => x.toUpperCase()).join();",
            &[("TS2322", "c")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let p: readonly number[] = []; const c = (p = []); const q: string[] = c; q.push("a"); return p.map((x) => x.toFixed()).join();"#,
            &[("TS2322", "q")],
            ARRAY_INVARIANCE,
        ),
    ]);
}

/// Its sound neighbours: each place holds the value at one type, reads it alone, or no
/// place sees it otherwise.
#[test]
fn an_empty_array_is_held_at_each_place_that_takes_it_or_soundly() {
    all_accepted(&[
        r"let o: SN[] = []; const c = (o = []); const p: SN[] = c; o.push(1); return p.join();",
        r"let o: SN[] = []; const c = (o = []); const p: readonly SN[] = c; o.push(1); return p.join();",
        r"let o: SN[] = []; const c = (o = []); o.push(1); return `${c.length}`;",
        r"const f = (q: SN[]) => q.join(); let o: SN[] = []; const c = (o = []); o.push(1); return f(c);",
        r"let o: SN[] = []; const c = (o = []); const p: { x: SN[] } = { x: c }; o.push(1); return p.x.join();",
        r"let o: SN[] = []; const f = () => (o = []); const p: SN[] = f(); o.push(1); return p.join();",
        r#"const c = { x: [] }; const p: string[] = c.x; const q: string[] = c.x; q.push("a"); return upper(p);"#,
        r"let s: { x: SN[]; n: number } = { x: [], n: 0 }; let n = 0; const d = ({ n } = (s = { x: [], n: 1 })); const p: SN[] = d.x; s.x.push(1); return p.join() + d.n + n;",
        r"let o: SN[] = []; o = []; const p: string[] = []; o.push(1); return upper(p);",
        r#"let o: string[] = []; let q: string[] = []; const c = (q = o = []); const p: string[] = c; o.push("a"); return upper(p) + upper(q);"#,
        r"let o: string[] | null = null; const c = (o = []); const p: string[] | undefined = c; return upper(p ?? []);",
        r"let o: SN[] = []; const c = (o = []); const p: unknown = c; o.push(1); return typeof p;",
        r"let p: SN[] = []; const [n, ...c] = [1, (p = [])]; const q: SN[] | number = c[0]; p.push(1); return String(n) + typeof q;",
        r#"let p: readonly string[] = []; const c = (p = []); const q: string[] = c; q.push("a"); return p.map((x) => x.toUpperCase()).join();"#,
        r#"let xs: string[] = []; const reset = () => (xs = []); reset(); const y: readonly string[] = reset(); xs.push("a"); return y.join();"#,
        r"let p: string[] = []; const k = (p = []); return String(new Set(k).size) + p.length;",
        r#"const id = <X>(x: X): X => x; let p: string[] = []; const c: string[] = id(p = []); p.push("a"); return upper(c);"#,
        r"const id = <X>(x: X): X => x; let p: string[] = []; const k = { a: (p = []), b: 1 }; return String(id(k).b) + p.length;",
        r"const f = <X>(x: X[]): number => x.length; const g = <X>(x: readonly X[]): number => x.length; const h = <X>(...x: X[]): number => x.length; let p: K[] = []; const k = (p = []); return `${f(k)}${g(k)}${h(k)}${p.length}`;",
        r"let p: string[] = []; const k = { a: (p = []), b: 1 }; const o = Object.assign({ c: 1 }, k); return `${o.c}${o.b}${[k].includes(k)}${p.length}`;",
        r"let p: readonly SN[][] = []; const c = (p = []); const q: readonly string[][] = c; return `${q.length}${p.length}`;",
        r"let p: { readonly x: readonly SN[] } = { x: [] }; p = { x: (a = []) }; a.push(1); return p.x.join();",
    ]);
}
/// A program's check, with the time it takes.
fn timed(program: &str) -> Duration {
    let start = Instant::now();
    checked(program, false);
    start.elapsed()
}

fn each(count: usize, with: &str, item: impl Fn(usize) -> String) -> String {
    (0..count).map(item).collect::<Vec<_>>().join(with)
}

/// The places that names hold do not multiply by the names, and a value is followed once
/// for all that ask of it.
#[test]
fn the_holders_of_an_empty_array_are_told_in_bounded_time() {
    let head = "type SN = string | number; let o: SN[] = [];\nconst c0 = [(o = [])];\n";
    let names = |count: usize| {
        let names = each(count, "\n", |at| {
            format!("const c{} = [c{at}, c{at}, c{at}, c{at}];", at + 1)
        });
        let read = "[0]!".repeat(count + 1);
        format!(
            "{head}{names}\nfunction f(x: unknown): void {{}}\nf(c{count}); f([c{count}]);\nconst p: SN[] = c{count}{read}; const q: SN[][] = [p, c{count}{read}];\n"
        )
    };
    let small = timed(&names(8)).max(Duration::from_millis(5));
    let large = timed(&names(32));
    assert!(large < small * 30, "names: {small:?} then {large:?}");
    let members = |count: usize| {
        let values = each(count, ", ", |at| format!("x{at}: (o = [])"));
        let reads = each(count, "\n", |at| format!("const p{at}: SN[] = c.x{at};"));
        format!("{head}const c = {{ {values} }};\n{reads}\n")
    };
    let small = timed(&members(200)).max(Duration::from_millis(5));
    let large = timed(&members(800));
    assert!(large < small * 30, "members: {small:?} then {large:?}");
}

/// What a check asks of a value given to a place, while the program is checked, resolves no
/// member's type: TypeScript has no circularity here, nor has Node.
#[test]
fn a_member_that_no_one_asked_for_is_not_resolved() {
    for place in ["object", "{}", "unknown", "{ id?: number } | {}"] {
        accepted(&format!(
            "class Store {{ id = 1; size = count(); }}\nlet made: Store | undefined;\nlet last: {place} = {{}};\nconst strip = (s: Store) => {{ const {{ id, ...rest }} = s; return (last = rest); }};\nfunction count() {{ return made ? Object.keys(strip(made)).length : 0; }}\nmade = new Store();\nnew Store().size;\nlast;\n"
        ));
    }
}

/// A `return` outside a function is TypeScript's error alone.
#[test]
fn a_return_of_no_function_is_typescripts_error() {
    for program in [
        "let o: string[] = [];\nlet c = (o = []);\nconst p: string[] = c;\nreturn p;\n",
        "let o: string[] = [];\nconst c = { k: (o = []) };\nconst p: string[] = c.k;\nreturn p;\n",
        "function f() { return { x: [\"a\"] }; }\nlet g = f;\nconst p: { x: string[] } = g();\nreturn p;\n",
    ] {
        for pin in [true, false] {
            let found = checked(program, pin);
            assert_eq!(found.len(), 1, "{program}{found:?}");
            assert_eq!(found[0].code.to_string(), "TS1108", "{program}");
        }
    }
}

/// What a name or a function gives is told alike whoever asks for it first, and through any
/// number of them.
#[test]
fn the_holders_through_many_names_are_told_whoever_asks_first() {
    let head = "type SN = string | number; let o: SN[] = [];\n";
    for count in [3, 5, 62, 64, 70, 300] {
        let functions = each(count, "\n", |at| {
            format!("const f{} = () => f{at}();", at + 1)
        });
        let names = each(count, "\n", |at| format!("const c{} = c{at};", at + 1));
        for early in ["", "const early: SN[] = LAST;"] {
            for (first, chain, last, middle) in [
                (
                    "const f0 = () => (o = []);",
                    &functions,
                    format!("f{count}()"),
                    format!("f{}()", count / 2),
                ),
                (
                    "const c0 = (o = []);",
                    &names,
                    format!("c{count}"),
                    format!("c{}", count / 2),
                ),
            ] {
                let early = early.replace("LAST", &last);
                refused(
                    &format!(
                        "{head}{first}\n{chain}\n{early}\nconst p: string[] = {middle}; const q: string[] = {last};\n"
                    ),
                    &[
                        ("TS2322", "p", ARRAY_INVARIANCE),
                        ("TS2322", "q", ARRAY_INVARIANCE),
                    ],
                );
            }
        }
    }
}

/// An empty array at any level of a value has the type of its place there; past the levels
/// that are filled, nothing is told.
#[test]
fn an_empty_array_deep_in_a_value_is_its_places() {
    for levels in [1, 7, 10, 40, 80] {
        let nest =
            |inner: &str| format!("{}{inner}{}", "{ m: ".repeat(levels), " }".repeat(levels));
        accepted(&format!(
            "type SN = string | number; let n = 0; let s: {{ m: {}; n: number }} | undefined;\nconst d = ({{ n }} = (s = {{ m: {}, n: 1 }}));\nd.n; s; n;\n",
            nest("SN[]"),
            nest("[]"),
        ));
    }
}

/// A parameter that its function only reads takes an empty array at a wider type than that of
/// the place that holds it, as it takes an array of elements (PRF-367, D-1923): nothing is
/// written through it.
#[test]
fn an_empty_array_is_read_by_a_function_at_a_wider_type() {
    all_accepted(&[
        r#"const f = (xs: SN[]): string => { let t = ""; for (const x of xs) t += String(x); return t; }; const c = (b = []); b.push("a"); return f(c);"#,
        r#"const f = (xs: SN[]): string => String(xs.length); const c = { k: (b = []) }; b.push("a"); return f(c.k);"#,
        r#"const f = (o: { k: SN[] }): string => String(o.k.length); const c = { k: (b = []) }; b.push("a"); return f(c);"#,
        r#"const f = (...xs: SN[][]): string => String(xs[0]!.length); const c = (b = []); b.push("a"); return f(c);"#,
        r"const f = (o: { k: SN[] }): string => String(o.k.length); return f({ k: (b = []) });",
        r#"const f = (m: { k: SN[] }[]): string => String(m.length); const c = [{ k: (b = []) }]; b.push("a"); return f(c);"#,
    ]);
    all_refused(&[
        // One that writes it, or keeps it.
        (
            r#"const f = (xs: SN[]): string => { xs.push(1); return ""; }; const c = (b = []); f(c); return upper(b);"#,
            &[("TS2345", "c")],
            ARRAY_INVARIANCE,
        ),
        (
            r#"let keep: SN[] = []; const f = (xs: SN[]): string => { keep = xs; return ""; }; const c = (b = []); f(c); keep.push(1); return upper(b);"#,
            &[("TS2345", "c")],
            ARRAY_INVARIANCE,
        ),
        // What the array's place may put there is not what the parameter reads.
        (
            r"const f = (xs: string[]): string => { a.push(1); return xs.map((x) => x.toUpperCase()).join(); }; const c = (a = []); return f(c);",
            &[("TS2345", "c")],
            ARRAY_INVARIANCE,
        ),
    ]);
}

/// A copy of an empty array is another, which the row relates to the same places: no
/// copy is offered for one, as it is for an array of elements.
#[test]
fn no_copy_is_offered_of_an_empty_array_that_a_place_holds() {
    let copies = |body: &str| {
        let found = checked(&among(body), false);
        assert_eq!(found.len(), 1, "{body}{found:?}");
        found[0]
            .help
            .iter()
            .any(|help| matches!(help, Help::Rewrite { .. }))
    };
    assert!(!copies(
        "const c = (a = []); const p: string[] = c; return upper(p);"
    ));
    assert!(!copies("const c = (b = []); a = c; return upper(b);"));
    assert!(!copies("const c = (a = []); return upper(c);"));
    assert!(copies("const c = [\"a\"]; a = c; return upper(c);"));
}
