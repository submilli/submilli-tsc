//! One literal held by a `const` that several places read (PRF-365, D-1871):
//! rows `array-invariance` (O-20), `writable-member-invariance` (O-21) and
//! `optional-member-width` (O-33) relate it as if the `const` were declared
//! with a type that serves every read, where one does. Each program runs: an
//! accepted one, which has no diagnostic in either mode, gives what Node gives
//! (script 1461 of the parity crate runs them); a refused one has its row's
//! error in `submilli` mode alone.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
// (A test's table of programs is its length.)
#![allow(clippy::too_many_lines)]

mod common;

use std::time::{Duration, Instant};

use common::rows::{accepted, checked, refused};

const ARRAY_INVARIANCE: &str = "array-invariance";
const INDEX_VARIANCE: &str = "index-variance";
const OPTIONAL_MEMBER_WIDTH: &str = "optional-member-width";
const WRITABLE_MEMBER_INVARIANCE: &str = "writable-member-invariance";
const READONLY_MEMBER_VIEW: &str = "readonly-member-view";

/// The row's programs: an optional member that the literal lacks, one that it
/// gives, and a typed array inside a literal; with several calls, a loop, a
/// closure and a call in a `try`.
#[test]
fn a_literal_given_to_several_calls_is_accepted() {
    for program in [
        // Twice.
        r#"type P = { limit: number; sort: string; token?: string };
function f(p: P): string { const t = p.token ?? "-"; p.token = `${t}x`; return t; }
function main(): string { const o = { limit: 5, sort: "t" }; return f(o) + f(o) + f(o); }
"#,
        // Optional member written.
        r#"type P = { limit: number; sort?: string };
function f(p: P): string { const t = p.sort ?? "-"; p.sort = undefined; return t; }
function main(): string { const o = { limit: 5, sort: "t" }; return f(o) + f(o); }
"#,
        // Nullable member.
        r#"type V = { v: string | null };
function f(p: V): string { const t = p.v ?? "-"; p.v = null; return t; }
function main(): string { const o = { v: "a" }; return f(o) + f(o); }
"#,
        // Typed array in a literal.
        r#"type Q = { fields: string[]; n?: number };
function f(q: Q): number { q.fields.push("zz"); return q.fields.length; }
function main(): string { const fs: ("a" | "b")[] = ["a"]; return `${f({ fields: fs })}${f({ fields: fs })}`; }
"#,
        // Typed array shorthand.
        r#"type Q = { fields: string[]; n?: number };
function f(q: Q): number { q.fields.push("zz"); return q.fields.length; }
function main(): string { const fields: ("a" | "b")[] = ["a"]; return `${f({ fields })}${f({ fields, n: 2 })}`; }
"#,
        // Typed array length.
        r#"function f(q: string[]): number { q.push("zz"); return q.length; }
function main(): string { const fs: ("a" | "b")[] = ["a"]; f(fs); f(fs); return `${fs.length}${fs.join("+")}`; }
"#,
        // Loop.
        r#"type P = { limit: number; token?: string };
function f(p: P): string { p.token = `${p.token ?? ""}x`; return p.token; }
function main(): string { const o = { limit: 5 }; let s = ""; for (let i = 0; i < 3; i++) { s += f(o); } return s; }
"#,
        // Closure.
        r#"type P = { limit: number; token?: string };
function f(p: P): string { p.token = `${p.token ?? ""}x`; return p.token; }
function main(): string { const o = { limit: 5 }; const g = () => f(o); return g() + g() + f(o); }
"#,
        // Try.
        r#"type P = { limit: number; token?: string };
function f(p: P): string { p.token = `${p.token ?? ""}x`; if (p.token === "xx") throw new Error("no"); return p.token; }
function main(): string { const o = { limit: 5 }; let s = f(o); try { s += f(o); } catch { s += "!"; } return s + f(o); }
"#,
        // Options by default.
        r#"type P = { limit: number; token?: string };
function f(p?: P): string { return p?.token ?? "-"; }
function main(): string { const o = { limit: 5 }; return f(o) + f(o) + f(); }
"#,
    ] {
        accepted(program);
    }
}

