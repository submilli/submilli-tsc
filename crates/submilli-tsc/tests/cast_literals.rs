//! A cast of a literal, held at its site alone (PRF-368, D-1882 to D-1884):
//! rows `array-invariance` (O-20), `writable-member-invariance` (O-21),
//! `optional-member-width` (O-33) and `index-variance` (O-47) relate what the cast
//! is of, where the type it names tells it. Each program runs: an accepted one,
//! which has no diagnostic in either mode, gives what Node gives (script 1478 of
//! the parity crate runs them); a refused one has its row's error in `submilli`
//! mode alone.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
// (A test's table of programs is its length.)
#![allow(clippy::too_many_lines)]

mod common;

use std::time::{Duration, Instant};

use common::rows::{accepted, checked, refused};

const ARRAY_INVARIANCE: &str = "array-invariance";
const INDEX_VARIANCE: &str = "index-variance";
const OPTIONAL_MEMBER_WIDTH: &str = "optional-member-width";
const READONLY_MEMBER_VIEW: &str = "readonly-member-view";
const THIS_OUTSIDE_CLASS: &str = "this-outside-class";
const WRITABLE_MEMBER_INVARIANCE: &str = "writable-member-invariance";

/// The rows' programs: a cast of an array literal in an object literal, by itself, on a
/// conditional's ways, empty, of numbers, written `<T>` or twice.
#[test]
fn a_cast_of_a_literal_is_held_at_its_site_alone() {
    for program in [
        // Issue.
        r#"type K = "a" | "b";
function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
function main(): string { return f({ fs: ["a"] as K[] }); }
"#,
        // Direct.
        r#"type K = "a" | "b";
function f(fs: string[]): string { fs.push("z"); return fs.join(); }
function main(): string { return f(["a"] as K[]); }
"#,
        // Conditional.
        r#"type K = "a" | "b";
function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
function g(w: boolean): string { return f({ fs: w ? (["a"] as K[]) : [] }); }
function main(): string { return g(true) + g(false); }
"#,
        // Conditional in.
        r#"type K = "a" | "b";
function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
function g(w: boolean): string { return f({ fs: (w ? ["a"] : []) as K[] }); }
function main(): string { return g(true) + g(false); }
"#,
        // Empty.
        r#"type K = "a" | "b";
function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
function main(): string { return f({ fs: [] as K[] }); }
"#,
        // Numbers.
        r#"function f(p: { fs: (number | string)[] }): string { p.fs.push("z"); return p.fs.join(); }
function main(): string { return f({ fs: [1, 2] as number[] }); }
"#,
        // Angle.
        r#"type K = "a" | "b";
function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
function main(): string { return f({ fs: <K[]>["a"] }); }
"#,
        // Twice.
        r#"type K = "a" | "b";
function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
function main(): string { return f({ fs: ["a"] as K[] as K[] }); }
"#,
        // Satisfies.
        r#"type K = "a" | "b";
function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
function main(): string { return f({ fs: (["a"] satisfies K[]) as K[] }); }
"#,
        // Undefined way.
        r#"type T = { v: "a" | "b" };
function f(p?: { v: string }): string { if (p === undefined) { return "-"; } p.v += "z"; return p.v; }
function g(w: boolean): string { return f(w ? ({ v: "a" } as T) : undefined); }
function main(): string { return g(true) + g(false); }
"#,
        // Generic empty.
        r"function mk<T>(x: T): (T | null)[] { const r: (T | null)[] = [x] as T[]; r.push(null); return r; }
function main(): string { return `${mk(1).length}`; }
",
        // Spread.
        r#"type K = "a" | "b";
function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
function main(): string { return f({ fs: [...(["a"] as K[]), "b"] }); }
"#,
        // Array of casts.
        r#"type T = { v: "a" | "b" };
function f(ts: { v: string }[]): string { for (const t of ts) { t.v += "z"; } return ts.map((t) => t.v).join(); }
function main(): string { return f([{ v: "a" } as T, { v: "b" } as T]); }
"#,
        // Weak.
        r#"type T = { w: string[]; v?: string };
function f(p: Record<string, { v?: string }>): string { p.k = { v: "z" }; return Object.keys(p).join(); }
function mk() { return { h: { w: ["a"] } as T }; }
function main(): string { const o = { h: { w: ["a"] } as T }; return f(mk()) + f(o) + f(o); }
"#,
    ] {
        accepted(program);
    }
}

