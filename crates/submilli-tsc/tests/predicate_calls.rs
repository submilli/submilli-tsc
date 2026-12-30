//! What tells the proof of a guard's `catch` of a row: the tests past which the function that
//! reads it is called, the steps of a closure or by a name, the length of another list, and what
//! a method makes of a list (PRF-277, D-1676 to D-1680; I-900, I-2486, I-2728), each beside a
//! guard that is wrong by one step.
//!
//! A case is a line `//// <verdict>: <what it tries>` and its program. Each verdict is what the
//! program gives in Node: `ok` where it is `false` of no `string`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::{check_verdicts as check, check_verdicts_of_iterators};

const CALLED: &str = r#"
//// ok: first past a test
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: first past a test, arrow
const first = (q: string[][]): string[] => q[0];
export function f(v: string | number, xs: string[][]): v is string { if (xs.length === 0)
    return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: last past a test
function last(q: string[][]): string[] { return q[q.length - 1]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length === 0)
    return typeof v === "string"; const r = last(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: generic first
function first<T>(q: T[]): T { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length === 0)
    return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: at an index
function at(q: string[][], i: number): string[] { return q[i]; }
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i <
    xs.length; i++) { const r = at(xs, i); try { if (r.length > 3) { } } catch { return false; }
    } return typeof v === "string"; }

//// ok: at a member
function at(q: { l: string[][] }, i: number): string[] { return q.l[i]; }
export function f(v: string | number, o: { l: string[][] }): v is string { for (let i = 0; i <
    o.l.length; i++) { const r = at(o, i); try { if (r.length > 3) { } } catch { return false; }
    } return typeof v === "string"; }

