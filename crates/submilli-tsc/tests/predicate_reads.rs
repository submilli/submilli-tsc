//! What a guard's `catch` may be run by: a row that is missing where it is read, by a mark, a
//! hole, a getter, an iterable, a wider type, a module's store, a guard that calls itself, a
//! key of a prototype or a callback (PRF-249, D-1636 to D-1639; I-2516 to I-2528), each beside
//! a guard that is right. (What tells of an index is in `predicate_indices.rs`.)
//!
//! A case is a line `//// <verdict>: <what it tries>` and its program.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::{check_verdicts as check, check_verdicts_of_iterators};

/// What a mark `!` or a cast says of a value that may be missing shows nothing, as in
/// JavaScript (I-2516, D-1639).
#[test]
fn a_mark_or_a_cast_shows_nothing_of_what_may_be_missing() {
    check_verdicts_of_iterators(
        r#"
//// STC0083: pop mark
export function f(v: string | number, xs: string[][]): v is string { const r = xs.pop()!; try {
    if (r.length === 0) { } return typeof v === "string"; } catch { return false; } }

//// ok: pop mark, length told
export function f(v: string | number, xs: string[][]): v is string { if (xs.length === 0)
    return typeof v === "string"; const r = xs.pop()!; try { if (r.length === 0) { }
    return typeof v === "string"; } catch { return false; } }

//// STC0083: member mark
export function f(v: string | number, o: { r?: string[] }): v is string { const r = o.r!; try {
    if (r.length === 0) { } return typeof v === "string"; } catch { return false; } }

//// ok: member mark, tested
export function f(v: string | number, o: { r?: string[] }): v is string { if (o.r ===
    undefined) return typeof v === "string"; const r = o.r!; try { if (r.length === 0) { }
    return typeof v === "string"; } catch { return false; } }

//// STC0083: map get
export function f(v: string | number, m: Map<string, string[]>, k: string): v is string { const
    r = m.get(k)!; try { if (r.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// ok: map get, has
export function f(v: string | number, m: Map<string, string[]>, k: string): v is string { if
    (!m.has(k)) return typeof v === "string"; const r = m.get(k)!; try { if (r.length === 0) {
    } return typeof v === "string"; } catch { return false; } }

//// STC0083: find
export function f(v: string | number, xs: string[][]): v is string { const r = xs.find((x) =>
    x.length > 3)!; try { if (r.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: at
export function f(v: string | number, xs: string[][]): v is string { const r = xs.at(-1)!; try
    { if (r.length === 0) { } return typeof v === "string"; } catch { return false; } }

//// ok: at, told
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = xs.at(-1)!; try { if (r.length === 0) { }
    return typeof v === "string"; } catch { return false; } }

//// STC0083: shift
export function f(v: string | number, xs: string[][]): v is string { const r = xs.shift()!; try
    { r.length; } catch { return false; } return typeof v === "string"; }

//// ok: shift past a test
export function f(v: string | number, xs: string[][]): v is string { if (xs.length > 0) { const
    r = xs.shift()!; try { r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: the second shift past a test of one
export function f(v: string | number, xs: string[][]): v is string { if (xs.length > 0) {
    xs.shift(); const r = xs.shift()!; try { r.length; } catch { return false; } }
    return typeof v === "string"; }

//// ok: two shifts past a test of two
export function f(v: string | number, xs: string[][]): v is string { if (xs.length > 1) {
    xs.shift(); const r = xs.shift()!; try { r.length; } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: a match
export function f(v: string | number, t: string): v is string { const r = t.match(/a/)!; try {
    r.length; } catch { return false; } return typeof v === "string"; }

//// ok: a match past a test
export function f(v: string | number, t: string): v is string { const r = t.match(/a/); if (r
    !== null) { try { r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: a Map's key deleted since
export function f(v: string | number, m: Map<string, string[]>, k: string): v is string { if
    (m.has(k)) { m.delete(k); const r = m.get(k)!; try { r.length; } catch { return false; } }
    return typeof v === "string"; }

//// ok: a Map's key set
export function f(v: string | number, m: Map<string, string[]>, k: string): v is string {
    m.set(k, ["a"]); const r = m.get(k)!; try { r.length; } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a cast from what may be undefined
export function f(v: string | number, o: { r?: string[] }): v is string { const r = o.r as
    string[]; try { r.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: one stored
export function f(v: string | number, xs: string[][], o: { r: string[] }): v is string { o.r =
    xs.pop()!; const r = o.r; try { r.length; } catch { return false; } return typeof v ===
    "string"; }

//// ok: with another past ??
export function f(v: string | number, xs: string[][]): v is string { const r = xs.pop() ??
    ["a"]; try { r.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: with a missing one past ??
export function f(v: string | number, xs: string[][]): v is string { const r = xs.pop() ??
    xs[4]; try { r.length; } catch { return false; } return typeof v === "string"; }

//// ok: an element tested, then popped
export function f(v: string | number, xs: string[][]): v is string { if (xs[0] !== undefined) {
    const r = xs.pop()!; try { r.length; } catch { return false; } } return typeof v ===
    "string"; }

//// ok: a key that a loop goes over
export function f(v: string | number, m: Map<string, string[]>): v is string { for (const k of
    m.keys()) { const r = m.get(k)!; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: a key that a loop over another goes over
export function f(v: string | number, m: Map<string, string[]>, w: Map<string, string[]>): v is
    string { for (const k of w.keys()) { const r = m.get(k)!; try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: a key that a loop goes over, once it is taken away
export function f(v: string | number, m: Map<string, string[]>): v is string { for (const k of
    m.keys()) { m.delete(k); const r = m.get(k)!; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: the last of a text that is split, in place
export function f(v: string | number, s: string): v is string { const r = s.split(",").pop()!;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: the last of a text that is split by none
export function f(v: string | number, s: string): v is string { const r = s.split("").pop()!;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a match by an expression that is written there
export function f(v: string | number, s: string): v is string { if (/a/.test(s)) { const r =
    s.match(/a/)!; try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: a match by another expression
export function f(v: string | number, s: string): v is string { if (/a/.test(s)) { const r =
    s.match(/b/)!; try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }
"#,
    );
}

/// An index past the end, a longer length and a `delete` leave a hole, which a loop, an
/// index and a copy give (I-2517).
#[test]
fn a_list_with_a_hole_gives_what_is_missing() {
    check(
        r#"
//// STC0083: hole loop
export function f(v: string | number, xs: string[][]): v is string { xs[9] = ["a"]; for (const
    r of xs) { try { if (r.length === 0) { } } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: hole index
export function f(v: string | number, xs: string[][]): v is string { xs[9] = ["a"]; for (let i
    = 0; i < xs.length; i++) { const r = xs[i]; try { if (r.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: end
export function f(v: string | number, xs: string[][]): v is string { xs[xs.length] = ["a"]; for
    (const r of xs) { try { if (r.length === 0) { } } catch { return false; } } return typeof v
    === "string"; }

//// ok: in bounds
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i <
    xs.length; i++) xs[i] = ["a"]; for (const r of xs) { try { if (r.length === 0) { } } catch
    { return false; } } return typeof v === "string"; }

//// STC0083: delete
export function f(v: string | number, o: { rows: string[] }): v is string { delete (o as {
    rows?: string[] }).rows; const r = o.rows; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: delete another
export function f(v: string | number, o: { rows: string[]; q?: string[] }): v is string {
    delete o.q; const r = o.rows; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: map leaves them
export function f(v: string | number, xs: string[][]): v is string { xs[9] = ["a"]; for (const
    r of xs.map((x) => x)) { try { r.length; } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: a longer length
export function f(v: string | number, xs: string[][]): v is string { xs.length = 9; for (const
    r of xs) { try { r.length; } catch { return false; } } return typeof v === "string"; }

//// ok: filled
export function f(v: string | number, xs: string[][]): v is string { const ys = new
    Array<string[]>(3).fill(["a"]); for (const r of ys) { try { r.length; } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: map that shortens
export function f(v: string | number, xs: string[][]): v is string { for (const r of
    xs.map((y) => xs.shift() ?? ["d"])) { try { r.length; } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: map that shortens by a function
function g(xs: string[][]): string[] { xs.pop(); return ["a"]; }
export function f(v: string | number, xs: string[][]): v is string { const q = xs.map((y) =>
    g(xs)); const r = q[q.length - 1]; if (q.length > 0) { try { r.length; } catch {
    return false; } } return typeof v === "string"; }

//// ok: map that shortens nothing
export function f(v: string | number, xs: string[][]): v is string { for (const r of
    xs.map((y) => [y[0], "b"])) { try { r.length; } catch { return false; } } return typeof v
    === "string"; }

//// STC0083: an own list that its map shortens
export function f(v: string | number): v is string { const a = [["a"], ["b"]]; for (const r of
    a.map((y) => a.shift() ?? ["d"])) { try { r.length; } catch { return false; } }
    return typeof v === "string"; }

//// ok: an own list that is shortened past its map
export function f(v: string | number): v is string { const a = [["a"], ["b"]]; for (const r of
    a.map((y) => [y[0]])) { try { r.length; } catch { return false; } } a.pop(); return typeof
    v === "string"; }

//// STC0083: past the end that the value has moved
export function f(v: string | number, xs: string[][]): v is string { xs[xs.length] = xs.shift()
    ?? ["s"]; for (const r of xs) { try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: by an index that the function that gives the value moves past the end
function g(xs: string[][]): string[] { xs.length = 0; return ["g"]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 2)
    return typeof v === "string"; xs[1] = g(xs); for (const r of xs) { try { if (r.length > 3)
    { } } catch { return false; } } return typeof v === "string"; }

//// ok: the last in the place of another
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i <
    xs.length; i++) { if (xs[i].length > 3) xs[i] = xs.pop()!; } for (const r of xs) { try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: two taken for one that is put back
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i <
    xs.length; i++) { xs[i] = [xs.pop()!, xs.pop()!][0]; } for (const r of xs) { try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: at what a search found
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => x.length > 3); if (i >= 0) xs[i] = ["a"]; for (const r of xs) { try {
    if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: at an index that is tested to be less than the length
export function f(v: string | number, xs: string[][], i: number): v is string { if (i >= 0 && i
    < xs.length) xs[i] = ["a"]; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: at an index that is tested to be more
export function f(v: string | number, xs: string[][], i: number): v is string { if (i >
    xs.length) xs[i] = ["a"]; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: at what a search of another found
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { const i =
    ys.findIndex((x) => x.length > 3); if (i >= 0) xs[i] = ["a"]; for (const r of xs) { try {
    if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: a length of no more
export function f(v: string | number, xs: string[][]): v is string { xs.length =
    Math.min(xs.length, 10); if (xs.length > 1) xs.length = xs.length - 1; for (const r of xs)
    { try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a length of the most of two
export function f(v: string | number, xs: string[][]): v is string { xs.length =
    Math.max(xs.length, 10); for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: a length that is added, of rows that are there
export function f(v: string | number, xs: string[][]): v is string { let k = 0; try { for
    (const r of xs) k += r.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: a length that is added, past a hole
export function f(v: string | number, xs: string[][]): v is string { let k = 0; xs[xs.length +
    1] = ["a"]; try { for (const r of xs) k += r.length; } catch { return false; }
    return typeof v === "string"; }

//// STC0083: an object that is added to a text
export function f(v: string | number, o: object): v is string { let k = ""; try { k += o; }
    catch { return false; } return typeof v === "string"; }
"#,
    );
}

/// A getter, a setter and a conversion run code with no call (I-2520, D-1638).
#[test]
fn what_runs_with_no_call_may_take_a_row() {
    check(
        r#"
//// STC0083: getter pops
class C { xs: string[][] = [["x"]]; get n(): number { this.xs.pop(); return 0; } }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; const n = c.n; const r = c.xs[0]; try { if (r.length === n) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: getter pops, template
class C { xs: string[][] = [["x"]]; get n(): number { this.xs.pop(); return 0; } }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; const n = `${c.n}`; const r = c.xs[0]; try { if (r.length === 0) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: getter pops, pattern
class C { xs: string[][] = [["x"]]; get n(): number { this.xs.pop(); return 0; } }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; const { n } = c; const r = c.xs[0]; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: getter that writes nothing
class C { xs: string[][] = [["x"]]; get n(): number { return this.xs.length; } }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; const n = c.n; const r = c.xs[0]; try { if (r.length === n) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: getter gives missing
class C { xs: string[][] = []; get r(): string[] { return this.xs[5]; } }
export function f(v: string | number, c: C): v is string { const r = c.r; try { if (r.length
    === 0) { } } catch { return false; } return typeof v === "string"; }

//// ok: getter gives what is there
class C { xs: string[][] = []; get r(): string[] { return this.xs[5] ?? []; } }
export function f(v: string | number, c: C): v is string { const r = c.r; try { if (r.length
    === 0) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a setter that pops
class C { xs: string[][] = [["x"]]; set q(z: number) { this.xs.pop(); } }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; c.q = 1; const r = c.xs[0]; try { r.length; } catch { return false; }
    return typeof v === "string"; }

//// ok: a setter that writes nothing
class C { xs: string[][] = [["x"]]; n = 0; set q(z: number) { this.n = z; } }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; c.q = 1; const r = c.xs[0]; try { r.length; } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a toString that pops
class C { xs: string[][] = [["x"]]; toString(): string { this.xs.pop(); return "c"; } }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; const t = `${c}`; const r = c.xs[0]; try { r.length === t.length; } catch {
    return false; } return typeof v === "string"; }

//// ok: tested past the getter
class C { xs: string[][] = [["x"]]; get n(): number { this.xs.pop(); return 0; } }
export function f(v: string | number, c: C): v is string { const n = c.n; if (c.xs.length < 1)
    return typeof v === "string"; const r = c.xs[0]; try { r.length === n; } catch {
    return false; } return typeof v === "string"; }

//// STC0083: one that a pattern of an assignment runs
class C { xs: string[][] = [["x"]]; get n(): number { this.xs.pop(); return 1; } }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; let a = 0; ({ n: a } = c); const r = c.xs[0]; try { if (r.length > a) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: a setter that a pattern runs
class C { xs: string[][] = [["x"]]; set n(k: number) { this.xs.pop(); } }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; [c.n] = [1]; const r = c.xs[0]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a setter that a loop runs
class C { xs: string[][] = [["x"]]; set n(k: number) { this.xs.pop(); } }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; for (c.n of [1]) { } const r = c.xs[0]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: one that a constructor runs
class C { xs: string[][] = [["x"]]; get n(): number { this.xs.pop(); return 1; } }
class D { k: number; constructor(c: C) { this.k = c.n; } }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; const d = new D(c); const r = c.xs[0]; try { if (r.length > d.k) { } } catch
    { return false; } return typeof v === "string"; }

//// ok: one that a constructor does not run
class C { xs: string[][] = [["x"]]; get n(): number { this.xs.pop(); return 1; } }
class D { k: number; constructor(c: C) { this.k = c.xs.length; } }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; const d = new D(c); const r = c.xs[0]; try { if (r.length > d.k) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: a setter that an assign runs, which pops
class C { xs: string[][] = [["x"]]; set n(k: number) { this.xs.pop(); } }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; Object.assign(c, { n: 1 }); const r = c.xs[0]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: a setter that an assign runs, which stores what is missing
class C { xs: string[][] = []; r: string[] = ["a"]; set n(k: number) { this.r = this.xs[5]; } }
export function f(v: string | number, c: C): v is string { Object.assign(c, { n: 1 }); const {
    r } = c; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: an assign of another member than the setter's
class C { xs: string[][] = [["x"]]; k = 0; set n(k: number) { this.xs.pop(); } }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; Object.assign(c, { k: 1 }); const r = c.xs[0]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }
"#,
    );
}

/// So does an iterable that is no plain one (I-2521, D-1638).
#[test]
fn an_iterable_of_the_callers_may_take_a_row() {
    check_verdicts_of_iterators(
        r#"
//// STC0083: iterable of the caller
export function f(v: string | number, xs: string[][], h: Iterable<number>): v is string { if
    (xs.length < 1) return typeof v === "string"; for (const n of h) { } const r = xs[0]; try {
    if (r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// ok: an array of the caller
export function f(v: string | number, xs: string[][], h: number[]): v is string { if (xs.length
    < 1) return typeof v === "string"; for (const n of h) { } const r = xs[0]; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// ok: iterable before the test
export function f(v: string | number, xs: string[][], h: Iterable<number>): v is string { for
    (const n of h) { } if (xs.length < 1) return typeof v === "string"; const r = xs[0]; try {
    if (r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a spread
export function f(v: string | number, xs: string[][], h: Iterable<number>): v is string { if
    (xs.length < 1) return typeof v === "string"; const n = [...h]; const r = xs[0]; try {
    r.length === n.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: a pattern
export function f(v: string | number, xs: string[][], h: Iterable<number>): v is string { if
    (xs.length < 1) return typeof v === "string"; const [n] = h; const r = xs[0]; try {
    r.length === n; } catch { return false; } return typeof v === "string"; }

//// ok: a Set
export function f(v: string | number, xs: string[][], h: Set<number>): v is string { if
    (xs.length < 1) return typeof v === "string"; const n = [...h]; const r = xs[0]; try {
    r.length === n.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: by a pattern that is assigned
export function f(v: string | number, xs: string[][], h: Iterable<number>): v is string { if
    (xs.length < 1) return typeof v === "string"; let a = 0; [a] = h; const r = xs[0]; try { if
    (r.length > a) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: by a pattern within one
export function f(v: string | number, xs: string[][], o: { q: Iterable<number> }): v is string
    { if (xs.length < 1) return typeof v === "string"; const { q: [a] } = o; const r = xs[0];
    try { if (r.length > 3 && a !== 0) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: by the pattern of a loop
export function f(v: string | number, xs: string[][], its: Iterable<number>[]): v is string {
    if (xs.length < 1) return typeof v === "string"; for (const [a] of its) { if (a === 0) { }
    } const r = xs[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// ok: by the pattern of a loop over pairs, with a part left out
export function f(v: string | number, xs: string[][], ps: [number, string][]): v is string { if
    (xs.length < 1) return typeof v === "string"; for (const [, a] of ps) { if (a === "") { } }
    const r = xs[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: of a type parameter
export function f<T extends Iterable<number>>(v: string | number, xs: string[][], h: T): v is
    string { if (xs.length < 1) return typeof v === "string"; for (const n of h) { if (n === 0)
    { } } const r = xs[0]; try { if (r.length > 3) { } } catch { return false; } return typeof
    v === "string"; }

//// ok: of a type parameter that is an array
export function f<T extends number[]>(v: string | number, xs: string[][], h: T): v is string {
    if (xs.length < 1) return typeof v === "string"; for (const n of h) { if (n === 0) { } }
    const r = xs[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: of an interface that extends one
interface It extends Iterable<number> { n: number }
export function f(v: string | number, xs: string[][], h: It): v is string { if (xs.length < 1)
    return typeof v === "string"; for (const n of h) { if (n === 0) { } } const r = xs[0]; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: of an intersection
export function f(v: string | number, xs: string[][], h: Iterable<number> & { n: number }):
    v is string { if (xs.length < 1) return typeof v === "string"; for (const n of h) { if (n
    === 0) { } } const r = xs[0]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }
"#,
    );
}

/// `undefined` is stored, and an object that lacks a member, by a wider type
/// (I-2522, I-2528, D-1636).
#[test]
fn a_wider_type_may_give_what_is_missing() {
    check(
        r#"
//// STC0083: undefined by a wider name
export function f(v: string | number, o: { r: string[] }, p: { r?: string[] }): v is string {
    p.r = undefined; const r = o.r; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: undefined by unknown
export function f(v: string | number, o: { r: string[] }, p: { r: unknown }): v is string { p.r
    = undefined; const r = o.r; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: pushed undefined
export function f(v: string | number, xs: string[][], ys: (string[] | undefined)[]): v is
    string { ys.push(undefined); for (const r of xs) { try { if (r.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: assign
export function f(v: string | number, o: { r: string[] }, p: { r?: string[] }): v is string {
    Object.assign(o, p); const r = o.r; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: assign of whole
export function f(v: string | number, o: { r: string[] }, p: { r: string[] }): v is string {
    Object.assign(o, p); const r = o.r; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: spread
export function f(v: string | number, p: { a?: string[] }): v is string { const m: { a:
    string[] } = { a: ["x"], ...p }; const r = m.a; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: spread before
export function f(v: string | number, p: { a?: string[] }): v is string { const m: { a:
    string[] } = { ...p, a: ["x"] }; const r = m.a; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: undefined of another member
export function f(v: string | number, o: { r: string[] }, p: { q?: string[] }): v is string {
    p.q = undefined; const r = o.r; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: wider const delete
export function f(v: string | number, o: { r: string[] }): v is string { const p = o as { r?:
    string[] }; delete p.r; const r = o.r; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: wider within
export function f(v: string | number, o: { w: { r: string[] } }): v is string { const p = o as
    { w: { r?: string[] } }; p.w = {}; const w = o.w; const r = w.r; try { if (r.length === 0)
    { } } catch { return false; } return typeof v === "string"; }

//// ok: wider within, whole
export function f(v: string | number, o: { w: { r: string[] } }): v is string { const p = o as
    { w: { r?: string[] } }; p.w = { r: ["a"] }; const w = o.w; const r = w.r; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: iife recursion
export function f(v: string | number, xs: string[][], o: { r: string[] }): v is string { if
    (xs.length > 0) { (function g(d: number): void { o.r = xs[0]; xs.pop(); if (d > 0) g(d -
    1); })(1); } const r = o.r; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: iife
export function f(v: string | number, xs: string[][], o: { r: string[] }): v is string { if
    (xs.length > 0) { (function g(d: number): void { o.r = xs[0]; xs.pop(); })(1); } const r =
    o.r; try { if (r.length === 0) { } } catch { return false; } return typeof v === "string"; }
"#,
    );
}

/// What a module, a class or `this` holds is what any function of the program stored
/// (I-2523, D-1636).
#[test]
fn what_a_module_holds_is_what_any_function_stored() {
    check(
        r#"
//// STC0083: module literal
const xs: string[][] = []; const o: { r: string[] } = { r: xs[5] };
export function f(v: string | number): v is string { const r = o.r; try { if (r.length === 0) {
    } } catch { return false; } return typeof v === "string"; }

//// ok: module literal there
const o: { r: string[] } = { r: ["a"] };
export function f(v: string | number): v is string { const r = o.r; try { if (r.length === 0) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: module put
const o: { r: string[] } = { r: ["a"] };
export function put(xs: string[][]): void { o.r = xs[5]; }
export function f(v: string | number): v is string { const r = o.r; try { if (r.length === 0) {
    } } catch { return false; } return typeof v === "string"; }

//// ok: module put there
const o: { r: string[] } = { r: ["a"] };
export function put(xs: string[][]): void { o.r = xs[5] ?? []; }
export function f(v: string | number): v is string { const r = o.r; try { if (r.length === 0) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: a static
class K { static r: string[] = ["a"]; }
export function put(xs: string[][]): void { K.r = xs[5]; }
export function f(v: string | number): v is string { const r = K.r; try { r.length; } catch {
    return false; } return typeof v === "string"; }

//// STC0083: by a function given it
const o: { r: string[] } = { r: ["a"] };
function set(p: { r: string[] }, r: string[]): void { p.r = r; }
export function put(xs: string[][]): void { set(o, xs[5]); }
export function f(v: string | number): v is string { const r = o.r; try { r.length; } catch {
    return false; } return typeof v === "string"; }

//// ok: by a function given what is there
const o: { r: string[] } = { r: ["a"] };
function set(p: { r: string[] }, r: string[]): void { p.r = r; }
export function put(xs: string[][]): void { set(o, xs[5] ?? []); }
export function f(v: string | number): v is string { const r = o.r; try { r.length; } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a method of the class
export class K { r: string[] = []; put(xs: string[][]): void { this.r = xs[5]; } f(v: string |
    number): v is string { const r = this.r; try { r.length; } catch { return false; }
    return typeof v === "string"; } }

//// ok: a method of the class that gives another member
export class K { r: string[] = []; q: string[] = []; put(xs: string[][]): void { this.q =
    xs[5]; } f(v: string | number): v is string { const r = this.r; try { r.length; } catch {
    return false; } return typeof v === "string"; } }

//// STC0083: given to oneself
type O = { r: string[]; s: string[] }; const N: { o: O } = { o: { r: ["a"], s: ["b"] } };
export function f(v: string | number, xs: string[][], q: O, d: number): v is string { if (d >
    0) return f(v, xs, { r: xs[0], s: ["z"] }, d - 1); N.o.s = ["c"]; const r = q.r; try {
    r.length; } catch { return false; } return typeof v === "string"; }
"#,
    );
}

/// A guard that calls itself is given what it gives, and reads past all that it stored, but of
/// an object of its own run (I-2524, D-1637).
#[test]
fn a_guard_that_calls_itself_is_given_what_it_gives() {
    check(
        r#"
//// STC0083: calls itself
export function f(v: string | number, xs: string[][], r: string[], d: number): v is string { if
    (d > 0) return f(v, xs, xs[5], 0); try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: calls itself there
export function f(v: string | number, xs: string[][], r: string[], d: number): v is string { if
    (d > 0) return f(v, xs, xs[5] ?? [], 0); try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: calls itself by an object
export function f(v: string | number, xs: string[][], o: { r: string[] }, d: number): v is
    string { if (d > 0) return f(v, xs, { r: xs[5] }, 0); const r = o.r; try { if (r.length ===
    0) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: one that it calls calls it
export function g(v: string | number, xs: string[][], d: number): boolean { return f(v, xs,
    xs[5], d); }
export function f(v: string | number, xs: string[][], r: string[], d: number): v is string { if
    (d > 0) { g(v, xs, 0); } try { r.length; } catch { return false; } return typeof v ===
    "string"; }

//// ok: its own parameters
export function f(v: string | number, xs: string[][], o: { r: string[] }, d: number): v is
    string { if (d > 0) { f(v, xs, o, 0); } const r = o.r; try { r.length; } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a list with a hole given to oneself, reduced
export function f(v: string | number, xs: string[][], d: number = 1): v is string { if (d > 0)
    return f(v, [xs[0]], d - 1); const r = xs.reduce((g, y) => y, ["a"]); try { r.length; }
    catch { return false; } return typeof v === "string"; }

//// STC0083: the same, by for-of
export function f(v: string | number, xs: string[][], d: number = 1): v is string { if (d > 0)
    return f(v, [xs[0]], d - 1); for (const r of xs) { try { r.length; } catch { return false;
    } } return typeof v === "string"; }

//// ok: a full list given to oneself, reduced
export function f(v: string | number, xs: string[][], d: number = 1): v is string { if (d > 0)
    return f(v, [["b"]], d - 1); const r = xs.reduce((g, y) => y, ["a"]); try { r.length; }
    catch { return false; } return typeof v === "string"; }

//// STC0083: a row given to oneself in an object
type O = { r: string[]; s: string[] };
export function f(v: string | number, xs: string[][], q: O, d: number = 1): v is string { if (d
    > 0) return f(v, xs, { r: xs[0], s: ["z"] }, d - 1); const r = q.r; try { r.length; } catch
    { return false; } return typeof v === "string"; }

//// STC0083: a row given to oneself in an object, behind has
type O = { r: string[]; s: string[] };
export function f(v: string | number, xs: string[][], q: O, m: Map<string, string[]>, d: number
    = 1): v is string { if (d > 0 && m.has("k")) return f(v, xs, { r: xs[0], s: ["z"] }, m, d -
    1); const r = q.r; try { r.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: a row given to oneself, an own object besides
type O = { r: string[]; s: string[] };
export function f(v: string | number, xs: string[][], q: O, d: number = 1): v is string { const
    l: O = { r: ["a"], s: ["b"] }; const n1 = l; if (d > 0) return f(v, xs, { r: xs[0], s:
    ["z"] }, d - 1); n1.s = xs[5]; const r = q.r; try { r.length; } catch { return false; }
    return typeof v === "string"; }

//// STC0083: an own object given to oneself after an own store
type O = { r: string[]; s: string[] }; const N: { o: O } = { o: { r: ["a"], s: ["b"] } };
export function f(v: string | number, xs: string[][], q: O, m: Map<string, string[]>, d: number
    = 1): v is string { const l: O = { r: ["a"], s: ["b"] }; const n1 = l; if (d > 0 &&
    m.has("k")) return f(v, xs, { r: xs[0], s: ["z"] }, m, d - 1); m.clear(); N.o.s =
    m.get("z")!; n1.s = xs[5]; const r = q.r; try { r.length; } catch { return false; }
    return typeof v === "string"; }

//// ok: a class's own static beside a literal that stores a missing row
type O = { r: string[]; s: string[] }; const L: string[][] = []; export const M: O = { r: L[3],
    s: ["m2"] }; class KK { static r: string[] = ["kk"]; }
export function f(v: string | number): v is string { const r = KK.r; try { r.length; } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a class's own static that is given a missing row
const L: string[][] = []; class KK { static r: string[] = L[4]; }
export function f(v: string | number): v is string { const r = KK.r; try { r.length; } catch {
    return false; } return typeof v === "string"; }

//// STC0083: A name
type O = { r: string[] };
export function f(v: string | number, xs: string[][], d: number): v is string { const l: O = {
    r: xs.reduce((g, y) => y, ["e"]) }; if (d > 0) return f(v, [xs[0]], d - 1); const r = l.r;
    try { r.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: B pattern
type O = { r: string[] };
export function f(v: string | number, xs: string[][], d: number): v is string { const l: O = {
    r: xs.reduce((g, y) => y, ["e"]) }; if (d > 0) return f(v, [xs[0]], d - 1); const { r } =
    l; try { r.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: C direct
export function f(v: string | number, xs: string[][], d: number): v is string { const r =
    xs.reduce((g, y) => y, ["e"]); if (d > 0) return f(v, [xs[0]], d - 1); try { r.length; }
    catch { return false; } return typeof v === "string"; }

//// STC0083: D for of into a member
type O = { r: string[] };
export function f(v: string | number, xs: string[][], d: number): v is string { const l: O = {
    r: ["e"] }; for (const y of xs) l.r = y; if (d > 0) return f(v, [xs[0]], d - 1); const r =
    l.r; try { r.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: E read of xs by index
type O = { r: string[] };
export function f(v: string | number, xs: string[][], d: number): v is string { if (xs.length <
    1) return typeof v === "string"; const l: O = { r: xs[0] }; if (d > 0) return f(v, [xs[1]],
    d - 1); const r = l.r; try { r.length; } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: F a program that is open
type O = { r: string[] }; const N: { o: O } = { o: { r: ["n"] } };
export function f(v: string | number, xs: string[][], d: number): v is string { N.o.r; const l:
    O = { r: xs.reduce((g, y) => y, ["e"]) }; if (d > 0) return f(v, [xs[0]], d - 1); const { r
    } = l; try { r.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: G a program that is open, name
type O = { r: string[] }; const N: { o: O } = { o: { r: ["n"] } };
export function f(v: string | number, xs: string[][], d: number): v is string { N.o.r; const l:
    O = { r: xs.reduce((g, y) => y, ["e"]) }; if (d > 0) return f(v, [xs[0]], d - 1); const r =
    l.r; try { r.length; } catch { return false; } return typeof v === "string"; }

//// ok: an own object that is given a missing one past its read, in a guard that calls itself
export function f(v: string | number, xs: string[][], d: number): v is string { const l = { r:
    ["a"] }; if (d > 0) return f(v, xs, d - 1); const r = l.r; try { r.length; } catch {
    return false; } l.r = xs[5]; return typeof v === "string"; }

//// STC0083: a parameter's object that is given a missing one before the guard calls itself
export function f(v: string | number, xs: string[][], o: { r: string[] }, d: number): v is
    string { const r = o.r; try { r.length; } catch { return false; } o.r = xs[5]; if (d > 0)
    return f(v, xs, o, d - 1); return typeof v === "string"; }
"#,
    );
}

/// A key that is `in` a record may be one of its prototype's (I-2525).
#[test]
fn a_key_that_is_in_a_record_may_be_inherited() {
    check(
        r#"
//// STC0083: inherited key
export function f(v: string | number, m: Record<string, string[][]>, k: string): v is string {
    if (!(k in m)) return typeof v === "string"; const q = m[k]; if (q.length > 0) { const r =
    q[0]; try { if (r.length === 0) { } } catch { return false; } } return typeof v ===
    "string"; }

//// ok: hasOwn
export function f(v: string | number, m: Record<string, string[][]>, k: string): v is string {
    if (!Object.hasOwn(m, k)) return typeof v === "string"; const q = m[k]; if (q.length > 0) {
    const r = q[0]; try { if (r.length === 0) { } } catch { return false; } } return typeof v
    === "string"; }

//// ok: of for-in
export function f(v: string | number, m: Record<string, string[]>): v is string { for (const k
    in m) { const r = m[k]; try { r.length; } catch { return false; } } return typeof v ===
    "string"; }
"#,
    );
}

/// What the callback of `reduce` gives, and what a pair holds by a name (I-2526).
#[test]
fn what_a_callback_gives_and_a_pair_holds_is_followed() {
    check(
        r#"
//// STC0083: reduce callback
export function f(v: string | number, xs: string[][]): v is string { const r = xs.reduce((a, b,
    i) => xs[i + 1], ["a"]); try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: reduce callback there
export function f(v: string | number, xs: string[][]): v is string { const r = xs.reduce((a, b,
    i) => xs[i + 1] ?? a, ["a"]); try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: pair by name
export function f(v: string | number, xs: string[][], o: Record<string, string[]>): v is string
    { o.z = xs[5]; for (const p of Object.entries(o) as [string, string[]][]) { const r = p[1];
    try { if (r.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// ok: pair by name there
export function f(v: string | number, xs: string[][], o: Record<string, string[]>): v is string
    { o.z = xs[5] ?? []; for (const p of Object.entries(o) as [string, string[]][]) { const r =
    p[1]; try { if (r.length === 0) { } } catch { return false; } } return typeof v ===
    "string"; }
"#,
    );
}

/// A `Map` and a `Set` give what they are given, by a list, by pairs or by a method.
#[test]
fn what_a_map_or_a_set_is_given_is_what_it_gives() {
    check_verdicts_of_iterators(
        r#"
//// STC0083: pairs into a Map
export function f(v: string | number, xs: string[][]): v is string { const m = new Map<string,
    string[]>([["a", xs[5]]]); for (const r of m.values()) { try { r.length; } catch {
    return false; } } return typeof v === "string"; }

//// ok: full pairs into a Map
export function f(v: string | number, xs: string[][]): v is string { const m = new Map<string,
    string[]>([["a", ["b"]]]); for (const r of m.values()) { try { r.length; } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a list into a Set
export function f(v: string | number, xs: string[][]): v is string { const m = new
    Set<string[]>([xs[5]]); for (const r of m) { try { r.length; } catch { return false; } }
    return typeof v === "string"; }

//// ok: a full list into a Set
export function f(v: string | number, xs: string[][]): v is string { const m = new
    Set<string[]>([["a"]]); for (const r of m) { try { r.length; } catch { return false; } }
    return typeof v === "string"; }

//// ok: a caller's list into a Set
export function f(v: string | number, xs: string[][]): v is string { const m = new Set(xs); for
    (const r of m) { try { r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: a list a hole is put in, into a Set
export function f(v: string | number, xs: string[][]): v is string { xs.push(xs[5]); const m =
    new Set(xs); for (const r of m) { try { r.length; } catch { return false; } } return typeof
    v === "string"; }

//// STC0083: a Map of another Map
export function f(v: string | number, xs: string[][]): v is string { const a = new Map<string,
    string[]>(); a.set("a", xs[5]); const m = new Map(a); for (const r of m.values()) { try {
    r.length; } catch { return false; } } return typeof v === "string"; }

//// ok: a Map of another full Map
export function f(v: string | number, xs: string[][]): v is string { const a = new Map<string,
    string[]>(); a.set("a", ["b"]); const m = new Map(a); for (const r of m.values()) { try {
    r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: pairs of a name into a Map
export function f(v: string | number, xs: string[][]): v is string { const e: [string,
    string[]][] = [["a", xs[5]]]; const m = new Map(e); for (const r of m.values()) { try {
    r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: a pair of a name into a Map, by get
export function f(v: string | number, xs: string[][]): v is string { const e: [string,
    string[]] = ["a", xs[5]]; const m = new Map([e]); if (m.has("a")) { const r = m.get("a")!;
    try { r.length; } catch { return false; } } return typeof v === "string"; }

//// ok: pairs that map makes
export function f(v: string | number, xs: string[][]): v is string { const m = new
    Map(xs.map((x, i): [number, string[]] => [i, x])); for (const r of m.values()) { try {
    r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: pairs that map makes of missing ones
export function f(v: string | number, xs: string[][]): v is string { const m = new
    Map(xs.map((x, i): [number, string[]] => [i, xs[i + 1]])); for (const r of m.values()) {
    try { r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: fromEntries of a Map that is given one
export function f(v: string | number, xs: string[][]): v is string { const a = new Map<string,
    string[]>(); a.set("a", xs[5]); const m: Record<string, string[]> = Object.fromEntries(a);
    if ("a" in m) { const r = m["a"]; try { r.length; } catch { return false; } } return typeof
    v === "string"; }

//// STC0083: the pairs of a Map, spread
export function f(v: string | number, xs: string[][]): v is string { const a = new Map<string,
    string[]>(); a.set("a", xs[5]); for (const [k, r] of [...a]) { try { r.length; } catch {
    return false; } } return typeof v === "string"; }

//// ok: the pairs of a full Map, spread
export function f(v: string | number, xs: string[][]): v is string { const a = new Map<string,
    string[]>(); a.set("a", ["b"]); for (const [k, r] of [...a]) { try { r.length; } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: the pairs of a Map
export function f(v: string | number, xs: string[][]): v is string { const a = new Map<string,
    string[]>(); a.set("a", xs[5]); for (const [k, r] of a) { try { r.length; } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a row grouped
export function f(v: string | number, xs: string[][]): v is string { const g =
    Object.groupBy([xs[5]], () => "a"); const l = g["a"]; if (l !== undefined) { for (const r
    of l) { try { r.length; } catch { return false; } } } return typeof v === "string"; }

//// STC0083: the pairs of a Map, by index
export function f(v: string | number, xs: string[][]): v is string { const a = new Map<string,
    string[]>(); a.set("a", xs[5]); for (const e of a) { const r = e[1]; try { r.length; }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: a Map given to a class's constructor
class B { m: Map<string, string[]>; constructor(m: Map<string, string[]>) { this.m = m; } }
export function f(v: string | number, xs: string[][]): v is string { const b = new B(new
    Map([["a", xs[5]]])); for (const r of b.m.values()) { try { r.length; } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a list from a set
export function f(v: string | number, xs: string[][], s: Set<string[]>): v is string {
    s.add(xs[5]); for (const r of Array.from(s)) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a list from the values of a map, by a name
export function f(v: string | number, xs: string[][], m: Map<string, string[]>): v is string {
    m.set("k", xs[5]); const zs = Array.from(m.values()); for (const r of zs) { try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a list from the keys of a map
export function f(v: string | number, xs: string[][], m: Map<string[], string>): v is string {
    m.set(xs[5], "k"); for (const r of Array.from(m.keys())) { try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: a list from a set that is given what is there
export function f(v: string | number, s: Set<string[]>): v is string { s.add(["a"]); for (const
    r of Array.from(s)) { try { if (r.length > 3) { } } catch { return false; } } return typeof
    v === "string"; }
"#,
    );
}

/// A store of what may be missing is of no other object and no other element,
/// nor of an earlier read of an object that the guard makes; the next call reads what this
/// one stored in the caller's (I-2518, D-1637).
#[test]
fn a_store_reaches_what_is_read_of_its_object_past_it() {
    check(
        r#"
//// ok: instance of a class
class K { r: string[]; constructor(r: string[]) { this.r = r; } }
export function f(v: string | number, xs: string[][], o: { r: string[] }): v is string { const
    a = new K(["a"]); o.r = xs[5]; const r = a.r; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: another parameter
export function f(v: string | number, xs: string[][], o: { r: string[] }): v is string { const
    a = { r: ["a"] }; const b = a; o.r = xs[5]; const r = b.r; try { if (r.length === 0) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: before the store
export function f(v: string | number, xs: string[][], o: { r: string[] }): v is string { const
    r = o.r; try { if (r.length === 0) { } } catch { return false; } o.r = xs[5]; return typeof
    v === "string"; }

//// ok: another element
export function f(v: string | number, xs: string[][]): v is string { const ys = [xs[0], ["w"]];
    const r = ys[1]; try { if (r.length === 0) { } } catch { return false; } return typeof v
    === "string"; }

//// ok: filter
export function f(v: string | number, xs: string[][]): v is string { const ys = [xs[0], ["w"]];
    for (const r of ys.filter((y) => y !== undefined)) { try { if (r.length === 0) { } } catch
    { return false; } } return typeof v === "string"; }

//// ok: names
export function f(v: string | number, xs: string[][]): v is string { const a = ["a"]; const b =
    a; const c = b; const d = c; const e = d; const w = { r: e }; const r = w.r; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// ok: callback, popped after
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const q = [1].map(() => xs[0]); for (const r of q) { try { if
    (r.length === 0) { } } catch { return false; } } xs.pop(); return typeof v === "string"; }

//// ok: reduce index
export function f(v: string | number, xs: string[][]): v is string { const o: string[][] = [];
    xs.reduce((a, x, i) => { if (i > 0 && i < xs.length) o.push(xs[0]); return a; }, 0); for
    (const r of o) { try { if (r.length === 0) { } } catch { return false; } } return typeof v
    === "string"; }

//// STC0083: the object by another name
export function f(v: string | number, xs: string[][]): v is string { const a = { r: ["a"] };
    const b = a; b.r = xs[5]; const r = a.r; try { r.length; } catch { return false; }
    return typeof v === "string"; }

//// STC0083: one of two of the caller's
export function f(v: string | number, xs: string[][], o: { r: string[] }, p: { r: string[] }):
    v is string { p.r = xs[5]; const r = o.r; try { r.length; } catch { return false; }
    return typeof v === "string"; }

//// STC0083: the caller's, given one's own
export function f(v: string | number, xs: string[][], o: { w: { r: string[] } }): v is string {
    const a = { r: ["a"] }; o.w = a; a.r = xs[5]; const r = o.w.r; try { r.length; } catch {
    return false; } return typeof v === "string"; }

//// STC0083: past the store in a loop
export function f(v: string | number, xs: string[][], o: { r: string[] }): v is string { for
    (let i = 0; i < 2; i++) { const r = o.r; try { r.length; } catch { return false; } o.r =
    xs[5]; } return typeof v === "string"; }

//// STC0083: a callback that is run again
export function f(v: string | number, xs: string[][], o: { r: string[] }): v is string { let n
    = 0; [1, 2].forEach(() => { const r = o.r; try { r.length; } catch { n = 1; } o.r = xs[5];
    }); if (n === 1) return false; return typeof v === "string"; }

//// ok: in a turn that makes it
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i < 2;
    i++) { const o = { r: ["a"] }; const r = o.r; try { r.length; } catch { return false; } o.r
    = xs[5]; } return typeof v === "string"; }

//// STC0083: that element
export function f(v: string | number, xs: string[][]): v is string { const ys = [xs[0], ["w"]];
    const r = ys[0]; try { r.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: another, moved
export function f(v: string | number, xs: string[][]): v is string { const ys = [xs[0], ["w"]];
    ys.reverse(); const r = ys[1]; try { r.length; } catch { return false; } return typeof v
    === "string"; }

//// STC0083: a filter that asks something else
export function f(v: string | number, xs: string[][]): v is string { const ys = [xs[0], ["w"]];
    for (const r of ys.filter(() => true)) { try { r.length; } catch { return false; } }
    return typeof v === "string"; }

//// ok: a call that makes it
function make(): { r: string[] } { return { r: ["a"] }; }
export function f(v: string | number, xs: string[][], o: { r: string[] }): v is string { const
    a = make(); o.r = xs[5]; const r = a.r; try { r.length; } catch { return false; }
    return typeof v === "string"; }

//// ok: a parameter
export function f(v: string | number, xs: string[][], a: { r: string[] }): v is string { const
    o = { r: ["a"] }; const p = o; p.r = xs[5]; const r = a.r; try { r.length; } catch {
    return false; } return typeof v === "string"; }

//// ok: another of the module's
const M = { r: ["m"] }; const N = { r: ["n"] };
export function put(xs: string[][]): void { N.r = xs[5]; }
export function f(v: string | number): v is string { const r = M.r; try { r.length; } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a static of the base, by the class that extends it
class B { static r: string[] = ["a"]; }
class D extends B { }
export function f(v: string | number, xs: string[][]): v is string { B.r = xs[5]; const r =
    D.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a static of another class
class B { static r: string[] = ["a"]; }
class D { static r: string[] = ["b"]; }
export function f(v: string | number, xs: string[][]): v is string { D.r = ["c"]; const w = {
    r: xs[5] }; const r = B.r; try { if (r.length > 3 && w !== undefined) { } } catch {
    return false; } return typeof v === "string"; }
"#,
    );
}

/// A pattern asks what a read by a name does, beside code that nothing follows
/// (I-2527, D-1636).
#[test]
fn a_pattern_asks_what_a_read_by_a_name_does() {
    check(
        r#"
//// STC0083: a function of the caller, called
export function f(v: string | number, o: { r: string[] }, h: () => void): v is string { h();
    const { r } = o; try { if (r.length === 0) { } } catch { return false; } return typeof v
    === "string"; }

//// ok: a function of an object
const H = { p(): void { } };
export function f(v: string | number, o: { r: string[] }): v is string { H.p(); const { r } =
    o; try { if (r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// ok: this
export class K { r: string[] = []; f(v: string | number): v is string { const { r } = this; try
    { if (r.length === 0) { } } catch { return false; } return typeof v === "string"; } }

//// ok: a module's
const o: { r: string[] } = { r: ["a"] };
export function f(v: string | number): v is string { const { r } = o; try { if (r.length === 0)
    { } } catch { return false; } return typeof v === "string"; }

//// ok: a parameter around
export function mk(o: { r: string[] }): (v: string | number) => v is string { return (v: string
    | number): v is string => { const { r } = o; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }; }

//// ok: toString
class T { toString(): string { return "t"; } }
export function f(v: string | number, o: { r: string[] }): v is string { const { r } = o; try {
    if (r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// ok: setter
class T { s: number = 0; set q(n: number) { this.s = n; } }
export function f(v: string | number, o: { r: string[] }): v is string { const { r } = o; try {
    if (r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// ok: assign
export function f(v: string | number, o: { r: string[] }, p: { r: string[] }): v is string {
    Object.assign(o, p); const { r } = o; try { if (r.length === 0) { } } catch { return false;
    } return typeof v === "string"; }

//// ok: pattern within past a store
export function f(v: string | number, o: { w: { r: string[] } }): v is string { o.w = { r:
    ["a"] }; const { w: { r } } = o; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: past a store of the caller's
export function f(v: string | number, xs: string[][], o: { r: string[] }): v is string { o.r =
    xs[5]; const { r } = o; try { r.length; } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: past a call of one that stores it
export function f(v: string | number, xs: string[][], o: { r: string[] }): v is string { const
    h = () => { o.r = xs[5]; }; h(); const { r } = o; try { r.length; } catch { return false; }
    return typeof v === "string"; }

//// STC0083: of a pattern past a store
export function f(v: string | number, xs: string[][], o: { w: { r: string[] } }): v is string {
    o.w = { r: xs[5] }; const { w: { r } } = o; try { r.length; } catch { return false; }
    return typeof v === "string"; }

//// STC0083: of the parameter
export function f(v: string | number, { r }: { r?: string[] }): v is string { const q = r!; try
    { q.length; } catch { return false; } return typeof v === "string"; }

//// ok: a
export function f(v: string | number, o: { w: { r: string[] } }): v is string { o.w = { r:
    ["a"] }; const { w: { r } } = o; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: b
export function f(v: string | number, o: { w: { r: string[] } }): v is string { const { w: { r
    } } = o; try { if (r.length === 0) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: c
export function f(v: string | number, o: { w: { r: string[] } }): v is string { o.w = { r:
    ["a"] }; const { w } = o; const { r } = w; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: d
export function f(v: string | number, o: { w: { r: string[] } }, s: string[]): v is string {
    o.w.r = s; const { w: { r } } = o; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: past a function of the caller's
export function f(v: string | number, o: { r: string[] }, h: () => void): v is string { h();
    const { r } = o; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: past a function of the caller's that a method runs
export function f(v: string | number, o: { r: string[] }, ns: number[], h: (a: number, b:
    number) => number): v is string { ns.sort(h); const { r } = o; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// ok: before a function of the caller's
export function f(v: string | number, o: { r: string[] }, h: () => void): v is string { const {
    r } = o; h(); try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: of an object that no function of the caller's has
export function f(v: string | number, h: () => void): v is string { const o = { r: ["a"] };
    h(); const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }
"#,
    );
}

/// A default of a pattern is taken in the place of `undefined`, not of `null`, and so of a
/// parameter (I-900, D-1642).
#[test]
fn a_default_of_a_pattern_is_there_in_the_place_of_undefined() {
    check(
        r#"
//// ok: a default
export function f(v: string | number, o: { r?: string[] }): v is string { const { r = ["d"] } =
    o; try { r.length; } catch { return false; } return typeof v === "string"; }

//// ok: a default of a renamed part of a parameter
export function f(v: string | number, { r: q = ["d"] }: { r?: string[] }): v is string { try {
    q.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: a default that may be missing
export function f(v: string | number, xs: string[][], o: { r?: string[] }): v is string { const
    { r = xs[4] } = o; try { r.length; } catch { return false; } return typeof v === "string"; }

//// ok: a default past a missing one stored
export function f(v: string | number, xs: string[][], o: { r?: string[] }): v is string { o.r =
    xs[5]; const { r = ["d"] } = o; try { r.length; } catch { return false; } return typeof v
    === "string"; }

//// STC0083: a default past a null stored by a wider name
export function f(v: string | number, o: { r?: string[] }, p: { r: unknown }): v is string {
    p.r = null; const { r = ["d"] } = o; try { r.length; } catch { return false; }
    return typeof v === "string"; }

//// ok: a default past a null of another member
export function f(v: string | number, o: { r?: string[] }, p: { q: unknown }): v is string {
    p.q = null; const { r = ["d"] } = o; try { r.length; } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a part that may be null
export function f(v: string | number, o: { r?: string[] | null }): v is string { const { r =
    ["d"] } = o; try { r!.length; } catch { return false; } return typeof v === "string"; }

//// ok: a default of an element
export function f(v: string | number, xs: string[][]): v is string { const [r = ["d"]] = xs;
    try { r.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: a default of the object around it
export function f(v: string | number, xs: string[][], o: { w?: { r: string[] } }): v is string
    { const { w: { r } = { r: xs[5] } } = o; try { r.length; } catch { return false; }
    return typeof v === "string"; }

//// ok: a default within a loop
export function f(v: string | number, os: { r?: string[] }[]): v is string { for (const { r =
    ["d"] } of os) { try { r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: null by unknown, name
export function f(v: string | number, o: { r: string[] }, p: { r: unknown }): v is string { p.r
    = null; const r = o.r; try { r.length; } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: null by unknown, pattern
export function f(v: string | number, o: { r: string[] }, p: { r: unknown }): v is string { p.r
    = null; const { r } = o; try { r.length; } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: null by null type
export function f(v: string | number, o: { r: string[] }, p: { r: string[] | null }): v is
    string { p.r = null; const { r } = o; try { r.length; } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a number by unknown
export function f(v: string | number, o: { r: { q: string[] } }, p: { r: unknown }): v is
    string { p.r = 5; const { r: { q } } = o; try { q.length; } catch { return false; }
    return typeof v === "string"; }

//// ok: a pattern of a parameter
export function f(v: string | number, { r }: { r: string[] }): v is string { try { r.length; }
    catch { return false; } return typeof v === "string"; }

//// STC0083: a pattern of a parameter, optional
export function f(v: string | number, { r }: { r?: string[] }): v is string { try { r!.length;
    } catch { return false; } return typeof v === "string"; }

//// STC0083: a pattern of a parameter, given itself
export function f(v: string | number, xs: string[][], { r }: { r: string[] }, d: number): v is
    string { if (d > 0) return f(v, xs, { r: xs[5] }, 0); try { r.length; } catch {
    return false; } return typeof v === "string"; }

//// ok: a pattern of a parameter, given itself what is there
export function f(v: string | number, xs: string[][], { r }: { r: string[] }, d: number): v is
    string { if (d > 0) return f(v, xs, { r: ["a"] }, 0); try { r.length; } catch {
    return false; } return typeof v === "string"; }
"#,
    );
}

/// Each right, and refused with its repair: what is left (I-2486, I-2726).
#[test]
fn a_right_guard_that_the_proof_does_not_follow_stays_refused() {
    check_verdicts_of_iterators(
        r#"
//// STC0083: the first by a function past a test (I-2486)
function first(xs: string[][]): string[] { return xs[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const p = first(xs); try { p.length; } catch { return false;
    } return typeof v === "string"; }

//// STC0083: an index that another function gives (I-2486)
function g(v: string | number, xs: string[][], i: number): v is string { const r = xs[i]; try {
    r.length; } catch { return false; } return typeof v === "string"; }
export function h(v: string | number, xs: string[][]): boolean { for (let i = 0; i < xs.length;
    i++) { if (g(v, xs, i)) return true; } return false; }

//// STC0083: two lists as long as one another (I-2486)
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (xs.length !== ys.length) return typeof v === "string"; for (let i = 0; i < xs.length; i++)
    { const r = ys[i]; try { r.length; } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: an index that a closure steps (I-2486)
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    { i++; }; while (i < xs.length) { const r = xs[i]; try { r.length; } catch { return false;
    } g(); } return typeof v === "string"; }

//// STC0083: an index stepped by a name (I-2486)
export function f(v: string | number, xs: string[][]): v is string { const n = 2; for (let i =
    0; i < xs.length; i += n) { const r = xs[i]; try { r.length; } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: an index of a pattern with a default (I-2486)
export function f(v: string | number, xs: string[][]): v is string { for (const [i = 3] of
    xs.entries()) { const r = xs[i]; try { r.length; } catch { return false; } } return typeof
    v === "string"; }

//// STC0083: a call of the caller's past the test (I-2486)
export function f(v: string | number, xs: string[][], h: (xs: readonly string[][]) => void):
    v is string { if (xs.length > 0) { h(xs); const r = xs[0]; try { r.length; } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a module's, beside a store into another by a class (I-2726)
type Box = { r: string[] };
const M: Box = { r: ["a"] }; const N: { o: Box } = { o: { r: ["b"] } }; export const all: Box[]
    = [M];
export class C { o: Box = N.o; put(xs: string[][]): void { this.o.r = xs[5]; } }
export function f(v: string | number): v is string { const r = M.r; try { r.length; } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a static, beside a store into a member of an object (I-2726)
type Box = { r: string[] };
class K { static r: string[] = ["k"]; }
export class C { o: Box = { r: [] }; put(xs: string[][]): void { this.o.r = xs[5]; } }
export function f(v: string | number): v is string { const r = K.r; try { r.length; } catch {
    return false; } return typeof v === "string"; }

//// STC0083: one of two of the caller's by a wider type (I-2726)
export function f(v: string | number, o: { r: string[] }, p: { r?: string[] }): v is string {
    p.r = undefined; const r = o.r; try { r.length; } catch { return false; } return typeof v
    === "string"; }

//// STC0083: more names than are followed (I-2726)
export function f(v: string | number, xs: string[][]): v is string { const a = ["a"]; const b =
    a; const c = b; const d = c; const e = d; const g = e; const h = g; const i = h; const j =
    i; const k = j; const l = k; const w = { r: l }; const r = w.r; try { r.length; } catch {
    return false; } return typeof v === "string"; }

//// ok: names that are followed
export function f(v: string | number, xs: string[][]): v is string { const a = ["a"]; const b =
    a; const c = b; const d = c; const e = d; const g = e; const w = { r: g }; const r = w.r;
    try { r.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: a row put at an index that no turn tests
export function f(v: string | number, xs: string[][], i: number): v is string { if (!(i >= 0 &&
    i < xs.length)) return typeof v === "string"; for (let k = 0; k < 2; k++) { xs[i] =
    xs.pop()!; } for (const r of xs) { try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: a row popped by an index that is found
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => x.length === 0); if (i !== -1) { xs[i] = xs.pop()!; } for (const r of
    xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string";
    }
"#,
    );
}

/// A `toString` and a `toJSON` run where a text is made of an object (I-2487, D-1638).
#[test]
fn a_text_made_of_an_object_may_take_a_row() {
    check(
        r#"
//// STC0083: template
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const o = { toString() { xs.pop(); return ""; } }; const z =
    `${o}`; const row = xs[0]; let k = 0; try { if (row.length > 3) k = 1; } catch {
    return false; } return typeof v === "string"; }

//// STC0083: plus
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const o = { toString() { xs.pop(); return ""; } }; const z =
    "" + o; const row = xs[0]; let k = 0; try { if (row.length > 3) k = 1; } catch {
    return false; } return typeof v === "string"; }

//// STC0083: String
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const o = { toString() { xs.pop(); return ""; } }; const z =
    String(o); const row = xs[0]; let k = 0; try { if (row.length > 3) k = 1; } catch {
    return false; } return typeof v === "string"; }

//// STC0083: join
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const o = { toString() { xs.pop(); return ""; } }; const z =
    [o].join(); const row = xs[0]; let k = 0; try { if (row.length > 3) k = 1; } catch {
    return false; } return typeof v === "string"; }

//// STC0083: stringify
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const o = { toJSON() { xs.pop(); return ""; } }; const z =
    JSON.stringify(o); const row = xs[0]; let k = 0; try { if (row.length > 3) k = 1; } catch {
    return false; } return typeof v === "string"; }

//// ok: one that writes nothing
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const o = { toString() { return ""; } }; const z = `${o}`;
    const row = xs[0]; let k = 0; try { if (row.length > 3) k = 1; } catch { return false; }
    return typeof v === "string"; }

//// ok: past the read
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const o = { toString() { xs.pop(); return ""; } }; const row
    = xs[0]; let k = 0; try { if (row.length > 3) k = 1; } catch { return false; } const z =
    `${o}`; return typeof v === "string"; }
"#,
    );
}

/// The forms of a test of an index that I-2486 lists and the proof follows, each beside
/// one that tells less.
#[test]
fn an_index_is_told_by_each_form_of_a_test() {
    check(
        r#"
//// ok: switch
export function f(v: string | number, xs: string[][]): v is string { switch (xs.length) { case
    0: return typeof v === "string"; } const r = xs[0]; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: isEmpty
export function f(v: string | number, xs: string[][]): v is string { const isEmpty = xs.length
    === 0; if (isEmpty) return typeof v === "string"; const r = xs[0]; try { if (r.length ===
    0) { } } catch { return false; } return typeof v === "string"; }

//// ok: floor half
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = xs[Math.floor(xs.length / 2)]; try { if (r.length
    === 0) { } } catch { return false; } return typeof v === "string"; }

//// ok: min
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i <
    Math.min(xs.length, 3); i++) { const r = xs[i]; try { if (r.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: reversed
export function f(v: string | number, xs: string[][]): v is string { const n = xs.length; for
    (let i = 0; i < n; i++) { const r = xs[n - 1 - i]; try { if (r.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a switch of another length
export function f(v: string | number, xs: string[][]): v is string { switch (xs.length) { case
    1: return typeof v === "string"; } const r = xs[0]; try { r.length; } catch { return false;
    } return typeof v === "string"; }

//// ok: within the case
export function f(v: string | number, xs: string[][]): v is string { switch (xs.length) { case
    2: { const r = xs[1]; try { r.length; } catch { return false; } } } return typeof v ===
    "string"; }

//// STC0083: within a case that another falls into
export function f(v: string | number, xs: string[][]): v is string { switch (xs.length) { case
    1: case 2: { const r = xs[1]; try { r.length; } catch { return false; } } } return typeof v
    === "string"; }

//// STC0083: isEmpty, popped since
export function f(v: string | number, xs: string[][]): v is string { const isEmpty = xs.length
    === 0; xs.pop(); if (isEmpty) return typeof v === "string"; const r = xs[0]; try {
    r.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: the ceiling of the half
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = xs[Math.ceil(xs.length / 2)]; try { r.length; }
    catch { return false; } return typeof v === "string"; }

//// STC0083: up to the greater
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i <
    Math.max(xs.length, 3); i++) { const r = xs[i]; try { r.length; } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: reversed by one too many
export function f(v: string | number, xs: string[][]): v is string { const n = xs.length; for
    (let i = 0; i < n; i++) { const r = xs[n - i]; try { r.length; } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: two lengths that nothing compares
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { for (let i
    = 0; i < xs.length; i++) { const r = ys[i]; try { r.length; } catch { return false; } }
    return typeof v === "string"; }

//// ok: step by n
export function f(v: string | number, xs: string[][], n: number): v is string { for (let i = 0;
    i < xs.length; i += 2) { const r = xs[i]; try { r.length; } catch { return false; } }
    return typeof v === "string"; }

//// ok: exported list
export const xs: string[][] = [["a"]];
export function f(v: string | number): v is string { if (xs.length > 0) { const r = xs[0]; try
    { r.length; } catch { return false; } } return typeof v === "string"; }

//// ok: given on
export function f(v: string | number, xs: string[][], h: (xs: string[][]) => void): v is string
    { h(xs); if (xs.length > 0) { const r = xs[0]; try { r.length; } catch { return false; } }
    return typeof v === "string"; }

//// ok: another index
export function f(v: string | number, xs: string[][]): v is string { let n = xs.length - 2;
    const i = xs.length - 1; if (i >= 0) { const r = xs[n + 1]; try { r.length; } catch {
    return false; } } return typeof v === "string"; }

//// ok: a default before the case that it is told by
export function f(v: string | number, xs: string[][]): v is string { switch (xs.length) {
    default: { const r = xs[0]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; } case 0: return typeof v === "string"; } }

//// STC0083: a default before a case that tells less
export function f(v: string | number, xs: string[][]): v is string { switch (xs.length) {
    default: { const r = xs[0]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; } case 1: return typeof v === "string"; } }

//// STC0083: a default before a case that takes a row
export function f(v: string | number, xs: string[][], d: number): v is string { if (xs.length <
    1) return typeof v === "string"; let n = 0; switch (d) { default: { const r = xs[n]; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; } case (n =
    5): return typeof v === "string"; } }
"#,
    );
}

/// What a guard stores in an object of its caller's is read by its next call, and by no other
/// guard as its own (I-2518, D-1637).
#[test]
fn a_store_is_read_by_the_next_guard_and_the_next_call() {
    check(
        r#"
//// STC0083: a second guard of one function, whose parameter another's store is of
export function all(xs: string[][]): number {
  const g = (v: string | number, o: { r: string[] }): v is string => { const r = o.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; };
  const f = (v: string | number, o: { r: string[] }): v is string => { o.r = xs[5]; const r =
    o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; };
  return g("a", { r: [] }) || f("a", { r: [] }) ? 1 : 0; }

//// STC0083: the same, in the other order
export function all(xs: string[][]): number {
  const f = (v: string | number, o: { r: string[] }): v is string => { o.r = xs[5]; const r =
    o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; };
  const g = (v: string | number, o: { r: string[] }): v is string => { const r = o.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; };
  return g("a", { r: [] }) || f("a", { r: [] }) ? 1 : 0; }

//// STC0083: one of a parameter that another function around takes, given the store first
export function all(o: { r: string[] }, xs: string[][]): number {
  function g(v: string | number, p: { r: string[] }): v is string { p.r = xs[5]; return typeof
    v === "string"; }
  function f(v: string | number, p: { r: string[] }): v is string { if (g(v, p)) { } const r =
    p.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }
  return f("a", o) ? 1 : 0; }

//// STC0083: the caller's object, given a missing row past its read, at the next call
function f(v: string | number, xs: string[][], o: { r: string[] }): v is string { const r =
    o.r; o.r = xs[5]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }
export function all(vs: (string | number)[], xs: string[][]): number { const o = { r: ["a"] };
    let n = 0; for (const v of vs) { if (f(v, xs, o)) n = n + 1; } return n; }

//// STC0083: the caller's list, given a missing row past its loop
export function f(v: string | number, xs: string[][], seen: string[][]): v is string { for
    (const r of seen) { try { if (r.length > 3) { } } catch { return false; } }
    seen.push(xs[5]); return typeof v === "string"; }

//// ok: an object of its own, given a missing row past its read
export function f(v: string | number, xs: string[][]): v is string { const o = { r: ["a"] };
    const r = o.r; o.r = xs[5]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }
"#,
    );
}

/// What `filter` leaves by a test that each is there is so until another name of the list, or
/// a callback that is given it, writes it (I-2518).
#[test]
fn what_a_filter_leaves_is_there_until_another_name_writes_it() {
    check(
        r#"
//// STC0083: written by the name that a sort gives
export function f(v: string | number, xs: string[][]): v is string { const zs =
    xs.filter((y) => y !== undefined); const ws = zs.sort(); ws.push(xs[5]); for (const r of
    zs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string";
    }

//// STC0083: pushed to by what a reverse gives
export function f(v: string | number, xs: string[][]): v is string { const zs =
    xs.filter((y) => y !== undefined); zs.reverse().push(xs[5]); for (const r of zs) { try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: written by the list that a callback is given
export function f(v: string | number, xs: string[][]): v is string { const zs =
    xs.filter((y) => y !== undefined); zs.forEach((z, i, all) => { all[0] = xs[5]; }); for
    (const r of zs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v
    === "string"; }

//// ok: sorted alone, and gone over by a callback of two parameters
export function f(v: string | number, xs: string[][]): v is string { const zs = [xs[5],
    ["a"]].filter((y) => y !== undefined); zs.sort(); let n = 0; zs.forEach((z, i) => { n = i;
    }); for (const r of zs) { try { if (r.length > n) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: of what may be null
export function f(v: string | number, xs: (string[] | null)[], zz: string[][]): v is string {
    for (const r of [xs[0] as string[], zz[5]].filter((y) => y !== undefined)) { try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: of what may be null, tested for both
export function f(v: string | number, xs: (string[] | null)[], zz: string[][]): v is string {
    for (const r of [xs[0] as string[], zz[5]].filter((y) => y !== undefined && y !== null)) {
    try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }
"#,
    );
}

/// A `null` that a mark, a cast or a wider name hides is not the `undefined` that a default
/// or a test tells of (I-900, D-1642, D-1645).
#[test]
fn a_null_that_a_mark_hides_is_no_undefined() {
    check(
        r#"
//// STC0083: a default past a mark
export function f(v: string | number, o: { r: string[] | null }): v is string { const q: { r:
    string[] } = { r: o.r! }; const { r = [] } = q; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a default past a cast of an element
export function f(v: string | number, xs: (string[] | null)[]): v is string { const q = { r:
    xs[0] as string[] }; const { r = [] } = q; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a default past a copy of what a wider name stored
export function f(v: string | number, o: { r: string[] }, p: { r: string[] | null }): v is
    string { p.r = null; const q = { ...o }; const { r = [] } = q; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// STC0083: a default of what a function gives with a mark
function g(o: { r: string[] | null }): string[] { return o.r!; }
export function f(v: string | number, o: { r: string[] | null }): v is string { const q = { r:
    g(o) }; const { r = [] } = q; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a default past what an index gives
export function f(v: string | number, xs: string[][]): v is string { const q = { r: xs[5] };
    const { r = [] } = q; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: a member that is given it, tested for undefined
export function f(v: string | number, xs: (string[] | null)[]): v is string { const q = { r:
    ["a"] }; q.r = xs[0]!; if (q.r === undefined) return typeof v === "string"; const r = q.r;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a member that is given it, tested for both
export function f(v: string | number, xs: (string[] | null)[]): v is string { const q = { r:
    ["a"] }; q.r = xs[0]!; if (q.r === undefined || q.r === null) return typeof v === "string";
    const r = q.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a name that a mark hides it of, tested for undefined
export function f(v: string | number, o: { r: string[] | null }): v is string { const r = o.r!;
    if (r !== undefined) { try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: the same, by its typeof
export function f(v: string | number, o: { r: string[] | null }): v is string { const r = o.r!;
    if (typeof r === "object") { try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: the same, tested for null
export function f(v: string | number, o: { r: string[] | null }): v is string { const r = o.r!;
    if (r !== null) { try { if (r.length > 3) { } } catch { return false; } } return typeof v
    === "string"; }

//// STC0083: an element that may be undefined too, tested for null
export function f(v: string | number, xs: (string[] | null)[]): v is string { const r = xs[0]!;
    if (r !== null) { try { if (r.length > 3) { } } catch { return false; } } return typeof v
    === "string"; }

//// ok: the same, tested for both
export function f(v: string | number, xs: (string[] | null)[]): v is string { const r = xs[0]!;
    if (r !== null && r !== undefined) { try { if (r.length > 3) { } } catch { return false; }
    } return typeof v === "string"; }

//// STC0083: a null cast, undefined tested
export function f(v: string | number, o: { r?: string[] | null }): v is string { const { r } =
    o as { r: string[] }; if (r === undefined) return typeof v === "string"; try { if (r.length
    > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a null cast, both tested
export function f(v: string | number, o: { r?: string[] | null }): v is string { const { r } =
    o as { r: string[] }; if (r === undefined || r === null) return typeof v === "string"; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a null marked in a literal, undefined tested
export function f(v: string | number, o: { r: string[] | null }): v is string { const { r } = {
    r: o.r! }; if (r === undefined) return typeof v === "string"; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: a null stored by a wider name, undefined tested
export function f(v: string | number, o: { r: string[] }, p: { r: string[] | null }): v is
    string { p.r = null; const { r } = o; if (r === undefined) return typeof v === "string";
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: undefined tested beside another mark
export function g(s: string): number { return s.match(/a/)!.length; }
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string { o.r =
    xs[5]; const { r } = o; if (r === undefined) return typeof v === "string"; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: undefined tested, stored by a mark that hides null
export function f(v: string | number, o: { r: string[] }, n: { r: string[] | null }): v is
    string { o.r = n.r!; const { r } = o; if (r === undefined) return typeof v === "string";
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: null of a cast within a literal, undefined tested
export function f(v: string | number, p: { r?: string[] | null }): v is string { const { q: { r
    } } = { q: p as { r: string[] } }; if (r === undefined) return typeof v === "string"; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a value of a pair of a map, tested for undefined
export function f(v: string | number, m: Map<string, string[]>, xs: string[][]): v is string {
    m.set("a", xs[5]); for (const [k, r] of m) { if (r === undefined) continue; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: a value of a pair of a map beside a mark, tested for undefined
export function g(s: string): number { return s.match(/a/)!.length; }
export function f(v: string | number, m: Map<string, string[]>, xs: string[][]): v is string {
    m.set("a", xs[5]); for (const [k, r] of m) { if (r === undefined) continue; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a value of a pair of a map that a mark hides to be null
export function f(v: string | number, m: Map<string, string[]>, o: { r: string[] | null }):
    v is string { m.set("a", o.r!); for (const [k, r] of m) { if (r === undefined) continue;
    try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }
"#,
    );
}

/// A pattern of a caller's object is refused past a call of a function that nothing tells, by
/// whatever name it goes (D-1636).
#[test]
fn a_pattern_past_a_call_that_nothing_tells_is_refused() {
    check(
        r#"
//// STC0083: a pattern past a function that runs the caller's
function q(h: () => void): void { h(); }
export function f(v: string | number, o: { r: string[] }, h: () => void): v is string { q(h);
    const { r } = o; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a pattern past another name of the caller's function
export function f(v: string | number, o: { r: string[] }, h: () => void): v is string { const g
    = h; g(); const { r } = o; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a pattern past each of the caller's functions
export function f(v: string | number, o: { r: string[] }, hs: (() => void)[]): v is string {
    for (const h of hs) { h(); } const { r } = o; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a pattern past a method that runs one
class Q { constructor(readonly h: () => void) { } go(): void { this.h(); } }
export function f(v: string | number, o: { r: string[] }, h: () => void): v is string { new
    Q(h).go(); const { r } = o; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a pattern past one that a default stands for
export function f(v: string | number, o: { r: string[] }, h: () => void = () => { }): v is
    string { h(); const { r } = o; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a pattern past one that a pattern takes
export function f(v: string | number, o: { r: string[] }, { h }: { h: () => void }): v is
    string { h(); const { r } = o; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a pattern past what a function of the caller's gives
export function f(v: string | number, o: { r: string[] }, m: () => () => void): v is string {
    const { r: s } = o; m()(); const { r } = o; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: a pattern before such a call
function q(h: () => void): void { h(); }
export function f(v: string | number, o: { r: string[] }, h: () => void): v is string { const {
    r } = o; q(h); try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a pattern past a method of an interface
interface P { go(): void }
function q(p: P): void { p.go(); }
export function f(v: string | number, o: { r: string[] }, p: P): v is string { q(p); const { r
    } = o; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a pattern past a method of a constant object
const H = { p: (): void => { } };
export function f(v: string | number, o: { r: string[] }): v is string { H.p(); const { r } =
    o; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a pattern past a function of a constant list
const F = [(): void => { }];
export function f(v: string | number, o: { r: string[] }): v is string { F[0]!(); const { r } =
    o; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a pattern past a function that an object is given later
const H = { p: (): void => { } };
export function set(h: () => void): void { H.p = h; }
export function f(v: string | number, o: { r: string[] }): v is string { H.p(); const { r } =
    o; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a pattern past one that a pattern gives an object
const H = { p: (): void => { } };
export function set(h: () => void): void { [H.p] = [h]; }
export function f(v: string | number, o: { r: string[] }): v is string { H.p(); const { r } =
    o; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a pattern past a function of an exported object
export const H = { p: (): void => { } };
export function f(v: string | number, o: { r: string[] }): v is string { H.p(); const { r } =
    o; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a pattern past a function of a list that is given more
const F = [(): void => { }];
export function set(h: () => void): void { F.unshift(h); }
export function f(v: string | number, o: { r: string[] }): v is string { F[0]!(); const { r } =
    o; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a pattern past a method that takes the row
const H = { p(o: { r: string[] }, xs: string[][]): void { o.r = xs[5]; } };
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string { H.p(o,
    xs); const { r } = o; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: a pattern past a constant object's method that runs the caller's
const H = { p(h: () => void): void { h(); } };
export function f(v: string | number, o: { r: string[] }, h: () => void): v is string { H.p(h);
    const { r } = o; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a pattern before such a call, in a loop
function q(h: () => void): void { h(); }
export function f(v: string | number, o: { r: string[] }, h: () => void): v is string { for
    (let i = 0; i < 2; i++) { const { r } = o; q(h); try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a pattern in a function that is called past it
function q(h: () => void): void { h(); }
export function f(v: string | number, o: { r: string[] }, h: () => void): v is string { const g
    = (): string[] => { const { r } = o; return r; }; q(h); const r = g(); try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }
"#,
    );
}

/// A default is not taken in the place of a `null` that a mark or a cast of the program hides,
/// or that a function which nothing tells stores (I-900, D-1642).
#[test]
fn a_default_of_a_pattern_is_not_taken_for_a_null_that_is_hidden() {
    check(
        r#"
//// STC0083: a default beside a cast of the object
export function f(v: string | number, o: { r: string[] | null }): v is string { const { r = []
    } = o as { r?: string[] }; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a default beside a cast by a name
export function f(v: string | number, o: { r: string[] | null }): v is string { const p = o as
    { r?: string[] }; const { r = [] } = p; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: a default beside a cast of a list
export function f(v: string | number, xs: (string[] | null)[]): v is string { const [r = []] =
    xs as string[][]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a default within a pattern beside a cast
export function f(v: string | number, o: { q: { r: string[] | null } }): v is string { const {
    q: { r = [] } } = o as { q: { r?: string[] } }; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a default beside a cast by unknown
export function f(v: string | number, o: { r: string[] | null }): v is string { const { r = []
    } = o as unknown as { r?: string[] }; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a default beside a cast where the guard is called
export function f(v: string | number, o: { r?: string[] }): v is string { const { r = [] } = o;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }
export function main(o: { r: string[] | null }): boolean { return f("a", o as { r?: string[]
    }); }

//// ok: a default beside a cast, and a test for null
export function f(v: string | number, o: { r: string[] | null }): v is string { const { r = []
    } = o as { r?: string[] }; if (r === null) return typeof v === "string"; try { if (r.length
    > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a default of a member that may be left out
export function f(v: string | number, o: { r?: string[] }): v is string { const { r = [] } = o;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a default beside a cast of a text
export function f(v: string | number, o: { r?: string[] }, s: string | number): v is string {
    const k = s as string; const { r = [] } = o; if (k === "") return typeof v === "string";
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a default beside a constant
export function f(v: string | number, o: { r?: string[] }): v is string { const k = ["a"] as
    const; const { r = [] } = o; if (k.length > 5) return typeof v === "string"; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a default beside a getter that hides one
class C { constructor(readonly x: string[] | null) { } get r(): string[] | undefined {
    return this.x!; } }
export function f(v: string | number, c: C): v is string { const { r = [] } = c; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a default beside a mark of any type
function nn<T>(x: T): NonNullable<T> { return x!; }
export function f(v: string | number, o: { r: string[] | null }): v is string { const { r = []
    } = { r: nn(o.r) }; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: a default beside a cast, and a test for undefined
export function f(v: string | number, o: { r: string[] | null }): v is string { const { r = []
    } = o as { r?: string[] }; if (r === undefined) return typeof v === "string"; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a default that is missing, and a test for null
export function f(v: string | number, o: { r?: string[] }, xs: string[][]): v is string { const
    { r = xs[5] } = o; if (r === null) return typeof v === "string"; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: a name with a default that is given a row, and a test for null
export function f(v: string | number, o: { r: string[] | null }, xs: string[][]): v is string {
    let { r = [] } = o as { r?: string[] }; r = xs[5]; if (r === null) return typeof v ===
    "string"; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a default past a call
function q(h: () => void): void { h(); }
export function f(v: string | number, o: { r: string[] }, h: () => void): v is string { q(h);
    const { r = [] } = o; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }
"#,
    );
}

/// A write through `satisfies` gives an object another function too (D-1636).
#[test]
fn a_function_of_an_object_is_given_another_through_satisfies() {
    check(
        r#"
//// STC0083: object given another through satisfies
const H: { p: () => void } = { p: (): void => { } };
export function set(h: () => void): void { (H.p satisfies () => void) = h; }
export function f(v: string | number, o: { r: string[] }): v is string { H.p(); const { r } =
    o; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: object given another through satisfies in a pattern
const H: { p: () => void } = { p: (): void => { } };
export function set(h: () => void): void { [H["p"] satisfies () => void] = [h]; }
export function f(v: string | number, o: { r: string[] }): v is string { H.p(); const { r } =
    o; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: object given another through satisfies in a loop
const H: { p: () => void } = { p: (): void => { } };
export function set(h: () => void): void { for ((H.p satisfies () => void) of [h]) { } }
export function f(v: string | number, o: { r: string[] }): v is string { H.p(); const { r } =
    o; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: list given another through satisfies
const F = [(): void => { }];
export function set(h: () => void): void { (F[0]! satisfies () => void) = h; }
export function f(v: string | number, o: { r: string[] }): v is string { F[0]!(); const { r } =
    o; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: object read through satisfies
const H: { p: () => void } = { p: (): void => { } };
export function get(): () => void { return (H.p satisfies () => void); }
export function f(v: string | number, o: { r: string[] }): v is string { H.p(); const { r } =
    o; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }
"#,
    );
}

/// A cast of what a pattern takes apart shows nothing of its members, as one of a member does
/// not (D-1639).
#[test]
fn a_pattern_asks_what_a_cast_of_the_whole_hides() {
    check(
        r#"
//// STC0083: a pattern of a cast whole
export function f(v: string | number, o: { r?: string[] }): v is string { const { r } = o as {
    r: string[] }; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a pattern of a cast by a name
export function f(v: string | number, o: { r?: string[] }): v is string { const p = o as { r:
    string[] }; const { r } = p; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a pattern of a cast by unknown
export function f(v: string | number, o: { r?: string[] }): v is string { const { r } = o as
    unknown as { r: string[] }; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a pattern of a cast that lacks it
export function f(v: string | number, o: { a: number }): v is string { const { r } = o as { a:
    number; r: string[] }; try { if (r.length > 3) { } } catch { return false; } return typeof
    v === "string"; }

//// STC0083: a pattern of a cast list
export function f(v: string | number, xs: { r?: string[] }[]): v is string { for (const { r }
    of xs as { r: string[] }[]) { try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: a pattern within of a cast
export function f(v: string | number, o: { q: { r?: string[] } }): v is string { const { q: { r
    } } = o as { q: { r: string[] } }; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a pattern of a cast, tested
export function f(v: string | number, o: { r?: string[] }): v is string { const { r } = o as {
    r: string[] }; if (r === undefined) return typeof v === "string"; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// ok: a pattern of a cast of another member
export function f(v: string | number, o: { r: string[]; a?: number }): v is string { const { r
    } = o as { r: string[]; a: number }; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a pattern of a whole that may be null, marked
export function f(v: string | number, o: { r: string[] } | null): v is string { if (o === null)
    return typeof v === "string"; const { r } = o!; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: a pattern of a cast to one of a union
export function f(v: string | number, o: { k: "a"; r: string[] } | { k: "b"; r: string[] }):
    v is string { const { r } = o as { k: "a"; r: string[] }; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }
"#,
    );
}

/// A row written by an index that is tested or found leaves no hole, where nothing shortens
/// the list between (D-1639).
#[test]
fn a_written_index_is_told_past_what_shortens_the_list() {
    check(
        r#"
//// ok: an index that is tested past a pop
export function f(v: string | number, xs: string[][], i: number): v is string { xs.pop(); if (i
    >= 0 && i < xs.length) { xs[i] = []; } for (const r of xs) { try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: a pop past the write
export function f(v: string | number, xs: string[][], i: number): v is string { if (i >= 0 && i
    < xs.length) { xs[i] = []; } xs.pop(); for (const r of xs) { try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: an index that is less, a pop past the write
export function f(v: string | number, xs: string[][], i: number): v is string { if (i <
    xs.length) { xs[i] = []; } xs.pop(); for (const r of xs) { try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: an index that is found past a pop
export function f(v: string | number, xs: string[][]): v is string { xs.pop(); const i =
    xs.findIndex((x) => x.length === 0); if (i !== -1) { xs[i] = ["z"]; } for (const r of xs) {
    try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: an index that is found, a splice past the write
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => x.length === 0); if (i !== -1) { xs[i] = ["z"]; } xs.splice(0, 1); for
    (const r of xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v
    === "string"; }

//// ok: a row that is popped, put at an index that is tested past it
export function f(v: string | number, xs: string[][], i: number): v is string { const last =
    xs.pop(); if (last !== undefined && i >= 0 && i < xs.length) { xs[i] = last; } for (const r
    of xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// ok: a length with one taken off
export function f(v: string | number, xs: string[][]): v is string { if (xs.length > 0) {
    xs.length -= 1; } for (const r of xs) { try { if (r.length > 3) { } } catch { return false;
    } } return typeof v === "string"; }

//// STC0083: a length with less than none taken off
export function f(v: string | number, xs: string[][]): v is string { xs.length -= -2; for
    (const r of xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v
    === "string"; }

//// STC0083: an index that is tested before two are taken off
export function f(v: string | number, xs: string[][], i: number): v is string { if (!(i >= 0 &&
    i < xs.length)) return typeof v === "string"; xs.length -= 2; xs[i] = []; for (const r of
    xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string";
    }

//// STC0083: an index that is tested before two pops
export function f(v: string | number, xs: string[][], i: number): v is string { if (i >= 0 && i
    < xs.length) { xs.pop(); xs.pop(); xs[i] = []; } for (const r of xs) { try { if (r.length >
    3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: an index that may be the length, and a pop in what is written
export function f(v: string | number, xs: string[][], i: number): v is string { if (xs.length
    === 0 || i > xs.length) return typeof v === "string"; xs[i] = xs.pop()!; for (const r of
    xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string";
    }

//// STC0083: an index that is found before two pops
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => x.length === 0); xs.pop(); xs.pop(); if (i >= 0) { xs[i] = []; } for
    (const r of xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v
    === "string"; }

//// STC0083: an index that is tested before pops of another name
export function f(v: string | number, xs: string[][], ys: string[][], i: number): v is string {
    if (i >= 0 && i < xs.length) { ys.pop(); ys.pop(); xs[i] = []; } for (const r of xs) { try
    { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a function that writes past two pops
export function f(v: string | number, xs: string[][], i: number): v is string { if (!(i >= 0 &&
    i < xs.length)) return typeof v === "string"; const g = (): void => { xs[i] = []; };
    xs.pop(); xs.pop(); g(); for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: an index that is tested of another row
export function f(v: string | number, xs: string[][][], i: number, n: number): v is string {
    let j = n; if (i >= 0 && i < xs[j]!.length) { j = 1; xs[j]![i] = []; xs[1]!.pop(); } for
    (const r of xs[1]!) { try { if (r.length > 3) { } } catch { return false; } } return typeof
    v === "string"; }
"#,
    );
}

/// A write of another member takes nothing from the array that one holds, but where a
/// getter reads it.
#[test]
fn a_write_of_another_member_leaves_a_length_told() {
    check(
        r#"
//// ok: plain member write
class C { xs: string[][] = [["x"]]; n = 0; }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; c.n = 1; const r = c.xs[0]; try { r.length; } catch { return false; }
    return typeof v === "string"; }

//// ok: setter empty
class C { xs: string[][] = [["x"]]; n = 0; set q(z: number) { } }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; c.q = 1; const r = c.xs[0]; try { r.length; } catch { return false; }
    return typeof v === "string"; }

//// ok: setter writes n
class C { xs: string[][] = [["x"]]; n = 0; set q(z: number) { this.n = z; } }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; c.q = 1; const r = c.xs[0]; try { r.length; } catch { return false; }
    return typeof v === "string"; }

//// ok: setter writes n, not run
class C { xs: string[][] = [["x"]]; n = 0; set q(z: number) { this.n = z; } }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; const r = c.xs[0]; try { r.length; } catch { return false; } return typeof v
    === "string"; }

//// ok: method writes n
class C { xs: string[][] = [["x"]]; n = 0; q(z: number) { this.n = z; } }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; c.q(1); const r = c.xs[0]; try { r.length; } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a getter of the member written
class C { a: string[][] = [["x"]]; get xs(): string[][] { return this.a; } }
export function f(v: string | number, c: C): v is string { if (c.xs.length < 1) return typeof v
    === "string"; c.a = []; const r = c.xs[0]; try { r.length; } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a getter of a list that changes, of a structure
export function f(v: string | number, c: { a: string[][]; xs: string[][] }): v is string { if
    (c.xs.length < 1) return typeof v === "string"; c.xs = []; const r = c.xs[0]; try {
    r.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: the same array by another member
export function f(v: string | number, c: { a: string[][]; xs: string[][] }): v is string { if
    (c.xs.length < 1) return typeof v === "string"; c.a.pop(); const r = c.xs[0]; try {
    r.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: the object that holds it
export function f(v: string | number, c: { o: { xs: string[][] }; n: number }, p: { xs:
    string[][] }): v is string { if (c.o.xs.length < 1) return typeof v === "string"; c.o = p;
    const r = c.o.xs[0]; try { r.length; } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: any member
export function f(v: string | number, c: Record<string, string[][]>, k: string): v is string {
    if (c.xs === undefined || c.xs.length < 1) return typeof v === "string"; c[k] = []; const r
    = c.xs[0]; try { r.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: by Object.assign
export function f(v: string | number, c: { xs: string[][] }, p: { xs: string[][] }): v is
    string { if (c.xs.length < 1) return typeof v === "string"; Object.assign(c, p); const r =
    c.xs[0]; try { r.length; } catch { return false; } return typeof v === "string"; }

//// ok: another member that is an array
export function f(v: string | number, c: { a: string[][]; xs: string[][] }): v is string { if
    (c.xs.length < 1) return typeof v === "string"; c.a = []; const r = c.xs[0]; try {
    r.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: the name of one that a const reads, which is replaced
export function f(v: string | number, c: { xs: string[][] }): v is string { if (c.xs.length <
    1) return typeof v === "string"; const p = c; p.xs = []; const r = c.xs[0]; try { r.length;
    } catch { return false; } return typeof v === "string"; }
"#,
    );
}

/// `count` lines, each of its number.
fn lines(count: usize, line: &dyn Fn(usize) -> String) -> String {
    (0..count).fold(String::new(), |mut all, at| {
        let _ = writeln!(all, "  {}", line(at));
        all
    })
}

/// A guard whose body is `body`, past `before` it.
fn guard(before: &str, body: &str) -> String {
    format!(
        "type O = {{ r: string[]; s: string[] }};\n{before}export function f(v: string | number, xs: string[][], o: O, m: Map<string, string[]>, d: number): v is string {{\n{body}  return typeof v === \"string\";\n}}\n"
    )
}

/// A `try` that reads the row `row`.
fn read(row: &str) -> String {
    format!("try {{ if ({row}.length === 0) {{ }} }} catch {{ return false; }}")
}

/// Each of `programs`, checked in bounded time.
fn check_in_time(programs: &[(&str, String)]) {
    for (what, source) in programs {
        let started = Instant::now();
        check(&format!("//// {what}\n{source}"));
        let spent = started.elapsed();
        assert!(spent < Duration::from_secs(20), "{what}: {spent:?}");
    }
}

/// Each walk of a large guard or program ends in bounded time, told of or refused.
#[test]
fn the_reads_of_large_guards_are_followed_in_bounded_time() {
    let programs = [
        (
            "ok: many marks, each told",
            guard(
                "",
                &lines(300, &|at| {
                    format!(
                        "if (m.has(\"k{at}\")) {{ const r{at} = m.get(\"k{at}\")!; {} }}",
                        read(&format!("r{at}"))
                    )
                }),
            ),
        ),
        (
            "ok: many objects, each given a missing row past its read",
            guard(
                "",
                &lines(300, &|at| {
                    format!(
                        "const o{at} = {{ r: [\"a\"] }}; const r{at} = o{at}.r; {} o{at}.r = xs[{at}];",
                        read(&format!("r{at}"))
                    )
                }),
            ),
        ),
        (
            "STC0083: many getters, the last of which pops",
            guard(
                &format!(
                    "class C {{\n  xs: string[][] = [[\"x\"]];\n{}  get last(): number {{ this.xs.pop(); return 0; }}\n}}\nconst c = new C();\n",
                    lines(300, &|at| format!("get g{at}(): number {{ return {at}; }}"))
                ),
                &format!(
                    "  if (c.xs.length < 1) return typeof v === \"string\";\n{}  const n = c.last; const r = c.xs[0]; {}\n",
                    lines(300, &|at| format!("const n{at} = c.g{at};")),
                    read("r")
                ),
            ),
        ),
    ];
    check_in_time(&programs);
}

/// And each walk of what a large program stores.
#[test]
fn the_stores_of_large_programs_are_followed_in_bounded_time() {
    let last = format!("  const r = o.r; {}\n", read("r"));
    let programs = [
        (
            "ok: many functions of a module, none of which stores a missing one",
            guard(
                &format!(
                    "const N: {{ o: O }} = {{ o: {{ r: [\"a\"], s: [\"b\"] }} }};\n{}",
                    lines(300, &|at| format!(
                        "export function g{at}(xs: string[][]): void {{ N.o.r = xs[{at}] ?? [\"a\"]; N.o.s = N.o.r; }}"
                    ))
                ),
                &format!("  const r = N.o.r; {}\n", read("r")),
            ),
        ),
        (
            "STC0083: many functions, each giving the next a missing row",
            guard(
                &format!(
                    "function g0(o: O, r: string[]): void {{ o.r = r; }}\n{}",
                    lines(300, &|at| format!(
                        "function g{}(o: O, r: string[]): void {{ g{at}(o, r); }}",
                        at + 1
                    ))
                ),
                &format!("  g300(o, xs[9]);\n{last}"),
            ),
        ),
        (
            "STC0083: many calls of itself",
            guard(
                "",
                &format!(
                    "{}{last}",
                    lines(300, &|at| format!(
                        "if (d === {at}) return f(v, xs, {{ r: xs[{at}], s: [\"b\"] }}, m, {at} + 1);"
                    ))
                ),
            ),
        ),
        (
            "STC0083: functions called where they are written, one in the other",
            guard(
                "",
                &format!(
                    "{}o.r = xs[1];{}\n{last}",
                    "(() => { ".repeat(150),
                    " })();".repeat(150)
                ),
            ),
        ),
        (
            "ok: many names, one of the other",
            guard(
                "",
                &format!(
                    "  const o0 = {{ r: [\"a\"] }};\n{}  const r = o6.r; {}\n",
                    lines(300, &|at| format!("const o{} = o{at};", at + 1)),
                    read("r")
                ),
            ),
        ),
        (
            "STC0083: many wider names of one object",
            guard(
                "",
                &format!(
                    "{}{last}",
                    lines(300, &|at| format!(
                        "const p{at} = o as {{ r?: string[] }}; p{at}.r = undefined;"
                    ))
                ),
            ),
        ),
    ];
    check_in_time(&programs);
}

/// An expression that is `value` on each of its `count` arms.
fn arms(count: usize, value: &str) -> String {
    (0..count).fold(String::new(), |mut all, at| {
        let _ = write!(all, "d > {at} ? {value} : ");
        all
    }) + value
}

/// And each question of a getter that many others ask.
#[test]
fn a_getter_that_many_others_read_is_asked_about_once() {
    let class = |members: String| format!("class C {{\n{members}}}\nconst c = new C();\n");
    let first = format!("  const r = c.g0; {}\n", read("r"));
    let programs = [
        (
            "ok: many getters, each reading a record by a key",
            guard(
                &class(format!(
                    "  m: Record<string, string[]> = {{}};\n{}",
                    lines(300, &|at| format!(
                        "get g{at}(): string[] {{ for (const k of Object.keys(this.m)) {{ return this.m[k]; }} return []; }}"
                    ))
                )),
                &first,
            ),
        ),
        (
            "STC0083: many getters, each reading one of two others",
            guard(
                &class(format!(
                    "  b = true;\n{}  get g1000(): string[] {{ return [\"a\"]; }}\n  get g1001(): string[] {{ return [\"a\"]; }}\n",
                    lines(1000, &|at| format!(
                        "get g{at}(): string[] {{ return this.b ? this.g{} : this.g{}; }}",
                        at + 1,
                        at + 2
                    ))
                )),
                &first,
            ),
        ),
    ];
    check_in_time(&programs);
}

/// And each question of a mark, a guard and a type that many others ask.
#[test]
fn a_mark_a_guard_and_a_type_are_asked_about_once() {
    let programs = [
        (
            "ok: names of many arms, each of the one before",
            guard(
                "",
                &format!(
                    "  const b0 = [\"x\"]; const a0 = (d > 1 ? b0 : b0) as string[] | undefined;\n{}  const r = a4!; {}\n",
                    lines(4, &|at| format!(
                        "const a{} = {};",
                        at + 1,
                        arms(60, &format!("a{at}"))
                    )),
                    read("r")
                ),
            ),
        ),
        (
            "ok: calls of many arms, each of the one before",
            guard(
                &format!(
                    "function h0(d: number): string[] | undefined {{ return [\"a\"]; }}\n{}",
                    lines(5, &|at| format!(
                        "function h{}(d: number): string[] | undefined {{ return {}; }}",
                        at + 1,
                        arms(60, &format!("h{at}(d)"))
                    ))
                ),
                &format!("  const r = h5(d)!; {}\n", read("r")),
            ),
        ),
        (
            "ok: many guards of one function",
            format!(
                "type O = {{ r: string[] }};\nexport function all(xs: string[][]): number {{\n{}  return xs.length;\n}}\n",
                lines(200, &|at| format!(
                    "function g{at}(v: string | number, o: O): v is string {{ o.r = xs[{at}] ?? []; const r = o.r; {} return typeof v === \"string\"; }}",
                    read("r")
                ))
            ),
        ),
        (
            "STC0083: many rows, beside as many that are put by a wider type",
            guard(
                "",
                &format!(
                    "  const t = {{ {} }};\n{}  try {{\n{}  }} catch {{ return false; }}\n",
                    (0..200).fold(String::new(), |mut all, at| {
                        let _ = write!(all, "m{at}: {{ w: {{ r: [\"a\"], k{at}: 1 }} }}, ");
                        all
                    }),
                    lines(200, &|at| format!(
                        "const p{at}: {{ w: {{ r?: string[]; k{at}?: number }} }} = {{ w: {{}} }}; p{at}.w = {{ k{at}: 2 }};"
                    )),
                    lines(200, &|at| format!("if (t.m{at}.w.r.length > 9) {{ }}"))
                ),
            ),
        ),
        (
            "STC0083: the least of many more than the most of many",
            guard(
                "",
                &format!(
                    "  if (Math.max({0}) < Math.min(xs.length, {0})) {{ const r = xs[0]; {1} }}\n",
                    (0..300)
                        .map(|at| format!("d + {at}"))
                        .collect::<Vec<_>>()
                        .join(", "),
                    read("r")
                ),
            ),
        ),
    ];
    check_in_time(&programs);
}