/// An object literal: a member of a wider type, one that it lacks, a record, a
/// tuple, a generic type, a member of a union, a function and a part at a depth.
#[test]
fn a_cast_of_an_object_literal_is_related_by_its_members() {
    for program in [
        // Object.
        r#"type T = { v: "a" | "b" };
function f(p: { v: string }): string { const t = p.v; p.v = "z"; return t + p.v; }
function main(): string { return f({ v: "a" } as T); }
"#,
        // Optional missing.
        r#"type T = { v: string }; type P = { v: string; w?: number };
function f(p: P): string { p.w = (p.w ?? 0) + 1; return `${p.v}${p.w}`; }
function main(): string { return f({ v: "a" } as T); }
"#,
        // Opt member.
        r#"type T = { v?: "a" | "b" };
function f(p: { v?: string }): string { const s = p.v ?? "-"; p.v = "z"; return s; }
function main(): string { return f({} as T) + f({ v: "a" } as T); }
"#,
        // Record.
        r#"function f(r: Record<string, number | string>): string { r["z"] = "s"; return Object.keys(r).join(); }
function main(): string { return f({ a: 1 } as Record<string, number>) + f({} as Record<string, number>); }
"#,
        // Computed.
        r#"function f(r: Record<string, number | null>): string { r["n"] = null; return Object.keys(r).join(); }
function g(k: string): string { return f({ [k]: 1 } as Record<string, number>); }
function main(): string { return g("q"); }
"#,
        // Tuple.
        r#"function f(t: [string, number | null]): string { const s = `${t[0]}${t[1]}`; t[1] = null; return s; }
function main(): string { return f(["a", 1] as [("a" | "b"), number]); }
"#,
        // Generic box.
        r#"type Box<T> = { v: T; all: T[] };
function f(b: Box<string>): string { b.v = "z"; b.all.push("y"); return b.v + b.all.join(); }
function main(): string { return f({ v: "a", all: ["b"] } as Box<"a" | "b">); }
"#,
        // Union member.
        r#"type U = { k: "a"; fs: ("x" | "y")[] } | { k: "b"; n: number };
type V = { k: "a"; fs: string[] } | { k: "b"; n: number };
function f(v: V): string { if (v.k === "a") { v.fs.push("z"); return v.fs.join(); } return `${v.n}`; }
function main(): string { return f({ k: "a", fs: ["x"] } as U); }
"#,
        // Closure member.
        r#"type T = { v: "a" | "b"; cb: (n: number) => number };
function f(p: { v: string; cb: (n: number) => number }): string { p.v = "z"; return `${p.v}${p.cb(2)}`; }
function main(): string { return f({ v: "a", cb: (n) => n * 2 } as T); }
"#,
        // Nested deep.
        r#"type T = { a: { b: { c: ("x" | "y")[] }[] } };
function f(t: { a: { b: { c: string[] }[] } }): string { t.a.b[0]?.c.push("z"); return JSON.stringify(t); }
function main(): string { return f({ a: { b: [{ c: ["x"] }] } } as T); }
"#,
    ] {
        accepted(program);
    }
}

