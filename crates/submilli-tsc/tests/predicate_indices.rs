//! What a guard's proof follows past PRF-213 (PRF-245, D-1565 to D-1568; I-900, I-2486, I-2488,
//! I-2489): an index over the keys or the entries of an object, a pair or a pattern declared
//! before its loop; an index by a count, a step or a value, and a row of a row; what may be
//! missing where it is stored and read again; each with the program next to it that proves less.
//!
//! A case is a line `//// <verdict>: <what it tries>` and its program.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::check_verdicts as check;

/// [`a_pair_or_a_pattern_declared_before_the_loop_names_each_member`] and
/// [`a_missing_value_that_is_stored_is_missing_where_it_is_read`], by an `Iterator`.
#[test]
fn what_an_iterator_gives_is_told_of_as_an_element() {
    common::check_verdicts_of_iterators(
        r#"
//// ok: names of a pattern declared before, of an array
export function f(v: unknown[]): v is string[] {
  let i: number; let e: unknown; for ([i, e] of v.entries()) {
    if (typeof e !== "string") return false; } return true; }

//// STC0082: a name declared before of an entry of an array
export function f(v: unknown[]): v is string[] {
  let e: unknown; for (e of v.entries()) { if (typeof e !== "string") return false; }
    return true; }

//// STC0083: a missing one in a Map
export function f(v: string | number, xs: string[][]): v is string {
  const m = new Map<string, string[]>([["a", xs[5]]]); for (const r of m.values()) { try { if
    (r.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a key of a row that a turn replaces
export function f(v: string | number, xs: string[][][]): v is string {
  if (xs.length < 1) return typeof v === "string"; for (const i of xs[0].keys()) { if
    (xs.length < 1) return typeof v === "string"; const r = xs[0][i]; xs.shift(); try { if
    (r.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// ok: a key of a row
export function f(v: string | number, xs: string[][][]): v is string {
  if (xs.length < 1) return typeof v === "string"; for (const i of xs[0].keys()) { const r =
    xs[0][i]; try { if (r.length === 0) { } } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: a key of a member that a turn replaces
export function f(v: string | number, p: { ls: string[][] }, h: () => string[][]): v is string {
  for (const i of p.ls.keys()) { const r = p.ls[i]; p.ls = h(); try { if (r.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: a key by an index that a turn steps
export function f(v: string | number, xs: string[][][]): v is string {
  let g = 0; if (xs.length < 2) return typeof v === "string"; for (const i of xs[g].keys()) {
    const r = xs[g][i]; g = 1; try { if (r.length === 0) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: a key of a member that a turn takes from
export function f(v: string | number, p: { ls: string[][] }): v is string {
  for (const i of p.ls.keys()) { const r = p.ls[i]; try { if (r.length === 0) { } } catch {
    return false; } p.ls.pop(); } return typeof v === "string"; }

//// STC0083: a key of a member that a function of the program replaces
function put(p: { ls: string[][] }): void { p.ls = []; }
export function f(v: string | number, p: { ls: string[][] }): v is string {
  for (const i of p.ls.keys()) { const r = p.ls[i]; try { if (r.length === 0) { } } catch {
    return false; } put(p); } return typeof v === "string"; }

//// STC0083: a key of a member of an element, moved in a turn
export function f(v: string | number, ps: { ls: string[][] }[]): v is string {
  if (ps.length < 1) return typeof v === "string"; for (const i of ps[0].ls.keys()) { if
    (ps.length < 1) return typeof v === "string"; const r = ps[0].ls[i]; try { if (r.length ===
    0) { } } catch { return false; } ps.shift(); } return typeof v === "string"; }

//// STC0083: a pop of a class's own that replaces
class K { p: { ls: string[][] }; constructor(p: { ls: string[][] }) { this.p = p; } pop(): void
    { this.p.ls = []; } }
export function f(v: string | number, p: { ls: string[][] }, k: K): v is string {
  for (const i of p.ls.keys()) { const r = p.ls[i]; try { if (r.length === 0) { } } catch {
    return false; } k.pop(); } return typeof v === "string"; }

//// STC0083: a splice of a class's own that replaces
class K { p: { ls: string[][] }; constructor(p: { ls: string[][] }) { this.p = p; } splice():
    void { this.p.ls = []; } }
export function f(v: string | number, p: { ls: string[][] }, k: K): v is string {
  for (const i of p.ls.keys()) { const r = p.ls[i]; try { if (r.length === 0) { } } catch {
    return false; } k.splice(); } return typeof v === "string"; }

//// STC0083: guards listed that read by the index of a loop
export function mk(xs: string[][], gs: ((v: string | number) => v is string)[]): void {
  for (const i of xs.keys()) { gs.push((v: string | number): v is string => { const r = xs[i];
    try { if (r.length === 0) { } } catch { return false; } return typeof v === "string"; }); }
    }

//// ok: what a pattern of entries names, stored
export function f(v: string | number, ws: string[][], o: { r: string[] }): v is string {
  for (const [k, r] of ws.entries()) { if (k >= 0) o.r = r; } const r = o.r; try { if (r.length
    === 0) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: an entry by a pattern, of an array with a hole
export function f(v: string | number, xs: string[][]): v is string {
  xs[9] = ["y"]; for (const [i, r] of xs.entries()) { if (i < 0) continue; try { if (r.length
    === 0) { } } catch { return false; } } return typeof v === "string"; }

//// ok: an entry by a pattern, of an array that one is put past the end of
export function f(v: string | number, xs: string[][]): v is string {
  xs[xs.length] = ["y"]; for (const [i, r] of xs.entries()) { if (i < 0) continue; try { if
    (r.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: an entry by a pattern, that a wider name lacks
export function f(v: string | number, xs: string[][], ys: (string[] | undefined)[]): v is
    string {
  ys[0] = undefined; for (const [i, r] of xs.entries()) { if (i < 0) continue; try { if
    (r.length === 0) { } } catch { return false; } } return typeof v === "string"; }
"#,
    );
}

/// What is given to a member, an element or a function that it is read of itself is followed once,
/// however many turns of a loop or calls give it again (D-1566).
#[test]
fn a_value_given_to_what_it_is_read_of_is_followed_once() {
    check(
        r#"
//// STC0083: two members changed for each other in a loop that may lack one
export function f(v: string | number, m: { a: string[]; b: string[] }, xs: string[][]): v is
    string {
  m.b = xs[5]; for (let i = 0; i < 3; i++) { const t = m.a; m.a = m.b; m.b = t; } const r =
    m.a; try { if (r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// ok: two members changed for each other in a loop
export function f(v: string | number, m: { a: string[]; b: string[] }, n: number): v is string {
  for (let i = 0; i < n; i++) { const t = m.a; m.a = m.b; m.b = t; } const r = m.a; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// ok: an element given to itself in a loop, stored
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i < xs.length; i++) { xs[i] = xs[i]; const r = xs[i]; try { if (r.length ===
    0) { } } catch { return false; } } return typeof v === "string"; }

//// ok: a member given to itself, stored
export function f(v: string | number, m: { a: string[]; b: string[] }): v is string {
  m.a = m.a; const r = m.a; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: two members given to each other, stored
export function f(v: string | number, m: { a: string[]; b: string[] }): v is string {
  m.a = m.b; m.b = m.a; const r = m.a; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a member given to itself or a new one, stored
export function f(v: string | number, m: { a: string[]; b: string[] }, n: number): v is string {
  for (let i = 0; i < 4; i++) m.a = n > i ? m.a : ["x"]; const r = m.a; try { if (r.length ===
    0) { } } catch { return false; } return typeof v === "string"; }

//// ok: a name and a member given to each other, stored
export function f(v: string | number, m: { a: string[]; b: string[] }): v is string {
  let a = ["b"]; for (let i = 0; i < 4; i++) { m.a = a; a = m.a; } const r = m.a; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// ok: a function of a member given to it, stored
const id = (x: string[]): string[] => x;
export function f(v: string | number, m: { a: string[]; b: string[] }, xs: string[][]): v is
    string {
  while (xs.length > 0) { m.a = id(m.a); xs.pop(); } const r = m.a; try { if (r.length === 0) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: a missing member given to itself in a loop
export function f(v: string | number, m: { a: string[]; b: string[] }, xs: string[][]): v is
    string {
  m.a = xs[5]; for (let i = 0; i < 4; i++) m.a = m.a; const r = m.a; try { if (r.length === 0)
    { } } catch { return false; } return typeof v === "string"; }

//// ok: a function that stores what it gives itself
function g(m: { a: string[]; b: string[] }, n: number): string[] { m.a = n > 0 ? g(m, n - 1) :
    ["x"]; return m.a; }
export function f(v: string | number, m: { a: string[]; b: string[] }): v is string {
  const r = g(m, 3); try { if (r.length === 0) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: a missing one by a function that stores what it gives itself
function g(m: { a: string[]; b: string[] }, xs: string[][], n: number): string[] { m.a = n > 0
    ? g(m, xs, n - 1) : xs[5]; return m.a; }
export function f(v: string | number, m: { a: string[]; b: string[] }, xs: string[][]): v is
    string {
  const r = g(m, xs, 3); try { if (r.length === 0) { } } catch { return false; } return typeof
    v === "string"; }

//// ok: what a recursive function gives, stored
function mk(n: number): string[] { return n > 0 ? mk(n - 1) : []; }
export function f(v: string | number, n: number): v is string {
  const ys = [mk(n)]; for (const r of ys) { try { if (r.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a missing one by a recursive function
function mk(n: number, xs: string[][]): string[] { return n > 0 ? mk(n - 1, xs) : xs[5]; }
export function f(v: string | number, n: number, xs: string[][]): v is string {
  const ys = [mk(n, xs)]; for (const r of ys) { try { if (r.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a missing one by a recursive function, stored by itself
function mk(n: number, xs: string[][]): string[] { const o = { q: n > 0 ? mk(n - 1, xs) : [] };
    return n > 1 ? o.q : xs[5]; }
export function f(v: string | number, n: number, xs: string[][]): v is string {
  const r = mk(n, xs); try { if (r.length === 0) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: a missing one by two functions that call each other
function mk(n: number, xs: string[][]): string[] { return n > 0 ? nk(n - 1, xs) : []; }
function nk(n: number, xs: string[][]): string[] { return n > 0 ? mk(n - 1, xs) : xs[5]; }
export function f(v: string | number, n: number, xs: string[][]): v is string {
  const r = mk(n, xs); try { if (r.length === 0) { } } catch { return false; } return typeof v
    === "string"; }
"#,
    );
}

/// A condition that a name was given tells what was so past all of it: not where it changes the
/// index or the array itself (D-1565).
#[test]
fn a_condition_by_its_name_tells_what_was_so_past_it() {
    check(
        r#"
//// ok: a condition by its name, within
export function f(v: string | number, xs: string[][]): v is string {
  let i = 0; const b = i < xs.length; if (b) { const r = xs[i]; try { if (r.length === 0) { } }
    catch { return false; } return typeof v === "string"; } return typeof v === "string"; }

//// STC0083: a condition by its name that steps the index
export function f(v: string | number, xs: string[][]): v is string {
  let i = 0; const b = i < xs.length && i++ >= 0; if (b) { const r = xs[i]; try { if (r.length
    === 0) { } } catch { return false; } return typeof v === "string"; } return typeof v ===
    "string"; }

//// STC0083: a condition by its name that gives the index
export function f(v: string | number, xs: string[][]): v is string {
  let i = 0; const b = i < xs.length && (i = 9) > 3; if (b) { const r = xs[i]; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }
    return typeof v === "string"; }

//// STC0083: a condition by its name, unlike, that steps the index
export function f(v: string | number, xs: string[][]): v is string {
  let i = 0; const b = i >= xs.length || i++ > 9; if (!b) { const r = xs[i]; try { if (r.length
    === 0) { } } catch { return false; } return typeof v === "string"; } return typeof v ===
    "string"; }

//// STC0083: a condition by its name that steps the index in a call
export function f(v: string | number, xs: string[][]): v is string {
  let i = 0; const b = i < xs.length && String(i++) !== ""; if (b) { const r = xs[i]; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }
    return typeof v === "string"; }

//// STC0083: a condition by its name that pops
export function f(v: string | number, xs: string[][]): v is string {
  const b = xs.length > 0 && xs.pop() !== undefined; if (b) { const r = xs[0]; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }
    return typeof v === "string"; }

//// STC0083: a condition by its name that splices
export function f(v: string | number, xs: string[][]): v is string {
  const b = xs.length > 0 && xs.splice(0).length > 0; if (b) { const r = xs[0]; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }
    return typeof v === "string"; }

//// STC0083: a condition by its name that a function shortens by
function take(xs: string[][]): boolean { xs.pop(); return true; }
export function f(v: string | number, xs: string[][]): v is string {
  const b = xs.length > 0 && take(xs); if (b) { const r = xs[0]; try { if (r.length === 0) { }
    } catch { return false; } return typeof v === "string"; } return typeof v === "string"; }
"#,
    );
}

/// What a spread may write over, a function that is run later may find undone, or every object
/// inherits, is not told (D-1565, D-1567).
#[test]
fn what_may_be_undone_before_the_read_is_not_told() {
    check(
        r#"
//// STC0083: a member that a spread may write over
export function f(v: string | number, o: { a?: string[] }): v is string {
  const m: Record<string, string[]> = { a: ["x"], ...(o as Record<string, string[]>) }; const r
    = m["a"]; try { if (r.length === 0) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: a member written past a spread
export function f(v: string | number, o: Record<string, string[]>): v is string {
  const m: Record<string, string[]> = { ...o, a: ["x"] }; const r = m["a"]; try { if (r.length
    === 0) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a guard given back that reads what a test told
export function mk(xs: string[][]): ((v: string | number) => v is string) {
  if (xs.length < 1) throw new Error("x"); return (v: string | number): v is string => { const
    r = xs[0]; try { if (r.length === 0) { } } catch { return false; } return typeof v ===
    "string"; }; }

//// STC0083: a guard given back that reads a key that a test told
export function mk(m: Record<string, string[]>): ((v: string | number) => v is string) {
  if (!("a" in m)) throw new Error("x"); return (v: string | number): v is string => { const r
    = m["a"]; try { if (r.length === 0) { } } catch { return false; } return typeof v ===
    "string"; }; }

//// STC0083: a guard and its list given back together
export function mk(): { m: string[][]; g: (v: string | number) => v is string } {
  const m = [["x"]]; const g = (v: string | number): v is string => { const r = m[0]; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }; return { m,
    g }; }

//// STC0083: a guard given back that calls a function that reads what a test told
export function mk(xs: string[][]): ((v: string | number) => v is string) {
  if (xs.length < 1) throw new Error("x"); const g = (): string[] => xs[0]; return (v: string |
    number): v is string => { const r = g(); try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }; }

//// ok: a function called by a callback where a test told
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 1) return typeof v === "string"; const g = (n: number): string[] => (n > 0 ?
    g(n - 1) : xs[0]); const ys = [1].map((n) => g(n)); for (const r of ys) { try { if
    (r.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// ok: a guard given back that alone has its list
export function mk(): ((v: string | number) => v is string) {
  const m = [["x"]]; return (v: string | number): v is string => { const r = m[0]; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }; }

//// ok: a function called where a test told
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 1) return typeof v === "string"; const g = (): number => { const r = xs[0];
    return r.length; }; try { if (g() < 0) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: a callback of an array where a test told
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 1) return typeof v === "string"; const ys = [1].map(() => xs[0]); for (const
    r of ys) { try { if (r.length === 0) { } } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: a member of every object that `in` tells
export function f(v: string | number, m: Record<string, string[]>): v is string {
  if ("constructor" in m) { const r = m["constructor"]; try { r.at(0); } catch { return false;
    } } return typeof v === "string"; }

//// STC0083: a member by a key that `in` tells
export function f(v: string | number, m: Record<string, string[]>, k: string): v is string {
  if (k in m) { try { if (m[k].length === 0) { } } catch { return false; } } return typeof v
    === "string"; }

//// ok: a member by a key that `Object.hasOwn` tells
export function f(v: string | number, m: Record<string, string[]>, k: string): v is string {
  if (Object.hasOwn(m, k)) { try { if (m[k].length === 0) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: in place, a mark of a member that a store may lack
export function f(v: string | number, o: { r: string[] }, q: { r: string[] }, xs: string[][]):
    v is string {
  q.r = xs[5]; try { if (o.r!.length === 0) { } } catch { return false; } return typeof v ===
    "string"; }
"#,
    );
}

/// A callback that a method of an array runs in place reads by an index as it was there (D-1565).
#[test]
fn a_callback_reads_by_an_index_as_where_it_is_run() {
    check(
        r#"
//// ok: a callback within a loop that reads by its index
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i < xs.length; i++) { const ys = [1].map(() => xs[i]); for (const r of ys) {
    try { if (r.length === 0) { } } catch { return false; } } } return typeof v === "string"; }

//// STC0083: a function within a loop that reads by its index past it
export function f(v: string | number, xs: string[][]): v is string {
  let i = 0; const g = (): string[] => xs[i]; while (i < xs.length) { i++; } const r = g(); try
    { if (r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a callback within a loop that reads past its index, stored
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i < xs.length; i++) { const ys = [1].map(() => xs[i + 1]); for (const r of
    ys) { try { if (r.length === 0) { } } catch { return false; } } } return typeof v ===
    "string"; }

//// STC0083: a callback that steps the index it reads by
export function f(v: string | number, xs: string[][]): v is string {
  let i = 0; if (i < xs.length) { const ys = [1, 2].map(() => { i++; return xs[i - 1]; }); for
    (const r of ys) { try { if (r.length === 0) { } } catch { return false; } } } return typeof
    v === "string"; }

//// STC0083: a callback of a method of the program that keeps it
class K { g: (() => string[])[] = []; map(h: () => string[]): void { this.g.push(h); } run():
    string[] { return this.g.length > 0 ? this.g[0]() : []; } }
export function f(v: string | number, xs: string[][], b: K): v is string {
  let i = 0; while (i < xs.length) { b.map(() => xs[i]); i++; } const r = b.run(); try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }
"#,
    );
}

/// The last of an array by a name, and a count of it by another (D-1565).
#[test]
fn the_last_by_a_name_is_told_by_the_count() {
    check(
        r#"
//// ok: a count by a name that is not none
export function f(v: string | number, xs: string[][]): v is string {
  const n = xs.length; if (n !== 0) { const r = xs[0]; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; } return typeof v === "string"; }

//// ok: a count by a name that is none leaves
export function f(v: string | number, xs: string[][]): v is string {
  const n = xs.length; if (n === 0) return typeof v === "string"; const r = xs[0]; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// ok: a count by a name alone
export function f(v: string | number, xs: string[][]): v is string {
  const n = xs.length; if (!n) return typeof v === "string"; const r = xs[0]; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// ok: a count by a name, by what is before the last of it
export function f(v: string | number, xs: string[][]): v is string {
  const n = xs.length; if (n === 0) return typeof v === "string"; const r = xs[n - 1]; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a count by a name that is not one
export function f(v: string | number, xs: string[][]): v is string {
  const n = xs.length; if (n !== 1) { const r = xs[0]; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; } return typeof v === "string"; }

//// STC0083: a count by a name, popped since
export function f(v: string | number, xs: string[][]): v is string {
  const n = xs.length; xs.pop(); if (n !== 0) { const r = xs[0]; try { if (r.length === 0) { }
    } catch { return false; } return typeof v === "string"; } return typeof v === "string"; }

//// ok: the last by a name, by the count
export function f(v: string | number, xs: string[][]): v is string {
  const last = xs.length - 1; if (xs.length > 0) { const r = xs[last]; try { if (r.length ===
    0) { } } catch { return false; } return typeof v === "string"; } return typeof v ===
    "string"; }

//// ok: the last by a name that is given again, by the count
export function f(v: string | number, xs: string[][]): v is string {
  let last = 0; last = xs.length - 1; if (xs.length < 1) return typeof v === "string"; const r
    = xs[last]; try { if (r.length === 0) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: the last but one by a name, by the count
export function f(v: string | number, xs: string[][]): v is string {
  const last = xs.length - 2; if (xs.length > 0) { const r = xs[last]; try { if (r.length ===
    0) { } } catch { return false; } return typeof v === "string"; } return typeof v ===
    "string"; }

//// STC0083: the last by a name, by the count past a push
export function f(v: string | number, xs: string[][]): v is string {
  const last = xs.length - 1; xs.push(["y"]); if (xs.length > 0) { const r = xs[last]; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }
    return typeof v === "string"; }

//// STC0083: the last by a name, by the count past a push of a function
function add(xs: string[][]): void { xs.push(["y"]); }
export function f(v: string | number, xs: string[][]): v is string {
  const last = xs.length - 1; add(xs); if (xs.length > 0) { const r = xs[last]; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }
    return typeof v === "string"; }

//// STC0083: the last by a name, by the count past an element set
export function f(v: string | number, xs: string[][]): v is string {
  const last = xs.length - 1; xs[0] = ["y"]; if (xs.length > 0) { const r = xs[last]; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }
    return typeof v === "string"; }

//// STC0083: the last by a name, popped past the count
export function f(v: string | number, xs: string[][]): v is string {
  const last = xs.length - 1; if (xs.length > 0) { xs.pop(); const r = xs[last]; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }
    return typeof v === "string"; }

//// STC0083: the last by a name of an own list, by the count past a push
export function f(v: string | number, xs: string[][]): v is string {
  const ys: string[][] = []; const last = ys.length - 1; ys.push(["y"]); if (ys.length > 0) {
    const r = ys[last]; try { if (r.length === 0) { } } catch { return false; } return typeof v
    === "string"; } return typeof v === "string"; }

//// ok: the last by a name, by the count, sorted since
export function f(v: string | number, xs: string[][]): v is string {
  const last = xs.length - 1; xs.sort(); if (xs.length > 0) { const r = xs[last]; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }
    return typeof v === "string"; }

//// ok: the last by a name, by the count, set since
export function f(v: string | number, xs: string[][]): v is string {
  const last = xs.length - 1; if (xs.length > 0) { const r = xs[last]; xs[last + 1] = ["y"];
    try { if (r.length === 0) { } } catch { return false; } return typeof v === "string"; }
    return typeof v === "string"; }

//// STC0083: the last by a name of an own list, by the count past an element set
export function f(v: string | number, xs: string[][]): v is string {
  const ys: string[][] = []; const last = ys.length - 1; ys[0] = ["y"]; if (ys.length > 0) {
    const r = ys[last]; try { if (r.length === 0) { } } catch { return false; } return typeof v
    === "string"; } return typeof v === "string"; }

//// ok: the last by a count by a name
export function f(v: string | number, xs: string[][]): v is string {
  const n = xs.length; const last = n - 1; if (n > 0) { const r = xs[last]; try { if (r.length
    === 0) { } } catch { return false; } return typeof v === "string"; } return typeof v ===
    "string"; }

//// ok: the last by a count by a name that is none leaves
export function f(v: string | number, xs: string[][]): v is string {
  const n = xs.length; const last = n - 1; if (n === 0) return typeof v === "string"; const r =
    xs[last]; try { if (r.length === 0) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: the last, by a count by a name that is taken after it
export function f(v: string | number, xs: string[][]): v is string {
  const last = xs.length - 1; const n = xs.length; if (n < 1) return typeof v === "string";
    const r = xs[last]; try { if (r.length === 0) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: the last but one by a count by a name
export function f(v: string | number, xs: string[][]): v is string {
  const n = xs.length; const last = n - 2; if (n > 0) { const r = xs[last]; try { if (r.length
    === 0) { } } catch { return false; } return typeof v === "string"; } return typeof v ===
    "string"; }

//// STC0083: the last, by a count by a name that is taken past a push
export function f(v: string | number, xs: string[][]): v is string {
  const last = xs.length - 1; xs.push(["y"]); const n = xs.length; if (n > 0) { const r =
    xs[last]; try { if (r.length === 0) { } } catch { return false; } return typeof v ===
    "string"; } return typeof v === "string"; }

//// STC0083: the last by a count by a name, popped since
export function f(v: string | number, xs: string[][]): v is string {
  const n = xs.length; const last = n - 1; xs.pop(); if (n > 0) { const r = xs[last]; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }
    return typeof v === "string"; }
"#,
    );
}

/// A pattern stores what it is given, where that is told, and names what a type does (D-1566).
#[test]
fn a_pattern_stores_what_it_is_given() {
    check(
        r#"
//// ok: two elements changed for each other by a pattern
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length > 1) { [xs[0], xs[1]] = [xs[1], xs[0]]; const r = xs[0]; try { if (r.length ===
    0) { } } catch { return false; } return typeof v === "string"; } return typeof v ===
    "string"; }

//// STC0083: a missing one put by a pattern of elements
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length > 0) { [xs[0], xs[1]] = [xs[1], xs[0]]; const r = xs[0]; try { if (r.length ===
    0) { } } catch { return false; } return typeof v === "string"; } return typeof v ===
    "string"; }

//// ok: numbers put by a pattern, stored
export function f(v: string | number, xs: string[][], p: number[]): v is string {
  [p[0], p[1]] = [1, 2]; for (const r of xs) { try { if (r.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: a member put by a pattern of a member
export function f(v: string | number, o: { r: string[] }, q: { r: string[] }): v is string {
  ({ r: o.r } = q); const r = o.r; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a missing one put by a pattern of a member
export function f(v: string | number, o: { r: string[] }, q: { r: string[] }, xs: string[][]):
    v is string {
  q.r = xs[5]; ({ r: o.r } = q); const r = o.r; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: what a pattern of a parameter names, stored
export function f(v: string | number, { r: q }: { r: string[] }, o: { r: string[] }): v is
    string {
  o.r = q; const r = o.r; try { if (r.length === 0) { } } catch { return false; } return typeof
    v === "string"; }

//// ok: what a pattern within a pattern names, stored
export function f(v: string | number, w: { a: { r: string[] } }, o: { r: string[] }): v is
    string {
  const { a: { r: q } } = w; o.r = q; const r = o.r; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: what a pattern of a loop names, stored
export function f(v: string | number, ws: { r: string[] }[], o: { r: string[] }): v is string {
  for (const { r } of ws) { o.r = r; } const r = o.r; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a missing one that a pattern of a loop names, stored
export function f(v: string | number, xs: string[][], o: { r: string[] }): v is string {
  for (const { r } of [{ r: xs[5] }]) { o.r = r; } const r = o.r; try { if (r.length === 0) { }
    } catch { return false; } return typeof v === "string"; }

//// ok: what a pattern of a callback names, stored
export function f(v: string | number, ws: { r: string[] }[], o: { r: string[] }): v is string {
  ws.forEach(({ r }) => { o.r = r; }); const r = o.r; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }
"#,
    );
}

/// [`a_pattern_stores_what_it_is_given`], of entries, a `Map`, a text, and of what the caller of the
/// guard gives.
#[test]
fn a_pattern_of_a_loop_or_a_function_of_the_caller_gives_what_its_type_says() {
    check(
        r#"
//// ok: what a pattern of a Map names, stored
export function f(v: string | number, ws: Map<string, string[]>, o: { r: string[] }): v is
    string {
  for (const [k, r] of ws) { if (k !== "") o.r = r; } const r = o.r; try { if (r.length === 0)
    { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a missing one set in a Map, by a pattern
export function f(v: string | number, xs: string[][]): v is string {
  const m = new Map<string, string[]>(); m.set("a", xs[5]); for (const [k, r] of m) { if (k ===
    "") continue; try { if (r.length === 0) { } } catch { return false; } } return typeof v ===
    "string"; }

//// ok: the first part of a text by a pattern, stored
export function f(v: string | number, s: string): v is string {
  const [a] = s.split(","); const o = { r: a }; const r = o.r; try { if (r.length === 0) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: the second part of a text by a pattern, that may be missing
export function f(v: string | number, s: string): v is string {
  const [, a] = s.split(","); const o = { r: a }; const r = o.r; try { if (r.length === 0) { }
    } catch { return false; } return typeof v === "string"; }

//// ok: what a function of the caller gives, stored
export function f(v: string | number, o: { r: string[] }, h: () => string[]): v is string {
  o.r = h(); const r = o.r; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: what a method of the caller gives, stored
export function f(v: string | number, h: { g(): string[] }): v is string {
  const ys = [h.g()]; for (const r of ys) { try { if (r.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a missing one by a function given to a function
function put(o: { r: string[] }, h: () => string[]): void { o.r = h(); }
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string {
  put(o, () => xs[5]); const r = o.r; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a missing one by a method of the program
class C { xs: string[][] = []; g(): string[] { return this.xs[5]; } }
export function f(v: string | number, h: C): v is string {
  const ys = [h.g()]; for (const r of ys) { try { if (r.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }
"#,
    );
}

/// A missing value that a constructor, a setter, a rest or a spread stores (D-1566).
#[test]
fn a_missing_value_is_followed_through_a_class() {
    check(
        r#"
//// STC0083: a missing one by a parameter that is a member
class C { constructor(public r: string[]) { } }
export function f(v: string | number, xs: string[][]): v is string {
  const c = new C(xs[5]); const r = c.r; try { if (r.length === 0) { } } catch { return false;
    } return typeof v === "string"; }

//// ok: one that is there stored by a parameter that is a member
class C { constructor(public r: string[]) { } }
export function f(v: string | number, xs: string[][]): v is string {
  const c = new C(["a"]); const r = c.r; try { if (r.length === 0) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: a missing one by the constructor of a base class
class B { r: string[]; constructor(r: string[]) { this.r = r; } }
class C extends B { }
export function f(v: string | number, xs: string[][]): v is string {
  const c = new C(xs[5]); const r = c.r; try { if (r.length === 0) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: a missing one by `super`, of a class
class B { r: string[]; constructor(r: string[]) { this.r = r; } }
class C extends B { constructor(q: string[]) { super(q); } }
export function f(v: string | number, xs: string[][]): v is string {
  const c = new C(xs[5]); const r = c.r; try { if (r.length === 0) { } } catch { return false;
    } return typeof v === "string"; }

//// ok: one that is there stored by `super`
class B { r: string[]; constructor(r: string[]) { this.r = r; } }
class C extends B { constructor(q: string[]) { super(q); } }
export function f(v: string | number, xs: string[][]): v is string {
  const c = new C(["a"]); const r = c.r; try { if (r.length === 0) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: a missing one by a setter of a class
class C { q: string[] = []; set r(x: string[]) { this.q = x; } }
export function f(v: string | number, xs: string[][]): v is string {
  const c = new C(); c.r = xs[5]; const r = c.q; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a missing one by the rest of a function
function first(...rs: string[][]): string[] { for (const r of rs) { return r; } return []; }
export function f(v: string | number, xs: string[][]): v is string {
  const r = first(xs[5]); try { if (r.length === 0) { } } catch { return false; } return typeof
    v === "string"; }

//// STC0083: a missing one by a spread given to a function
function put(o: { r: string[] }, x: string[]): void { o.r = x; }
export function f(v: string | number, xs: string[][], o: { r: string[] }): v is string {
  const a: [{ r: string[] }, string[]] = [o, xs[5]]; put(...a); const r = o.r; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }
"#,
    );
}

/// A missing value that a `Set`, a copy, `reduce` or `Object.fromEntries` holds (D-1566).
#[test]
fn a_missing_value_is_followed_through_a_set_or_a_copy() {
    check(
        r#"
//// STC0083: a missing one by a spread that a push adds
export function f(v: string | number, xs: string[][]): v is string {
  const ys: string[][] = []; ys.push(...[xs[5]]); for (const r of ys) { try { if (r.length ===
    0) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a missing one by a method of an interface
interface P { r: string[]; put(x: string[]): void }
class C implements P { r: string[] = []; put(x: string[]): void { this.r = x; } }
export function f(v: string | number, xs: string[][], c: P): v is string {
  c.put(xs[5]); const r = c.r; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a missing one added to a Set, looped over
export function f(v: string | number, xs: string[][]): v is string {
  const s = new Set<string[]>(); s.add(xs[5]); for (const r of s) { try { if (r.length === 0) {
    } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a missing one that a copy is given
export function f(v: string | number, xs: string[][]): v is string {
  const ys = xs.toSpliced(0, 0, xs[5]); for (const r of ys) { try { if (r.length === 0) { } }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: a missing one that `reduce` starts from, by a callback
export function f(v: string | number, xs: string[][]): v is string {
  const r = xs.reduce((a, b) => (a.length > b.length ? a : b), xs[5]); try { if (r.length ===
    0) { } } catch { return false; } return typeof v === "string"; }

//// ok: one that is there that `reduce` starts from, stored
export function f(v: string | number, xs: string[][]): v is string {
  const r = xs.reduce((a, b) => (a.length > b.length ? a : b), ["a"]); try { if (r.length ===
    0) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a missing one by `Object.fromEntries`, of a copy
export function f(v: string | number, xs: string[][]): v is string {
  const m: Record<string, string[]> = Object.fromEntries([["a", xs[5]]]); if ("a" in m) { const
    r = m["a"]; try { if (r.length === 0) { } } catch { return false; } return typeof v ===
    "string"; } return typeof v === "string"; }

//// STC0083: a missing one in an array of a wider type, in place
export function f(v: string | number, xs: string[][], ys: (string[] | undefined)[]): v is
    string {
  if (xs.length > 0) { ys[0] = undefined; try { if (xs[0].length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// ok: one that may be missing stored in an array of another type, in place
export function f(v: string | number, xs: string[][], ys: (number | undefined)[]): v is string {
  if (xs.length > 0) { ys[0] = undefined; try { if (xs[0].length === 0) { } } catch {
    return false; } } return typeof v === "string"; }
"#,
    );
}

/// What a getter, a wider name, a copy, a spread, a hole, a mark or a module may leave missing
/// is not told to be there where a pattern names it (D-1567).
#[test]
fn what_is_not_followed_is_not_told_by_a_pattern() {
    check(
        r#"
//// STC0083: a member that a getter gives, by a pattern
class Q { ys: string[][] = []; get r(): string[] { return this.ys[0]; } }
export function f(v: string | number, q: Q): v is string {
  const { r } = q; try { if (r.length === 0) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: a member by a pattern, of a program that has no getter of its name
export class Q { get s(): string[] { return []; } }
export function f(v: string | number, q: { r: string[] }): v is string {
  const { r } = q; try { if (r.length === 0) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a member that a getter gives, by a pattern of a loop
class Q { ys: string[][] = []; get r(): string[] { return this.ys[0]; } }
export function f(v: string | number, qs: Q[]): v is string {
  for (const { r } of qs) { try { if (r.length === 0) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: a member by a pattern, that a wider name lacks
export function f(v: string | number, o: { r: string[] }, p: { r?: string[] }): v is string {
  p.r = undefined; const { r } = o; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a member by a pattern, that a name of another type lacks
export function f(v: string | number, o: { r: string[] }, p: { r?: number }): v is string {
  p.r = undefined; const { r } = o; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a member by a pattern, that a copy may lack
export function f(v: string | number, o: { r: string[] }, p: { r?: string[] }): v is string {
  Object.assign(o, p); const { r } = o; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a member by a pattern, that a spread may lack
export function f(v: string | number, p: { r?: string[] }): v is string {
  const o: { r: string[] } = { r: [], ...p }; const { r } = o; try { if (r.length === 0) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: a member by a pattern, that a spread gives
export function f(v: string | number, p: { r: string[] }): v is string {
  const o: { r: string[] } = { ...p }; const { r } = o; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a member by a pattern, of what a module declares
const o: { r: string[] } = { r: [] };
function put(x: string[]): void { o.r = x; }
export function f(v: string | number, xs: string[][]): v is string {
  put(xs[5]); const { r } = o; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a member by a pattern, that a mark stores
export function f(v: string | number, xs: string[][]): v is string {
  const o = { r: xs.pop()! }; const { r } = o; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }
"#,
    );
}

/// [`what_is_not_followed_is_not_told_by_a_pattern`], of a `Map`, a parameter that is a member, a
/// tuple, a guard that calls itself, and in place.
#[test]
fn what_a_guard_or_a_name_of_another_type_gives_is_not_told() {
    check(
        r#"
//// STC0083: a key of a Map by a pattern, that is missing
export function f(v: string | number, ys: string[]): v is string {
  const m = new Map<string, string>(); m.set(ys[5], "a"); for (const [r, k] of m) { if (k ===
    "") continue; try { if (r.length === 0) { } } catch { return false; } } return typeof v ===
    "string"; }

//// ok: a key of a Map by a pattern, that is there
export function f(v: string | number, ys: string[]): v is string {
  const m = new Map<string, string>(); m.set("b", "a"); for (const [r, k] of m) { if (k === "")
    continue; try { if (r.length === 0) { } } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: a missing one that a member of the parameters has by default
class P { constructor(xs: string[][], public r: string[] = xs[5]) { } }
export function f(v: string | number, xs: string[][]): v is string {
  const q = new P(xs); const { r } = q; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a missing one that a member of the parameters has by default, by its name
class P { constructor(xs: string[][], public r: string[] = xs[5]) { } }
export function f(v: string | number, xs: string[][]): v is string {
  const q = new P(xs); const r = q.r; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: one that is there that a member of the parameters has by default
class P { constructor(xs: string[][], public r: string[] = xs[5] ?? []) { } }
export function f(v: string | number, xs: string[][]): v is string {
  const q = new P(xs); const r = q.r; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a missing one of a guard that calls itself, by a pattern
export function f(v: string | number, o: { r: string[] }, xs: string[][], n: number): v is
    string {
  if (n > 0) return f(v, { r: xs[5] }, xs, n - 1); const { r } = o; try { if (r.length === 0) {
    } } catch { return false; } return typeof v === "string"; }

//// ok: one of a guard that calls itself with it, by a pattern
export function f(v: string | number, o: { r: string[] }, n: number): v is string {
  if (n > 0) return f(v, o, n - 1); const { r } = o; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: what a function gives that the guard gives itself
export function f(v: string | number, h: () => string[], xs: string[][], n: number): v is
    string {
  if (n > 0) return f(v, () => xs[5], xs, n - 1); const r = h(); try { if (r.length === 0) { }
    } catch { return false; } return typeof v === "string"; }

//// ok: what a function of the caller gives, of a guard that calls itself with it
export function f(v: string | number, h: () => string[], n: number): v is string {
  if (n > 0) return f(v, h, n - 1); const r = h(); try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a part of a tuple by a pattern, shortened by another name
export function f(v: string | number, p: [string[]], q: string[][]): v is string {
  q.pop(); const [r] = p; try { if (r.length === 0) { } } catch { return false; } return typeof
    v === "string"; }

//// ok: a part of a tuple by a pattern, past a number that is popped
export function f(v: string | number, p: [string[]], q: number[]): v is string {
  q.length; const [r] = p; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: in place, a member of an element past a conversion that takes it
class Z { constructor(private xs: { r: string[] }[]) { } toString(): string { this.xs.pop();
    return "z"; } }
export function f(v: string | number, o: { n: string }, xs: { r: string[] }[], w: Z): v is
    string {
  if (xs.length < 1) return typeof v === "string"; o.n = `${w}`; try { if (xs[0].r.length ===
    0) { } } catch { return false; } return typeof v === "string"; }

//// ok: in place, a member of an element past a write
export function f(v: string | number, o: { n: string }, xs: { r: string[] }[]): v is string {
  if (xs.length < 1) return typeof v === "string"; o.n = "a"; try { if (xs[0].r.length === 0) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: in place, a member of an element that a wider name lacks
export function f(v: string | number, o: { n: string }, xs: { r: string[] }[], p: { r?:
    string[] }): v is string {
  if (xs.length < 1) return typeof v === "string"; p.r = undefined; try { if (xs[0].r.length
    === 0) { } } catch { return false; } return typeof v === "string"; }
"#,
    );
}

/// What a call runs that is not told may store what is missing where a pattern reads (D-1567).
#[test]
fn a_call_that_does_not_tell_what_it_runs_leaves_a_pattern_untold() {
    check(
        r#"
//// STC0083: a member by a pattern, past a method of an object
const H = { put(o: { r: string[] }, x: string[]): void { o.r = x; } };
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string {
  H.put(o, xs[5]); const { r } = o; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a member by a pattern, past a function of an array
const hs = [(o: { r: string[] }, x: string[]): void => { o.r = x; }];
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string {
  hs[0](o, xs[5]); const { r } = o; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a member by a pattern, past a member of a class that holds a function
class K { put = (o: { r: string[] }, x: string[]): void => { o.r = x; }; }
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string {
  new K().put(o, xs[5]); const { r } = o; try { if (r.length === 0) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: a member by a pattern, past a function that a function gives
function mk(): (o: { r: string[] }, x: string[]) => void {
  return (o, x) => { o.r = x; };
}
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string {
  mk()(o, xs[5]); const { r } = o; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a member by a pattern, past one that is given to a function
type P = (o: { r: string[] }, x: string[]) => void;
function go(h: P, o: { r: string[] }, x: string[]): void { h(o, x); }
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string {
  go((o: { r: string[] }, x: string[]): void => { o.r = x; }, o, xs[5]); const { r } = o; try {
    if (r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a member by a pattern, past a callback of an object
const H = { put(o: { r: string[] }): void { o.r = [["a"]][4]; } };
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string {
  [o].forEach(H.put); const { r } = o; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a member by a pattern, past a function that is told
function put(o: { r: string[] }, x: string[]): void { o.r = x; }
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string {
  put(o, xs[5] ?? []); const { r } = o; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a member by a pattern, past a method that is told
class K { put(o: { r: string[] }, x: string[]): void { o.r = x; } }
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string {
  new K().put(o, xs[5] ?? []); const { r } = o; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: a member by a pattern, past what the prelude declares
export function f(v: string | number, o: { r: string[] }, xs: string[][]): v is string {
  const n = Math.max(xs.length, Number("1")) + new Set(["a"]).size + [1].map((x) => x +
    1).length; if (n < 0) return typeof v === "string"; const { r } = o; try { if (r.length ===
    0) { } } catch { return false; } return typeof v === "string"; }
"#,
    );
}

/// What a module, `this` or the function around the guard holds may be missing, by whoever stored
/// it (D-1567).
#[test]
fn what_is_read_from_outside_of_the_guard_leaves_a_pattern_untold() {
    check(
        r#"
//// STC0083: one that a module holds, stored and read by a pattern
const m: { r: string[] } = { r: [] };
export function put(x: string[]): void { m.r = x; }
export function f(v: string | number, n: number): v is string {
  const o = { r: m.r }; const { r } = o; try { if (r.length === 0) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: one that a module holds, given by a function and read by a pattern
const m: { r: string[] } = { r: [] };
export function put(x: string[]): void { m.r = x; }
function get(): string[] { return m.r; }
export function f(v: string | number, n: number): v is string {
  const o = { r: get() }; const { r } = o; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: one that a class holds, stored and read by a pattern
class K { static r: string[] = []; static put(x: string[]): void { K.r = x; } }
export function f(v: string | number, n: number): v is string {
  const o = { r: K.r }; const { r } = o; try { if (r.length === 0) { } } catch { return false;
    } return typeof v === "string"; }

//// ok: one read by a pattern, by a number of a module
const N = 3;
export function f(v: string | number, o: { r: string[] }, n: number): v is string {
  if (n > N) return typeof v === "string"; const { r } = o; try { if (r.length === 0) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: one of a class that is made there, read by a pattern
class B { r: string[]; constructor(r: string[]) { this.r = r; } }
export function f(v: string | number, xs: string[][]): v is string {
  const o = new B(["a"]); const { r } = o; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: one of `this`, stored and read by a pattern
class K {
  r: string[] = [];
  put(x: string[]): void { this.r = x; }
  f(v: string | number): v is string {
    const o = { r: this.r }; const { r } = o; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; } }

//// STC0083: a member by a pattern, of a guard of an object that calls itself
const T = { f(v: string | number, o: { r: string[] }, xs: string[][], n: number): v is string {
  if (n > 0) return T.f(v, { r: xs[5] }, xs, n - 1);
  const { r } = o; try { if (r.length === 0) { } } catch { return false; } return typeof v ===
    "string"; } };

//// STC0083: one that the function around a guard is given, by a pattern
export function mk(o: { r: string[] }): (v: string | number) => v is string {
  return (v): v is string => { const { r } = o; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }; }

//// STC0083: one that the function around a guard takes apart, stored
export function mk({ r: q }: { r: string[] }): (v: string | number) => v is string {
  return (v): v is string => { const o = { r: q }; const { r } = o; try { if (r.length === 0) {
    } } catch { return false; } return typeof v === "string"; }; }

//// STC0083: the second of two guards of a function that gives itself a missing one
export function mk(xs: string[][]): [(v: string | number, o: { r: string[] }) => boolean, (v:
    string | number, o: { r: string[] }, n: number) => boolean] {
  const f = (v: string | number, o: { r: string[] }): v is string => { const { r } = o; try {
    if (r.length === 0) { } } catch { return false; } return typeof v === "string"; };
  const g = (v: string | number, o: { r: string[] }, n: number): v is string => {
    if (n > 0) return g(v, { r: xs[5] }, n - 1);
    const { r } = o; try { if (r.length === 0) { } } catch { return false; } return typeof v
    === "string"; };
  return [f, g]; }

//// ok: a member by a pattern, of a guard of an object
export const T = { f(v: string | number, o: { r: string[] }): v is string {
  const { r } = o; try { if (r.length === 0) { } } catch { return false; } return typeof v ===
    "string"; } };
"#,
    );
}

/// What a name of a wider type deletes, or puts in the place of an object, may lack the member that is
/// read by a pattern or in place (D-1567).
#[test]
fn an_object_that_a_wider_type_gives_is_not_told() {
    check(
        r#"
//// STC0083: a member by a pattern, that a wider name deletes
export function f(v: string | number, o: { r: string[] }): v is string { const p = o as { r?:
    string[] }; delete p.r; const { r } = o; try { if (r.length === 0) { } } catch {
    return false; }  return typeof v === "string"; }

//// STC0083: a member by a pattern, that a cast deletes
export function f(v: string | number, o: { r: string[] }): v is string { delete (o as { r?:
    string[] }).r; const { r } = o; try { if (r.length === 0) { } } catch { return false; } 
    return typeof v === "string"; }

//// STC0083: a member by a pattern, that a function deletes
function drop(p: { r?: string[] }): void { delete p.r; }
export function f(v: string | number, o: { r: string[] }): v is string { drop(o as { r?:
    string[] }); const { r } = o; try { if (r.length === 0) { } } catch { return false; } 
    return typeof v === "string"; }

//// STC0083: in place, a member of a member that a wider name deletes
export function f(v: string | number, o: { w: { r: string[] } }): v is string { const p =
    o.w as { r?: string[] }; delete p.r; try { if (o.w.r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a member by a pattern of a loop, of an array that a wider name adds an empty object to
export function f(v: string | number, os: { r: string[] }[]): v is string { const ps = os as {
    r?: string[] }[]; ps.push({}); for (const { r } of os) { try { if (r.length === 0) { } }
    catch { return false; }  } return typeof v === "string"; }

//// STC0083: in place, a member of an element that a wider name gives an empty object
export function f(v: string | number, os: { r: string[] }[]): v is string { if (os.length < 1)
    return typeof v === "string"; const ps = os as { r?: string[] }[]; ps[0] = {}; try { if
    (os[0].r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: in place, a member of a member that a wider name gives an empty object
export function f(v: string | number, o: { w: { r: string[] } }): v is string { const p = o as
    { w: { r?: string[] } }; p.w = {}; try { if (o.w.r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a member by a pattern within one, that a wider name gives an empty object
export function f(v: string | number, o: { w: { r: string[] } }): v is string { const p = o as
    { w: { r?: string[] } }; p.w = {}; const { w: { r } } = o; try { if (r.length === 0) { } }
    catch { return false; }  return typeof v === "string"; }

//// STC0083: a member by a pattern, that a wider name gives an object that holds an empty one
export function f(v: string | number, o: { a: { w: { r: string[] } } }): v is string { const p
    = o as { a: { w: { r?: string[] } } }; const y = { w: {} }; p.a = y; const w = o.a.w; const
    { r } = w; try { if (r.length === 0) { } } catch { return false; }  return typeof v ===
    "string"; }

//// STC0083: a member by a pattern of a `Map`, that a wider name gives an empty object
export function f(v: string | number, o: Map<string, { r: string[] }>): v is string { const p =
    o as Map<string, { r?: string[] }>; p.set("a", {}); for (const [k, { r }] of o) { if (k ===
    "") break; try { if (r.length === 0) { } } catch { return false; }  } return typeof v ===
    "string"; }

//// ok: a member by a pattern, that is given one of its type
export function f(v: string | number, o: { w: { r: string[] } }): v is string { o.w = { r:
    ["a"] }; const { r } = o.w; try { if (r.length === 0) { } } catch { return false; } 
    return typeof v === "string"; }

//// ok: a member by a pattern of a loop, of an array that one of its type is added to
export function f(v: string | number, os: { r: string[] }[]): v is string { os.push({ r: [] });
    for (const { r } of os) { try { if (r.length === 0) { } } catch { return false; }  }
    return typeof v === "string"; }

//// ok: a member by a pattern, past a write to an object of another type
export function f(v: string | number, o: { w: { r: string[] } }, q: { s: number; t?: string }):
    v is string { q.s = 1; q.t = "a"; const { r } = o.w; try { if (r.length === 0) { } } catch
    { return false; }  return typeof v === "string"; }

//// ok: in place, a member of an element that is given one of its type
export function f(v: string | number, os: { r: string[] }[]): v is string { if (os.length < 1)
    return typeof v === "string"; os[0] = { r: [] }; try { if (os[0].r.length === 0) { } }
    catch { return false; } return typeof v === "string"; }
"#,
    );
}

/// A guard that writes nothing, and what it runs, reads in place what its caller gives.
#[test]
fn a_guard_that_writes_nothing_reads_in_place_as_before() {
    check(
        r#"
//// ok: in place, past a function that writes nothing, beside a `toString`
class T { toString(): string { return ""; } }
function ok(x: unknown): boolean { return x !== null; }
export function f(v: string | number, xs: string[][]): v is string { const n = ok(v); for (let
    i = 0; i < xs.length; i++) { try { if (xs[i].length === 0) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: in place, past a function that reads what a module holds
const NAMES: string[] = ["a"];
function ok(x: unknown): boolean { return NAMES.length > 0; }
export function f(v: string | number, xs: string[][]): v is string { const n = ok(v); for (let
    i = 0; i < xs.length; i++) { try { if (xs[i].length === 0) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: in place, given to a function that writes nothing
class T { toString(): string { return ""; } }
function size(x: string[]): number { return x.length; }
export function f(v: string | number, xs: string[][]): v is string { for (let i = 0; i <
    xs.length; i++) { try { if (size(xs[i]) === 0) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: in place, of a guard that gives itself a part
export function f(v: string | number, xs: string[][]): v is string { if (xs.length > 1)
    return f(v, xs.slice(1)); for (let i = 0; i < xs.length; i++) { try { if (xs[i].length ===
    0) { } } catch { return false; } } return typeof v === "string"; }

//// ok: in place, past a method of `this` that writes nothing
class K { n = 1; size(): number { return this.n; } f(v: string | number, xs: string[][]): v is
    string { const n = this.size(); for (let i = 0; i < xs.length; i++) { try { if
    (xs[i].length === 0) { } } catch { return false; } } return typeof v === "string"; } }
"#,
    );
}

/// A write to an array of another type, or one that no way from the count to the read passes, tells
/// nothing of the last (D-1565).
#[test]
fn the_last_by_a_count_is_told_past_a_write_to_another_array() {
    check(
        r#"
//// ok: the last by a count, past an addition to an element of another array
export function f(v: string | number, xs: string[][], c: number[]): v is string { const n =
    xs.length; c[0] += 1; if (xs.length > 0) { const r = xs[n - 1]; try { if (r.length === 0) {
    } } catch { return false; }  } return typeof v === "string"; }

//// ok: the last by a count, past a change of two elements of another array
export function f(v: string | number, xs: string[][], c: number[]): v is string { const n =
    xs.length; [c[0], c[1]] = [c[1], c[0]]; if (xs.length > 0) { const r = xs[n - 1]; try { if
    (r.length === 0) { } } catch { return false; }  } return typeof v === "string"; }

//// ok: the last by a count, past a push to another array in a `finally`
export function f(v: string | number, xs: string[][], c: number[]): v is string { const n =
    xs.length; try { c.length; } finally { c.push(1); } if (xs.length > 0) { const r = xs[n -
    1]; try { if (r.length === 0) { } } catch { return false; }  } return typeof v ===
    "string"; }

//// ok: the last by a count, past a function that adds to another array
function bump(c: number[]): void { c.push(1); }
export function f(v: string | number, xs: string[][], c: number[]): v is string { const n =
    xs.length; bump(c); if (xs.length > 0) { const r = xs[n - 1]; try { if (r.length === 0) { }
    } catch { return false; }  } return typeof v === "string"; }

//// ok: the last by a count, past `&&=`
export function f(v: string | number, xs: string[][], c: number[]): v is string { const n =
    xs.length; xs[0] &&= ["a"]; if (xs.length > 0) { const r = xs[n - 1]; try { if (r.length
    === 0) { } } catch { return false; }  } return typeof v === "string"; }

//// ok: the last by a name, taken past `??=`
export function f(v: string | number, xs: string[][]): v is string { xs[0] ??= ["a"]; const
    last = xs.length - 1; if (xs.length < 1) return typeof v === "string"; const r = xs[last];
    try { if (r.length === 0) { } } catch { return false; }  return typeof v === "string"; }

//// ok: the last by a name, changed for the first since
export function f(v: string | number, xs: string[][]): v is string { const last = xs.length -
    1; if (xs.length < 1) return typeof v === "string"; const r = xs[last]; [xs[0], xs[last]] =
    [xs[last], xs[0]]; try { if (r.length === 0) { } } catch { return false; }  return typeof v
    === "string"; }

//// STC0083: the last by a name, by the count past `??=` of a computed element
export function f(v: string | number, xs: string[][], k: number): v is string { const last =
    xs.length - 1; xs[k + 1] ??= ["a"]; if (xs.length < 1) return typeof v === "string"; const
    r = xs[last]; try { if (r.length === 0) { } } catch { return false; }  return typeof v ===
    "string"; }

//// STC0083: the last by a name, by the count past `??=` of an array of `unknown`
export function f(v: string | number, xs: string[][], ys: unknown[]): v is string { const last
    = xs.length - 1; ys[0] ??= ["a"]; if (xs.length < 1) return typeof v === "string"; const r
    = xs[last]; try { if (r.length === 0) { } } catch { return false; }  return typeof v ===
    "string"; }

//// STC0083: the last by a name, by the count past a pattern of a member
export function f(v: string | number, xs: string[][]): v is string { const last = xs.length -
    1; ({ a: xs[0] } = { a: ["a"] }); if (xs.length < 1) return typeof v === "string"; const r
    = xs[last]; try { if (r.length === 0) { } } catch { return false; }  return typeof v ===
    "string"; }

//// STC0083: the last by a name, by the count in a loop that adds past the read
export function f(v: string | number, xs: string[][]): v is string { const last = xs.length -
    1; for (let i = 0; i < 2; i++) { if (xs.length > 0) { const r = xs[last]; try { if
    (r.length === 0) { } } catch { return false; }  } xs[0] ??= ["a"]; } return typeof v ===
    "string"; }
"#,
    );
}

/// What is given past a callback is run before it (D-1565).
#[test]
fn what_is_given_past_a_callback_may_step_its_index() {
    check(
        r#"
//// ok: a callback with a `Map` given past it
export function f(v: string | number, xs: string[][]): v is string { const o: { r: string[] } =
    { r: [] }; if (xs.length > 0) { [1].reduce((a, b) => { o.r = xs[0]; return a; }, new
    Map<string, number>()); } const r = o.r; try { if (r.length === 0) { } } catch {
    return false; }  return typeof v === "string"; }

//// ok: a callback with a call given past it that writes nothing
const id = (x: number): number => x;
export function f(v: string | number, xs: string[][]): v is string { const o: { r: string[] } =
    { r: [] }; if (xs.length > 0) { [1].reduce((a, b) => { o.r = xs[0]; return a; }, id(1)); }
    const r = o.r; try { if (r.length === 0) { } } catch { return false; }  return typeof v ===
    "string"; }

//// ok: a callback by an index with a `Map` given past it
export function f(v: string | number, xs: string[][]): v is string { const o: string[][] = [];
    for (let i = 0; i < xs.length; i++) { [1].reduce((a, b) => { o.push(xs[i]); return a; },
    new Map<string, number>()); } for (const r of o) { try { if (r.length === 0) { } } catch {
    return false; }  } return typeof v === "string"; }

//// STC0083: a callback whose index a function given past it steps
export function f(v: string | number, xs: string[][]): v is string { const o: string[][] = [];
    let i = 0; const bump = (): number => ++i; for (; i < xs.length; i++) { [1].reduce((a,
    b) => { o.push(xs[i]); return a; }, bump()); } for (const r of o) { try { if (r.length ===
    0) { } } catch { return false; }  } return typeof v === "string"; }

//// STC0083: a callback whose index a call that is not told may step
export function f(v: string | number, xs: string[][]): v is string { const o: string[][] = [];
    let i = 0; const hs = [(): number => ++i]; for (; i < xs.length; i++) { [1].reduce((a,
    b) => { o.push(xs[i]); return a; }, hs[0]()); } for (const r of o) { try { if (r.length ===
    0) { } } catch { return false; }  } return typeof v === "string"; }
"#,
    );
}

/// A function that is called where it is written reads what was so there, and what it is given may
/// change it (D-1565).
#[test]
fn a_function_called_in_place_reads_as_where_it_is_called() {
    check(
        r#"
//// STC0083: a missing one that a function called in place gives a name
export function f(v: string | number, xs: string[][]): v is string {
  let r: string[] = ["a"]; (() => { r = xs[9]; })(); try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: the first that a function called in place gives a name
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 1) return typeof v === "string"; let r: string[] = ["a"]; (() => { r = xs[0];
    })(); try { if (r.length === 0) { } } catch { return false; } return typeof v === "string";
    }

//// ok: a member that a function called in place gives a name
export function f(v: string | number, xs: string[][]): v is string {
  let r: string[] = ["a"]; (() => { const o = { r: ["b"] }; r = o.r; })(); try { if (r.length
    === 0) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a missing one that a function expression called in place gives a name
export function f(v: string | number, xs: string[][]): v is string {
  let r: string[] = ["a"]; (function () { r = xs[9]; })(); try { if (r.length === 0) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: the first that a function called in place gives a name, popped before
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 1) return typeof v === "string"; let r: string[] = ["a"]; xs.pop(); (() => {
    r = xs[0]; })(); try { if (r.length === 0) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: the first that a function called in place gives a name, popped by what it is given
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 1) return typeof v === "string"; let r: string[] = ["a"]; ((n: number |
    undefined) => { if (n !== 0) r = xs[0]; })(xs.pop()?.length); try { if (r.length === 0) { }
    } catch { return false; } return typeof v === "string"; }

//// STC0083: one by an index that a function called in place is given a step of
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 1) return typeof v === "string"; let r: string[] = ["a"]; let i = 0; ((n:
    number) => { if (n >= 0) r = xs[i]; })(i = 9); try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: one by an index that a function called in place is given no step of
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 1) return typeof v === "string"; let r: string[] = ["a"]; let i = 0; ((n:
    number) => { if (n >= 0) r = xs[i]; })(9); try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a missing one of a function called in place within a callback
export function f(v: string | number, xs: string[][]): v is string {
  let r: string[] = ["a"]; [1].forEach(() => { (() => { r = xs[9]; })(); }); try { if (r.length
    === 0) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a missing one of a callback within a function called in place
export function f(v: string | number, xs: string[][]): v is string {
  let r: string[] = ["a"]; (() => { [1].forEach(() => { r = xs[9]; }); })(); try { if (r.length
    === 0) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a missing one that a function called in place pushes
export function f(v: string | number, xs: string[][]): v is string {
  (() => { xs.push(xs[9]); })(); for (const r of xs) { try { if (r.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: a loop of a function called in place past the end
export function f(v: string | number, xs: string[][]): v is string {
  let r: string[] = ["a"]; (() => { for (let i = 0; i < 3; i++) { r = xs[i]; } })(); try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// ok: a loop of a function called in place
export function f(v: string | number, xs: string[][]): v is string {
  let r: string[] = ["a"]; (() => { for (let i = 0; i < xs.length; i++) { r = xs[i]; } })();
    try { if (r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// ok: a function called in place within a loop
export function f(v: string | number, xs: string[][]): v is string {
  let r: string[] = ["a"]; for (let i = 0; i < xs.length; i++) { (() => { r = xs[i]; })(); }
    try { if (r.length === 0) { } } catch { return false; } return typeof v === "string"; }
"#,
    );
}

/// A write that no call shows, or a value past a callback, may change what an index reads (D-1565).
#[test]
fn what_may_make_an_array_longer_leaves_its_last_untold() {
    check(
        r#"
//// STC0083: the last by a name, by the count past an element set by `??=`
export function f(v: string | number, xs: string[][]): v is string {
  const last = xs.length - 1; xs[0] ??= ["y"]; if (xs.length > 0) { const r = xs[last]; try {
    if (r.length === 0) { } } catch { return false; } return typeof v === "string"; }
    return typeof v === "string"; }

//// STC0083: the last by a name, by the count past an element set by `||=`
export function f(v: string | number, xs: string[][]): v is string {
  const last = xs.length - 1; xs[0] ||= ["y"]; if (xs.length > 0) { const r = xs[last]; try {
    if (r.length === 0) { } } catch { return false; } return typeof v === "string"; }
    return typeof v === "string"; }

//// STC0083: the last by a name, by the count past an element set by a pattern
export function f(v: string | number, xs: string[][]): v is string {
  const last = xs.length - 1; [xs[0]] = [["y"]]; if (xs.length > 0) { const r = xs[last]; try {
    if (r.length === 0) { } } catch { return false; } return typeof v === "string"; }
    return typeof v === "string"; }

//// STC0083: the last by a name, by the count past an element set by a loop
export function f(v: string | number, xs: string[][]): v is string {
  const last = xs.length - 1; for (xs[0] of [["y"]]) { } if (xs.length > 0) { const r =
    xs[last]; try { if (r.length === 0) { } } catch { return false; } return typeof v ===
    "string"; } return typeof v === "string"; }

//// STC0083: the last by a name, by the count past a push that a `finally` has
export function f(v: string | number, xs: string[][]): v is string {
  const last = xs.length - 1; while (true) { try { break; } finally { xs.push(["y"]); } } if
    (xs.length > 0) { const r = xs[last]; try { if (r.length === 0) { } } catch { return false;
    } return typeof v === "string"; } return typeof v === "string"; }

//// ok: the last by a name, by the count past a loop
export function f(v: string | number, xs: string[][]): v is string {
  const last = xs.length - 1; for (const x of [1]) { if (x > 1) break; } if (xs.length > 0) {
    const r = xs[last]; try { if (r.length === 0) { } } catch { return false; } return typeof v
    === "string"; } return typeof v === "string"; }

//// STC0083: a callback whose index is stepped by what is given past it
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 1) return typeof v === "string"; let r: string[] = ["a"]; let i = 0;
    ["a"].reduce((a) => { r = xs[i]; return a; }, String(i++)); try { if (r.length === 0) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: a callback with what is given past it
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 1) return typeof v === "string"; let r: string[] = ["a"]; let i = 0;
    ["a"].reduce((a) => { r = xs[i]; return a; }, "b"); try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a missing one that a function gives that is asked of twice
function g(o: { r: string[] }, xs: string[][], n: number): string[] { if (n > 5) return o.r;
    return xs[5]; }
function h(q: string[]): string[] { return q === undefined ? ["a"] : ["b"]; }
export function f(v: string | number, xs: string[][], p: { r: string[] }): v is string {
  const z = h(g(p, xs, 1)); try { if (z.length > 4) { } } catch { return false; } p.r = g(p,
    xs, 0); const r = p.r; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: one that is there that a function gives that is asked of twice
function g(o: { r: string[] }, xs: string[][], n: number): string[] { if (n > 5) return o.r;
    return xs[5] ?? []; }
function h(q: string[]): string[] { return q === undefined ? ["a"] : ["b"]; }
export function f(v: string | number, xs: string[][], p: { r: string[] }): v is string {
  const z = h(g(p, xs, 1)); try { if (z.length > 4) { } } catch { return false; } p.r = g(p,
    xs, 0); const r = p.r; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }
"#,
    );
}

/// An index over a list of an object's keys or entries reads each of its members (I-900): by the key or
/// the pair, in place or by a name, up or down. A test of `v[ks[i]]` itself is none for TypeScript's
/// flow, which narrows no element by an index that is no name.
#[test]
fn an_index_over_an_objects_keys_or_entries_reads_each_member() {
    check(
        r#"
//// STC0082: an index over the keys
export function f(v: Record<string, unknown>): v is Record<string, string> {
  const ks = Object.keys(v); for (let i = 0; i < ks.length; i++) {
    if (typeof v[ks[i]] !== "string") return false; } return true; }

//// STC0082: an index over the keys, marked
export function f(v: Record<string, unknown>): v is Record<string, string> {
  const ks = Object.keys(v); for (let i = 0; i < ks.length; i++) {
    if (typeof v[ks[i]!] !== "string") return false; } return true; }

//// ok: an index over the keys, by a const
export function f(v: Record<string, unknown>): v is Record<string, string> {
  const ks = Object.keys(v); for (let i = 0; i < ks.length; i++) { const k = ks[i];
    if (typeof v[k] !== "string") return false; } return true; }

//// ok: an index over the keys, down
export function f(v: Record<string, unknown>): v is Record<string, string> {
  const ks = Object.keys(v); for (let i = ks.length - 1; i >= 0; i--) { const k = ks[i];
    if (typeof v[k] !== "string") return false; } return true; }

//// ok: an index over the keys, down past
export function f(v: Record<string, unknown>): v is Record<string, string> {
  const ks = Object.keys(v); let i = ks.length; while (i > 0) { i--; const k = ks[i];
    if (typeof v[k] !== "string") return false; } return true; }

//// STC0082: an index over the keys, the key before the step
export function f(v: Record<string, unknown>): v is Record<string, string> {
  const ks = Object.keys(v); let i = ks.length; while (i > 0) { const k = ks[i]; i--;
    if (typeof v[k] !== "string") return false; } return true; }

//// STC0082: an index over the keys, from one
export function f(v: Record<string, unknown>): v is Record<string, string> {
  const ks = Object.keys(v); for (let i = 1; i < ks.length; i++) { const k = ks[i];
    if (typeof v[k] !== "string") return false; } return true; }

//// STC0082: an index over the keys, past the step
export function f(v: Record<string, unknown>): v is Record<string, string> {
  const ks = Object.keys(v); let i = 0; while (i < ks.length) { i++; const k = ks[i];
    if (typeof v[k] !== "string") return false; } return true; }

//// STC0082: an index over the keys of another
export function f(v: Record<string, unknown>, w: object): v is Record<string, string> {
  const ks = Object.keys(w); for (let i = 0; i < ks.length; i++) { const k = ks[i];
    if (typeof v[k] !== "string") return false; } return true; }

//// STC0082: an index over the keys, another key tested
export function f(v: Record<string, unknown>, w: string): v is Record<string, string> {
  const ks = Object.keys(v); for (let i = 0; i < ks.length; i++) { const k = ks[i];
    if (typeof v[w] !== "string") return false; } return true; }

//// STC0082: an index over the keys, another object read
export function f(v: Record<string, unknown>, w: Record<string, unknown>): v is Record<string,
    string> {
  const ks = Object.keys(v); for (let i = 0; i < ks.length; i++) { const k = ks[i];
    if (typeof w[k] !== "string") return false; } return true; }

//// STC0082: an index over the keys, a key let
export function f(v: Record<string, unknown>): v is Record<string, string> {
  const ks = Object.keys(v); for (let i = 0; i < ks.length; i++) { let k = ks[i]; k = "a";
    if (typeof v[k] !== "string") return false; } return true; }

//// STC0082: an index over the keys, the list changed
export function f(v: Record<string, unknown>): v is Record<string, string> {
  const ks = Object.keys(v); ks.pop(); for (let i = 0; i < ks.length; i++) { const k = ks[i];
    if (typeof v[k] !== "string") return false; } return true; }

//// STC0082: an index over the keys, the object written
export function f(v: Record<string, unknown>): v is Record<string, string> {
  const ks = Object.keys(v); v.z = 1; for (let i = 0; i < ks.length; i++) { const k = ks[i];
    if (typeof v[k] !== "string") return false; } return true; }

//// STC0083: an index over the keys, more
export function f(v: Record<string, unknown>): v is Record<string, string> {
  const ks = Object.keys(v); for (let i = 0; i < ks.length; i++) { const k = ks[i];
    if (typeof v[k] !== "string" || v[k] === "") return false; } return true; }

//// ok: an index over the entries
export function f(v: object): v is Record<string, string> {
  const es = Object.entries(v); for (let i = 0; i < es.length; i++) {
    if (typeof es[i][1] !== "string") return false; } return true; }

//// ok: an index over the entries, pair named
export function f(v: object): v is Record<string, string> {
  const es = Object.entries(v); for (let i = 0; i < es.length; i++) { const p = es[i];
    if (typeof p[1] !== "string") return false; } return true; }

//// ok: an index over the entries, pattern
export function f(v: object): v is Record<string, string> {
  const es = Object.entries(v); for (let i = 0; i < es.length; i++) { const [k, e] = es[i];
    if (typeof e !== "string") return false; } return true; }

//// ok: an index over the entries, marked
export function f(v: object): v is Record<string, string> {
  const es = Object.entries(v); for (let i = 0; i < es.length; i++) { const [, e] = es[i]!;
    if (typeof e !== "string") return false; } return true; }

//// STC0082: an index over the entries, the key tested
export function f(v: object): v is Record<string, string> {
  const es = Object.entries(v); for (let i = 0; i < es.length; i++) {
    if (typeof es[i][0] !== "string") return false; } return true; }

//// STC0082: an index over the entries, the pair written
export function f(v: object): v is Record<string, string> {
  const es = Object.entries(v); for (let i = 0; i < es.length; i++) { es[i][1] = "a";
    if (typeof es[i][1] !== "string") return false; } return true; }

//// STC0082: an index over the entries, the named pair written
export function f(v: object): v is Record<string, string> {
  const es = Object.entries(v); for (let i = 0; i < es.length; i++) { const p = es[i]; p[1] =
    "a";
    if (typeof p[1] !== "string") return false; } return true; }

//// STC0082: an index over the entries, the pair given on
export function f(v: object, g: (p: unknown[]) => void): v is Record<string, string> {
  const es = Object.entries(v); for (let i = 0; i < es.length; i++) { const p = es[i]; g(p);
    if (typeof p[1] !== "string") return false; } return true; }

//// STC0082: an index over the entries, the first pair
export function f(v: object): v is Record<string, string> {
  const es = Object.entries(v); for (let i = 0; i < es.length; i++) {
    if (typeof es[0][1] !== "string") return false; } return true; }

//// STC0082: an index over the entries, pair before the step
export function f(v: object): v is Record<string, string> {
  const es = Object.entries(v); let i = es.length; while (i > 0) { const [, e] = es[i] ?? ["",
    ""]; i--;
    if (typeof e !== "string") return false; } return true; }

//// ok: an index over the keys in place, the member by a const
export function f(v: Record<string, unknown>): v is Record<string, string> {
  const ks = Object.keys(v); for (let i = 0; i < ks.length; i++) { const e = v[ks[i]];
    if (typeof e !== "string") return false; } return true; }
"#,
    );
}

/// A pair, or the names of a pattern, declared before the loop that gives them (I-900).
#[test]
fn a_pair_or_a_pattern_declared_before_the_loop_names_each_member() {
    check(
        r#"
//// ok: a pair by a name declared before
export function f(v: object): v is Record<string, string> {
  let p: [string, unknown]; for (p of Object.entries(v)) { if (typeof p[1] !== "string")
    return false; }
    return true; }

//// STC0082: a pair by a name declared before, written
export function f(v: object): v is Record<string, string> {
  let p: [string, unknown]; for (p of Object.entries(v)) { p[1] = "a";
    if (typeof p[1] !== "string") return false; } return true; }

//// STC0082: a pair by a name declared before, given another
export function f(v: object): v is Record<string, string> {
  let p: [string, unknown]; for (p of Object.entries(v)) { p = ["a", "b"];
    if (typeof p[1] !== "string") return false; } return true; }

//// ok: names of a pattern declared before
export function f(v: object): v is Record<string, string> {
  let k: string; let e: unknown; for ([k, e] of Object.entries(v)) {
    if (typeof e !== "string") return false; } return true; }

//// ok: names of a pattern declared before, of a named list
export function f(v: object): v is Record<string, string> {
  const es = Object.entries(v); let k: string; let e: unknown; for ([k, e] of es) {
    if (typeof e !== "string") return false; } return true; }

//// STC0082: names of a pattern declared before, assigned
export function f(v: object): v is Record<string, string> {
  let k: string; let e: unknown; for ([k, e] of Object.entries(v)) { e = "a";
    if (typeof e !== "string") return false; } return true; }

//// STC0082: names of a pattern declared before, the first tested
export function f(v: object): v is Record<string, string> {
  let k: unknown; let e: unknown; for ([k, e] of Object.entries(v)) {
    if (typeof k !== "string") return false; } return true; }

//// STC0082: names of a pattern declared before, a default
export function f(v: object): v is Record<string, string> {
  let k: string; let e: unknown; for ([k, e = "a"] of Object.entries(v)) {
    if (typeof e !== "string") return false; } return true; }

//// STC0082: names of a pattern declared before, one for both
export function f(v: object): v is Record<string, string> {
  let e: unknown; for ([e, e] of Object.entries(v)) {
    if (typeof e !== "string") return true; } return true; }

//// STC0082: a new list at each step of an index
export function f(v: object): v is Record<string, string> {
  for (let i = 0; i < Object.values(v).length; i++) {
    if (typeof Object.values(v)[i] !== "string") return false; } return true; }

//// STC0082: a new list at each step of an index, written
export function f(v: Record<string, unknown>): v is Record<string, string> {
  for (let i = 0; i < Object.values(v).length; i++) { v.a = 1;
    if (typeof Object.values(v)[i] !== "string") return false; } return true; }

//// STC0082: a new list of another
export function f(v: object, w: object): v is Record<string, string> {
  for (let i = 0; i < Object.values(v).length; i++) {
    if (typeof Object.values(w)[i] !== "string") return false; } return true; }

//// STC0082: a flag by an index over the keys
export function f(v: Record<string, unknown>): v is Record<string, string> {
  let ok = true; const ks = Object.keys(v); for (let i = 0; ok && i < ks.length; i++) {
    if (typeof v[ks[i]] !== "string") ok = false; } return ok; }

//// ok: a new list at each step, its element by a const
export function f(v: object): v is Record<string, string> {
  for (let i = 0; i < Object.values(v).length; i++) { const e: unknown = Object.values(v)[i];
    if (typeof e !== "string") return false; } return true; }

//// STC0082: a pattern over the elements of an array of pairs
export function f(v: [number, unknown][]): v is [number, string][] {
  let i: number; let e: unknown; for ([i, e] of v) { if (typeof e !== "string") return false; }
    return true; }
"#,
    );
}

/// [`a_missing_value_that_is_stored_is_missing_where_it_is_read`], by what a function, a class, a
/// callback or a loop stores or gives.
#[test]
fn a_missing_value_that_a_call_stores_is_missing_where_it_is_read() {
    check(
        r#"
//// STC0083: a missing row by a function that makes an object
function mk(xs: string[][]): { r: string[] } { return { r: xs[5] }; }
export function f(v: string | number, xs: string[][]): v is string {
  const o = mk(xs); try { if (o.r.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: a missing row given to a function that stores it
function mk(r: string[]): { r: string[] } { return { r }; }
export function f(v: string | number, xs: string[][]): v is string {
  const o = mk(xs[5]); try { if (o.r.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: a missing row given to a class
class C { r: string[]; constructor(r: string[]) { this.r = r; } }
export function f(v: string | number, xs: string[][]): v is string {
  const o = new C(xs[5]); try { if (o.r.length === 0) { } return typeof v === "string"; } catch
    { return false; } }

//// STC0083: a missing row by map
export function f(v: string | number, xs: string[][]): v is string {
  const ys = [1].map((n) => xs[n]); for (const r of ys) { try { if (r.length === 0) { } } catch
    { return false; } }
  return typeof v === "string"; }

//// STC0083: a missing row in a member of a callback
export function f(v: string | number, xs: string[][]): v is string {
  try { [xs[5]].forEach((r) => { r.every((e) => e === ""); }); } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a missing row stored by a copy
export function f(v: string | number, xs: string[][], o: { r: string[] }): v is string {
  Object.assign(o, { r: xs[5] }); try { if (o.r.length === 0) { } return typeof v === "string";
    } catch { return false; } }

//// STC0083: a missing row in a list that another copies
export function f(v: string | number, xs: string[][]): v is string {
  const ys = [xs[5]]; const zs = [...ys]; const row = zs[0]; if (zs.length < 1) return typeof v
    === "string"; try { if (row.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: a missing row in a list, sliced
export function f(v: string | number, xs: string[][]): v is string {
  const ys = [xs[5]]; const zs = ys.slice(); if (zs.length < 1) return typeof v === "string";
    const row = zs[0]; try { if (row.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: a missing row in an object that another copies
export function f(v: string | number, xs: string[][]): v is string {
  const o = { r: xs[5] }; const q = { ...o }; const row = q.r; try { if (row.length === 0) { }
    return typeof v === "string"; } catch {
    return false; } }

//// STC0083: a missing row in an object that copies another
export function f(v: string | number, xs: string[][], p: { r: string[] }): v is string {
  p.r = xs[5]; const q = { ...p }; const row = q.r; try { if (row.length === 0) { }
    return typeof v === "string"; } catch {
    return false; } }

//// STC0083: a missing row by a closure over the name
export function f(v: string | number, xs: string[][]): v is string {
  const q = { r: ["a"] }; const cut = (): void => { q.r = xs[5]; }; cut(); const row = q.r; try
    { if (row.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: a missing row to a callback
export function f(v: string | number, xs: string[][]): v is string {
  const ys = [xs[5]]; let ok = true; ys.forEach((y) => { try { y.length; } catch { ok = false;
    } }); return ok && typeof v === "string"; }

//// STC0083: a missing one stored by a loop
export function f(v: string | number, xs: string[][]): v is string {
  const ys: string[][] = []; for (let i = 0; i < 3; i++) ys.push(xs[i]); for (const r of ys) {
    try { if (r.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a missing one by a filter
export function f(v: string | number, xs: string[][]): v is string {
  const ys = [xs[5]]; for (const r of ys.filter((y) => y !== null)) { try { if (r.length === 0)
    { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a missing one nested
export function f(v: string | number, xs: string[][]): v is string {
  const o = { q: { r: xs[5] } }; const r = o.q.r; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a missing one by a loop's pattern
export function f(v: string | number, xs: string[][]): v is string {
  const ys = [{ r: xs[5] }]; for (const { r } of ys) { try { if (r.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }
"#,
    );
}

/// What an index reads that may be missing is so where it is stored and read again (I-2488), by
/// whichever object may be the one it was stored in (D-1566).
#[test]
fn a_missing_value_that_is_stored_is_missing_where_it_is_read() {
    check(
        r#"
//// STC0083: a missing row stored in a member
export function f(v: string | number, xs: string[][]): v is string {
  const o = { r: xs[5] }; try { if (o.r.length === 0) { } return typeof v === "string"; } catch
    { return false; } }

//// STC0083: a missing row in a list gone over
export function f(v: string | number, xs: string[][]): v is string {
  for (const r of [xs[5]]) { try { if (r.length === 0) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: a missing row in a list
export function f(v: string | number, xs: string[][]): v is string {
  const ys = [xs[5]]; const row = ys[0]; try { if (row.length === 0) { } return typeof v ===
    "string"; } catch { return false; } }

//// ok: a missing row stored in a member, tested
export function f(v: string | number, xs: string[][]): v is string {
  const o = { r: xs[5] }; if (o.r === undefined) throw new Error("x"); try { if (o.r.length ===
    0) { }
    return typeof v === "string"; } catch { return false; } }

//// STC0083: a missing row assigned to a member
export function f(v: string | number, xs: string[][], o: { r: string[] }): v is string {
  o.r = xs[5]; try { if (o.r.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: a missing row pushed
export function f(v: string | number, xs: string[][]): v is string {
  const ys = [["a"]]; ys.push(xs[5]); for (const r of ys) { try { if (r.length === 0) { } }
    catch { return false; } }
  return typeof v === "string"; }

//// ok: a missing row stored under another name
export function f(v: string | number, xs: string[][], o: { r: string[] }): v is string {
  const q = { s: xs[5] }; try { if (o.r.length === 0) { } return typeof v === "string"; } catch
    { return false; } }

//// ok: a missing row stored in a new object, the caller's read
export function f(v: string | number, xs: string[][], o: { r: string[] }): v is string {
  const q = { r: xs[5] }; try { if (o.r.length === 0) { } return typeof v === "string"; } catch
    { return false; } }

//// STC0083: a missing row stored in an object put into the caller's
export function f(v: string | number, xs: string[][], o: { q: { r: string[] } }): v is string {
  o.q = { r: xs[5] }; try { if (o.q.r.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: a missing row stored twice over
export function f(v: string | number, xs: string[][]): v is string {
  const a = { r: xs[5] }; const b = { s: a.r }; const c = { t: b.s };
  try { if (c.t.length === 0) { } return typeof v === "string"; } catch { return false; } }

//// STC0083: member by a pattern, stored missing
export function f(v: string | number, xs: string[][]): v is string {
  const { r } = { r: xs[5] }; try { if (r.length === 0) { } return typeof v === "string"; }
    catch { return false; } }

//// STC0083: in place, of a list with what is missing
export function f(v: unknown, xs: string[][]): v is string {
  const ys = [["a"], xs[4]]; try { ys[1].length; } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: in place, an element given what is missing
export function f(v: unknown, xs: string[][]): v is string {
  if (xs.length < 1) return typeof v === "string"; xs[0] = xs[7]; try { xs[0].length; } catch {
    return false; }
  return typeof v === "string"; }

//// STC0083: element of a tuple by a pattern, given what is missing
export function f(v: string | number, xs: [string[]], ys: string[][]): v is string {
  xs[0] = ys[9]; const [row] = xs; try { if (row.length === 0) { } return typeof v ===
    "string"; } catch {
    return false; } }

//// ok: a missing row stored in one object, another read
export function f(v: string | number, xs: string[][]): v is string {
  const o = { r: xs[5] }; const q = { r: ["a"] }; const row = q.r; try { if (row.length === 0)
    { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: a missing row stored in one object, given on
export function f(v: string | number, xs: string[][]): v is string {
  const o = { r: xs[5] }; const q = o; const row = q.r; try { if (row.length === 0) { }
    return typeof v === "string"; } catch {
    return false; } }

//// STC0083: a missing row in a new object that a member of the caller's holds
export function f(v: string | number, xs: string[][], p: { q: { r: string[] } }): v is string {
  p.q = { r: xs[5] }; const row = p.q.r; try { if (row.length === 0) { } return typeof v ===
    "string"; } catch {
    return false; } }

//// ok: a missing row in a new object, a text given to the caller's
export function f(v: string | number, xs: string[][], p: { n: string[]; q: { r: string[] } }):
    v is string {
  const m = [{ r: xs[5] }]; p.n = ["b"]; const row = p.q.r; try { if (row.length === 0) { }
    return typeof v === "string"; } catch {
    return false; } }

//// STC0083: a missing one set in a Map
export function f(v: string | number, xs: string[][]): v is string {
  const m = new Map<string, string[]>(); m.set("a", xs[5]); for (const [, r] of m) { try { if
    (r.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a missing one by a pattern of a pattern
export function f(v: string | number, xs: string[][]): v is string {
  const o = { q: { r: xs[5] } }; const { q: { r } } = o; try { if (r.length === 0) { } } catch
    { return false; } return typeof v === "string"; }

//// STC0083: a missing one stored by ??=
export function f(v: string | number, xs: string[][], o: { r?: string[] }): v is string {
  const w: { r: string[] } = { r: ["a"] }; [w.r] = [xs[5]]; const r = w.r; try { if (r.length
    === 0) { } } catch { return false; } return typeof v === "string"; }

//// ok: what is there stored over what is missing
export function f(v: string | number, xs: string[][], k: number, p: { r: string[]; s: string[]
    }): v is string { const o = { r: xs[k], s: xs[5] }; o.s = p.r; const a4 = o.s; try {
    a4.length; } catch { return false; } return typeof v === "string"; }

//// ok: a list written over what is missing
export function f(v: string | number, xs: string[][], k: number, p: { r: string[]; s: string[]
    }): v is string { const o = { r: xs[k], s: xs[5] }; o.s = ["a"]; const a4 = o.s; try {
    a4.length; } catch { return false; } return typeof v === "string"; }
"#,
    );
}

/// What is stored in one object is not in another that a name alone holds, and a test or a value
/// given past the store tells that it is there (D-1566).
#[test]
fn an_object_that_one_name_holds_is_read_by_that_name() {
    check(
        r#"
//// ok: a row stored in a member
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 6) throw new Error("x"); const o = { r: xs[5] }; try { if (o.r.length === 0)
    { }
    return typeof v === "string"; } catch { return false; } }

//// ok: a member stored in itself
export function f(v: string | number, o: { r: string[] }): v is string {
  const b = { r: o.r }; try { if (b.r.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// ok: each stored by a loop within it
export function f(v: string | number, xs: string[][]): v is string {
  const ys: string[][] = []; for (let i = 0; i < xs.length; i++) ys.push(xs[i]); for (const r
    of ys) { try { if (r.length === 0) { } } catch { return false; } } return typeof v ===
    "string"; }
"#,
    );
}

/// A row of a row (I-2486), until another array may take the place of the first.
#[test]
fn a_row_of_a_row_is_there_by_both_its_indices() {
    check(
        r#"
//// ok: a row of a row within it
export function f(v: string | number, xs: string[][][]): v is string {
  for (let i = 0; i < xs.length; i++) for (let j = 0; j < xs[i].length; j++) { const row =
    xs[i][j]; try {
    if (row.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a row of a row within another
export function f(v: string | number, xs: string[][][]): v is string {
  for (let i = 0; i < xs.length; i++) for (let j = 0; j < xs[0].length; j++) { const row =
    xs[i][j]; try {
    if (row.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a row of a row, the outer index stepped
export function f(v: string | number, xs: string[][][]): v is string {
  for (let i = 0; i < xs.length; i++) for (let j = 0; j < xs[i].length; j++) { i++; if (i >=
    xs.length) break; const row = xs[i][j]; try {
    if (row.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a row of a row that is replaced
export function f(v: string | number, xs: string[][][]): v is string {
  for (let i = 0; i < xs.length; i++) for (let j = 0; j < xs[i].length; j++) { xs[i] = [];
    const row = xs[i][j]; try {
    if (row.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a row of a row, sorted since
export function f(v: string | number, xs: string[][][]): v is string {
  for (let i = 0; i < xs.length; i++) for (let j = 0; j < xs[i].length; j++) { xs.reverse();
    const row = xs[i][j]; try {
    if (row.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// ok: a row of a row of a list written there
export function f(v: string | number, xs: string[][]): v is string {
  const all = [xs, xs]; for (let i = 0; i < all.length; i++) { for (let j = 0; j <
    all[i].length; j++) { const r = all[i][j]; try { if (r.length === 0) { } } catch {
    return false; } } } return typeof v === "string"; }

//// STC0083: a row of a row of a list written there, shortened
export function f(v: string | number, xs: string[][]): v is string {
  const all = [xs, xs]; for (let i = 0; i < all.length; i++) { for (let j = 0; j <
    all[i].length; j++) { all[i].pop(); const r = all[i][j]; try { if (r.length === 0) { } }
    catch { return false; } } } return typeof v === "string"; }

//// STC0083: a row of a row of a list written there, another put there
export function f(v: string | number, xs: string[][]): v is string {
  const all = [xs, xs]; for (let i = 0; i < all.length; i++) { for (let j = 0; j <
    all[i].length; j++) { all[i] = []; const r = all[i][j]; try { if (r.length === 0) { } }
    catch { return false; } } } return typeof v === "string"; }

//// STC0083: a row of a row of a list written there, turned over
export function f(v: string | number, xs: string[][]): v is string {
  const all = [xs, []]; if (all[0].length > 0) { all.reverse(); const r = all[0][0]; try { if
    (r.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a row of a row of a list written there, shortened by another name
export function f(v: string | number, xs: string[][]): v is string {
  const all = [xs, []]; if (all[0].length > 0) { xs.pop(); const r = all[0][0]; try { if
    (r.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: a row of a row of a list written there, by a name of the row
export function f(v: string | number, xs: string[][]): v is string {
  const all = [[["a"]], xs]; const one = all[0]; if (all[0].length > 0) { one.pop(); const r =
    all[0][0]; try { if (r.length === 0) { } } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: a row of a row of a list written there, by a callback
export function f(v: string | number, xs: string[][]): v is string {
  const all = [[["a"]], xs]; if (all[0].length > 0) { all.forEach((one) => { one.pop(); });
    const r = all[0][0]; try { if (r.length === 0) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: a key of a list of the keys
export function f(v: string | number, m: Record<string, string[]>): v is string {
  for (const k of Object.keys(m)) { const r = m[k]; try { if (r.length === 0) { } } catch {
    return false; } } return typeof v === "string"; }
"#,
    );
}

/// A member that `in` or `Object.hasOwn` tells of (I-2486), and a part of a pattern that a type
/// names (I-900).
#[test]
fn a_member_is_there_by_its_test_and_a_part_by_its_type() {
    check(
        r#"
//// ok: member by a pattern
export function f(v: string | number, o: { rows: string[] }): v is string {
  const { rows } = o; try { if (rows.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// ok: member by a pattern, renamed
export function f(v: string | number, o: { rows: string[] }): v is string {
  const { rows: r } = o; try { if (r.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: member of a record by a pattern
export function f(v: string | number, o: Record<string, string[]>): v is string {
  const { rows } = o; try { if (rows.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: part of a pattern's array
export function f(v: string | number, o: { rows: string[][] }): v is string {
  const { rows: [r] } = o; try { if (r.length === 0) { } return typeof v === "string"; } catch
    { return false; } }

//// ok: a member that an in tells of
export function f(v: string | number, m: Record<string, string[]>): v is string {
  if (!("a" in m)) throw new Error("x"); const row = m.a; try { if (row.length === 0) { }
    return typeof v === "string"; } catch { return false; } }

//// ok: a member that hasOwn tells of, by a name
export function f(v: string | number, m: Record<string, string[]>, k: string): v is string {
  if (Object.hasOwn(m, k)) { const row = m[k]; try { if (row.length === 0) { } } catch {
    return false; } }
    return typeof v === "string"; }

//// STC0083: a member that an in tells of, given to a call
export function f(v: string | number, m: Record<string, string[]>, cut: (m: object) => void):
    v is string {
  if (!("a" in m)) throw new Error("x"); cut(m); const row = m.a; try { if (row.length === 0) {
    }
    return typeof v === "string"; } catch { return false; } }

//// STC0083: a member that an in tells of another
export function f(v: string | number, m: Record<string, string[]>): v is string {
  if (!("b" in m)) throw new Error("x"); const row = m.a; try { if (row.length === 0) { }
    return typeof v === "string"; } catch { return false; } }

//// STC0083: a member that an in tells of another record
export function f(v: string | number, m: Record<string, string[]>, w: Record<string,
    string[]>): v is string {
  if (!("a" in w)) throw new Error("x"); const row = m.a; try { if (row.length === 0) { }
    return typeof v === "string"; } catch { return false; } }

//// STC0083: a member that an in tells is none
export function f(v: string | number, m: Record<string, string[]>): v is string {
  if ("a" in m) throw new Error("x"); const row = m.a; try { if (row.length === 0) { }
    return typeof v === "string"; } catch { return false; } }

//// STC0083: element of a tuple by a pattern, holed
export function f(v: string | number, xs: [string[]?]): v is string {
  const [row] = xs; try { if (row!.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// ok: element of a tuple by a pattern
export function f(v: string | number, xs: [string[]]): v is string {
  const [row] = xs; try { if (row.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// ok: second element of a tuple by a pattern
export function f(v: string | number, xs: [number, string[]]): v is string {
  const [, row] = xs; try { if (row.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: an element of an array by a pattern
export function f(v: string | number, xs: string[][]): v is string {
  const [row] = xs; try { if (row.length === 0) { } return typeof v === "string"; } catch {
    return false; } }

//// STC0083: in place, a mark of a member that a test tells is there
export function f(v: unknown, xs: { a?: string }): v is string {
  if (xs.a === undefined) return typeof v === "string"; try { xs.a!.length; } catch {
    return false; } return typeof v === "string"; }

//// ok: in place, a member that is written before
export function f(v: unknown, o: { a: { b: string } }): v is string {
  o.a = { b: "b" }; try { o.a.b.length; } catch { return false; } return typeof v === "string";
    }

//// ok: a member of a record written there, by in
export function f(v: string | number, xs: string[][]): v is string {
  const m: Record<string, string[]> = { a: ["a"] }; if (xs.length > 1) m["b"] = ["b"]; if
    (!("b" in m)) return typeof v === "string"; const r = m["b"]; try { if (r.length === 0) { }
    } catch { return false; } return typeof v === "string"; }

//// ok: a member of a record written there, by in alone
export function f(v: string | number, xs: string[][]): v is string {
  const m: Record<string, string[]> = { a: ["a"] }; if (!("b" in m)) return typeof v ===
    "string"; const r = m["b"]; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a member of a record written there, by in, marked
export function f(v: string | number, xs: string[][]): v is string {
  const m: Record<string, string[]> = { a: ["a"] }; if (!("b" in m)) return typeof v ===
    "string"; const r = m["b"]!; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }
"#,
    );
}

/// An element read in the `try` itself, within its array.
#[test]
fn an_element_read_in_place_is_there_as_by_a_name() {
    check(
        r#"
//// ok: in place, past a pop before the loop
export function f(v: unknown, rows: string[][]): v is string {
  rows.pop(); for (let i = rows.length - 1; i >= 0; i--) { try { rows[i].length; } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: in place, a pop in the turn before the read
export function f(v: unknown, rows: string[][]): v is string {
  for (let i = rows.length - 1; i >= 0; i--) { rows.pop(); try { rows[i].length; } catch {
    return false; } } return typeof v === "string"; }

//// ok: in place, sorted since
export function f(v: unknown, rows: string[][]): v is string {
  if (rows.length < 1) return typeof v === "string"; rows.sort(); rows.reverse(); try {
    rows[0].length; } catch { return false; } return typeof v === "string"; }

//// ok: in place, of a list written there
export function f(v: unknown): v is string {
  const ys = [["a"], ["b"]]; try { ys[1].length; } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: in place, of a list written there, past it
export function f(v: unknown): v is string {
  const ys = [["a"], ["b"]]; try { ys[2].length; } catch { return false; } return typeof v ===
    "string"; }

//// ok: in place, a number within it
export function f(v: unknown, xs: number[]): v is string {
  let n = 0; xs.push(1); for (let i = 0; i < xs.length; i++) { try { if (xs[i] === 1) n = 1; }
    catch { return false; } }
  return typeof v === "string"; }

//// STC0083: in place, past the last
export function f(v: unknown, xs: number[]): v is string {
  let n = 0; for (let i = 0; i <= xs.length; i++) { try { if (xs[i] === 1) n = 1; } catch {
    return false; } }
  return typeof v === "string"; }

//// ok: in place, marked, within the array
export function f(v: unknown, xs: string[][]): v is string {
  for (let i = 0; i < xs.length; i++) { try { xs[i]!.length; } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: in place, marked, past the array
export function f(v: unknown, xs: string[][]): v is string {
  for (let i = 0; i <= xs.length; i++) { try { xs[i]!.length; } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: in place, a mark of what may be undefined
export function f(v: unknown, xs: { a?: string }): v is string {
  try { xs.a!.length; } catch { return false; } return typeof v === "string"; }

//// STC0083: in place, a mark alone of what may be undefined
export function f(v: unknown, xs: { a?: string }): v is string {
  let s = ""; try { s = xs.a!; } catch { return false; } return typeof v === "string"; }

//// ok: in place, marked, within the array that a write shortened before
export function f(v: unknown, xs: string[][]): v is string {
  xs.pop(); for (let i = 0; i < xs.length; i++) { try { xs[i]!.length; } catch { return false;
    } } return typeof v === "string"; }

//// STC0083: in place, an element that a test tells and a write undoes
export function f(v: unknown, xs: (string[] | null)[], h: () => string[] | null): v is string {
  if (xs.length < 1 || xs[0] === null) return typeof v === "string"; xs[0] = h(); try {
    xs[0]!.length; } catch { return false; } return typeof v === "string"; }
"#,
    );
}

/// An index is within its array by how many a push or a test tells of, less what a call takes, and
/// as many as there were where it was given (I-2486, I-2489; D-1565).
#[test]
fn a_count_tells_of_an_index() {
    check(
        r#"
//// ok: the last given before a push, there
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length === 0) throw new Error("x"); const last = xs.length - 1; xs.push(["a"]);
  const p = xs[last]; try { if (p.length === 0) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: the last given before a push (I-2489)
export function f(v: string | number, xs: string[][]): v is string {
  const last = xs.length - 1; xs.push(["a"]); if (xs.length > 0) { const p = xs[last]; try {
    if (p.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// ok: down with a pop at the end
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = xs.length - 1; i >= 0; i--) { const row = xs[i]; try { if (row.length === 0) { }
    } catch { return false; } xs.pop(); }
    return typeof v === "string"; }

//// STC0083: down with two pops at the end
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = xs.length - 1; i >= 0; i--) { const row = xs[i]; try { if (row.length === 0) { }
    } catch { return false; } xs.pop(); xs.pop(); }
    return typeof v === "string"; }

//// STC0083: a test by a name, popped since
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i < 9; i++) { const has = i < xs.length; xs.pop(); if (has) { const row =
    xs[i]; try { if (row.length === 0) { } } catch { return false; } } }
    return typeof v === "string"; }

//// ok: the first set
export function f(v: string | number, xs: string[][]): v is string {
  xs[0] = ["b"]; const row = xs[0]; try { if (row.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: the third set, the second read
export function f(v: string | number, xs: string[][]): v is string {
  xs[2] = ["b"]; const row = xs[1]; try { if (row.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a push on one way
export function f(v: string | number, xs: string[][], n: number): v is string {
  if (n > 1) xs.push(["a"]); const row = xs[0]; try { if (row.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a push of a spread
export function f(v: string | number, xs: string[][]): v is string {
  xs.push(...[]); const row = xs[0]; try { if (row.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: two of a range by the length
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i + 1 < xs.length; i += 2) { const a = xs[i]; const b = xs[i + 1]; try { if
    (a.length === b.length) { } } catch { return false; } }
    return typeof v === "string"; }

//// ok: the last left by the loop
export function f(v: string | number, xs: string[][]): v is string {
  let i = 0; while (i < xs.length) i++; if (i > 0) { const row = xs[i - 1]; try { if
    (row.length === 0) { } } catch { return false; } } return typeof v === "string"; }

//// ok: the first in a loop down
export function f(v: string | number, xs: string[][], k: number): v is string { const h = () =>
    { xs.pop(); }; for (let i0 = xs.length - 1; i0 >= 0; i0--) { const r = xs[0]; try {
    r.length; } catch { return false; } } return typeof v === "string"; }

//// ok: the last in a loop down
export function f(v: string | number, xs: string[][], k: number): v is string { for (let i0 =
    xs.length - 1; i0 >= 0; i0--) { const r = xs[xs.length - 1]; try { r.length; } catch {
    return false; } } return typeof v === "string"; }

//// ok: the last in a loop down, tested
export function f(v: string | number, xs: string[][], k: number): v is string { for (let i0 =
    xs.length - 1; i0 >= 0; i0--) { if (i0 !== -1) { const r = xs[xs.length - 1]; try {
    r.length; } catch { return false; } } } return typeof v === "string"; }

//// STC0083: an index left at the first of an empty one
export function f(v: string | number, xs: string[][]): v is string {
  let i = 0; for (; i < xs.length; i++) { if (xs[i] === undefined) break; } const r = xs[i];
    try { if (r.length === 0) { } } catch { return false; } return typeof v === "string"; }

//// ok: a count taken by each of two pushes
export function f(v: string | number, xs: string[][]): v is string {
  xs.push(["a"]); xs.push(["b"]); const r = xs[1]; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a count taken by one push of two
export function f(v: string | number, xs: string[][]): v is string {
  xs.push(["a"]); const r = xs[1]; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a pop in a loop past a test of the length
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 3) return typeof v === "string"; for (let i = 0; i < 5; i++) xs.pop(); const
    r = xs[0]; try { if (r.length === 0) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a push within a try
export function f(v: string | number, xs: string[][], h: () => string[]): v is string {
  try { xs.push(h()); } catch { } const r = xs[0]; try { if (r.length === 0) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: the first of a row whose place another takes in a turn
export function f(v: string | number, p: { ls: string[][] }, q: { ls: string[][] }): v is
    string {
  for (const r0 of p.ls) { const r = p.ls[0]; try { if (r.length === 0) { } } catch {
    return false; } q.ls = []; } return typeof v === "string"; }

//// STC0083: a pop of a class's own
class K { xs: string[][]; constructor(xs: string[][]) { this.xs = xs; } pop(): void {
    this.xs.pop(); this.xs.pop(); } }
export function f(v: string | number, xs: string[][], k: K): v is string {
  if (xs.length < 2) return typeof v === "string"; k.pop(); const r = xs[0]; try { if (r.length
    === 0) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a push of a class's own
class K { xs: string[][]; constructor(xs: string[][]) { this.xs = xs; } push(r: string[]): void
    { this.xs.pop(); } }
export function f(v: string | number, xs: string[][], k: K): v is string {
  k.push(["a"]); const r = xs[0]; try { if (r.length === 0) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a sort of a class's own
class K { xs: string[][]; constructor(xs: string[][]) { this.xs = xs; } sort(): void {
    this.xs.pop(); } }
export function f(v: string | number, xs: string[][], k: K): v is string {
  if (xs.length < 1) return typeof v === "string"; k.sort(); const r = xs[0]; try { if
    (r.length === 0) { } } catch { return false; } return typeof v === "string"; }
"#,
    );
}

/// An index is within its array by a step, a test by a name, or a value given to it (I-2486;
/// D-1565).
#[test]
fn a_step_or_a_value_tells_of_an_index() {
    check(
        r#"
//// ok: stepped before its read
export function f(v: string | number, xs: string[][]): v is string {
  let i = xs.length; while (i > 0) { i--; const row = xs[i]; try { if (row.length === 0) { } }
    catch { return false; } }
    return typeof v === "string"; }

//// STC0083: stepped twice before its read
export function f(v: string | number, xs: string[][]): v is string {
  let i = xs.length; while (i > 0) { i--; i--; const row = xs[i]; try { if (row.length === 0) {
    } } catch { return false; } }
    return typeof v === "string"; }

//// ok: stepped in the condition
export function f(v: string | number, xs: string[][]): v is string {
  let i = xs.length; while (i--) { const row = xs[i]; try { if (row.length === 0) { } } catch {
    return false; } }
    return typeof v === "string"; }

//// STC0083: stepped in the condition, up
export function f(v: string | number, xs: string[][]): v is string {
  let i = 0; while (i++ < xs.length) { const row = xs[i]; try { if (row.length === 0) { } }
    catch { return false; } }
    return typeof v === "string"; }

//// ok: stepped in the read
export function f(v: string | number, xs: string[][]): v is string {
  let i = 0; while (i < xs.length) { const row = xs[i++]; try { if (row.length === 0) { } }
    catch { return false; } }
    return typeof v === "string"; }

//// STC0083: stepped in the read, before
export function f(v: string | number, xs: string[][]): v is string {
  let i = 0; while (i < xs.length) { const row = xs[++i]; try { if (row.length === 0) { } }
    catch { return false; } }
    return typeof v === "string"; }

//// ok: a test by a name
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i < 9; i++) { const has = i < xs.length; if (has) { const row = xs[i]; try {
    if (row.length === 0) { } } catch { return false; } } }
    return typeof v === "string"; }

//// STC0083: a test by a name, stepped since
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i < 9; i++) { const has = i < xs.length; i++; if (has) { const row = xs[i];
    try { if (row.length === 0) { } } catch { return false; } } }
    return typeof v === "string"; }

//// STC0083: a length that is not one, by a name, grown since
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 1) throw new Error("x"); const b = xs.length !== 1; xs.push(["a"]); xs.pop();
    if (b) { const row = xs[1]; try { if (row.length === 0) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: a negative index
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = -1; i < xs.length; i++) { const row = xs[i]; try { if (row.length === 0) { } }
    catch { return false; } }
    return typeof v === "string"; }

//// STC0083: an index that is no whole number
export function f(v: string | number, xs: string[][]): v is string {
  for (let i = 0; i < xs.length; i += 0.5) { const row = xs[i]; try { if (row.length === 0) { }
    } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: an index that a parameter gives
export function f(v: string | number, xs: string[][], i: number): v is string {
  if (i >= 0 && i < xs.length) { const row = xs[i]; try { if (row.length === 0) { } } catch {
    return false; } }
    return typeof v === "string"; }

//// STC0083: an index that a closure steps
export function f(v: string | number, xs: string[][]): v is string {
  let i = 0; const g = () => { i++; }; while (i < xs.length) { g(); const row = xs[i]; try { if
    (row.length === 0) { } } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: an index stepped in a finally past a break
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length < 1) throw new Error("x"); let i = 0; for (const n of [1]) { try { break; }
    finally { i = 7; } }
  const row = xs[i]; try { if (row.length === 0) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: an index left by the loop
export function f(v: string | number, xs: string[][]): v is string {
  let i = 0; while (i < xs.length) i++; const row = xs[i]; try { if (row.length === 0) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: an index declared without a value
export function f(v: string | number, xs: string[][]): v is string {
  let i: number; for (i = 0; i < xs.length; i++) { const row = xs[i]; try { if (row.length ===
    0) { } } catch { return false; } } return typeof v === "string"; }

//// STC0083: right of an or
export function f(v: string | number, xs: string[][], n: number): v is string {
  const b = n > 1 || xs.length > 0; if (b) { const row = xs[0]; try { if (row.length === 0) { }
    } catch { return false; } } return typeof v === "string"; }

//// STC0083: hole made past the length
export function f(v: string | number, xs: string[][]): v is string {
  if (xs.length > 5) return typeof v === "string"; xs[9] = ["a"]; const r = xs[7]; try { if
    (r.length === 0) { } return typeof v === "string"; } catch { return false; } }
"#,
    );
}

fn lines(count: usize, line: &dyn Fn(usize) -> String) -> String {
    (0..count).fold(String::new(), |mut all, at| {
        let _ = writeln!(all, "  {}", line(at));
        all
    })
}

/// A `try` that reads the length of `row`.
fn read(row: &str) -> String {
    format!("try {{ if ({row}.length > 9) n = 1; }} catch {{ return false; }}")
}

fn guard(body: &str) -> String {
    format!(
        "export function f(v: string | number, xs: string[][], m: Record<string, string[]>): v is string {{\n  let n = 0;\n{body}  return typeof v === \"string\";\n}}\n"
    )
}

/// Each of `programs`, checked in bounded time.
fn check_in_time(programs: &[(&str, String)]) {
    for (what, source) in programs {
        let started = Instant::now();
        check(&format!("//// {what}\n{source}"));
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{what}: {:?}",
            started.elapsed()
        );
    }
}

/// Large guards of each walk: told of, or refused, in bounded time.
#[test]
fn the_indices_and_stores_of_large_guards_are_followed_in_bounded_time() {
    let members = (1..=300).fold("m0: xs[9]".to_string(), |mut all, at| {
        let _ = write!(all, ", m{at}: xs[0] ?? [\"a\"]");
        all
    });
    let programs = [
        (
            "ok: many tests of the index in one loop",
            guard(&format!(
                "  for (let i = 0; i < xs.length; i++) {{\n{}  }}\n",
                lines(300, &|at| format!(
                    "if (i > {at}) {{ const r = xs[i - {at}]; {} }}",
                    read("r")
                ))
            )),
        ),
        (
            "ok: many names that the index is compared with",
            guard(&format!(
                "{}  for (let i = 0; i < xs.length; i++) {{\n{}  const r = xs[i]; {} }}\n",
                lines(200, &|at| format!("const a{at} = xs.length - {};", at % 5)),
                lines(200, &|at| format!("if (i < a{at}) n = 2;")),
                read("r")
            )),
        ),
        (
            "ok: many pops and pushes",
            guard(&format!(
                "{}  const r = xs[0]; {}\n",
                lines(500, &|_| "xs.pop(); xs.push([\"a\"]);".to_string()),
                read("r")
            )),
        ),
        (
            "ok: steps in many branches",
            guard(&format!(
                "  let i = 0;\n  while (i < xs.length) {{\n{}  const r = xs[i]; {} i++; }}\n",
                lines(300, &|at| format!(
                    "if (n > {at}) i++; if (i >= xs.length) break;"
                )),
                read("r")
            )),
        ),
        (
            "STC0083: stores that store one another",
            guard(&format!(
                "  const o = {{ {members} }};\n{}  const r = o.m300; {}\n",
                lines(300, &|at| format!("o.m{} = o.m{at};", at + 1)),
                read("r")
            )),
        ),
        (
            "STC0083: stores that store one another, the last first",
            guard(&format!(
                "  const o = {{ {members} }};\n{}  const r = o.m300; {}\n",
                lines(300, &|at| format!("o.m{} = o.m{};", 300 - at, 299 - at)),
                read("r")
            )),
        ),
        (
            "ok: many objects, each held by a name",
            guard(&format!(
                "{}{}",
                lines(300, &|at| format!(
                    "const o{at} = {{ r: xs[{at}] ?? [\"a\"] }};"
                )),
                lines(300, &|at| format!("{{ const r = o{at}.r; {} }}", read("r")))
            )),
        ),
        (
            "ok: many functions that store",
            format!(
                "{}{}",
                lines(300, &|at| format!(
                    "function g{at}(o: {{ r: string[] }}, r: string[]): void {{ o.r = r; }}"
                )),
                guard(&format!(
                    "  const o = {{ r: [\"a\"] }};\n{}  const r = o.r; {}\n",
                    lines(300, &|at| format!("g{at}(o, xs[0] ?? [\"b\"]);")),
                    read("r")
                ))
            ),
        ),
    ];
    check_in_time(&programs);
}

/// [`the_indices_and_stores_of_large_guards_are_followed_in_bounded_time`], of what is given
/// to what it is read of, and of a count and the last by names.
#[test]
fn values_given_in_turn_in_large_guards_are_followed_in_bounded_time() {
    let programs = [
        (
            "STC0083: a record whose members are given one another",
            guard(&format!(
                "  if (m.a0 === undefined) return typeof v === \"string\";\n{}  const r = m.a300; {}\n",
                lines(300, &|at| format!("m.a{} = m.a{at};", at + 1)),
                read("r")
            )),
        ),
        (
            "ok: two members changed for each other, many times",
            guard(&format!(
                "  const o = {{ a: [\"a\"], b: [\"b\"] }};\n{}  const r = o.a; {}\n",
                lines(300, &|_| "{ const t = o.a; o.a = o.b; o.b = t; }"
                    .to_string()),
                read("r")
            )),
        ),
        (
            "STC0083: many functions that call one another, stored",
            format!(
                "{}{}",
                lines(100, &|at| format!(
                    "function g{at}(n: number): string[] {{ return n > 0 ? g{}(n - 1) : g{}(n - 2); }}",
                    (at + 1) % 100,
                    (at * 7) % 100
                )),
                guard(&lines(100, &|at| format!(
                    "const o{at} = {{ r: g{at}(3) }}; {{ const r = o{at}.r; {} }}",
                    read("r")
                )))
            ),
        ),
        (
            "ok: many counts and the last of each by names",
            guard(&format!(
                "{}{}",
                lines(150, &|at| format!(
                    "const m{at} = xs.length; const l{at} = m{at} - 1;"
                )),
                lines(150, &|at| format!(
                    "if (m{at} > 0) {{ const r = xs[l{}]; {} }}",
                    (at * 7) % 150,
                    read("r")
                ))
            )),
        ),
        (
            "ok: many patterns that are given elements",
            guard(&format!(
                "  const ys = [[\"a\"], [\"b\"]];\n{}  const r = ys[0]; {}\n",
                lines(300, &|_| "[ys[0], ys[1]] = [ys[1], ys[0]];".to_string()),
                read("r")
            )),
        ),
    ];
    check_in_time(&programs);
}
