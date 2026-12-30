//! What tells the proof of a guard's `catch` of a row, past what `predicate_calls.rs` states: the
//! one call that gives it, a chain of lengths, a number of the caller's, a copy by its name, a
//! `filter`, a pattern and a key of a union (PRF-293, D-1726 to D-1732; I-900, I-2486, I-2728),
//! each beside a guard that is wrong by one step.
//!
//! A case is a line `//// <verdict>: <what it tries>` and its program. Each verdict is what the
//! program gives in Node: `ok` where it is `false` of no `string`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::check_verdicts as check;
use submilli_front_end::FileId;

const RUNS: &str = r#"
//// ok: exported first
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: exported first, no test
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { const r = first(xs); try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: exported second past a test of one
export function first(q: string[][]): string[] { return q[1]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: exported, two calls, one untested in another function
export function first(q: string[][]): string[] { return q[0]; }
export function other(q: string[][]): string[] { return first(q); }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: not exported, called untested elsewhere
function first(q: string[][]): string[] { return q[0]; }
export function other(q: string[][]): string[] { return first(q); }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: called twice in the guard, second untested and read
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (xs.length
    < 1) return typeof v === "string"; const s = first(xs); const r = first(ys); try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: called twice in the guard, second untested and not read
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (xs.length
    < 1) return typeof v === "string"; const r = first(xs); const s = first(ys); try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: exported at an index
export function at(q: string[][], i: number): string[] { return q[i]; }
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i <
    xs.length; i++) { const r = at(xs, i); try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: exported at an index plus one
export function at(q: string[][], i: number): string[] { return q[i + 1]; }
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i <
    xs.length; i++) { const r = at(xs, i); try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: exported at a caller's index
export function at(q: string[][], i: number): string[] { return q[i]; }
export function f(v: string | number, xs: string[][], n: number): v is string { if (n >= 0 && n <
    xs.length) { const r = at(xs, n); try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: exported at, i++
export function at(q: string[][], i: number): string[] { return q[i]; }
export function f(v: string | number, xs: string[][]): v is string { let i = 0; while (i <
    xs.length) { const r = at(xs, i++); try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: exported at, ++i
export function at(q: string[][], i: number): string[] { return q[i]; }
export function f(v: string | number, xs: string[][]): v is string { let i = 0; while (i <
    xs.length) { const r = at(xs, ++i); try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: exported pops first
export function first(q: string[][]): string[] { q.pop(); return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: exported pops first, two
export function first(q: string[][]): string[] { q.pop(); return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 2)
    return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: exported pop mark
export function take(q: string[][]): string[] { return q.pop()!; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = take(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: exported pop mark, twice
export function take(q: string[][]): string[] { return q.pop()!; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const s = take(xs); const r = take(xs); try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// ok: exported at mark
export function last(q: string[][]): string[] { return q.at(-1)!; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = last(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: exported slice pop
export function last(q: string[][]): string[] { return q.slice(-1).pop()!; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = last(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: method
class C { first(q: string[][]): string[] { return q[0]; } }
export function f(v: string | number, xs: string[][]): v is string { const c = new C(); if
    (xs.length < 1) return typeof v === "string"; const r = c.first(xs); try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: method untested
class C { first(q: string[][]): string[] { return q[0]; } }
export function f(v: string | number, xs: string[][]): v is string { const c = new C(); const r =
    c.first(xs); try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: static method
class C { static first(q: string[][]): string[] { return q[0]; } }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = C.first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: method overridden
class C { first(q: string[][]): string[] { return q[0]; } } class D extends C { first(q:
    string[][]): string[] { return q[1]; } }
export function f(v: string | number, xs: string[][], b: boolean): v is string { const c: C = b ?
    new C() : new D(); if (xs.length < 1) return typeof v === "string"; const r = c.first(xs); try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: method of this rows
class C { rows: string[][] = [["a"]]; first(): string[] { return this.rows[0]; } }
export function f(v: string | number, c: C): v is string { if (c.rows.length < 1) return typeof v
    === "string"; const r = c.first(); try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: closure given on before
export function f(v: string | number, xs: string[][], h: (g: () => string[]) => string[]): v is
    string { const g = () => xs[0]; const s = h(g); const r = g(); try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: recursion hands the same, exported
export function at(q: string[][], n: number): string[] { if (n > 0) return at(q, n - 1);
    return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(xs, 1); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: recursion hands the same
function at(q: string[][], n: number): string[] { if (n > 0) return at(q, n - 1); return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(xs, 1); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: recursion pops
function at(q: string[][], n: number): string[] { if (n > 0) { q.pop(); return at(q, n - 1); }
    return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(xs, 1); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: recursion pops, exported
export function at(q: string[][], n: number): string[] { if (n > 0) { q.pop(); return at(q, n -
    1); } return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(xs, 1); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: recursion index
export function at(q: string[][], j: number): string[] { if (j < 5) return at(q, j + 1);
    return q[j]; }
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i <
    xs.length; i++) { const r = at(xs, i); try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: recursion index same
export function at(q: string[][], j: number, n: number): string[] { if (n > 0) return at(q, j, n -
    1); return q[j]; }
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i <
    xs.length; i++) { const r = at(xs, i, 2); try { if (r.length > 3) { } } catch { return false;
    } } return typeof v === "string"; }

//// STC0083: recursion another list
export function at(q: string[][], p: string[][], n: number): string[] { if (n > 0) return at(p, q,
    n - 1); return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (xs.length
    < 1) return typeof v === "string"; const r = at(xs, ys, 1); try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: two exported
export function first(q: string[][]): string[] { return q[0]; } export function one(p:
    string[][]): string[] { return first(p); }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = one(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: three exported, the middle pops
export function first(q: string[][]): string[] { return q[0]; } export function one(p:
    string[][]): string[] { p.pop(); return first(p); } export function two(p: string[][]):
    string[] { return one(p); }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = two(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: exported, row reads in try
export function size(q: string[][]): number { return q[0].length; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; try { if (size(xs) > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: exported, row reads in try, again
export function size(q: string[][]): number { return q[0].length; }
export function f(v: string | number, xs: string[][]): v is string { try { if (size(xs) > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: exported, row reads in try of a second call
export function size(q: string[][]): number { return q[0].length; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (xs.length
    < 1) return typeof v === "string"; try { if (size(xs) > 3) { } if (size(ys) > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: exported, argument is a made list
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number): v is string { const xs = [["a"]]; const r = first(xs); try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: exported, at a member
export function first(q: { l: string[][] }): string[] { return q.l[0]; }
export function f(v: string | number, o: { l: string[][] }): v is string { if (o.l.length < 1)
    return typeof v === "string"; const r = first(o); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: default of a parameter
export function first(q: string[][], p: string[][] = []): string[] { return p[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: hole through a cast
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs.length <
    1) return typeof v === "string"; const r = first(xs as string[][]); try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: exported, its other argument pops the list
export function at(q: string[][], s: string[]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(xs, xs.pop()!); try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: exported, swapped in the function
export function at(q: string[][], p: string[][]): string[] { q = p; return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (xs.length
    < 1) return typeof v === "string"; const r = at(xs, ys); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: exported, order in the function, negative
export function pick(q: string[][], i: number): string[] { return i < q.length ? q[i] : ["z"]; }
export function f(v: string | number, xs: string[][]): v is string { let i = -1; i += xs.length;
    const r = pick(xs, i); try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: exported, order in the function of the caller's
export function pick(q: string[][], i: number): string[] { return i >= 0 && i < q.length ? q[i] :
    ["z"]; }
export function f(v: string | number, xs: string[][], n: number): v is string { const r = pick(xs,
    n); try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: exported, an index that may be NaN
export function pick(q: string[][], i: number): string[] { if (i < 0 || i >= q.length)
    return ["z"]; return q[i]; }
export function f(v: string | number, xs: string[][], n: number): v is string { let a = 1; let b =
    1; for (let k = 0; k < 2000; k++) { a = a + a; b = b + b; } const r = pick(xs, a - b); try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a method of a subclass gives another row
class C { first(q: string[][]): string[] { return q[0]; } }
class D extends C { first(q: string[][]): string[] { return q[4]; } }
function make(n: number): C { return n > 0 ? new D() : new C(); }
export function f(v: string | number, xs: string[][], n: number): v is string { const c = make(n);
    if (xs.length < 1) return typeof v === "string"; const r = c.first(xs); try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a method of what the object holds
class C { constructor(readonly own: string[][]) {} first(): string[] { return this.own[0]; } }
export function f(v: string | number, xs: string[][]): v is string { const c = new C(xs); if
    (c.own.length < 1) return typeof v === "string"; const r = c.first(); try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a method of what the object holds, untested
class C { constructor(readonly own: string[][]) {} first(): string[] { return this.own[0]; } }
export function f(v: string | number, xs: string[][]): v is string { const c = new C(xs); const r
    = c.first(); try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a method of what another object holds
class C { constructor(readonly own: string[][]) {} first(): string[] { return this.own[0]; } }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { const c = new
    C(xs); const d = new C(ys); if (c.own.length < 1) return typeof v === "string"; const r =
    d.first(); try { if (r.length > 3) { } } catch { return false; } return typeof v === "string";
    }

//// STC0083: an argument that is spread
export function at(q: string[][], j: number): string[] { return q[j]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { const t:
    [string[][], number] = [ys, 0]; if (xs.length < 1) return typeof v === "string"; const r =
    at(...t); try { if (r.length > 3) { } } catch { return false; } return typeof v === "string";
    }

//// STC0083: a parameter with a default
export function at(q: string[][], j: number = 3): string[] { return q[j]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a parameter given again
export function at(q: string[][], j: number): string[] { j += 1; return q[j]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(xs, 0); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: two arguments the other way
export function at(q: string[][], p: string[][]): string[] { return p[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (xs.length
    < 1) return typeof v === "string"; const r = at(xs, ys); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: recursion with a copy that is shorter
export function at(q: string[][], n: number): string[] { if (n > 0) return at(q.slice(1), n - 1);
    return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(xs, 1); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: recursion by an index that grows
export function at(q: string[][], j: number, n: number): string[] { if (n > 0) return at(q, j + 1,
    n - 1); return q[j]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(xs, 0, 1); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: recursion with the same index
export function at(q: string[][], j: number, n: number): string[] { if (n > 0) return at(q, j, n -
    1); return q[j]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(xs, 0, 1); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: two functions, each calls the other, one pops
export function a0(q: string[][], n: number): string[] { if (n > 0) return b0(q, n - 1);
    return q[0]; }
export function b0(q: string[][], n: number): string[] { q.pop(); if (n > 0) return a0(q, n - 1);
    return []; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = a0(xs, 2); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: one call told within one that is not
export function first(q: string[][]): string[] { return q[0]; }
export function both(q: string[][], p: string[][]): string[] { const a = first(q); const b =
    first(p); return b; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (xs.length
    < 1) return typeof v === "string"; const r = both(xs, ys); try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// ok: one call within another
export function first(q: string[][]): string[] { return q[0]; }
export function both(q: string[][], p: string[][]): string[] { const b = first(q); return b; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (xs.length
    < 1) return typeof v === "string"; const r = both(xs, ys); try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// ok: a function of four, each within the next
export function a1(q: string[][]): string[] { return q[0]; }
export function a2(q: string[][]): string[] { return a1(q); }
export function a3(q: string[][]): string[] { return a2(q); }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = a3(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a function that shortens the list of its caller between
export function first(q: string[][]): string[] { return q[0]; }
export function cut(q: string[][]): void { q.pop(); }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; cut(xs); const r = first(xs); try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: a function called in the try
export function n(q: string[][]): number { return q[0].length; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; try { if (n(xs) > 3) { } } catch { return false; } return typeof
    v === "string"; }

//// STC0083: a function called in the try, untested
export function n(q: string[][]): number { return q[0].length; }
export function f(v: string | number, xs: string[][]): v is string { try { if (n(xs) > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: a function called twice in the try, once past a pop
export function n(q: string[][]): number { return q[0].length; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; try { if (n(xs) > 3) { } xs.pop(); if (n(xs) > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a closure given on that is also called untested
export function f(v: string | number, xs: string[][], h: (g: () => void) => void): v is string {
    const g = () => xs[0]; const s = g(); if (xs.length < 1) return typeof v === "string"; try {
    if (s.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a function called by a fraction
export function at(q: string[][], j: number): string[] { return q[j]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 2)
    return typeof v === "string"; const r = at(xs, 0.5); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a function by an index of the caller's
export function at(q: string[][], j: number): string[] { return q[j]; }
export function f(v: string | number, xs: string[][], n: number): v is string { if (n >= 0 && n <
    xs.length) { const r = at(xs, n); try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: a function by an index of a loop
export function at(q: string[][], j: number): string[] { return q[j]; }
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i <
    xs.length; i++) { const r = at(xs, i); try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: a call: callee call pops
class C { first(q: string[][]): string[] { return q[0]; } }
function mk(q: string[][]): C { q.pop(); return new C(); }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = mk(xs).first(xs); try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: a call: cut returns this
class C { first(q: string[][]): string[] { return q[0]; } cut(q: string[][]): this { q.pop();
    return this; } }
export function f(v: string | number, xs: string[][], c: C): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = c.cut(xs).first(xs); try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: a call: closure gives the object
class C { first(q: string[][]): string[] { return q[0]; } }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const g = () => { xs.pop(); return new C(); }; const r =
    g().first(xs); try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a call: new C
class C { first(q: string[][]): string[] { return q[0]; } }
export function second(q: string[][]): string[] { q.pop(); return new C().first(q); }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = second(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a call: super
class C { first(q: string[][]): string[] { return q[0]; } }
class D extends C { second(q: string[][]): string[] { q.pop(); return super.first(q); } }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = new D(); const r = c.second(xs); try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a call: closure new C
class C { first(q: string[][]): string[] { return q[0]; } }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const g = () => { xs.pop(); return new C().first(xs); }; const r
    = g(); try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a call: array new C
class C { first(q: string[][]): string[] { return q[0]; } }
export function second(q: string[][]): string[] { q.pop(); return [new C()][0].first(q); }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = second(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a call: object
export function first(q: { l: string[][] }): string[] { return q.l[0]; }
export function f(v: string | number, o: { l: (string[] | undefined)[] }): v is string { if
    (o.l.length < 1) return typeof v === "string"; const r = first(o as { l: string[][] }); try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a call: list of lists
export function first(q: string[][][]): string[] { return q[0][0]; }
export function f(v: string | number, xs: (string[] | undefined)[][]): v is string { if (xs.length
    < 1 || xs[0].length < 1) return typeof v === "string"; const r = first(xs as string[][][]);
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a call: generic
export function first<A>(q: A[]): A { return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (xs.length
    < 1) return typeof v === "string"; const zs = xs.map((x, i) => ys[i]); const r = first(zs);
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a call: generic mark
export function first<A>(q: A[]): A { return q[0]; }
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs.length <
    1) return typeof v === "string"; const r = first(xs)!; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a call: generic cast
export function first<A>(q: A[]): A { return q[0]; }
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs.length <
    1) return typeof v === "string"; const r = first(xs) as string[]; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// ok: a call: object, again
export function first(q: { l: string[][] }): string[] { return q.l[0]; }
export function f(v: string | number, o: { l: string[][] }): v is string { if (o.l.length < 1)
    return typeof v === "string"; const r = first(o); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a call: getter in the callee pops
class C { h = new H(); xs: string[][] = []; }
class H { first(q: string[][]): string[] { return q[0]; } }
class D { #c = new H(); ys: string[][]; constructor(ys: string[][]) { this.ys = ys; } get k(): H {
    this.ys.pop(); return this.#c; } }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const d = new D(xs); const r = d.k.first(xs); try { if (r.length
    > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a call: past a call of the caller's
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], h: () => void): v is string { h(); if
    (xs.length < 1) return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// STC0083: a call: past a store of any type
function fill<A>(q: A[], x: A): void { q.unshift(x); }
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { fill(xs,
    ys[7]); if (xs.length < 1) return typeof v === "string"; const r = first(xs); try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a call: past a store by a class of any type
class Put<T> { put(q: T[], x: T): void { q.unshift(x); } }
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { new
    Put<string[]>().put(xs, ys[7]); if (xs.length < 1) return typeof v === "string"; const r =
    first(xs); try { if (r.length > 3) { } } catch { return false; } return typeof v === "string";
    }

//// STC0083: a call: past a length that is written of no list
export function first(q: string[][]): string[] { return q[0]; }
function grow(q: { length: number }): void { q.length++; }
export function f(v: string | number, xs: string[][]): v is string { grow(xs); if (xs.length < 1)
    return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a call: past a store of a chain
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { const zs =
    [ys[5]?.slice()]; const r = first(zs); try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a call: past a String of an object
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], o: { n: number }): v is string { if
    (xs.length < 1) return typeof v === "string"; const s = String(o); const r = first(xs); try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a call: past calls on lists and a sort of texts
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], m: Map<string, string[]>): v is string {
    const t = new Set(["a"]); for (const [a, b] of m) { t.add(a + b.length); } const l =
    [...t].sort().join(",") + xs.map((x) => x.length).join(); if (xs.length < 1) return typeof v
    === "string"; const r = first(xs); try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a call: past a copy of a whole object
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], d: { a: number; b: string }): v is string {
    const e = Object.assign({}, d, { a: 2 }); if (xs.length < 1) return typeof v === "string";
    const r = first(xs); try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: a call: of a store that a call gives, before another guard
const box: { r: string[] } = { r: ["z"] };
export function first(q: string[][]): string[] { return q[0]; }
export function set(): void { const xs: string[][] = []; xs.push(["a"]); if (xs.length < 1)
    return; box.r = first(xs); }
export function g(v: string | number): v is string { try { if (box.r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }
export function f(v: string | number, xs: string[][], n: number): v is string { if (xs.length !==
    n) return typeof v === "string"; for (let i = 0; i < n; i++) { const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: a call: of a store that a call gives, past another guard
const box: { r: string[] } = { r: ["z"] };
export function first(q: string[][]): string[] { return q[0]; }
export function set(): void { const xs: string[][] = []; xs.push(["a"]); if (xs.length < 1)
    return; box.r = first(xs); }
export function f(v: string | number, xs: string[][], n: number): v is string { if (xs.length !==
    n) return typeof v === "string"; for (let i = 0; i < n; i++) { const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }
export function g(v: string | number): v is string { try { if (box.r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a call: a store by brackets
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string {
    xs["unshift"](ys[7]); if (xs.length < 1) return typeof v === "string"; const r = first(xs);
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a call: a store by a mark on the method
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string {
    xs.unshift!(ys[7]); if (xs.length < 1) return typeof v === "string"; const r = first(xs); try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a call: a store by satisfies on the method
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], others: string[][]): v is string {
    (xs.unshift satisfies unknown)(others[7]); if (xs.length < 1) return typeof v === "string";
    const r = first(xs); try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a call: a store by brackets past a chain
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string {
    xs?.["unshift"](ys[7]); if (xs.length < 1) return typeof v === "string"; const r = first(xs);
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a call: a store by a template key
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string {
    xs[`unshift`](ys[7]); if (xs.length < 1) return typeof v === "string"; const r = first(xs);
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a call: a parse that a map is given
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], ss: string[]): v is string { const n =
    ss.map(Number).length; if (xs.length < 1) return typeof v === "string"; const r = first(xs);
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }
"#;

/// A row is asked of the one call that gives it, whatever else may run the function: one that is
/// exported, a method, one that is given on, or that calls itself.
#[test]
fn a_row_is_told_of_by_the_one_call_that_reads_it() {
    check(RUNS);
}

const CHAINS: &str = r#"
//// ok: chain of three
export function f(v: string | number, xs: string[][], ys: string[][], zs: string[][]): v is string
    { if (xs.length !== ys.length || ys.length !== zs.length) return typeof v === "string"; for
    (let i = 0; i < xs.length; i++) { const r = zs[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: chain of three, the other order
export function f(v: string | number, xs: string[][], ys: string[][], zs: string[][]): v is string
    { if (ys.length !== zs.length || xs.length !== ys.length) return typeof v === "string"; for
    (let i = 0; i < xs.length; i++) { const r = zs[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: chain of three, one not equal
export function f(v: string | number, xs: string[][], ys: string[][], zs: string[][]): v is string
    { if (xs.length !== ys.length || ys.length < zs.length) return typeof v === "string"; for (let
    i = 0; i < xs.length; i++) { const r = zs[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: chain of three, no more
export function f(v: string | number, xs: string[][], ys: string[][], zs: string[][]): v is string
    { if (xs.length > ys.length || ys.length > zs.length) return typeof v === "string"; for (let i
    = 0; i < xs.length; i++) { const r = zs[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: chain of three, a pop between
export function f(v: string | number, xs: string[][], ys: string[][], zs: string[][]): v is string
    { if (xs.length !== ys.length || ys.length !== zs.length) return typeof v === "string"; const
    n = xs.length; zs.pop(); for (let i = 0; i < n; i++) { const r = zs[i]; try { if (r.length >
    3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: chain of four
export function f(v: string | number, xs: string[][], ys: string[][], zs: string[][], ws:
    string[][]): v is string { if (xs.length !== ys.length || ys.length !== zs.length || zs.length
    !== ws.length) return typeof v === "string"; for (let i = 0; i < xs.length; i++) { const r =
    ws[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: chain told in two branches, one
export function f(v: string | number, xs: string[][], ys: string[][], zs: string[][], b: boolean):
    v is string { if (xs.length !== ys.length) return typeof v === "string"; if (b) { if
    (ys.length !== zs.length) return typeof v === "string"; } for (let i = 0; i < xs.length; i++)
    { const r = zs[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// ok: chain by a name
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { const n =
    xs.length; const m = ys.length; if (n !== m) return typeof v === "string"; for (let i = 0; i <
    n; i++) { const r = ys[i]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: past a push, one that fails, by a number
export function f(v: string | number, xs: string[][], a: number): v is string { if (xs.length !==
    a) return typeof v === "string"; if (xs.length >= 1) return typeof v === "string";
    xs.push(["r"]); const r = xs[1]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: past a push, by a number
export function f(v: string | number, xs: string[][], a: number): v is string { if (xs.length !==
    a) return typeof v === "string"; xs.push(["r"]); const r = xs[1]; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// STC0083: past a push, by a name
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { const a =
    ys.length; if (xs.length !== a) return typeof v === "string"; xs.push(["r"]); const r = xs[1];
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: past a push, no order
export function f(v: string | number, xs: string[][], a: number): v is string { if (xs.length !==
    a) return typeof v === "string"; const r = xs[0]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: past a push, no length
export function f(v: string | number, xs: string[][], a: number): v is string { if (xs.length >=
    1) return typeof v === "string"; xs.push(["r"]); const r = xs[1]; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// ok: over by a helper, pushed
function cnt(q: string[][], m: number): number { return q[m - 1].length; }
export function f(v: string | number, xs: string[][]): v is string { const m = xs.length; if (m <
    1) return typeof v === "string"; xs.shift(); xs.push(["r"]); try { if (cnt(xs, m) > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: length over
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { const m =
    xs.length; xs.push(["r"]); xs.length = m; const r = xs[0]; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: past a push of the last
export function f(v: string | number, xs: string[][], ys: string[][], zs: string[][]): v is string
    { if (xs.length !== ys.length) return typeof v === "string"; ys.push(["a"]); if (ys.length !==
    zs.length) return typeof v === "string"; for (let i = 0; i < zs.length; i++) { const r =
    xs[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: past a push of the one that is read
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (xs.length
    !== ys.length) return typeof v === "string"; xs.push(["r"]); const r = xs[1]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: of a list that is another at each turn
export function f(v: string | number, xs: string[][], yss: string[][][]): v is string { let n = 0;
    for (const ys of yss) { if (xs.length < ys.length) return typeof v === "string"; if (n > 0) {
    if (ys.length < 2) continue; } n++; } const r = xs[1]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: the length told past the other's, by a number
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (ys.length
    > xs.length) return typeof v === "string"; if (ys.length < 2) return typeof v === "string";
    const r = xs[1]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: the length told before the other's, by a number
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (ys.length
    < 2) return typeof v === "string"; if (ys.length > xs.length) return typeof v === "string";
    const r = xs[1]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: the length told by one too few
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (ys.length
    > xs.length) return typeof v === "string"; if (ys.length < 1) return typeof v === "string";
    const r = xs[1]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: an inner loop's name of another turn
export function f(v: string | number, xs: string[][], ys: string[][], zs: string[][]): v is string
    { for (let n = 0; n < ys.length; n++) { if (xs.length < n) return typeof v === "string"; } for
    (let n = 0; n < zs.length; n++) { const r = xs[n]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: lengths of members
export function f(v: string | number, o: { a: string[][]; b: string[][] }, xs: string[][]): v is
    string { if (xs.length !== o.a.length || o.a.length !== o.b.length) return typeof v ===
    "string"; for (let i = 0; i < xs.length; i++) { const r = o.b[i]; try { if (r.length > 3) { }
    } catch { return false; } } return typeof v === "string"; }

//// STC0083: told of one read alone
export function f(v: string | number, xs: string[][], ys: string[][], zs: string[][], b: boolean):
    v is string { if (ys.length !== zs.length) return typeof v === "string"; if (b) { for (let i =
    0; i < xs.length; i++) { const r = zs[i]; try { if (r.length > 3) { } } catch { return false;
    } } return typeof v === "string"; } if (xs.length !== ys.length) return typeof v === "string";
    for (let i = 0; i < xs.length; i++) { const r = zs[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: told of the second read alone
export function f(v: string | number, xs: string[][], ys: string[][], zs: string[][], b: boolean):
    v is string { if (xs.length !== ys.length) return typeof v === "string"; if (b) { if
    (ys.length !== zs.length) return typeof v === "string"; for (let i = 0; i < xs.length; i++) {
    const r = zs[i]; try { if (r.length > 3) { } } catch { return false; } } } for (let i = 0; i <
    xs.length; i++) { const r = zs[i]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: told of the second read alone, again
export function f(v: string | number, xs: string[][], ys: string[][], zs: string[][]): v is string
    { if (xs.length !== ys.length) return typeof v === "string"; let n = 0; if (ys.length !==
    zs.length) return typeof v === "string"; for (let i = 0; i < xs.length; i++) { const r =
    zs[i]; try { if (r.length > 3) { } } catch { return false; } } for (let i = 0; i < xs.length;
    i++) { const r = zs[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof
    v === "string"; }

//// ok: order: depth r then y
export function f(v: string | number, xs: string[][], p: string[], q: string[], s: string[], t:
    string[], u: string[]): v is string { const i = p.length; const a = q.length; const b =
    s.length; const c = t.length; const d = u.length; const no = typeof v === "string"; if (!(i <
    xs.length)) return no; if (!(d + 1 < xs.length)) return no; if (!(c <= d)) return no; if (!(b
    <= c)) return no; const y = xs[c + 1]; if (!(a <= b)) return no; if (!(i <= a)) return no;
    const r = xs[i]; try { if (r.length > 3) { } } catch { return false; } try { if (y.length > 3)
    { } } catch { return false; } return no; }

//// ok: order: a then b
export function f(v: string | number, xs: string[][], ys: string[][], zs: string[][], ws:
    string[], us: string[]): v is string { let k = 0; const i = ws.length; const j = us.length;
    const no = typeof v === "string"; if (!(j < xs.length)) return no; if (!(i < zs.length))
    return no; if (xs.length !== ys.length) return no; if (ys.length !== zs.length) return no; if
    (!(j <= i)) return no; const a = xs[i]; if (ws.length === 9) { k = 1; } const b = xs[j]; try {
    if (a.length > 3) { } } catch { return false; } try { if (b.length > 3) { } } catch {
    return false; } return no; }

//// ok: order: b then a
export function f(v: string | number, xs: string[][], ys: string[][], zs: string[][], ws:
    string[], us: string[]): v is string { let k = 0; const i = ws.length; const j = us.length;
    const no = typeof v === "string"; if (!(j < xs.length)) return no; if (!(i < zs.length))
    return no; if (xs.length !== ys.length) return no; if (ys.length !== zs.length) return no; if
    (!(j <= i)) return no; const a = xs[i]; if (ws.length === 9) { k = 1; } const b = xs[j]; try {
    if (b.length > 3) { } } catch { return false; } try { if (a.length > 3) { } } catch {
    return false; } return no; }
"#;

/// A length is told by a test of another, whichever was tested first.
#[test]
fn a_length_is_told_by_a_chain_of_others() {
    check(CHAINS);
}

const NUMBERS: &str = r#"
//// ok: as long as a number
export function f(v: string | number, xs: string[][], n: number): v is string { if (xs.length !==
    n) return typeof v === "string"; for (let i = 0; i < n; i++) { const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: as long as a number, n turned
export function f(v: string | number, xs: string[][], n: number): v is string { if (n !==
    xs.length) return typeof v === "string"; for (let i = 0; n > i; i++) { const r = xs[i]; try {
    if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: no more than a number
export function f(v: string | number, xs: string[][], n: number): v is string { if (xs.length > n)
    return typeof v === "string"; for (let i = 0; i < n; i++) { const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: a number no more than the length
export function f(v: string | number, xs: string[][], n: number): v is string { if (n > xs.length)
    return typeof v === "string"; for (let i = 0; i < n; i++) { const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a number no more than the length, up to it
export function f(v: string | number, xs: string[][], n: number): v is string { if (n > xs.length)
    return typeof v === "string"; for (let i = 0; i <= n; i++) { const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: a number less than the length, up to it
export function f(v: string | number, xs: string[][], n: number): v is string { if (n >=
    xs.length) return typeof v === "string"; for (let i = 0; i <= n; i++) { const r = xs[i]; try {
    if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a number itself
export function f(v: string | number, xs: string[][], n: number): v is string { if (n >= 0 && n <
    xs.length) { const r = xs[n]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: a number, down from it, no more
export function f(v: string | number, xs: string[][], n: number): v is string { if (n > xs.length)
    return typeof v === "string"; for (let i = n - 1; i >= 0; i--) { const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a number given again
export function f(v: string | number, xs: string[][], n: number): v is string { if (xs.length !==
    n) return typeof v === "string"; n++; for (let i = 0; i < n; i++) { const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: a number beside another list
export function f(v: string | number, xs: string[][], ys: string[][], n: number): v is string { if
    (xs.length !== n || ys.length !== n) return typeof v === "string"; for (let i = 0; i <
    xs.length; i++) { const r = ys[i]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: a number pushed over
export function f(v: string | number, xs: string[][], n: number): v is string { if (xs.length !==
    n) return typeof v === "string"; xs.pop(); for (let i = 0; i < n; i++) { const r = xs[i]; try
    { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a number told by orders that fail alone, which `NaN` passes
export function f(v: string | number, xs: string[][], n: number): v is string { if (n > xs.length)
    return typeof v === "string"; if (n < 1) return typeof v === "string"; const r = xs[0]; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a number more than it is, met
export function f(v: string | number, xs: string[][], n: number): v is string { if (n > xs.length)
    return typeof v === "string"; if (n >= 1) { const r = xs[0]; try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: told by an order that fails, with no other
export function f(v: string | number, xs: string[][], n: number): v is string { if (n > xs.length)
    return typeof v === "string"; if (!(n < 1)) { const r = xs[0]; try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: told by an order that fails, met on one way
export function f(v: string | number, xs: string[][], n: number, b: boolean): v is string { if (n
    > xs.length) return typeof v === "string"; if (b) { if (!(n >= 1)) return typeof v ===
    "string"; } else { if (n < 1) return typeof v === "string"; } const r = xs[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: told by an order that fails, met on each way
export function f(v: string | number, xs: string[][], n: number, b: boolean): v is string { if (n
    > xs.length) return typeof v === "string"; if (b) { if (!(n >= 1)) return typeof v ===
    "string"; } else { if (!(n > 0)) return typeof v === "string"; } const r = xs[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: as long as a number, no order of it
export function f(v: string | number, xs: string[][], n: number): v is string { if (xs.length ===
    n && n > 0) { const r = xs[0]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: more than a half
export function f(v: string | number, xs: string[][], n: number): v is string { if (n > xs.length)
    return typeof v === "string"; if (n > 0.5) { const r = xs[1]; try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: more than one, two rows
export function f(v: string | number, xs: string[][], n: number): v is string { if (xs.length >= n
    && n > 1) { const r = xs[1]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: more than one, three rows
export function f(v: string | number, xs: string[][], n: number): v is string { if (xs.length >= n
    && n > 1) { const r = xs[2]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: no more than a number that is more
export function f(v: string | number, xs: string[][], n: number): v is string { if (xs.length > n
    - 1 && n > 1) { const r = xs[1]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: the number of each turn
export function f(v: string | number, xs: string[][], ns: number[]): v is string { let k = 0; for
    (const n of ns) { if (k > 0) { for (let i = 0; i < n; i++) { const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } } } if (xs.length < n) return typeof v ===
    "string"; k++; } return typeof v === "string"; }

//// ok: the number of each turn, tested in it
export function f(v: string | number, xs: string[][], ns: number[]): v is string { for (const n of
    ns) { if (xs.length >= n) { for (let i = 0; i < n; i++) { const r = xs[i]; try { if (r.length
    > 3) { } } catch { return false; } } } } return typeof v === "string"; }

//// STC0083: two numbers
export function f(v: string | number, xs: string[][], n: number, m: number): v is string { if
    (xs.length !== n) return typeof v === "string"; for (let i = 0; i < m; i++) { const r = xs[i];
    try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: a number, no more and less by the least of it
export function f(v: string | number, xs: string[][], n: number): v is string { for (let i = 0; i
    < Math.min(n, xs.length); i++) { const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: a number, the length of a push past it
export function f(v: string | number, xs: string[][], n: number): v is string { if (xs.length !==
    n) return typeof v === "string"; xs.push(["r"]); for (let i = 0; i < n; i++) { const r =
    xs[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: by a number, the second read alone
export function f(v: string | number, xs: string[][], n: number, b: boolean): v is string { if
    (xs.length < n) return typeof v === "string"; if (b) { if (n < 2) return typeof v ===
    "string"; if (n >= 2) { const r = xs[1]; try { if (r.length > 3) { } } catch { return false; }
    } return typeof v === "string"; } const r = xs[1]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a number: both missing
export function f(v: string | number, xs: string[][], ns: number[], ms: number[]): v is string {
    const n = ns[0]; const m = ms[0]; if (n !== m) return typeof v === "string"; if (n > xs.length
    || n < 1) return typeof v === "string"; const r = xs[0]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a number: k undefined
export function f(v: string | number, xs: string[][], ns: number[], k: number | undefined): v is
    string { const n = ns[0]; if (n !== k) return typeof v === "string"; if (n > xs.length || n <
    1) return typeof v === "string"; const r = xs[0]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a number: map gets
export function f(v: string | number, xs: string[][], m: Map<string, number>): v is string { const
    n = m.get("a")!, k = m.get("b")!; if (n !== k) return typeof v === "string"; if (n > xs.length
    || n < 1) return typeof v === "string"; const r = xs[0]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a number: itself, cast
export function f(v: string | number, xs: string[][], s: string): v is string { const n = s as
    unknown as number; if (n !== n) return typeof v === "string"; if (n > xs.length || n < 1)
    return typeof v === "string"; const r = xs[0]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a number: past a store of any type
function fill<A>(q: A[], x: A): void { q.unshift(x); }
export function f(v: string | number, xs: string[][], ys: string[][], n: number): v is string {
    fill(xs, ys[7]); if (xs.length !== n) return typeof v === "string"; for (let i = 0; i < n;
    i++) { const r = xs[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof
    v === "string"; }

//// ok: a number: beside a cast, over to it
export function cfg(s: string): { p: number } { return JSON.parse(s) as { p: number }; }
export function f(v: string | number, xs: string[][], n: number): v is string { if (n < xs.length)
    { for (let i = 0; i < n; i++) { const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } } } return typeof v === "string"; }

//// ok: a number: beside a cast, more than two
export function cfg(s: string): { p: number } { return JSON.parse(s) as { p: number }; }
export function f(v: string | number, xs: string[][], n: number): v is string { if (!(2 < n && n
    <= xs.length)) return typeof v === "string"; const r = xs[1]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: a number: beside a cast, one at least
export function cfg(s: string): { p: number } { return JSON.parse(s) as { p: number }; }
export function f(v: string | number, xs: string[][], n: number): v is string { if (!(n >= 1 && n
    <= xs.length)) return typeof v === "string"; const r = xs[0]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: a number: beside a cast, less than the length
export function cfg(s: string): { p: number } { return JSON.parse(s) as { p: number }; }
export function f(v: string | number, xs: string[][], n: number): v is string { if (!(n > 0 &&
    xs.length > n)) return typeof v === "string"; const r = xs[0]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: a number: beside a cast, two tests that fail
export function cfg(s: string): { p: number } { return JSON.parse(s) as { p: number }; }
export function f(v: string | number, xs: string[][], n: number): v is string { if (!(n >= 2))
    return typeof v === "string"; if (!(xs.length >= n)) return typeof v === "string"; const r =
    xs[1]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a number: past texts of numbers
export function f(v: string | number, xs: string[][], n: number): v is string { if (xs.length !==
    n) return typeof v === "string"; let s = ""; for (let i = 0; i < n; i++) { s += String(i) +
    `${i}`; const r = xs[i]; try { if (r.length > 3) { s += r.join(","); } } catch { return false;
    } } return typeof v === "string"; }

//// STC0083: a number: a store by brackets
export function f(v: string | number, xs: string[][], ys: string[][], n: number): v is string {
    xs["push"](ys[7]); if (xs.length !== n) return typeof v === "string"; for (let i = 0; i < n;
    i++) { const r = xs[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof
    v === "string"; }
"#;

/// An index is told by a number of the caller's, which may be no whole one, or `NaN`.
#[test]
fn an_index_is_told_by_a_number_that_need_not_be_whole() {
    check(NUMBERS);
}

const COPIES: &str = r#"
//// ok: copy then pop the list
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.slice(); xs.pop(); const r = c[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: copy popped then the list
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.slice(); c.pop(); const r = xs[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: copy popped then the copy
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.slice(); c.pop(); const r = c[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: copy popped twice of two
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 2)
    return typeof v === "string"; const c = xs.slice(); c.pop(); c.pop(); const r = c[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: copy popped once of two
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 2)
    return typeof v === "string"; const c = xs.slice(); c.pop(); const r = c[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: copy given on popped
export function f(v: string | number, xs: string[][], h: (a: string[][]) => void): v is string {
    if (xs.length < 1) return typeof v === "string"; const c = xs.slice(); h(c); const r = c[0];
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: copy cut
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.slice(); c.length = 0; const r = xs[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: copy cut, the copy
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.slice(); c.length = 0; const r = c[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: copy by map, popped
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.map((x) => x); c.pop(); const r = xs[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: copy by spread, popped
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = [...xs]; c.pop(); const r = xs[0]; try { if (r.length
    > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: copy by spread, list popped
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = [...xs]; xs.pop(); const r = c[0]; try { if (r.length
    > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: the copy's row popped of its own
export function f(v: string | number, xs: string[][][]): v is string { if (xs.length < 1 ||
    xs[0].length < 1) return typeof v === "string"; const c = xs.slice(); c[0].pop(); const r =
    xs[0][0]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string";
    }

//// ok: the copy's other row given
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.slice(); c.splice(0, 1); const r = xs[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: copy popped in a closure, the copy
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.slice(); const g = () => { c.pop(); }; g(); const r
    = c[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: copy named again
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.slice(); const d = c; d.pop(); const r = c[0]; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: reverse is no copy
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.reverse(); c.pop(); const r = xs[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: drained copy, list read
export function f(v: string | number, xs: string[][]): v is string { const c = xs.slice(); while
    (c.length > 0) c.pop(); for (let i = 0; i < xs.length; i++) { const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: worklist copy
export function f(v: string | number, xs: string[][]): v is string { const c = xs.slice(); while
    (c.length > 0) { const r = c.pop()!; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: copy popped, loop over the list
export function f(v: string | number, xs: string[][]): v is string { const c = xs.slice(); for
    (let i = 0; i < xs.length; i++) { c.shift(); const r = xs[i]; try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: concat
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (xs.length
    < 1) return typeof v === "string"; const r = ys.concat(xs)[0]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: concat of none
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { const r =
    ys.concat(xs)[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: concat of the first
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (ys.length
    < 1) return typeof v === "string"; const r = ys.concat(xs)[0]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: concat, last
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (xs.length
    < 1) return typeof v === "string"; const r = ys.concat(xs).pop()!; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// ok: concat of a list of one's own
export function f(v: string | number, ys: string[][]): v is string { const r =
    ys.concat([["a"]])[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// ok: two spreads
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (xs.length
    < 1) return typeof v === "string"; const r = [...ys, ...xs][0]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: two spreads, two asked of one
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (xs.length
    < 1) return typeof v === "string"; const r = [...ys, ...xs][1]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: concat by name
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (xs.length
    < 1) return typeof v === "string"; const c = ys.concat(xs); const r = c[0]; try { if (r.length
    > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a copy that is given another row by a hole
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.slice(); c.length = 3; const r = c[2]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a copy in another function that pops it
export function f(v: string | number, xs: string[][]): v is string { const c = xs.slice(); const g
    = () => { c.length = 0; }; if (c.length < 1) return typeof v === "string"; g(); const r =
    c[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a copy that a loop empties
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.slice(); for (const x of xs) { c.shift(); } const r
    = c[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a filter, untested
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.filter((x) => x.length > 0); const r = c[0]; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a filter, popped past a test of it
export function f(v: string | number, xs: string[][]): v is string { const c = xs.filter((x) =>
    x.length > 0); if (c.length < 1) return typeof v === "string"; c.pop(); const r = c[0]; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a list, past a filter that is popped
export function f(v: string | number, xs: string[][]): v is string { const c = xs.filter((x) =>
    x.length > 0); if (xs.length < 1) return typeof v === "string"; c.pop(); const r = xs[0]; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: rows of a copy are the list's
export function f(v: string | number, xs: string[][][]): v is string { const c = xs.slice(); if
    (xs.length < 1 || xs[0].length < 1) return typeof v === "string"; c[0].pop(); const r =
    xs[0][0]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string";
    }

//// STC0083: a copy that a callback pops
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.slice(); xs.forEach(() => { c.pop(); }); const r =
    c[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a copy of a copy
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.slice(); const d = c.map((x) => x); xs.pop();
    c.pop(); const r = d[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: a copy of a copy that is popped before
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.slice(); c.pop(); const d = c.map((x) => x); const
    r = d[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string";
    }

//// STC0083: a splice's list, and what is left
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.splice(0, 1); const r = xs[0]; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a copy that is returned by a sort
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.slice(); const d = c.sort(); d.pop(); const r =
    c[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: concat of what is no list
export function f(v: string | number, ys: string[][], s: string[]): v is string { const r =
    ys.concat([s])[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: concat with one that is spread
export function f(v: string | number, ys: string[][], xss: string[][][]): v is string { if
    (xss.length < 1) return typeof v === "string"; const r = ys.concat(...xss)[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: concat of a list popped before
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (xs.length
    < 1) return typeof v === "string"; xs.pop(); const r = ys.concat(xs)[0]; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a copy that a closure that nothing calls pops
export function f(v: string | number, xs: string[][]): v is string { const c = xs.slice(); const g
    = () => c.pop()!; for (let i = 0; i < c.length; i++) { const r = c[i]; try { if (r.length > 3)
    { } } catch { return false; } } return typeof v === "string"; }

//// ok: a copy that a closure pops, called past the read
export function f(v: string | number, xs: string[][]): v is string { const c = xs.slice(); const g
    = () => c.pop()!; for (let i = 0; i < c.length; i++) { const r = c[i]; try { if (r.length > 3)
    { } } catch { return false; } } g(); return typeof v === "string"; }

//// STC0083: a copy that a closure pops, called before the read
export function f(v: string | number, xs: string[][]): v is string { const c = xs.slice(); const g
    = () => c.pop()!; if (c.length < 1) return typeof v === "string"; g(); const r = c[0]; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a copy that a closure pops and the function too
export function f(v: string | number, xs: string[][]): v is string { const c = xs.slice(); const g
    = () => c.pop()!; if (c.length < 1) return typeof v === "string"; c.pop(); const r = c[0]; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a copy popped, beside a closure that pops the list, read of the copy
export function f(v: string | number, xs: string[][]): v is string { const c = xs.slice(); const g
    = () => xs.pop()!; if (c.length < 1) return typeof v === "string"; g(); const r = c[0]; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a list: concat by name
export function f(v: string | number, xs: string[][], ys: (string[] | undefined)[]): v is string {
    if (xs.length < 1) return typeof v === "string"; const c = (ys as string[][]).concat(xs);
    const r = c[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a list: concat of a name
export function f(v: string | number, xs: string[][], ys: (string[] | undefined)[]): v is string {
    if (xs.length < 1) return typeof v === "string"; const zs = ys as string[][]; const c =
    zs.concat(xs); const r = c[0]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a list: flat
export function f(v: string | number, xs: string[][], ys: (string[] | undefined)[][]): v is string
    { if (xs.length < 1) return typeof v === "string"; const c = (ys.flat() as
    string[][]).concat(xs); const r = c[0]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a list: number
export function f(v: string | number, xs: (string[] | undefined)[], n: number): v is string {
    const c = xs as string[][]; if (c.length !== n) return typeof v === "string"; for (let i = 0;
    i < n; i++) { const r = c[i]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: a list: map then concat
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (xs.length
    < 1) return typeof v === "string"; const zs = xs.map((x, i) => ys[i]); const c =
    zs.concat(xs); const r = c[0]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a list: a concat past a store of any type
function fill<A>(q: A[], x: A): void { q.unshift(x); }
export function f(v: string | number, xs: string[][], ys: string[][], zs: string[][]): v is string
    { fill(xs, ys[7]); if (zs.length < 1) return typeof v === "string"; const r =
    xs.concat(zs)[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a list: a slice past a store of any type
function fill<A>(q: A[], x: A): void { q.unshift(x); }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { fill(xs,
    ys[7]); if (xs.length < 1) return typeof v === "string"; const c = xs.slice(); c.push(["a"]);
    c.pop(); const r = xs[0]; try { if (r.length > 3) { } } catch { return false; } return typeof
    v === "string"; }

//// STC0083: a list: a spread past a store of a chain
export function f(v: string | number, xs: string[][], ys: string[][]): v is string {
    xs.unshift(ys[5]?.slice()); const c = [...xs]; const r = c[0]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: a list: a map past a static that names its class
class S { static r: string[] = S.g(); static a: string[] = []; static g(): string[] { return S.a;
    } }
export function f(v: string | number, xs: string[][]): v is string { xs.unshift(S.r); const c =
    xs.map((x) => x); const r = c[0]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a list: a spread past a store
export function f(v: string | number, xs: string[][]): v is string { xs.unshift(["a"]); const c =
    [...xs]; const r = c[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: a list: past a String of an object
export function f(v: string | number, xs: string[][], zs: string[][], o: { n: number }): v is
    string { if (zs.length < 1) return typeof v === "string"; const s = String(o); const r =
    xs.concat(zs)[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: a list: past a join and a stringify of lists
export function f(v: string | number, xs: string[][]): v is string { const c = xs.slice(); const s
    = c.join("-") + JSON.stringify([1, "a"]); c.pop(); if (xs.length < 1) return typeof v ===
    "string"; const r = xs[0]; try { if (r.length > 3) { } } catch { return false; } return typeof
    v === "string"; }

//// ok: a list: past a String of a list of itself
type N = N[];
export function f(v: string | number, xs: string[][], q: N): v is string { const s = String(q);
    const c = xs.slice(); c.pop(); if (xs.length < 1) return typeof v === "string"; const r =
    xs[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a list: a store by brackets
export function f(v: string | number, xs: string[][], ys: string[][], zs: string[][]): v is string
    { zs["splice"](0, 0, ys[7]); if (zs.length < 1) return typeof v === "string"; const r =
    xs.concat(zs)[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }
"#;

/// A copy is told from its list by its name, and a list that is made of more has what one of them has.
#[test]
fn a_copy_is_told_from_its_list_by_its_name() {
    check(COPIES);
}

const FILTERS: &str = r#"
//// ok: filter past a some
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x) => x.length
    > 0)) return typeof v === "string"; const r = xs.filter((x) => x.length > 0)[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: filter past a some of another test
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x) => x.length
    > 0)) return typeof v === "string"; const r = xs.filter((x) => x.length > 1)[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: filter past a some, the second
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x) => x.length
    > 0)) return typeof v === "string"; const r = xs.filter((x) => x.length > 0)[1]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: filter past a some, pop
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x) => x.length
    > 0)) return typeof v === "string"; const r = xs.filter((x) => x.length > 0).pop()!; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: filter past a some, by a name
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x) => x.length
    > 0)) return typeof v === "string"; const c = xs.filter((x) => x.length > 0); const r = c[0];
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: filter past a some, popped between
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x) => x.length
    > 0)) return typeof v === "string"; xs.pop(); const r = xs.filter((x) => x.length > 0)[0]; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: filter past a test of its length
export function f(v: string | number, xs: string[][]): v is string { const c = xs.filter((x) =>
    x.length > 0); if (c.length < 1) return typeof v === "string"; const r = c[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: filter pop twice
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x) => x.length
    > 0)) return typeof v === "string"; const c = xs.filter((x) => x.length > 0); c.pop(); const r
    = c[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: filter past a pop of what may be the same list
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (!xs.some((x) => x.length > 0)) return typeof v === "string"; ys.pop(); const r =
    xs.filter((x) => x.length > 0)[0]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a filter past a some of another list
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (!ys.some((x) => x.length > 0)) return typeof v === "string"; const r = xs.filter((x) =>
    x.length > 0)[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a filter past a some that is false
export function f(v: string | number, xs: string[][]): v is string { if (xs.some((x) => x.length >
    0)) return typeof v === "string"; const r = xs.filter((x) => x.length > 0)[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a filter past a some, more than one by its name
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x) => x.length
    > 0)) return typeof v === "string"; const c = xs.filter((x) => x.length > 0); const r = c[1];
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a filter: cast list
export function f(v: string | number, ys: (string[] | undefined)[]): v is string { if
    (!ys.some((x, i) => i === 0)) return typeof v === "string"; const r = (ys as
    string[][]).filter((x, i) => i === 0)[0]; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: a filter: cast list by name
export function f(v: string | number, ys: (string[] | undefined)[]): v is string { const c = ys as
    string[][]; if (!c.some((x, i) => i === 0)) return typeof v === "string"; const r =
    c.filter((x, i) => i === 0)[0]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a filter: filter by name
export function f(v: string | number, ys: (string[] | undefined)[]): v is string { if
    (!ys.some((x, i) => i === 0)) return typeof v === "string"; const c = (ys as
    string[][]).filter((x, i) => i === 0); const r = c[0]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a filter: null
export function f(v: string | number, ys: (string[] | null)[]): v is string { if (!ys.some((x,
    i) => i === 0)) return typeof v === "string"; const r = (ys as string[][]).filter((x, i) => i
    === 0)[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string";
    }
"#;

/// A `filter` past a `some` of the same test gives one.
#[test]
fn a_filter_past_a_some_by_the_same_test_gives_one() {
    check(FILTERS);
}

const PATTERNS: &str = r#"
//// ok: two written in a pattern
export function f(v: string | number, xs: string[][]): v is string { const n = xs.length; [xs[n],
    xs[n + 1]] = [["a"], ["b"]]; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: two written, the second first
export function f(v: string | number, xs: string[][]): v is string { const n = xs.length; [xs[n +
    1], xs[n]] = [["a"], ["b"]]; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: two written, a hole
export function f(v: string | number, xs: string[][]): v is string { const n = xs.length; [xs[n],
    xs[n + 2]] = [["a"], ["b"]]; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: two written of two lists
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { const n =
    xs.length; [ys[n], xs[n + 1]] = [["a"], ["b"]]; for (const r of xs) { try { if (r.length > 3)
    { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: two written, by a function
export function f(v: string | number, xs: string[][], p: string[][]): v is string { const n =
    xs.length; [xs[n], xs[n + 1]] = p; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: swap
export function f(v: string | number, xs: string[][]): v is string { for (let i = 1; i <
    xs.length; i++) { [xs[i - 1], xs[i]] = [xs[i], xs[i - 1]]; } for (const r of xs) { try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: three written
export function f(v: string | number, xs: string[][]): v is string { const n = xs.length; [xs[n],
    xs[n + 1], xs[n + 2]] = [["a"], ["b"], ["c"]]; for (const r of xs) { try { if (r.length > 3) {
    } } catch { return false; } } return typeof v === "string"; }

//// STC0083: written past a pop in the value
export function f(v: string | number, xs: string[][]): v is string { const n = xs.length; [xs[n],
    xs[n + 1]] = [["a"], xs.pop()!]; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: two of a list, a pop between two patterns
export function f(v: string | number, xs: string[][]): v is string { const n = xs.length;
    xs.pop(); [xs[n], xs[n + 1]] = [["a"], ["b"]]; for (const r of xs) { try { if (r.length > 3) {
    } } catch { return false; } } return typeof v === "string"; }

//// STC0083: two of a list, by names that step
export function f(v: string | number, xs: string[][]): v is string { let n = xs.length; [xs[n++],
    xs[n + 1]] = [["a"], ["b"]]; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a target between that may throw
export function f(v: string | number, xs: string[][], ys: string[][][]): v is string { const n =
    xs.length; try { [xs[n + 1], ys[0][0], xs[n]] = [["a"], ["b"], ["c"]]; } catch { } for (const
    r of xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// ok: by two numbers
export function f(v: string | number): v is string { const xs: string[][] = []; [xs[0], xs[1]] =
    [["a"], ["b"]]; for (const r of xs) { try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: by two numbers, one left out
export function f(v: string | number): v is string { const xs: string[][] = []; [xs[0], xs[2]] =
    [["a"], ["b"]]; for (const r of xs) { try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: a pattern: length twice
export function f(v: string | number, xs: string[][]): v is string { [xs[xs.length], xs[xs.length
    + 1]] = [["a"], ["b"]]; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a pattern: length, higher first
export function f(v: string | number, xs: string[][]): v is string { [xs[xs.length + 1],
    xs[xs.length]] = [["a"], ["b"]]; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a pattern: length three
export function f(v: string | number, xs: string[][]): v is string { [xs[xs.length + 2],
    xs[xs.length + 1], xs[xs.length]] = [["a"], ["b"], ["c"]]; for (const r of xs) { try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: a pattern: length twice at the end
export function f(v: string | number, xs: string[][]): v is string { [xs[xs.length],
    xs[xs.length]] = [["a"], ["b"]]; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a pattern: index stepped in value
export function f(v: string | number, xs: string[][]): v is string { let n = xs.length; [xs[n],
    xs[n + 1]] = [["a"], [String(n++)]]; for (const r of xs) { try { if (r.length > 3) { } } catch
    { return false; } } return typeof v === "string"; }

//// STC0083: a pattern: index given in value
export function f(v: string | number, xs: string[][]): v is string { let n = xs.length; [xs[n],
    xs[n + 1]] = [["a"], [String(n = 7)]]; for (const r of xs) { try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: a pattern: index by closure in value
export function f(v: string | number, xs: string[][]): v is string { let n = xs.length; const g =
    () => { n = 7; return "a"; }; [xs[n], xs[n + 1]] = [["a"], [g()]]; for (const r of xs) { try {
    if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a pattern: the list is another in the value
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { let zs = xs;
    const n = zs.length; [zs[n], zs[n + 1]] = [((zs = ys), ["a"]), ["b"]]; const r = zs[zs.length
    - 1]; for (const r of zs) { try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: a pattern: past a store of any type
function fill<A>(q: A[], x: A): void { q.push(x); }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { fill(xs,
    ys[7]); const n = xs.length; [xs[n], xs[n + 1]] = [["a"], ["b"]]; for (const r of xs) { try {
    if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }
"#;

/// The rows that one pattern writes leave no hole between them.
#[test]
fn the_rows_that_one_pattern_writes_leave_no_hole() {
    check(PATTERNS);
}

const KEYS: &str = r#"
//// ok: getter by a key of a union
class C { a: string[] = []; b: string[] = []; k: "a" | "b" = "a"; get g(): string[] {
    return this[this.k]; } }
export function f(v: string | number, c: C): v is string { const r = c.g; try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// ok: read by a key of a union
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { const r = o[k]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: read by a key of a union, one optional
export function f(v: string | number, o: { a: string[]; b?: string[] }, k: "a" | "b"): v is string
    { const r = o[k]; if (r === undefined) return typeof v === "string"; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: read by a key of a union, one cast away
export function f(v: string | number, o: { a: string[]; b?: string[] }, k: "a" | "b"): v is string
    { const r = (o as { a: string[]; b: string[] })[k]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: read by a key of a union, of a store
export function f(v: string | number, o: { a: string[]; b: string[] }, xs: string[][], k: "a" |
    "b"): v is string { o.b = xs[5]; const r = o[k]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: read by a key of a union of a record
export function f(v: string | number, o: Record<string, string[]>, k: "a" | "b"): v is string {
    const r = o[k]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: read by a key of a union of a record of it
export function f(v: string | number, o: Record<"a" | "b", string[]>, k: "a" | "b"): v is string {
    const r = o[k]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: read by keyof
export function f(v: string | number, o: { a: string[]; b: string[] }, k: keyof { a: string[]; b:
    string[] }): v is string { const r = o[k]; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: read by a key of a partial
export function f(v: string | number, o: Partial<Record<"a" | "b", string[]>>, k: "a" | "b"): v is
    string { const r = o[k]!; try { if (r.length > 3) { } } catch { return false; } return typeof
    v === "string"; }

//// ok: in the try
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { try { if (o[k].length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: of a loop over keys
export function f(v: string | number, o: { a: string[]; b: string[] }): v is string { for (const k
    of ["a", "b"] as const) { const r = o[k]; try { if (r.length > 3) { } } catch { return false;
    } } return typeof v === "string"; }

//// STC0083: cast from a record
export function f(v: string | number, o: Record<string, string[]>, k: "a" | "b"): v is string {
    const p = o as { a: string[]; b: string[] }; const r = p[k]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: key of a union, one of two objects lacks it
export function f(v: string | number, o: { a: string[]; b: string[] } | { a: string[]; b:
    string[]; c: string[] }, k: "a" | "b"): v is string { const r = o[k]; try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a delete between
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { delete (o as { b?: string[] }).b; const r = o[k]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a write of undefined by the key
export function f(v: string | number, o: { a: string[]; b: string[] }, xs: string[][], k: "a" |
    "b", j: "a" | "b"): v is string { o[j] = xs[7]; const r = o[k]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: a getter by a key of a union, one a store leaves missing
class C { a: string[] = []; b: string[] = []; k: "a" | "b" = "a"; get g(): string[] {
    return this[this.k]; } }
export function f(v: string | number, xs: string[][]): v is string { const c = new C(); c.a =
    xs[7]; const r = c.g; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: by a key of a wider type
export function f(v: string | number, o: { [k: string]: string[] }, k: "a" | "b"): v is string {
    const r = o[k]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a key: ks0
export function f(v: string | number, o: { a: string[]; b: string[] }, ks: ("a" | "b")[]): v is
    string { const r = o[ks[0]]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a key: const ks0
export function f(v: string | number, o: { a: string[]; b: string[] }, ks: ("a" | "b")[]): v is
    string { const k = ks[0]; const r = o[k]; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: a key: pop
export function f(v: string | number, o: { a: string[]; b: string[] }, ks: ("a" | "b")[]): v is
    string { const k = ks.pop()!; const r = o[k]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a key: map get
export function f(v: string | number, o: { a: string[]; b: string[] }, m: Map<string, "a" | "b">):
    v is string { const r = o[m.get("x")!]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a key: record
export function f(v: string | number, o: { a: string[]; b: string[] }, m: Record<string, "a" |
    "b">, s: string): v is string { const r = o[m[s]]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a key: key(ks)
function key(ks: ("a" | "b")[]): "a" | "b" { return ks[2]; }
export function f(v: string | number, o: { a: string[]; b: string[] }, ks: ("a" | "b")[]): v is
    string { const r = o[key(ks)]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a key: get(o, ks0)
export function get(o: { a: string[]; b: string[] }, k: "a" | "b"): string[] { return o[k]; }
export function f(v: string | number, o: { a: string[]; b: string[] }, ks: ("a" | "b")[]): v is
    string { const r = get(o, ks[0]); try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a key: loop over keys one too far
export function f(v: string | number, o: { a: string[]; b: string[] }, ks: ("a" | "b")[]): v is
    string { for (let i = 0; i <= ks.length; i++) { const r = o[ks[i]]; try { if (r.length > 3) {
    } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a key: for of past a length
export function f(v: string | number, o: { a: string[]; b: string[] }, ks: ("a" | "b")[]): v is
    string { ks.length = 3; for (const k of ks) { const r = o[k]; try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: a key: k!
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b" | undefined):
    v is string { const r = o[k!]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a key: s as
export function f(v: string | number, o: { a: string[]; b: string[] }, s: string): v is string {
    const r = o[s as "a" | "b"]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a key: const s as
export function f(v: string | number, o: { a: string[]; b: string[] }, s: string): v is string {
    const k = s as "a" | "b"; const r = o[k]; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: a key: s as keyof
export function f(v: string | number, o: { a: string[]; b: string[] }, s: string): v is string {
    const r = o[s as keyof typeof o]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a key: Object.keys as
export function f(v: string | number, o: { a: string[]; b: string[] }, m: Record<string, number>):
    v is string { for (const k of Object.keys(m) as ("a" | "b")[]) { const r = o[k]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a key: this ks0
class C { a: string[] = []; b: string[] = []; ks: ("a" | "b")[] = []; get g(): string[] {
    return this[this.ks[0]]; } }
export function f(v: string | number, c: C): v is string { const r = c.g; try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: constructor ks0
class C { a: string[] = []; b: string[] = []; k: "a" | "b"; constructor(ks: ("a" | "b")[]) {
    this.k = ks[0]; } get g(): string[] { return this[this.k]; } }
export function f(v: string | number, c: C): v is string { const r = c.g; try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// ok: a key: ks0 tested
export function f(v: string | number, o: { a: string[]; b: string[] }, ks: ("a" | "b")[]): v is
    string { if (ks.length < 1) return typeof v === "string"; const r = o[ks[0]]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a key: for of keys
export function f(v: string | number, o: { a: string[]; b: string[] }, ks: ("a" | "b")[]): v is
    string { for (const k of ks) { const r = o[k]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: a key: literal list
export function f(v: string | number, o: { a: string[]; b: string[] }): v is string { for (const k
    of ["a", "b"] as const) { const r = o[k]; try { if (r.length > 3) { } } catch { return false;
    } } return typeof v === "string"; }

//// ok: a key: ternary
export function f(v: string | number, o: { a: string[]; b: string[] }, c: boolean): v is string {
    const r = o[c ? "a" : "b"]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a key: const ternary
export function f(v: string | number, o: { a: string[]; b: string[] }, c: boolean): v is string {
    const k = c ? "a" : "b"; const r = o[k]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a key: pick
export function pick(o: { a: string[]; b: string[] }, k: "a" | "b"): string[] { return o[k]; }
export function f(v: string | number, u: { a: string[]; b?: string[] }, k: "a" | "b"): v is string
    { const r = pick(u as { a: string[]; b: string[] }, k); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a key: let
export function f(v: string | number, u: { a: string[]; b?: string[] }, k: "a" | "b"): v is string
    { let o = u as { a: string[]; b: string[] }; const r = o[k]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: a key: let again
export function f(v: string | number, u: { a: string[]; b?: string[] }, z: { a: string[]; b:
    string[] }, k: "a" | "b"): v is string { let o = z; o = u as { a: string[]; b: string[] };
    const r = o[k]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a key: ternary, again
export function f(v: string | number, u: { a: string[]; b?: string[] }, z: { a: string[]; b:
    string[] }, k: "a" | "b", c: boolean): v is string { const o = c ? z : (u as { a: string[]; b:
    string[] }); const r = o[k]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a key: member
export function f(v: string | number, u: { p: { a: string[]; b?: string[] } }, k: "a" | "b"): v is
    string { const w = u as { p: { a: string[]; b: string[] } }; const r = w.p[k]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: pattern
export function f(v: string | number, u: { p: { a: string[]; b?: string[] } }, k: "a" | "b"): v is
    string { const { p } = u as { p: { a: string[]; b: string[] } }; const r = p[k]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: for of
export function f(v: string | number, us: { a: string[]; b?: string[] }[], k: "a" | "b"): v is
    string { for (const o of us as { a: string[]; b: string[] }[]) { const r = o[k]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a key: field order
class C { k: "a" | "b" = "a"; x: string[] = this.g; a: string[] = []; b: string[] = []; get g():
    string[] { return this[this.k]; } }
export function f(v: string | number): v is string { const r = new C().x; try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// ok: a key: let, again
export function f(v: string | number, z: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { let o = z; const r = o[k]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a key: member, again
export function f(v: string | number, w: { p: { a: string[]; b: string[] } }, k: "a" | "b"): v is
    string { const r = w.p[k]; try { if (r.length > 3) { } } catch { return false; } return typeof
    v === "string"; }

//// ok: a key: made
export function f(v: string | number, k: "a" | "b"): v is string { const o = { a: ["x"], b: ["y"]
    }; const r = o[k]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: a key: pick, again
export function pick(o: { a: string[]; b: string[] }, k: "a" | "b"): string[] { return o[k]; }
export function f(v: string | number, u: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { const r = pick(u, k); try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: a key: key of a getter member
class C { get a(): string[] { return xx[9]; } b: string[] = []; }
const xx: string[][] = [];
export function f(v: string | number, k: "a" | "b"): v is string { const c = new C(); const r =
    c[k]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: constructor leaks
class C { k: "a" | "b" = "b"; x: string[]; a: string[] = []; b: string[]; constructor() { this.x =
    this[this.k]; this.b = []; } }
export function f(v: string | number): v is string { const r = new C().x; try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// ok: a key: field getter
class C { k: "a" | "b" = "b"; a: string[] = []; b: string[] = []; get g(): string[] {
    return this[this.k]; } }
export function f(v: string | number): v is string { const r = new C().g; try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: a setter in the constructor
class C { j: "a" | "b" = "b"; x: string[] = ["z"]; a: string[] = []; b: string[]; set z(n: number)
    { this.x = this[this.j]; } constructor() { this.z = 1; this.b = []; } }
export function f(v: string | number, n: number): v is string { const r = new C().x; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: a static that names its class
class C { static k: "a" | "b" = "b"; static x: string[] = C.g(); static a: string[] = []; static
    b: string[] = []; static g(): string[] { return C[C.k]; } }
export function f(v: string | number, n: number): v is string { const r = C.x; try { if (r.length
    > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: a chain of what its type says is there
export function f(v: string | number, os: { a: string[]; b: string[] }[], k: "a" | "b"): v is
    string { const r = os[5]?.[k]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a key: a chain of what its type says is there, by a name
export function f(v: string | number, os: { a: string[]; b: string[] }[], k: "a" | "b"): v is
    string { const o = os[5]; const r = o?.[k]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a key: past a call of the caller's
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b", h: () =>
    void): v is string { h(); const r = o[k]; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: a key: past a store of another type
export function f(v: string | number, o: { a: string[]; b: string[] }, p: { b?: string[]; n:
    number }, k: "a" | "b"): v is string { p.b = undefined; const r = o[k]; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: past a delete of a member of another type
export function f(v: string | number, o: { a: string[]; b: string[] }, p: { b?: string[]; n:
    number }, k: "a" | "b"): v is string { delete p.b; const r = o[k]; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: past a store of another type, by a function
function set(p: { b?: string[]; n: number }, x: string[]): void { p.b = x; }
export function f(v: string | number, o: { a: string[]; b: string[] }, p: { b?: string[]; n:
    number }, xs: string[][], k: "a" | "b"): v is string { set(p, xs[5]); const r = o[k]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: past a store of any type
function put<T, K extends keyof T>(o: T, k: K, x: T[K]): void { o[k] = x; }
export function f(v: string | number, o: { a: string[]; b: string[] }, xs: string[][], k: "a" |
    "b"): v is string { put(o, "a", xs[5]); const r = o[k]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a key: past a store through satisfies
export function f(v: string | number, o: { a: string[]; b: string[] }, xs: string[][], k: "a" |
    "b"): v is string { (o.b satisfies string[]) = xs[5]; const r = o[k]; try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: of a class whose member a mark of null hides
class C { a: string[] = null!; b: string[] = []; k: "a" | "b" = "a"; get g(): string[] {
    return this[this.k]; } }
export function f(v: string | number): v is string { const c = new C(); const r = c.g; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a key: a class that counts
class C { a: string[] = []; b: string[] = []; n = 0; s = ""; k: "a" | "b" = "a"; add(): void {
    this.n++; this.s = "x"; } get g(): string[] { return this[this.k]; } }
export function f(v: string | number): v is string { const c = new C(); c.add(); const r = c.g;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: a copy of an optional member
export function f(v: string | number, d: { a: string[]; b: string[] }, p: { a?: string[] }, k: "a"
    | "b"): v is string { const o = Object.assign({}, d, p); const r = o[k]; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: a copy of an optional key
export function f(v: string | number, d: { k: "a" | "b" }, o: { a: string[]; b: string[] }, p: {
    k?: "a" | "b" }): v is string { const q = Object.assign({}, d, p); const r = o[q.k]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: a copy of an optional member, by a function
export function mk(d: { a: string[]; b: string[] }, p: { a?: string[] }): { a: string[]; b:
    string[] } { return Object.assign({}, d, p); }
export function f(v: string | number, d: { a: string[]; b: string[] }, p: { a?: string[] }, k: "a"
    | "b"): v is string { const o = mk(d, p); const r = o[k]; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// ok: a key: a copy of a whole object
export function f(v: string | number, d: { a: string[]; b: string[] }, p: { a: string[] }, k: "a"
    | "b"): v is string { const o = Object.assign({}, d, p); const r = o[k]; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: past a String of an object
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { const s = String(o); const r = o[k]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a key: past a template of an object
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { const s = `${o}`; const r = o[k]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a key: past a sum with an object
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { const s = "" + o; const r = o[k]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a key: past a sum that is given, with an object
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { let s = ""; s += o; const r = o[k]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a key: past a join of an object
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { const s = [o].join(","); const r = o[k]; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: a key: past a toString of an object
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { const s = o.toString(); const r = o[k]; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: a key: past a stringify of an object
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { const s = JSON.stringify(o); const r = o[k]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a key: past a sort of objects
export function f(v: string | number, o: { a: string[]; b: string[] }, os: { a: string[]; b:
    string[] }[], k: "a" | "b"): v is string { os.sort(); const r = o[k]; try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: past a String of what is unknown
export function f(v: string | number, u: unknown, o: { a: string[]; b: string[] }, k: "a" | "b"):
    v is string { const s = String(u); const r = o[k]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a key: past a loop over an iterable
export function f(v: string | number, it: Iterable<string>, o: { a: string[]; b: string[] }, k:
    "a" | "b"): v is string { for (const x of it) { } const r = o[k]; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: past a spread of an iterable
export function f(v: string | number, it: Iterable<string>, o: { a: string[]; b: string[] }, k:
    "a" | "b"): v is string { const l = [...it]; const r = o[k]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: a key: past a loop over a map
export function f(v: string | number, m: Map<string, string>, o: { a: string[]; b: string[] }, k:
    "a" | "b"): v is string { for (const [x, y] of m) { } const r = o[k]; try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// ok: a key: past a String of a primitive
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { const s = String(v); const r = o[k]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a key: past an Array.from of an iterable
export function f(v: string | number, it: Iterable<string>, o: { a: string[]; b: string[] }, k:
    "a" | "b"): v is string { const l = Array.from(it); const r = o[k]; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: past a pattern of an iterable
export function f(v: string | number, it: Iterable<string>, o: { a: string[]; b: string[] }, k:
    "a" | "b"): v is string { const [z] = it; const r = o[k]; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// ok: a key: past a set of objects
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { const s = new Set([o]); const r = o[k]; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: a key: a function given by brackets
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b", h: (x:
    number) => void): v is string { [1]["forEach"](h); const r = o[k]; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: a copy by brackets
export function f(v: string | number, d: { a: string[]; b: string[] }, p: { a?: string[] }, k: "a"
    | "b"): v is string { const o = Object["assign"]({}, d, p); const r = o[k]; try { if (r.length
    > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a key: a stringify by brackets
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { const s = JSON["stringify"](o); const r = o[k]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a key: a join by brackets
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { const s = [o]["join"](","); const r = o[k]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a key: a toString by brackets
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { const s = o["toString"](); const r = o[k]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a key: a String that a map is given
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { const s = [o].map(String); const r = o[k]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a key: a String that a function of the program is given
export function use(g: (x: unknown) => string, x: unknown): string { return g(x); }
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { const s = use(String, o); const r = o[k]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a key: a String held by a name
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { const g = String; const s = [o].map(g); const r = o[k]; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// ok: a key: numbers that a map writes
export function f(v: string | number, o: { a: string[]; b: string[] }, ns: number[], k: "a" |
    "b"): v is string { const s = ns.map(String).join(",") + ["a"].filter(Boolean).length; const r
    = o[k]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a key: classes of the library by their names
class E extends Error { }
export function f(v: string | number, o: { a: string[]; b: string[] }, k: "a" | "b"): v is string
    { const m = new Map<string, number>(); const e = new E("a"); const s = e instanceof Error ?
    m.size : Math.max(1, 2); const r = o[k]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }
"#;

/// A key whose type names each that it may be reads a member that the object has.
#[test]
fn a_key_that_its_type_names_reads_a_member() {
    check(KEYS);
}

const LEFT: &str = r#"
//// STC0083: given on elsewhere
function first(q: string[][]): string[] { return q[0]; }
export function all(xs: string[][][]): string[][] { return xs.map(first); }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: closure given on
export function f(v: string | number, xs: string[][], h: (g: () => string[]) => string[]): v is
    string { const g = () => xs[0]; if (xs.length < 1) return typeof v === "string"; const r =
    g(); try { if (r.length > 3) { } } catch { return false; } const s = h(g); return typeof v ===
    "string"; }

//// STC0083: recursion pops past the call, exported
export function at(q: string[][], n: number): string[] { if (n > 0) { const s = at(q, n - 1);
    q.pop(); return s; } return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(xs, 1); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: recursion another list, both tested
export function at(q: string[][], p: string[][], n: number): string[] { if (n > 0) return at(p, q,
    n - 1); return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (xs.length
    < 1 || ys.length < 1) return typeof v === "string"; const r = at(xs, ys, 1); try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: exported, argument is a literal
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number): v is string { const r = first([["a"]]); try { if (r.length
    > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: exported, argument is a slice
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = first(xs.slice()); try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: exported, generic
export function first<A>(q: A[]): A { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: pattern of a parameter
function first({ q }: { q: string[][] }): string[] { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = first({ q: xs }); try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: xs.map(first)
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][][]): v is string { if (xs.some((x) => x.length
    < 1)) return typeof v === "string"; for (const r of xs.map(first)) { try { if (r.length > 3) {
    } } catch { return false; } } return typeof v === "string"; }

//// STC0083: exported, order in the function
export function pick(q: string[][], i: number): string[] { return i < q.length ? q[i] : ["z"]; }
export function f(v: string | number, xs: string[][]): v is string { let i = 0; i += xs.length;
    const r = pick(xs, i); try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: two functions, each calls the other
export function a0(q: string[][], n: number): string[] { if (n > 0) return b0(q, n - 1);
    return q[0]; }
export function b0(q: string[][], n: number): string[] { if (n > 0) return a0(q, n - 1);
    return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = a0(xs, 3); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a number, down from it
export function f(v: string | number, xs: string[][], n: number): v is string { if (xs.length !==
    n) return typeof v === "string"; for (let i = n - 1; i >= 0; i--) { const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a number of an object
export function f(v: string | number, xs: string[][], o: { n: number }): v is string { if
    (xs.length !== o.n) return typeof v === "string"; for (let i = 0; i < o.n; i++) { const r =
    xs[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a number, the test of the row at it by an integer
export function f(v: string | number, xs: string[][], n: number): v is string { if
    (Number.isInteger(n) && n >= 0 && n < xs.length) { const r = xs[n]; try { if (r.length > 3) {
    } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a number by a closure
export function f(v: string | number, xs: string[][], n: number): v is string { if (xs.length !==
    n) return typeof v === "string"; const g = () => { for (let i = 0; i < n; i++) { const r =
    xs[i]; try { if (r.length > 3) { } } catch { return false; } } return true; }; if (!g())
    return false; return typeof v === "string"; }

//// STC0083: copy popped in a closure
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.slice(); const g = () => { c.pop(); }; g(); const r
    = xs[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: two rows of two lists of one each
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if (xs.length
    < 1 || ys.length < 1) return typeof v === "string"; const r = xs.concat(ys)[1]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: written with a default
export function f(v: string | number, xs: string[][]): v is string { const n = xs.length; [xs[n] =
    ["q"], xs[n + 1]] = [["a"], ["b"]]; for (const r of xs) { try { if (r.length > 3) { } } catch
    { return false; } } return typeof v === "string"; }

//// STC0083: one with a default
export function f(v: string | number, xs: string[][]): v is string { const n = xs.length; [xs[n] =
    ["q"]] = [["a"]]; for (const r of xs) { try { if (r.length > 3) { } } catch { return false; }
    } return typeof v === "string"; }

//// STC0083: two, the first with a default
export function f(v: string | number, xs: string[][]): v is string { const n = xs.length; [xs[n +
    1] = ["q"], xs[n]] = [["a"], ["b"]]; for (const r of xs) { try { if (r.length > 3) { } } catch
    { return false; } } return typeof v === "string"; }

//// STC0083: guard called by a function with no predicate
function g(v: string | number, xs: string[][], i: number): v is string { const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }
export function h(v: string | number, xs: string[][]): boolean { for (let i = 0; i < xs.length;
    i++) { if (g(v, xs, i)) return true; } return false; }

//// STC0083: a call: new C, nothing popped
class C { first(q: string[][]): string[] { return q[0]; } }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = new C().first(xs); try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: a pattern: let index
export function f(v: string | number, xs: string[][]): v is string { let n = xs.length; [xs[n],
    xs[n + 1]] = [["a"], ["b"]]; n++; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a number: equal a parameter
export function f(v: string | number, xs: string[][], n: number, m: number): v is string { if (n
    !== m) return typeof v === "string"; if (n > xs.length || n < 1) return typeof v === "string";
    const r = xs[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a call: generic, again
export function first<A>(q: A[]): A { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: left: number across
export function at(q: string[][], n: number): string[] { for (let i = 0; i < n; i++) {
    return q[i]; } return []; }
export function f(v: string | number, xs: string[][], n: number): v is string { if (xs.length !==
    n) return typeof v === "string"; const r = at(xs, n); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: left: filter across
export function first(q: string[][]): string[] { return q.filter((x) => x.length > 0)[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x) => x.length
    > 0)) return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: left: row of row across
export function first(q: string[][][], i: number): string[] { return q[i][0]; }
export function f(v: string | number, xss: string[][][], i: number): v is string { if (i !== 0 ||
    xss.length < 1 || xss[i].length < 1) return typeof v === "string"; const r = first(xss, i);
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: left: two numbers
export function f(v: string | number, xs: string[][], n: number, m: number): v is string { if (!(n
    <= m)) return typeof v === "string"; if (!(m <= xs.length)) return typeof v === "string"; for
    (let i = 0; i < n; i++) { const r = xs[i]; try { if (r.length > 3) { } } catch { return false;
    } } return typeof v === "string"; }

//// STC0083: left: pattern by number
export function f(v: string | number, xs: string[][], n: number): v is string { if (xs.length !==
    n) return typeof v === "string"; [xs[n], xs[n + 1]] = [["a"], ["b"]]; for (const r of xs) {
    try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a call: of a class of the caller's
export function first(q: string[][]): string[] { return q[0]; }
class Log { lines: string[] = []; last: string | null = null; put(s: string): void {
    this.lines.push(s); this.last = s; } clear(): void { this.last = null; } }
export function f(v: string | number, xs: string[][], log: Log): v is string { log.put("a"); if
    (xs.length < 1) return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// STC0083: a call: a store of a list by a mark by brackets
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { const m = new
    Map<string, string[]>(); m["set"]("a", ys[7]); xs.unshift(m.get("a") ?? ["b"]); if (xs.length
    < 1) return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }
"#;

/// Each right, and refused with its repair: what is left (I-2486, I-2728).
#[test]
fn a_right_guard_that_the_proof_does_not_follow_stays_refused() {
    check(LEFT);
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
        "{before}export function f(v: string | number, xs: string[][], ys: string[][], n: number): v is string {{\n{body}  return typeof v === \"string\";\n}}\n"
    )
}

/// `count` functions `g0`, `g1`, … that give a row, each of which calls each of them.
fn each_calls_every_other(count: usize) -> String {
    lines(count, &|at| {
        let calls = lines(count, &|other| {
            format!("if (d === {other}) return g{other}(q, d + 1);")
        });
        format!(
            "export function g{at}(q: string[][], d: number): string[] {{\n{calls}  return q[0];\n  }}"
        )
    })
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

const SOME: &str = "  if (xs.length < 1) return typeof v === \"string\";\n";

/// The calls that give a row are followed in bounded time, told of or refused.
#[test]
fn the_runs_of_large_programs_are_followed_in_bounded_time() {
    let first = "export function g0(q: string[][]): string[] { return q[0]; }\n";
    let each = |count: usize, call: &str| lines(count, &|_| format!("{call};"));
    let programs = [
        (
            "STC0083: many exported functions, each called by the next",
            guard(
                &format!(
                    "{first}{}",
                    lines(300, &|at| format!(
                        "export function g{}(q: string[][]): string[] {{ return g{at}(q); }}",
                        at + 1
                    ))
                ),
                &format!("{SOME}  const r = g300(xs); {}\n", read("r")),
            ),
        ),
        (
            "STC0083: many exported functions, each called twice by the next",
            guard(
                &format!(
                    "{first}{}",
                    lines(60, &|at| format!(
                        "export function g{}(q: string[][]): string[] {{ return q.length > 3 ? g{at}(q) : g{at}(q); }}",
                        at + 1
                    ))
                ),
                &format!("{SOME}  const r = g60(xs); {}\n", read("r")),
            ),
        ),
        (
            "ok: one exported function, called many times",
            guard(
                first,
                &format!(
                    "{SOME}{}",
                    lines(100, &|at| format!(
                        "const r{at} = g0(xs); {}",
                        read(&format!("r{at}"))
                    ))
                ),
            ),
        ),
        (
            "STC0082: one exported function, called more times than are told apart",
            guard(
                first,
                &format!(
                    "{SOME}{}",
                    lines(400, &|at| format!(
                        "const r{at} = g0(xs); {}",
                        read(&format!("r{at}"))
                    ))
                ),
            ),
        ),
        (
            "STC0083: many calls of a function that calls another many times, and that a third",
            guard(
                &format!(
                    "export function g0(q: string[][]): number {{ return q[0].length; }}\nexport function g1(q: string[][]): number {{ {} return 1; }}\nexport function g2(q: string[][]): number {{ {} return 1; }}\n",
                    each(80, "g0(q)"),
                    each(80, "g1(q)")
                ),
                &format!(
                    "{SOME}  try {{ {} }} catch {{ return false; }}\n",
                    each(100, "g2(xs)")
                ),
            ),
        ),
        (
            "STC0082: many functions, each of which calls every other",
            guard(
                &lines(25, &|at| {
                    let calls = lines(25, &|to| format!("if (n === {to}) return g{to}(q, n + 1);"));
                    format!(
                        "export function g{at}(q: string[][], n: number): string[] {{ {calls} return q[0]; }}"
                    )
                }),
                &format!("{SOME}  const r = g0(xs, n); {}\n", read("r")),
            ),
        ),
    ];
    check_in_time(&programs);
}

/// And the lengths and the numbers that they are compared with.
#[test]
fn the_lengths_and_numbers_of_large_programs_are_followed_in_bounded_time() {
    let as_long = "  if (xs.length !== n) return typeof v === \"string\";\n";
    let tests = |of: &str, test: &dyn Fn(usize) -> String| {
        let rows = lines(300, &|at| {
            format!("{} {}", test(at), read(&format!("r{at}")))
        });
        guard("", &format!("{of}{rows}"))
    };
    let lists = lines(60, &|at| format!("l{at}: string[][],"));
    let programs = [
        (
            "ok: many rows, each past a test of a number",
            tests(as_long, &|at| {
                format!("if (n <= {at}) return typeof v === \"string\"; const r{at} = xs[{at}];")
            }),
        ),
        (
            "STC0082: many rows, each past a test that tells one too few",
            tests(as_long, &|at| {
                format!("if (n < {at}) return typeof v === \"string\"; const r{at} = xs[{at}];")
            }),
        ),
        (
            "STC0082: many rows, each past a test of a length that tells one too few",
            tests(
                "  const m = ys.length; if (xs.length !== m) return typeof v === \"string\";\n",
                &|at| {
                    format!("if (m < {at}) return typeof v === \"string\"; const r{at} = xs[{at}];")
                },
            ),
        ),
        (
            "ok: many loops to a number",
            guard(
                "",
                &format!(
                    "{as_long}{}",
                    lines(200, &|_| format!(
                        "for (let i = 0; i < n; i++) {{ const r = xs[i]; {} }}",
                        read("r")
                    ))
                ),
            ),
        ),
        (
            "STC0083: many lists, each compared with the next",
            format!(
                "export function f(v: string | number, {lists}): v is string {{\n{}  for (let i = 0; i < l0.length; i++) {{ const r = l59[i]; {} }}\n  return typeof v === \"string\";\n}}\n",
                lines(59, &|at| format!(
                    "if (l{at}.length !== l{}.length) return typeof v === \"string\";",
                    at + 1
                )),
                read("r")
            ),
        ),
    ];
    check_in_time(&programs);
}

/// And the copies, the lists that are made of others, the patterns and the keys.
#[test]
fn what_large_programs_copy_and_write_is_followed_in_bounded_time() {
    let copies = |copy: &dyn Fn(usize) -> String| {
        guard(
            "",
            &format!(
                "{SOME}  const c0 = xs.slice();\n{}  const r = c200[0]; {}\n",
                lines(200, copy),
                read("r")
            ),
        )
    };
    let targets = lines(150, &|at| format!("xs[m + {}],", 149 - at));
    let values = lines(150, &|_| "[\"a\"],".to_string());
    let members = lines(100, &|at| format!("m{at}: string[];"));
    let programs = [
        (
            "STC0083: many copies, each of the last twice",
            copies(&|at| format!("const c{} = [...c{at}, ...c{at}.slice()];", at + 1)),
        ),
        (
            "STC0083: many copies, each by a concat of the last",
            copies(&|at| {
                format!(
                    "const c{} = c{at}.slice().concat(c{at}, c{at}.slice(), ys);",
                    at + 1
                )
            }),
        ),
        (
            "ok: many copies, each popped",
            guard(
                "",
                &format!(
                    "{SOME}{}",
                    lines(300, &|at| format!(
                        "const c{at} = xs.slice(); c{at}.pop(); const r{at} = xs[0]; {}",
                        read(&format!("r{at}"))
                    ))
                ),
            ),
        ),
        (
            "ok: one list made of many",
            guard(
                "",
                &format!(
                    "{SOME}  const r = ys.concat({}xs)[0]; {}\n",
                    lines(300, &|_| "ys,".to_string()),
                    read("r")
                ),
            ),
        ),
        (
            "ok: many filters past one some",
            guard(
                "",
                &format!(
                    "  if (!xs.some((x) => x.length > 0)) return typeof v === \"string\";\n{}",
                    lines(200, &|at| format!(
                        "const r{at} = xs.filter((x) => x.length > 0)[0]; {}",
                        read(&format!("r{at}"))
                    ))
                ),
            ),
        ),
        (
            "ok: one pattern that writes many rows, the last first",
            guard(
                "",
                &format!(
                    "  const m = xs.length;\n  [{targets}] = [{values}];\n  for (const r of xs) {{ {} }}\n",
                    read("r")
                ),
            ),
        ),
        (
            "ok: many reads by a key of many",
            format!(
                "type O = {{ {members} }};\nexport function f(v: string | number, o: O, k: keyof O): v is string {{\n{}  return typeof v === \"string\";\n}}\n",
                lines(100, &|at| format!(
                    "const r{at} = o[k]; {}",
                    read(&format!("r{at}"))
                ))
            ),
        ),
    ];
    check_in_time(&programs);
}

/// A call that is asked of alone takes nothing from what is asked of each.
#[test]
fn functions_that_call_one_another_are_asked_of_in_bounded_time() {
    let programs = [
        (
            "ok: eight functions, each of which calls every other",
            guard(
                &each_calls_every_other(8),
                &format!("  const r = g0(xs, n);\n  if (r) {{ {} }}\n", read("r")),
            ),
        ),
        (
            "ok: many guards by four functions, each of which calls every other",
            format!(
                "{}{}",
                each_calls_every_other(4),
                (0..20).fold(String::new(), |all, at| all
                    + &guard(
                        "",
                        &format!("  const r = g0(xs, n);\n  if (r) {{ {} }}\n", read("r"))
                    )
                    .replace("function f(", &format!("function f{at}(")))
            ),
        ),
    ];
    check_in_time(&programs);
}

/// What the error names is what throws, not what a call was asked of first.
#[test]
fn the_error_names_what_throws_beside_a_row_that_a_call_tells_of() {
    let source =
        "export function f(v: string | number, xs: string[][], ys: string[][]): v is string {
  try {
    const g = (q: string[][]): number => q[0].length;
    const h = () => { g(ys); };
    if (ys[5].length > 3) { }
    if (xs.length > 0) { g(xs); }
  } catch { return false; }
  return typeof v === \"string\";
}
";
    let found = common::typecheck_checked(source, FileId(4)).unwrap();
    let [one] = found.as_slice() else {
        panic!("{found:#?}");
    };
    assert!(
        one.message
            .contains("the `catch` runs where `ys[5].length` throws"),
        "{}",
        one.message
    );
}