/// Two calls that write other types to one member, or that add another member
/// each: each keeps its error.
#[test]
fn calls_that_disagree_on_a_member_are_refused() {
    for (program, errors) in [
        // Two that disagree.
        (
            r#"type P = { limit: number; token?: string }; type Q = { limit: number; token?: number };
function f(p: P): void { p.token = "a"; } function g(q: Q): number { return (q.token ?? 1) + 1; }
function main(): string { const o = { limit: 5 }; f(o); return `${g(o)}`; }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Two that add another member each.
        (
            r#"type P = { x: number; a?: string }; type Q = { x: number; b?: number }; function f(p: P): void { p.a = "x"; } function g(q: Q): void { q.b = 2; }
function main(): string { const o = { x: 5 }; f(o); g(o); return "k"; }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Readonly reads string, other writes number.
        (
            r#"type R = { limit: number; readonly token?: string }; type W = { limit: number; token?: number };
function r(p: R): string { return (p.token ?? "-").toUpperCase(); }
function w(p: W): void { p.token = 1; }
function main(): string { const o = { limit: 5 }; w(o); return r(o); }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Nested array of literal members disagree.
        (
            r#"type P = { rows: { id: number; tag?: string }[] }; type Q = { rows: { id: number; tag?: number }[] };
function f(p: P): void { p.rows[0].tag = "a"; } function g(q: Q): string { return (q.rows[0].tag ?? 0).toFixed(); }
function main(): string { const o = { rows: [{ id: 1 }] }; f(o); return g(o); }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Nested merge unsound: the whole member replaced.
        (
            r#"type P = { o: { x: number; a?: string } }; type Q = { o: { x: number; a?: number } };
function f(p: P): void { p.o = { x: 1, a: "s" }; } function g(q: Q): number { return (q.o.a ?? 0) + 1; }
function main(): string { const o = { o: { x: 5 } }; f(o); return `${g(o)}`; }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Function member contravariant.
        (
            r#"type P = { n: number; cb?: (x: string) => void }; type Q = { n: number; cb?: (x: string | number) => void };
function f(p: P): void { p.cb = x => { x.toUpperCase(); }; } function g(q: Q): void { q.cb?.(1); }
function main(): string { const o = { n: 1 }; f(o); g(o); return "k"; }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Captured in class.
        (
            r#"type P = { k: number; t?: string }; class S { constructor(readonly p: P) {} set(): void { this.p.t = "s"; } }
function g(q: { k: number; t?: number }): string { return (q.t ?? 0).toFixed(); }
function main(): string { const o = { k: 1 }; const s = new S(o); s.set(); return g(o); }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Closure stores it then other.
        (
            r#"type P = { limit: number; token?: string }; const keep: P[] = [];
function f(p: P): void { keep.push(p); } function g(p: { limit: number; token?: number }): string { keep[0].token = "s"; return (p.token ?? 1).toFixed(); }
function main(): string { const o = { limit: 5 }; f(o); return g(o); }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
    ] {
        refused(program, &errors);
    }
    for program in [
        // Union parameter.
        r#"type P = { k: number; t?: string } | { z: string }; function f(p: P): string { return "k" in p ? (p.t ?? "-") : p.z; }
function main(): string { const o = { k: 1 }; return f(o) + f(o); }
"#,
        // Class agrees.
        r#"type P = { k: number; t?: string }; class S { constructor(readonly p: P) {} set(): string { this.p.t = "s"; return this.p.t; } }
function main(): string { const o = { k: 1 }; return new S(o).set() + new S(o).set() + o.k; }
"#,
    ] {
        accepted(program);
    }
}

/// What else reads the value has it at the type that the pin gives it.
#[test]
fn a_later_read_at_the_const_s_own_type_is_held_to_it() {
    for (program, errors) in [
        // Read after nullable.
        (
            r#"type V = { v: string | null };
function f(p: V): void { p.v = null; }
function main(): string { const o = { v: "a" }; f(o); return `${o.v.length}`; }
"#,
            vec![("TS2345", "o", WRITABLE_MEMBER_INVARIANCE)],
        ),
        // Typed array read again.
        (
            r#"function f(q: string[]): number { q.push("zz"); return q.length; }
function main(): string { const fs: ("a" | "b")[] = ["a"]; f(fs); f(fs); const x: "a" | "b" | undefined = fs[1]; return `${x}`; }
"#,
            vec![
                ("TS2345", "fs", ARRAY_INVARIANCE),
                ("TS2345", "fs", ARRAY_INVARIANCE),
            ],
        ),
        // Array map after wider.
        (
            r#"type K = "a" | "b"; const M: Record<K, string> = { a: "x", b: "yy" };
function add(p: { xs: string[] }): void { p.xs.push("zz"); }
function main(): string { const fs: K[] = ["a"]; add({ xs: fs }); add({ xs: fs }); return fs.map(k => M[k].length).join(); }
"#,
            vec![
                ("TS2322", "xs", ARRAY_INVARIANCE),
                ("TS2322", "xs", ARRAY_INVARIANCE),
            ],
        ),
        // Array forEach after wider.
        (
            r#"type K = "a" | "b"; const M: Record<K, string> = { a: "x", b: "yy" };
function add(p: { xs: string[] }): void { p.xs.push("zz"); }
function main(): string { const fs: K[] = ["a"]; add({ xs: fs }); add({ xs: fs }); let n = 0; fs.forEach(k => { n += M[k].length; }); return "" + n; }
"#,
            vec![
                ("TS2322", "xs", ARRAY_INVARIANCE),
                ("TS2322", "xs", ARRAY_INVARIANCE),
            ],
        ),
        // Array for of after wider.
        (
            r#"type K = "a" | "b"; const M: Record<K, string> = { a: "x", b: "yy" };
function add(p: { xs: string[] }): void { p.xs.push("zz"); }
function main(): string { const fs: K[] = ["a"]; add({ xs: fs }); let n = 0; for (const k of fs) n += M[k].length; return "" + n; }
"#,
            vec![("TS2322", "xs", ARRAY_INVARIANCE)],
        ),
        // Array pop after wider.
        (
            r#"type K = "a" | "b"; const M: Record<K, string> = { a: "x", b: "yy" };
function add(p: { xs: string[] }): void { p.xs.push("zz"); }
function main(): string { const fs: K[] = ["a"]; add({ xs: fs }); const k = fs.pop(); return k === undefined ? "" : "" + M[k].length; }
"#,
            vec![("TS2322", "xs", ARRAY_INVARIANCE)],
        ),
        // Array destructured after wider.
        (
            r#"type K = "a" | "b"; const M: Record<K, string> = { a: "x", b: "yy" };
function add(p: { xs: string[] }): void { p.xs.unshift("zz"); }
function main(): string { const fs: K[] = ["a"]; add({ xs: fs }); const [k] = fs; return "" + M[k].length; }
"#,
            vec![("TS2322", "xs", ARRAY_INVARIANCE)],
        ),
        // Array spread after wider.
        (
            r#"type K = "a" | "b"; const M: Record<K, string> = { a: "x", b: "yy" };
function add(p: { xs: string[] }): void { p.xs.unshift("zz"); }
function main(): string { const fs: K[] = ["a"]; add({ xs: fs }); const ks = [...fs]; return "" + M[ks[0]].length; }
"#,
            vec![("TS2322", "xs", ARRAY_INVARIANCE)],
        ),
        // Member alias of nested.
        (
            r#"type P = { a: { x: number; t?: string } }; function f(p: P): void { p.a.t = "s"; }
function g(q: { x: number; t?: number }): string { return (q.t ?? 0).toFixed(); }
function main(): string { const o = { a: { x: 1 } }; f(o); f(o); return g(o.a); }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o.a", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Index signature read.
        (
            r#"function f(r: Record<string, string | number>): void { r.a = "s"; }
function main(): string { const o = { a: 1 }; f(o); f(o); return o.a.toFixed(1); }
"#,
            vec![
                ("TS2345", "o", INDEX_VARIANCE),
                ("TS2345", "o", INDEX_VARIANCE),
            ],
        ),
        // Member written by an operator.
        (
            r#"type V = { v: string | null }; function f(p: V): void { p.v = null; }
function main(): string { const o = { v: "a" }; f(o); const s = (o.v += "b"); return s.toUpperCase() + f(o); }
"#,
            vec![
                ("TS2345", "o", WRITABLE_MEMBER_INVARIANCE),
                ("TS2345", "o", WRITABLE_MEMBER_INVARIANCE),
            ],
        ),
        // Tuple read at a literal index.
        (
            r#"function f(p: [number | string, string | number]): void { p[0] = "z"; p[1] = 5; }
function main(): string { const t: [number, string] = [1, "a"]; f(t); return t[0].toFixed(1); }
"#,
            vec![("TS2345", "t", ARRAY_INVARIANCE)],
        ),
        // Tuple in a literal, read at a literal index.
        (
            r#"function f(p: { t: [number | string, string | number] }): void { p.t[0] = "z"; }
function main(): string { const t: [number, string] = [1, "a"]; f({ t }); f({ t }); return t[0].toFixed(1); }
"#,
            vec![
                ("TS2322", "t", ARRAY_INVARIANCE),
                ("TS2322", "t", ARRAY_INVARIANCE),
            ],
        ),
        // Numbered member beside an index signature.
        (
            r#"type P = { 0: number | string; [k: number]: number | string }; function f(p: P): void { p[0] = "z"; }
function main(): string { const t: { 0: number; [k: number]: number | string } = { 0: 1 }; f(t); return t[0].toFixed(1); }
"#,
            vec![("TS2345", "t", WRITABLE_MEMBER_INVARIANCE)],
        ),
    ] {
        refused(program, &errors);
    }
    for program in [
        // Other member read.
        r#"type V = { v: string | null; n: number };
function f(p: V): void { p.v = null; p.n += 1; }
function main(): string { const o = { v: "a", n: 1 }; f(o); f(o); return `${o.n}`; }
"#,
        // Member written, never read.
        r#"type V = { v: string | null }; function f(p: V): string { const t = p.v ?? "-"; p.v = null; return t; }
function main(): string { const o = { v: "a" }; const s = f(o); o.v = "b"; return s + f(o) + f(o); }
"#,
        // Value tested.
        r#"type P = { x: number; t?: string }; function f(p: P): string { p.t = `${p.t ?? ""}x`; return p.t; }
function main(): string { const o = { x: 5 }; return f(o) + f(o) + ("t" in o) + (o === o); }
"#,
        // Tuple that no read disagrees on.
        r#"function f(p: [number | string, string]): string { p[0] = "z"; return p.join(); }
function main(): string { const t: [number, string] = [1, "a"]; return f(t) + f(t) + t[1].length; }
"#,
        // Array push own after wider.
        r#"type K = "a" | "b";
function add(p: { xs: string[] }): string { p.xs.push("zz"); return p.xs.join(); }
function main(): string { const fs: K[] = ["a"]; const a = add({ xs: fs }); fs.push("b"); return a + add({ xs: fs }); }
"#,
        // Array indexOf join after wider.
        r#"type K = "a" | "b";
function add(p: { xs: string[] }): string { p.xs.push("zz"); return p.xs.join(); }
function main(): string { const fs: K[] = ["a"]; const a = add({ xs: fs }); return a + fs.join() + fs.indexOf("a") + fs.includes("b"); }
"#,
        // Writes through a typed const.
        r#"type S = { limit: number; q?: string }; type P = { limit: number; q?: string; token?: string };
function f(p: P): string { return `${p.limit}${p.q ?? "-"}${p.token ?? "-"}`; }
function main(): string { const o: S = { limit: 5 }; o.q = "k"; const s = f(o); o.limit = 7; return s + f(o); }
"#,
    ] {
        accepted(program);
    }
}

/// An alias, a store and an export hold the object at the `const`'s own type, or at the
/// type written there.
#[test]
fn an_alias_and_a_store_hold_the_object_too() {
    for (program, errors) in [
        // Exported, and another module may read it.
        (
            r#"type V = { v: string | null }; function f(p: V): void { p.v = null; }
export const o = { v: "a" };
f(o); f(o);
"#,
            vec![
                ("TS2345", "o", WRITABLE_MEMBER_INVARIANCE),
                ("TS2345", "o", WRITABLE_MEMBER_INVARIANCE),
            ],
        ),
        // Exported by a list.
        (
            r#"type V = { v: string | null }; function f(p: V): void { p.v = null; }
const o = { v: "a" }; f(o); f(o);
export { o as q };
"#,
            vec![
                ("TS2345", "o", WRITABLE_MEMBER_INVARIANCE),
                ("TS2345", "o", WRITABLE_MEMBER_INVARIANCE),
            ],
        ),
        // Exported, at a type that has its own.
        (
            r#"type P = { limit: number; token?: string }; function f(p: P): void { p.token = "a"; }
export const o = { limit: 5 };
f(o); f(o);
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Alias of nullable.
        (
            r#"type V = { v: string | null };
function f(p: V): void { p.v = null; }
function main(): string { const o = { v: "a" }; const p = o; f(o); return `${p.v.length}`; }
"#,
            vec![("TS2345", "o", WRITABLE_MEMBER_INVARIANCE)],
        ),
        // Alias then other.
        (
            r#"type P = { limit: number; token?: string }; type Q = { limit: number; token?: number };
function f(p: P): void { p.token = "a"; } function g(q: Q): number { return (q.token ?? 1) + 1; }
function main(): string { const o = { limit: 5 }; f(o); const p = o; return `${g(p)}`; }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "p", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Store that disagrees.
        (
            r#"type P = { limit: number; token?: string }; type Q = { limit: number; token?: number };
function f(p: P): void { p.token = "a"; }
function main(): string { const o = { limit: 5 }; const h: { q: Q } = { q: { limit: 1 } }; h.q = o; f(o); return `${(h.q.token ?? 1) + 1}`; }
"#,
            vec![
                ("TS2322", "h.q", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Returned.
        (
            r#"type P = { limit: number; token?: string };
function f(p: P): void { p.token = "a"; }
function g(): { limit: number } { const o = { limit: 5 }; f(o); f(o); return o; }
function main(): string { return JSON.stringify(g()); }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Alias that lists less.
        (
            r#"type P = { x: number; t?: string }; function f(p: P): string { p.t = `${p.t ?? ""}x`; return p.t; }
function main(): string { const o = { x: 5 }; const p = o; return f(o) + f(p); }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "p", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Cast of an alias.
        (
            r#"type P = { x: number; t?: string }; type Q = { x: number; t?: number }; function f(p: P): void { p.t = "s"; }
function main(): string { const o = { x: 1 }; const p = o; const l = p as Q; f(o); return (l.t ?? 1).toFixed(1); }
"#,
            vec![("TS2345", "o", OPTIONAL_MEMBER_WIDTH)],
        ),
        // Keys cast by typeof.
        (
            r#"type P = { x: number; t?: string }; function f(p: P): void { p.t = "a"; }
function main(): string { const o = { x: 5 }; f(o); const ks = Object.keys(o) as (keyof typeof o)[]; return ks.map((k) => o[k].toFixed(1)).join(); }
"#,
            vec![("TS2345", "o", OPTIONAL_MEMBER_WIDTH)],
        ),
        // Generic identity.
        (
            r#"type V = { v: string | null };
function id<T>(x: T): T { return x; } function f(p: V): void { p.v = null; }
function main(): string { const o = { v: "a" }; const p = id(o); f(o); return `${p.v.length}`; }
"#,
            vec![("TS2345", "o", WRITABLE_MEMBER_INVARIANCE)],
        ),
        // Generic param.
        (
            r#"function f<T extends { k: number; t?: string }>(p: T): T { p.t = "s"; return p; }
function g(q: { k: number; t?: number }): string { return (q.t ?? 0).toFixed(); }
function main(): string { const o = { k: 1 }; const a = f(o); f(o); return g(o); }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
    ] {
        refused(program, &errors);
    }
    for program in [
        // Alias at the added member's type.
        r#"type P = { x: number; t?: string }; function f(p: P): string { p.t = `${p.t ?? ""}x`; return p.t; }
function main(): string { const o = { x: 5 }; const p: P = o; return f(o) + f(p) + f(o); }
"#,
        // A typed const holds it.
        r#"type P = { limit: number; token?: string };
function f(p: P): string { return p.token ?? "-"; }
function main(): string { const o = { limit: 5 }; const p: P = o; p.token = "k"; return f(o) + f(p); }
"#,
        // Pushed twice.
        r#"type P = { limit: number; token?: string };
function main(): string { const xs: P[] = []; const o = { limit: 5 }; xs.push(o); xs.push(o); xs[0].token = "a"; return JSON.stringify(xs); }
"#,
        // Shadowed by another variable.
        r#"type P = { limit: number; token?: string }; type Q = { limit: number; token?: number };
function f(p: P): string { return p.token ?? "-"; } function g(q: Q): string { return "" + (q.token ?? 1); }
function main(): string { const o = { limit: 5 }; let s = f(o); { const o = { limit: 6 }; s += g(o) + g(o); } return s + f(o); }
"#,
    ] {
        accepted(program);
    }
}

/// A write between two calls, of what no call may see, and of what each may.
#[test]
fn a_write_between_two_calls_is_of_the_type_they_see() {
    // Write between, hiding a member.
    refused(
        r#"type I = { x: number }; type J = { x: number; y?: string }; type P = { a: J };
function f(p: P): string { return (p.a.y ?? "-").toUpperCase(); }
function main(): string { const o = { a: { x: 1 } }; let s = f(o); const w = { x: 2, y: 3 }; const i: I = w; o.a = i; return s + f(o); }
"#,
        &[
            ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
        ],
    );
    // Write between, agreeing.
    accepted(
        r#"type P = { limit: number; token?: string };
function f(p: P): string { p.token = `${p.token ?? ""}x`; return p.token + p.limit; }
function main(): string { const o = { limit: 5 }; let s = f(o); o.limit = 6; return s + f(o); }
"#,
    );
}

/// A `let` that is assigned, and a parameter, hold another's value.
#[test]
fn a_let_and_a_parameter_keep_the_pin_s_type() {
    for (program, errors) in [
        // Let assigned.
        (
            r#"type P = { limit: number; token?: string };
function f(p: P): string { return p.token ?? "-"; }
function main(): string { const w = { limit: 1, token: 5 }; const n: { limit: number } = w; let o: { limit: number } = { limit: 5 }; let s = f(o); o = n; return s + f(o); }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Parameter.
        (
            r#"type P = { limit: number; token?: string };
function f(p: P): string { return (p.token ?? "-").toUpperCase(); }
function g(o: { limit: number }): string { return f(o) + f(o); }
function main(): string { const w = { limit: 1, token: 5 }; return g(w); }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
    ] {
        refused(program, &errors);
    }
}

/// A spread copies the members that a call may have added, whatever name or part
/// of the value it is of.
#[test]
fn a_spread_copies_what_a_call_may_write() {
    for (program, errors) in [
        // Spread copies what a call wrote.
        (
            r#"type P = { limit: number; token?: string }; type Q = { limit: number; token?: number };
function f(p: P): void { p.token = "a"; } function g(q: Q): string { return (q.token ?? 1).toFixed(1); }
function main(): string { const o = { limit: 5 }; f(o); return g({ ...o }); }
"#,
            vec![("TS2345", "o", OPTIONAL_MEMBER_WIDTH)],
        ),
        // Spread copy returned by a function.
        (
            r#"type P = { limit: number; token?: string }; type Q = { limit: number; token?: number };
function f(p: P): void { p.token = "a"; } function g(q: Q): string { return (q.token ?? 1).toFixed(1); }
function main(): string { const o = { limit: 5 }; const c = () => ({ ...o }); f(o); return g(c()); }
"#,
            vec![("TS2345", "o", OPTIONAL_MEMBER_WIDTH)],
        ),
        // Destructured.
        (
            r#"type P = { limit: number; token?: string }; type Q = { limit: number; token?: number };
function f(p: P): void { p.token = "a"; } function g(q: Q): string { return (q.token ?? 1).toFixed(1); }
function main(): string { const o = { limit: 5 }; f(o); const { ...r } = o; return g(r); }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "r", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Spread hides a member.
        (
            r#"type P = { limit: number; token?: string };
function f(p: P): string { return (p.token ?? "-").toUpperCase(); }
function main(): string { const w = { limit: 1, token: 5 }; const n: { limit: number } = w; const o = { ...n }; return f(o) + f(o); }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Array spread copy at the own type.
        (
            r#"type K = "a" | "b"; const M: Record<K, string> = { a: "x", b: "yy" }; function f(xs: string[]): string { xs.unshift("z"); return xs.join("+"); } function g(ks: K[]): string { return "" + M[ks[0]].length; }
function main(): string { const o: K[] = ["a"]; f(o); f(o); return g([...o]); }
"#,
            vec![
                ("TS2345", "o", ARRAY_INVARIANCE),
                ("TS2345", "o", ARRAY_INVARIANCE),
            ],
        ),
        // Array spread shares its elements.
        (
            r#"type P = { k: number; t?: string }; type Q = { k: number; t?: number }; function f(ps: P[]): void { ps[0].t = "s"; } function g(qs: Q[]): string { return (qs[0].t ?? 0).toFixed(); }
function main(): string { const o = [{ k: 1 }]; f([...o]); f([...o]); return g([...o]); }
"#,
            vec![
                ("TS2345", "[...o]", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "[...o]", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "[...o]", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Spread of a member.
        (
            r#"type P = { a: { x: number; t?: string } }; type Q = { x: number; t?: number }; function f(p: P): void { p.a.t = "s"; }
function g(q: Q): string { return (q.t ?? 0).toFixed(1); }
function main(): string { const o = { a: { x: 1 } }; f(o); return g({ ...o.a }); }
"#,
            vec![("TS2345", "o", OPTIONAL_MEMBER_WIDTH)],
        ),
        // Spread of an element.
        (
            r#"type P = { x: number; t?: string }; type Q = { x: number; t?: number }; function f(ps: P[]): void { ps[0]!.t = "s"; }
function g(q: Q): string { return (q.t ?? 0).toFixed(1); }
function main(): string { const rows = [{ x: 1 }]; f(rows); return g({ ...rows[0]! }); }
"#,
            vec![("TS2345", "rows", OPTIONAL_MEMBER_WIDTH)],
        ),
        // Spread of an alias.
        (
            r#"type P = { x: number; t?: string }; type Q = { x: number; t?: number }; function f(p: P): void { p.t = "s"; }
function g(q: Q): string { return (q.t ?? 0).toFixed(1); }
function main(): string { const o = { x: 1 }; const p = o; f(o); return g({ ...p }); }
"#,
            vec![("TS2345", "o", OPTIONAL_MEMBER_WIDTH)],
        ),
        // Spread of a function's result.
        (
            r#"type P = { x: number; t?: string }; type Q = { x: number; t?: number }; function f(p: P): void { p.t = "s"; }
function g(q: Q): string { return (q.t ?? 0).toFixed(1); }
function main(): string { const o = { x: 1 }; const h = () => o; f(o); return g({ ...h() }); }
"#,
            vec![("TS2345", "o", OPTIONAL_MEMBER_WIDTH)],
        ),
        // Spread of another const's part.
        (
            r#"type P = { x: number; t?: string }; type Q = { x: number; t?: number }; function f(p: P): void { p.t = "s"; }
function g(q: Q): string { return (q.t ?? 0).toFixed(1); }
function main(): string { const o = { x: 1 }; const w = { m: o }; f(o); return g({ ...w.m }); }
"#,
            vec![("TS2345", "o", OPTIONAL_MEMBER_WIDTH)],
        ),
        // Spread by a function that lists less.
        (
            r#"type P = { x: number; t?: string }; type Q = { x: number; t?: number }; function f(p: P): void { p.t = "s"; }
function g(q: Q): string { return (q.t ?? 0).toFixed(1); } function s(v: { x: number }): string { return g({ ...v }); }
function main(): string { const o = { x: 1 }; f(o); return s(o); }
"#,
            vec![("TS2345", "o", OPTIONAL_MEMBER_WIDTH)],
        ),
    ] {
        refused(program, &errors);
    }
    for program in [
        // Keys read.
        r#"type P = { limit: number; token?: string }; function f(p: P): void { p.token = "a"; }
function main(): string { const o = { limit: 5 }; f(o); f(o); return Object.keys(o).join() + ("token" in o); }
"#,
        // Array spread copy.
        r#"type K = "a" | "b"; function f(xs: string[]): string { xs.push("z"); return xs.join("+"); }
function main(): string { const o: K[] = ["a"]; return f(o) + f([...o]) + f([...o, "q"]) + f(o); }
"#,
        // Array spread shares its elements, agreeing.
        r#"type P = { k: number; t?: string }; function f(ps: P[]): string { const t = ps[0].t ?? "-"; ps[0].t = "s"; return t; }
function main(): string { const o = [{ k: 1 }]; return f([...o]) + f(o) + f([...o]); }
"#,
        // Spread copy that agrees.
        r#"type P = { limit: number; token?: string };
function f(p: P): string { p.token = `${p.token ?? ""}x`; return p.token; }
function main(): string { const o = { limit: 5 }; return f(o) + f({ ...o }) + f({ ...o, limit: 2 }) + f(o); }
"#,
        // Spread copy, overwritten.
        r#"type P = { limit: number; token?: string }; type Q = { limit: number; token?: number };
function f(p: P): void { p.token = "a"; } function g(q: Q): string { return (q.token ?? 1).toFixed(1); }
function main(): string { const o = { limit: 5 }; f(o); return g({ ...o, token: 2 }); }
"#,
        // Spread and a call.
        r#"type P = { limit: number; cursor?: string; t?: number }; function f(p: P): string { return p.limit + (p.cursor ?? "-"); }
function main(): string { const o = { limit: 5 }; let c = ""; let s = ""; for (let i = 0; i < 2; i++) { s += c.length === 0 ? f(o) : f({ ...o, cursor: c }); c = "x"; } return s; }
"#,
    ] {
        accepted(program);
    }
}

/// A declaration's pattern reads the members that it names.
#[test]
fn a_const_taken_apart_is_read_by_its_members() {
    for (program, errors) in [
        // Taken apart, a member that a call may write otherwise.
        (
            r#"type V = { v: string | null }; function f(p: V): void { p.v = null; }
function main(): string { const o = { v: "a" }; f(o); const { v } = o; return v.toUpperCase(); }
"#,
            vec![("TS2345", "o", WRITABLE_MEMBER_INVARIANCE)],
        ),
        // Taken apart with a rest.
        (
            r#"type P = { x: number; y: number; t?: string }; type Q = { y: number; t?: number }; function f(p: P): void { p.t = "s"; }
function g(q: Q): string { return (q.t ?? 0).toFixed(1); }
function main(): string { const o = { x: 1, y: 2 }; f(o); const { x, ...rest } = o; return x + g({ ...rest }); }
"#,
            vec![("TS2345", "o", OPTIONAL_MEMBER_WIDTH)],
        ),
    ] {
        refused(program, &errors);
    }
    // Taken apart.
    accepted(
        r#"type P = { x: number; y: string; t?: string }; function f(p: P): string { p.t = `${p.t ?? ""}x`; return p.t; }
function main(): string { const o = { x: 5, y: "k" }; const { x, y: z } = o; const s = f(o); const { "x": w } = o; return s + f(o) + x + z + w; }
"#,
    );
}

/// A view that is of several object types tells which the value is of, until a
/// write through another type.
#[test]
fn a_union_of_objects_does_not_take_a_joint_type_together() {
    for (program, errors) in [
        // Element of a normalized union.
        (
            r#"type Row = { a: number; b?: number }; function f(rs: Row[]): void { rs[1]!.b = undefined; }
function main(): string { const rows = [{ a: 1 }, { a: 2, b: 10 }]; const u = rows[1]!; if (u.b !== undefined) { f(rows); return u.b.toFixed(); } return "-"; }
"#,
            vec![("TS2345", "rows", WRITABLE_MEMBER_INVARIANCE)],
        ),
        // A parameter of several object types.
        (
            r#"type Row = { a: number; b?: number }; type U = { a: number; b?: undefined } | { a: number; b: number }; function f(r: Row): void { r.b = undefined; }
function g(u: U, k: () => void): string { if (u.b !== undefined) { k(); return u.b.toFixed(); } return "-"; }
function main(): string { const o = { a: 2, b: 10 }; return g(o, () => { f(o); }); }
"#,
            vec![("TS2345", "o", WRITABLE_MEMBER_INVARIANCE)],
        ),
        // Conditional's normalized members, narrowed, then written through.
        (
            r#"type Row = { a: number; b?: number }; function f(r: Row): void { r.b = undefined; }
function main(): string { const c = [1].length > 0; const o = c ? { a: 2, b: 10 } : { a: 1 }; if (o.b !== undefined) { f(o); return o.b.toFixed(); } return "-"; }
"#,
            vec![("TS2345", "o", WRITABLE_MEMBER_INVARIANCE)],
        ),
    ] {
        refused(program, &errors);
    }
    // Discriminated own type.
    accepted(
        r#"type A = { k: "a"; x: number } | { k: "b"; y: string }; function f(r: { k: "a" | "b"; x?: number; y?: string }): void { r.k = "b"; r.y = "s"; }
function main(): string { const c = [1].length > 0; const o: A = c ? { k: "a", x: 1 } : { k: "b", y: "q" }; f(o); f(o); return o.k; }
"#,
    );
}

/// A `const` in the literal of another is held as the reads of that one hold
/// the part.
#[test]
fn a_const_in_another_const_s_literal_is_held_as_that_one_s_reads_hold_it() {
    for (program, errors) in [
        // A const in a const's literal, read again.
        (
            r#"type Q = { fields: string[]; limit?: number };
function f(q: Q): string { q.fields.push("z"); return q.fields.join("+"); }
function main(): string { const fields: ("a" | "b")[] = ["a"]; const o = { fields }; const s = f(o) + f(o); const x: "a" | "b" | undefined = fields[1]; return s + x; }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // A const in a const's literal, read by the member.
        (
            r#"type Q = { fields: string[]; limit?: number };
function f(q: Q): string { q.fields.push("z"); return q.fields.join("+"); }
function main(): string { const fields: ("a" | "b")[] = ["a"]; const o = { fields }; const s = f(o) + f(o); const x: ("a" | "b")[] = o.fields; return s + x[1]; }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // A const in a const's literal, two that disagree.
        (
            r#"type Q = { i: { x: number; t?: string } }; type R = { i: { x: number; t?: number } };
function f(q: Q): void { q.i.t = "s"; } function g(q: R): string { return (q.i.t ?? 1).toFixed(0); }
function main(): string { const i = { x: 1 }; const a = { i }; const b = { i }; f(a); return g(b); }
"#,
            vec![
                ("TS2345", "a", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "b", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Arr of const elements by index disagree.
        (
            r#"type P = { k: number; t?: string }; function f(ps: P[]): string { ps[0].t = "s"; return "k"; } function g(q: { k: number; t?: number }): string { return (q.t ?? 0).toFixed(); }
function main(): string { const a = { k: 1 }; const xs = [a]; return f(xs) + g(a) + g(xs[0]); }
"#,
            vec![
                ("TS2345", "xs", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "a", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "xs[0]", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Outer replaced member.
        (
            r#"type O = { i: { k: number; t?: string } }; function f(o: O): void { o.i = { k: 3, t: "s" }; o.i.t = "u"; }
function g(q: { k: number; t?: number }): string { return (q.t ?? 0).toFixed(); }
function main(): string { const a = { k: 1 }; const o = { i: a }; f(o); f(o); return g(o.i); }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o.i", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
    ] {
        refused(program, &errors);
    }
    for program in [
        // A const in a const's literal.
        r#"type Q = { fields: string[]; limit?: number };
function f(q: Q): string { q.fields.push("z"); return q.fields.join("+"); }
function main(): string { const fields: ("a" | "b")[] = ["a"]; const o = { fields }; return f(o) + f(o); }
"#,
        // A const in two consts' literals.
        r#"type Q = { i: { x: number; t?: string } }; type R = { j: { x: number; t?: string }; n: number };
function f(q: Q): void { q.i.t = "s"; } function g(q: R): string { return q.j.t ?? "-"; }
function main(): string { const i = { x: 1 }; const a = { i }; const b = { j: i, n: 1 }; f(a); f(a); return g(b) + g(b); }
"#,
        // A member spread twice.
        r#"type Q = { fields: string[]; events: string[] };
function f(q: Q): string { q.fields.push("z"); return q.fields.join("+"); }
function main(): string { const fields: ("a" | "b")[] = ["a"]; const base = { fields, limit: 5 }; return f({ ...base, events: ["x"] }) + f({ ...base, events: [] }); }
"#,
        // Array of a const's.
        r#"type P = { limit: number; token?: string };
function f(ps: P[]): string { for (const p of ps) p.token = "k"; return `${ps.length}`; }
function main(): string { const o = { limit: 5 }; const xs = [o, o]; return f(xs) + f(xs) + JSON.stringify(o); }
"#,
        // Arr of const elements by index.
        r#"type P = { k: number; t?: string }; function f(ps: P[]): string { ps[0].t = "s"; ps.push({ k: 2, t: "q" }); return ps.map(p => p.t ?? "-").join(); }
function main(): string { const a = { k: 1 }; const xs = [a]; return f(xs) + f(xs) + a.k; }
"#,
        // Nested array of literal members.
        r#"type P = { rows: { id: number; tag?: string }[] }; function f(p: P): string { p.rows[0].tag = "a"; p.rows.push({ id: 2, tag: "q" }); return p.rows.map(r => r.tag ?? "-").join(); }
function main(): string { const o = { rows: [{ id: 1 }] }; return f(o) + f(o); }
"#,
    ] {
        accepted(program);
    }
}

/// A member that the program declares `readonly` is written through no call, at
/// any depth.
#[test]
fn what_the_const_declares_readonly_stays_so() {
    for (program, errors) in [
        // Readonly index, nothing else reads.
        (
            r#"const r: { readonly [k: string]: number } = {}; const w: { [k: string]: number } = r;
function main(): string { w.a = 1; return "k"; }
"#,
            vec![("TS2322", "w", READONLY_MEMBER_VIEW)],
        ),
        // Readonly member at an index, nothing else reads.
        (
            r#"const r: { readonly a: number } = { a: 1 }; const w: { [k: string]: number } = r;
function main(): string { w.a = 2; return "k"; }
"#,
            vec![("TS2322", "w", READONLY_MEMBER_VIEW)],
        ),
        // Readonly member nested.
        (
            r#"type S = { m: { readonly a: number } }; function f(p: { m: { a: number }; z?: string }): void { p.m.a = 3; }
function main(): string { const o: S = { m: { a: 1 } }; f(o); f(o); return "k"; }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Readonly member of an array's elements.
        (
            r#"type S = { readonly a: number }; function f(p: { a: number; z?: string }[]): void { p[0].a = 3; }
function main(): string { const o: S[] = [{ a: 1 }]; f(o); f(o); return "k"; }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
    ] {
        refused(program, &errors);
    }
    for program in [
        // Readonly member nested, kept.
        r#"type S = { m: { readonly a: number } }; function f(p: { m: { readonly a: number }; z?: string }): number { return p.m.a; }
function main(): string { const o: S = { m: { a: 1 } }; return "" + f(o) + f(o); }
"#,
        // Readonly array nested.
        r#"type S = { m: { readonly xs: readonly number[]; k: number } }; function f(p: { m: { readonly xs: readonly number[]; k: number; j?: number }; z?: string }): number { return p.m.k; }
function main(): string { const o: S = { m: { xs: [1], k: 2 } }; return "" + f(o) + f(o); }
"#,
        // Regexp member.
        r#"function f(p: { r: RegExp; z?: string }): string { return "" + p.r.test("a"); }
function main(): string { const o = { r: /a/ }; return f(o) + f(o); }
"#,
    ] {
        accepted(program);
    }
}

/// A mutable index signature, and an empty object at a record, are related so
/// too.
#[test]
fn a_record_of_a_const_is_related_at_what_its_reads_agree_on() {
    // Record read at its own type.
    refused(
        r#"function f(r: Record<string, number | string>): void { r.a = "s"; }
function main(): string { const r: Record<string, number> = { a: 1 }; f(r); f(r); return (r.a ?? 0).toFixed(1); }
"#,
        &[
            ("TS2345", "r", INDEX_VARIANCE),
            ("TS2345", "r", INDEX_VARIANCE),
        ],
    );
    for program in [
        // Record given to two.
        r#"function f(r: Record<string, number | string>): string { r.z = "s"; return Object.keys(r).join(); }
function main(): string { const r: Record<string, number> = { a: 1 }; return f(r) + f(r); }
"#,
        // Empty object at a record.
        r#"function keys(r: Record<string, unknown>): string { return Object.keys(r).join(); }
function main(): string { const env = {}; return "k" + keys(env) + keys(env); }
"#,
    ] {
        accepted(program);
    }
}

/// A place whose type names a type parameter of a function, or of a class,
/// within the `const`'s scope is of another type at each call.
#[test]
fn a_place_of_a_type_parameter_s_type_gives_no_joint_type() {
    for (program, errors) in [
        // Closure in a context's generic signature, two calls.
        (
            r#"type T1 = <T>(x: T, y: (p: { n: number; t?: T }) => string) => string;
function main(): string { const o = { n: 1 }; const g: T1 = (x, y) => y(o) + y(o); const a = g("s", (p) => { p.t = "s"; return "a"; }); return a + g(1, (p) => ((p.t ?? 0) + 1).toFixed()); }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Generic class method.
        (
            r#"const o = { n: 1 };
class C<T> { constructor(readonly x: T) {} g(y: (p: { n: number; t?: T }) => string): string { return y(o) + y(o); } }
function main(): string { const a = new C("s").g((p) => { p.t = "s"; return "a"; }); return a + new C(1).g((p) => ((p.t ?? 0) + 1).toFixed()); }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
    ] {
        refused(program, &errors);
    }
}

/// The time `submilli` mode takes to check `source`, which it accepts.
fn timed(source: &str) -> Duration {
    let started = Instant::now();
    let found = checked(source, false);
    let elapsed = started.elapsed();
    let end = source.floor_char_boundary(200);
    assert!(found.is_empty(), "{}: {found:?}", &source[..end]);
    elapsed
}

/// The texts that `part` gives for each of `count` numbers, one after the other.
fn each(count: usize, part: impl Fn(usize) -> String) -> String {
    (0..count).map(part).collect()
}

/// The reads of a `const` are told once, whatever asks: many calls of one, many
/// of two calls each, many members, and many places of one literal.
#[test]
fn many_reads_of_a_const_are_told_in_linear_time() {
    const HEAD: &str = r#"type P = { limit: number; token?: string };
function f(p: P): void { p.token = "s"; }
"#;
    let calls = |count: usize| {
        let body = "f(o);
"
        .repeat(count);
        format!(
            "{HEAD}function g(): void {{ const o = {{ limit: 5 }};
{body}}}"
        )
    };
    let consts = |count: usize| {
        let body = each(count, |at| {
            format!(
                "const o{at} = {{ limit: 5 }}; f(o{at}); f(o{at});
"
            )
        });
        format!(
            "{HEAD}function g(): void {{
{body}}}"
        )
    };
    let members = |count: usize| {
        let places = each(count, |at| format!("m{at}: number; "));
        let written = each(count, |at| format!("m{at}: 1, "));
        format!(
            "function f(p: {{ {places} t?: string }}): void {{}}
function g(): void {{ const o = {{ {written} }}; f(o); f(o); }}"
        )
    };
    let places = |count: usize| {
        let elements = "o, ".repeat(count);
        format!(
            "function f(p: {{ k: number; t?: string }}[]): void {{}}
function g(): void {{ const o = {{ k: 1 }}; f([{elements}]); f([o]); }}"
        )
    };
    let forms: [(&str, &dyn Fn(usize) -> String); 4] = [
        ("calls", &calls),
        ("consts", &consts),
        ("members", &members),
        ("places", &places),
    ];
    for (form, program) in forms {
        let small = timed(&program(200)).max(Duration::from_millis(5));
        let large = timed(&program(800));
        // (Four times the program: at a square's growth, sixteen times.)
        assert!(large < small * 10, "{form}: {small:?} then {large:?}");
    }
}

/// A `const` of more reads, or of more views, than the search takes keeps the
/// pin's type, and so do those in literals too deep: each site has its error, and
/// the check ends.
#[test]
fn past_its_limits_a_const_keeps_the_pin_s_type() {
    let sites = |source: &str| {
        let found = checked(source, false);
        assert!(
            found
                .iter()
                .all(|error| error.rule == Some(OPTIONAL_MEMBER_WIDTH))
        );
        found.len()
    };
    let calls = "f(o);
"
    .repeat(1100);
    let many = format!(
        "function f(p: {{ limit: number; token?: string }}): void {{}}
function g(): void {{ const o = {{ limit: 5 }};
{calls}}}"
    );
    assert_eq!(sites(&many), 1100);
    // (Each of another type, though one type would serve them all.)
    let views = |count: usize| {
        let calls = each(count, |at| {
            let members = each(6, |bit| {
                let readonly = if (at >> bit) & 1 == 1 {
                    "readonly "
                } else {
                    ""
                };
                format!("{readonly}m{bit}: number; ")
            });
            format!("((p: {{ {members} token?: string }}) => {{}})(o);\n")
        });
        format!(
            "function g(): void {{ const o = {{ m0: 0, m1: 1, m2: 2, m3: 3, m4: 4, m5: 5 }};\n{calls} }}"
        )
    };
    assert_eq!(sites(&views(30)), 0);
    assert_eq!(sites(&views(40)), 40);
    let wrap = |count: usize, inner: &str| {
        format!("{}{inner}{}", "{ m: ".repeat(count), " }".repeat(count))
    };
    let nested = |count: usize| {
        let place = wrap(count, "{ k: number; t?: string }");
        let held = wrap(count, "{ k: 1 }");
        format!(
            "function f(p: {place}): void {{}}
function g(): void {{ const o = {held}; f(o); f(o); }}"
        )
    };
    assert_eq!(sites(&nested(60)), 0);
    let read = |count: usize| {
        let deep = wrap(count, "o");
        format!(
            "function f(p: {{ k: number; t?: string }}): void {{}}\nfunction h(p: unknown): void {{}}\nfunction g(): void {{ const o = {{ k: 1 }}; f(o); f(o); h({deep}); }}"
        )
    };
    assert_eq!(sites(&read(8)), 0);
    assert_eq!(sites(&read(60)), 2);
}

/// `const`s that each hold the one before in a literal, below brackets and through
/// `through` (`#` is that one's member), the last given to a call first; each also
/// holds the one after it where `cycle`.
fn chain(count: usize, brackets: usize, through: &str, cycle: bool) -> String {
    let (open, close) = ("[".repeat(brackets), "]".repeat(brackets));
    let part = |at: usize| format!("{open}{}{close}", through.replace('#', &format!("o{at}.k")));
    let consts = each(count, |at| {
        let before = part(at.saturating_sub(1));
        let before = if at == 0 { "1" } else { &before };
        let after = if cycle && at + 1 < count {
            part(at + 1)
        } else {
            "1".to_string()
        };
        format!("const o{at}: N = {{ m: {before}, n: {after}, k: 1 }};\n")
    });
    let calls = each(count, |at| {
        let at = count - 1 - at;
        format!("f(o{at}); f(o{at});\n")
    });
    format!(
        "type N = {{ m: unknown; n: unknown; k: number }};
function f(p: {{ m: unknown; n: unknown; k: number; t?: string }}): void {{}}
function id<T>(x: T): T {{ return x; }}
function g(): void {{
{consts}{calls}}}"
    )
}

/// An `unknown` place tells nothing of a literal given to it, nor of a value in that;
/// a type parameter's place gives the literal its own type.
#[test]
fn a_literal_around_it_given_to_unknown_reads_nothing() {
    for program in [
        // Optional unknown.
        r#"type P = { x: number; t?: string }; function f(p: P): string { p.t = `${p.t ?? ""}s`; return p.t; } function u(x?: unknown, ...r: unknown[]): string { return typeof x; }
function main(): string { const o = { x: 1 }; return f(o) + u({ m: o }, { m: o }) + f(o); }
"#,
        // Json around a literal.
        r#"type P = { x: number; t?: string }; function f(p: P): string { p.t = `${p.t ?? ""}s`; return p.t; }
function main(): string { const o = { x: 1 }; return f(o) + JSON.stringify({ body: o }) + f(o); }
"#,
        // Record of unknown around.
        r#"type P = { x: number; t?: string }; function f(p: P): string { p.t = `${p.t ?? ""}s`; return p.t; } function u(x: { [k: string]: unknown }): string { return typeof x; }
function main(): string { const o = { x: 1 }; return f(o) + u({ m: o }) + f(o); }
"#,
    ] {
        accepted(program);
    }
    refused(
        r#"type P = { x: number; t?: string }; type Q = { x: number; t?: number }; function f(p: P): void { p.t = "s"; } function id<T>(x: T): T { return x; }
function g(q: Q): string { return (q.t ?? 0).toFixed(1); }
function main(): string { const o = { x: 1 }; f(o); const r = id({ m: o }); return g({ ...r.m }); }
"#,
        &[("TS2345", "o", OPTIONAL_MEMBER_WIDTH)],
    );
}

/// A pattern of several names of a union's member keeps them together: a test of one
/// narrows the others.
#[test]
fn a_union_taken_apart_by_several_names_is_read_whole() {
    // Taken apart, one of a union.
    accepted(
        r#"type R = { ok: boolean; v: string | undefined }; type D = { ok: true; v: string } | { ok: false; v: undefined };
function f(r: R): string { return r.v ?? "-"; }
function main(): string { const c = [1].length > 0; const o: D = c ? { ok: true, v: "x" } : { ok: false, v: undefined }; const { ok } = o; return `${ok}${f(o)}${f(o)}`; }
"#,
    );
    // Taken apart, several of a union.
    refused(
        r#"type R = { ok: boolean; v: string | undefined }; type D = { ok: true; v: string } | { ok: false; v: undefined };
function f(r: R): void { r.v = undefined; }
function main(): string { const c = [1].length > 0; const o: D = c ? { ok: true, v: "x" } : { ok: false, v: undefined }; f(o); f(o); const { ok, v } = o; return ok ? v.toUpperCase() : "-"; }
"#,
        &[
            ("TS2345", "o", WRITABLE_MEMBER_INVARIANCE),
            ("TS2345", "o", WRITABLE_MEMBER_INVARIANCE),
        ],
    );
}

/// A library's parameter that is declared as any object tells nothing of the value; one
/// that is so in this call alone may keep the value, or return it.
#[test]
fn a_library_call_that_keeps_or_returns_the_value_holds_it() {
    // Keys read, bang.
    accepted(
        r#"type P = { x: number; token?: string };
function f(p: P): number { p.token = "a"; return Object.keys(p).length; }
function main(): string { const o = { x: 1 }; return `${Object.keys(o).length}${f(o!)}${Object.keys(o).length}${f((o)!)}`; }
"#,
    );
    // Assigned to an empty object.
    refused(
        r#"type P = { token?: string }; type Q = { token?: number };
function f(p: P): void { p.token = "a"; }
function g(q: Q): string { return (q.token ?? 1).toFixed(1); }
function main(): string { const e = {}; f(e); return g({ ...Object.assign({}, e) }); }
"#,
        &[("TS2345", "e", OPTIONAL_MEMBER_WIDTH)],
    );
    // Pushed into an array of any object.
    refused(
        r#"type P = { x: number; token?: string }; type Q = { token?: number };
function f(p: P): void { p.token = "a"; }
function g(q: Q): string { return (q.token ?? 1).toFixed(1); }
function main(): string { const o = { x: 1 }; const xs: object[] = []; xs.push(o); f(o); return g({ ...xs[0]! }); }
"#,
        &[("TS2345", "o", OPTIONAL_MEMBER_WIDTH)],
    );
}

/// Each of a chain of `const`s has its type, whichever is asked first and whatever
/// holds the one before. (`src/joint_types_stack_tests.rs` has their stack.)
#[test]
fn a_chain_of_consts_is_told_whatever_is_asked_first() {
    for through in ["[#]", "id([#])", "[#] as const", "[#].slice()"] {
        accepted(&chain(6, 20, through, false));
    }
}

/// `const`s that hold each other are read before they are made, an error of
/// TypeScript's.
#[test]
fn consts_that_hold_each_other_have_the_pin_s_errors() {
    for (count, brackets) in [(5, 0), (50, 20)] {
        let program = chain(count, brackets, "#", true);
        let found = checked(&program, false);
        assert!(
            (0..count - 1).all(|at| {
                let read = format!("n: {}o{}.k", "[".repeat(brackets), at + 1);
                let start = program.find(&read).unwrap() + 3 + brackets;
                found.iter().any(|error| {
                    error.code.to_string() == "TS2448" && error.span.start as usize == start
                })
            }),
            "{count}"
        );
    }
}

/// A `const` of a condition that has a literal on each way out (PRF-367): it is held
/// as one of a literal is.
#[test]
fn a_literal_on_each_branch_is_accepted() {
    const P: &str = r#"type P = { limit: number; token?: string; sort?: string | null };
function f(p: P): string { const t = `${p.limit}${p.token ?? "-"}${p.sort ?? "-"}`; p.token = "x"; p.sort = null; return t; }
"#;
    for body in [
        // Given to one call.
        r"const o = more ? { limit: 5, token: t } : { limit: 5 }; return f(o);",
        // To several, in a loop, a closure.
        r"const o = more ? { limit: 5, token: t } : { limit: 5 }; return f(o) + f(o);",
        r#"const o = more ? { limit: 5, token: t } : { limit: 5 }; let s = ""; for (let i = 0; i < 2; i++) { s += f(o); } return s;"#,
        r"const o = more ? { limit: 5, token: t } : { limit: 5 }; const g = () => f(o); return g() + g();",
        // A branch of a branch, one of a parenthesis.
        r#"const o = more ? { limit: 5, token: t } : t === "" ? { limit: 5 } : ({ limit: 6, sort: "a" }); return f(o) + f(o);"#,
        // Beside a read of a member that each has.
        r"const o = more ? { limit: 5, token: t } : { limit: 6 }; return f(o) + f(o) + o.limit.toFixed(1);",
        // Neither has the member; each has another.
        r"const o = more ? { limit: 5 } : { limit: 6 }; return f(o) + f(o);",
        r#"const o = more ? { limit: 5, token: t } : { limit: 6, sort: "a" }; return f(o) + f(o);"#,
        // A spread of it, and a member of another literal.
        r"const o = more ? { limit: 5, token: t } : { limit: 6 }; return f({ ...o }) + f({ ...o });",
    ] {
        accepted(&format!(
            "{P}function main(more: boolean, t: string): string {{ {body} }}\n"
        ));
    }
    // An array on each.
    accepted(
        r#"function f(xs: (string | number)[]): number { return xs.push("s"); }
function main(more: boolean): string { const o = more ? [1, 2] : [3]; return `${f(o)}${f(o)}`; }
"#,
    );
}

/// The neighbours of [`a_literal_on_each_branch_is_accepted`]: another place holds the
/// value at a type that a write through the call's breaks.
#[test]
fn a_literal_on_each_branch_that_another_place_holds_is_refused() {
    for (program, errors) in [
        // Two calls that disagree.
        (
            r#"type P = { limit: number; token?: string }; type Q = { limit: number; token?: number };
function f(p: P): void { p.token = "a"; } function g(q: Q): number { return (q.token ?? 1) + 1; }
function main(more: boolean): string { const o = more ? { limit: 5 } : { limit: 6 }; f(o); return `${g(o)}`; }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // An alias that is read.
        (
            r#"type P = { v: string | null }; function f(p: P): void { p.v = null; }
function main(more: boolean): string { const o = more ? { v: "a" } : { v: "b" }; let w = o; f(o); return w.v.toUpperCase(); }
"#,
            vec![("TS2345", "o", WRITABLE_MEMBER_INVARIANCE)],
        ),
        // A member that is read after.
        (
            r#"type P = { v: string | null }; function f(p: P): void { p.v = null; }
function main(more: boolean): string { const o = more ? { v: "a" } : { v: "b" }; f(o); return o.v.toUpperCase(); }
"#,
            vec![("TS2345", "o", WRITABLE_MEMBER_INVARIANCE)],
        ),
        // A branch that another place holds.
        (
            r#"type P = { v: string | null }; function f(p: P): void { p.v = null; }
function main(more: boolean, k: { v: string }): string { const o = more ? { v: "a" } : k; f(o); return k.v.toUpperCase(); }
"#,
            vec![("TS2345", "o", WRITABLE_MEMBER_INVARIANCE)],
        ),
        // A `let`.
        (
            r#"type P = { v: string | null }; function f(p: P): void { p.v = null; }
function main(more: boolean): string { let o = more ? { v: "a" } : { v: "b" }; f(o); return o.v.toUpperCase(); }
"#,
            vec![("TS2345", "o", WRITABLE_MEMBER_INVARIANCE)],
        ),
    ] {
        refused(program, &errors);
    }
}

/// A call that only reads the literal (PRF-367) asks no more of its type than a read
/// does, and lets the other calls have theirs; one that may read what another call
/// writes at another type keeps the error.
#[test]
fn a_call_that_only_reads_leaves_the_others_their_type() {
    accepted(
        r#"type P = { limit: number; token?: string };
function show(r: Record<string, unknown>): string { return Object.keys(r).join(","); }
function look(r: { limit: number | null; token?: string }): string { return `${r.limit}${r.token ?? "-"}`; }
function g(p: P): string { p.token = "a"; return p.token; }
function main(): string { const o = { limit: 5 }; return show(o) + g(o) + look(o) + show(o) + o.limit.toFixed(1); }
"#,
    );
    // One that only reads tells the type that the others are of, where the literal's
    // does not.
    accepted(
        r"function f(p: { b?: { x: number | null }; c: number | null }): void { p.b?.x; }
function g(p: { readonly b?: { x: number | null } }): void { if (p.b) { p.b.x = null; } }
function main(more: boolean): void { const o = more ? { b: { x: null }, c: 1 } : { b: { x: 5 }, c: 2 }; g(o); f(o); }
",
    );
    // An empty array, which another call may write (I-3538).
    let empty = r#"function put(p: { readonly a?: (number | string)[] }): void { p.a?.push("w"); }
function sum(p: { a?: number[]; b?: number | string }): number { return p.a?.length ?? 0; }
function show(r: Record<string, unknown>): string { return Object.keys(r).join(","); }
"#;
    accepted(&format!(
        "{empty}function main(): void {{ const o = {{ a: [], b: 1 }}; sum(o); show(o); sum(o); }}\n"
    ));
    refused(
        &format!(
            "{empty}function main(): void {{ const o = {{ a: [], b: 1 }}; put(o); sum(o); }}\n"
        ),
        &[("TS2345", "o", ARRAY_INVARIANCE)],
    );
    refused(
        r#"type P = { limit: number; token?: string };
function sum(r: Record<string, number>): number { let n = 0; for (const k in r) { n += r[k] ?? 0; } return n; }
function g(p: P): void { p.token = "a"; }
function main(): string { const o = { limit: 5 }; g(o); return `${sum(o)}`; }
"#,
        &[("TS2345", "o", OPTIONAL_MEMBER_WIDTH)],
    );
}

/// A copy of a `const` that a call writes through an index signature (I-3539,
/// D-1969): the members that it has hold what the signature gives.
#[test]
fn a_copy_of_a_const_that_an_index_signature_writes_has_what_that_wrote() {
    const HEAD: &str = r#"function put(p: Record<string, string | number>): void { p.a = "s"; }
function putn(p: Record<string, number>): void { p.a = 3; }
function read(p: { readonly a: number }): string { return p.a.toFixed(1); }
function both(p: { readonly a: number | string }): string { return `${p.a}`; }
function held(p: { a: number | string }): void { p.a = "t"; }
function put2(p: { readonly b: Record<string, string | number> }): void { p.b.a = "s"; }
function sum(p: Record<string, number>): number { let t = 0; for (const k in p) { t += p[k]!; } return t; }
"#;
    for body in [
        "const o = { a: 1 }; put(o); return read({ ...o });",
        "const o = { a: 1 }; const s = read({ ...o }); put(o); return s;",
        "const o = { a: 1 }; put(o); const c = { ...o }; return read(c);",
        "const o = { a: 1 }; put(o); const c = { ...o }; return c.a.toFixed(1);",
        "const o = { a: 1 }; put(o); const c = { ...o }; const d = { ...c }; return read(d);",
        "const o = { a: 1, b: 2 }; put(o); return `${sum({ ...o })}`;",
        "const o = { b: { a: 1 } }; put2(o); return read({ ...o.b });",
        "const o = { b: { a: 1 } }; put(o.b); return read({ ...o.b });",
    ] {
        let program = format!("{HEAD}function main(): string {{ {body} }}\n");
        assert!(checked(&program, true).is_empty(), "pin: {body}");
        let found = checked(&program, false);
        assert!(!found.is_empty(), "{body}");
        for error in &found {
            assert!(
                matches!(
                    error.rule,
                    Some("index-variance" | "writable-member-invariance")
                ),
                "{body}: {found:?}"
            );
        }
    }
    for body in [
        "const o = { a: 1 }; putn(o); return read({ ...o });",
        "const o = { a: 1 }; put(o); return both({ ...o });",
        "const o = { a: 1 }; put(o); held({ ...o }); return both({ ...o });",
        "const o = { a: 1 }; put(o); const c = { ...o }; return both(c);",
        "const o = { a: 1 }; put(o); const c = { ...o }; held(c); return both(c);",
        "const o = { a: 1 }; putn(o); return read({ ...o }) + `${sum({ ...o })}`;",
        "const o = { a: 1 }; put(o); return read({ ...o, a: 2 });",
        "const o = { b: { a: 1 } }; putn(o.b); return read({ ...o.b });",
        "const o = { a: 1 }; putn(o); const c = { ...o }; putn(c); return read(c) + read(o);",
    ] {
        accepted(&format!("{HEAD}function main(): string {{ {body} }}\n"));
    }
}

/// A copy of a part that a call has replaced by an object without a member (D-1969).
#[test]
fn a_copy_of_a_part_that_was_replaced_has_the_members_that_its_place_lists() {
    const HEAD: &str = r"function less(p: { a: { x: number } }): void { p.a = { x: 2 }; }
function more(p: { a: { x: number; y: number } }): void { p.a = { x: 2, y: 3 }; }
function read(p: { readonly x: number; readonly y: number }): string { return p.y.toFixed(1); }
";
    let lost = format!(
        "{HEAD}function main(): string {{ const o = {{ a: {{ x: 1, y: 2 }} }}; less(o); return read({{ ...o.a }}); }}\n"
    );
    assert!(checked(&lost, true).is_empty());
    assert!(!checked(&lost, false).is_empty());
    accepted(&format!(
        "{HEAD}function main(): string {{ const o = {{ a: {{ x: 1, y: 2 }} }}; more(o); return read({{ ...o.a }}); }}\n"
    ));
}