/// What a function returns, a variable that is read once, a member and an array's
/// method of the value, and a cast of what a call makes.
#[test]
fn a_cast_is_followed_where_its_value_goes() {
    for program in [
        // Returned.
        r#"type K = "a" | "b";
function mk() { return { fs: ["a"] as K[] }; }
function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
function main(): string { return f(mk()) + f(mk()); }
"#,
        // Returned direct.
        r#"type K = "a" | "b";
const mk = () => ["a"] as K[];
function f(g: () => string[]): string { const s = g(); s.push("z"); return s.join(); }
function main(): string { return f(mk) + f(() => ["b"] as K[]); }
"#,
        // Async ret.
        r#"type K = "a" | "b";
const mk = (w: boolean) => (w ? { fs: ["a"] as K[] } : { fs: ["b"] as K[] });
function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
function main(): string { return f(mk(true)) + f(mk(false)); }
"#,
        // Map to casts.
        r#"type T = { v: "a" | "b" };
function f(ts: { v: string }[]): string { for (const t of ts) { t.v += "z"; } return ts.map((t) => t.v).join(); }
function main(): string { return f([1, 2].map((n) => ({ v: n === 1 ? "a" : "b" }) as T)); }
"#,
        // Named once.
        r#"type K = "a" | "b";
function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
function main(): string { const fs = ["a"] as K[]; return f({ fs }); }
"#,
        // Let once.
        r#"type K = "a" | "b";
function f(p: string[]): string { p.push("z"); return p.join(); }
function main(): string { let fs = ["a"] as K[]; return f(fs); }
"#,
        // Member of cast.
        r#"type T = { fs: ("a" | "b")[] };
function f(p: string[]): string { p.push("z"); return p.join(); }
function main(): string { return f(({ fs: ["a"] } as T).fs); }
"#,
        // Method of cast.
        r#"type K = "a" | "b";
function f(p: string[]): string { p.push("z"); return p.join(); }
function main(): string { return f((["a", "b"] as K[]).filter((x) => x === "a")) + f((["b", "a"] as K[]).sort()); }
"#,
        // Call cast.
        r#"type T = { v: "a" | "b" };
function mk() { return { v: "a" as const }; }
function f(t: { v: string }): string { t.v += "z"; return t.v; }
function main(): string { return f(mk() as T); }
"#,
    ] {
        accepted(program);
    }
}

/// A `const` that holds the cast, or a literal around it, read once or more
/// (D-1883).
#[test]
fn a_const_of_such_a_cast_is_read_as_one_of_the_literal() {
    for program in [
        // Const literal.
        r#"type K = "a" | "b";
function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
function main(): string { const o = { fs: ["a"] as K[] }; return f(o); }
"#,
        // Const literal twice.
        r#"type K = "a" | "b";
function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
function main(): string { const o = { fs: ["a"] as K[] }; return f(o) + f(o); }
"#,
        // Named twice.
        r#"type K = "a" | "b";
function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
function main(): string { const fs = ["a"] as K[]; return f({ fs }) + f({ fs }); }
"#,
        // Object named twice.
        r#"type T = { v: "a" | "b" };
function f(p: { v: string }): string { const t = p.v; p.v = "z"; return t + p.v; }
function main(): string { const o = { v: "a" } as T; return f(o) + f(o); }
"#,
        // Opt named.
        r#"type T = { v?: "a" | "b" };
function f(p: { v?: string }): string { const s = p.v ?? "-"; p.v = "z"; return s; }
function main(): string { const o = {} as T; return f(o) + f(o); }
"#,
    ] {
        accepted(program);
    }
}

/// A member read or written through `!` is that member's alone (I-3390, D-1884).
#[test]
fn a_part_through_a_non_null_assertion_is_that_part() {
    for program in [
        // Nonnull read.
        r#"type P = { x: number; t?: string }; function f(p: P): string { p.t = "k"; return p.t; }
function main(): string { const o = { x: 1 }; return f(o) + f(o!) + o!.x; }
"#,
        // Nonnull write.
        r#"type P = { v: string; w: number }; function f(p: P): string { const t = p.v; p.v = "k"; return t; }
type K = "a" | "b" | "k";
function main(): string { const o = { v: "a", w: 1 }; const r = f(o); o!.v = "b"; return r + f(o) + o!.w; }
"#,
        // Nonnull write optional.
        r#"type P = { x: number; v: string | null }; function f(p: P): string { const t = p.v ?? "-"; p.v = null; return t; }
function main(): string { const o = { x: 1, v: "a" }; const r = f(o); o!.v = "b"; return r + f(o) + o!.x; }
"#,
        // Pattern nonnull.
        r#"type P = { x: number; t?: string }; function f(p: P): string { p.t = "k"; return p.t; }
function main(): string { const o = { x: 1 }; const { x } = o!; return f(o) + f(o) + x; }
"#,
    ] {
        accepted(program);
    }
}

