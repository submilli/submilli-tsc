//! Which functions of its caller's a guard runs past which a row may be missing, and which objects
//! of the guard's own none of them has (PRF-301, D-1736 to D-1744; I-2906, I-2907), each beside
//! its right form.
//!
//! A case is a line `//// <verdict>: <what it tries>` and its program. Each verdict is what the
//! program gives in Node: `ok` where it is `false` of no `string`; but for the right guards that
//! stay refused, which have a test of their own.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fmt::Write as _;
use std::time::{Duration, Instant};

use common::{check_verdicts as check, check_verdicts_of_iterators, check_verdicts_of_package};

const PACKAGE: &str = r#"
//// STC0083: getter declared
export function f(v: string | number, x: { get n(): number }, o: { r: string[] }): v is string {
    const n = x.n; const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: getter of an exported class
export class X { get n(): number { return 1; } }
export function f(v: string | number, x: X, o: { r: string[] }): v is string { const n = x.n; const
    r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: getter after
export function f(v: string | number, x: { get n(): number }, o: { r: string[] }): v is string {
    const r = o.r; const n = x.n; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: plain member
export function f(v: string | number, x: { readonly n: number }, o: { r: string[] }): v is string {
    const n = x.n; const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: setter declared
export function f(v: string | number, x: { set n(k: number) }, o: { r: string[] }): v is string {
    x.n = 1; const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: template
export function f(v: string | number, x: { toString(): string }, o: { r: string[] }): v is string {
    const s = `${x}`; const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: template class
export class X { toString(): string { return ""; } }
export function f(v: string | number, x: X, o: { r: string[] }): v is string { const s = `${x}`;
    const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: template number
export function f(v: string | number, x: number, o: { r: string[] }): v is string { const s =
    `${x}`; const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: json declared
export function f(v: string | number, x: { a: number; toJSON(): string }, o: { r: string[] }):
    v is string { const s = JSON.stringify(x); const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: json
export function f(v: string | number, x: { a: number }, o: { r: string[] }): v is string { const s =
    JSON.stringify(x); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: next
export function f(v: string | number, x: Iterator<number>, o: { r: string[] }): v is string {
    x.next(); const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: override
export class A { m(): void { } }
export function f(v: string | number, x: A, o: { r: string[] }): v is string { x.m(); const r = o.r;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: override this
export class A { g(): void { } f(v: string | number, o: { r: string[] }): v is string { this.g();
    const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; } }

//// ok: private this
export class A { private g(): void { } f(v: string | number, o: { r: string[] }): v is string {
    this.g(); const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; } }

//// STC0083: module given
const M = { r: ["a"] };
export function f(v: string | number, h: (m: { r: string[] }) => void): v is string { h(M); const r
    = M.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: module not given
const M = { r: ["a"] };
export function f(v: string | number, h: () => void): v is string { h(); const r = M.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: module leaked
const M = { r: ["a"] };
export function leak(): { r: string[] } { return M; }
export function f(v: string | number, h: () => void): v is string { h(); const r = M.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: module exported
export const M = { r: ["a"] };
export function f(v: string | number, h: () => void): v is string { h(); const r = M.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: module in a list
const M = { r: ["a"] }; const L = [M];
export function f(v: string | number, h: (m: { r: string[] }[]) => void): v is string { h(L); const
    r = M.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: getter by a pattern
export function f(v: string | number, x: { get n(): number }, o: { r: string[] }): v is string {
    const { n } = x; const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: getter spread
export function f(v: string | number, x: { get n(): number }, o: { r: string[] }): v is string {
    const q = { ...x }; const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: string of
export function f(v: string | number, x: { toString(): string }, o: { r: string[] }): v is string {
    const q = String(x); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: concatenated
export function f(v: string | number, x: { toString(): string }, o: { r: string[] }): v is string {
    const q = "" + x; const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: private getter
export class A { private get n(): number { return 1; } f(v: string | number, o: { r: string[] }):
    v is string { const n = this.n; const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; } }

//// ok: getter of a class kept in
class A { get n(): number { return 1; } }
export function f(v: string | number, o: { r: string[] }): v is string { const n = new A().n; const
    r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: own list's next
export function f(v: string | number, xs: string[], o: { r: string[] }): v is string { const it =
    xs.values(); const n = it.next(); const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: list joined
export function f(v: string | number, xs: string[], o: { r: string[] }): v is string { const n =
    xs.join() + `${xs.length}`; const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: json within
export function f(v: string | number, x: { a: { toJSON(): string }[] }, o: { r: string[] }):
    v is string { const s = JSON.stringify(x); const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: made list
export function f(v: string | number, h: () => void): v is string { const o = { w: { r: ["a"] } };
    h(); const r = o.w.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }
"#;

/// A package's caller writes the getter, the setter, the `toString` and the `toJSON` that a type
/// declares, and has what the package gives out.
#[test]
fn the_caller_of_a_package_runs_what_a_type_declares_as_run() {
    check_verdicts_of_package(PACKAGE);
}

const UNSEEN: &str = r#"
//// STC0083: getter
export function f(v: string | number, x: { readonly n: number }, o: { r: string[] }): v is string {
    const n = x.n; const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }
const o: { r: string[] } = { r: ["a"] }; const p = o as { r?: string[] | undefined };
class X { get n(): number { p.r = undefined; return 1; } }
const b = f("a", new X(), o);

//// STC0083: setter
export function f(v: string | number, x: { n: number }, o: { r: string[] }): v is string { x.n = 1;
    const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }
const o: { r: string[] } = { r: ["a"] }; const p = o as { r?: string[] | undefined };
class X { get n(): number { return 1; } set n(k: number) { p.r = undefined; } }
const b = f("a", new X(), o);

//// STC0083: next
export function f(v: string | number, x: { next(): number }, o: { r: string[] }): v is string {
    x.next(); const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }
const o: { r: string[] } = { r: ["a"] }; const p = o as { r?: string[] | undefined };
const b = f("a", { next(): number { p.r = undefined; return 1; } }, o);

//// STC0083: toString
class S { toString(): string { p.r = undefined; return ""; } }
export function f(v: string | number, x: S, o: { r: string[] }): v is string { const s = `${x}`;
    const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }
const o: { r: string[] } = { r: ["a"] }; const p = o as { r?: string[] | undefined };
const b = f("a", new S(), o);

//// STC0083: toJSON
class S { a = 1; toJSON(): string { p.r = undefined; return ""; } }
export function f(v: string | number, x: { a: number }, o: { r: string[] }): v is string { const s =
    JSON.stringify(x); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }
const o: { r: string[] } = { r: ["a"] }; const p = o as { r?: string[] | undefined };
const b = f("a", new S(), o);

//// STC0083: override
class A { m(): void { } } class B extends A { m(): void { p.r = undefined; } }
export function f(v: string | number, x: A, o: { r: string[] }): v is string { x.m(); const r = o.r;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }
const o: { r: string[] } = { r: ["a"] }; const p = o as { r?: string[] | undefined };
const b = f("a", new B(), o);

//// STC0083: module given
const M = { r: ["a"] };
export function f(v: string | number, h: (m: { r: string[] }) => void): v is string { h(M); const r
    = M.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }
const b = f("a", (m) => { const p = m as { r?: string[] | undefined }; p.r = undefined; });

//// STC0083: module leaked
const M = { r: ["a"] };
function leak(): { r: string[] } { return M; }
export function f(v: string | number, h: () => void): v is string { h(); const r = M.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }
const b = f("a", () => { const p = leak() as { r?: string[] | undefined }; p.r = undefined; });

//// STC0083: module leaked, no call
const M = { r: ["a"] };
function leak(): { r: string[] } { return M; }
export function f(v: string | number): v is string { const r = M.r; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }
const p = leak() as { r?: string[] | undefined }; p.r = undefined;
const b = f("a");

//// STC0083: module in a list
const M = { r: ["a"] }; const L: { r: string[] }[] = [M];
export function f(v: string | number, h: (m: { r: string[] }[]) => void): v is string { h(L); const
    r = M.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }
const b = f("a", (m) => { const p = m[0]! as { r?: string[] | undefined }; p.r = undefined; });

//// STC0083: length
function put<T, K extends keyof T>(q: T, k: K, x: T[K]): void { q[k] = x; }
export function f(v: string | number, q: string[][]): v is string { put(q, "length", 5); for (const
    r of q) { try { r.length; } catch { return false; } } return typeof v === "string"; }
const b = f("a", []);

//// ok: getter after a read
export function f(v: string | number, x: { readonly n: number }, o: { r: string[] }): v is string {
    const r = o.r; const n = x.n; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: getter, tested
export function f(v: string | number, x: { readonly n: number }, o: { r: string[] }): v is string {
    const n = x.n; const r = o.r; if (r === undefined || r === null) return typeof v === "string";
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: setter, own object
export function f(v: string | number, o: { r: string[] }): v is string { const x = { n: 0 }; x.n =
    1; const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: list for of
export function f(v: string | number, x: number[], o: { r: string[] }): v is string { for (const y
    of x) { } const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// ok: list spread
export function f(v: string | number, x: number[], o: { r: string[] }): v is string { const y =
    [...x]; const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: template of a number
export function f(v: string | number, x: number, o: { r: string[] }): v is string { const s =
    `${x}`; const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: json of text
export function f(v: string | number, x: string, o: { r: string[] }): v is string { const s =
    JSON.stringify(x); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: method of a class that is not exported
class A { m(): void { } }
export function f(v: string | number, o: { r: string[] }): v is string { const x = new A(); x.m();
    const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: method of an exported class made there
export class A { m(): void { } }
export function f(v: string | number, o: { r: string[] }): v is string { const x = new A(); x.m();
    const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: private method of this
export class A { private g(): void { } f(v: string | number, o: { r: string[] }): v is string {
    this.g(); const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; } }

//// ok: hash method of this
export class A { #g(): void { } f(v: string | number, o: { r: string[] }): v is string { this.#g();
    const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; } }
"#;

/// What a read, a write, a text and JSON run of an object of the program's, and a method that a
/// subclass overrides.
#[test]
fn a_function_of_the_program_that_no_call_names_may_take_a_row_away() {
    check(UNSEEN);
}

const MODULES: &str = r#"
//// STC0083: module object given out by h
const M = { r: ["a"] };
export function f(v: string | number, h: (m: { r: string[] }) => void): v is string { h(M); const r
    = M.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: module object not given out
const M = { r: ["a"] };
export function f(v: string | number, h: () => void): v is string { h(); const r = M.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: module object leaked
const M = { r: ["a"] };
export function leak(): { r: string[] } { return M; }
export function f(v: string | number, h: () => void): v is string { h(); const r = M.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: exported module object
export const M = { r: ["a"] };
export function f(v: string | number, h: () => void): v is string { h(); const r = M.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: module obj into a list leaked
const M = { r: ["a"] }; const L = [M];
export function f(v: string | number, h: (m: { r: string[] }[]) => void): v is string { h(L); const
    r = M.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: exported const written by another
export const C = { r: ["a"] }; export function drop(): void { (C as { r: unknown }).r = undefined; }
export function f(v: string | number): v is string { const r = C.r; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: exported static
export class C { static r: string[] = ["a"]; }
export function f(v: string | number): v is string { const r = C.r; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: module list holding a caller's
const L: { r: string[] }[] = []; export function add(q: { r: string[] }): void { L.push(q); }
export function f(v: string | number, h: () => void): v is string { h(); for (const q of L) { const
    r = q.r; try { r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: static that is given out
class C { static rows: string[][] = [["a"]]; static all(): string[][] { return C.rows; } }
export function all(): string[][] { return C.all(); }
export function f(v: string | number, g: () => void): v is string { g(); for (const r of C.rows) {
    try { r.length; } catch { return false; } } return typeof v === "string"; }
"#;

/// An object of a module's is the caller's once it is given, given back or exported.
#[test]
fn what_a_module_gives_out_is_the_callers_too() {
    check(MODULES);
}

const GENERICS: &str = r#"
//// STC0083: mark within what a generic function makes
function wrap<T>(v: T): { v: NonNullable<T> } { return { v: v! }; }
export function f(v: string | number, x: string[] | undefined): v is string { const r = wrap(x).v;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: list of a mark
function wrap<T>(v: T): NonNullable<T>[] { return [v!]; }
export function f(v: string | number, x: string[] | undefined): v is string { for (const r of
    wrap(x)) { try { r.length; } catch { return false; } } return typeof v === "string"; }

//// ok: list of a mark, there
function wrap<T>(v: T): NonNullable<T>[] { return [v!]; }
export function f(v: string | number, x: string[]): v is string { for (const r of wrap(x)) { try {
    r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: map of a mark
function all<T>(v: T[]): NonNullable<T>[] { return v.map((x) => x!); }
export function f(v: string | number, x: (string[] | null)[]): v is string { for (const r of all(x))
    { try { r.length; } catch { return false; } } return typeof v === "string"; }

//// ok: map of a mark, there
function all<T>(v: T[]): NonNullable<T>[] { return v.map((x) => x!); }
export function f(v: string | number, x: string[][]): v is string { for (const r of all(x)) { try {
    r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: put a mark
function put<T>(q: { r: NonNullable<T> }, x: T): void { q.r = x!; }
export function f(v: string | number, o: { r: string[] }, x: string[] | undefined): v is string {
    put(o, x); const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// ok: put a mark, there
function put<T>(q: { r: NonNullable<T> }, x: T): void { q.r = x!; }
export function f(v: string | number, o: { r: string[] }, x: string[]): v is string { put(o, x);
    const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: push a mark
function put<T>(q: NonNullable<T>[], x: T): void { q.push(x!); }
export function f(v: string | number, o: string[][], x: string[] | undefined): v is string { put(o,
    x); for (const r of o) { try { r.length; } catch { return false; } } return typeof v ===
    "string"; }

//// ok: push a mark, there
function put<T>(q: NonNullable<T>[], x: T): void { q.push(x!); }
export function f(v: string | number, o: string[][], x: string[]): v is string { put(o, x); for
    (const r of o) { try { r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: get with a default, null
function get<T>(q: { r?: T }, d: T): T { return q.r === undefined ? d : q.r; }
export function f(v: string | number, o: { r?: string[] | null }): v is string { const r = get(o,
    [])!; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: get with a default
function get<T>(q: { r?: T }, d: T): T { return q.r === undefined ? d : q.r; }
export function f(v: string | number, o: { r?: string[] }): v is string { const r = get(o, [])!; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: class of a mark
class Box<T> { constructor(private v: T) { } get(): NonNullable<T> { return this.v!; } }
export function f(v: string | number, x: string[] | undefined): v is string { const r = new
    Box(x).get(); try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: class of a mark, there
class Box<T> { constructor(private v: T) { } get(): NonNullable<T> { return this.v!; } }
export function f(v: string | number, x: string[]): v is string { const r = new Box(x).get(); try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: field given a mark by a constructor
export class C { r: string[]; constructor(r: string[] | null) { this.r = r!; } }
export function f(v: string | number, c: C): v is string { const r = c.r; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: field given a mark, made there
class C { r: string[]; constructor(r: string[] | null) { this.r = r!; } }
export function f(v: string | number, x: string[] | null): v is string { const r = new C(x).r; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: length by a key
function put<T, K extends keyof T>(q: T, k: K, x: T[K]): void { q[k] = x; }
export function f(v: string | number, q: string[][]): v is string { put(q, "length", 5); for (const
    r of q) { try { r.length; } catch { return false; } } return typeof v === "string"; }

//// ok: put of a row
function put<T, K extends keyof T>(q: T, k: K, x: T[K]): void { q[k] = x; }
export function f(v: string | number, o: { r: string[] }): v is string { put(o, "r", []); const r =
    o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: name for a key by a text
export function f(v: string | number, q: Record<string, string[]>, xs: string[][]): v is string {
    q["a"] = []; for (const r of xs) { try { r.length; } catch { return false; } } return typeof v
    === "string"; }

//// STC0083: nn of a member
function nn<T>(q: { r: T }): NonNullable<T> { return q.r!; }
export function f(v: string | number, o: { r: string[] | undefined }): v is string { const r =
    nn(o); try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: nn of a member, there
function nn<T>(q: { r: T }): NonNullable<T> { return q.r!; }
export function f(v: string | number, o: { r: string[] }): v is string { const r = nn(o); try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: nn of a pattern
function nn<T>({ x }: { x: T }): NonNullable<T> { return x!; }
export function f(v: string | number, o: { x: string[] | undefined }): v is string { const r =
    nn(o); try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: nn of a pattern, there
function nn<T>({ x }: { x: T }): NonNullable<T> { return x!; }
export function f(v: string | number, o: { x: string[] }): v is string { const r = nn(o); try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: nn of a list
function nn<T>(xs: T[], d: NonNullable<T>): NonNullable<T> { return xs.length > 0 ? xs[0]! : d; }
export function f(v: string | number, xs: (string[] | null)[]): v is string { const r = nn(xs, []);
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: nn of a list, no test
function nn<T>(xs: T[], d: NonNullable<T>): NonNullable<T> { return xs[0]!; }
export function f(v: string | number, xs: (string[] | null)[]): v is string { const r = nn(xs, []);
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: four ids
function id<T>(x: T): T { return x; }
interface T1 { w: { w: { w: { w: { r: string[] } } } } }
export function f(v: string | number, o: T1): v is string { const r = id(id(id(id(o).w).w).w).w.r;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: four ids
function id<T>(x: T): T { return x; }
type T1 = { w: { w: { w: { w: { r: string[] } } } } }; type O1 = { w: { w: { w: { w: { r?: string[]
    } } } } };
export function f(v: string | number, o: O1): v is string { const r =
    id(id(id(id(o as T1).w).w).w).w.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: four ids b
function id<T>(x: T): T { return x; }
type W = { r: string[] };
export function f(v: string | number, o: { w: { r?: string[] } }): v is string { const r =
    id(id(id(id(o as { w: W })))).w.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: generic alias of a member
function nn<T>(q: { r: T }): NonNullable<T> { const y = q.r; return y!; }
export function f(v: string | number, o: { r: string[] | undefined }): v is string { const r =
    nn(o); try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: generic narrowed
function nn<T>(q: { r: T }, d: NonNullable<T>): NonNullable<T> { const y = q.r; return y ===
    undefined || y === null ? d : y; }
export function f(v: string | number, o: { r: string[] | undefined }): v is string { const r = nn(o,
    []); try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: two generics
function a<T>(q: { r: T }): NonNullable<T> { return q.r!; }
function b2<U>(q: { r: U }): NonNullable<U> { return a(q); }
export function f(v: string | number, o: { r: string[] | undefined }): v is string { const r =
    b2(o); try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: two generics
function a<T>(q: { r: T }): NonNullable<T> { return q.r!; }
function b2<U>(q: { r: U }): NonNullable<U> { return a(q); }
export function f(v: string | number, o: { r: string[] }): v is string { const r = b2(o); try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: generic of another call
function nn<T>(q: { r: T }): NonNullable<T> { return q.r!; }
export function f(v: string | number, o: { r: string[] }, p: { r: number | undefined }): v is string
    { const n = nn(o); const r = n; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: reduce of a mark
function last<T>(v: T[], d: NonNullable<T>): NonNullable<T> { return v.reduce((a: NonNullable<T>,
    x) => x!, d); }
export function f(v: string | number, x: (string[] | null)[]): v is string { const r = last(x, []);
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: generic arrow const
const nn = <T>(q: { r: T }): NonNullable<T> => q.r!;
export function f(v: string | number, o: { r: string[] | undefined }): v is string { const r =
    nn(o); try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: key of a number
function put<T, K extends keyof T>(q: T, k: K, x: T[K]): void { q[k] = x; }
export function f(v: string | number, q: string[][]): v is string { put(q, 5, []); for (const r of
    q) { try { r.length; } catch { return false; } } return typeof v === "string"; }

//// ok: generic list, own
function put<T, K extends keyof T>(q: T, k: K, x: T[K]): void { q[k] = x; }
export function f(v: string | number, o: { n: number }, q: string[][]): v is string { put(o, "n",
    5); for (const r of q) { try { r.length; } catch { return false; } } return typeof v ===
    "string"; }
"#;

/// A generic function makes, stores and gives back what a mark says is there: each call says of what.
#[test]
fn a_mark_within_a_generic_function_is_what_its_calls_say() {
    check(GENERICS);
}

const FIELDS: &str = r#"
//// ok: field given by a constructor
export class C { r: string[]; constructor(r: string[]) { this.r = r; } }
export function f(v: string | number, c: C): v is string { const r = c.r; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// ok: field given or a default
export class C { r: string[]; constructor(r: string[] | null) { this.r = r ?? []; } }
export function f(v: string | number, c: C): v is string { const r = c.r; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: computed field
export class C { ["r"]: string[] = null!; }
export function f(v: string | number, c: C): v is string { const r = c.r; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// ok: computed field
export class C { ["r"]: string[] = []; }
export function f(v: string | number, c: C): v is string { const r = c.r; try { if (r.length > 3) {
    } } catch { return false; } return typeof v === "string"; }

//// STC0083: class given to a let of a literal
export class C { r: string[] = null!; }
export function f(v: string | number, c: C): v is string { let q = { r: ["a"] }; q = c; const r =
    q.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: class given to a let of a literal
export class C { r: string[] = []; }
export function f(v: string | number, c: C): v is string { let q = { r: ["a"] }; q = c; const r =
    q.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: inherited field
export class C { r: string[] = null!; } export class D extends C { z = 1; }
export function f(v: string | number, o: { r: string[]; z: number }): v is string { const r = o.r;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: inherited field
export class C { r: string[] = []; } export class D extends C { z = 1; }
export function f(v: string | number, o: { r: string[]; z: number }): v is string { const r = o.r;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: no subclass has it
export class C { r: string[] = null!; }
export function f(v: string | number, o: { r: string[]; z: number }): v is string { const r = o.r;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: null field of a class that no one makes
class C { r: string[] = null!; m(): void { this.r = []; } }
export function f(v: string | number, o: { r: string[] }): v is string { const r = o.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: null field of a class that is made
class C { r: string[] = null!; m(): void { this.r = []; } }
export function mk(): { r: string[] } { return new C(); }
export function f(v: string | number, o: { r: string[] }): v is string { const r = o.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }
"#;

/// What a constructor gives a field, a computed name, a class that extends it, and one that no one
/// makes.
#[test]
fn a_field_is_given_by_its_constructor_and_read_of_each_class_that_has_it() {
    check(FIELDS);
}

const COPIES: &str = r#"
//// STC0083: map gives the list
export function f(v: string | number, xs: string[], p: (x: string, i: number, all:
    string[]) => string[]): v is string { for (const r of xs.slice().map(p)) { try { r.length; }
    catch { return false; } } return typeof v === "string"; }

//// ok: map gives no list
export function f(v: string | number, xs: string[], p: (x: string) => string[]): v is string { for
    (const r of xs.slice().map((x) => p(x))) { try { r.length; } catch { return false; } }
    return typeof v === "string"; }

//// STC0083: default of a shorthand
export function f(v: string | number, z: { q?: { r: string[] } }, o: { r?: string[] }): v is string
    { let q: { r: string[] } = { r: [] }; ({ q = o as { r: string[] } } = z); const r = q.r; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: default of a shorthand
export function f(v: string | number, z: { q?: { r: string[] } }, o: { r: string[] }): v is string {
    let q: { r: string[] } = { r: [] }; ({ q = o } = z); const r = q.r; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// STC0083: closure shortens a copy
export function f(v: string | number, xs: string[], g: (c: () => void) => void, p: (x:
    string) => string[]): v is string { const c = xs.slice(); g(() => { c.pop(); }); for (const r of
    c.map(p)) { try { r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: closure shifts a copy
export function f(v: string | number, xs: string[], g: (c: () => void) => void, p: (x:
    string) => string[]): v is string { const c = xs.slice(); g(() => { c.shift(); }); for (const r
    of c.map(p)) { try { r.length; } catch { return false; } } return typeof v === "string"; }

//// ok: copy mapped
export function f(v: string | number, xs: string[], g: () => void, p: (x: string) => string[]):
    v is string { const c = xs.slice(); g(); for (const r of c.map(p)) { try { r.length; } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: copy of nothing
export function f(v: string | number, o: { w?: { r: string[] } }): v is string { const r = { ...o.w!
    }.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: copy of no element
export function f(v: string | number, xs: { r: string[] }[]): v is string { const r = { ...xs[5]!
    }.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: copy of a cast
export function f(v: string | number, o: { w?: { r: string[] } }): v is string { const r = {
    ...(o as { w: { r: string[] } }).w }.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: assign of a cast
export function f(v: string | number, o: { w?: { r: string[] } }): v is string { const r =
    Object.assign({ k: 1 }, (o as { w: { r: string[] } }).w).r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// ok: copy
export function f(v: string | number, o: { w: { r: string[] } }): v is string { const r = { ...o.w
    }.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: copy tested
export function f(v: string | number, o: { w?: { r: string[] } }): v is string { if (o.w ===
    undefined) return typeof v === "string"; const r = { ...o.w }.r; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: assign
export function f(v: string | number, o: { w: { r: string[] } }): v is string { const r =
    Object.assign({ k: 1 }, o.w).r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: filled ids mapped
export function f(v: string | number, s: string, h: (x: string) => string[]): v is string { const
    ids: string[] = []; ids.push(s); for (const r of ids.map(h)) { try { r.length; } catch {
    return false; } } return typeof v === "string"; }

//// STC0083: filled ids mapped, given
export function f(v: string | number, s: string, g: (x: string[]) => void, h: (x:
    string) => string[]): v is string { const ids: string[] = []; ids.push(s); g(ids); for (const r
    of ids.map(h)) { try { r.length; } catch { return false; } } return typeof v === "string"; }

//// ok: copied before the call in one
export function f(v: string | number, xs: string[][], h: () => string[]): v is string { for (const r
    of [...xs, h()]) { try { r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: copied past the call in one
export function f(v: string | number, xs: string[][], h: () => string[]): v is string { for (const r
    of [h(), ...xs]) { try { r.length; } catch { return false; } } return typeof v === "string"; }

//// ok: argument copied before the call
function g(o: { r: string[] }, n: number): string[] { return o.r; }
export function f(v: string | number, o: { r: string[] }, h: () => number): v is string { const r =
    g({ ...o }, h()); try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: argument copied past the call
function g(n: number, o: { r: string[] }): string[] { return o.r; }
export function f(v: string | number, o: { r: string[] }, h: () => number): v is string { const r =
    g(h(), { ...o }); try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: map of a copy within a loop
export function f(v: string | number, n: number, c: string[], p: (x: string) => string[]):
    v is string { for (let i = 0; i < n; i++) { for (const r of [...c].map(p)) { try { r.length; }
    catch { return false; } } } return typeof v === "string"; }

//// ok: Array.from by
export function f(v: string | number, xs: string[], p: (x: string) => string[]): v is string { for
    (const r of Array.from(xs, p)) { try { r.length; } catch { return false; } } return typeof v ===
    "string"; }

//// ok: map by the caller's, undefined tested
export function f(v: string | number, xs: string[], p: (x: string) => string[]): v is string { for
    (const r of xs.map(p)) { if (r === undefined) continue; try { r.length; } catch { return false;
    } } return typeof v === "string"; }

//// ok: map gives no list no call
export function f(v: string | number, xs: { r: string[] }[]): v is string { for (const r of
    xs.map((x) => x.r)) { try { r.length; } catch { return false; } } return typeof v === "string";
    }

//// STC0083: map inline takes own
export function f(v: string | number, xs: string[], p: (x: string) => string[]): v is string { const
    c = xs.slice(); for (const r of c.map((x) => { c.pop(); return p(x); })) { try { r.length; }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: map inline takes own by the caller
export function f(v: string | number, xs: string[], p: (x: string) => string[]): v is string { for
    (const r of xs.map((x) => p(x))) { try { r.length; } catch { return false; } } return typeof v
    === "string"; }

//// STC0083: map inline closure given takes
export function f(v: string | number, xs: string[], g: (d: () => void) => void, p: (x:
    string) => string[]): v is string { const c = xs.slice(); g(() => { c.pop(); }); for (const r of
    c.map((x) => p(x))) { try { r.length; } catch { return false; } } return typeof v === "string";
    }

//// ok: flatMap by the caller's
export function f(v: string | number, xs: string[], p: (x: string) => string[]): v is string { for
    (const r of xs.flatMap((x) => [p(x)])) { try { r.length; } catch { return false; } }
    return typeof v === "string"; }
"#;

/// A list that `map` goes over while an element is taken from it, a copy of nothing, and what is
/// copied before the caller's function is run.
#[test]
fn a_copy_is_of_what_was_there_when_it_was_made() {
    check(COPIES);
}

const COPIED_BACK: &str = r#"
//// ok: the one call is tested before
type R = { r: string[] };
export function cp(q: R[]): R { return { ...q[0] }; }
export function f(v: string | number, xs: R[]): v is string { if (xs.length < 1) return typeof v
    === "string"; const r = cp(xs).r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: the one call, no test
type R = { r: string[] };
export function cp(q: R[]): R { return { ...q[0] }; }
export function f(v: string | number, xs: R[]): v is string { const r = cp(xs).r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: another index than the test tells of
type R = { r: string[] };
export function cp(q: R[]): R { return { ...q[1] }; }
export function f(v: string | number, xs: R[]): v is string { if (xs.length < 1) return typeof v
    === "string"; const r = cp(xs).r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: another call with no test, not read
type R = { r: string[] };
export function cp(q: R[]): R { return { ...q[0] }; }
export function f(v: string | number, xs: R[], ys: R[]): v is string { cp(ys); if (xs.length < 1)
    return typeof v === "string"; const r = cp(xs).r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: another call with no test, read
type R = { r: string[] };
export function cp(q: R[]): R { return { ...q[0] }; }
export function f(v: string | number, xs: R[], ys: R[]): v is string { if (xs.length < 1)
    return typeof v === "string"; cp(xs); const r = cp(ys).r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: either of two calls
type R = { r: string[] };
export function cp(q: R[]): R { return { ...q[0] }; }
export function f(v: string | number, xs: R[], ys: R[]): v is string { if (xs.length < 1)
    return typeof v === "string"; const r = (xs.length > 5 ? cp(xs) : cp(ys)).r; try { if (r.length
    > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: the list is shortened before the call
type R = { r: string[] };
export function cp(q: R[]): R { return { ...q[0] }; }
export function f(v: string | number, xs: R[]): v is string { if (xs.length < 1) return typeof v
    === "string"; xs.pop(); const r = cp(xs).r; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// ok: the list is shortened past the call
type R = { r: string[] };
export function cp(q: R[]): R { return { ...q[0] }; }
export function f(v: string | number, xs: R[]): v is string { if (xs.length < 1) return typeof v
    === "string"; const o = cp(xs); xs.pop(); const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: the function shortens the list
type R = { r: string[] };
export function cp(q: R[]): R { q.pop(); return { ...q[0] }; }
export function f(v: string | number, xs: R[]): v is string { if (xs.length < 1) return typeof v
    === "string"; const r = cp(xs).r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: by a name in the function
type R = { r: string[] };
export function cp(q: R[]): R { const o = { ...q[0] }; return o; }
export function f(v: string | number, xs: R[]): v is string { if (xs.length < 1) return typeof v
    === "string"; const r = cp(xs).r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: by Object.assign
type R = { r: string[] };
export function cp(q: R[]): R { return Object.assign({}, q[0]); }
export function f(v: string | number, xs: R[]): v is string { if (xs.length < 1) return typeof v
    === "string"; const r = cp(xs).r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: by Object.assign, no test
type R = { r: string[] };
export function cp(q: R[]): R { return Object.assign({}, q[0]); }
export function f(v: string | number, xs: R[]): v is string { const r = cp(xs).r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: the function tests the row
type R = { r: string[] };
export function cp(q: R[]): R { if (q[0] === undefined) return { r: [] }; return { ...q[0] }; }
export function f(v: string | number, xs: R[]): v is string { const r = cp(xs).r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: the parameter itself
type R = { r: string[] };
export function cp(q: R): R { return { ...q }; }
export function f(v: string | number, xs: R[]): v is string { if (xs.length < 1) return typeof v
    === "string"; const r = cp(xs[0]).r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: the parameter itself, given what is missing
type R = { r: string[] };
export function cp(q: R): R { return { ...q }; }
export function f(v: string | number, xs: R[]): v is string { const r = cp(xs[5]!).r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: kept by the module
type R = { r: string[] };
const M: { w: R } = { w: { r: ["m"] } };
export function cp(q: R[]): R { return { ...q[0] }; }
export function f(v: string | number, xs: R[]): v is string { if (xs.length < 1) return typeof v
    === "string"; M.w = cp(xs); const r = M.w.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: kept by the module from a call of another function
type R = { r: string[] };
const M: { w: R } = { w: { r: ["m"] } };
export function cp(q: R[]): R { return { ...q[0] }; }
export function set(q: R[]): void { M.w = cp(q); }
export function f(v: string | number, xs: R[]): v is string { if (xs.length < 1) return typeof v
    === "string"; cp(xs); const r = M.w.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: a call within a function that the guard calls
type R = { r: string[] };
export function cp(q: R[]): R { return { ...q[0] }; }
function late(k: R, q: R[]): void { k.r = cp(q).r; }
export function f(v: string | number, xs: R[], ys: R[]): v is string { if (xs.length < 1)
    return typeof v === "string"; const o = cp(xs); late(o, ys); const r = o.r; try { if (r.length
    > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: what an earlier call left in a name of the module
type R = { r: string[] };
let M: R = { r: ["m"] };
function cp(q: R[]): R { const p = M; M = { ...q[0] }; return p; }
export function f(v: string | number, xs: R[], ys: R[]): v is string { cp(ys); if (xs.length < 1)
    return typeof v === "string"; const r = cp(xs).r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: what an earlier call left in a name of the guard
type R = { r: string[] };
export function f(v: string | number, xs: R[], ys: R[]): v is string { let k: R = { r: ["m"] };
    const cp = (q: R[]): R => { const p = k; k = { ...q[0] }; return p; }; cp(ys); if (xs.length <
    1) return typeof v === "string"; const r = cp(xs).r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: by a variable of the function that is given it
type R = { r: string[] };
function cp(q: R[]): R { let p: R = { r: [] }; p = { ...q[0] }; return p; }
export function f(v: string | number, xs: R[], ys: R[]): v is string { cp(ys); if (xs.length < 1)
    return typeof v === "string"; const r = cp(xs).r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: a mark of what a pattern takes of a literal
type R = { r: string[] };
export function f(v: string | number, xs: R[]): v is string { const [q0] = [{ r: ["a"] }]; const r
    = { ...q0! }.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: a mark of what a pattern takes of a literal, missing there
type R = { r: string[] };
export function f(v: string | number, xs: R[]): v is string { const [q0] = [undefined as R |
    undefined]; const r = { ...q0! }.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }
"#;

/// A copy that a function gives back is of what was there at the call that gives it (D-1741).
#[test]
fn a_copy_that_a_call_gives_back_is_told_by_that_call() {
    check(COPIED_BACK);
}

const GIVEN_BACK: &str = r#"
//// STC0083: by a callback
type O = { s: string; t: string };
function first(q: string[]): string { return q[0]; }
function text(o: O): string { return o.s; }
function each(q: number[], g: (x: number) => void): void { for (const x of q) { g(x); } }
export function f(v: string | number, q: string[]): v is string { const o: O = { s: "a", t: "b" };
    each([1], () => { o.s = first(q); }); try { if (text(o).length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// ok: by a callback, past a test
type O = { s: string; t: string };
function first(q: string[]): string { return q[0]; }
function text(o: O): string { return o.s; }
function each(q: number[], g: (x: number) => void): void { for (const x of q) { g(x); } }
export function f(v: string | number, q: string[]): v is string { const o: O = { s: "a", t: "b" };
    each([1], () => { if (q.length > 0) { o.s = first(q); } }); try { if (text(o).length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: beside a call that another member is given
type O = { s: string; t: string };
function first(q: string[]): string { return q[0]; }
function text(o: O): string { return o.s; }
function each(q: number[], g: (x: number) => void): void { for (const x of q) { g(x); } }
export function f(v: string | number, q: string[]): v is string { const o: O = { s: "a", t: "b" };
    each([1], () => { o.s = q[0]; o.t = first(q); }); try { if (text(o).length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: into an object of the caller, past a callback
type O = { s: string; t: string };
function first(q: string[]): string { return q[0]; }
function text(o: O): string { return o.s; }
function each(q: number[], g: (x: number) => void): void { for (const x of q) { g(x); } }
export function f(v: string | number, q: string[], o: O): v is string { let z = 0; each([1], (x) =>
    { z += x; }); o.s = first(q); try { if (text(o).length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: into an object of the caller
type O = { s: string; t: string };
function first(q: string[]): string { return q[0]; }
function text(o: O): string { return o.s; }
export function f(v: string | number, q: string[], o: O): v is string { o.s = first(q); try { if
    (text(o).length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: into an object of the caller, past a test
type O = { s: string; t: string };
function first(q: string[]): string { return q[0]; }
function text(o: O): string { return o.s; }
export function f(v: string | number, q: string[], o: O): v is string { if (q.length > 0) { o.s =
    first(q); } try { if (text(o).length > 3) { } } catch { return false; } return typeof v ===
    "string"; }
"#;

/// What a call gives back that is missing is so where another call reads the member that it is stored
/// in: the stores are found while the calls are asked of.
#[test]
fn what_a_call_gives_a_member_is_what_another_call_reads() {
    check(GIVEN_BACK);
}

const BY_CALLBACKS: &str = r#"
//// STC0083: a copy of what is missing
type R = { r: string[] };
function run(g: () => R): R { return g(); }
export function f(v: string | number, xs: R[]): v is string { const r = run(() => ({ ...xs[0]
    })).r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a cast
type R = { r: string[] };
function run(g: () => R): R { return g(); }
export function f(v: string | number, xs: R[]): v is string { const r = run(() => ({} as R)).r; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a literal
type R = { r: string[] };
function run(g: () => R): R { return g(); }
export function f(v: string | number, xs: R[]): v is string { const r = run(() => ({ r: ["a"]
    })).r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a function of a name
type R = { r: string[] };
function run(g: () => R): R { return g(); }
function mk(): R { return {} as R; }
export function f(v: string | number, xs: R[]): v is string { const r = run(mk).r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a function of a name, whole
type R = { r: string[] };
function run(g: () => R): R { return g(); }
function mk(): R { return { r: [] }; }
export function f(v: string | number, xs: R[]): v is string { const r = run(mk).r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a function of a const
type R = { r: string[] };
function run(g: () => R): R { return g(); }
export function f(v: string | number, xs: R[]): v is string { const o: R = { ...xs[0] }; const m =
    (): R => o; const r = run(m).r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: given on
type R = { r: string[] };
function run(g: () => R): R { return g(); }
function two(k: () => R): R { return run(k); }
export function f(v: string | number, xs: R[]): v is string { const r = two(() => ({} as R)).r; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: given on, whole
type R = { r: string[] };
function run(g: () => R): R { return g(); }
function two(k: () => R): R { return run(k); }
export function f(v: string | number, xs: R[]): v is string { const r = two(() => ({ r: ["a"]
    })).r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: copied by the function that is given it
type R = { r: string[] };
function run(g: () => R): R { return { ...g() }; }
function two(k: () => R): R { return run(k); }
export function f(v: string | number, xs: R[]): v is string { const r = two(() => xs[0]).r; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: with what the function is given beside it
type R = { r: string[] };
function cp(q: R[]): R { return { ...q[0] }; }
function run(g: (q: R[]) => R, q: R[]): R { return g(q); }
export function f(v: string | number, xs: R[]): v is string { const r = run(cp, xs).r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: of a generic function
type R = { r: string[] };
function run<U>(g: () => U): U { return g(); }
export function f(v: string | number, xs: R[]): v is string { const r = run(() => ({} as R)).r; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: of a generic function, whole
type R = { r: string[] };
function run<U>(g: () => U): U { return g(); }
export function f(v: string | number, xs: R[]): v is string { const r = run(() => ({ r: ["a"]
    })).r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: kept by an object first
type R = { r: string[] };
function run(g: () => R): R { return g(); }
export function f(v: string | number, xs: R[]): v is string { const o: { w: R } = { w: { r: [] } };
    o.w = run(() => ({} as R)); const r = o.w.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: kept by the module from a call of another function
type R = { r: string[] };
const M: { w: R } = { w: { r: ["m"] } };
function run(g: () => R): R { return g(); }
export function set(): void { M.w = run(() => ({} as R)); }
export function f(v: string | number, xs: R[]): v is string { run(() => ({ r: ["a"] })); const r =
    M.w.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a function that is called where it is written
type R = { r: string[] };
export function f(v: string | number, xs: R[]): v is string { const r = (() => ({ ...xs[0] }))().r;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: a function that is called where it is written, past a test
type R = { r: string[] };
export function f(v: string | number, xs: R[]): v is string { if (xs.length < 1) return typeof v
    === "string"; const r = (() => ({ ...xs[0] }))().r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: a function of a name that map calls
type R = { r: string[] };
function cp(q: R[]): R { return { ...q[0] }; }
export function f(v: string | number, zs: R[][]): v is string { if (zs.length < 1) return typeof v
    === "string"; const r = zs.map(cp)[0].r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: a function of a name that map calls, whole
type R = { r: string[] };
function cp(q: R): R { return { ...q }; }
export function f(v: string | number, zs: R[]): v is string { if (zs.length < 1) return typeof v
    === "string"; const r = zs.map(cp)[0].r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }
"#;

/// A row of what a function of the program's own gives, that another calls, is what it gives.
#[test]
fn what_a_callback_gives_back_is_followed() {
    check(BY_CALLBACKS);
}

const CASTS: &str = r#"
//// ok: by a sibling that must be there
export function f(v: string | number, o: { r: string[]; b: number }, p: { r: number; q?: number }):
    v is string { p.q = undefined; const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: sibling of a kind
export function f(v: string | number, o: { k: "a"; r: string[] }, p: { k: "b"; r?: number }):
    v is string { p.r = undefined; const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: read three down one type
interface M { n: M; r: string[] }
export function f(v: string | number, o: M): v is string { const r = o.n.n.n.r; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: cast of a union
export function f(v: string | number, o: { a: number } | { w: { r?: string[] } }): v is string {
    const r = (o as { w: { r: string[] } }).w.r; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// STC0083: cast of object
export function f(v: string | number, o: object): v is string { const r = (o as { w: { r: string[] }
    }).w.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: cast to a subclass
export class A { a = 1; } export class B extends A { w: { r: string[] } = { r: [] }; }
export function f(v: string | number, o: A): v is string { const r = (o as B).w.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: cast of what names it
export function f(v: string | number, o: { w: { r: string[] }; a: number }): v is string { const r =
    (o as { w: { r: string[] } }).w.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: cast read three down b
type M = { n: M | null; r: string[] }; type L = { n: L | null; r?: string[] };
export function f(v: string | number, o: L): v is string { const r = (o as M).n!.n!.n!.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: cast read three down c
type M = { n: M; r: string[] }; type L = { n: L; r?: string[] };
export function f(v: string | number, o: L): v is string { const m = o as M; const r = m.n.n.n.r;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: cast read one down
type M = { n: M; r: string[] }; type L = { n: L; r?: string[] };
export function f(v: string | number, o: L): v is string { const m = o as M; const r = m.n.r; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: own cast of a sibling
export function f(v: string | number, o: { r: string[]; b: number; a: number }): v is string { const
    p = o as unknown as { r?: number | undefined; a: number }; p.r = undefined; const r = o.r; try {
    if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: own cast of a sibling, in place
export function f(v: string | number, o: { r: string[]; b: number; a: number }): v is string {
    (o as unknown as { r?: number | undefined; a: number }).r = undefined; const r = o.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: own cast of a record
export function f(v: string | number, xs: string[][]): v is string { const q =
    xs as unknown as Record<string, string[]>; q["7"] = []; for (const r of xs) { try { r.length; }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: let literal list
export class C { r: string[] = null!; }
export function f(v: string | number, c: C): v is string { const q = [{ r: ["a"] }]; q.push(c); for
    (const x of q) { const r = x.r; try { r.length; } catch { return false; } } return typeof v ===
    "string"; }

//// STC0083: own cast given
function un(p: { r?: number | undefined; a: number }): void { p.r = undefined; }
export function f(v: string | number, o: { r: string[]; b: number; a: number }): v is string {
    un(o as unknown as { r?: number | undefined; a: number }); const r = o.r; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// ok: siblings of two types
export function f(v: string | number, o: { r: string[]; b: number }, p: { r?: number | undefined; a:
    number }): v is string { p.r = undefined; const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }
"#;

/// A cast of what does not name what holds the row, and an object that a cast gives two types.
#[test]
fn a_cast_that_names_no_holder_tells_nothing_of_its_row() {
    check(CASTS);
}

const MEMBERS: &str = r#"
//// ok: hash member only its class writes
class C { #rows: string[][] = []; add(r: string[]): void { this.#rows.push(r); } f(v: string |
    number, h: () => void): v is string { h(); for (const r of this.#rows) { try { r.length; } catch
    { return false; } } return typeof v === "string"; } }

//// ok: private member only its class writes
class C { private rows: string[][] = []; add(r: string[]): void { this.rows.push(r); } f(v: string |
    number, h: () => void): v is string { h(); for (const r of this.rows) { try { r.length; } catch
    { return false; } } return typeof v === "string"; } }

//// STC0083: hash member given out
class C { #rows: string[][] = []; all(): string[][] { return this.#rows; } f(v: string | number, h:
    () => void): v is string { h(); for (const r of this.#rows) { try { r.length; } catch {
    return false; } } return typeof v === "string"; } }

//// STC0083: hash member given to h
class C { #rows: string[][] = []; f(v: string | number, h: (r: string[][]) => void): v is string {
    h(this.#rows); for (const r of this.#rows) { try { r.length; } catch { return false; } }
    return typeof v === "string"; } }

//// STC0083: hash member that is given a caller's
class C { #rows: string[][] = []; set(r: string[][]): void { this.#rows = r; } f(v: string | number,
    h: () => void): v is string { h(); for (const r of this.#rows) { try { r.length; } catch {
    return false; } } return typeof v === "string"; } }

//// STC0083: public member
class C { rows: string[][] = []; f(v: string | number, h: () => void): v is string { h(); for (const
    r of this.rows) { try { r.length; } catch { return false; } } return typeof v === "string"; } }

//// ok: exported class hash
export class C { #rows: string[][] = []; add(s: string): void { this.#rows.push(s.split(",")); }
    f(v: string | number, h: () => void): v is string { h(); for (const r of this.#rows) { try {
    r.length; } catch { return false; } } return typeof v === "string"; } }

//// STC0083: constructor's parameter
class C { constructor(private rows: string[][]) { } f(v: string | number, h: () => void):
    v is string { h(); for (const r of this.rows) { try { r.length; } catch { return false; } }
    return typeof v === "string"; } }

//// ok: constructor's private text
class C { constructor(private r: string) { } f(v: string | number, h: () => void): v is string {
    h(); const r = this.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; } }

//// ok: constructor's private function
class C { constructor(private g: () => void, private s: { r: string[] }) { } f(v: string | number):
    v is string { const r = this.s.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; } }

//// ok: static hash
class C { static #rows: string[][] = []; static f(v: string | number, h: () => void): v is string {
    h(); for (const r of C.#rows) { try { r.length; } catch { return false; } } return typeof v ===
    "string"; } }

//// ok: static private
export class C { private static rows: string[][] = []; static f(v: string | number, h: () => void):
    v is string { h(); for (const r of C.rows) { try { r.length; } catch { return false; } }
    return typeof v === "string"; } }

//// STC0083: class method gives this
class P { r: string[] = ["a"]; me(): P { return this; } }
export function f(v: string | number, g: (q: P) => void): v is string { const o = new P();
    g(o.me()); const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// STC0083: class getter gives this
class P { r: string[] = ["a"]; get me(): P { return this; } }
export function f(v: string | number, g: (q: P) => void): v is string { const o = new P(); g(o.me);
    const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: class setter keeps it
class P { k: { r: string[] } | null = null; set me(q: { r: string[] }) { kept.push(q); } }
const kept: { r: string[] }[] = [];
export function last(): { r: string[] } | undefined { return kept.pop(); }
export function f(v: string | number, g: () => void): v is string { const p = new P(); const o = {
    r: ["a"] }; p.me = o; g(); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: class with toString that gives it
let k: P | null = null;
class P { r: string[] = ["a"]; toString(): string { k = this; return ""; } }
export function last(): P | null { return k; }
export function f(v: string | number, g: () => void): v is string { const o = new P(); const s =
    `${o}`; g(); const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof
    v === "string"; }

//// STC0083: base class keeps it
const all: B[] = []; export function last(): B { return all[0]!; }
class B { r: string[] = ["a"]; constructor() { all.push(this); } }
class D extends B { }
export function f(v: string | number, g: () => void): v is string { const o = new D(); g(); const r
    = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: private by a text
export class C { private rows: string[][] = []; f(v: string | number, h: () => void): v is string {
    h(); for (const r of this.rows) { try { r.length; } catch { return false; } } return typeof v
    === "string"; } }
export function all(c: C): string[][] { return c["rows"]; }

//// STC0083: hash by a pattern
export class C { #rows: string[][] = []; all(): string[][][] { const q = [this.#rows]; return q; }
    f(v: string | number, h: () => void): v is string { h(); for (const r of this.#rows) { try {
    r.length; } catch { return false; } } return typeof v === "string"; } }

//// STC0083: private by a pattern
export class C { private rows: string[][] = []; all(): string[][] { const { rows } = this;
    return rows; } f(v: string | number, h: () => void): v is string { h(); for (const r of
    this.rows) { try { r.length; } catch { return false; } } return typeof v === "string"; } }
"#;

/// A private member, whose class gives it to no other.
#[test]
fn what_only_its_class_writes_no_function_of_the_callers_does() {
    check(MEMBERS);
}

const HELD: &str = r#"
//// ok: deep own object
export function f(v: string | number, h: () => void): v is string { const o = { w: { r: ["a"] } };
    h(); const r = o.w.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: deep own object with a caller's
export function f(v: string | number, p: { r: string[] }, h: () => void): v is string { const o = {
    w: p }; h(); const r = o.w.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: deep own object given
export function f(v: string | number, h: (x: { r: string[] }) => void): v is string { const o = { w:
    { r: ["a"] } }; h(o.w); const r = o.w.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: deep own object by a name
export function f(v: string | number, h: () => void): v is string { const o = { w: { r: ["a"] } };
    const q = o.w; h(); const r = q.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: deep own by a name given
export function f(v: string | number, h: (x: { r: string[] }) => void): v is string { const o = { w:
    { r: ["a"] } }; const q = o.w; h(q); const r = o.w.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: elements of own list
export function f(v: string | number, h: () => void): v is string { const cs = [{ r: ["a"] }]; h();
    for (const c of cs) { const r = c.r; try { r.length; } catch { return false; } } return typeof v
    === "string"; }

//// ok: elements of own list of a map
export function f(v: string | number, s: string, h: () => void): v is string { const cs =
    s.split(",").map((x) => ({ k: x, r: x.split("=") })); h(); for (const c of cs) { const r = c.r;
    try { r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: elements of own list given
export function f(v: string | number, h: (x: { r: string[] }) => void): v is string { const cs = [{
    r: ["a"] }]; h(cs[0]!); for (const c of cs) { const r = c.r; try { r.length; } catch {
    return false; } } return typeof v === "string"; }

//// ok: made by a function
function make(): { r: string[] } { return { r: ["a"] }; }
export function f(v: string | number, h: () => void): v is string { const o = make(); h(); const r =
    o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: made by a function that keeps it
const kept: { r: string[] }[] = []; export function drop(): void { const k = kept[0]; if (k !==
    undefined) { (k as { r: unknown }).r = undefined; } }
function make(): { r: string[] } { const o = { r: ["a"] }; kept.push(o); return o; }
export function f(v: string | number, h: () => void): v is string { const o = make(); h(); const r =
    o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: made by a class
class P { r: string[] = ["a"]; }
export function f(v: string | number, h: () => void): v is string { const o = new P(); h(); const r
    = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: made by a class that gives itself
class P { r: string[] = ["a"]; constructor(g: (p: P) => void) { g(this); } }
export function f(v: string | number, g: (p: P) => void, h: () => void): v is string { const o = new
    P(g); h(); const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v
    === "string"; }

//// ok: let holds
export function f(v: string | number, b: boolean, h: () => void): v is string { let o = { r: ["a"]
    }; if (b) { o = { r: [] }; } h(); const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: let holds a caller's
export function f(v: string | number, p: { r: string[] }, h: () => void): v is string { let o = { r:
    ["a"] }; o = p; h(); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: list given to a function before
function fill(q: string[][]): void { q.push(["a"]); }
export function f(v: string | number, h: () => void): v is string { const c: string[][] = [];
    fill(c); h(); for (const r of c) { try { r.length; } catch { return false; } } return typeof v
    === "string"; }

//// STC0083: list given to a function that keeps it
const kept: string[][][] = []; export function drop(): void { for (const k of kept) {
    (k as unknown[])[0] = undefined; } }
function fill(q: string[][]): void { q.push(["a"]); kept.push(q); }
export function f(v: string | number, h: () => void): v is string { const c: string[][] = [];
    fill(c); h(); for (const r of c) { try { r.length; } catch { return false; } } return typeof v
    === "string"; }

//// ok: map of own list
export function f(v: string | number, h: () => void): v is string { const cs = [["a"]]; h(); for
    (const r of cs.map((y) => y)) { try { r.length; } catch { return false; } } return typeof v ===
    "string"; }

//// ok: own Map
export function f(v: string | number, h: () => void): v is string { const m = new Map<string,
    string[]>(); m.set("a", []); h(); for (const [, r] of m) { try { r.length; } catch {
    return false; } } return typeof v === "string"; }

//// ok: own Map get
export function f(v: string | number, h: () => void): v is string { const m = new Map<string,
    string[]>(); m.set("a", []); h(); const r = m.get("a")!; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: own Map given
export function f(v: string | number, h: (m: Map<string, string[]>) => void): v is string { const m
    = new Map<string, string[]>(); m.set("a", []); h(m); for (const [, r] of m) { try { r.length; }
    catch { return false; } } return typeof v === "string"; }

//// ok: own Set
export function f(v: string | number, h: () => void): v is string { const m = new Set<string[]>();
    m.add(["a"]); h(); for (const r of m) { try { r.length; } catch { return false; } }
    return typeof v === "string"; }

//// ok: own Map get no call
export function f(v: string | number): v is string { const m = new Map<string, string[]>();
    m.set("a", []); const r = m.get("a")!; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: own Map get has
export function f(v: string | number, h: () => void): v is string { const m = new Map<string,
    string[]>(); m.set("a", []); h(); if (!m.has("a")) { return typeof v === "string"; } const r =
    m.get("a")!; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string";
    }

//// ok: own Map get told by set, closure deletes other
export function f(v: string | number, g: (d: () => void) => void): v is string { const m = new
    Map<string, string[]>(); m.set("a", []); const k = m.size; g(() => { }); const r = m.get("a")!;
    try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: own Map get, closure deletes
export function f(v: string | number, g: (d: () => void) => void): v is string { const m = new
    Map<string, string[]>(); m.set("a", []); g(() => { m.delete("a"); }); const r = m.get("a")!; try
    { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: own Map given get
export function f(v: string | number, g: (d: Map<string, string[]>) => void): v is string { const m
    = new Map<string, string[]>(); m.set("a", []); g(m); const r = m.get("a")!; try { if (r.length >
    3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: own Map alias get
export function f(v: string | number): v is string { const m = new Map<string, string[]>();
    m.set("a", []); const q = m; q.delete("a"); const r = m.get("a")!; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: own list of unknown given a caller's
export function f(v: string | number, p: { r: string[] }, h: () => void): v is string { const L: {
    r: string[] }[] = []; L.push(p); h(); for (const q of L) { const r = q.r; try { r.length; }
    catch { return false; } } return typeof v === "string"; }

//// STC0083: own holder given a caller's by assign
export function f(v: string | number, p: { w: { r: string[] } }, h: () => void): v is string { const
    o = { w: { r: ["a"] } }; Object.assign(o, p); h(); const r = o.w.r; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// STC0083: own let in a closure
export function f(v: string | number, p: { r: string[] }, h: () => void): v is string { let o = { r:
    ["a"] }; const s = () => { o = p; }; s(); h(); const r = o.r; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: own object returned by a closure given
export function f(v: string | number, h: (g: () => { r: string[] }) => void): v is string { const o
    = { r: ["a"] }; h(() => o); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: own list's callback gives the list
export function f(v: string | number, g: (q: string[][]) => void, h: () => void): v is string {
    const c = [["a"]]; c.forEach((x, i, all) => { g(all); }); h(); for (const r of c) { try {
    r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: own object in a pattern
export function f(v: string | number, g: (q: { r: string[] }) => void): v is string { const o = { w:
    { r: ["a"] } }; const { w } = o; g(w); const r = o.w.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: own object in a list given
export function f(v: string | number, g: (q: { r: string[] }[]) => void): v is string { const o = {
    r: ["a"] }; const l = [o]; g(l); const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// ok: own object in a list, a copy of what is given
export function f(v: string | number, g: (q: { r: string[] }) => void): v is string { const o = { r:
    ["a"] }; const l = [o]; g({ ...l[0]! }); const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: recursion gives it
export function f(v: string | number, g: (q: { r: string[] }) => void, n: number): v is string {
    const o = { r: ["a"] }; const go = (q: { r: string[] }, k: number): void => { if (k > 0) { go(q,
    k - 1); } else { g(q); } }; go(o, n); const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: reduce gives it
export function f(v: string | number, g: (q: { r: string[] }) => void): v is string { const c = [{
    r: ["a"] }]; const o = c.reduce((a, b) => b, c[0]!); g(o); for (const q of c) { const r = q.r;
    try { r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: sort's comparator gives it
export function f(v: string | number, g: (q: { r: string[] }) => number): v is string { const c = [{
    r: ["a"] }, { r: ["b"] }]; c.sort((a, b) => g(a)); for (const q of c) { const r = q.r; try {
    r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: holder two down given
export function f(v: string | number, g: (x: { r: string[] }) => void): v is string { const o = { r:
    ["a"] }; const w = { w: { w: o } }; g(w.w.w); const r = o.r; try { if (r.length > 3) { } } catch
    { return false; } return typeof v === "string"; }

//// ok: holder two down, a copy given
export function f(v: string | number, g: (x: { r: string[] }) => void): v is string { const o = { r:
    ["a"] }; const w = { w: { w: o } }; g({ ...w.w.w }); const r = o.r; try { if (r.length > 3) { }
    } catch { return false; } return typeof v === "string"; }

//// STC0083: holder two down, a copy of its holder given
export function f(v: string | number, g: (x: { w: { r: string[] } }) => void): v is string { const o
    = { r: ["a"] }; const w = { w: { w: o } }; g({ ...w.w }); const r = o.r; try { if (r.length > 3)
    { } } catch { return false; } return typeof v === "string"; }

//// STC0083: entries of what holds it
export function f(v: string | number, g: (x: { r: string[] }) => void): v is string { const o = { r:
    ["a"] }; const m = new Map<string, { r: string[] }>(); m.set("a", o); for (const [, x] of m) {
    g(x); } const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// STC0083: rest of what holds it
export function f(v: string | number, g: (x: { r: string[] }) => void): v is string { const o = { r:
    ["a"] }; const m = { a: 1, w: o }; const { a, ...q } = m; g(q.w); const r = o.r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: five down
export function f(v: string | number, g: (x: { r: string[] }) => void): v is string { const o = { r:
    ["a"] }; const m = { a: { a: { a: { a: { a: o } } } } }; const q = m.a.a.a; g(q.a.a); const r =
    o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }
"#;

/// What the guard makes, or a function makes for it, and gives to no function of the caller's, itself
/// or by what holds it.
#[test]
fn an_object_of_the_guards_own_is_followed_through_what_holds_it() {
    check(HELD);
}

const BESIDE: &str = r#"
//// ok: elements of an own list, beside a class's object of fewer members
const log: string[] = [];
class Rows { private one: { r: string[] } = { r: ["one"] }; }
export function f(v: string | number, text: string, h: () => void): v is string { const parts =
    text.split(",").map((x) => ({ k: x, r: x.split("=") })); h(); for (const part of parts) { const
    r = part.r; try { r.length; } catch { return false; } } log.push("a"); return typeof v ===
    "string"; }

//// STC0083: elements of a list, beside a class's object whose member may be missing
const log: string[] = [];
class Rows { private one: { r?: string[] | undefined } = { r: undefined };
    get(): { k: string; r: string[] }[] { return [this.one as { k: string; r: string[] }]; } }
export function f(v: string | number): v is string { for (const part of new Rows().get()) { const r
    = part.r; try { r.length; } catch { return false; } } log.push("a"); return typeof v ===
    "string"; }

//// ok: a private list, beside a spread that a caller's function may shorten
const log: string[] = [];
class Rows { #rows: string[][] = []; add(row: string[]): void { this.#rows.push(row); }
    isText(v: string | number, h: () => void): v is string { h(); for (const row of this.#rows) {
    try { row.length; } catch { return false; } } return typeof v === "string"; } }
export function f(v: string | number, list: string[][], h: () => string[]): v is string { for (const
    row of [...list, h()]) { try { row.length; } catch { return false; } } log.push("a");
    return typeof v === "string"; }

//// STC0083: a private list that is the one a literal leaves a missing element in
class Rows { #rows: string[][] = [undefined as unknown as string[]];
    isText(v: string | number, h: () => void): v is string { h(); for (const row of this.#rows) {
    try { row.length; } catch { return false; } } return typeof v === "string"; } }
"#;

/// What another object holds is not what is read: one with the member that is read has that, and what
/// a literal is written with is of the object that it makes.
#[test]
fn an_object_beside_the_one_that_is_read_says_nothing_of_it() {
    check(BESIDE);
}

const ITERATORS: &str = r#"
//// STC0083: entries of what holds it, by the method
export function f(v: string | number, g: (x: { r: string[] }) => void): v is string { const o = { r:
    ["a"] }; const m = new Map<string, { r: string[] }>(); m.set("a", o); for (const x of
    m.entries()) { g(x[1]); } const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }
"#;

/// A pair that `entries` gives has the object that the `Map` holds.
#[test]
fn what_an_iterator_gives_is_what_it_goes_over_holds() {
    check_verdicts_of_iterators(ITERATORS);
}

const CALLBACKS: &str = r#"
//// ok: callback written in the guard
function each(xs: number[], g: (x: number) => void): void { for (const x of xs) g(x); }
export function f(v: string | number, o: { r: string[] }): v is string { let n = 0; each([1],
    (x) => { n += x; }); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: callback written in the guard that takes it away
function each(xs: number[], g: (x: number) => void): void { for (const x of xs) g(x); }
export function f(v: string | number, o: { r: string[] }, p: { r?: string[] }): v is string { let n
    = 0; each([1], (x) => { n += x; delete p.r; }); const r = o.r; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// STC0083: a caller's callback given on
function each(xs: number[], g: (x: number) => void): void { for (const x of xs) g(x); }
export function f(v: string | number, o: { r: string[] }, h: (x: number) => void): v is string {
    each([1], h); const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof
    v === "string"; }

//// STC0083: callback given by an exported function
export function each(xs: number[], g: (x: number) => void): void { for (const x of xs) g(x); }
export function f(v: string | number, o: { r: string[] }, h: (x: number) => void): v is string {
    each([1], (x) => { h(x); }); const r = o.r; try { if (r.length > 3) { } } catch { return false;
    } return typeof v === "string"; }

//// ok: tap
function tap(r: string[], g: (x: string[]) => void): void { g(r); }
export function f(v: string | number, o: { r: string[] }): v is string { tap(o.r, (x) => { }); const
    r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: told function given on
function each(xs: number[], g: (x: number) => void): void { for (const x of xs) g(x); }
function no(x: number): void { }
export function f(v: string | number, o: { r: string[] }): v is string { each([1], no); const r =
    o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: handed on twice
function each(xs: number[], g: (x: number) => void): void { for (const x of xs) g(x); }
function twice(xs: number[], g: (x: number) => void): void { each(xs, g); each(xs, g); }
export function f(v: string | number, o: { r: string[] }): v is string { let n = 0; twice([1],
    (x) => { n += x; }); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: handed on twice takes it
function each(xs: number[], g: (x: number) => void): void { for (const x of xs) g(x); }
function twice(xs: number[], g: (x: number) => void): void { each(xs, g); each(xs, g); }
export function f(v: string | number, o: { r: string[] }, p: { r?: string[] }): v is string {
    twice([1], (x) => { delete p.r; }); const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: handed, given another's
function each(xs: number[], g: (x: number) => void): void { for (const x of xs) g(x); }
export function f(v: string | number, o: { r: string[] }, h: (x: number) => void): v is string {
    each([1], (x) => { }); each([2], h); const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: handed what stores what it is given
function each(xs: unknown[], g: (x: unknown) => void): void { for (const x of xs) g(x); }
export function f(v: string | number, o: { r: string[] }): v is string { each([undefined], (x) => {
    (o as { r: unknown }).r = x; }); const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: handed, kept by the function
let kept: (x: number) => void = (x) => { };
function each(xs: number[], g: (x: number) => void): void { kept = g; }
export function f(v: string | number, o: { r: string[] }, h: (x: number) => void): v is string {
    each([1], h); kept(1); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// ok: handed by a method
class E { each(xs: number[], g: (x: number) => void): void { for (const x of xs) g(x); } }
export function f(v: string | number, o: { r: string[] }): v is string { let n = 0; new
    E().each([1], (x) => { n += x; }); const r = o.r; try { if (r.length > 3) { } } catch {
    return false; } return typeof v === "string"; }

//// STC0083: handed function given in the callback
function run(g: (h: () => void) => void, h: () => void): void { g(h); }
export function f(v: string | number, o: { r: string[] }): v is string { run((h) => { h(); },
    () => { (o as { r: unknown }).r = undefined; }); const r = o.r; try { if (r.length > 3) { } }
    catch { return false; } return typeof v === "string"; }

//// ok: handed function given in the callback
function run(g: (h: () => void) => void, h: () => void): void { g(h); }
export function f(v: string | number, o: { r: string[] }): v is string { let n = 0; run((h) => {
    h(); }, () => { n++; }); const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }
"#;

/// A parameter that is called is each function that the calls give.
#[test]
fn a_function_that_is_given_to_one_of_the_program_is_followed() {
    check(CALLBACKS);
}

const PATTERNS: &str = r#"
//// ok: array pattern before
export function f(v: string | number, o: { r: string[] }): v is string { const [, zz] = [1, 2];
    const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: array pattern full before
export function f(v: string | number, o: { r: string[] }): v is string { const [yy, zz] = [1, 2];
    const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: array pattern of a list before
export function f(v: string | number, o: { r: string[] }, n: number[]): v is string { const [, zz] =
    n; const r = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v ===
    "string"; }

//// ok: unused closure
export function f(v: string | number, o: { r: string[] }): v is string { const g = () => o; const r
    = o.r; try { if (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// ok: array pattern in a function not run
export function f(v: string | number, o: { r: string[] }): v is string { const g = () => { const [,
    z] = [1, 2]; return z; }; const r = o.r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }
"#;

/// `[, x]` has a part of no name, and a list that a pattern takes apart is stored nowhere.
#[test]
fn a_pattern_that_leaves_an_element_out_is_read() {
    check(PATTERNS);
}

const STAYS: &str = r#"
//// STC0083: module list holding its own
const L: { r: string[] }[] = []; export function add(q: string[]): void { L.push({ r: q }); }
export function f(v: string | number, h: () => void): v is string { h(); for (const q of L) { const
    r = q.r; try { r.length; } catch { return false; } } return typeof v === "string"; }

//// STC0083: older by a closure
function outer(v0: string | number, q0: { r: string[] }): boolean { const f = (v: string | number,
    q: { r: string[] }): v is string => { const o = { r: ["a"] }; (o as { r?: string[] | undefined
    }).r = undefined; const r = q.r; try { r.length; } catch { return false; } return typeof v ===
    "string"; }; return f(v0, q0); }
const b = outer("a", { r: [] });

//// STC0083: nn of a list, there
function nn<T>(xs: T[], d: NonNullable<T>): NonNullable<T> { return xs.length > 0 ? xs[0]! : d; }
export function f(v: string | number, xs: string[][]): v is string { const r = nn(xs, []); try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a copy in a function that tests the length itself
type R = { r: string[] };
export function cp(q: R[]): R { if (q.length < 1) return { r: [] }; return { ...q[0] }; }
export function f(v: string | number, xs: R[]): v is string { const r = cp(xs).r; try { if
    (r.length > 3) { } } catch { return false; } return typeof v === "string"; }

//// STC0083: a copy that two calls lead to
type R = { r: string[] };
export function cp(q: R[]): R { return { ...q[0] }; }
export function c2(q: R[]): R { return cp(q); }
export function f(v: string | number, xs: R[]): v is string { if (xs.length < 1) return typeof v
    === "string"; const r = c2(xs).r; try { if (r.length > 3) { } } catch { return false; }
    return typeof v === "string"; }

//// STC0083: sort by the caller's
export function f(v: string | number, xs: string[][], c: (a: string[], b: string[]) => number):
    v is string { xs.sort(c); for (const r of xs) { try { r.length; } catch { return false; } }
    return typeof v === "string"; }
"#;

/// Right guards that the proof does not follow (I-2907): the repair is a test of the row.
#[test]
fn a_right_guard_that_is_not_followed_stays_refused() {
    check(STAYS);
}

/// `count` lines, each of its number.
fn lines(count: usize, line: &dyn Fn(usize) -> String) -> String {
    (0..count).fold(String::new(), |mut all, at| {
        let _ = writeln!(all, "  {}", line(at));
        all
    })
}

/// A guard given `given` too, whose body is `body` and then reads `read` in its `try`, past
/// `before` it.
fn guard(before: &str, given: &str, body: &str, read: &str) -> String {
    format!(
        "{before}export function f(v: string | number, {given}): v is string {{\n{body}  const r = {read};\n  try {{ if (r.length > 3) {{ }} }} catch {{ return false; }}\n  return typeof v === \"string\";\n}}\n"
    )
}

/// Checks each of `programs`, in bounded time.
fn check_in_time(programs: &[(&str, String)]) {
    for (what, source) in programs {
        let started = Instant::now();
        check(&format!("//// {what}\n{source}"));
        let spent = started.elapsed();
        assert!(spent < Duration::from_secs(20), "{what}: {spent:?}");
    }
}

/// An object of the guard's own goes by many names, functions, members and closures: each is
/// followed once, in bounded time.
#[test]
fn an_object_of_a_large_guard_is_followed_in_bounded_time() {
    const OWN: &str = "  const o0 = { r: [\"a\"] };\n";
    let programs = [
        (
            "ok: one of many names",
            guard(
                "",
                "h: () => void",
                &format!(
                    "{OWN}{}  h();\n",
                    lines(200, &|at| format!(
                        "const o{} = o{at};",
                        at.saturating_add(1)
                    ))
                ),
                "o200.r",
            ),
        ),
        (
            "STC0083: one of more names than are followed",
            guard(
                "",
                "h: () => void",
                &format!(
                    "{OWN}{}  h();\n",
                    lines(3000, &|at| format!(
                        "const o{} = o{at};",
                        at.saturating_add(1)
                    ))
                ),
                "o3000.r",
            ),
        ),
        (
            "ok: given on by many functions",
            guard(
                &format!(
                    "function g0(q: {{ r: string[] }}): {{ r: string[] }} {{ return q; }}\n{}",
                    lines(200, &|at| format!(
                        "function g{}(q: {{ r: string[] }}): {{ r: string[] }} {{ return g{at}(q); }}",
                        at.saturating_add(1)
                    ))
                ),
                "h: () => void",
                &format!("{OWN}  h();\n"),
                "g200(o0).r",
            ),
        ),
        (
            "STC0083: given twice by each of many functions, and by the first to the caller's",
            guard(
                &format!(
                    "function g0(q: {{ r: string[] }}, h: (q: {{ r: string[] }}) => void): void {{ h(q); }}\n{}",
                    lines(100, &|at| format!(
                        "function g{}(q: {{ r: string[] }}, h: (q: {{ r: string[] }}) => void): void {{ g{at}(q, h); g{at}(q, h); }}",
                        at.saturating_add(1)
                    ))
                ),
                "h: (q: { r: string[] }) => void",
                &format!("{OWN}  g100(o0, h);\n"),
                "o0.r",
            ),
        ),
    ];
    check_in_time(&programs);
}

/// A function goes on by many others, many go to one, and a class has many methods: each is
/// followed once, in bounded time.
#[test]
fn many_functions_that_are_given_on_are_followed_in_bounded_time() {
    let programs = [
        (
            "ok: a function given on by many others",
            guard(
                &format!(
                    "function e0(g: (x: number) => void): void {{ g(1); }}\n{}",
                    lines(200, &|at| format!(
                        "function e{}(g: (x: number) => void): void {{ e{at}(g); }}",
                        at.saturating_add(1)
                    ))
                ),
                "o: { r: string[] }",
                "  let n = 0;\n  e200((x) => { n += x; });\n",
                "o.r",
            ),
        ),
        (
            "ok: many functions given to one",
            guard(
                "function each(xs: number[], g: (x: number) => void): void { for (const x of xs) g(x); }\n",
                "o: { r: string[] }",
                &format!(
                    "  let n = 0;\n{}",
                    lines(300, &|_| "each([1], (x) => { n += x; });".to_string())
                ),
                "o.r",
            ),
        ),
        (
            "ok: a private member of many methods and guards",
            format!(
                "export class C {{\n  #rows: string[][] = [];\n{}{}}}\n",
                lines(200, &|at| format!(
                    "m{at}(q: string[]): void {{ this.#rows.push(q); }}"
                )),
                lines(200, &|at| format!(
                    "f{at}(v: string | number, h: () => void): v is string {{ h(); for (const r of this.#rows) {{ try {{ r.length; }} catch {{ return false; }} }} return typeof v === \"string\"; }}"
                ))
            ),
        ),
    ];
    check_in_time(&programs);
}

/// Spreads within one another that a function gives back: the way to each is asked once whose it is.
#[test]
fn spreads_within_one_another_are_followed_in_bounded_time() {
    let copy = format!("{}l[0]{}", "{ ...".repeat(900), " }".repeat(900));
    let given =
        format!("type R = {{ r: string[] }};\nfunction cp(l: R[]): R {{ return {copy}; }}\n");
    let body = "  if (xs.length < 1) return typeof v === \"string\";\n  const o = cp(xs);\n";
    check_in_time(&[(
        "ok: a copy of a copy, 900 times",
        guard(&given, "xs: R[]", body, "o.r"),
    )]);
}