//// ok: at a number
function at(q: string[][], i: number): string[] { return q[i]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length > 1) { const
    r = at(xs, 1); try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// ok: first through two
function first(q: string[][]): string[] { return q[0]; } function one(p: string[][]): string[] {
    return first(p); }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = one(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: first, closure
export function f(v: string | number, xs: string[][]): v is string { const g = () => xs[0]; if
    (xs.length < 1) return typeof v === "string"; const r = g(); try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: pop, closure
export function f(v: string | number, xs: string[][]): v is string { const g = () => xs.pop()!;
    if (xs.length < 1) return typeof v === "string"; const r = g(); try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// ok: pop, function
function take(q: string[][]): string[] { return q.pop()!; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = take(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: first untested
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { const r = first(xs); try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: first, another list tested
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (ys.length < 1) return typeof v === "string"; const r = first(xs); try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: first, called twice, once untested
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (ys.length < 1) return typeof v === "string"; const p = first(ys); const r = first(xs); try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: first, called twice, untested first
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (ys.length < 1) return typeof v === "string"; const r = first(xs); try { if (r.length > 3) {
    } } catch { return false; } const p = first(ys); try { p.length; } catch { return false; }
    return typeof v === "string"; }

//// STC0083: second past a test of one
function second(q: string[][]): string[] { return q[1]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = second(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: first past a pop of its own
function first(q: string[][]): string[] { q.pop(); return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: at an index that it steps
function at(q: string[][], i: number): string[] { i++; return q[i]; }
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i <
    xs.length; i++) { const r = at(xs, i); try { if (r.length > 3) { } } catch { return false; }
    } return typeof v === "string"; }

//// ok: at i++
function at(q: string[][], i: number): string[] { return q[i]; }
export function f(v: string | number, xs: string[][]): v is string { let i = 0; while (i <
    xs.length) { const r = at(xs, i++); try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: at ++i
function at(q: string[][], i: number): string[] { return q[i]; }
export function f(v: string | number, xs: string[][]): v is string { let i = 0; while (i <
    xs.length) { const r = at(xs, ++i); try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: an argument that pops
function at(q: string[][], e: unknown): string[] { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(xs, xs.pop()); try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: calls itself with less
function at(q: string[][], n: number): string[] { if (n > 0) return at([], n - 1); return q[0];
    }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(xs, 1); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: spread argument
function at(q: string[][], p?: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], zs: [string[][], string[][]]): v is string
    { if (xs.length < 1) return typeof v === "string"; const r = at(...zs); try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: alias of a function
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { const g =
    first; if (xs.length < 1) return typeof v === "string"; const r = first(xs); try { if
    (r.length > 3) { } } catch { return false; } const p = g(ys); try { if (p.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: optional call
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { const r = first?.(xs); try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: by map
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][][]): v is string { for (const r of
    xs.map(first)) { try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: parameter is written
function first(q: string[][]): string[] { q = []; return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: parameter is written in a branch
function first(q: string[][], n: number): string[] { if (n > 1) q = []; return q[0]; }
export function f(v: string | number, xs: string[][], n: number): v is string { if (xs.length <
    1) return typeof v === "string"; const r = first(xs, n); try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: default parameter
function first(q: string[][] = []): string[] { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { const r = first(); try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: default parameter given undefined
function first(q: string[][] = []): string[] { return q[0]; }
export function f(v: string | number, xs?: string[][]): v is string { if (xs !== undefined &&
    xs.length < 1) return typeof v === "string"; const r = first(xs); try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: default index
function at(q: string[][], i = 3): string[] { return q[i]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: rest parameter
function first(...q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = first(); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: rest after
function at(n: number, ...q: string[][][]): string[] { return q[0][0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(1, [], xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: pattern parameter
function first([q]: string[][][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = first([[], xs]); try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: pattern of members
function first({ q }: { q: string[][] }): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (xs.length < 1) return typeof v === "string"; const r = first({ q: ys }); try { if (r.length
    > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: method
class C { q: string[][] = []; first(): string[] { return this.q[0]; } }
export function f(v: string | number, xs: string[][]): v is string { const c = new C(); if
    (xs.length < 1) return typeof v === "string"; const r = c.first(); try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: recursion hands less
function at(q: string[][], n: number): string[] { if (n > 0) return at(q.slice(1), n - 1);
    return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(xs, 1); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: recursion pops before
function at(q: string[][], n: number): string[] { if (n > 0) { q.pop(); return at(q, n - 1); }
    return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(xs, 1); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: recursion steps
function at(q: string[][], i: number): string[] { if (q[i].length === 0) return at(q, i + 1);
    return q[i]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; let r = xs[0]; try { r = at(xs, 0); } catch { return false; }
    return typeof v === "string"; }

//// STC0083: mutual recursion
function a(q: string[][], n: number): string[] { return n > 0 ? b(q, n - 1) : q[0]; } function
    b(q: string[][], n: number): string[] { return n > 0 ? a([], n - 1) : ["a"]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = a(xs, 2); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: called past its own pop
function first(q: string[][]): string[] { const r = q[0]; q.pop(); return r; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; first(xs); const r = first(xs); try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: called in a loop, pops
function first(q: string[][]): string[] { const r = q[0]; q.pop(); return r; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; for (const k of [1, 2]) { const r = first(xs); try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: called in a closure run later
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { let g = () => ["a"]; if
    (xs.length > 0) { g = () => first(xs); } xs.length = 0; const r = g(); try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: two arguments swapped
function at(q: string[][], p: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (xs.length < 1) return typeof v === "string"; const r = at(ys, xs); try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// STC0083: one argument is emptied by the other
function at(q: string[][], p: string[][]): string[] { p.pop(); return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(xs, xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: index beyond by the function's test
function at(q: string[][], i: number): string[] { if (i > 3) i = 9; return q[i]; }
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i <
    xs.length; i++) { const r = at(xs, i); try { if (r.length > 3) { } } catch { return false; }
    } return typeof v === "string"; }

//// STC0083: index plus one in the function
function at(q: string[][], i: number): string[] { return q[i + 1]; }
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i <
    xs.length; i++) { const r = at(xs, i); try { if (r.length > 3) { } } catch { return false; }
    } return typeof v === "string"; }

//// ok: index plus one in the function, told
function at(q: string[][], i: number): string[] { return q[i + 1]; }
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i <
    xs.length - 1; i++) { const r = at(xs, i); try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: argument is a sum
function at(q: string[][], i: number): string[] { return q[i]; }
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i <
    xs.length; i++) { const r = at(xs, i + 1); try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: argument is a fraction
function at(q: string[][], i: number): string[] { return q[i]; }
export function f(v: string | number, xs: string[][], n: number): v is string { if (n >= 0 && n
    < xs.length) { const r = at(xs, n); try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: argument is negative
function at(q: string[][], i: number): string[] { return q[i]; }
export function f(v: string | number, xs: string[][]): v is string { for (let i = xs.length - 1;
    i > -2; i--) { const r = at(xs, i); try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: call
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, m: Record<string, string[][]>, k: string): v is string {
    const q = m[k]; if (q.length > 0) { const r = first(q); try { if (r.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: call in
function first(q: string[][]): string[] { if (q.length < 1) return []; return q[0]; }
export function f(v: string | number, m: Record<string, string[][]>, k: string): v is string {
    const r = first(m[k]); try { if (r.length === 0) { } } catch { return false; } return typeof
    v === "string"; }

//// STC0083: an arrow of the module, by a let
const at = (q: string[][], j: number): string[] => q[j];
export function f(v: string | number, xs: string[][]): v is string { let k = 0; const r = at(xs,
    k); try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: an arrow with a block, by a let
const at = (q: string[][], j: number): string[] => { return q[j]; };
export function f(v: string | number, xs: string[][]): v is string { let k = 0; const r = at(xs,
    k); try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: an arrow, by a const
const at = (q: string[][], j: number): string[] => q[j];
export function f(v: string | number, xs: string[][]): v is string { const k = 0; const r =
    at(xs, k); try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: an arrow, by a let that is stepped
const at = (q: string[][], j: number): string[] => q[j];
export function f(v: string | number, xs: string[][]): v is string { let k = 0; k++; const r =
    at(xs, k); try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: an arrow, past the test
const at = (q: string[][], j: number): string[] => q[j];
export function f(v: string | number, xs: string[][]): v is string { let k = 0; if (k <
    xs.length) { const r = at(xs, k); try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: an arrow, past a length of another list
const at = (q: string[][], j: number): string[] => q[j];
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { let k = 0;
    let n = 1; ys.length++; const r = at(xs, k); try { n = r.length; } catch { return false; }
    return typeof v === "string"; }

//// STC0083: an arrow, past another length, read in a test
const at = (q: string[][], j: number): string[] => q[j];
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { let k = 0;
    ys.length++; const r = at(xs, k); try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: an arrow, before a pop of another
const at = (q: string[][], j: number): string[] => q[j];
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { const r =
    at(xs, 0); ys.pop(); try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: an exported arrow
export const at = (q: string[][], j: number): string[] => q[j];
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { let k = 0;
    ys.pop(); const r = xs[k]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: an arrow, past a pop of another
const at = (q: string[][], j: number): string[] => q[j];
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { ys.pop();
    const r = at(xs, 1); try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: an arrow of one parameter, past a pop of another
const at = (q: string[][]): string[] => q[0];
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { ys.pop();
    const r = at(xs); try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: function, past a length of another list
function at(q: string[][], j: number): string[] { return q[j]; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { let k = 0;
    ys.length++; const r = at(xs, k); try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: rest parameter by a number
function second(...q: string[][]): string[] { return q[1]; }
export function f(v: string | number, ys: string[]): v is string { if (ys.length < 2)
    return typeof v === "string"; const r = second(ys); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: rest parameter by an index
function at(i: number, ...q: string[][]): string[] { return q[i]; }
export function f(v: string | number, ys: string[]): v is string { for (let i = 0; i <
    ys.length; i++) { const r = at(i, ys); try { if (r.length > 3) { } } catch { return false; }
    } return typeof v === "string"; }

//// STC0083: name of the function's own pattern, given again by itself
function at({ q }: { q: string[][] }, n: number): string[] { if (q.length > 0 && n > 0)
    return at({ q: [] }, n - 1); return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at({ q: xs }, 1); try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }
"#;

/// A row that a function reads of its parameters is there where each call of it tells so (I-2486,
/// D-1676).
#[test]
fn a_row_is_told_of_by_the_tests_past_which_its_function_is_called() {
    check(CALLED);
}

const STEPPED: &str = r#"
//// ok: step const name
export function f(v: string | number, xs: string[][]): v is string { const n = 2; for (let i =
    0; i < xs.length; i += n) { const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: step let name
export function f(v: string | number, xs: string[][]): v is string { let n = 1; for (let i = 0;
    i < xs.length; i += n) { const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } n++; } return typeof v === "string"; }

//// ok: step name i = i + n
export function f(v: string | number, xs: string[][]): v is string { let n = 1; for (let i = 0;
    i < xs.length; i = i + n) { const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } n = 2; } return typeof v === "string"; }

//// ok: step name down
export function f(v: string | number, xs: string[][]): v is string { const n = 2; for (let i =
    xs.length - 1; i >= 0; i -= n) { const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: step let name down
export function f(v: string | number, xs: string[][]): v is string { let n = 1; for (let i =
    xs.length - 1; i >= 0; i -= n) { const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } n++; } return typeof v === "string"; }

//// STC0083: step name negative
export function f(v: string | number, xs: string[][]): v is string { let n = 1; for (let i = 0;
    i < xs.length; i += n) { const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } n = -3; if (i < -9) return typeof v === "string"; } return typeof v ===
    "string"; }

//// STC0083: step name of caller
export function f(v: string | number, xs: string[][], n: number): v is string { for (let i = 0;
    i < xs.length; i += n) { const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } if (n <= 0) return typeof v === "string"; } return typeof v === "string"; }

//// STC0083: step name past the test
export function f(v: string | number, xs: string[][]): v is string { const n = 2; for (let i =
    0; i < xs.length; ) { i += n; const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: step name up from the end
export function f(v: string | number, xs: string[][]): v is string { let n = -1; for (let i =
    xs.length - 1; i >= 0; i -= n) { const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } if (i > 9) return typeof v === "string"; } return typeof v === "string"; }

//// ok: closure steps
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    { i++; }; while (i < xs.length) { const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } g(); } return typeof v === "string"; }

//// STC0083: closure steps before the read
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    { i++; }; while (i < xs.length) { g(); const r = xs[i]; try { if (r.length > 3) { } } catch
    { return false; } } return typeof v === "string"; }

//// STC0083: closure steps down
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    { i--; }; while (i < xs.length) { const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } g(); } return typeof v === "string"; }

//// STC0083: closure steps, by a function given on
export function f(v: string | number, xs: string[][], h: (g: () => void) => void): v is string {
    let i = 0; const g = () => { i++; }; if (i < xs.length) { h(g); const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: closure steps, a call that steps none between
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    { i++; }; const k = (n: number) => n + 1; while (i < xs.length) { const m = k(i); const r =
    xs[i]; try { if (r.length > 3) { } } catch { return false; } g(); } return typeof v ===
    "string"; }

//// ok: closure steps by a forEach
export function f(v: string | number, xs: string[][]): v is string { let i = 0; for (const e of
    xs) { [1].forEach(() => { i++; }); } for (i = 0; i < xs.length; i++) { const r = xs[i]; try
    { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: closure sets
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    { i = 0; }; g(); while (i < xs.length) { const r = xs[i]; try { if (r.length > 3) { } }
    catch { return false; } i++; } return typeof v === "string"; }

//// ok: closure steps by two
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    { i += 2; }; while (i < xs.length) { const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } g(); } return typeof v === "string"; }

//// STC0083: async step
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    { i--; return 1; }; if (i < xs.length) { const m = [g()].length; const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: step in an argument of a test
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    { i++; return true; }; if (i < xs.length && g()) { const r = xs[i]; try { if (r.length > 3)
    { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: step in a callback of every
export function f(v: string | number, xs: string[][]): v is string { let i = 0; if (i <
    xs.length) { [1, 2].every(() => { i++; return true; }); const r = xs[i]; try { if (r.length
    > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: step in a callback of the read's array
export function f(v: string | number, xs: string[][]): v is string { let i = 0; xs.forEach(() =>
    { i++; }); const r = xs[i]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: step in a callback of the read's array, before
export function f(v: string | number, xs: string[][]): v is string { let i = 0;
    xs.forEach((x) => { const r = xs[i]; r.length; i++; }); return typeof v === "string"; }

//// STC0083: step in a toString
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const o = {
    toString() { i++; return "a"; } }; if (i < xs.length) { const s = `${o}`; const r = xs[i];
    try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: step in a sort
export function f(v: string | number, xs: string[][]): v is string { let i = 0; if (i <
    xs.length) { [2, 1].sort((a, b) => { i++; return a - b; }); const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: names doubled and taken from one another
export function f(v: string | number, xs: string[][]): v is string { let a = 1; for (let k = 0;
    k < 1100; k++) { a += a; } const b = a; const i = a - b; if (i >= xs.length) return typeof v
    === "string"; const r = xs[i]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: names doubled, one more
export function f(v: string | number, xs: string[][]): v is string { let a = 1; for (let k = 0;
    k < 53; k++) a += a; const b = a + 1; const i = b - a; if (i < xs.length) { const r = xs[i -
    1]; try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: names doubled, both tests
export function f(v: string | number, xs: string[][]): v is string { let a = 1; for (let k = 0;
    k < 1100; k++) { a += a; } const i = a - a; if (i >= xs.length) return typeof v ===
    "string"; if (i < 0) return typeof v === "string"; const r = xs[i]; try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// STC0083: names doubled by each other
export function f(v: string | number, xs: string[][]): v is string { let a = 1; let b = 1; for
    (let k = 0; k < 2000; k++) { a += b; b += a; } const i = b - a; if (i >= xs.length)
    return typeof v === "string"; if (i < 0) return typeof v === "string"; const r = xs[i]; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: name doubled down and added
export function f(v: string | number, xs: string[][]): v is string { let a = 1; let b = -1; for
    (let k = 0; k < 2000; k++) { a += a; b += b; } const i = b + a; if (i >= xs.length)
    return typeof v === "string"; if (i < 0) return typeof v === "string"; const r = xs[i]; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: an index less another
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i <
    xs.length; i++) { for (let j = 0; j <= i; j++) { const r = xs[i - j]; try { if (r.length >
    3) { } } catch { return false; } } } return typeof v === "string"; }

//// ok: binary search
export function f(v: string | number, xs: string[][], k: number): v is string { let lo = 0; let
    hi = xs.length - 1; while (lo <= hi) { const mid = (lo + hi) >> 1; if (mid >= 0 && mid <
    xs.length) { const r = xs[mid]; try { if (r.length > 3) { } } catch { return false; } if
    (r.length < k) lo = mid + 1; else hi = mid - 1; } else break; } return typeof v ===
    "string"; }

//// ok: binary search by a floor, left past its end
export function f(v: string | number, xs: string[][], k: number): v is string { let lo = 0; let
    hi = xs.length; while (lo < hi) { const mid = Math.floor((lo + hi) / 2); if (mid < 0 || mid
    >= xs.length) return typeof v === "string"; const r = xs[mid]; try { if (r.length > 3) { } }
    catch { return false; } if (r.length < k) lo = mid + 1; else hi = mid; } return typeof v ===
    "string"; }

//// ok: binary search by half of the rest
export function f(v: string | number, xs: string[][], k: number): v is string { let lo = 0; let
    hi = xs.length; while (lo < hi) { const mid = lo + ((hi - lo) >> 1); if (mid < 0 || mid >=
    xs.length) return typeof v === "string"; const r = xs[mid]; try { if (r.length > 3) { } }
    catch { return false; } if (r.length < k) lo = mid + 1; else hi = mid; } return typeof v ===
    "string"; }

//// ok: an insert where a binary search ends
export function f(v: string | number, xs: string[][], k: number): v is string { let lo = 0; let
    hi = xs.length; while (lo < hi) { const mid = (lo + hi) >>> 1; if (k > mid) lo = mid + 1;
    else hi = mid; } if (lo >= 0 && lo <= xs.length) { xs[lo] = ["a"]; } for (const r of xs) {
    try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: heap's child
export function f(v: string | number, xs: string[][]): v is string { let i = 0; for (;;) { const
    c = i + i + 1; if (c < 0 || c >= xs.length) return typeof v === "string"; const r = xs[c];
    try { if (r.length > 3) { } } catch { return false; } i = c; } }

//// ok: the numbers of Fibonacci
export function f(v: string | number, xs: string[][]): v is string { let a = 0; let b = 1; for
    (let k = 0; k < 9; k++) { const c = a + b; a = b; b = c; if (a < 0 || a >= xs.length)
    return typeof v === "string"; const r = xs[a]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: two swapped by a most
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { let a = 0;
    let b = ys.length; for (let k = 0; k < 4; k++) { const t = Math.max(a, b); a = b; b = t; if
    (a < 0 || a >= xs.length) return typeof v === "string"; const r = xs[a]; try { if (r.length
    > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: two swapped by their sum
export function f(v: string | number, xs: string[][]): v is string { let a = 0; let b = 1; a = a
    + b; b = a - b; a = a - b; if (a >= 0 && a < xs.length) { const r = xs[a]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: one less than what is doubled
export function f(v: string | number, xs: string[][]): v is string { let w = 1; while (w <
    xs.length) w = w + w; const i = w - 1; if (i < 0 || i >= xs.length) return typeof v ===
    "string"; const r = xs[i]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: one past what is doubled
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { let w = 1;
    while (w < 9) w = w + w; for (let i = 0; i < xs.length; i++) { const m = i + w; if (m < 0 ||
    m >= xs.length) continue; const r = xs[m]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: the difference of two doubled, told by what is met
export function f(v: string | number, xs: string[][]): v is string { let a = 1; for (let k = 0;
    k < 1100; k++) { a = a + a; } const b = a; const i = a - b; if (i >= 0 && i < xs.length) {
    const r = xs[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// ok: the difference of two doubled, by one test that is met
export function f(v: string | number, xs: string[][]): v is string { let a = 1; for (let k = 0;
    k < 1100; k++) { a = a + a; } const b = a; const i = a - b; if (i < 0) return typeof v ===
    "string"; if (i < xs.length) { const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: the difference of two doubled, by what fails
export function f(v: string | number, xs: string[][]): v is string { let a = 1; for (let k = 0;
    k < 1100; k++) { a = a + a; } const b = a; const i = a - b; if (i < 0 || i >= xs.length)
    return typeof v === "string"; const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: the difference of two doubled, no less than none
export function f(v: string | number, xs: string[][]): v is string { let a = 1; for (let k = 0;
    k < 1100; k++) { a = a + a; } const b = a; const i = a - b; if (xs.length < 1) return typeof
    v === "string"; if (!i) { const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: the difference of two doubled, the least of it
export function f(v: string | number, xs: string[][]): v is string { let a = 1; for (let k = 0;
    k < 1100; k++) { a = a + a; } const b = a; const n = a - b; if (n < 0) return typeof v ===
    "string"; const i = Math.min(n, xs.length - 1); if (i < 0) return typeof v === "string";
    const r = xs[i]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: the difference of two doubled, less than the least
export function f(v: string | number, xs: string[][]): v is string { let a = 1; for (let k = 0;
    k < 1100; k++) { a = a + a; } const b = a; const n = a - b; for (let i = 0; i < 9; i++) { if
    (i >= Math.min(n, xs.length)) return typeof v === "string"; const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: the difference of two doubled, read in place
export function f(v: string | number, xs: string[][]): v is string { let a = 1; for (let k = 0;
    k < 1100; k++) { a = a + a; } const b = a; if (b > a) return typeof v === "string"; if (a -
    b >= xs.length) return typeof v === "string"; const r = xs[a - b]; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: one doubled down beside one doubled up
export function f(v: string | number, xs: string[][]): v is string { let a = 1; let b = 0; for
    (let k = 0; k < 2000; k++) { a = a + a; b--; b = b + b; } const i = b + a; if (i < 0 || i >=
    xs.length) return typeof v === "string"; const r = xs[i]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: sum of halves that is more than itself
export function f(v: string | number, xs: string[][]): v is string { let a = 9; for (let k = 0;
    k < 9000; k++) { a = a + ((a + a) >> 1); } let b = 9; for (let k = 0; k < 9000; k++) { b = b
    + Math.floor(b / 2); } const i = b - b; if (i < 0 || i >= xs.length) return typeof v ===
    "string"; const r = xs[i]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: the difference of two doubled, read where it is met and where not
export function f(v: string | number, xs: string[][]): v is string { let a = 1; for (let k = 0;
    k < 1100; k++) { a = a + a; } const b = a; const i = a - b; if (i < 0) return typeof v ===
    "string"; if (i < xs.length) { const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } } if (i >= xs.length) return typeof v === "string"; const r = xs[i]; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: one doubled below none
export function f(v: string | number, xs: string[][]): v is string { let a = -1; for (let k = 0;
    k < 2000; k++) { a = a + a; } if (a < 0 || a >= xs.length) return typeof v === "string";
    const r = xs[a]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: the difference of two doubled, kept by another name before it is given again
export function f(v: string | number, xs: string[][]): v is string { let a = 1; for (let k = 0;
    k < 1100; k++) a = a + a; let i = a - a; if (i < 0 || i >= xs.length) return typeof v ===
    "string"; const j = i; i = 0; if (i >= 0) { const r = xs[j]; try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: the difference of two doubled, kept past a loop by its name
export function f(v: string | number, xs: string[][]): v is string { let a = 1; for (let k = 0;
    k < 1100; k++) a = a + a; const b = a; let i = a - b; if (i < 0 || i >= xs.length)
    return typeof v === "string"; const j = i; for (i = 0; i < 2; i++) { const r = xs[j]; try {
    if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: the difference of two doubled, kept by another name
export function f(v: string | number, xs: string[][]): v is string { let a = 1; for (let k = 0;
    k < 1100; k++) a = a + a; const i = a - a; if (i >= xs.length) return typeof v === "string";
    const j = i; if (i >= 0) { const r = xs[j]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }
"#;

/// An index that a closure or a name steps is told by what no step takes from it (I-2486,
/// D-1677).
#[test]
fn an_index_that_a_closure_or_a_name_steps_is_told() {
    check(STEPPED);
}

const AS_LONG: &str = r#"
//// ok: two lists
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (xs.length !== ys.length) return typeof v === "string"; for (let i = 0; i < xs.length; i++)
    { const r = ys[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof v
    === "string"; }

//// ok: two lists, no less
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (ys.length < xs.length) return typeof v === "string"; for (let i = 0; i < xs.length; i++) {
    const r = ys[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// ok: two lists, every
export function f(v: string | number, xs: string[], ys: string[][]): v is string { if (ys.length
    !== xs.length) return typeof v === "string"; const ok = xs.every((x, i) => { const r =
    ys[i]; try { if (r.length > 3) { } } catch { return false; } return true; }); return typeof
    v === "string"; }

//// ok: two lists, forEach reads
export function f(v: string | number, xs: string[], ys: string[][]): v is string { if (ys.length
    !== xs.length) return typeof v === "string"; let n = 0; xs.forEach((x, i) => { const r =
    ys[i]; n = r.length; }); return typeof v === "string"; }

//// ok: two lists, first
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (xs.length === ys.length && xs.length > 0) { const r = ys[0]; try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: two lists, member
export function f(v: string | number, o: { xs: string[]; ys: string[][] }): v is string { if
    (o.xs.length !== o.ys.length) return typeof v === "string"; for (let i = 0; i < o.xs.length;
    i++) { const r = o.ys[i]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: two lists, a map of it
export function f(v: string | number, xs: string[]): v is string { const ys = xs.map((x) =>
    [x]); for (let i = 0; i < xs.length; i++) { const r = ys[i]; try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: two lists, a text and a list
export function f(v: string | number, s: string, ys: string[][]): v is string { if (s.length !==
    ys.length) return typeof v === "string"; for (let i = 0; i < s.length; i++) { const r =
    ys[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string";
    }

//// ok: two lists, down
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (xs.length !== ys.length) return typeof v === "string"; for (let i = xs.length - 1; i >= 0;
    i--) { const r = ys[i]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: two lists, by a name
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { const same
    = xs.length === ys.length; if (!same) return typeof v === "string"; for (let i = 0; i <
    xs.length; i++) { const r = ys[i]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: two lists, more
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (xs.length < ys.length) return typeof v === "string"; for (let i = 0; i < xs.length; i++) {
    const r = ys[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: two lists, one is longer since
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (xs.length !== ys.length) return typeof v === "string"; xs.push(["a"]); for (let i = 0; i <
    xs.length; i++) { const r = ys[i]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: two lists, one is shorter since
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (xs.length !== ys.length) return typeof v === "string"; ys.pop(); for (let i = 0; i <
    xs.length; i++) { const r = ys[i]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: two lists, one is another
export function f(v: string | number, o: { xs: string[] }, ys: string[][]): v is string { if
    (o.xs.length !== ys.length) return typeof v === "string"; o.xs = ["a", "b", "c", "d"]; for
    (let i = 0; i < o.xs.length; i++) { const r = ys[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: two lists, a getter lengthens
class C { l: string[]; constructor(l: string[]) { this.l = l; } get n(): number {
    this.l.push("a"); return 1; } }
export function f(v: string | number, xs: string[], ys: string[][]): v is string { const c = new
    C(xs); if (xs.length !== ys.length) return typeof v === "string"; const m = c.n; for (let i
    = 0; i < xs.length; i++) { const r = ys[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: two lists, untested
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { for (let i
    = 0; i < xs.length; i++) { const r = ys[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: two lists, one more
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (xs.length !== ys.length) return typeof v === "string"; for (let i = 0; i <= xs.length; i++)
    { const r = ys[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof v
    === "string"; }

//// ok: two lists, index beyond the first
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (xs.length + 1 !== ys.length) return typeof v === "string"; for (let i = 0; i <= xs.length;
    i++) { const r = ys[i]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: two lists the same one
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (xs.length !== ys.length) return typeof v === "string"; for (let i = 0; i < xs.length; i++)
    { if (i > 0) xs.pop(); const r = ys[i]; try { if (r.length > 3) { } } catch { return false;
    } } return typeof v === "string"; }

//// STC0083: two lists, the length is set
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (xs.length !== ys.length) return typeof v === "string"; ys.length = 0; for (let i = 0; i <
    xs.length; i++) { const r = ys[i]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: two lists, a helper empties
function clear(q: string[][]): void { q.length = 0; }
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (xs.length !== ys.length) return typeof v === "string"; for (let i = 0; i < xs.length; i++)
    { clear(ys); const r = ys[i]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: two lists, the caller's function
export function f(v: string | number, xs: string[][], ys: string[][], h: () => void): v is
    string { if (xs.length !== ys.length) return typeof v === "string"; h(); for (let i = 0; i <
    xs.length; i++) { const r = ys[i]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: two lists, the caller's function lengthens
export function f(v: string | number, xs: string[][], ys: string[][], h: () => void): v is
    string { if (xs.length !== ys.length) return typeof v === "string"; h(); for (let i = 0; i <
    xs.length; i++) { const r = ys[i]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: two lists, a push in the loop
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (xs.length !== ys.length) return typeof v === "string"; for (let i = 0; i < xs.length; i++)
    { const r = ys[i]; try { if (r.length > 3) { } } catch { return false; } if (i < 1)
    xs.push([]); } return typeof v === "string"; }

//// ok: two lists, declared in a loop
export function f(v: string | number, a: string[][][], ys: string[][]): v is string { for (const
    xs of a) { if (xs.length !== ys.length) continue; for (let i = 0; i < xs.length; i++) {
    const r = ys[i]; try { if (r.length > 3) { } } catch { return false; } } } return typeof v
    === "string"; }

//// ok: two lists, of a loop before
export function f(v: string | number, a: string[][][], ys: string[][]): v is string { let n = 0;
    for (const xs of a) { if (xs.length === ys.length) n = xs.length; } for (let i = 0; i < n;
    i++) { const r = ys[i]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: two lists, last turn's
export function f(v: string | number, a: string[][][], ys: string[][]): v is string { let n = 0;
    for (const xs of a) { for (let i = 0; i < n; i++) { const r = ys[i]; try { if (r.length > 3)
    { } } catch { return false; } } n = xs.length; } return typeof v === "string"; }

//// STC0083: two lists, let
export function f(v: string | number, xs: string[][], zs: string[][], ys: string[][]): v is
    string { let q = xs; if (q.length !== ys.length) return typeof v === "string"; q = zs; for
    (let i = 0; i < q.length; i++) { const r = ys[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: text or a list, the text first
export function f(v: string | number, xs: string[][], y: string | string[]): v is string { if
    (typeof y === "string" && xs.length > y.length) { const r = xs[y.length]; try { if (r.length
    > 3) { } } catch { return false; } } if (typeof y !== "string" && xs.length > y.length) {
    y.push("a"); const r = xs[y.length]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: text or a list, the list first
export function f(v: string | number, xs: string[][], y: string | string[]): v is string { if
    (typeof y !== "string" && xs.length > y.length) { y.push("a"); const r = xs[y.length]; try {
    if (r.length > 3) { } } catch { return false; } } if (typeof y === "string" && xs.length >
    y.length) { const r = xs[y.length]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }
"#;

const AS_LONG_OF_ITERATORS: &str = r#"
//// ok: two lists, of
export function f(v: string | number, xs: string[], ys: string[][]): v is string { if (ys.length
    !== xs.length) return typeof v === "string"; for (const i of xs.keys()) { const r = ys[i];
    try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: two lists, entries
export function f(v: string | number, xs: string[], ys: string[][]): v is string { if (ys.length
    !== xs.length) return typeof v === "string"; for (const [i, e] of xs.entries()) { const r =
    ys[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string";
    }
"#;

/// An index is told by the length of another list, where a test tells how long the two are
/// (I-2486, D-1678).
#[test]
fn an_index_is_told_by_the_length_of_another_list() {
    check(AS_LONG);
    check_verdicts_of_iterators(AS_LONG_OF_ITERATORS);
}

const MADE: &str = r#"
//// ok: slice pop
export function f(v: string | number, xs: string[][]): v is string { if (xs.length === 0)
    return typeof v === "string"; const r = xs.slice(-1).pop()!; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: slice all pop
export function f(v: string | number, xs: string[][]): v is string { if (xs.length === 0)
    return typeof v === "string"; const r = xs.slice().pop()!; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: spread pop
export function f(v: string | number, xs: string[][]): v is string { if (xs.length === 0)
    return typeof v === "string"; const r = [...xs].pop()!; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// ok: map shift
export function f(v: string | number, xs: string[]): v is string { if (xs.length === 0)
    return typeof v === "string"; const r = xs.map((x) => [x]).shift()!; try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// ok: reverse at
export function f(v: string | number, xs: string[][]): v is string { if (xs.length === 0)
    return typeof v === "string"; const r = [...xs].reverse()[0]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: slice 1 pop
export function f(v: string | number, xs: string[][]): v is string { if (xs.length === 0)
    return typeof v === "string"; const r = xs.slice(1).pop()!; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: slice 1 pop of two
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 2)
    return typeof v === "string"; const r = xs.slice(1).pop()!; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: slice 0 0 pop
export function f(v: string | number, xs: string[][]): v is string { if (xs.length === 0)
    return typeof v === "string"; const r = xs.slice(0, 0).pop()!; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: slice 0 1 pop
export function f(v: string | number, xs: string[][]): v is string { if (xs.length === 0)
    return typeof v === "string"; const r = xs.slice(0, 1).pop()!; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: slice -1 untested
export function f(v: string | number, xs: string[][]): v is string { const r =
    xs.slice(-1).pop()!; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// ok: slice -1 0
export function f(v: string | number, xs: string[][]): v is string { if (xs.length === 0)
    return typeof v === "string"; const r = xs.slice(-1)[0]; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: spread of a text
export function f(v: string | number, s: string): v is string { if (s.length < 2) return typeof
    v === "string"; const r = [...s][1]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: copy then pop
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.slice(); c.pop(); const r = c[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: pop, then the slice
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; xs.pop(); const r = xs.slice(-1)[0]; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: filter
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = xs.filter((x) => x.length > 0)[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: flat
export function f(v: string | number, xs: string[][][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = xs.flat()[0]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: flatMap
export function f(v: string | number, xs: string[][][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = xs.flatMap((x) => x)[0]; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// STC0083: map to what is missing
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = xs.map((x, i) => xs[i + 1])[0]; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: slice of slice
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 2)
    return typeof v === "string"; const r = xs.slice(1).slice(1)[0]; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// STC0083: slice from the end, more
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 2)
    return typeof v === "string"; const r = xs.slice(-1)[1]; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: slice -2 of one
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = xs.slice(-2)[1]; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: splice
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = xs.splice(1)[0]; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// ok: copy popped, then the first
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; xs.slice().pop(); const r = xs[0]; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// ok: spread popped, then the first
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; [...xs].pop(); const r = xs[0]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: popped by a cast
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; (xs as string[][]).pop(); const r = xs[0]; try { if (r.length
    > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: popped of a row of a copy
export function f(v: string | number, xs: string[][][]): v is string { if (xs[0] === undefined
    || xs[0].length < 1) return typeof v === "string"; xs.slice()[0].pop(); const r = xs[0][0];
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: popped of what a function gives
function same(q: string[][]): string[][] { return q; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; same(xs).pop(); const r = xs[0]; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: popped of a sort
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; xs.reverse().pop(); const r = xs[0]; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: popped of a pick
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (xs.length < 1) return typeof v === "string"; (ys.length > 0 ? xs : ys).pop(); const r =
    xs[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: popped of a fill
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; xs.fill([]).pop(); const r = xs[0]; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// ok: two copies popped
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const p = xs.slice(-1).pop()!; const r = xs.slice(-1).pop()!;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: splice popped, which takes one of the list
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; xs.splice(0, 1).pop(); const r = xs[0]; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: copy popped by a callback that pops the list
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; xs.map((x) => { xs.pop(); return x; }).pop(); const r = xs[0];
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: the rows of a copy popped
export function f(v: string | number, xs: string[][][]): v is string { if (xs.length < 1 ||
    xs[0].length < 1) return typeof v === "string"; for (const x of xs.slice()) x.pop(); const r
    = xs[0][0]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: copy's row pops
export function f(v: string | number, xs: string[][][]): v is string { if (xs.length < 1 ||
    xs[0].length < 1) return typeof v === "string"; xs.slice(0, 1).pop()!.pop(); const r =
    xs[0][0]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: copy popped, and a row of the list
export function f(v: string | number, xs: string[][][]): v is string { if (xs.length < 1 ||
    xs[0].length < 1) return typeof v === "string"; xs.slice(0, 1).pop(); const r = xs[0][0];
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: key of a copy taken
export function f(v: string | number, m: Map<string, string[]>, xs: string[][]): v is string {
    if (!m.has("a")) return typeof v === "string"; xs.slice().pop(); const r = m.get("a")!; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: mark of an element that may be undefined
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs.length
    < 1) return typeof v === "string"; const r = xs.slice(-1).pop()!; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: mark of a mapped member
export function f(v: string | number, xs: { a?: string[] }[]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = xs.map((x) => x.a).pop()!; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: mark of a find of null
export function f(v: string | number, xs: (string[] | null)[]): v is string { if (xs.some((x) =>
    x === null || x.length > 0)) { const r = xs.find((x) => x === null || x.length > 0)!; try {
    if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: mark of a plain pop that may be undefined
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs.length
    < 1) return typeof v === "string"; const r = xs.pop()!; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: mark of a plain pop that may be null
export function f(v: string | number, xs: (string[] | null)[]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = xs.pop()!; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: mark of a plain pop that may be null, tested
export function f(v: string | number, xs: (string[] | null)[]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = xs.pop()!; if (r === null) return typeof v ===
    "string"; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: mark of a plain pop that may be undefined, tested
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs.length
    < 1) return typeof v === "string"; const r = xs.pop()!; if (r === undefined) return typeof v
    === "string"; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: mark of a copy popped that may be null, tested
export function f(v: string | number, xs: (string[] | null)[]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = xs.slice().pop()!; if (r === null) return typeof v
    === "string"; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: mark of an at that may be undefined
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs.length
    < 1) return typeof v === "string"; const r = xs.at(-1)!; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: cast of an argument
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs.length
    < 1) return typeof v === "string"; const r = first(xs as string[][]); try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: cast of a copy
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs.length
    < 1) return typeof v === "string"; const r = (xs.slice() as string[][])[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: cast that is copied
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs.length
    < 1) return typeof v === "string"; const r = (xs as string[][]).slice().pop()!; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: cast that is searched
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { const i =
    (xs as string[][]).findIndex((x) => x === undefined); if (i === -1) return typeof v ===
    "string"; const r = (xs as string[][])[i]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: cast that is read
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs.length
    < 1) return typeof v === "string"; const r = (xs as string[][])[0]; try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// ok: cast that is read, tested
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs.length
    < 1) return typeof v === "string"; const r = (xs as string[][])[0]; if (r === undefined)
    return typeof v === "string"; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: cast past a test of the same element by null
export function f(v: string | number, xs: (string[] | null)[]): v is string { for (let i = 0; i
    < xs.length; i++) { if (xs[i] === null) continue; const r = (xs as string[][])[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: cast past a test of the same element by undefined
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { for (let i =
    0; i < xs.length; i++) { if (xs[i] === undefined) continue; const r = (xs as string[][])[i];
    try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: cast past a test of the next element
export function f(v: string | number, xs: (string[] | null)[]): v is string { for (let i = 0; i
    < xs.length; i++) { if (xs[i] === null) continue; i++; if (i >= xs.length) return typeof v
    === "string"; const r = (xs as string[][])[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: cast past a test of the element of another turn
export function f(v: string | number, xs: (string[] | null)[]): v is string { for (let i = 0; i
    < xs.length; i++) { const r = (xs as string[][])[i]; try { if (r.length > 3) { } } catch {
    return false; } if (xs[i] === null) continue; } return typeof v === "string"; }

//// STC0083: cast past a test by undefined of what may be null
export function f(v: string | number, xs: (string[] | null | undefined)[]): v is string { for
    (let i = 0; i < xs.length; i++) { if (xs[i] === undefined) continue; const r = (xs as
    string[][])[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: cast past a test that a closure undoes
export function f(v: string | number, xs: (string[] | null)[]): v is string { let i = 0; const g
    = () => { i++; }; if (xs.length < 2) return typeof v === "string"; if (xs[i] === null)
    return typeof v === "string"; g(); if (i >= xs.length) return typeof v === "string"; const r
    = (xs as string[][])[i]; try { if (r.length > 3) { } } catch { return false; } return typeof
    v === "string"; }

//// STC0083: cast of a list of unknown, given on
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: unknown[]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = first(xs as string[][]); try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// STC0083: cast by a name, given on
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { const ys =
    xs as string[][]; if (ys.length < 1) return typeof v === "string"; const r = first(ys); try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: cast by a name, copied
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { const ys =
    xs as string[][]; if (ys.length < 1) return typeof v === "string"; const r =
    ys.slice().pop()!; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: cast of a list of unknown, copied
export function f(v: string | number, xs: unknown[]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = (xs as string[][]).slice(-1).pop()!; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: copy of a list of any type
export function f<T>(v: string | number, xs: T[]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = xs.slice().pop()! as unknown as string[]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: cast of an element that is given null past its test
export function f(v: string | number, xs: (string[] | null)[]): v is string { for (let i = 0; i
    < xs.length; i++) { if (xs[i] === null) continue; xs[i] = null; const r = (xs as
    string[][])[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: cast of an element that is given what may be null
export function f(v: string | number, xs: (string[] | null)[], n: string[] | null): v is string
    { for (let i = 0; i < xs.length; i++) { xs[i] = n; const r = (xs as string[][])[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: cast of the first that is given null past its test
export function f(v: string | number, xs: (string[] | null)[]): v is string { if (xs.length < 1
    || xs[0] === null) return typeof v === "string"; xs[0] = null; const r = (xs as
    string[][])[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: cast of an element that is given a list
export function f(v: string | number, xs: (string[] | null)[]): v is string { for (let i = 0; i
    < xs.length; i++) { xs[i] = ["b"]; const r = (xs as string[][])[i]; try { if (r.length > 3)
    { } } catch { return false; } } return typeof v === "string"; }

//// ok: cast of an element that is given what is no null
export function f(v: string | number, xs: (string[] | null)[], n: string[] | null): v is string
    { if (n === null) return typeof v === "string"; for (let i = 0; i < xs.length; i++) { xs[i]
    = n; const r = (xs as string[][])[i]; try { if (r.length > 3) { } } catch { return false; }
    } return typeof v === "string"; }

//// ok: cast of a list of null, its row tested
export function f(v: string | number, xs: (string[] | null)[]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = (xs as string[][])[0]; if (r === null) return typeof
    v === "string"; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: cast of a list of null, each row tested
export function f(v: string | number, xs: (string[] | null)[]): v is string { for (let i = 0; i
    < xs.length; i++) { const r = (xs as string[][])[i]; if (r !== null) { try { if (r.length >
    3) { } } catch { return false; } } } return typeof v === "string"; }

//// STC0083: cast of a list of null, its row tested for undefined
export function f(v: string | number, xs: (string[] | null)[]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = (xs as string[][])[0]; if (r === undefined)
    return typeof v === "string"; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: cast of a list of both, its row tested for null
export function f(v: string | number, xs: (string[] | null | undefined)[]): v is string { if
    (xs.length < 1) return typeof v === "string"; const r = (xs as string[][])[0]; if (r ===
    null) return typeof v === "string"; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: cast of a list of null, no row there
export function f(v: string | number, xs: (string[] | null)[]): v is string { const r = (xs as
    string[][])[0]; if (r === null) return typeof v === "string"; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: cast of a list of null, stored undefined
export function f(v: string | number, xs: (string[] | null)[], ys: string[][]): v is string { if
    (xs.length < 1) return typeof v === "string"; const zs: (string[] | null)[] = xs; zs[0] =
    ys[5]; const r = (xs as string[][])[0]; if (r === null) return typeof v === "string"; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: cast of an element that a pattern gives null
export function f(v: string | number, xs: (string[] | null)[]): v is string { for (let i = 0; i
    < xs.length; i++) { if (xs[i] === null) continue; [xs[i]] = [null]; const r = (xs as
    string[][])[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: cast of an element that is given what may be undefined
export function f(v: string | number, xs: (string[] | undefined)[], n: string[] | undefined):
    v is string { for (let i = 0; i < xs.length; i++) { xs[i] = n; const r = (xs as
    string[][])[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: cast of the first that is given what may be undefined
export function f(v: string | number, xs: (string[] | undefined)[], n: string[] | undefined):
    v is string { if (xs.length < 1) return typeof v === "string"; xs[0] = n; const r = (xs as
    string[][])[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: cast popped, its row tested for null
export function f(v: string | number, xs: (string[] | null)[]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = (xs as string[][]).pop()!; if (r === null)
    return typeof v === "string"; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: cast popped, its row tested for undefined
export function f(v: string | number, xs: (string[] | null)[]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = (xs as string[][]).pop()!; if (r === undefined)
    return typeof v === "string"; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: cast popped of both, its row tested for null
export function f(v: string | number, xs: (string[] | null | undefined)[]): v is string { if
    (xs.length < 1) return typeof v === "string"; const r = (xs as string[][]).pop()!; if (r ===
    null) return typeof v === "string"; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: cast popped where none may be, its row tested for null
export function f(v: string | number, xs: (string[] | null)[]): v is string { const r = (xs as
    string[][]).pop()!; if (r === null) return typeof v === "string"; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }
"#;

/// What a method makes of a list has as many elements as it takes of it (I-2728, D-1679).
#[test]
fn what_is_made_of_a_list_has_as_many() {
    check(MADE);
}

const KEYS: &str = r#"
//// ok: new Map with it
export function f(v: string | number): v is string { const r = new Map([["a",
    ["b"]]]).get("a")!; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// ok: const Map with it
export function f(v: string | number): v is string { const m = new Map([["a", ["b"]]]); const r
    = m.get("a")!; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: const Map with another
export function f(v: string | number): v is string { const m = new Map([["b", ["b"]]]); const r
    = m.get("a")!; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: const Map deleted
export function f(v: string | number): v is string { const m = new Map([["a", ["b"]]]);
    m.delete("a"); const r = m.get("a")!; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: const Map with what is missing
export function f(v: string | number, xs: string[][]): v is string { const m = new Map([["a",
    xs[5]]]); const r = m.get("a")!; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: module Map with it
const M = new Map([["a", ["b"]]]);
export function f(v: string | number): v is string { const r = M.get("a")!; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: map pairs twice
export function f(v: string | number, xs: string[][]): v is string { const m = new Map([["a",
    ["b"]], ["a", xs[5]]]); const r = m.get("a")!; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: map spread
export function f(v: string | number, xs: [string, string[]][]): v is string { const m = new
    Map([...xs, ["b", ["b"]]]); const r = m.get("a")!; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: map set to missing
export function f(v: string | number, xs: string[][]): v is string { const m = new Map([["a",
    ["b"]]]); m.set("a", xs[5]); const r = m.get("a")!; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: map cleared by another name
export function f(v: string | number, xs: string[][]): v is string { const m = new Map([["a",
    ["b"]]]); const n = m; n.clear(); const r = m.get("a")!; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: map given on
function del(m: Map<string, string[]>): void { m.delete("a"); }
export function f(v: string | number, xs: string[][]): v is string { const m = new Map([["a",
    ["b"]]]); del(m); const r = m.get("a")!; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: map cleared in a closure
export function f(v: string | number, xs: string[][]): v is string { const m = new Map([["a",
    ["b"]]]); const g = () => { m.clear(); }; g(); const r = m.get("a")!; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: map cleared by its forEach's third
export function f(v: string | number, xs: string[][]): v is string { const m = new Map([["a",
    ["b"]]]); m.forEach((a, b, c) => { c.clear(); }); const r = m.get("a")!; try { if (r.length
    > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: map in a list
export function f(v: string | number, xs: string[][]): v is string { const m = new Map([["a",
    ["b"]]]); const l = [m]; l[0].clear(); const r = m.get("a")!; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: map key NaN and number
export function f(v: string | number, xs: string[][]): v is string { const m = new Map([[1,
    ["b"]]]); const r = m.get(2)!; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }
"#;

/// A `Map` has the keys that it is written with, until one may be taken away (I-2728, D-1679).
#[test]
fn a_map_has_the_keys_that_it_is_written_with() {
    check(KEYS);
}

const FOUND: &str = r#"
//// STC0083: default of an element
export function f(v: string | number, xs: string[][], is: [number?][]): v is string { for (const
    [i = 3] of is) { const r = xs[i]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: find past some
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x) =>
    x.length > 0)) return typeof v === "string"; const r = xs.find((x) => x.length > 0)!; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: find past another some
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x) =>
    x.length > 0)) return typeof v === "string"; const r = xs.find((x) => x.length > 1)!; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: null tested
export function f(v: string | number, xs: (string[] | null)[]): v is string { if (xs.length ===
    0) return typeof v === "string"; const r = xs[0]!; if (r === null) return typeof v ===
    "string"; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: null tested, no length
export function f(v: string | number, xs: (string[] | null)[]): v is string { const r = xs[0]!;
    if (r === null) return typeof v === "string"; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: union told apart by a kind
type A = { kind: "a"; r: string[] }; type B = { kind: "b"; r?: string[] };
export function f(v: string | number, s: A | B): v is string { if (s.kind !== "a") return typeof
    v === "string"; const r = s.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: union told apart, marked
type A = { kind: "a"; r: string[] }; type B = { kind: "b"; r?: string[] };
export function f(v: string | number, s: A | B): v is string { const isA = s.kind === "a"; if
    (!isA) return typeof v === "string"; const r = s.r!; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: in, cast
export function f(v: string | number, o: { r?: string[] }): v is string { if (!("r" in o))
    return typeof v === "string"; const r = o.r as string[]; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: find with state
export function f(v: string | number, xs: string[][]): v is string { let n = 0; if
    (!xs.some((x) => n++ === 0)) return typeof v === "string"; const r = xs.find((x) => n++ ===
    0)!; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: find with a name that is given another
export function f(v: string | number, xs: string[][]): v is string { let n = 0; if
    (!xs.some((x) => x.length > n)) return typeof v === "string"; n = 9; const r =
    xs.find((x) => x.length > n)!; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: find past a pop
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x) =>
    x.length > 0)) return typeof v === "string"; xs.pop(); const r = xs.find((x) => x.length >
    0)!; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: find past a write of an element
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x) =>
    x.length > 0)) return typeof v === "string"; for (const x of xs) x.pop(); const r =
    xs.find((x) => x.length > 0)!; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: find past a write of the row's length
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x) =>
    x.length > 0)) return typeof v === "string"; for (const x of xs) x.length = 0; const r =
    xs.find((x) => x.length > 0)!; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: find past a write of the element itself
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x) =>
    x.length > 0)) return typeof v === "string"; xs[0] = []; const r = xs.find((x) => x.length >
    0)!; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: find of what a member says, given another
export function f(v: string | number, xs: { n: number; r: string[] }[]): v is string { if
    (!xs.some((x) => x.n === 1)) return typeof v === "string"; for (const x of xs) x.n = 2;
    const r = xs.find((x) => x.n === 1)!; try { if (r.r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: find past a function of the caller
export function f(v: string | number, xs: string[][], h: () => void): v is string { if
    (!xs.some((x) => x.length > 0)) return typeof v === "string"; h(); const r = xs.find((x) =>
    x.length > 0)!; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: find in another
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (!ys.some((x) => x.length > 0)) return typeof v === "string"; const r = xs.find((x) =>
    x.length > 0)!; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: null tested of another
export function f(v: string | number, xs: (string[] | null)[]): v is string { if (xs.length ===
    0) return typeof v === "string"; const r = xs[1]!; if (r === null) return typeof v ===
    "string"; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: find of a name of its own
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x) =>
    x.length > 0)) return typeof v === "string"; const r = xs.find((row) => row.length > 0)!;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: find with a type
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x:
    string[]) => x.length > 0)) return typeof v === "string"; const r = xs.find((row:
    string[]) => row.length > 0)!; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: find by its index
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x, i) => i >
    0)) return typeof v === "string"; const r = xs.find((x, i) => i > 0)!; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: find by its index, not the row
export function f(v: string | number, xs: number[]): v is string { let n = 0; if (!xs.some((x,
    i) => i >= 0)) return typeof v === "string"; const r = xs.find((x, i) => x > 5)!; try { n =
    r.toFixed(1).length; } catch { return false; } return typeof v === "string"; }

//// STC0083: find by the other of its parameters
export function f(v: string | number, xs: number[]): v is string { let n = 0; if (!xs.some((x,
    i) => i > 0)) return typeof v === "string"; const r = xs.find((i, x) => i > 0)!; try { n =
    r.toFixed(1).length; } catch { return false; } return typeof v === "string"; }

//// STC0083: find by another operator
export function f(v: string | number, xs: number[]): v is string { let n = 0; if
    (!xs.some((x) => -x > 0)) return typeof v === "string"; const r = xs.find((x) => +x > 0)!;
    try { n = r.toFixed(1).length; } catch { return false; } return typeof v === "string"; }

//// STC0083: find by another comparison
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x) =>
    x.length < 1)) return typeof v === "string"; const r = xs.find((x) => x.length > 1)!; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: find by another member
export function f(v: string | number, xs: { a: number; b: number; r: string[] }[]): v is string
    { if (!xs.some((x) => x.a > 0)) return typeof v === "string"; const r = xs.find((x) => x.b >
    0)!; try { if (r.r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: find by another text
export function f(v: string | number, xs: { k: string; r: string[] }[]): v is string { if
    (!xs.some((x) => x.k === "a b")) return typeof v === "string"; const r = xs.find((x) => x.k
    === "a  b")!; try { if (r.r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: find by a text
export function f(v: string | number, xs: { k: string; r: string[] }[]): v is string { if
    (!xs.some((x) => x.k === "a b")) return typeof v === "string"; const r = xs.find((y) => y.k
    === "a b")!; try { if (r.r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: find by a name of the guard's that shadows
export function f(v: string | number, xs: number[], y: number): v is string { let n = 0; if
    (!xs.some((x) => y > 0)) return typeof v === "string"; const r = xs.find((y) => y > 0)!; try
    { n = r.toFixed(1).length; } catch { return false; } return typeof v === "string"; }

//// STC0083: find by a name of the guard's that is shadowed first
export function f(v: string | number, xs: number[], y: number): v is string { let n = 0; if
    (!xs.some((y) => y > 0)) return typeof v === "string"; const r = xs.find((x) => y > 0)!; try
    { n = r.toFixed(1).length; } catch { return false; } return typeof v === "string"; }

//// STC0083: find past a list of a loop
export function f(v: string | number, a: string[][][]): v is string { let q: string[][] = [];
    for (const xs of a) { if (xs.some((x) => x.length > 0)) q = xs; const r = xs.find((x) =>
    x.length > 0)!; try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// ok: pop at an index that a search gave
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => x.length > 0); if (i >= 0) xs[i] = xs.pop()!; for (const r of xs) { try
    { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: pop at an index that a search gave, not found
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => x.length > 0); if (i !== -1) xs[i] = xs.pop()!; for (const r of xs) {
    try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: pop at an index that a search gave, past a return
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => x.length > 0); if (i === -1) return typeof v === "string"; xs[i] =
    xs.pop()!; for (const r of xs) { try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: pop where a search gave none
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => x.length > 0); if (i === -1) xs.push(xs.pop()!); for (const r of xs) {
    try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: row read where a search found it
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => x.length > 0); if (i < 0) return typeof v === "string"; const r = xs[i];
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: row read where a let is what a search found
export function f(v: string | number, xs: string[][]): v is string { let i = 0; i =
    xs.findIndex((x) => x.length > 0); if (i < 0) return typeof v === "string"; const r = xs[i];
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: row read where a search found it, unasked
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => x.length > 0); const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: row read where a search found it, not zero
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => x.length > 0); if (i === 0) return typeof v === "string"; const r =
    xs[i]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: row past the one that a search found
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => x.length > 0); if (i === -1) return typeof v === "string"; const r =
    xs[i + 1]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: row where a search of another found one
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { const i =
    ys.findIndex((x) => x.length > 0); if (i === -1) return typeof v === "string"; const r =
    xs[i]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: row where a search found one, past a pop
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => x.length > 0); if (i === -1) return typeof v === "string"; xs.pop();
    const r = xs[i]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: the first, where a search found one
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => x.length > 0); if (i === -1) return typeof v === "string"; const r =
    xs[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: the first, where a search found one, two popped
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => x.length > 0); if (i === -1) return typeof v === "string"; xs.pop();
    const r = xs[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: pop at an index that a search gave, twice
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => x.length > 0); if (i !== -1) { xs.pop(); xs[i] = xs.pop()!; } for (const
    r of xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: search whose test shortens the list
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => { xs.length = 0; return true; }); if (i === -1) return typeof v ===
    "string"; const r = xs[i]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: search of the last, from an index
export function f(v: string | number, xs: string[][], q: string[], n: number): v is string {
    const i = xs.lastIndexOf(q, n); if (i === -1) return typeof v === "string"; const r = xs[i];
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: search found, two that are not minus one
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => x.length > 0) + 1; if (i === -1) return typeof v === "string"; const r =
    xs[i]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: an index of a text
export function f(v: string | number, xs: string[][], s: string): v is string { const i =
    s.indexOf("a"); if (i === -1) return typeof v === "string"; const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: an index of a text within it
export function f(v: string | number, xs: string[], s: string): v is string { const i =
    xs.indexOf(s); let n = 0; if (i === -1) return typeof v === "string"; const r = xs[i]; try {
    n = r.length; } catch { return false; } return typeof v === "string"; }

//// ok: the one before the place found
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => x.length > 0); if (i < 1) return typeof v === "string"; const r = xs[i -
    1]; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: the one before the place found, untold
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((x) => x.length > 0); if (i === -1) return typeof v === "string"; const r =
    xs[i - 1]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: loop from the place found
export function f(v: string | number, xs: string[][]): v is string { const at =
    xs.findIndex((x) => x.length > 0); if (at === -1) return typeof v === "string"; for (let i =
    at; i < xs.length; i++) { const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: loop from the place found, or before
export function f(v: string | number, xs: string[][]): v is string { const at =
    xs.findIndex((x) => x.length > 0); for (let i = at; i < xs.length; i++) { const r = xs[i];
    try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: cut at the place found
export function f(v: string | number, xs: string[][]): v is string { const at =
    xs.findIndex((x) => x.length > 0); if (at !== -1) xs.length = at; for (const r of xs) { try
    { if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: search in a loop, of a list that is popped
export function f(v: string | number, xs: string[][]): v is string { let i = xs.findIndex((x) =>
    x.length > 0); while (i !== -1) { const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } xs.pop(); i = xs.findIndex((x) => x.length > 0); } return typeof v ===
    "string"; }

//// STC0083: search in a loop, popped past it
export function f(v: string | number, xs: string[][]): v is string { let i = xs.findIndex((x) =>
    x.length > 0); while (i !== -1) { const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } i = xs.findIndex((x) => x.length > 0); xs.pop(); } return typeof v ===
    "string"; }

//// STC0083: search whose test runs a getter that pops
class C { xs: string[][] = [["a"], ["b"]]; get n(): number { this.xs.pop(); this.xs.pop();
    return 1; } }
export function f(v: string | number, c: C): v is string { const i = c.xs.findIndex((x) => c.n >
    0); if (i === -1) return typeof v === "string"; const r = c.xs[i]; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: search of a cast
export function f(v: string | number, xs: string[][]): v is string { const i = (xs as
    string[][]).findIndex((x) => { xs.pop(); return true; }); if (i === -1) return typeof v ===
    "string"; const r = xs[i]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: write where a search whose test shortens found one
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((y) => { if (y.length === 1) { xs.length = 0; } return y.length > 0; }); xs[i]
    = []; for (const r of xs) { try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: write where a search found one
export function f(v: string | number, xs: string[][]): v is string { const i =
    xs.findIndex((y) => y.length > 0); xs[i] = []; for (const r of xs) { try { if (r.length > 3)
    { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: find, a member the test reads is written
export function f(v: string | number, xs: string[][]): v is string { const o = { n: 0 }; if
    (!xs.some((x) => x.length > o.n)) return typeof v === "string"; o.n = 9; const r =
    xs.find((x) => x.length > o.n)!; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: find, its own list is popped
export function f(v: string | number): v is string { const ys = [["a"]]; if (ys.some((x) =>
    x.length > 0)) { ys.pop(); const r = ys.find((x) => x.length > 0)!; try { if (r.length > 3)
    { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: find, its own list is given an element
export function f(v: string | number): v is string { const ys = [["a"]]; if (ys.some((x) =>
    x.length > 0)) { ys[0] = []; const r = ys.find((x) => x.length > 0)!; try { if (r.length >
    3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: find, a list the test counts grows
export function f(v: string | number, xs: string[][]): v is string { const n = [1]; if
    (xs.some((x) => x.length > n.length - 1)) { n.push(5, 6, 7); const r = xs.find((x) =>
    x.length > n.length - 1)!; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: find, a count the test reads is stepped
export function f(v: string | number, xs: string[][]): v is string { const o = { n: 0 }; if
    (!xs.some((x) => x.length > o.n)) return typeof v === "string"; o.n++; const r =
    xs.find((x) => x.length > o.n)!; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: find, a map the test asks grows
export function f(v: string | number, xs: string[][]): v is string { const m = new Map([["a",
    1]]); if (!xs.some((x) => x.length >= m.size)) return typeof v === "string"; m.set("b", 2);
    const r = xs.find((x) => x.length >= m.size)!; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: find, a member that nothing writes
export function f(v: string | number, xs: string[][]): v is string { const o = { n: 0 }; if
    (!xs.some((x) => x.length > o.n)) return typeof v === "string"; const r = xs.find((x) =>
    x.length > o.n)!; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: the place of a text that may be empty
export function f(v: string | number, s: string, t: string): v is string { const i =
    s.indexOf(t); if (i !== -1) { const r = s[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: the last place of a text
export function f(v: string | number, s: string, t: string): v is string { const i =
    s.lastIndexOf(t); if (i > -1) { const r = s[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: the place of an empty text, by a let
export function f(v: string | number, s: string): v is string { let i = 0; i =
    s.lastIndexOf(""); if (i >= 0) { const r = s[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: the place of a text that is written
export function f(v: string | number, s: string): v is string { const i = s.indexOf("a", 5); if
    (i !== -1) { const r = s[i]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: find in a function that writes another list
export function f(v: string | number, xs: string[][]): v is string { const log: string[] = [];
    if (!xs.some((x) => x.length > 1)) return typeof v === "string"; log.push("a"); const r =
    xs.find((x) => x.length > 1)!; try { if (r.length > 3) { } } catch { return false; }
    log.push("b"); return typeof v === "string"; }

//// STC0083: find by a list that is written by another name
export function f(v: string | number, xs: string[][]): v is string { const n = [1]; const m = n;
    if (!xs.some((x) => x.length >= n.length)) return typeof v === "string"; m.push(1); const r
    = xs.find((x) => x.length >= n.length)!; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: find by a member that `Object.assign` writes
export function f(v: string | number, xs: string[][]): v is string { const o = { n: 0 }; if
    (!xs.some((x) => x.length > o.n)) return typeof v === "string"; Object.assign(o, { n: 9 });
    const r = xs.find((x) => x.length > o.n)!; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: find in a list within one that is written
export function f(v: string | number): v is string { const own = [[["a"]]]; if
    (!own[0].some((x) => x.length > 0)) return typeof v === "string"; own[0] = []; const r =
    own[0].find((x) => x.length > 0)!; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }
"#;

const FOUND_OF_ITERATORS: &str = r#"
//// ok: default of a pair
export function f(v: string | number, xs: string[][]): v is string { for (const [i = 3] of
    xs.entries()) { const r = xs[i]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }
"#;

/// A `find` past a `some` by the same test finds one, and a test of `null` tells of a mark
/// (I-2728, D-1679).
#[test]
fn a_find_past_a_some_by_the_same_test_finds_one() {
    check(FOUND);
    check_verdicts_of_iterators(FOUND_OF_ITERATORS);
}

const CUT: &str = r#"
//// ok: length by a tested name
export function f(v: string | number, xs: string[][], n: number): v is string { if (n <
    xs.length) xs.length = n; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: length by an untested name
export function f(v: string | number, xs: string[][], n: number): v is string { xs.length = n;
    for (const r of xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof
    v === "string"; }

//// ok: length to one
export function f(v: string | number, xs: string[][]): v is string { if (xs.length > 1)
    xs.length = 1; for (const r of xs) { try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: length to two of one
export function f(v: string | number, xs: string[][]): v is string { if (xs.length > 0)
    xs.length = 2; for (const r of xs) { try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: length less a tested name
export function f(v: string | number, xs: string[][], n: number): v is string { if (n >= 0)
    xs.length -= n; for (const r of xs) { try { if (r.length > 3) { } } catch { return false; }
    } return typeof v === "string"; }

//// STC0083: length less an untested name
export function f(v: string | number, xs: string[][], n: number): v is string { xs.length -= n;
    for (const r of xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof
    v === "string"; }

//// ok: length to its own name
export function f(v: string | number, xs: string[][]): v is string { const n = xs.length; if (n
    > 2) xs.length = n - 1; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: pop into a tested index
export function f(v: string | number, xs: string[][], i: number): v is string { if (i >= 0 && i
    < xs.length) xs[i] = xs.pop()!; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: pop into an index not told to be no less than none
export function f(v: string | number, xs: string[][], i: number): v is string { if (i <
    xs.length) xs[1] = xs.pop()!; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: pop past a real index
export function f(v: string | number, xs: string[][], i: number): v is string { if (i >= 0 && i
    < xs.length) { const r = xs.pop()!; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: pop past not less
export function f(v: string | number, xs: string[][], i: number): v is string { if (i >= 0 &&
    !(i >= xs.length)) { const r = xs.pop()!; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: pop past a negated both
export function f(v: string | number, xs: string[][], i: number): v is string { if (!(i < 0) &&
    !(i >= xs.length)) { const r = xs.pop()!; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: length to a fraction
export function f(v: string | number, xs: string[][], n: number): v is string { if (n <
    xs.length) { try { xs.length = n; } catch { } } for (const r of xs) { try { if (r.length >
    3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: length by a name, two pops
export function f(v: string | number, xs: string[][], n: number): v is string { if (n <
    xs.length) { xs.pop(); xs.pop(); xs.length = n; } for (const r of xs) { try { if (r.length >
    3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: length of another
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (ys.length < 9) xs.length = ys.length; for (const r of xs) { try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: step
export function f(v: string | number, xs: string[][]): v is string { xs.length -= -2; for (const
    r of xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: times
export function f(v: string | number, xs: string[][]): v is string { xs.length *= 2; for (const
    r of xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: plus
export function f(v: string | number, xs: string[][]): v is string { xs.length++; for (const r
    of xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: prefix
export function f(v: string | number, xs: string[][]): v is string { ++xs.length; for (const r
    of xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// ok: down
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; xs.length--; for (const r of xs) { try { if (r.length > 3) { }
    } catch { return false; } } return typeof v === "string"; }

//// ok: count
export function f(v: string | number, xs: string[][], n: number[]): v is string { for (let i =
    0; i < n.length; i++) n[i]++; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: in helper
function more(xs: string[][]): void { xs.length++; }
export function f(v: string | number, xs: string[][]): v is string { more(xs); for (const r of
    xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string";
    }

//// ok: member count
export function f(v: string | number, xs: string[][], o: { n: number, r: string[] }): v is
    string { o.n++; try { if (o.r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: setter
class C { r: string[] = []; set n(x: number) { this.r = [["a"]][x]; } get n(): number {
    return 3; } }
export function f(v: string | number, c: C): v is string { c.n++; try { if (c.r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// STC0083: taken off by what a pop makes wrong
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (xs.length < 1) return typeof v === "string"; xs.pop(); const n = ys.length - 1; if
    (xs.length <= n + 1) { xs.length -= n; } for (const r of xs) { try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: none, of a list that is another later
export function f(v: string | number, xs: string[][]): v is string { let b: string[][] = []; for
    (const r of xs) { b.push(r); if (b.length > 2) { b.length = 0; } } b = xs; for (const r of
    xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string";
    }

//// ok: none, of a let
export function f(v: string | number, xs: string[][]): v is string { let ys: string[][] = []; ys
    = xs; ys.length = 0; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: none, of a pick
export function f(v: string | number, xs: string[][], ys: string[][], c: boolean): v is string {
    (c ? xs : ys).length = 0; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: none, of a copy
export function f(v: string | number, xs: string[][]): v is string { xs.slice().length = 0; for
    (const r of xs) { try { if (r.length > 3) { } } catch { return false; } } return typeof v
    === "string"; }
"#;

/// A length that is given what is told to be no more leaves no hole (I-2728, D-1678).
#[test]
fn a_length_that_is_written_by_what_is_told_leaves_no_hole() {
    check(CUT);
}

const QUIET: &str = r#"
//// ok: constant list of the module
const names = ["a", "b"];
export function f(v: string | number, s: string): v is string { try { if (names.includes(s)) { }
    } catch { return false; } return typeof v === "string"; }

//// ok: library: concat, join of texts
export function f(v: string | number, xs: string[]): v is string { let n = 0; try { n =
    xs.join(",").length; } catch { return false; } return typeof v === "string"; }

//// ok: library: slice of an array
export function f(v: string | number, xs: string[]): v is string { let n = 0; try { n =
    xs.slice(1).length; } catch { return false; } return typeof v === "string"; }

//// ok: library: split
export function f(v: string | number, s: string): v is string { let n = 0; try { n =
    s.split(",").length; } catch { return false; } return typeof v === "string"; }

//// ok: library: replace by texts
export function f(v: string | number, s: string): v is string { let n = 0; try { n =
    s.replace("a", "b").length; } catch { return false; } return typeof v === "string"; }

//// ok: library: a map's has
export function f(v: string | number, m: Map<string, string>): v is string { try { if
    (m.has("a")) { } } catch { return false; } return typeof v === "string"; }

//// ok: library: Object.values
export function f(v: string | number, m: Record<string, string>): v is string { let n = 0; try {
    n = Object.values(m).length; } catch { return false; } return typeof v === "string"; }

//// ok: library: arithmetic
export function f(v: string | number, n: number): v is string { let m = 0; try { m = n * 2 - 1;
    } catch { return false; } return typeof v === "string"; }

//// ok: library: a literal
export function f(v: string | number, n: number): v is string { let m = [1]; try { m = [n, 2]; }
    catch { return false; } return typeof v === "string"; }

//// STC0083: bigint divided
export function f(v: string | number, a: bigint, b: bigint): v is string { let c = 0n; try { c =
    a / b; } catch { return false; } return typeof v === "string"; }

//// STC0083: bigint divided in place
export function f(v: string | number, a: bigint, b: bigint): v is string { let c = 1n; try { c
    /= b; } catch { return false; } return typeof v === "string"; }

//// STC0083: bigint raised
export function f(v: string | number, a: bigint, b: bigint): v is string { let c = 0n; try { c =
    a ** b; } catch { return false; } return typeof v === "string"; }

//// ok: plus of a bigint
export function f(v: string | number, a: bigint | number): v is string { let c = 0; try { c =
    Number(a) + 1; } catch { return false; } return typeof v === "string"; }

//// ok: split of a limit
export function f(v: string | number, s: string): v is string { let n = 0; try { n =
    s.split(",", -1).length; } catch { return false; } return typeof v === "string"; }

//// STC0083: replaceAll by an expression
export function f(v: string | number, s: string): v is string { let n = 0; try { n =
    s.replaceAll(/a/, "b").length; } catch { return false; } return typeof v === "string"; }

//// STC0083: repeat
export function f(v: string | number, s: string, n: number): v is string { let t = ""; try { t =
    s.repeat(n); } catch { return false; } return typeof v === "string"; }

//// STC0083: values of what may be missing
export function f(v: string | number, xs: { a: number }[]): v is string { let n = 0; try { n =
    Object.values(xs[0]).length; } catch { return false; } return typeof v === "string"; }

//// STC0083: literal that reads
export function f(v: string | number, xs: string[][]): v is string { let m = [1]; try { m =
    [xs[0].length]; } catch { return false; } return typeof v === "string"; }

//// STC0083: literal that spreads
export function f(v: string | number, xs: string[][]): v is string { let m = ["a"]; try { m =
    [...xs[0]]; } catch { return false; } return typeof v === "string"; }

//// STC0083: an object of a spread and a call
export function f(v: string | number, xs: string[][], h: () => number): v is string { let m = {
    a: 1 }; try { m = { a: h() }; } catch { return false; } return typeof v === "string"; }

//// STC0083: constant of the module read before
let out: boolean | string = "no"; export function f(v: string | number): v is string { try { if
    (K.length > 9) { } } catch { return false; } return typeof v === "string"; }
out = f("a"); const K = "a";

//// STC0083: constant of the module read by what a class runs
export function f(v: string | number): v is string { try { if (K.length > 9) { } } catch {
    return false; } return typeof v === "string"; }
class B { static r: boolean = f("a"); } const K = "a";

//// STC0083: constant of the module read by its own value
export function f(v: string | number): v is string { try { if (K.length > 9) { } } catch {
    return false; } return typeof v === "string"; }
const K: string[] = [1].map(() => String(f("a")));

//// STC0083: constant of the module read by a getter in a literal
export function f(v: string | number): v is string { try { if (K.length > 9) { } } catch {
    return false; } return typeof v === "string"; }
const o = [f("a")]; const K = "a";

//// STC0083: constant of the module read by a template
class T { toString(): string { return String(f("a")); } }
export function f(v: string | number): v is string { try { if (K.length > 9) { } } catch {
    return false; } return typeof v === "string"; }
const t = { a: new T() }; const s = `${t.a}`; const K = "a";
"#;

/// What the library runs of plain values, and a constant of the module, throw nothing (I-900,
/// D-1680).
#[test]
fn what_the_library_runs_of_plain_values_throws_nothing() {
    check(QUIET);
}

const EDGES: &str = r#"
//// STC0083: closure steps in a finally
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    { i++; }; for (const k of [1, 2]) { try { if (i >= xs.length) continue; } finally { g(); }
    const r = xs[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: closure steps in a branch
export function f(v: string | number, xs: string[][], b: boolean): v is string { let i = 0;
    const g = () => { if (b) i++; }; if (i < xs.length) { g(); const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: closure in a closure steps
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    { const k = () => { i++; }; k(); }; if (i < xs.length) { g(); const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: closure by another name steps
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    { i++; }; const k = g; if (i < xs.length) { k(); const r = xs[i]; try { if (r.length > 3) {
    } } catch { return false; } } return typeof v === "string"; }

//// STC0083: closure of an object steps
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const o = { g:
    () => { i++; } }; if (i < xs.length) { o.g(); const r = xs[i]; try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: function declared below steps
export function f(v: string | number, xs: string[][]): v is string { let i = 0; if (i <
    xs.length) { g(); const r = xs[i]; try { if (r.length > 3) { } } catch { return false; } }
    function g(): void { i++; } return typeof v === "string"; }

//// STC0083: closure steps and pops
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    { xs.pop(); }; if (i < xs.length) { g(); const r = xs[i]; try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: closure that steps, then reads
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    xs[++i]; while (i < xs.length) { const r = g(); try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: closure that reads twice
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    { i++; return xs[i]; }; if (i < xs.length) { const r = g(); try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: call past another that steps
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    { i++; return 0; }; const at = (m: number, q: string[][], n: number) => q[n]; while (i <
    xs.length) { const r = at(g(), xs, i); try { if (r.length > 3) { } } catch { return false; }
    } return typeof v === "string"; }

//// ok: parameter by the name of another
function at(i: string[][], xs: number): string[] { return i[xs]; }
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i <
    xs.length; i++) { const r = at(xs, i); try { if (r.length > 3) { } } catch { return false; }
    } return typeof v === "string"; }

//// STC0083: function of two, one within the other, swapped
function at(q: string[][], a: number, b: number): string[] { if (a >= b) return ["z"];
    return q[a]; }
export function f(v: string | number, xs: string[][]): v is string { const r = at(xs, xs.length,
    xs.length + 1); try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: function of two, negative
function at(q: string[][], a: number, b: number): string[] { if (a >= b) return ["z"];
    return q[a]; }
export function f(v: string | number, xs: string[][]): v is string { const r = at(xs, -1,
    xs.length); try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: two within one another, called by itself swapped
function at(q: string[][], a: number, b: number, n: number): string[] { if (n > 0) return at(q,
    b, a, n - 1); return q[a]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(xs, 0, 5, 1); try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// ok: call in a condition that reads
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { try { if (xs.length > 0 &&
    first(xs).length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: call in a condition that reads, the other way
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { try { if (first(xs).length
    > 3 && xs.length > 0) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: call past a label
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { a: { if (xs.length < 1)
    break a; return typeof v === "string"; } const r = first(xs); try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: two lists by a switch
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { switch
    (xs.length) { case ys.length: for (let i = 0; i < xs.length; i++) { const r = ys[i]; try {
    if (r.length > 3) { } } catch { return false; } } } return typeof v === "string"; }

//// STC0083: two lists by a switch, the default
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { switch
    (xs.length) { case ys.length: break; default: for (let i = 0; i < xs.length; i++) { const r
    = ys[i]; try { if (r.length > 3) { } } catch { return false; } } } return typeof v ===
    "string"; }

//// STC0083: map of a list that is popped
export function f(v: string | number, xs: string[]): v is string { const ys = xs.map((x) =>
    [x]); xs.push("a"); for (let i = 0; i < xs.length; i++) { const r = ys[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: map of a list whose copy is popped
export function f(v: string | number, xs: string[]): v is string { const ys = xs.map((x) =>
    [x]); ys.pop(); for (let i = 0; i < xs.length; i++) { const r = ys[i]; try { if (r.length >
    3) { } } catch { return false; } } return typeof v === "string"; }

//// ok: spread and one, by the list
export function f(v: string | number, xs: string[][]): v is string { const ys = [...xs, ["z"]];
    for (let i = 0; i <= xs.length; i++) { const r = ys[i]; try { if (r.length > 3) { } } catch
    { return false; } } return typeof v === "string"; }

//// STC0083: spread and one, by one more
export function f(v: string | number, xs: string[][]): v is string { const ys = [...xs, ["z"]];
    for (let i = 0; i <= xs.length + 1; i++) { const r = ys[i]; try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: length less a name, twice
export function f(v: string | number, xs: string[][], n: number): v is string { if (n >= 0) {
    xs.length -= n; n = -3; xs.length -= n; } for (const r of xs) { try { if (r.length > 3) { }
    } catch { return false; } } return typeof v === "string"; }

//// STC0083: length to a name that is stepped
export function f(v: string | number, xs: string[][]): v is string { let n = 0; if (n <
    xs.length) { n += 5; xs.length = n; } for (const r of xs) { try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// ok: length to the least
export function f(v: string | number, xs: string[][], n: number): v is string { xs.length =
    Math.min(xs.length, n); for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: length to the most
export function f(v: string | number, xs: string[][], n: number): v is string { xs.length =
    Math.max(xs.length, n); for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: length cut below the test
export function f(v: string | number, xs: string[][]): v is string { if (xs.length > 2) {
    xs.length = 1; const r = xs[1]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: row read of a map past a clear of another
export function f(v: string | number, xs: string[][]): v is string { const m = new Map([["a",
    ["b"]]]); const k = new Map([["a", ["b"]]]); k.clear(); const r = m.get("a")!; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: let map
export function f(v: string | number, xs: string[][]): v is string { let m = new Map([["a",
    ["b"]]]); m = new Map(); const r = m.get("a")!; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: map of a default
export function f(v: string | number, m: Map<string, string[]> = new Map([["a", ["b"]]])): v is
    string { const r = m.get("a")!; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: step in a parameter's default
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = (n =
    i++) => n; if (i < xs.length) { g(); const r = xs[i]; try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: step by a pattern
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    { [i] = [9]; }; if (i < xs.length) { g(); const r = xs[i]; try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: step by a loop
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    { for (i of [7]) { } }; if (i < xs.length) { g(); const r = xs[i]; try { if (r.length > 3) {
    } } catch { return false; } } return typeof v === "string"; }

//// STC0083: times by a closure
export function f(v: string | number, xs: string[][]): v is string { let i = 1; const g = () =>
    { i *= 2; }; if (i < xs.length) { g(); const r = xs[i]; try { if (r.length > 3) { } } catch
    { return false; } } return typeof v === "string"; }
"#;

/// What runs a step, a call or a cut in another way than the text shows is told by nothing (D-1676
/// to D-1679).
#[test]
fn what_another_may_write_or_run_is_told_by_nothing() {
    check(EDGES);
}

const LEFT: &str = r#"
//// STC0083: guard read of a row given an index
function g(v: string | number, xs: string[][], i: number): v is string { const r = xs[i]; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }
export function h(v: string | number, xs: string[][]): boolean { for (let i = 0; i < xs.length;
    i++) { if (g(v, xs, i)) return true; } return false; }

//// STC0083: recursion hands the same
function at(q: string[][], n: number): string[] { if (n > 0) return at(q, n - 1); return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = at(xs, 1); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: the closure is given on
export function f(v: string | number, xs: string[][], h: (g: () => string[]) => string[]): v is
    string { const g = () => xs[0]; if (xs.length < 1) return typeof v === "string"; const r =
    g(); try { if (r.length > 3) { } } catch { return false; } const s = h(g); return typeof v
    === "string"; }

//// STC0083: an index that is doubled
export function f(v: string | number, xs: string[][]): v is string { for (let i = 1; i <
    xs.length; i += i) { const r = xs[i]; try { if (r.length > 3) { } } catch { return false; }
    } return typeof v === "string"; }

//// STC0083: copy then pop the first
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.slice(); xs.pop(); const r = c[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: concat
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (xs.length < 1) return typeof v === "string"; const r = ys.concat(xs)[0]; try { if (r.length
    > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: copy by name popped, then the first
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const c = xs.slice(); c.pop(); const r = xs[0]; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: cast of a tuple to a list
export function f(v: string | number, xs: [string[], string[]]): v is string { const r = (xs as
    string[][])[0]; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: mark of a pop past a search for undefined
export function f(v: string | number, xs: (string[] | undefined)[]): v is string { if (xs.length
    < 1 || xs.includes(undefined)) return typeof v === "string"; const r = xs.pop()!; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: mark of a pop of an own list
export function f(v: string | number): v is string { const xs: (string[] | undefined)[] =
    [["a"], ["b"]]; const r = xs.pop()!; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: length by a name given again
export function f(v: string | number, xs: string[][], n: number): v is string { if (n <
    xs.length) { xs.pop(); xs.length = n; } for (const r of xs) { try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: length at the top of the script
const xs: string[][] = [["a"], ["b"]]; xs.length = 0;
export function f(v: string | number): v is string { if (xs.length < 1) return typeof v ===
    "string"; const r = xs[0]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: length at the top of the script, less a name
const xs: string[][] = [["a"], ["b"]]; let i = 1; xs.length -= i; xs.length--;
export function f(v: string | number): v is string { if (xs.length < 1) return typeof v ===
    "string"; const r = xs[0]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: length in a finally at the top
const xs: string[][] = [["a"], ["b"]]; try { xs.length = 1; } finally { xs.length = 0; }
export function f(v: string | number): v is string { if (xs.length < 1) return typeof v ===
    "string"; const r = xs[0]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: length in a static block
const xs: string[][] = [["a"], ["b"]]; class C { static { xs.length = 1; } }
export function f(v: string | number): v is string { if (xs.length < 1) return typeof v ===
    "string"; const r = xs[0]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: pop at the top of the script
const xs: string[][] = [["a"], ["b"]]; xs.pop();
export function f(v: string | number): v is string { if (xs.length < 1) return typeof v ===
    "string"; const r = xs[0]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: another's length at the top of the script
const ys: string[][] = [["a"], ["b"]]; ys.length = 1;
export function f(v: string | number, xs: string[][]): v is string { if (xs.length !==
    ys.length) return typeof v === "string"; for (let i = 0; i < ys.length; i++) { const r =
    xs[i]; try { if (r.length > 3) { } } catch { return false; } } return typeof v === "string";
    }

//// STC0083: step at the top of the script
const xs: string[][] = [["a"], ["b"]]; let i = 0; i++;
export function f(v: string | number): v is string { if (i < xs.length) { const r = xs[i]; try {
    if (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: class field that pops
const xs: string[][] = [["a"], ["b"]]; class C { static n = xs.pop(); m = xs.shift(); }
export function f(v: string | number): v is string { if (xs.length < 1) return typeof v ===
    "string"; const r = xs[0]; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: library: push
export function f(v: string | number, xs: string[]): v is string { try { xs.push("a"); } catch {
    return false; } return typeof v === "string"; }

//// STC0083: closure that reads what it steps
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    xs[i++]; while (i < xs.length) { const r = g(); try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: call beside another that steps
export function f(v: string | number, xs: string[][]): v is string { let i = 0; const g = () =>
    { i++; return 0; }; const at = (q: string[][], n: number, m: number) => q[n]; while (i <
    xs.length) { const r = at(xs, i, g()); try { if (r.length > 3) { } } catch { return false; }
    } return typeof v === "string"; }

//// STC0083: function of two, one within the other
function at(q: string[][], a: number, b: number): string[] { if (a >= b) return ["z"];
    return q[a]; }
export function f(v: string | number, xs: string[][]): v is string { const r = at(xs, 0,
    xs.length); try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: text's length, and its split
export function f(v: string | number, s: string): v is string { const ys = s.split(""); let n =
    0; for (let i = 0; i < s.length; i++) { const r = ys[i]; try { n = r.length; } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: length to another's
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (ys.length <= xs.length) xs.length = ys.length; for (const r of xs) { try { if (r.length >
    3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: length cut to what is read
export function f(v: string | number, xs: string[][]): v is string { if (xs.length > 2) {
    xs.length = 2; const r = xs[1]; try { if (r.length > 3) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: length cut of another name
export function f(v: string | number, xs: string[][], ys: string[][]): v is string { if
    (xs.length > 2 && ys.length > 1) { ys.length = 1; const r = xs[1]; try { if (r.length > 3) {
    } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a swap of two written in a pattern
export function f(v: string | number, xs: string[][]): v is string { const n = xs.length;
    [xs[n], xs[n + 1]] = [["a"], ["b"]]; for (const r of xs) { try { if (r.length > 3) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: a swap of two written in a pattern, the second first
export function f(v: string | number, xs: string[][]): v is string { const n = xs.length; [xs[n
    + 1], xs[n]] = [["a"], ["b"]]; for (const r of xs) { try { if (r.length > 3) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a cast to a member that may be missing, and back
export function f(v: string | number, o: { r: string[] }): v is string { const { r } = (o as {
    r?: string[] }) as { r: string[] }; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a default beside a mark
export function f(v: string | number, o: { r?: string[] }, p: { s: number | null }): v is string
    { const s = p.s!; const { r = [] } = o; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: a default beside a mark of a list
export function f(v: string | number, o: { r?: string[] }, p: { s: string[] | null }): v is
    string { const s = p.s!; const { r = [] } = o; if (r === undefined) return typeof v ===
    "string"; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a getter by a key of a union
class C { a: string[] = []; b: string[] = []; k: "a" | "b" = "a"; get g(): string[] {
    return this[this.k]; } }
export function f(v: string | number, c: C): v is string { const r = c.g; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0082: two names of a flag
export function f(v: string[] | number[]): v is string[] { let a = true; let b = true; for
    (const e of v) { a = b; b = a && typeof e === "string"; } return b; }

//// STC0083: a function that is exported
export function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = first(xs); try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a function that is given on
function first(q: string[][]): string[] { return q[0]; }
export function f(v: string | number, xs: string[][][]): v is string { if (xs.some((x) =>
    x.length < 1)) return typeof v === "string"; for (const r of xs.map(first)) { try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a method
class C { first(q: string[][]): string[] { return q[0]; } }
export function f(v: string | number, xs: string[][]): v is string { const c = new C(); if
    (xs.length < 1) return typeof v === "string"; const r = c.first(xs); try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a pattern of a parameter
function first({ q }: { q: string[][] }): string[] { return q[0]; }
export function f(v: string | number, xs: string[][]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = first({ q: xs }); try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: filter by the same test
export function f(v: string | number, xs: string[][]): v is string { if (!xs.some((x) =>
    x.length > 0)) return typeof v === "string"; const r = xs.filter((x) => x.length > 0)[0];
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: lists compared by a third
export function f(v: string | number, xs: string[][], ys: string[][], zs: string[][]): v is
    string { if (xs.length !== ys.length || ys.length !== zs.length) return typeof v ===
    "string"; for (let i = 0; i < xs.length; i++) { const r = zs[i]; try { if (r.length > 3) { }
    } catch { return false; } } return typeof v === "string"; }

//// STC0083: a list as long as a number
export function f(v: string | number, xs: string[][], n: number): v is string { if (xs.length
    !== n) return typeof v === "string"; for (let i = 0; i < n; i++) { const r = xs[i]; try { if
    (r.length > 3) { } } catch { return false; } } return typeof v === "string"; }
"#;

/// Each right, and refused with its repair: what is left (I-2486, I-2728, I-900).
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
        "{before}export function f(v: string | number, xs: string[][], ys: string[][]): v is string {{\n{body}  return typeof v === \"string\";\n}}\n"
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

/// The calls and the steps of a large program are followed in bounded time, told of or refused.
#[test]
fn the_calls_and_steps_of_large_programs_are_followed_in_bounded_time() {
    let some = "  if (xs.length < 1) return typeof v === \"string\";\n";
    let programs = [
        (
            "ok: many functions, each called past the test",
            guard(
                &lines(300, &|at| {
                    format!("function g{at}(q: string[][]): string[] {{ return q[0]; }}")
                }),
                &format!(
                    "{some}{}",
                    lines(300, &|at| format!(
                        "const r{at} = g{at}(xs); {}",
                        read(&format!("r{at}"))
                    ))
                ),
            ),
        ),
        (
            "STC0083: many functions, each of which calls the next",
            guard(
                &format!(
                    "function g0(q: string[][]): string[] {{ return q[0]; }}\n{}",
                    lines(300, &|at| format!(
                        "function g{}(q: string[][]): string[] {{ return g{at}(q); }}",
                        at + 1
                    ))
                ),
                &format!("{some}  const r = g300(xs); {}\n", read("r")),
            ),
        ),
        (
            "STC0083: many functions, each called twice by the next",
            guard(
                &format!(
                    "function g0(q: string[][]): string[] {{ return q[0]; }}\n{}",
                    lines(60, &|at| format!(
                        "function g{}(q: string[][]): string[] {{ return q.length > 3 ? g{at}(q) : g{at}(q); }}",
                        at + 1
                    ))
                ),
                &format!("{some}  const r = g60(xs); {}\n", read("r")),
            ),
        ),
        (
            "ok: one function, called many times",
            guard(
                "function g(q: string[][]): string[] { return q[0]; }\n",
                &format!(
                    "{some}{}",
                    lines(300, &|at| format!(
                        "const r{at} = g(xs); {}",
                        read(&format!("r{at}"))
                    ))
                ),
            ),
        ),
        (
            "ok: a closure that steps, called many times",
            guard(
                "",
                &format!(
                    "  let i = 0; const g = () => {{ i++; }};\n{}",
                    lines(200, &|at| format!(
                        "if (i < xs.length) {{ const r{at} = xs[i]; {} }} g();",
                        read(&format!("r{at}"))
                    ))
                ),
            ),
        ),
        (
            "STC0083: many closures that step, all called before the read",
            guard(
                "",
                &format!(
                    "  let i = 0;\n{}  if (i >= xs.length) return typeof v === \"string\";\n{}  const r = xs[i]; {}\n",
                    lines(300, &|at| format!("const g{at} = () => {{ i += {at}; }};")),
                    lines(300, &|at| format!("g{at}();")),
                    read("r")
                ),
            ),
        ),
        (
            "ok: many steps by a name",
            guard(
                "",
                &lines(200, &|at| {
                    format!(
                        "const n{at} = {at} + 1; for (let i = 0; i < xs.length; i += n{at}) {{ const r = xs[i]; {} }}",
                        read("r")
                    )
                }),
            ),
        ),
    ];
    check_in_time(&programs);
}

/// And the lengths.
#[test]
fn the_lengths_of_large_programs_are_followed_in_bounded_time() {
    let programs = [
        (
            "ok: many loops by the length of another list",
            guard(
                "",
                &format!(
                    "  if (xs.length !== ys.length) return typeof v === \"string\";\n{}",
                    lines(200, &|_| format!(
                        "for (let i = 0; i < xs.length; i++) {{ const r = ys[i]; {} }}",
                        read("r")
                    ))
                ),
            ),
        ),
        (
            "STC0083: many lists, each as long as the next",
            guard(
                "",
                &format!(
                    "  const l0 = xs;\n{}{}  for (let i = 0; i < l0.length; i++) {{ const r = l200[i]; {} }}\n",
                    lines(200, &|at| format!("const l{} = ys.slice({at});", at + 1)),
                    lines(200, &|at| format!(
                        "if (l{at}.length !== l{}.length) return typeof v === \"string\";",
                        at + 1
                    )),
                    read("r")
                ),
            ),
        ),
        (
            "ok: many lengths, each cut past its test",
            guard(
                "",
                &format!(
                    "{}  for (const r of xs) {{ {} }}\n",
                    lines(200, &|at| format!(
                        "if (xs.length > {at}) xs.length = {at};"
                    )),
                    read("r")
                ),
            ),
        ),
    ];
    check_in_time(&programs);
}

/// Nor is the length of each row that is read asked about at every test before.
#[test]
fn the_rows_of_large_programs_are_followed_in_bounded_time() {
    let there = "  if (xs.length < 401) return typeof v === \"string\"; const a = ys.length;\n";
    let rows = |test: &dyn Fn(usize) -> String| {
        let read = |at| read(&format!("r{at}"));
        let line = |at| format!("const r{at} = xs[{at}]; {}{}", test(at), read(at));
        guard("", &format!("{there}{}", lines(400, &line)))
    };
    let programs = [
        ("ok: many rows, none tested", rows(&|_| String::new())),
        (
            "ok: many rows, each by the length of another list",
            rows(&|at| format!("if (a > r{at}.length) return typeof v === \"string\"; ")),
        ),
    ];
    check_in_time(&programs);
}

/// And what is made of a list, a map, a test and a constant.
#[test]
fn what_large_programs_make_is_followed_in_bounded_time() {
    let some = "  if (xs.length < 1) return typeof v === \"string\";\n";
    let programs = [
        (
            "STC0083: many copies, each of the next",
            guard(
                "",
                &format!(
                    "{some}  const r = xs{}[0]; {}\n",
                    ".slice()".repeat(150),
                    read("r")
                ),
            ),
        ),
        (
            "ok: many copies of one list",
            guard(
                "",
                &format!(
                    "{some}{}",
                    lines(300, &|at| format!(
                        "const r{at} = xs.slice(-1).pop()!; {}",
                        read(&format!("r{at}"))
                    ))
                ),
            ),
        ),
        (
            "ok: many keys of a map",
            guard(
                &format!(
                    "const M = new Map([\n{}]);\n",
                    lines(300, &|at| format!("[\"k{at}\", [\"a\"]],"))
                ),
                &lines(300, &|at| {
                    format!(
                        "const r{at} = M.get(\"k{at}\")!; {}",
                        read(&format!("r{at}"))
                    )
                }),
            ),
        ),
        (
            "ok: many finds, each past its test",
            guard(
                "",
                &lines(200, &|at| {
                    format!(
                        "if (xs.some((x) => x.length > {at})) {{ const r = xs.find((x) => x.length > {at})!; {} }}",
                        read("r")
                    )
                }),
            ),
        ),
        (
            "ok: many constants of the module",
            guard(
                &lines(300, &|at| format!("const K{at} = [\"a\", \"b\"];")),
                &lines(300, &|at| {
                    format!("try {{ if (K{at}.includes(\"a\")) {{ }} }} catch {{ return false; }}")
                }),
            ),
        ),
    ];
    check_in_time(&programs);
}