/// A cast says of its literal what is not so: a part of another type, one the type
/// leaves out, at any depth or by a spread, and one that it says is only read.
#[test]
fn a_part_of_another_type_or_left_out_is_refused() {
    for (program, errors) in [
        // Part other.
        (
            r#"type K = "a" | "b";
function f(p: { fs: (K | "c")[] }): string { p.fs.push("c"); return p.fs.join(); }
function g(x: string): string { return f({ fs: [x] as K[] }); }
function main(): string { return g("q"); }
"#,
            vec![("TS2322", "fs", ARRAY_INVARIANCE)],
        ),
        // Double lie.
        (
            r#"function f(p: { fs: (string | null)[] }): string { p.fs.push(null); return p.fs.map((x) => (x ?? "-").toUpperCase()).join(); }
function main(): string { return f({ fs: [1] as unknown as string[] }); }
"#,
            vec![("TS2322", "fs", ARRAY_INVARIANCE)],
        ),
        // Member left out.
        (
            r#"type P = { a: number; b?: string };
function f(p: P): string { return (p.b ?? "-").toUpperCase(); }
function main(): string { return f({ a: 1, b: 2 } as { a: number }); }
"#,
            vec![(
                "TS2345",
                "{ a: 1, b: 2 } as { a: number }",
                OPTIONAL_MEMBER_WIDTH,
            )],
        ),
        // Member left out record.
        (
            r#"function f(r: Record<string, number | null>): string { r["c"] = null; let s = 0; for (const k of Object.keys(r)) { s += r[k] ?? 0; } return s.toFixed(1); }
type T = { a: number };
function main(): string { return f({ a: 1, b: "x" } as T); }
"#,
            vec![("TS2345", r#"{ a: 1, b: "x" } as T"#, INDEX_VARIANCE)],
        ),
        // Left out deep.
        (
            r#"type T = { o: { v: string } };
function f(p: { o: { v: string; w?: string } }): string { return (p.o.w ?? "-").toUpperCase(); }
const w = { v: "a", w: 1 };
function main(): string { return f({ o: { ...w } } as T); }
"#,
            vec![("TS2345", "{ o: { ...w } } as T", OPTIONAL_MEMBER_WIDTH)],
        ),
        // Spread hides.
        (
            r#"type T = { a: number }; type P = { a: number | null; b?: string };
function f(p: P): string { return (p.b ?? "-").toUpperCase(); }
function g(): P { const c = { ...({ a: 1, b: 2 } as T) }; return c; }
function main(): string { return f(g()); }
"#,
            vec![("TS2322", "return", OPTIONAL_MEMBER_WIDTH)],
        ),
        // Spread hidden in.
        (
            r#"type T = { a: number };
function f(p: { a: number; b?: string }): string { return (p.b ?? "-").toUpperCase(); }
const s: { a: number } = (() => { const w = { a: 1, b: 2 }; return w; })();
function main(): string { return f({ ...s } as T); }
"#,
            vec![("TS2345", "{ ...s } as T", OPTIONAL_MEMBER_WIDTH)],
        ),
        // Readonly cast.
        (
            r#"function f(p: { v: string }): string { p.v = "z"; return p.v; }
function main(): string { return f({ v: "a" } as { readonly v: string }); }
"#,
            vec![(
                "TS2345",
                r#"{ v: "a" } as { readonly v: string }"#,
                READONLY_MEMBER_VIEW,
            )],
        ),
        // Readonly part.
        (
            r#"type T = { readonly id: number; fs: ("x" | "y")[] };
function f(v: { readonly id: number; fs: string[] }): string { v.fs.push("z"); return v.fs.join(); }
function main(): string { return f({ id: 1, fs: ["x"] } as T); }
"#,
            vec![("TS2345", r#"{ id: 1, fs: ["x"] } as T"#, ARRAY_INVARIANCE)],
        ),
        // Readonly array.
        (
            r#"type T = { id: string; fs: readonly string[] };
function f(p: { id: string | null; fs: readonly string[] }): string { p.id = null; return p.fs.join(); }
function main(): string { return f({ id: "a", fs: ["b"] } as T); }
"#,
            vec![(
                "TS2345",
                r#"{ id: "a", fs: ["b"] } as T"#,
                WRITABLE_MEMBER_INVARIANCE,
            )],
        ),
    ] {
        refused(program, &errors);
    }
}

/// A part, or the literal, that a name, an assignment or the literal's own function
/// holds too.
#[test]
fn what_another_place_holds_is_refused_under_a_cast() {
    for (program, errors) in [
        // Held part.
        (
            r#"type T = { o: { v: "a" | "b" } };
function f(p: { o: { v: string } }): void { p.o.v = "z"; }
function main(): string { const o: { v: "a" | "b" } = { v: "a" }; f({ o } as T); return { a: "x", b: "y" }[o.v].toUpperCase(); }
"#,
            vec![("TS2345", "{ o } as T", WRITABLE_MEMBER_INVARIANCE)],
        ),
        // Assigned part.
        (
            r#"type T = { fs: number[] };
function f(p: { fs: (number | string)[] }): void { p.fs.push("z"); }
function main(): string { let a: number[] = []; f({ fs: (a = [1]) } as T); return a.map((x) => x.toFixed(1)).join(); }
"#,
            vec![("TS2345", "{ fs: (a = [1]) } as T", ARRAY_INVARIANCE)],
        ),
        // This holder.
        (
            r#"type T = { v: "a" | "b"; get(): "a" | "b" };
function f(p: { v: string; get(): string }): string { p.v = "z"; return { a: "x", b: "y" }[p.get() as "a" | "b"].toUpperCase(); }
function main(): string { return f({ v: "a", get() { return this.v; } } as T); }
"#,
            vec![
                (
                    "TS2345",
                    r#"{ v: "a", get() { return this.v; } } as T"#,
                    WRITABLE_MEMBER_INVARIANCE,
                ),
                ("STC0113", "this", THIS_OUTSIDE_CLASS),
            ],
        ),
        // Named cast name.
        (
            r#"type K = "a" | "b";
function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
function g(k: K): string { return { a: "x", b: "y" }[k].toUpperCase(); }
function main(): string { const fs: K[] = ["a"]; f({ fs: fs as K[] }); return fs.map(g).join(); }
"#,
            vec![("TS2322", "fs", ARRAY_INVARIANCE)],
        ),
        // Named too.
        (
            r#"type K = "a" | "b";
function f(p: { fs: string[] }): string { p.fs.push("z"); return p.fs.join(); }
function g(k: K): string { return { a: "x", b: "y" }[k].toUpperCase(); }
function main(): string { const fs = ["a"] as K[]; f({ fs }); return fs.map(g).join(); }
"#,
            vec![("TS2322", "fs", ARRAY_INVARIANCE)],
        ),
        // Alias.
        (
            r#"type K = "a" | "b";
function f(p: string[]): string { p.push("z"); return p.join(); }
function main(): string { const fs = ["a"] as K[]; const g = fs; f(fs); return g.map((k) => ({ a: "x", b: "y" })[k].toUpperCase()).join(); }
"#,
            vec![("TS2345", "fs", ARRAY_INVARIANCE)],
        ),
        // Closure reads.
        (
            r#"type K = "a" | "b";
function f(p: string[]): string { p.push("z"); return p.join(); }
function main(): string { const fs = ["a"] as K[]; const g = () => fs[1]; f(fs); return { a: "x", b: "y" }[g()].toUpperCase(); }
"#,
            vec![("TS2345", "fs", ARRAY_INVARIANCE)],
        ),
        // Let twice.
        (
            r#"type K = "a" | "b";
function f(p: string[]): string { p.push("z"); return p.join(); }
function main(): string { let fs = ["a"] as K[]; return f(fs) + f(fs); }
"#,
            vec![
                ("TS2345", "fs", ARRAY_INVARIANCE),
                ("TS2345", "fs", ARRAY_INVARIANCE),
            ],
        ),
        // Json.
        (
            r#"function f(p: { fs: (string | null)[] }): string { p.fs.push(null); return `${p.fs.length}`; }
function main(): string { const kept = JSON.parse("{\"fs\":[\"a\"]}") as { fs: string[] }; const r = f(kept as { fs: string[] }); return r + kept.fs.map((x) => x.toUpperCase()).join(); }
"#,
            vec![("TS2345", "kept as { fs: string[] }", ARRAY_INVARIANCE)],
        ),
        // Left out const.
        (
            r#"function f(p: { a: number; b?: string }): string { return (p.b ?? "-").toUpperCase(); }
function main(): string { const o = { a: 1, b: 2 } as { a: number }; return f(o) + f(o); }
"#,
            vec![
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
                ("TS2345", "o", OPTIONAL_MEMBER_WIDTH),
            ],
        ),
        // Beside held.
        (
            r#"function f(p: { fs: (number | string)[]; gs: (number | string)[] }): string { p.gs.push("z"); return p.fs.join(); }
function main(): string { const gs: number[] = [1]; f({ fs: [2] as number[], gs }); return gs.map((n) => n.toFixed(1)).join(); }
"#,
            vec![("TS2322", "gs", ARRAY_INVARIANCE)],
        ),
    ] {
        refused(program, &errors);
    }
}

/// A part that a pattern's target or a loop's variable takes, where another target
/// takes it, or the assignment's own value has it (D-1913, D-1915).
#[test]
fn a_part_that_a_target_takes_is_refused_under_a_cast() {
    let types = r#"type K = "a" | "b"; type T = { v: K }; type W = { v: string };
function chk(k: K): string { return { a: "x", b: "y" }[k].toUpperCase(); }
"#;
    for (body, at, row) in [
        // Two targets.
        (
            r#"let a: W = { v: "" }; let b: T = { v: "a" };
({ x: a, x: b } = { x: { v: "a" } as T }); a.v = "z"; return chk(b.v);"#,
            "a",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        // The assignment's value.
        (
            r#"let a: string[] = []; const c = ({ x: a } = { x: ["a"] as K[] });
a.push("z"); return c.x.map(chk).join();"#,
            "a",
            ARRAY_INVARIANCE,
        ),
        // A chain.
        (
            r#"let a: W = { v: "" }; let c: T = { v: "a" };
({ x: c } = { x: a } = { x: { v: "a" } as T }); a.v = "z"; return chk(c.v);"#,
            "a",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        // A loop's pattern.
        (
            r#"let a: W = { v: "" }; let b: T = { v: "a" };
for ({ x: a, x: b } of [{ x: { v: "a" } as T }]) { a.v = "z"; } return chk(b.v);"#,
            "a",
            WRITABLE_MEMBER_INVARIANCE,
        ),
        // A `const` of the cast.
        (
            r#"let a: string[] = []; let b: K[] = []; const ks = ["a"] as K[];
({ x: a, x: b } = { x: ks }); a.push("z"); return b.map(chk).join();"#,
            "a",
            ARRAY_INVARIANCE,
        ),
        // What a function returns.
        (
            r#"const mk = (): K[] => ["a"] as K[]; let a: string[] = []; let b: K[] = [];
({ x: a, x: b } = { x: mk() }); a.push("z"); return b.map(chk).join();"#,
            "a",
            ARRAY_INVARIANCE,
        ),
        // Beside an assignment's value.
        (
            r#"let a: { v: string; w: number[] } = { v: "", w: [] }; let n: number[] = [];
let b: { v: K; w: number[] } = { v: "a", w: [] };
({ x: a, x: b } = { x: { v: "a", w: (n = [1]) } as { v: K; w: number[] } }); a.v = "z"; return chk(b.v);"#,
            "a",
            WRITABLE_MEMBER_INVARIANCE,
        ),
    ] {
        let program = format!("{types}function main(): string {{\n{body}\n}}\n");
        refused(&program, &[("TS2322", at, row)]);
    }
}

/// An accessor of the literal reads and writes a value that is no part of it.
#[test]
fn an_accessor_of_a_literal_is_not_told_by_its_cast() {
    let program = r#"type T = { v: "a" | "b" };
function f(p: { v: string }): void { p.v = "z"; }
function main(): string { let k: "a" | "b" = "a"; f({ get v() { return k; }, set v(x: "a" | "b") { k = x; } } as T); return k; }
"#;
    let found = checked(program, false);
    assert!(
        found
            .iter()
            .any(|seen| seen.rule == Some(WRITABLE_MEMBER_INVARIANCE)),
        "{found:?}"
    );
}

/// While a cast's type is asked for what it tells, a cast that a method returns has
/// the type it names, whichever site is checked first (D-1882).
#[test]
fn a_cast_in_a_method_under_a_cast_is_told_in_any_order() {
    let classes = r#"type K = "a" | "b"; type Q = { w: string[] }; type H = { g(): Q };
type M0 = { w: K[]; n: H | { g(): { w: K[] } } }; type M1 = { w: K[]; n: H };
class C0 { g() { return ({ w: ["a"], n: new C1() } as M0); } }
class C1 { g() { return ({ w: ["a"], n: new C0() } as M1); } }
function take(q: H): number { return q.g().w.push("c"); }
"#;
    let of_the_second = ("TS2345", "new C1()", ARRAY_INVARIANCE);
    for (calls, errors) in [
        ("take(new C0())", vec![]),
        ("take(new C1())", vec![of_the_second]),
        ("take(new C0()) + take(new C1())", vec![of_the_second]),
        ("take(new C1()) + take(new C0())", vec![of_the_second]),
    ] {
        let program = format!("{classes}function main(): string {{ return `${{{calls}}}`; }}\n");
        if errors.is_empty() {
            accepted(&program);
        } else {
            refused(&program, &errors);
        }
    }
}

/// A part read through `!` after a call that may write another type to it.
#[test]
fn a_part_read_through_a_non_null_assertion_is_held_to_its_type() {
    for (program, errors) in [
        // Nonnull bad.
        (
            r#"type P = { v: string | null }; function f(p: P): void { p.v = null; }
function main(): string { const o = { v: "a" }; f(o); f(o); return o!.v.toUpperCase(); }
"#,
            vec![
                ("TS2345", "o", WRITABLE_MEMBER_INVARIANCE),
                ("TS2345", "o", WRITABLE_MEMBER_INVARIANCE),
            ],
        ),
        // Nonnull elem.
        (
            r#"function f(p: (number | string)[]): void { p.push("z"); }
function main(): string { const o = [1]; f(o); f(o); return (o!)[1].toFixed(1); }
"#,
            vec![
                ("TS2345", "o", ARRAY_INVARIANCE),
                ("TS2345", "o", ARRAY_INVARIANCE),
            ],
        ),
        // Nonnull pattern bad.
        (
            r#"type P = { v: string | null }; function f(p: P): void { p.v = null; }
function main(): string { const o = { v: "a" }; f(o); const { v } = o!; f(o); return v.toUpperCase(); }
"#,
            vec![
                ("TS2345", "o", WRITABLE_MEMBER_INVARIANCE),
                ("TS2345", "o", WRITABLE_MEMBER_INVARIANCE),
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

/// The texts that `part` gives for each of `count` numbers, `between` them.
fn each(count: usize, between: &str, part: impl Fn(usize) -> String) -> String {
    (0..count).map(part).collect::<Vec<_>>().join(between)
}

const HEAD: &str = r#"type T = { v: "a" | "b" };
function f(p: { v: string }): void { p.v = "c"; }
function all(p: { v: string }[]): void { for (const q of p) { q.v = "c"; } }
"#;

/// An object literal of `count` members under a cast to a type of them.
fn members(count: usize) -> String {
    let named = each(count, "; ", |at| format!(r#"m{at}: "a" | "b""#));
    let seen = each(count, "; ", |at| format!("m{at}: string"));
    let written = each(count, ", ", |at| format!(r#"m{at}: "a""#));
    format!(
        "type M = {{ {named} }};\nlet kept: unknown;\nfunction g(p: {{ {seen} }}): void {{ kept = p; }}\ng({{ {written} }} as M);\n"
    )
}

/// An array of a literal of each of the `count` members of a union, under one
/// cast.
fn union(count: usize) -> String {
    let union = |of: &str| each(count, " | ", |at| format!(r#"{{ k: "k{at}"; v: {of} }}"#));
    let (named, seen) = (union(r#""a" | "b""#), union("string"));
    let written = each(count, ", ", |at| format!(r#"{{ k: "k{at}", v: "a" }}"#));
    format!(
        "type M = {named};\ntype N = {seen};\nlet kept: unknown;\nfunction g(p: N[]): void {{ kept = p; }}\ng([{written}] as M[]);\n"
    )
}

/// `count` casts, each in the literal of the next.
fn nested(count: usize) -> String {
    let mut value = r#"{ p: null, v: ["a"] }"#.to_string();
    for _ in 0..count {
        value = format!(r#"{{ p: {value} as C, v: ["a"] }}"#);
    }
    format!(
        r#"type C = {{ p: C | null; v: ("a" | "b")[] }};
type D = {{ p: C | null; v: string[] }};
function g(p: D): void {{ p.v.push("c"); }}
g({value} as C);
"#
    )
}

/// Each cast is told once: many calls and `const`s of one each, many elements,
/// many members under one, and one in another.
#[test]
fn many_casts_are_told_in_linear_time() {
    let calls = |count: usize| {
        let body = each(count, "\n", |_| r#"f({ v: "a" } as T);"#.to_string());
        format!("{HEAD}{body}\n")
    };
    let consts = |count: usize| {
        let body = each(count, "\n", |at| {
            format!(r#"const o{at} = {{ v: "a" }} as T; f(o{at}); f(o{at});"#)
        });
        format!("{HEAD}function g(): void {{\n{body}\n}}\n")
    };
    let elements = |count: usize| {
        let body = each(count, ", ", |_| r#"{ v: "a" } as T"#.to_string());
        format!("{HEAD}all([{body}]);\n")
    };
    let within = |count: usize| nested(count / 8);
    let forms: [(&str, &dyn Fn(usize) -> String); 5] = [
        ("calls", &calls),
        ("consts", &consts),
        ("elements", &elements),
        ("members", &members),
        ("within", &within),
    ];
    for (form, program) in forms {
        let small = timed(&program(200)).max(Duration::from_millis(5));
        let large = timed(&program(800));
        // (Four times the program: at a square's growth, sixteen times.)
        assert!(large < small * 10, "{form}: {small:?} then {large:?}");
    }
}

/// A literal of more parts, or deeper, than are compared has the type that its
/// cast names: its site has the error, and the check ends.
#[test]
fn past_its_limits_a_cast_has_the_type_it_names() {
    let deep = |depth: usize| {
        let written = format!(r#"{}"a"{}"#, "[".repeat(depth), "]".repeat(depth));
        let of = |element: &str| format!("({element}){}", "[]".repeat(depth));
        format!(
            "let kept: unknown;\nfunction g(p: {}): void {{ kept = p; }}\ng({written} as {});\n",
            of("string"),
            of(r#""a" | "b""#)
        )
    };
    accepted(&union(100));
    accepted(&deep(12));
    for (program, row) in [
        (union(400), WRITABLE_MEMBER_INVARIANCE),
        (deep(20), ARRAY_INVARIANCE),
    ] {
        let found = checked(&program, false);
        let rows: Vec<_> = found.iter().filter_map(|error| error.rule).collect();
        assert_eq!(rows, [row], "{found:?}");
    }
}
