//! Which empty array a read meets, and what is done with it at a type that TypeScript inferred
//! without what it holds (PRF-416, D-2010 to D-2014; I-3716, I-3718, I-3720, I-3721): row
//! `array-invariance` (O-20). An accepted program has no diagnostic in either mode, and gives what
//! Node gives (script 1485 of the parity crate runs them); a refused one has the row's error in
//! `submilli` mode alone, and throws in Node, by a value that another place wrote.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
// (A test's table of programs is its length.)
#![allow(clippy::too_many_lines)]

mod common;

use std::time::{Duration, Instant};

use common::empties::{ARRAY_INVARIANCE, all_accepted, all_refused, among};
use common::rows::{accepted, checked, refused};

/// A variable that is assigned again holds, where it is read, the arrays of those assignments that
/// the flow leads there from, and of no other (I-3716, D-2010).
#[test]
fn a_read_of_a_variable_meets_the_arrays_that_reach_it() {
    all_refused(&[
        (
            r"let c = (o = []); if (w) c = (b = []); o.push(1); const t: string = c[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r"let c = (o = []); if (w) c = []; o.push(1); const t: string = c[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r#"let c = (o = []); if (w) c = (b = []); o.push(1); let r = ""; for (const x of c) { const t: string = x; r += t.toUpperCase(); } return r;"#,
            &[("TS2322", "t")],
        ),
        (
            r"let c = (o = []); if (w) c = (b = []); o.push(1); const t: string[] = c.slice(); return upper(t);",
            &[("TS2322", "t")],
        ),
        (
            r"let c = (o = []); if (w) c = (b = []); o.push(1); const p: string[] = c; return upper(p);",
            &[("TS2322", "p")],
        ),
        (
            r#"let c = (b = []); b.push("s"); let r = ""; for (let i = 0; i < 2; i++) { const t: string = c[0]!; r += t.toUpperCase(); c = (o = []); o.push(1); } return r;"#,
            &[("TS2322", "t")],
        ),
        (
            r"let c = (b = []); const h = { v: (o = []) }; ({ v: c } = h); o.push(1); const t: string = c[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r#"let c = w ? (b = []) : undefined; c ??= (o = []); b.push("x"); o.push(1); const t: string = c[0]!; return t.toUpperCase();"#,
            &[("TS2322", "c"), ("TS2322", "t")],
        ),
        (
            r"let c = (b = []); for (c of [(o = [])]) { o.push(1); } const t: string = c[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r"let c = { x: [] }; if (w) c = { x: [] }; (c.x as number[]).push(1); const t: string = c.x[0]!; return t.toUpperCase();",
            &[("TS2352", "c.x as number[]")],
        ),
        (
            r"let c = (o = []); o.push(1); c = c.slice(); const t: string = c[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r#"let c; if (w) c = (o = []); else c = (b = []); o.push(1); b.push("z"); const t: string = c[0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"let c = (b = []); b.push("x"); try { c = (o = []); o.push(1); throw new Error("z"); } catch { } const t: string = c[0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"let c = (b = []); b.push("x"); outer: for (let i = 0; i < 3; i++) { for (;;) { if (i > 1) { c = (o = []); o.push(1); break outer; } continue outer; } } const t: string = c[0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"let c = (b = []); b.push("x"); o.push(1); w && (c = (o = [])); const t: string = c[0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"let c = (b = []); let d = (o = []); b.push("x"); o.push(1); [c, d] = [d, c]; const t: string = c[0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"let c = (b = []); b.push("x"); const h = [(o = [])]; o.push(1); [c] = h; const t: string = c[0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r"let c = (o = []); if (w) c = (b = []); const q: SN[] = c; q.push(1); return upper(b);",
            &[("TS2322", "q")],
        ),
        (
            r#"let c = (b = []); b.push("x"); c &&= (o = []); o.push(1); const t: string = c[0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r"let c = (o = []); const q: SN[] = c; c = (b = []); const p: string[] = c; q.push(1); return upper(p);",
        r#"let c = (o = []); o.push(1); const q: SN = c[0]!; c = (b = []); b.push("a"); const p: string = c[0]!; return p.toUpperCase() + q;"#,
        r#"let c = (o = []); try { c = (b = []); b.push("z"); } finally { o.push(1); } const t: string = c[0]!; return t.toUpperCase();"#,
        r#"let c = (o = []); o.push(1); for (let i = 0; i < 2; i++) { c = (b = []); b.push("q"); const t: string = c[0]!; if (t === "x") return t; } return "";"#,
        r#"function fail(): never { throw new Error("no"); } let c = (b = []); b.push("x"); if (!w && w) { c = (o = []); o.push(1); fail(); } const t: string = c[0]!; return t.toUpperCase();"#,
        r#"let c = (o = []); o.push(1); const h = { v: (b = []) }; ({ v: c } = h); b.push("g"); const t: string = c[0]!; return t.toUpperCase();"#,
        r#"const k = (w ? "a" : "b") as K; let c = (o = []); o.push(1); switch (k) { case "a": c = (b = []); b.push("x"); break; case "b": c = (b = []); b.push("y"); break; } const t: string = c[0]!; return t.toUpperCase();"#,
        r#"let c = { x: [] }; (c.x as string[]).push("a"); const t: string = c.x[0]!; c = { x: [] }; (c.x as number[]).push(1); const n: number = c.x[0]!; return t.toUpperCase() + n.toFixed();"#,
        r#"let c = (o = []); try { c = (b = []); b.push("x"); } catch { return ""; } const t: string = c[0]!; return t.toUpperCase();"#,
        r#"let c = (o = []); try { try { c = (b = []); } finally { o.push(1); } } finally { b.push("x"); } const t: string = c[0]!; return t.toUpperCase();"#,
        r#"let r = ""; for (let c = (b = []), i = 0; i < 1; i++) { b.push("x"); const t: string = c[0]!; r += t.toUpperCase(); c = (b = []); } return r;"#,
        r#"let c = (b = []); let d = (o = []); b.push("x"); o.push(1); [c, d] = [d, c]; const t: string = d[0]!; return t.toUpperCase();"#,
        r#"let c = (b = []); let d = (b = []); b.push("x"); if (w) c = d; const t: string = d[0]!; return t.toUpperCase();"#,
        r#"let c: string[] = (b = []); b.push("x"); if (w) c = []; const t: string = c[0] ?? "e"; return t.toUpperCase();"#,
        r#"let c = (o = []); o.push(1); if (w) c = (b = []); b.push("x"); const t: SN = c[0]!; return String(t);"#,
        r#"let c = (o = []); o.push(1); if (w) c = (b = []); b.push("x"); const q: readonly SN[] = c; return q.join();"#,
        r#"let c = (o = []); const q: SN = c[0] ?? 1; c = (b = []); b.push("a"); const p: string = c[0]!; o.push(1); return p.toUpperCase() + String(q);"#,
        r#"let c = { x: (o = []), y: 1 }; o.push(1); c = { x: (b = []), y: 2 }; b.push("z"); const t: string = c.x[0]!; return t.toUpperCase();"#,
    ]);
}

/// What a function assigns, every read of the variable may meet, and a read in a function that
/// runs at no known time meets every value (D-2010).
#[test]
fn another_function_gives_or_reads_a_variable_at_any_time() {
    all_refused(&[
        (
            r#"let c = (b = []); b.push("x"); const set = () => { c = (o = []); o.push(1); }; set(); const t: string = c[0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r"let c = (b = []); const get = (): string => c[0]!; c = (o = []); o.push(1); return get().toUpperCase();",
            &[("TS2322", "c[0]!")],
        ),
        (
            r#"const f = (c = (b = [])) => { if (w) c = (o = []); o.push(1); b.push("x"); const t: string = c[0]!; return t.toUpperCase(); }; return f();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"let c = (b = []); b.push("x"); const k = { set(): void { c = (o = []); o.push(1); } }; k.set(); const t: string = c[0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"let c = (o = []); o.push(1); c = (b = []); b.push("x"); const get = (): string => c[0]!; return get().toUpperCase();"#,
        r#"let c = (o = []); (() => { c = (b = []); b.push("x"); })(); const t: string = c[0]!; return t.toUpperCase();"#,
        r#"let c = (o = []); c = (b = []); b.push("x"); return (() => { const t: string = c[0]!; return t.toUpperCase(); })();"#,
        r#"let c = (b = []); b.push("x"); function get(): string { const t: string = c[0]!; return t.toUpperCase(); } if (w) c = (b = []); b.push("x"); return get();"#,
    ]);
}

/// An array that a loop's literal, the receiver of a callback's method or a class's field of no
/// written type holds has readers, as a `const`'s has (I-3718, D-2011).
#[test]
fn a_loop_s_literal_and_a_class_s_field_hold_their_arrays() {
    all_refused(&[
        (
            r#"let r = ""; for (const c of [{ x: [] }]) { (c.x as number[]).push(1); const t: string = c.x[0]!; r = t.toUpperCase(); } return r;"#,
            &[("TS2352", "c.x as number[]")],
        ),
        (
            r#"let r = ""; for (const c of [{ x: [] }]) { (c.x as number[]).push(1); const t: string[] = [...c.x]; r = upper(t); } return r;"#,
            &[("TS2352", "c.x as number[]")],
        ),
        (
            r"class A { xs = []; }
const a = new A(); (a.xs as number[]).push(1); const t: string = a.xs[0]!; return t.toUpperCase();",
            &[("TS2352", "a.xs as number[]")],
        ),
        (
            r"class A { xs = []; }
const a = new A(); (a.xs as number[]).push(1); const t: string[] = a.xs.slice(); return upper(t);",
            &[("TS2352", "a.xs as number[]")],
        ),
        (
            r"class A { xs = []; }
const a = new A(); (a.xs as number[]).push(1); const { xs } = a; const t: string = xs[0]!; return t.toUpperCase();",
            &[("TS2352", "a.xs as number[]")],
        ),
        (
            r"class A { xs = []; get(): string { return this.xs[0]!; } add(): void { (this.xs as number[]).push(1); } }
const a = new A(); a.add(); return a.get().toUpperCase();",
            &[("TS2352", "this.xs as number[]")],
        ),
        (
            r"class A { xs = []; }
const a = new A(); (a.xs as number[]).push(1); const { xs: [t] } = a; const s: string = t!; return s.toUpperCase();",
            &[("TS2352", "a.xs as number[]")],
        ),
        (
            r"class A { static xs = []; }
(A.xs as number[]).push(1); const t: string = A.xs[0]!; return t.toUpperCase();",
            &[("TS2352", "A.xs as number[]")],
        ),
        (
            r"class A { xs = []; }
class B extends A {}
const a = new B(); (a.xs as number[]).push(1); const t: string = a.xs[0]!; return t.toUpperCase();",
            &[("TS2352", "a.xs as number[]")],
        ),
        (
            r"class A { v = { xs: [] }; }
const a = new A(); (a.v.xs as number[]).push(1); const t: string = a.v.xs[0]!; return t.toUpperCase();",
            &[("TS2352", "a.v.xs as number[]")],
        ),
        (
            r#"let r = ""; [{ x: [] }].forEach((c) => { (c.x as number[]).push(1); const t: string = c.x[0]!; r = t.toUpperCase(); }); return r;"#,
            &[("TS2352", "c.x as number[]")],
        ),
    ]);
    all_accepted(&[
        r#"class A { xs = []; }
const a = new A(); (a.xs as string[]).push("q"); const t: string = a.xs[0]!; return t.toUpperCase();"#,
        r#"let r = ""; for (const c of [{ x: [] }]) { (c.x as string[]).push("z"); const t: string = c.x[0]!; r = t.toUpperCase(); } return r;"#,
        r#"class A { static xs = []; }
(A.xs as string[]).push("i"); const t: string = A.xs[0]!; return t.toUpperCase();"#,
        r#"class A { xs: string[] = []; }
const a = new A(); a.xs.push("v"); const t: string = a.xs[0]!; return t.toUpperCase();"#,
        r"let g: SN[] = [];
return String(g.length);",
    ]);
}

/// A function of no written result, in a literal, by a name or given by a call, returns what the
/// place's type says (I-3718, I-3721, D-2014).
#[test]
fn a_function_gives_what_it_returns_of_an_empty_array() {
    all_refused(&[
        (
            r"const c = (o = []); o.push(1); const k: { f: () => string } = { f: () => c[0]! }; return k.f().toUpperCase();",
            &[("TS2322", "k")],
        ),
        (
            r"function memo<T>(f: () => T): () => T { return f; } const c = (o = []); o.push(1); const q: string = memo(() => c[0]!)(); return q.toUpperCase();",
            &[("TS2322", "q")],
        ),
        (
            r"const c = (o = []); o.push(1); const fs: (() => string)[] = [() => c[0]!]; return fs[0]!().toUpperCase();",
            &[("TS2322", "fs")],
        ),
        (
            r"const c = (o = []); o.push(1); const t = (() => c[0]!)(); const u: string = t; return u.toUpperCase();",
            &[("TS2322", "u")],
        ),
        (
            r#"const c = (o = []); o.push(1); const f = () => w ? c[0]! : "a"; return f().toUpperCase();"#,
            &[("TS2339", "toUpperCase")],
        ),
        (
            r"const c = (o = []); o.push(1); const g = () => c[0]!; const k: { f: () => string } = { f: g }; return k.f().toUpperCase();",
            &[("TS2322", "k")],
        ),
        (
            r#"function memo<T>(f: () => T): () => T { return f; } const c = (o = []); o.push(1); const q = memo(() => c.length > 0 ? c[0]! : "a")(); return q.toUpperCase();"#,
            &[("TS2339", "toUpperCase")],
        ),
        (
            r"function memo<T>(f: () => T): () => T { return f; } const c = (o = []); o.push(1); const f = () => c[0]!; const q: () => string = memo(f); return q().toUpperCase();",
            &[("TS2322", "q")],
        ),
    ]);
    all_accepted(&[
        r#"const c = (o = []); o.push(1); const k: { f: () => void } = { f: () => c[0]! }; k.f(); return "";"#,
        r#"const c = (b = []); b.push("n"); const k: { f: () => string } = { f: () => c[0]! }; return k.f().toUpperCase();"#,
        r#"function memo<T>(f: () => T): () => T { return f; } const c = (b = []); b.push("m"); const q: string = memo(() => c[0]!)(); return q.toUpperCase();"#,
    ]);
}

/// What is read at a type that TypeScript inferred without the element has the members that each
/// type of the holder has (I-3720, D-2012).
#[test]
fn a_member_of_what_an_empty_array_gives_is_one_of_each_type_of_its_holder() {
    all_refused(&[
        (
            r#"const c = (o = []); o.push(1); const h = c.length > 0 ? c[0]! : "none"; return h.toUpperCase();"#,
            &[("TS2339", "toUpperCase")],
        ),
        (
            r"const c = (o = []); o.push(1); function given(): { z?: string } { return {}; } const { z = c[0]! } = given(); return z.toUpperCase();",
            &[("TS2339", "toUpperCase")],
        ),
        (
            r#"let q: { v: SN }[] = []; const c = (q = []); q.push({ v: 1 }); const h = w ? c[0]! : { v: "a" }; return h.v.toUpperCase();"#,
            &[("TS2339", "toUpperCase")],
        ),
        (
            r#"const c = (o = []); o.push(1); let r = ""; for (const x of [...c, "x"]) r += x.toUpperCase(); return r;"#,
            &[("TS2339", "toUpperCase")],
        ),
        (
            r#"const c = { x: [] }; (c.x as number[]).push(1); const h = w ? c.x[0]! : "a"; return h.toUpperCase();"#,
            &[("TS2339", "toUpperCase")],
        ),
        (
            r#"const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; return h[0]!.toUpperCase();"#,
            &[("TS2339", "0")],
        ),
        (
            r#"const c = (o = []); o.push(1); return [...c, "x"].map((x) => x.toUpperCase()).join();"#,
            &[("TS2339", "toUpperCase")],
        ),
        (
            r#"const c = (o = []); o.push(1); const all = [...c, "x"]; const u = { all }; return u.all[0]!.toUpperCase();"#,
            &[("TS2339", "toUpperCase")],
        ),
        (
            r#"const c = (o = []); o.push(1); const [t = "d"] = c; return t.toUpperCase();"#,
            &[("TS2339", "toUpperCase")],
        ),
        (
            r#"const c = (o = []); o.push("q"); const h = w ? c[0]! : 2; return h.toFixed();"#,
            &[("TS2339", "toFixed")],
        ),
        (
            r#"const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; return h["toUpperCase"]();"#,
            &[("TS2339", r#""toUpperCase""#)],
        ),
    ]);
    all_accepted(&[
        r#"const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; return typeof h === "string" ? h.toUpperCase() : "n";"#,
        r#"const c = (o = []); o.push(1); const h = w ? c[0]! : "none"; return h.toString();"#,
        r#"let q: { v: SN }[] = []; const c = (q = []); q.push({ v: "k" }); const h = w ? c[0]! : { v: "a" as SN }; return String(h.v);"#,
        r#"const c = { x: [] }; (c.x as string[]).push("g"); const h = w ? c.x[0]! : "a"; return h.toUpperCase();"#,
        r#"let q: (string | string[])[] = []; const c = (q = []); q.push("ab"); const h = w ? c[0]! : "none"; return String(h.length);"#,
        r#"const c = (b = []); b.push("i"); return [...c, "x"].map((x) => x.toUpperCase()).join();"#,
        r#"const c = (o = []); o.push(1, "a"); return [...c, "x"].filter((v) => typeof v === "string").map((x) => x.toUpperCase()).join();"#,
        r#"const c = (o = []); o.push(1); const all = [...c, "x"]; return all.sort().join() + all.indexOf("x") + all.includes("x") + all.length;"#,
        r#"const c = (o = []); o.push(1); const all = [...c, "x"]; return all.reduce((a, x) => a + String(x), "");"#,
        r#"const c = (o = []); o.push(1); const [t = "d"] = c; return String(t);"#,
        r#"let k: K[] = []; const c = (k = []); k.push("a"); const h = w ? c[0]! : "none"; return h.toUpperCase();"#,
        r#"let q: (string | undefined)[] = []; const c = (q = []); q.push(undefined); const h = c.length > 0 ? c[0] : "a"; return String(h?.toUpperCase());"#,
    ]);
}

/// What is added to an empty array under a wider type is of its holder's type (I-3720, D-2012).
#[test]
fn what_is_written_in_an_empty_array_is_of_its_holder_s_type() {
    all_refused(&[
        (
            r"const c = (b = []); const q = w ? c : o; q.push(1); return upper(b);",
            &[("TS2345", "1")],
        ),
        (
            r#"const c = (o = []); o.push(1); const all = [...c, "x"]; return all.map((x: string) => x.toUpperCase()).join();"#,
            &[("TS2345", "(x: string) => x.toUpperCase()")],
        ),
        (
            r#"const c = (o = []); o.push(1); const all = [...c, "x"]; return upper(all.slice());"#,
            &[("TS2345", "all.slice()")],
        ),
        (
            r"const c = (o = []); o.push(1); function add<T>(xs: T[], v: T): void { xs.push(v); } add(b, c[0]!); return upper(b);",
            &[("TS2345", "c[0]!")],
        ),
        (
            r#"let q: { v: string }[] = []; const c = (q = []); q.push({ v: "s" }); const h = w ? c[0]! : { v: 1 as SN }; h.v = 2; return q[0]!.v.toUpperCase();"#,
            &[("TS2322", "h.v")],
        ),
        (
            r"const c = (b = []); const q = w ? c : o; q.unshift(1); return upper(b);",
            &[("TS2345", "1")],
        ),
        (
            r"const c = (b = []); const q = w ? c : o; q.splice(0, 0, 1); return upper(b);",
            &[("TS2345", "1")],
        ),
        (
            r#"const c = (b = []); b.push("a"); const q = w ? c : o; q[0] = 1; return upper(b);"#,
            &[("TS2322", "q[0]")],
        ),
        (
            r"let d: number[] = []; const e = (d = []); d.push(1); const c = (b = []); c.push(e[0]!); return upper(b);",
            &[("TS2345", "e[0]!")],
        ),
        (
            r#"const c = { x: [] }; (c.x as number[]).push(1); const f = c.x.filter((v) => typeof v === "string"); f.push(c.x[0]!); const q: string = f[0]!; return q.toUpperCase();"#,
            &[("TS2345", "c.x[0]!")],
        ),
        (
            r"const c = (b = []); const q = w ? c : o; q.push(...[1, 2]); return upper(b);",
            &[("TS2345", "...[1, 2]")],
        ),
        (
            r"const c = { x: [] }; const p = c.x as string[]; const q = w ? c.x : o; q.push(1); return upper(p);",
            &[("TS2322", "c.x"), ("TS2345", "1")],
        ),
    ]);
    all_accepted(&[
        r#"const c = (b = []); const q = w ? c : b; q.push("z"); return upper(b);"#,
        r"const c = (b = []); const q = w ? [...c] : o; q.push(1); return upper(b);",
        r#"const c = (b = []); b.push("i"); const q = [...c, "x"]; q.push("z"); q.unshift("y"); q.splice(1, 1, "u"); q[0] = "p"; return q.map((x) => x.toUpperCase()).join();"#,
    ]);
}

/// A computed member, a spread argument, and what `concat`, `with` and `toSpliced` add (I-3721,
/// D-2014).
#[test]
fn the_ways_that_were_not_followed() {
    all_refused(&[
        (
            r#"const c = (o = []); o.push(1); const k: string = w ? "k" : "j"; const s: Record<string, string> = { [k]: c[0]! }; return s[k]!.toUpperCase();"#,
            &[("TS2322", "s")],
        ),
        (
            r#"const c = { x: [] }; (c.x as number[]).push(1); const q: string[] = c.x.filter((v) => typeof v === "string").concat(c.x); return upper(q);"#,
            &[("TS2352", "c.x as number[]")],
        ),
        (
            r#"const c = { x: [] }; (c.x as number[]).push(1); const q: string[] = c.x.filter((v) => typeof v === "string").toSpliced(0, 0, ...c.x); return upper(q);"#,
            &[("TS2352", "c.x as number[]")],
        ),
        (
            r#"const c = (o = []); o.push(1); const q: string[] = c.filter((v) => typeof v === "string").concat(c); return upper(q);"#,
            &[("TS2322", "q")],
        ),
        (
            r#"const c = (o = []); o.push(1); const k: string = w ? "k" : "j"; const s = { [k]: c[0]!, j: "a" as string }; const t: Record<string, string> = s; return t[k]!.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r"const c = (o = []); o.push(1); function of<T>(...xs: T[]): T[] { return xs; } const q: string = of(...c)[0]!; return q.toUpperCase();",
            &[("TS2322", "q")],
        ),
        (
            r"const c = (o = []); o.push(1); const d = (b = []); const q: string[] = d.slice().concat(c[0]!); return upper(q);",
            &[("TS2322", "q")],
        ),
        (
            r#"const c = (o = []); o.push(1); const d = (b = []); b.push("a"); const q: string[] = d.with(0, c[0]!); return upper(q);"#,
            &[("TS2322", "q")],
        ),
    ]);
    all_accepted(&[
        r#"const c = (b = []); b.push("z"); const k: string = w ? "k" : "j"; const s: Record<string, string> = { [k]: c[0]! }; return s[k]!.toUpperCase();"#,
        r#"const c = (o = []); o.push(1); const k: string = w ? "k" : "j"; const s = { [k]: c[0]!, z: "a" }; return s.z.toUpperCase();"#,
        r#"const c = (b = []); b.push("q"); function of<T>(...xs: T[]): T[] { return xs; } const q: string = of(...c)[0]!; return q.toUpperCase();"#,
        r#"const c = (b = []); b.push("z"); const q: string[] = c.slice().concat(c); return upper(q);"#,
        r#"const c = (b = []); b.push("z"); const q: string[] = c.toSpliced(0, 0, ...c).with(0, c[0]!); return upper(q);"#,
        r#"const c = (b = []); b.push("no"); const h = w ? c[0]! : "none"; return [...h].join();"#,
    ]);
}

/// A `switch` of any count of cases, in any order, and what its tests assign (D-2010).
#[test]
fn a_switch_before_a_read_is_walked_as_any_other_branch() {
    all_refused(&[
        (
            r#"let c = (o = []); if (w) c = (b = []); o.push(1); b.push("x"); switch (b.length as number) { case 0: return ""; case 1: { const t: string = c[0]!; return t.toUpperCase(); } case 2: return "2"; case 3: return "3"; case 4: return "4"; case 5: return "5"; default: return ""; }"#,
            &[("TS2322", "t")],
        ),
        (
            r#"let c = (b = []); b.push("x"); switch (w) { case (c = (o = [])).length === 0: break; default: break; } o.push(1); const t: string = c[0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"let c = (b = []); b.push("x"); switch (String(w)) { default: break; case "q": return "q"; } const t: string = c[0]!; c = (b = []); return t.toUpperCase();"#,
        r"let st = { items: [], n: 0 }; for (const k of [1,2]) { switch (k) { default: st.n++; break; case 2: st = { items: [], n: 5 }; } } return String(st.items.length + st.n);",
        r#"const c = (o = []); o.push("x"); let h = w ? c[0]! : "a"; if (w) h = "q"; switch (b.length) { default: break; case 2: return "q"; } return h.toString();"#,
        r#"class A { xs = []; }
let a = new A(); if (w) a = new A(); switch (b.length) { default: break; case 2: return "q"; } const t: string | undefined = a.xs[0]; return String(t);"#,
        r#"let c = (o = []); c = (b = []); b.push("x"); switch (b.length) { case 0: return "zero"; case 1: { const t: string = c[0]!; return t; } default: return ""; }"#,
        r#"let c = (b = []); if (w) c = (b = []); const n = b.length as number; switch (n) { case 0: return ""; case 1: return c[1] ?? ""; case 2: return c[2] ?? ""; case 3: return c[3] ?? ""; case 4: return "4"; case 5: return "5"; default: { const t: string = c[4] ?? ""; return t; } }"#,
    ]);
}

/// A test of a member or of each element, and an assignment of another value, leave of the holder's
/// type what they leave of a value of it (D-2012).
#[test]
fn a_member_past_a_test_or_another_value_is_of_what_is_left() {
    all_refused(&[
        (
            r#"type U = {k:"a";v:string}|{k:"b";n:number}; let q: U[] = []; const c = (q = []); q.push({k:"b",n:1}); const h = w ? c[0]! : {k:"a" as const, v:"x"}; return h.v.toUpperCase();"#,
            &[("TS2339", "v")],
        ),
        (
            r#"const c = (o = []); o.push(1); let h = w ? c[0]! : "none"; if (h === "q") h = "z"; return h.toUpperCase();"#,
            &[("TS2339", "toUpperCase")],
        ),
        (
            r#"const c = (o = []); o.push(1); let h = "a"; h = "b"; if (w) h = c[0]!; return h.toUpperCase();"#,
            &[("TS2322", "h")],
        ),
        (
            r#"const c = (o = []); o.push(1); let h = "a"; let r = ""; for (let i = 0; i < 2; i++) { r += h.toUpperCase(); h = "b"; if (w) h = c[0]!; } return r;"#,
            &[("TS2322", "h")],
        ),
        (
            r#"let q: { v?: string }[] = []; const c = (q = []); q.push({}); const h = w ? c[0]! : { v: "a" }; return h.v.toUpperCase();"#,
            &[("TS2339", "toUpperCase")],
        ),
        (
            r#"const c = (o = []); o.push(1); const h = { v: w ? c[0]! : "none" }; h.v = c[0]!; return h.v.toUpperCase();"#,
            &[("TS2339", "toUpperCase")],
        ),
        (
            r#"const c = (o = []); o.push(1); const all = [...c, "x"]; if (all.some((x) => typeof x === "string")) return all[0]!.toUpperCase(); return "";"#,
            &[("TS2339", "toUpperCase")],
        ),
    ]);
    all_accepted(&[
        r#"type U = {k:"a";v:string}|{k:"b";n:number}; let q: U[] = []; const c = (q = []); q.push({k:"b",n:1}); const h = w ? c[0]! : {k:"a" as const, v:"x"}; if (h.k === "a") return h.v.toUpperCase(); return "n";"#,
        r#"type U = {k:"a";v:string}|{k:"b";n:number}; let q: U[] = []; const c = (q = []); q.push({k:"b",n:1}); const h = w ? c[0]! : {k:"a" as const, v:"x"}; switch (h.k) { case "a": return h.v.toUpperCase(); default: return "n"; }"#,
        r#"type U = {k:"a";v:string}|{k:"b";n:number}; let q: U[] = []; const c = (q = []); q.push({k:"b",n:1}); let r = ""; for (const x of [...c, {k:"a" as const, v:"x"}]) if (x.k === "a") r += x.v.toUpperCase(); return r;"#,
        r#"type U = {ok:true;v:string}|{ok:false;n:number}; let q: U[] = []; const c = (q = []); q.push({ok:false,n:1}); const h = w ? c[0]! : {ok:true as const, v:"x"}; if (h.ok) return h.v.toUpperCase(); return "n";"#,
        r#"type U = {k:"b";n:number}; let q: U[] = []; const c = (q = []); q.push({k:"b",n:1}); const h = w ? c[0]! : {k:"a" as const, v:"x"}; if (h.k === "a") return h.v.toUpperCase(); return "n";"#,
        r#"const c = (o = []); o.push(1); let h = w ? c[0]! : "none"; if (typeof h !== "string") h = "z"; return h.toUpperCase();"#,
        r#"const c = (o = []); o.push(1); let h = w ? c[0]! : "none"; if (typeof h !== "string") h = "z"; const t: string = h; return t.toUpperCase();"#,
        r#"const c = (o = []); o.push(1); let h = w ? c[0]! : "none"; if (typeof h === "number") h = String(h); return h.toUpperCase();"#,
        r#"let q: (string | undefined)[] = []; const c = (q = []); q.push(undefined); let h = w ? c[0] : "none"; h ??= "z"; return h.toUpperCase();"#,
        r#"let q: (string | undefined)[] = []; const c = (q = []); q.push(undefined); let h = w ? c[0] : "none"; if (h === undefined) h = "z"; return h.toUpperCase();"#,
        r#"let q: { v?: string }[] = []; const c = (q = []); q.push({}); const h = w ? c[0]! : { v: "a" }; h.v ??= "b"; return h.v.toUpperCase();"#,
        r#"let q: { v?: string }[] = []; const c = (q = []); q.push({}); const h = w ? c[0]! : { v: "a" }; if (!h.v) h.v = "b"; return h.v.toUpperCase();"#,
        r#"let q: { v?: string }[] = []; const c = (q = []); q.push({}); const h = w ? c[0]! : { v: "a" }; h.v = "b"; return h.v.toUpperCase();"#,
        r#"let q: { v?: string[] }[] = []; const c = (q = []); q.push({}); const h = w ? c[0]! : { v: ["a"] }; h.v ??= []; h.v.push("x"); return h.v.join();"#,
        r#"const c = (o = []); o.push(1); const h = { v: w ? c[0]! : "none" }; h.v = "s"; return h.v.toUpperCase();"#,
        r#"const c = (o = []); o.push(1); const all = [...c, "x"]; all[0] = "q"; return all[0].toUpperCase();"#,
        r#"const c = (o = []); o.push(1); const all = [...c, "x"]; if (all.every((x) => typeof x === "string")) return all[0]!.toUpperCase(); return "";"#,
    ]);
}

/// What is made of an element is no other value, a method of an array moves its elements, and a
/// member that takes its own value in a loop is followed once (D-2012).
#[test]
fn a_member_that_is_given_what_was_made_of_it_keeps_its_holder_s_type() {
    let given = "const c = (o = []); o.push(\"d\", 1); const h = { v: w ? c[0]! : 1 };";
    // (Of a `+`, TypeScript has an error of the holder's type too, as it has of a written one.)
    for (assigned, added) in [
        ("h.v += 1;", Some("h.v += 1")),
        ("h.v = h.v + 1;", Some("h.v + 1")),
        ("const n = h.v + 1; h.v = n;", Some("h.v + 1")),
        ("({ v: h.v } = { v: h.v + 1 });", Some("h.v + 1")),
        ("h.v = Object.assign({ a: 1 }, { b: c[0]! }).b;", None),
        ("for (const x of [1, 2]) h.v = h.v + x;", Some("h.v + x")),
    ] {
        let body = format!("{given} {assigned} const t: number = h.v; return t.toFixed();");
        let at: Vec<_> = added
            .map(|added| ("TS2365", added))
            .into_iter()
            .chain([("TS2322", "t")])
            .collect();
        all_refused(&[(&body, &at)]);
    }
    // (What an assignment or a test left of a written type, or a generic method gives.)
    let given = "const c = (o = []); o.push(1); const h = { v: w ? c[0]! : \"a\" };";
    for assigned in [
        "let x: SN = w ? c[0]! : \"b\"; h.v = x;",
        "const x: SN = w ? c[0]! : \"b\"; const y = x; h.v = y;",
        "let x: SN = \"n\"; for (const y of c) { x = y; } h.v = x;",
        "const g: { v: SN } = { v: \"b\" }; g.v = w ? c[0]! : \"z\"; h.v = g.v;",
        "const g = { v: w ? \"b\" : 2 }; g.v = w ? c[0]! : \"z\"; h.v = g.v;",
        "const x: SN = w ? c[0]! : \"b\"; [h.v] = [x];",
        "const x: SN = w ? c[0]! : \"b\"; for (h.v of [x]) {}",
        "h.v = new Box(w ? c[0]! : \"z\").get(1);",
        "h.v = c[0]! as never;",
        "const x: SN = w ? c[0]! : \"b\"; h.v = x as string;",
    ] {
        let class = "class Box<T> { v: T; constructor(v: T) { this.v = v; } get<U>(u: U): T { return this.v; } }\n";
        let class = if assigned.contains("Box") { class } else { "" };
        let body =
            format!("{class}{given} {assigned} const t: string = h.v; return t.toUpperCase();");
        all_refused(&[(&body, &[("TS2322", "t")])]);
    }
    all_refused(&[(
        r"let q: (bigint | number)[] = []; const c = (q = []); q.push(1n); const h = { v: w ? c[0]! : 1 }; h.v++; const t: number = h.v; return t.toFixed();",
        &[("TS2322", "t")],
    )]);
    // (However many assignments there are, the flow before a read is walked a few times.)
    for count in [2, 12, 300] {
        let steps = "if (w) h.v = \"b\"; ".repeat(count);
        let given = "const c = (o = []); o.push(1); const h = { v: w ? c[0]! : \"a\" };";
        all_accepted(&[&format!(
            "{given} h.v = \"q\"; {steps} return h.v.toUpperCase();"
        )]);
        let last = format!("{given} {steps} const t: string = h.v; return t.toUpperCase();");
        all_refused(&[(&last, &[("TS2322", "t")])]);
    }
    all_refused(&[
        (
            r#"const c = (o = []); o.push("d"); const h = [w ? c[0]! : 1]; h[0]! += 1; const t: number = h[0]!; return t.toFixed();"#,
            &[("TS2365", "h[0]! += 1"), ("TS2322", "t")],
        ),
        (
            r#"const c = (o = []); o.push("x", 1); const all = [...c, "x"]; all[0] = "q"; all.shift(); const t: string = all[0]!; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
        (
            r#"const c = (o = []); o.push("x", 1); const all = [{ v: w ? c[0]! : "a" }, { v: w ? c[1]! : "b" }]; all[0]!.v = "q"; all.shift(); const t: string = all[0]!.v; return t.toUpperCase();"#,
            &[("TS2322", "t")],
        ),
    ]);
    all_accepted(&[
        r#"const c = (o = []); o.push(1); const h = { v: w ? c[0]! : "a" }; h.v += "x"; const t: string = h.v; return t + h.v.toUpperCase();"#,
        r#"const c = (o = []); o.push(1); const h = { v: w ? c[0]! : "a" }; ({ v: h.v } = { v: "b" }); const t: string = h.v; return t;"#,
        r#"const c = (o = []); o.push(1); const h = { v: w ? c[0]! : "a" }; h.v = String(h.v); const t: string = h.v; return t + h.v.toUpperCase();"#,
        r#"const c = (o = []); o.push(1); const h = { v: w ? c[0]! : "a" }; if (typeof h.v !== "string") h.v = "b"; const t: string = h.v; return t;"#,
        r#"const c = (o = []); o.push(1); const h = { v: w ? c[0]! : "a" }; h.v = ["p", ...b].join("-") + b.length; const t: string = h.v; return t;"#,
        r#"const c = (o = []); o.push(1); const h = { v: w ? c[0]! : "a" }; const g: { v: SN } = { v: "z" }; h.v = g.v as string; const t: string = h.v; return t;"#,
        r#"const c = (o = []); o.push(1); const h = { v: w ? c[0]! : "a" }; const twice = (x: SN) => `${x}${x}`; h.v = twice(h.v); return h.v.toUpperCase();"#,
        r#"const c = (b = []); b.push("z"); const h = { v: w ? c[0]! : "none" }; h.v = "a"; for (const x of b) { h.v = h.v || x; } return h.v;"#,
        r#"const c = (b = []); b.push("z"); const h = { v: w ? c[0]! : "none" }; for (const x of b) { h.v = x.length > h.v.length ? x : h.v; } return h.v;"#,
        r#"const c = (b = []); b.push("z"); const h = { v: w ? c[0]! : "a", u: w ? c[0]! : "b" }; for (const x of b) { h.v = h.u || x; h.u = h.v; } return h.v + h.u;"#,
        r#"const c = (o = []); o.push(1); const h = { v: w ? c[0]! : "n" }; h.v = "a"; while (w) { h.v = h.v; } return h.v.toUpperCase();"#,
        r#"const c = (o = []); o.push(1); const h = { v: w ? c[0]! : "n" }, g = { v: w ? c[0]! : "n" }; h.v = "a"; g.v = "b"; for (const x of b) { h.v = x === "q" ? g.v : x; g.v = h.v; } return h.v.toUpperCase();"#,
        r#"const c = (o = []); o.push(1); const h = [w ? c[0]! : "n", "b"]; h[0] = "a"; for (const x of b) { h[0] = h[0]!; if (x) h[0] = x; } return h[0]!.toUpperCase();"#,
        r#"const c = (b = []); b.push("z"); const h = [w ? c[0]! : "a"]; for (const x of b) { h[0] = h[0]! || x; } return h[0]!;"#,
    ]);
}

/// A value is asked in a bounded count of steps, however often it names a constant that names
/// others (D-2012).
#[test]
fn a_value_of_constants_within_constants_is_asked_in_bounded_time() {
    let mut body = String::from("const c = (b = []); b.push(\"z\"); const a0 = [\"x\"];");
    for level in 1..=6 {
        let parts = format!("...a{}, ", level - 1).repeat(40);
        body.extend([" const a", &level.to_string(), " = [", &parts, "];"]);
    }
    body.push_str(" const h = { v: w ? c[0]! : \"n\" }; h.v = a6[0]!; return h.v.toUpperCase();");
    let start = Instant::now();
    assert!(checked(&among(&body), false).is_empty());
    assert!(start.elapsed() < Duration::from_secs(10));
}

/// The assignments of an `export let` are found as another's are (D-2010).
#[test]
fn an_exported_variable_is_assigned_as_any_other() {
    refused(
        r#"let o: (string|number)[] = []; let b: string[] = [];
export let c = (b = []); b.push("x"); if (b.length) c = (o = []); o.push(1); const t: string = c[0]!; t.toUpperCase();
export function main(w: boolean): string { return ""; }
"#,
        &[("TS2322", "t", ARRAY_INVARIANCE)],
    );
    refused(
        r#"let o: (string|number)[] = []; let b: string[] = [];
export let c = (b = []); function s() { c = (o = []); o.push(1); } s(); const t: string = c[0]!; t.toUpperCase();
export function main(w: boolean): string { return ""; }
"#,
        &[("TS2322", "t", ARRAY_INVARIANCE)],
    );
    accepted(
        r#"let o: (string|number)[] = []; let b: string[] = [];
export let c = (o = []); c = (b = []); b.push("x"); const t: string = c[0]!; t.toUpperCase();
export function main(w: boolean): string { return ""; }
"#,
    );
}

/// The default of an assignment's pattern, a field of a private name and a method of a literal
/// (D-2010, D-2011, D-2014).
#[test]
fn a_default_of_a_target_a_private_field_and_a_method_give_their_arrays() {
    all_refused(&[
        (
            r"let c = (b = []); const u: undefined[] = [undefined]; [c = (o = [])] = u; o.push(1); const t: string = c[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r"let c = (b = []); const s: { c?: never[] } = {}; ({ c = (o = []) } = s); o.push(1); const t: string = c[0]!; return t.toUpperCase();",
            &[("TS2322", "t")],
        ),
        (
            r"const c = (o = []); o.push(1); const s: { f(): string } = { f() { return c[0]!; } }; return s.f().toUpperCase();",
            &[("TS2322", "s")],
        ),
    ]);
    all_accepted(&[
        r#"const c = (b = []); b.push("x"); const s: { f(): string } = { f() { return c[0]!; } }; return s.f().toUpperCase();"#,
    ]);
    refused(
        r"class A { #xs = []; add() { (this.#xs as number[]).push(1); } get(): string { const t: string = this.#xs[0]!; return t.toUpperCase(); } }
function main(w: boolean): string { const a = new A(); a.add(); return a.get(); }
",
        &[("TS2352", "this.#xs as number[]", ARRAY_INVARIANCE)],
    );
    accepted(
        r"class A { #xs = []; add() { (this.#xs as number[]).push(1); } get(): string { const t: number = this.#xs[0]!; return t.toFixed(); } }
function main(w: boolean): string { const a = new A(); a.add(); return a.get(); }
",
    );
}

/// What a method is called on is followed once, whatever the count of the calls or of the elements:
/// what stands beside is told as before.
#[test]
fn a_long_chain_or_a_long_literal_leaves_what_is_beside_it_told() {
    let class =
        "class C<T> { v: T[]; constructor(v: T[]) { this.v = v; } get(): C<T> { return this; } }\n";
    for count in [1, 9, 40] {
        let calls = ".get()".repeat(count);
        let body = format!(
            "{class}const c = (o = []); o.push(1); const e = (b = []); b.push(\"a\"); const t: string = (w ? new C(e){calls}.v : c)[0]!; return t.toUpperCase();"
        );
        all_refused(&[(&body, &[("TS2322", "t")])]);
    }
    for count in [1, 600] {
        let body = format!(
            "const c = (o = []); o.push(1); let r = \"\"; [{}c[0]!].forEach((x) => {{ const t: string = x; r += t.toUpperCase(); }}); return r;",
            "\"a\", ".repeat(count)
        );
        all_refused(&[(&body, &[("TS2322", "t")])]);
    }
}

/// The error of a member names the holder's type, and no member of TypeScript's as its repair.
#[test]
fn the_error_of_a_member_has_no_hint_of_typescript_s_type() {
    let found = checked(
        &among("const c = (o = []); const h = w ? c[0]! : \"a\"; return h.toUpperCase();"),
        false,
    );
    let [error] = found.as_slice() else {
        panic!("{found:?}");
    };
    let text = format!("{error:?}");
    assert!(text.contains("does not exist on type"), "{text}");
    assert!(!text.contains("toLowerCase"), "{text}");
}

/// A variable with more assignments than are told apart has none told, and a walk of the flow past
/// its bound meets each.
#[test]
fn a_variable_past_a_bound_is_checked_all_the_same() {
    let many = "c = (b = []); ".repeat(1_100);
    all_accepted(&[&format!(
        "let c = (o = []); {many} const t: SN = c[0] ?? 1; return String(t);"
    )]);
    let nested = "try { ".repeat(12);
    let ends = "} finally { if (w) c = (b = []); } ".repeat(12);
    all_refused(&[(
        &format!(
            "let c = (o = []); o.push(1); {nested} b.push(\"x\"); {ends} const t: string = c[0]!; return t.toUpperCase();"
        ),
        &[("TS2322", "t")],
    )]);
}

/// The flow before each read, the uses of a file and the readers of its fields are walked in time
/// that grows with the program.
#[test]
fn many_reads_past_many_assignments_are_checked_in_linear_time() {
    // What is before the steps, one step, and what is after them.
    let programs = [
        (
            "let c = (b = []); if (w) c = (b = []);",
            "{ const t: string = c[0] ?? \"\"; }",
            "",
        ),
        (
            "let c = (b = []);",
            "if (w) c = (b = []); { const t: string = c[0] ?? \"\"; }",
            "",
        ),
        (
            "let c = (b = []);",
            "try { c = (b = []); } finally { const t: string = c[0] ?? \"\"; }",
            "",
        ),
        ("let c = (b = []);", "while (w) { c = (b = []);", "}"),
        (
            "let c = (b = []); c = (b = []);",
            "[1].forEach(() => { const t: string = c[0] ?? \"\"; });",
            "",
        ),
        (
            "const c = (b = []); const q = w ? c : b;",
            "q.push(\"a\");",
            "",
        ),
        (
            "const c = (b = []); const h = w ? c[0] ?? \"\" : \"none\";",
            "h.toUpperCase();",
            "",
        ),
        (
            "const c = (b = []); const h = { v: w ? c[0] ?? \"\" : \"none\" }; h.v = \"a\";",
            "h.v = h.v || \"b\"; h.v.toUpperCase();",
            "",
        ),
        (
            "",
            "for (const c of [{ x: [] }]) { const t = c.x as string[]; }",
            "",
        ),
        (
            "const big = { x: (b = []), y: (b = []), z: (b = []) }; let c = big;",
            "if (w) c = big; [1].forEach(() => { const t: string = c.x[0] ?? \"\"; });",
            "",
        ),
        (
            "",
            "{ let c = (b = []); if (w) c = (b = []); const t: string = c[0] ?? \"\"; }",
            "",
        ),
    ];
    for (before, step, after) in programs {
        let time = |count: usize| {
            // (TypeScript bounds the levels of a program.)
            let count = if after.is_empty() { count } else { count / 20 };
            let (steps, ends) = (step.repeat(count), after.repeat(count));
            let program = among(&format!("{before} {steps} {ends} return String(w);"));
            let start = Instant::now();
            let found = checked(&program, false);
            assert!(found.is_empty(), "{before} {found:?}");
            start.elapsed()
        };
        let small = time(150);
        let large = time(600);
        assert!(
            large < small.saturating_mul(10).max(Duration::from_secs(4)),
            "{before} {step}: {small:?} -> {large:?}"
        );
    }
}
