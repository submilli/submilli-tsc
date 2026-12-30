//! What may leave a row that a guard's `try` reads missing, though its type says that it is there:
//! a sibling type, a chain that ends early, a cast of the whole, `satisfies`, a generic function, a
//! function of the caller's, a `null` past a test for `undefined`, a field, a length and an order
//! (PRF-278, D-1696 to D-1702; I-2727), each beside its right form.
//!
//! A case is a line `//// <verdict>: <what it tries>` and its program. Each verdict is what the
//! program gives in Node: `ok` where it is `false` of no `string`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::{check_verdicts as check, check_verdicts_of_iterators};

const SIBLINGS: &str = r#"
//// STC0083: undefined by a sibling
export function f(v: string | number, o: { r: string[]; b: number }, p: { r?: string[]; a:
    number }): v is string { p.r = undefined; const r = o.r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// ok: read before
export function f(v: string | number, o: { r: string[]; b: number }, p: { r?: string[]; a:
    number }): v is string { p.r = undefined; const r = o.r; if (r === undefined) return typeof
    v === "string"; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: other name
export function f(v: string | number, o: { r: string[]; b: number }, p: { s?: string[]; a:
    number }): v is string { p.s = undefined; const r = o.r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// ok: there
export function f(v: string | number, o: { r: string[]; b: number }, p: { r?: string[]; a:
    number }): v is string { p.r = ["a"]; const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: deleted by a sibling
export function f(v: string | number, o: { r: string[]; b: number }, p: { r?: string[]; a:
    number }): v is string { delete p.r; const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: by two interfaces of one class
interface A { r: string[]; b: number } interface B { r: string[]; a: number } export class C
    implements A, B { r: string[] = ["a"]; a = 1; b = 2; }
export function f(v: string | number, o: A, p: B, xs: string[][]): v is string { p.r = xs[5];
    const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: sibling put of object
export function f(v: string | number, o: { w: { r: string[] }; b: number }, p: { w: { a: number
    }; a: number }): v is string { p.w = { a: 1 }; const r = o.w.r; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// STC0083: wider put of object
export function f(v: string | number, o: { w: { r: string[] } }, p: { w: { a: number } }): v is
    string { p.w = { a: 1 }; const r = o.w.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: same shape
export function f(v: string | number, o: { w: { r: string[] }; b: number }, p: { w: { r:
    string[]; a: number }; a: number }): v is string { p.w = { a: 1, r: [] }; const r = o.w.r;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: number[] store of missing
export function f(v: string | number, o: { r: string[] }, p: { r: number[] }, ns: number[][]):
    v is string { p.r = ns[5]; const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: number tested
export function f(v: string | number, o: { r: string[] }, p: { r: number[] }, ns: number[][]):
    v is string { p.r = ns[5] ?? []; const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: a number by the other
export function f(v: string | number, o: { r: string[] }, p: { r: number }, ns: number[]): v is
    string { p.r = ns[5]; const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: classes, unrelated, same optional
export class A2 { rows: string[] = []; is(v: string | number): v is string { const r =
    this.rows; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; } } export class B2 { rows?: string[]; clear(): void { this.rows = undefined; } }

//// ok: pattern narrowed member
export function f(v: string | number, o: { r?: string[] }): v is string { if (o.r === undefined)
    return typeof v === "string"; const { r } = o; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: pattern narrowed member, stored by another
export function f(v: string | number, o: { r?: string[] }, p: { r?: string[] }): v is string {
    if (o.r === undefined) return typeof v === "string"; p.r = undefined; const { r } = o; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: length nested pattern
export function f(v: string | number, w: { w: { r: string[] } }, l: { length: number }): v is
    string { l.length = 5; const { w: { r } } = w; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: length name
export function f(v: string | number, w: { w: { r: string[] } }, l: { length: number }): v is
    string { l.length = 5; const r = w.w.r; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// ok: length pattern
export function f(v: string | number, w: { r: string[] }, l: { length: number }): v is string {
    l.length = 5; const { r } = w; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: nested pattern by wider
export function f(v: string | number, w: { w: { r: string[] } }, u: { w: {} }): v is string {
    u.w = {}; const { w: { r } } = w; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: nested list pattern hole
export function f(v: string | number, w: { r: string[] }[], l: { length: number }, i: number):
    v is string { l.length = 5; for (const { r } of w) { r.push("a"); } return typeof v ===
    "string"; }

//// STC0083: a class and an object type
export class B { r?: string[] = []; }
export function f(v: string | number, o: { r: string[] }, p: B): v is string { p.r = undefined;
    const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a class and an interface
interface I { r: string[]; b: number } export class B { r?: string[] = []; b = 1; }
export function f(v: string | number, o: I, p: B): v is string { p.r = undefined; const r = o.r;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a walk by three members
export interface N { r: string[]; a: N; b: N; c: N }
export function f(v: string | number, o: N, i: number): v is string { let n = o; if (i > 0) n =
    n.a; if (i > 1) n = n.b; if (i > 2) n = n.c; const r = n.r; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: a walk by six members in a loop
export interface N { r: string[]; a: N; b: N; c: N; d: N; e: N; g: N }
export function f(v: string | number, o: N, i: number): v is string { let n = o; for (let j = 0;
    j < i; j++) { n = i > 5 ? n.a : i > 4 ? n.b : i > 3 ? n.c : i > 2 ? n.d : i > 1 ? n.e : n.g;
    } const r = n.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a walk by three members, one of which is stored
interface N { r: string[]; a: N; b: N; c: N }
export function f(v: string | number, o: N, i: number): v is string { let n = o; (o.b as { r?:
    string[] }).r = undefined; if (i > 0) n = n.a; if (i > 1) n = n.b; if (i > 2) n = n.c; const
    r = n.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string";
    }

//// ok: an object of another type on the way, whose read throws before
export function f(v: string | number, o: { w: { x: { r: string[] } }; b: number }, p: { w: { a:
    number }; a: number }): v is string { p.w = { a: 1 }; const r = o.w.x.r; try { if (r.length
    > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a list of rows that is pushed to beside lists of lists
export function f(v: string | number, xs: { k: { r: string[] }[] }[], ys: { r: string[] }[]):
    v is string { ys.push({ r: [] }); for (const x of xs) { for (const y of x.k) { const r =
    y.r; try { r.length; } catch { return false; } } } return typeof v === "string"; }

//// STC0083: an object of another type on the way, that lacks the row
export function f(v: string | number, o: { w: { x: { r: string[] } }; b: number }, p: { w: { x:
    { a: number } }; a: number }): v is string { p.w = { x: { a: 1 } }; const r = o.w.x.r; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: an object of another type on the way, read in the try
export function f(v: string | number, o: { w: { x: { r: string[] } }; b: number }, p: { w: { a:
    number }; a: number }): v is string { p.w = { a: 1 }; try { if (o.w.x.r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }
"#;

/// One object may be of two types, each of which asks for what the other does not name: what is
/// stored or deleted by the one is read by the other.
#[test]
fn a_row_goes_by_a_type_that_is_neither_wider_nor_narrower() {
    check(SIBLINGS);
}

const CHAINS: &str = r#"
//// STC0083: xs[5]?.r
export function f(v: string | number, xs: { r: string[] }[]): v is string { const r = xs[5]?.r;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: xs[5]?.r, tested
export function f(v: string | number, xs: { r: string[] }[]): v is string { const r = xs[5]?.r;
    if (r === undefined) return typeof v === "string"; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: xs[5]?.r, there
export function f(v: string | number, xs: { r: string[] }[]): v is string { if (xs.length < 6)
    return typeof v === "string"; const r = xs[5]?.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: xs[5]?.r, a default
export function f(v: string | number, xs: { r: string[] }[]): v is string { const r = xs[5]?.r
    ?? []; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: xs[5]?.slice()
export function f(v: string | number, xs: string[][]): v is string { const r = xs[5]?.slice();
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: xs[5]?.slice(), told
export function f(v: string | number, xs: string[][]): v is string { const r = xs[5]?.slice() ??
    []; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: xs[0]?.slice(), there
export function f(v: string | number, xs: string[][]): v is string { if (xs.length === 0)
    return typeof v === "string"; const r = xs[0]?.slice(); try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: x?.r
export function f(v: string | number, xs: { r: string[] }[]): v is string { const x = xs[5];
    const r = x?.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: x?.r, told
export function f(v: string | number, xs: { r: string[] }[]): v is string { const x = xs[5]; if
    (x === undefined) return typeof v === "string"; const r = x?.r; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// ok: x?.r, x there
export function f(v: string | number, x: { r: string[] }): v is string { const r = x?.r; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: deep chain
export function f(v: string | number, xs: { w: { r: string[] } }[]): v is string { const r =
    xs[5]?.w.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: in place in try
export function f(v: string | number, xs: { r: string[] }[]): v is string { try { const r =
    xs[5]?.r; if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: the end of a chain and a null past the caller's
export function f(v: string | number, w: { w: { r?: string[] } }, h: () => void): v is string {
    h(); const r = w.w?.r!; if (r === undefined) return typeof v === "string"; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: the end of a chain past the caller's, tested
export function f(v: string | number, w: { w: { r?: string[] } }, h: () => void): v is string {
    h(); const r = w.w?.r!; if (r === undefined || r === null) return typeof v === "string"; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a member of the last element, taken past a test of the length
export function f(v: string | number, xs: { r: string[] }[]): v is string { if (xs.length === 0)
    return typeof v === "string"; const q = xs.pop()!; const r = q.r; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// ok: a member of what a function gives, tested
function g(o: { w?: { r: string[] } }): { r: string[] } | undefined { return o.w; }
export function f(v: string | number, o: { w?: { r: string[] } }): v is string { if (o.w ===
    undefined) return typeof v === "string"; const q = g(o)!; const r = q.r; try { if (r.length
    > 3) { } } catch { return false; } return typeof v === "string"; }
"#;

/// `xs[5]?.r` is `undefined` where `xs[5]` is, whatever its type says.
#[test]
fn a_chain_that_ends_early_gives_undefined() {
    check(CHAINS);
}

const CASTS: &str = r#"
//// STC0083: a cast of the whole
export function f(v: string | number, o: { r?: string[] }): v is string { const r = (o as { r:
    string[] }).r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: a cast of the whole, tested
export function f(v: string | number, o: { r?: string[] }): v is string { if (o.r === undefined)
    return typeof v === "string"; const r = (o as { r: string[] }).r; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// ok: a cast of the whole, tested after
export function f(v: string | number, o: { r?: string[] }): v is string { const r = (o as { r:
    string[] }).r; if (r === undefined) return typeof v === "string"; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// ok: other member cast
export function f(v: string | number, o: { r: string[]; s?: string[] }): v is string { const r =
    (o as { r: string[]; s: string[] }).r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: Required
export function f(v: string | number, o: { r?: string[] }): v is string { const r = (o as
    Required<typeof o>).r; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: a cast, by a const
export function f(v: string | number, o: { r?: string[] }): v is string { const q = o as { r:
    string[] }; const r = q.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a cast, by a const, tested
export function f(v: string | number, o: { r?: string[] }): v is string { const q = o as { r:
    string[] }; if (q.r === undefined) return typeof v === "string"; const r = q.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a cast, by a const, its object tested
export function f(v: string | number, o: { r?: string[] }): v is string { if (o.r === undefined)
    return typeof v === "string"; const q = o as { r: string[] }; const r = q.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: loop over cast
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { for (const r
    of xs as string[][]) { try { if (r.length > 3) { } } catch { return false; } } return typeof
    v === "string"; }

//// ok: a loop over a cast, tested
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { for (const r
    of xs as string[][]) { if (r === undefined) continue; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: filter typeof object null
export function f(v: string | number, xs: (string[] | null)[]): v is string { for (const r of
    xs.filter((y) => typeof y === "object") as string[][]) { try { if (r.length > 3) { } } catch
    { return false; } } return typeof v === "string"; }

//// ok: filter typeof object null, told
export function f(v: string | number, xs: (string[] | null)[]): v is string { for (const r of
    xs.filter((y) => y !== null) as string[][]) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a function that casts, by a pattern
function cast(o: { r?: string[] }): { r: string[] } { return o as { r: string[] }; }
export function f(v: string | number, o: { r?: string[] }): v is string { const { r } = cast(o);
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a function that casts, by a name
function cast(o: { r?: string[] }): { r: string[] } { return o as { r: string[] }; }
export function f(v: string | number, o: { r?: string[] }): v is string { const r = cast(o).r;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a function that gives it
function same(o: { r: string[] }): { r: string[] } { return o; }
export function f(v: string | number, o: { r: string[] }): v is string { const { r } = same(o);
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a let given a cast, by a pattern
export function f(v: string | number, o: { r?: string[] }): v is string { let q = { r: ["a"] };
    q = o as { r: string[] }; const { r } = q; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a let given a cast, by a name
export function f(v: string | number, o: { r?: string[] }): v is string { let q = { r: ["a"] };
    q = o as { r: string[] }; const r = q.r; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// ok: a let given one that is there
export function f(v: string | number, o: { r: string[] }): v is string { let q = { r: ["a"] }; q
    = o; const { r } = q; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: tuple pattern
export function f(v: string | number, xs: string[][]): v is string { const t = xs as [string[],
    string[]]; const [r] = t; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: tuple name
export function f(v: string | number, xs: string[][]): v is string { const t = xs as [string[],
    string[]]; const r = t[0]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: tuple name, tuple told
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 2)
    return typeof v === "string"; const t = xs as [string[], string[]]; const r = t[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: tuple name, tuple
export function f(v: string | number, t: [string[], string[]]): v is string { const [r] = t; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: the rest of a cast
export function f(v: string | number, o: { a: number; r?: string[] }): v is string { const { a,
    ...z } = o as { a: number; r: string[] }; const r = z.r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// ok: the rest
export function f(v: string | number, o: { a: number; r: string[] }): v is string { const { a,
    ...z } = o; const r = z.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a copy of a cast
export function f(v: string | number, xs: (string[] | null)[]): v is string { if (xs.length ===
    0) return typeof v === "string"; const r = (xs as string[][]).slice(-1).pop()!; if (r ===
    undefined) return typeof v === "string"; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// ok: a copy of a cast, told
export function f(v: string | number, xs: (string[] | null)[]): v is string { if (xs.length ===
    0) return typeof v === "string"; const r = (xs as string[][]).slice(-1).pop()!; if (r ===
    null) return typeof v === "string"; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a copy of a cast, both
export function f(v: string | number, xs: (string[] | null)[]): v is string { const r = (xs as
    string[][]).slice(-1).pop()!; if (r === undefined || r === null) return typeof v ===
    "string"; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a cast to a record, past in
export function f(v: string | number, m: { a?: string[] }): v is string { if (!("a" in m))
    return typeof v === "string"; const r = (m as Record<string, string[]>)["a"]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a cast to a record, past in, told
export function f(v: string | number, m: { a?: string[] }): v is string { const r = (m as
    Record<string, string[]>)["a"]; if (r === undefined) return typeof v === "string"; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a record, past in
export function f(v: string | number, m: Record<string, string[]>): v is string { if (!("a" in
    m)) return typeof v === "string"; const r = m["a"]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: union param narrowed
interface A { kind: "a"; r: string[] } interface B { kind: "b" }
export function f(v: string | number, o: A | B): v is string { if (o.kind !== "a") return typeof
    v === "string"; const r = (o as A).r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: union param in
interface A { r: string[] } interface B { s: number }
export function f(v: string | number, o: A | B): v is string { if (!("r" in o)) return typeof v
    === "string"; const r = (o as A).r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: union told by typeof
export function f(v: string | number, o: { r?: string[] }): v is string { if
    (!Array.isArray(o.r)) return typeof v === "string"; const r = (o as { r: string[] }).r; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: q const tested, stored
export function f(v: string | number, o: { r?: string[] }): v is string { const q = o as { r:
    string[] }; if (q.r === undefined) return typeof v === "string"; o.r = undefined; const r =
    q.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: q const tested o, stored
export function f(v: string | number, o: { r?: string[] }): v is string { if (o.r === undefined)
    return typeof v === "string"; const q = o as { r: string[] }; o.r = undefined; const r =
    q.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: q const tested o, put
export function f(v: string | number, o: { w: { r?: string[] } }): v is string { if (o.w.r ===
    undefined) return typeof v === "string"; const q = o as { w: { r: string[] } }; o.w = {};
    const r = q.w.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: tested, put another
export function f(v: string | number, o: { w: { r?: string[] } }): v is string { if (o.w.r ===
    undefined) return typeof v === "string"; o.w = {}; const r = (o as { w: { r: string[] }
    }).w.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string";
    }

//// STC0083: map callback
export function f(v: string | number, xs: { r?: string[] }[]): v is string { for (const x of
    xs.map((y) => y as { r: string[] })) { const r = x.r; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: toReversed copy
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs[0] !==
    undefined) { const r = (xs.toReversed() as string[][])[0]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; } return typeof v === "string"; }

//// ok: subject cast of its optional
export function f(v: { r?: string[] }): v is { r: string[] } { const r = (v as { r: string[]
    }).r; try { if (r.length > 3) { } } catch { return false; } return v.r !== undefined; }

//// STC0083: subject cast of another optional
export function f(v: { r?: string[]; q?: string[] }): v is { r: string[] } { const r = (v as {
    q: string[] }).q; try { if (r.length > 3) { } } catch { return false; } return v.r !==
    undefined; }

//// ok: rest, tested after
export function f(v: string | number, p: { r?: string[]; a: number }): v is string { const { b,
    ...z } = { ...p, b: 1 } as { b: number; r: string[] }; const r = z.r; if (r === undefined)
    return typeof v === "string"; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: rest
export function f(v: string | number, p: { r?: string[]; a: number }): v is string { const { b,
    ...z } = { ...p, b: 1 } as { b: number; r: string[] }; const r = z.r; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a cast of ten steps
export function f(v: string | number, o: { a: { a: { a: { a: { a: { a: { a: { a: { a: { r?:
    string[] } } } } } } } } } }): v is string { const r = (o as { a: { a: { a: { a: { a: { a: {
    a: { a: { a: { r: string[] } } } } } } } } } }).a.a.a.a.a.a.a.a.a.r; try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a cast, by ten names
export function f(v: string | number, o: { r?: string[] }): v is string { const a = o as { r:
    string[] }; const b = a; const c = b; const d = c; const e = d; const g = e; const h = g;
    const i = h; const j = i; const k = j; const r = k.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: a linked list
interface N { r: string[]; next: N | null; }
export function f(v: string | number, o: N): v is string { let n = o; while (n.next !== null) n
    = n.next; const r = n.r; try { if (r.length > 3) { } } catch { return false; } return typeof
    v === "string"; }

//// ok: a linked list, two steps a turn
interface N { r: string[]; a: { b: N | null }; }
export function f(v: string | number, o: N): v is string { let n = o; while (n.a.b !== null) {
    const m = n.a; const k = m.b; if (k === null) break; n = k; } const r = n.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a tree
interface N { r: string[]; a: N | null; b: N | null; }
export function f(v: string | number, o: N, i: number): v is string { let n = o; for (let k = i;
    k > 0; k--) { const m = k % 2 === 0 ? n.a : n.b; if (m === null) break; n = m; } const r =
    n.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }
"#;

/// A cast of an object says that its rows are there; the type that it is written on says whether.
#[test]
fn a_cast_of_the_whole_says_nothing_of_its_rows() {
    check(CASTS);
}

const SATISFIED: &str = r#"
//// STC0083: satisfies store
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string {
    (o.r satisfies string[]) = xs[5]; const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: paren store
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string { (o.r) =
    xs[5]; const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: mark store
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string { o.r! =
    xs[5]; const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// ok: mark store, told
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string {
    (o.r satisfies string[]) = xs[5] ?? []; const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: satisfies name
export function f(v: string | number, xs: string[][]): v is string { let r = ["a"]; (r satisfies
    string[]) = xs[5]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: satisfies pattern
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string {
    [(o.r satisfies string[])] = xs; const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: satisfies element
export function f(v: string | number, ys: string[][], xs: string[][]): v is string {
    (ys[0] satisfies string[]) = xs[5]; const r = ys[0]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }
"#;

/// What is written through `satisfies` is written.
#[test]
fn a_store_through_satisfies_is_one() {
    check(SATISFIED);
}

const GENERIC: &str = r#"
//// STC0083: a generic mark
function nn<T>(x: T): NonNullable<T> { return x!; }
export function f(v: string | number, o: { r?: string[] }): v is string { const r = nn(o.r); try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a generic mark, told
function nn<T>(x: T): NonNullable<T> { return x!; }
export function f(v: string | number, o: { r?: string[] }): v is string { if (o.r === undefined)
    return typeof v === "string"; const r = nn(o.r); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: a generic function that gives it
function id<T>(x: T): T { return x; }
export function f(v: string | number, o: { r: string[] }): v is string { const r = id(o.r); try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: id of missing
function id<T>(x: T): T { return x; }
export function f(v: string | number, xs: string[][]): v is string { const r = id(xs[5]); try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a generic store
function put<T, K extends keyof T>(o: T, k: K, x: T[K]): void { o[k] = x; }
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string { put(o,
    "r", xs[5]); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a generic store, told
function put<T, K extends keyof T>(o: T, k: K, x: T[K]): void { o[k] = x; }
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string { put(o,
    "r", xs[5] ?? []); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a generic function that gets a value of a Map, tested
function gk<A>(x: Map<string, A>, z: string): A | undefined { return x.get(z); }
export function f(v: string | number, m: Map<string, string[]>): v is string { const r = gk(m,
    "a"); if (r === undefined) return typeof v === "string"; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// ok: a generic function that throws where there is none
function need<V>(x: Map<string, V>, z: string): V { const q = x.get(z); if (q === undefined)
    throw new Error("a"); return q; }
export function f(v: string | number, m: Map<string, string[]>): v is string { const r = need(m,
    "a"); try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: the last of a list that has one, by a generic function
function last<T>(xs: T[]): T | undefined { return xs[xs.length - 1]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length === 0)
    return typeof v === "string"; const r = last(xs)!; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: one of two by a generic function
function pick<T>(a: T | undefined, b: T): T { return a ?? b; }
export function f(v: string | number, o: { r?: string[] }): v is string { const r = pick(o.r,
    []); try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a null that a generic function gets of a Map
function gk<A>(x: Map<string, A>, z: string): A | undefined { return x.get(z); }
export function f(v: string | number, m: Map<string, string[] | null>): v is string { const r =
    gk(m, "a")!; if (r === undefined) return typeof v === "string"; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// STC0083: an undefined that a generic function gives of a list that has one
function last<T>(xs: T[]): T | undefined { return xs[xs.length - 1]; }
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs.length
    === 0) return typeof v === "string"; const r = last(xs)!; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }
"#;

/// What a generic function gives, or stores, is what it is given.
#[test]
fn a_generic_function_gives_and_stores_what_it_is_given() {
    check(GENERIC);
}

const CALLERS: &str = r#"
//// STC0083: called before the read
export function f(v: string | number, o: { r: string[] }, h: () => void): v is string { h();
    const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: read before the call
export function f(v: string | number, o: { r: string[] }, h: () => void): v is string { const r
    = o.r; h(); try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: tested past the call
export function f(v: string | number, o: { r: string[] }, h: () => void): v is string { h();
    const r = o.r; if (r === undefined || r === null) return typeof v === "string"; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: called past the test
export function f(v: string | number, o: { r?: string[] }, h: () => void): v is string { if (o.r
    === undefined) return typeof v === "string"; h(); const r = o.r; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// ok: an object of its own
export function f(v: string | number, h: () => void): v is string { const o = { r: ["a"] }; h();
    const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: the caller's function gives it
export function f(v: string | number, o: { r: string[] }, h: () => string[]): v is string { o.r
    = h(); const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// ok: own list push past h
export function f(v: string | number, xs: string[][], h: () => void): v is string { const ys:
    string[][] = []; for (const x of xs) ys.push(x); h(); for (const r of ys) { try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: copy past h
export function f(v: string | number, xs: string[][], h: () => void): v is string { const ys =
    xs.slice(); h(); for (const r of ys) { try { if (r.length > 3) { } } catch { return false; }
    } return typeof v === "string"; }

//// STC0083: called in the loop
export function f(v: string | number, xs: string[][], h: () => void): v is string { for (const r
    of xs) { h(); try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// ok: a function of the library
export function f(v: string | number, o: { r: string[] }): v is string { console.log("x"); const
    r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string";
    }

//// ok: spread then h
export function f(v: string | number, xs: string[][], h: () => void): v is string { for (const r
    of [...xs]) { h(); try { r.length; } catch { return false; } } return typeof v === "string";
    }

//// ok: spread then h, member
export function f(v: string | number, o: { r: string[] }, h: () => void): v is string { for
    (const r of [o.r]) { h(); try { r.length; } catch { return false; } } return typeof v ===
    "string"; }

//// ok: slice then h
export function f(v: string | number, xs: string[][], h: () => void): v is string { for (const r
    of xs.slice()) { h(); try { r.length; } catch { return false; } } return typeof v ===
    "string"; }

//// ok: list
export function f(v: string | number, a: string[], h: () => void): v is string { for (const r of
    [a, a]) { h(); try { r.length; } catch { return false; } } return typeof v === "string"; }

//// ok: marked
export function f(v: string | number, o: { r: string[] }, h: () => void): v is string { for
    (const r of [o.r!]) { h(); try { r.length; } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: list then h
export function f(v: string | number, xs: string[][], h: () => void): v is string { for (const r
    of (xs as string[][])) { h(); try { r.length; } catch { return false; } } return typeof v
    === "string"; }

//// STC0083: spread of list past h
export function f(v: string | number, xs: string[][], h: () => void): v is string { h(); for
    (const r of [...xs]) { try { r.length; } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: spread of list, h in the loop around
export function f(v: string | number, xs: string[][], h: () => void): v is string { for (let i =
    0; i < 2; i++) { for (const r of [...xs]) { h(); try { r.length; } catch { return false; } }
    } return typeof v === "string"; }

//// ok: an object is copied before what the caller gives is called
export function f(v: string | number, o: { r: string[] }, h: () => number): v is string { const
    c = { ...o, n: h() }; const r = c.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: an object that is copied after it
export function f(v: string | number, o: { r: string[] }, h: () => number): v is string { const
    c = { n: h(), ...o }; const r = c.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }
"#;

/// A function of the caller's may write each object that the caller has, but none that is made in
/// the guard and given to no other.
#[test]
fn a_function_of_the_callers_may_take_a_row_away() {
    check(CALLERS);
}

const ITERATED: &str = r#"
//// STC0083: values of a Map then h
export function f(v: string | number, m: Map<string, string[]>, h: () => void): v is string {
    for (const r of m.values()) { h(); try { r.length; } catch { return false; } } return typeof
    v === "string"; }

//// STC0083: a cast gone over by its values
export function f(v: string | number, ys: (string[] | null)[]): v is string { for (const r of
    (ys as string[][]).values()) { try { r.length; } catch { return false; } } return typeof v
    === "string"; }

//// ok: tested
export function f(v: string | number, ys: (string[] | null)[]): v is string { for (const r of
    (ys as string[][]).values()) { if (r === undefined || r === null) continue; try { r.length;
    } catch { return false; } } return typeof v === "string"; }

//// STC0083: a cast of a Map, gone over
export function f(v: string | number, m: Map<string, string[] | null>): v is string { for (const
    [k, r] of (m as Map<string, string[]>)) { try { r.length; } catch { return false; } }
    return typeof v === "string"; }

//// ok: tested
export function f(v: string | number, m: Map<string, string[] | null>): v is string { for (const
    [k, r] of (m as Map<string, string[]>)) { if (r === undefined || r === null) continue; try {
    r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: a Map made of a cast
export function f(v: string | number, es: [string, string[] | null][]): v is string { const m =
    new Map(es as [string, string[]][]); for (const r of m.values()) { try { r.length; } catch {
    return false; } } return typeof v === "string"; }

//// ok: tested
export function f(v: string | number, es: [string, string[] | null][]): v is string { const m =
    new Map(es as [string, string[]][]); for (const r of m.values()) { if (r === undefined || r
    === null) continue; try { r.length; } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: a cast of a Set
export function f(v: string | number, es: Set<string[] | null>): v is string { for (const r of
    es as Set<string[]>) { try { r.length; } catch { return false; } } return typeof v ===
    "string"; }

//// ok: tested
export function f(v: string | number, es: Set<string[] | null>): v is string { for (const r of
    es as Set<string[]>) { if (r === undefined || r === null) continue; try { r.length; } catch
    { return false; } } return typeof v === "string"; }
"#;

/// What goes over a `Map` reads each value where it is met, and one that a cast says is there as it
/// is.
#[test]
fn what_goes_over_a_map_reads_what_it_holds_there() {
    check_verdicts_of_iterators(ITERATED);
}

const NULLS: &str = r#"
//// STC0083: a null that is pushed by a wider type
export function f(v: string | number, xs: string[][], ys: (string[] | null)[]): v is string {
    ys.push(null); for (const r of xs) { if (r === undefined) continue; try { if (r.length > 3)
    { } } catch { return false; } } return typeof v === "string"; }

//// ok: a null that is pushed by a wider type, told
export function f(v: string | number, xs: string[][], ys: (string[] | null)[]): v is string {
    ys.push(null); for (const r of xs) { if (r === null) continue; try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: a null stored on the way
export function f(v: string | number, o: { w: { r: string[] } }, p: { w: { r: string[] } | null
    }): v is string { p.w = null; if (o.w === undefined) return typeof v === "string"; try {
    const r = o.w.r; } catch { return false; } return typeof v === "string"; }

//// ok: a null stored on the way, told
export function f(v: string | number, o: { w: { r: string[] } }, p: { w: { r: string[] } | null
    }): v is string { p.w = null; if (o.w === null) return typeof v === "string"; try { const r
    = o.w.r; } catch { return false; } return typeof v === "string"; }

//// STC0083: a null that a function gives
function g(o: { r: string[] | null }): string[] { return o.r!; }
export function f(v: string | number, o: { r: string[] | null }): v is string { const r = g(o);
    if (r === undefined) return typeof v === "string"; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: a null that a function gives, told
function g(o: { r: string[] | null }): string[] { return o.r!; }
export function f(v: string | number, o: { r: string[] | null }): v is string { const r = g(o);
    if (r === null) return typeof v === "string"; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: null given
function g(r: string[]): boolean { if (r === undefined) return true; try { if (r.length > 3) { }
    } catch { return false; } return true; }
export function f(v: string | number, o: { r: string[] | null }): v is string { if (!g(o.r!))
    return false; return typeof v === "string"; }

//// STC0083: a null of a condition
export function f(v: string | number, o: { r: string[] | null }, b: boolean): v is string {
    const r = b ? o.r! : []; if (r === undefined) return typeof v === "string"; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a null of a condition, told
export function f(v: string | number, o: { r: string[] | null }, b: boolean): v is string {
    const r = b ? o.r! : []; if (r === null) return typeof v === "string"; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a null that a let is given
export function f(v: string | number, o: { r: string[] | null }): v is string { let r = ["a"]; r
    = o.r!; if (r === undefined) return typeof v === "string"; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: a null that a let is given, told
export function f(v: string | number, o: { r: string[] | null }): v is string { let r = ["a"]; r
    = o.r!; if (r === null) return typeof v === "string"; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: mark of T
function nn<T>(x: T): NonNullable<T> { return x!; }
export function f(v: string | number, o: { r: string[] | null }): v is string { const r =
    nn(o.r); if (r === undefined) return typeof v === "string"; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: mark of T, told
function nn<T>(x: T): NonNullable<T> { return x!; }
export function f(v: string | number, o: { r: string[] | null }): v is string { const r =
    nn(o.r); if (r === null) return typeof v === "string"; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: getter allows undefined
class C { q: string[] | null = null; get r(): string[] | undefined { return this.q!; } }
export function f(v: string | number, o: C): v is string { const r = o.r; if (r === undefined)
    return typeof v === "string"; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: getter allows undefined, told
class C { q: string[] | null = null; get r(): string[] | undefined { return this.q!; } }
export function f(v: string | number, o: C): v is string { const r = o.r; if (r === undefined ||
    r === null) return typeof v === "string"; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a null that a generic function hides in a literal, beside one that is stored
function wrap<T>(v: T): { v: NonNullable<T> } { return { v: v! }; }
export function f(v: string | number, o: { r: string[] | null }, z: { r: string[] }, y: string[]
    | null): v is string { z.r = y!; const { r } = { r: wrap(o.r).v }; if (r === undefined)
    return typeof v === "string"; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a literal's own list, beside a null that is stored
export function f(v: string | number, z: { r: string[] }, y: string[] | null): v is string { z.r
    = y!; const { r } = { r: ["a"] }; if (r === undefined) return typeof v === "string"; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }
"#;

/// A test for the one tells nothing of the other: each is followed by itself.
#[test]
fn a_null_is_no_undefined() {
    check(NULLS);
}

const FIELDS: &str = r#"
//// STC0083: field null!
export class C { r: string[] = null!; }
export function f(v: string | number, o: C): v is string { const r = o.r; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// ok: field null!, told
export class C { r: string[] = null!; }
export function f(v: string | number, o: C): v is string { const r = o.r; if (r === null)
    return typeof v === "string"; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a field that is given one
export class C { r: string[] = []; }
export function f(v: string | number, o: C): v is string { const r = o.r; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: field undefined!
export class C { r: string[] = undefined!; }
export function f(v: string | number, o: C): v is string { const r = o.r; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: field null! this
export class C { r: string[] = null!; f(v: string | number): v is string { const r = this.r; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; } }

//// ok: ctor sets
export class C { r: string[] = null!; constructor() { this.r = []; } }
export function f(v: string | number, o: C): v is string { const r = o.r; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: pattern of field
export class C { r: string[] = null!; }
export function f(v: string | number, o: C): v is string { const { r } = o; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: generic class field
export class C<T> { r: T[] = null!; }
export function f(v: string | number, o: C<string>): v is string { const r = o.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }
"#;

/// A class says that its field is there, and gives it `null!`.
#[test]
fn a_field_may_be_given_a_null_where_it_is_declared() {
    check(FIELDS);
}

const LENGTHS: &str = r#"
//// STC0083: length++ by own type
function grow(q: { length: number }): void { q.length++; }
export function f(v: string | number, xs: string[][]): v is string { grow(xs); for (const r of
    xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string";
    }

//// STC0083: length = 5
function grow(q: { length: number }): void { q.length = 5; }
export function f(v: string | number, xs: string[][]): v is string { grow(xs); for (const r of
    xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string";
    }

//// STC0083: length = 5 of a parameter
export function f(v: string | number, xs: string[][], q: { length: number }): v is string {
    q.length = 5; for (const r of xs) { try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: length = 5 of a parameter, told
function grow(q: { size: number }): void { q.size++; }
export function f(v: string | number, xs: string[][], q: { size: number }): v is string {
    grow(q); for (const r of xs) { try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: length = 0
function cut(q: { length: number }): void { q.length = 0; }
export function f(v: string | number, xs: string[][]): v is string { cut(xs); for (const r of
    xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string";
    }

//// STC0083: reverse past test
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs[0] !==
    undefined) { xs.reverse(); const r = (xs as string[][])[0]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; } return typeof v === "string"; }

//// ok: reverse past test, told
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs[0] !==
    undefined) { const r = (xs as string[][])[0]; xs.reverse(); try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; } return typeof v === "string"; }

//// STC0083: mark past reverse
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs[0] !==
    undefined) { xs.reverse(); const r = xs[0]!; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; } return typeof v === "string"; }

//// STC0083: let index
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { let i = 0; if
    (i < xs.length && xs[i] !== undefined) { xs.reverse(); const r = (xs as string[][])[i]; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }
    return typeof v === "string"; }

//// ok: reversed, of a type that has all
export function f(v: string | number, xs: string[][]): v is string { if (xs.length > 0) {
    xs.reverse(); const r = xs[0]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; } return typeof v === "string"; }

//// ok: length in class
class Q { length = 0; add(): void { this.length++; } }
export function f(v: string | number, xs: string[][], q: Q): v is string { q.add(); for (const r
    of xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: swap by reverse of null
export function f(v: string | number, xs: (string[] | null)[]): v is string { if (xs[1] !== null
    && xs.length > 1) { xs.sort(); const r = (xs as string[][])[1]; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; } return typeof v === "string"; }

//// STC0083: unshift
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs[0] !==
    undefined) { xs.unshift(undefined); const r = (xs as string[][])[0]; try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; } return typeof v === "string";
    }

//// STC0083: map drops no hole
export function f(v: string | number, qs: { r: string[] }[], l: { length: number }): v is string
    { l.length++; for (const r of qs.map((y) => y.r)) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }
"#;

/// A list has a `length` by a type that is no list's, and an order that a method may change.
#[test]
fn a_length_is_written_by_any_type_that_has_one() {
    check(LENGTHS);
}

const STORED_CASTS: &str = r#"
//// STC0083: a cast stored by a name
export function f(v: string | number, o: { r?: string[] }, k: { q: { r: string[] } }): v is
    string { const q = o as { r: string[] }; k.q = q; const r = k.q.r; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// ok: tested
export function f(v: string | number, o: { r?: string[] }, k: { q: { r: string[] } }): v is
    string { const q = o as { r: string[] }; k.q = q; const r = k.q.r; if (r === undefined || r
    === null) return typeof v === "string"; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: a cast stored by what a function gives
function cast(o: { r?: string[] }): { r: string[] } { return o as { r: string[] }; }
export function f(v: string | number, o: { r?: string[] }, k: { q: { r: string[] } }): v is
    string { k.q = cast(o); const r = k.q.r; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// ok: tested
function cast(o: { r?: string[] }): { r: string[] } { return o as { r: string[] }; }
export function f(v: string | number, o: { r?: string[] }, k: { q: { r: string[] } }): v is
    string { k.q = cast(o); const r = k.q.r; if (r === undefined || r === null) return typeof v
    === "string"; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a cast pushed by a name
export function f(v: string | number, o: { r?: string[] }): v is string { const ks: { r:
    string[] }[] = []; const q = o as { r: string[] }; ks.push(q); for (const k of ks) { const r
    = k.r; try { r.length; } catch { return false; } } return typeof v === "string"; }

//// ok: tested
export function f(v: string | number, o: { r?: string[] }): v is string { const ks: { r:
    string[] }[] = []; const q = o as { r: string[] }; ks.push(q); for (const k of ks) { const r
    = k.r; if (r === undefined || r === null) continue; try { r.length; } catch { return false;
    } } return typeof v === "string"; }

//// STC0083: a cast assigned by a pattern
export function f(v: string | number, w: { q: { r?: string[] } }): v is string { let q: { r:
    string[] } = { r: [] }; ({ q } = w as { q: { r: string[] } }); const r = q.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: tested
export function f(v: string | number, w: { q: { r?: string[] } }): v is string { let q: { r:
    string[] } = { r: [] }; ({ q } = w as { q: { r: string[] } }); const r = q.r; if (r ===
    undefined || r === null) return typeof v === "string"; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a cast that a loop assigns
export function f(v: string | number, ps: { r?: string[] }[]): v is string { let q: { r:
    string[] } = { r: [] }; for (q of ps as { r: string[] }[]) { const r = q.r; try { r.length;
    } catch { return false; } } return typeof v === "string"; }

//// ok: tested
export function f(v: string | number, ps: { r?: string[] }[]): v is string { let q: { r:
    string[] } = { r: [] }; for (q of ps as { r: string[] }[]) { const r = q.r; if (r ===
    undefined || r === null) continue; try { r.length; } catch { return false; } } return typeof
    v === "string"; }

//// STC0083: a cast assigned by a pattern of a list
export function f(v: string | number, ps: { r?: string[] }[]): v is string { let q: { r:
    string[] } = { r: [] }; [q] = ps as [{ r: string[] }]; const r = q.r; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// ok: tested
export function f(v: string | number, ps: { r?: string[] }[]): v is string { let q: { r:
    string[] } = { r: [] }; [q] = ps as [{ r: string[] }]; const r = q.r; if (r === undefined ||
    r === null) return typeof v === "string"; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a cast given to a constructor
export class C { constructor(public q: { r: string[] }) { } }
export function f(v: string | number, o: { r?: string[] }): v is string { const c = new C(o as {
    r: string[] }); const r = c.q.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: tested
export class C { constructor(public q: { r: string[] }) { } }
export function f(v: string | number, o: { r?: string[] }): v is string { const c = new C(o as {
    r: string[] }); const r = c.q.r; if (r === undefined || r === null) return typeof v ===
    "string"; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a cast that a getter gives
export class C { constructor(private o: { r?: string[] }) { } get q(): { r: string[] } {
    return this.o as { r: string[] }; } }
export function f(v: string | number, c: C): v is string { const r = c.q.r; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// ok: tested
export class C { constructor(private o: { r?: string[] }) { } get q(): { r: string[] } {
    return this.o as { r: string[] }; } }
export function f(v: string | number, c: C): v is string { const r = c.q.r; if (r === undefined
    || r === null) return typeof v === "string"; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a cast of lists of lists, made flat
export function f(v: string | number, ys: (string[] | null)[][]): v is string { for (const r of
    (ys as string[][][]).flat()) { try { r.length; } catch { return false; } } return typeof v
    === "string"; }

//// ok: tested
export function f(v: string | number, ys: (string[] | null)[][]): v is string { for (const r of
    (ys as string[][][]).flat()) { if (r === undefined || r === null) continue; try { r.length;
    } catch { return false; } } return typeof v === "string"; }

//// STC0083: a cast of a Map, got by a key
export function f(v: string | number, m: Map<string, string[] | null>): v is string { const r =
    (m as Map<string, string[]>).get("a"); if (r === undefined) return typeof v === "string";
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: tested
export function f(v: string | number, m: Map<string, string[] | null>): v is string { const r =
    (m as Map<string, string[]>).get("a"); if (r === undefined) return typeof v === "string"; if
    (r === undefined || r === null) return typeof v === "string"; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }
"#;

/// A cast that a name, a function, a pattern, a loop, a getter or a collection holds is the one that
/// it was made as.
#[test]
fn a_cast_says_nothing_of_its_rows_where_it_is_stored() {
    check(STORED_CASTS);
}

const UNTOLD: &str = r#"
//// STC0083: a null that a function of an object gives
const G = { g: (q: { r: string[] | null }): string[] => q.r! };
export function f(v: string | number, o: { r: string[] | null }): v is string { const r =
    G.g(o); if (r === undefined) return typeof v === "string"; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: tested
const G = { g: (q: { r: string[] | null }): string[] => q.r! };
export function f(v: string | number, o: { r: string[] | null }): v is string { const r =
    G.g(o); if (r === undefined) return typeof v === "string"; if (r === undefined || r ===
    null) return typeof v === "string"; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a null that a method of one of two classes gives
interface I { g(q: { r: string[] | null }): string[] } class A implements I { g(q: { r: string[]
    | null }): string[] { return q.r!; } } class B implements I { g(q: { r: string[] | null }):
    string[] { return q.r!; } }
export function f(v: string | number, o: { r: string[] | null }, b: boolean): v is string {
    const i: I = b ? new A() : new B(); const r = i.g(o); if (r === undefined) return typeof v
    === "string"; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: tested
interface I { g(q: { r: string[] | null }): string[] } class A implements I { g(q: { r: string[]
    | null }): string[] { return q.r!; } } class B implements I { g(q: { r: string[] | null }):
    string[] { return q.r!; } }
export function f(v: string | number, o: { r: string[] | null }, b: boolean): v is string {
    const i: I = b ? new A() : new B(); const r = i.g(o); if (r === undefined) return typeof v
    === "string"; if (r === undefined || r === null) return typeof v === "string"; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a null assigned by a pattern
export function f(v: string | number, o: { r: string[] | null }): v is string { let r: string[]
    = []; ({ r } = o as { r: string[] }); if (r === undefined) return typeof v === "string"; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: tested
export function f(v: string | number, o: { r: string[] | null }): v is string { let r: string[]
    = []; ({ r } = o as { r: string[] }); if (r === undefined) return typeof v === "string"; if
    (r === undefined || r === null) return typeof v === "string"; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: a null that a reduction starts with
export function f(v: string | number, o: { r: string[] | null }, xs: number[]): v is string {
    const r = xs.reduce((a: string[], x: number) => a, o.r!); if (r === undefined) return typeof
    v === "string"; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: tested
export function f(v: string | number, o: { r: string[] | null }, xs: number[]): v is string {
    const r = xs.reduce((a: string[], x: number) => a, o.r!); if (r === undefined) return typeof
    v === "string"; if (r === undefined || r === null) return typeof v === "string"; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a null that a function gives where it is written
export function f(v: string | number, o: { r: string[] | null }): v is string { const r = (() =>
    o.r!)(); if (r === undefined) return typeof v === "string"; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: tested
export function f(v: string | number, o: { r: string[] | null }): v is string { const r = (() =>
    o.r!)(); if (r === undefined) return typeof v === "string"; if (r === undefined || r ===
    null) return typeof v === "string"; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a null assigned where another is missing
export function f(v: string | number, o: { r: string[] | null }, p: { r?: string[] }): v is
    string { let r: string[] | undefined = p.r; r ??= o.r!; if (r === undefined) return typeof v
    === "string"; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: tested
export function f(v: string | number, o: { r: string[] | null }, p: { r?: string[] }): v is
    string { let r: string[] | undefined = p.r; r ??= o.r!; if (r === undefined) return typeof v
    === "string"; if (r === undefined || r === null) return typeof v === "string"; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a null through a generic function
function first<T>(xs: T[], d: T): T { for (const x of xs) return x; return d; }
export function f(v: string | number, ys: (string[] | null | undefined)[]): v is string { const
    r = first(ys, null)!; if (r === null) return typeof v === "string"; try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// ok: tested
function first<T>(xs: T[], d: T): T { for (const x of xs) return x; return d; }
export function f(v: string | number, ys: (string[] | null | undefined)[]): v is string { const
    r = first(ys, null)!; if (r === null) return typeof v === "string"; if (r === undefined || r
    === null) return typeof v === "string"; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// ok: a default that is the name it is given to, and there
export function f(v: string | number, o: { r?: string[] }): v is string { let x: string[] = [];
    const { r: a = x } = o; x = a; const r = x; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a default in a loop, a null
export function f(v: string | number, o: { r?: string[] | null }): v is string { let x: string[]
    | null = [], a: string[] | null = []; for (let i = 0; i < 3; i++) { ({ r: a = x } = o); x =
    a; } const r = x!; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a default of a list in a loop, a null
export function f(v: string | number, xs: (string[] | null)[]): v is string { let x: string[] |
    null = [], a: string[] | null = []; for (let i = 0; i < 3; i++) { [a = x] = xs; x = a; }
    const r = x!; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: tested
export function f(v: string | number, xs: (string[] | null)[]): v is string { let x: string[] |
    null = [], a: string[] | null = []; for (let i = 0; i < 3; i++) { [a = x] = xs; x = a; }
    const r = x!; if (r === undefined || r === null) return typeof v === "string"; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }
"#;

/// Where the proof gives up, a test for `undefined` tells nothing of a `null` that a mark hides.
#[test]
fn what_nothing_tells_may_be_a_null_too() {
    check(UNTOLD);
}

const MAPPED: &str = r#"
//// STC0083: a list that is mapped by a function of the caller's
export function f(v: string | number, xs: string[], p: (x: string) => string[]): v is string {
    for (const r of xs.map(p)) { try { r.length; } catch { return false; } } return typeof v ===
    "string"; }
export function main(): boolean { const x = ["a", "b"]; return f("a", x, (y) => { x.pop();
    return [y]; }); }

//// ok: tested
export function f(v: string | number, xs: string[], p: (x: string) => string[]): v is string {
    for (const r of xs.map(p)) { if (r === undefined || r === null) continue; try { r.length; }
    catch { return false; } } return typeof v === "string"; }
export function main(): boolean { const x = ["a", "b"]; return f("a", x, (y) => { x.pop();
    return [y]; }); }

//// ok: a copy that is mapped by a function of the caller's
export function f(v: string | number, xs: string[], p: (x: string) => string[]): v is string {
    for (const r of xs.slice().map(p)) { try { r.length; } catch { return false; } }
    return typeof v === "string"; }

//// ok: a list of keys that is mapped by a function of the caller's
export function f(v: string | number, m: Record<string, number>, p: (x: string) => string[]):
    v is string { for (const r of Object.keys(m).map(p)) { try { r.length; } catch {
    return false; } } return typeof v === "string"; }

//// ok: a list literal of a spread that is mapped
export function f(v: string | number, xs: string[], p: (x: string) => string[]): v is string {
    for (const r of [...xs].map(p)) { try { r.length; } catch { return false; } } return typeof
    v === "string"; }

//// ok: a copy by a name that is mapped
export function f(v: string | number, xs: string[], p: (x: string) => string[]): v is string {
    const c = xs.slice(); for (const r of c.map(p)) { try { r.length; } catch { return false; }
    } return typeof v === "string"; }

//// ok: a split text by a name that is mapped
export function f(v: string | number, s: string, p: (x: string) => string[]): v is string {
    const c = s.split(","); const q = c.map(p); for (const r of q) { try { r.length; } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a list joined with what the caller gives, and may change
export function f(v: string | number, xs: string[][], h: () => string[][]): v is string { for
    (const r of xs.concat(h())) { try { r.length; } catch { return false; } } return typeof v
    === "string"; }

//// STC0083: a list that is mapped in a loop
export function f(v: string | number, xs: string[], p: (x: string) => string[]): v is string {
    const c = xs; for (const i of [1, 2]) { for (const r of c.map(p)) { try { r.length; } catch
    { return false; } } } return typeof v === "string"; }

//// STC0083: a copy made again past the call
export function f(v: string | number, xs: string[][], p: (x: string) => string[]): v is string {
    for (const i of [1, 2]) { for (const r of [...xs]) { try { r.length; } catch { return false;
    } } p("a"); } return typeof v === "string"; }
"#;

/// `map` leaves a hole for each element that its function takes away.
#[test]
fn a_function_of_the_callers_may_shorten_what_is_mapped() {
    check(MAPPED);
}

const MOVED: &str = r#"
//// STC0083: an element that is reversed, by its member
export function f(v: string | number, ys: { r?: string[] }[]): v is string { if (ys[0]?.r ===
    undefined) return typeof v === "string"; ys.reverse(); const r = ys[0]!.r!; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: tested
export function f(v: string | number, ys: { r?: string[] }[]): v is string { if (ys[0]?.r ===
    undefined) return typeof v === "string"; ys.reverse(); const r = ys[0]!.r!; if (r ===
    undefined || r === null) return typeof v === "string"; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: an element that is shifted, by its member
export function f(v: string | number, ys: { r?: string[] }[]): v is string { if (ys.length < 2)
    return typeof v === "string"; if (ys[0]!.r === undefined) return typeof v === "string";
    ys.shift(); const r = ys[0]!.r!; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: tested
export function f(v: string | number, ys: { r?: string[] }[]): v is string { if (ys.length < 2)
    return typeof v === "string"; if (ys[0]!.r === undefined) return typeof v === "string";
    ys.shift(); const r = ys[0]!.r!; if (r === undefined || r === null) return typeof v ===
    "string"; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a length that Object.assign writes
export function f(v: string | number, xs: string[][], q: { length: number }): v is string {
    Object.assign(q, { length: 5 }); for (const r of xs) { try { r.length; } catch {
    return false; } } return typeof v === "string"; }

//// ok: tested
export function f(v: string | number, xs: string[][], q: { length: number }): v is string {
    Object.assign(q, { length: 5 }); for (const r of xs) { if (r === undefined || r === null)
    continue; try { r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: a length written by a key
export function f(v: string | number, xs: string[][], q: { length: number }): v is string {
    q["length"] = 5; for (const r of xs) { try { r.length; } catch { return false; } }
    return typeof v === "string"; }

//// ok: tested
export function f(v: string | number, xs: string[][], q: { length: number }): v is string {
    q["length"] = 5; for (const r of xs) { if (r === undefined || r === null) continue; try {
    r.length; } catch { return false; } } return typeof v === "string"; }
"#;

/// A member of an element that is put elsewhere, and a `length` that no assignment by its name
/// writes.
#[test]
fn a_member_goes_where_its_element_does() {
    check(MOVED);
}

const GENERIC_SIBLINGS: &str = r#"
//// STC0083: two objects of one generic class
export class B<T> { constructor(public v: T) { } }
export function f(v: string | number, o: B<{ r: string[]; b: number }>, p: B<{ a: number }>):
    v is string { p.v = { a: 1 }; const r = o.v.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: tested
export class B<T> { constructor(public v: T) { } }
export function f(v: string | number, o: B<{ r: string[]; b: number }>, p: B<{ a: number }>):
    v is string { p.v = { a: 1 }; const r = o.v.r; if (r === undefined || r === null)
    return typeof v === "string"; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: two Maps
export function f(v: string | number, m: Map<string, { r: string[]; b: number }>, n: Map<string,
    { a: number }>): v is string { n.set("k", { a: 1 }); const q = m.get("k"); if (q ===
    undefined) return typeof v === "string"; const r = q.r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// ok: tested
export function f(v: string | number, m: Map<string, { r: string[]; b: number }>, n: Map<string,
    { a: number }>): v is string { n.set("k", { a: 1 }); const q = m.get("k"); if (q ===
    undefined) return typeof v === "string"; const r = q.r; if (r === undefined || r === null)
    return typeof v === "string"; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: two Sets
export function f(v: string | number, m: Set<{ r: string[]; b: number }>, n: Set<{ a: number
    }>): v is string { n.add({ a: 1 }); for (const q of m) { const r = q.r; try { r.length; }
    catch { return false; } } return typeof v === "string"; }

//// ok: tested
export function f(v: string | number, m: Set<{ r: string[]; b: number }>, n: Set<{ a: number
    }>): v is string { n.add({ a: 1 }); for (const q of m) { const r = q.r; if (r === undefined
    || r === null) continue; try { r.length; } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: two objects of one generic interface
export interface B<T> { v: T }
export function f(v: string | number, o: B<{ r: string[]; b: number }>, p: B<{ a: number }>):
    v is string { p.v = { a: 1 }; const r = o.v.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: tested
export interface B<T> { v: T }
export function f(v: string | number, o: B<{ r: string[]; b: number }>, p: B<{ a: number }>):
    v is string { p.v = { a: 1 }; const r = o.v.r; if (r === undefined || r === null)
    return typeof v === "string"; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }
"#;

/// Two objects of one generic class, or two `Map`s or `Set`s, are one where what they hold may be.
#[test]
fn two_of_one_generic_type_may_be_one_object() {
    check(GENERIC_SIBLINGS);
}

const MADE_FIELDS: &str = r#"
//// STC0083: a field given null!, by a constructor that may return before
export class C { r: string[] = null!; constructor(b: boolean) { if (b) return; this.r = []; } }
export function f(v: string | number, c: C): v is string { const r = c.r; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// ok: tested
export class C { r: string[] = null!; constructor(b: boolean) { if (b) return; this.r = []; } }
export function f(v: string | number, c: C): v is string { const r = c.r; if (r === undefined ||
    r === null) return typeof v === "string"; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a field given null!, read by an interface
export interface I { r: string[] } export class C implements I { r: string[] = null!; }
export function f(v: string | number, c: I): v is string { const r = c.r; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }
export function main(): boolean { return f("a", new C()); }

//// ok: tested
export interface I { r: string[] } export class C implements I { r: string[] = null!; }
export function f(v: string | number, c: I): v is string { const r = c.r; if (r === undefined ||
    r === null) return typeof v === "string"; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }
export function main(): boolean { return f("a", new C()); }

//// STC0083: a field given null! by a subclass
export class A { r: string[] = []; } export class C extends A { override r: string[] = null!; }
export function f(v: string | number, c: A): v is string { const r = c.r; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// ok: tested
export class A { r: string[] = []; } export class C extends A { override r: string[] = null!; }
export function f(v: string | number, c: A): v is string { const r = c.r; if (r === undefined ||
    r === null) return typeof v === "string"; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: a field of a class that is exported, just made
export class C1 { r: string[] = []; }
export function f(v: string | number): v is string { const r = new C1().r; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a field given null! of a class that is exported, just made
export class C1 { r: string[] = null!; }
export function f(v: string | number): v is string { const r = new C1().r; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a field given what another class gives its own, null!
export class C1 { r: string[] = null!; }
export class C0 { r: string[] = new C1().r; }
export function f(v: string | number, o: C0): v is string { const r = o.r; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a field given what another class gives its own
export class C1 { r: string[] = []; }
export class C0 { r: string[] = new C1().r; }
export function f(v: string | number, o: C0): v is string { const r = o.r; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a literal beside a class whose field of the name is given null!
export class Page { rows: string[][] = null!; load(s: string): void { this.rows =
    [s.split(",")]; } }
export function f(v: string | number, s: string): v is string { const t = { rows: [s.split(",")]
    }; for (const r of t.rows) { try { r.length; } catch { return false; } } return typeof v ===
    "string"; }

//// ok: a member beside a class whose private field of the name is given null!
export class Page { private items: string[] = null!; load(s: string): void { this.items =
    s.split(","); } n(): number { return this.items.length; } }
export function f(v: string | number, s: string): v is string { const t = { items: s.split(",")
    }; const r = t.items; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// ok: a literal that a function makes beside such a class
export class Page { items: string[] = null!; load(s: string): void { this.items = s.split(",");
    } }
function mk(s: string): { items: string[] } { return { items: s.split(",") }; }
export function f(v: string | number, s: string): v is string { const r = mk(s).items; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: literals that a callback makes beside such a class
export class Lazy { r: string[] = null!; init(): void { this.r = []; } }
export function f(v: string | number, xs: string[]): v is string { for (const { r } of
    xs.map((x) => ({ r: [x] }))) { try { r.length; } catch { return false; } } return typeof v
    === "string"; }

//// STC0083: such a class read by an interface
export class Page { items: string[] = null!; load(s: string): void { this.items = s.split(",");
    } }
export function f(v: string | number, t: { items: string[] }): v is string { const r = t.items;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }
"#;

/// A field is read by an interface, by a base class and past a constructor that returned.
#[test]
fn a_field_is_what_the_class_that_was_made_gives_it() {
    check(MADE_FIELDS);
}

const STAYS: &str = r#"
//// STC0083: sort
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs[0] !==
    undefined) { xs.sort((a, b) => 1); const r = (xs as string[][])[0]; try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; } return typeof v === "string";
    }

//// STC0083: satisfies loop
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string { xs[2] =
    ["a"]; for ((o.r satisfies string[]) of xs) { } const r = o.r; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: tested, by pattern
export function f(v: string | number, o: { r?: string[] }): v is string { if (o.r === undefined)
    return typeof v === "string"; const { r } = o as { r: string[] }; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: own map past h
export function f(v: string | number, h: () => void): v is string { const m = new Map<string,
    string[]>(); m.set("a", []); h(); const r = m.get("a")!; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: list pattern
export function f(v: string | number, w: [string[]], l: { length: number }): v is string {
    l.length = 5; const [r] = w; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: tested through a cast, given on
function nn<A>(x: A): NonNullable<A> { return x!; }
export function f(v: string | number, o: { r?: string[] }): v is string { if ((o as { r:
    string[] }).r === undefined) return typeof v === "string"; const r = nn(o.r); try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: the filter drops holes
export function f(v: string | number, ys: string[][], l: { length: number }): v is string {
    l.length++; for (const r of ys.filter((y) => y !== null)) { try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: rest of a cast copy past a test
export function f(v: string | number, p: { r?: string[]; a: number }): v is string { if (p.r ===
    undefined) return typeof v === "string"; const { b, ...z } = { ...p, b: 1 } as { b: number;
    r: string[] }; const r = z.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }
"#;

/// Each right, and refused with its repair: what is left (I-2728).
#[test]
fn a_right_guard_that_the_proof_does_not_follow_stays_refused() {
    check(STAYS);
}

/// `count` lines, each of its number.
fn lines(count: usize, line: &dyn Fn(usize) -> String) -> String {
    (0..count).fold(String::new(), |mut all, at| {
        let _ = writeln!(all, "  {}", line(at));
        all
    })
}

/// A guard given `given` too, whose body is `body`, past `before` it.
fn guard(before: &str, given: &str, body: &str) -> String {
    format!(
        "{before}export function f(v: string | number, {given}): v is string {{\n{body}  return typeof v === \"string\";\n}}\n"
    )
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

/// The ways that a value goes in a large guard, by names, casts and calls, are followed in bounded
/// time.
#[test]
fn the_ways_of_large_guards_are_followed_in_bounded_time() {
    let programs = [
        (
            "ok: one function of an object, called many times",
            guard(
                "function g(q: { w: { r: string[] } }): { r: string[] } { return q.w; }\n",
                "o: { w: { r: string[] } }",
                &lines(300, &|at| {
                    format!(
                        "const r{at} = g(o).r; try {{ if (r{at}.length === 0) {{ }} }} catch {{ return false; }}"
                    )
                }),
            ),
        ),
        (
            "ok: many names of an object, each read by",
            guard(
                "",
                "o: { w: { r: string[] } }",
                &lines(300, &|at| {
                    format!(
                        "const a{at} = o; const r{at} = a{at}.w.r; try {{ if (r{at}.length === 0) {{ }} }} catch {{ return false; }}"
                    )
                }),
            ),
        ),
        (
            "ok: a name that is given an object many times",
            guard(
                "",
                "o: { r: string[] }",
                &format!(
                    "  let q = o;\n{}",
                    lines(300, &|at| format!(
                        "q = o; const r{at} = q.r; try {{ if (r{at}.length === 0) {{ }} }} catch {{ return false; }}"
                    ))
                ),
            ),
        ),
        (
            "ok: many casts of an object, each tested",
            guard(
                "",
                "o: { r?: string[] }",
                &lines(300, &|at| {
                    format!(
                        "const q{at} = o as {{ r: string[] }}; if (q{at}.r === undefined) return typeof v === \"string\"; const r{at} = q{at}.r; try {{ if (r{at}.length === 0) {{ }} }} catch {{ return false; }}"
                    )
                }),
            ),
        ),
        (
            "ok: many functions, each of which gives what one of two others does",
            guard(
                &lines(200, &|at| {
                    format!(
                        "function g{at}(q: {{ r: string[] }}): {{ r: string[] }} {{ return q.r.length > 1 ? g{next}(q) : g{far}(q); }}",
                        next = (at + 1) % 200,
                        far = (at * 7 + 3) % 200
                    )
                }),
                "o: { r: string[] }",
                "  const r = g0(o).r; try { if (r.length === 0) { } } catch { return false; }\n",
            ),
        ),
    ];
    check_in_time(&programs);
}

/// What a large guard stores by other types, and what it runs of its caller's, is asked of in
/// bounded time.
#[test]
fn the_stores_of_large_guards_are_followed_in_bounded_time() {
    let programs = [
        (
            "ok: many objects put on the way",
            guard(
                "",
                "o: { w: { r: string[] } }, p: { w: { r: string[] } }",
                &lines(300, &|at| {
                    format!(
                        "p.w = {{ r: [] }}; const r{at} = o.w.r; try {{ if (r{at}.length === 0) {{ }} }} catch {{ return false; }}"
                    )
                }),
            ),
        ),
        (
            "ok: many stores by a sibling, each tested",
            guard(
                "",
                "o: { r: string[]; b: number }, p: { r?: string[]; a: number }",
                &lines(300, &|at| {
                    format!(
                        "p.r = undefined; const r{at} = o.r; if (r{at} === undefined) return typeof v === \"string\"; try {{ if (r{at}.length === 0) {{ }} }} catch {{ return false; }}"
                    )
                }),
            ),
        ),
        (
            "ok: many calls of the caller's, each tested",
            guard(
                "",
                "o: { r: string[] }, h: () => void",
                &lines(300, &|at| {
                    format!(
                        "h(); const r{at} = o.r; if (r{at} === undefined || r{at} === null) return typeof v === \"string\"; try {{ if (r{at}.length === 0) {{ }} }} catch {{ return false; }}"
                    )
                }),
            ),
        ),
        (
            "ok: a list put in another order many times, each tested",
            guard(
                "",
                "xs: (string[] | undefined)[]",
                &lines(300, &|at| {
                    format!(
                        "xs.reverse(); if (xs[0] === undefined) return typeof v === \"string\"; const r{at} = xs[0]!; try {{ if (r{at}.length === 0) {{ }} }} catch {{ return false; }}"
                    )
                }),
            ),
        ),
    ];
    check_in_time(&programs);
}

/// Many types, each of which lets a row be missing that another names, are compared in bounded
/// time.
#[test]
fn many_types_are_compared_in_bounded_time() {
    let count = 150;
    let types = lines(count, &|at| {
        format!("type P{at} = {{ r?: string[]; a{at}: number }};")
    });
    let given: Vec<String> = (0..count).map(|at| format!("p{at}: P{at}")).collect();
    let given = format!("o: {{ r: string[]; b: number }}, {}", given.join(", "));
    let stores = lines(count, &|at| format!("p{at}.r = undefined;"));
    let read = "try { if (r.length === 0) { } } catch { return false; }\n";
    let told = "if (r === undefined) return typeof v === \"string\";";
    check_in_time(&[
        (
            "STC0083: many siblings",
            guard(&types, &given, &format!("{stores}  const r = o.r; {read}")),
        ),
        (
            "ok: many siblings, tested",
            guard(
                &types,
                &given,
                &format!("{stores}  const r = o.r; {told} {read}"),
            ),
        ),
    ]);
}

/// The links of a long optional chain, the members of two generic types that go on without end, the
/// fields of many classes, each given the next one's, and the defaults of many patterns are asked of
/// in bounded time.
#[test]
fn long_chains_of_types_fields_and_defaults_are_followed_in_bounded_time() {
    let read = "try { if (r.length === 0) { } } catch { return false; }\n";
    let chain = ".n?".repeat(60);
    let boxed = |name: &str, row: &str| {
        let members = lines(40, &|at| format!("a{at}: {name}<[T, {at}]>;"));
        format!("interface {name}<T> {{\n{members}  {row}: string[]\n}}\n")
    };
    let types = boxed("A", "p: number; r") + &boxed("B", "q: number; r?");
    let classes = lines(200, &|at| {
        let given = format!("new C{}().r", at + 1);
        let given = if at == 199 { "null!" } else { &given };
        format!("export class C{at} {{ r: string[] = {given}; }}")
    });
    let defaults = lines(200, &|at| {
        format!("const {{ r: a{} = a{at} }} = o;", at + 1)
    });
    check_in_time(&[
        (
            "ok: a chain of many links",
            guard(
                "interface N { n: N; r: string[] }\n",
                "o: N",
                &format!("  const r = o?{chain}.r; {read}"),
            ),
        ),
        (
            "STC0083: two generic types without end",
            guard(
                &types,
                "o: A<1>, p: B<1>",
                &format!("  p.r = undefined; const r = o.r; {read}"),
            ),
        ),
        (
            "STC0083: a field through many classes, the last one's null!",
            guard(&classes, "o: C0", &format!("  const r = o.r; {read}")),
        ),
        (
            "STC0083: a default through many patterns, the first one's missing",
            guard(
                "",
                "o: { r?: string[] | null }",
                &format!(
                    "  const a0: string[] | null = null;\n{defaults}  const r = a200!; {read}"
                ),
            ),
        ),
    ]);
}
